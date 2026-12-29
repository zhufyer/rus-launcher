//! Rus Cosmetics: the Rus Launcher icon next to every Rus player's name, and
//! the skin and cape they picked from the Rus pack, seen by every other Rus
//! player on the same server. No plugin, no server, no service: the agent in
//! the game speaks through the cape bit of the skin-parts byte that every
//! Minecraft server already forwards (see rus-cosmetics/README.md).
//!
//! The launcher's part is small:
//!   1. put the agent jar in the data dir and add it to the JVM arguments,
//!      right after authlib-injector;
//!   2. unpack the client pack (icon font, skins, capes) into the instance's
//!      resourcepacks folder with a pack.mcmeta for this exact version;
//!   3. switch the pack on in options.txt.
//!
//! The jar and the pack are embedded from `rus-core/assets/cosmetics/`;
//! rebuild them in the rus-cosmetics project (`./build.sh`) and copy the two
//! files over to update them. The picker reads what the pack holds, so new
//! skins, capes and cards show up without code changes.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const AGENT_JAR: &[u8] = include_bytes!("../assets/cosmetics/rus-cosmetics.jar");
const PACK_ZIP: &[u8] = include_bytes!("../assets/cosmetics/RusLauncher-Cosmetics.zip");
const PACK_DIR: &str = "RusLauncher-Cosmetics";

/// What the player wears from the pack. 0 = nothing (the icon still shows).
/// Skins 1-127 have wide arms, 128-255 slim arms. Saved in the settings;
/// settings from before cosmetics get the default (on, all zeros).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub skin: u8,
    pub cape: u8,
    /// Card style for tab + nametag: 0 crystal, 1 amethyst, 2 ruby, 3 gold, 4 emerald, more as the pack grows.
    pub card: u8,
    /// Frame accent: 0 cyan, 1 amethyst, 2 ruby, 3 gold, 4 emerald, 5 silver.
    pub color: u8,
    pub enabled: bool,
}

impl Default for Choice {
    fn default() -> Self {
        Self { skin: 0, cape: 0, card: 0, color: 0, enabled: true }
    }
}

/// Card styles shipped in the pack, by id.
pub const CARDS: [&str; 5] = ["Crystal", "Amethyst", "Ruby", "Gold", "Emerald"];

/// Frame accents, by id, with the colour the picker shows for each.
pub const COLORS: [(&str, [u8; 3]); 6] = [
    ("Cyan", [0x3F, 0xD0, 0xE0]),
    ("Amethyst", [0x9B, 0x6B, 0xE0]),
    ("Ruby", [0xD0, 0x3A, 0x4E]),
    ("Gold", [0xE0, 0xB0, 0x3A]),
    ("Emerald", [0x2F, 0xB8, 0x6A]),
    ("Silver", [0xC4, 0xC8, 0xD0]),
];

/// Names of the pack's skins, by id from 1. Slim skins (128 on) are the same
/// art with slim arms, so skin 128 + n shares the name of skin 1 + n.
pub const SKINS: [&str; 3] = ["Merchant · Crimson", "Merchant · Amethyst", "Merchant · Venom"];

/// Names of the pack's capes, by id from 1.
pub const CAPES: [&str; 3] = ["Rus Crimson", "Rus Amethyst", "Rus Venom"];

/// The name of a pack skin, if it has one.
pub fn skin_name(id: u8) -> Option<&'static str> {
    let index = if slim(id) { id - 128 } else { id.checked_sub(1)? };
    SKINS.get(index as usize).copied()
}

/// The name of a pack cape, if it has one.
pub fn cape_name(id: u8) -> Option<&'static str> {
    CAPES.get(id.checked_sub(1)? as usize).copied()
}

/// Whether a pack skin has slim arms.
pub fn slim(skin: u8) -> bool {
    skin >= 128
}

/// One picture in the pack: its id and the PNG bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: u8,
    pub png: Vec<u8>,
}

/// What the embedded pack offers, for the picker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub skins: Vec<Item>,
    pub capes: Vec<Item>,
    /// `tab_card.png` is card 0, `tab_card_NNN.png` card NNN.
    pub cards: Vec<Item>,
}

