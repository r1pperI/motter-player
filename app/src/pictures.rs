//! Draws every screen with made-up music, into files or just to see that nothing breaks.
//! Not part of the program that is given away.

use crate::model::*;
use crate::parts::open_menu_at;
use crate::settings::Settings;
use crate::shell;
use crate::texts::{set_language, Language};
use motter_core::catalog::*;
use motter_core::lyrics::{Line, Lyrics, Timing, Word};
use motter_player_engine::engine::PlayerState;
use motter_player_engine::queue::Upcoming;
use motter_player_engine::soloist::{SoloistInfo, SoloistStatus};
use motter_ui::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SONGS: [(&str, &str, &str); 14] = [
    ("Long Way Down to Water", "Harbour Lights", "Tide Tables"),
    ("Paper Planets", "Nola Reyes, Anders Holm", "Paper Planets"),
    ("Everything After Midnight", "The Night Cartographers", "Maps for Sleepers"),
    ("Пока не рассвело", "Мария Ветрова", "Тихие комнаты"),
    ("Kitchen Radio", "Juno Park", "Small Hours"),
    ("A Very Long Title That Will Not Fit on One Line However Hard It Tries", "Somebody With an Equally Long Name", "An Album Whose Name Is Longer Than the Column"),
    ("Étude for Two Chairs", "Clément Aubry", "Pièces brèves"),
    ("Low Orbit", "Satellite Choir", "Low Orbit"),
    ("Slow Train, Bright Window", "Harbour Lights", "Tide Tables"),
    ("Їжак у тумані", "Мавка", "Полісся"),
    ("Copper Wire", "Juno Park", "Small Hours"),
    ("Sundays Are for Nothing", "Nola Reyes", "Paper Planets"),
    ("Ferry", "Harbour Lights", "Tide Tables"),
    ("Glasshouse", "Satellite Choir", "Low Orbit"),
];

fn art(n: usize) -> ImageSet {
    ImageSet::one(format!("demo:{n}"))
}

/// A cover nobody made: two colors and some circles.
/// A frame of a made-up film: tall, with a light spot.
fn film(ui: &mut Ui, m: &mut Model) {
    let (width, height) = (360u32, 640u32);
    let rgba = (0..width * height)
        .flat_map(|i| {
            let (x, y) = ((i % width) as f32, (i / width) as f32);
            let light = (1. - ((x - 180.).hypot(y - 200.) / 260.)).max(0.);
            [(40. + 200. * light) as u8, (20. + 90. * light) as u8, (60. + 60. * y / 640.) as u8, 255]
        })
        .collect();
    m.film.uri = m.state.now_playing.as_ref().map(|t| t.uri.clone()).unwrap_or_default();
    m.film.shown = Some((ui.paint.add_texture(Image { width, height, rgba }), (width, height)));
}

fn cover(n: usize, px: u32) -> Image {
    let hue = |h: f32| {
        let c = |shift: f32| (((h + shift) * std::f32::consts::TAU).cos() * 0.5 + 0.5) * 190. + 30.;
        [c(0.), c(0.33), c(0.67)]
    };
    let (a, b) = (hue(n as f32 * 0.137), hue(n as f32 * 0.137 + 0.3));
    let side = px.clamp(32, 700);
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (u, v) = (x as f32 / side as f32, y as f32 / side as f32);
            let far = ((u - 0.3 - (n % 5) as f32 * 0.1).powi(2) + (v - 0.55).powi(2)).sqrt();
            let ring = if (far * (4. + (n % 4) as f32)).fract() < 0.5 { 0.85 } else { 0.55 };
            for i in 0..3 {
                rgba.push(((a[i] * (1. - v) + b[i] * v) * ring) as u8);
            }
            rgba.push(255);
        }
    }
    Image { width: side, height: side, rgba }
}

