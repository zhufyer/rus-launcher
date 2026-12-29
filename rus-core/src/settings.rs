//! Launcher settings, saved inside `state.json`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SkinSource {
    /// A PNG on this computer.
    #[default]
    Local,
    /// The skin of a real Minecraft account, looked up by name.
    Microsoft,
    TLauncher,
    #[serde(rename = "elyby")]
    ElyBy,
}

impl SkinSource {
    pub const ALL: [SkinSource; 4] =
        [SkinSource::Local, SkinSource::Microsoft, SkinSource::TLauncher, SkinSource::ElyBy];

    pub fn label(self) -> &'static str {
        match self {
            SkinSource::Local => "Local file",
            SkinSource::Microsoft => "Microsoft",
            SkinSource::TLauncher => "TLauncher",
            SkinSource::ElyBy => "Ely.by",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            SkinSource::Local => "A PNG on this PC",
            SkinSource::Microsoft => "Your Minecraft name",
            SkinSource::TLauncher => "TLauncher nickname",
            SkinSource::ElyBy => "Ely.by nickname",
        }
    }

    pub fn parse(text: &str) -> SkinSource {
        match text {
            "microsoft" => SkinSource::Microsoft,
            "tlauncher" => SkinSource::TLauncher,
            "elyby" => SkinSource::ElyBy,
            _ => SkinSource::Local,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SkinSettings {
    #[serde(default)]
    pub source: SkinSource,
    /// The nickname typed for the online sources.
    #[serde(default)]
    pub nickname: String,
    /// Where the confirmed skin came from, to fetch it again on start.
    #[serde(default)]
    pub url: String,
    /// "classic" or "slim".
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub local_path: String,
    /// The name the player plays as.
    #[serde(default)]
    pub account: Option<String>,
    /// The cape PNG picked under Settings > Skin, worn by offline and
    /// TLauncher accounts. Empty: none of their own.
    #[serde(default)]
    pub cape_path: String,
    /// The cape the last nickname lookup found (TLauncher, Ely.by or
    /// Mojang), fetched again on start when no own cape is picked.
    #[serde(default)]
    pub cape_url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LibraryView {
    #[default]
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    #[default]
    LastPlayed,
    Name,
    Version,
    Created,
}

impl LibrarySort {
    pub const ALL: [LibrarySort; 4] =
        [LibrarySort::LastPlayed, LibrarySort::Name, LibrarySort::Version, LibrarySort::Created];
    pub fn label(self) -> &'static str {
        match self {
            LibrarySort::LastPlayed => "Last played",
            LibrarySort::Name => "Name",
            LibrarySort::Version => "Game version",
            LibrarySort::Created => "Recently added",
        }
    }
}

fn default_memory() -> u32 {
    4096
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_memory")]
    pub memory_mb: u32,
    /// Where versions, libraries, assets and instances live. Empty: the data dir.
    #[serde(default)]
    pub game_root: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub skin: SkinSettings,
    #[serde(default = "yes")]
    pub close_on_play: bool,
    #[serde(default = "yes")]
    pub java_auto: bool,
    /// Extra JVM arguments for every instance.
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default = "yes")]
    pub check_updates: bool,
    /// The launcher release the player said "later" to.
    #[serde(default)]
    pub skip_version: String,
    #[serde(default)]
    pub library_view: LibraryView,
    #[serde(default)]
    pub library_sort: LibrarySort,
    /// Download threads for libraries and assets.
    #[serde(default)]
    pub download_threads: Option<u8>,
    /// Shown once: the Horizon introduction on Home.
    #[serde(default)]
    pub horizon_intro_seen: bool,
    /// The Zhufyer Play logo for a moment when the launcher opens (Settings > Launcher).
    #[serde(default = "yes")]
    pub show_startup_logo: bool,
    /// The Azure application (client) ID for Microsoft sign-in. Empty by
    /// default: see docs/ACCOUNTS.md. `RUS_MS_CLIENT_ID` overrides it.
    #[serde(default)]
    pub ms_client_id: String,
    /// Rus Cosmetics: the pack skin, cape, card and frame colour other Rus
    /// players see. Older settings get it switched on with nothing picked.
    #[serde(default)]
    pub cosmetics: crate::cosmetics::Choice,
    /// The player's own skin/cape/card (Settings > Cosmetics > My own): share it,
    /// and show other players' own looks. Both on by default.
    #[serde(default)]
    pub share: crate::share::Switches,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            memory_mb: default_memory(),
            game_root: String::new(),
            language: "English".into(),
            skin: SkinSettings::default(),
            close_on_play: true,
            java_auto: true,
            jvm_args: String::new(),
            check_updates: true,
            skip_version: String::new(),
            library_view: LibraryView::Grid,
            library_sort: LibrarySort::LastPlayed,
            download_threads: None,
            horizon_intro_seen: false,
            show_startup_logo: true,
            ms_client_id: String::new(),
            cosmetics: crate::cosmetics::Choice::default(),
            share: crate::share::Switches::default(),
        }
    }
}

impl Settings {
    pub fn threads(&self) -> usize {
        self.download_threads.map_or(8, |n| n.clamp(1, 16) as usize)
    }
}

/// Splits a line of JVM arguments the way a shell would, honouring quotes.
pub fn split_args(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => current.push(c),
            (None, '"') | (None, '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            (None, c) => {
                current.push(c);
                started = true;
            }
        }
    }
    if started || !current.is_empty() {
        out.push(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_a_shell() {
        assert_eq!(split_args("-Xss2M  -Dfoo=\"a b\" 'c d'"), vec!["-Xss2M", "-Dfoo=a b", "c d"]);
        assert!(split_args("   ").is_empty());
        assert_eq!(split_args("\"\""), vec![""]);
    }

    #[test]
    fn defaults_fill_missing_fields() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.memory_mb, 4096);
        assert!(s.close_on_play);
        assert!(s.java_auto);
        assert!(s.show_startup_logo, "settings from 0.5.2 and older keep the startup logo on");
        assert!(Settings::default().show_startup_logo);
        assert_eq!(s.threads(), 8);
        assert_eq!(SkinSource::parse("elyby"), SkinSource::ElyBy);
        assert!(s.skin.cape_path.is_empty() && s.ms_client_id.is_empty(), "0.5.4 settings have no cape");
        assert!(s.cosmetics.enabled && s.cosmetics.skin == 0, "0.5.4 settings get cosmetics on, nothing picked");
    }
}
