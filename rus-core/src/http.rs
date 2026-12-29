//! HTTP: one shared agent with sane deadlines, JSON helpers, and verified,
//! resumable-by-retry downloads that can run many at once.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::error::{Error, IoContext, Result};
use crate::hash::{self, Algo};
use crate::task::Progress;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::config::Config::builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(Duration::from_secs(300)))
            .http_status_as_error(false)
            .user_agent(crate::USER_AGENT)
            .build()
            .new_agent()
    })
}

fn map_error(url: &str, error: ureq::Error) -> Error {
    match error {
        ureq::Error::StatusCode(status) => Error::Http { url: url.to_string(), status },
        other => Error::Offline(other.to_string()),
    }
}

/// A GET that fails on any non-2xx status.
pub fn get(url: &str) -> Result<ureq::http::Response<ureq::Body>> {
    get_with(url, &[])
}

pub fn get_with(url: &str, headers: &[(&str, &str)]) -> Result<ureq::http::Response<ureq::Body>> {
    let mut request = agent().get(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = request.call().map_err(|e| map_error(url, e))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(Error::Http { url: url.to_string(), status });
    }
    Ok(response)
}

/// Reads the whole body, refusing anything larger than `limit` bytes.
pub fn get_bytes_limited(url: &str, limit: u64) -> Result<Vec<u8>> {
    let response = get(url)?;
    let mut out = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|e| Error::Offline(e.to_string()))?;
    if out.len() as u64 > limit {
        return Err(Error::Other(format!("{url} is larger than expected.")));
    }
    Ok(out)
}

/// Small files: JSON documents, icons, skins. 64 MB at most.
pub fn get_bytes(url: &str) -> Result<Vec<u8>> {
    get_bytes_limited(url, 64 << 20)
}

pub fn get_text(url: &str) -> Result<String> {
    let bytes = get_bytes(url)?;
    String::from_utf8(bytes).map_err(|_| Error::Parse(format!("{url} is not text.")))
}

pub fn get_json<T: DeserializeOwned>(url: &str) -> Result<T> {
    let bytes = get_bytes(url)?;
    serde_json::from_slice(&bytes)
        .map_err(|e| Error::Parse(format!("Could not read the answer from {} ({e}).", host(url))))
}

pub fn get_json_with<T: DeserializeOwned>(url: &str, headers: &[(&str, &str)]) -> Result<T> {
    let response = get_with(url, headers)?;
    let mut out = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(64 << 20)
        .read_to_end(&mut out)
        .map_err(|e| Error::Offline(e.to_string()))?;
    serde_json::from_slice(&out)
        .map_err(|e| Error::Parse(format!("Could not read the answer from {} ({e}).", host(url))))
}

pub fn post_json<T: DeserializeOwned>(url: &str, body: &serde_json::Value) -> Result<T> {
    let response = agent()
        .post(url)
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .map_err(|e| map_error(url, e))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(Error::Http { url: url.to_string(), status });
    }
    let mut out = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(64 << 20)
        .read_to_end(&mut out)
        .map_err(|e| Error::Offline(e.to_string()))?;
    serde_json::from_slice(&out).map_err(|e| Error::Parse(format!("{} ({e}).", host(url))))
}

/// A JSON POST that hands back any status with its body (at most 1 MB), for
/// APIs whose errors carry meaning, such as auth servers.
pub fn post_json_raw(url: &str, body: &serde_json::Value) -> Result<(u16, String)> {
    let response = agent()
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .send(body.to_string())
        .map_err(|e| map_error(url, e))?;
    let status = response.status().as_u16();
    let mut out = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(1 << 20)
        .read_to_end(&mut out)
        .map_err(|e| Error::Offline(e.to_string()))?;
    Ok((status, String::from_utf8_lossy(&out).into_owned()))
}

/// A form POST (`application/x-www-form-urlencoded`) that hands back any
/// status with its body, like [`post_json_raw`]. For OAuth endpoints.
pub fn post_form_raw(url: &str, form: &[(&str, &str)]) -> Result<(u16, String)> {
    let body = form.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect::<Vec<_>>().join("&");
    let response = agent()
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .send(body)
        .map_err(|e| map_error(url, e))?;
    read_raw(response)
}

/// A GET with a bearer token that hands back any status with its body.
pub fn get_bearer_raw(url: &str, token: &str) -> Result<(u16, String)> {
    let response = agent()
        .get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Accept", "application/json")
        .call()
        .map_err(|e| map_error(url, e))?;
    read_raw(response)
}

fn read_raw(response: ureq::http::Response<ureq::Body>) -> Result<(u16, String)> {
    let status = response.status().as_u16();
    let mut out = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(1 << 20)
        .read_to_end(&mut out)
        .map_err(|e| Error::Offline(e.to_string()))?;
    Ok((status, String::from_utf8_lossy(&out).into_owned()))
}

/// "api.modrinth.com" out of a URL, for messages.
pub fn host(url: &str) -> &str {
    url.split("//").nth(1).and_then(|rest| rest.split('/').next()).unwrap_or(url)
}

/// Percent-encodes a query value.
pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// One file to bring down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub url: String,
    pub path: PathBuf,
    pub hash: Option<(Algo, String)>,
    pub size: Option<u64>,
}

impl Download {
    pub fn new(url: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self { url: url.into(), path: path.into(), hash: None, size: None }
    }

    pub fn sha1(mut self, sha1: Option<&str>) -> Self {
        self.hash = sha1.filter(|s| !s.is_empty()).map(|s| (Algo::Sha1, s.to_string()));
        self
    }

