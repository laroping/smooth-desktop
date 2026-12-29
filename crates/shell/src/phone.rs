//! The paired phone, through the local API of NectarLink (its `docs/api.md`): it listens on this
//! computer only, and only once the user has switched it on in NectarLink.
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// What is known of the phone.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phone {
    /// Not asked yet.
    #[default]
    Unknown,
    /// NectarLink is not running, or its API is off.
    Unreachable,
    /// No phone is paired.
    None,
    /// Never empty.
    Paired(Vec<Device>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub online: bool,
    pub battery: Option<u8>,
    pub charging: bool,
    pub ringing: bool,
}

impl Phone {
    /// The one the user picked, else the first that is online, else the first paired one.
    pub fn chosen(&self, wanted: &str) -> Option<&Device> {
        let Phone::Paired(list) = self else { return None };
        list.iter().find(|d| d.id == wanted).or_else(|| list.iter().find(|d| d.online)).or_else(|| list.first())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Ring(bool),
    Clipboard,
}

fn request(method: &str, path: &str, body: Option<Value>) -> Option<Value> {
    // Read each time: the port and the token may change.
    let file = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Nectarlink").join("api-token.json");
    let key: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let (port, token) = (u16::try_from(key["port"].as_u64()?).ok()?, key["token"].as_str()?);
    if !token.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut s = TcpStream::connect_timeout(&at, Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
    let body = body.map(|b| b.to_string()).unwrap_or_default();
    // HTTP/1.0: the answer ends where the connection does.
    let head = format!("{method} {path} HTTP/1.0\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len());
    s.write_all((head + &body).as_bytes()).ok()?;
    let mut answer = Vec::new();
    s.take(4 << 20).read_to_end(&mut answer).ok()?;
    parse(&answer)
}

fn parse(answer: &[u8]) -> Option<Value> {
    let answer = std::str::from_utf8(answer).ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    if head.split_whitespace().nth(1)? != "200" {
        return None;
    }
    serde_json::from_str(body).ok()
}

fn paired(devices: &Value) -> Phone {
    let Some(list) = devices["devices"].as_array() else { return Phone::Unreachable };
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let list: Vec<Device> = list
        .iter()
        .map(|d| {
            let online = d["online"] == true;
            Device {
                id: text(&d["id"]),
                name: d["nickname"].as_str().map_or_else(|| text(&d["name"]), str::to_string),
                online,
                battery: d["battery"]["level"].as_u64().filter(|_| online).map(|n| n.min(100) as u8),
                charging: d["battery"]["charging"] == true,
                ringing: d["ringing"] == true,
            }
        })
        .collect();
    if list.is_empty() {
        Phone::None
    } else {
        Phone::Paired(list)
    }
}

/// Slow: not for the thread of the interface.
pub fn look() -> Phone {
    request("GET", "/v1/devices", None).map_or(Phone::Unreachable, |v| paired(&v))
}

/// Slow as well. `device`: the phone's id.
pub fn ask(what: Ask, device: &str) {
    match what {
        Ask::Ring(on) => {
            request("POST", "/v1/ring", Some(json!({ "device": device, "on": on })));
        }
        Ask::Clipboard => {
            let text = request("GET", "/v1/clipboard", None).and_then(|v| v["text"].as_str().map(str::to_string));
            if let Some(text) = text.filter(|t| !t.is_empty()) {
                request("POST", "/v1/clipboard", Some(json!({ "device": device, "text": text })));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_picked_device_is_shown_else_the_online_one() {
        let v = parse(b"HTTP/1.0 200 OK\r\nX: y\r\n\r\n{\"devices\":[{\"id\":\"a\",\"name\":\"Old\",\"online\":false},{\"id\":\"b\",\"name\":\"Pixel\",\"nickname\":null,\"online\":true,\"battery\":{\"level\":84,\"charging\":true}}]}").unwrap();
        let phone = paired(&v);
        let online = Device { id: "b".into(), name: "Pixel".into(), online: true, battery: Some(84), charging: true, ringing: false };
        assert_eq!(phone.chosen(""), Some(&online));
        assert_eq!(phone.chosen("gone"), Some(&online));
        assert_eq!(phone.chosen("a").map(|d| d.name.as_str()), Some("Old"));
        assert_eq!(paired(&json!({ "devices": [] })), Phone::None);
        assert!(parse(b"HTTP/1.0 401 Unauthorized\r\n\r\n{}").is_none());
    }
}
