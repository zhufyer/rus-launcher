//! The libp2p node.
//!
//! One background thread runs a single-threaded Tokio runtime and the
//! swarm; the launcher talks to it through a [`Handle`] (commands in, events
//! out, both plain channels). The swarm combines:
//!
//! * **Kademlia** (`/rus/kad/1.0.0`): the DHT. Key `rus/1/card/<uuid>` (and
//!   `adv/`) maps to the player's signed [`Envelope`]. Inbound puts are
//!   filtered: a record is only kept if it passes [`Store::put`].
//! * **gossipsub**: one topic per Minecraft server, `rus/1/server/<sha256 of
//!   the lowercased host:port>`. Players on the same server announce their
//!   card there, so co-players find each other in seconds without the DHT.
//! * **request-response** (`/rus/fetch/1`, CBOR): content-addressed fetch of
//!   PNGs by SHA-256, and of records by UUID, straight from a peer.
//! * **mDNS** for players on the same LAN, which works with no bootstrap
//!   node at all.
//! * **relay client + DCUtR**: behind NAT the node reserves a slot on a relay
//!   (any bootstrap node that runs relay v2) and upgrades to a direct
//!   connection by hole punching where the NATs allow it.
//! * **identify** and **ping** to learn addresses and keep connections live.
//!
//! The node key is the player's own ed25519 key ([`Identity`]), so the
//! `PeerId` that announces a card is the key that signed it.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver as StdReceiver, Sender as StdSender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use libp2p::kad::store::RecordStore as _;
use libp2p::kad::{self, store::MemoryStore, GetRecordOk, PeerRecord, QueryResult, Quorum, Record, StoreInserts};
use libp2p::multiaddr::Protocol;
use libp2p::request_response::{self, ProtocolSupport};
use libp2p::swarm::behaviour::toggle::Toggle;
use libp2p::swarm::{NetworkBehaviour, SwarmEvent};
use libp2p::{
    dcutr, gossipsub, identify, mdns, noise, ping, relay, tcp, yamux, Multiaddr, PeerId, StreamProtocol, Swarm,
};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use rus_core::error::{Error, Result};
use rus_core::identity::Identity;
use rus_core::texture_check::Kind as TextureKind;

use crate::limit::Limiter;
use crate::record::{Envelope, Kind};
use crate::store::{Put, Sighting, Store};

pub const KAD_PROTOCOL: &str = "/rus/kad/1.0.0";
pub const FETCH_PROTOCOL: &str = "/rus/fetch/1";
pub const IDENTIFY_PROTOCOL: &str = "/rus/id/1";

/// How the node starts.
#[derive(Debug, Clone)]
pub struct Config {
    /// `/ip4/…/tcp/…/p2p/<peer id>` of nodes to join the DHT through. May
    /// be empty: LAN discovery still works.
    pub bootstrap: Vec<String>,
    /// Where to listen; port 0 picks one.
    pub listen: Vec<String>,
    pub mdns: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { bootstrap: Vec::new(), listen: vec!["/ip4/0.0.0.0/tcp/0".into()], mdns: true }
    }
}

/// What the launcher asks of the node.
#[derive(Debug, Clone)]
pub enum Command {
    /// Our own card (and progress): keep, put in the DHT, announce.
    Publish {
        card: Envelope,
        adv: Option<Envelope>,
    },
    /// We are playing on this server: join its topic and announce there.
    JoinServer(String),
    LeaveServer,
    /// Find this player's card (and its textures).
    Want(String),
    Dial(String),
    Stop,
}

/// What the node tells the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Listening(String),
    Peers(usize),
    /// A card was stored or its textures arrived: redraw it.
    Updated(String),
    Warning(String),
}

