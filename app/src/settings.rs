//! What the user chose, and what played last. No secrets in here.

use crate::texts::Language;
use motter_core::catalog::{Account, Home, LibraryItem, Recent, Track};
use motter_core::user_data::{data_dir, read_json, write_json};
use motter_player_engine::engine::PlayerState;
use motter_player_engine::queue::RepeatMode;
use motter_ui::window::Place;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    #[default]
    Recent,
    Added,
    Name,
    Creator,
    Own,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SongOrder {
    #[default]
    Own,
    Title,
    Artist,
    Album,
    Added,
    Length,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Highlight {
    #[default]
    Fill,
    Word,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Place")]
struct PlaceFile {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window(#[serde(with = "PlaceFile")] pub Place);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` until the first start is done.
    pub language: Option<Language>,
    pub volume: f32,
    pub output: Option<String>,
    pub autoplay: bool,
    pub canvas: bool,
    pub connect: bool,
    pub discord: bool,
    pub soloist: Option<String>,
    pub zoom: u32,
    pub sharp_covers: bool,
    pub frame_limit: Option<u32>,
    pub still: bool,
    pub close_to_tray: bool,
    pub start_with_system: bool,
    pub lyrics_size: u32,
    pub highlight: Highlight,
    pub lyrics_shift_ms: i32,
    pub covers_mb: u32,
    pub folders: Vec<String>,
    pub column: f32,
    pub column_folded: bool,
    pub order: Order,
    pub library_as_list: bool,
    pub cover_size: f32,
    pub song_order: SongOrder,
    pub window: Option<Window>,
    #[serde(skip)]
    changed: Option<Instant>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            volume: 0.5,
            output: None,
            autoplay: true,
            canvas: true,
            connect: false,
            discord: false,
            soloist: None,
            zoom: 100,
            sharp_covers: true,
            frame_limit: None,
            still: false,
            close_to_tray: false,
            start_with_system: false,
            lyrics_size: 20,
            highlight: Highlight::Fill,
            lyrics_shift_ms: 0,
            covers_mb: 512,
            folders: Vec::new(),
            column: 256.,
            column_folded: false,
            order: Order::Recent,
            library_as_list: false,
            cover_size: 180.,
            song_order: SongOrder::Own,
            window: None,
            changed: None,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let mut s: Self = read_json(&data_dir().join("settings.json")).unwrap_or_default();
        // The file may have been changed by hand.
        s.volume = if s.volume.is_finite() { s.volume.clamp(0., 1.) } else { 0.5 };
        s.zoom = s.zoom.clamp(70, 130) / 10 * 10;
        s.column = if s.column.is_finite() { s.column.clamp(200., 420.) } else { 256. };
        s.cover_size = if s.cover_size.is_finite() { s.cover_size.clamp(120., 260.) } else { 180. };
        s.lyrics_size = s.lyrics_size.clamp(14, 36);
        s
    }

    /// With the next chance, not for every step of a slider.
    pub fn save_soon(&mut self) {
        self.changed.get_or_insert_with(Instant::now);
    }

    /// When it is time to write them, if something waits for it.
    pub fn save_due(&mut self, now: Instant) -> Option<Duration> {
        let waited = now.saturating_duration_since(self.changed?);
        let wait = Duration::from_millis(800);
        if waited < wait {
            return Some(wait - waited);
        }
        self.save_now();
        None
    }

    pub fn save_now(&mut self) {
        self.changed = None;
        if !cfg!(test) {
            let _ = write_json(&data_dir().join("settings.json"), self);
        }
    }
}

/// What the first page showed last. The next start shows it at once and asks Spotify meanwhile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub account: Option<Account>,
    pub has_dj: bool,
    pub home: Option<Arc<Home>>,
    pub library: Option<Arc<Vec<LibraryItem>>>,
    pub recents: Option<Arc<Vec<Recent>>>,
}

/// The same in the file.
type SeenFile = (Option<Account>, bool, Option<Home>, Option<Vec<LibraryItem>>, Option<Vec<Recent>>);

impl Seen {
    fn path() -> PathBuf {
        data_dir().join("seen.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    pub fn save(&self) {
        if !cfg!(test) {
            let _ = self.save_to(&Self::path());
        }
    }

    /// It belongs to one account.
    pub fn forget() {
        if !cfg!(test) {
            let _ = std::fs::remove_file(Self::path());
        }
    }

    fn load_from(path: &Path) -> Self {
        let (account, has_dj, home, library, recents) = read_json::<SeenFile>(path).unwrap_or_default();
        Self { account, has_dj, home: home.map(Arc::new), library: library.map(Arc::new), recents: recents.map(Arc::new) }
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        write_json(path, &(&self.account, self.has_dj, self.home.as_deref(), self.library.as_deref(), self.recents.as_deref()))
    }
}

/// The last song, its place and the queue, for the next start.
#[derive(Serialize, Deserialize)]
pub struct Remembered {
    pub label: String,
    pub uri: String,
    pub tracks: Vec<Track>,
    pub index: usize,
    pub position_ms: u64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
}

impl Remembered {
    pub fn load() -> Option<Self> {
        read_json(&data_dir().join("last.json"))
    }

    pub fn save(s: &PlayerState) {
        let Some(now) = s.now_playing.clone() else { return };
        let rest = s.upcoming.iter().map(|u| u.track.clone());
        let last = Self {
            label: s.context_label.clone(),
            uri: s.context_uri.clone(),
            tracks: std::iter::once(now).chain(rest).filter(|t| t.narration.is_none()).collect(),
            index: 0,
            position_ms: s.position_now(),
            shuffle: false,
            repeat: s.repeat,
        };
        if !cfg!(test) {
            let _ = write_json(&data_dir().join("last.json"), &last);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_page_is_kept_for_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seen.json");
        assert_eq!(Seen::load_from(&path), Seen::default());
        let item = LibraryItem { added_at: "2026-01-02".into(), count: Some(3), ..Default::default() };
        let seen = Seen {
            account: Some(Account { username: "sam".into(), ..Default::default() }),
            has_dj: true,
            home: Some(Arc::new(Home { greeting: "Hi".into(), ..Default::default() })),
            library: Some(Arc::new(vec![item])),
            recents: None,
        };
        seen.save_to(&path).unwrap();
        assert_eq!(Seen::load_from(&path), seen);
        std::fs::write(&path, "[1, 2]").unwrap();
        assert_eq!(Seen::load_from(&path), Seen::default(), "a file of another version");
    }
}