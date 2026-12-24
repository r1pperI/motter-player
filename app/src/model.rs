//! What the program knows and does. Screens read it and call its functions; answers from the
//! network come back as small functions that run here, between two frames.

use crate::settings::{Remembered, Seen, Settings};
use crate::video::Video;
use crate::texts::{t, T};
use motter_core::api::{Api, Place, FIRST_TRACKS, TRACKS};
use motter_core::catalog::*;
use motter_core::connect::{self, Connect};
use motter_core::discord::{self, Discord};
use motter_core::dj;
use motter_core::error::Error;
use motter_core::lyrics::{self, Lyrics};
use motter_core::pictures::Pictures;
use motter_core::session::{DeviceCode, Session};
use motter_core::{soloist_install, soloist_key, update};
use motter_player_engine::engine::{Helpers, Player, PlayerCommand, PlayerState, Sleep};
use motter_player_engine::local;
use motter_player_engine::queue::RepeatMode;
use motter_ui::window::Waker;
use motter_ui::{Image, Rect, TextureId, Ui};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type Job = Box<dyn FnOnce(&mut Model, &mut Ui) + Send>;

#[derive(Clone, Debug, Default)]
pub enum Load<T> {
    #[default]
    Waiting,
    Ready(T),
    Failed,
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }
    fn of(answer: Result<T, Error>) -> Self {
        answer.map_or(Load::Failed, Load::Ready)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Search,
    Library,
    /// A folder of the library.
    Folder(String),
    Liked,
    Local,
    Playlist(String),
    Album(String),
    Artist(String),
    Show(String),
    Episode(String),
    /// The page of a person.
    User(String),
    Browse,
    Recents,
    Settings,
    Profile,
}

impl Route {
    pub fn of_uri(uri: &str) -> Option<Route> {
        if uri == LIKED_SONGS || uri == LIKED_SONGS_PLAYLIST {
            return Some(Route::Liked);
        }
        let own = uri.to_owned();
        Some(match uri.split(':').nth(1)? {
            "playlist" => Route::Playlist(own),
            "album" => Route::Album(own),
            "artist" => Route::Artist(own),
            "show" => Route::Show(own),
            "episode" => Route::Episode(own),
            // Folders and Liked Songs have longer addresses that begin the same.
            "user" if uri.split(':').count() == 3 => Route::User(own),
            _ => return None,
        })
    }