/// Requests between peers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Request {
    Blob(String),
    Record { kind: Kind, uuid: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Response {
    Blob(Vec<u8>),
    Record(Vec<u8>),
    None,
}

// the derive matches on behaviours whose events can never happen, which
// rustc reports as unreachable code inside the macro's output
#[allow(unreachable_code)]
mod wire {
    use super::*;

    #[derive(NetworkBehaviour)]
    pub(super) struct Behaviour {
        pub(super) kad: kad::Behaviour<MemoryStore>,
        pub(super) gossip: gossipsub::Behaviour,
        pub(super) fetch: request_response::cbor::Behaviour<Request, Response>,
        pub(super) mdns: Toggle<mdns::tokio::Behaviour>,
        pub(super) relay: relay::client::Behaviour,
        pub(super) dcutr: dcutr::Behaviour,
        pub(super) identify: identify::Behaviour,
        pub(super) ping: ping::Behaviour,
    }
}
use wire::{Behaviour, BehaviourEvent};

/// The launcher's grip on the node.
pub struct Handle {
    commands: UnboundedSender<Command>,
    pub events: StdReceiver<Event>,
    pub peer_id: String,
}

impl Handle {
    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
    }
}

/// Starts the node on its own thread. `wake` is called after every event so
/// the UI repaints.
pub fn start(
    identity: &Identity,
    store: Arc<Store>,
    config: Config,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
) -> Result<Handle> {
    let mut seed = identity.seed();
    let key = libp2p::identity::Keypair::ed25519_from_bytes(&mut seed)
        .map_err(|e| Error::Other(format!("The P2P key could not be used ({e}).")))?;
    let peer_id = key.public().to_peer_id();
    let (commands, rx) = unbounded_channel();
    let (events_tx, events) = std::sync::mpsc::channel();
    let (sight_tx, sight_rx) = std::sync::mpsc::channel();
    store.set_sightings(Some(sight_tx));
    std::thread::Builder::new()
        .name("rus-p2p".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = events_tx.send(Event::Warning(format!("P2P could not start ({e}).")));
                    return;
                }
            };
            runtime.block_on(async move {
                let notify = Notify { tx: events_tx, wake };
                match build(key, &config) {
                    Ok(swarm) => run(swarm, store, config, rx, sight_rx, notify).await,
                    Err(e) => notify.send(Event::Warning(e.to_string())),
                }
            });
        })
        .map_err(|_| Error::Other("Could not start the P2P thread.".into()))?;
    Ok(Handle { commands, events, peer_id: peer_id.to_string() })
}

struct Notify {
    tx: StdSender<Event>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Notify {
    fn send(&self, event: Event) {
        let _ = self.tx.send(event);
        if let Some(wake) = &self.wake {
            wake();
        }
    }
}

fn build(key: libp2p::identity::Keypair, config: &Config) -> Result<Swarm<Behaviour>> {
    let fail = |what: &str, e: String| Error::Other(format!("P2P {what} failed ({e})."));
    let use_mdns = config.mdns;
    let swarm = libp2p::SwarmBuilder::with_existing_identity(key)
        .with_tokio()
        .with_tcp(tcp::Config::default().nodelay(true), noise::Config::new, yamux::Config::default)
        .map_err(|e| fail("transport", e.to_string()))?
        .with_dns()
        .map_err(|e| fail("dns", e.to_string()))?
        .with_relay_client(noise::Config::new, yamux::Config::default)
        .map_err(|e| fail("relay", e.to_string()))?
        .with_behaviour(|key, relay| {
            let peer_id = key.public().to_peer_id();
            let mut kad_config = kad::Config::new(StreamProtocol::new(KAD_PROTOCOL));
            kad_config.set_record_filtering(StoreInserts::FilterBoth);
            kad_config.set_max_packet_size(crate::record::MAX_ADV + 4096);
            kad_config.set_record_ttl(Some(Duration::from_secs(48 * 3600)));
            kad_config.set_publication_interval(Some(Duration::from_secs(12 * 3600)));
            let mut kad = kad::Behaviour::with_config(peer_id, MemoryStore::new(peer_id), kad_config);
            kad.set_mode(Some(kad::Mode::Server));
            let gossip_config = gossipsub::ConfigBuilder::default()
                .heartbeat_interval(Duration::from_secs(5))
                .validation_mode(gossipsub::ValidationMode::Strict)
                .max_transmit_size(crate::record::MAX_CARD + 2048)
                .build()
                .map_err(|e| e.to_string())?;
            let gossip = gossipsub::Behaviour::new(gossipsub::MessageAuthenticity::Signed(key.clone()), gossip_config)
                .map_err(|e| e.to_string())?;
            let codec = request_response::cbor::codec::Codec::default()
                .set_request_size_maximum(4096)
                .set_response_size_maximum((crate::record::MAX_ADV + 4096) as u64);
            let fetch = request_response::Behaviour::with_codec(
                codec,
                [(StreamProtocol::new(FETCH_PROTOCOL), ProtocolSupport::Full)],
                request_response::Config::default().with_request_timeout(Duration::from_secs(15)),
            );
            let mdns = if use_mdns { mdns::tokio::Behaviour::new(mdns::Config::default(), peer_id).ok() } else { None };
            Ok(Behaviour {
                kad,
                gossip,
                fetch,
                mdns: Toggle::from(mdns),
                relay,
                dcutr: dcutr::Behaviour::new(peer_id),
                identify: identify::Behaviour::new(identify::Config::new(IDENTIFY_PROTOCOL.into(), key.public())),
                ping: ping::Behaviour::default(),
            })
        })
        .map_err(|e| fail("setup", e.to_string()))?
        .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(120)))
        .build();
    Ok(swarm)
}

