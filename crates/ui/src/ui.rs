//! Input and controls. The program describes the whole window anew for every frame; what a
//! pointer or key means is decided with the boxes of the frame before, which is what the user saw.

use crate::field::Editing;
use crate::geometry::{rect, Color, Rect};
use crate::paint::Painter;
use crate::pictures::Pictures;
use crate::text::Font;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(u64);

impl Id {
    pub fn new(name: impl Hash) -> Self {
        let mut h = DefaultHasher::new();
        name.hash(&mut h);
        Id(h.finish())
    }
    pub fn with(self, part: impl Hash) -> Self {
        Id::new((self.0, part))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Text,
    Columns,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A letter or digit by its place on an English keyboard, in lower case.
    Letter(char),
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Plus,
    Minus,
    F(u8),
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyPress {
    pub key: Key,
    pub text: Option<String>,
    /// Ctrl, or Command on a Mac.
    pub command: bool,
    pub shift: bool,
    pub alt: bool,
    /// Held down, not pressed anew.
    pub again: bool,
}

#[derive(Clone, Debug)]
pub enum Event {
    PointerMoved(f32, f32),
    PointerLeft,
    Press(Button),
    Release(Button),
    /// In points; `exact` from a touchpad.
    Wheel { x: f32, y: f32, exact: bool },
    Key(KeyPress),
    /// Text from an input method.
    Text(String),
    Shift(bool),
    FilesOver(bool),
    Files(Vec<PathBuf>),
    Focus(bool),
}

/// What the program wants from its window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowCommand {
    Drag,
    Minimize,
    ToggleMaximize,
    Close,
    Quit,
    Hide,
    Show,
    FullScreen(bool),
    /// Size in points of the system, and if it stays above the others.
    Shape { width: f32, height: f32, min: (f32, f32), on_top: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

#[derive(Clone, Copy)]
struct Hit {
    level: u8,
    id: Id,
    area: Rect,
    cursor: Cursor,
    /// Pressing and moving means something else than a click.
    drag: bool,
    keys: bool,
}

#[derive(Clone, Copy)]
struct ScrollHit {
    level: u8,
    id: Id,
    area: Rect,
    axis: Axis,
}

#[derive(Clone, Copy, Default)]
struct Scroll {
    at: f32,
    to: f32,
    content: f32,
    view: f32,
    seen: u64,
}

impl Scroll {
    fn most(&self) -> f32 {
        (self.content - self.view).max(0.)
    }
}

/// How a control is used right now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Response {
    pub hovered: bool,
    /// Pressed and not let go.
    pub held: bool,
    pub clicked: bool,
    pub double_clicked: bool,
    pub right_clicked: bool,
    pub middle_clicked: bool,
    /// Chosen with the Tab key.
    pub focused: bool,
    /// Moves with the pointer.
    pub dragged: bool,
    /// Was dragged and let go in this frame.
    pub dropped: bool,
}

struct Wheel {
    id: Id,
    axis: Axis,
    origin: (f32, f32),
}

/// What the program looks like.
#[derive(Clone, Copy)]
pub struct Theme {
    pub background: Color,
    pub raised: Color,
    pub menu: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub text: Color,
    pub second: Color,
    pub third: Color,
    pub danger: Color,
    pub button: Color,
    pub button_hover: Color,
    pub line: Color,
}

pub fn theme() -> Theme {
    Theme {
        background: Color::hex(0x0b0b0e),
        raised: Color::hex(0x101014),
        menu: Color::hex(0x1b1b20),
        accent: Color::hex(0xff590d),
        on_accent: Color::hex(0x0b0b0e),
        text: Color::WHITE,
        second: Color::hex(0xa6a6ad),
        third: Color::hex(0x7f7f88),
        danger: Color::hex(0xff6b6b),
        button: Color::WHITE.alpha(0.07),
        button_hover: Color::WHITE.alpha(0.12),
        line: Color::WHITE.alpha(0.08),
    }
}

pub struct Ui {
    pub paint: Painter,
    pub pictures: Pictures,
    pub theme: Theme,
    /// Of the window in points.
    pub width: f32,
    pub height: f32,
    pub now: Instant,
    /// Seconds since the frame before, never much.
    pub dt: f32,
    pub pointer: Option<(f32, f32)>,
    pub shift: bool,
    pub keys: Vec<KeyPress>,
    pub typed: Vec<String>,
    /// Files let go over the window.
    pub files: Vec<PathBuf>,
    pub files_over: bool,
    pub back: bool,
    pub forward: bool,
    pub commands: Vec<WindowCommand>,
    pub maximized: bool,
    pub full_screen: bool,
    pub window_focused: bool,
    /// Moves at once instead of gliding.
    pub still: bool,
    pub cursor: Cursor,
    pub(crate) wake: Option<Instant>,
    pub(crate) focus: Option<Id>,
    pub(crate) editing: Editing,
    pub(crate) clipboard: crate::field::Clipboard,
    events: Vec<Event>,
    hits: Vec<Hit>,
    seen_hits: Vec<Hit>,
    scroll_hits: Vec<ScrollHit>,
    seen_scroll_hits: Vec<ScrollHit>,
    scrolls: HashMap<Id, Scroll>,
    scrolling: Vec<(Id, Axis, Rect)>,
    hot: Option<Id>,
    pub(crate) active: Option<Id>,
    press_at: (f32, f32),
    dragging: bool,
    clicked: Vec<Id>,
    doubled: Option<Id>,
    right: Option<Id>,
    /// Where the right button went down in this frame, and the level of what is on top there.
    right_at: Option<((f32, f32), u8)>,
    middle: Option<Id>,
    dropped: Option<Id>,
    last_click: Option<(Id, Instant, (f32, f32))>,
    keyboard: bool,
    wheel: Option<Wheel>,
    moving: HashMap<Id, (f32, u64)>,
    hover_since: Option<(Id, Instant)>,
    tip: Option<(Rect, String)>,
    frame: u64,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            paint: Painter::default(),
            pictures: Pictures::default(),
            theme: theme(),
            width: 0.,
            height: 0.,
            now: Instant::now(),
            dt: 0.,
            pointer: None,
            shift: false,
            keys: Vec::new(),
            typed: Vec::new(),
            files: Vec::new(),
            files_over: false,
            back: false,
            forward: false,
            commands: Vec::new(),
            maximized: false,
            full_screen: false,
            window_focused: true,
            still: false,
            cursor: Cursor::Arrow,
            wake: None,
            focus: None,
            editing: Editing::default(),
            clipboard: Default::default(),
            events: Vec::new(),
            hits: Vec::new(),
            seen_hits: Vec::new(),
            scroll_hits: Vec::new(),
            seen_scroll_hits: Vec::new(),
            scrolls: HashMap::new(),
            scrolling: Vec::new(),
            hot: None,
            active: None,
            press_at: (0., 0.),
            dragging: false,
            clicked: Vec::new(),
            doubled: None,
            right: None,
            right_at: None,
            middle: None,
            dropped: None,
            last_click: None,
            keyboard: false,
            wheel: None,
            moving: HashMap::new(),
            hover_since: None,
            tip: None,
            frame: 0,
        }
    }
}

