//! Everything the launcher remembers between sessions: instances, pins, the
//! selected instance and settings, in `state.json` inside the data dir.
//!
//! Format 2 is plain serde. Format 1 (Rus Launcher 0.4.x) is read once and
//! converted: instances, servers, pins and settings carry over; the mods the
//! old build only listed (it never downloaded them) become "pending" rows the
//! player can install for real.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::accounts::Accounts;
use crate::error::{Error, IoContext, Result};
use crate::instance::{Cover, Instance, Loader, Origin, Pending, Server};
use crate::paths::{self, GameRoot};
use crate::settings::{Settings, SkinSettings, SkinSource};

pub const FORMAT: u32 = 2;
pub const PIN_MAX: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub format: u32,
    #[serde(default)]
    pub instances: Vec<Instance>,
    #[serde(default)]
    pub selected: Option<u64>,
    #[serde(default)]
    pub pins: Vec<u64>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default = "one")]
    pub next_id: u64,
    /// Set when this state was converted from an older launcher.
    #[serde(default)]
    pub migrated_from: Option<u32>,
    /// Who plays. Tokens are not in here; see [`crate::accounts`].
    #[serde(default)]
    pub accounts: Accounts,
}

fn one() -> u64 {
    1
}

impl Default for State {
    fn default() -> Self {
        Self {
            format: FORMAT,
            instances: Vec::new(),
            selected: None,
            pins: Vec::new(),
            settings: Settings::default(),
            next_id: 1,
            migrated_from: None,
            accounts: Accounts::default(),
        }
    }
}

impl State {
    pub fn file(data_dir: &Path) -> PathBuf {
        data_dir.join("state.json")
    }

    /// Reads `state.json`, converting an old one. A missing file is a fresh
    /// start; a damaged one is kept aside as `state.broken.json`.
    pub fn load(data_dir: &Path) -> State {
        let path = Self::file(data_dir);
        let Ok(text) = std::fs::read_to_string(&path) else {
            let mut state = State::default();
            state.repair();
            return state;
        };
        match Self::parse(&text) {
            Ok(state) => state,
            Err(_) => {
                let _ = std::fs::rename(&path, data_dir.join("state.broken.json"));
                let mut state = State::default();
                state.repair();
                state
            }
        }
    }

    pub fn parse(text: &str) -> Result<State> {
        let value: Value = serde_json::from_str(text)?;
        let format = value.get("format").and_then(Value::as_u64).unwrap_or(1);
        let mut state = if format >= 2 { serde_json::from_value::<State>(value)? } else { migrate_v1(&value)? };
        state.repair();
        Ok(state)
    }

    pub fn save(&self, data_dir: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        let path = Self::file(data_dir);
        paths::write_atomic(&path, &bytes).at(&path)
    }

    /// Fixes references that point nowhere after edits or a bad file.
    pub fn repair(&mut self) {
        let ids: Vec<u64> = self.instances.iter().map(|i| i.id).collect();
        self.pins.retain(|id| ids.contains(id));
        self.pins.dedup();
        self.pins.truncate(PIN_MAX);
        if self.selected.is_none_or(|id| !ids.contains(&id)) {
            self.selected = ids.first().copied();
        }
        let max = ids.iter().copied().max().unwrap_or(0);
        if self.next_id <= max {
            self.next_id = max + 1;
        }
        self.format = FORMAT;
        let fallback = self.player_name();
        self.accounts.ensure(&fallback);
    }

