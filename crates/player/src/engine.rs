//! Decides what plays. It runs on a thread of its own: [`Player`] sends it commands and reads the
//! state it publishes.

mod cast;
mod own_sound;

use crate::ab_repeat::{AbAction, AbRepeat};
use crate::queue::{Queue, RepeatMode, Upcoming};
use crate::soloist::{Playback, Soloist, SoloistInfo, SoloistStatus};
use motter_core::catalog::{Narration, Track};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// So many of the next songs are shown.
const SHOWN: usize = 200;
/// Songs in a row that may fail before it stops trying.
const PATIENCE: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sleep {
    After(Duration),
    EndOfTrack,
}

#[derive(Clone, Debug)]
pub enum PlayerCommand {
    Play { label: String, uri: String, tracks: Vec<Track>, index: usize },
    /// Shows what was there before the last exit, paused.
    Restore { label: String, uri: String, tracks: Vec<Track>, index: usize, position_ms: u64, volume: f32 },
    /// More songs of the context `uri`.
    Extend { uri: String, tracks: Vec<Track> },
    SetPaused(bool),
    TogglePause,
    SeekMs(u64),
    SetAbRepeat { generation: u64, action: AbAction },
    Stop,
    Next,
    Previous,
    AddToQueue(Track),
    PlayNext(Track),
    /// The numbers count as in [`PlayerState::upcoming`].
    Jump(usize),
    RemoveUpcoming(usize),
    MoveUpcoming(usize, usize),
    ClearQueue,
    SetVolume(f32),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    SetAutoAdvance(bool),
    SetAutoplay(bool),
    SetSleep(Option<Sleep>),
    SetOutput(Option<String>),
    SetSoloist { program: Option<PathBuf>, restart: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerState {
    pub now_playing: Option<Track>,
    pub playing: bool,
    pub paused: bool,
    pub audio_loading: bool,
    /// At the time `position_at`.
    pub position_ms: u64,
    pub position_at: Instant,
    pub duration_ms: u64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub autoplay: bool,
    pub context_label: String,
    pub context_uri: String,
    pub context_index: usize,
    pub upcoming: Arc<Vec<Upcoming>>,
    /// Counts the songs that began.
    pub playback_generation: u64,
    /// Counts the songs that came to their end.
    pub finished_serial: u64,
    pub error: Option<String>,
    pub format_label: String,
    pub audio_backend: &'static str,
    pub ab_repeat: AbRepeat,
    pub ab_repeat_available: bool,
    pub sleep_until: Option<Instant>,
    pub sleep_after_track: bool,
    pub soloist: SoloistInfo,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            now_playing: None,
            playing: false,
            paused: false,
            audio_loading: false,
            position_ms: 0,
            position_at: Instant::now(),
            duration_ms: 0,
            volume: 0.5,
            shuffle: false,
            repeat: RepeatMode::Off,
            autoplay: true,
            context_label: String::new(),
            context_uri: String::new(),
            context_index: 0,
            upcoming: Arc::default(),
            playback_generation: 0,
            finished_serial: 0,
            error: None,
            format_label: String::new(),
            audio_backend: "",
            ab_repeat: AbRepeat::Off,
            ab_repeat_available: false,
            sleep_until: None,
            sleep_after_track: false,
            soloist: SoloistInfo::default(),
        }
    }
}

impl PlayerState {
    pub fn is_playing(&self) -> bool {
        self.playing && !self.paused
    }

    /// Where the song is right now, without asking the engine.
    pub fn position_now(&self) -> u64 {
        let moved = if self.is_playing() && !self.audio_loading { self.position_at.elapsed().as_millis() as u64 } else { 0 };
        let now = self.position_ms + moved;
        if self.duration_ms > 0 { now.min(self.duration_ms) } else { now }
    }
}

/// What the engine needs from outside. The functions may take their time: they run elsewhere.
#[derive(Clone)]
pub struct Helpers {
    /// Songs that go on after the end of a context, given its address and that of the last song.
    pub more: Arc<dyn Fn(&str, &str) -> Vec<Track> + Send + Sync>,
    /// The MP3 of a line of the DJ.
    pub voice: Arc<dyn Fn(&Narration) -> Option<Vec<u8>> + Send + Sync>,
    /// Called when something else than the position changed.
    pub changed: Arc<dyn Fn() + Send + Sync>,
}

