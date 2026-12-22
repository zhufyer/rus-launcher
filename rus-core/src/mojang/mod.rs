//! Mojang's launcher metadata: the version manifest, version JSONs (with
//! `inheritsFrom` for loaders), rules, libraries, natives and assets.

pub mod assets;
pub mod manifest;
pub mod rules;
pub mod version;

pub use manifest::{Manifest, ManifestEntry};
pub use rules::{Features, Os};
pub use version::VersionJson;
