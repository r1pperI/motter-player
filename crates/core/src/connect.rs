//! Sees and controls what plays on the listener's other devices. The program registers as a hidden
//! device that cannot play. The address of the socket holds the token, so errors are never passed on.

use crate::api::{encode, Api};
use crate::error::Error;
use crate::proto::{self, Message};
use crate::session::operations;
use crate::{brand, user_data};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message as Frame;

const DEALER: &str = "wss://dealer.g2.spotify.com:443/";
/// No answer may be larger than this once it is unpacked.
const MOST: u64 = 8 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceKind {
    #[default]
    Other,
    Computer,
    Phone,
    Speaker,
    Tv,
    Car,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub volume: f32,
    pub can_change_volume: bool,
    pub can_take_over: bool,
    pub active: bool,
    /// Soloist of this computer.
    pub here: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub uri: String,
    pub context: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: String,
    pub position_ms: u64,
    pub at: Instant,
    pub duration_ms: u64,
    pub playing: bool,
    pub loading: bool,
    pub shuffle: bool,
    pub repeat_context: bool,
    pub repeat_track: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub connected: bool,
    pub devices: Vec<Device>,
    pub playing: Option<Playing>,
}

impl State {
    /// What plays somewhere else, and where.
    pub fn elsewhere(&self) -> Option<(&Device, &Playing)> {
        let device = self.devices.iter().find(|d| d.active && !d.here)?;
        Some((device, self.playing.as_ref()?))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    SetPaused(bool),
    Next,
    Previous,
    Seek(u64),
    Shuffle(bool),
    /// The whole list, one song.
    Repeat(bool, bool),
    Volume(f32),
    AddToQueue(String),
    PlayNext(String),
    /// Goes on playing on the device with this id.
    Transfer(String),
}

/// Lives as long as the listener wants to see the other devices.
pub struct Connect {
    state: Arc<Mutex<Arc<State>>>,
    commands: UnboundedSender<Command>,
    changed: Arc<dyn Fn() + Send + Sync>,
}

impl Connect {
    pub fn start(handle: &tokio::runtime::Handle, api: Api, changed: impl Fn() + Send + Sync + 'static) -> Self {
        let state: Arc<Mutex<Arc<State>>> = Arc::default();
        let (commands, wanted) = unbounded_channel();
        let shared = Shared { api, own: own_id(), state: state.clone(), changed: Arc::new(changed) };
        let changed = shared.changed.clone();
        handle.spawn(run(shared, wanted));
        Self { state, commands, changed }
    }

    pub fn state(&self) -> Arc<State> {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// The change is seen at once, and taken back if the device does not follow.
    pub fn send(&self, command: Command) {
        if let Ok(mut state) = self.state.lock() {
            expect(Arc::make_mut(&mut state), &command);
        }
        let _ = self.commands.send(command);
        (self.changed)();
    }
}

#[derive(Clone)]
struct Shared {
    api: Api,
    own: String,
    state: Arc<Mutex<Arc<State>>>,
    changed: Arc<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn put(&self, new: State) {
        if let Ok(mut state) = self.state.lock() {
            if **state == new {
                return;
            }
            *state = Arc::new(new);
        }
        (self.changed)();
    }

    fn put_cluster(&self, bytes: &[u8]) {
        if let Some(new) = Message::read(bytes).map(|c| read_cluster(&c, &self.own, Instant::now())) {
            self.put(new);
        }
    }
}

/// Random, and the same at every start.
fn own_id() -> String {
    let file = user_data::data_dir().join("device-id");
    let known = std::fs::read_to_string(&file).ok().map(|s| s.trim().to_owned());
    if let Some(id) = known.filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())) {
        return id;
    }
    let id = random_hex(20);
    let _ = std::fs::create_dir_all(user_data::data_dir()).and_then(|()| std::fs::write(&file, &id));
    id
}

