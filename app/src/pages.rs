//! The pages in the middle of the window.

use crate::model::*;
use crate::parts::*;
use crate::settings::{Order, SongOrder};
use crate::texts::{self, t, T};
use crate::{settings_page, start};
use motter_core::catalog::*;
use motter_core::spelling::Wanted;
use motter_player_engine::engine::PlayerCommand;
use motter_ui::*;
use std::sync::Arc;
use std::time::Duration;

pub fn draw(ui: &mut Ui, m: &mut Model, area: Rect) {
    match m.route.clone() {
        Route::Settings => return settings_page::draw(ui, m, area),
        Route::Library => return library(ui, m, area),
        Route::Search => return search(ui, m, area),
        Route::Local => return local_files(ui, m, area),
        Route::Profile => return profile(ui, m, area),
        _ => {}
    }
    match m.page() {
        Load::Failed if m.route == Route::Home => home(ui, m, area, None, true),
        Load::Failed => failed(ui, m, area),
        Load::Waiting => waiting(ui, m, area),
        Load::Ready(content) => match content {
            Content::Home(h) => home(ui, m, area, Some(h), false),
            Content::Playlist(p) => playlist(ui, m, area, &p),
            Content::Album(a) => album(ui, m, area, &a),
            Content::Artist(a) => artist(ui, m, area, &a),
            Content::Show(s) => show(ui, m, area, &s),
            Content::Episode(e) => episode(ui, m, area, &e),
            Content::Browse(b) => sections(ui, m, area, t(T::Browse), &b),
            Content::Recents(r) => recents(ui, m, area, &r),
            Content::Folder(items) => folder(ui, m, area, &items),
        Content::Person(p) => person(ui, m, area, &p),
        },
    }
}

fn waiting(ui: &mut Ui, m: &mut Model, area: Rect) {
    match &m.route {
        Route::Home => home(ui, m, area, None, false),
        Route::Browse | Route::Folder(_) => page(ui, m, area, |ui, _, a| {
            placeholder(ui, rect(a.x, a.y, 220., 26.), 6.);
            grid_placeholders(ui, rect(a.x, a.y + 60., a.w, a.h), 184.);
            a.h
        }),
        Route::Artist(_) => page(ui, m, area, |ui, _, a| {
            placeholder(ui, rect(a.x, a.y, a.w, 240.), 14.);
            songs_placeholder(ui, rect(a.x, a.y + 330., a.w, a.h), 5);
            a.h
        }),
        _ => page(ui, m, area, |ui, _, a| {
            placeholder(ui, rect(a.x, a.y, 132., 132.), 10.);
            placeholder(ui, rect(a.x + 156., a.y + 10., 260., 24.), 6.);
            placeholder(ui, rect(a.x + 156., a.y + 46., 140., 12.), 4.);
            songs_placeholder(ui, rect(a.x, a.y + 200., a.w, a.h), 9);
            a.h
        }),
    }
}

// Home.

/// The mixes of the banner and the row "For you", and the other rows.
fn sort_home(h: &Home) -> (Vec<Card>, Vec<Section>) {
    let is_mix = |c: &Card| c.kind == Kind::Playlist && c.uri.starts_with("spotify:playlist:37i9dQZF1E");
    let place = h.sections.iter().position(|s| s.cards.iter().filter(|c| is_mix(c)).count() >= 3);
    let place = place.or_else(|| h.sections.iter().position(|s| s.cards.iter().any(|c| c.kind == Kind::Playlist)));
    let mut rest = h.sections.clone();
    let mixes = place.map(|i| rest.remove(i).cards).unwrap_or_default();
    (mixes, rest)
}

fn home(ui: &mut Ui, m: &mut Model, area: Rect, h: Option<Arc<Home>>, broken: bool) {
    let recent = m.recents.clone();
    page(ui, m, area, |ui, m, a| {
        let mut y = a.y;
        if start::soloist_wants_attention(m) {
            y += start::steps(ui, m, rect(a.x, y, a.w, 0.)) + 28.;
        }
        if broken {
            failed(ui, m, rect(a.x, y, a.w, 420.));
            return y - a.y + 420.;
        }
        let Some(h) = h else {
            placeholder(ui, rect(a.x, y, a.w, 300.), 18.);
            placeholder(ui, rect(a.x, y + 337., 160., 24.), 6.);
            grid_placeholders(ui, rect(a.x, y + 384., a.w, 300.), 184.);
            return a.h;
        };
        let (mixes, rest) = sort_home(&h);
        let filtered = !m.home_chip.is_empty();
        if !mixes.is_empty() && !filtered {
            banner(ui, m, rect(a.x, y, a.w, 300.), &mixes[..mixes.len().min(3)]);
            y += 300. + 32.;
        }
        if !mixes.is_empty() {
            y += shelf(ui, m, Id::new("for you"), rect(a.x, y, a.w, 0.), t(T::ForYou), &mixes);
        }
        if let Some(recent) = recent.filter(|r| !r.is_empty() && !filtered) {
            heading(ui, rect(a.x, y, a.w - 120., 34.), t(T::RecentlyPlayed));
            let all = t(T::SeeAll);
            let w = ui.paint.measure(all, Font::regular(14.));
            if link(ui, Id::new("see all"), rect(a.right() - w - 4., y, w + 4., 34.), all, Font::regular(14.), ui.theme.second).clicked {
                m.go(Route::Recents);
            }
            y += 46.;
            for (i, r) in recent.iter().take(5).enumerate() {
                recent_row(ui, m, Id::new(("recent", i)), rect(a.x, y, a.w, 60.), r, true);
                y += 66.;
            }
            y += 30.;
        }
        if !h.chips.is_empty() || filtered {
            let mut names = vec![t(T::All)];
            names.extend(h.chips.iter().map(|c| c.label.as_str()));
            let chosen = h.chips.iter().position(|c| c.id == m.home_chip).map_or(0, |i| i + 1);
            if let Some(i) = chips(ui, Id::new("home chips"), rect(a.x, y, a.w, 34.), &names, chosen) {
                m.home_chip = if i == 0 { String::new() } else { h.chips[i - 1].id.clone() };
                m.reload(Route::Home);
            }
            y += 34. + 26.;
        }
        for (i, s) in rest.iter().filter(|s| !s.cards.is_empty()).enumerate() {
            y += shelf(ui, m, Id::new(("shelf", i)), rect(a.x, y, a.w, 0.), &s.title, &s.cards);
        }
        y - a.y
    });
}

