#![cfg_attr(windows, windows_subsystem = "windows")]
//! Rus Launcher Setup: installs Rus Launcher (and, when asked, Horizon) for
//! the current user, and uninstalls it again.
//!
//! ```text
//! rus-launcher-setup                     the window
//! rus-launcher-setup --silent [--dir D] [--horizon] [--no-shortcuts]
//! rus-launcher-setup --uninstall [--silent] [--remove-data]
//! ```

mod install;
mod ui;

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag || a.eq_ignore_ascii_case(&flag.replace("--", "/")));
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let uninstall = has("--uninstall");
    if has("--silent") {
        std::process::exit(silent(
            uninstall,
            value("--dir").map(PathBuf::from),
            has("--horizon"),
            !has("--no-shortcuts"),
            has("--remove-data"),
        ));
    }
    if let Err(e) = ui::run(uninstall) {
        eprintln!("Rus Launcher Setup could not open its window: {e}");
        std::process::exit(1);
    }
}

fn silent(uninstall: bool, dir: Option<PathBuf>, horizon: bool, shortcuts: bool, remove_data: bool) -> i32 {
    let shared = install::Shared::default();
    if uninstall {
        let Some(dir) = dir.or_else(install::installed_dir) else {
            eprintln!("No Rus Launcher install found next to this program; pass --dir.");
            return 2;
        };
        return match install::uninstall(&dir, remove_data, &shared) {
            Ok(()) => {
                println!("Rus Launcher removed from {}", dir.display());
                install::finish_uninstall(&dir);
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    let mut options = install::Options { horizon, desktop: shortcuts, start_menu: shortcuts, ..Default::default() };
    if let Some(dir) = dir {
        options.dir = dir;
    }
    match install::install(&options, &shared) {
        Ok(m) => {
            if let Ok(r) = shared.lock() {
                for w in &r.warnings {
                    eprintln!("warning: {w}");
                }
            }
            println!("Rus Launcher {} installed in {}", m.version, m.dir.display());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
