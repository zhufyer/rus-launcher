//! Library and argument rules: `{"action": "allow", "os": {"name": "osx"}}`.

use serde::{Deserialize, Serialize};

/// The machine the game will run on, in Mojang's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Os {
    /// "windows", "osx" or "linux".
    pub name: &'static str,
    /// "x86", "x86_64", "arm64".
    pub arch: &'static str,
    pub version: String,
}

impl Os {
    pub fn current() -> Self {
        let name = if cfg!(windows) {
            "windows"
        } else if cfg!(target_os = "macos") {
            "osx"
        } else {
            "linux"
        };
        let arch = if cfg!(target_arch = "x86") {
            "x86"
        } else if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x86_64"
        };
        Self {
            name,
            arch,
            version: String::new(),
        }
    }

    /// The classpath separator of this OS.
    pub fn classpath_separator(&self) -> &'static str {
        if self.name == "windows" {
            ";"
        } else {
            ":"
        }
    }

    /// The `${arch}` substitution old natives classifiers use: "32" or "64".
    pub fn bits(&self) -> &'static str {
        if self.arch == "x86" {
            "32"
        } else {
            "64"
        }
    }
}

/// Launcher features a rule can ask about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Features {
    pub is_demo_user: bool,
    pub has_custom_resolution: bool,
    pub quick_play_singleplayer: bool,
    pub quick_play_multiplayer: bool,
}

impl Features {
    fn get(&self, name: &str) -> bool {
        match name {
            "is_demo_user" => self.is_demo_user,
            "has_custom_resolution" => self.has_custom_resolution,
            "is_quick_play_singleplayer" => self.quick_play_singleplayer,
            "is_quick_play_multiplayer" => self.quick_play_multiplayer,
            // quick play realms, quick play support: we never claim them
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OsRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rule {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<OsRule>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<std::collections::BTreeMap<String, bool>>,
}

impl Rule {
    fn matches(&self, os: &Os, features: &Features) -> bool {
        if let Some(rule) = &self.os {
            if let Some(name) = &rule.name {
                if name != os.name {
                    return false;
                }
            }
            if let Some(arch) = &rule.arch {
                let same = arch == os.arch || (arch == "x86" && os.arch == "x86");
                if !same {
                    return false;
                }
            }
            if let Some(version) = &rule.version {
                // a regex on the OS version: only ever used to single out old
                // macOS / Windows 10 quirks. Without a version we skip it.
                if os.version.is_empty() || !os.version.contains(version.trim_matches('^')) {
                    return false;
                }
            }
        }
        if let Some(wanted) = &self.features {
            for (name, value) in wanted {
                if features.get(name) != *value {
                    return false;
                }
            }
        }
        true
    }
}

/// Mojang's rule semantics: no rules means allowed; otherwise the last
/// matching rule decides, and nothing matching means disallowed.
pub fn allowed(rules: &[Rule], os: &Os, features: &Features) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allow = false;
    for rule in rules {
        if rule.matches(os, features) {
            allow = rule.action == "allow";
        }
    }
    allow
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(json: &str) -> Vec<Rule> {
        serde_json::from_str(json).unwrap()
    }

    fn os(name: &'static str) -> Os {
        Os {
            name,
            arch: "x86_64",
            version: String::new(),
        }
    }

    #[test]
    fn empty_rules_allow() {
        assert!(allowed(&[], &os("linux"), &Features::default()));
    }

    #[test]
    fn os_specific_allow() {
        let r = rules(r#"[{"action":"allow","os":{"name":"osx"}}]"#);
        assert!(allowed(&r, &os("osx"), &Features::default()));
        assert!(!allowed(&r, &os("windows"), &Features::default()));
    }

    #[test]
    fn allow_then_disallow() {
        let r = rules(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#);
        assert!(allowed(&r, &os("linux"), &Features::default()));
        assert!(!allowed(&r, &os("osx"), &Features::default()));
    }

    #[test]
    fn features() {
        let r = rules(r#"[{"action":"allow","features":{"is_quick_play_multiplayer":true}}]"#);
        assert!(!allowed(&r, &os("linux"), &Features::default()));
        let f = Features {
            quick_play_multiplayer: true,
            ..Default::default()
        };
        assert!(allowed(&r, &os("linux"), &f));
    }

    #[test]
    fn arch_rule() {
        let r = rules(r#"[{"action":"allow","os":{"arch":"x86"}}]"#);
        assert!(!allowed(&r, &os("windows"), &Features::default()));
    }
}
