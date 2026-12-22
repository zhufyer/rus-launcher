//! A version JSON, as Mojang and the loaders (Fabric, Quilt, Forge, NeoForge)
//! write it, and everything we compute from it: the merged profile, the
//! classpath, natives, and the argument lists.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::rules::{allowed, Features, Os, Rule};
use crate::error::{Error, IoContext, Result};
use crate::http::Download;

pub const LIBRARIES_URL: &str = "https://libraries.minecraft.net/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Artifact {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct LibraryDownloads {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<Artifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classifiers: Option<BTreeMap<String, Artifact>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Library {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<LibraryDownloads>,
    /// Maven repository base (Fabric, Quilt, legacy Forge).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub natives: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extract: Option<Extract>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    /// Legacy Forge: `clientreq: false` libraries are server-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clientreq: Option<bool>,
}

/// One argument: a plain string, or a value guarded by rules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Ruled { rules: Vec<Rule>, value: ArgValue },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum ArgValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Argument>,
    #[serde(default)]
    pub jvm: Vec<Argument>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AssetIndexRef {
    pub id: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default, rename = "totalSize")]
    pub total_size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JavaVersion {
    #[serde(default)]
    pub component: Option<String>,
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoggingFile {
    pub id: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoggingClient {
    pub argument: String,
    pub file: LoggingFile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Logging {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct VersionJson {
    pub id: String,
    #[serde(default, rename = "inheritsFrom", skip_serializing_if = "Option::is_none")]
    pub inherits_from: Option<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, rename = "mainClass")]
    pub main_class: String,
    #[serde(default, rename = "minecraftArguments", skip_serializing_if = "Option::is_none")]
    pub minecraft_arguments: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Arguments>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default, rename = "assetIndex", skip_serializing_if = "Option::is_none")]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<BTreeMap<String, Artifact>>,
    #[serde(default, rename = "javaVersion", skip_serializing_if = "Option::is_none")]
    pub java_version: Option<JavaVersion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logging: Option<Logging>,
    #[serde(default, rename = "releaseTime", skip_serializing_if = "Option::is_none")]
    pub release_time: Option<String>,
    /// Old Forge profiles name the jar of another version to run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jar: Option<String>,
}

/// A library resolved for this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLibrary {
    pub path: PathBuf,
    /// `None` when there is nowhere to fetch it from (Forge writes those itself).
    pub download: Option<Download>,
    /// A natives jar to unpack rather than put on the classpath.
    pub native: bool,
    pub exclude: Vec<String>,
}

