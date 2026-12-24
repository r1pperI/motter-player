//! Pieces that many screens use: buttons, covers with names, rows of songs, lists of them.

use crate::model::{Drag, Item, Model, OpenMenu, Route};
use crate::settings::SongOrder;
use crate::texts::{self, t, T};
use motter_core::catalog::*;
use motter_core::spelling::Wanted;
use motter_player_engine::engine::PlayerCommand;
use motter_ui::*;

pub fn icon_of(kind: Kind) -> Icon {
    match kind {
        Kind::Artist | Kind::User | Kind::Author => Icon::Person,
        Kind::Folder => Icon::Folder,
        Kind::LikedSongs => Icon::Heart,
        Kind::Show | Kind::Episode | Kind::YourEpisodes | Kind::Audiobook => Icon::Podcast,
        _ => Icon::Note,
    }
}

/// The address of a picture for a place this many points large.
pub fn art_url(art: &ImageSet, side: f32) -> Option<&str> {
    art.for_side((side * 1.5) as u32)
}

/// A button that is only an icon. It gets lighter below the pointer.
pub fn icon_button(ui: &mut Ui, id: Id, area: Rect, icon: Icon, size: f32, on: bool, tip: &str) -> Response {
    let r = ui.button(id, area);
    let glow = ui.glow(id, r.hovered);
    let base = if on { ui.theme.accent } else { ui.theme.second };
    let color = base.mix(if on { Color::hex(0xff8a52) } else { ui.theme.text }, glow);
    ui.paint.icon(area, icon, size, color);
    if !tip.is_empty() {
        ui.tip(id, &r, area, tip);
    }
    r
}

/// An orange button with text, or a quiet one. Returns where it ends and how it is used.
pub fn text_button(ui: &mut Ui, id: Id, x: f32, y: f32, icon: Option<Icon>, text: &str, strong: bool) -> (f32, Response) {
    let font = Font::medium(14.5);
    let w = ui.paint.measure(text, font) + if icon.is_some() { 62. } else { 36. };
    let area = rect(x, y, w, 40.);
    let r = ui.button(id, area);
    let glow = ui.glow(id, r.hovered);
    let theme = ui.theme;
    let (back, front) = if strong { (theme.accent.mix(Color::WHITE, glow * 0.14), theme.on_accent) } else { (theme.button.mix(Color::WHITE.alpha(0.15), glow), theme.text) };
    ui.paint.fill(area, 10., back);
    let mut inner = area;
    if let Some(icon) = icon {
        inner.cut_left(16.);
        let place = inner.cut_left(18.);
        ui.paint.icon(place, icon, 17., front);
        inner.cut_left(10.);
        ui.paint.text(inner, text, font, front);
    } else {
        ui.paint.text_aligned(inner, text, font, front, Align::Center);
    }
    (area.right(), r)
}

/// The round orange button that plays a page.
pub fn play_button(ui: &mut Ui, id: Id, center: (f32, f32), radius: f32, playing: bool, loading: bool) -> Response {
    let area = rect(center.0 - radius, center.1 - radius, radius * 2., radius * 2.);
    let r = ui.button(id, area);
    let glow = ui.glow(id, r.hovered);
    let theme = ui.theme;
    ui.paint.circle(center, radius + glow, theme.accent.mix(Color::WHITE, glow * 0.12));
    if loading {
        spinner(ui, area.middle(radius, radius), theme.on_accent);
    } else {
        ui.paint.icon(area, if playing { Icon::Pause } else { Icon::Play }, radius, theme.on_accent);
    }
    ui.tip(id, &r, area, t(if playing { T::Pause } else { T::Play }));
    r
}

pub fn spinner(ui: &mut Ui, area: Rect, color: Color) {
    let since = START.with(|s| ui.now.saturating_duration_since(*s).as_secs_f32());
    ui.paint.arc(area, (area.w * 0.1).max(2.), (since * 0.9).fract(), 0.7, color);
    ui.repaint_in(std::time::Duration::from_millis(8));
}

thread_local!(static START: std::time::Instant = std::time::Instant::now());

/// A grey box where something will be.
pub fn placeholder(ui: &mut Ui, area: Rect, radius: f32) {
    if ui.is_visible(area) {
        ui.paint.fill(area, radius, Color::WHITE.alpha(0.05));
    }
}