fn banner(ui: &mut Ui, m: &mut Model, area: Rect, mixes: &[Card]) {
    let theme = ui.theme;
    let turn = Duration::from_secs(9);
    let id = Id::new("banner");
    if !ui.is_visible(area) {
        return;
    }
    let r = ui.blocker(id, area);
    let hovered = r.hovered || ui.pointer.is_some_and(|p| area.contains(p));
    if hovered || !ui.window_focused {
        m.banner_at = ui.now;
    }
    let waited = ui.now.saturating_duration_since(m.banner_at);
    if waited > turn {
        m.banner = (m.banner + 1) % mixes.len();
        m.banner_at = ui.now;
    } else if mixes.len() > 1 && ui.window_focused {
        ui.repaint_in(turn - waited);
    }
    m.banner = m.banner.min(mixes.len() - 1);
    let mix = mixes[m.banner].clone();
    ui.paint.fill(area, 18., Color::hex(0x202022));
    if let Some(url) = art_url(&mix.art, area.h * 1.3) {
        // The cover at the right, fading into the dark.
        let side = area.h;
        let cover = rect(area.right() - side * 1.5, area.y, side * 1.5, area.h);
        let px = (cover.w * 1.2) as u32;
        if let Some(p) = ui.pictures.get(url, px) {
            ui.clipped(cover, |ui| {
                ui.paint.picture(rect(cover.x, cover.y, cover.w, cover.h), 18., p.id, p.size, Color::WHITE.alpha(0.8 * p.shown));
                ui.paint.fill(rect(cover.x, cover.y, cover.w * 0.75, cover.h), 0., Fill::across(Color::hex(0x202022), Color::hex(0x202022).alpha(0.)));
            });
            if p.shown < 1. {
                ui.repaint();
            }
        }
    }
    ui.paint.fill(area, 18., Fill::down(Color::hex(0x101014).alpha(0.), Color::hex(0x101014).alpha(0.6)));
    let x = area.x + 34.;
    ui.paint.icon(rect(x, area.y + 65., 18., 18.), Icon::Wave, 17., theme.accent);
    ui.paint.text(rect(x + 26., area.y + 62., 400., 26.), &t(T::MixOfTheDay).to_uppercase(), Font::title(15.5), theme.accent);
    let wide = area.w - 68.;
    let title = mix.title.to_uppercase();
    let mut size: f32 = 72.;
    while size > 30. && ui.paint.measure(&title, Font::title(size)) > wide {
        size -= 6.;
    }
    ui.paint.text(rect(x, area.y + 94., wide, 86.), &title, Font::title(size), Color::hex(0xfff3e6));
    ui.paint.text(rect(x, area.y + 181., wide.min(620.), 24.), &mix.subtitle, Font::regular(15.), theme.text.alpha(0.85));
    let playing = m.state.context_uri == mix.uri && m.state.is_playing();
    let (end, b) = text_button(ui, id.with("listen"), x, area.y + 227., Some(if playing { Icon::Pause } else { Icon::Play }), t(if playing { T::Pause } else { T::Listen }), true);
    if b.clicked {
        m.play_card(&mix);
    }
    let plus = rect(end + 12., area.y + 225., 44., 44.);
    let saved = m.is_saved(&mix.uri) == Some(true);
    let b = ui.button(id.with("plus"), plus);
    let glow = ui.glow(id.with("plus"), b.hovered);
    ui.paint.outline(plus, 22., Color::BLACK.alpha(0.25).mix(Color::WHITE.alpha(0.15), glow), 1.4, if saved { theme.accent } else { Color::WHITE.alpha(0.7) });
    ui.paint.icon(plus, if saved { Icon::Check } else { Icon::Plus }, 19., if saved { theme.accent } else { theme.text });
    ui.tip(id.with("plus"), &b, plus, t(if saved { T::RemoveFromLibrary } else { T::AddToLibrary }));
    if b.clicked {
        m.set_saved(&mix.uri, !saved);
    }
    for i in 0..mixes.len() {
        let center = (area.right() - 34. - (mixes.len() - 1 - i) as f32 * 22., area.bottom() - 25.);
        let dot = id.with(("dot", i));
        let b = ui.button(dot, rect(center.0 - 11., center.1 - 12., 22., 24.));
        let on = i == m.banner;
        ui.paint.circle(center, if on { 4.6 } else { 4.2 }, if on { theme.accent } else { Color::WHITE.alpha(if b.hovered { 0.75 } else { 0.42 }) });
        if b.clicked {
            m.banner = i;
            m.banner_at = ui.now;
        }
    }
}

fn recent_row(ui: &mut Ui, m: &mut Model, id: Id, row: Rect, r: &Recent, date: bool) {
    if !ui.is_visible(row) {
        return;
    }
    let theme = ui.theme;
    let b = ui.button(id, row);
    let glow = ui.glow(id, b.hovered);
    ui.paint.outline(row, 11., Color::WHITE.alpha(0.02 + 0.05 * glow), 1., theme.line);
    let cover = rect(row.x + 8., row.y + 7., 46., 46.);
    ui.cover(cover, if r.card.kind.is_round() { 23. } else { 7. }, art_url(&r.card.art, 46.), icon_of(r.card.kind));
    let half = if row.w > 560. { row.w * 0.45 } else if date { row.w * 0.7 } else { row.w - 44. };
    ui.paint.text(rect(row.x + 68., row.y + 12., half - 68., 20.), &r.card.title, Font::medium(14.5), theme.text);
    ui.paint.text(rect(row.x + 68., row.y + 32., half - 68., 18.), &r.card.subtitle, Font::regular(12.5), theme.second);
    if row.w > 560. {
        ui.paint.text(rect(row.x + row.w * 0.47, row.y, 160., row.h), texts::kind(r.card.kind), Font::regular(13.), theme.second);
    }
    if let (true, Some(day)) = (date, &r.day) {
        ui.paint.text_aligned(rect(row.right() - 226., row.y, 160., row.h), &texts::day(day), Font::regular(13.), theme.second, Align::Right);
    }
    if b.hovered && r.card.track.is_some() {
        ui.paint.icon(rect(row.right() - 50., row.y, 34., row.h), Icon::Play, 16., theme.text);
    }
    if b.clicked {
        m.open_card(&r.card);
    }
    if ui.right_clicked_in(row) {
        open_menu(ui, m, match &r.card.track {
            Some(track) => Item::Song { track: (**track).clone(), playlist: None, index: 0 },
            None => Item::Card(r.card.clone()),
        });
    }
}

fn recents(ui: &mut Ui, m: &mut Model, area: Rect, all: &Arc<Page<Recent>>) {
    let route = m.route.clone();
    page(ui, m, area, |ui, m, a| {
        ui.paint.text(rect(a.x, a.y, a.w, 36.), t(T::Recents), Font::bold(27.), ui.theme.text);
        if all.items.is_empty() {
            notice(ui, rect(a.x, a.y + 40., a.w, 400.), Icon::Clock, t(T::NothingHere), t(T::RecentsEmpty), None);
            return 440.;
        }
        let mut y = a.y + 54.;
        let across = ((a.w + 14.) / 300.).floor().clamp(1., 4.);
        let w = (a.w - 14. * (across - 1.)) / across;
        let (mut last, mut place) = (None, 0.);
        for (i, r) in all.items.iter().enumerate() {
            if last != Some(&r.day) {
                last = Some(&r.day);
                y += if i > 0 { 84. } else { 0. };
                heading(ui, rect(a.x, y, a.w, 30.), &r.day.as_ref().map_or(String::new(), texts::day));
                y += 40.;
                place = 0.;
            } else if place == across {
                y += 68.;
                place = 0.;
            }
            recent_row(ui, m, Id::new(("recents", i)), rect(a.x + place * (w + 14.), y, w, 60.), r, false);
            place += 1.;
        }
        y + 66. - a.y
    });
    if all.next.is_some() && near_end(ui, &route) {
        m.load_more(route);
    }
}

