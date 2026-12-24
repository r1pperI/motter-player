//! What is around the pages: the column at the left, the bars above and below, the panel at the
//! right, the large and the small player, and the keyboard.

use crate::model::*;
use crate::parts::*;
use crate::settings::{Highlight, Settings};
use crate::texts::{self, t, T};
use crate::{menus, pages, start};
use motter_core::brand;
use motter_core::catalog::*;
use motter_core::lyrics::{Lyrics, Timing};
use motter_player_engine::engine::PlayerCommand;
use motter_player_engine::queue::RepeatMode;
use motter_ui::window::{App, Place};
use motter_ui::*;
use std::time::Duration;

pub const TOP: f32 = 62.;
pub const BOTTOM: f32 = 104.;
const FOLDED: f32 = 78.;

pub struct Shell {
    pub m: Model,
    pub emblem: Option<(TextureId, (u32, u32))>,
    /// Asked by the tray or a second start.
    pub wanted: Option<std::sync::mpsc::Receiver<Wanted>>,
    #[cfg(windows)]
    pub desk: Option<crate::desk::Desk>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// Only Windows has the tray so far.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Wanted {
    Show,
    TogglePause,
    SetPaused(bool),
    Seek(u64),
    Next,
    Previous,
    Quit,
}

impl App for Shell {
    fn frame(&mut self, ui: &mut Ui) {
        for wanted in self.wanted.iter().flat_map(|w| w.try_iter()).collect::<Vec<_>>() {
            match wanted {
                Wanted::Show => ui.commands.push(WindowCommand::Show),
                Wanted::TogglePause => self.m.send(PlayerCommand::TogglePause),
                Wanted::SetPaused(paused) => self.m.send(PlayerCommand::SetPaused(paused)),
                Wanted::Seek(ms) => self.m.send(PlayerCommand::SeekMs(ms)),
                Wanted::Next => self.m.send(PlayerCommand::Next),
                Wanted::Previous => self.m.send(PlayerCommand::Previous),
                Wanted::Quit => {
                    self.m.quitting = true;
                    ui.commands.push(WindowCommand::Quit);
                }
            }
        }
        let m = &mut self.m;
        ui.still = m.settings.still;
        m.news(ui);
        if let Some(wait) = m.settings.save_due(ui.now) {
            ui.repaint_in(wait);
        }
        if self.emblem.is_none() {
            self.emblem = Image::decode(include_bytes!("../../emblem/motter.png"), 256, true).map(|i| {
                let size = (i.width, i.height);
                (ui.paint.add_texture(i), size)
            });
        }
        draw(ui, m, self.emblem);
        m.wishes(ui);
        #[cfg(windows)]
        self.tell_desk();
    }

    fn zoom(&self) -> f32 {
        self.m.settings.zoom as f32 / 100.
    }

    fn frame_limit(&self) -> Option<u32> {
        self.m.settings.frame_limit
    }

    fn closing(&mut self) -> bool {
        self.m.remember();
        !self.m.settings.close_to_tray || self.m.quitting || self.wanted.is_none()
    }

    fn moved(&mut self, place: Place) {
        if !self.m.mini {
            self.m.settings.window = Some(crate::settings::Window(place));
            self.m.settings.save_soon();
        }
    }
}

#[cfg(windows)]
impl Shell {
    /// What Windows shows: only when something changed, not for every step of the position.
    fn tell_desk(&self) {
        let (Some(desk), s) = (&self.desk, &self.m.state) else { return };
        let song = s.now_playing.as_ref();
        let text = |f: fn(&Track) -> &str| song.map_or(String::new(), |t| f(t).to_owned());
        desk.show(crate::desk::Now {
            title: text(|t| &t.title),
            artist: text(|t| &t.artist_names),
            album: text(|t| t.album.as_ref().map_or("", |a| &a.name)),
            cover: text(|t| t.art.for_side(300).unwrap_or_default()),
            playing: s.is_playing(),
            position_ms: s.position_ms,
            duration_ms: s.duration_ms,
            tray: self.m.settings.close_to_tray,
            names: [t(T::Open), t(if s.is_playing() { T::Pause } else { T::Play }), t(T::Next), t(T::Previous), t(T::Quit)].map(str::to_owned),
        });
    }
}

pub fn draw(ui: &mut Ui, m: &mut Model, emblem: Option<(TextureId, (u32, u32))>) {
    if m.settings.language.is_none() || !m.signed_in && !m.without_account {
        window_bar(ui, rect(0., 0., ui.width, TOP), true);
        start::draw(ui, m, emblem);
        toast(ui, m);
        return;
    }
    keyboard(ui, m);
    if m.mini {
        mini(ui, m);
        menus::draw(ui, m);
        return;
    }
    if m.expanded {
        expanded(ui, m);
        menus::draw(ui, m);
        toast(ui, m);
        return;
    }
    let folded = m.settings.column_folded || ui.width < 900.;
    let column = if folded { FOLDED } else { m.settings.column.min(ui.width * 0.4) };
    let (w, h) = (ui.width, ui.height);
    let mut page = rect(column, TOP, w - column, h - TOP - BOTTOM);
    if m.panel.is_some() {
        let over = page.w < 900.;
        let side = rect(w - 320., TOP, 320., h - TOP - BOTTOM);
        if over {
            ui.level(5, |ui| panel(ui, m, side, true));
        } else {
            page.w -= 320.;
            panel(ui, m, side, false);
        }
    }
    pages::draw(ui, m, page);
    left_column(ui, m, rect(0., 0., column, h - BOTTOM), folded, emblem);
    top_bar(ui, m, rect(column, 0., w - column, TOP));
    player_bar(ui, m, rect(0., h - BOTTOM, w, BOTTOM));
    let line = ui.theme.line;
    ui.paint.fill(rect(0., h - BOTTOM, w, 1.), 0., line);
    files(ui, m);
    dragged_song(ui, m);
    menus::draw(ui, m);
    toast(ui, m);
}

// The column at the left.

fn left_column(ui: &mut Ui, m: &mut Model, area: Rect, folded: bool, emblem: Option<(TextureId, (u32, u32))>) {
    let theme = ui.theme;
    ui.paint.fill(rect(area.right(), 0., 1., area.h), 0., theme.line);
    drag_window(ui, Id::new("column top"), rect(area.x, 0., area.w, TOP + 10.));
    let home = m.route == Route::Home;
    let id = Id::new("emblem");
    let center = (37., 39.);
    let r = ui.button(id, rect(center.0 - 27., center.1 - 27., 54., 54.));
    let grow = ui.glide(id.with("grow"), if home { 1. } else { 0. }, 14.);
    let glow = ui.glow(id, r.hovered);
    let radius = 23. + 3.5 * grow + glow;
    emblem_at(ui, center, radius, emblem);
    let ring = Color::WHITE.alpha(0.12 + 0.2 * glow).mix(theme.accent, grow);
    ui.paint.outline(rect(center.0 - radius, center.1 - radius, radius * 2., radius * 2.), radius, Color::CLEAR, 1.4 + 0.5 * grow, ring);
    ui.tip(id, &r, rect(10., 12., 54., 54.), t(T::Home));
    if r.clicked {
        m.go(Route::Home);
    }
    let mut y = 75.;
    for (route, icon, name) in [(Route::Library, Icon::Library, T::Library), (Route::Liked, Icon::Heart, T::LikedSongs), (Route::Local, Icon::Folder, T::LocalFiles)] {
        if route != Route::Local && !m.signed_in {
            continue;
        }
        let row = rect(area.x + 8., y, area.w - 16., 48.);
        let id = Id::new(("column", &route));
        let r = ui.button(id, row);
        let glow = ui.glow(id, r.hovered);
        let on = m.route == route;
        if on || glow > 0. {
            ui.paint.fill(row.pad(0., 3.), 9., Color::WHITE.alpha(if on { 0.12 } else { 0.06 * glow }));
        }
        if on {
            ui.paint.fill(rect(area.x, y + 12., 3., 24.), 1.5, theme.accent);
        }
        let color = if on || route == Route::Liked { theme.accent } else { theme.second.mix(theme.text, glow.max(if on { 1. } else { 0. })) };
        ui.paint.icon(rect(if folded { area.x + area.w / 2. - 11. } else { area.x + 23. }, y, 22., 48.), icon, 20., color);
        if folded {
            ui.tip(id, &r, row, t(name));
        } else {
            ui.paint.text(rect(area.x + 60., y, area.w - 70., 48.), t(name), Font::medium(14.5), theme.text);
        }
        if r.clicked {
            m.go(route);
        }
        y += 48.;
    }
    y += 7.;
    ui.paint.fill(rect(area.x + 16., y, area.w - 32., 1.), 0., theme.line);
    if !m.signed_in {
        return;
    }
    if folded {
        y += 10.;
    } else {
        ui.paint.text(rect(area.x + 20., y + 12., 120., 32.), t(T::Playlists), Font::regular(13.5), theme.second);
        for (icon, x, item, tip) in [(Icon::Sort, area.right() - 82., Item::LibrarySort, T::Sort), (Icon::Plus, area.right() - 48., Item::New, T::Create)] {
            let place = rect(x, y + 11., 34., 34.);
            if icon_button(ui, Id::new(("column", x.to_bits())), place, icon, 17., false, t(tip)).clicked {
                open_menu_at(ui, m, item, (place.x, place.bottom()));
            }
        }
        y += 48.;
    }
    library_list(ui, m, rect(area.x, y, area.w, area.bottom() - y), folded);
    // The edge can be dragged.
    let edge = rect(area.right() - 3., TOP, 7., area.h - TOP);
    let id = Id::new("column edge");
    let r = ui.draggable(id, edge, Cursor::Columns);
    if let (true, Some((x, _))) = (r.dragged, ui.pointer) {
        m.settings.column_folded = x < 150.;
        if !m.settings.column_folded {
            m.settings.column = x.clamp(200., 420.);
        }
        m.settings.save_soon();
    }
    if r.double_clicked {
        m.settings.column_folded ^= true;
    }
}

