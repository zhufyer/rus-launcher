//! Servers: kept in the instance, written into the game's `servers.dat` so
//! they show in Multiplayer, and pinged with the Server List Ping protocol
//! for the players/latency line on the Servers tab.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::error::{Error, IoContext, Result};
use crate::instance::Server;
use crate::nbt::{self, Tag};

/// Servers listed in a game folder's `servers.dat`.
pub fn read_servers_dat(game_dir: &Path) -> Vec<Server> {
    let Ok(bytes) = std::fs::read(game_dir.join("servers.dat")) else {
        return Vec::new();
    };
    let Ok(root) = nbt::read_any(&bytes) else {
        return Vec::new();
    };
    root.get("servers")
        .and_then(Tag::as_list)
        .map(|list| {
            list.iter()
                .filter_map(|s| {
                    Some(Server {
                        name: s.get("name").and_then(Tag::as_str).unwrap_or("Server").to_string(),
                        address: s.get("ip").and_then(Tag::as_str)?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Adds the instance's servers to `servers.dat`, keeping whatever the player
/// added in game. Servers are matched by address.
pub fn sync_servers_dat(game_dir: &Path, servers: &[Server]) -> Result<()> {
    let path = game_dir.join("servers.dat");
    let mut entries: Vec<Tag> = std::fs::read(&path)
        .ok()
        .and_then(|b| nbt::read_any(&b).ok())
        .and_then(|root| root.get("servers").and_then(Tag::as_list).map(<[Tag]>::to_vec))
        .unwrap_or_default();
    let mut changed = false;
    for server in servers {
        let known = entries
            .iter()
            .any(|e| e.get("ip").and_then(Tag::as_str).is_some_and(|ip| ip.eq_ignore_ascii_case(&server.address)));
        if !known {
            entries.push(Tag::Compound(vec![
                ("name".into(), Tag::String(server.name.clone())),
                ("ip".into(), Tag::String(server.address.clone())),
                ("acceptTextures".into(), Tag::Byte(1)),
            ]));
            changed = true;
        }
    }
    if !changed && path.is_file() {
        return Ok(());
    }
    let bytes = nbt::write(&Tag::Compound(vec![("servers".into(), Tag::List(entries))]));
    crate::paths::write_atomic(&path, &bytes).at(&path)
}

/// What a server answered to a ping.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub online: u32,
    pub max: u32,
    pub version: String,
    pub motd: String,
    pub latency_ms: u32,
}

fn write_varint(out: &mut Vec<u8>, mut value: i32) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value = ((value as u32) >> 7) as i32;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn read_varint(stream: &mut impl Read) -> Result<i32> {
    let mut value: i32 = 0;
    for i in 0..5 {
        let mut b = [0u8; 1];
        stream.read_exact(&mut b).map_err(|e| Error::Offline(e.to_string()))?;
        value |= ((b[0] & 0x7f) as i32) << (7 * i);
        if b[0] & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(Error::Parse("The server sent a broken number.".into()))
}

fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    write_varint(&mut inner, id);
    inner.extend_from_slice(body);
    let mut out = Vec::new();
    write_varint(&mut out, inner.len() as i32);
    out.extend(inner);
    out
}

fn text_of(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Object(map) => {
            let mut out = map.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if let Some(extra) = map.get("extra").and_then(|v| v.as_array()) {
                for part in extra {
                    out.push_str(&text_of(part));
                }
            }
            out
        }
        serde_json::Value::Array(items) => items.iter().map(text_of).collect(),
        _ => String::new(),
    }
}

/// Removes § formatting codes.
pub fn strip_codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut skip = false;
    for c in text.chars() {
        if skip {
            skip = false;
            continue;
        }
        if c == '§' {
            skip = true;
            continue;
        }
        out.push(c);
    }
    out
}

/// Pings a server (handshake + status request) with a 4-second budget.
pub fn ping(address: &str) -> Result<Status> {
    let (host, port) = crate::launch::split_address(address);
    let target = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| Error::Offline(format!("{host}: {e}")))?
        .next()
        .ok_or_else(|| Error::Offline(format!("{host} has no address")))?;
    let started = Instant::now();
    let mut stream = TcpStream::connect_timeout(&target, Duration::from_secs(4))
        .map_err(|e| Error::Offline(e.to_string()))?;
    let latency = started.elapsed().as_millis() as u32;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(4)));
    let mut handshake = Vec::new();
    write_varint(&mut handshake, 767);
    write_varint(&mut handshake, host.len() as i32);
    handshake.extend_from_slice(host.as_bytes());
    handshake.extend_from_slice(&port.to_be_bytes());
    write_varint(&mut handshake, 1);
    let mut out = packet(0, &handshake);
    out.extend(packet(0, &[]));
    stream.write_all(&out).map_err(|e| Error::Offline(e.to_string()))?;
    let _length = read_varint(&mut stream)?;
    let id = read_varint(&mut stream)?;
    if id != 0 {
        return Err(Error::Parse("The server answered something else.".into()));
    }
    let size = read_varint(&mut stream)?;
    if !(0..=1 << 20).contains(&size) {
        return Err(Error::Parse("The server's answer is too large.".into()));
    }
    let mut body = vec![0u8; size as usize];
    stream.read_exact(&mut body).map_err(|e| Error::Offline(e.to_string()))?;
    parse_status(&body, latency)
}

fn parse_status(body: &[u8], latency_ms: u32) -> Result<Status> {
    let json: serde_json::Value = serde_json::from_slice(body)?;
    Ok(Status {
        online: json["players"]["online"].as_u64().unwrap_or(0) as u32,
        max: json["players"]["max"].as_u64().unwrap_or(0) as u32,
        version: json["version"]["name"].as_str().unwrap_or("").to_string(),
        motd: strip_codes(&text_of(&json["description"])),
        latency_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints() {
        for value in [0, 1, 127, 128, 255, 25565, 2_097_151, i32::MAX, -1] {
            let mut out = Vec::new();
            write_varint(&mut out, value);
            assert_eq!(read_varint(&mut out.as_slice()).unwrap(), value);
        }
    }

    #[test]
    fn status_parsing() {
        let s = parse_status(
            br#"{"version":{"name":"1.21.4","protocol":769},"players":{"max":100,"online":5},
               "description":{"text":"\u00a7aHello ","extra":[{"text":"world"}]}}"#,
            12,
        )
        .unwrap();
        assert_eq!(s.online, 5);
        assert_eq!(s.max, 100);
        assert_eq!(s.motd, "Hello world");
        assert_eq!(s.latency_ms, 12);
    }

    #[test]
    fn servers_dat_sync_keeps_existing() {
        let dir = std::env::temp_dir().join(format!("rus-servers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        sync_servers_dat(&dir, &[Server { name: "A".into(), address: "a.net".into() }]).unwrap();
        sync_servers_dat(
            &dir,
            &[
                Server { name: "A again".into(), address: "A.net".into() },
                Server { name: "B".into(), address: "b.net:25570".into() },
            ],
        )
        .unwrap();
        let list = read_servers_dat(&dir);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "A");
        assert_eq!(list[1].address, "b.net:25570");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