fn song(n: usize) -> Track {
    let (title, by, album) = SONGS[n % SONGS.len()];
    Track {
        uri: format!("spotify:track:{n:022}"),
        uid: format!("uid{n}"),
        title: title.into(),
        artist_names: by.into(),
        artists: by.split(", ").enumerate().map(|(i, name)| ArtistRef { uri: format!("spotify:artist:{n}{i}"), name: name.into() }).collect(),
        album: Some(AlbumRef { uri: format!("spotify:album:{n}"), name: album.into() }),
        duration_ms: 154_000 + (n as u64 * 37_123) % 180_000,
        art: art(n % SONGS.len()),
        playable: n != 6,
        explicit: n % 5 == 1,
        plays: Some(28_406_227 / (n as u64 + 1)),
        number: n as u32 + 1,
        disc: 1,
        added_at: format!("2026-{:02}-{:02}T10:00:00Z", 12 - n % 11, 1 + n * 3 % 27),
        ..Default::default()
    }
}

fn songs(from: usize, count: usize) -> Page<Track> {
    Page { items: (from..from + count).map(song).collect(), total: count, next: None }
}

fn a_card(kind: Kind, n: usize, title: &str, subtitle: &str) -> Card {
    let name = match kind {
        Kind::Artist => "artist",
        Kind::Album => "album",
        Kind::Show => "show",
        Kind::Folder => "user:me:folder",
        _ => "playlist",
    };
    Card { kind, uri: format!("spotify:{name}:{n}"), title: title.into(), subtitle: subtitle.into(), art: if kind == Kind::Folder { ImageSet::default() } else { art(n) }, ..Default::default() }
}

fn home() -> Home {
    let mixes = ["Daily Mix 1", "Daily Mix 2", "Discover Weekly", "Release Radar", "On Repeat", "Daily Mix 3"];
    let mix = |(i, name): (usize, &&str)| Card { uri: format!("spotify:playlist:37i9dQZF1E{i}"), ..a_card(Kind::Playlist, i, name, "Harbour Lights, Juno Park, Nola Reyes and more") };
    let album = |i: usize| a_card(Kind::Album, i + 3, SONGS[i].2, SONGS[i].1);
    Home {
        greeting: String::new(),
        chips: ["Music", "Podcasts", "Audiobooks"].map(|c| Chip { id: c.into(), label: c.into() }).into(),
        sections: vec![
            Section { title: "Made for you".into(), cards: mixes.iter().enumerate().map(mix).collect(), ..Default::default() },
            Section { title: "Popular albums".into(), cards: (0..10).map(album).collect(), ..Default::default() },
            Section { title: "Artists you like".into(), cards: (0..8).map(|i| a_card(Kind::Artist, i + 5, SONGS[i].1, "")).collect(), ..Default::default() },
        ],
    }
}

fn library() -> Vec<LibraryItem> {
    let rows: [(Kind, &str, &str); 12] = [
        (Kind::Playlist, "Evening Walk", "Sam"),
        (Kind::Folder, "For the Road", ""),
        (Kind::Album, "Tide Tables", "Harbour Lights"),
        (Kind::Playlist, "Для кухни", "Sam"),
        (Kind::Artist, "Juno Park", ""),
        (Kind::Playlist, "Focus, Please", "Spotify"),
        (Kind::Show, "The Quiet Hour", "Rosa Lind"),
        (Kind::Album, "Low Orbit", "Satellite Choir"),
        (Kind::Playlist, "Old Tapes and Other Things With a Long Name", "Sam"),
        (Kind::Artist, "Мавка", ""),
        (Kind::Album, "Small Hours", "Juno Park"),
        (Kind::Playlist, "Rain", "Sam"),
    ];
    rows.iter()
        .enumerate()
        .map(|(i, (kind, title, by))| LibraryItem { card: a_card(*kind, i, title, by), pinned: i < 2, added_at: format!("2026-01-{:02}", 28 - i), ..Default::default() })
        .collect()
}

fn recents() -> Vec<Recent> {
    let (year, month, day) = crate::system::today();
    let row = |i: usize| {
        let track = song(i);
        let card = match i % 3 {
            0 => Card { kind: Kind::Track, uri: track.uri.clone(), title: track.title.clone(), subtitle: track.artist_names.clone(), art: track.art.clone(), track: Some(Box::new(track)), ..Default::default() },
            1 => a_card(Kind::Playlist, i, "Evening Walk", "Sam"),
            _ => a_card(Kind::Album, i, SONGS[i].2, SONGS[i].1),
        };
        Recent { card, day: Some(if i < 4 { Day { year, month, day } } else { Day { year: 2026, month: 3, day: 14 } }) }
    };
    (0..12).map(row).collect()
}

