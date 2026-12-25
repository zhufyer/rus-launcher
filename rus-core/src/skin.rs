//! The skin has to reach the game without a mod, on any version and with any
//! loader. The only door in is the game's own Yggdrasil service: Minecraft
//! asks it who the player is and what they are wearing. So we run one of our
//! own on 127.0.0.1 for as long as the launcher is open and point the game at
//! it with authlib-injector, which is how HMCL and PCL do offline skins.
//!
//! Everything here follows the authlib-injector specification:
//! https://github.com/yushijinhun/authlib-injector
//!
//! Since 0.6 the service also speaks for other players. On an offline-mode
//! server every player is known by their offline UUID, and the game (or the
//! Rus agent, where the game would not ask) looks each of them up here. A
//! [`Directory`] (the P2P cache) answers for anyone it has a checked record
//! of, with the same signed `textures` property the local player gets, so the
//! game treats a peer's skin and cape exactly like its own. The `/rus/` routes
//! are for the Rus agent inside the game: card and badge lookups for name
//! tags and the TAB list, and the list of players it can see.

use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use md5::{Digest as _, Md5};
use rsa::pkcs1::{DecodeRsaPrivateKey as _, EncodeRsaPrivateKey as _, LineEnding as Pkcs1LineEnding};
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::{EncodePublicKey as _, LineEnding};
use rsa::rand_core::OsRng;
use rsa::signature::{RandomizedSigner as _, SignatureEncoding as _};
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde_json::{json, Value};
use sha1::Sha1;

/// One texture: the png and the arm width it asks for.
/// `model` is "slim" or "default", the two names the game knows.
#[derive(Clone)]
pub struct Skin {
    pub bytes: Vec<u8>,
    pub model: String,
}

/// The player the game will see.
#[derive(Clone)]
pub struct Profile {
    pub name: String,
    pub uuid: String,
    pub skin: Option<Skin>,
    /// The local player's own cape, a 64×32 PNG.
    pub cape: Option<Vec<u8>>,
}

/// What a [`Directory`] knows about another player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    pub name: String,
    /// SHA-256 of a checked skin PNG the directory can hand out, and its
    /// model ("slim" or "default").
    pub skin: Option<(String, String)>,
    /// SHA-256 of a checked cape PNG.
    pub cape: Option<String>,
}

/// Someone the agent saw in the game: in the TAB list or nearby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub uuid: String,
    pub name: String,
}

/// Where the service finds players other than the local one. The P2P cache
/// implements it in the launcher; the core only reads through it, so the
/// service never waits on the network while the game waits on the service.
pub trait Directory: Send + Sync {
    /// The peer known by this plain (undashed, lowercase) UUID.
    fn peer(&self, uuid: &str) -> Option<Peer>;
    /// A checked PNG by its SHA-256.
    fn texture(&self, sha256: &str) -> Option<Vec<u8>>;
    /// The card JSON the agent draws for this UUID (see docs/P2P.md).
    fn card(&self, uuid: &str) -> Option<String>;
    /// The players the agent can see on `server` right now, so the network
    /// can go and look for the ones it does not know yet.
    fn seen(&self, server: &str, players: Vec<Seen>);
    /// Settings the agent asks for once: whether name tags and the TAB list
    /// are decorated, and how.
    fn agent_config(&self) -> String {
        "{}".into()
    }
}

/// An undashed lowercase UUID, or `None` when the text is not one.
pub fn plain_uuid(text: &str) -> Option<String> {
    let plain: String = text.chars().filter(|c| *c != '-').collect::<String>().to_ascii_lowercase();
    (plain.len() == 32 && plain.bytes().all(|b| b.is_ascii_hexdigit())).then_some(plain)
}

/// A skin kept ready to serve: re-saved so nothing but the bitmap survives,
/// and named after its own hash, which is how the game caches textures.
struct Texture {
    hash: String,
    png: Vec<u8>,
    model: String,
}

struct Shared {
    profile: Profile,
    texture: Option<Texture>,
    cape: Option<crate::texture_check::Clean>,
    directory: Option<Arc<dyn Directory>>,
    key: RsaPrivateKey,
    public_pem: String,
    token: String,
    client_token: String,
    port: u16,
}

