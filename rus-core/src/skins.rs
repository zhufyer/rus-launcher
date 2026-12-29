//! Looking up the skin (and cape) a nickname wears on Minecraft (Mojang),
//! TLauncher or Ely.by, or reading one from disk.

use base64::Engine as _;

use crate::error::{Error, IoContext, Result};
use crate::http::encode;
use crate::settings::SkinSource;

/// A skin someone wears, with the picture already downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundSkin {
    pub url: String,
    /// "classic" or "slim".
    pub model: String,
    pub name: String,
    /// Dashed UUID the game knows the player by.
    pub uuid: String,
    pub bytes: Vec<u8>,
    /// The cape the same lookup found, already checked by [`normalize_cape`].
    pub cape: Option<Vec<u8>>,
    /// Where that cape came from, to fetch it again on start.
    pub cape_url: String,
}

/// What a cape must look like, said once for every error.
pub const CAPE_SHAPE: &str =
    "A cape is a PNG of 64×32 pixels (or 128×64, 256×128, … up to 1024×512); old 22×17 capes work too.";

/// Checks a cape picture and re-saves it as a plain PNG.
///
/// * 64×32 and its scaled multiples (128×64, 256×128, … 1024×512) are kept;
/// * the legacy 22×17 cape is padded to 64×32, top-left, the way the game
///   reads it;
/// * anything else is refused.
pub fn normalize_cape(bytes: &[u8]) -> Result<Vec<u8>> {
    let image =
        image::load_from_memory(bytes).map_err(|_| Error::Other("The cape is not a picture we can read.".into()))?;
    let (w, h) = (image.width(), image.height());
    let rgba = if (w, h) == (22, 17) {
        let mut padded = image::RgbaImage::new(64, 32);
        image::imageops::overlay(&mut padded, &image.to_rgba8(), 0, 0);
        padded
    } else if (64..=1024).contains(&w) && w % 64 == 0 && h * 2 == w {
        image.to_rgba8()
    } else {
        return Err(Error::Other(format!("This picture is {w}×{h}. {CAPE_SHAPE}")));
    };
    let mut png = Vec::new();
    rgba.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| Error::Other(format!("The cape could not be saved ({e}).")))?;
    Ok(png)
}

/// A cape straight off the disk, checked and normalized.
pub fn cape_from_file(path: &std::path::Path) -> Result<Vec<u8>> {
    let bytes = std::fs::read(path).at(path)?;
    normalize_cape(&bytes).map_err(|e| match e {
        Error::Other(text) => Error::Other(format!("{}: {text}", path.display())),
        other => other,
    })
}

/// Downloads a cape; any problem is simply no cape.
pub fn fetch_cape(url: &str) -> Option<Vec<u8>> {
    if url.is_empty() {
        return None;
    }
    let bytes = crate::http::get_bytes_limited(url, 4 << 20).ok()?;
    normalize_cape(&bytes).ok()
}

/// The CAPE entry of a textures object, fetched when there is one.
fn cape_of(textures: &serde_json::Value) -> (Option<Vec<u8>>, String) {
    match textures["CAPE"]["url"].as_str().filter(|s| !s.is_empty()) {
        Some(url) => {
            let url = https(url);
            (fetch_cape(&url), url)
        }
        None => (None, String::new()),
    }
}

fn https(url: &str) -> String {
    match url.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    }
}

fn model_of(entry: &serde_json::Value) -> String {
    let model = entry["metadata"]["model"].as_str().unwrap_or("classic");
    if model == "slim" {
        "slim".into()
    } else {
        "classic".into()
    }
}

/// Downloads a skin picture and checks it really is one.
pub fn fetch_picture(url: &str, model: &str, name: &str, uuid: &str) -> Result<Option<FoundSkin>> {
    let bytes = crate::http::get_bytes_limited(url, 4 << 20)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    let image = image::load_from_memory(&bytes).map_err(|_| Error::Parse("The skin is not a picture.".into()))?;
    if image.width() < 64 || image.height() < 32 {
        return Err(Error::Parse("The skin picture is too small.".into()));
    }
    Ok(Some(FoundSkin {
        url: url.to_string(),
        model: model.to_string(),
        name: name.to_string(),
        uuid: uuid.to_string(),
        bytes,
        cape: None,
        cape_url: String::new(),
    }))
}