fn lyrics() -> Lyrics {
    let lines = ["The harbour keeps its lanterns low", "And every boat has gone to sleep", "I count the steps I used to know", "", "It is a long way down to water", "A long way down, and dark, and deep", "But I can hear it getting closer", "The kind of promise that you keep", "So leave a window open for me", "I will be home before the tide"];
    let line = |(i, text): (usize, &&str)| {
        let start = i as u64 * 4_000;
        let words: Vec<&str> = text.split_inclusive(' ').collect();
        let one = 3_600 / words.len().max(1) as u64;
        Line { start_ms: start, text: (*text).into(), words: words.iter().enumerate().map(|(n, w)| Word { start_ms: start + n as u64 * one, end_ms: start + (n as u64 + 1) * one, text: (*w).into() }).collect() }
    };
    Lyrics { lines: lines.iter().enumerate().map(line).collect(), timing: Timing::Words, provider: "Made up for this picture".into(), right_to_left: false }
}

fn artist() -> Artist {
    let release = |i: usize| Release { kind: [AlbumType::Album, AlbumType::Single, AlbumType::Ep][i % 3], year: Some(2026 - i as u32), card: a_card(Kind::Album, i, SONGS[i].2, &format!("{}", 2026 - i)) };
    Artist {
        uri: "spotify:artist:00".into(),
        name: "Harbour Lights".into(),
        biography: "Three friends from a small port who record at night, when the ferries have stopped. Their songs are slow and warm, and the sea is somewhere in all of them. The second album was made in a boathouse with one microphone.".into(),
        avatar: art(0),
        header: art(20),
        gallery: (20..25).map(art).collect(),
        monthly_listeners: 1_204_377,
        followers: 388_120,
        cities: vec![City { name: "Kyiv".into(), country: "UA".into(), listeners: 41_020 }, City { name: "Porto".into(), country: "PT".into(), listeners: 22_731 }],
        links: vec![Link { name: "Wikipedia".into(), url: "https://example.org".into() }],
        popular: (0..5).map(song).collect(),
        releases: (0..10).map(release).collect(),
        featuring: (0..5).map(|i| a_card(Kind::Playlist, i + 2, "Quiet Evenings", "Spotify")).collect(),
        ..Default::default()
    }
}

fn state(status: SoloistStatus) -> PlayerState {
    PlayerState {
        now_playing: Some(song(0)),
        playing: true,
        position_ms: 18_100,
        position_at: Instant::now(),
        duration_ms: song(0).duration_ms,
        volume: 0.55,
        context_label: "Evening Walk".into(),
        context_uri: "spotify:playlist:0".into(),
        upcoming: Arc::new((1..12).map(|i| Upcoming { by_hand: i < 3, track: song(i) }).collect()),
        format_label: "Spotify Soloist".into(),
        soloist: SoloistInfo { status, version: "1.0".into(), days_left: Some(61), ..Default::default() },
        ..Default::default()
    }
}

/// A program that is signed in, with a library and a song that plays.
fn full(language: Language) -> Model {
    let mut m = Model::quiet(Settings::default());
    m.settings.language = Some(language);
    m.signed_in = true;
    m.account = Some(Account { username: "sam".into(), name: "Sam".into(), ..Default::default() });
    m.plan = Some(Plan::Premium);
    m.library = Load::Ready(Arc::new(library()));
    m.recents = Some(Arc::new(recents()));
    m.state = Arc::new(state(SoloistStatus::Ready));
    m.put_song_facts(lyrics(), artist());
    for i in [0, 2, 3, 7] {
        m.put_saved(&song(i).uri, true);
    }
    m.put_page(Route::Home, Load::Ready(Content::Home(Arc::new(home()))));
    m
}

type Change = fn(&mut Ui, &mut Model);

fn show(m: &mut Model, route: Route, content: Content) {
    m.put_page(route.clone(), Load::Ready(content));
    m.route = route;
}

fn playlist(m: &mut Model) {
    let list = Playlist { uri: "spotify:playlist:0".into(), name: "Evening Walk".into(), description: "Slow songs for the way home. Put on when the street lamps come on.".into(), owner: "Sam".into(), owner_username: "sam".into(), art: art(0), tracks: songs(0, 14), ..Default::default() };
    show(m, Route::Playlist("spotify:playlist:0".into()), Content::Playlist(Arc::new(list)));
}

