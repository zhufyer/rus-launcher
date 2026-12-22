//! Modrinth: search, project pages, versions, dependencies, downloads checked
//! against Modrinth's SHA-512, update checks by file hash, and `.mrpack`
//! modpacks. The public API needs no key.
//! <https://docs.modrinth.com/api/>

use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::cache::Cache;
use crate::content::Kind;
use crate::error::{Error, IoContext, Result};
use crate::hash::Algo;
use crate::http::{encode, Download};
use crate::instance::{ContentMeta, ContentSource, Loader};
use crate::task::Progress;

pub const API: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl Sort {
    pub const ALL: [Sort; 5] = [Sort::Relevance, Sort::Downloads, Sort::Follows, Sort::Newest, Sort::Updated];
    pub fn index(self) -> &'static str {
        match self {
            Sort::Relevance => "relevance",
            Sort::Downloads => "downloads",
            Sort::Follows => "follows",
            Sort::Newest => "newest",
            Sort::Updated => "updated",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Sort::Relevance => "Relevance",
            Sort::Downloads => "Downloads",
            Sort::Follows => "Followers",
            Sort::Newest => "Newest",
            Sort::Updated => "Recently updated",
        }
    }
}

/// What to look for. `project_type` is "mod", "resourcepack", "shader" or "modpack".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    pub text: String,
    pub project_type: String,
    pub loader: Option<String>,
    pub game_version: Option<String>,
    pub categories: Vec<String>,
    pub sort: Sort,
    pub offset: usize,
    pub limit: usize,
}