/// TLauncher keeps no public documentation; its launcher asks this address,
/// which answers with the skin a nickname uploaded. No skin: an empty object.
fn tlauncher(nickname: &str) -> Result<Option<FoundSkin>> {
    let url = format!("https://auth.tlauncher.org/skin/profile/texture/login/{}", encode(nickname));
    let json: serde_json::Value = crate::http::get_json(&url)?;
    with_cape(skin_entry(&json, nickname)?, &json)
}

/// The SKIN entry of a TLauncher or Ely.by textures object, downloaded.
fn skin_entry(json: &serde_json::Value, nickname: &str) -> Result<Option<FoundSkin>> {
    let entry = &json["SKIN"];
    let Some(file) = entry["url"].as_str().filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    fetch_picture(&https(file), &model_of(entry), nickname, &crate::skin::offline_uuid(nickname))
}

fn with_cape(found: Option<FoundSkin>, textures: &serde_json::Value) -> Result<Option<FoundSkin>> {
    Ok(found.map(|mut skin| {
        let (cape, url) = cape_of(textures);
        skin.cape = cape;
        skin.cape_url = url;
        skin
    }))
}

/// Ely.by's skin system: the same textures object, served by nickname.
fn elyby(nickname: &str) -> Result<Option<FoundSkin>> {
    let url = format!("https://skinsystem.ely.by/textures/{}", encode(nickname));
    let json: serde_json::Value = match crate::http::get_json(&url) {
        Ok(json) => json,
        Err(Error::Http { status: 204 | 404, .. }) => return Ok(None),
        Err(Error::Parse(_)) => return Ok(None),
        Err(other) => return Err(other),
    };
    with_cape(skin_entry(&json, nickname)?, &json)
}

fn dashed(uuid: &str) -> String {
    if uuid.len() != 32 {
        return uuid.to_string();
    }
    format!("{}-{}-{}-{}-{}", &uuid[0..8], &uuid[8..12], &uuid[12..16], &uuid[16..20], &uuid[20..32])
}

/// A real Minecraft account's skin, read the way the game does: name to
/// UUID, UUID to the textures property.
fn mojang(nickname: &str) -> Result<Option<FoundSkin>> {
    let lookup = format!("https://api.mojang.com/users/profiles/minecraft/{}", encode(nickname));
    let found: serde_json::Value = match crate::http::get_json(&lookup) {
        Ok(v) => v,
        Err(Error::Http { status: 404 | 204, .. }) => {
            return Err(Error::Other(format!("{nickname} is not a Minecraft account.")))
        }
        Err(e) => return Err(e),
    };
    let uuid = found["id"].as_str().unwrap_or_default().to_string();
    if uuid.is_empty() {
        return Err(Error::Other(format!("{nickname} is not a Minecraft account.")));
    }
    let name = found["name"].as_str().unwrap_or(nickname).to_string();
    let profile: serde_json::Value =
        crate::http::get_json(&format!("https://sessionserver.mojang.com/session/minecraft/profile/{uuid}"))?;
    let encoded = profile["properties"]
        .as_array()
        .and_then(|list| list.iter().find(|p| p["name"] == "textures"))
        .and_then(|p| p["value"].as_str())
        .unwrap_or_default();
    if encoded.is_empty() {
        return Ok(None);
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| Error::Parse("Minecraft sent a skin we could not open.".into()))?;
    let textures: serde_json::Value = serde_json::from_slice(&decoded)?;
    let entry = &textures["textures"]["SKIN"];
    let Some(file) = entry["url"].as_str().filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    with_cape(fetch_picture(&https(file), &model_of(entry), &name, &dashed(&uuid))?, &textures["textures"])
}

/// Asks the chosen source what `nickname` wears. `Ok(None)`: no skin there.
pub fn look_up(source: SkinSource, nickname: &str) -> Result<Option<FoundSkin>> {
    let nickname = nickname.trim();
    if nickname.is_empty() {
        return Err(Error::Other("Type a nickname first.".into()));
    }
    match source {
        SkinSource::TLauncher => tlauncher(nickname),
        SkinSource::ElyBy => elyby(nickname),
        SkinSource::Microsoft => mojang(nickname),
        SkinSource::Local => Err(Error::Other("Pick a PNG for a local skin.".into())),
    }
}