/// The local Yggdrasil service. It answers only on 127.0.0.1 and only while
/// the launcher holds it.
pub struct Server {
    port: u16,
    shared: Arc<Mutex<Shared>>,
    metadata: String,
}

impl Server {
    pub fn start(dir: &Path, profile: Profile) -> Option<Server> {
        let key = key_pair(dir)?;
        let public_pem = RsaPublicKey::from(&key).to_public_key_pem(LineEnding::LF).ok()?;
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        let mut state = Shared {
            profile,
            texture: None,
            cape: None,
            directory: None,
            key,
            public_pem,
            token: stamp("token"),
            client_token: stamp("client"),
            port,
        };
        if let Some(skin) = state.profile.skin.clone() {
            state.texture = texture(&skin.bytes, &skin.model);
        }
        if let Some(cape) = state.profile.cape.clone() {
            state.cape = crate::texture_check::check(&cape, crate::texture_check::Kind::Cape).ok();
        }
        let shared = Arc::new(Mutex::new(state));
        let metadata = {
            let guard = shared.lock().ok()?;
            metadata_json(&guard)
        };
        let worker = shared.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = match stream {
                    Ok(stream) => stream,
                    Err(_) => continue,
                };
                let state = worker.clone();
                std::thread::spawn(move || handle(&mut stream, &state));
            }
        });
        Some(Server { port, shared, metadata })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The address the game has to be pointed at.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    /// The API metadata, which the launcher hands to the game so that
    /// authlib-injector never has to reach the network to find it.
    pub fn metadata(&self) -> String {
        self.metadata.clone()
    }

    /// The two JVM switches that put our service in front of Mojang's.
    pub fn jvm_args(&self, jar: &Path) -> Vec<String> {
        vec![
            format!("-javaagent:{}={}", jar.display(), self.url()),
            format!("-Dauthlibinjector.yggdrasil.prefetched={}", BASE64.encode(self.metadata.as_bytes())),
        ]
    }

    /// What the game is told about the player, in place of a Mojang login.
    pub fn game_args(&self) -> Vec<String> {
        let Ok(guard) = self.shared.lock() else {
            return Vec::new();
        };
        vec![
            "--username".into(),
            guard.profile.name.clone(),
            "--uuid".into(),
            guard.profile.uuid.clone(),
            "--accessToken".into(),
            guard.token.clone(),
            "--userType".into(),
            "mojang".into(),
            "--userProperties".into(),
            "{}".into(),
        ]
    }

    pub fn set_skin(&self, skin: Option<Skin>) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.profile.skin = skin.clone();
            guard.texture = skin.and_then(|skin| texture(&skin.bytes, &skin.model));
        }
    }

    /// The local player's cape; `None` takes it off.
    pub fn set_cape(&self, cape: Option<Vec<u8>>) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.cape =
                cape.as_deref().and_then(|png| crate::texture_check::check(png, crate::texture_check::Kind::Cape).ok());
            guard.profile.cape = cape;
        }
    }

    /// Lets the service answer for other players from `directory`.
    pub fn set_directory(&self, directory: Option<Arc<dyn Directory>>) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.directory = directory;
        }
    }

    pub fn set_profile(&self, name: &str, uuid: &str) {
        if let Ok(mut guard) = self.shared.lock() {
            guard.profile.name = name.to_string();
            guard.profile.uuid = uuid.to_string();
        }
    }
}

/// authlib-injector's jar in the data dir, downloaded once from its official
/// site and checked against the SHA-256 it publishes.
pub fn ensure_injector(data_dir: &Path, progress: Option<&crate::task::Progress>) -> crate::Result<std::path::PathBuf> {
    let path = data_dir.join("authlib-injector.jar");
    if path.is_file() {
        return Ok(path);
    }
    #[derive(serde::Deserialize)]
    struct Latest {
        download_url: String,
        #[serde(default)]
        checksums: Option<std::collections::BTreeMap<String, String>>,
    }
    let latest: Latest = crate::http::get_json("https://authlib-injector.yushi.moe/artifact/latest.json")?;
    let mut item = crate::http::Download::new(&latest.download_url, &path);
    if let Some(sha) = latest.checksums.as_ref().and_then(|c| c.get("sha256")) {
        item = item.hashed(crate::hash::Algo::Sha256, sha);
    }
    crate::http::download(&item, progress)?;
    Ok(path)
}

