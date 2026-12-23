//! Rus Launcher core.
//!
//! Everything the launcher does that is not drawing: where files live, the
//! Mojang launch pipeline (manifest, libraries, assets, natives, Java), mod
//! loaders, Modrinth, Horizon, instances and their content, skins, servers and
//! worlds. Nothing in here touches egui, and nothing here may panic on user
//! input: every fallible path returns [`Error`].
//!
//! Long work runs on worker threads and reports through [`task::Progress`], so
//! the UI thread only ever polls.

pub mod accounts;
pub mod cache;
pub mod content;
pub mod error;
pub mod hash;
pub mod horizon;
pub mod http;
pub mod instance;
pub mod java;
pub mod launch;
pub mod loaders;
pub mod modrinth;
pub mod mojang;
pub mod nbt;
pub mod paths;
pub mod servers;
pub mod settings;
pub mod skin;
pub mod skins;
pub mod state;
pub mod task;
pub mod updater;
pub mod versions;
pub mod window_frame;
pub mod worlds;
pub mod yggdrasil;

pub use error::{Error, Result};

/// The launcher's own version, as Cargo knows it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The user agent every request carries. Modrinth asks for a contactable one.
pub const USER_AGENT: &str =
    concat!("zhufyer/rus-launcher/", env!("CARGO_PKG_VERSION"), " (github.com/zhufyer/rus-launcher)");

/// The repository the launcher updates itself from.
pub const REPOSITORY: &str = "zhufyer/rus-launcher";

/// Seconds since the Unix epoch, or 0 when the clock is before it.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