/// The DHT key of a record.
fn dht_key(kind: Kind, uuid: &str) -> kad::RecordKey {
    kad::RecordKey::new(&kind.key(uuid))
}

/// The gossip topic of a server address, so the address itself is not
/// broadcast to the network.
pub fn server_topic(address: &str) -> gossipsub::IdentTopic {
    let normal = address.trim().to_ascii_lowercase();
    let normal = if normal.contains(':') { normal } else { format!("{normal}:25565") };
    gossipsub::IdentTopic::new(format!("rus/1/server/{}", rus_core::texture_check::sha256_hex(normal.as_bytes())))
}

struct State {
    store: Arc<Store>,
    notify: Notify,
    own: Option<(Envelope, Option<Envelope>)>,
    topic: Option<gossipsub::IdentTopic>,
    limits: Limiter<PeerId>,
    /// textures asked for and from whom, so a reply is only taken if asked
    pending_blobs: HashSet<String>,
    /// UUIDs looked up recently, so the agent's list does not flood the DHT
    wanted: HashMap<String, Instant>,
    relayed: HashSet<PeerId>,
    bootstrap: HashSet<PeerId>,
}

async fn run(
    mut swarm: Swarm<Behaviour>,
    store: Arc<Store>,
    config: Config,
    mut commands: UnboundedReceiver<Command>,
    sightings: StdReceiver<Sighting>,
    notify: Notify,
) {
    for addr in &config.listen {
        if let Ok(addr) = addr.parse::<Multiaddr>() {
            if let Err(e) = swarm.listen_on(addr) {
                notify.send(Event::Warning(format!("P2P could not listen ({e}).")));
            }
        }
    }
    let mut state = State {
        store,
        notify,
        own: None,
        topic: None,
        limits: Limiter::new(40, 4.0),
        pending_blobs: HashSet::new(),
        wanted: HashMap::new(),
        relayed: HashSet::new(),
        bootstrap: HashSet::new(),
    };
    for text in &config.bootstrap {
        let Ok(addr) = text.parse::<Multiaddr>() else {
            state.notify.send(Event::Warning(format!("{text} is not a node address.")));
            continue;
        };
        if let Some(Protocol::P2p(peer)) = addr.iter().last() {
            swarm.behaviour_mut().kad.add_address(&peer, addr.clone());
            state.bootstrap.insert(peer);
        }
        let _ = swarm.dial(addr);
    }
    if !state.bootstrap.is_empty() {
        let _ = swarm.behaviour_mut().kad.bootstrap();
    }
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    let mut announce = tokio::time::interval(Duration::from_secs(300));
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                None | Some(Command::Stop) => break,
                Some(command) => on_command(&mut swarm, &mut state, command),
            },
            event = swarm.select_next_some() => on_swarm(&mut swarm, &mut state, event),
            _ = tick.tick() => {
                while let Ok(sighting) = sightings.try_recv() {
                    on_sighting(&mut swarm, &mut state, sighting);
                }
            }
            _ = announce.tick() => announce_own(&mut swarm, &mut state),
        }
    }
}