impl Ui {
    // Input from the window.

    /// `true` when the event changes what is seen.
    pub fn event(&mut self, event: Event) -> bool {
        let matters = match &event {
            Event::PointerMoved(x, y) => {
                let at = (*x, *y);
                let hot = self.top(&self.seen_hits, at);
                // Only the newest place counts.
                if let Some(Event::PointerMoved(..)) = self.events.last() {
                    self.events.pop();
                }
                self.active.is_some() || self.wheel.is_some() || self.tip.is_some() || hot != self.hot || self.hover_since.is_some()
            }
            _ => true,
        };
        self.events.push(event);
        matters
    }

    fn top(&self, hits: &[Hit], at: (f32, f32)) -> Option<Id> {
        let under = hits.iter().enumerate().filter(|(_, h)| h.area.contains(at));
        under.max_by_key(|(i, h)| (h.level, *i)).map(|(_, h)| h.id)
    }

    fn scroll_under(&self, at: (f32, f32), axis: Axis) -> Option<Id> {
        // A window above others takes the wheel, also where it doesn't scroll.
        let level = self.seen_hits.iter().filter(|h| h.area.contains(at)).map(|h| h.level).max().unwrap_or(0);
        let under = self.seen_scroll_hits.iter().enumerate().filter(|(_, h)| h.level >= level && h.axis == axis && h.area.contains(at));
        under.max_by_key(|(i, h)| (h.level, *i)).map(|(_, h)| h.id)
    }