/// Text that can be clicked. Underlined below the pointer.
pub fn link(ui: &mut Ui, id: Id, area: Rect, text: &str, font: Font, color: Color) -> Response {
    let w = ui.paint.measure(text, font).min(area.w);
    let own = rect(area.x, area.y, w, area.h);
    let r = ui.button(id, own);
    let color = if r.hovered { ui.theme.text } else { color };
    ui.paint.text(area, text, font, color);
    if r.hovered {
        let y = own.center().1 + font.size * 0.55;
        ui.paint.fill(rect(own.x, y.round(), w, 1.), 0., color);
    }
    r
}

pub fn heading(ui: &mut Ui, area: Rect, text: &str) {
    ui.paint.text(area, text, Font::bold(22.), ui.theme.text);
}

/// Nothing to show, or something went wrong. `true` when the button was pressed.
pub fn notice(ui: &mut Ui, area: Rect, icon: Icon, title: &str, text: &str, button: Option<&str>) -> bool {
    let theme = ui.theme;
    let mid = area.center().0;
    let mut y = area.y + (area.h * 0.3).min(170.);
    ui.paint.circle((mid, y), 34., theme.button);
    ui.paint.icon(rect(mid - 20., y - 20., 40., 40.), icon, 28., theme.second);
    y += 54.;
    ui.paint.text_aligned(rect(area.x, y, area.w, 30.), title, Font::bold(19.), theme.text, Align::Center);
    let w = area.w.min(460.);
    let high = ui.paint.paragraph(rect(mid - w / 2., y + 34., w, 100.), text, Font::regular(14.), theme.second, 5, Align::Center);
    let Some(button) = button else { return false };
    let wide = ui.paint.measure(button, Font::medium(14.5)) + 36.;
    text_button(ui, Id::new("notice"), mid - wide / 2., y + 54. + high, None, button, true).1.clicked
}

pub fn failed(ui: &mut Ui, m: &mut Model, area: Rect) {
    if notice(ui, area, Icon::Warning, t(T::CantLoad), t(T::CantLoadWhy), Some(t(T::TryAgain))) {
        m.reload(m.route.clone());
    }
}

/// A square or round cover with two lines below.
pub fn card(ui: &mut Ui, m: &mut Model, id: Id, x: f32, y: f32, side: f32, c: &Card) {
    let whole = rect(x - 8., y - 8., side + 16., side + 66.);
    if !ui.is_visible(whole) {
        return;
    }
    let theme = ui.theme;
    let r = ui.button(id, whole);
    let glow = ui.glow(id, r.hovered);
    if glow > 0. {
        ui.paint.fill(whole, 12., Color::WHITE.alpha(0.05 * glow));
    }
    let cover = rect(x, y, side, side);
    let radius = if c.kind.is_round() { side / 2. } else { 9. };
    ui.cover(cover, radius, art_url(&c.art, side), icon_of(c.kind));
    let align = if c.kind.is_round() { Align::Center } else { Align::Left };
    ui.paint.text_aligned(rect(x + 1., y + side + 9., side - 2., 20.), &c.title, Font::medium(14.), theme.text, align);
    let under = if c.subtitle.is_empty() { texts::kind(c.kind) } else { &c.subtitle };
    ui.paint.text_aligned(rect(x + 1., y + side + 28., side - 2., 18.), under, Font::regular(12.5), theme.second, align);
    let playable = !matches!(c.kind, Kind::User | Kind::Genre | Kind::Folder | Kind::Author | Kind::Other);
    let playing = m.state.context_uri == c.uri && m.state.is_playing();
    if playable && (r.hovered || glow > 0. || playing) {
        let own = id.with("play");
        let center = (x + side - 30., y + side - 30. + 6. * (1. - glow));
        let shown = if playing { 1. } else { glow };
        let b = ui.button(own, rect(center.0 - 21., center.1 - 21., 42., 42.));
        ui.faded(shown, |ui| {
            ui.paint.shadow(rect(center.0 - 20., center.1 - 16., 40., 40.), 20., 12., Color::BLACK.alpha(0.5));
            ui.paint.circle(center, 21., theme.accent.mix(Color::WHITE, if b.hovered { 0.14 } else { 0. }));
            ui.paint.icon(rect(center.0 - 21., center.1 - 21., 42., 42.), if playing { Icon::Pause } else { Icon::Play }, 21., theme.on_accent);
        });
        // Keeps the card lit while the pointer is on its button.
        if b.hovered {
            ui.glow(id, true);
        }
        if b.clicked {
            m.play_card(c);
        }
    }
    if r.clicked {
        m.open_card(c);
    }
    if ui.right_clicked_in(whole) {
        open_menu(ui, m, Item::Card(c.clone()));
    }
}