fn random_hex(size: usize) -> String {
    use ring::rand::SecureRandom;
    let mut bytes = vec![0; size];
    ring::rand::SystemRandom::new().fill(&mut bytes).expect("the system has random numbers");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn random_uuid() -> String {
    let h = random_hex(16);
    format!("{}-{}-4{}-a{}-{}", &h[..8], &h[8..12], &h[13..16], &h[17..20], &h[20..])
}

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

async fn run(shared: Shared, mut wanted: UnboundedReceiver<Command>) {
    let (orders, work) = unbounded_channel();
    let worker = tokio::spawn(obey(shared.clone(), work));
    let mut pause = 1;
    loop {
        let began = Instant::now();
        let ended = socket(&shared, &mut wanted, &orders).await;
        shared.put(State::default());
        if ended {
            break;
        }
        pause = if began.elapsed() > Duration::from_secs(60) { 1 } else { (pause * 2).min(120) };
        let again = tokio::time::sleep(Duration::from_secs(pause));
        tokio::pin!(again);
        let stopped = loop {
            tokio::select! {
                () = &mut again => break false,
                // Nobody is there to follow it.
                command = wanted.recv() => if command.is_none() { break true },
            }
        };
        if stopped {
            break;
        }
    }
    worker.abort();
    let _ = tokio::time::timeout(Duration::from_secs(3), shared.api.connect_leave(&shared.own)).await;
}

/// One connection from its beginning to its end. `true` when the listener has enough.
async fn socket(shared: &Shared, wanted: &mut UnboundedReceiver<Command>, orders: &UnboundedSender<Command>) -> bool {
    let Ok(token) = shared.api.session().token().await else { return wanted.is_closed() };
    let Ok(mut request) = format!("{DEALER}?access_token={}", encode(&token)).into_client_request() else { return false };
    let headers = &operations()["headers"];
    for name in ["User-Agent", "App-Platform", "Spotify-App-Version"] {
        if let Ok(value) = headers[name].as_str().unwrap_or_default().parse() {
            request.headers_mut().insert(name, value);
        }
    }
    let opened = tokio::time::timeout(Duration::from_secs(15), tokio_tungstenite::connect_async(request)).await;
    let Ok(Ok((mut socket, _))) = opened else { return wanted.is_closed() };
    let mut ping = tokio::time::interval(Duration::from_secs(15));
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping.reset();
    let mut answered = true;
    loop {
        tokio::select! {
            command = wanted.recv() => match command {
                Some(command) => {
                    let _ = orders.send(command);
                }
                None => {
                    let _ = socket.close(None).await;
                    return true;
                }
            },
            _ = ping.tick() => {
                if !std::mem::replace(&mut answered, false) || socket.send(Frame::text(r#"{"type":"ping"}"#)).await.is_err() {
                    return false;
                }
            }
            frame = socket.next() => {
                let text = match frame {
                    Some(Ok(Frame::Text(text))) => text,
                    Some(Ok(Frame::Close(_)) | Err(_)) | None => return false,
                    Some(Ok(_)) => continue,
                };
                answered = true;
                match read_frame(&text) {
                    News::Id(id) => match shared.api.connect_register(&shared.own, &id).await {
                        Ok(cluster) => shared.put_cluster(&cluster),
                        Err(_) => return false,
                    },
                    News::Cluster(cluster) => shared.put_cluster(&cluster),
                    News::Answer(answer) => {
                        if socket.send(Frame::text(answer)).await.is_err() {
                            return false;
                        }
                    }
                    News::Nothing => {}
                }
            }
        }
    }
}

/// One order after the other. While one is on its way only the newest place and volume are kept.
async fn obey(shared: Shared, mut work: UnboundedReceiver<Command>) {
    let mut waiting: Vec<Command> = Vec::new();
    loop {
        if waiting.is_empty() {
            match tokio::time::timeout(Duration::from_secs(3600), work.recv()).await {
                Ok(Some(command)) => waiting.push(command),
                Ok(None) => return,
                Err(_) => continue,
            }
        }
        while let Ok(command) = work.try_recv() {
            add(&mut waiting, command);
        }
        let command = waiting.remove(0);
        let target = shared.state.lock().ok().and_then(|s| s.devices.iter().find(|d| d.active).map(|d| d.id.clone()));
        let _ = match (&command, target) {
            (_, Some(target)) => shared.api.connect_command(&shared.own, &target, &command).await,
            // Nothing plays anywhere: only a device can be chosen.
            (Command::Transfer(_), None) => shared.api.connect_command(&shared.own, &shared.own, &command).await,
            _ => Ok(()),
        };
        if waiting.is_empty() && work.is_empty() {
            // What really came of it, also when the news of it got lost.
            if let Ok(Some(next)) = tokio::time::timeout(Duration::from_millis(2500), work.recv()).await {
                waiting.push(next);
            } else if let Ok(cluster) = shared.api.connect_cluster(&shared.own).await {
                shared.put_cluster(&cluster);
            }
        }
    }
}

fn add(waiting: &mut Vec<Command>, new: Command) {
    if matches!((waiting.last(), &new), (Some(Command::Volume(_)), Command::Volume(_)) | (Some(Command::Seek(_)), Command::Seek(_))) {
        waiting.pop();
    }
    waiting.push(new);
}

/// Shows a change before the device has confirmed it.
fn expect(state: &mut State, command: &Command) {
    if let (Command::Volume(v), Some(d)) = (command, state.devices.iter_mut().find(|d| d.active)) {
        d.volume = *v;
    }
    let Some(p) = &mut state.playing else { return };
    match command {
        Command::SetPaused(paused) => {
            if p.playing {
                p.position_ms += p.at.elapsed().as_millis() as u64;
            }
            (p.playing, p.at) = (!paused, Instant::now());
        }
        Command::Seek(ms) => (p.position_ms, p.at) = (*ms, Instant::now()),
        Command::Shuffle(on) => p.shuffle = *on,
        Command::Repeat(context, track) => (p.repeat_context, p.repeat_track) = (*context, *track),
        _ => {}
    }
}

#[derive(Debug, PartialEq)]
enum News {
    Id(String),
    Cluster(Vec<u8>),
    Answer(String),
    Nothing,
}

fn read_frame(text: &str) -> News {
    let Ok(frame) = serde_json::from_str::<Value>(text) else { return News::Nothing };
    match frame["type"].as_str() {
        Some("ping") => return News::Answer(json!({"type": "pong"}).to_string()),
        Some("request") => return News::Answer(json!({"type": "reply", "key": frame["key"], "payload": {"success": false}}).to_string()),
        Some("message") => {}
        _ => return News::Nothing,
    }
    if let Some(id) = frame["headers"]["Spotify-Connection-Id"].as_str() {
        return News::Id(id.to_owned());
    }
    if frame["uri"].as_str().is_none_or(|u| !u.starts_with("hm://connect-state/v1/cluster")) {
        return News::Nothing;
    }
    let update = frame["payloads"][0].as_str().and_then(|p| base64::engine::general_purpose::STANDARD.decode(p).ok()).and_then(unpack);
    let cluster = update.as_deref().and_then(Message::read).and_then(|u| u.all(1).last().map(<[u8]>::to_vec));
    cluster.map_or(News::Nothing, News::Cluster)
}

fn unpack(bytes: Vec<u8>) -> Option<Vec<u8>> {
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return Some(bytes);
    }
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(&bytes[..]).take(MOST).read_to_end(&mut out).ok()?;
    Some(out)
}

fn read_cluster(cluster: &Message, own: &str, now: Instant) -> State {
    let active = cluster.text(2);
    let mut devices: Vec<Device> = Vec::new();
    for entry in cluster.messages(4) {
        let (id, info) = (entry.text(1), entry.message(2));
        let abilities = info.message(4);
        // Hidden ones are programs like this one.
        if id.is_empty() || id == own || abilities.is(12) {
            continue;
        }
        let name = info.text(3).to_owned();
        devices.push(Device {
            id: id.to_owned(),
            here: name == brand::NAME,
            name,
            kind: match info.number(7) {
                1 | 14 => DeviceKind::Computer,
                2 | 3 => DeviceKind::Phone,
                4 | 6 | 10 | 11 => DeviceKind::Speaker,
                5 | 7 | 8 | 9 => DeviceKind::Tv,
                12 => DeviceKind::Car,
                _ => DeviceKind::Other,
            },
            volume: info.number(2).min(65535) as f32 / 65535.,
            can_change_volume: !abilities.is(13),
            can_take_over: abilities.is(19),
            active: id == active,
        });
    }
    devices.sort_by(|a, b| (!a.here, &a.name, &a.id).cmp(&(!b.here, &b.name, &b.id)));
    let player = cluster.message(3);
    State { connected: true, playing: read_playing(&player, cluster.number(9), now), devices }
}

fn read_playing(p: &Message, server_ms: u64, now: Instant) -> Option<Playing> {
    let track = p.message(7);
    let uri = track.text(1);
    if uri.is_empty() {
        return None;
    }
    let facts: Vec<(&str, &str)> = track.messages(3).map(|e| (e.text(1), e.text(2))).collect();
    let fact = |name: &str| facts.iter().find(|f| f.0 == name).map(|f| f.1).unwrap_or_default();
    let duration_ms = if p.number(11) > 0 { p.number(11) } else { fact("duration").parse().unwrap_or(0) };
    let playing = p.is(12) && !p.is(13);
    // Numbers below zero come as very large ones.
    let mut position_ms = Some(p.number(10)).filter(|n| *n < 1 << 40).unwrap_or(0);
    if playing {
        position_ms += server_ms.saturating_sub(p.number(1)).min(if p.number(1) > 0 { u64::MAX } else { 0 });
    }
    if duration_ms > 0 {
        position_ms = position_ms.min(duration_ms);
    }
    let cover = fact("image_url");
    let options = p.message(16);
    Some(Playing {
        uri: uri.to_owned(),
        context: p.text(2).to_owned(),
        title: fact("title").to_owned(),
        artist: fact("artist_name").to_owned(),
        album: fact("album_title").to_owned(),
        cover: cover.strip_prefix("spotify:image:").map_or_else(|| cover.to_owned(), |id| format!("https://i.scdn.co/image/{id}")),
        position_ms,
        at: now,
        duration_ms,
        playing,
        loading: p.is(14),
        shuffle: options.is(1),
        repeat_context: options.is(2),
        repeat_track: options.is(3),
    })
}

/// What [`Api::connect_register`] sends.
pub(crate) fn registration(own: &str) -> Vec<u8> {
    let abilities = [proto::number(12, 1), proto::number(22, 1), proto::number(23, 1)].concat();
    let info = [
        proto::text(3, brand::NAME),
        proto::bytes(4, &abilities),
        proto::text(6, brand::VERSION),
        proto::number(7, 1),
        proto::text(10, own),
    ]
    .concat();
    let device = [proto::bytes(1, &info), proto::bytes(2, &[])].concat();
    [proto::bytes(2, &device), proto::number(3, 2), proto::number(5, 9), proto::number(6, 1), proto::number(12, unix_ms())].concat()
}

/// The path below the base, `true` for PUT, and the body.
pub(crate) fn order(own: &str, target: &str, command: &Command) -> (String, bool, Value) {
    let (from, to) = (encode(own), encode(target));
    let player = |what: Value| (format!("/player/command/from/{from}/to/{to}"), false, json!({"command": what, "connection_type": "CONNECT", "intent_id": random_uuid()}));
    match command {
        Command::SetPaused(true) => player(json!({"endpoint": "pause"})),
        Command::SetPaused(false) => player(json!({"endpoint": "resume"})),
        Command::Next => player(json!({"endpoint": "skip_next"})),
        Command::Previous => player(json!({"endpoint": "skip_prev"})),
        Command::Seek(ms) => player(json!({"endpoint": "seek_to", "value": ms, "position": ms})),
        Command::Shuffle(on) => player(json!({"endpoint": "set_shuffling_context", "value": on})),
        Command::Repeat(_, true) => player(json!({"endpoint": "set_repeating_track", "value": true})),
        Command::Repeat(on, false) => player(json!({"endpoint": "set_repeating_context", "value": on})),
        Command::AddToQueue(uri) => player(json!({"endpoint": "add_to_queue", "track": {"uri": uri}})),
        Command::PlayNext(uri) => player(json!({"endpoint": "play_as_next_in_queue", "track": {"uri": uri}})),
        Command::Volume(v) => {
            let volume = (v.clamp(0., 1.) * 65535.).round() as u32;
            (format!("/connect/volume/from/{from}/to/{to}"), true, json!({"volume": volume, "connection_type": "CONNECT"}))
        }
        Command::Transfer(id) => (
            format!("/connect/transfer/from/{to}/to/{}", encode(id)),
            false,
            json!({"transfer_options": {"restore_paused": "resume", "restore_position": "extrapolate"}}),
        ),
    }
}

impl Api {
    async fn connect_command(&self, own: &str, target: &str, command: &Command) -> Result<(), Error> {
        let (path, put, body) = order(own, target, command);
        self.connect_json(put, &path, &body).await?;
        if matches!(command, Command::Repeat(true, false) | Command::Repeat(false, false)) {
            // Repeating one song is a switch of its own.
            let (path, _, mut body) = order(own, target, &Command::Repeat(false, true));
            body["command"]["value"] = json!(false);
            self.connect_json(false, &path, &body).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{bytes, number, text};

    fn entry(key: &str, value: &str) -> Vec<u8> {
        bytes(3, &[text(1, key), text(2, value)].concat())
    }

    fn device(id: &str, name: &str, kind: u64, abilities: &[u8]) -> Vec<u8> {
        let info = [text(3, name), number(2, 32768), bytes(4, abilities), number(7, kind)].concat();
        bytes(4, &[text(1, id), bytes(2, &info)].concat())
    }

    fn cluster(playing: bool) -> Vec<u8> {
        let track = [text(1, "spotify:track:a"), entry("title", "Low Orbit"), entry("artist_name", "Satellite Choir"), entry("image_url", "spotify:image:ab12")].concat();
        let player = [
            number(1, 1_000_000),
            text(2, "spotify:album:x"),
            bytes(7, &track),
            number(10, 5_000),
            number(11, 60_000),
            number(12, 1),
            number(13, u64::from(!playing)),
            bytes(16, &number(2, 1)),
        ]
        .concat();
        [
            text(2, "phone"),
            bytes(3, &player),
            device("phone", "Pocket", 3, &number(19, 1)),
            device("tv", "Living room", 5, &number(13, 1)),
            device("here", brand::NAME, 1, &number(19, 1)),
            device("ghost", "Somebody", 1, &number(12, 1)),
            device("own", "Self", 1, &[]),
            number(9, 1_002_000),
        ]
        .concat()
    }

    #[test]
    fn a_cluster_tells_devices_and_what_plays() {
        let now = Instant::now();
        let bytes = cluster(true);
        let s = read_cluster(&Message::read(&bytes).unwrap(), "own", now);
        assert_eq!(s.devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), [brand::NAME, "Living room", "Pocket"]);
        assert!(!s.devices[1].can_change_volume && s.devices[2].can_take_over && s.devices[0].here);
        let (d, p) = s.elsewhere().unwrap();
        assert_eq!((d.name.as_str(), d.kind), ("Pocket", DeviceKind::Phone));
        assert!((d.volume - 0.5).abs() < 0.01);
        assert_eq!((p.position_ms, p.duration_ms, p.playing, p.repeat_context), (7_000, 60_000, true, true));
        assert_eq!((p.title.as_str(), p.cover.as_str()), ("Low Orbit", "https://i.scdn.co/image/ab12"));
        let bytes = cluster(false);
        assert_eq!(read_cluster(&Message::read(&bytes).unwrap(), "own", now).playing.unwrap().position_ms, 5_000);
        assert_eq!(read_cluster(&Message::default(), "own", now), State { connected: true, ..State::default() });
    }

    #[test]
    fn frames_of_the_socket() {
        assert_eq!(read_frame(r#"{"type":"message","headers":{"Spotify-Connection-Id":"abc="}}"#), News::Id("abc=".into()));
        assert_eq!(read_frame(r#"{"type":"ping"}"#), News::Answer(r#"{"type":"pong"}"#.into()));
        let News::Answer(reply) = read_frame(r#"{"type":"request","key":"k1"}"#) else { panic!() };
        assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), json!({"type": "reply", "key": "k1", "payload": {"success": false}}));
        let update = bytes(1, b"\x10\x01");
        let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut zip, &update).unwrap();
        for payload in [update, zip.finish().unwrap()] {
            let frame = json!({"type": "message", "uri": "hm://connect-state/v1/cluster", "payloads": [base64::engine::general_purpose::STANDARD.encode(payload)]});
            assert_eq!(read_frame(&frame.to_string()), News::Cluster(vec![16, 1]));
        }
        for other in ["", "{}", r#"{"type":"message","uri":"hm://other"}"#, r#"{"type":"message","uri":"hm://connect-state/v1/cluster","payloads":["*"]}"#] {
            assert_eq!(read_frame(other), News::Nothing);
        }
    }

    #[test]
    fn orders_have_the_right_address() {
        let (path, put, body) = order("me", "tv", &Command::Seek(1500));
        assert_eq!((path.as_str(), put, &body["command"]), ("/player/command/from/me/to/tv", false, &json!({"endpoint": "seek_to", "value": 1500, "position": 1500})));
        assert_eq!(body["intent_id"].as_str().unwrap().len(), 36);
        let (path, put, body) = order("me", "tv", &Command::Volume(1.));
        assert_eq!((path.as_str(), put, body["volume"].as_u64()), ("/connect/volume/from/me/to/tv", true, Some(65535)));
        assert_eq!(order("me", "tv", &Command::Transfer("phone".into())).0, "/connect/transfer/from/tv/to/phone");
    }

    #[test]
    fn only_the_newest_volume_waits() {
        let mut waiting = vec![Command::Next];
        for v in [0.1, 0.2, 0.3] {
            add(&mut waiting, Command::Volume(v));
        }
        add(&mut waiting, Command::Next);
        assert_eq!(waiting, [Command::Next, Command::Volume(0.3), Command::Next]);
    }

    #[test]
    fn changes_are_seen_at_once() {
        let bytes = cluster(true);
        let mut s = read_cluster(&Message::read(&bytes).unwrap(), "own", Instant::now());
        for c in [Command::SetPaused(true), Command::Volume(0.9), Command::Repeat(false, true)] {
            expect(&mut s, &c);
        }
        let (d, p) = s.elsewhere().unwrap();
        assert!(!p.playing && p.position_ms >= 7_000 && p.repeat_track && d.volume == 0.9);
    }

    #[test]
    fn the_registration_is_hidden_and_cannot_play() {
        let all = registration("me");
        let m = Message::read(&all).unwrap();
        let info = m.message(2).message(1);
        assert_eq!((info.text(10), info.text(3), info.number(1), info.message(4).number(2)), ("me", brand::NAME, 0, 0));
        assert!(info.message(4).is(12) && m.number(3) == 2 && m.number(12) > 0);
    }
}