    pub fn begin(&mut self, size: (f32, f32), scale: f32, now: Instant) {
        (self.width, self.height) = size;
        self.dt = now.saturating_duration_since(self.now).as_secs_f32().min(1. / 30.);
        self.now = now;
        self.frame += 1;
        self.wake = None;
        self.paint.begin(size, scale);
        self.pictures.begin(now);
        std::mem::swap(&mut self.hits, &mut self.seen_hits);
        std::mem::swap(&mut self.scroll_hits, &mut self.seen_scroll_hits);
        self.hits.clear();
        self.scroll_hits.clear();
        self.clicked.clear();
        (self.doubled, self.right, self.middle, self.dropped, self.tip) = (None, None, None, None, None);
        self.right_at = None;
        self.keys.clear();
        self.typed.clear();
        self.files.clear();
        (self.back, self.forward) = (false, false);
        for event in std::mem::take(&mut self.events) {
            self.apply(event);
        }
        self.hot = self.pointer.and_then(|at| self.top(&self.seen_hits, at));
        if self.wheel.is_some() {
            self.hot = None;
        }
        match (self.hot, self.hover_since) {
            (Some(hot), Some((id, _))) if hot == id => {}
            (hot, _) => self.hover_since = hot.map(|h| (h, now)),
        }
        self.cursor = Cursor::Arrow;
        if let Some(id) = self.active.or(self.hot) {
            self.cursor = self.seen_hits.iter().rev().find(|h| h.id == id).map_or(Cursor::Arrow, |h| h.cursor);
        }
        self.move_scrolls();
    }

    fn apply(&mut self, event: Event) {
        match event {
            Event::PointerMoved(x, y) => {
                self.pointer = Some((x, y));
                let far = (x - self.press_at.0).abs().max((y - self.press_at.1).abs()) > 5.;
                if far && self.active.is_some_and(|id| self.seen_hits.iter().any(|h| h.id == id && h.drag)) {
                    self.dragging = true;
                }
            }
            Event::PointerLeft => {
                if self.active.is_none() {
                    self.pointer = None;
                }
            }
            Event::Press(button) => {
                if self.wheel.take().is_some() {
                    return;
                }
                let Some(at) = self.pointer else { return };
                let hot = self.top(&self.seen_hits, at);
                self.keyboard = false;
                match button {
                    Button::Left => {
                        self.active = hot;
                        self.press_at = at;
                        self.dragging = false;
                        self.focus = None;
                    }
                    Button::Right => {
                        self.right = hot;
                        let level = self.seen_hits.iter().filter(|h| h.area.contains(at)).map(|h| h.level).max().unwrap_or(0);
                        self.right_at = Some((at, level));
                    }
                    Button::Middle => match self.scroll_under(at, Axis::Y).map(|id| (id, Axis::Y)).or_else(|| self.scroll_under(at, Axis::X).map(|id| (id, Axis::X))) {
                        Some((id, axis)) if self.scrolls.get(&id).is_some_and(|s| s.most() > 0.) => self.wheel = Some(Wheel { id, axis, origin: at }),
                        _ => self.middle = hot,
                    },
                    Button::Back => self.back = true,
                    Button::Forward => self.forward = true,
                }
            }
            Event::Release(Button::Left) => {
                let hot = self.pointer.and_then(|at| self.top(&self.seen_hits, at));
                let Some(id) = self.active.take() else { return };
                if std::mem::take(&mut self.dragging) {
                    self.dropped = Some(id);
                } else if hot == Some(id) {
                    self.clicked.push(id);
                    let again = self.last_click.is_some_and(|(last, time, at)| {
                        last == id && self.now.saturating_duration_since(time) < Duration::from_millis(450) && (at.0 - self.press_at.0).abs() + (at.1 - self.press_at.1).abs() < 8.
                    });
                    if again {
                        self.doubled = Some(id);
                        self.last_click = None;
                    } else {
                        self.last_click = Some((id, self.now, self.press_at));
                    }
                }
            }
            Event::Release(_) => {}
            Event::Wheel { x, y, exact } => {
                let Some(at) = self.pointer else { return };
                let (x, y) = if self.shift && x == 0. { (y, 0.) } else { (x, y) };
                for (by, axis) in [(x, Axis::X), (y, Axis::Y)] {
                    if by == 0. {
                        continue;
                    }
                    let Some(scroll) = self.scroll_under(at, axis).and_then(|id| self.scrolls.get_mut(&id)) else { continue };
                    scroll.to = (scroll.to - by).clamp(0., scroll.most());
                    if exact || self.still {
                        scroll.at = scroll.to;
                    }
                }
            }
            Event::Key(press) => {
                if press.key == Key::Tab && !press.command && !press.alt {
                    self.move_focus(press.shift);
                } else if self.keyboard && self.editing.id != self.focus && matches!(press.key, Key::Enter | Key::Space) && !press.command {
                    self.clicked.extend(self.focus);
                } else {
                    self.keys.push(press);
                }
            }
            Event::Text(text) => self.typed.push(text),
            Event::Shift(shift) => self.shift = shift,
            Event::FilesOver(over) => self.files_over = over,
            Event::Files(files) => {
                self.files_over = false;
                self.files.extend(files);
            }
            Event::Focus(focused) => {
                self.window_focused = focused;
                if !focused {
                    (self.wheel, self.active, self.dragging) = (None, None, false);
                }
            }
        }
    }

