//! Vanilla progress, on every release from 1.8.9 on.
//!
//! Two systems, kept apart on purpose:
//!
//! * **achievements** (1.8.9–1.11.2): a fixed list of 34 in the game's code,
//!   each with one prerequisite the game enforces. Progress is in
//!   `saves/<world>/stats/<uuid>.json` as `"achievement.<name>": count`, with
//!   no time of earning.
//! * **advancements** (1.12+): JSON definitions inside the client jar
//!   (`assets/minecraft/advancements/` in 1.12, `data/minecraft/advancements/`
//!   in 1.13–1.20.6, `data/minecraft/advancement/` from 1.21), progress in
//!   `saves/<world>/advancements/<uuid>.json` with a timestamp per criterion.
//!   The parent there is only where it is drawn: the game lets a child be
//!   earned first.
//!
//! The definitions and their en_us/fa_ir titles for all releases up to the
//! one this launcher shipped with are bundled (`data/advancements/index.json`,
//! built by `scripts/advancements/`, table in docs/ADVANCEMENTS.md). A newer
//! release is read from its own client jar, so a stable Mojang ships later
//! needs no launcher update. Which releases count at all comes from Mojang's
//! manifest at run time ([`supported`]).

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::Path;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use crate::error::{Error, IoContext, Result};
use crate::mojang::Manifest;
use crate::nbt::Tag;
use crate::versions::GameVersion;

/// The oldest release the P2P card and the badges cover.
pub const FIRST: &str = "1.8.9";
/// The release advancements replaced achievements in.
pub const ADVANCEMENTS_SINCE: &str = "1.12";

const BUNDLED: &str = include_str!("../data/advancements/index.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum System {
    Achievement,
    Advancement,
}

impl System {
    pub fn of(version: &str) -> System {
        if GameVersion::parse(version) < GameVersion::parse(ADVANCEMENTS_SINCE) {
            System::Achievement
        } else {
            System::Advancement
        }
    }
}

/// Every release from [`FIRST`] on, oldest first, as Mojang lists them now.
pub fn supported(manifest: &Manifest) -> Vec<String> {
    let first = GameVersion::parse(FIRST);
    let mut out: Vec<String> =
        manifest.releases().filter(|v| GameVersion::parse(&v.id) >= first).map(|v| v.id.clone()).collect();
    out.sort_by_key(|v| GameVersion::parse(v));
    out
}

/// `true` when `version` is a release the system covers.
pub fn is_supported(version: &str) -> bool {
    GameVersion::parse(version) >= GameVersion::parse(FIRST)
}

/// One advancement or achievement as a release defines it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Def {
    /// `minecraft:story/mine_stone` or `achievement.openInventory`.
    pub id: String,
    pub system: System,
    /// story, nether, end, adventure, husbandry; "achievements" before 1.12.
    pub tab: String,
    pub parent: Option<String>,
    /// task, goal, challenge.
    pub frame: String,
    pub hidden: bool,
    pub title: String,
    pub description: String,
    pub title_fa: Option<String>,
    pub description_fa: Option<String>,
    /// How many requirement groups have to be met.
    pub requirements: usize,
}

impl Def {
    /// The title in the player's language, English when there is none.
    pub fn title_in(&self, persian: bool) -> &str {
        match (&self.title_fa, persian) {
            (Some(fa), true) if !fa.is_empty() => fa,
            _ => &self.title,
        }
    }

    pub fn is_root(&self) -> bool {
        self.parent.is_none()
    }
}

#[derive(Deserialize)]
struct RawIndex {
    releases: Vec<RawRelease>,
    entries: BTreeMap<String, RawEntry>,
}

#[derive(Deserialize)]
struct RawRelease {
    id: String,
    system: System,
}

#[derive(Deserialize, Clone)]
struct RawChange {
    #[serde(default)]
    requirements: usize,
    #[serde(default)]
    parent: Option<String>,
}

#[derive(Deserialize)]
struct RawEntry {
    kind: System,
    tab: String,
    parent: Option<String>,
    frame: String,
    hidden: bool,
    en: (Option<String>, Option<String>),
    fa: (Option<String>, Option<String>),
    requirements: usize,
    #[serde(rename = "in")]
    ranges: Vec<(String, String)>,
    #[serde(default)]
    changes: BTreeMap<String, RawChange>,
}

/// The bundled definitions of every release the launcher knows.
pub struct Catalogue {
    releases: Vec<(String, System)>,
    entries: BTreeMap<String, RawEntry>,
}