// Playlists and albums.

struct Head<'a> {
    art: &'a ImageSet,
    icon: Icon,
    title: &'a str,
    facts: String,
    /// Names below the title that open a page.
    by: Vec<ArtistRef>,
}

/// Cover, name, facts and the buttons. Returns how high it is.
fn head(ui: &mut Ui, m: &mut Model, a: Rect, h: &Head, list: &SongList, tracks: &[Track], menu: Option<Item>) -> f32 {
    let theme = ui.theme;
    ui.paint.shadow(rect(a.x, a.y + 6., 132., 132.), 10., 18., Color::BLACK.alpha(0.5));
    ui.cover(rect(a.x, a.y, 132., 132.), 10., art_url(h.art, 132.), h.icon);
    let x = a.x + 156.;
    let w = a.w - 156.;
    let mut size = 30.;
    while size > 18. && ui.paint.measure(h.title, Font::bold(size)) > w {
        size -= 2.;
    }
    ui.paint.text(rect(x, a.y, w, 40.), h.title, Font::bold(size), theme.text);
    let mut line = rect(x, a.y + 42., w, 20.);
    for (i, artist) in h.by.iter().take(4).enumerate() {
        if i > 0 {
            let used = ui.paint.text(line, ", ", Font::regular(13.5), theme.second) + 3.;
            line.cut_left(used);
        }
        let used = ui.paint.measure(&artist.name, Font::medium(13.5));
        if artist.uri.is_empty() {
            ui.paint.text(line, &artist.name, Font::medium(13.5), theme.text);
        } else if link(ui, Id::new(("by", i)), line, &artist.name, Font::medium(13.5), theme.text.alpha(0.9)).clicked {
            m.open(&artist.uri);
        }
        line.cut_left(used);
    }
    if !h.by.is_empty() {
        let used = ui.paint.text(line, "  ·  ", Font::regular(13.5), theme.second);
        line.cut_left(used);
    }
    ui.paint.text(line, &h.facts, Font::regular(13.5), theme.second);
    let mine = m.state.context_uri == list.uri && m.state.now_playing.is_some();
    let y = a.y + 110.;
    // An empty playlist has nothing to play.
    let bare = tracks.is_empty() && list.uri.contains(":playlist:");
    if !bare {
        ui.faded(if tracks.is_empty() { 0.4 } else { 1. }, |ui| {
            let playing = mine && m.state.is_playing();
            if play_button(ui, Id::new("play page"), (x + 22., y), 22., playing, mine && m.state.audio_loading && m.state.playing).clicked && !tracks.is_empty() {
                if mine {
                    m.send(PlayerCommand::TogglePause);
                } else {
                    let index = if m.state.shuffle { any(tracks.len()) } else { 0 };
                    m.play_songs(list.label.clone(), list.uri.clone(), tracks.to_vec(), index);
                }
            }
        });
    }
    let mut next = if bare { x - 8. } else { x + 54. };
    let mut place = || {
        next += 50.;
        rect(next - 50., y - 20., 40., 40.)
    };
    if !bare && icon_button(ui, Id::new("shuffle page"), place(), Icon::Shuffle, 22., m.state.shuffle, t(T::Shuffle)).clicked {
        let on = !m.state.shuffle;
        m.send(PlayerCommand::SetShuffle(on));
        if on && !mine && !tracks.is_empty() {
            m.play_songs(list.label.clone(), list.uri.clone(), tracks.to_vec(), any(tracks.len()));
        }
    }
    let can_save = list.playlist.is_none() && list.uri.starts_with("spotify:") && list.uri != LIKED_SONGS;
    if can_save {
        let saved = m.is_saved(&list.uri) == Some(true);
        let icon = if saved { Icon::Check } else { Icon::Plus };
        if icon_button(ui, Id::new("save page"), place(), icon, 22., saved, t(if saved { T::RemoveFromLibrary } else { T::AddToLibrary })).clicked {
            m.set_saved(&list.uri, !saved);
        }
    }
    if let Some(item) = menu {
        let at = place();
        if icon_button(ui, Id::new("more page"), at, Icon::More, 20., false, t(T::More)).clicked {
            open_menu_at(ui, m, item, (at.x, at.bottom()));
        }
    }
    132.
}

/// Any number below this.
pub fn any(count: usize) -> usize {
    use std::hash::{BuildHasher, RandomState};
    (RandomState::new().hash_one(count) % count.max(1) as u64) as usize
}

pub fn facts(count: usize, tracks: &[Track], whole: bool) -> String {
    let ms: u64 = tracks.iter().map(|t| t.duration_ms).sum();
    let mut out = texts::songs(count as u64);
    if whole && ms > 0 {
        out += ", ";
        out += &texts::duration(ms);
    }
    out
}

fn order_name(order: SongOrder) -> &'static str {
    t(match order {
        SongOrder::Own => T::CustomOrder,
        SongOrder::Title => T::Title,
        SongOrder::Artist => T::Artist,
        SongOrder::Album => T::Album,
        SongOrder::Added => T::Added,
        SongOrder::Length => T::Time,
    })
}

fn order_button(ui: &mut Ui, m: &mut Model, area: Rect) {
    let id = Id::new("song order");
    let r = ui.button(id, area);
    let glow = ui.glow(id, r.hovered);
    let theme = ui.theme;
    ui.paint.fill(area, 8., theme.button.mix(Color::WHITE.alpha(0.12), glow));
    ui.paint.text(rect(area.x + 15., area.y, area.w - 48., area.h), order_name(m.settings.song_order), Font::medium(14.), theme.text);
    ui.paint.icon(rect(area.right() - 34., area.y, 30., area.h), Icon::UpDown, 15., theme.second);
    if r.clicked {
        open_menu_at(ui, m, Item::SongSort, (area.x, area.bottom() + 4.));
    }
}