    fn move_focus(&mut self, backwards: bool) {
        let level = self.seen_hits.iter().filter(|h| h.keys).map(|h| h.level).max().unwrap_or(0);
        let ids: Vec<Id> = self.seen_hits.iter().filter(|h| h.keys && h.level == level).map(|h| h.id).collect();
        if ids.is_empty() {
            return;
        }
        let now = self.focus.and_then(|f| ids.iter().position(|id| *id == f));
        let next = match (now, backwards) {
            (Some(i), false) => (i + 1) % ids.len(),
            (Some(i), true) => (i + ids.len() - 1) % ids.len(),
            (None, false) => 0,
            (None, true) => ids.len() - 1,
        };
        self.focus = Some(ids[next]);
        self.keyboard = true;
    }

    /// `true` when the frame has to be built again because the glyphs had no room.
    pub fn end(&mut self) -> bool {
        self.level(250, |ui| ui.draw_wheel());
        if let Some((area, text)) = self.tip.take() {
            self.level(251, |ui| ui.draw_tip(area, &text));
        }
        let again = self.paint.recover();
        self.paint.texts.end_frame();
        let paint = &mut self.paint;
        self.pictures.end(|id| paint.drop_texture(id));
        if self.wheel.is_some() {
            self.cursor = Cursor::Hidden;
        }
        // Things may have moved below the pointer.
        if self.active.is_none() && self.wheel.is_none() && self.pointer.and_then(|at| self.top(&self.hits, at)) != self.hot {
            self.repaint();
        }
        let frame = self.frame;
        self.moving.retain(|_, (_, seen)| frame - *seen < 3);
        if self.focus.is_some_and(|f| !self.hits.iter().any(|h| h.id == f)) {
            self.focus = None;
        }
        again
    }

    pub fn repaint(&mut self) {
        self.wake = Some(self.now);
    }

    pub fn repaint_in(&mut self, time: Duration) {
        let at = self.now + time;
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
    }

    // Layers.

    /// Draws above everything that has a lower level, and over the whole window.
    pub fn level<R>(&mut self, level: u8, content: impl FnOnce(&mut Ui) -> R) -> R {
        let before = (self.paint.level, self.paint.clip, self.paint.opacity);
        (self.paint.level, self.paint.clip, self.paint.opacity) = (level, rect(0., 0., self.width, self.height), 1.);
        let out = content(self);
        (self.paint.level, self.paint.clip, self.paint.opacity) = before;
        out
    }

    pub fn clipped<R>(&mut self, area: Rect, content: impl FnOnce(&mut Ui) -> R) -> R {
        let before = self.paint.clip;
        self.paint.clip = before.meet(&area);
        let out = content(self);
        self.paint.clip = before;
        out
    }

    pub fn faded<R>(&mut self, opacity: f32, content: impl FnOnce(&mut Ui) -> R) -> R {
        let before = self.paint.opacity;
        self.paint.opacity = before * opacity;
        let out = content(self);
        self.paint.opacity = before;
        out
    }

    /// `false` for what is scrolled out of view.
    pub fn is_visible(&self, area: Rect) -> bool {
        !self.paint.clip.meet(&area).is_empty()
    }

    // Controls.

    fn respond(&mut self, id: Id, area: Rect, cursor: Cursor, drag: bool, keys: bool) -> Response {
        let area = area.meet(&self.paint.clip);
        if !area.is_empty() {
            self.hits.push(Hit { level: self.paint.level, id, area, cursor, drag, keys });
        }
        Response {
            hovered: self.hot == Some(id) && self.active.is_none_or(|a| a == id),
            held: self.active == Some(id),
            clicked: self.clicked.contains(&id),
            double_clicked: self.doubled == Some(id),
            right_clicked: self.right == Some(id),
            middle_clicked: self.middle == Some(id),
            focused: self.keyboard && self.focus == Some(id),
            dragged: self.dragging && self.active == Some(id),
            dropped: self.dropped == Some(id),
        }
    }

    /// Something that can be clicked. Draws nothing but the ring of the Tab key.
    pub fn button(&mut self, id: Id, area: Rect) -> Response {
        let r = self.respond(id, area, Cursor::Hand, false, true);
        self.focus_ring(&r, area);
        r
    }

    fn focus_ring(&mut self, r: &Response, area: Rect) {
        if r.focused {
            let accent = self.theme.accent;
            self.paint.outline(area.inset(-2.), 10., Color::CLEAR, 2., accent);
        }
    }

    /// Catches the pointer, so that what is below stays quiet.
    pub fn blocker(&mut self, id: Id, area: Rect) -> Response {
        self.respond(id, area, Cursor::Arrow, false, false)
    }