/// Reads the skins, capes and cards out of the embedded pack.
pub fn catalog() -> Catalog {
    catalog_of(PACK_ZIP)
}

fn catalog_of(pack: &[u8]) -> Catalog {
    let mut out = Catalog::default();
    let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(pack)) else { return out };
    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else { continue };
        let name = entry.name().to_string();
        let Some(rest) = name.strip_prefix("assets/rus/textures/") else { continue };
        let Some(stem) = rest.strip_suffix(".png") else { continue };
        let (list, id) = if let Some(n) = stem.strip_prefix("skins/") {
            (&mut out.skins, n.parse::<u8>().ok())
        } else if let Some(n) = stem.strip_prefix("capes/") {
            (&mut out.capes, n.parse::<u8>().ok())
        } else if stem == "cards/tab_card" {
            (&mut out.cards, Some(0))
        } else if let Some(n) = stem.strip_prefix("cards/tab_card_") {
            (&mut out.cards, n.parse::<u8>().ok())
        } else {
            continue;
        };
        let Some(id) = id else { continue };
        let mut png = Vec::new();
        if entry.read_to_end(&mut png).is_ok() {
            list.push(Item { id, png });
        }
    }
    for list in [&mut out.skins, &mut out.capes, &mut out.cards] {
        list.sort_by_key(|item| item.id);
        list.dedup_by_key(|item| item.id);
    }
    out
}

/// The mod loader an instance runs, as the agent's `loader=` names it. The
/// agent picks its name tables from it (official for vanilla, intermediary for
/// Fabric and Quilt, SRG or Mojang's for Forge and NeoForge) and still checks
/// which one the game really uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameLoader {
    #[default]
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl GameLoader {
    pub fn id(self) -> &'static str {
        match self {
            GameLoader::Vanilla => "vanilla",
            GameLoader::Fabric => "fabric",
            GameLoader::Quilt => "quilt",
            GameLoader::Forge => "forge",
            GameLoader::NeoForge => "neoforge",
        }
    }
}

impl From<crate::instance::Loader> for GameLoader {
    fn from(loader: crate::instance::Loader) -> Self {
        use crate::instance::Loader;
        match loader {
            Loader::Fabric => GameLoader::Fabric,
            Loader::Quilt => GameLoader::Quilt,
            Loader::Forge => GameLoader::Forge,
            Loader::NeoForge => GameLoader::NeoForge,
            Loader::Vanilla | Loader::Horizon => GameLoader::Vanilla,
        }
    }
}

/// The JVM switch and the pack for one launch, when cosmetics are on:
/// writes the agent jar to `data_dir`, installs the pack in `game_dir`, and
/// returns the `-javaagent` argument to put after authlib-injector's.
pub fn prepare(
    data_dir: &Path,
    game_dir: &Path,
    client_jar: &Path,
    mc_version: &str,
    loader: GameLoader,
    choice: Choice,
) -> std::io::Result<Option<String>> {
    if !choice.enabled {
        return Ok(None);
    }
    let jar = agent_jar(data_dir)?;
    install_pack(game_dir, client_jar, mc_version)?;
    Ok(Some(jvm_arg(&jar, mc_version, loader, choice)))
}

/// Writes the agent jar (only when it changed) and returns its path.
pub fn agent_jar(data_dir: &Path) -> std::io::Result<PathBuf> {
    let path = data_dir.join("rus-cosmetics.jar");
    let same = std::fs::read(&path).map(|old| old == AGENT_JAR).unwrap_or(false);
    if !same {
        std::fs::create_dir_all(data_dir)?;
        let tmp = path.with_extension("jar.part");
        std::fs::write(&tmp, AGENT_JAR)?;
        std::fs::rename(&tmp, &path)?;
    }
    Ok(path)
}