impl Default for Helpers {
    fn default() -> Self {
        Self { more: Arc::new(|_, _| Vec::new()), voice: Arc::new(|_| None), changed: Arc::new(|| ()) }
    }
}

pub struct Player {
    commands: Sender<PlayerCommand>,
    state: Arc<Mutex<Arc<PlayerState>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Player {
    pub fn spawn(helpers: Helpers) -> Self {
        Self::spawn_with(helpers, Soloist::spawn())
    }

    pub(crate) fn spawn_with(helpers: Helpers, soloist: Soloist) -> Self {
        let (commands, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(Arc::new(PlayerState::default())));
        let shared = state.clone();
        let thread = std::thread::Builder::new().name("player".into()).spawn(move || Engine::new(helpers, soloist, rx, shared).run());
        Self { commands, state, thread: thread.ok() }
    }

    pub fn send(&self, command: PlayerCommand) {
        let _ = self.commands.send(command);
    }

    pub fn snapshot(&self) -> Arc<PlayerState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn play_context(&self, label: String, uri: String, tracks: Vec<Track>, index: usize) {
        self.send(PlayerCommand::Play { label, uri, tracks, index });
    }
    pub fn toggle_pause(&self) {
        self.send(PlayerCommand::TogglePause);
    }
    pub fn next(&self) {
        self.send(PlayerCommand::Next);
    }
    pub fn previous(&self) {
        self.send(PlayerCommand::Previous);
    }
    pub fn stop(&self) {
        self.send(PlayerCommand::Stop);
    }
    pub fn seek_ms(&self, ms: u64) {
        self.send(PlayerCommand::SeekMs(ms));
    }
    pub fn set_volume(&self, volume: f32) {
        self.send(PlayerCommand::SetVolume(volume));
    }
    pub fn set_repeat(&self, repeat: RepeatMode) {
        self.send(PlayerCommand::SetRepeat(repeat));
    }
    pub fn play_next(&self, track: Track) {
        self.send(PlayerCommand::PlayNext(track));
    }
    pub fn set_auto_advance(&self, on: bool) {
        self.send(PlayerCommand::SetAutoAdvance(on));
    }
}

impl Drop for Player {
    /// Waits for the engine, which ends Soloist.
    fn drop(&mut self) {
        let (dead, _) = mpsc::channel();
        self.commands = dead;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) struct Engine {
    helpers: Helpers,
    rx: Receiver<PlayerCommand>,
    shared: Arc<Mutex<Arc<PlayerState>>>,
    state: PlayerState,
    queue: Queue,
    link: cast::Link,
    output: Option<String>,
    /// What to play as soon as the current song has let go.
    pending: Option<Track>,
    pending_seek: Option<u64>,
    /// `pending` follows by itself, nobody asked for it.
    pending_auto: bool,
    adopt: Option<Box<Playback>>,
    stop_requested: bool,
    /// Songs for after the end that are on their way.
    autoplay: Option<Receiver<Vec<Track>>>,
    /// The song after which they were asked for.
    autoplay_after: String,
    /// The queue is at its end and goes on as soon as they are there.
    awaiting: bool,
    /// The sleep timer turned going on off.
    advance_before_sleep: Option<bool>,
    failures: u32,
}

impl Engine {
    fn new(helpers: Helpers, soloist: Soloist, rx: Receiver<PlayerCommand>, shared: Arc<Mutex<Arc<PlayerState>>>) -> Self {
        Self {
            helpers,
            rx,
            shared,
            state: PlayerState::default(),
            queue: Queue::default(),
            link: cast::Link::new(soloist),
            output: None,
            pending: None,
            pending_seek: None,
            pending_auto: false,
            adopt: None,
            stop_requested: false,
            autoplay: None,
            autoplay_after: String::new(),
            awaiting: false,
            advance_before_sleep: None,
            failures: 0,
        }
    }