fn search(m: &mut Model) {
    let cards = |kind, name: &str| Page { items: (0..7).map(|i| a_card(kind, i + 2, SONGS[i].2, name)).collect(), total: 7, next: None };
    let track = |i: usize| Card { kind: Kind::Track, track: Some(Box::new(song(i))), ..Default::default() };
    let groups = vec![(SearchKind::Tracks, Page { items: (0..8).map(track).collect(), total: 8, next: None }), (SearchKind::Albums, cards(Kind::Album, "Harbour Lights")), (SearchKind::Artists, cards(Kind::Artist, ""))];
    m.search.results = Load::Ready(Arc::new(SearchResults { best: vec![a_card(Kind::Artist, 0, "Harbour Lights", "")], groups, ..Default::default() }));
    (m.search.text, m.search.term) = ("harbour".into(), "harbour".into());
    m.route = Route::Search;
}

/// The list below the search field, while somebody writes.
fn typing(ui: &mut Ui, m: &mut Model) {
    let own = |i: usize| Card { kind: Kind::Track, uri: song(i).uri, title: song(i).title, subtitle: song(i).artist_names, art: art(i), track: Some(Box::new(song(i))), ..Default::default() };
    m.search.list = vec![a_card(Kind::Artist, 0, "Harbour Lights", ""), own(1), a_card(Kind::Playlist, 1, "Harbour 2026", "neonoir"), own(3), own(4), a_card(Kind::Playlist, 5, "вайб 2017", "Mira"), a_card(Kind::Album, 6, "Harbour", "Vera Lund"), own(5), own(6), own(7)];
    m.search.text = "harbour".into();
    ui.enter_field(shell::search_id(), "harbour");
}

