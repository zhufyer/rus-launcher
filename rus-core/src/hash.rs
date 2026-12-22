//! Checksums. Mojang publishes SHA-1, Modrinth SHA-1 and SHA-512, Horizon
//! SHA-256. Files are hashed in a streaming way so a 400 MB jar never sits in
//! memory.

use std::io::Read;
use std::path::Path;

use sha1::Digest as _;

use crate::error::{Error, IoContext, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algo {
    Sha1,
    Sha256,
    Sha512,
}

/// Lowercase hex of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

pub fn sha1_bytes(bytes: &[u8]) -> String {
    hex(&sha1::Sha1::digest(bytes))
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex(&sha2::Sha256::digest(bytes))
}

pub fn sha512_bytes(bytes: &[u8]) -> String {
    hex(&sha2::Sha512::digest(bytes))
}

pub fn bytes(algo: Algo, data: &[u8]) -> String {
    match algo {
        Algo::Sha1 => sha1_bytes(data),
        Algo::Sha256 => sha256_bytes(data),
        Algo::Sha512 => sha512_bytes(data),
    }
}

/// Hashes a file without loading it whole.
pub fn file(algo: Algo, path: &Path) -> Result<String> {
    let mut handle = std::fs::File::open(path).at(path)?;
    let mut buffer = vec![0u8; 1 << 16];
    macro_rules! stream {
        ($hasher:expr) => {{
            let mut hasher = $hasher;
            loop {
                let read = handle.read(&mut buffer).at(path)?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
            }
            Ok(hex(&hasher.finalize()))
        }};
    }
    match algo {
        Algo::Sha1 => stream!(sha1::Sha1::new()),
        Algo::Sha256 => stream!(sha2::Sha256::new()),
        Algo::Sha512 => stream!(sha2::Sha512::new()),
    }
}

/// True when the file exists, has the size (when known) and the hash (when known).
pub fn file_matches(path: &Path, algo: Algo, expected: Option<&str>, size: Option<u64>) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    if let Some(size) = size {
        if size > 0 && meta.len() != size {
            return false;
        }
    }
    match expected {
        Some(want) if !want.is_empty() => file(algo, path)
            .map(|got| got.eq_ignore_ascii_case(want))
            .unwrap_or(false),
        _ => true,
    }
}

/// Fails with [`Error::Checksum`] when `got` is not `expected`.
pub fn check(file: &str, expected: &str, got: &str) -> Result<()> {
    if expected.eq_ignore_ascii_case(got) {
        Ok(())
    } else {
        Err(Error::Checksum {
            file: file.to_string(),
            expected: expected.to_string(),
            got: got.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_digests() {
        assert_eq!(sha1_bytes(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(sha512_bytes(b"abc").starts_with("ddaf35a193617aba"));
    }

    #[test]
    fn file_hash_streams() {
        let dir = std::env::temp_dir().join(format!("rus-hash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f.bin");
        let data = vec![7u8; 200_000];
        std::fs::write(&path, &data).unwrap();
        assert_eq!(file(Algo::Sha1, &path).unwrap(), sha1_bytes(&data));
        assert!(file_matches(&path, Algo::Sha1, Some(&sha1_bytes(&data)), Some(200_000)));
        assert!(!file_matches(&path, Algo::Sha1, Some("00"), None));
        assert!(!file_matches(&path, Algo::Sha1, None, Some(5)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn check_reports_mismatch() {
        assert!(check("a", "AB", "ab").is_ok());
        assert!(matches!(check("a", "ab", "cd"), Err(Error::Checksum { .. })));
    }
}