fn announce_own(swarm: &mut Swarm<Behaviour>, state: &mut State) {
    let (Some((card, _)), Some(topic)) = (state.own.as_ref(), state.topic.as_ref()) else { return };
    // "insufficient peers" just means nobody else is on the server yet
    let _ = swarm.behaviour_mut().gossip.publish(topic.clone(), card.to_bytes());
}

fn on_command(swarm: &mut Swarm<Behaviour>, state: &mut State, command: Command) {
    match command {
        Command::Publish { card, adv } => {
            for envelope in std::iter::once(&card).chain(adv.iter()) {
                let _ = state.store.put(envelope.clone());
                let record = Record::new(dht_key(envelope.kind, &envelope.uuid), envelope.to_bytes());
                let _ = swarm.behaviour_mut().kad.store_mut().put(record.clone());
                let _ = swarm.behaviour_mut().kad.put_record(record, Quorum::One);
            }
            state.own = Some((card, adv));
            announce_own(swarm, state);
        }
        Command::JoinServer(address) => {
            let topic = server_topic(&address);
            if state.topic.as_ref().map(|t| t.hash()) != Some(topic.hash()) {
                if let Some(old) = state.topic.take() {
                    swarm.behaviour_mut().gossip.unsubscribe(&old);
                }
                let _ = swarm.behaviour_mut().gossip.subscribe(&topic);
                state.topic = Some(topic);
            }
            announce_own(swarm, state);
        }
        Command::LeaveServer => {
            if let Some(old) = state.topic.take() {
                swarm.behaviour_mut().gossip.unsubscribe(&old);
            }
        }
        Command::Want(uuid) => want(swarm, state, &uuid),
        Command::Dial(addr) => {
            if let Ok(addr) = addr.parse::<Multiaddr>() {
                let _ = swarm.dial(addr);
            }
        }
        Command::Stop => {}
    }
}

fn want(swarm: &mut Swarm<Behaviour>, state: &mut State, uuid: &str) {
    if rus_core::skin::plain_uuid(uuid).as_deref() != Some(uuid) {
        return;
    }
    let now = Instant::now();
    if state.wanted.get(uuid).is_some_and(|at| now.duration_since(*at) < Duration::from_secs(120)) {
        return;
    }
    state.wanted.insert(uuid.to_string(), now);
    swarm.behaviour_mut().kad.get_record(dht_key(Kind::Card, uuid));
    // and ask everyone we are connected to: on a LAN or a small server
    // that is faster than any DHT walk
    let peers: Vec<PeerId> = swarm.connected_peers().copied().take(16).collect();
    for peer in peers {
        swarm.behaviour_mut().fetch.send_request(&peer, Request::Record { kind: Kind::Card, uuid: uuid.to_string() });
    }
}

fn on_sighting(swarm: &mut Swarm<Behaviour>, state: &mut State, sighting: Sighting) {
    if !sighting.server.is_empty() {
        on_command(swarm, state, Command::JoinServer(sighting.server.clone()));
    }
    for player in sighting.players.iter().take(100) {
        let fresh = state.store.get(&player.uuid, Kind::Card).is_some_and(|e| {
            let age = (rus_core::now().max(0) as u64 * 1000).saturating_sub(e.seq);
            age < 6 * 3600 * 1000
        });
        if !fresh {
            want(swarm, state, &player.uuid);
        }
    }
}