const SCREENS: &[(&str, Change)] = &[
    ("start-language", |_, m| {
        m.settings.language = None;
        m.signed_in = false;
    }),
    ("start-sign-in", |_, m| m.signed_in = false),
    ("start-code", |ui, m| {
        m.signed_in = false;
        if let Ok(code) = serde_json::from_str(r#"{"device_code":"x","user_code":"WXYZ-1234","verification_uri":"https://example.org","expires_in":300}"#) {
            m.sign_in = SignIn::Code(code, ui.now);
        }
    }),
    ("home", |_, _| ()),
    ("home-below", |ui, m| {
        let id = crate::parts::page_id(&m.route);
        ui.scroll_to(id, 620., true);
    }),
    ("home-waiting", |_, m| m.put_page(Route::Home, Load::Waiting)),
    ("home-failed", |_, m| m.put_page(Route::Home, Load::Failed)),
    ("soloist-program", |_, m| m.state = Arc::new(PlayerState { soloist: SoloistInfo { status: SoloistStatus::NoProgram, ..Default::default() }, ..Default::default() })),
    ("soloist-key", |_, m| {
        m.state = Arc::new(PlayerState { soloist: SoloistInfo { status: SoloistStatus::NoKey, ..Default::default() }, ..Default::default() });
        m.key_wrong = true;
    }),
    ("soloist-loading", |_, m| {
        m.state = Arc::new(PlayerState { soloist: SoloistInfo { status: SoloistStatus::NoProgram, ..Default::default() }, ..Default::default() });
        m.install = Install::Running(0.4);
    }),
    ("soloist-free", |_, m| m.plan = Some(Plan::Free)),
    ("playlist", |_, m| playlist(m)),
    ("playlist-empty", |_, m| show(m, Route::Playlist("spotify:playlist:9".into()), Content::Playlist(Arc::new(Playlist { name: "Rain".into(), ..Default::default() })))),
    ("album", |_, m| {
        let al = Album { uri: "spotify:album:2".into(), name: "Tide Tables".into(), artists: song(0).artists, art: art(0), year: Some(2026), date: "2026-03-06".into(), copyright: vec!["© 2026 Nobody".into()], tracks: songs(0, 9), ..Default::default() };
        show(m, Route::Album(al.uri.clone()), Content::Album(Arc::new(al)));
    }),
    ("liked", |_, m| show(m, Route::Liked, Content::Playlist(Arc::new(Playlist { uri: LIKED_SONGS.into(), tracks: songs(0, 14), ..Default::default() })))),
    ("artist", |_, m| show(m, Route::Artist("spotify:artist:00".into()), Content::Artist(Arc::new(artist())))),
    ("library", |_, m| m.route = Route::Library),
    ("library-list", |_, m| {
        m.route = Route::Library;
        m.settings.library_as_list = true;
    }),
    ("folder", |_, m| show(m, Route::Folder("spotify:user:me:folder:1".into()), Content::Folder(Arc::new(library()[2..7].to_vec())))),
    ("search", |_, m| search(m)),
    ("search-typing", |ui, m| typing(ui, m)),
    ("search-start", |_, m| m.route = Route::Search),
    ("browse", |_, m| {
        let genre = |(i, name): (usize, &&str)| Card { kind: Kind::Genre, title: (*name).into(), color: Some([0xe13300, 0x1e3264, 0x8d67ab, 0x148a08, 0xe8115b][i % 5]), ..Default::default() };
        let cards = ["Pop", "Jazz", "Українська музика", "Sleep", "Rock", "Classical", "Focus", "Metal"].iter().enumerate().map(genre).collect();
        show(m, Route::Browse, Content::Browse(Arc::new(vec![Section { cards, ..Default::default() }])));
    }),
    ("recents", |_, m| show(m, Route::Recents, Content::Recents(Arc::new(Page { items: recents(), total: 12, next: None })))),
    ("show", |_, m| {
        let show_ = Show { uri: "spotify:show:6".into(), name: "The Quiet Hour".into(), by: "Rosa Lind".into(), description: "Talks about small things, late in the evening.".into(), art: art(6), ..Default::default() };
        let one = |i: usize| Episode { track: Track { uri: format!("spotify:episode:{i}"), title: format!("{}. On keeping a window open", 12 - i), duration_ms: 2_400_000 + i as u64 * 60_000, art: art(6), playable: true, ..Default::default() }, description: "Rosa talks with a lighthouse keeper about nights, radio and the sound of rain on a tin roof.".into(), date: format!("2026-1{}-04", i % 3), video: false };
        show(m, Route::Show(show_.uri.clone()), Content::Show(Arc::new(ShowPage { show: show_, episodes: (0..8).map(one).collect(), next: None })));
    }),
    ("profile", |_, m| m.route = Route::Profile),
    ("dj", |_, m| m.has_dj = true),
    ("person", |_, m| {
        let own = |i: usize| Card { kind: Kind::Playlist, uri: format!("spotify:playlist:x{i}"), title: ["Rain", "Old Tapes", "Morning"][i % 3].into(), subtitle: "Mira".into(), art: art(i), ..Default::default() };
        let p = Profile { uri: "spotify:user:mira".into(), name: "Mira".into(), followers: 1204, can_follow: true, bio: "Collects songs about weather.".into(), playlists: (0..5).map(own).collect(), ..Default::default() };
        show(m, Route::User(p.uri.clone()), Content::Person(Arc::new(p)));
    }),
    ("local-empty", |_, m| m.route = Route::Local),
    ("local", |_, m| {
        m.route = Route::Local;
        m.settings.folders = vec!["C:\\Music".into()];
        (m.local, m.local_ready) = (Arc::new(songs(0, 12).items), true);
    }),
    ("settings", |_, m| m.route = Route::Settings),
    ("settings-below", |ui, m| {
        m.route = Route::Settings;
        ui.scroll_to(crate::parts::page_id(&Route::Settings), 900., true);
    }),
    ("queue", |_, m| {
        playlist(m);
        m.panel = Some(Panel::Queue);
    }),
    ("lyrics", |_, m| m.panel = Some(Panel::Lyrics)),
    ("details", |_, m| m.panel = Some(Panel::Details)),
    ("expanded", |_, m| m.expanded = true),
    ("details-film", |ui, m| {
        film(ui, m);
        m.panel = Some(Panel::Details);
    }),
    ("expanded-film", |ui, m| {
        film(ui, m);
        m.expanded = true;
    }),
    ("mini", |_, m| m.mini = true),
    ("menu-song", |ui, m| {
        playlist(m);
        open_menu_at(ui, m, Item::Song { track: song(1), playlist: Some("spotify:playlist:0".into()), index: 1 }, (640., 330.));
        if let Some(open) = &mut m.menu {
            open.sub = Some("playlists");
        }
    }),
    ("menu-account", |ui, m| open_menu_at(ui, m, Item::Account, (ui.width - 370., 57.))),
    ("menu-devices", |ui, m| {
        m.outputs = vec![("a".into(), "Speakers".into()), ("b".into(), "Headphones".into())];
        open_menu_at(ui, m, Item::Devices, (ui.width - 200., ui.height - 108.));
    }),
    ("dialog", |_, m| m.dialog = Some(Dialog::Edit { uri: String::new(), name: "Evening Walk".into(), description: String::new() })),
    ("dialog-remove", |_, m| m.dialog = Some(Dialog::Remove { uri: String::new(), name: "Evening Walk".into(), folder: false })),
    ("dialog-credits", |_, m| {
        let person = |group: &str, name: &str, role: &str| Credit { group: group.into(), name: name.into(), role: role.into(), ..Default::default() };
        let credits = Credits { people: vec![person("Artist", "Harbour Lights", "Main Artist"), person("Composition", "Ines Moreau", "Composer")], sources: vec!["Nobody Records".into()] };
        m.dialog = Some(Dialog::Credits(Load::Ready(Arc::new(credits)), "Long Way Down to Water".into()));
    }),
];

