//! When the launcher opens with the Zhufyer Play startup logo.
//!
//! The logo is shown at most once per launch chain: a launcher the updater
//! restarts carries [`RESTARTED_ENV`] and opens straight into the launcher, and
//! a small marker file in the data folder keeps a crash or restart loop from
//! showing it again within [`QUIET_SECS`].

use std::path::Path;

/// Set by the updater on the new build it starts.
pub const RESTARTED_ENV: &str = "RUS_LAUNCHER_RESTARTED";

/// A logo shown this recently is not shown again.
pub const QUIET_SECS: u64 = 20;

const MARKER: &str = "startup-logo";

/// The decision itself: the setting, whether the updater restarted us, and when
/// the logo was last shown (Unix seconds).
pub fn decide(enabled: bool, restarted: bool, last_shown: Option<u64>, now: u64) -> bool {
    if !enabled || restarted {
        return false;
    }
    match last_shown {
        // a clock that went backwards never hides the logo for good
        Some(last) if last <= now => now - last >= QUIET_SECS,
        _ => true,
    }
}

/// Decides for this launch and, when the logo shows, notes the time in `data_dir`.
pub fn should_show(data_dir: &Path, enabled: bool) -> bool {
    let restarted = std::env::var_os(RESTARTED_ENV).is_some_and(|v| !v.is_empty());
    let marker = data_dir.join(MARKER);
    let last = std::fs::read_to_string(&marker).ok().and_then(|s| s.trim().parse::<u64>().ok());
    let now = crate::now().max(0) as u64;
    let show = decide(enabled, restarted, last, now);
    if show {
        let _ = std::fs::write(&marker, now.to_string());
    }
    show
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_off_or_restart_hides_it() {
        assert!(decide(true, false, None, 1_000));
        assert!(!decide(false, false, None, 1_000));
        assert!(!decide(true, true, None, 1_000));
    }

    #[test]
    fn not_twice_in_a_row() {
        assert!(!decide(true, false, Some(1_000), 1_005));
        assert!(!decide(true, false, Some(1_000), 1_000 + QUIET_SECS - 1));
        assert!(decide(true, false, Some(1_000), 1_000 + QUIET_SECS));
        // clock moved back
        assert!(decide(true, false, Some(5_000), 1_000));
    }

    #[test]
    fn marker_round_trip() {
        let dir = std::env::temp_dir().join(format!("rus-startup-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::remove_file(dir.join(MARKER));
        if std::env::var_os(RESTARTED_ENV).is_none() {
            assert!(should_show(&dir, true));
            assert!(!should_show(&dir, true), "a second launch right after does not show it");
        }
        assert!(!should_show(&dir, false));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