pub fn open_menu(ui: &Ui, m: &mut Model, item: Item) {
    open_menu_at(ui, m, item, ui.pointer.unwrap_or_default());
}

pub fn open_menu_at(ui: &Ui, m: &mut Model, item: Item, at: (f32, f32)) {
    m.menu = Some(OpenMenu { item, at, since: ui.now, sub: None, search: String::new() });
}

/// A row of covers that scrolls sideways, with arrows at its heading. Returns how high it is.
pub fn shelf(ui: &mut Ui, m: &mut Model, id: Id, area: Rect, title: &str, cards: &[Card]) -> f32 {
    const SIDE: f32 = 184.;
    const STEP: f32 = 204.;
    const HIGH: f32 = 328.;
    let whole = rect(area.x, area.y, area.w, HIGH);
    if !ui.is_visible(whole) {
        return HIGH;
    }
    let head = rect(area.x, area.y, area.w - 100., 34.);
    heading(ui, head, title);
    let row = rect(area.x - 8., area.y + 40., area.w + 32., SIDE + 74.);
    let content = cards.len() as f32 * STEP + 4.;
    let most = (content - row.w).max(0.);
    if most > 0. {
        let at = ui.scroll_at(id);
        for (icon, x, by, can) in [(Icon::Left, area.right() - 72., -1., at > 1.), (Icon::Right, area.right() - 34., 1., at < most - 1.)] {
            let place = rect(x, area.y, 34., 34.);
            if can {
                if icon_button(ui, id.with(x.to_bits()), place, icon, 17., false, "").clicked {
                    ui.scroll_by(id, by * ((row.w / STEP).floor().max(1.) * STEP));
                }
            } else {
                ui.paint.icon(place, icon, 17., ui.theme.third.alpha(0.5));
            }
        }
    }
    let at = ui.begin_scroll(id, row, Axis::X);
    let first = (at / STEP) as usize;
    for (i, c) in cards.iter().enumerate().skip(first).take((row.w / STEP) as usize + 2) {
        card(ui, m, id.with(i), row.x + 8. + i as f32 * STEP - at, row.y + 8., SIDE, c);
    }
    ui.end_scroll(row, content);
    HIGH
}

/// Covers in as many columns as fit. Returns how high all are together.
pub fn grid(ui: &mut Ui, m: &mut Model, id: Id, area: Rect, wish: f32, cards: &[Card]) -> f32 {
    let columns = ((area.w + 20.) / (wish + 20.)).floor().max(2.);
    let side = ((area.w + 20.) / columns - 20.).floor();
    let high = side + 74.;
    let columns = columns as usize;
    let rows = cards.len().div_ceil(columns);
    for row in 0..rows {
        let y = area.y + row as f32 * high;
        if !ui.is_visible(rect(area.x - 8., y - 8., area.w + 16., high)) {
            continue;
        }
        for column in 0..columns {
            let i = row * columns + column;
            if let Some(c) = cards.get(i) {
                card(ui, m, id.with(i), area.x + column as f32 * (side + 20.), y, side, c);
            }
        }
    }
    rows as f32 * high
}

pub fn grid_placeholders(ui: &mut Ui, area: Rect, wish: f32) {
    let columns = ((area.w + 20.) / (wish + 20.)).floor().max(2.);
    let side = ((area.w + 20.) / columns - 20.).floor();
    for i in 0..(columns as usize * 3) {
        let (x, y) = (area.x + (i % columns as usize) as f32 * (side + 20.), area.y + (i / columns as usize) as f32 * (side + 74.));
        placeholder(ui, rect(x, y, side, side), 9.);
        placeholder(ui, rect(x, y + side + 12., side * 0.7, 12.), 4.);
    }
}

