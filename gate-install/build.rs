//! Packs the launcher into Setup.
//!
//! `RUS_SETUP_PAYLOAD=<path to the built rus-launcher binary>` makes this a
//! one-file installer: the binary is deflated into `OUT_DIR/payload.deflate`
//! and `include_bytes!`d by `install.rs`. Without it the payload is empty and
//! Setup says it cannot install (development builds, clippy, tests).

use std::io::Write;

fn main() {
    println!("cargo:rerun-if-env-changed=RUS_SETUP_PAYLOAD");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let target = out.join("payload.deflate");
    let mut packed = Vec::new();
    if let Some(path) = std::env::var_os("RUS_SETUP_PAYLOAD").filter(|p| !p.is_empty()) {
        let path = std::path::PathBuf::from(path);
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("RUS_SETUP_PAYLOAD {}: {e}", path.display()));
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        enc.write_all(&bytes).expect("deflate");
        packed = enc.finish().expect("deflate");
    }
    std::fs::write(&target, packed).expect("write payload");

    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("ProductName", "Rus Launcher Setup");
        resource.set("FileDescription", "Rus Launcher Setup");
        resource.set("CompanyName", "Zhufyer Play");
        resource.set("LegalCopyright", "Copyright (c) 2026 Zhufyer Play. MIT licence.");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=could not add the icon: {error}");
        }
    }
}