fn emblem_at(ui: &mut Ui, center: (f32, f32), radius: f32, emblem: Option<(TextureId, (u32, u32))>) {
    if let Some((id, size)) = emblem {
        ui.paint.picture(rect(center.0 - radius, center.1 - radius, radius * 2., radius * 2.), radius, id, size, Color::WHITE);
    }
}

fn library_list(ui: &mut Ui, m: &mut Model, area: Rect, folded: bool) {
    const HIGH: f32 = 58.;
    let theme = ui.theme;
    let id = Id::new("library list");
    let items = match &m.library {
        Load::Ready(items) => pages::ordered(items, m.settings.order),
        Load::Waiting => {
            for i in 0..((area.h / HIGH) as usize).min(8) {
                placeholder(ui, rect(area.x + 16., area.y + 6. + i as f32 * HIGH, 46., 46.), 8.);
                if !folded {
                    placeholder(ui, rect(area.x + 74., area.y + 23. + i as f32 * HIGH, 90. + (i * 31 % 50) as f32, 12.), 4.);
                }
            }
            return;
        }
        Load::Failed => {
            if link(ui, id, rect(area.x + 20., area.y, area.w - 30., 30.), t(T::TryAgain), Font::regular(13.5), theme.second).clicked {
                m.library = Load::Waiting;
                m.load_library();
            }
            return;
        }
    };
    let at = ui.begin_scroll(id, area, Axis::Y);
    let first = (at / HIGH) as usize;
    for (i, item) in items.iter().enumerate().skip(first).take((area.h / HIGH) as usize + 2) {
        let c = &item.card;
        let row = rect(area.x + 8., area.y + i as f32 * HIGH - at, area.w - 16., HIGH);
        let own = id.with(&c.uri);
        let r = ui.button(own, row);
        let glow = ui.glow(own, r.hovered);
        let on = m.route.uri() == Some(&c.uri) || m.route == Route::Liked && c.kind == Kind::LikedSongs;
        // A song that is carried here goes into the playlist.
        let mine = c.kind == Kind::Playlist;
        let target = m.drag.is_some() && mine && ui.pointer.is_some_and(|p| row.contains(p) && area.contains(p));
        if target {
            ui.paint.outline(row, 10., theme.accent.alpha(0.12), 1.5, theme.accent);
            if let Some(d) = &mut m.drag {
                d.over = Some(row);
            }
            if !ui.is_pressed() {
                if let Some(d) = m.drag.take() {
                    m.add_to_playlist(c.uri.clone(), vec![d.track.uri]);
                }
            }
        } else if on || glow > 0. {
            ui.paint.fill(row, 10., Color::WHITE.alpha(if on { 0.16 } else { 0.06 * glow }));
        }
        let cover = rect(area.x + if folded { (area.w - 46.) / 2. } else { 16. }, row.y + 6., 46., 46.);
        if c.kind == Kind::Folder {
            ui.paint.fill(cover, 8., Color::hex(0x1f1f22));
            ui.paint.icon(cover, Icon::Folder, 19., theme.accent);
        } else {
            ui.cover(cover, if c.kind.is_round() { 23. } else { 8. }, art_url(&c.art, 46.), icon_of(c.kind));
        }
        let playing = m.state.context_uri == c.uri && m.state.now_playing.is_some();
        if folded {
            ui.tip(own, &r, row, &c.title);
        } else {
            let room = row.right() - area.x - 84. - if item.pinned || playing { 20. } else { 0. };
            ui.paint.text(rect(area.x + 74., row.y, room, HIGH), &c.title, Font::medium(14.5), if playing { theme.accent } else { theme.text });
            let mark = rect(row.right() - 26., row.y, 20., HIGH);
            if playing && m.state.is_playing() {
                ui.paint.icon(mark, Icon::Wave, 14., theme.accent);
            } else if item.pinned {
                ui.paint.icon(mark, Icon::Pin, 13., theme.second);
            }
        }
        if r.clicked {
            m.open_card(c);
        }
        if r.double_clicked {
            m.play_card(c);
        }
        if ui.right_clicked_in(row) {
            open_menu(ui, m, Item::Card(c.clone()));
        }
    }
    ui.end_scroll(area, items.len() as f32 * HIGH + 8.);
}

// Above.

/// An empty part of the bar that moves the window.
fn drag_window(ui: &mut Ui, id: Id, area: Rect) {
    if !cfg!(windows) {
        return;
    }
    let r = ui.draggable(id, area, Cursor::Arrow);
    if r.double_clicked {
        ui.commands.push(WindowCommand::ToggleMaximize);
    } else if r.dragged {
        ui.commands.push(WindowCommand::Drag);
    }
}

/// The buttons of the window. Returns how wide they are.
fn window_bar(ui: &mut Ui, bar: Rect, alone: bool) -> f32 {
    if alone {
        drag_window(ui, Id::new("window bar"), bar);
    }
    if !cfg!(windows) {
        return 0.;
    }
    for (i, (icon, command)) in [(Icon::Close, WindowCommand::Close), (if ui.maximized { Icon::Restore } else { Icon::Maximize }, WindowCommand::ToggleMaximize), (Icon::Minus, WindowCommand::Minimize)].into_iter().enumerate() {
        let place = rect(bar.right() - 46. * (i as f32 + 1.), 0., 46., TOP);
        let id = Id::new(("window", i));
        let r = ui.button(id, place);
        let glow = ui.glow(id, r.hovered);
        if glow > 0. {
            let color = if i == 0 { Color::hex(0xd13438) } else { Color::WHITE.alpha(0.1) };
            ui.paint.fill(place, 0., color.alpha(glow));
        }
        ui.paint.icon(place, icon, 15., ui.theme.text);
        if r.clicked {
            ui.commands.push(command);
        }
    }
    138.
}

