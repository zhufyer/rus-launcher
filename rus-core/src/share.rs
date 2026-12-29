//! A player's own skin, cape and card, seen by other Rus players, with no
//! server of ours: the pictures travel through the BitTorrent Mainline DHT
//! (BEP 44 immutable items), and only between Rus players who are on the same
//! Minecraft server at the same time.
//!
//! Network only when it is needed:
//!   * The launcher never touches the DHT in its menus, in singleplayer, or on
//!     a server with no other Rus player.
//!   * The game's agent (rus-cosmetics.jar) hears other Rus players through the
//!     cape-bit beacon. Only then it writes `session/active.json` in the data
//!     folder (heartbeat every 10 s) with the share ids it heard. It deletes the
//!     file when the player leaves, or after 5 minutes with no other Rus player.
//!   * [`Service`] watches that file (a cheap local check every 2 s). While it is
//!     fresh, one background thread runs a DHT node: it publishes the player's
//!     own share (when the Share switch is on) and fetches the peers' share ids
//!     by their exact key. Never a scan, never a crawl. When the file goes away
//!     or goes stale (the game crashed), the node stops.
//!   * Fetched looks land in `cosmetics/cache/<hex>/` (written in a temp folder
//!     and renamed). A look already in the cache is used with no network at all.
//!
//! The agent itself never does network I/O; with the launcher closed or the DHT
//! blocked the game just keeps the pack look.
//!
//! On the wire (all immutable items, each value at most [`MAX_ITEM`] bytes):
//!   * chunk: up to 990 raw bytes of a picture;
//!   * index: bencoded `{h: <sha1 of every chunk, concatenated>, n: <length>}`;
//!   * manifest: bencoded `{c: cape index, k: card index, m: 1 if slim, s: skin index, v: 1}`.
//!
//! The share id is the manifest's BEP 44 target (sha1 of the bencoded value),
//! so the 20 bytes on the beacon name the whole look and nobody can change it.
//! Pictures are re-encoded before they are shared and again after they are
//! fetched: a skin is a 64x64 PNG (64x32 is converted), a cape a 2:1 PNG up to
//! 512x256, a card a 300x150 JPEG of at most 16 KB (a PNG in the cache).

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

/// Largest value of one DHT item (BEP 44 allows 1000 bytes, bencoded).
pub const MAX_ITEM: usize = 990;
/// Hashes in one index item: 45 * 20 = 900 bytes plus the framing.
const MAX_CHUNKS: usize = 45;
pub const SKIN_MAX: usize = 24 * 1024;
pub const CAPE_MAX: usize = 32 * 1024;
pub const CARD_MAX: usize = 16 * 1024;
pub const CARD_W: u32 = 300;
pub const CARD_H: u32 = 150;
/// The look cache's size cap; the oldest looks go first.
pub const CACHE_CAP: u64 = 50 * 1024 * 1024;
/// The agent writes a heartbeat every 10 s; older than this means the game is gone.
pub const SESSION_STALE: Duration = Duration::from_secs(60);
/// BEP 44 items live about two hours; publish again this often while a session runs.
pub const REPUBLISH: Duration = Duration::from_secs(30 * 60);
/// Attempts per peer id and server visit before giving up (the peer may have stopped sharing).
const MAX_TRIES: u32 = 7;

pub type ShareId = [u8; 20];

/// The switches in Settings > Cosmetics > My own. Saved in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Switches {
    /// Send my own look to other Rus players on the same server.
    pub share: bool,
    /// Show other players' own looks (fetching them needs the DHT).
    pub show_others: bool,
}