impl Catalogue {
    /// The catalogue compiled into the launcher.
    pub fn bundled() -> &'static Catalogue {
        static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
        CATALOGUE.get_or_init(|| {
            Catalogue::parse(BUNDLED).unwrap_or(Catalogue { releases: Vec::new(), entries: BTreeMap::new() })
        })
    }

    fn parse(text: &str) -> Result<Catalogue> {
        let raw: RawIndex = serde_json::from_str(text)?;
        Ok(Catalogue { releases: raw.releases.into_iter().map(|r| (r.id, r.system)).collect(), entries: raw.entries })
    }

    pub fn releases(&self) -> impl Iterator<Item = &str> {
        self.releases.iter().map(|(id, _)| id.as_str())
    }

    pub fn knows(&self, version: &str) -> bool {
        self.position(version).is_some()
    }

    /// The newest release in the catalogue.
    pub fn newest(&self) -> Option<&str> {
        self.releases.last().map(|(id, _)| id.as_str())
    }

    fn position(&self, version: &str) -> Option<usize> {
        self.releases.iter().position(|(id, _)| id == version)
    }

    /// The definitions of `version`, or `None` when the catalogue does not
    /// have that release (read its jar with [`from_jar`] then).
    pub fn for_version(&self, version: &str) -> Option<Vec<Def>> {
        let at = self.position(version)?;
        let mut out = Vec::new();
        for (id, entry) in &self.entries {
            let inside = entry.ranges.iter().any(|(from, to)| {
                matches!((self.position(from), self.position(to)), (Some(a), Some(b)) if a <= at && at <= b)
            });
            if !inside {
                continue;
            }
            // the shape that release had: the newest change at or before it
            let mut parent = entry.parent.clone();
            let mut requirements = entry.requirements;
            if let Some((_, change)) = entry
                .changes
                .iter()
                .filter(|(since, _)| self.position(since).is_some_and(|p| p <= at))
                .max_by_key(|(since, _)| self.position(since))
            {
                parent = change.parent.clone();
                requirements = change.requirements;
            }
            out.push(Def {
                id: id.clone(),
                system: entry.kind,
                tab: entry.tab.clone(),
                parent,
                frame: entry.frame.clone(),
                hidden: entry.hidden,
                title: entry.en.0.clone().unwrap_or_else(|| id.clone()),
                description: entry.en.1.clone().unwrap_or_default(),
                title_fa: entry.fa.0.clone(),
                description_fa: entry.fa.1.clone(),
                requirements: requirements.max(1),
            });
        }
        Some(out)
    }

    /// The definitions in every release of `system`, by id: what a badge
    /// may rely on everywhere.
    pub fn everywhere(&self, system: System) -> Vec<String> {
        let wanted: Vec<usize> =
            self.releases.iter().enumerate().filter(|(_, (_, s))| *s == system).map(|(i, _)| i).collect();
        self.entries
            .iter()
            .filter(|(_, e)| e.kind == system)
            .filter(|(_, e)| {
                wanted.iter().all(|at| {
                    e.ranges.iter().any(|(from, to)| {
                        matches!((self.position(from), self.position(to)), (Some(a), Some(b)) if a <= *at && *at <= b)
                    })
                })
            })
            .map(|(id, _)| id.clone())
            .collect()
    }
}

/// The definitions for `version`: bundled when known, else read from the
/// client jar at `jar`. A release newer than the catalogue and no jar to
/// read falls back to the newest bundled release, which is what it most
/// likely still has.
pub fn definitions(version: &str, jar: Option<&Path>) -> Result<Vec<Def>> {
    let catalogue = Catalogue::bundled();
    if let Some(defs) = catalogue.for_version(version) {
        return Ok(defs);
    }
    if !is_supported(version) {
        return Err(Error::Other(format!("Minecraft {version} is older than {FIRST}; cards start at {FIRST}.")));
    }
    if let Some(jar) = jar.filter(|j| j.is_file()) {
        return from_jar(jar);
    }
    catalogue
        .newest()
        .and_then(|newest| catalogue.for_version(newest))
        .ok_or_else(|| Error::Other("The bundled advancement list is missing.".into()))
}