fn top_bar(ui: &mut Ui, m: &mut Model, bar: Rect) {
    let theme = ui.theme;
    drag_window(ui, Id::new("top bar"), bar);
    let mut right = bar.right() - window_bar(ui, bar, false);
    if right < bar.right() {
        ui.paint.fill(rect(right - 4., 20., 1., 22.), 0., theme.line);
        right -= 14.;
    } else {
        right -= 16.;
    }
    let (back, forward) = m.can_go();
    for (icon, x, can, tip) in [(Icon::Left, 13., back, T::Back), (Icon::Right, 51., forward, T::Forward)] {
        let place = rect(bar.x + x, 13., 36., 36.);
        if can {
            if icon_button(ui, Id::new(("way", x as u32)), place, icon, 18., false, t(tip)).clicked {
                if icon == Icon::Left { m.go_back() } else { m.go_forward() }
            }
        } else {
            ui.paint.icon(place, icon, 18., theme.third.alpha(0.6));
        }
    }
    // The account.
    let name = m.account.as_ref().map_or(String::new(), |a| a.name.clone());
    let name_w = if bar.w > 620. { ui.paint.measure(&name, Font::medium(14.5)).min(130.) } else { 0. };
    let whole = rect(right - name_w - 72., 11., name_w + 72., 40.);
    let id = Id::new("account");
    let r = ui.button(id, whole);
    let open = m.menu.as_ref().is_some_and(|o| matches!(o.item, Item::Account));
    let glow = ui.glow(id, r.hovered || open);
    let face = rect(whole.x, 13., 36., 36.);
    ui.paint.circle(face.center(), 18., Color::WHITE.alpha(0.12));
    let avatar = m.account.as_ref().map(|a| a.avatar.clone()).unwrap_or_default();
    match art_url(&avatar, 36.) {
        Some(url) => ui.cover(face, 18., Some(url), Icon::Person),
        None => ui.paint.icon(face, Icon::Person, 16., theme.text),
    }
    ui.paint.text(rect(whole.x + 46., 11., name_w + 1., 40.), &name, Font::medium(14.5), theme.text.mix(theme.accent, glow));
    ui.paint.icon(rect(whole.right() - 24., 11., 20., 40.), Icon::Down, 13., theme.second);
    if r.clicked {
        open_menu_at(ui, m, Item::Account, (whole.right() - 216., 57.));
    }
    let small = rect(whole.x - 46., 13., 36., 36.);
    if icon_button(ui, Id::new("mini"), small, Icon::Shrink, 18., false, t(T::MiniPlayer)).clicked {
        set_mini(ui, m, true);
    }
    let mut small = small;
    if m.has_dj && m.may_play() {
        small.x -= 42.;
        let id = Id::new("dj");
        let r = ui.button(id, small);
        let glow = ui.glow(id, r.hovered);
        let ring = small.middle(26., 26.);
        ui.paint.shadow(ring, 13., 8. + 6. * glow, Color::hex(0x18a7e0).alpha(0.5));
        ui.paint.outline(ring, 13., Color::hex(0x0b4fa8).mix(Color::hex(0x1b6fd8), glow), 3., Color::hex(0x35d0e6));
        ui.tip(id, &r, small, "DJ");
        if r.clicked {
            m.play_dj();
        }
    }
    // The search field.
    let x = bar.x + 95.;
    let field = rect(x, 10., (small.x - 20. - x).min(600.), 42.);
    if m.signed_in && field.w > 60. {
        search_field(ui, m, field);
    }
}

pub fn search_id() -> Id {
    Id::new("search field")
}

fn search_field(ui: &mut Ui, m: &mut Model, area: Rect) {
    let theme = ui.theme;
    ui.paint.fill(area, 8., Color::hex(0x1f1f23));
    ui.paint.icon(rect(area.x + 11., area.y, 22., area.h), Icon::Search, 14., theme.second);
    let mut inner = area;
    inner.cut_left(36.);
    inner.cut_right(if m.search.text.is_empty() { 8. } else { 40. });
    if m.search.open {
        choose_with_arrows(ui, m);
    }
    let mut text = std::mem::take(&mut m.search.text);
    let f = ui.field(search_id(), inner, &mut text, t(T::WhatToPlay), Font::regular(15.), false);
    m.search.text = text;
    if !m.search.text.is_empty() {
        let cross = rect(area.right() - 38., area.y, 34., area.h);
        if icon_button(ui, Id::new("search clear"), cross, Icon::Close, 13., false, t(T::Clear)).clicked {
            m.search.text.clear();
            m.search.changed = None;
            m.search.chosen = None;
            ui.enter_field(search_id(), "");
        }
    }
    if f.changed {
        m.search.chosen = None;
        if let Some(uri) = uri_from_link(&m.search.text) {
            m.search.text.clear();
            ui.leave_field();
            if uri.contains(":track:") { m.play_uri(uri, String::new()) } else { m.open(&uri) }
            return;
        }
        m.search.changed = Some(ui.now);
    }
    if f.entered {
        let row = m.search.chosen.take().and_then(|i| suggestions(m).get(i).cloned().flatten());
        match row {
            Some(card) => m.choose_found(&card),
            None => m.search_now(),
        }
        m.search.open = false;
        ui.leave_field();
        return;
    }
    let was_open = std::mem::take(&mut m.search.open);
    if (f.focused || was_open) && ui.take_key(Key::Escape, false) {
        ui.leave_field();
        return;
    }
    // It stays while its own rows, buttons and bar are used.
    let used = was_open && m.search.place.contains(ui.press_place());
    let typed = !m.search.text.trim().is_empty();
    if (f.focused || used) && (typed || !m.search.recent.is_empty()) {
        m.search.open = true;
        ui.level(20, |ui| suggestion_list(ui, m, area, typed));
    }
}

/// The rows below the field. `None` is the one that opens the page with everything.
fn suggestions(m: &Model) -> Vec<Option<Card>> {
    if m.search.text.trim().is_empty() {
        return m.search.recent.iter().take(8).cloned().map(Some).collect();
    }
    std::iter::once(None).chain(m.search.list.iter().cloned().map(Some)).collect()
}

const SUGGESTION: f32 = 56.;

fn suggestion_scroll(m: &Model) -> Id {
    Id::new(("suggestions", m.search.text.trim().is_empty(), m.search.shown))
}

fn choose_with_arrows(ui: &mut Ui, m: &mut Model) {
    let count = suggestions(m).len();
    if count == 0 {
        return;
    }
    let before = m.search.chosen;
    if ui.take_key(Key::Down, false) {
        m.search.chosen = Some(before.map_or(0, |i| (i + 1) % count));
    }
    if ui.take_key(Key::Up, false) {
        m.search.chosen = Some(before.map_or(count - 1, |i| (i + count - 1) % count));
    }
    if let Some(i) = m.search.chosen.filter(|_| m.search.chosen != before) {
        let (id, view) = (suggestion_scroll(m), m.search.place.h - 16.);
        let (top, at) = (i as f32 * SUGGESTION, ui.scroll_at(id));
        if top < at || top + SUGGESTION > at + view {
            ui.scroll_to(id, if top < at { top } else { top + SUGGESTION - view }, false);
        }
    }
}

fn suggestion_list(ui: &mut Ui, m: &mut Model, field: Rect, typed: bool) {
    let theme = ui.theme;
    let rows = suggestions(m);
    let head = if typed { 0. } else { 34. };
    // A line of text when only the first row is there.
    let word = match &m.search.results {
        _ if !typed || rows.len() > 1 => None,
        Load::Failed => Some(t(T::CantLoad)),
        Load::Ready(_) if m.search.changed.is_none() => Some(t(T::NothingFound)),
        _ => None,
    };
    let high = rows.len() as f32 * SUGGESTION + if word.is_some() { 40. } else { 0. };
    let list = rect(field.x, field.bottom() + 6., field.w, (head + high + 16.).min(ui.height - field.bottom() - 24.).min(520.));
    m.search.place = list;
    ui.blocker(Id::new("suggestions"), list);
    ui.paint.shadow(list.moved(0., 6.), 12., 26., Color::BLACK.alpha(0.6));
    ui.paint.outline(list, 12., theme.menu, 1., theme.line);
    if !typed {
        ui.paint.text(rect(list.x + 18., list.y + 6., list.w, 30.), t(T::RecentSearches), Font::medium(13.), theme.second);
    }
    let view = rect(list.x + 1., list.y + 8. + head, list.w - 2., list.h - 16. - head);
    let at = ui.begin_scroll(suggestion_scroll(m), view, Axis::Y);
    for (i, card) in rows.iter().enumerate() {
        let row = rect(list.x + 8., view.y - at + i as f32 * SUGGESTION, list.w - 16., SUGGESTION);
        if ui.is_visible(row) {
            suggestion(ui, m, Id::new(("suggestion", i)), row, card.as_ref(), typed, m.search.chosen == Some(i));
        }
    }
    if let Some(word) = word {
        ui.paint.text(rect(list.x + 72., view.y - at + rows.len() as f32 * SUGGESTION, list.w - 90., 30.), word, Font::regular(14.), theme.second);
    }
    ui.end_scroll(view, high);
}