/// The JVM switch, to go into `launch::Options::agent_args` after authlib-injector.
pub fn jvm_arg(jar: &Path, mc_version: &str, loader: GameLoader, choice: Choice) -> String {
    format!(
        "-javaagent:{}=mc={},loader={},skin={},cape={},card={},color={},enabled={}",
        jar.display(),
        mc_version,
        loader.id(),
        choice.skin,
        choice.cape,
        choice.card,
        choice.color,
        choice.enabled
    )
}

/// Unpacks the pack into `game_dir/resourcepacks` and turns it on.
pub fn install_pack(game_dir: &Path, client_jar: &Path, mc_version: &str) -> std::io::Result<()> {
    let dir = game_dir.join("resourcepacks").join(PACK_DIR);
    let mut zip = zip::ZipArchive::new(Cursor::new(PACK_ZIP)).map_err(to_io)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(to_io)?;
        let Some(name) = entry.enclosed_name() else { continue };
        if entry.is_dir() || name.as_os_str() == "pack.mcmeta" {
            continue;
        }
        let out = dir.join(name);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        std::fs::write(out, bytes)?;
    }
    let format = pack_format(client_jar).unwrap_or_else(|| format_for(mc_version));
    std::fs::write(dir.join("pack.mcmeta"), mcmeta(format))?;
    enable_in_options(&game_dir.join("options.txt"), legacy(mc_version))
}

/// The minor number of a `1.x[.y]` release, `None` for newer schemes and snapshots.
fn minor(mc_version: &str) -> Option<u32> {
    let rest = mc_version.strip_prefix("1.")?;
    rest.split(['.', '-', ' ']).next()?.parse().ok()
}

/// Before 1.13 options.txt names packs by their folder, without `file/`
/// and without the built-in `vanilla` entry.
fn legacy(mc_version: &str) -> bool {
    minor(mc_version).is_some_and(|m| m < 13)
}