    /// The single player name 0.5.0 and older kept, which becomes the first
    /// offline account.
    fn player_name(&self) -> String {
        let skin = &self.settings.skin;
        skin.account.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
            if skin.nickname.trim().is_empty() {
                "Player".into()
            } else {
                skin.nickname.clone()
            }
        })
    }

    /// Where the shared game files live.
    pub fn game_root(&self, data_dir: &Path) -> GameRoot {
        if self.settings.game_root.trim().is_empty() {
            GameRoot::new(data_dir)
        } else {
            GameRoot::new(paths::expand(&self.settings.game_root))
        }
    }

    pub fn instance(&self, id: u64) -> Option<&Instance> {
        self.instances.iter().find(|i| i.id == id)
    }

    pub fn instance_mut(&mut self, id: u64) -> Option<&mut Instance> {
        self.instances.iter_mut().find(|i| i.id == id)
    }

    pub fn selected(&self) -> Option<&Instance> {
        self.selected.and_then(|id| self.instance(id))
    }

    pub fn is_pinned(&self, id: u64) -> bool {
        self.pins.contains(&id)
    }

    /// Pins or unpins. Returns false when the pin limit stopped it.
    pub fn toggle_pin(&mut self, id: u64) -> bool {
        if let Some(pos) = self.pins.iter().position(|p| *p == id) {
            self.pins.remove(pos);
            return true;
        }
        if self.pins.len() >= PIN_MAX {
            return false;
        }
        self.pins.push(id);
        true
    }

    /// A name no other instance has: "Survival", "Survival 2", ...
    pub fn unique_name(&self, wanted: &str) -> String {
        let base = if wanted.trim().is_empty() { "Instance" } else { wanted.trim() };
        let taken = |n: &str| self.instances.iter().any(|i| i.name.eq_ignore_ascii_case(n));
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|n| format!("{base} {n}")).find(|n| !taken(n)).unwrap_or_else(|| base.to_string())
    }

    /// Adds an instance and creates its folder. Returns its id.
    pub fn create(&mut self, root: &GameRoot, name: &str, game_version: &str, loader: Loader) -> Result<u64> {
        let name = self.unique_name(name);
        let folder = paths::unique_child(&root.instances(), &paths::safe_dir_name(&name));
        std::fs::create_dir_all(&folder).at(&folder)?;
        let dir = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| Error::Other("Could not name the instance folder.".into()))?;
        let id = self.next_id;
        self.next_id += 1;
        self.instances.push(Instance::new(id, &name, &dir, game_version, loader));
        if self.selected.is_none() {
            self.selected = Some(id);
        }
        Ok(id)
    }

    /// Copies an instance, folder and all. Returns the copy's id.
    pub fn duplicate(&mut self, root: &GameRoot, id: u64) -> Result<u64> {
        let source = self.instance(id).cloned().ok_or_else(|| Error::Other("That instance is gone.".into()))?;
        let name = self.unique_name(&format!("{} copy", source.name));
        let folder = paths::unique_child(&root.instances(), &paths::safe_dir_name(&name));
        copy_dir(&source.path(root), &folder)?;
        let new_id = self.next_id;
        self.next_id += 1;
        let mut copy = source;
        copy.id = new_id;
        copy.name = name.clone();
        copy.dir = folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(name.clone());
        copy.created = crate::now();
        copy.last_played = None;
        copy.play_secs = 0;
        if let Some(link) = copy.horizon.as_mut() {
            link.instance = name;
        }
        self.instances.push(copy);
        Ok(new_id)
    }

    /// Removes an instance and deletes its folder.
    pub fn delete(&mut self, root: &GameRoot, id: u64) -> Result<Instance> {
        let pos = self
            .instances
            .iter()
            .position(|i| i.id == id)
            .ok_or_else(|| Error::Other("That instance is gone.".into()))?;
        let folder = self.instances[pos].path(root);
        if folder.exists() {
            std::fs::remove_dir_all(&folder).at(&folder)?;
        }
        let removed = self.instances.remove(pos);
        self.repair();
        Ok(removed)
    }

    pub fn rename(&mut self, id: u64, name: &str) -> bool {
        let wanted = name.trim();
        if wanted.is_empty() {
            return false;
        }
        let taken = self.instances.iter().any(|i| i.id != id && i.name.eq_ignore_ascii_case(wanted));
        if taken {
            return false;
        }
        match self.instance_mut(id) {
            Some(instance) => {
                instance.name = wanted.to_string();
                true
            }
            None => false,
        }
    }
}

/// Copies a folder tree. Used by duplicate and import.
pub fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).at(to)?;
    let Ok(entries) = std::fs::read_dir(from) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let dest = to.join(entry.file_name());
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            copy_dir(&path, &dest)?;
        } else if kind.is_file() {
            std::fs::copy(&path, &dest).at(&path)?;
        }
    }
    Ok(())
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