    fn run(mut self) {
        loop {
            self.stop_requested = false;
            if let Some(state) = self.adopt.take() {
                self.cast_adopted(state);
            } else if let Some(track) = self.pending.take() {
                self.begin_track(track.clone());
                if cast::on_soloist(&track) { self.cast(track) } else { self.play_own(track) }
            } else {
                match self.rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(command) => self.idle_command(command),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                self.sleep_due();
                self.absorb_autoplay();
                if self.pending.is_none() {
                    self.overhear();
                }
            }
        }
    }

    fn publish(&mut self) {
        self.state.position_at = Instant::now();
        let new = Arc::new(self.state.clone());
        let old = std::mem::replace(&mut *self.shared.lock().unwrap_or_else(|e| e.into_inner()), new);
        // The position moves by itself in the interface, only jumps are news.
        let expected = old.position_now();
        let mut same = PlayerState { position_ms: self.state.position_ms, position_at: self.state.position_at, ..(*old).clone() };
        same.upcoming = old.upcoming.clone();
        if same != self.state || expected.abs_diff(self.state.position_ms) > 300 {
            (self.helpers.changed)();
        }
    }

    fn sync_queue_state(&mut self) {
        self.state.context_label = self.queue.label.clone();
        self.state.context_uri = self.queue.context.clone();
        self.state.context_index = self.queue.index();
        self.state.shuffle = self.queue.shuffle();
        self.state.repeat = self.queue.repeat;
        self.state.upcoming = Arc::new(self.queue.upcoming(SHOWN));
    }

    /// Shows a song that is about to load.
    fn begin_track(&mut self, track: Track) {
        self.state.duration_ms = track.duration_ms;
        self.state.position_ms = self.pending_seek.unwrap_or(0);
        self.state.now_playing = Some(track);
        self.state.playing = true;
        self.state.paused = false;
        self.state.audio_loading = true;
        self.state.error = None;
        self.state.format_label.clear();
        self.state.ab_repeat.clear();
        self.state.playback_generation = self.state.playback_generation.wrapping_add(1);
        self.sync_queue_state();
        self.publish();
    }

    fn start_position(&mut self, duration_ms: u64) -> Option<u64> {
        self.pending_seek.take().filter(|ms| *ms > 0 && (duration_ms == 0 || *ms < duration_ms))
    }

    /// The song can't play, and neither could others.
    fn fail(&mut self, message: String) {
        self.state.error = Some(message);
        self.state.playing = false;
        self.state.paused = false;
        self.state.audio_loading = false;
        self.publish();
    }

    /// Only this song can't play: goes on with the next one, but not for ever.
    fn fail_song(&mut self, message: String) {
        self.failures += 1;
        self.fail(message);
        if self.failures < PATIENCE && self.queue.auto_advance {
            let mut next = self.queue.clone();
            next.repeat = RepeatMode::Off;
            if next.peek_next().is_some() {
                self.pending = self.queue.next_track(false);
                self.pending_seek = None;
                self.pending_auto = false;
            }
        }
    }

    /// The song came to its end.
    fn after_end(&mut self, position_ms: u64) {
        self.failures = 0;
        self.state.finished_serial = self.state.finished_serial.wrapping_add(1);
        self.state.position_ms = position_ms;
        if self.queue.auto_advance {
            self.pending = self.queue.next_track(true);
            self.pending_seek = None;
            self.pending_auto = true;
            if self.pending.is_some() || self.next_from_autoplay() {
                self.sync_queue_state();
                return;
            }
        }
        self.state.playing = false;
        self.state.paused = false;
        self.end_sleep();
        self.sync_queue_state();
        self.publish();
    }

    // Songs for after the end.

    fn wants_autoplay(&self) -> bool {
        self.state.autoplay && self.queue.auto_advance && self.queue.repeat == RepeatMode::Off && self.queue.context.starts_with("spotify:")
    }

    fn ask_for_more(&mut self) {
        let Some(last) = self.state.now_playing.as_ref().map(|t| t.uri.clone()) else { return };
        if self.autoplay.is_some() || self.autoplay_after == last {
            return;
        }
        self.autoplay_after = last.clone();
        let (tx, rx) = mpsc::channel();
        let (more, context) = (self.helpers.more.clone(), self.queue.context.clone());
        std::thread::spawn(move || {
            let _ = tx.send(more(&context, &last));
        });
        self.autoplay = Some(rx);
    }