impl Query {
    pub fn url(&self) -> String {
        let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", self.project_type)]];
        if let Some(loader) = &self.loader {
            facets.push(vec![format!("categories:{loader}")]);
        }
        if let Some(version) = &self.game_version {
            facets.push(vec![format!("versions:{version}")]);
        }
        for category in &self.categories {
            facets.push(vec![format!("categories:{category}")]);
        }
        let facets = serde_json::to_string(&facets).unwrap_or_else(|_| "[]".into());
        format!(
            "{API}/search?query={}&facets={}&index={}&offset={}&limit={}",
            encode(&self.text),
            encode(&facets),
            self.sort.index(),
            self.offset,
            self.limit.clamp(1, 100)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub follows: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub display_categories: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub date_modified: String,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub latest_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    #[serde(default)]
    pub offset: usize,
    #[serde(default)]
    pub limit: usize,
    #[serde(default)]
    pub total_hits: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GalleryImage {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub featured: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub project_type: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub followers: u64,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub license: Option<License>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct License {
    #[serde(default)]
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Hashes {
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub sha512: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub hashes: Hashes,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dependency {
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub version_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    #[serde(default)]
    pub name: String,
    pub version_number: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub date_published: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub files: Vec<File>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

impl Version {
    pub fn primary_file(&self) -> Option<&File> {
        self.files.iter().find(|f| f.primary).or_else(|| self.files.first())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub name: String,
    pub project_type: String,
    #[serde(default)]
    pub header: String,
}

/// The Modrinth client: every read goes through the disk cache.
#[derive(Debug, Clone)]
pub struct Modrinth {
    pub cache: Cache,
}

impl Modrinth {
    pub fn new(cache: Cache) -> Self {
        Self { cache }
    }

    pub fn search(&self, query: &Query) -> Result<SearchPage> {
        self.cache.json("modrinth-search", &query.url(), Duration::from_secs(600))
    }

    pub fn project(&self, id: &str) -> Result<Project> {
        self.cache
            .json("modrinth-project", &format!("{API}/project/{}", encode(id)), Duration::from_secs(1800))
    }

    pub fn projects(&self, ids: &[String]) -> Result<Vec<Project>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let list = serde_json::to_string(ids)?;
        self.cache.json(
            "modrinth-project",
            &format!("{API}/projects?ids={}", encode(&list)),
            Duration::from_secs(1800),
        )
    }

    /// Versions of a project, newest first, filtered when filters are given.
    pub fn versions(&self, id: &str, loaders: &[&str], game_versions: &[&str]) -> Result<Vec<Version>> {
        let mut url = format!("{API}/project/{}/version", encode(id));
        let mut sep = '?';
        if !loaders.is_empty() {
            url.push_str(&format!("{sep}loaders={}", encode(&serde_json::to_string(loaders)?)));
            sep = '&';
        }
        if !game_versions.is_empty() {
            url.push_str(&format!("{sep}game_versions={}", encode(&serde_json::to_string(game_versions)?)));
        }
        self.cache.json("modrinth-versions", &url, Duration::from_secs(600))
    }

    pub fn version(&self, id: &str) -> Result<Version> {
        self.cache
            .json("modrinth-versions", &format!("{API}/version/{}", encode(id)), Duration::from_secs(3600))
    }

    pub fn categories(&self) -> Result<Vec<Category>> {
        self.cache.json("modrinth-tags", &format!("{API}/tag/category"), Duration::from_secs(86_400))
    }

    /// Which Modrinth versions these files are (by SHA-1). Unknown files are absent.
    pub fn identify(&self, sha1s: &[String]) -> Result<BTreeMap<String, Version>> {
        if sha1s.is_empty() {
            return Ok(BTreeMap::new());
        }
        crate::http::post_json(
            &format!("{API}/version_files"),
            &serde_json::json!({"hashes": sha1s, "algorithm": "sha1"}),
        )
    }

    /// The newest compatible version for each file (by SHA-1).
    pub fn updates(&self, sha1s: &[String], loaders: &[&str], game_versions: &[&str]) -> Result<BTreeMap<String, Version>> {
        if sha1s.is_empty() {
            return Ok(BTreeMap::new());
        }
        let mut body = serde_json::json!({"hashes": sha1s, "algorithm": "sha1"});
        if !loaders.is_empty() {
            body["loaders"] = serde_json::json!(loaders);
        }
        if !game_versions.is_empty() {
            body["game_versions"] = serde_json::json!(game_versions);
        }
        crate::http::post_json(&format!("{API}/version_files/update"), &body)
    }
}

/// Which loaders a kind of content is filtered by for an instance.
pub fn loader_filter(kind: Kind, loader: Loader) -> Vec<&'static str> {
    match kind {
        Kind::Mods => loader.modrinth().into_iter().collect(),
        // resource packs are "minecraft"; shaders name their shader loader,
        // which any of them works with on a modded instance, so no filter
        Kind::ResourcePacks | Kind::ShaderPacks => Vec::new(),
    }
}

/// The version to install: the newest release that fits, else the newest
/// beta, else the newest alpha.
pub fn best_version(versions: &[Version]) -> Option<&Version> {
    ["release", "beta", "alpha"]
        .iter()
        .find_map(|kind| versions.iter().find(|v| v.version_type == *kind))
        .or_else(|| versions.first())
}

/// The metadata stored for an installed version.
pub fn meta_for(version: &Version, project: Option<&Project>, hit: Option<&Hit>, source: ContentSource) -> ContentMeta {
    let file = version.primary_file();
    ContentMeta {
        project_id: version.project_id.clone(),
        slug: project
            .map(|p| p.slug.clone())
            .or_else(|| hit.map(|h| h.slug.clone()))
            .unwrap_or_default(),
        version_id: version.id.clone(),
        version_number: version.version_number.clone(),
        title: project
            .map(|p| p.title.clone())
            .or_else(|| hit.map(|h| h.title.clone()))
            .unwrap_or_else(|| version.name.clone()),
        description: project
            .map(|p| p.description.clone())
            .or_else(|| hit.map(|h| h.description.clone()))
            .unwrap_or_default(),
        icon_url: project.and_then(|p| p.icon_url.clone()).or_else(|| hit.and_then(|h| h.icon_url.clone())),
        source,
        sha1: file.map(|f| f.hashes.sha1.clone()).unwrap_or_default(),
    }
}

fn safe_file_name(name: &str) -> Result<&str> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(Error::Other(format!("Modrinth named a file we will not write ({name}).")));
    }
    Ok(name)
}

/// Downloads a version's primary file into the instance, checked by SHA-512.
/// Returns the relative path written.
pub fn download_version(game_dir: &Path, kind: Kind, version: &Version, progress: Option<&Progress>) -> Result<String> {
    let file = version
        .primary_file()
        .ok_or_else(|| Error::Other(format!("{} has no file to download.", version.name)))?;
    let name = safe_file_name(&file.filename)?;
    let rel = format!("{}/{name}", kind.folder());
    let mut item = Download::new(&file.url, game_dir.join(&rel)).size(Some(file.size));
    if !file.hashes.sha512.is_empty() {
        item = item.hashed(Algo::Sha512, &file.hashes.sha512);
    } else if !file.hashes.sha1.is_empty() {
        item = item.hashed(Algo::Sha1, &file.hashes.sha1);
    }
    if !item.satisfied() {
        crate::http::download(&item, progress)?;
    }
    Ok(rel)
}

/// One planned install: a version and why it is coming.
#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub version: Version,
    pub source: ContentSource,
}

/// The required dependencies of `version` that are not installed yet,
/// resolved to compatible versions, recursively. `installed` holds project ids.
pub fn required_dependencies(
    client: &Modrinth,
    version: &Version,
    kind: Kind,
    loader: Loader,
    game_version: &str,
    installed: &HashSet<String>,
) -> Result<Vec<Planned>> {
    let loaders = loader_filter(kind, loader);
    let mut out: Vec<Planned> = Vec::new();
    let mut seen: HashSet<String> = installed.clone();
    seen.insert(version.project_id.clone());
    let mut queue = vec![version.clone()];
    let mut rounds = 0;
    while let Some(current) = queue.pop() {
        rounds += 1;
        if rounds > 64 {
            break;
        }
        for dep in current.dependencies.iter().filter(|d| d.dependency_type == "required") {
            let resolved = match (&dep.version_id, &dep.project_id) {
                (Some(version_id), _) => client.version(version_id).ok(),
                (None, Some(project_id)) => {
                    if seen.contains(project_id) {
                        continue;
                    }
                    let list = client.versions(project_id, &loaders, &[game_version])?;
                    best_version(&list).cloned()
                }
                (None, None) => None,
            };
            let Some(found) = resolved else { continue };
            if !seen.insert(found.project_id.clone()) {
                continue;
            }
            queue.push(found.clone());
            out.push(Planned {
                version: found,
                source: ContentSource::Dependency,
            });
        }
    }
    Ok(out)
}

/// The optional dependencies, for the "also install?" window.
pub fn optional_dependencies(version: &Version) -> Vec<String> {
    version
        .dependencies
        .iter()
        .filter(|d| d.dependency_type == "optional")
        .filter_map(|d| d.project_id.clone())
        .collect()
}

/* ------------------------------------------------------------- modpacks */

#[derive(Debug, Clone, Deserialize)]
struct PackIndex {
    #[serde(default)]
    name: String,
    #[serde(default, rename = "versionId")]
    version_id: String,
    files: Vec<PackFile>,
    dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
struct PackFile {
    path: String,
    hashes: Hashes,
    #[serde(default)]
    env: Option<BTreeMap<String, String>>,
    downloads: Vec<String>,
    #[serde(rename = "fileSize", default)]
    file_size: u64,
}

/// What a modpack asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackInfo {
    pub name: String,
    pub version: String,
    pub game_version: String,
    pub loader: Loader,
    pub loader_version: Option<String>,
}

fn pack_info(index: &PackIndex) -> Result<PackInfo> {
    let game_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| Error::Parse("The modpack names no Minecraft version.".into()))?;
    let (loader, loader_version) = [
        ("fabric-loader", Loader::Fabric),
        ("quilt-loader", Loader::Quilt),
        ("neoforge", Loader::NeoForge),
        ("forge", Loader::Forge),
    ]
    .iter()
    .find_map(|(key, loader)| index.dependencies.get(*key).map(|v| (*loader, Some(v.clone()))))
    .unwrap_or((Loader::Vanilla, None));
    Ok(PackInfo {
        name: index.name.clone(),
        version: index.version_id.clone(),
        game_version,
        loader,
        loader_version,
    })
}

/// Reads a `.mrpack` without installing it.
pub fn read_pack(path: &Path) -> Result<PackInfo> {
    let file = std::fs::File::open(path).at(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut text = String::new();
    zip.by_name("modrinth.index.json")
        .map_err(|_| Error::Parse("This is not a Modrinth modpack.".into()))?
        .read_to_string(&mut text)
        .at(path)?;
    let index: PackIndex = serde_json::from_str(&text)?;
    pack_info(&index)
}

/// Unpacks a `.mrpack` into `game_dir`: every client file (checked by hash),
/// then `overrides/` and `client-overrides/`. Returns the pack's needs and
/// the metadata of the files it brought.
pub fn install_pack(path: &Path, game_dir: &Path, threads: usize, progress: &Progress) -> Result<(PackInfo, BTreeMap<String, ContentMeta>)> {
    let file = std::fs::File::open(path).at(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let mut text = String::new();
    zip.by_name("modrinth.index.json")
        .map_err(|_| Error::Parse("This is not a Modrinth modpack.".into()))?
        .read_to_string(&mut text)
        .at(path)?;
    let index: PackIndex = serde_json::from_str(&text)?;
    let info = pack_info(&index)?;
    let mut downloads = Vec::new();
    let mut metas = BTreeMap::new();
    for entry in &index.files {
        let client = entry
            .env
            .as_ref()
            .and_then(|env| env.get("client"))
            .is_none_or(|v| v != "unsupported");
        if !client {
            continue;
        }
        if entry.path.contains("..") || entry.path.starts_with('/') || entry.path.contains(':') {
            continue;
        }
        let Some(url) = entry.downloads.first() else { continue };
        let target: PathBuf = game_dir.join(&entry.path);
        let mut item = Download::new(url, target).size(Some(entry.file_size));
        if !entry.hashes.sha512.is_empty() {
            item = item.hashed(Algo::Sha512, &entry.hashes.sha512);
        } else {
            item = item.hashed(Algo::Sha1, &entry.hashes.sha1);
        }
        downloads.push(item);
        metas.insert(
            entry.path.replace('\\', "/"),
            ContentMeta {
                title: crate::content::pretty_name(entry.path.rsplit('/').next().unwrap_or(&entry.path)),
                source: ContentSource::Modpack,
                sha1: entry.hashes.sha1.clone(),
                ..ContentMeta::default()
            },
        );
    }
    progress.set_stage(format!("Downloading {} files", downloads.len()), 0);
    crate::http::download_all(&downloads, threads, progress)?;
    progress.set_stage("Copying the pack's settings", zip.len() as u64);
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        progress.add(1);
        let name = entry.name().replace('\\', "/");
        let rest = name
            .strip_prefix("overrides/")
            .or_else(|| name.strip_prefix("client-overrides/"));
        let Some(rest) = rest else { continue };
        if rest.is_empty() || entry.is_dir() || rest.contains("..") {
            continue;
        }
        let dest = game_dir.join(rest);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).at(path)?;
        std::fs::write(&dest, bytes).at(&dest)?;
    }
    Ok((info, metas))
}

/// "12.4M", "981K", "37".
pub fn short_count(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.1}B", n as f64 / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(id: &str, kind: &str, deps: Vec<Dependency>) -> Version {
        Version {
            id: id.into(),
            project_id: format!("p-{id}"),
            name: id.into(),
            version_number: "1.0".into(),
            game_versions: vec!["1.21.4".into()],
            loaders: vec!["fabric".into()],
            version_type: kind.into(),
            date_published: String::new(),
            downloads: 0,
            files: vec![File {
                url: "https://cdn.modrinth.com/x.jar".into(),
                filename: format!("{id}.jar"),
                primary: true,
                size: 3,
                hashes: Hashes { sha1: "s1".into(), sha512: "s512".into() },
            }],
            dependencies: deps,
        }
    }