    /// Can be clicked and dragged.
    pub fn draggable(&mut self, id: Id, area: Rect, cursor: Cursor) -> Response {
        self.respond(id, area, cursor, true, false)
    }

    pub(crate) fn text_area(&mut self, id: Id, area: Rect) -> Response {
        self.respond(id, area, Cursor::Text, false, true)
    }

    /// Where the pointer was when the button went down.
    pub fn press_place(&self) -> (f32, f32) {
        self.press_at
    }

    /// Takes a key away, so that it means nothing else.
    pub fn take_key(&mut self, key: Key, command: bool) -> bool {
        let found = self.keys.iter().position(|k| k.key == key && k.command == command && !k.alt);
        found.map(|i| self.keys.remove(i)).is_some()
    }

    pub fn is_typing(&self) -> bool {
        self.focus.is_some() && self.focus == self.editing.id
    }

    pub fn leave_field(&mut self) {
        self.focus = None;
    }

    pub fn copy(&mut self, text: &str) {
        self.clipboard.set(text);
    }

    pub fn clipboard_text(&mut self) -> Option<String> {
        self.clipboard.get()
    }

    /// Glides from where it is to `to`, faster the larger `speed` is.
    pub fn glide(&mut self, id: Id, to: f32, speed: f32) -> f32 {
        let (frame, dt, still) = (self.frame, self.dt, self.still);
        let entry = self.moving.entry(id).or_insert((to, frame));
        entry.1 = frame;
        if entry.0 != to {
            entry.0 += (to - entry.0) * (1. - (-dt * speed).exp());
            if still || (to - entry.0).abs() < 0.004 * to.abs().max(1.) {
                entry.0 = to;
            }
        }
        let value = entry.0;
        if value != to {
            self.repaint();
        }
        value
    }

    /// 0 to 1 while the pointer is over it.
    pub fn glow(&mut self, id: Id, on: bool) -> f32 {
        self.glide(id.with("glow"), if on { 1. } else { 0. }, 24.)
    }

    /// A line that is dragged. Returns the new value while the user changes it.
    pub fn slider(&mut self, id: Id, area: Rect, value: f32) -> Option<f32> {
        let r = self.respond(id, area.pad(-6., 0.), Cursor::Hand, true, true);
        let at = |x: f32| ((x - area.x) / area.w.max(1.)).clamp(0., 1.);
        let mut new = None;
        if let (true, Some((x, _))) = (r.held || r.clicked || r.dropped, self.pointer) {
            new = Some(at(x));
        }
        if r.focused {
            for (key, by) in [(Key::Left, -0.05), (Key::Right, 0.05)] {
                if self.take_key(key, false) {
                    new = Some((value + by).clamp(0., 1.));
                }
            }
        }
        let shown = new.unwrap_or(value).clamp(0., 1.);
        let (_, y) = area.center();
        let thick = 4.;
        let line = rect(area.x, y - thick / 2., area.w, thick);
        let (accent, rest) = (self.theme.accent, Color::WHITE.alpha(0.18));
        self.paint.fill(line, 2., rest);
        self.paint.fill(rect(line.x, line.y, line.w * shown, thick), 2., accent);
        let glow = self.glow(id, r.hovered || r.held);
        self.paint.circle((area.x + area.w * shown, y), 6. + glow * 1.5, accent);
        self.focus_ring(&r, area);
        new
    }

    /// Whether the button of the mouse is down, or was let go just now to click.
    pub fn is_pressed(&self) -> bool {
        self.active.is_some() || !self.clicked.is_empty()
    }

    /// Whether the pointer is here and nothing higher covers the place.
    pub fn is_over(&self, area: Rect) -> bool {
        let Some(at) = self.pointer.filter(|p| area.meet(&self.paint.clip).contains(*p)) else { return false };
        self.seen_hits.iter().all(|h| h.level <= self.paint.level || !h.area.contains(at))
    }

    /// The right button was pressed here, also on a link or a button that lies in this area.
    pub fn right_clicked_in(&self, area: Rect) -> bool {
        self.right_at.is_some_and(|(at, level)| level <= self.paint.level && area.meet(&self.paint.clip).contains(at))
    }

    /// Whether the pointer pressed it and did not let go.
    pub fn is_held(&self, id: Id) -> bool {
        self.active == Some(id)
    }

    // Scrolling.

    /// Starts an area that scrolls and returns how far it is scrolled. End it with
    /// [`Self::end_scroll`].
    pub fn begin_scroll(&mut self, id: Id, area: Rect, axis: Axis) -> f32 {
        let view = if axis == Axis::X { area.w } else { area.h };
        let scale = self.paint.scale;
        let frame = self.frame;
        let scroll = self.scrolls.entry(id).or_default();
        scroll.view = view;
        scroll.seen = frame;
        let at = (scroll.at * scale).round() / scale;
        self.scroll_hits.push(ScrollHit { level: self.paint.level, id, area: area.meet(&self.paint.clip), axis });
        self.scrolling.push((id, axis, self.paint.clip));
        self.paint.clip = self.paint.clip.meet(&area);
        at
    }