impl Default for Switches {
    fn default() -> Self {
        Self { share: true, show_others: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareError {
    NotAPicture,
    WrongSize(String),
    TooBig,
    Io(String),
}

impl std::fmt::Display for ShareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShareError::NotAPicture => write!(f, "That file is not a PNG or JPEG picture."),
            ShareError::WrongSize(s) => write!(f, "{s}"),
            ShareError::TooBig => write!(f, "That picture is too big to share."),
            ShareError::Io(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for ShareError {}

impl From<std::io::Error> for ShareError {
    fn from(e: std::io::Error) -> Self {
        ShareError::Io(e.to_string())
    }
}

// ------------------------------------------------------------------ pictures

fn decode(bytes: &[u8]) -> Result<image::RgbaImage, ShareError> {
    let mut reader =
        image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| ShareError::NotAPicture)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    match reader.format() {
        Some(image::ImageFormat::Png) | Some(image::ImageFormat::Jpeg) => {}
        _ => return Err(ShareError::NotAPicture),
    }
    Ok(reader.decode().map_err(|_| ShareError::NotAPicture)?.to_rgba8())
}

fn png(image: &image::RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(
        &mut out,
        image::codecs::png::CompressionType::Best,
        image::codecs::png::FilterType::Adaptive,
    );
    let _ = image::ImageEncoder::write_image(
        encoder,
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    );
    out
}

/// Minecraft's own conversion of an old 64x32 skin: the left arm and leg are
/// the mirrored right ones (SkinTextureDownloader.processLegacySkin).
fn legacy_to_modern(old: &image::RgbaImage) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(64, 64);
    image::imageops::overlay(&mut out, old, 0, 0);
    // (src x, src y, offset x, offset y, w, h), mirrored horizontally
    const COPIES: [(i32, i32, i32, i32, i32, i32); 12] = [
        (4, 16, 16, 32, 4, 4),
        (8, 16, 16, 32, 4, 4),
        (0, 20, 24, 32, 4, 12),
        (4, 20, 16, 32, 4, 12),
        (8, 20, 8, 32, 4, 12),
        (12, 20, 16, 32, 4, 12),
        (44, 16, -8, 32, 4, 4),
        (48, 16, -8, 32, 4, 4),
        (40, 20, 0, 32, 4, 12),
        (44, 20, -8, 32, 4, 12),
        (48, 20, -16, 32, 4, 12),
        (52, 20, -8, 32, 4, 12),
    ];
    for (sx, sy, ox, oy, w, h) in COPIES {
        for y in 0..h {
            for x in 0..w {
                let p = *old.get_pixel((sx + x) as u32, (sy + y) as u32);
                out.put_pixel((sx + ox + (w - 1 - x)) as u32, (sy + oy + y) as u32, p);
            }
        }
    }
    out
}

/// A skin to share: 64x64 (or old 64x32, converted), re-encoded as PNG.
pub fn prepare_skin(bytes: &[u8]) -> Result<Vec<u8>, ShareError> {
    let image = decode(bytes)?;
    let image = match image.dimensions() {
        (64, 64) => image,
        (64, 32) => legacy_to_modern(&image),
        (w, h) => {
            return Err(ShareError::WrongSize(format!(
                "A skin is 64×64 pixels (or the old 64×32); this one is {w}×{h}."
            )))
        }
    };
    let out = png(&image);
    if out.len() > SKIN_MAX {
        return Err(ShareError::TooBig);
    }
    Ok(out)
}

/// A cape to share: twice as wide as tall, 64x32 up to 512x256, as PNG.
pub fn prepare_cape(bytes: &[u8]) -> Result<Vec<u8>, ShareError> {
    let mut image = decode(bytes)?;
    let (w, h) = image.dimensions();
    if w != 2 * h || w < 64 || w % 64 != 0 {
        return Err(ShareError::WrongSize(format!(
            "A cape is twice as wide as tall, 64×32 or bigger (128×64, 256×128…); this one is {w}×{h}."
        )));
    }
    while image.width() > 512 {
        image = image::imageops::resize(&image, image.width() / 2, image.height() / 2, image::imageops::Nearest);
    }
    loop {
        let out = png(&image);
        if out.len() <= CAPE_MAX {
            return Ok(out);
        }
        if image.width() <= 64 {
            return Err(ShareError::TooBig);
        }
        image = image::imageops::resize(&image, image.width() / 2, image.height() / 2, image::imageops::Nearest);
    }
}

/// A card to share: any picture, cropped to 2:1 from its centre, 300x150,
/// as a JPEG of at most 16 KB.
pub fn prepare_card(bytes: &[u8]) -> Result<Vec<u8>, ShareError> {
    let image = decode(bytes)?;
    let (w, h) = image.dimensions();
    if w < 60 || h < 30 {
        return Err(ShareError::WrongSize(format!("A card picture needs at least 60×30 pixels; this one is {w}×{h}.")));
    }
    let (cw, ch) = if w >= 2 * h { (2 * h, h) } else { (w, w / 2) };
    let crop = image::imageops::crop_imm(&image, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image();
    let card = image::imageops::resize(&crop, CARD_W, CARD_H, image::imageops::Triangle);
    let rgb = image::DynamicImage::ImageRgba8(card).to_rgb8();
    for quality in (30..=90).rev().step_by(5) {
        let mut out = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        if image::ImageEncoder::write_image(encoder, rgb.as_raw(), CARD_W, CARD_H, image::ExtendedColorType::Rgb8)
            .is_ok()
            && out.len() <= CARD_MAX
        {
            return Ok(out);
        }
    }
    Err(ShareError::TooBig)
}

/// A fetched skin: must already be a 64x64 PNG; re-encoded so only pixels pass.
fn check_skin(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > SKIN_MAX || !bytes.starts_with(b"\x89PNG") {
        return None;
    }
    let image = decode(bytes).ok()?;
    (image.dimensions() == (64, 64)).then(|| png(&image))
}

fn check_cape(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > CAPE_MAX || !bytes.starts_with(b"\x89PNG") {
        return None;
    }
    let image = decode(bytes).ok()?;
    let (w, h) = image.dimensions();
    (w == 2 * h && (64..=512).contains(&w) && w % 64 == 0).then(|| png(&image))
}

/// A fetched card: a 300x150 JPEG; the game gets it as a PNG.
fn check_card(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > CARD_MAX || !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let image = decode(bytes).ok()?;
    (image.dimensions() == (CARD_W, CARD_H)).then(|| png(&image))
}

// ------------------------------------------------------------------ own look

/// The player's own look, prepared (see the `prepare_*` functions).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Look {
    pub skin: Option<Vec<u8>>,
    pub slim: bool,
    pub cape: Option<Vec<u8>>,
    /// JPEG.
    pub card: Option<Vec<u8>>,
}

impl Look {
    pub fn is_empty(&self) -> bool {
        self.skin.is_none() && self.cape.is_none() && self.card.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Skin,
    Cape,
    Card,
}

impl Part {
    fn file(self) -> &'static str {
        match self {
            Part::Skin => "skin.png",
            Part::Cape => "cape.png",
            Part::Card => "card.jpg",
        }
    }
}

pub fn own_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("cosmetics").join("own")
}

pub fn cache_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("cosmetics").join("cache")
}