/// What a list of songs belongs to.
#[derive(Clone)]
pub struct SongList {
    pub label: String,
    pub uri: String,
    /// Songs of an own playlist can be moved and removed.
    pub playlist: Option<String>,
    /// Numbers of the album instead of places in the list, and no covers.
    pub album: bool,
    pub added: bool,
}

pub const ROW: f32 = 56.;

pub fn songs_placeholder(ui: &mut Ui, area: Rect, count: usize) {
    for i in 0..count {
        let y = area.y + i as f32 * ROW;
        placeholder(ui, rect(area.x + 42., y + 5., 46., 46.), 8.);
        placeholder(ui, rect(area.x + 102., y + 13., 120. + (i * 53 % 90) as f32, 12.), 4.);
        placeholder(ui, rect(area.x + 102., y + 33., 70. + (i * 37 % 60) as f32, 10.), 4.);
    }
}

struct Columns {
    title: f32,
    title_w: f32,
    album: Option<(f32, f32)>,
    plays: Option<f32>,
    added: Option<f32>,
    heart: f32,
    time: f32,
}

fn columns(area: Rect, list: &SongList) -> Columns {
    let time = area.right() - 42.;
    let heart = time - 68.;
    let title = area.x + if list.album { 42. } else { 102. };
    let mut end = heart - 20.;
    let (mut plays, mut added) = (None, None);
    // Nobody counts how often files of the listener were played.
    if area.w > 760. && list.uri.starts_with("spotify:") {
        plays = Some(end - 4.);
        end -= 130.;
    }
    if list.added && area.w > 960. {
        added = Some(end);
        end -= 130.;
    }
    let mut album = None;
    let mut title_w = end - title;
    if !list.album && area.w > 520. {
        let x = area.x + (area.w * if area.w > 700. { 0.51 } else { 0.55 }).max(title + 120. - area.x);
        album = Some((x, (end - x).max(40.)));
        title_w = x - title - 16.;
    }
    Columns { title, title_w, album, plays, added, heart, time }
}

/// The names of the columns. Returns how high they are.
pub fn song_heads(ui: &mut Ui, area: Rect, list: &SongList) -> f32 {
    let c = columns(area, list);
    let (font, color) = (Font::regular(12.5), ui.theme.second);
    let line = |x: f32, w: f32| rect(x, area.y, w, 24.);
    ui.paint.text(line(c.title, 200.), t(T::Title), font, color);
    if let Some((x, w)) = c.album {
        ui.paint.text(line(x, w), t(T::Album), font, color);
    }
    if let Some(right) = c.plays {
        ui.paint.text_aligned(line(right - 110., 110.), t(T::Plays), font, color, Align::Right);
    }
    if let Some(right) = c.added {
        ui.paint.text_aligned(line(right - 120., 120.), t(T::Added), font, color, Align::Right);
    }
    ui.paint.text_aligned(line(c.time - 60., 60.), t(T::Time), font, color, Align::Right);
    26.
}

/// The songs, only those that are seen. `order` says which song stands where.
pub fn songs(ui: &mut Ui, m: &mut Model, id: Id, area: Rect, list: &SongList, all: &[Track], order: Option<&[usize]>) -> f32 {
    let count = order.map_or(all.len(), <[usize]>::len);
    let high = count as f32 * ROW;
    // Which rows may be seen: the page is never higher than the window.
    let first = ((-area.y) / ROW).floor().max(0.) as usize;
    let last = (((ui.height - area.y) / ROW).ceil().max(0.) as usize).min(count);
    for place in first..last {
        let index = order.map_or(place, |o| o[place]);
        let Some(track) = all.get(index) else { continue };
        let row = rect(area.x, area.y + place as f32 * ROW, area.w, ROW);
        if ui.is_visible(row) {
            song(ui, m, id.with(place), row, list, all, order, place, track);
        }
    }
    carry(ui, m, area, list, order.is_none(), count);
    high
}