fn playlist(ui: &mut Ui, m: &mut Model, area: Rect, p: &Arc<Playlist>) {
    let liked = m.route == Route::Liked;
    let own = !liked && m.is_own(p);
    let name = if liked { t(T::LikedSongs).to_owned() } else { p.name.clone() };
    let uri = if liked { LIKED_SONGS.to_owned() } else { p.uri.clone() };
    let list = SongList { label: name.clone(), uri: uri.clone(), playlist: own.then(|| uri.clone()), album: false, added: true };
    page(ui, m, area, |ui, m, a| {
        let whole = p.tracks.next.is_none();
        let mut say = facts(p.tracks.total.max(p.tracks.items.len()), &p.tracks.items, whole);
        if !p.owner.is_empty() && !own && !liked {
            say = format!("{}  ·  {say}", p.owner);
        }
        let h = Head { art: &p.art, icon: if liked { Icon::Heart } else { Icon::Note }, title: &name, facts: say, by: Vec::new() };
        let c = Card { kind: if liked { Kind::LikedSongs } else { Kind::Playlist }, uri: uri.clone(), title: name.clone(), art: p.art.clone(), ..Default::default() };
        let mut y = a.y + head(ui, m, a, &h, &list, &p.tracks.items, Some(Item::Card(c))) + 12.;
        if !p.description.is_empty() {
            y += ui.paint.paragraph(rect(a.x, y, a.w.min(900.), 60.), &p.description, Font::regular(13.5), ui.theme.second, 3, Align::Left) + 6.;
        }
        y += 7.;
        if p.tracks.items.is_empty() {
            let (title, text) = if liked { (T::NoLikes, T::NoLikesWhy) } else { (T::EmptyPlaylist, T::EmptyPlaylistWhy) };
            if notice(ui, rect(a.x, y, a.w, 340.), h.icon, t(title), t(text), Some(t(T::FindSongs))) {
                m.go(Route::Search);
            }
            return y - a.y + 340.;
        }
        order_button(ui, m, rect(a.x, y, 240., 36.));
        let w = (a.w - 260.).clamp(0., 280.);
        if w > 120. {
            let mut text = std::mem::take(&mut m.song_text);
            search_box(ui, Id::new("song search"), rect(a.right() - w, y, w, 36.), &mut text, t(T::SearchHere));
            m.song_text = text;
        }
        y += 46.;
        let order = arrange(&p.tracks.items, m.settings.song_order, &m.song_text);
        y += song_heads(ui, rect(a.x, y, a.w, 0.), &list);
        if order.as_ref().is_some_and(Vec::is_empty) {
            notice(ui, rect(a.x, y, a.w, 300.), Icon::Search, t(T::NothingFound), "", None);
            return y - a.y + 300.;
        }
        y += songs(ui, m, Id::new("songs"), rect(a.x, y, a.w, 0.), &list, &p.tracks.items, order.as_deref());
        if !whole {
            spinner(ui, rect(a.center().0 - 12., y + 16., 24., 24.), ui.theme.second);
            y += 56.;
        }
        y - a.y
    });
}

fn album(ui: &mut Ui, m: &mut Model, area: Rect, al: &Arc<Album>) {
    let list = SongList { label: al.name.clone(), uri: al.uri.clone(), playlist: None, album: true, added: false };
    page(ui, m, area, |ui, m, a| {
        let mut say = texts::album_type(al.kind).to_owned();
        if let Some(year) = al.year {
            say += &format!("  ·  {year}");
        }
        say += &format!("  ·  {}", facts(al.tracks.total.max(al.tracks.items.len()), &al.tracks.items, al.tracks.next.is_none()));
        let h = Head { art: &al.art, icon: Icon::Note, title: &al.name, facts: say, by: al.artists.clone() };
        let c = Card { kind: Kind::Album, uri: al.uri.clone(), title: al.name.clone(), art: al.art.clone(), ..Default::default() };
        let mut y = a.y + head(ui, m, a, &h, &list, &al.tracks.items, Some(Item::Card(c))) + 24.;
        y += song_heads(ui, rect(a.x, y, a.w, 0.), &list);
        y += songs(ui, m, Id::new("songs"), rect(a.x, y, a.w, 0.), &list, &al.tracks.items, None);
        y += 24.;
        if !al.date.is_empty() {
            ui.paint.text(rect(a.x, y, a.w, 20.), &texts::date(&al.date), Font::regular(13.), ui.theme.second);
            y += 22.;
        }
        for line in al.copyright.iter().chain(Some(&al.label).filter(|l| !l.is_empty() && al.copyright.is_empty())) {
            y += ui.paint.paragraph(rect(a.x, y, a.w, 40.), line, Font::regular(12.), ui.theme.third, 2, Align::Left) + 2.;
        }
        y - a.y
    });
}

// Artists.

fn artist(ui: &mut Ui, m: &mut Model, area: Rect, ar: &Arc<Artist>) {
    page(ui, m, area, |ui, m, a| {
        let theme = ui.theme;
        let top = rect(a.x, a.y, a.w, 260.);
        ui.paint.fill(top, 16., Color::hex(0x202022));
        let picture = if ar.header.is_empty() { &ar.avatar } else { &ar.header };
        if let Some(p) = picture.largest().and_then(|u| ui.pictures.get(u, (top.w * 1.3) as u32)) {
            ui.paint.picture(top, 16., p.id, p.size, Color::WHITE.alpha(p.shown * 0.9));
        }
        ui.paint.fill(top, 16., Fill::down(Color::BLACK.alpha(0.1), Color::hex(0x0b0b0e).alpha(0.9)));
        let mut size = 56.;
        let title = ar.name.to_uppercase();
        while size > 24. && ui.paint.measure(&title, Font::title(size)) > top.w - 56. {
            size -= 4.;
        }
        ui.paint.text(rect(top.x + 28., top.bottom() - 116., top.w - 56., 70.), &title, Font::title(size), Color::hex(0xfff3e6));
        if ar.monthly_listeners > 0 {
            ui.paint.text(rect(top.x + 28., top.bottom() - 46., top.w - 56., 22.), &texts::listeners(ar.monthly_listeners), Font::regular(14.), theme.text.alpha(0.85));
        }
        let mut y = top.bottom() + 20.;
        let list = SongList { label: ar.name.clone(), uri: ar.uri.clone(), playlist: None, album: false, added: false };
        let mine = m.state.context_uri == ar.uri && m.state.now_playing.is_some();
        if play_button(ui, Id::new("play page"), (a.x + 24., y + 22.), 24., mine && m.state.is_playing(), false).clicked && !ar.popular.is_empty() {
            if mine {
                m.send(PlayerCommand::TogglePause);
            } else {
                m.play_songs(ar.name.clone(), ar.uri.clone(), ar.popular.clone(), 0);
            }
        }
        let following = m.is_saved(&ar.uri) == Some(true);
        if text_button(ui, Id::new("follow"), a.x + 64., y + 2., Some(if following { Icon::Check } else { Icon::PersonAdd }), t(if following { T::Following } else { T::Follow }), false).1.clicked {
            m.set_saved(&ar.uri, !following);
        }
        y += 72.;
        if !ar.popular.is_empty() {
            heading(ui, rect(a.x, y, a.w, 34.), t(T::Popular));
            y += 44.;
            y += songs(ui, m, Id::new("popular"), rect(a.x, y, a.w, 0.), &list, &ar.popular, None) + 34.;
        }
        for (name, kinds) in [(T::Albums, &[AlbumType::Album][..]), (T::Singles, &[AlbumType::Single, AlbumType::Ep]), (T::Compilations, &[AlbumType::Compilation])] {
            let cards: Vec<Card> = ar.releases.iter().filter(|r| kinds.contains(&r.kind)).map(|r| r.card.clone()).collect();
            if !cards.is_empty() {
                y += shelf(ui, m, Id::new(("releases", name as usize)), rect(a.x, y, a.w, 0.), t(name), &cards);
            }
        }
        if !ar.featuring.is_empty() {
            y += shelf(ui, m, Id::new("featuring"), rect(a.x, y, a.w, 0.), t(T::Featuring), &ar.featuring);
        }
        y += about(ui, m, rect(a.x, y, a.w, 0.), ar);
        y - a.y
    });
}