/// `group:artifact:version[:classifier][@ext]` as a repository path.
pub fn maven_path(name: &str) -> Option<String> {
    let (coords, ext) = match name.split_once('@') {
        Some((coords, ext)) => (coords, ext),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coords.split(':').collect();
    if parts.len() < 3 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let file = match parts.get(3) {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Some(format!("{group}/{artifact}/{version}/{file}"))
}

/// `group:artifact[:classifier]`: two libraries with the same key are one
/// library at two versions, and the first one wins.
fn library_key(name: &str) -> String {
    let coords = name.split('@').next().unwrap_or(name);
    let parts: Vec<&str> = coords.split(':').collect();
    match parts.len() {
        0..=2 => coords.to_string(),
        3 => format!("{}:{}", parts[0], parts[1]),
        _ => format!("{}:{}:{}", parts[0], parts[1], parts[3..].join(":")),
    }
}

impl VersionJson {
    pub fn read(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).at(path)?;
        serde_json::from_slice(&bytes)
            .map_err(|e| Error::Parse(format!("{} could not be read ({e}).", path.display())))
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self)?;
        crate::paths::write_atomic(path, &bytes).at(path)
    }

    /// The Java major this version asks for (8 for anything that does not say).
    pub fn java_major(&self) -> u32 {
        self.java_version.as_ref().map_or(8, |j| j.major_version)
    }

    pub fn java_component(&self) -> Option<String> {
        self.java_version.as_ref().and_then(|j| j.component.clone())
    }

    /// The asset index name ("legacy", "pre-1.6", "26", ...).
    pub fn assets_id(&self) -> String {
        self.asset_index
            .as_ref()
            .map(|a| a.id.clone())
            .or_else(|| self.assets.clone())
            .unwrap_or_else(|| "legacy".to_string())
    }

    /// Lays a loader profile (`self`, the child) over the version it inherits
    /// from. Child libraries come first so they win the classpath; argument
    /// lists are appended; scalar fields fall back to the parent.
    pub fn merged_over(self, parent: VersionJson) -> VersionJson {
        let mut libraries = self.libraries;
        libraries.extend(parent.libraries);
        let arguments = match (self.arguments, parent.arguments) {
            (Some(child), Some(mut base)) => {
                base.game.extend(child.game);
                base.jvm.extend(child.jvm);
                Some(base)
            }
            (child, base) => child.or(base),
        };
        let kept_id = self.id;
        VersionJson {
            id: kept_id,
            inherits_from: parent.inherits_from,
            kind: self.kind.or(parent.kind),
            main_class: if self.main_class.is_empty() {
                parent.main_class
            } else {
                self.main_class
            },
            minecraft_arguments: self.minecraft_arguments.or(parent.minecraft_arguments),
            arguments,
            libraries,
            asset_index: self.asset_index.or(parent.asset_index),
            assets: self.assets.or(parent.assets),
            downloads: self.downloads.or(parent.downloads),
            java_version: self.java_version.or(parent.java_version),
            logging: self.logging.or(parent.logging),
            release_time: self.release_time.or(parent.release_time),
            jar: self.jar.or(parent.jar),
        }
    }

    /// The libraries this machine needs, deduplicated, in classpath order.
    pub fn resolve_libraries(&self, libraries_dir: &Path, os: &Os, features: &Features) -> Vec<ResolvedLibrary> {
        let mut seen: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        for lib in &self.libraries {
            if !allowed(&lib.rules, os, features) {
                continue;
            }
            if lib.clientreq == Some(false) {
                continue;
            }
            // natives first: an old-style library can carry both
            if let Some(natives) = &lib.natives {
                if let Some(classifier) = natives.get(os.name) {
                    let classifier = classifier.replace("${arch}", os.bits());
                    let key = format!("{}:{}", library_key(&lib.name), classifier);
                    if seen.insert(key) {
                        let artifact = lib
                            .downloads
                            .as_ref()
                            .and_then(|d| d.classifiers.as_ref())
                            .and_then(|c| c.get(&classifier))
                            .cloned();
                        let fallback_name = format!("{}:{}", lib.name, classifier);
                        if let Some(resolved) =
                            resolve_one(lib, artifact.as_ref(), &fallback_name, libraries_dir)
                        {
                            out.push(ResolvedLibrary {
                                native: true,
                                exclude: lib.extract.as_ref().map(|e| e.exclude.clone()).unwrap_or_default(),
                                ..resolved
                            });
                        }
                    }
                }
                // a natives-only entry has no main artifact
                let has_main = lib
                    .downloads
                    .as_ref()
                    .is_some_and(|d| d.artifact.is_some());
                if !has_main {
                    continue;
                }
            }
            if !seen.insert(library_key(&lib.name)) {
                continue;
            }
            let artifact = lib.downloads.as_ref().and_then(|d| d.artifact.clone());
            if let Some(resolved) = resolve_one(lib, artifact.as_ref(), &lib.name, libraries_dir) {
                out.push(resolved);
            }
        }
        out
    }

    /// The client jar to run: our own version folder, or the one an old Forge
    /// profile names, or the version we inherit from.
    pub fn client_jar_id(&self) -> String {
        self.jar
            .clone()
            .or_else(|| self.inherits_from.clone())
            .unwrap_or_else(|| self.id.clone())
    }

    /// JVM arguments with `${...}` filled in. Versions from before 1.13 have
    /// none of their own, so they get the classic set.
    pub fn jvm_arguments(&self, os: &Os, features: &Features, vars: &HashMap<&str, String>) -> Vec<String> {
        match &self.arguments {
            Some(args) if !args.jvm.is_empty() => flatten(&args.jvm, os, features, vars),
            _ => {
                let mut out = Vec::new();
                if os.name == "osx" {
                    out.push("-XstartOnFirstThread".to_string());
                }
                if os.name == "windows" {
                    out.push(
                        "-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump"
                            .to_string(),
                    );
                }
                out.push(substitute("-Djava.library.path=${natives_directory}", vars));
                out.push("-cp".to_string());
                out.push(substitute("${classpath}", vars));
                out
            }
        }
    }

    pub fn game_arguments(&self, os: &Os, features: &Features, vars: &HashMap<&str, String>) -> Vec<String> {
        if let Some(args) = &self.arguments {
            if !args.game.is_empty() {
                return flatten(&args.game, os, features, vars);
            }
        }
        match &self.minecraft_arguments {
            Some(line) => line
                .split_whitespace()
                .map(|part| substitute(part, vars))
                .collect(),
            None => Vec::new(),
        }
    }
}