fn suggestion(ui: &mut Ui, m: &mut Model, id: Id, row: Rect, card: Option<&Card>, typed: bool, chosen: bool) {
    let theme = ui.theme;
    let r = ui.button(id, row);
    let lit = ui.is_over(row);
    if lit || chosen {
        ui.paint.fill(row, 8., theme.button);
    }
    let cover = rect(row.x + 8., row.y + 6., 44., 44.);
    let Some(c) = card else {
        ui.paint.icon(cover, Icon::Search, 19., theme.second);
        ui.paint.text(rect(row.x + 64., row.y, row.w - 80., row.h), m.search.text.trim(), Font::medium(14.5), theme.text);
        if r.clicked {
            m.search_now();
            m.search.open = false;
            ui.leave_field();
        }
        return;
    };
    let playable = !matches!(c.kind, Kind::User | Kind::Genre | Kind::Folder | Kind::Author | Kind::Other);
    ui.cover(cover, if c.kind.is_round() { 22. } else { 6. }, art_url(&c.art, 44.), icon_of(c.kind));
    let playing = m.state.context_uri == c.uri && m.state.is_playing();
    if playable && (lit || playing) {
        let b = ui.button(id.with("play"), cover);
        ui.paint.fill(cover, if c.kind.is_round() { 22. } else { 6. }, Color::BLACK.alpha(0.5));
        ui.paint.icon(cover, if playing { Icon::Pause } else { Icon::Play }, 19., if b.hovered { theme.accent } else { theme.text });
        if b.clicked {
            m.play_card(c);
        }
    }
    let w = row.w - 64. - 88.;
    let now = m.state.now_playing.as_ref().is_some_and(|n| n.uri == c.uri);
    ui.paint.text(rect(row.x + 64., row.y + 8., w, 20.), &c.title, Font::medium(14.5), if now { theme.accent } else { theme.text });
    let kind = texts::kind(c.kind);
    let under = if c.subtitle.is_empty() { kind.to_owned() } else { format!("{kind}  ·  {}", c.subtitle) };
    ui.paint.text(rect(row.x + 64., row.y + 28., w, 18.), &under, Font::regular(12.5), theme.second);
    let item = || match &c.track {
        Some(track) => Item::Song { track: (**track).clone(), playlist: None, index: 0 },
        None => Item::Card(c.clone()),
    };
    let last = rect(row.right() - 40., row.y + 11., 34., 34.);
    if lit {
        let more = last.moved(-38., 0.);
        if icon_button(ui, id.with("more"), more, Icon::More, 18., false, "").clicked {
            open_menu_at(ui, m, item(), (more.right(), more.bottom()));
        }
    }
    if !typed {
        if icon_button(ui, id.with("forget"), last, Icon::Close, 12., false, t(T::Remove)).clicked {
            m.forget_found(&c.uri);
        }
    } else if c.track.is_some() {
        heart(ui, m, id.with("heart"), last, &c.uri, 16., true);
    } else if matches!(c.kind, Kind::Album | Kind::Artist | Kind::Playlist | Kind::Show) {
        let saved = m.is_saved(&c.uri) == Some(true);
        let name = match (matches!(c.kind, Kind::Artist | Kind::Show), saved) {
            (true, true) => T::Unfollow,
            (true, false) => T::Follow,
            (false, true) => T::RemoveFromLibrary,
            (false, false) => T::AddToLibrary,
        };
        if icon_button(ui, id.with("save"), last, if saved { Icon::Check } else { Icon::Plus }, 16., saved, t(name)).clicked {
            m.set_saved(&c.uri, !saved);
        }
    }
    if r.clicked {
        m.choose_found(c);
        // A song only plays, so that the next one can be tried.
        if c.track.is_none() || c.kind == Kind::Episode {
            m.search.open = false;
            ui.leave_field();
        }
    }
    if ui.right_clicked_in(row) {
        open_menu(ui, m, item());
    }
}
// Below.

fn repeat_icon(repeat: RepeatMode) -> Icon {
    if repeat == RepeatMode::Track { Icon::RepeatOne } else { Icon::Repeat }
}

/// Shuffle, back, play, next and repeat, around a point.
fn controls(ui: &mut Ui, m: &mut Model, center: (f32, f32), scale: f32) {
    let s = m.state.clone();
    let place = |x: f32| rect(center.0 + x * scale - 19., center.1 - 19., 38., 38.);
    let id = Id::new("controls");
    let size = 20. * scale.sqrt();
    if icon_button(ui, id.with("shuffle"), place(-96.), Icon::Shuffle, size, s.shuffle, t(T::Shuffle)).clicked {
        m.send(PlayerCommand::SetShuffle(!s.shuffle));
    }
    if icon_button(ui, id.with("previous"), place(-50.), Icon::Previous, size, false, t(T::Previous)).clicked {
        m.send(PlayerCommand::Previous);
    }
    if play_button(ui, id.with("play"), center, 20. * scale, s.is_playing(), s.audio_loading && s.playing).clicked {
        m.send(PlayerCommand::TogglePause);
    }
    if icon_button(ui, id.with("next"), place(50.), Icon::Next, size, false, t(T::Next)).clicked {
        m.send(PlayerCommand::Next);
    }
    let tip = [T::RepeatOff, T::RepeatAll, T::RepeatOne][s.repeat as usize];
    if icon_button(ui, id.with("repeat"), place(96.), repeat_icon(s.repeat), size, s.repeat != RepeatMode::Off, t(tip)).clicked {
        m.next_repeat();
    }
}

/// Where the song is, with the times beside it.
fn position_line(ui: &mut Ui, m: &mut Model, area: Rect) {
    let s = m.state.clone();
    let id = Id::new("position");
    let now = s.position_now();
    let part = if s.duration_ms > 0 { now as f32 / s.duration_ms as f32 } else { 0. };
    let shown = SEEK.with(|v| v.get()).filter(|_| ui.is_held(id)).unwrap_or(part);
    let line = rect(area.x + 46., area.y, area.w - 92., area.h);
    let new = ui.slider(id, line, shown);
    if let Some(v) = new {
        SEEK.with(|s| s.set(Some(v)));
        if !ui.is_held(id) {
            m.send(PlayerCommand::SeekMs((v * s.duration_ms as f32) as u64));
            SEEK.with(|s| s.set(None));
        }
    }
    let at = if let Some(v) = new.filter(|_| ui.is_held(id)) { (v * s.duration_ms as f32) as u64 } else { now };
    let color = ui.theme.second;
    ui.paint.text_aligned(rect(area.x, area.y, 36., area.h), &texts::clock(at), Font::regular(12.), color, Align::Right);
    ui.paint.text(rect(area.right() - 36., area.y, 40., area.h), &texts::clock(s.duration_ms), Font::regular(12.), color);
    if let Some((from, to)) = s.ab_repeat.bounds().filter(|_| s.duration_ms > 0) {
        let x = |ms: u64| line.x + line.w * ms as f32 / s.duration_ms as f32;
        let accent = ui.theme.text;
        ui.paint.fill(rect(x(from) - 1., line.center().1 - 6., 2., 12.), 0., accent);
        ui.paint.fill(rect(x(to) - 1., line.center().1 - 6., 2., 12.), 0., accent);
    }
    if s.is_playing() && !s.audio_loading {
        // When the line grows by a pixel, but at least when the time changes.
        let step = (s.duration_ms as f32 / line.w.max(1.)).clamp(33., 1000.);
        let second = 1000 - now % 1000;
        ui.repaint_in(Duration::from_millis((step as u64).min(second + 5)));
    }
}

thread_local!(static SEEK: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) });

fn volume(ui: &mut Ui, m: &mut Model, x: f32, y: f32, w: f32) {
    let v = m.state.volume;
    let icon = if v <= 0. { Icon::VolumeOff } else if v < 0.5 { Icon::VolumeLow } else { Icon::Volume };
    if icon_button(ui, Id::new("mute"), rect(x, y - 17., 34., 34.), icon, 19., false, t(if v <= 0. { T::Unmute } else { T::Mute })).clicked {
        m.mute();
    }
    if let Some(new) = ui.slider(Id::new("volume"), rect(x + 38., y - 14., w, 28.), v) {
        if new != v {
            m.set_volume(new);
        }
    }
}