fn about(ui: &mut Ui, m: &mut Model, a: Rect, ar: &Artist) -> f32 {
    if ar.biography.is_empty() && ar.gallery.is_empty() && ar.cities.is_empty() && ar.links.is_empty() {
        return 0.;
    }
    let _ = m;
    let theme = ui.theme;
    heading(ui, rect(a.x, a.y, a.w, 34.), t(T::About));
    let mut y = a.y + 46.;
    if !ar.gallery.is_empty() {
        let id = Id::new("gallery");
        let row = rect(a.x, y, a.w, 200.);
        let at = ui.begin_scroll(id, row, Axis::X);
        for (i, image) in ar.gallery.iter().take(20).enumerate() {
            ui.cover(rect(a.x + i as f32 * 316. - at, y, 300., 200.), 12., image.largest(), Icon::Person);
        }
        ui.end_scroll(row, ar.gallery.len().min(20) as f32 * 316. - 16.);
        y += 220.;
    }
    let text_w = if a.w > 760. && !ar.cities.is_empty() { a.w * 0.6 } else { a.w };
    let mut left = y;
    if !ar.biography.is_empty() {
        left += ui.paint.paragraph(rect(a.x, y, text_w, 0.), &ar.biography, Font::regular(14.).leading(1.55), theme.second, 40, Align::Left) + 18.;
    }
    let mut x = a.x;
    for (i, l) in ar.links.iter().enumerate() {
        let w = ui.paint.measure(&l.name, Font::medium(14.5)) + 62.;
        if x + w > a.x + text_w && x > a.x {
            x = a.x;
            left += 50.;
        }
        if text_button(ui, Id::new(("link", i)), x, left, Some(Icon::Outside), &l.name, false).1.clicked {
            open_page(&l.url);
        }
        x += w + 10.;
    }
    if !ar.links.is_empty() {
        left += 56.;
    }
    let (cx, mut right) = if text_w < a.w { (a.x + text_w + 40., y) } else { (a.x, left) };
    if ar.followers > 0 {
        ui.paint.text(rect(cx, right, 300., 24.), &texts::followers(ar.followers), Font::medium(14.5), theme.text);
        right += 34.;
    }
    for c in &ar.cities {
        ui.paint.text(rect(cx, right, 300., 20.), &format!("{}, {}", c.name, c.country), Font::medium(14.), theme.text);
        ui.paint.text(rect(cx, right + 20., 300., 18.), &texts::listeners(c.listeners), Font::regular(12.5), theme.second);
        right += 50.;
    }
    left.max(right) - a.y
}

// Podcasts.

fn show(ui: &mut Ui, m: &mut Model, area: Rect, s: &Arc<ShowPage>) {
    let route = m.route.clone();
    let tracks: Vec<Track> = s.episodes.iter().map(|e| e.track.clone()).collect();
    let list = SongList { label: s.show.name.clone(), uri: s.show.uri.clone(), playlist: None, album: false, added: false };
    page(ui, m, area, |ui, m, a| {
        let theme = ui.theme;
        let kind = if s.show.is_book { Kind::Audiobook } else { Kind::Show };
        let c = Card { kind, uri: s.show.uri.clone(), title: s.show.name.clone(), art: s.show.art.clone(), ..Default::default() };
        let h = Head { art: &s.show.art, icon: Icon::Podcast, title: &s.show.name, facts: s.show.by.clone(), by: Vec::new() };
        let mut y = a.y + head(ui, m, a, &h, &list, &tracks, Some(Item::Card(c))) + 16.;
        y += ui.paint.paragraph(rect(a.x, y, a.w.min(860.), 0.), &s.show.description, Font::regular(13.5).leading(1.5), theme.second, 5, Align::Left) + 22.;
        heading(ui, rect(a.x, y, a.w, 34.), t(if s.show.is_book { T::Chapters } else { T::Episodes }));
        y += 46.;
        for (i, e) in s.episodes.iter().enumerate() {
            let row = rect(a.x, y, a.w, 108.);
            y += 116.;
            if !ui.is_visible(row) {
                continue;
            }
            let id = Id::new(("episode", i));
            let r = ui.button(id, row);
            let glow = ui.glow(id, r.hovered);
            ui.paint.outline(row, 12., Color::WHITE.alpha(0.02 + 0.05 * glow), 1., theme.line);
            let now = m.state.now_playing.as_ref().is_some_and(|n| n.uri == e.track.uri);
            ui.cover(rect(row.x + 12., row.y + 12., 84., 84.), 8., art_url(&e.track.art, 84.), Icon::Podcast);
            let w = row.w - 190.;
            ui.paint.text(rect(row.x + 112., row.y + 10., w, 22.), &e.track.title, Font::medium(14.5), if now { theme.accent } else { theme.text });
            ui.paint.paragraph(rect(row.x + 112., row.y + 34., w, 40.), &e.description, Font::regular(13.), theme.second, 2, Align::Left);
            let when = format!("{}  ·  {}", texts::date(&e.date), texts::duration(e.track.duration_ms));
            ui.paint.text(rect(row.x + 112., row.y + 78., w, 18.), &when, Font::regular(12.5), theme.third);
            if play_button(ui, id.with("play"), (row.right() - 40., row.center().1), 19., now && m.state.is_playing(), false).clicked {
                if now {
                    m.send(PlayerCommand::TogglePause);
                } else {
                    m.play_songs(list.label.clone(), list.uri.clone(), tracks.clone(), i);
                }
            }
            if r.clicked {
                m.open(&e.track.uri);
            }
            if ui.right_clicked_in(row) {
                open_menu(ui, m, Item::Song { track: e.track.clone(), playlist: None, index: i });
            }
        }
        y - a.y
    });
    if s.next.is_some() && near_end(ui, &route) {
        m.load_more(route);
    }
}

fn episode(ui: &mut Ui, m: &mut Model, area: Rect, e: &Arc<Episode>) {
    page(ui, m, area, |ui, m, a| {
        let list = SongList { label: e.track.title.clone(), uri: e.track.uri.clone(), playlist: None, album: false, added: false };
        let by = e.track.album.iter().map(|s| ArtistRef { uri: s.uri.clone(), name: s.name.clone() }).collect();
        let h = Head { art: &e.track.art, icon: Icon::Podcast, title: &e.track.title, facts: format!("{}  ·  {}", texts::date(&e.date), texts::duration(e.track.duration_ms)), by };
        let item = Item::Song { track: e.track.clone(), playlist: None, index: 0 };
        let y = head(ui, m, a, &h, &list, std::slice::from_ref(&e.track), Some(item)) + 28.;
        y + ui.paint.paragraph(rect(a.x, a.y + y, a.w.min(820.), 0.), &e.description, Font::regular(14.5).leading(1.6), ui.theme.second, 0, Align::Left)
    });
}

// Browsing, the library and search.

fn sections(ui: &mut Ui, m: &mut Model, area: Rect, title: &str, all: &Arc<Vec<Section>>) {
    page(ui, m, area, |ui, m, a| {
        heading(ui, rect(a.x, a.y, a.w, 34.), title);
        let mut y = a.y + 50.;
        for (i, s) in all.iter().filter(|s| !s.cards.is_empty()).enumerate() {
            if s.cards.iter().all(|c| c.kind == Kind::Genre) {
                y += genres(ui, m, rect(a.x, y, a.w, 0.), &s.title, &s.cards) + 24.;
            } else {
                y += shelf(ui, m, Id::new(("section", i)), rect(a.x, y, a.w, 0.), &s.title, &s.cards);
            }
        }
        y - a.y
    });
}

