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
pub mod advancements;
pub mod badges;
pub mod cache;
pub mod content;
pub mod error;
pub mod hash;
pub mod horizon;
pub mod http;
pub mod identity;
pub mod instance;
pub mod java;
pub mod journal;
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
pub mod startup;
pub mod state;
pub mod task;
pub mod texture_check;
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

/// The studio that makes Rus Launcher: shown in About, the dock, Setup and the
/// uninstall entry's Publisher. Display only: no folder, registry key, keyring
/// service or app id is derived from it, so renaming the studio moves no data.
pub const STUDIO: &str = "Zhufyer Play";

/// Seconds since the Unix epoch, or 0 when the clock is before it.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod brand_tests {
    /// The studio name is display text only; the update channel (repository and
    /// asset names) is what 0.5.0/0.5.1 look for and must not change with it.
    #[test]
    fn studio_rename_keeps_the_update_channel() {
        assert_eq!(super::STUDIO, "Zhufyer Play");
        assert_eq!(super::REPOSITORY, "zhufyer/rus-launcher");
        assert!(super::USER_AGENT.starts_with("zhufyer/rus-launcher/"));
        #[cfg(windows)]
        assert_eq!(crate::updater::asset_name(), "rus-launcher-windows-x86_64.exe");
        #[cfg(not(any(windows, target_os = "macos")))]
        assert_eq!(crate::updater::asset_name(), "rus-launcher-linux-x86_64");
    }
}