/// The uuid every offline launcher and server builds for a name, so the
/// player keeps the same one wherever they go.
pub fn offline_uuid(name: &str) -> String {
    let mut hash = Md5::new();
    hash.update(b"OfflinePlayer:");
    hash.update(name.as_bytes());
    let mut bytes = hash.finalize();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let raw: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &raw[0..8], &raw[8..12], &raw[12..16], &raw[16..20], &raw[20..32])
}

/// A skin straight off the internet can carry more than pixels, and the game
/// reads it as a bitmap, so we keep the bitmap and drop the rest.
fn texture(bytes: &[u8], model: &str) -> Option<Texture> {
    let image = image::load_from_memory(bytes).ok()?;
    let (w, h) = (image.width(), image.height());
    let shape = w > 0 && h > 0 && w % 64 == 0 && h % 32 == 0 && w <= 1024 && h <= 1024;
    if !shape {
        return None;
    }
    let mut png = Vec::new();
    image.to_rgba8().write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    let mut hash = sha2::Sha256::new();
    sha2::Digest::update(&mut hash, &png);
    let hash: String = sha2::Digest::finalize(hash).iter().map(|byte| format!("{byte:02x}")).collect();
    Some(Texture { hash, png, model: model.to_string() })
}

fn key_pair(dir: &Path) -> Option<RsaPrivateKey> {
    let path = dir.join("yggdrasil-key.pem");
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(key) = RsaPrivateKey::from_pkcs1_pem(&text) {
            return Some(key);
        }
    }
    let key = RsaPrivateKey::new(&mut OsRng, 2048).ok()?;
    if let Ok(pem) = key.to_pkcs1_pem(Pkcs1LineEnding::LF) {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&path, pem.as_bytes());
    }
    Some(key)
}

fn stamp(kind: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|value| value.as_nanos()).unwrap_or(0);
    let mut hash = sha2::Sha256::new();
    sha2::Digest::update(&mut hash, format!("{kind}-{now}").as_bytes());
    sha2::Digest::finalize(hash).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|value| value.as_millis()).unwrap_or(0)
}

fn metadata_json(state: &Shared) -> String {
    json!({
        "meta": {
            "implementationName": "rus-launcher",
            "implementationVersion": crate::VERSION,
            "serverName": "RUS",
            "links": { "homepage": "https://github.com/zhufyer/rus-launcher" },
            "feature.non_email_login": true
        },
        "skinDomains": ["127.0.0.1", "localhost"],
        "signaturePublickey": state.public_pem
    })
    .to_string()
}

/// Signs a profile value the way authlib checks it: SHA1withRSA over the
/// value's own bytes, base64 on the outside.
fn sign(state: &Shared, value: &str) -> Option<String> {
    let key = SigningKey::<Sha1>::new(state.key.clone());
    let signature = key.sign_with_rng(&mut OsRng, value.as_bytes());
    Some(BASE64.encode(signature.to_bytes()))
}

fn profile_value(state: &Shared, properties: bool) -> Value {
    let mut textures = serde_json::Map::new();
    if properties {
        if let Some(texture) = &state.texture {
            textures.insert("SKIN".into(), texture_entry(state.port, &texture.hash, &texture.model));
        }
        if let Some(cape) = &state.cape {
            textures.insert("CAPE".into(), texture_entry(state.port, &cape.sha256, ""));
        }
    }
    signed_profile(state, &state.profile.uuid, &state.profile.name, textures, properties)
}

fn texture_entry(port: u16, hash: &str, model: &str) -> Value {
    let mut entry = json!({ "url": format!("http://127.0.0.1:{port}/textures/{hash}") });
    if model == "slim" {
        entry["metadata"] = json!({ "model": "slim" });
    }
    entry
}