/// Some frames, until everything that glides has arrived.
fn draw(ui: &mut Ui, language: Language, change: Change, size: (f32, f32), scale: f32) {
    set_language(language);
    let mut m = full(language);
    let mut now = Instant::now();
    ui.now = now;
    (ui.width, ui.height) = size;
    ui.leave_field();
    for route in [Route::Home, Route::Settings] {
        ui.scroll_to(crate::parts::page_id(&route), 0., true);
    }
    let logo = Image::decode(include_bytes!("../../emblem/motter.png"), 256, true).map(|i| (ui.paint.add_texture(i.clone()), (i.width, i.height)));
    for frame in 0..6 {
        ui.begin(size, scale, now);
        if frame == 1 {
            change(ui, &mut m);
        }
        shell::draw(ui, &mut m, logo);
        for (url, px) in std::mem::take(&mut ui.pictures.wanted) {
            let n = url.strip_prefix("demo:").and_then(|n| n.parse().ok());
            ui.provide(url, px, n.map(|n| cover(n, px)));
        }
        ui.end();
        now += Duration::from_millis(400);
    }
}

#[cfg(feature = "pictures")]
pub fn draw_all() {
    let only: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("--")).collect();
    let mut gpu = gpu::Gpu::for_pictures().expect("no graphics");
    gpu.background = theme().background;
    std::fs::create_dir_all("shots").expect("shots");
    // Reading the fonts takes longest, so all screens share them.
    let mut ui = Ui::default();
    for (size, prefix) in [((1340., 844.), ""), ((760., 540.), "small-")] {
        for (name, change) in SCREENS {
            let file = format!("{prefix}{name}");
            if !only.is_empty() && !only.contains(&file) {
                continue;
            }
            let size = if *name == "mini" { (360., 150.) } else { size };
            draw(&mut ui, Language::English, *change, size, 1.);
            if let Some(p) = gpu.picture(&mut ui.paint, size.0 as u32, size.1 as u32) {
                let _ = image::save_buffer(format!("shots/{file}.png"), &p.rgba, p.width, p.height, image::ExtendedColorType::Rgba8);
            }
        }
    }
}