    pub fn hashed(mut self, algo: Algo, value: &str) -> Self {
        self.hash = Some((algo, value.to_string()));
        self
    }

    pub fn size(mut self, size: Option<u64>) -> Self {
        self.size = size.filter(|s| *s > 0);
        self
    }

    /// True when the file on disk is already what we would download.
    pub fn satisfied(&self) -> bool {
        match &self.hash {
            Some((algo, want)) => hash::file_matches(&self.path, *algo, Some(want), self.size),
            None => hash::file_matches(&self.path, Algo::Sha1, None, self.size),
        }
    }
}

/// Downloads one file to its path through a `.part` file, checking the hash.
/// Retries three times; reports bytes to `progress` when given.
pub fn download(item: &Download, progress: Option<&Progress>) -> Result<()> {
    let mut last = Error::Other("Download did not start.".into());
    for attempt in 0..3 {
        if let Some(p) = progress {
            p.check()?;
        }
        match download_once(item, progress) {
            Ok(()) => return Ok(()),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(error @ Error::Http { status: 404, .. }) => return Err(error),
            Err(error) => {
                last = error;
                std::thread::sleep(Duration::from_millis(400 * (attempt + 1)));
            }
        }
    }
    Err(last)
}

fn download_once(item: &Download, progress: Option<&Progress>) -> Result<()> {
    let response = get(&item.url)?;
    let parent = item.path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).at(parent)?;
    let part =
        item.path.with_extension(format!("{}.part", item.path.extension().and_then(|e| e.to_str()).unwrap_or("dl")));
    let mut file = std::fs::File::create(&part).at(&part)?;
    let mut reader = response.into_body().into_reader();
    let mut buffer = vec![0u8; 1 << 16];
    let mut written: u64 = 0;
    let result = (|| -> Result<()> {
        loop {
            if let Some(p) = progress {
                p.check()?;
            }
            let read = reader.read(&mut buffer).map_err(|e| Error::Offline(format!("download broke off: {e}")))?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read]).at(&part)?;
            written += read as u64;
            if let Some(p) = progress {
                p.add(read as u64);
            }
        }
        file.flush().at(&part)?;
        Ok(())
    })();
    drop(file);
    if let Err(error) = result {
        if let Some(p) = progress {
            // give back what this attempt counted, so a retry does not overshoot
            let done = p.done().saturating_sub(written);
            p.set_done(done);
        }
        let _ = std::fs::remove_file(&part);
        return Err(error);
    }
    if let Some(size) = item.size {
        if written != size {
            let _ = std::fs::remove_file(&part);
            return Err(Error::Checksum {
                file: file_label(&item.path),
                expected: format!("{size} bytes"),
                got: format!("{written} bytes"),
            });
        }
    }
    if let Some((algo, want)) = &item.hash {
        let got = hash::file(*algo, &part)?;
        if let Err(error) = hash::check(&file_label(&item.path), want, &got) {
            let _ = std::fs::remove_file(&part);
            return Err(error);
        }
    }
    if item.path.exists() {
        let _ = std::fs::remove_file(&item.path);
    }
    std::fs::rename(&part, &item.path).at(&item.path)?;
    Ok(())
}

fn file_label(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string())
}

/// Brings down every item that is not already on disk, `threads` at a time.
/// Progress counts bytes when every size is known, files otherwise.
pub fn download_all(items: &[Download], threads: usize, progress: &Progress) -> Result<()> {
    let missing: Vec<&Download> = items.iter().filter(|d| !d.satisfied()).collect();
    if missing.is_empty() {
        progress.set_total(1);
        progress.set_done(1);
        return Ok(());
    }
    let by_bytes = missing.iter().all(|d| d.size.is_some());
    let total = if by_bytes { missing.iter().map(|d| d.size.unwrap_or(0)).sum() } else { missing.len() as u64 };
    progress.set_total(total);
    progress.set_done(0);
    let next = AtomicUsize::new(0);
    let failure: Mutex<Option<Error>> = Mutex::new(None);
    let threads = threads.clamp(1, 16).min(missing.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                if progress.is_cancelled() {
                    return;
                }
                if failure.lock().map(|f| f.is_some()).unwrap_or(true) {
                    return;
                }
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = missing.get(index) else {
                    return;
                };
                let outcome = if by_bytes {
                    download(item, Some(progress))
                } else {
                    let r = download(item, None);
                    progress.add(1);
                    r
                };
                if let Err(error) = outcome {
                    if let Ok(mut slot) = failure.lock() {
                        if slot.is_none() {
                            *slot = Some(error);
                        }
                    }
                    return;
                }
            });
        }
    });
    progress.check()?;
    match failure.into_inner().ok().flatten() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_queries() {
        assert_eq!(encode("sodium extra"), "sodium%20extra");
        assert_eq!(encode("a&b=c/ü"), "a%26b%3Dc%2F%C3%BC");
    }

    #[test]
    fn host_of_url() {
        assert_eq!(host("https://api.modrinth.com/v2/search"), "api.modrinth.com");
        assert_eq!(host("nonsense"), "nonsense");
    }

    #[test]
    fn satisfied_checks_hash() {
        let dir = std::env::temp_dir().join(format!("rus-http-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.jar");
        std::fs::write(&path, b"abc").unwrap();
        let good =
            Download::new("http://x", &path).sha1(Some("a9993e364706816aba3e25717850c26c9cd0d89d")).size(Some(3));
        assert!(good.satisfied());
        let bad = Download::new("http://x", &path).sha1(Some("00"));
        assert!(!bad.satisfied());
        // nothing missing: no network touched
        let p = Progress::new();
        download_all(&[good], 4, &p).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