    pub fn end_scroll(&mut self, area: Rect, content: f32) {
        let Some((id, axis, clip)) = self.scrolling.pop() else { return };
        self.paint.clip = clip;
        let Some(scroll) = self.scrolls.get_mut(&id) else { return };
        scroll.content = content;
        let most = scroll.most();
        if scroll.to > most || scroll.at > most {
            (scroll.to, scroll.at) = (scroll.to.min(most), scroll.at.min(most));
            self.repaint();
            return;
        }
        if axis == Axis::Y && most > 1. && area.h > 40. {
            self.scroll_bar(id, area, most);
        }
    }

    fn scroll_bar(&mut self, id: Id, area: Rect, most: f32) {
        let Some(scroll) = self.scrolls.get(&id).copied() else { return };
        let track = rect(area.right() - 12., area.y + 2., 12., area.h - 4.);
        let long = (area.h / (area.h + most) * track.h).max(28.).min(track.h.max(1.));
        let bar = id.with("bar");
        let r = self.respond(bar, track, Cursor::Arrow, true, false);
        let room = (track.h - long).max(1.);
        if let (true, Some((_, y))) = (r.held, self.pointer) {
            let key = id.with("grip");
            // Where on the grip it was taken.
            let start = self.moving.get(&key).map(|m| m.0).unwrap_or_else(|| {
                let top = track.y + scroll.at / most * room;
                if (top..top + long).contains(&y) { y - top } else { long / 2. }
            });
            self.moving.insert(key, (start, self.frame));
            let at = ((y - start - track.y) / room).clamp(0., 1.) * most;
            if let Some(s) = self.scrolls.get_mut(&id) {
                (s.at, s.to) = (at, at);
            }
        }
        let over = self.pointer.is_some_and(|p| area.contains(p));
        let glow = self.glow(bar, r.hovered || r.held);
        let seen = self.glide(bar.with("seen"), if over || r.held { 1. } else { 0. }, 10.);
        if seen > 0.01 {
            let at = self.scrolls.get(&id).map_or(0., |s| s.at);
            let w = 4. + 3. * glow;
            let grip = rect(track.right() - 3. - w, track.y + at / most * room, w, long);
            self.paint.fill(grip, w / 2., Color::WHITE.alpha((0.16 + 0.2 * glow) * seen));
        }
    }

    pub fn scroll_at(&self, id: Id) -> f32 {
        self.scrolls.get(&id).map_or(0., |s| s.at)
    }

    /// How far it could be scrolled in the frame before.
    pub fn scroll_most(&self, id: Id) -> f32 {
        self.scrolls.get(&id).map_or(0., |s| s.most())
    }

    pub fn scroll_to(&mut self, id: Id, to: f32, at_once: bool) {
        let s = self.scrolls.entry(id).or_default();
        s.to = if s.content > 0. { to.clamp(0., s.most()) } else { to.max(0.) };
        if at_once {
            s.at = s.to;
        }
        if s.at != s.to || at_once {
            self.repaint();
        }
    }

    pub fn scroll_by(&mut self, id: Id, by: f32) {
        let to = self.scrolls.get(&id).map_or(0., |s| s.to) + by;
        self.scroll_to(id, to, false);
    }

    /// `true` while the user moves it, so that nothing else should.
    pub fn is_scrolled_by_hand(&self, id: Id) -> bool {
        self.active == Some(id.with("bar")) || self.wheel.as_ref().is_some_and(|w| w.id == id)
    }

    fn move_scrolls(&mut self) {
        if let (Some(wheel), Some((x, y))) = (&self.wheel, self.pointer) {
            let far = if wheel.axis == Axis::X { x - wheel.origin.0 } else { y - wheel.origin.1 };
            let speed = (far.abs() - 10.).max(0.);
            // Slow close to the mark, fast far away.
            let speed = far.signum() * (speed * 4. + speed * speed * 0.06).min(9000.);
            if let Some(s) = self.scrolls.get_mut(&wheel.id) {
                s.to = (s.at + speed * self.dt).clamp(0., s.most());
                s.at = s.to;
            }
            self.wake = Some(self.now);
        }
        let (dt, frame) = (self.dt, self.frame);
        let mut moving = false;
        self.scrolls.retain(|_, s| {
            if s.at != s.to {
                s.at += (s.to - s.at) * (1. - (-dt * 20.).exp());
                if (s.to - s.at).abs() < 0.4 {
                    s.at = s.to;
                }
                moving = true;
            }
            frame - s.seen < 100_000
        });
        if moving {
            self.wake = Some(self.now);
        }
    }