pub fn session_file(data_dir: &Path) -> PathBuf {
    data_dir.join("session").join("active.json")
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct OwnMeta {
    #[serde(default)]
    slim: bool,
}

/// What the player picked as their own, from `cosmetics/own/`.
pub fn load_own(data_dir: &Path) -> Look {
    let dir = own_dir(data_dir);
    let read = |part: Part| std::fs::read(dir.join(part.file())).ok();
    let meta: OwnMeta =
        std::fs::read(dir.join("own.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    Look { skin: read(Part::Skin), slim: meta.slim, cape: read(Part::Cape), card: read(Part::Card) }
}

/// Prepares a picture from disk and keeps it as the player's own `part`.
pub fn set_own(data_dir: &Path, part: Part, source: &Path) -> Result<(), ShareError> {
    let bytes = std::fs::read(source)?;
    let prepared = match part {
        Part::Skin => prepare_skin(&bytes)?,
        Part::Cape => prepare_cape(&bytes)?,
        Part::Card => prepare_card(&bytes)?,
    };
    let dir = own_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    write_atomic(&dir.join(part.file()), &prepared)?;
    Ok(())
}

pub fn remove_own(data_dir: &Path, part: Part) -> std::io::Result<()> {
    match std::fs::remove_file(own_dir(data_dir).join(part.file())) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn set_own_slim(data_dir: &Path, slim: bool) -> std::io::Result<()> {
    let dir = own_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    write_atomic(&dir.join("own.json"), serde_json::to_string(&OwnMeta { slim }).unwrap_or_default().as_bytes())
}

/// Before a launch: puts the own look in the cache (so the player sees it with
/// no network) and returns the agent arguments to append, `,own=<hex>,share=..`
/// (empty when there is nothing to add).
pub fn agent_args(data_dir: &Path, switches: Switches) -> String {
    let mut out = String::new();
    let look = load_own(data_dir);
    if !look.is_empty() {
        let bundle = bundle(&look);
        let hex = hex(&bundle.id);
        if write_cache(data_dir, &bundle.id, &look_files(&look)).is_ok() {
            out.push_str(&format!(",own={hex},share={}", switches.share));
        }
    }
    if !switches.show_others {
        out.push_str(",others=false");
    }
    out
}

/// The cache files of a look: (skin png, cape png, card png, slim).
struct Files {
    skin: Option<Vec<u8>>,
    cape: Option<Vec<u8>>,
    card: Option<Vec<u8>>,
    slim: bool,
}

fn look_files(look: &Look) -> Files {
    Files {
        skin: look.skin.clone(),
        cape: look.cape.clone(),
        card: look.card.as_deref().and_then(|jpg| decode(jpg).ok()).map(|i| png(&i)),
        slim: look.slim,
    }
}

// ------------------------------------------------------------------ items

/// BEP 44 immutable target: sha1 of the bencoded value (`<len>:<bytes>`).
pub fn target(value: &[u8]) -> ShareId {
    let mut h = Sha1::new();
    h.update(format!("{}:", value.len()).as_bytes());
    h.update(value);
    h.finalize().into()
}

pub fn hex(id: &[u8]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// A 40-character lowercase hex id, else None (cache folders only ever take these).
pub fn unhex(s: &str) -> Option<ShareId> {
    if s.len() != 40 || !s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    let mut out = [0u8; 20];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Every item of a look, and its share id (the manifest's target).
#[derive(Debug, Clone)]
pub struct Bundle {
    pub id: ShareId,
    /// Chunks and indexes first, the manifest last.
    pub items: Vec<Vec<u8>>,
}

pub fn bundle(look: &Look) -> Bundle {
    let mut items = Vec::new();
    let mut manifest = BTreeMap::new();
    let blob = |bytes: &[u8], items: &mut Vec<Vec<u8>>| -> Bencode {
        let mut hashes = Vec::new();
        for chunk in bytes.chunks(MAX_ITEM) {
            hashes.extend_from_slice(&target(chunk));
            items.push(chunk.to_vec());
        }
        let mut index = BTreeMap::new();
        index.insert(b"h".to_vec(), Bencode::Bytes(hashes));
        index.insert(b"n".to_vec(), Bencode::Int(bytes.len() as i64));
        let index = Bencode::Dict(index).encode();
        let id = target(&index);
        items.push(index);
        Bencode::Bytes(id.to_vec())
    };
    if let Some(card) = &look.card {
        manifest.insert(b"k".to_vec(), blob(card, &mut items));
    }
    if let Some(cape) = &look.cape {
        manifest.insert(b"c".to_vec(), blob(cape, &mut items));
    }
    if let Some(skin) = &look.skin {
        manifest.insert(b"s".to_vec(), blob(skin, &mut items));
        manifest.insert(b"m".to_vec(), Bencode::Int(look.slim as i64));
    }
    manifest.insert(b"v".to_vec(), Bencode::Int(1));
    let manifest = Bencode::Dict(manifest).encode();
    let id = target(&manifest);
    items.push(manifest);
    Bundle { id, items }
}

/// Just enough bencode for our three item kinds (no lists).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Bencode {
    Int(i64),
    Bytes(Vec<u8>),
    Dict(BTreeMap<Vec<u8>, Bencode>),
}

impl Bencode {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Bencode::Int(i) => out.extend(format!("i{i}e").bytes()),
            Bencode::Bytes(b) => {
                out.extend(format!("{}:", b.len()).bytes());
                out.extend_from_slice(b);
            }
            Bencode::Dict(d) => {
                out.push(b'd');
                for (k, v) in d {
                    Bencode::Bytes(k.clone()).write(out);
                    v.write(out);
                }
                out.push(b'e');
            }
        }
    }

    fn decode(bytes: &[u8]) -> Option<Bencode> {
        let (value, rest) = Self::parse(bytes, 0)?;
        rest.is_empty().then_some(value)
    }

    fn parse(b: &[u8], depth: u8) -> Option<(Bencode, &[u8])> {
        if depth > 2 {
            return None;
        }
        match *b.first()? {
            b'i' => {
                let end = b.iter().position(|&c| c == b'e')?;
                let n = std::str::from_utf8(&b[1..end]).ok()?.parse().ok()?;
                Some((Bencode::Int(n), &b[end + 1..]))
            }
            b'0'..=b'9' => {
                let colon = b.iter().position(|&c| c == b':')?;
                let len: usize = std::str::from_utf8(&b[..colon]).ok()?.parse().ok()?;
                let start = colon + 1;
                let data = b.get(start..start.checked_add(len)?)?;
                Some((Bencode::Bytes(data.to_vec()), &b[start + len..]))
            }
            b'd' => {
                let mut rest = &b[1..];
                let mut map = BTreeMap::new();
                loop {
                    if *rest.first()? == b'e' {
                        return Some((Bencode::Dict(map), &rest[1..]));
                    }
                    let (Bencode::Bytes(key), r) = Self::parse(rest, depth + 1)? else { return None };
                    let (value, r) = Self::parse(r, depth + 1)?;
                    map.insert(key, value);
                    rest = r;
                }
            }
            _ => None,
        }
    }
}

fn dict_id(d: &BTreeMap<Vec<u8>, Bencode>, key: &[u8]) -> Option<ShareId> {
    match d.get(key)? {
        Bencode::Bytes(b) if b.len() == 20 => b.as_slice().try_into().ok(),
        _ => None,
    }
}

// ------------------------------------------------------------------ the network

/// What the worker needs from the DHT: store items, get items by exact key.
pub trait Net: Send {
    /// Stores every value; returns how many were stored.
    fn put_all(&self, values: &[Vec<u8>]) -> usize;
    /// Gets each target (None where nobody had it).
    fn get_all(&self, targets: &[ShareId]) -> Vec<Option<Vec<u8>>>;
    /// Nodes worth bootstrapping from next time.
    fn nodes(&self) -> Vec<String>;
}

/// A client-only Mainline DHT node (it answers nobody else's requests).
pub struct Mainline {
    dht: mainline::async_dht::AsyncDht,
}

#[derive(Debug, Clone)]
struct DenyAll;

impl mainline::RequestFilter for DenyAll {
    fn allow_request(&self, _: &mainline::RequestSpecific, _: std::net::SocketAddrV4) -> bool {
        false
    }
}

impl Mainline {
    /// `bootstrap`: None = the public bootstrap nodes plus `extra`; Some = only these (tests).
    pub fn start(bootstrap: Option<&[String]>, extra: &[String]) -> std::io::Result<Self> {
        let mut builder = mainline::Dht::builder();
        builder.server_settings(mainline::ServerSettings {
            max_info_hashes: 1,
            max_peers_per_info_hash: 1,
            max_immutable_values: 1,
            max_mutable_values: 1,
            filter: Box::new(DenyAll),
        });
        match bootstrap {
            Some(nodes) => {
                builder.bootstrap(nodes);
            }
            None if !extra.is_empty() => {
                builder.extra_bootstrap(extra);
            }
            None => {}
        }
        Ok(Self { dht: builder.build()?.as_async() })
    }
}

/// Runs futures side by side on this thread and waits for all of them.
fn join_all<F: Future>(futures: Vec<F>) -> Vec<F::Output> {
    let mut futures: Vec<Pin<Box<F>>> = futures.into_iter().map(Box::pin).collect();
    let mut out: Vec<Option<F::Output>> = futures.iter().map(|_| None).collect();
    futures_lite::future::block_on(std::future::poll_fn(|cx| {
        let mut pending = false;
        for (future, slot) in futures.iter_mut().zip(out.iter_mut()) {
            if slot.is_none() {
                match future.as_mut().poll(cx) {
                    Poll::Ready(v) => *slot = Some(v),
                    Poll::Pending => pending = true,
                }
            }
        }
        if pending {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    }));
    out.into_iter().flatten().collect()
}

/// At most this many DHT queries at once.
const PARALLEL: usize = 8;

impl Net for Mainline {
    fn put_all(&self, values: &[Vec<u8>]) -> usize {
        values
            .chunks(PARALLEL)
            .map(|batch| {
                join_all(batch.iter().map(|v| self.dht.put_immutable(v)).collect()).iter().filter(|r| r.is_ok()).count()
            })
            .sum()
    }

    fn get_all(&self, targets: &[ShareId]) -> Vec<Option<Vec<u8>>> {
        targets
            .chunks(PARALLEL)
            .flat_map(|batch| {
                join_all(batch.iter().map(|t| self.dht.get_immutable(mainline::Id::from(*t))).collect())
                    .into_iter()
                    .zip(batch)
                    // a value is only ever kept when it hashes to the key it was asked by
                    .map(|(v, t)| v.map(|v| v.to_vec()).filter(|v| target(v) == *t))
            })
            .collect()
    }

    fn nodes(&self) -> Vec<String> {
        futures_lite::future::block_on(self.dht.to_bootstrap())
    }
}

/// Publishes every item of a look; true when every item was stored.
pub fn publish(net: &dyn Net, bundle: &Bundle) -> bool {
    net.put_all(&bundle.items) == bundle.items.len()
}

/// Fetches and checks a look by its share id.
fn fetch(net: &dyn Net, id: &ShareId) -> Option<Files> {
    let manifest = net.get_all(&[*id]).pop()??;
    let Bencode::Dict(m) = Bencode::decode(&manifest)? else { return None };
    if m.get(b"v".as_slice()) != Some(&Bencode::Int(1)) {
        return None;
    }
    let blob = |key: &[u8], max: usize| -> Result<Option<Vec<u8>>, ()> {
        let Some(index_id) = dict_id(&m, key) else { return Ok(None) };
        let index = net.get_all(&[index_id]).pop().flatten().ok_or(())?;
        let Some(Bencode::Dict(index)) = Bencode::decode(&index) else { return Err(()) };
        let (Some(Bencode::Bytes(hashes)), Some(&Bencode::Int(len))) =
            (index.get(b"h".as_slice()), index.get(b"n".as_slice()))
        else {
            return Err(());
        };
        if len <= 0 || len as usize > max || hashes.len() % 20 != 0 || hashes.len() / 20 > MAX_CHUNKS {
            return Err(());
        }
        let targets: Vec<ShareId> = hashes.chunks(20).filter_map(|h| h.try_into().ok()).collect();
        let mut out = Vec::with_capacity(len as usize);
        for chunk in net.get_all(&targets) {
            out.extend(chunk.ok_or(())?);
        }
        if out.len() != len as usize {
            return Err(());
        }
        Ok(Some(out))
    };
    let skin = blob(b"s", SKIN_MAX).ok()?;
    let cape = blob(b"c", CAPE_MAX).ok()?;
    let card = blob(b"k", CARD_MAX).ok()?;
    let files = Files {
        skin: match skin {
            Some(b) => Some(check_skin(&b)?),
            None => None,
        },
        cape: match cape {
            Some(b) => Some(check_cape(&b)?),
            None => None,
        },
        card: match card {
            Some(b) => Some(check_card(&b)?),
            None => None,
        },
        slim: matches!(m.get(b"m".as_slice()), Some(Bencode::Int(1))),
    };
    (files.skin.is_some() || files.cape.is_some() || files.card.is_some()).then_some(files)
}

// ------------------------------------------------------------------ the cache

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Writes `cache/<hex>/` in a temp folder and renames it into place.
fn write_cache(data_dir: &Path, id: &ShareId, files: &Files) -> std::io::Result<()> {
    let root = cache_dir(data_dir);
    let dir = root.join(hex(id));
    if dir.join("meta.json").is_file() {
        touch(&dir);
        return Ok(());
    }
    std::fs::create_dir_all(&root)?;
    let tmp = root.join(format!(".{}-{}", hex(id), std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    for (name, bytes) in [("skin.png", &files.skin), ("cape.png", &files.cape), ("card.png", &files.card)] {
        if let Some(bytes) = bytes {
            std::fs::write(tmp.join(name), bytes)?;
        }
    }
    let meta = serde_json::json!({
        "skin": files.skin.is_some(),
        "cape": files.cape.is_some(),
        "card": files.card.is_some(),
        "slim": files.slim,
    });
    std::fs::write(tmp.join("meta.json"), meta.to_string())?;
    match std::fs::rename(&tmp, &dir) {
        Ok(()) => Ok(()),
        Err(_) if dir.join("meta.json").is_file() => {
            let _ = std::fs::remove_dir_all(&tmp);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            Err(e)
        }
    }
}

pub fn cached(data_dir: &Path, id: &ShareId) -> bool {
    cache_dir(data_dir).join(hex(id)).join("meta.json").is_file()
}

fn touch(dir: &Path) {
    if let Ok(f) = std::fs::File::options().append(true).open(dir.join("meta.json")) {
        let _ = f.set_modified(SystemTime::now());
    }
}

/// Removes the least recently used looks until the cache is under `cap` bytes;
/// `keep` (the own look, the current peers) always stays.
pub fn prune_cache(data_dir: &Path, cap: u64, keep: &[String]) {
    let Ok(read) = std::fs::read_dir(cache_dir(data_dir)) else { return };
    let mut entries: Vec<(SystemTime, u64, PathBuf, String)> = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        if unhex(&name).is_none() {
            // half-written temp folders from a crash
            if name.starts_with('.') {
                let _ = std::fs::remove_dir_all(&path);
            }
            continue;
        }
        let size: u64 = std::fs::read_dir(&path)
            .map(|r| r.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum())
            .unwrap_or(0);
        let used = std::fs::metadata(path.join("meta.json")).and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
        entries.push((used, size, path, name));
    }
    let mut total: u64 = entries.iter().map(|e| e.1).sum();
    entries.sort_by_key(|e| e.0);
    for (_, size, path, name) in entries {
        if total <= cap {
            break;
        }
        if keep.contains(&name) {
            continue;
        }
        if std::fs::remove_dir_all(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

// ------------------------------------------------------------------ the session

/// `session/active.json`, as the agent writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Session {
    #[serde(default)]
    pub server: String,
    /// The player's own share id when the Share switch is on, else "".
    #[serde(default)]
    pub share: String,
    #[serde(default)]
    pub peers: Vec<String>,
    #[serde(default = "yes")]
    pub others: bool,
    /// Unix ms of the last heartbeat.
    #[serde(default)]
    pub time: u64,
}

fn yes() -> bool {
    true
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// The session, when the file is there and its heartbeat is fresh.
pub fn read_session(data_dir: &Path, now_ms: u64) -> Option<Session> {
    let bytes = std::fs::read(session_file(data_dir)).ok()?;
    if bytes.len() > 64 * 1024 {
        return None;
    }
    let session: Session = serde_json::from_slice(&bytes).ok()?;
    let age = now_ms.saturating_sub(session.time);
    (session.time > 0 && age <= SESSION_STALE.as_millis() as u64 && session.time <= now_ms + 60_000).then_some(session)
}

// ------------------------------------------------------------------ the worker

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    /// No session: the network is off.
    #[default]
    Off,
    /// Another Rus player is on the server; the DHT node runs.
    On,
    /// The DHT node could not start (no network, a firewall).
    Blocked,
}

/// What Settings > Cosmetics shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    /// Share ids heard on the current server.
    pub peers: usize,
    /// Of those, the looks in the cache.
    pub ready: usize,
    /// The own look is published for this session.
    pub published: bool,
    /// How many times a DHT node was started since the launcher opened.
    pub starts: usize,
}

type Factory = Box<dyn FnMut(&[String]) -> std::io::Result<Box<dyn Net>> + Send>;

/// One step at a time, from the service thread (or a test).
pub struct Worker {
    data_dir: PathBuf,
    factory: Factory,
    net: Option<Box<dyn Net>>,
    server: String,
    published: Option<(ShareId, Instant)>,
    tries: HashMap<ShareId, (u32, Instant)>,
    start_failed: Option<Instant>,
    pub status: Arc<Mutex<Status>>,
}

impl Worker {
    pub fn new(data_dir: PathBuf, factory: Factory) -> Self {
        Self {
            data_dir,
            factory,
            net: None,
            server: String::new(),
            published: None,
            tries: HashMap::new(),
            start_failed: None,
            status: Arc::new(Mutex::new(Status::default())),
        }
    }

    fn set(&self, f: impl FnOnce(&mut Status)) {
        if let Ok(mut s) = self.status.lock() {
            f(&mut s);
        }
    }

    pub fn running(&self) -> bool {
        self.net.is_some()
    }

    /// Stops the node, keeping its routing table for a faster start next time.
    pub fn stop(&mut self) {
        if let Some(net) = self.net.take() {
            let nodes = net.nodes();
            if !nodes.is_empty() {
                let path = self.data_dir.join("cosmetics").join("dht-nodes.json");
                let _ = std::fs::create_dir_all(self.data_dir.join("cosmetics"));
                let _ = write_atomic(&path, serde_json::to_string(&nodes).unwrap_or_default().as_bytes());
            }
        }
        self.published = None;
        self.tries.clear();
        self.server.clear();
        self.set(|s| {
            s.state = State::Off;
            s.peers = 0;
            s.ready = 0;
            s.published = false;
        });
    }

    fn saved_nodes(&self) -> Vec<String> {
        std::fs::read(self.data_dir.join("cosmetics").join("dht-nodes.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
            .map(|mut v| {
                v.truncate(64);
                v
            })
            .unwrap_or_default()
    }

    /// One step: the session decides whether the node runs; then at most one
    /// publish or one fetch.
    pub fn step(&mut self, now: Instant, wall_ms: u64) {
        let Some(session) = read_session(&self.data_dir, wall_ms) else {
            if self.net.is_some() || self.status.lock().map(|s| s.state != State::Off).unwrap_or(false) {
                self.stop();
            }
            return;
        };
        let peers: Vec<ShareId> =
            if session.others { session.peers.iter().filter_map(|p| unhex(p)).collect() } else { Vec::new() };
        let own: Option<ShareId> = unhex(&session.share);
        let missing: Vec<ShareId> = peers.iter().copied().filter(|p| !cached(&self.data_dir, p)).collect();
        let ready = peers.len() - missing.len();
        for p in peers.iter().filter(|p| cached(&self.data_dir, p)) {
            touch(&cache_dir(&self.data_dir).join(hex(p)));
        }
        if session.server != self.server {
            // a new server visit: forget what failed on the last one
            self.server = session.server.clone();
            self.tries.clear();
            self.published = None;
        }
        let publish_due = own.is_some_and(|id| match self.published {
            Some((done, at)) => done != id || now.duration_since(at) >= REPUBLISH,
            None => true,
        });
        let fetch_next = missing.iter().copied().find(|id| match self.tries.get(id) {
            Some((n, next)) => *n < MAX_TRIES && now >= *next,
            None => true,
        });
        self.set(|s| {
            s.peers = peers.len();
            s.ready = ready;
        });
        if !publish_due && fetch_next.is_none() {
            // nothing to send or fetch: cached looks need no network
            if self.net.is_some() {
                self.set(|s| s.state = State::On);
            }
            return;
        }
        if self.net.is_none() {
            if self.start_failed.is_some_and(|at| now.duration_since(at) < Duration::from_secs(60)) {
                return;
            }
            let nodes = self.saved_nodes();
            match (self.factory)(&nodes) {
                Ok(net) => {
                    self.net = Some(net);
                    self.start_failed = None;
                    self.set(|s| {
                        s.state = State::On;
                        s.starts += 1;
                    });
                }
                Err(_) => {
                    self.start_failed = Some(now);
                    self.set(|s| s.state = State::Blocked);
                    return;
                }
            }
        }
        let Some(net) = self.net.as_deref() else { return };
        if publish_due {
            if let Some(id) = own {
                let look = load_own(&self.data_dir);
                let bundle = bundle(&look);
                if bundle.id == id && !look.is_empty() {
                    let ok = publish(net, &bundle);
                    // a partial publish is tried again in a minute
                    let at = if ok { now } else { now.checked_sub(REPUBLISH - Duration::from_secs(60)).unwrap_or(now) };
                    self.published = Some((id, at));
                    self.set(|s| s.published = ok);
                } else {
                    // the settings changed since the game started: the agent sends the old id
                    self.published = Some((id, now));
                }
            }
            return;
        }
        if let Some(id) = fetch_next {
            match fetch(net, &id) {
                Some(files) => {
                    if write_cache(&self.data_dir, &id, &files).is_ok() {
                        self.set(|s| s.ready += 1);
                        let mut keep: Vec<String> = peers.iter().map(|p| hex(p)).collect();
                        if let Some(own) = own {
                            keep.push(hex(&own));
                        }
                        prune_cache(&self.data_dir, CACHE_CAP, &keep);
                    }
                    self.tries.remove(&id);
                }
                None => {
                    // the peer may still be publishing: 30 s, 60 s, 2 min, ... up to 10 min
                    let n = self.tries.get(&id).map_or(0, |t| t.0) + 1;
                    let wait = Duration::from_secs((30u64 << (n - 1).min(5)).min(600));
                    self.tries.insert(id, (n, now + wait));
                }
            }
        }
    }
}

/// The background service the launcher keeps for its whole life. It only reads
/// one small local file every 2 s until a game reports another Rus player.
pub struct Service {
    pub status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
}

impl Service {
    pub fn start(data_dir: PathBuf) -> Self {
        let factory: Factory = Box::new(|extra: &[String]| -> std::io::Result<Box<dyn Net>> {
            Ok(Box::new(Mainline::start(None, extra)?))
        });
        Self::with_factory(data_dir, factory)
    }

    pub fn with_factory(data_dir: PathBuf, factory: Factory) -> Self {
        let mut worker = Worker::new(data_dir, factory);
        let status = worker.status.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let _ = std::thread::Builder::new().name("rus-share".into()).spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                worker.step(Instant::now(), now_ms());
                std::thread::sleep(Duration::from_secs(2));
            }
            worker.stop();
        });
        Self { status, stop }
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rus-share-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn skin_png(seed: u8) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba([x as u8 * 4, y as u8 * 4, seed, 255]));
        png(&img)
    }

    fn cape_png() -> Vec<u8> {
        png(&image::RgbaImage::from_fn(128, 64, |x, y| image::Rgba([200, x as u8, y as u8, 255])))
    }

    fn photo() -> Vec<u8> {
        png(&image::RgbaImage::from_fn(800, 300, |x, y| image::Rgba([(x / 4) as u8, (y / 2) as u8, 90, 255])))
    }

    fn sample_look() -> Look {
        Look {
            skin: Some(prepare_skin(&skin_png(7)).unwrap()),
            slim: true,
            cape: Some(prepare_cape(&cape_png()).unwrap()),
            card: Some(prepare_card(&photo()).unwrap()),
        }
    }

    fn write_session(dir: &Path, share: &str, peers: &[String], time: u64) {
        let body = serde_json::json!({"v":1,"server":"ab","share":share,"others":true,"peers":peers,"time":time});
        std::fs::create_dir_all(dir.join("session")).unwrap();
        std::fs::write(session_file(dir), body.to_string()).unwrap();
    }

    /// A DHT in memory, counting what it is asked.
    #[derive(Clone, Default)]
    struct FakeNet {
        store: Arc<Mutex<HashMap<ShareId, Vec<u8>>>>,
        gets: Arc<AtomicUsize>,
    }

    impl Net for FakeNet {
        fn put_all(&self, values: &[Vec<u8>]) -> usize {
            let mut s = self.store.lock().unwrap();
            for v in values {
                s.insert(target(v), v.clone());
            }
            values.len()
        }
        fn get_all(&self, targets: &[ShareId]) -> Vec<Option<Vec<u8>>> {
            self.gets.fetch_add(targets.len(), Ordering::Relaxed);
            let s = self.store.lock().unwrap();
            targets.iter().map(|t| s.get(t).cloned()).collect()
        }
        fn nodes(&self) -> Vec<String> {
            Vec::new()
        }
    }

    fn counting(net: FakeNet, starts: Arc<AtomicUsize>) -> Factory {
        Box::new(move |_: &[String]| {
            starts.fetch_add(1, Ordering::Relaxed);
            Ok(Box::new(net.clone()) as Box<dyn Net>)
        })
    }

    #[test]
    fn pictures_are_prepared() {
        let legacy = png(&image::RgbaImage::from_fn(64, 32, |x, _| image::Rgba([x as u8, 0, 0, 255])));
        let skin = prepare_skin(&legacy).unwrap();
        let img = decode(&skin).unwrap();
        assert_eq!(img.dimensions(), (64, 64));
        // the left leg is the mirrored right leg: right leg front (4..8, 20..32) -> (20..24, 52..64)
        assert_eq!(img.get_pixel(20, 52)[0], 7);
        assert!(matches!(prepare_skin(&cape_png()), Err(ShareError::WrongSize(_))));
        assert!(matches!(prepare_cape(&skin_png(1)), Err(ShareError::WrongSize(_))));
        assert!(prepare_skin(b"not a picture").is_err());
        let card = prepare_card(&photo()).unwrap();
        assert!(card.len() <= CARD_MAX && card.starts_with(&[0xFF, 0xD8]));
        assert_eq!(decode(&card).unwrap().dimensions(), (CARD_W, CARD_H));
        assert!(check_card(&card).is_some() && check_skin(&skin).is_some());
    }

    #[test]
    fn items_fit_and_ids_are_stable() {
        let look = sample_look();
        let a = bundle(&look);
        let b = bundle(&look);
        assert_eq!(a.id, b.id, "same look, same share id");
        assert!(a.items.iter().all(|i| i.len() <= MAX_ITEM), "every item fits BEP 44");
        assert_eq!(target(a.items.last().unwrap()), a.id, "the id is the manifest's target");
        let other = Look { slim: false, ..look };
        assert_ne!(bundle(&other).id, a.id);
        assert_eq!(unhex(&hex(&a.id)), Some(a.id));
        assert_eq!(unhex("../../etc/passwd/xxxxxxxxxxxxxxxxxxxxxxx"), None);
        assert_eq!(unhex(&hex(&a.id).to_uppercase()), None, "cache names are lowercase hex only");
    }

    #[test]
    fn nothing_starts_without_an_active_session() {
        let dir = temp("idle");
        let starts = Arc::new(AtomicUsize::new(0));
        let net = FakeNet::default();
        let mut w = Worker::new(dir.clone(), counting(net.clone(), starts.clone()));
        let now = Instant::now();
        for i in 0..5 {
            w.step(now + Duration::from_secs(i * 2), now_ms());
        }
        assert_eq!(starts.load(Ordering::Relaxed), 0, "no session file: no DHT node");
        // a stale heartbeat (game crashed) does not count either
        write_session(&dir, "", &[hex(&[1; 20])], now_ms() - 120_000);
        w.step(now, now_ms());
        assert_eq!(starts.load(Ordering::Relaxed), 0, "stale session: no DHT node");
        // a fresh session whose peers are all cached needs no network
        let look = sample_look();
        let id = bundle(&look).id;
        write_cache(&dir, &id, &look_files(&look)).unwrap();
        write_session(&dir, "", &[hex(&id)], now_ms());
        w.step(now, now_ms());
        assert_eq!(starts.load(Ordering::Relaxed), 0, "cached peers: no DHT node");
        assert_eq!(net.gets.load(Ordering::Relaxed), 0);
        assert_eq!(w.status.lock().unwrap().ready, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_starts_and_stops_the_node() {
        let a = temp("pub");
        let b = temp("sub");
        let net = FakeNet::default();
        let starts = Arc::new(AtomicUsize::new(0));
        // player A shares their own look
        let look = sample_look();
        std::fs::create_dir_all(own_dir(&a)).unwrap();
        std::fs::write(own_dir(&a).join("skin.png"), look.skin.as_ref().unwrap()).unwrap();
        std::fs::write(own_dir(&a).join("cape.png"), look.cape.as_ref().unwrap()).unwrap();
        std::fs::write(own_dir(&a).join("card.jpg"), look.card.as_ref().unwrap()).unwrap();
        set_own_slim(&a, true).unwrap();
        let args = agent_args(&a, Switches::default());
        let id = bundle(&load_own(&a)).id;
        assert_eq!(args, format!(",own={},share=true", hex(&id)));
        assert!(cached(&a, &id), "own look in the cache before the game starts");
        let mut wa = Worker::new(a.clone(), counting(net.clone(), starts.clone()));
        let now = Instant::now();
        write_session(&a, &hex(&id), &[hex(&[9; 20])], now_ms());
        wa.step(now, now_ms());
        assert!(wa.running() && wa.status.lock().unwrap().published);
        // player B hears A's id and fetches it
        let mut wb = Worker::new(b.clone(), counting(net.clone(), starts.clone()));
        write_session(&b, "", &[hex(&id)], now_ms());
        wb.step(now, now_ms());
        assert!(cached(&b, &id));
        let meta = std::fs::read_to_string(cache_dir(&b).join(hex(&id)).join("meta.json")).unwrap();
        assert!(meta.contains("\"slim\":true") && meta.contains("\"card\":true"), "{meta}");
        assert!(cache_dir(&b).join(hex(&id)).join("card.png").is_file(), "card arrives as a PNG");
        // B leaves the server: the node stops
        std::fs::remove_file(session_file(&b)).unwrap();
        wb.step(now, now_ms());
        assert!(!wb.running() && wb.status.lock().unwrap().state == State::Off);
        assert_eq!(starts.load(Ordering::Relaxed), 2);
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn bad_values_are_refused() {
        let dir = temp("bad");
        let net = FakeNet::default();
        // a manifest pointing at a "skin" that is not a picture
        let junk = vec![7u8; 500];
        let mut index = BTreeMap::new();
        index.insert(b"h".to_vec(), Bencode::Bytes(target(&junk).to_vec()));
        index.insert(b"n".to_vec(), Bencode::Int(500));
        let index = Bencode::Dict(index).encode();
        let mut m = BTreeMap::new();
        m.insert(b"s".to_vec(), Bencode::Bytes(target(&index).to_vec()));
        m.insert(b"v".to_vec(), Bencode::Int(1));
        let manifest = Bencode::Dict(m).encode();
        net.put_all(&[junk, index, manifest.clone()]);
        let id = target(&manifest);
        assert!(fetch(&net, &id).is_none());
        let mut w = Worker::new(dir.clone(), counting(net, Arc::new(AtomicUsize::new(0))));
        write_session(&dir, "", &[hex(&id)], now_ms());
        w.step(Instant::now(), now_ms());
        assert!(!cached(&dir, &id));
        // and it is not asked again right away
        assert!(w.tries.get(&id).is_some_and(|t| t.0 == 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_is_capped_oldest_first() {
        let dir = temp("lru");
        for i in 0..4u8 {
            let id = [i; 20];
            let files = Files { skin: Some(vec![0; 1000]), cape: None, card: None, slim: false };
            write_cache(&dir, &id, &files).unwrap();
            let f =
                std::fs::File::options().append(true).open(cache_dir(&dir).join(hex(&id)).join("meta.json")).unwrap();
            f.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000 + i as u64)).unwrap();
        }
        prune_cache(&dir, 2500, &[hex(&[0; 20])]);
        assert!(cached(&dir, &[0; 20]), "kept even though oldest");
        assert!(!cached(&dir, &[1; 20]) && !cached(&dir, &[2; 20]));
        assert!(cached(&dir, &[3; 20]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The real Mainline code on a local test network: publish, then fetch by key.
    #[test]
    // The local testnet timed out storing an item on the Windows CI runner (2026-12-29, 0.5.5);
    // it passes on Linux. Kept on Linux; the real service retries failed puts anyway.
    #[cfg_attr(windows, ignore = "local DHT testnet is flaky on the Windows CI runner")]
    fn testnet_publish_then_fetch() {
        let testnet = mainline::Testnet::builder(10).build().unwrap();
        let publisher = Mainline::start(Some(&testnet.bootstrap), &[]).unwrap();
        let fetcher = Mainline::start(Some(&testnet.bootstrap), &[]).unwrap();
        let look = sample_look();
        let bundle = bundle(&look);
        // immutable items: storing again is harmless, so allow for a slow node like the service does
        assert!((0..3).any(|_| publish(&publisher, &bundle)), "every item stored");
        let files = fetch(&fetcher, &bundle.id).expect("fetched by its share id");
        assert_eq!(files.skin.as_deref().map(|s| decode(s).unwrap()), look.skin.as_deref().map(|s| decode(s).unwrap()));
        assert!(files.slim && files.cape.is_some() && files.card.is_some());
        assert!(fetch(&fetcher, &[0xEE; 20]).is_none(), "an unknown id finds nothing");
    }
}