/// Scrolls long pages in a real window by itself and prints how evenly the frames came.
#[cfg(feature = "pictures")]
pub fn measure() {
    struct Test {
        m: Model,
        part: usize,
        since: Option<Instant>,
        last: Option<Instant>,
        turned: Instant,
        gaps: Vec<f32>,
        builds: Vec<f32>,
        down: bool,
    }
    const PARTS: [&str; 5] = ["home", "playlist of 2000", "library of 400", "playing, nobody touches it", "large player with lyrics"];
    impl Test {
        fn enter(&mut self) {
            let m = &mut self.m;
            match self.part {
                0 => m.route = Route::Home,
                1 => {
                    let list = Playlist { uri: "spotify:playlist:0".into(), name: "Long".into(), owner: "Sam".into(), owner_username: "sam".into(), art: art(0), tracks: songs(0, 2000), ..Default::default() };
                    show(m, Route::Playlist("spotify:playlist:0".into()), Content::Playlist(Arc::new(list)));
                }
                2 => m.route = Route::Library,
                3 => m.route = Route::Home,
                _ => m.expanded = true,
            }
        }
        fn report(&mut self, focused: bool) {
            let line = |v: &mut Vec<f32>| {
                v.sort_by(f32::total_cmp);
                let at = |p: f32| v.get(((v.len() as f32 * p) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.);
                (at(0.5), at(0.95), at(1.))
            };
            let slow = self.gaps.iter().filter(|g| **g > 25.).count();
            let (g, b) = (line(&mut self.gaps), line(&mut self.builds));
            println!("{:28} frames {:4}  gap ms {:5.1} {:5.1} {:6.1}  over 25 ms {:3}  build ms {:5.2} {:5.2} {:6.2}  focused {focused}", PARTS[self.part], self.gaps.len(), g.0, g.1, g.2, slow, b.0, b.1, b.2);
            self.gaps.clear();
            self.builds.clear();
        }
    }
    impl window::App for Test {
        fn frame(&mut self, ui: &mut Ui) {
            let begin = Instant::now();
            // As if the listener used it, also when another window is in front.
            ui.event(Event::PointerMoved(ui.width - 60., ui.height / 2.));
            if self.since.is_none() {
                self.enter();
                (self.since, self.last) = (Some(begin), None);
            }
            if let Some(last) = self.last.replace(begin) {
                self.gaps.push((begin - last).as_secs_f32() * 1000.);
            }
            // One notch of the wheel, eight times a second.
            if self.part < 3 && begin - self.turned > Duration::from_millis(125) {
                self.turned = begin;
                let id = crate::parts::page_id(&self.m.route);
                if ui.scroll_at(id) + 10. > ui.scroll_most(id) || ui.scroll_at(id) < 10. {
                    self.down = ui.scroll_at(id) < 10.;
                }
                ui.scroll_by(id, if self.down { 300. } else { -300. });
            }
            shell::draw(ui, &mut self.m, None);
            self.builds.push(begin.elapsed().as_secs_f32() * 1000.);
            for (url, px) in std::mem::take(&mut ui.pictures.wanted) {
                let n = url.strip_prefix("demo:").and_then(|n| n.parse().ok());
                ui.provide(url, px, n.map(|n| cover(n, px)));
            }
            if self.part < 3 {
                ui.repaint_in(Duration::from_millis(1));
            }
            if self.since.is_some_and(|s| s.elapsed() > Duration::from_secs(4)) {
                self.report(ui.window_focused);
                self.since = None;
                self.part += 1;
                if self.part == PARTS.len() {
                    self.part = 0;
                    ui.commands.push(WindowCommand::Quit);
                }
                ui.repaint();
            }
        }
    }
    let mut m = full(Language::Russian);
    set_language(Language::Russian);
    let many = (0..400).map(|i| LibraryItem { card: a_card([Kind::Playlist, Kind::Album, Kind::Artist][i % 3], i, SONGS[i % 14].2, SONGS[i % 14].1), added_at: format!("2026-01-{:02}", 1 + i % 28), ..Default::default() }).collect();
    m.library = Load::Ready(Arc::new(many));
    let now = Instant::now();
    let test = Test { m, part: 0, since: None, last: None, turned: now, gaps: Vec::new(), builds: Vec::new(), down: true };
    if let Err(e) = window::run(shell::options(&Settings::default()), move |_| Box::new(test)) {
        println!("{e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_button_opens_the_menu_of_the_song_that_plays() {
        let _turn = crate::texts::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = full(Language::Russian);
        let mut ui = Ui::default();
        let mut now = Instant::now();
        let mut frame = |m: &mut Model, events: &[Event]| {
            for e in events {
                ui.event(e.clone());
            }
            now += Duration::from_millis(16);
            ui.begin((1340., 844.), 1., now);
            shell::draw(&mut ui, m, None);
            ui.end();
        };
        let right = |x: f32, y: f32| [Event::PointerMoved(x, y), Event::Press(Button::Right), Event::Release(Button::Right)];
        frame(&mut m, &[]);
        // The cover, the title, the artist and the heart.
        for (x, y) in [(50., 790.), (150., 783.), (140., 804.), (302., 792.)] {
            frame(&mut m, &right(x, y));
            assert!(matches!(m.menu.as_ref().map(|o| &o.item), Some(Item::Song { .. })), "{x} {y}");
            frame(&mut m, &[]);
            frame(&mut m, &right(x, y));
            assert!(m.menu.is_none(), "the second press closes it");
            frame(&mut m, &[]);
        }
        frame(&mut m, &right(670., 776.));
        assert!(m.menu.is_none(), "not on the pause button");
    }

    #[test]
    fn the_list_below_the_search_field() {
        let _turn = crate::texts::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = full(Language::Russian);
        let mut ui = Ui::default();
        let mut now = Instant::now();
        let mut frame = |m: &mut Model, events: &[Event], write: bool| {
            for e in events {
                ui.event(e.clone());
            }
            now += Duration::from_millis(16);
            ui.begin((1340., 844.), 1., now);
            if write {
                typing(&mut ui, m);
            }
            shell::draw(&mut ui, m, None);
            ui.end();
        };
        let key = |key| Event::Key(KeyPress { key, text: None, command: false, shift: false, alt: false, again: false });
        frame(&mut m, &[], true);
        frame(&mut m, &[], false);
        assert!(m.search.open && m.route == Route::Home, "writing leaves the page alone");
        let list = m.search.place;
        // The heart of the first song: the list stays.
        let (x, y) = (list.right() - 31., list.y + 8. + 56. * 2.5);
        frame(&mut m, &[Event::PointerMoved(x, y)], false);
        let before = m.is_saved(&song(1).uri);
        frame(&mut m, &[Event::Press(Button::Left)], false);
        frame(&mut m, &[Event::Release(Button::Left)], false);
        frame(&mut m, &[], false);
        assert!(m.search.open && m.is_saved(&song(1).uri) != before);
        // The right button on a playlist of somebody.
        let y = list.y + 8. + 56. * 3.5;
        frame(&mut m, &[Event::PointerMoved(list.x + 150., y), Event::Press(Button::Right), Event::Release(Button::Right)], false);
        assert!(matches!(m.menu.as_ref().map(|o| &o.item), Some(Item::Card(c)) if c.title == "Harbour 2026"));
        m.menu = None;
        frame(&mut m, &[], false);
        // A click opens it and closes the list.
        frame(&mut m, &[Event::Press(Button::Left)], false);
        frame(&mut m, &[Event::Release(Button::Left)], false);
        frame(&mut m, &[], false);
        assert!(!m.search.open && m.route == Route::Playlist("spotify:playlist:1".into()));
        // The arrows and Enter: first the row for all results, then the artist.
        frame(&mut m, &[], true);
        frame(&mut m, &[key(Key::Down)], false);
        frame(&mut m, &[key(Key::Down)], false);
        assert_eq!(m.search.chosen, Some(1));
        frame(&mut m, &[key(Key::Enter)], false);
        assert_eq!(m.route, Route::Artist("spotify:artist:0".into()));
        // Enter alone opens the page of the search, also for the same word again.
        for _ in 0..2 {
            frame(&mut m, &[], true);
            frame(&mut m, &[key(Key::Enter)], false);
            assert!(m.route == Route::Search && !m.search.open);
            m.go(Route::Home);
        }
        // A click elsewhere closes the list.
        frame(&mut m, &[], true);
        frame(&mut m, &[Event::PointerMoved(1100., 700.)], false);
        frame(&mut m, &[Event::Press(Button::Left)], false);
        frame(&mut m, &[Event::Release(Button::Left)], false);
        assert!(!m.search.open);
    }

    #[test]
    fn every_screen_can_be_drawn() {
        let _turn = crate::texts::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut ui = Ui::default();
        for (_, change) in SCREENS {
            for (language, size, scale) in [(Language::Ukrainian, (760., 540.), 1.), (Language::German, (1920., 1080.), 1.5)] {
                draw(&mut ui, language, *change, size, scale);
            }
        }
        set_language(Language::English);
    }
}