/// A profile answer with a signed `textures` property when there is
/// anything to wear. authlib refuses unsigned textures from a server it
/// was told to trust, on every version, so peers get signed ones too.
fn signed_profile(
    state: &Shared,
    uuid: &str,
    name: &str,
    textures: serde_json::Map<String, Value>,
    properties: bool,
) -> Value {
    let mut list = Vec::new();
    if properties && !textures.is_empty() {
        let payload = json!({
            "timestamp": now_ms(),
            "profileId": uuid,
            "profileName": name,
            "textures": Value::Object(textures)
        });
        let value = BASE64.encode(payload.to_string().as_bytes());
        if let Some(signature) = sign(state, &value) {
            list.push(json!({ "name": "textures", "value": value, "signature": signature }));
        }
    }
    json!({ "id": uuid, "name": name, "properties": list })
}

/// Another player's profile, from the directory. `None`: nobody known.
fn peer_value(state: &Shared, uuid: &str) -> Option<Value> {
    let peer = state.directory.as_ref()?.peer(uuid)?;
    let mut textures = serde_json::Map::new();
    if let Some((hash, model)) = peer.skin.as_ref().filter(|(hash, _)| crate::texture_check::is_sha256(hash)) {
        textures.insert("SKIN".into(), texture_entry(state.port, hash, model));
    }
    if let Some(hash) = peer.cape.as_ref().filter(|hash| crate::texture_check::is_sha256(hash)) {
        textures.insert("CAPE".into(), texture_entry(state.port, hash, ""));
    }
    Some(signed_profile(state, uuid, &peer.name, textures, true))
}

/// The bytes behind `/textures/{hash}`: the local skin or cape, or a
/// checked PNG from the directory whose hash still matches its name.
fn texture_bytes(state: &Shared, hash: &str) -> Option<Vec<u8>> {
    if let Some(texture) = state.texture.as_ref().filter(|t| t.hash == hash) {
        return Some(texture.png.clone());
    }
    if let Some(cape) = state.cape.as_ref().filter(|c| c.sha256 == hash) {
        return Some(cape.png.clone());
    }
    if !crate::texture_check::is_sha256(hash) {
        return None;
    }
    let bytes = state.directory.as_ref()?.texture(hash)?;
    (crate::texture_check::sha256_hex(&bytes) == hash).then_some(bytes)
}

/// The body of `POST /rus/seen`: `{"server": "...", "players": [{"id", "name"}]}`.
fn parse_seen(body: &[u8]) -> Option<(String, Vec<Seen>)> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let server = value["server"].as_str().unwrap_or("").chars().take(255).collect();
    let players = value["players"]
        .as_array()?
        .iter()
        .take(500)
        .filter_map(|p| {
            let uuid = plain_uuid(p["id"].as_str()?)?;
            let name: String = p["name"].as_str().unwrap_or("").chars().take(16).collect();
            Some(Seen { uuid, name })
        })
        .collect();
    Some((server, players))
}

fn auth_value(state: &Shared) -> String {
    json!({
        "accessToken": state.token,
        "clientToken": state.client_token,
        "availableProfiles": [profile_value(state, false)],
        "selectedProfile": profile_value(state, true),
        "user": { "id": state.profile.uuid, "properties": [] }
    })
    .to_string()
}

