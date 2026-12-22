//! Looking up the skin a nickname wears on Minecraft (Mojang), TLauncher or
//! Ely.by, or reading one from disk.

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
    }))
}

/// TLauncher keeps no public documentation; its launcher asks this address,
/// which answers with the skin a nickname uploaded. No skin: an empty object.
fn tlauncher(nickname: &str) -> Result<Option<FoundSkin>> {
    let url = format!("https://auth.tlauncher.org/skin/profile/texture/login/{}", encode(nickname));
    let json: serde_json::Value = crate::http::get_json(&url)?;
    let entry = &json["SKIN"];
    let Some(file) = entry["url"].as_str().filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    fetch_picture(&https(file), &model_of(entry), nickname, &crate::skin::offline_uuid(nickname))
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
    let entry = &json["SKIN"];
    let Some(file) = entry["url"].as_str().filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    fetch_picture(&https(file), &model_of(entry), nickname, &crate::skin::offline_uuid(nickname))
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
    fetch_picture(&https(file), &model_of(entry), &name, &dashed(&uuid))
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
}
