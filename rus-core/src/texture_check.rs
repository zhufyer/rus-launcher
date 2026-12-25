//! Skins and capes that came from other players.
//!
//! A peer's PNG is untrusted input that ends up inside the game's texture
//! loader, so it is held to the shapes vanilla itself draws and nothing else:
//! a skin is 64×64 (1.8+ layout) or 64×32 (the old layout), a cape is 64×32,
//! and the 22×17 capes of the very first cape era are padded onto a 64×32
//! canvas, which is where the game reads them from. Anything bigger than
//! [`MAX_BYTES`] is refused before it is decoded, so a hostile peer cannot make
//! the launcher inflate a decompression bomb. What passes is decoded and
//! written again as plain RGBA PNG: ancillary chunks, text and anything hiding
//! after IEND are gone, and the hash is taken of the clean bytes, so the same
//! picture always has the same name everywhere on the network.

use std::io::Cursor;

use sha2::{Digest as _, Sha256};

use crate::error::{Error, Result};

/// The largest PNG accepted from a peer. A 64×64 RGBA skin is 16 KiB raw;
/// four times that leaves room for poor compressors and nothing else.
pub const MAX_BYTES: usize = 64 * 1024;

/// What a texture is for. The two have different legal shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Skin,
    Cape,
}

/// A texture that passed: clean PNG bytes, their SHA-256, and the shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clean {
    pub png: Vec<u8>,
    /// Lowercase hex SHA-256 of `png`. Content address on disk and on the wire.
    pub sha256: String,
    pub width: u32,
    pub height: u32,
}

/// Lowercase hex SHA-256.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(bytes);
    hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `true` for a 64-character lowercase hex string, the only form a texture
/// name may take in a URL or a file name.
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Checks a peer's texture and returns its clean form.
pub fn check(bytes: &[u8], kind: Kind) -> Result<Clean> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::Parse(format!("The picture is larger than {} KB.", MAX_BYTES / 1024)));
    }
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(Error::Parse("A skin or cape has to be a PNG.".into()));
    }
    // read the header first: the decoder must never allocate for a shape
    // we are going to refuse anyway
    let reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let (w, h) = reader.into_dimensions().map_err(|_| Error::Parse("The PNG could not be read.".into()))?;
    let legal = match kind {
        Kind::Skin => (w, h) == (64, 64) || (w, h) == (64, 32),
        Kind::Cape => (w, h) == (64, 32) || (w, h) == (22, 17),
    };
    if !legal {
        let what = match kind {
            Kind::Skin => "A skin is 64×64 or 64×32 pixels",
            Kind::Cape => "A cape is 64×32 pixels",
        };
        return Err(Error::Parse(format!("{what}, this one is {w}×{h}.")));
    }
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|_| Error::Parse("The PNG could not be read.".into()))?
        .to_rgba8();
    let image = if (w, h) == (22, 17) {
        // the legacy cape: same UV layout, smaller canvas
        let mut canvas = image::RgbaImage::new(64, 32);
        image::imageops::overlay(&mut canvas, &image, 0, 0);
        canvas
    } else {
        image
    };
    let (width, height) = image.dimensions();
    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|_| Error::Parse("The PNG could not be written again.".into()))?;
    let sha256 = sha256_hex(&png);
    Ok(Clean { png, sha256, width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut img = image::RgbaImage::new(w, h);
        img.put_pixel(0, 0, image::Rgba([1, 2, 3, 255]));
        img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn skins_take_the_two_vanilla_shapes() {
        assert_eq!(check(&png(64, 64), Kind::Skin).unwrap().height, 64);
        assert_eq!(check(&png(64, 32), Kind::Skin).unwrap().height, 32);
        assert!(check(&png(128, 128), Kind::Skin).is_err());
        assert!(check(&png(64, 32), Kind::Cape).is_ok());
        assert!(check(&png(64, 64), Kind::Cape).is_err());
    }

    #[test]
    fn legacy_capes_are_padded() {
        let clean = check(&png(22, 17), Kind::Cape).unwrap();
        assert_eq!((clean.width, clean.height), (64, 32));
    }

    #[test]
    fn junk_and_oversize_are_refused() {
        assert!(check(b"not a png", Kind::Skin).is_err());
        let mut big = png(64, 64);
        big.resize(MAX_BYTES + 1, 0);
        assert!(check(&big, Kind::Skin).is_err());
        // a header that claims PNG and then lies
        assert!(check(b"\x89PNG\r\n\x1a\nxxxxxxxx", Kind::Skin).is_err());
    }

    #[test]
    fn trailing_bytes_are_dropped_and_hash_is_stable() {
        let mut tainted = png(64, 64);
        tainted.extend_from_slice(b"hidden payload after IEND");
        let a = check(&tainted, Kind::Skin).unwrap();
        let b = check(&png(64, 64), Kind::Skin).unwrap();
        assert_eq!(a.sha256, b.sha256);
        assert!(is_sha256(&a.sha256));
        assert!(!is_sha256("../etc/passwd"));
    }
}
