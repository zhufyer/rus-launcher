//! Game versions: ordering ("1.21.10" after "1.21.9", "26.1" after
//! "1.21.11"), families for the New instance grid, and the bundled art each
//! version is shown with.

use std::cmp::Ordering;

/// A release number compared part by part. Snapshots and pre-releases sort
/// just below the release they lead to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameVersion {
    parts: Vec<u32>,
    pre: bool,
}

impl GameVersion {
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        let (numbers, pre) = match text.find(|c: char| c == '-' || c == ' ') {
            Some(i) => (&text[..i], true),
            None => (text, false),
        };
        let parts = numbers
            .split('.')
            .map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>())
            .map(|p| p.parse::<u32>().unwrap_or(0))
            .collect();
        Self { parts, pre }
    }

    fn part(&self, i: usize) -> u32 {
        self.parts.get(i).copied().unwrap_or(0)
    }
}

impl PartialOrd for GameVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for GameVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        let len = self.parts.len().max(other.parts.len());
        for i in 0..len {
            match self.part(i).cmp(&other.part(i)) {
                Ordering::Equal => continue,
                unequal => return unequal,
            }
        }
        // "1.21-pre1" < "1.21"
        other.pre.cmp(&self.pre)
    }
}

/// The family a version is grouped under: "1.21.11" -> "1.21", "26.3" -> "26".
pub fn family_of(version: &str) -> String {
    let parts: Vec<&str> = version.split('.').collect();
    if parts.first() == Some(&"1") && parts.len() >= 2 {
        format!("1.{}", parts[1].split('-').next().unwrap_or(parts[1]))
    } else {
        parts.first().copied().unwrap_or(version).to_string()
    }
}

/// "1.21" -> "1.21.x", "26" -> "26.x".
pub fn family_label(family: &str) -> String {
    format!("{family}.x")
}

/// The art bundled with the launcher: the version it was made for, the drop's
/// name, and the file stem under `posters/` and `icons/`.
pub struct Art {
    pub version: &'static str,
    pub name: &'static str,
    pub file: &'static str,
}

#[rustfmt::skip]
pub const ART: &[Art] = &[
    Art { version: "26.3", name: "Cushion", file: "26.3_cushion" },
    Art { version: "26.2", name: "Sulfur Cube", file: "26.2_sulfur_cube" },
    Art { version: "26.1", name: "Chick", file: "26.1_chick" },
    Art { version: "1.21.11", name: "Nautilus", file: "1.21.11_nautilus" },
    Art { version: "1.21.9", name: "Copper Golem", file: "1.21.9_copper_golem" },
    Art { version: "1.21.6", name: "Happy Ghast", file: "1.21.6_happy_ghast" },
    Art { version: "1.21.5", name: "Firefly Bush", file: "1.21.5_firefly_bush" },
    Art { version: "1.21.4", name: "Creaking", file: "1.21.4_creaking" },
    Art { version: "1.21.2", name: "Bundle", file: "1.21.2_bundle" },
    Art { version: "1.21", name: "Mace", file: "1.21_mace" },
    Art { version: "1.20.5", name: "Wolf Armor", file: "1.20.5_wolf_armor" },
    Art { version: "1.20.3", name: "Decorated Pot", file: "1.20.3_decorated_pot" },
    Art { version: "1.20", name: "Cherry Grove", file: "1.20_cherry_grove" },
    Art { version: "1.19", name: "Warden", file: "1.19_warden" },
    Art { version: "1.18", name: "Lush Caves", file: "1.18_lush_caves" },
    Art { version: "1.17", name: "Axolotl", file: "1.17_axolotl" },
    Art { version: "1.16", name: "Netherite", file: "1.16_netherite" },
    Art { version: "1.15", name: "Bee", file: "1.15_bee" },
    Art { version: "1.14", name: "Fox", file: "1.14_fox" },
    Art { version: "1.13", name: "Dolphin", file: "1.13_dolphin" },
    Art { version: "1.12", name: "Concrete", file: "1.12_concrete" },
    Art { version: "1.11", name: "Shulker Box", file: "1.11_shulker_box" },
    Art { version: "1.10", name: "Polar Bear", file: "1.10_polar_bear" },
    Art { version: "1.9", name: "Elytra", file: "1.9_elytra" },
    Art { version: "1.8", name: "Slime Block", file: "1.8_slime_block" },
    Art { version: "1.7", name: "Stained Glass", file: "1.7_stained_glass" },
];

/// The art for a version: the newest drop at or below it. Versions newer
/// than every drop get the newest art; older ones the oldest.
pub fn art_for(version: &str) -> &'static Art {
    let wanted = GameVersion::parse(version);
    ART.iter()
        .find(|art| GameVersion::parse(art.version) <= wanted)
        .unwrap_or_else(|| &ART[ART.len() - 1])
}

/// The drop's name when this exact version has one ("Cushion"), for titles.
pub fn drop_name(version: &str) -> Option<&'static str> {
    ART.iter().find(|a| a.version == version).map(|a| a.name)
}

/// Sorts version ids newest first.
pub fn sort_newest_first(list: &mut [String]) {
    list.sort_by(|a, b| GameVersion::parse(b).cmp(&GameVersion::parse(a)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordering() {
        let v = GameVersion::parse;
        assert!(v("1.21.10") > v("1.21.9"));
        assert!(v("26.1") > v("1.21.11"));
        assert!(v("1.21") < v("1.21.1"));
        assert!(v("1.21-pre1") < v("1.21"));
        assert!(v("26.4.1") > v("26.4"));
        assert_eq!(v("1.20.0"), v("1.20.0"));
        let mut list = vec!["1.8".to_string(), "26.4.1".into(), "1.21.10".into(), "1.21.9".into()];
        sort_newest_first(&mut list);
        assert_eq!(list, vec!["26.4.1", "1.21.10", "1.21.9", "1.8"]);
    }

    #[test]
    fn families() {
        assert_eq!(family_of("1.21.11"), "1.21");
        assert_eq!(family_of("26.3"), "26");
        assert_eq!(family_of("1.8"), "1.8");
        assert_eq!(family_label("26"), "26.x");
    }

    #[test]
    fn art_lookup() {
        assert_eq!(art_for("26.3").file, "26.3_cushion");
        assert_eq!(art_for("26.4.1").file, "26.3_cushion");
        assert_eq!(art_for("1.21.10").file, "1.21.9_copper_golem");
        assert_eq!(art_for("1.20.1").file, "1.20_cherry_grove");
        assert_eq!(art_for("1.5.2").file, "1.7_stained_glass");
        assert_eq!(drop_name("1.21.4"), Some("Creaking"));
        assert_eq!(drop_name("1.21.3"), None);
    }
}