fn genres(ui: &mut Ui, m: &mut Model, a: Rect, title: &str, cards: &[Card]) -> f32 {
    let mut y = a.y;
    if !title.is_empty() {
        heading(ui, rect(a.x, y, a.w, 34.), title);
        y += 46.;
    }
    let columns = (a.w / 210.).floor().max(2.);
    let w = (a.w + 14.) / columns - 14.;
    for (i, c) in cards.iter().enumerate() {
        let place = rect(a.x + (i % columns as usize) as f32 * (w + 14.), y + (i / columns as usize) as f32 * 104., w, 90.);
        if !ui.is_visible(place) {
            continue;
        }
        let id = Id::new(("genre", title, i));
        let r = ui.button(id, place);
        let glow = ui.glow(id, r.hovered);
        // Their own colors, but dark, so that the page stays calm.
        let color = Color::hex(c.color.unwrap_or(0x3a3a40)).mix(Color::hex(0x141418), 0.55 - 0.2 * glow);
        ui.paint.fill(place, 10., Fill::slope(color, color.mix(Color::BLACK, 0.35)));
        ui.paint.paragraph(rect(place.x + 14., place.y + 12., w - 28., 60.), &c.title, Font::bold(15.), ui.theme.text, 2, Align::Left);
        if r.clicked {
            m.search.text = c.title.clone();
            m.search_now();
        }
    }
    y - a.y + (cards.len() as f32 / columns).ceil() * 104.
}

/// The items in the order the user chose, pinned ones first.
pub fn ordered(items: &[LibraryItem], order: Order) -> Vec<LibraryItem> {
    let mut out = items.to_vec();
    match order {
        Order::Own => {}
        Order::Recent => out.sort_by(|a, b| latest(b).cmp(latest(a))),
        Order::Added => out.sort_by(|a, b| b.added_at.cmp(&a.added_at)),
        Order::Name => out.sort_by_cached_key(|i| i.card.title.to_lowercase()),
        Order::Creator => out.sort_by_cached_key(|i| (i.card.subtitle.to_lowercase(), i.card.title.to_lowercase())),
    }
    out.sort_by_key(|i| !i.pinned);
    out
}

fn latest(i: &LibraryItem) -> &str {
    i.played_at.as_str().max(i.added_at.as_str())
}

pub fn order_text(order: Order) -> &'static str {
    t(match order {
        Order::Recent => T::OrderRecent,
        Order::Added => T::OrderAdded,
        Order::Name => T::OrderName,
        Order::Creator => T::OrderCreator,
        Order::Own => T::CustomOrder,
    })
}

fn library(ui: &mut Ui, m: &mut Model, area: Rect) {
    let items = m.library.clone();
    page(ui, m, area, |ui, m, a| {
        ui.paint.text(rect(a.x, a.y, 300., 40.), t(T::Library), Font::bold(28.), ui.theme.text);
        let mut x = a.right() - 40.;
        for (icon, tip, what) in [(Icon::Plus, T::Create, 0), (if m.settings.library_as_list { Icon::Grid } else { Icon::List }, T::ViewAs, 1), (Icon::Sort, T::Sort, 2)] {
            let place = rect(x, a.y, 40., 40.);
            if icon_button(ui, Id::new(("library", what)), place, icon, 19., false, t(tip)).clicked {
                match what {
                    0 => open_menu_at(ui, m, Item::New, (place.x, place.bottom())),
                    1 => {
                        m.settings.library_as_list ^= true;
                        m.settings.save_soon();
                    }
                    _ => open_menu_at(ui, m, Item::LibrarySort, (place.x, place.bottom())),
                }
            }
            x -= 42.;
        }
        let w = (a.w - 420.).clamp(0., 260.);
        if w > 120. {
            let mut text = std::mem::take(&mut m.library_text);
            search_box(ui, Id::new("library search"), rect(x + 32. - w, a.y + 2., w, 36.), &mut text, t(T::SearchHere));
            m.library_text = text;
            if !m.settings.library_as_list {
                let s = rect(x - w - 100., a.y, 100., 40.);
                if s.x > a.x + 180. {
                    if let Some(v) = ui.slider(Id::new("cover size"), s, (m.settings.cover_size - 120.) / 140.) {
                        m.settings.cover_size = 120. + v * 140.;
                        m.settings.save_soon();
                    }
                }
            }
        }
        let kinds = [None, Some(Kind::Playlist), Some(Kind::Album), Some(Kind::Artist), Some(Kind::Show)];
        let names = [T::All, T::Playlists, T::Albums, T::Artists, T::Podcasts].map(t);
        let chosen = kinds.iter().position(|k| *k == m.library_filter).unwrap_or(0);
        if let Some(i) = chips(ui, Id::new("library chips"), rect(a.x, a.y + 52., a.w, 34.), &names, chosen) {
            m.library_filter = kinds[i];
        }
        let below = rect(a.x, a.y + 106., a.w, a.h - 106.);
        match &items {
            Load::Waiting => {
                grid_placeholders(ui, below, m.settings.cover_size);
                a.h
            }
            Load::Failed => {
                if notice(ui, below, Icon::Warning, t(T::CantLoad), t(T::CantLoadWhy), Some(t(T::TryAgain))) {
                    m.library = Load::Waiting;
                    m.load_library();
                }
                a.h
            }
            Load::Ready(items) => 106. + library_items(ui, m, below, items),
        }
    });
}

fn library_items(ui: &mut Ui, m: &mut Model, a: Rect, items: &[LibraryItem]) -> f32 {
    let wanted = Wanted::new(&m.library_text);
    let filter = m.library_filter;
    let fits = |i: &LibraryItem| {
        let kind = filter.is_none_or(|k| i.card.kind == k || k == Kind::Playlist && matches!(i.card.kind, Kind::LikedSongs | Kind::Folder) || k == Kind::Show && matches!(i.card.kind, Kind::YourEpisodes | Kind::Audiobook));
        kind && (wanted.is_in(&i.card.title) || wanted.is_in(&i.card.subtitle))
    };
    let chosen: Vec<LibraryItem> = ordered(items, m.settings.order).into_iter().filter(fits).collect();
    if chosen.is_empty() {
        let (title, why) = if items.is_empty() { (T::EmptyLibrary, T::EmptyLibraryWhy) } else { (T::NothingFound, T::Nothing) };
        notice(ui, rect(a.x, a.y, a.w, 380.), Icon::Library, t(title), if items.is_empty() { t(why) } else { "" }, None);
        return 380.;
    }
    if m.settings.library_as_list {
        for (i, item) in chosen.iter().enumerate() {
            let row = rect(a.x, a.y + i as f32 * 62., a.w, 58.);
            let r = Recent { card: item.card.clone(), day: None };
            recent_row(ui, m, Id::new(("library row", i)), row, &r, false);
        }
        return chosen.len() as f32 * 62.;
    }
    let cards: Vec<Card> = chosen.into_iter().map(|i| i.card).collect();
    grid(ui, m, Id::new("library grid"), a, m.settings.cover_size, &cards)
}