/// A song that is dragged to another place of its own playlist.
fn carry(ui: &mut Ui, m: &mut Model, area: Rect, list: &SongList, can_move: bool, count: usize) {
    let Some(drag) = &mut m.drag else { return };
    let mine = drag.from.as_ref().is_some_and(|(uri, _)| Some(uri) == list.playlist.as_ref());
    if !(mine && can_move) {
        return;
    }
    let inside = ui.pointer.filter(|p| p.0 > area.x && p.0 < area.right() && p.1 > 62. && p.1 < ui.height - 104.);
    drag.to = inside.map(|p| (((p.1 - area.y) / ROW).round().max(0.) as usize).min(count));
    if let Some(to) = drag.to {
        let y = area.y + to as f32 * ROW;
        let accent = ui.theme.accent;
        ui.paint.fill(rect(area.x + 8., y - 1., area.w - 16., 2.), 1., accent);
    }
}

#[expect(clippy::too_many_arguments)]
fn song(ui: &mut Ui, m: &mut Model, id: Id, row: Rect, list: &SongList, all: &[Track], order: Option<&[usize]>, place: usize, track: &Track) {
    let theme = ui.theme;
    let c = columns(row, list);
    let r = ui.draggable(id, row, Cursor::Arrow);
    let now = m.state.now_playing.as_ref().is_some_and(|n| n.uri == track.uri) && (m.state.context_uri == list.uri || m.state.context_uri.is_empty());
    let parts = [id.with("heart"), id.with("more"), id.with("play"), id.with("album"), id.with("artist")];
    let mut lit = r.hovered;
    // The buttons lie on the row: it stays lit while the pointer is on them.
    if ui.pointer.is_some_and(|p| row.contains(p)) && ui.is_visible(row) && m.menu.is_none() && m.drag.is_none() {
        lit = true;
    }
    if now {
        ui.paint.fill(row.pad(0., 1.), 10., theme.accent.alpha(0.16));
    }
    if lit {
        ui.paint.fill(row.pad(0., 1.), 10., Color::WHITE.alpha(if now { 0.04 } else { 0.07 }));
    }
    let faint = if track.playable { 1. } else { 0.4 };
    let play = |m: &mut Model| {
        let songs: Vec<Track> = match order {
            Some(order) => order.iter().filter_map(|i| all.get(*i).cloned()).collect(),
            None => all.to_vec(),
        };
        m.play_songs(list.label.clone(), list.uri.clone(), songs, place);
    };
    ui.faded(faint, |ui| {
        let number = rect(row.x + 4., row.y, 34., row.h);
        if lit && track.playable {
            let b = ui.button(parts[2], number);
            let playing = now && m.state.is_playing();
            ui.paint.icon(number, if playing { Icon::Pause } else { Icon::Play }, 17., theme.text);
            if b.clicked {
                if now {
                    m.send(PlayerCommand::TogglePause);
                } else {
                    play(m);
                }
            }
        } else if now {
            ui.paint.icon(number, Icon::Wave, 17., theme.accent);
        } else {
            let n = if list.album && track.number > 0 { track.number as usize } else { place + 1 };
            ui.paint.text_aligned(number, &n.to_string(), Font::regular(13.), theme.second, Align::Center);
        }
        if !list.album {
            ui.cover(rect(row.x + 42., row.y + 5., 46., 46.), 7., art_url(&track.art, 46.), if track.uri.contains(":episode:") { Icon::Podcast } else { Icon::Note });
        }
        let alone = track.artist_names.is_empty() && !track.explicit;
        let title = rect(c.title, row.y + if alone { 18. } else { 9. }, c.title_w, 20.);
        ui.paint.text(title, &track.title, Font::medium(14.5), if now { theme.accent } else { theme.text });
        let mut under = rect(c.title, row.y + 28., c.title_w, 18.);
        if track.explicit {
            explicit_mark(ui, rect(under.x, under.y + 1., 16., 16.));
            under.cut_left(24.);
        }
        artists(ui, m, parts[4], under, track, Font::regular(13.), theme.second);
        if let (Some((x, w)), Some(album)) = (c.album, &track.album) {
            let place = rect(x, row.y, w, row.h).middle(w, 20.);
            if album.uri.is_empty() {
                ui.paint.text(place, &album.name, Font::regular(13.), theme.second);
            } else if link(ui, parts[3], place, &album.name, Font::regular(13.), theme.second).clicked {
                m.open(&album.uri);
            }
        }
        if let (Some(right), Some(plays)) = (c.plays, track.plays.filter(|p| *p > 0)) {
            ui.paint.text_aligned(rect(right - 110., row.y, 110., row.h), &texts::number(plays), Font::regular(13.), theme.second, Align::Right);
        }
        if let Some(right) = c.added {
            ui.paint.text_aligned(rect(right - 124., row.y, 124., row.h), &texts::date(&track.added_at), Font::regular(13.), theme.second, Align::Right);
        }
        heart(ui, m, parts[0], rect(c.heart - 15., row.y + 13., 30., 30.), &track.uri, 16., lit);
        ui.paint.text_aligned(rect(c.time - 60., row.y, 60., row.h), &texts::clock(track.duration_ms), Font::regular(13.), theme.second, Align::Right);
    });
    if lit {
        let at = rect(row.right() - 36., row.y + 11., 34., 34.);
        if icon_button(ui, parts[1], at, Icon::More, 18., false, "").clicked {
            open_menu_at(ui, m, Item::Song { track: track.clone(), playlist: list.playlist.clone(), index: place }, (at.right(), at.bottom()));
        }
    }
    if r.double_clicked && track.playable {
        play(m);
    }
    if ui.right_clicked_in(row) {
        open_menu(ui, m, Item::Song { track: track.clone(), playlist: list.playlist.clone(), index: place });
    }
    if r.dragged && m.drag.is_none() {
        let from = list.playlist.clone().filter(|_| order.is_none()).map(|p| (p, place));
        m.drag = Some(Drag { track: track.clone(), from, to: None, over: None });
    }
}