fn player_bar(ui: &mut Ui, m: &mut Model, bar: Rect) {
    let theme = ui.theme;
    ui.blocker(Id::new("player bar"), bar);
    ui.paint.fill(bar, 0., theme.raised);
    let s = m.state.clone();
    let mid = bar.w / 2.;
    let line_w = (bar.w / 3. + 92.).min(bar.w - 475.).clamp(250., 720.);
    let left_room = mid - line_w / 2. - 20.;
    if let Some(track) = &s.now_playing {
        let cover = rect(16., bar.y + 16., 72., 72.);
        ui.cover(cover, 8., art_url(&track.art, 72.), if track.uri.contains(":episode:") { Icon::Podcast } else { Icon::Note });
        let r = ui.button(Id::new("bar cover"), cover);
        if r.clicked {
            m.expanded = true;
        }
        // In a small window the name needs the place of the heart.
        let with_heart = left_room > 260.;
        let room = left_room - 102. - if with_heart { 40. } else { 4. };
        let w = ui.paint.measure(&track.title, Font::medium(15.)).min(room);
        let title = rect(102., bar.y + 32., room, 22.);
        let album = track.album.as_ref().map(|a| a.uri.clone()).filter(|u| !u.is_empty());
        match album {
            Some(uri) => {
                if link(ui, Id::new("bar title"), title, &track.title, Font::medium(15.), theme.text).clicked {
                    m.open(&uri);
                }
            }
            None => {
                ui.paint.text(title, &track.title, Font::medium(15.), theme.text);
            }
        }
        artists(ui, m, Id::new("bar artists"), rect(102., bar.y + 54., room, 20.), track, Font::regular(12.5), theme.second);
        if with_heart {
            heart(ui, m, Id::new("bar heart"), rect(102. + w + 10., bar.y + 37., 30., 30.), &track.uri, 17., true);
        }
        if ui.right_clicked_in(rect(bar.x, bar.y, left_room, bar.h)) {
            open_menu(ui, m, Item::Song { track: track.clone(), playlist: None, index: 0 });
        }
    }
    let can_start = m.signed_in && m.may_play();
    if s.now_playing.is_none() {
        ui.cover(rect(16., bar.y + 16., 72., 72.), 8., None, if can_start { Icon::Heart } else { Icon::Note });
        let room = left_room - 102.;
        ui.paint.text(rect(102., bar.y + 32., room, 22.), t(T::QueueEmpty), Font::medium(15.), theme.text);
        if can_start {
            ui.paint.text(rect(102., bar.y + 54., room, 20.), t(T::StartLiked), Font::regular(12.5), theme.second);
        }
    }
    ui.faded(if s.now_playing.is_some() || can_start { 1. } else { 0.5 }, |ui| {
        controls(ui, m, (mid, bar.y + 36.), 1.);
        position_line(ui, m, rect(mid - line_w / 2., bar.y + 68., line_w, 22.));
    });
    // From the right: what has no room goes into "...".
    let y = bar.y + 52.;
    let mut x = bar.right() - 44.;
    let id = Id::new("bar");
    let place = |x: f32| rect(x, y - 17., 34., 34.);
    if icon_button(ui, id.with("more"), place(x), Icon::More, 18., false, t(T::More)).clicked {
        open_menu_at(ui, m, Item::More, (x + 34., bar.y - 4.));
    }
    let room = bar.right() - (mid + line_w / 2.);
    if room > 230. {
        x -= 34.;
        if icon_button(ui, id.with("expand"), place(x), Icon::Expand, 18., false, t(T::Expand)).clicked {
            m.expanded = true;
        }
    }
    let slider = if room > 360. { 86. } else { 64. };
    x -= slider + 48.;
    volume(ui, m, x, y, slider);
    for (panel, icon, tip) in [(None, Icon::Devices, T::Devices), (Some(Panel::Queue), Icon::Queue, T::Queue), (Some(Panel::Lyrics), Icon::Microphone, T::Lyrics), (Some(Panel::Details), Icon::Details, T::Details)] {
        if room < 330. && matches!(tip, T::Devices | T::Details) {
            continue;
        }
        x -= 34.;
        let on = if panel.is_some() { m.panel == panel } else { m.is_remote() };
        let at = place(x);
        if on {
            ui.paint.fill(at, 8., theme.button);
        }
        if icon_button(ui, id.with(tip as usize), at, icon, 19., on, t(tip)).clicked {
            match panel {
                Some(p) => m.panel = if on { None } else { Some(p) },
                None => {
                    m.find_outputs();
                    open_menu_at(ui, m, Item::Devices, (x + 34., bar.y - 4.));
                }
            }
        }
    }
}

// The panel at the right.

fn panel(ui: &mut Ui, m: &mut Model, area: Rect, over: bool) {
    let theme = ui.theme;
    ui.blocker(Id::new("panel"), area);
    if over {
        ui.paint.shadow(area, 0., 30., Color::BLACK.alpha(0.7));
    }
    ui.paint.fill(area, 0., theme.raised);
    ui.paint.fill(rect(area.x, area.y, 1., area.h), 0., theme.line);
    let tabs = rect(area.x + 16., area.y + 17., area.w - 76., 34.);
    ui.paint.fill(tabs, 9., theme.button);
    for (i, (p, name)) in [(Panel::Queue, T::Queue), (Panel::Lyrics, T::Lyrics), (Panel::Details, T::Details)].into_iter().enumerate() {
        let tab = rect(tabs.x + i as f32 * tabs.w / 3., tabs.y, tabs.w / 3., tabs.h);
        let on = m.panel == Some(p);
        let r = ui.button(Id::new(("tab", i)), tab);
        if on {
            ui.paint.fill(tab.inset(1.), 8., Color::WHITE.alpha(0.3));
        }
        ui.paint.text_aligned(tab, t(name), if on { Font::medium(13.) } else { Font::regular(13.) }, if on || r.hovered { theme.text } else { theme.second }, Align::Center);
        if r.clicked {
            m.panel = Some(p);
        }
    }
    if icon_button(ui, Id::new("close panel"), rect(area.right() - 50., area.y + 17., 34., 34.), Icon::Close, 15., false, t(T::Close)).clicked {
        m.panel = None;
    }
    let inner = rect(area.x + 1., area.y + 62., area.w - 1., area.h - 62.);
    match m.panel {
        Some(Panel::Queue) => queue(ui, m, inner, "queue panel"),
        Some(Panel::Lyrics) => lyrics(ui, m, inner, m.settings.lyrics_size as f32, "lyrics panel"),
        Some(Panel::Details) => details(ui, m, inner),
        None => {}
    }
}

fn queue_row(ui: &mut Ui, m: &mut Model, id: Id, row: Rect, track: &Track, place: Option<usize>) {
    if !ui.is_visible(row) {
        return;
    }
    let theme = ui.theme;
    let r = ui.draggable(id, row, Cursor::Hand);
    let lit = ui.is_over(row);
    if lit {
        ui.paint.fill(row.pad(6., 1.), 9., Color::WHITE.alpha(0.06));
    }
    ui.cover(rect(row.x + 14., row.y + 6., 44., 44.), 7., art_url(&track.art, 44.), Icon::Note);
    let room = row.w - 70. - if lit && place.is_some() { 48. } else { 16. };
    ui.paint.text(rect(row.x + 70., row.y + 9., room, 20.), &track.title, Font::medium(14.), if place.is_none() { theme.accent } else { theme.text });
    ui.paint.text(rect(row.x + 70., row.y + 28., room, 18.), &track.artist_names, Font::regular(12.5), theme.second);
    if ui.right_clicked_in(row) {
        open_menu(ui, m, Item::Song { track: track.clone(), playlist: None, index: place.unwrap_or(0) });
    }
    let Some(i) = place else { return };
    if lit && icon_button(ui, id.with("remove"), rect(row.right() - 46., row.y + 11., 34., 34.), Icon::Close, 12., false, t(T::Remove)).clicked {
        m.send(PlayerCommand::RemoveUpcoming(i));
    } else if r.clicked {
        m.send(PlayerCommand::Jump(i));
    }
    if r.dragged || r.dropped {
        if let Some((_, y)) = ui.pointer {
            let by = ((y - row.center().1) / row.h).round();
            let to = (i as f32 + by).max(0.) as usize;
            if r.dropped {
                if to != i {
                    m.send(PlayerCommand::MoveUpcoming(i, to));
                }
            } else {
                let line = row.y + by * row.h + if by > 0. { row.h } else { 0. };
                ui.paint.fill(rect(row.x + 12., line - 1., row.w - 24., 2.), 1., theme.accent);
            }
        }
    }
}