fn folder(ui: &mut Ui, m: &mut Model, area: Rect, items: &Arc<Vec<LibraryItem>>) {
    let Route::Folder(uri) = m.route.clone() else { return };
    let name = m.library.ready().and_then(|l| l.iter().find(|i| i.card.uri == uri).map(|i| i.card.title.clone())).unwrap_or_default();
    page(ui, m, area, |ui, m, a| {
        ui.paint.text(rect(a.x, a.y, a.w - 60., 40.), &name, Font::bold(28.), ui.theme.text);
        let place = rect(a.right() - 40., a.y, 40., 40.);
        if icon_button(ui, Id::new("folder more"), place, Icon::More, 20., false, t(T::More)).clicked {
            open_menu_at(ui, m, Item::Card(Card { kind: Kind::Folder, uri: uri.clone(), title: name.clone(), ..Default::default() }), (place.x, place.bottom()));
        }
        if items.is_empty() {
            notice(ui, rect(a.x, a.y + 60., a.w, 380.), Icon::Folder, t(T::EmptyFolder), t(T::EmptyFolderWhy), None);
            return 440.;
        }
        let cards: Vec<Card> = items.iter().map(|i| i.card.clone()).collect();
        60. + grid(ui, m, Id::new("folder grid"), rect(a.x, a.y + 60., a.w, a.h), m.settings.cover_size, &cards)
    });
}

pub fn search_kind(kind: SearchKind) -> &'static str {
    t(match kind {
        SearchKind::Tracks => T::Songs,
        SearchKind::Albums => T::Albums,
        SearchKind::Artists => T::Artists,
        SearchKind::Playlists => T::Playlists,
        SearchKind::Users => T::Profiles,
        SearchKind::Podcasts => T::Podcasts,
        SearchKind::Audiobooks => T::Audiobooks,
        SearchKind::Episodes => T::Episodes,
        SearchKind::Authors => T::Authors,
    })
}

fn found_songs(cards: &[Card]) -> Vec<Track> {
    cards.iter().filter_map(|c| c.track.as_deref().cloned()).collect()
}

fn search(ui: &mut Ui, m: &mut Model, area: Rect) {
    if m.search.term.is_empty() {
        return page(ui, m, area, |ui, m, a| {
            heading(ui, rect(a.x, a.y, a.w, 34.), t(T::Search));
            notice(ui, rect(a.x, a.y + 34., a.w, 300.), Icon::Search, t(T::SearchStart), t(T::SearchStartWhy), None);
            if text_button(ui, Id::new("to browse"), a.center().0 - 70., a.y + 300., Some(Icon::Grid), t(T::Browse), false).1.clicked {
                m.go(Route::Browse);
            }
            360.
        });
    }
    let results = match &m.search.results {
        Load::Ready(r) => r.clone(),
        Load::Failed => {
            if notice(ui, area, Icon::Warning, t(T::CantLoad), t(T::CantLoadWhy), Some(t(T::TryAgain))) {
                m.search_now();
            }
            return;
        }
        Load::Waiting => {
            return page(ui, m, area, |ui, _, a| {
                placeholder(ui, rect(a.x, a.y, 300., 32.), 16.);
                songs_placeholder(ui, rect(a.x, a.y + 90., a.w, a.h), 9);
                a.h
            })
        }
    };
    let groups: Vec<_> = results.groups.iter().filter(|g| !g.1.items.is_empty()).collect();
    if groups.is_empty() && results.best.is_empty() {
        let text = texts::fill(T::NothingFor, &m.search.term);
        notice(ui, area, Icon::Search, t(T::NothingFound), &text, None);
        return;
    }
    let route = m.route.clone();
    page(ui, m, area, |ui, m, a| {
        let mut names = vec![t(T::All)];
        names.extend(groups.iter().map(|g| search_kind(g.0)));
        let chosen = m.search.kind.and_then(|k| groups.iter().position(|g| g.0 == k)).map_or(0, |i| i + 1);
        if let Some(i) = chips(ui, Id::new("search chips"), rect(a.x, a.y, a.w, 34.), &names, chosen) {
            m.search.kind = (i > 0).then(|| groups[i - 1].0);
        }
        let mut y = a.y + 54.;
        let label = texts::fill(T::SearchFor, &m.search.term);
        let list = SongList { label, uri: String::new(), playlist: None, album: false, added: false };
        if let Some((kind, page)) = m.search.kind.and_then(|k| groups.iter().find(|g| g.0 == k)) {
            let area = rect(a.x, y, a.w, 0.);
            y += if *kind == SearchKind::Tracks {
                songs(ui, m, Id::new("found songs"), area, &list, &found_songs(&page.items), None)
            } else {
                grid(ui, m, Id::new("found grid"), area, 184., &page.items)
            };
            return y - a.y;
        }
        let tracks = groups.iter().find(|g| g.0 == SearchKind::Tracks).map(|g| found_songs(&g.1.items)).unwrap_or_default();
        if let Some(best) = results.best.first() {
            let beside = a.w > 820. && !tracks.is_empty();
            let w = if beside { 340. } else { a.w.min(420.) };
            heading(ui, rect(a.x, y, w, 34.), t(T::BestMatch));
            let place = rect(a.x, y + 46., w, 220.);
            best_match(ui, m, place, best);
            if beside {
                let x = a.x + w + 28.;
                heading(ui, rect(x, y, 300., 34.), t(T::Songs));
                songs(ui, m, Id::new("found songs"), rect(x, y + 44., a.right() - x, 0.), &list, &tracks[..tracks.len().min(4)], None);
            }
            y += 46. + 220. + 34.;
            if !beside && !tracks.is_empty() {
                heading(ui, rect(a.x, y, 300., 34.), t(T::Songs));
                y += 44.;
                y += songs(ui, m, Id::new("found songs"), rect(a.x, y, a.w, 0.), &list, &tracks[..tracks.len().min(4)], None) + 30.;
            }
        }
        for (kind, page) in groups.iter().filter(|g| g.0 != SearchKind::Tracks) {
            y += shelf(ui, m, Id::new(("found", kind)), rect(a.x, y, a.w, 0.), search_kind(*kind), &page.items);
        }
        y - a.y
    });
    if let Some(kind) = m.search.kind {
        if near_end(ui, &route) {
            m.search_more(kind);
        }
    }
}

fn best_match(ui: &mut Ui, m: &mut Model, place: Rect, best: &Card) {
    let id = Id::new("best");
    let r = ui.button(id, place);
    let glow = ui.glow(id, r.hovered);
    let theme = ui.theme;
    ui.paint.outline(place, 14., Color::WHITE.alpha(0.05 + 0.04 * glow), 1., theme.line);
    ui.cover(rect(place.x + 22., place.y + 22., 104., 104.), if best.kind.is_round() { 52. } else { 9. }, art_url(&best.art, 104.), icon_of(best.kind));
    ui.paint.text(rect(place.x + 22., place.y + 138., place.w - 100., 34.), &best.title, Font::bold(23.), theme.text);
    let under = if best.subtitle.is_empty() { texts::kind(best.kind).to_owned() } else { format!("{}  ·  {}", texts::kind(best.kind), best.subtitle) };
    ui.paint.text(rect(place.x + 22., place.y + 174., place.w - 100., 20.), &under, Font::regular(13.5), theme.second);
    let playing = m.state.context_uri == best.uri && m.state.is_playing();
    if play_button(ui, id.with("play"), (place.right() - 44., place.bottom() - 42.), 23., playing, false).clicked {
        m.play_card(best);
    }
    if r.clicked {
        m.choose_found(best);
    }
    if ui.right_clicked_in(place) {
        open_menu(ui, m, match &best.track {
            Some(track) => Item::Song { track: (**track).clone(), playlist: None, index: 0 },
            None => Item::Card(best.clone()),
        });
    }
}