/// Rus Launcher 0.4.x state -> format 2.
fn migrate_v1(value: &Value) -> Result<State> {
    let mut state = State { migrated_from: Some(1), ..State::default() };
    let items = value.get("instances").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut used_dirs: Vec<String> = Vec::new();
    for item in &items {
        let id = item.get("id").and_then(Value::as_u64).unwrap_or(0);
        let name = text(item, "name").unwrap_or_else(|| "Instance".into());
        let version = text(item, "version").unwrap_or_else(|| "26.3".into());
        let loader = text(item, "loader").and_then(|l| Loader::parse(&l)).unwrap_or_default();
        let mut dir = paths::safe_dir_name(&name);
        let mut n = 2;
        while used_dirs.contains(&dir) {
            dir = format!("{} ({n})", paths::safe_dir_name(&name));
            n += 1;
        }
        used_dirs.push(dir.clone());
        let mut instance = Instance::new(id, &name, &dir, &version, loader);
        if text(item, "source").as_deref() == Some("import") {
            instance.origin = Origin::Imported { from: String::new() };
        }
        instance.cover = match text(item, "image") {
            Some(image) if image.starts_with("posters/") => Cover::Poster(
                image.trim_start_matches("posters/").trim_end_matches(".jpg").trim_end_matches(".png").to_string(),
            ),
            Some(image) if !image.is_empty() => Cover::Custom(image),
            _ => Cover::Version,
        };
        instance.created = 0;
        for (key, kind) in [("mods", "mod"), ("resourcepacks", "resourcepack"), ("shaderpacks", "shader")] {
            for entry in item.get(key).and_then(Value::as_array).cloned().unwrap_or_default() {
                let pending = match entry.as_str() {
                    Some(name) => Pending { kind: kind.into(), title: name.to_string(), ..Pending::default() },
                    None => Pending {
                        kind: kind.into(),
                        title: text(&entry, "name").unwrap_or_else(|| "Item".into()),
                        slug: text(&entry, "slug"),
                        description: text(&entry, "description").unwrap_or_default(),
                        icon_url: text(&entry, "icon"),
                    },
                };
                instance.pending.push(pending);
            }
        }
        for server in item.get("servers").and_then(Value::as_array).cloned().unwrap_or_default() {
            if let (Some(name), Some(address)) = (text(&server, "name"), text(&server, "address")) {
                instance.servers.push(Server { name, address });
            }
        }
        state.instances.push(instance);
    }
    state.selected = value.get("current").and_then(Value::as_u64);
    state.pins = value
        .get("pins")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    if let Some(s) = value.get("settings") {
        // 0.4 stored whole gigabytes
        if let Some(gb) = s.get("memory").and_then(Value::as_u64) {
            state.settings.memory_mb = (gb.clamp(1, 64) * 1024) as u32;
        }
        if let Some(language) = text(s, "language") {
            state.settings.language = language;
        }
        state.settings.close_on_play = s.get("close_on_play").and_then(Value::as_bool).unwrap_or(true);
        state.settings.skip_version = text(s, "skip_version").unwrap_or_default();
        state.settings.skin = SkinSettings {
            source: SkinSource::parse(&text(s, "skin").unwrap_or_default()),
            nickname: text(s, "skin_name").unwrap_or_default(),
            url: text(s, "skin_url").unwrap_or_default(),
            model: text(s, "skin_model").unwrap_or_default(),
            uuid: text(s, "skin_uuid").unwrap_or_default(),
            local_path: text(s, "skin_local").unwrap_or_default(),
            account: text(s, "account"),
            ..SkinSettings::default()
        };
        // "directory" in 0.4 was a label only; nothing was ever written there,
        // so the game root stays in the data dir.
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: &str = r#"{
      "current": 2, "pins": [1, 9],
      "installed": [true, false],
      "settings": {"memory": 6, "directory": "~/Games/Rus", "language": "English", "skin": "tlauncher",
                   "skin_name": "Notch", "skin_url": "https://x/s.png", "skin_model": "classic",
                   "skin_uuid": "u", "skin_local": "", "account": "Notch", "close_on_play": false, "skip_version": "v0.4.4"},
      "instances": [
        {"id": 1, "name": "Survival", "version": "26.3", "loader": "Fabric", "source": "new", "image": "posters/1.21_mace.jpg",
         "mods": [{"name": "Sodium", "slug": "sodium", "description": "Fast", "icon": null, "enabled": true, "source": "modrinth"}, "JEI"],
         "resourcepacks": [], "shaderpacks": [],
         "servers": [{"name": "Hypixel", "address": "mc.hypixel.net", "enabled": true}]},
        {"id": 2, "name": "Legacy", "version": "1.14", "loader": "NeoForge", "source": "import", "image": null,
         "mods": [], "resourcepacks": [], "shaderpacks": [], "servers": []}
      ]
    }"#;

    #[test]
    fn migrates_v1() {
        let state = State::parse(V1).unwrap();
        assert_eq!(state.format, FORMAT);
        assert_eq!(state.migrated_from, Some(1));
        assert_eq!(state.instances.len(), 2);
        let survival = &state.instances[0];
        assert_eq!(survival.loader, Loader::Fabric);
        assert_eq!(survival.cover, Cover::Poster("1.21_mace".into()));
        assert_eq!(survival.pending.len(), 2);
        assert_eq!(survival.pending[0].slug.as_deref(), Some("sodium"));
        assert_eq!(survival.servers[0].address, "mc.hypixel.net");
        assert_eq!(state.instances[1].loader, Loader::NeoForge);
        assert!(matches!(state.instances[1].origin, Origin::Imported { .. }));
        assert_eq!(state.selected, Some(2));
        assert_eq!(state.pins, vec![1], "a pin to a missing instance is dropped");
        assert_eq!(state.settings.memory_mb, 6144);
        assert!(!state.settings.close_on_play);
        assert_eq!(state.settings.skin.source, SkinSource::TLauncher);
        assert_eq!(state.next_id, 3);
        // the old single player name becomes the first, active, offline account
        let active = state.accounts.active().unwrap();
        assert_eq!(active.name, "Notch");
        assert_eq!(active.kind, crate::accounts::AccountKind::Offline);
        assert_eq!(state.accounts.list.len(), 1);
    }

    #[test]
    fn round_trips_v2() {
        let state = State::parse(V1).unwrap();
        let text = serde_json::to_string(&state).unwrap();
        let back = State::parse(&text).unwrap();
        assert_eq!(back, state);
    }

    #[test]
    fn create_duplicate_delete() {
        let dir = std::env::temp_dir().join(format!("rus-state-{}", std::process::id()));
        let root = GameRoot::new(&dir);
        let mut state = State::default();
        let a = state.create(&root, "Survival", "1.21.4", Loader::Fabric).unwrap();
        let b = state.create(&root, "survival", "1.21.4", Loader::Vanilla).unwrap();
        assert_eq!(state.instance(b).unwrap().name, "survival 2");
        assert_eq!(state.selected, Some(a));
        std::fs::write(state.instance(a).unwrap().path(&root).join("options.txt"), b"x").unwrap();
        let c = state.duplicate(&root, a).unwrap();
        let copy = state.instance(c).unwrap();
        assert_eq!(copy.name, "Survival copy");
        assert!(copy.path(&root).join("options.txt").is_file());
        assert!(state.toggle_pin(c));
        state.delete(&root, c).unwrap();
        assert!(state.pins.is_empty());
        assert!(!dir.join("instances/Survival copy").exists());
        assert!(!state.rename(a, "survival 2"));
        assert!(state.rename(a, "Main"));
        state.repair();
        state.save(&dir).unwrap();
        assert_eq!(State::load(&dir), state);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pins_are_capped() {
        let mut state = State::default();
        for id in 1..=6 {
            state.instances.push(Instance::new(id, &format!("i{id}"), &format!("i{id}"), "1.21", Loader::Vanilla));
        }
        for id in 1..=5 {
            assert!(state.toggle_pin(id));
        }
        assert!(!state.toggle_pin(6));
        assert!(state.toggle_pin(1));
        assert!(state.toggle_pin(6));
    }

    #[test]
    fn broken_file_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("rus-state-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("state.json"), b"{nope").unwrap();
        let state = State::load(&dir);
        assert!(state.instances.is_empty());
        assert!(dir.join("state.broken.json").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