fn queue(ui: &mut Ui, m: &mut Model, area: Rect, name: &str) {
    const HIGH: f32 = 56.;
    let theme = ui.theme;
    let s = m.state.clone();
    let id = Id::new(name);
    if s.now_playing.is_none() {
        notice(ui, area, Icon::Queue, t(T::QueueEmpty), t(T::QueueEmptyWhy), None);
        return;
    }
    let at = ui.begin_scroll(id, area, Axis::Y);
    let mut y = area.y - at;
    let label = |ui: &mut Ui, y: f32, text: &str| {
        ui.paint.text(rect(area.x + 20., y + 4., area.w - 90., 30.), text, Font::medium(13.5), theme.second);
    };
    label(ui, y, t(T::NowPlaying));
    y += 36.;
    if let Some(track) = &s.now_playing {
        queue_row(ui, m, id.with("now"), rect(area.x, y, area.w, HIGH), track, None);
    }
    y += HIGH + 8.;
    let by_hand = s.upcoming.iter().take_while(|u| u.by_hand).count();
    if by_hand > 0 {
        label(ui, y, t(T::NextInQueue));
        let clear = t(T::Clear);
        let w = ui.paint.measure(clear, Font::regular(13.));
        if link(ui, id.with("clear"), rect(area.right() - w - 20., y + 4., w + 2., 30.), clear, Font::regular(13.), theme.second).clicked {
            m.send(PlayerCommand::ClearQueue);
        }
        y += 36.;
    }
    for (i, next) in s.upcoming.iter().enumerate() {
        if i == by_hand {
            y += if by_hand > 0 { 8. } else { 0. };
            let from = if s.context_label.is_empty() { t(T::NextUp).to_owned() } else { texts::fill(T::NextFrom, &s.context_label) };
            label(ui, y, &from);
            y += 36.;
        }
        queue_row(ui, m, id.with(i), rect(area.x, y, area.w, HIGH), &next.track, Some(i));
        y += HIGH;
    }
    ui.end_scroll(area, y + at - area.y + 16.);
}

fn lyrics(ui: &mut Ui, m: &mut Model, area: Rect, size: f32, name: &str) {
    let theme = ui.theme;
    if m.state.now_playing.is_none() {
        notice(ui, area, Icon::Microphone, t(T::NoLyrics), "", None);
        return;
    }
    let found = match &m.lyrics {
        Load::Ready(Some(l)) => l.clone(),
        Load::Waiting => {
            for i in 0..6 {
                placeholder(ui, rect(area.x + 21., area.y + 30. + i as f32 * 48., area.w * (0.45 + (i * 7 % 4) as f32 * 0.1), size), 6.);
            }
            return;
        }
        _ => {
            notice(ui, area, Icon::Microphone, t(T::NoLyrics), t(T::NoLyricsWhy), None);
            return;
        }
    };
    let id = Id::new(name);
    let below = if found.provider.is_empty() { 0. } else { 44. };
    let view = rect(area.x, area.y, area.w, area.h - below);
    let now = (m.state.position_now() as i64 + i64::from(m.settings.lyrics_shift_ms)).max(0) as u64;
    let current = found.line_at(now);
    let timed = found.timing != Timing::None;
    let gap = size * 0.8;
    let width = view.w - 42.;
    let font = Font::bold(size).leading(1.32);
    let highs: Vec<f32> = found.lines.iter().map(|l| if l.text.trim().is_empty() { size * 1.32 } else { ui.paint.measure_height(&l.text, font, width, 0) } + gap).collect();
    let lead = if timed { view.h * 0.36 } else { 12. };
    // Follows the song, unless the user just looked elsewhere.
    let key = (current, name.len());
    if timed && LINE.with(|l| l.get()) != Some(key) && !ui.is_scrolled_by_hand(id) {
        LINE.with(|l| l.set(Some(key)));
        let top: f32 = highs[..current.unwrap_or(0)].iter().sum();
        ui.scroll_to(id, top, false);
    }
    let at = ui.begin_scroll(id, view, Axis::Y);
    let mut y = view.y + lead - at;
    for (i, line) in found.lines.iter().enumerate() {
        let place = rect(view.x + 21., y, width, highs[i] - gap);
        y += highs[i];
        if !ui.is_visible(place) {
            continue;
        }
        let edge = ((place.center().1 - view.y).min(view.bottom() - place.center().1) / 90.).clamp(0.05, 1.);
        let on = current == Some(i);
        let own = id.with(i);
        let r = if timed { ui.button(own, place) } else { Response::default() };
        let sung = current.is_some_and(|c| i < c);
        let base: f32 = if !timed { 0.92 } else if on { 1. } else if r.hovered { 0.7 } else if sung { 0.3 } else { 0.26 };
        if line.text.trim().is_empty() {
            for dot in 0..3 {
                ui.paint.circle((place.x + 5. + dot as f32 * size, place.center().1), 2.4, Color::WHITE.alpha(base.max(0.3) * edge));
            }
        } else {
            sing(ui, m, place, &found, i, now, on, font, Color::WHITE.alpha(base * edge));
        }
        if r.clicked {
            m.send(PlayerCommand::SeekMs(line.start_ms));
        }
    }
    ui.end_scroll(view, highs.iter().sum::<f32>() + if timed { view.h } else { 40. });
    if below > 0. {
        ui.paint.text_aligned(rect(area.x, view.bottom(), area.w, below - 8.), &found.provider, Font::regular(12.), theme.second, Align::Center);
    }
    if timed && m.state.is_playing() {
        let next = found.lines.iter().map(|l| l.start_ms).find(|ms| *ms > now).map_or(1000, |ms| ms - now + 10);
        let words = current.is_some_and(|c| !found.lines[c].words.is_empty()) && m.settings.highlight != Highlight::Line;
        ui.repaint_in(Duration::from_millis(if words { 8.min(next) } else { next.min(1000) }));
    }
}

thread_local!(static LINE: std::cell::Cell<Option<(Option<usize>, usize)>> = const { std::cell::Cell::new(None) });

/// One line. The words that were sung are lighter.
#[expect(clippy::too_many_arguments)]
fn sing(ui: &mut Ui, m: &Model, place: Rect, l: &Lyrics, i: usize, now: u64, on: bool, font: Font, color: Color) {
    let line = &l.lines[i];
    let align = if l.right_to_left { Align::Right } else { Align::Left };
    if !on || line.words.is_empty() || m.settings.highlight == Highlight::Line {
        ui.paint.paragraph(place, &line.text, font, color, 0, align);
        return;
    }
    let mut from = 0;
    let parts: Vec<(usize, usize, f32)> = line
        .words
        .iter()
        .map(|w| {
            let start = from;
            from += w.text.len();
            let long = w.end_ms.saturating_sub(w.start_ms).max(1) as f32;
            (start, from, (now.saturating_sub(w.start_ms) as f32 / long).clamp(0., 1.))
        })
        .collect();
    let fill = m.settings.highlight == Highlight::Fill;
    let dim = color.alpha(0.42);
    ui.paint.paragraph_with(place, &line.text, font, align, |byte| {
        let Some((start, end, done)) = parts.iter().find(|p| byte >= p.0 && byte < p.1) else { return color };
        let part = if fill {
            // From letter to letter.
            let letter = (byte - start) as f32 / (end - start).max(1) as f32;
            ((done - letter) * 5.).clamp(0., 1.)
        } else {
            (done * 8.).min(1.)
        };
        dim.mix(color, part)
    });
}