    /// The address of what the page shows.
    pub fn uri(&self) -> Option<&str> {
        match self {
            Route::Playlist(u) | Route::Album(u) | Route::Artist(u) | Route::Show(u) | Route::Episode(u) | Route::Folder(u) | Route::User(u) => Some(u),
            Route::Liked => Some(LIKED_SONGS),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ShowPage {
    pub show: Show,
    pub episodes: Vec<Episode>,
    pub next: Option<usize>,
}

/// What a page shows once it was loaded.
#[derive(Clone, Debug)]
pub enum Content {
    Home(Arc<Home>),
    Playlist(Arc<Playlist>),
    Album(Arc<Album>),
    Artist(Arc<Artist>),
    Show(Arc<ShowPage>),
    Episode(Arc<Episode>),
    Browse(Arc<Vec<Section>>),
    Recents(Arc<Page<Recent>>),
    Folder(Arc<Vec<LibraryItem>>),
    Person(Arc<Profile>),
}

struct Entry {
    content: Load<Content>,
    /// Only the answer to the newest question counts.
    serial: u64,
    asked: Instant,
    /// The next part is on its way.
    more: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Queue,
    Lyrics,
    Details,
}

/// How the user gets into the account.
#[derive(Clone, Debug, Default)]
pub enum SignIn {
    #[default]
    Start,
    Asking,
    Code(DeviceCode, Instant),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Install {
    Idle,
    Running(f32),
    Failed(T),
}

#[derive(Clone, Debug)]
pub enum Item {
    Song { track: Track, playlist: Option<String>, index: usize },
    Card(Card),
    Account,
    LibrarySort,
    New,
    SongSort,
    Sleep,
    Devices,
    More,
}

pub struct OpenMenu {
    pub item: Item,
    /// The corner it hangs on.
    pub at: (f32, f32),
    pub since: Instant,
    /// A second list beside the first, and what was typed to search in it.
    pub sub: Option<&'static str>,
    pub search: String,
}

pub enum Dialog {
    NewPlaylist { name: String, songs: Vec<String> },
    NewFolder { name: String },
    Edit { uri: String, name: String, description: String },
    RenameFolder { uri: String, name: String },
    Remove { uri: String, name: String, folder: bool },
    Credits(Load<Arc<Credits>>, String),
    SignOut,
}

#[derive(Default)]
pub struct Search {
    pub text: String,
    /// What was asked for last.
    pub term: String,
    pub changed: Option<Instant>,
    pub results: Load<Arc<SearchResults>>,
    pub kind: Option<SearchKind>,
    pub recent: Vec<Card>,
    /// The list below the field: whether it is there, where it was, and the row the arrows chose.
    pub open: bool,
    pub place: Rect,
    pub chosen: Option<usize>,
    /// What it shows. The old one stays until the new one is here.
    pub list: Vec<Card>,
    /// Grows with every new list, so that each begins at its top.
    pub shown: u64,
    serial: u64,
    more: bool,
}

pub struct Net {
    pub handle: tokio::runtime::Handle,
    pub api: Api,
    pub pictures: Pictures,
    pub jobs: Sender<Job>,
    pub waker: Waker,
    dj_next: std::sync::Mutex<Option<String>>,
}

/// The silent film of a song.
#[derive(Default)]
pub struct Film {
    pub uri: String,
    pub video: Option<Video>,
    pub shown: Option<(TextureId, (u32, u32))>,
    pub seen: Option<Instant>,
}

impl Net {    /// What the DJ plays next. Songs that cannot be found are left out.
    async fn dj(&self, first: bool) -> Result<Vec<Track>, Error> {
        let next = if first { None } else { self.dj_next.lock().ok().and_then(|n| n.clone()) };
        if !first && next.is_none() {
            return Ok(Vec::new());
        }
        let part = self.api.dj(next.as_deref()).await?;
        if let Ok(mut next) = self.dj_next.lock() {
            *next = part.next;
        }
        let uris: Vec<String> = part.entries.iter().filter(|e| e.narration.is_none()).map(|e| e.uri.clone()).collect();
        let mut songs = self.api.tracks(&uris).await.into_iter();
        Ok(part.entries.into_iter().filter_map(|e| if e.narration.is_some() { Some(e) } else { songs.next().flatten() }).collect())
    }

    pub fn run<R: Send + 'static>(&self, work: impl Future<Output = R> + Send + 'static, done: impl FnOnce(&mut Model, &mut Ui, R) + Send + 'static) {
        let (jobs, waker) = (self.jobs.clone(), self.waker.clone());
        self.handle.spawn(async move {
            let answer = work.await;
            let _ = jobs.send(Box::new(move |m, ui| done(m, ui, answer)));
            waker.wake();
        });
    }
}

pub struct Model {
    pub settings: Settings,
    /// `None` for pictures of the screens and tests.
    pub net: Option<Arc<Net>>,
    pub player: Option<Player>,
    pub state: Arc<PlayerState>,
    jobs: Option<Receiver<Job>>,
    pub route: Route,
    back: Vec<Route>,
    forward: Vec<Route>,
    pages: HashMap<Route, Entry>,
    serial: u64,
    /// Counts what was asked to play, so that a late answer doesn't replace a newer choice.
    plays: u64,
    /// What plays, and from where on the queue doesn't have its songs yet.
    rest: Option<(String, usize)>,
    pub signed_in: bool,
    pub sign_in: SignIn,
    /// The user went on without an account, for files of their own.
    pub without_account: bool,
    pub account: Option<Account>,
    pub plan: Option<Plan>,
    pub library: Load<Arc<Vec<LibraryItem>>>,
    pub recents: Option<Arc<Vec<Recent>>>,
    pub home_chip: String,
    pub banner: usize,
    pub banner_at: Instant,
    pub search: Search,
    pub library_filter: Option<Kind>,
    pub library_text: String,
    pub song_text: String,
    pub local: Arc<Vec<Track>>,
    pub local_ready: bool,
    pub panel: Option<Panel>,
    pub expanded: bool,
    pub mini: bool,
    pub menu: Option<OpenMenu>,
    pub dialog: Option<Dialog>,
    pub toast: Option<(String, Instant)>,
    pub lyrics: Load<Option<Arc<Lyrics>>>,
    lyrics_of: String,
    pub film: Film,
    pub details: Load<Arc<Artist>>,
    details_of: String,
    saved: HashMap<String, bool>,
    ask_saved: HashSet<String>,
    asked_saved: HashSet<String>,
    pub install: Install,
    pub key_text: String,
    pub key_wrong: bool,
    pub outputs: Vec<(String, String)>,
    pub volume_before: f32,
    pub drag: Option<Drag>,
    remember_at: Option<Instant>,
    /// The first page will be written down soon.
    keeps_seen: bool,
    /// A newer version of the program, if there is one.
    pub newer: Option<update::Release>,
    pub updating: Install,
    pub quitting: bool,
    /// The account has Spotify's DJ.
    pub has_dj: bool,
    /// The other devices, if the listener wants to see them.
    pub connect: Option<Connect>,
    /// What plays elsewhere, in the shape that the screens know, and what it was made from.
    remote: Option<(Arc<connect::State>, Arc<PlayerState>, Arc<PlayerState>)>,
    discord: Option<Discord>,
    in_discord: Option<discord::Playing>,
}

/// Songs that are carried with the pointer.
pub struct Drag {
    pub track: Track,
    pub from: Option<(String, usize)>,
    pub to: Option<usize>,
    pub over: Option<Rect>,
}

/// What plays on another device, as if it played here.
fn remote_state(there: &connect::State, own: &PlayerState) -> PlayerState {
    let Some((device, p)) = there.elsewhere() else { return own.clone() };
    let track = Track {
        uri: p.uri.clone(),
        title: p.title.clone(),
        artist_names: p.artist.clone(),
        album: (!p.album.is_empty()).then(|| AlbumRef { name: p.album.clone(), ..Default::default() }),
        duration_ms: p.duration_ms,
        art: if p.cover.is_empty() { ImageSet::default() } else { ImageSet::one(p.cover.clone()) },
        playable: true,
        ..Default::default()
    };
    PlayerState {
        now_playing: Some(track),
        playing: true,
        paused: !p.playing,
        audio_loading: p.loading,
        position_ms: p.position_ms,
        position_at: p.at,
        duration_ms: p.duration_ms,
        volume: device.volume,
        shuffle: p.shuffle,
        repeat: match (p.repeat_context, p.repeat_track) {
            (_, true) => RepeatMode::Track,
            (true, false) => RepeatMode::Context,
            _ => RepeatMode::Off,
        },
        context_label: String::new(),
        context_uri: p.context.clone(),
        upcoming: Arc::default(),
        ab_repeat_available: false,
        error: None,
        ..own.clone()
    }
}

/// `None` for what only this computer does. Playing something new brings the music here.
fn remote_command(command: &PlayerCommand, state: &PlayerState) -> Option<connect::Command> {
    Some(match command {
        PlayerCommand::TogglePause => connect::Command::SetPaused(state.is_playing()),
        PlayerCommand::SetPaused(paused) => connect::Command::SetPaused(*paused),
        PlayerCommand::Next => connect::Command::Next,
        PlayerCommand::Previous => connect::Command::Previous,
        PlayerCommand::SeekMs(ms) => connect::Command::Seek(*ms),
        PlayerCommand::SetShuffle(on) => connect::Command::Shuffle(*on),
        PlayerCommand::SetRepeat(mode) => connect::Command::Repeat(*mode == RepeatMode::Context, *mode == RepeatMode::Track),
        PlayerCommand::SetVolume(v) => connect::Command::Volume(*v),
        PlayerCommand::AddToQueue(track) => connect::Command::AddToQueue(track.uri.clone()),
        PlayerCommand::PlayNext(track) => connect::Command::PlayNext(track.uri.clone()),
        _ => return None,
    })
}

fn why_not(failure: soloist_install::Failure) -> T {
    match failure {
        soloist_install::Failure::Download => T::InstallNoDownload,
        soloist_install::Failure::NotGenuine => T::InstallNotGenuine,
        soloist_install::Failure::Folder => T::InstallNoFolder,
        soloist_install::Failure::Unsupported => T::InstallUnsupported,
    }
}

impl Model {
    /// Without network and sound.
    pub fn quiet(settings: Settings) -> Self {
        Self {
            settings,
            net: None,
            player: None,
            state: Arc::default(),
            jobs: None,
            route: Route::Home,
            back: Vec::new(),
            forward: Vec::new(),
            pages: HashMap::new(),
            serial: 0,
            plays: 0,
            rest: None,
            signed_in: false,
            sign_in: SignIn::Start,
            without_account: false,
            account: None,
            plan: None,
            library: Load::Waiting,
            recents: None,
            home_chip: String::new(),
            banner: 0,
            banner_at: Instant::now(),
            search: Search::default(),
            library_filter: None,
            library_text: String::new(),
            song_text: String::new(),
            local: Arc::default(),
            local_ready: false,
            panel: None,
            expanded: false,
            mini: false,
            menu: None,
            dialog: None,
            toast: None,
            lyrics: Load::Waiting,
            lyrics_of: String::new(),
            film: Film::default(),
            details: Load::Waiting,
            details_of: String::new(),
            saved: HashMap::new(),
            ask_saved: HashSet::new(),
            asked_saved: HashSet::new(),
            install: Install::Idle,
            key_text: String::new(),
            key_wrong: false,
            outputs: Vec::new(),
            volume_before: 0.5,
            drag: None,
            remember_at: None,
            keeps_seen: false,
            newer: None,
            updating: Install::Idle,
            quitting: false,
            has_dj: false,
            connect: None,
            remote: None,
            discord: None,
            in_discord: None,
        }
    }

    pub fn start(settings: Settings, handle: tokio::runtime::Handle, waker: Waker) -> Self {
        let mut m = Self::quiet(settings);
        let session = Session::open(motter_core::api::client());
        m.signed_in = session.is_signed_in();
        let (jobs, rx) = std::sync::mpsc::channel();
        let net = Arc::new(Net { handle, api: Api::new(session), pictures: Pictures::default(), jobs, waker: waker.clone(), dj_next: Default::default() });
        m.jobs = Some(rx);
        let songs = net.clone();
        let more = move |context: &str, last: &str| {
            let (context, last) = (context.to_owned(), last.to_owned());
            songs.handle.block_on(async {
                if context == dj::PLAYLIST {
                    return songs.dj(false).await.unwrap_or_default();
                }
                let mut uris = songs.api.autoplay(&context, &last).await.unwrap_or_default();
                uris.truncate(25);
                songs.api.tracks(&uris).await.into_iter().flatten().collect()
            })
        };
        m.net = Some(net.clone());
        let speaker = net.clone();
        let voice = move |line: &Narration| speaker.handle.block_on(speaker.api.dj_voice(line)).ok();
        let helpers = Helpers { more: Arc::new(more), voice: Arc::new(voice), changed: Arc::new(move || waker.wake()) };
        let player = Player::spawn(helpers);
        player.send(PlayerCommand::SetOutput(m.settings.output.clone()));
        player.send(PlayerCommand::SetAutoplay(m.settings.autoplay));
        if let Some(r) = Remembered::load() {
            player.send(PlayerCommand::Restore { label: r.label, uri: r.uri, tracks: r.tracks, index: r.index, position_ms: r.position_ms, volume: m.settings.volume });
            player.send(PlayerCommand::SetShuffle(r.shuffle));
            player.send(PlayerCommand::SetRepeat(r.repeat));
        } else {
            player.send(PlayerCommand::SetVolume(m.settings.volume));
        }
        m.player = Some(player);
        m.set_soloist(false);
        m.set_discord();
        if m.signed_in {
            m.put_seen(Seen::load());
            m.enter();
        } else {
            Seen::forget();
        }
        m.scan_local();
        m.look_for_update();
        let limit = m.settings.covers_mb;
        net.handle.spawn_blocking(move || {
            Pictures::default().trim(u64::from(limit) << 20);
            motter_core::update::clean_up();
        });
        m
    }

    fn run<R: Send + 'static, W: Future<Output = R> + Send + 'static>(&self, work: impl FnOnce(Arc<Net>) -> W, done: impl FnOnce(&mut Model, &mut Ui, R) + Send + 'static) {
        if let Some(net) = &self.net {
            net.run(work(net.clone()), done);
        }
    }

    /// Before every frame.
    pub fn news(&mut self, ui: &mut Ui) {
        let jobs: Vec<Job> = self.jobs.iter().flat_map(|r| r.try_iter()).collect();
        for job in jobs {
            job(self, ui);
        }
        if let Some(player) = &self.player {
            let new = player.snapshot();
            let new = self.with_remote(new);
            if !Arc::ptr_eq(&new, &self.state) {
                let changed = new.playback_generation != self.state.playback_generation || new.now_playing != self.state.now_playing;
                if let Some(error) = new.error.as_ref().filter(|e| self.state.error.as_ref() != Some(e)) {
                    self.toast = Some((format!("{} {error}", t(T::CantPlay)), ui.now));
                }
                self.state = new;
                if changed || self.remember_at.is_none() {
                    self.remember_at = Some(ui.now + Duration::from_secs(if changed { 2 } else { 20 }));
                }
            }
        }
        if self.remember_at.is_some_and(|at| at <= ui.now) {
            self.remember();
            self.remember_at = None;
        }
        self.follow_search(ui);
        self.follow_song();
        self.tell_discord();
    }

    /// After every frame.
    pub fn wishes(&mut self, ui: &mut Ui) {
        if self.film.seen.is_some_and(|at| ui.now.saturating_duration_since(at) > Duration::from_secs(5)) {
            self.forget_film(ui);
        }
        for (url, px) in std::mem::take(&mut ui.pictures.wanted) {
            self.load_picture(url, px);
        }
        let ask: Vec<String> = self.ask_saved.drain().filter(|u| u.starts_with("spotify:")).collect();
        for part in ask.chunks(50) {
            let (uris, asked) = (part.to_vec(), part.to_vec());
            self.asked_saved.extend(part.iter().cloned());
            self.run(|n| async move { n.api.are_saved(&uris).await }, move |m, _, answer| {
                for uri in &asked {
                    m.asked_saved.remove(uri);
                }
                if let Ok(saved) = answer {
                    for (uri, saved) in asked.into_iter().zip(saved) {
                        m.saved.entry(uri).or_insert(saved);
                    }
                }
            });
        }
    }

    fn load_picture(&self, url: String, px: u32) {
        let Some(net) = &self.net else { return };
        let own = url.clone();
        let best = px > 320 && self.settings.sharp_covers;
        let pictures = net.pictures.clone();
        net.run(
            async move {
                let bytes = if own.starts_with(local::COVER_SCHEME) {
                    let at = own.clone();
                    tokio::task::spawn_blocking(move || local::cover(&at)).await.ok().flatten()
                } else if best {
                    pictures.get_largest(&own).await
                } else {
                    pictures.get(&own).await
                }?;
                tokio::task::spawn_blocking(move || Image::decode(&bytes, px.max(32), false)).await.ok().flatten()
            },
            move |_, ui, image| ui.provide(url, px, image),
        );
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn done(&mut self, answer: Result<(), Error>, good: T) {
        match answer {
            Ok(()) => self.say(t(good)),
            Err(_) => self.say(t(T::DidNotWork)),
        }
    }

    // The account.

    pub fn ask_code(&mut self) {
        self.sign_in = SignIn::Asking;
        self.run(|n| async move { n.api.session().request_code().await }, |m, _, answer| match answer {
            Err(e) => m.sign_in = SignIn::Failed(e.to_string()),
            Ok(code) => {
                m.sign_in = SignIn::Code(code.clone(), Instant::now());
                m.run(|n| async move { n.api.session().wait_for(&code).await }, |m, _, answer| match answer {
                    Ok(()) => m.enter(),
                    Err(e) => m.sign_in = SignIn::Failed(e.to_string()),
                });
            }
        });
    }

    fn enter(&mut self) {
        self.signed_in = true;
        self.without_account = false;
        self.sign_in = SignIn::Start;
        self.run(
            |n| async move {
                let account = n.api.account().await;
                if let Ok(a) = &account {
                    n.api.session().set_username(&a.username);
                }
                account
            },
            |m, _, answer| match answer {
                Ok(account) => m.account = Some(account),
                Err(Error::SignedOut) => m.leave(),
                Err(_) => {}
            },
        );
        self.load_library();
        self.set_connect();
        self.check_plan();
        self.run(|n| async move { n.api.playlist(dj::PLAYLIST, 0, 1).await.is_ok() }, |m, _, found| m.has_dj = found && m.signed_in);
        self.load_recents();
        self.run(|n| async move { n.api.recent_searches().await }, |m, _, answer| m.search.recent = answer.unwrap_or_default());
        // Also when the page of the last time is there.
        self.reload(Route::Home);
    }

    /// Shows what was there last time.
    fn put_seen(&mut self, seen: Seen) {
        self.account = seen.account;
        self.has_dj = seen.has_dj;
        self.recents = seen.recents;
        if let Some(library) = seen.library {
            self.library = Load::Ready(library);
        }
        if let Some(home) = seen.home {
            self.pages.insert(Route::Home, Entry { content: Load::Ready(Content::Home(home)), serial: 0, asked: Instant::now(), more: false });
        }
    }

    fn seen(&self) -> Seen {
        let home = match self.pages.get(&Route::Home).map(|e| &e.content) {
            Some(Load::Ready(Content::Home(home))) => Some(home.clone()),
            _ => None,
        };
        Seen { account: self.account.clone(), has_dj: self.has_dj, home, library: self.library.ready().cloned(), recents: self.recents.clone() }
    }

    /// Writes it down for the next start, once for answers that come together.
    fn keep_seen(&mut self) {
        if self.keeps_seen || self.net.is_none() {
            return;
        }
        self.keeps_seen = true;
        self.run(|_| tokio::time::sleep(Duration::from_secs(3)), |m, _, ()| {
            m.keeps_seen = false;
            // A chip shows only a part of the page.
            if !m.signed_in || !m.home_chip.is_empty() {
                return;
            }
            let seen = m.seen();
            let write = |_| async move { tokio::task::spawn_blocking(move || seen.save()).await.is_ok() };
            m.run(write, |m, _, _| {
                if !m.signed_in {
                    Seen::forget();
                }
            });
        });
    }

    pub fn check_plan(&mut self) {
        self.run(|n| async move { n.api.plan().await }, |m, _, answer| m.plan = answer.ok().or(m.plan.take()));
    }

    /// Whether the account may play music. Unknown counts as yes.
    pub fn may_play(&self) -> bool {
        !matches!(self.plan, Some(Plan::Free))
    }

    pub fn leave(&mut self) {
        if let Some(net) = &self.net {
            net.api.session().sign_out();
        }
        if let Some(player) = &self.player {
            player.stop();
        }
        self.signed_in = false;
        Seen::forget();
        self.has_dj = false;
        self.set_connect();
        self.sign_in = SignIn::Start;
        (self.account, self.plan, self.recents) = (None, None, None);
        self.library = Load::Waiting;
        self.pages.clear();
        self.saved.clear();
        self.search = Search::default();
        (self.back, self.forward) = (Vec::new(), Vec::new());
        self.route = Route::Home;
    }

    pub fn follow_person(&mut self, uri: &str, follow: bool) {
        let (route, own) = (Route::User(uri.to_owned()), uri.to_owned());
        self.run(|n| async move { n.api.follow(&own, follow).await }, move |m, _, answer| {
            let Some(Load::Ready(Content::Person(p))) = m.pages.get_mut(&route).map(|e| &mut e.content) else { return };
            match answer {
                Ok(()) => Arc::make_mut(p).followed = follow,
                Err(_) => m.say(t(T::DidNotWork)),
            }
        });
    }

    pub fn load_library(&mut self) {
        self.run(|n| async move { n.api.library(None).await }, |m, _, answer| match answer {
            // The answer may come after signing out.
            _ if !m.signed_in => {}
            Ok(items) => {
                m.library = Load::Ready(Arc::new(items));
                m.keep_seen();
            }
            Err(_) if m.library.ready().is_none() => m.library = Load::Failed,
            Err(_) => {}
        });
    }

    fn load_recents(&mut self) {
        self.run(|n| async move { n.api.recents(0).await }, |m, _, answer| {
            if let Some(page) = answer.ok().filter(|_| m.signed_in) {
                m.recents = Some(Arc::new(page.items));
                m.keep_seen();
            }
        });
    }

    pub fn is_own(&self, playlist: &Playlist) -> bool {
        self.account.as_ref().is_some_and(|a| !a.username.is_empty() && a.username == playlist.owner_username)
    }

    // Pages.

    pub fn go(&mut self, route: Route) {
        self.expanded = false;
        self.menu = None;
        if route == self.route {
            return;
        }
        self.back.push(std::mem::replace(&mut self.route, route.clone()));
        self.forward.clear();
        if self.back.len() > 60 {
            self.back.remove(0);
        }
        self.open_route(route);
    }

    pub fn open(&mut self, uri: &str) {
        if let Some(route) = Route::of_uri(uri) {
            self.go(route);
        }
    }

    pub fn can_go(&self) -> (bool, bool) {
        (!self.back.is_empty(), !self.forward.is_empty())
    }

    pub fn go_back(&mut self) {
        if let Some(route) = self.back.pop() {
            self.forward.push(std::mem::replace(&mut self.route, route.clone()));
            self.open_route(route);
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(route) = self.forward.pop() {
            self.back.push(std::mem::replace(&mut self.route, route.clone()));
            self.open_route(route);
        }
    }

    fn open_route(&mut self, route: Route) {
        self.song_text.clear();
        if self.pages.len() > 24 {
            // What was looked at long ago goes. Never the page that is shown.
            if let Some(old) = self.pages.iter().filter(|(r, _)| **r != route).min_by_key(|(_, e)| e.asked).map(|(r, _)| r.clone()) {
                self.pages.remove(&old);
            }
        }
        let fresh = Duration::from_secs(if route == Route::Home { 600 } else { 120 });
        if self.pages.get(&route).is_none_or(|e| e.asked.elapsed() > fresh || matches!(e.content, Load::Failed)) {
            self.reload(route);
        }
    }

    pub fn page(&self) -> Load<Content> {
        self.pages.get(&self.route).map(|e| e.content.clone()).unwrap_or_default()
    }

    /// Puts in what a page shows, for tests and pictures.
    #[cfg(any(test, feature = "pictures"))]
    pub fn put_page(&mut self, route: Route, content: Load<Content>) {
        self.pages.insert(route, Entry { content, serial: 0, asked: Instant::now(), more: false });
    }

    /// Asks again. What is there stays until the answer comes.
    pub fn reload(&mut self, route: Route) {
        if matches!(route, Route::Search | Route::Library | Route::Local | Route::Settings | Route::Profile) || self.net.is_none() {
            return;
        }
        self.serial += 1;
        let serial = self.serial;
        let entry = self.pages.entry(route.clone()).or_insert(Entry { content: Load::Waiting, serial, asked: Instant::now(), more: false });
        (entry.serial, entry.asked, entry.more) = (serial, Instant::now(), false);
        if matches!(entry.content, Load::Failed) {
            entry.content = Load::Waiting;
        }
        // Nobody waits when an older version is shown, and it shouldn't get shorter meanwhile.
        let limit = if entry.content.ready().is_some() { TRACKS } else { FIRST_TRACKS };
        let (chip, wanted) = (self.home_chip.clone(), route.clone());
        self.run(
            |n| async move {
                let api = &n.api;
                Ok(match &wanted {
                    Route::Home => Content::Home(Arc::new(api.home(&chip, &time_zone()).await?)),
                    Route::Playlist(u) => Content::Playlist(Arc::new(api.playlist(u, 0, limit).await?)),
                    Route::Album(u) => Content::Album(Arc::new(api.album(u, 0).await?)),
                    Route::Artist(u) => Content::Artist(Arc::new(api.artist(u).await?)),
                    Route::Show(u) => {
                        let show = api.show(u).await?;
                        let page = api.episodes(&show, 0).await?;
                        Content::Show(Arc::new(ShowPage { show, episodes: page.items, next: page.next }))
                    }
                    Route::Episode(u) => Content::Episode(Arc::new(api.episode(u).await?)),
                    Route::Browse => Content::Browse(Arc::new(api.browse().await?)),
                    Route::Recents => Content::Recents(Arc::new(api.recents(0).await?)),
                    Route::User(u) => Content::Person(Arc::new(api.profile(u.rsplit(':').next().unwrap_or_default()).await?)),
                    Route::Folder(u) => Content::Folder(Arc::new(api.library(Some(u)).await?)),
                    _ => Content::Playlist(Arc::new(Playlist { uri: LIKED_SONGS.into(), art: liked_songs_cover(), tracks: api.liked_songs(0, limit).await?, ..Default::default() })),
                })
            },
            move |m, _, answer: Result<Content, Error>| {
                if matches!(answer, Err(Error::SignedOut)) {
                    return m.leave();
                }
                let Some(entry) = m.pages.get_mut(&route).filter(|e| e.serial == serial) else { return };
                let failed = answer.is_err();
                if !failed || entry.content.ready().is_none() {
                    entry.content = Load::of(answer);
                }
                if failed {
                    // Asks again when somebody comes back to the page.
                    entry.asked = Instant::now().checked_sub(Duration::from_secs(9999)).unwrap_or(entry.asked);
                }
                if let Load::Ready(Content::Playlist(p)) = &entry.content {
                    if route == Route::Liked {
                        let liked: Vec<String> = p.tracks.items.iter().map(|t| t.uri.clone()).collect();
                        m.saved.extend(liked.into_iter().map(|u| (u, true)));
                    }
                }
                if route == Route::Home && !failed {
                    m.keep_seen();
                }
                m.load_more(route);
            },
        );
    }

    /// The next part of a long list. Songs come one part after another until all are there.
    pub fn load_more(&mut self, route: Route) {
        let Some(entry) = self.pages.get_mut(&route) else { return };
        let next = match &entry.content {
            Load::Ready(Content::Playlist(p)) => p.tracks.next,
            Load::Ready(Content::Album(a)) => a.tracks.next,
            Load::Ready(Content::Show(s)) => s.next,
            Load::Ready(Content::Recents(r)) => r.next,
            Load::Ready(Content::Artist(a)) => a.more_releases,
            _ => None,
        };
        let Some(next) = next.filter(|_| !entry.more) else { return };
        entry.more = true;
        let serial = entry.serial;
        let known = entry.content.clone();
        let wanted = route.clone();
        self.run(
            |n| async move {
                let api = &n.api;
                Ok(match (&wanted, known) {
                    (Route::Liked, _) => Content::Playlist(Arc::new(Playlist { tracks: api.liked_songs(next, TRACKS).await?, ..Default::default() })),
                    (Route::Playlist(u), _) => Content::Playlist(Arc::new(api.playlist(u, next, TRACKS).await?)),
                    (Route::Album(u), _) => Content::Album(Arc::new(api.album(u, next).await?)),
                    (Route::Recents, _) => Content::Recents(Arc::new(api.recents(next).await?)),
                    (Route::Artist(u), _) => {
                        let page = api.discography(u, next).await?;
                        Content::Artist(Arc::new(Artist { releases: page.items, more_releases: page.next, ..Default::default() }))
                    }
                    (_, Load::Ready(Content::Show(s))) => {
                        let page = api.episodes(&s.show, next).await?;
                        Content::Show(Arc::new(ShowPage { show: s.show.clone(), episodes: page.items, next: page.next }))
                    }
                    _ => return Err(Error::Answer("page")),
                })
            },
            move |m, _, answer: Result<Content, Error>| {
                let liked = route == Route::Liked;
                let Some(entry) = m.pages.get_mut(&route).filter(|e| e.serial == serial) else { return };
                entry.more = false;
                let (mut new_songs, mut after) = (Vec::new(), None);
                let mut songs = |page: &mut Page<Track>, new: &Page<Track>| {
                    (new_songs, after) = (new.items.clone(), new.next);
                    page.items.extend(new.items.iter().cloned());
                    page.next = new.next.filter(|n| *n > next);
                };
                let mut go_on = true;
                match (&mut entry.content, answer) {
                    (Load::Ready(Content::Playlist(p)), Ok(Content::Playlist(new))) => songs(&mut Arc::make_mut(p).tracks, &new.tracks),
                    (Load::Ready(Content::Album(a)), Ok(Content::Album(new))) => songs(&mut Arc::make_mut(a).tracks, &new.tracks),
                    (Load::Ready(Content::Show(s)), Ok(Content::Show(new))) => {
                        let s = Arc::make_mut(s);
                        s.episodes.extend(new.episodes.iter().cloned());
                        (s.next, go_on) = (new.next.filter(|n| *n > next), false);
                    }
                    (Load::Ready(Content::Recents(r)), Ok(Content::Recents(new))) => {
                        let r = Arc::make_mut(r);
                        r.items.extend(new.items.iter().cloned());
                        (r.next, go_on) = (new.next.filter(|n| *n > next), false);
                    }
                    (Load::Ready(Content::Artist(a)), Ok(Content::Artist(new))) => {
                        let a = Arc::make_mut(a);
                        let known: HashSet<String> = a.releases.iter().map(|r| r.card.uri.clone()).collect();
                        a.releases.extend(new.releases.iter().filter(|r| !known.contains(&r.card.uri)).cloned());
                        a.releases.sort_by_key(|r| std::cmp::Reverse(r.year));
                        // Some names have thousands of compilations.
                        a.more_releases = new.more_releases.filter(|n| *n > next && *n < 600);
                    }
                    _ => go_on = false,
                }
                if liked {
                    m.saved.extend(new_songs.iter().map(|t| (t.uri.clone(), true)));
                }
                if let (Some(uri), false) = (route.uri(), new_songs.is_empty()) {
                    m.extend_queue(uri, next, new_songs, after);
                }
                if go_on {
                    m.load_more(route);
                }
            },
        );
    }

    // Search.

    fn follow_search(&mut self, ui: &mut Ui) {
        let Some(at) = self.search.changed else { return };
        let wait = Duration::from_millis(280);
        if ui.now.saturating_duration_since(at) < wait {
            return ui.repaint_in(wait);
        }
        self.ask_search();
    }

    /// Shows the page with all results.
    pub fn search_now(&mut self) {
        self.ask_search();
        if !self.search.text.trim().is_empty() {
            self.go(Route::Search);
        }
    }

    fn ask_search(&mut self) {
        self.search.changed = None;
        let term = self.search.text.trim().to_owned();
        if term.is_empty() || term == self.search.term && !matches!(self.search.results, Load::Failed) {
            return;
        }
        self.search.serial += 1;
        let serial = self.search.serial;
        (self.search.term, self.search.results, self.search.kind) = (term.clone(), Load::Waiting, None);
        self.run(|n| async move { n.api.search(&term).await }, move |m, _, answer| {
            if m.search.serial == serial {
                m.search.list = answer.as_ref().map_or(Vec::new(), |r| r.mixed(30));
                m.search.shown += 1;
                m.search.chosen = None;
                m.search.results = Load::of(answer.map(Arc::new));
            }
        });
    }

    /// More of the kind that is shown.
    pub fn search_more(&mut self, kind: SearchKind) {
        let Load::Ready(results) = &self.search.results else { return };
        let page = results.groups.iter().find(|g| g.0 == kind).map(|g| &g.1);
        let offset = page.map_or(0, |p| p.items.len()) - if kind == SearchKind::Artists { results.added } else { 0 };
        if self.search.more || page.is_some_and(|p| p.next.is_none() && p.items.len() >= p.total) {
            return;
        }
        self.search.more = true;
        let (term, serial) = (results.term.clone(), self.search.serial);
        self.run(|n| async move { n.api.search_more(&term, kind, offset).await }, move |m, _, answer| {
            m.search.more = false;
            if m.search.serial != serial {
                return;
            }
            if let (Load::Ready(results), Ok(new)) = (&mut m.search.results, answer) {
                let groups = &mut Arc::make_mut(results).groups;
                match groups.iter_mut().find(|g| g.0 == kind) {
                    Some((_, page)) => {
                        page.total = if new.items.is_empty() { page.items.len() } else { new.total.max(page.items.len()) };
                        let new_ones: Vec<Card> = new.items.into_iter().filter(|c| page.items.iter().all(|k| k.uri != c.uri)).collect();
                        page.items.extend(new_ones);
                        page.next = new.next;
                    }
                    None => groups.push((kind, new)),
                }
            }
        });
    }

    /// Opens or plays what was found and remembers it.
    pub fn choose_found(&mut self, card: &Card) {
        self.search.recent.retain(|c| c.uri != card.uri);
        self.search.recent.insert(0, card.clone());
        let uri = card.uri.clone();
        self.run(|n| async move { n.api.remember_search(&uri, true).await }, |_, _, _| ());
        self.open_card(card);
    }

    pub fn forget_found(&mut self, uri: &str) {
        self.search.recent.retain(|c| c.uri != uri);
        let uri = uri.to_owned();
        self.run(|n| async move { n.api.remember_search(&uri, false).await }, |_, _, _| ());
    }

    pub fn open_card(&mut self, card: &Card) {
        match &card.track {
            Some(track) if card.kind != Kind::Episode => self.play_songs(track.title.clone(), track.uri.clone(), vec![(**track).clone()], 0),
            _ if card.uri.contains(":folder:") => self.go(Route::Folder(card.uri.clone())),
            _ => self.open(&card.uri),
        }
    }

    // Playing.

    // Other devices and Discord.

    /// Begins or ends to see the other devices, as the settings say.
    pub fn set_connect(&mut self) {
        let wanted = self.settings.connect && self.signed_in;
        if !wanted {
            (self.connect, self.remote) = (None, None);
        } else if let (None, Some(net)) = (&self.connect, &self.net) {
            let waker = net.waker.clone();
            self.connect = Some(Connect::start(&net.handle, net.api.clone(), move || waker.wake()));
        }
    }

    /// Something plays on another device and nothing here.
    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    fn with_remote(&mut self, own: Arc<PlayerState>) -> Arc<PlayerState> {
        let there = self.connect.as_ref().map(Connect::state).filter(|s| !own.is_playing() && s.elsewhere().is_some());
        let Some(there) = there else {
            self.remote = None;
            return own;
        };
        if let Some((from, base, shown)) = &self.remote {
            if Arc::ptr_eq(from, &there) && Arc::ptr_eq(base, &own) {
                return shown.clone();
            }
        }
        let shown = Arc::new(remote_state(&there, &own));
        self.remote = Some((there, own, shown.clone()));
        shown
    }

    pub fn set_discord(&mut self) {
        if !self.settings.discord {
            (self.discord, self.in_discord) = (None, None);
        } else if self.discord.is_none() {
            self.discord = Discord::start();
        }
    }

    fn tell_discord(&mut self) {
        let Some(discord) = &self.discord else { return };
        let s = &self.state;
        let song = s.now_playing.as_ref().filter(|_| !s.audio_loading);
        let new = song.map(|track| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            let start = now.saturating_sub(s.position_now());
            discord::Playing {
                title: track.title.clone(),
                artists: track.artist_names.clone(),
                cover: track.art.for_side(300).unwrap_or_default().to_owned(),
                uri: track.uri.clone(),
                times: s.is_playing().then_some((start, start + s.duration_ms)),
            }
        });
        // The beginning is counted anew for every frame, so small steps are no news.
        let same = match (&new, &self.in_discord) {
            (Some(a), Some(b)) => {
                let near = match (a.times, b.times) {
                    (Some(a), Some(b)) => a.0.abs_diff(b.0) < 1500,
                    (a, b) => a.is_none() && b.is_none(),
                };
                near && (&a.uri, &a.title, &a.cover) == (&b.uri, &b.title, &b.cover)
            }
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            discord.show(new.clone());
            self.in_discord = new;
        }
    }

    pub fn send(&mut self, command: PlayerCommand) {
        // Play with nothing to play starts Liked Songs.
        let empty = matches!(command, PlayerCommand::TogglePause | PlayerCommand::SetPaused(false)) && self.state.now_playing.is_none();
        if empty && self.signed_in && self.may_play() {
            return self.play_uri(LIKED_SONGS.to_owned(), t(T::LikedSongs).to_owned());
        }
        if let (Some(connect), true) = (&self.connect, self.is_remote()) {
            if let Some(command) = remote_command(&command, &self.state) {
                return connect.send(command);
            }
        }
        if let Some(player) = &self.player {
            player.send(command);
        }
    }

    pub fn play_songs(&mut self, label: String, uri: String, tracks: Vec<Track>, index: usize) {
        self.plays += 1;
        // A list that was searched through stays as it is.
        let next = self.songs_of(&uri).filter(|p| p.items.len() == tracks.len()).and_then(|p| p.next);
        self.rest = next.map(|n| (uri.clone(), n));
        self.send(PlayerCommand::Play { label, uri, tracks, index });
    }

    /// The songs of a playlist or an album whose page was opened.
    fn songs_of(&self, uri: &str) -> Option<&Page<Track>> {
        match &self.pages.get(&Route::of_uri(uri)?)?.content {
            Load::Ready(Content::Playlist(p)) => Some(&p.tracks),
            Load::Ready(Content::Album(a)) => Some(&a.tracks),
            _ => None,
        }
    }

    /// Hands on the part of `uri` that begins at `from`, if the queue lacks songs of it. The page
    /// and the queue may both ask for them, and each song has to arrive once.
    fn extend_queue(&mut self, uri: &str, from: usize, mut tracks: Vec<Track>, next: Option<usize>) {
        let Some((_, at)) = self.rest.as_ref().filter(|r| r.0 == uri && r.1 >= from && next.is_none_or(|n| n > r.1)) else { return };
        tracks.drain(..(at - from).min(tracks.len()));
        self.rest = next.map(|n| (uri.to_owned(), n));
        if let Some(player) = self.player.as_ref().filter(|_| !tracks.is_empty()) {
            player.send(PlayerCommand::Extend { uri: uri.to_owned(), tracks });
        }
    }

    /// Fetches the songs that the queue lacks, unless the page is at it.
    fn fetch_rest(&mut self) {
        // Longer lists go on when their page is opened.
        let Some((uri, at)) = self.rest.clone().filter(|r| r.1 < 1000) else { return };
        let entry = Route::of_uri(&uri).and_then(|r| self.pages.get(&r));
        if entry.is_some_and(|e| e.more) && self.songs_of(&uri).is_some_and(|p| p.next == Some(at)) {
            return;
        }
        let own = uri.clone();
        self.run(|n| async move { part(&n.api, &own, at, TRACKS).await }, move |m, _, answer| {
            if let Ok(page) = answer {
                let before = m.rest.clone();
                m.extend_queue(&uri, at, page.items, page.next.filter(|n| *n > at));
                if m.rest != before {
                    m.fetch_rest();
                }
            }
        });
    }

    /// Plays what a cover stands for, or pauses it when it plays.
    pub fn play_card(&mut self, card: &Card) {
        if self.state.context_uri == card.uri && self.state.now_playing.is_some() {
            return self.send(PlayerCommand::TogglePause);
        }
        if let Some(track) = &card.track {
            return self.play_songs(track.title.clone(), track.uri.clone(), vec![(**track).clone()], 0);
        }
        self.play_uri(card.uri.clone(), card.title.clone());
    }

    pub fn play_uri(&mut self, uri: String, label: String) {
        let first = |m: &Self, count: usize| if m.state.shuffle { crate::pages::any(count) } else { 0 };
        // Its page was open a moment ago, so the songs are here.
        let fresh = Route::of_uri(&uri).and_then(|r| self.pages.get(&r)).is_some_and(|e| e.asked.elapsed() < Duration::from_secs(600));
        let known = self.songs_of(&uri).filter(|p| fresh && !p.items.is_empty()).map(|p| p.items.clone());
        if let Some(tracks) = known {
            let index = first(self, tracks.len());
            self.play_songs(label, uri, tracks, index);
            return self.fetch_rest();
        }
        self.plays += 1;
        let (serial, wanted) = (self.plays, uri.clone());
        // The first part is enough to start with.
        self.run(|n| async move { part(&n.api, &wanted, 0, FIRST_TRACKS).await }, move |m, _, answer| {
            if m.plays != serial {
                return;
            }
            match answer {
                Ok(page) if !page.items.is_empty() => {
                    let index = first(m, page.items.len());
                    m.play_songs(label, uri.clone(), page.items, index);
                    m.rest = page.next.map(|n| (uri, n));
                    m.fetch_rest();
                }
                _ => m.say(t(T::DidNotWork)),
            }
        });
    }

    pub fn play_dj(&mut self) {
        if self.state.context_uri == dj::PLAYLIST && self.state.now_playing.is_some() {
            return self.send(PlayerCommand::TogglePause);
        }
        self.run(|n| async move { n.dj(true).await }, |m, _, answer| match answer {
            Ok(tracks) if !tracks.is_empty() => m.play_songs("DJ".into(), dj::PLAYLIST.into(), tracks, 0),
            _ => m.say(t(T::DidNotWork)),
        });
    }

    pub fn play_radio(&mut self, track: &Track) {
        let (own, uri) = (track.uri.clone(), track.uri.clone());
        // The song itself starts at once, what goes with it follows.
        self.play_songs(format!("{} — {}", track.title, t(T::Radio)), uri.clone(), vec![track.clone()], 0);
        let serial = self.plays;
        self.run(
            |n| async move {
                let mut uris = n.api.autoplay(&own, &own).await?;
                uris.retain(|u| *u != own);
                uris.truncate(30);
                Ok::<_, Error>(n.api.tracks(&uris).await.into_iter().flatten().collect::<Vec<_>>())
            },
            move |m, _, answer| match answer {
                Ok(tracks) if m.plays == serial => {
                    if let Some(player) = &m.player {
                        player.send(PlayerCommand::Extend { uri, tracks });
                    }
                }
                Ok(_) => {}
                Err(_) => m.say(t(T::DidNotWork)),
            },
        );
    }

    pub fn set_volume(&mut self, volume: f32) {
        if self.is_remote() {
            return self.send(PlayerCommand::SetVolume(volume));
        }
        self.settings.volume = volume;
        Arc::make_mut(&mut self.state).volume = volume;
        self.send(PlayerCommand::SetVolume(volume));
        self.settings.save_soon();
    }

    pub fn mute(&mut self) {
        let now = self.state.volume;
        if now > 0. {
            self.volume_before = now;
        }
        self.set_volume(if now > 0. { 0. } else { self.volume_before.max(0.05) });
    }

    pub fn next_repeat(&mut self) {
        let next = match self.state.repeat {
            RepeatMode::Off => RepeatMode::Context,
            RepeatMode::Context => RepeatMode::Track,
            RepeatMode::Track => RepeatMode::Off,
        };
        self.send(PlayerCommand::SetRepeat(next));
    }

    pub fn seek_by(&mut self, ms: i64) {
        let to = (self.state.position_now() as i64 + ms).max(0) as u64;
        self.send(PlayerCommand::SeekMs(to));
    }

    pub fn sleep(&mut self, minutes: Option<u64>, end_of_track: bool) {
        let sleep = minutes.map(|m| Sleep::After(Duration::from_secs(m * 60))).or(end_of_track.then_some(Sleep::EndOfTrack));
        self.say(t(if sleep.is_some() { T::SleepSet } else { T::SleepOff }));
        self.send(PlayerCommand::SetSleep(sleep));
    }

    pub fn remember(&mut self) {
        self.settings.save_now();
        // Not what plays on another device.
        if let Some(s) = self.player.as_ref().map(Player::snapshot).filter(|s| s.now_playing.is_some()) {
            Remembered::save(&s);
        }
    }

    fn forget_film(&mut self, ui: &mut Ui) {
        if let Some((id, _)) = std::mem::take(&mut self.film).shown {
            ui.paint.drop_texture(id);
        }
    }

    /// The film of the song that plays, once its first frame is there. Called where it is shown.
    pub fn film(&mut self, ui: &mut Ui, large: bool) -> Option<(TextureId, (u32, u32))> {
        let uri = self.state.now_playing.as_ref().map(|t| t.uri.clone()).unwrap_or_default();
        if self.film.uri != uri {
            self.forget_film(ui);
        }
        if !cfg!(windows) || !self.settings.canvas || self.settings.still || !self.signed_in || !uri.starts_with("spotify:track:") {
            return None;
        }
        self.film.seen = Some(ui.now);
        if self.film.uri != uri {
            self.film.uri = uri.clone();
            let song = uri.clone();
            self.run(
                |n| async move {
                    let canvas = n.api.canvas(&song).await.ok().flatten().filter(|c| c.is_video)?;
                    let film = motter_core::pictures::film(&canvas.url).await?;
                    let waker = n.waker.clone();
                    Video::start(film, move || waker.wake())
                },
                move |m, _, video| {
                    if m.film.uri == uri {
                        m.film.video = video;
                    }
                },
            );
        }
        if let Some(video) = &self.film.video {
            // While the music rests, the film does too, but not before its first frame.
            if self.state.is_playing() || self.film.shown.is_none() {
                video.look(large);
            }
            if let Some(image) = video.frame() {
                let size = (image.width, image.height);
                let id = match self.film.shown {
                    Some((id, _)) => {
                        ui.paint.change_texture(id, image);
                        id
                    }
                    None => ui.paint.add_texture(image),
                };
                self.film.shown = Some((id, size));
            }
        }
        self.film.shown
    }

    /// Lyrics and details of the song that plays, when they are seen.
    fn follow_song(&mut self) {
        let Some(track) = self.state.now_playing.clone() else { return };
        let lyrics_seen = self.panel == Some(Panel::Lyrics) || self.expanded || self.mini;
        if lyrics_seen && self.lyrics_of != track.uri {
            self.lyrics_of = track.uri.clone();
            self.lyrics = Load::Waiting;
            let (song, uri, signed_in) = (track.clone(), track.uri.clone(), self.signed_in);
            self.run(
                |n| async move {
                    if let Some(text) = local::lyrics_beside(&song.uri) {
                        return lyrics::from_lrc(&text, "");
                    }
                    let api = (signed_in && !local::is_local_uri(&song.uri)).then_some(&n.api);
                    lyrics::find(api, &song).await
                },
                move |m, _, found| {
                    if m.lyrics_of == uri {
                        m.lyrics = Load::Ready(found.map(Arc::new));
                    }
                },
            );
        }
        let artist = track.artists.first().map(|a| a.uri.clone()).unwrap_or_default();
        if self.panel == Some(Panel::Details) && self.details_of != artist {
            self.details_of = artist.clone();
            self.details = if artist.is_empty() { Load::Failed } else { Load::Waiting };
            if !artist.is_empty() {
                let uri = artist.clone();
                self.run(|n| async move { n.api.artist(&uri).await }, move |m, _, answer| {
                    if m.details_of == artist {
                        m.details = Load::of(answer.map(Arc::new));
                    }
                });
            }
        }
    }

    /// The song whose lyrics and details are shown, for pictures.
    #[cfg(any(test, feature = "pictures"))]
    pub fn put_song_facts(&mut self, lyrics: Lyrics, artist: Artist) {
        let track = self.state.now_playing.clone().unwrap_or_default();
        self.lyrics_of = track.uri;
        self.lyrics = Load::Ready(Some(Arc::new(lyrics)));
        self.details_of = track.artists.first().map(|a| a.uri.clone()).unwrap_or_default();
        self.details = Load::Ready(Arc::new(artist));
    }

    // Saving and playlists.

    /// `None` until it is known. Asks for it.
    pub fn is_saved(&mut self, uri: &str) -> Option<bool> {
        let known = self.saved.get(uri).copied();
        if known.is_none() && self.net.is_some() && self.signed_in && !self.asked_saved.contains(uri) {
            self.ask_saved.insert(uri.to_owned());
        }
        known
    }

    #[cfg(any(test, feature = "pictures"))]
    pub fn put_saved(&mut self, uri: &str, saved: bool) {
        self.saved.insert(uri.to_owned(), saved);
    }

    pub fn set_saved(&mut self, uri: &str, keep: bool) {
        if !uri.starts_with("spotify:") {
            return;
        }
        let before = self.saved.insert(uri.to_owned(), keep);
        let (own, uris) = (uri.to_owned(), vec![uri.to_owned()]);
        self.run(|n| async move { n.api.save(&uris, keep).await }, move |m, _, answer| {
            let song = own.starts_with("spotify:track:");
            match &answer {
                Ok(()) if song => {
                    if let Some(e) = m.pages.get_mut(&Route::Liked) {
                        e.asked = Instant::now().checked_sub(Duration::from_secs(9999)).unwrap_or(e.asked);
                    }
                }
                Ok(()) => m.load_library(),
                Err(_) => {
                    match before {
                        Some(before) => m.saved.insert(own, before),
                        None => m.saved.remove(&own),
                    };
                }
            }
            let good = match (keep, song) {
                (true, true) => T::AddedToLiked,
                (false, true) => T::RemovedFromLiked,
                (true, false) => T::AddedToLibrary,
                (false, false) => T::RemovedFromLibrary,
            };
            m.done(answer, good);
        });
    }

    pub fn add_to_playlist(&mut self, playlist: String, songs: Vec<String>) {
        let own = playlist.clone();
        self.run(|n| async move { n.api.add_to_playlist(&playlist, &songs, &Place::Bottom).await }, move |m, _, answer| {
            m.done(answer, T::AddedToPlaylist);
            let route = Route::Playlist(own);
            if m.route == route {
                m.reload(route);
            } else {
                m.pages.remove(&route);
            }
        });
    }

    pub fn remove_from_playlist(&mut self, playlist: String, uid: String) {
        let route = Route::Playlist(playlist.clone());
        if let Some(Load::Ready(Content::Playlist(p))) = self.pages.get_mut(&route).map(|e| &mut e.content) {
            let p = Arc::make_mut(p);
            p.tracks.items.retain(|t| t.uid != uid);
            p.tracks.total = p.tracks.total.saturating_sub(1);
        }
        self.run(|n| async move { n.api.remove_from_playlist(&playlist, &[uid]).await }, move |m, _, answer| {
            let failed = answer.is_err();
            m.done(answer, T::RemovedFromPlaylist);
            if failed {
                m.reload(route);
            }
        });
    }

    /// Moves a song so that it stands before the one that is at `to` now.
    pub fn move_song(&mut self, playlist: String, from: usize, to: usize) {
        let route = Route::Playlist(playlist.clone());
        let Some(Load::Ready(Content::Playlist(p))) = self.pages.get_mut(&route).map(|e| &mut e.content) else { return };
        let items = &mut Arc::make_mut(p).tracks.items;
        if from >= items.len() || to > items.len() || to == from || to == from + 1 {
            return;
        }
        let place = items.get(to).map_or(Place::Bottom, |t| Place::Before(t.uid.clone()));
        let song = items.remove(from);
        let uid = song.uid.clone();
        items.insert(if to > from { to - 1 } else { to }, song);
        self.run(|n| async move { n.api.move_in_playlist(&playlist, &[uid], &place).await }, move |m, _, answer| {
            if answer.is_err() {
                m.say(t(T::DidNotWork));
                m.reload(route);
            }
        });
    }

    fn change_library(&mut self, good: T, work: impl FnOnce(Arc<Net>) -> std::pin::Pin<Box<dyn Future<Output = Result<(), Error>> + Send>>) {
        self.run(work, move |m, _, answer| {
            m.done(answer, good);
            m.load_library();
            if let Route::Playlist(_) | Route::Folder(_) = &m.route {
                m.reload(m.route.clone());
            }
        });
    }

    pub fn create_playlist(&mut self, name: String, songs: Vec<String>) {
        self.run(
            |n| async move {
                let uri = n.api.create_playlist(&name).await?;
                if !songs.is_empty() {
                    n.api.add_to_playlist(&uri, &songs, &Place::Bottom).await?;
                }
                Ok::<_, Error>((uri, songs.is_empty()))
            },
            |m, _, answer| match answer {
                Ok((uri, open)) => {
                    m.load_library();
                    m.say(t(T::PlaylistCreated));
                    if open {
                        m.open(&uri);
                    }
                }
                Err(_) => m.say(t(T::DidNotWork)),
            },
        );
    }

    pub fn create_folder(&mut self, name: String) {
        self.change_library(T::FolderCreated, |n| Box::pin(async move { n.api.create_folder(&name).await }));
    }
    pub fn rename_folder(&mut self, uri: String, name: String) {
        self.change_library(T::Saved, |n| Box::pin(async move { n.api.rename_folder(&uri, &name).await }));
    }
    pub fn edit_playlist(&mut self, uri: String, name: String, description: String) {
        self.change_library(T::Saved, |n| Box::pin(async move { n.api.edit_playlist(&uri, &name, &description).await }));
    }
    pub fn remove_from_library(&mut self, uri: String, folder: bool) {
        if self.route.uri() == Some(&uri) {
            self.go(Route::Library);
        }
        self.change_library(T::Removed, move |n| Box::pin(async move { if folder { n.api.remove_folder(&uri).await } else { n.api.remove_playlist(&uri).await } }));
    }
    pub fn move_to_folder(&mut self, uri: String, folder: Option<String>) {
        self.change_library(T::Saved, |n| Box::pin(async move { n.api.move_playlist(&uri, folder.as_deref()).await }));
    }
    pub fn pin(&mut self, uri: String, pin: bool) {
        self.change_library(if pin { T::Pinned } else { T::Unpinned }, move |n| Box::pin(async move { n.api.pin(&uri, pin).await }));
    }

    pub fn show_credits(&mut self, track: &Track) {
        self.dialog = Some(Dialog::Credits(Load::Waiting, track.title.clone()));
        let uri = track.uri.clone();
        self.run(|n| async move { n.api.credits(&uri).await }, |m, _, answer| {
            if let Some(Dialog::Credits(credits, _)) = &mut m.dialog {
                *credits = Load::of(answer.map(Arc::new));
            }
        });
    }

    // Soloist.

    pub fn set_soloist(&mut self, restart: bool) {
        let program = soloist_key::find_program(self.settings.soloist.as_deref().unwrap_or_default());
        self.send(PlayerCommand::SetSoloist { program, restart });
    }

    /// Some time after the start, so that it doesn't hold up anything.
    fn look_for_update(&self) {
        let ask = |_| async {
            tokio::time::sleep(Duration::from_secs(8)).await;
            update::latest().await
        };
        self.run(ask, |m, _, answer| {
            if let Some(release) = answer.ok().flatten().filter(update::Release::is_newer) {
                m.say(crate::texts::fill(T::NewVersion, &release.version));
                m.newer = Some(release);
            }
        });
    }

    /// Puts the new version in the place of this one and starts it.
    pub fn update_program(&mut self) {
        let (Some(net), Some(release)) = (self.net.clone(), self.newer.clone()) else { return };
        self.updating = Install::Running(0.);
        let (jobs, waker) = (net.jobs.clone(), net.waker.clone());
        let progress = move |part: f32| {
            let _ = jobs.send(Box::new(move |m, _| {
                if let Install::Running(p) = &mut m.updating {
                    *p = part;
                }
            }));
            waker.wake();
        };
        net.run(async move { update::install(&release, progress).await }, |m, ui, answer| match answer {
            Ok(new) => {
                m.updating = Install::Idle;
                m.remember();
                if new.start().is_ok() {
                    m.quitting = true;
                    ui.commands.push(motter_ui::WindowCommand::Quit);
                } else {
                    m.say(t(T::DidNotWork));
                }
            }
            Err(e) => m.updating = Install::Failed(why_not(e)),
        });
    }

    pub fn install_soloist(&mut self) {
        let Some(net) = self.net.clone() else { return };
        self.install = Install::Running(0.);
        let (jobs, waker) = (net.jobs.clone(), net.waker.clone());
        let installed = soloist_key::find_program(self.settings.soloist.as_deref().unwrap_or_default());
        let progress = move |part: f32| {
            let _ = jobs.send(Box::new(move |m, _| {
                if let Install::Running(p) = &mut m.install {
                    *p = part;
                }
            }));
            waker.wake();
        };
        net.run(async move { soloist_install::install(installed, progress).await }, |m, _, answer| match answer {
            Ok(program) => {
                m.install = Install::Idle;
                m.settings.soloist = Some(program.display().to_string());
                m.settings.save_now();
                m.set_soloist(true);
            }
            Err(e) => {
                m.install = Install::Failed(why_not(e));

            }
        });
    }

    pub fn choose_soloist(&mut self) {
        self.run(
            |_| async move { rfd::AsyncFileDialog::new().set_file_name(soloist_key::PROGRAM).pick_file().await.map(|f| f.path().to_owned()) },
            |m, _, file| {
                if let Some(file) = file {
                    if soloist_key::is_program(&file) {
                        m.settings.soloist = Some(file.display().to_string());
                        m.settings.save_now();
                        m.set_soloist(true);
                    } else {
                        m.install = Install::Failed(T::InstallNotGenuine);
                    }
                }
            },
        );
    }

    /// Stores the key that was typed or pasted. The text is wiped either way.
    pub fn save_key(&mut self) {
        let key = soloist_key::ApiKey::new(&self.key_text);
        soloist_key::wipe(&mut self.key_text);
        self.key_wrong = key.is_none();
        if let Some(key) = key {
            if soloist_key::save_key(&key).is_ok() {
                self.set_soloist(true);
            } else {
                self.say(t(T::DidNotWork));
            }
        }
    }

    pub fn remove_key(&mut self) {
        let _ = soloist_key::remove_key();
        self.set_soloist(true);
    }

    pub fn find_outputs(&mut self) {
        self.run(|_| async { tokio::task::spawn_blocking(motter_player_engine::speaker::outputs).await.unwrap_or_default() }, |m, _, found| {
            m.outputs = found.into_iter().map(|o| (o.id, o.name)).collect();
        });
    }

    pub fn set_output(&mut self, id: Option<String>) {
        self.settings.output = id.clone();
        self.settings.save_now();
        self.send(PlayerCommand::SetOutput(id));
    }

    // Files of the listener.

    pub fn scan_local(&mut self) {
        let places: Vec<PathBuf> = self.settings.folders.iter().map(PathBuf::from).collect();
        self.local_ready = places.is_empty();
        self.run(
            |_| async move { tokio::task::spawn_blocking(move || local::find(&places).iter().filter_map(|p| local::read(p)).collect::<Vec<_>>()).await.unwrap_or_default() },
            |m, _, songs| {
                m.local = Arc::new(songs);
                m.local_ready = true;
            },
        );
    }

    pub fn add_places(&mut self, places: Vec<PathBuf>) {
        let mut new = false;
        for place in places {
            let place = place.display().to_string();
            if !self.settings.folders.contains(&place) {
                self.settings.folders.push(place);
                new = true;
            }
        }
        if new {
            self.settings.save_now();
            self.scan_local();
        }
    }

    pub fn choose_folder(&mut self) {
        self.run(|_| async move { rfd::AsyncFileDialog::new().pick_folder().await.map(|f| f.path().to_owned()) }, |m, _, folder| m.add_places(folder.into_iter().collect()));
    }

    pub fn clear_covers(&mut self) {
        self.run(|n| async move { tokio::task::spawn_blocking(move || n.pictures.clear().map_err(Error::from)).await.unwrap_or(Ok(())) }, |m, _, answer| m.done(answer, T::Cleared));
    }
}

/// The songs of anything that can be played, from `offset` on.
async fn part(api: &Api, uri: &str, offset: usize, limit: usize) -> Result<Page<Track>, Error> {
    let all = |items| Page { items, ..Default::default() };
    Ok(match Route::of_uri(uri) {
        Some(Route::Liked) => api.liked_songs(offset, limit).await?,
        Some(Route::Playlist(u)) => api.playlist(&u, offset, limit).await?.tracks,
        Some(Route::Album(u)) => api.album(&u, offset).await?.tracks,
        Some(Route::Artist(u)) => all(api.artist(&u).await?.popular),
        Some(Route::Show(u)) => all(api.episodes(&api.show(&u).await?, 0).await?.items.into_iter().map(|e| e.track).collect()),
        Some(Route::Episode(u)) => all(vec![api.episode(&u).await?.track]),
        _ => all(vec![api.track(uri).await?]),
    })
}

/// The name of the time zone, as Spotify wants it.
fn time_zone() -> String {
    iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into())
}

/// Opens a page in the browser of the system.
pub fn open_page(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let wide = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain([0]).collect::<Vec<u16>>();
        let (verb, url) = (wide("open"), wide(url));
        // SAFETY: both texts end with 0 and live until the call returns.
        unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_people_and_folders_are_told_apart() {
        assert_eq!(Route::of_uri("spotify:user:mira"), Some(Route::User("spotify:user:mira".into())));
        assert_eq!(Route::of_uri("spotify:user:mira:folder:0011223344556677"), None);
    }

    #[test]
    fn what_plays_elsewhere_looks_the_same() {
        let device = connect::Device { id: "tv".into(), name: "TV".into(), volume: 0.3, active: true, ..Default::default() };
        let playing = connect::Playing {
            uri: "spotify:track:a".into(),
            context: "spotify:album:x".into(),
            title: "Low Orbit".into(),
            artist: "Satellite Choir".into(),
            album: String::new(),
            cover: String::new(),
            position_ms: 5000,
            at: Instant::now(),
            duration_ms: 60_000,
            playing: true,
            loading: false,
            shuffle: true,
            repeat_context: true,
            repeat_track: false,
        };
        let there = connect::State { connected: true, devices: vec![device], playing: Some(playing) };
        let own = PlayerState { volume: 0.9, ..Default::default() };
        let s = remote_state(&there, &own);
        assert!(s.is_playing() && s.shuffle && s.repeat == RepeatMode::Context && s.volume == 0.3);
        assert_eq!((s.now_playing.as_ref().unwrap().title.as_str(), s.context_uri.as_str()), ("Low Orbit", "spotify:album:x"));
        assert_eq!(remote_command(&PlayerCommand::TogglePause, &s), Some(connect::Command::SetPaused(true)));
        assert_eq!(remote_command(&PlayerCommand::SetRepeat(RepeatMode::Track), &s), Some(connect::Command::Repeat(false, true)));
        assert_eq!(remote_command(&PlayerCommand::Stop, &s), None);
        assert_eq!(remote_state(&connect::State::default(), &own), own);
    }

    #[test]
    fn a_start_shows_what_was_there_last() {
        let mut m = Model::quiet(Settings::default());
        assert!(m.library.ready().is_none() && m.page().ready().is_none());
        let home = motter_core::catalog::Home { greeting: "Hi".into(), ..Default::default() };
        let seen = Seen { home: Some(Arc::new(home)), library: Some(Arc::new(vec![LibraryItem::default()])), has_dj: true, ..Default::default() };
        m.put_seen(seen.clone());
        assert!(matches!(m.page(), Load::Ready(Content::Home(h)) if h.greeting == "Hi"));
        assert_eq!(m.library.ready().unwrap().len(), 1);
        assert_eq!(m.seen(), seen);
        m.leave();
        assert_eq!(m.seen(), Seen::default(), "nothing stays for another account");
    }

    #[test]
    fn going_back_and_forward() {
        let mut m = Model::quiet(Settings::default());
        m.open("spotify:album:a");
        m.open("spotify:artist:b");
        m.open("spotify:artist:b");
        assert_eq!((m.can_go(), m.route.clone()), ((true, false), Route::Artist("spotify:artist:b".into())));
        m.go_back();
        m.go_back();
        assert_eq!((m.can_go(), m.route.clone()), ((false, true), Route::Home));
        m.go_forward();
        assert_eq!(m.route, Route::Album("spotify:album:a".into()));
        m.go(Route::Settings);
        assert_eq!(m.can_go(), (true, false), "a new way forgets the old one");
        m.open("spotify:nothing:x");
        assert_eq!(m.route, Route::Settings);
        assert_eq!(Route::of_uri(LIKED_SONGS), Some(Route::Liked));
    }

    #[test]
    fn every_part_of_a_long_list_reaches_the_queue_once() {
        let mut m = Model::quiet(Settings::default());
        let uri = "spotify:playlist:p";
        let songs = |n: usize| vec![Track::default(); n];
        let page = |n: usize, next| Playlist { tracks: Page { items: songs(n), total: 1300, next }, ..Default::default() };
        m.put_page(Route::Playlist(uri.into()), Load::Ready(Content::Playlist(Arc::new(page(100, Some(100))))));
        let at = |m: &Model| m.rest.as_ref().map(|r| r.1);
        m.play_songs("P".into(), uri.into(), songs(100), 0);
        assert_eq!(at(&m), Some(100));
        m.extend_queue("spotify:playlist:other", 100, songs(500), Some(600));
        assert_eq!(at(&m), Some(100));
        m.extend_queue(uri, 100, songs(500), Some(600));
        m.extend_queue(uri, 100, songs(500), Some(600));
        assert_eq!(at(&m), Some(600), "the same part again is no news");
        // The page was loaded anew in parts of another size.
        m.extend_queue(uri, 500, songs(500), Some(1000));
        assert_eq!(at(&m), Some(1000));
        m.extend_queue(uri, 1000, songs(300), None);
        assert_eq!(at(&m), None);
        m.play_songs("P".into(), uri.into(), songs(7), 0);
        assert_eq!(at(&m), None, "found by searching");
    }

    #[test]
    fn moving_songs() {
        let mut m = Model::quiet(Settings::default());
        let song = |n: &str| Track { uid: n.into(), ..Default::default() };
        let list = Playlist { tracks: Page { items: "abcd".chars().map(|c| song(&c.to_string())).collect(), total: 4, next: None }, ..Default::default() };
        let route = Route::Playlist("p".into());
        m.put_page(route.clone(), Load::Ready(Content::Playlist(Arc::new(list))));
        m.route = route;
        let names = |m: &Model| match m.page() {
            Load::Ready(Content::Playlist(p)) => p.tracks.items.iter().map(|t| t.uid.clone()).collect::<String>(),
            _ => String::new(),
        };
        m.move_song("p".into(), 0, 3);
        assert_eq!(names(&m), "bcad");
        m.move_song("p".into(), 3, 0);
        assert_eq!(names(&m), "dbca");
        m.move_song("p".into(), 1, 2);
        m.move_song("p".into(), 9, 0);
        assert_eq!(names(&m), "dbca");
        m.move_song("p".into(), 0, 4);
        assert_eq!(names(&m), "bcad");
        m.remove_from_playlist("p".into(), "c".into());
        assert_eq!(names(&m), "bad");
    }
}