    /// Asks for them during the last song, so that they are there in time.
    fn maybe_prefetch_autoplay(&mut self) {
        let left = self.state.duration_ms.saturating_sub(self.state.position_ms);
        if left < 40_000 && self.state.is_playing() && self.wants_autoplay() && self.queue.peek_next().is_none() {
            self.ask_for_more();
        }
    }

    fn absorb_autoplay(&mut self) {
        let Some(rx) = &self.autoplay else { return };
        let tracks = match rx.try_recv() {
            Ok(tracks) => tracks,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Vec::new(),
        };
        self.autoplay = None;
        let known: std::collections::HashSet<String> = self.queue.context_tracks().iter().map(|t| t.uri.clone()).collect();
        self.queue.extend(tracks.into_iter().filter(|t| !known.contains(&t.uri)).collect());
        self.sync_queue_state();
        if std::mem::take(&mut self.awaiting) {
            self.pending = self.queue.next_track(false);
            self.pending_seek = None;
            if self.pending.is_none() {
                self.state.playing = false;
                self.state.audio_loading = false;
            }
        }
        self.publish();
    }

    /// `true` when the queue goes on with them right now.
    fn next_from_autoplay(&mut self) -> bool {
        if !self.wants_autoplay() || self.queue.peek_next().is_some() {
            return false;
        }
        self.ask_for_more();
        self.awaiting = self.autoplay.is_some();
        false
    }

    // The sleep timer.

    /// `true` once, when it is time to be silent.
    fn sleep_due(&mut self) -> bool {
        if self.state.sleep_until.is_none_or(|at| Instant::now() < at) {
            return false;
        }
        self.state.sleep_until = None;
        self.publish();
        true
    }

    fn set_sleep(&mut self, sleep: Option<Sleep>) {
        self.end_sleep();
        match sleep {
            Some(Sleep::After(time)) => self.state.sleep_until = Some(Instant::now() + time),
            Some(Sleep::EndOfTrack) => {
                self.state.sleep_after_track = true;
                self.advance_before_sleep = Some(std::mem::replace(&mut self.queue.auto_advance, false));
            }
            None => {}
        }
        self.publish();
    }

    fn end_sleep(&mut self) {
        self.state.sleep_until = None;
        self.state.sleep_after_track = false;
        if let Some(before) = self.advance_before_sleep.take() {
            self.queue.auto_advance = before;
        }
    }

    // Commands.

    fn start(&mut self, track: Option<Track>) -> bool {
        self.awaiting = false;
        self.failures = 0;
        if track.is_none() {
            return false;
        }
        self.pending = track;
        self.pending_seek = None;
        self.pending_auto = false;
        true
    }