fn details(ui: &mut Ui, m: &mut Model, area: Rect) {
    let theme = ui.theme;
    let Some(track) = m.state.now_playing.clone() else {
        notice(ui, area, Icon::Details, t(T::QueueEmpty), "", None);
        return;
    };
    let id = Id::new("details");
    let at = ui.begin_scroll(id, area, Axis::Y);
    let (x, w) = (area.x + 20., area.w - 40.);
    let mut y = area.y + 4. - at;
    let film = m.film(ui, false);
    let tall = film.map_or(w, |(_, size)| (w * size.1 as f32 / size.0.max(1) as f32).min(area.h * 0.75).max(w * 0.5));
    let h = ui.glide(id.with("cover"), tall, 8.);
    match film {
        Some((texture, size)) => ui.paint.picture(rect(x, y, w, h), 12., texture, size, Color::WHITE),
        None => ui.cover(rect(x, y, w, h), 12., art_url(&track.art, w), Icon::Note),
    }
    y += h + 16.;
    y += ui.paint.paragraph(rect(x, y, w, 0.), &track.title, Font::bold(20.), theme.text, 3, Align::Left) + 4.;
    artists(ui, m, id.with("artists"), rect(x, y, w, 22.), &track, Font::regular(14.5), theme.second);
    y += 34.;
    if ui.right_clicked_in(rect(x, area.y - at, w, y - area.y + at)) {
        open_menu(ui, m, Item::Song { track: track.clone(), playlist: None, index: 0 });
    }
    let mut fact = |ui: &mut Ui, name: T, value: &str| {
        if !value.is_empty() {
            ui.paint.text(rect(x, y, 110., 24.), t(name), Font::regular(13.), theme.third);
            ui.paint.text(rect(x + 112., y, w - 112., 24.), value, Font::regular(13.5), theme.text);
            y += 26.;
        }
    };
    fact(ui, T::Album, track.album.as_ref().map_or("", |a| &a.name));
    fact(ui, T::Plays, &track.plays.map_or(String::new(), texts::number));
    fact(ui, T::Sound, &m.state.format_label);
    if track.uri.starts_with("spotify:track:") {
        y += 8.;
        if text_button(ui, id.with("credits"), x, y, Some(Icon::Info), t(T::Credits), false).1.clicked {
            m.show_credits(&track);
        }
        y += 60.;
    }
    if let Load::Ready(ar) = m.details.clone() {
        ui.paint.text(rect(x, y, w, 28.), t(T::AboutArtist), Font::bold(17.), theme.text);
        y += 38.;
        if !ar.avatar.is_empty() || !ar.header.is_empty() {
            let picture = rect(x, y, w, 180.);
            let from = if ar.avatar.is_empty() { &ar.header } else { &ar.avatar };
            ui.cover(picture, 12., from.largest(), Icon::Person);
            y += 194.;
        }
        if link(ui, id.with("name"), rect(x, y, w, 24.), &ar.name, Font::medium(16.), theme.text).clicked {
            m.open(&ar.uri);
        }
        y += 26.;
        ui.paint.text(rect(x, y, w, 20.), &texts::listeners(ar.monthly_listeners), Font::regular(13.), theme.second);
        y += 30.;
        y += ui.paint.paragraph(rect(x, y, w, 0.), &ar.biography, Font::regular(13.5).leading(1.5), theme.second, 8, Align::Left) + 10.;
    }
    ui.end_scroll(area, y + at - area.y + 16.);
}

// The large and the small player.

fn expanded(ui: &mut Ui, m: &mut Model) {
    let theme = ui.theme;
    let whole = rect(0., 0., ui.width, ui.height);
    ui.blocker(Id::new("expanded"), whole);
    let s = m.state.clone();
    let track = s.now_playing.clone().unwrap_or_default();
    let beside = ui.width > 860.;
    let left = if beside { ui.width * 0.5 } else { ui.width };
    let side = (left - 120.).min(ui.height - 330.).clamp(160., 620.);
    let url = track.art.largest().map(str::to_owned);
    // The room takes the color of the cover.
    let main = url.as_deref().and_then(|u| ui.pictures.get(u, (side * 1.3) as u32)).map_or(Color::hex(0x2a2a2e), |p| p.main);
    let id = Id::new("room");
    let [r, g, b] = [("r", main.r), ("g", main.g), ("b", main.b)].map(|(n, v)| ui.glide(id.with(n), f32::from(v), 4.) as u8);
    let color = Color { r, g, b, a: 255 }.mix(Color::hex(0x0b0b0e), 0.45);
    ui.paint.fill(whole, 0., Fill::down(color, theme.background));
    window_bar(ui, rect(0., 0., ui.width, TOP), true);
    if icon_button(ui, Id::new("less"), rect(16., 11., 40., 40.), Icon::Down, 20., false, t(T::Close)).clicked || ui.take_key(Key::Escape, false) {
        m.expanded = false;
    }
    let from = if s.context_label.is_empty() { String::new() } else { s.context_label.clone() };
    ui.paint.text_aligned(rect(left / 2. - 200., 14., 400., 34.), &from, Font::medium(13.5), theme.text.alpha(0.7), Align::Center);
    let top = ((ui.height - side - 250.) / 2.).max(TOP + 4.);
    let cover = rect(left / 2. - side / 2., top, side, side);
    match m.film(ui, true) {
        Some((texture, size)) => {
            let place = cover.middle((side * size.0 as f32 / size.1.max(1) as f32).min(side), side);
            ui.paint.shadow(place.moved(0., 14.), 16., 44., Color::BLACK.alpha(0.5));
            ui.paint.picture(place, 14., texture, size, Color::WHITE);
        }
        None => {
            ui.paint.shadow(cover.moved(0., 14.), 16., 44., Color::BLACK.alpha(0.5));
            ui.cover(cover, 14., url.as_deref(), Icon::Note);
        }
    }
    let w = side.max(300.);
    let x = left / 2. - w / 2.;
    let mut y = cover.bottom() + 22.;
    ui.paint.text(rect(x, y, w - 44., 34.), &track.title, Font::bold(24.), theme.text);
    heart(ui, m, Id::new("large heart"), rect(x + w - 36., y, 36., 36.), &track.uri, 21., true);
    y += 34.;
    artists(ui, m, Id::new("large artists"), rect(x, y, w, 24.), &track, Font::regular(15.5), theme.text.alpha(0.7));
    if s.now_playing.is_some() && ui.right_clicked_in(rect(x, cover.y, w, y + 24. - cover.y)) {
        open_menu(ui, m, Item::Song { track: track.clone(), playlist: None, index: 0 });
    }
    y += 40.;
    position_line(ui, m, rect(x - 40., y, w + 80., 22.));
    y += 62.;
    controls(ui, m, (left / 2., y), 1.3);
    volume(ui, m, (left / 2. - 80.).max(8.), y + 54., 110.);
    if beside {
        let side = rect(left, TOP + 10., ui.width - left - 40., ui.height - TOP - 40.);
        let names = [t(T::Lyrics), t(T::Queue)];
        let shows_queue = m.panel == Some(Panel::Queue);
        if let Some(i) = chips(ui, Id::new("large chips"), rect(side.x + 20., side.y, side.w, 34.), &names, usize::from(shows_queue)) {
            m.panel = Some(if i == 1 { Panel::Queue } else { Panel::Lyrics });
        }
        let inner = rect(side.x, side.y + 46., side.w, side.h - 46.);
        if shows_queue {
            queue(ui, m, inner, "queue large");
        } else {
            lyrics(ui, m, inner, m.settings.lyrics_size as f32 * 1.4, "lyrics large panel");
        }
    }
}

pub fn set_mini(ui: &mut Ui, m: &mut Model, on: bool) {
    m.mini = on;
    m.expanded = false;
    m.menu = None;
    let z = m.settings.zoom as f32 / 100.;
    ui.commands.push(if on {
        WindowCommand::Shape { width: 360. * z, height: 150. * z, min: (280., 130.), on_top: true }
    } else {
        let (width, height) = m.settings.window.map_or((1340., 844.), |w| (w.0.width, w.0.height));
        WindowCommand::Shape { width, height, min: (760., 540.), on_top: false }
    });
    ui.repaint();
}

fn mini(ui: &mut Ui, m: &mut Model) {
    let theme = ui.theme;
    let whole = rect(0., 0., ui.width, ui.height);
    ui.paint.fill(whole, 0., theme.raised);
    drag_window(ui, Id::new("mini"), whole);
    let s = m.state.clone();
    let track = s.now_playing.clone().unwrap_or_default();
    let side = 84f32.min(ui.height - 40.);
    ui.cover(rect(14., 14., side, side), 8., art_url(&track.art, side), Icon::Note);
    let x = side + 28.;
    ui.paint.text(rect(x, 14., ui.width - x - 76., 22.), &track.title, Font::medium(14.5), theme.text);
    ui.paint.text(rect(x, 35., ui.width - x - 76., 18.), &track.artist_names, Font::regular(12.5), theme.second);
    if icon_button(ui, Id::new("mini off"), rect(ui.width - 72., 8., 32., 32.), Icon::Expand, 16., false, t(T::Expand)).clicked {
        set_mini(ui, m, false);
    }
    if icon_button(ui, Id::new("mini close"), rect(ui.width - 40., 8., 32., 32.), Icon::Close, 14., false, t(T::Close)).clicked {
        set_mini(ui, m, false);
        ui.commands.push(WindowCommand::Close);
    }
    let mid = x + (ui.width - x - 14.) / 2.;
    controls(ui, m, (mid, 78.), 0.85);
    position_line(ui, m, rect(8., 108f32.max(side + 20.), ui.width - 16., 24.));
    if ui.height > 220. {
        lyrics(ui, m, rect(0., 140., ui.width, ui.height - 140.), 16., "lyrics mini");
    }
}