fn resolve_one(lib: &Library, artifact: Option<&Artifact>, name: &str, libraries_dir: &Path) -> Option<ResolvedLibrary> {
    let rel = artifact
        .and_then(|a| a.path.clone())
        .or_else(|| maven_path(name))?;
    let path = libraries_dir.join(&rel);
    let (url, sha1, size) = match artifact {
        Some(a) => (a.url.clone().unwrap_or_default(), a.sha1.clone(), a.size),
        None => {
            let base = lib.url.clone().unwrap_or_else(|| LIBRARIES_URL.to_string());
            let base = if base.ends_with('/') { base } else { format!("{base}/") };
            (format!("{base}{rel}"), lib.sha1.clone(), lib.size)
        }
    };
    let download = if url.is_empty() {
        None
    } else {
        Some(Download::new(url, &path).sha1(sha1.as_deref()).size(size))
    };
    Some(ResolvedLibrary {
        path,
        download,
        native: false,
        exclude: Vec::new(),
    })
}

/// Replaces every `${name}` in `text` with its value; unknown names stay.
pub fn substitute(text: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let name = &after[..end];
                match vars.get(name) {
                    Some(value) => out.push_str(value),
                    None => {
                        out.push_str("${");
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn flatten(args: &[Argument], os: &Os, features: &Features, vars: &HashMap<&str, String>) -> Vec<String> {
    let mut out = Vec::new();
    for arg in args {
        match arg {
            Argument::Plain(text) => out.push(substitute(text, vars)),
            Argument::Ruled { rules, value } => {
                if !allowed(rules, os, features) {
                    continue;
                }
                match value {
                    ArgValue::One(text) => out.push(substitute(text, vars)),
                    ArgValue::Many(list) => out.extend(list.iter().map(|t| substitute(t, vars))),
                }
            }
        }
    }
    // a feature-gated pair whose value we do not have would leave "${...}"
    // behind; drop such a flag together with its value
    let mut cleaned = Vec::with_capacity(out.len());
    let mut i = 0;
    while i < out.len() {
        let current = &out[i];
        let next_unfilled = out.get(i + 1).is_some_and(|n| n.starts_with("${") && n.ends_with('}'));
        if current.starts_with("--") && next_unfilled {
            i += 2;
            continue;
        }
        if current.starts_with("${") && current.ends_with('}') {
            i += 1;
            continue;
        }
        cleaned.push(current.clone());
        i += 1;
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux() -> Os {
        Os {
            name: "linux",
            arch: "x86_64",
            version: String::new(),
        }
    }

    #[test]
    fn maven_paths() {
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.16.9").unwrap(),
            "net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar"
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-linux").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar"
        );
        assert_eq!(
            maven_path("de.oceanlabs.mcp:mcp_config:1.21-2024@zip").unwrap(),
            "de/oceanlabs/mcp/mcp_config/1.21-2024/mcp_config-1.21-2024.zip"
        );
        assert!(maven_path("broken").is_none());
    }

    #[test]
    fn substitutes() {
        let mut vars = HashMap::new();
        vars.insert("a", "1".to_string());
        assert_eq!(substitute("x=${a},${b}", &vars), "x=1,${b}");
        assert_eq!(substitute("${a", &vars), "${a");
    }

    const MODERN: &str = r#"{
      "id": "26.4.1", "mainClass": "net.minecraft.client.main.Main", "type": "release",
      "javaVersion": {"component": "java-runtime-epsilon", "majorVersion": 25},
      "assetIndex": {"id": "36", "sha1": "s", "size": 1, "totalSize": 2, "url": "https://x/36.json"},
      "downloads": {"client": {"sha1": "c", "size": 10, "url": "https://x/client.jar"}},
      "arguments": {
        "game": ["--username", "${auth_player_name}", "--version", "${version_name}",
                 {"rules": [{"action": "allow", "features": {"has_custom_resolution": true}}], "value": ["--width", "${resolution_width}"]},
                 {"rules": [{"action": "allow", "features": {"is_quick_play_multiplayer": true}}], "value": ["--quickPlayMultiplayer", "${quickPlayMultiplayer}"]}],
        "jvm": [{"rules": [{"action": "allow", "os": {"name": "osx"}}], "value": ["-XstartOnFirstThread"]},
                "-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]
      },
      "libraries": [
        {"name": "com.mojang:jtracy:1.0:natives-linux", "rules": [{"action":"allow","os":{"name":"linux"}}],
         "downloads": {"artifact": {"path": "com/mojang/jtracy/1.0/jtracy-1.0-natives-linux.jar", "sha1": "a", "size": 1, "url": "https://l/j.jar"}}},
        {"name": "com.mojang:jtracy:1.0:natives-macos", "rules": [{"action":"allow","os":{"name":"osx"}}],
         "downloads": {"artifact": {"path": "com/mojang/jtracy/1.0/jtracy-1.0-natives-macos.jar", "sha1": "b", "size": 1, "url": "https://l/m.jar"}}},
        {"name": "org.ow2.asm:asm:9.6",
         "downloads": {"artifact": {"path": "org/ow2/asm/asm/9.6/asm-9.6.jar", "sha1": "c", "size": 1, "url": "https://l/asm.jar"}}}
      ]
    }"#;

    const FABRIC: &str = r#"{
      "id": "fabric-loader-0.20.1-26.4.1", "inheritsFrom": "26.4.1",
      "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
      "arguments": {"game": [], "jvm": ["-DFabricMcEmu= net.minecraft.client.main.Main "]},
      "libraries": [
        {"name": "org.ow2.asm:asm:9.9", "url": "https://maven.fabricmc.net/", "sha1": "d", "size": 2},
        {"name": "net.fabricmc:fabric-loader:0.20.1", "url": "https://maven.fabricmc.net/"}
      ]
    }"#;

    #[test]
    fn modern_profile() {
        let v: VersionJson = serde_json::from_str(MODERN).unwrap();
        assert_eq!(v.java_major(), 25);
        assert_eq!(v.assets_id(), "36");
        let libs = v.resolve_libraries(Path::new("/l"), &linux(), &Features::default());
        assert_eq!(libs.len(), 2);
        assert!(libs[0].path.ends_with("jtracy-1.0-natives-linux.jar"));
        let mut vars = HashMap::new();
        vars.insert("auth_player_name", "Steve".to_string());
        vars.insert("version_name", "26.4.1".to_string());
        vars.insert("natives_directory", "/n".to_string());
        vars.insert("classpath", "a:b".to_string());
        let game = v.game_arguments(&linux(), &Features::default(), &vars);
        assert_eq!(game, vec!["--username", "Steve", "--version", "26.4.1"]);
        let jvm = v.jvm_arguments(&linux(), &Features::default(), &vars);
        assert_eq!(jvm, vec!["-Djava.library.path=/n", "-cp", "a:b"]);
        // quick play: the flag comes in once the feature is on and the value is known
        let mut f = Features::default();
        f.quick_play_multiplayer = true;
        vars.insert("quickPlayMultiplayer", "mc.example.net:25565".to_string());
        let game = v.game_arguments(&linux(), &f, &vars);
        assert_eq!(&game[4..], &["--quickPlayMultiplayer", "mc.example.net:25565"]);
    }

    #[test]
    fn fabric_merges_and_wins_classpath() {
        let parent: VersionJson = serde_json::from_str(MODERN).unwrap();
        let child: VersionJson = serde_json::from_str(FABRIC).unwrap();
        let merged = child.merged_over(parent);
        assert_eq!(merged.id, "fabric-loader-0.20.1-26.4.1");
        assert_eq!(merged.main_class, "net.fabricmc.loader.impl.launch.knot.KnotClient");
        assert_eq!(merged.java_major(), 25);
        assert_eq!(merged.inherits_from, None);
        let libs = merged.resolve_libraries(Path::new("/l"), &linux(), &Features::default());
        let names: Vec<String> = libs
            .iter()
            .map(|l| l.path.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        // Fabric's asm 9.9 wins over Mojang's 9.6
        assert!(names.contains(&"asm-9.9.jar".to_string()));
        assert!(!names.contains(&"asm-9.6.jar".to_string()));
        let loader = libs.iter().find(|l| l.path.ends_with("fabric-loader-0.20.1.jar")).unwrap();
        assert_eq!(
            loader.download.as_ref().unwrap().url,
            "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar"
        );
        assert_eq!(merged.arguments.unwrap().jvm.len(), 5);
    }

    #[test]
    fn legacy_natives_and_arguments() {
        let v: VersionJson = serde_json::from_str(r#"{
          "id": "1.8.9", "mainClass": "net.minecraft.client.main.Main",
          "minecraftArguments": "--username ${auth_player_name} --assetIndex ${assets_index_name}",
          "assets": "1.8",
          "libraries": [{
            "name": "org.lwjgl.lwjgl:lwjgl-platform:2.9.4",
            "natives": {"linux": "natives-linux", "windows": "natives-windows-${arch}"},
            "extract": {"exclude": ["META-INF/"]},
            "downloads": {"classifiers": {
              "natives-linux": {"path": "p/l.jar", "sha1": "1", "size": 1, "url": "https://l/l.jar"},
              "natives-windows-64": {"path": "p/w64.jar", "sha1": "2", "size": 1, "url": "https://l/w.jar"}}}
          }]
        }"#).unwrap();
        let libs = v.resolve_libraries(Path::new("/l"), &linux(), &Features::default());
        assert_eq!(libs.len(), 1);
        assert!(libs[0].native);
        assert_eq!(libs[0].exclude, vec!["META-INF/"]);
        let win = Os { name: "windows", arch: "x86_64", version: String::new() };
        let libs = v.resolve_libraries(Path::new("/l"), &win, &Features::default());
        assert!(libs[0].path.ends_with("w64.jar"));
        let mut vars = HashMap::new();
        vars.insert("auth_player_name", "Alex".to_string());
        vars.insert("assets_index_name", "1.8".to_string());
        assert_eq!(
            v.game_arguments(&linux(), &Features::default(), &vars),
            vec!["--username", "Alex", "--assetIndex", "1.8"]
        );
        assert!(v
            .jvm_arguments(&linux(), &Features::default(), &HashMap::new())
            .contains(&"-cp".to_string()));
        assert_eq!(v.java_major(), 8);
        assert_eq!(v.assets_id(), "1.8");
    }
}