fn reply(stream: &mut TcpStream, code: u16, reason: &str, kind: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn not_found(stream: &mut TcpStream) {
    let body = json!({
        "error": "Not Found",
        "errorMessage": "This is the RUS skin service, not Mojang's."
    })
    .to_string();
    reply(stream, 404, "Not Found", "application/json; charset=utf-8", body.as_bytes());
}

fn handle(stream: &mut TcpStream, shared: &Arc<Mutex<Shared>>) {
    let mut reader = match stream.try_clone() {
        Ok(clone) => BufReader::new(clone),
        Err(_) => return,
    };
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("/").to_string();
    let mut length = 0usize;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => return,
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(value) = lower.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    // nothing we take is anywhere near this; a bigger body is not ours
    if length > 256 * 1024 {
        reply(stream, 413, "Payload Too Large", "text/plain", b"");
        return;
    }
    let mut body = vec![0u8; length];
    if length > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }

    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (target, String::new()),
    };
    let path = path.trim_end_matches('/').to_string();
    let Ok(state) = shared.lock() else {
        return;
    };
    // the directory is called outside the lock below where it may be slow
    let directory = state.directory.clone();

    match (method.as_str(), path.as_str()) {
        ("GET", "") => reply(stream, 200, "OK", "application/json; charset=utf-8", metadata_json(&state).as_bytes()),
        ("POST", "/authserver/authenticate") | ("POST", "/authserver/refresh") => {
            reply(stream, 200, "OK", "application/json; charset=utf-8", auth_value(&state).as_bytes())
        }
        ("POST", "/authserver/validate")
        | ("POST", "/authserver/invalidate")
        | ("POST", "/authserver/signout")
        | ("POST", "/sessionserver/session/minecraft/join") => {
            reply(stream, 204, "No Content", "application/json", b"")
        }
        ("GET", "/sessionserver/session/minecraft/hasJoined") => reply(
            stream,
            200,
            "OK",
            "application/json; charset=utf-8",
            profile_value(&state, true).to_string().as_bytes(),
        ),
        ("POST", "/api/profiles/minecraft") => reply(
            stream,
            200,
            "OK",
            "application/json; charset=utf-8",
            json!([profile_value(&state, false)]).to_string().as_bytes(),
        ),
        _ if method == "GET" && path.starts_with("/sessionserver/session/minecraft/profile/") => {
            // the game asks with unsigned=true by default, but a signature
            // never hurt anyone, so we always send one
            let asked = plain_uuid(path.trim_start_matches("/sessionserver/session/minecraft/profile/"));
            let local = plain_uuid(&state.profile.uuid);
            let value = match asked {
                Some(uuid) if Some(&uuid) == local.as_ref() => Some(profile_value(&state, true)),
                Some(uuid) => peer_value(&state, &uuid),
                None => None,
            };
            match value {
                Some(value) => {
                    reply(stream, 200, "OK", "application/json; charset=utf-8", value.to_string().as_bytes())
                }
                // the specification's answer for "no such profile"
                None => reply(stream, 204, "No Content", "application/json", b""),
            }
        }
        _ if method == "GET" && path.starts_with("/textures/") => {
            match texture_bytes(&state, path.trim_start_matches("/textures/")) {
                Some(png) => reply(stream, 200, "OK", "image/png", &png),
                None => not_found(stream),
            }
        }
        ("GET", "/rus/agent") => {
            drop(state);
            let config = directory.as_ref().map(|d| d.agent_config()).unwrap_or_else(|| "{}".into());
            reply(stream, 200, "OK", "application/json; charset=utf-8", config.as_bytes())
        }
        _ if method == "GET" && path.starts_with("/rus/card/") => {
            drop(state);
            let card =
                plain_uuid(path.trim_start_matches("/rus/card/")).and_then(|uuid| directory.as_ref()?.card(&uuid));
            match card {
                Some(card) => reply(stream, 200, "OK", "application/json; charset=utf-8", card.as_bytes()),
                None => reply(stream, 204, "No Content", "application/json", b""),
            }
        }
        ("POST", "/rus/seen") => {
            drop(state);
            match (parse_seen(&body), directory.as_ref()) {
                (Some((server, players)), Some(directory)) => {
                    directory.seen(&server, players);
                    reply(stream, 204, "No Content", "application/json", b"")
                }
                (None, _) => reply(stream, 400, "Bad Request", "application/json", b""),
                (_, None) => reply(stream, 204, "No Content", "application/json", b""),
            }
        }
        _ => not_found(stream),
    }
    drop(query);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_vanilla() {
        // the server-side formula: UUID.nameUUIDFromBytes("OfflinePlayer:Notch")
        assert_eq!(offline_uuid("Notch"), "b50ad385-829d-3141-a216-7e7d7539ba7f");
    }

    #[test]
    fn texture_rejects_bad_shapes() {
        let mut png = Vec::new();
        image::RgbaImage::new(64, 64).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert!(texture(&png, "slim").is_some());
        let mut odd = Vec::new();
        image::RgbaImage::new(10, 10).write_to(&mut Cursor::new(&mut odd), image::ImageFormat::Png).unwrap();
        assert!(texture(&odd, "default").is_none());
        assert!(texture(b"nope", "default").is_none());
    }

    struct Mock {
        png: Vec<u8>,
        hash: String,
        seen: Mutex<Vec<(String, Vec<Seen>)>>,
    }

    impl Directory for Mock {
        fn peer(&self, uuid: &str) -> Option<Peer> {
            (uuid == "0123456789abcdef0123456789abcdef").then(|| Peer {
                name: "Friend".into(),
                skin: Some((self.hash.clone(), "slim".into())),
                cape: Some("../../etc/passwd".into()),
            })
        }
        fn texture(&self, sha256: &str) -> Option<Vec<u8>> {
            (sha256 == self.hash).then(|| self.png.clone())
        }
        fn card(&self, uuid: &str) -> Option<String> {
            (uuid == "0123456789abcdef0123456789abcdef").then(|| r#"{"badge":"nether"}"#.into())
        }
        fn seen(&self, server: &str, players: Vec<Seen>) {
            self.seen.lock().unwrap().push((server.into(), players));
        }
    }

    fn call(port: u16, method: &str, path: &str, body: &str) -> (u16, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let request = format!("{method} {path} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        stream.write_all(request.as_bytes()).unwrap();
        let mut out = Vec::new();
        stream.read_to_end(&mut out).unwrap();
        let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&out[..split]).to_string();
        let code = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (code, out[split + 4..].to_vec())
    }

    #[test]
    fn serves_peers_from_the_directory() {
        let dir = std::env::temp_dir().join(format!("rus-skin-dir-{}", std::process::id()));
        let profile = Profile { name: "Me".into(), uuid: offline_uuid("Me"), skin: None, cape: None };
        let server = Server::start(&dir, profile).unwrap();
        let mut png = Vec::new();
        image::RgbaImage::new(64, 64).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let clean = crate::texture_check::check(&png, crate::texture_check::Kind::Skin).unwrap();
        let mock = Arc::new(Mock { png: clean.png.clone(), hash: clean.sha256.clone(), seen: Mutex::new(Vec::new()) });
        server.set_directory(Some(mock.clone()));
        let port = server.port();

        let (code, body) =
            call(port, "GET", "/sessionserver/session/minecraft/profile/01234567-89ab-cdef-0123-456789abcdef", "");
        assert_eq!(code, 200);
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["name"], "Friend");
        let packed = value["properties"][0]["value"].as_str().unwrap();
        assert!(value["properties"][0]["signature"].as_str().is_some());
        let textures: Value = serde_json::from_slice(&BASE64.decode(packed).unwrap()).unwrap();
        assert_eq!(textures["textures"]["SKIN"]["metadata"]["model"], "slim");
        // a cape name that is not a hash never reaches a URL
        assert!(textures["textures"].get("CAPE").is_none());

        let (code, bytes) = call(port, "GET", &format!("/textures/{}", clean.sha256), "");
        assert_eq!((code, bytes), (200, clean.png.clone()));
        assert_eq!(call(port, "GET", "/textures/../../secret", "").0, 404);
        assert_eq!(
            call(port, "GET", "/sessionserver/session/minecraft/profile/ffffffffffffffffffffffffffffffff", "").0,
            204
        );
        assert_eq!(
            call(port, "GET", "/rus/card/0123456789abcdef0123456789abcdef", "").1,
            br#"{"badge":"nether"}"#.to_vec()
        );

        let seen = r#"{"server":"play.example.org:25565","players":[{"id":"0123456789abcdef0123456789abcdef","name":"Friend"},{"id":"bad"}]}"#;
        assert_eq!(call(port, "POST", "/rus/seen", seen).0, 204);
        let got = mock.seen.lock().unwrap().clone();
        assert_eq!(got[0].0, "play.example.org:25565");
        assert_eq!(got[0].1.len(), 1);
        assert_eq!(call(port, "POST", "/rus/seen", "nope").0, 400);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn uuids_are_normalised() {
        assert_eq!(plain_uuid("B50AD385-829D-3141-A216-7E7D7539BA7F").unwrap(), "b50ad385829d3141a2167e7d7539ba7f");
        assert!(plain_uuid("b50ad385").is_none());
        assert!(plain_uuid("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz").is_none());
    }
}