    fn draw_wheel(&mut self) {
        let Some(wheel) = &self.wheel else { return };
        let ((x, y), axis) = (wheel.origin, wheel.axis);
        let accent = self.theme.accent;
        self.paint.shadow(rect(x - 14., y - 12., 28., 28.), 14., 10., Color::BLACK.alpha(0.5));
        self.paint.outline(rect(x - 14., y - 14., 28., 28.), 14., Color::hex(0x1b1b20).alpha(0.95), 1.5, Color::WHITE.alpha(0.35));
        self.paint.circle((x, y), 2.2, accent);
        let arrows = if axis == Axis::X { [(crate::Icon::Left, -8., 0.), (crate::Icon::Right, 8., 0.)] } else { [(crate::Icon::Up, 0., -8.), (crate::Icon::Down, 0., 8.)] };
        for (icon, dx, dy) in arrows {
            self.paint.icon(rect(x + dx - 4., y + dy - 4., 8., 8.), icon, 8., Color::WHITE.alpha(0.8));
        }
    }

    // Tips.

    /// Shows a few words when the pointer rests on the control.
    pub fn tip(&mut self, id: Id, r: &Response, area: Rect, text: &str) {
        let Some((over, since)) = self.hover_since.filter(|_| r.hovered && !r.held) else { return };
        if over != id {
            return;
        }
        let waited = self.now.saturating_duration_since(since);
        let wait = Duration::from_millis(550);
        if waited >= wait {
            self.tip = Some((area, text.to_owned()));
        } else {
            self.repaint_in(wait - waited);
        }
    }