/// Takes a record from the network; asks `from` for its textures.
fn take_record(swarm: &mut Swarm<Behaviour>, state: &mut State, bytes: &[u8], from: Option<PeerId>) -> bool {
    let Ok(envelope) = Envelope::open(bytes) else { return false };
    let uuid = envelope.uuid.clone();
    let card = envelope.card();
    match state.store.put(envelope) {
        Ok(Put::Stored) => state.notify.send(Event::Updated(uuid.clone())),
        Ok(Put::Older) => {}
        _ => return false,
    }
    if let (Some(card), Some(peer)) = (card, from) {
        let hashes = card.skin.map(|s| s.sha256).into_iter().chain(card.cape);
        for hash in hashes {
            if !state.store.has_blob(&hash) && state.pending_blobs.insert(hash.clone()) {
                swarm.behaviour_mut().fetch.send_request(&peer, Request::Blob(hash));
            }
        }
    }
    true
}

fn on_swarm(swarm: &mut Swarm<Behaviour>, state: &mut State, event: SwarmEvent<BehaviourEvent>) {
    match event {
        SwarmEvent::NewListenAddr { address, .. } => state.notify.send(Event::Listening(address.to_string())),
        SwarmEvent::ConnectionEstablished { peer_id, endpoint, .. } => {
            state.notify.send(Event::Peers(swarm.connected_peers().count()));
            // behind NAT: take a relay slot on the bootstrap node we reached
            if state.bootstrap.contains(&peer_id) && state.relayed.insert(peer_id) {
                let circuit = endpoint.get_remote_address().clone().with(Protocol::P2pCircuit);
                let _ = swarm.listen_on(circuit);
            }
        }
        SwarmEvent::ConnectionClosed { .. } => state.notify.send(Event::Peers(swarm.connected_peers().count())),
        SwarmEvent::Behaviour(event) => on_behaviour(swarm, state, event),
        _ => {}
    }
}