    /// Commands that mean the same whatever plays. `true` when the current song has to end.
    fn apply_meta_command(&mut self, command: PlayerCommand) -> bool {
        match command {
            PlayerCommand::Play { label, uri, tracks, index } => {
                self.autoplay = None;
                self.autoplay_after.clear();
                self.queue.set_context(label, uri, tracks, index);
                let first = match self.queue.current() {
                    Some(track) if track.playable => Some(track.clone()),
                    _ => self.queue.next_track(false),
                };
                return self.start(first);
            }
            PlayerCommand::Restore { label, uri, tracks, index, position_ms, volume } => {
                self.queue.set_context(label, uri, tracks, index);
                self.state.now_playing = self.queue.current().cloned();
                self.state.duration_ms = self.state.now_playing.as_ref().map_or(0, |t| t.duration_ms);
                self.state.position_ms = position_ms.min(self.state.duration_ms);
                self.state.playing = false;
                self.state.paused = self.state.now_playing.is_some();
                self.state.volume = volume.clamp(0., 1.);
                self.link.volume(self.state.volume);
            }
            PlayerCommand::Extend { uri, tracks } => {
                if uri == self.queue.context {
                    self.queue.extend(tracks);
                }
            }
            PlayerCommand::Jump(index) => {
                let track = self.queue.jump(index);
                return self.start(track);
            }
            PlayerCommand::AddToQueue(track) => self.queue.add(track),
            PlayerCommand::PlayNext(track) => self.queue.play_next(track),
            PlayerCommand::RemoveUpcoming(index) => self.queue.remove_upcoming(index),
            PlayerCommand::MoveUpcoming(from, to) => self.queue.move_upcoming(from, to),
            PlayerCommand::ClearQueue => self.queue.clear_by_hand(),
            PlayerCommand::SetVolume(volume) => {
                self.state.volume = volume.clamp(0., 1.);
                self.link.volume(self.state.volume);
            }
            PlayerCommand::SetShuffle(on) => self.queue.set_shuffle(on),
            PlayerCommand::SetRepeat(repeat) => self.queue.repeat = repeat,
            PlayerCommand::SetAutoAdvance(on) => self.queue.auto_advance = on,
            PlayerCommand::SetAutoplay(on) => self.state.autoplay = on,
            PlayerCommand::SetSleep(sleep) => self.set_sleep(sleep),
            PlayerCommand::SetOutput(id) => {
                self.output = id;
                self.configure_soloist(false);
            }
            PlayerCommand::SetSoloist { program, restart } => {
                self.link.program = program;
                self.configure_soloist(restart);
            }
            PlayerCommand::Stop => {
                self.awaiting = false;
                self.stop_requested = true;
                self.state.playing = false;
                self.state.paused = false;
                self.state.audio_loading = false;
                self.state.position_ms = 0;
            }
            // These depend on what plays.
            PlayerCommand::SetPaused(_)
            | PlayerCommand::TogglePause
            | PlayerCommand::SeekMs(_)
            | PlayerCommand::SetAbRepeat { .. }
            | PlayerCommand::Next
            | PlayerCommand::Previous => return false,
        }
        self.sync_queue_state();
        self.publish();
        false
    }

    /// Goes on with the song that is shown.
    fn resume(&mut self) {
        let Some(track) = self.state.now_playing.clone() else { return };
        let ended = self.state.duration_ms > 0 && self.state.position_ms + 500 >= self.state.duration_ms;
        let at = if ended { None } else { Some(self.state.position_ms) };
        self.start(Some(track));
        self.pending_seek = at;
    }

    fn idle_command(&mut self, command: PlayerCommand) {
        match command {
            PlayerCommand::TogglePause if self.awaiting => self.awaiting = false,
            PlayerCommand::TogglePause | PlayerCommand::SetPaused(false) => self.resume(),
            PlayerCommand::SeekMs(ms) => {
                self.state.position_ms = ms.min(self.state.duration_ms);
                self.publish();
            }
            PlayerCommand::Next => {
                let track = self.queue.next_track(false);
                if !self.start(track) {
                    self.next_from_autoplay();
                }
            }
            PlayerCommand::Previous => {
                let track = self.queue.previous_track().or_else(|| self.queue.current().cloned());
                self.start(track);
            }
            command => {
                self.apply_meta_command(command);
            }
        }
    }

    /// Takes commands while a song isn't there yet. `true` when it is no longer wanted.
    fn drain_during_load(&mut self) -> bool {
        loop {
            let command = match self.rx.try_recv() {
                Ok(command) => command,
                Err(TryRecvError::Empty) => return self.sleep_due(),
                Err(TryRecvError::Disconnected) => return true,
            };
            match command {
                PlayerCommand::TogglePause | PlayerCommand::SetPaused(true) => {
                    self.state.position_ms = self.pending_seek.take().unwrap_or(0);
                    self.state.playing = false;
                    self.state.paused = true;
                    self.state.audio_loading = false;
                    self.publish();
                    return true;
                }
                PlayerCommand::SeekMs(ms) => {
                    self.pending_seek = Some(ms);
                    self.state.position_ms = ms;
                    self.publish();
                }
                PlayerCommand::Next | PlayerCommand::Previous => {
                    self.idle_command(command);
                    if self.pending.is_some() {
                        return true;
                    }
                }
                command => {
                    if self.apply_meta_command(command) || self.stop_requested {
                        return true;
                    }
                }
            }
        }
    }
}
