//! Menus and small windows above the page.

use crate::model::*;
use crate::pages::order_text;
use crate::parts::*;
use crate::settings::{Order, SongOrder};
use crate::shell::set_mini;
use crate::texts::{self, t, T};
use motter_core::catalog::*;
use motter_core::spelling::Wanted;
use motter_player_engine::ab_repeat::AbAction;
use motter_player_engine::engine::PlayerCommand;
use motter_player_engine::queue::RepeatMode;
use motter_ui::*;
use std::time::Duration;

type Action = Box<dyn FnOnce(&mut Model, &mut Ui)>;

enum Entry {
    Line,
    Title(String),
    Row { icon: Option<Icon>, text: String, danger: bool, on: bool, action: Action },
    /// Opens a second list.
    More { icon: Icon, text: String, name: &'static str },
}

fn row(icon: Icon, text: T, action: impl FnOnce(&mut Model, &mut Ui) + 'static) -> Entry {
    Entry::Row { icon: Some(icon), text: t(text).into(), danger: false, on: false, action: Box::new(action) }
}

fn danger(icon: Icon, text: T, action: impl FnOnce(&mut Model, &mut Ui) + 'static) -> Entry {
    Entry::Row { icon: Some(icon), text: t(text).into(), danger: true, on: false, action: Box::new(action) }
}

fn choice(text: impl Into<String>, on: bool, action: impl FnOnce(&mut Model, &mut Ui) + 'static) -> Entry {
    Entry::Row { icon: on.then_some(Icon::Check), text: text.into(), danger: false, on, action: Box::new(action) }
}

fn share(uri: &str) -> Option<Entry> {
    let link = link_from_uri(uri)?;
    Some(row(Icon::Share, T::CopyLink, move |m, ui| {
        ui.copy(&link);
        m.say(t(T::Copied));
    }))
}

fn song_menu(m: &mut Model, track: &Track, playlist: Option<&String>, index: usize) -> Vec<Entry> {
    let mut out = Vec::new();
    let own = || track.clone();
    let song = own();
    out.push(row(Icon::Play, T::Play, move |m, _| m.play_songs(song.title.clone(), song.uri.clone(), vec![song], 0)));
    let song = own();
    out.push(row(Icon::PlayNext, T::PlayNext, move |m, _| {
        m.send(PlayerCommand::PlayNext(song));
        m.say(t(T::AddedToQueue));
    }));
    out.push(Entry::Line);
    let online = track.uri.starts_with("spotify:") && m.signed_in;
    if online {
        out.push(Entry::More { icon: Icon::Plus, text: t(T::AddToPlaylist).into(), name: "playlists" });
        let liked = m.is_saved(&track.uri) == Some(true);
        let uri = track.uri.clone();
        let text = if liked { T::RemoveFromLiked } else { T::AddToLiked };
        out.push(Entry::Row { icon: Some(if liked { Icon::Heart } else { Icon::HeartLine }), text: t(text).into(), danger: false, on: liked, action: Box::new(move |m, _| m.set_saved(&uri, !liked)) });
    }
    let song = own();
    out.push(row(Icon::AddToQueue, T::AddToQueue, move |m, _| {
        m.send(PlayerCommand::AddToQueue(song));
        m.say(t(T::AddedToQueue));
    }));
    out.push(Entry::Line);
    out.push(Entry::More { icon: Icon::Clock, text: t(T::SleepTimer).into(), name: "sleep" });
    if online {
        out.push(Entry::Line);
        let song = own();
        out.push(row(Icon::Note, T::GoToRadio, move |m, _| m.play_radio(&song)));
        if let Some(artist) = track.artists.iter().find(|a| !a.uri.is_empty()).cloned() {
            out.push(row(Icon::Person, T::GoToArtist, move |m, _| m.open(&artist.uri)));
        }
        if let Some(album) = track.album.clone().filter(|a| !a.uri.is_empty()) {
            let text = if album.uri.contains(":show:") { T::GoToShow } else { T::GoToAlbum };
            out.push(row(Icon::Layers, text, move |m, _| m.open(&album.uri)));
        }
        if track.uri.contains(":track:") {
            let song = own();
            out.push(row(Icon::Info, T::Credits, move |m, _| m.show_credits(&song)));
        }
    }
    if let Some(playlist) = playlist {
        out.push(Entry::Line);
        let count = match m.page() {
            Load::Ready(Content::Playlist(p)) => p.tracks.items.len(),
            _ => 0,
        };
        // Numbers of places only mean something in the own order.
        if m.settings.song_order == SongOrder::Own && m.song_text.is_empty() {
            for (icon, text, to, can) in [
                (Icon::Up, T::MoveUp, index.saturating_sub(1), index > 0),
                (Icon::Down, T::MoveDown, index + 2, index + 1 < count),
                (Icon::ToTop, T::MoveToTop, 0, index > 1),
                (Icon::ToBottom, T::MoveToBottom, count, index + 2 < count),
            ] {
                if can {
                    let playlist = playlist.clone();
                    out.push(row(icon, text, move |m, _| m.move_song(playlist, index, to)));
                }
            }
        }
        let (playlist, uid) = (playlist.clone(), track.uid.clone());
        out.push(danger(Icon::Trash, T::RemoveFromPlaylist, move |m, _| m.remove_from_playlist(playlist, uid)));
    }
    if let Some(entry) = share(&track.uri) {
        out.push(Entry::Line);
        out.push(entry);
    }
    out
}

fn card_menu(m: &mut Model, c: &Card) -> Vec<Entry> {
    let mut out = Vec::new();
    let own = || c.clone();
    let item = m.library.ready().and_then(|l| l.iter().find(|i| i.card.uri == c.uri).cloned());
    let folder = c.kind == Kind::Folder;
    if !folder && !matches!(c.kind, Kind::User | Kind::Genre) {
        let card = own();
        out.push(row(Icon::Play, T::Play, move |m, _| m.play_uri(card.uri, card.title)));
    }
    let card = own();
    if m.route.uri() != Some(&c.uri) {
        out.push(row(Icon::Outside, T::Open, move |m, _| m.open_card(&card)));
    }
    if let Some(item) = &item {
        let (uri, pinned) = (c.uri.clone(), item.pinned);
        out.push(row(Icon::Pin, if pinned { T::Unpin } else { T::Pin }, move |m, _| m.pin(uri, !pinned)));
    }
    let page = match m.page() {
        Load::Ready(Content::Playlist(p)) if p.uri == c.uri => Some(p),
        _ => None,
    };
    let name = m.account.as_ref().map(|a| a.name.clone()).unwrap_or_default();
    let mine = page.as_ref().map_or(c.kind == Kind::Playlist && !name.is_empty() && c.subtitle.contains(&name), |p| m.is_own(p));
    out.push(Entry::Line);
    match c.kind {
        Kind::Folder => {
            let (card, gone) = (own(), own());
            out.push(row(Icon::Edit, T::Rename, move |m, _| m.dialog = Some(Dialog::RenameFolder { uri: card.uri, name: card.title })));
            out.push(danger(Icon::Trash, T::Delete, move |m, _| m.dialog = Some(Dialog::Remove { uri: gone.uri, name: gone.title, folder: true })));
        }
        Kind::Playlist if mine => {
            if let Some(p) = page {
                out.push(row(Icon::Edit, T::EditDetails, move |m, _| m.dialog = Some(Dialog::Edit { uri: p.uri.clone(), name: p.name.clone(), description: p.description.clone() })));
            }
            out.push(Entry::More { icon: Icon::Folder, text: t(T::MoveToFolder).into(), name: "folders" });
            let gone = own();
            out.push(danger(Icon::Trash, T::Delete, move |m, _| m.dialog = Some(Dialog::Remove { uri: gone.uri, name: gone.title, folder: false })));
        }
        Kind::LikedSongs | Kind::YourEpisodes | Kind::Genre | Kind::Other | Kind::Author => {}
        _ => {
            let saved = m.is_saved(&c.uri).unwrap_or(item.is_some());
            let uri = c.uri.clone();
            let text = match (c.kind == Kind::Artist || c.kind == Kind::Show, saved) {
                (true, true) => T::Unfollow,
                (true, false) => T::Follow,
                (false, true) => T::RemoveFromLibrary,
                (false, false) => T::AddToLibrary,
            };
            out.push(row(if saved { Icon::Close } else { Icon::Plus }, text, move |m, _| m.set_saved(&uri, !saved)));
            if c.kind == Kind::Playlist && item.is_some() {
                out.push(Entry::More { icon: Icon::Folder, text: t(T::MoveToFolder).into(), name: "folders" });
            }
        }
    }
    if let Some(entry) = share(&c.uri) {
        out.push(Entry::Line);
        out.push(entry);
    }
    out
}

fn sleep_menu(m: &Model) -> Vec<Entry> {
    let mut out: Vec<Entry> = [5, 10, 15, 30, 45, 60].map(|n| choice(texts::minutes(n), false, move |m, _| m.sleep(Some(n), false))).into();
    out.push(choice(t(T::EndOfTrack), m.state.sleep_after_track, |m, _| m.sleep(None, true)));
    if m.state.sleep_until.is_some() || m.state.sleep_after_track {
        out.push(Entry::Line);
        out.push(row(Icon::Close, T::TurnOff, |m, _| m.sleep(None, false)));
    }
    out
}

fn entries(ui: &Ui, m: &mut Model, item: &Item) -> Vec<Entry> {
    match item {
        Item::Song { track, playlist, index } => song_menu(m, track, playlist.as_ref(), *index),
        Item::Card(c) => card_menu(m, c),
        Item::Account => {
            let mut out = Vec::new();
            if m.signed_in {
                out.push(row(Icon::Person, T::Profile, |m, _| m.go(Route::Profile)));
                out.push(row(Icon::Clock, T::Recents, |m, _| m.go(Route::Recents)));
            }
            out.push(row(Icon::Gear, T::Settings, |m, _| m.go(Route::Settings)));
            if m.signed_in {
                out.push(row(Icon::Close, T::SignOut, |m, _| m.dialog = Some(Dialog::SignOut)));
            } else {
                out.push(row(Icon::Person, T::SignIn, |m, _| m.without_account = false));
            }
            out
        }
        Item::LibrarySort => [Order::Recent, Order::Added, Order::Name, Order::Creator, Order::Own]
            .map(|o| {
                choice(order_text(o), m.settings.order == o, move |m, _| {
                    m.settings.order = o;
                    m.settings.save_soon();
                })
            })
            .into(),
        Item::SongSort => [(SongOrder::Own, T::CustomOrder), (SongOrder::Title, T::Title), (SongOrder::Artist, T::Artist), (SongOrder::Album, T::Album), (SongOrder::Added, T::Added), (SongOrder::Length, T::Time)]
            .map(|(o, name)| {
                choice(t(name), m.settings.song_order == o, move |m, _| {
                    m.settings.song_order = o;
                    m.settings.save_soon();
                })
            })
            .into(),
        Item::New => vec![
            row(Icon::Note, T::NewPlaylist, |m, _| m.dialog = Some(Dialog::NewPlaylist { name: String::new(), songs: Vec::new() })),
            row(Icon::Folder, T::NewFolder, |m, _| m.dialog = Some(Dialog::NewFolder { name: String::new() })),
        ],
        Item::Sleep => sleep_menu(m),
        Item::Devices => {
            let now = m.settings.output.clone();
            let mut out = Vec::new();
            if let Some(state) = m.connect.as_ref().map(|c| c.state()) {
                out.push(Entry::Title(t(T::Devices).into()));
                let devices: Vec<_> = state.devices.iter().filter(|d| d.can_take_over || d.active).collect();
                if devices.is_empty() {
                    out.push(Entry::Title(t(T::NoOtherDevices).into()));
                }
                for d in devices {
                    let (id, active) = (d.id.clone(), d.active);
                    let name = if d.here { t(T::ThisComputer).to_owned() } else { d.name.clone() };
                    out.push(choice(name, active, move |m, _| {
                        if let (Some(c), false) = (&m.connect, active) {
                            c.send(motter_core::connect::Command::Transfer(id));
                        }
                    }));
                }
                out.push(Entry::Line);
            }
            out.push(Entry::Title(t(T::Output).into()));
            out.push(choice(t(T::SystemOutput), now.is_none(), |m, _| m.set_output(None)));
            out.extend(m.outputs.iter().map(|(id, name)| {
                let own = id.clone();
                choice(name.clone(), now.as_ref() == Some(id), move |m, _| m.set_output(Some(own)))
            }));
            out
        }
        Item::More => {
            let mut out = Vec::new();
            for (panel, icon, name) in [(Panel::Queue, Icon::Queue, T::Queue), (Panel::Lyrics, Icon::Microphone, T::Lyrics), (Panel::Details, Icon::Details, T::Details)] {
                out.push(row(icon, name, move |m, _| m.panel = if m.panel == Some(panel) { None } else { Some(panel) }));
            }
            out.push(row(Icon::Devices, T::Devices, |m, ui| {
                m.find_outputs();
                let at = (ui.width - 10., ui.height - 108.);
                open_menu_at(ui, m, Item::Devices, at);
            }));
            out.push(row(Icon::Expand, T::Expand, |m, _| m.expanded = true));
            out.push(row(Icon::Shrink, T::MiniPlayer, |m, ui| set_mini(ui, m, true)));
            out.push(Entry::Line);
            out.push(Entry::More { icon: Icon::Clock, text: t(T::SleepTimer).into(), name: "sleep" });
            if m.state.ab_repeat_available && m.state.is_playing() {
                let generation = m.state.playback_generation;
                use motter_player_engine::ab_repeat::AbRepeat;
                let (text, action) = match m.state.ab_repeat {
                    AbRepeat::Off => (T::RepeatFromHere, AbAction::Step),
                    AbRepeat::From(_) => (T::RepeatToHere, AbAction::Step),
                    AbRepeat::Between(..) => (T::RepeatPartOff, AbAction::Clear),
                };
                out.push(row(Icon::Repeat, text, move |m, _| m.send(PlayerCommand::SetAbRepeat { generation, action })));
            }
            if let Some(track) = m.state.now_playing.clone() {
                let at = (ui.width - 10., ui.height - 108.);
                out.push(row(Icon::Note, T::ThisSong, move |m, ui| open_menu_at(ui, m, Item::Song { track, playlist: None, index: 0 }, at)));
            }
            out
        }
    }
}

fn sub_entries(m: &mut Model, item: &Item, name: &str, search: &str) -> Vec<Entry> {
    match (name, item) {
        ("sleep", _) => sleep_menu(m),
        ("playlists", Item::Song { track, .. }) => {
            let songs = vec![track.uri.clone()];
            let fresh = songs.clone();
            let mut out = vec![row(Icon::Plus, T::NewPlaylist, move |m, _| m.dialog = Some(Dialog::NewPlaylist { name: String::new(), songs: fresh }))];
            out.push(Entry::Line);
            let user = m.account.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            let search = Wanted::new(search);
            for i in m.library.ready().iter().flat_map(|l| l.iter()) {
                let c = &i.card;
                let own = c.kind == Kind::Playlist && (user.is_empty() || c.subtitle.is_empty() || c.subtitle.contains(&user));
                if own && search.is_in(&c.title) {
                    let (uri, songs) = (c.uri.clone(), songs.clone());
                    out.push(choice(c.title.clone(), false, move |m, _| m.add_to_playlist(uri, songs)));
                }
            }
            out
        }
        ("folders", Item::Card(c)) => {
            let uri = c.uri.clone();
            let mut out = vec![row(Icon::Library, T::NoFolder, move |m, _| m.move_to_folder(uri, None))];
            for i in m.library.ready().iter().flat_map(|l| l.iter()).filter(|i| i.card.kind == Kind::Folder) {
                let (uri, folder) = (c.uri.clone(), i.card.uri.clone());
                out.push(choice(i.card.title.clone(), false, move |m, _| m.move_to_folder(uri, Some(folder))));
            }
            out
        }
        _ => Vec::new(),
    }
}

const ROW_HIGH: f32 = 38.;

fn size(ui: &mut Ui, list: &[Entry], least: f32) -> (f32, f32) {
    let (mut w, mut h) = (least, 16.);
    for e in list {
        h += if matches!(e, Entry::Line) { 9. } else { ROW_HIGH };
        if let Entry::Row { text, .. } | Entry::More { text, .. } | Entry::Title(text) = e {
            w = w.max(ui.paint.measure(text, Font::regular(14.5)) + 86.);
        }
    }
    (w.min(340.), h)
}

struct Outcome {
    chosen: Option<Action>,
    /// The second list that the pointer asks for, and where its row is.
    sub: Option<(&'static str, f32)>,
    /// The pointer is on another row.
    elsewhere: bool,
}

fn list(ui: &mut Ui, id: Id, area: Rect, all: Vec<Entry>, open: Option<&'static str>) -> Outcome {
    let theme = ui.theme;
    ui.paint.shadow(area.moved(0., 8.), 12., 28., Color::BLACK.alpha(0.6));
    ui.paint.outline(area, 10., theme.menu, 1., theme.line);
    ui.blocker(id, area);
    let mut out = Outcome { chosen: None, sub: None, elsewhere: false };
    let inner = area.pad(0., 8.);
    let high: f32 = all.iter().map(|e| if matches!(e, Entry::Line) { 9. } else { ROW_HIGH }).sum();
    let at = ui.begin_scroll(id.with("scroll"), inner, Axis::Y);
    let mut y = inner.y - at;
    for (i, e) in all.into_iter().enumerate() {
        let row = rect(area.x + 6., y, area.w - 12., ROW_HIGH);
        match e {
            Entry::Line => {
                ui.paint.fill(rect(area.x + 20., y + 4., area.w - 40., 1.), 0., theme.line);
                y += 9.;
                continue;
            }
            Entry::Title(text) => {
                ui.paint.text(rect(area.x + 20., y, area.w - 30., ROW_HIGH), &text, Font::medium(13.), theme.second);
            }
            Entry::Row { icon, text, danger, on, action } => {
                let own = id.with(i);
                let r = ui.button(own, row);
                out.elsewhere |= r.hovered;
                if r.hovered || r.focused {
                    ui.paint.fill(row, 7., Color::WHITE.alpha(0.08));
                }
                let color = if danger { theme.danger } else { theme.text };
                if let Some(icon) = icon {
                    ui.paint.icon(rect(area.x + 20., y, 18., ROW_HIGH), icon, 16., if on { theme.accent } else { color.alpha(0.85) });
                }
                ui.paint.text(rect(area.x + 50., y, area.w - 64., ROW_HIGH), &text, Font::regular(14.5), if on { theme.accent } else { color });
                if r.clicked {
                    out.chosen = Some(action);
                }
            }
            Entry::More { icon, text, name } => {
                let own = id.with(i);
                let r = ui.button(own, row);
                let lit = r.hovered || r.focused || open == Some(name);
                if lit {
                    ui.paint.fill(row, 7., Color::WHITE.alpha(0.08));
                }
                ui.paint.icon(rect(area.x + 20., y, 18., ROW_HIGH), icon, 16., theme.text.alpha(0.85));
                ui.paint.text(rect(area.x + 50., y, area.w - 80., ROW_HIGH), &text, Font::regular(14.5), theme.text);
                ui.paint.icon(rect(area.right() - 32., y, 16., ROW_HIGH), Icon::Right, 13., theme.second);
                if r.hovered || r.clicked || open == Some(name) {
                    out.sub = Some((name, y));
                }
            }
        }
        y += ROW_HIGH;
    }
    ui.end_scroll(inner, high);
    out
}

pub fn draw(ui: &mut Ui, m: &mut Model) {
    if m.menu.is_some() {
        ui.level(40, |ui| menu(ui, m));
    }
    if m.dialog.is_some() {
        ui.level(60, |ui| dialog(ui, m));
    }
}

fn menu(ui: &mut Ui, m: &mut Model) {
    let Some(mut open) = m.menu.take() else { return };
    let whole = rect(0., 0., ui.width, ui.height);
    let behind = ui.blocker(Id::new("menu behind"), whole);
    if behind.clicked || behind.right_clicked || behind.held || ui.take_key(Key::Escape, false) {
        ui.repaint();
        return;
    }
    let all = entries(ui, m, &open.item);
    let (w, h) = size(ui, &all, 200.);
    let h = h.min(ui.height - 16.);
    // Opens to the other side when there is no room.
    let x = if open.at.0 + w > ui.width - 8. { (open.at.0 - w).max(8.) } else { open.at.0 };
    let y = if open.at.1 + h > ui.height - 8. { (if open.at.1 > ui.height - 120. { open.at.1 - h } else { ui.height - 8. - h }).max(8.) } else { open.at.1 };
    let area = rect(x, y, w, h);
    let shown = (ui.now.saturating_duration_since(open.since).as_secs_f32() / 0.09).min(1.);
    if shown < 1. {
        ui.repaint();
    }
    let id = Id::new("menu");
    let out = ui.faded(if ui.still { 1. } else { shown.max(0.15) }, |ui| list(ui, id, area, all, open.sub));
    let mut chosen = out.chosen;
    if out.elsewhere {
        open.sub = None;
    }
    if let Some((name, row)) = out.sub {
        if open.sub != Some(name) {
            open.search.clear();
        }
        open.sub = Some(name);
        let entries = sub_entries(m, &open.item, name, &open.search);
        let search = name == "playlists" && (entries.len() > 9 || !open.search.is_empty());
        let (w, h) = size(ui, &entries, 210.);
        let top = if search { 46. } else { 0. };
        let h = (h + top).min(ui.height * 0.7).min(440.);
        let x = if area.right() + w - 4. > ui.width - 8. { area.x - w + 4. } else { area.right() - 4. };
        let place = rect(x, (row - 8.).min(ui.height - h - 8.).max(8.), w, h);
        ui.level(42, |ui| {
            let mut inner = place;
            if search {
                ui.paint.shadow(place.moved(0., 8.), 12., 28., Color::BLACK.alpha(0.6));
                ui.paint.outline(place, 10., ui.theme.menu, 1., ui.theme.line);
                ui.blocker(Id::new("menu search box"), place);
                inner.cut_top(top);
                search_box(ui, Id::new("menu search"), rect(place.x + 10., place.y + 10., place.w - 20., 34.), &mut open.search, t(T::Search));
            }
            let out = list(ui, Id::new("submenu"), inner, entries, None);
            if out.chosen.is_some() {
                chosen = out.chosen;
            }
        });
    }
    match chosen {
        Some(action) => {
            action(m, ui);
            ui.repaint();
        }
        None => m.menu = Some(open),
    }
}

enum Answer {
    Stay,
    Close,
    Go,
}

fn dialog(ui: &mut Ui, m: &mut Model) {
    let Some(mut d) = m.dialog.take() else { return };
    let whole = rect(0., 0., ui.width, ui.height);
    ui.paint.fill(whole, 0., Color::BLACK.alpha(0.55));
    let behind = ui.blocker(Id::new("dialog behind"), whole);
    let theme = ui.theme;
    let (title, fields, text, good, bad) = match &d {
        Dialog::NewPlaylist { .. } => (T::NewPlaylist, 1, String::new(), T::Create, false),
        Dialog::NewFolder { .. } => (T::NewFolder, 1, String::new(), T::Create, false),
        Dialog::Edit { .. } => (T::EditDetails, 2, String::new(), T::Save, false),
        Dialog::RenameFolder { .. } => (T::Rename, 1, String::new(), T::Save, false),
        Dialog::Remove { name, folder, .. } => (T::Delete, 0, texts::fill(if *folder { T::DeleteFolderAsk } else { T::DeletePlaylistAsk }, name), T::Delete, true),
        Dialog::SignOut => (T::SignOut, 0, t(T::SignOutAsk).to_owned(), T::SignOut, true),
        Dialog::Credits(..) => (T::Credits, 0, String::new(), T::Close, false),
    };
    let w = 440f32.min(ui.width - 32.);
    let credits = matches!(d, Dialog::Credits(..));
    let text_h = if text.is_empty() { 0. } else { ui.paint.measure_height(&text, Font::regular(14.5), w - 56., 0) + 10. };
    let h = if credits { (ui.height - 120.).min(520.) } else { 150. + text_h + fields as f32 * 62. };
    let area = whole.middle(w, h);
    ui.blocker(Id::new("dialog"), area);
    ui.paint.shadow(area.moved(0., 14.), 18., 44., Color::BLACK.alpha(0.6));
    ui.paint.outline(area, 16., theme.menu, 1., theme.line);
    ui.paint.text(rect(area.x + 28., area.y + 22., w - 56., 32.), t(title), Font::bold(20.), theme.text);
    let mut y = area.y + 66.;
    let mut answer = Answer::Stay;
    if !text.is_empty() {
        y += ui.paint.paragraph(rect(area.x + 28., y, w - 56., 0.), &text, Font::regular(14.5), theme.second, 0, Align::Left) + 10.;
    }
    let mut field = |ui: &mut Ui, n: usize, text: &mut String, hint: T| {
        let place = rect(area.x + 28., y, w - 56., 44.);
        let id = Id::new(("dialog field", n));
        if n == 0 && !DIALOG.with(|d| d.replace(true)) {
            ui.enter_field(id, text);
        }
        ui.paint.outline(place, 9., theme.button, 1., theme.line);
        let f = ui.field(id, place.pad(14., 4.), text, t(hint), Font::regular(15.), false);
        y += 62.;
        f.entered
    };
    let entered = match &mut d {
        Dialog::NewPlaylist { name, .. } | Dialog::NewFolder { name } | Dialog::RenameFolder { name, .. } => field(ui, 0, name, T::Name),
        Dialog::Edit { name, description, .. } => {
            let first = field(ui, 0, name, T::Name);
            field(ui, 1, description, T::Description) || first
        }
        Dialog::Credits(credits, song) => {
            draw_credits(ui, rect(area.x, area.y + 60., w, h - 130.), credits, song);
            false
        }
        _ => false,
    };
    if entered {
        answer = Answer::Go;
    }
    // From the right: the button that does it, then the one that does not.
    let y = area.bottom() - 60.;
    let font = Font::medium(14.5);
    let good_w = ui.paint.measure(t(good), font) + 36.;
    let x = area.right() - 28. - good_w;
    if text_button(ui, Id::new("dialog yes"), x, y, None, t(good), !bad && !credits).1.clicked {
        answer = Answer::Go;
    }
    if !credits {
        let no_w = ui.paint.measure(t(T::Cancel), font) + 36.;
        if text_button(ui, Id::new("dialog no"), x - no_w - 10., y, None, t(T::Cancel), false).1.clicked {
            answer = Answer::Close;
        }
    }
    if behind.clicked || ui.take_key(Key::Escape, false) {
        answer = Answer::Close;
    }
    if matches!(answer, Answer::Stay) {
        m.dialog = Some(d);
        return;
    }
    DIALOG.with(|d| d.set(false));
    ui.leave_field();
    ui.repaint();
    if matches!(answer, Answer::Close) {
        return;
    }
    let named = |name: String| {
        let name = name.trim().to_owned();
        if name.is_empty() { None } else { Some(name) }
    };
    match d {
        Dialog::NewPlaylist { name, songs } => m.create_playlist(named(name).unwrap_or_else(|| t(T::NewPlaylist).into()), songs),
        Dialog::NewFolder { name } => m.create_folder(named(name).unwrap_or_else(|| t(T::NewFolder).into())),
        Dialog::Edit { uri, name, description } => {
            if let Some(name) = named(name) {
                m.edit_playlist(uri, name, description.trim().to_owned());
            }
        }
        Dialog::RenameFolder { uri, name } => {
            if let Some(name) = named(name) {
                m.rename_folder(uri, name);
            }
        }
        Dialog::Remove { uri, folder, .. } => m.remove_from_library(uri, folder),
        Dialog::SignOut => m.leave(),
        Dialog::Credits(..) => {}
    }
}

thread_local!(static DIALOG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

fn draw_credits(ui: &mut Ui, area: Rect, credits: &Load<std::sync::Arc<Credits>>, song: &str) {
    let theme = ui.theme;
    let id = Id::new("credits");
    let at = ui.begin_scroll(id, area, Axis::Y);
    let (x, w) = (area.x + 28., area.w - 56.);
    let mut y = area.y - at;
    ui.paint.text(rect(x, y, w, 24.), song, Font::medium(15.), theme.second);
    y += 36.;
    match credits {
        Load::Waiting => {
            spinner(ui, rect(area.center().0 - 14., y + 60., 28., 28.), theme.second);
        }
        Load::Failed => {
            ui.paint.text(rect(x, y, w, 24.), t(T::CantLoad), Font::regular(14.5), theme.second);
        }
        Load::Ready(c) => {
            let mut group = "";
            for p in &c.people {
                if p.group != group {
                    group = &p.group;
                    y += 8.;
                    ui.paint.text(rect(x, y, w, 26.), group, Font::bold(14.5), theme.text);
                    y += 30.;
                }
                ui.paint.text(rect(x, y, w * 0.55, 22.), &p.name, Font::regular(14.), theme.text);
                ui.paint.text(rect(x + w * 0.57, y, w * 0.43, 22.), &p.role, Font::regular(13.), theme.second);
                y += 26.;
            }
            if !c.sources.is_empty() {
                y += 10.;
                y += ui.paint.paragraph(rect(x, y, w, 0.), &c.sources.join(", "), Font::regular(12.5), theme.third, 4, Align::Left);
            }
        }
    }
    ui.end_scroll(area, y + at - area.y + 10.);
}

/// How long until the sleep timer ends, for the settings.
pub fn sleep_left(m: &Model) -> Option<Duration> {
    m.state.sleep_until.map(|at| at.saturating_duration_since(std::time::Instant::now()))
}

pub fn repeat_name(repeat: RepeatMode) -> &'static str {
    t([T::RepeatOff, T::RepeatAll, T::RepeatOne][repeat as usize])
}
