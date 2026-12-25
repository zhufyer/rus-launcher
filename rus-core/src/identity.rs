//! The player's own signing key.
//!
//! Offline accounts have no server that vouches for them, so the only thing
//! that ties a profile card to a player across the P2P network is a key the
//! player keeps. It is one ed25519 key per launcher install, made the first
//! time it is needed and kept in the data dir as `p2p-identity.key` (32 raw
//! bytes, 0600 where the OS has modes). The same key signs the local badge
//! journal ([`crate::journal`]) and every record published to the network,
//! and its public half is the network's peer identity, so a peer that
//! answers for a card has to be the one holding the key that signed it.
//!
//! Losing the file loses the identity: peers that trusted the old key on
//! first use keep refusing the new one for that UUID (see docs/P2P.md).

use std::path::Path;

use ed25519_dalek::{Signature, Signer as _, SigningKey, Verifier as _, VerifyingKey};
use rsa::rand_core::{OsRng, RngCore as _};

use crate::error::{Error, IoContext, Result};

const FILE: &str = "p2p-identity.key";

/// The key pair, loaded or freshly made.
#[derive(Clone)]
pub struct Identity {
    key: SigningKey,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // never print the secret half
        f.debug_struct("Identity").field("public", &self.public_hex()).finish()
    }
}

impl Identity {
    /// Reads `p2p-identity.key` from `dir`, or makes and saves a new one.
    pub fn load_or_create(dir: &Path) -> Result<Identity> {
        let path = dir.join(FILE);
        if let Ok(bytes) = std::fs::read(&path) {
            let seed: [u8; 32] = bytes.as_slice().try_into().map_err(|_| {
                Error::Parse(format!("{} is not a key; move it away to make a new one.", path.display()))
            })?;
            return Ok(Identity { key: SigningKey::from_bytes(&seed) });
        }
        let mut seed = [0u8; 32];
        OsRng.fill_bytes(&mut seed);
        std::fs::create_dir_all(dir).at(dir)?;
        write_private(&path, &seed)?;
        Ok(Identity { key: SigningKey::from_bytes(&seed) })
    }

    /// A key from a known seed: tests, and peers built in tests.
    pub fn from_seed(seed: [u8; 32]) -> Identity {
        Identity { key: SigningKey::from_bytes(&seed) }
    }

    /// The 32 secret bytes, for handing to the network layer as its node
    /// key. Kept crate-visible in spirit: only rus-p2p asks for it.
    pub fn seed(&self) -> [u8; 32] {
        self.key.to_bytes()
    }

    pub fn public(&self) -> [u8; 32] {
        self.key.verifying_key().to_bytes()
    }

    pub fn public_hex(&self) -> String {
        hex(&self.public())
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.key.sign(message).to_bytes()
    }
}

/// Checks an ed25519 signature made by `public` (hex) over `message`.
pub fn verify(public_hex: &str, message: &[u8], signature_hex: &str) -> bool {
    let (Some(public), Some(signature)) = (unhex::<32>(public_hex), unhex::<64>(signature_hex)) else {
        return false;
    };
    let Ok(key) = VerifyingKey::from_bytes(&public) else {
        return false;
    };
    key.verify(message, &Signature::from_bytes(&signature)).is_ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path).at(path)?;
    file.write_all(bytes).at(path)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes).at(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_survives_a_restart_and_signs() {
        let dir = std::env::temp_dir().join(format!("rus-identity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = Identity::load_or_create(&dir).unwrap();
        let b = Identity::load_or_create(&dir).unwrap();
        assert_eq!(a.public(), b.public());
        let sig = hex(&a.sign(b"card"));
        assert!(verify(&a.public_hex(), b"card", &sig));
        assert!(!verify(&a.public_hex(), b"cart", &sig));
        assert!(!verify("zz", b"card", &sig));
        assert!(!format!("{a:?}").contains(&hex(&a.seed())));
        std::fs::write(dir.join(FILE), b"short").unwrap();
        assert!(Identity::load_or_create(&dir).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(unhex::<2>("0aff"), Some([10, 255]));
        assert_eq!(unhex::<2>("0af"), None);
        assert_eq!(unhex::<2>("0agf"), None);
    }
}