/// Reads advancement definitions and English/Persian titles straight from
/// a client jar (1.12+). Recipe unlocks and entries without `display`
/// are skipped, as in the bundled catalogue.
pub fn from_jar(jar: &Path) -> Result<Vec<Def>> {
    let file = std::fs::File::open(jar).at(jar)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut lang: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(mut entry) = zip.by_name("assets/minecraft/lang/en_us.json") {
        let mut text = String::new();
        entry.by_ref().take(8 << 20).read_to_string(&mut text).at(jar)?;
        lang = serde_json::from_str(&text).unwrap_or_default();
    }
    let names: Vec<String> = zip.file_names().map(str::to_string).collect();
    let mut out = Vec::new();
    for name in names {
        let Some(path) =
            ["data/minecraft/advancement/", "data/minecraft/advancements/", "assets/minecraft/advancements/"]
                .iter()
                .find_map(|prefix| name.strip_prefix(prefix))
                .and_then(|rest| rest.strip_suffix(".json"))
                .map(str::to_string)
        else {
            continue;
        };
        if path.starts_with("recipes/") {
            continue;
        }
        let mut text = String::new();
        if let Ok(mut entry) = zip.by_name(&name) {
            entry.by_ref().take(1 << 20).read_to_string(&mut text).at(jar)?;
        }
        let Ok(value) = serde_json::from_str::<Value>(&text) else { continue };
        let Some(display) = value.get("display") else { continue };
        let criteria = value["criteria"].as_object().map_or(0, |c| c.len());
        let requirements = value["requirements"].as_array().map_or(criteria, |r| r.len());
        out.push(Def {
            id: format!("minecraft:{path}"),
            system: System::Advancement,
            tab: path.split('/').next().unwrap_or("").to_string(),
            parent: value["parent"].as_str().map(str::to_string),
            frame: display["frame"].as_str().unwrap_or("task").to_string(),
            hidden: display["hidden"].as_bool().unwrap_or(false),
            title: text_of(&display["title"], &lang).unwrap_or_else(|| path.clone()),
            description: text_of(&display["description"], &lang).unwrap_or_default(),
            title_fa: None,
            description_fa: None,
            requirements: requirements.max(1),
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

fn text_of(value: &Value, lang: &BTreeMap<String, String>) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Object(map) => {
            if let Some(key) = map.get("translate").and_then(Value::as_str) {
                return Some(lang.get(key).cloned().unwrap_or_else(|| key.to_string()));
            }
            map.get("text").and_then(Value::as_str).map(str::to_string)
        }
        _ => None,
    }
}

/* ------------------------------------------------------------ worlds */

/// What `level.dat` says about how a world is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, Deserialize)]
pub struct WorldFlags {
    pub hardcore: bool,
    /// `allowCommands`: cheats were switched on when the world was made
    /// or later in the world's settings.
    pub cheats: bool,
    /// The world's game type: 0 survival, 1 creative, 2 adventure, 3 spectator.
    pub game_type: i64,
    /// The single player's own game type, when level.dat keeps one.
    pub player_game_type: Option<i64>,
}

impl WorldFlags {
    pub fn read(level_dat: &Path) -> Result<WorldFlags> {
        let bytes = std::fs::read(level_dat).at(level_dat)?;
        let root = crate::nbt::read_any(&bytes)?;
        let data = root.get("Data").ok_or_else(|| Error::Parse("level.dat has no Data.".into()))?;
        let int = |tag: Option<&Tag>| tag.and_then(Tag::as_i64);
        Ok(WorldFlags {
            hardcore: int(data.get("hardcore")).unwrap_or(0) != 0,
            cheats: int(data.get("allowCommands")).unwrap_or(0) != 0,
            game_type: int(data.get("GameType")).unwrap_or(0),
            player_game_type: int(data.get("Player").and_then(|p| p.get("playerGameType"))),
        })
    }

    /// Survival (or hardcore) without cheats, for both the world and the
    /// player: the only way a badge can be earned.
    pub fn is_fair(&self) -> bool {
        !self.cheats && self.game_type == 0 && self.player_game_type.unwrap_or(0) == 0
    }

    /// Why a world does not count, for the card screen.
    pub fn reason(&self) -> Option<&'static str> {
        if self.cheats {
            Some("cheats are allowed")
        } else if self.game_type == 1 || self.player_game_type == Some(1) {
            Some("creative mode")
        } else if self.game_type == 3 || self.player_game_type == Some(3) {
            Some("spectator mode")
        } else if self.game_type == 2 || self.player_game_type == Some(2) {
            Some("adventure mode")
        } else {
            None
        }
    }
}

/// One earned advancement or achievement as the world's files have it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct Earn {
    pub id: String,
    /// Unix milliseconds of the last criterion, when the files keep it
    /// (advancements do, achievements do not).
    pub at: Option<i64>,
}

/// A world's progress for one player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldProgress {
    pub folder: String,
    pub flags: WorldFlags,
    pub earned: Vec<Earn>,
    /// Ticks played in this world (20 per second).
    pub play_ticks: u64,
    /// SHA-256 of the progress file and level.dat together, for the journal.
    pub source_sha256: String,
    /// The progress file's modification time, unix milliseconds.
    pub source_mtime: i64,
}

