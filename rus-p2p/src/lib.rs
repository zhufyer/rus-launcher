//! Rus Launcher's peer-to-peer layer: profile cards, skins, capes and
//! advancement records between players, with no server of ours anywhere.
//!
//! The crate has a synchronous face, like the rest of the launcher:
//!
//! * [`record`]: the signed records players publish (`card/<uuid>`,
//!   `adv/<uuid>`) and their limits;
//! * [`trust`]: which key speaks for which UUID (trust on first use);
//! * [`store`]: the on-disk cache everything from the network goes through
//!   before the game or the UI sees it, and the skin service's directory;
//! * [`limit`]: per-peer rate limits;
//! * [`node`] (feature `net`, on by default): the libp2p node. It runs its
//!   own Tokio runtime on one background thread and is driven through a
//!   [`node::Handle`] of plain channels, so neither rus-core nor the UI ever
//!   touches async code.
//!
//! The protocol, the security limits and the version matrix are in
//! docs/P2P.md.

pub mod limit;
#[cfg(feature = "net")]
pub mod node;
pub mod record;
pub mod store;
pub mod trust;

pub use record::{Adv, Card, Envelope, Kind};
pub use store::Store;
