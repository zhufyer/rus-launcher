//! An instance: one game folder with its version, loader, content and servers.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::paths::GameRoot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Loader {
    #[default]
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    #[serde(rename = "neoforge")]
    NeoForge,
    /// Horizon: Minecraft Java Edition rewritten in Rust, run through its own
    /// signed launcher. See [`crate::horizon`].
    Horizon,
}

impl Loader {
    pub const ALL: [Loader; 6] = [
        Loader::Vanilla,
        Loader::Fabric,
        Loader::Quilt,
        Loader::Forge,
        Loader::NeoForge,
        Loader::Horizon,
    ];

    /// The Java loaders a version can be created with.
    pub const JAVA: [Loader; 5] = [
        Loader::Vanilla,
        Loader::Fabric,
        Loader::Quilt,
        Loader::Forge,
        Loader::NeoForge,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Loader::Vanilla => "Vanilla",
            Loader::Fabric => "Fabric",
            Loader::Quilt => "Quilt",
            Loader::Forge => "Forge",
            Loader::NeoForge => "NeoForge",
            Loader::Horizon => "Horizon",
        }
    }

    /// Reads "Fabric", "fabric", "NeoForge", "neoforge".
    pub fn parse(text: &str) -> Option<Loader> {
        match text.trim().to_ascii_lowercase().as_str() {
            "vanilla" | "" => Some(Loader::Vanilla),
            "fabric" => Some(Loader::Fabric),
            "quilt" => Some(Loader::Quilt),
            "forge" => Some(Loader::Forge),
            "neoforge" | "neo forge" => Some(Loader::NeoForge),
            "horizon" => Some(Loader::Horizon),
            _ => None,
        }
    }

    /// Modrinth's loader facet, for mods.
    pub fn modrinth(self) -> Option<&'static str> {
        match self {
            Loader::Fabric => Some("fabric"),
            Loader::Quilt => Some("quilt"),
            Loader::Forge => Some("forge"),
            Loader::NeoForge => Some("neoforge"),
            Loader::Vanilla | Loader::Horizon => None,
        }
    }

    pub fn runs_java_mods(self) -> bool {
        self.modrinth().is_some()
    }
}

/// Where the instance came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Origin {
    #[default]
    New,
    Imported {
        #[serde(default)]
        from: String,
    },
    Modpack {
        project: String,
        #[serde(default)]
        version: String,
    },
}

/// The picture on the instance's card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum Cover {
    /// The poster of its Minecraft version.
    #[default]
    Version,
    /// One of the bundled posters, by file stem ("1.21_mace").
    Poster(String),
    /// A PNG/JPEG on disk or on the web.
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Server {
    pub name: String,
    pub address: String,
}

/// Where an installed file came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ContentSource {
    Modrinth,
    /// Pulled in as a required dependency of another project.
    Dependency,
    /// Dropped in by hand, or found in the folder.
    #[default]
    Local,
    /// Part of a modpack.
    Modpack,
}

/// What we know about one installed file, keyed by its path in the instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ContentMeta {
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub version_id: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub source: ContentSource,
    #[serde(default)]
    pub sha1: String,
}

/// A project an older Rus Launcher listed but never downloaded. Kept so the
/// player can install it for real with one click.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Pending {
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: Option<String>,
}

/// The link between a Rus instance and the Horizon launcher's own instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HorizonLink {
    /// The instance name inside Horizon's launcher.
    #[serde(default)]
    pub instance: String,
    /// The Horizon version tag last played, when known.
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    pub id: u64,
    pub name: String,
    /// Folder name under `instances/`.
    pub dir: String,
    pub game_version: String,
    #[serde(default)]
    pub loader: Loader,
    /// A pinned loader version; the newest stable one when empty.
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub origin: Origin,
    #[serde(default)]
    pub cover: Cover,
    #[serde(default)]
    pub created: i64,
    #[serde(default)]
    pub last_played: Option<i64>,
    #[serde(default)]
    pub play_secs: u64,
    /// Memory override in MB; the global setting when `None`.
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub java_path: Option<String>,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub servers: Vec<Server>,
    #[serde(default)]
    pub content: BTreeMap<String, ContentMeta>,
    #[serde(default)]
    pub pending: Vec<Pending>,
    #[serde(default)]
    pub horizon: Option<HorizonLink>,
    /// The version id that was last installed completely (for "Ready to play").
    #[serde(default)]
    pub installed_profile: Option<String>,
}

impl Instance {
    pub fn new(id: u64, name: &str, dir: &str, game_version: &str, loader: Loader) -> Self {
        Self {
            id,
            name: name.to_string(),
            dir: dir.to_string(),
            game_version: game_version.to_string(),
            loader,
            loader_version: None,
            origin: Origin::New,
            cover: Cover::Version,
            created: crate::now(),
            last_played: None,
            play_secs: 0,
            memory_mb: None,
            java_path: None,
            jvm_args: String::new(),
            servers: Vec::new(),
            content: BTreeMap::new(),
            pending: Vec::new(),
            horizon: if loader == Loader::Horizon {
                Some(HorizonLink {
                    instance: name.to_string(),
                    version: None,
                })
            } else {
                None
            },
            installed_profile: None,
        }
    }

    pub fn path(&self, root: &GameRoot) -> PathBuf {
        root.instances().join(&self.dir)
    }

    pub fn is_modded(&self) -> bool {
        self.loader != Loader::Vanilla
    }

    /// "26.3 · Fabric"
    pub fn subtitle(&self) -> String {
        format!("{} · {}", self.game_version, self.loader.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_names_round_trip() {
        for loader in Loader::ALL {
            assert_eq!(Loader::parse(loader.label()), Some(loader));
            let json = serde_json::to_string(&loader).unwrap();
            let back: Loader = serde_json::from_str(&json).unwrap();
            assert_eq!(back, loader);
        }
        assert_eq!(serde_json::to_string(&Loader::NeoForge).unwrap(), "\"neoforge\"");
        assert_eq!(Loader::parse("Rift"), None);
        assert_eq!(Loader::Fabric.modrinth(), Some("fabric"));
        assert!(!Loader::Horizon.runs_java_mods());
    }

    #[test]
    fn instance_serde_defaults() {
        let i: Instance = serde_json::from_str(
            r#"{"id": 3, "name": "A", "dir": "A", "game_version": "1.21.4"}"#,
        )
        .unwrap();
        assert_eq!(i.loader, Loader::Vanilla);
        assert_eq!(i.cover, Cover::Version);
        assert!(i.content.is_empty());
        let h = Instance::new(1, "H", "H", "26.4.1", Loader::Horizon);
        assert_eq!(h.horizon.as_ref().map(|l| l.instance.as_str()), Some("H"));
        assert_eq!(h.subtitle(), "26.4.1 · Horizon");
    }

    #[test]
    fn cover_serde() {
        let c = Cover::Poster("1.21_mace".into());
        let s = serde_json::to_string(&c).unwrap();
        assert_eq!(s, r#"{"kind":"poster","value":"1.21_mace"}"#);
        assert_eq!(serde_json::from_str::<Cover>(&s).unwrap(), c);
    }
}
