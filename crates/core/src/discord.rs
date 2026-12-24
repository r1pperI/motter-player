//! Shows the song in the listener's Discord, through the pipe that Discord opens on this computer.
//! Nothing goes over the network from here.

use crate::brand;
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playing {
    pub title: String,
    pub artists: String,
    pub cover: String,
    pub uri: String,
    /// When it began and will end, in ms since 1970. `None` while paused.
    pub times: Option<(u64, u64)>,
}

/// Gives the song to a thread of its own. Without it nothing is shown.
pub struct Discord(Sender<Option<Playing>>);

impl Discord {
    /// `None` as long as the project has no application at Discord.
    pub fn start() -> Option<Self> {
        let id = brand::DISCORD_CLIENT_ID?;
        let (sender, news) = std::sync::mpsc::channel();
        std::thread::Builder::new().name("discord".into()).spawn(move || run(id, &news)).ok()?;
        Some(Self(sender))
    }

    pub fn show(&self, playing: Option<Playing>) {
        let _ = self.0.send(playing);
    }
}

const HANDSHAKE: u32 = 0;
const MESSAGE: u32 = 1;
/// Discord takes five changes in twenty seconds.
const PAUSE: Duration = Duration::from_secs(4);

fn run(id: &str, news: &Receiver<Option<Playing>>) {
    let mut pipe: Option<Pipe> = None;
    let mut wanted: Option<Playing> = None;
    let mut shown: Option<Playing> = None;
    let mut next = Instant::now();
    let mut number = 0u64;
    loop {
        let open = wanted != shown;
        let wait = if open { next.saturating_duration_since(Instant::now()) } else { Duration::from_secs(3600) };
        match news.recv_timeout(wait) {
            Ok(new) => {
                wanted = new;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) if !open => continue,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if pipe.is_none() {
            pipe = connect(id).ok();
        }
        number += 1;
        let done = pipe.as_mut().is_some_and(|p| {
            let message = json!({"cmd": "SET_ACTIVITY", "args": {"pid": std::process::id(), "activity": wanted.as_ref().map(activity)}, "nonce": number.to_string()});
            write_frame(p, MESSAGE, &message).and_then(|()| read_frame(p)).is_ok()
        });
        if done {
            shown = wanted.clone();
            next = Instant::now() + PAUSE;
        } else {
            // Discord is not running, or was closed: it shows nothing then.
            pipe = None;
            shown = None;
            next = Instant::now() + Duration::from_secs(20);
        }
    }
}

/// Discord wants 2 to 128 characters.
fn short(text: &str) -> String {
    let mut out: String = text.chars().take(128).collect();
    while out.chars().count() < 2 {
        out.push('\u{2800}');
    }
    out
}

fn activity(p: &Playing) -> Value {
    let mut out = json!({"type": 2, "details": short(&p.title), "state": short(&p.artists)});
    if let Some((start, end)) = p.times {
        out["timestamps"] = json!({"start": start, "end": end});
    }
    let page = p.uri.strip_prefix("spotify:").and_then(|u| u.split_once(':')).filter(|(kind, id)| {
        matches!(*kind, "track" | "episode") && !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())
    });
    let page = page.map(|(kind, id)| format!("https://open.spotify.com/{kind}/{id}"));
    if let Some(page) = &page {
        out["details_url"] = json!(page);
    }
    // Covers of the listener's own files stay here.
    if p.cover.starts_with("https://") {
        out["assets"] = json!({"large_image": p.cover});
        if let Some(page) = &page {
            out["assets"]["large_url"] = json!(page);
        }
    }
    if let Some(project) = brand::PROJECT {
        out["buttons"] = json!([{"label": brand::NAME, "url": format!("https://github.com/{project}")}]);
    }
    out
}

fn write_frame(to: &mut impl Write, code: u32, message: &Value) -> io::Result<()> {
    let body = message.to_string();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend(code.to_le_bytes());
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body.as_bytes());
    to.write_all(&frame)?;
    to.flush()
}

fn read_frame(from: &mut impl Read) -> io::Result<Value> {
    let mut head = [0; 8];
    from.read_exact(&mut head)?;
    let code = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if code != MESSAGE || size > 1 << 16 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; size];
    from.read_exact(&mut body)?;
    let answer: Value = serde_json::from_slice(&body)?;
    if answer["evt"] == "ERROR" { Err(io::ErrorKind::InvalidData.into()) } else { Ok(answer) }
}

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(not(windows))]
type Pipe = std::os::unix::net::UnixStream;

fn connect(id: &str) -> io::Result<Pipe> {
    let mut pipe = (0..10).find_map(open).ok_or(io::ErrorKind::NotFound)?;
    write_frame(&mut pipe, HANDSHAKE, &json!({"v": 1, "client_id": id}))?;
    let answer = read_frame(&mut pipe)?;
    if answer["evt"] == "READY" { Ok(pipe) } else { Err(io::ErrorKind::InvalidData.into()) }
}

#[cfg(windows)]
fn open(number: u32) -> Option<Pipe> {
    std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{number}")).ok()
}

#[cfg(not(windows))]
fn open(number: u32) -> Option<Pipe> {
    let folder = ["XDG_RUNTIME_DIR", "TMPDIR"].iter().find_map(std::env::var_os).unwrap_or_else(|| "/tmp".into());
    let pipe = Pipe::connect(std::path::Path::new(&folder).join(format!("discord-ipc-{number}"))).ok()?;
    pipe.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    Some(pipe)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Playing {
        Playing { title: "Low Orbit".into(), artists: "Satellite Choir".into(), cover: "https://i.scdn.co/image/ab".into(), uri: "spotify:track:abc123".into(), times: Some((1000, 61_000)) }
    }

    #[test]
    fn a_song_is_shown_with_its_cover_and_times() {
        let a = activity(&song());
        assert_eq!(a["type"], 2);
        assert_eq!(a["details"], "Low Orbit");
        assert_eq!(a["timestamps"]["end"], 61_000);
        assert_eq!(a["assets"]["large_url"], "https://open.spotify.com/track/abc123");
        assert!(activity(&Playing { times: None, ..song() }).get("timestamps").is_none());
    }

    #[test]
    fn files_of_the_listener_stay_private() {
        let a = activity(&Playing { cover: "local-cover:C:\\Music\\a.mp3".into(), uri: "spotify:local:a:b:c:1".into(), title: "x".repeat(300), artists: String::new(), ..song() });
        assert!(a.get("assets").is_none() && a.get("details_url").is_none());
        assert_eq!(a["details"].as_str().unwrap().chars().count(), 128);
        assert_eq!(a["state"].as_str().unwrap().chars().count(), 2);
    }

    #[test]
    fn frames_go_there_and_back() {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, MESSAGE, &json!({"evt": "READY"})).unwrap();
        assert_eq!(bytes[..8], [1, 0, 0, 0, 15, 0, 0, 0]);
        assert_eq!(read_frame(&mut &bytes[..]).unwrap()["evt"], "READY");
        assert!(read_frame(&mut &bytes[..9]).is_err());
        let mut error = Vec::new();
        write_frame(&mut error, MESSAGE, &json!({"evt": "ERROR"})).unwrap();
        assert!(read_frame(&mut &error[..]).is_err());
        assert!(read_frame(&mut &[1, 0, 0, 0, 255, 255, 255, 255][..]).is_err());
    }
}