// Things above everything.

fn files(ui: &mut Ui, m: &mut Model) {
    let dropped = std::mem::take(&mut ui.files);
    if !dropped.is_empty() {
        m.add_places(dropped);
        m.go(Route::Local);
    }
    if ui.files_over {
        ui.level(90, |ui| {
            let theme = ui.theme;
            let whole = rect(0., 0., ui.width, ui.height);
            ui.paint.fill(whole, 0., Color::BLACK.alpha(0.6));
            ui.paint.outline(whole.inset(24.), 20., Color::CLEAR, 2., theme.accent);
            ui.paint.icon(rect(0., 0., ui.width, ui.height - 60.), Icon::Folder, 54., theme.accent);
            ui.paint.text_aligned(rect(0., ui.height / 2. + 10., ui.width, 34.), t(T::DropHere), Font::bold(20.), theme.text, Align::Center);
        });
    }
}

fn dragged_song(ui: &mut Ui, m: &mut Model) {
    let Some(drag) = &m.drag else { return };
    if !ui.is_pressed() {
        if let Some(Drag { from: Some((playlist, from)), to: Some(to), .. }) = m.drag.take() {
            m.move_song(playlist, from, to);
        }
        return;
    }
    let (title, by) = (drag.track.title.clone(), drag.track.artist_names.clone());
    let Some((x, y)) = ui.pointer else { return };
    ui.level(95, |ui| {
        let theme = ui.theme;
        let w = (ui.paint.measure(&title, Font::medium(13.5)).max(ui.paint.measure(&by, Font::regular(12.))) + 28.).min(280.);
        let r = rect(x + 12., y + 10., w, 48.);
        ui.paint.shadow(r.moved(0., 4.), 9., 16., Color::BLACK.alpha(0.6));
        ui.paint.outline(r, 9., theme.menu, 1., theme.line);
        ui.paint.text(rect(r.x + 14., r.y + 6., w - 28., 20.), &title, Font::medium(13.5), theme.text);
        ui.paint.text(rect(r.x + 14., r.y + 25., w - 28., 18.), &by, Font::regular(12.), theme.second);
    });
    ui.repaint();
}

fn toast(ui: &mut Ui, m: &mut Model) {
    const SHOWN: Duration = Duration::from_millis(3200);
    let Some((text, since)) = m.toast.clone() else { return };
    let age = ui.now.saturating_duration_since(since);
    if age > SHOWN {
        m.toast = None;
        return;
    }
    let left = (SHOWN - age).as_secs_f32();
    let shown: f32 = (age.as_secs_f32() / 0.15).min(left / 0.25).min(1.);
    if shown < 1. {
        ui.repaint();
    } else {
        ui.repaint_in(Duration::from_secs_f32((left - 0.24).max(0.01)));
    }
    ui.level(100, |ui| {
        let theme = ui.theme;
        let font = Font::medium(14.);
        let w = (ui.paint.measure(&text, font) + 44.).min(ui.width - 40.);
        let r = rect((ui.width - w) / 2., ui.height - BOTTOM - 62. + 10. * (1. - shown), w, 42.);
        ui.faded(shown, |ui| {
            ui.paint.shadow(r.moved(0., 5.), 12., 20., Color::BLACK.alpha(0.6));
            ui.paint.outline(r, 12., Color::hex(0x26262c), 1., theme.line);
            ui.paint.text_aligned(r.pad(20., 0.), &text, font, theme.text, Align::Center);
        });
    });
}

// The keyboard.

fn keyboard(ui: &mut Ui, m: &mut Model) {
    if std::mem::take(&mut ui.back) {
        m.go_back();
    }
    if std::mem::take(&mut ui.forward) {
        m.go_forward();
    }
    if m.dialog.is_some() {
        return;
    }
    for press in ui.keys.clone() {
        let KeyPress { key, command, shift, alt, again, .. } = press;
        let typing = ui.is_typing();
        let once = !again;
        let used = match (key, command, shift, alt) {
            (Key::Plus, true, _, false) | (Key::Minus, true, _, false) => {
                let z = m.settings.zoom;
                m.settings.zoom = if key == Key::Plus { (z + 10).min(130) } else { z.saturating_sub(10).max(70) };
                m.settings.save_soon();
                m.say(format!("{} %", m.settings.zoom));
                true
            }
            (Key::Letter('0'), true, false, false) => {
                m.settings.zoom = 100;
                m.settings.save_soon();
                true
            }
            (Key::Letter('f' | 'k'), true, false, false) if m.signed_in && !m.mini => {
                m.expanded = false;
                let text = m.search.text.clone();
                ui.enter_field(search_id(), &text);
                true
            }
            (Key::Left, false, false, true) => {
                m.go_back();
                true
            }
            (Key::Right, false, false, true) => {
                m.go_forward();
                true
            }
            (Key::F(11), ..) if once => {
                ui.commands.push(WindowCommand::FullScreen(!ui.full_screen));
                true
            }
            (Key::F(5), ..) if once => {
                m.reload(m.route.clone());
                true
            }
            (Key::Letter('m'), true, true, false) if once => {
                set_mini(ui, m, !m.mini);
                true
            }
            _ if typing => false,
            (Key::Space, false, false, false) => {
                if once {
                    m.send(PlayerCommand::TogglePause);
                }
                true
            }
            (Key::Right, true, false, false) => {
                m.send(PlayerCommand::Next);
                true
            }
            (Key::Left, true, false, false) => {
                m.send(PlayerCommand::Previous);
                true
            }
            (Key::Right, false, true, false) => {
                m.seek_by(5000);
                true
            }
            (Key::Left, false, true, false) => {
                m.seek_by(-5000);
                true
            }
            (Key::Up | Key::Down, true, false, false) => {
                let by = if key == Key::Up { 0.05 } else { -0.05 };
                m.set_volume((m.state.volume + by).clamp(0., 1.));
                true
            }
            (Key::Letter('m'), false, false, false) if once => {
                m.mute();
                true
            }
            (Key::Letter('s'), true, false, false) if once => {
                m.send(PlayerCommand::SetShuffle(!m.state.shuffle));
                true
            }
            (Key::Letter('r'), true, false, false) if once => {
                m.next_repeat();
                true
            }
            (Key::Letter('l' | 'q'), false, false, false) if once => {
                let panel = if key == Key::Letter('l') { Panel::Lyrics } else { Panel::Queue };
                m.panel = if m.panel == Some(panel) { None } else { Some(panel) };
                true
            }
            (Key::Escape, ..) if m.menu.is_none() && (m.panel.is_some() || ui.full_screen) && !m.expanded => {
                if ui.full_screen { ui.commands.push(WindowCommand::FullScreen(false)) } else { m.panel = None }
                true
            }
            (Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End, false, false, false) if m.menu.is_none() => {
                let id = page_id(&m.route);
                let page = ui.height - TOP - BOTTOM - 60.;
                match key {
                    Key::Up => ui.scroll_by(id, -90.),
                    Key::Down => ui.scroll_by(id, 90.),
                    Key::PageUp => ui.scroll_by(id, -page),
                    Key::PageDown => ui.scroll_by(id, page),
                    Key::Home => ui.scroll_to(id, 0., false),
                    _ => ui.scroll_to(id, f32::MAX, false),
                }
                true
            }
            _ => false,
        };
        if used {
            ui.keys.retain(|k| *k != press);
        }
    }
}

pub fn options(settings: &Settings) -> motter_ui::window::Options {
    let icon = Image::decode(include_bytes!("../../emblem/motter.png"), 64, true).map(|i| (i.rgba, i.width));
    motter_ui::window::Options {
        title: brand::NAME.into(),
        icon,
        place: settings.window.map(|w| w.0),
        size: (1340., 844.),
        min: (760., 540.),
        hidden: false,
        background: theme().background,
    }
}