    fn draw_tip(&mut self, area: Rect, text: &str) {
        let font = Font::regular(12.5);
        let w = (self.paint.measure(text, font) + 20.).min(self.width - 16.);
        let x = (area.center().0 - w / 2.).clamp(8., (self.width - w - 8.).max(8.));
        let above = area.y - 36.;
        let y = if above < 4. { area.bottom() + 8. } else { above };
        let r = rect(x, y, w, 28.);
        self.paint.shadow(r.moved(0., 3.), 8., 12., Color::BLACK.alpha(0.5));
        self.paint.outline(r, 7., Color::hex(0x26262c), 1., self.theme.line);
        self.paint.text(r.pad(10., 0.), text, font, self.theme.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Test {
        ui: Ui,
        now: Instant,
    }

    impl Test {
        fn new() -> Self {
            Self { ui: Ui::default(), now: Instant::now() }
        }
        fn frame<R>(&mut self, events: &[Event], content: impl FnOnce(&mut Ui) -> R) -> R {
            events.iter().for_each(|e| {
                self.ui.event(e.clone());
            });
            self.now += Duration::from_millis(16);
            self.ui.begin((400., 300.), 1., self.now);
            let out = content(&mut self.ui);
            self.ui.end();
            out
        }
    }

    const LEFT: [Event; 2] = [Event::Press(Button::Left), Event::Release(Button::Left)];

    #[test]
    fn the_topmost_control_gets_the_click() {
        let mut t = Test::new();
        let draw = |ui: &mut Ui| {
            let row = ui.button(Id::new("row"), rect(0., 0., 200., 50.));
            let heart = ui.button(Id::new("heart"), rect(150., 0., 50., 50.));
            let menu = ui.level(10, |ui| ui.button(Id::new("menu"), rect(0., 0., 20., 20.)));
            ui.button(Id::new("late"), rect(0., 0., 20., 20.));
            (row, heart, menu)
        };
        t.frame(&[], draw);
        let (row, heart, menu) = t.frame(&[Event::PointerMoved(160., 10.), LEFT[0].clone(), LEFT[1].clone()], draw);
        assert!(!row.clicked && heart.clicked && !menu.clicked && heart.hovered);
        let (row, heart, menu) = t.frame(&[Event::PointerMoved(10., 10.), LEFT[0].clone()], draw);
        assert!(!row.held && !heart.held && menu.held);
        let (_, _, menu) = t.frame(&[Event::PointerMoved(300., 10.), LEFT[1].clone()], draw);
        assert!(!menu.clicked, "let go elsewhere");
    }

    #[test]
    fn the_right_button_belongs_to_the_whole_area() {
        let mut t = Test::new();
        let row = rect(0., 0., 200., 50.);
        let draw = |ui: &mut Ui| {
            ui.button(Id::new("row"), row);
            ui.button(Id::new("link"), rect(150., 0., 50., 50.));
            ui.level(10, |ui| ui.blocker(Id::new("menu"), rect(0., 0., 20., 20.)));
            (ui.right_clicked_in(row), ui.clipped(rect(0., 0., 100., 50.), |ui| ui.right_clicked_in(row)))
        };
        let right = |x: f32| [Event::PointerMoved(x, 10.), Event::Press(Button::Right), Event::Release(Button::Right)];
        t.frame(&[], draw);
        assert_eq!(t.frame(&right(60.), draw), (true, true));
        assert_eq!(t.frame(&right(160.), draw), (true, false), "on a link, and where it is not seen");
        assert_eq!(t.frame(&[], draw), (false, false));
        assert_eq!(t.frame(&right(10.), draw), (false, false), "under a menu");
        assert_eq!(t.frame(&right(300.), draw), (false, false));
    }

    #[test]
    fn two_quick_clicks() {
        let mut t = Test::new();
        let draw = |ui: &mut Ui| ui.button(Id::new("row"), rect(0., 0., 200., 50.));
        t.frame(&[Event::PointerMoved(1., 1.)], draw);
        assert!(!t.frame(&LEFT, draw).double_clicked);
        assert!(t.frame(&LEFT, draw).double_clicked);
        assert!(!t.frame(&LEFT, draw).double_clicked, "the third is a first one again");
    }

    #[test]
    fn a_slider_follows_the_newest_place() {
        let mut t = Test::new();
        let draw = |ui: &mut Ui| ui.slider(Id::new("s"), rect(100., 0., 100., 20.), 0.);
        t.frame(&[Event::PointerMoved(120., 10.)], draw);
        assert_eq!(t.frame(&[Event::Press(Button::Left)], draw), Some(0.2));
        assert_eq!(t.frame(&[Event::PointerMoved(130., 10.), Event::PointerMoved(175., 90.)], draw), Some(0.75));
        assert_eq!(t.frame(&[Event::PointerMoved(900., 90.), Event::Release(Button::Left)], draw), Some(1.));
        assert_eq!(t.frame(&[Event::PointerMoved(150., 10.)], draw), None);
    }

    #[test]
    fn wheel_scrolls_the_innermost_and_never_too_far() {
        let mut t = Test::new();
        let (outer, inner) = (Id::new("outer"), Id::new("inner"));
        let draw = |ui: &mut Ui| {
            let area = rect(0., 0., 200., 100.);
            let at = ui.begin_scroll(outer, area, Axis::Y);
            let row = rect(0., 10. - at, 200., 50.);
            ui.begin_scroll(inner, row, Axis::X);
            ui.end_scroll(row, 1000.);
            ui.end_scroll(area, 150.);
            at
        };
        t.frame(&[Event::PointerMoved(20., 20.)], draw);
        t.frame(&[Event::Wheel { x: 0., y: -500., exact: false }], draw);
        for _ in 0..60 {
            t.frame(&[], draw);
        }
        assert_eq!((t.ui.scroll_at(outer), t.ui.scroll_at(inner)), (50., 0.));
        // The row went up with the page, the pointer follows it.
        t.frame(&[Event::PointerMoved(20., 5.), Event::Wheel { x: -30., y: 0., exact: true }], draw);
        assert_eq!(t.ui.scroll_at(inner), 30.);
        assert!(t.ui.wake.is_none(), "nothing moves any more");
        t.frame(&[Event::PointerMoved(20., 20.), Event::Press(Button::Middle)], draw);
        assert_eq!(t.ui.cursor, Cursor::Hidden);
        for _ in 0..200 {
            t.frame(&[Event::PointerMoved(20., -80.)], draw);
        }
        assert_eq!(t.ui.scroll_at(outer), 0.);
        t.frame(&LEFT, draw);
        assert_eq!(t.ui.cursor, Cursor::Arrow);
    }

    #[test]
    fn tab_goes_through_the_controls_and_enter_presses_them() {
        let key = |key| Event::Key(KeyPress { key, text: None, command: false, shift: false, alt: false, again: false });
        let mut t = Test::new();
        let draw = |ui: &mut Ui| [0, 1].map(|i| ui.button(Id::new(i), rect(i as f32 * 50., 0., 40., 40.)));
        t.frame(&[], draw);
        assert!(t.frame(&[key(Key::Tab)], draw)[0].focused);
        assert!(t.frame(&[key(Key::Tab)], draw)[1].focused);
        assert!(t.frame(&[key(Key::Enter)], draw)[1].clicked);
        assert!(t.frame(&[key(Key::Tab)], draw)[0].focused);
        t.frame(&[Event::PointerMoved(300., 200.), LEFT[0].clone()], draw);
        t.frame(&[key(Key::Space)], draw);
        assert!(t.ui.take_key(Key::Space, false), "free for the program");
    }
}