fn on_behaviour(swarm: &mut Swarm<Behaviour>, state: &mut State, event: BehaviourEvent) {
    match event {
        BehaviourEvent::Mdns(mdns::Event::Discovered(list)) => {
            for (peer, addr) in list {
                swarm.behaviour_mut().kad.add_address(&peer, addr.clone());
                let _ = swarm.dial(addr);
            }
        }
        BehaviourEvent::Identify(identify::Event::Received { peer_id, info, .. }) => {
            for addr in info.listen_addrs.into_iter().take(8) {
                swarm.behaviour_mut().kad.add_address(&peer_id, addr);
            }
        }
        BehaviourEvent::Gossip(gossipsub::Event::Message { propagation_source, message, .. }) => {
            if state.limits.allow(&propagation_source) {
                let from = message.source.or(Some(propagation_source));
                take_record(swarm, state, &message.data, from);
            }
        }
        BehaviourEvent::Kad(kad::Event::InboundRequest {
            request: kad::InboundRequest::PutRecord { source, record: Some(record), .. },
        }) => {
            // FilterBoth: nothing enters the DHT store we did not check
            if state.limits.allow(&source) && take_record(swarm, state, &record.value, Some(source)) {
                let _ = swarm.behaviour_mut().kad.store_mut().put(record);
            }
        }
        BehaviourEvent::Kad(kad::Event::OutboundQueryProgressed {
            result: QueryResult::GetRecord(Ok(GetRecordOk::FoundRecord(PeerRecord { peer, record }))),
            ..
        }) => {
            let from = peer.or(record.publisher);
            take_record(swarm, state, &record.value, from);
        }
        BehaviourEvent::Fetch(request_response::Event::Message { peer, message, .. }) => match message {
            request_response::Message::Request { request, channel, .. } => {
                let response = if !state.limits.allow(&peer) {
                    Response::None
                } else {
                    match request {
                        Request::Blob(hash) => state.store.blob(&hash).map(Response::Blob).unwrap_or(Response::None),
                        Request::Record { kind, uuid } => state
                            .store
                            .get(&uuid, kind)
                            .map(|e| Response::Record(e.to_bytes()))
                            .unwrap_or(Response::None),
                    }
                };
                let _ = swarm.behaviour_mut().fetch.send_response(channel, response);
            }
            request_response::Message::Response { response, .. } => match response {
                Response::Record(bytes) => {
                    take_record(swarm, state, &bytes, Some(peer));
                }
                Response::Blob(bytes) => {
                    let hash = rus_core::texture_check::sha256_hex(&bytes);
                    if state.pending_blobs.remove(&hash) {
                        // a cape is the only 64x32 that is not also a skin;
                        // try skin first, then cape
                        let stored = state
                            .store
                            .put_blob(&bytes, TextureKind::Skin)
                            .or_else(|_| state.store.put_blob(&bytes, TextureKind::Cape));
                        if let Ok(stored) = stored {
                            if stored == hash {
                                for env in state.store.cards() {
                                    let uses = env.card().is_some_and(|c| {
                                        c.cape.as_deref() == Some(&hash)
                                            || c.skin.as_ref().is_some_and(|s| s.sha256 == hash)
                                    });
                                    if uses {
                                        state.notify.send(Event::Updated(env.uuid.clone()));
                                    }
                                }
                            }
                        }
                    }
                }
                Response::None => {}
            },
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{Card, SkinRef};

    fn uuid(name: &str) -> String {
        rus_core::skin::plain_uuid(&rus_core::skin::offline_uuid(name)).unwrap()
    }

    fn png() -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::new(64, 64).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
        let until = Instant::now() + Duration::from_secs(40);
        while Instant::now() < until {
            if let Some(v) = f() {
                return v;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("timed out waiting for {what}");
    }

    #[test]
    fn two_nodes_swap_a_card_and_its_skin() {
        let base = std::env::temp_dir().join(format!("rus-node-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let a_store = Arc::new(Store::open(&base.join("a")).unwrap());
        let b_store = Arc::new(Store::open(&base.join("b")).unwrap());
        let alice = Identity::from_seed([5; 32]);
        let bob = Identity::from_seed([6; 32]);
        let local = Config { bootstrap: vec![], listen: vec!["/ip4/127.0.0.1/tcp/0".into()], mdns: false };
        let a = start(&alice, a_store.clone(), local.clone(), None).unwrap();
        let addr = wait("a to listen", || match a.events.try_recv() {
            Ok(Event::Listening(addr)) => Some(addr),
            _ => None,
        });

        let hash = a_store.put_blob(&png(), TextureKind::Skin).unwrap();
        let card = Card {
            name: "Alice".into(),
            skin: Some(SkinRef { sha256: hash.clone(), model: "default".into() }),
            badges: vec!["topic.end".into()],
            active: true,
            ..Card::default()
        };
        let seq = rus_core::now() as u64 * 1000;
        let env = Envelope::seal(&alice, Kind::Card, &uuid("Alice"), seq, serde_json::to_string(&card).unwrap());
        a.send(Command::Publish { card: env, adv: None });

        let b_config = Config { bootstrap: vec![format!("{addr}/p2p/{}", a.peer_id)], ..local };
        let b = start(&bob, b_store.clone(), b_config, None).unwrap();
        wait("b to connect", || matches!(b.events.try_recv(), Ok(Event::Peers(n)) if n > 0).then_some(()));
        b.send(Command::Want(uuid("Alice")));
        wait("the card", || b_store.get(&uuid("Alice"), Kind::Card));
        wait("the skin", || b_store.blob(&hash));
        // and the game sees it through the skin service's directory
        let peer = rus_core::skin::Directory::peer(b_store.as_ref(), &uuid("Alice")).unwrap();
        assert_eq!(peer.skin.unwrap().0, hash);
        drop(a);
        drop(b);
        let _ = std::fs::remove_dir_all(&base);
    }
}