pub fn explicit_mark(ui: &mut Ui, area: Rect) {
    ui.paint.fill(area, 4., Color::WHITE.alpha(0.24));
    ui.paint.text_aligned(area, "E", Font::bold(10.), ui.theme.text, Align::Center);
}

/// The names of the artists, each of which opens its page.
pub fn artists(ui: &mut Ui, m: &mut Model, id: Id, mut area: Rect, track: &Track, font: Font, color: Color) {
    let known = track.artists.iter().any(|a| !a.uri.is_empty());
    if !known || track.artists.len() > 4 {
        ui.paint.text(area, &track.artist_names, font, color);
        return;
    }
    for (i, a) in track.artists.iter().enumerate() {
        if i > 0 {
            let w = ui.paint.text(area, ", ", font, color) + 3.;
            area.cut_left(w);
        }
        if area.w < 12. {
            return;
        }
        let w = ui.paint.measure(&a.name, font);
        if a.uri.is_empty() {
            ui.paint.text(area, &a.name, font, color);
        } else if link(ui, id.with(i), area, &a.name, font, color).clicked {
            m.open(&a.uri);
        }
        area.cut_left(w);
    }
}

pub fn heart(ui: &mut Ui, m: &mut Model, id: Id, area: Rect, uri: &str, size: f32, always: bool) {
    if !uri.starts_with("spotify:") {
        return;
    }
    let saved = m.is_saved(uri);
    if saved != Some(true) && !always {
        return;
    }
    let on = saved == Some(true);
    let r = icon_button(ui, id, area, if on { Icon::Heart } else { Icon::HeartLine }, size, on, t(if on { T::RemoveFromLiked } else { T::AddToLiked }));
    if r.clicked {
        m.set_saved(uri, !on);
    }
}

/// The places of the songs after sorting and searching. `None` when nothing changes.
pub fn arrange(all: &[Track], order: SongOrder, search: &str) -> Option<Vec<usize>> {
    let search = Wanted::new(search);
    if order == SongOrder::Own && search.is_empty() {
        return None;
    }
    let found = |t: &Track| {
        search.is_in(&t.title) || search.is_in(&t.artist_names) || t.album.as_ref().is_some_and(|a| search.is_in(&a.name))
    };
    let mut places: Vec<usize> = (0..all.len()).filter(|i| found(&all[*i])).collect();
    let album = |t: &Track| t.album.as_ref().map_or(String::new(), |a| a.name.to_lowercase());
    match order {
        SongOrder::Own => {}
        SongOrder::Title => places.sort_by_cached_key(|i| all[*i].title.to_lowercase()),
        SongOrder::Artist => places.sort_by_cached_key(|i| (all[*i].artist_names.to_lowercase(), album(&all[*i]), all[*i].disc, all[*i].number)),
        SongOrder::Album => places.sort_by_cached_key(|i| (album(&all[*i]), all[*i].disc, all[*i].number)),
        SongOrder::Added => places.sort_by(|a, b| all[*b].added_at.cmp(&all[*a].added_at)),
        SongOrder::Length => places.sort_by_key(|i| all[*i].duration_ms),
    }
    Some(places)
}