/// The resource pack format of a release, for when its client jar has no
/// version.json (all releases before 1.14) or it cannot be read. From the
/// `pack_version` of every release's client jar, 1.6.1 to 26.4.1.
fn format_for(mc_version: &str) -> u32 {
    let numbers: Vec<u32> = mc_version
        .split(['-', ' ', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map_while(|part| part.parse().ok())
        .collect();
    let (major, minor, patch) =
        (numbers.first().copied(), numbers.get(1).copied().unwrap_or(0), numbers.get(2).copied().unwrap_or(0));
    match major {
        Some(1) => match (minor, patch) {
            (..=8, _) => 1,
            (9..=10, _) => 2,
            (11..=12, _) => 3,
            (13..=14, _) => 4,
            (15, _) | (16, 0..=1) => 5,
            (16, _) => 6,
            (17, _) => 7,
            (18, _) => 8,
            (19, 0..=2) => 9,
            (19, 3) => 12,
            (19, _) => 13,
            (20, 0..=1) => 15,
            (20, 2) => 18,
            (20, 3..=4) => 22,
            (20, _) => 32,
            (21, 0..=1) => 34,
            (21, 2..=3) => 42,
            (21, 4) => 46,
            (21, 5) => 55,
            (21, 6) => 63,
            (21, 7..=8) => 64,
            (21, 9..=10) => 69,
            (21, _) => 75,
            _ => LATEST_FORMAT,
        },
        // year.drop[.hotfix] since 2026
        Some(26) => match minor {
            0..=1 => 84,
            2 => 88,
            3 => 97,
            _ => LATEST_FORMAT,
        },
        Some(year) if year > 26 => LATEST_FORMAT,
        _ => 1,
    }
}

/// The newest format we know (26.4.1); newer versions read theirs from the jar.
const LATEST_FORMAT: u32 = 104;

/// The resource pack format a client jar states in its version.json (since 1.14).
pub fn pack_format(client_jar: &Path) -> Option<u32> {
    let read = || -> Option<u32> {
        let file = std::fs::File::open(client_jar).ok()?;
        let mut zip = zip::ZipArchive::new(file).ok()?;
        let mut text = String::new();
        zip.by_name("version.json").ok()?.read_to_string(&mut text).ok()?;
        let json: serde_json::Value = serde_json::from_str(&text).ok()?;
        let pv = json.get("pack_version")?;
        pv.get("resource_major")
            .or_else(|| pv.get("resource"))
            .and_then(|v| v.as_u64())
            .or_else(|| pv.as_u64())
            .map(|v| v as u32)
    };
    read()
}

fn mcmeta(format: u32) -> String {
    let mut pack = serde_json::json!({
        "description": "Rus Launcher cosmetics",
        "pack_format": format,
    });
    if format >= 65 {
        pack["min_format"] = format.into();
        pack["max_format"] = format.into();
    }
    serde_json::to_string_pretty(&serde_json::json!({ "pack": pack })).unwrap_or_default()
}

/// Adds the pack to `resourcePacks` in options.txt, keeping the rest:
/// `file/RusLauncher-Cosmetics` since 1.13, the plain folder name before.
fn enable_in_options(path: &Path, legacy: bool) -> std::io::Result<()> {
    let entry = if legacy { format!("\"{PACK_DIR}\"") } else { format!("\"file/{PACK_DIR}\"") };
    let empty =
        if legacy { format!("resourcePacks:[{entry}]") } else { format!("resourcePacks:[\"vanilla\",{entry}]") };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut found = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| {
            if let Some(list) = line.strip_prefix("resourcePacks:") {
                found = true;
                if list.contains(&entry) {
                    return line.to_string();
                }
                let inner = list.trim().trim_start_matches('[').trim_end_matches(']').trim();
                return if inner.is_empty() { empty.clone() } else { format!("resourcePacks:[{inner},{entry}]") };
            }
            line.to_string()
        })
        .collect();
    if !found {
        lines.push(empty);
    }
    std::fs::write(path, lines.join("\n") + "\n")
}

fn to_io(e: zip::result::ZipError) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_gain_the_pack_once() {
        let dir = std::env::temp_dir().join("rus-cosmetics-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("options.txt");
        std::fs::write(&file, "fov:0.0\nresourcePacks:[\"vanilla\"]\n").unwrap();
        enable_in_options(&file, false).unwrap();
        enable_in_options(&file, false).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("resourcePacks:[\"vanilla\",\"file/RusLauncher-Cosmetics\"]"));
        assert_eq!(text.matches("RusLauncher-Cosmetics").count(), 1);
    }

    #[test]
    fn old_versions_name_the_pack_by_folder() {
        let dir = std::env::temp_dir().join("rus-cosmetics-legacy");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("options.txt");
        std::fs::write(&file, "fov:0.0\n").unwrap();
        enable_in_options(&file, legacy("1.8.9")).unwrap();
        enable_in_options(&file, legacy("1.8.9")).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("resourcePacks:[\"RusLauncher-Cosmetics\"]"), "{text}");
        assert_eq!(text.matches("RusLauncher-Cosmetics").count(), 1);
        assert!(legacy("1.12.2") && !legacy("1.13") && !legacy("1.21.11") && !legacy("26.4.1"));
        assert_eq!((format_for("1.8.9"), format_for("1.12.2"), format_for("1.13.2")), (1, 3, 4));
    }

    #[test]
    fn the_pack_has_something_to_pick() {
        let catalog = catalog();
        assert!(!catalog.skins.is_empty() && !catalog.capes.is_empty());
        assert_eq!(catalog.cards.first().map(|c| c.id), Some(0), "card 0 is the crystal card");
        for item in catalog.skins.iter().chain(&catalog.capes).chain(&catalog.cards) {
            assert!(item.png.starts_with(b"\x89PNG"), "{}", item.id);
        }
    }

    #[test]
    fn every_pack_skin_and_cape_has_a_name() {
        let catalog = catalog();
        for item in &catalog.skins {
            assert!(skin_name(item.id).is_some(), "skin {}", item.id);
        }
        for item in &catalog.capes {
            assert!(cape_name(item.id).is_some(), "cape {}", item.id);
        }
        assert_eq!(skin_name(1), Some("Merchant · Crimson"));
        assert_eq!(skin_name(130), Some("Merchant · Venom"));
        assert_eq!(cape_name(2), Some("Rus Amethyst"));
        assert_eq!((skin_name(0), cape_name(0), skin_name(127)), (None, None, None));
    }

    #[test]
    fn old_settings_turn_cosmetics_on() {
        let choice: Choice = serde_json::from_str("{}").unwrap();
        assert_eq!(choice, Choice::default());
        assert!(choice.enabled);
        let off: Choice = serde_json::from_str(r#"{"enabled":false,"cape":2}"#).unwrap();
        assert!(!off.enabled && off.cape == 2);
    }

    #[test]
    fn off_means_no_agent_and_no_pack() {
        let dir = std::env::temp_dir().join("rus-cosmetics-off");
        let _ = std::fs::remove_dir_all(&dir);
        let choice = Choice { enabled: false, ..Choice::default() };
        let arg =
            prepare(&dir, &dir.join("game"), &dir.join("client.jar"), "26.4.1", GameLoader::Vanilla, choice).unwrap();
        assert!(arg.is_none());
        assert!(!dir.join("game").exists());
    }

    #[test]
    fn on_installs_jar_and_pack() {
        let dir = std::env::temp_dir().join("rus-cosmetics-on");
        let _ = std::fs::remove_dir_all(&dir);
        let game = dir.join("game");
        let arg = prepare(&dir, &game, &dir.join("missing.jar"), "26.4.1", GameLoader::Fabric, Choice::default())
            .unwrap()
            .unwrap();
        assert!(
            arg.starts_with("-javaagent:")
                && arg.ends_with("=mc=26.4.1,loader=fabric,skin=0,cape=0,card=0,color=0,enabled=true"),
            "{arg}"
        );
        assert!(dir.join("rus-cosmetics.jar").is_file());
        let pack = game.join("resourcepacks").join(PACK_DIR);
        assert!(pack.join("pack.mcmeta").is_file());
        assert!(pack.join("assets/minecraft/font/default.json").is_file());
        assert!(std::fs::read_to_string(game.join("options.txt")).unwrap().contains("file/RusLauncher-Cosmetics"));
    }

    #[test]
    fn jvm_arg_shape() {
        let choice = Choice { skin: 3, cape: 1, card: 2, color: 5, enabled: true };
        let arg = jvm_arg(Path::new("/d/rus-cosmetics.jar"), "1.8.9", GameLoader::Forge, choice);
        assert_eq!(
            arg,
            "-javaagent:/d/rus-cosmetics.jar=mc=1.8.9,loader=forge,skin=3,cape=1,card=2,color=5,enabled=true"
        );
    }

    #[test]
    fn every_loader_has_its_id() {
        use crate::instance::Loader;
        let ids: Vec<&str> = Loader::ALL.iter().map(|l| GameLoader::from(*l).id()).collect();
        assert_eq!(ids, ["vanilla", "fabric", "quilt", "forge", "neoforge", "vanilla"]);
    }

    #[test]
    fn pack_format_by_version() {
        let table = [
            ("1.8.9", 1),
            ("1.10.2", 2),
            ("1.12.2", 3),
            ("1.14.4", 4),
            ("1.16.1", 5),
            ("1.16.5", 6),
            ("1.17.1", 7),
            ("1.18.2", 8),
            ("1.19.2", 9),
            ("1.19.3", 12),
            ("1.19.4", 13),
            ("1.20.1", 15),
            ("1.20.2", 18),
            ("1.20.4", 22),
            ("1.20.6", 32),
            ("1.21.1", 34),
            ("1.21.3", 42),
            ("1.21.4", 46),
            ("1.21.5", 55),
            ("1.21.6", 63),
            ("1.21.8", 64),
            ("1.21.10", 69),
            ("1.21.11", 75),
            ("26.1", 84),
            ("26.1.2", 84),
            ("26.2", 88),
            ("26.3", 97),
            ("26.4.1", 104),
            ("27.1", LATEST_FORMAT),
            ("1.20.1-forge-47.2.0", 15),
        ];
        for (version, format) in table {
            assert_eq!(format_for(version), format, "{version}");
        }
    }
}