// The rest.

fn local_files(ui: &mut Ui, m: &mut Model, area: Rect) {
    let tracks = m.local.clone();
    let list = SongList { label: t(T::LocalFiles).to_owned(), uri: "local".into(), playlist: None, album: false, added: false };
    page(ui, m, area, |ui, m, a| {
        if m.settings.folders.is_empty() {
            ui.paint.text(rect(a.x, a.y, a.w, 40.), t(T::LocalFiles), Font::bold(28.), ui.theme.text);
            if notice(ui, rect(a.x, a.y + 40., a.w, 400.), Icon::Folder, t(T::NoFolders), t(T::NoFoldersWhy), Some(t(T::AddFolder))) {
                m.choose_folder();
            }
            return 460.;
        }
        let none = ImageSet::default();
        let art = tracks.iter().map(|t| &t.art).find(|a| !a.is_empty()).unwrap_or(&none);
        let h = Head { art, icon: Icon::Folder, title: t(T::LocalFiles), facts: facts(tracks.len(), &tracks, true), by: Vec::new() };
        let mut y = a.y + head(ui, m, a, &h, &list, &tracks, None) + 16.;
        let (end, r) = text_button(ui, Id::new("add folder"), a.x, y, Some(Icon::Plus), t(T::AddFolder), false);
        if r.clicked {
            m.choose_folder();
        }
        if text_button(ui, Id::new("scan"), end + 10., y, Some(Icon::Refresh), t(T::Refresh), false).1.clicked {
            m.scan_local();
        }
        let w = (a.right() - end - 200.).clamp(0., 260.);
        if w > 120. {
            let mut text = std::mem::take(&mut m.song_text);
            search_box(ui, Id::new("song search"), rect(a.right() - w, y + 2., w, 36.), &mut text, t(T::SearchHere));
            m.song_text = text;
        }
        y += 56.;
        if !m.local_ready {
            spinner(ui, rect(a.center().0 - 14., y + 40., 28., 28.), ui.theme.second);
            return y - a.y + 100.;
        }
        if tracks.is_empty() {
            notice(ui, rect(a.x, y, a.w, 320.), Icon::Note, t(T::NothingFound), t(T::NoMusicInFolders), None);
            return y - a.y + 320.;
        }
        let order = arrange(&tracks, m.settings.song_order, &m.song_text);
        y += song_heads(ui, rect(a.x, y, a.w, 0.), &list);
        y += songs(ui, m, Id::new("songs"), rect(a.x, y, a.w, 0.), &list, &tracks, order.as_deref());
        y - a.y
    });
}

/// Somebody else's page.
fn person(ui: &mut Ui, m: &mut Model, area: Rect, p: &Arc<Profile>) {
    page(ui, m, area, |ui, m, a| {
        ui.cover(rect(a.x, a.y, 132., 132.), 66., art_url(&p.avatar, 132.), Icon::Person);
        let x = a.x + 156.;
        ui.paint.text(rect(x, a.y + 12., a.w - 156., 40.), &p.name, Font::bold(30.), ui.theme.text);
        ui.paint.text(rect(x, a.y + 54., a.w - 156., 20.), &texts::followers(p.followers), Font::regular(14.), ui.theme.second);
        if p.can_follow && !p.own {
            let text = t(if p.followed { T::Following } else { T::Follow });
            if text_button(ui, Id::new("follow person"), x, a.y + 88., Some(if p.followed { Icon::Check } else { Icon::PersonAdd }), text, false).1.clicked {
                m.follow_person(&p.uri, !p.followed);
            }
        }
        let mut y = a.y + 160.;
        if !p.bio.is_empty() {
            y += ui.paint.paragraph(rect(a.x, y, a.w.min(760.), 0.), &p.bio, Font::regular(14.).leading(1.5), ui.theme.second, 6, Align::Left) + 20.;
        }
        for (name, cards) in [(T::Playlists, &p.playlists), (T::Artists, &p.artists)] {
            if !cards.is_empty() {
                y += shelf(ui, m, Id::new(("person", name as usize)), rect(a.x, y, a.w, 0.), t(name), cards);
            }
        }
        y - a.y
    });
}

fn profile(ui: &mut Ui, m: &mut Model, area: Rect) {
    let account = m.account.clone().unwrap_or_default();
    let items = m.library.ready().cloned().unwrap_or_default();
    page(ui, m, area, |ui, m, a| {
        ui.cover(rect(a.x, a.y, 132., 132.), 66., art_url(&account.avatar, 132.), Icon::Person);
        ui.paint.text(rect(a.x + 156., a.y + 34., a.w - 156., 40.), &account.name, Font::bold(30.), ui.theme.text);
        let plan = match m.plan {
            Some(Plan::Premium) => "Premium",
            Some(Plan::Free) => "Free",
            _ => "",
        };
        ui.paint.text(rect(a.x + 156., a.y + 78., a.w - 156., 20.), plan, Font::regular(14.), ui.theme.second);
        let own: Vec<Card> = ordered(&items, Order::Recent).into_iter().filter(|i| i.card.kind == Kind::Playlist).map(|i| i.card).collect();
        if own.is_empty() {
            return 160.;
        }
        heading(ui, rect(a.x, a.y + 166., a.w, 34.), t(T::Playlists));
        212. + grid(ui, m, Id::new("profile grid"), rect(a.x, a.y + 212., a.w, 0.), 184., &own)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_is_sorted_with_pins_first() {
        let item = |title: &str, added: &str, played: &str, pinned: bool| LibraryItem {
            card: Card { title: title.into(), ..Default::default() },
            pinned,
            added_at: added.into(),
            played_at: played.into(),
            count: None,
        };
        let all = [item("b", "2026-01-01", "2026-05-01", false), item("a", "2026-03-01", "", false), item("c", "2025-01-01", "", true)];
        let names = |order| ordered(&all, order).iter().map(|i| i.card.title.clone()).collect::<String>();
        assert_eq!(names(Order::Recent), "cba");
        assert_eq!(names(Order::Added), "cab");
        assert_eq!(names(Order::Name), "cab");
        assert_eq!(names(Order::Own), "cba");
    }

    #[test]
    fn the_banner_takes_the_mixes() {
        let mix = |n: &str| Card { kind: Kind::Playlist, uri: format!("spotify:playlist:37i9dQZF1E{n}"), ..Default::default() };
        let other = Section { title: "Other".into(), cards: vec![Card::default()], ..Default::default() };
        let h = Home { sections: vec![other.clone(), Section { cards: vec![mix("1"), mix("2"), mix("3")], ..Default::default() }], ..Default::default() };
        let (mixes, rest) = sort_home(&h);
        assert_eq!((mixes.len(), rest), (3, vec![other]));
        assert_eq!(sort_home(&Home::default()), (vec![], vec![]));
    }
}
