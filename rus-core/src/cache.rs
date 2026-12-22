//! A small disk cache for responses: the version manifest, Modrinth answers,
//! icons. Each entry is a file named after the SHA-1 of its key. A fresh entry
//! is served without touching the network; a stale one is refreshed, and when
//! the network is down the stale copy is still better than nothing.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::de::DeserializeOwned;

use crate::error::Result;
use crate::hash;

#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The cache inside the launcher's data dir, or a temp folder without one.
    pub fn default_location() -> Self {
        let dir = crate::paths::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cache");
        Self::new(dir)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, bucket: &str, key: &str) -> PathBuf {
        self.dir.join(bucket).join(hash::sha1_bytes(key.as_bytes()))
    }

    /// The bytes stored under `key`, with their age.
    pub fn read(&self, bucket: &str, key: &str) -> Option<(Vec<u8>, Duration)> {
        let path = self.path(bucket, key);
        let bytes = std::fs::read(&path).ok()?;
        let age = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .unwrap_or(Duration::MAX);
        Some((bytes, age))
    }

    pub fn write(&self, bucket: &str, key: &str, bytes: &[u8]) {
        let _ = crate::paths::write_atomic(&self.path(bucket, key), bytes);
    }

    /// Bytes for `key`: fresh from disk when younger than `ttl`, else from
    /// `fetch` (stored on success), else stale from disk.
    pub fn bytes_or<F>(&self, bucket: &str, key: &str, ttl: Duration, fetch: F) -> Result<Vec<u8>>
    where
        F: FnOnce() -> Result<Vec<u8>>,
    {
        let stored = self.read(bucket, key);
        if let Some((bytes, age)) = &stored {
            if *age < ttl {
                return Ok(bytes.clone());
            }
        }
        match fetch() {
            Ok(bytes) => {
                self.write(bucket, key, &bytes);
                Ok(bytes)
            }
            Err(error) => match stored {
                Some((bytes, _)) => Ok(bytes),
                None => Err(error),
            },
        }
    }

    /// A JSON document from `url`, through the cache.
    pub fn json<T: DeserializeOwned>(&self, bucket: &str, url: &str, ttl: Duration) -> Result<T> {
        let bytes = self.bytes_or(bucket, url, ttl, || crate::http::get_bytes(url))?;
        match serde_json::from_slice(&bytes) {
            Ok(value) => Ok(value),
            Err(error) => {
                // a damaged entry must not stick: drop it and ask again
                let _ = std::fs::remove_file(self.path(bucket, url));
                Err(error.into())
            }
        }
    }

    /// Removes entries older than `max_age` in every bucket. Run at start-up.
    pub fn prune(&self, max_age: Duration) {
        let Ok(buckets) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for bucket in buckets.flatten() {
            let Ok(entries) = std::fs::read_dir(bucket.path()) else {
                continue;
            };
            for entry in entries.flatten() {
                let old = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| SystemTime::now().duration_since(t).ok())
                    .is_some_and(|age| age > max_age);
                if old {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[test]
    fn fresh_stale_and_offline() {
        let dir = std::env::temp_dir().join(format!("rus-cache-{}", std::process::id()));
        let cache = Cache::new(&dir);
        let got = cache
            .bytes_or("t", "k", Duration::from_secs(60), || Ok(b"one".to_vec()))
            .unwrap();
        assert_eq!(got, b"one");
        // fresh: fetch is not called
        let got = cache
            .bytes_or("t", "k", Duration::from_secs(60), || panic!("should not fetch"))
            .unwrap();
        assert_eq!(got, b"one");
        // stale and offline: the stale copy is served
        let got = cache
            .bytes_or("t", "k", Duration::ZERO, || Err(Error::Offline("x".into())))
            .unwrap();
        assert_eq!(got, b"one");
        // missing and offline: the error comes through
        assert!(cache
            .bytes_or("t", "other", Duration::ZERO, || Err(Error::Offline("x".into())))
            .is_err());
        cache.prune(Duration::ZERO);
        assert!(cache.read("t", "k").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