/// Reads a world's `level.dat` and the player's progress in it. `uuid` is
/// dashed or plain; `defs` decides which ids count as done for files that
/// do not say so themselves.
pub fn read_world(world: &Path, uuid: &str, system: System, defs: &[Def]) -> Result<WorldProgress> {
    let level = world.join("level.dat");
    let flags = WorldFlags::read(&level)?;
    let dashed = dash(uuid);
    let stats_path = world.join("stats").join(format!("{dashed}.json"));
    let stats: Value = read_json(&stats_path).unwrap_or(Value::Null);
    let mut hasher_input = std::fs::read(&level).unwrap_or_default();
    let (earned, progress_path) = match system {
        System::Achievement => {
            let known: std::collections::HashSet<&str> = defs.iter().map(|d| d.id.as_str()).collect();
            let mut earned: Vec<Earn> = stats
                .as_object()
                .map(|map| {
                    map.iter()
                        .filter(|(k, v)| known.contains(k.as_str()) && achieved(v))
                        .map(|(k, _)| Earn { id: k.clone(), at: None })
                        .collect()
                })
                .unwrap_or_default();
            earned.sort_by(|a, b| a.id.cmp(&b.id));
            (earned, stats_path.clone())
        }
        System::Advancement => {
            let path = world.join("advancements").join(format!("{dashed}.json"));
            let value = read_json(&path).unwrap_or(Value::Null);
            (advancements_done(&value, defs), path)
        }
    };
    hasher_input.extend(std::fs::read(&progress_path).unwrap_or_default());
    let source_mtime = std::fs::metadata(&progress_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    Ok(WorldProgress {
        folder: world.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        flags,
        earned,
        play_ticks: play_ticks(&stats),
        source_sha256: crate::texture_check::sha256_hex(&hasher_input),
        source_mtime,
    })
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 32 << 20 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn achieved(value: &Value) -> bool {
    // a count, or exploreAllBiomes' {"value": n, "progress": [...]}
    value.as_i64().or_else(|| value["value"].as_i64()).unwrap_or(0) > 0
}

/// Done advancements of a 1.12+ progress file with the time of their last
/// criterion. Files that predate `"done"` are judged by the criteria count.
fn advancements_done(value: &Value, defs: &[Def]) -> Vec<Earn> {
    let Some(map) = value.as_object() else { return Vec::new() };
    let by_id: BTreeMap<&str, &Def> = defs.iter().map(|d| (d.id.as_str(), d)).collect();
    let mut out = Vec::new();
    for (id, progress) in map {
        let Some(def) = by_id.get(id.as_str()) else { continue };
        let criteria = progress["criteria"].as_object();
        let count = criteria.map_or(0, |c| c.len());
        let done = progress["done"].as_bool().unwrap_or(count >= def.requirements);
        if !done {
            continue;
        }
        let at = criteria.and_then(|c| c.values().filter_map(|t| t.as_str().and_then(parse_time)).max());
        out.push(Earn { id: id.clone(), at });
    }
    out.sort_by(|a, b| a.at.cmp(&b.at).then(a.id.cmp(&b.id)));
    out
}

/// Ticks played, under each era's stat name.
fn play_ticks(stats: &Value) -> u64 {
    let custom = &stats["stats"]["minecraft:custom"];
    let value = custom["minecraft:play_time"]
        .as_u64()
        .or_else(|| custom["minecraft:play_one_minute"].as_u64())
        .or_else(|| stats["stat.playOneMinute"].as_u64());
    value.unwrap_or(0)
}

fn dash(uuid: &str) -> String {
    match crate::skin::plain_uuid(uuid) {
        Some(p) => format!("{}-{}-{}-{}-{}", &p[0..8], &p[8..12], &p[12..16], &p[16..20], &p[20..32]),
        None => uuid.to_string(),
    }
}

/// "2019-06-01 12:34:56 +0200", the game's criterion time, as unix ms.
pub fn parse_time(text: &str) -> Option<i64> {
    let mut parts = text.split_whitespace();
    let date: Vec<i64> = parts.next()?.split('-').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let time: Vec<i64> = parts.next()?.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let zone = parts.next().unwrap_or("+0000");
    if date.len() != 3 || time.len() != 3 || zone.len() != 5 {
        return None;
    }
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    let zh: i64 = zone.get(1..3)?.parse().ok()?;
    let zm: i64 = zone.get(3..5)?.parse().ok()?;
    let days = days_from_civil(date[0], date[1], date[2]);
    let secs = days * 86_400 + time[0] * 3600 + time[1] * 60 + time[2] - sign * (zh * 3600 + zm * 60);
    Some(secs * 1000)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt;

    #[test]
    fn catalogue_covers_every_release() {
        let c = Catalogue::bundled();
        assert_eq!(c.releases().count(), 68);
        assert_eq!(c.releases().next(), Some("1.8.9"));
        assert_eq!(c.for_version("1.8.9").unwrap().len(), 34);
        assert_eq!(c.for_version("1.12.2").unwrap().len(), 55);
        assert_eq!(c.for_version("1.16.5").unwrap().len(), 80);
        assert_eq!(c.for_version("1.20.1").unwrap().len(), 110);
        assert_eq!(c.for_version("26.4.1").unwrap().len(), 127);
        let old = c.for_version("1.8.9").unwrap();
        let open = old.iter().find(|d| d.id == "achievement.openInventory").unwrap();
        assert!(open.is_root());
        assert_eq!(
            old.iter().find(|d| d.id == "achievement.mineWood").unwrap().parent.as_deref(),
            Some("achievement.openInventory")
        );
        // removed in 1.16, gone after
        assert!(c.for_version("1.15.2").unwrap().iter().any(|d| d.id == "minecraft:husbandry/break_diamond_hoe"));
        assert!(!c.for_version("1.16").unwrap().iter().any(|d| d.id == "minecraft:husbandry/break_diamond_hoe"));
        assert!(c.everywhere(System::Advancement).contains(&"minecraft:story/mine_diamond".to_string()));
        assert_eq!(System::of("1.11.2"), System::Achievement);
        assert_eq!(System::of("26.4.1"), System::Advancement);
        assert!(!is_supported("1.8.8"));
    }

    #[test]
    fn unknown_future_release_falls_back() {
        let defs = definitions("27.1", None).unwrap();
        assert_eq!(defs.len(), 127);
        assert!(definitions("1.7.10", None).is_err());
    }

    #[test]
    fn criterion_time() {
        assert_eq!(parse_time("1970-01-01 00:00:00 +0000"), Some(0));
        assert_eq!(parse_time("2000-03-01 01:00:00 +0100"), Some(951_868_800_000));
        assert_eq!(parse_time("garbage"), None);
    }

    fn level(dir: &Path, cheats: i8, game_type: i32) {
        let root = Tag::Compound(vec![(
            "Data".into(),
            Tag::Compound(vec![
                ("allowCommands".into(), Tag::Byte(cheats)),
                ("GameType".into(), Tag::Int(game_type)),
                ("hardcore".into(), Tag::Byte(1)),
            ]),
        )]);
        std::fs::write(dir.join("level.dat"), nbt::write(&root)).unwrap();
    }

    #[test]
    fn reads_both_systems() {
        let dir = std::env::temp_dir().join(format!("rus-adv-{}", std::process::id()));
        let uuid = "b50ad385-829d-3141-a216-7e7d7539ba7f";
        let old = dir.join("old");
        std::fs::create_dir_all(old.join("stats")).unwrap();
        level(&old, 0, 0);
        std::fs::write(
            old.join("stats").join(format!("{uuid}.json")),
            r#"{"achievement.openInventory":1,"achievement.mineWood":0,"achievement.exploreAllBiomes":{"value":1,"progress":[]},"stat.playOneMinute":72000}"#,
        )
        .unwrap();
        let defs = definitions("1.8.9", None).unwrap();
        let p = read_world(&old, uuid, System::Achievement, &defs).unwrap();
        let ids: Vec<&str> = p.earned.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["achievement.exploreAllBiomes", "achievement.openInventory"]);
        assert_eq!(p.play_ticks, 72000);
        assert!(p.flags.is_fair() && p.flags.hardcore);

        let new = dir.join("new");
        std::fs::create_dir_all(new.join("advancements")).unwrap();
        level(&new, 1, 1);
        std::fs::write(
            new.join("advancements").join(format!("{uuid}.json")),
            r#"{"minecraft:story/mine_stone":{"criteria":{"get_stone":"2024-01-02 03:04:05 +0000"},"done":true},
               "minecraft:story/smelt_iron":{"criteria":{},"done":false},
               "minecraft:recipes/misc/x":{"criteria":{"a":"2024-01-02 03:04:05 +0000"},"done":true},
               "DataVersion":3700}"#,
        )
        .unwrap();
        let defs = definitions("1.20.1", None).unwrap();
        let p = read_world(&new, uuid, System::Advancement, &defs).unwrap();
        assert_eq!(p.earned.len(), 1);
        assert_eq!(p.earned[0].at, parse_time("2024-01-02 03:04:05 +0000"));
        assert_eq!(p.flags.reason(), Some("cheats are allowed"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