/// A skin straight off the disk.
pub fn from_file(path: &std::path::Path, player: &str) -> Result<FoundSkin> {
    let bytes = std::fs::read(path).at(path)?;
    let image = image::load_from_memory(&bytes)
        .map_err(|_| Error::Other(format!("{} is not a picture we can read.", path.display())))?;
    if image.width() < 64 || image.height() < 32 || image.width() % 64 != 0 {
        return Err(Error::Other("A skin is 64×64 (or 64×32) pixels.".into()));
    }
    let name = if player.trim().is_empty() { "Player" } else { player.trim() };
    Ok(FoundSkin {
        url: path.to_string_lossy().to_string(),
        model: "classic".into(),
        name: name.to_string(),
        uuid: crate::skin::offline_uuid(name),
        bytes,
        cape: None,
        cape_url: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(https("http://a/b.png"), "https://a/b.png");
        assert_eq!(https("https://a"), "https://a");
        assert_eq!(dashed("069a79f444e94726a5befca90e38aaf5"), "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        assert_eq!(model_of(&serde_json::json!({"metadata": {"model": "slim"}})), "slim");
        assert_eq!(model_of(&serde_json::json!({})), "classic");
        assert!(look_up(SkinSource::TLauncher, "  ").is_err());
    }

    #[test]
    fn local_skin_checks_size() {
        let dir = std::env::temp_dir().join(format!("rus-skins-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("me.png");
        image::RgbaImage::new(64, 64).save(&good).unwrap();
        let skin = from_file(&good, "Steve").unwrap();
        assert_eq!(skin.name, "Steve");
        let bad = dir.join("small.png");
        image::RgbaImage::new(16, 16).save(&bad).unwrap();
        assert!(from_file(&bad, "Steve").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]))
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn size(png: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(png).unwrap();
        (image.width(), image.height())
    }

    #[test]
    fn capes_standard_and_scaled_sizes() {
        for (w, h) in [(64, 32), (128, 64), (256, 128), (512, 256), (1024, 512)] {
            assert_eq!(size(&normalize_cape(&png(w, h)).unwrap()), (w, h), "{w}x{h} is a cape");
        }
    }

    #[test]
    fn capes_legacy_is_padded() {
        let out = normalize_cape(&png(22, 17)).unwrap();
        assert_eq!(size(&out), (64, 32));
        let image = image::load_from_memory(&out).unwrap().to_rgba8();
        assert_eq!(image.get_pixel(0, 0)[3], 255, "the old cape sits top-left");
        assert_eq!(image.get_pixel(21, 16)[3], 255);
        assert_eq!(image.get_pixel(22, 0)[3], 0, "the rest is see-through");
        assert_eq!(image.get_pixel(63, 31)[3], 0);
    }

    #[test]
    fn capes_bad_shapes_are_refused() {
        for (w, h) in [(64, 64), (32, 16), (100, 50), (2048, 1024), (64, 33), (22, 16)] {
            let error = normalize_cape(&png(w, h)).unwrap_err().to_string();
            assert!(error.contains(&format!("{w}×{h}")), "{w}x{h}: {error}");
        }
        assert!(normalize_cape(b"not a png").is_err());
    }

    #[test]
    fn capes_from_file_strip_extras() {
        let dir = std::env::temp_dir().join(format!("rus-capes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("cape.png");
        std::fs::write(&good, png(64, 32)).unwrap();
        let out = cape_from_file(&good).unwrap();
        assert_eq!(size(&out), (64, 32));
        let bad = dir.join("skin.png");
        std::fs::write(&bad, png(64, 64)).unwrap();
        assert!(cape_from_file(&bad).unwrap_err().to_string().contains("skin.png"));
        assert!(cape_from_file(&dir.join("missing.png")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cape_entry_is_read() {
        let none = serde_json::json!({"SKIN": {"url": "http://x/s.png"}});
        assert_eq!(cape_of(&none), (None, String::new()));
        let empty = serde_json::json!({"CAPE": {"url": ""}});
        assert_eq!(cape_of(&empty).1, "");
    }
}