    #[test]
    fn search_url_has_facets() {
        let q = Query {
            text: "sodium extra".into(),
            project_type: "mod".into(),
            loader: Some("fabric".into()),
            game_version: Some("1.21.4".into()),
            categories: vec!["optimization".into()],
            sort: Sort::Downloads,
            offset: 20,
            limit: 20,
        };
        let url = q.url();
        assert!(url.starts_with("https://api.modrinth.com/v2/search?query=sodium%20extra&facets="));
        let facets = url.split("facets=").nth(1).unwrap().split('&').next().unwrap();
        let decoded = facets.replace("%5B", "[").replace("%5D", "]").replace("%22", "\"").replace("%3A", ":").replace("%2C", ",");
        assert_eq!(
            decoded,
            r#"[["project_type:mod"],["categories:fabric"],["versions:1.21.4"],["categories:optimization"]]"#
        );
        assert!(url.contains("index=downloads"));
        assert!(url.contains("offset=20"));
    }

    #[test]
    fn parses_search_page() {
        let page: SearchPage = serde_json::from_str(
            r#"{"hits":[{"project_id":"AANobbMI","slug":"sodium","title":"Sodium","description":"Fast",
                "author":"jellysquid3","downloads":251000000,"follows":31000,"icon_url":"https://cdn/x.webp",
                "display_categories":["optimization"],"versions":["1.21.4"],"date_modified":"2026-12-01T00:00:00Z",
                "project_type":"mod"}],"offset":0,"limit":20,"total_hits":1}"#,
        )
        .unwrap();
        assert_eq!(page.hits[0].slug, "sodium");
        assert_eq!(page.total_hits, 1);
    }

    #[test]
    fn picks_release_first() {
        let list = vec![version("a", "beta", vec![]), version("b", "release", vec![]), version("c", "release", vec![])];
        assert_eq!(best_version(&list).unwrap().id, "b");
        let betas = vec![version("x", "alpha", vec![]), version("y", "beta", vec![])];
        assert_eq!(best_version(&betas).unwrap().id, "y");
        assert!(best_version(&[]).is_none());
    }

    #[test]
    fn meta_and_filters() {
        let v = version("a", "release", vec![Dependency {
            project_id: Some("P".into()),
            version_id: None,
            dependency_type: "optional".into(),
        }]);
        let meta = meta_for(&v, None, None, ContentSource::Modrinth);
        assert_eq!(meta.sha1, "s1");
        assert_eq!(meta.version_id, "a");
        assert_eq!(optional_dependencies(&v), vec!["P"]);
        assert_eq!(loader_filter(Kind::Mods, Loader::Fabric), vec!["fabric"]);
        assert!(loader_filter(Kind::ShaderPacks, Loader::Fabric).is_empty());
        assert!(safe_file_name("../evil.jar").is_err());
        assert_eq!(short_count(251_000_000), "251.0M");
        assert_eq!(short_count(9_800), "9.8K");
    }

    #[test]
    fn reads_mrpack() {
        let dir = std::env::temp_dir().join(format!("rus-mrpack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pack = dir.join("p.mrpack");
        {
            let f = std::fs::File::create(&pack).unwrap();
            let mut zip = zip::ZipWriter::new(f);
            let o = zip::write::SimpleFileOptions::default();
            zip.start_file("modrinth.index.json", o).unwrap();
            std::io::Write::write_all(
                &mut zip,
                br#"{"formatVersion":1,"game":"minecraft","versionId":"1.2","name":"Pack",
                    "files":[{"path":"mods/server-only.jar","hashes":{"sha1":"x"},"env":{"client":"unsupported","server":"required"},"downloads":["https://x"],"fileSize":1}],
                    "dependencies":{"minecraft":"1.21.1","fabric-loader":"0.16.9"}}"#,
            )
            .unwrap();
            zip.start_file("overrides/config/a.toml", o).unwrap();
            std::io::Write::write_all(&mut zip, b"a=1").unwrap();
            zip.finish().unwrap();
        }
        let info = read_pack(&pack).unwrap();
        assert_eq!(info.game_version, "1.21.1");
        assert_eq!(info.loader, Loader::Fabric);
        assert_eq!(info.loader_version.as_deref(), Some("0.16.9"));
        let game = dir.join("game");
        let (info2, metas) = install_pack(&pack, &game, 2, &Progress::new()).unwrap();
        assert_eq!(info2, info);
        assert!(metas.is_empty(), "server-only files are skipped");
        assert_eq!(std::fs::read(game.join("config/a.toml")).unwrap(), b"a=1");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