/// A field with a frame, a magnifying glass and a cross.
pub fn search_box(ui: &mut Ui, id: Id, area: Rect, text: &mut String, hint: &str) -> Field {
    let theme = ui.theme;
    ui.paint.fill(area, 8., theme.button);
    ui.paint.icon(rect(area.x + 10., area.y, 24., area.h), Icon::Search, 15., theme.second);
    let mut inner = area;
    inner.cut_left(38.);
    inner.cut_right(if text.is_empty() { 10. } else { 36. });
    let mut f = ui.field(id, inner, text, hint, Font::regular(14.), false);
    if !text.is_empty() {
        let cross = rect(area.right() - 34., area.y, 30., area.h);
        if icon_button(ui, id.with("clear"), cross, Icon::Close, 13., false, "").clicked {
            text.clear();
            f.changed = true;
        }
    }
    f
}

/// Small choices beside each other. Returns the one that was pressed.
pub fn chips(ui: &mut Ui, id: Id, area: Rect, names: &[&str], chosen: usize) -> Option<usize> {
    let theme = ui.theme;
    let font = Font::medium(13.);
    let mut pressed = None;
    let at = ui.begin_scroll(id, area, Axis::X);
    let mut x = area.x - at;
    for (i, name) in names.iter().enumerate() {
        let w = ui.paint.measure(name, font) + 28.;
        let chip = rect(x, area.y + (area.h - 32.) / 2., w, 32.);
        let own = id.with(i);
        let r = ui.button(own, chip);
        let glow = ui.glow(own, r.hovered);
        let on = i == chosen;
        ui.paint.fill(chip, 16., if on { theme.accent } else { theme.button.mix(Color::WHITE.alpha(0.14), glow) });
        ui.paint.text_aligned(chip, name, font, if on { theme.on_accent } else { theme.text }, Align::Center);
        if r.clicked {
            pressed = Some(i);
        }
        x += w + 8.;
    }
    ui.end_scroll(area, x + at - area.x);
    pressed
}

/// A page that scrolls: gives the content its place and takes back how high it was.
pub fn page(ui: &mut Ui, m: &mut Model, area: Rect, content: impl FnOnce(&mut Ui, &mut Model, Rect) -> f32) {
    let id = page_id(&m.route);
    let at = ui.begin_scroll(id, area, Axis::Y);
    let inner = rect(area.x + 28., area.y + 10. - at, area.w - 52., area.h);
    let high = content(ui, m, inner);
    ui.end_scroll(area, high + 40.);
}

pub fn page_id(route: &Route) -> Id {
    Id::new(("page", route))
}

/// How far the page was scrolled to its end, for lists that go on.
pub fn near_end(ui: &Ui, route: &Route) -> bool {
    let id = page_id(route);
    ui.scroll_at(id) + 900. > ui.scroll_most(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorting_and_searching() {
        let song = |title: &str, artist: &str, ms: u64| Track { title: title.into(), artist_names: artist.into(), duration_ms: ms, ..Default::default() };
        let all = [song("b", "Ода", 3), song("A", "x", 1), song("c", "ода", 2)];
        assert_eq!(arrange(&all, SongOrder::Own, " "), None);
        assert_eq!(arrange(&all, SongOrder::Title, "").unwrap(), [1, 0, 2]);
        assert_eq!(arrange(&all, SongOrder::Length, "").unwrap(), [1, 2, 0]);
        assert_eq!(arrange(&all, SongOrder::Own, "ОДА").unwrap(), [0, 2]);
        assert_eq!(arrange(&all, SongOrder::Own, "oda").unwrap(), [0, 2], "in the other alphabet");
        assert_eq!(arrange(&all, SongOrder::Title, "nothing").unwrap(), [0usize; 0]);
    }
}
