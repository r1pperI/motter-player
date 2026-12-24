//! A field for text.

use crate::geometry::{rect, Rect};
use crate::text::{Align, Font};
use crate::ui::{Id, Key, KeyPress, Ui};
use std::time::Duration;

#[derive(Default)]
pub struct Clipboard {
    system: Option<arboard::Clipboard>,
    /// For tests, and when the system has none.
    own: String,
}

impl Clipboard {
    fn system(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.system.is_none() && !cfg!(test) {
            self.system = arboard::Clipboard::new().ok();
        }
        self.system.as_mut()
    }
    pub fn set(&mut self, text: &str) {
        self.own = text.to_owned();
        if let Some(c) = self.system() {
            let _ = c.set_text(text.to_owned());
        }
    }
    pub fn get(&mut self) -> Option<String> {
        match self.system() {
            Some(c) => c.get_text().ok(),
            None => Some(self.own.clone()),
        }
    }
}

/// The field that is written in. There is only one at a time.
#[derive(Default)]
pub(crate) struct Editing {
    pub id: Option<Id>,
    /// Where letters go, and the other end of what is chosen.
    at: usize,
    from: usize,
    scroll: f32,
    moved: Option<std::time::Instant>,
}

impl Editing {
    fn chosen(&self) -> std::ops::Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Field {
    pub focused: bool,
    pub changed: bool,
    /// Enter was pressed.
    pub entered: bool,
}

fn before(text: &str, at: usize, word: bool) -> usize {
    let mut rest = text[..at].char_indices().rev().peekable();
    if !word {
        return rest.next().map_or(0, |(i, _)| i);
    }
    let mut to = at;
    while let Some((i, _)) = rest.next_if(|(_, c)| !c.is_alphanumeric()) {
        to = i;
    }
    while let Some((i, _)) = rest.next_if(|(_, c)| c.is_alphanumeric()) {
        to = i;
    }
    to
}

fn after(text: &str, at: usize, word: bool) -> usize {
    let mut rest = text[at..].char_indices().peekable();
    if word {
        while rest.next_if(|(_, c)| c.is_alphanumeric()).is_some() {}
        while rest.next_if(|(_, c)| !c.is_alphanumeric()).is_some() {}
    } else {
        rest.next();
    }
    rest.peek().map_or(text.len(), |(i, _)| at + i)
}

impl Ui {
    /// Puts the cursor into a field.
    pub fn enter_field(&mut self, id: Id, text: &str) {
        self.focus = Some(id);
        self.editing = Editing { id: Some(id), at: text.len(), from: 0, scroll: 0., moved: Some(self.now) };
        self.repaint();
    }

    /// One line of text inside `area`, without a frame around it. With `secret` it shows dots.
    pub fn field(&mut self, id: Id, area: Rect, text: &mut String, hint: &str, font: Font, secret: bool) -> Field {
        let r = self.text_area(id, area);
        let mut out = Field::default();
        if r.held && self.focus != Some(id) {
            self.focus = Some(id);
        }
        out.focused = self.focus == Some(id);
        if out.focused && self.editing.id != Some(id) {
            self.editing = Editing { id: Some(id), at: text.len(), from: if r.held { text.len() } else { 0 }, scroll: 0., moved: Some(self.now) };
        }
        if out.focused {
            let len = text.len();
            let e = &mut self.editing;
            (e.at, e.from) = (e.at.min(len), e.from.min(len));
            while !text.is_char_boundary(e.at) {
                e.at -= 1;
            }
            while !text.is_char_boundary(e.from) {
                e.from -= 1;
            }
            (out.changed, out.entered) = self.edit(text, secret);
        } else if self.editing.id == Some(id) {
            self.editing.id = None;
        }

        let theme = self.theme;
        let shown = if secret { "•".repeat(text.chars().count()) } else { text.clone() };
        let place = |byte: usize| if secret { text[..byte].chars().count() * '•'.len_utf8() } else { byte };
        let scale = self.paint.scale;
        let layout = self.paint.texts.layout(&shown, Font { size: font.size * scale, ..font }, None, 1, Align::Left);
        let caret = |byte: usize| layout.carets.iter().filter(|c| c.0 <= byte).max_by_key(|c| c.0).map_or(0., |c| c.1) / scale;

        // Choosing with the pointer.
        if let (true, Some((x, _))) = (r.held, self.pointer) {
            let x = (x - area.x + self.editing.scroll) * scale;
            let near = layout.carets.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map_or(0, |c| c.0);
            let byte = if secret { text.char_indices().nth(near / '•'.len_utf8()).map_or(text.len(), |c| c.0) } else { near };
            let first = self.press_place();
            let started = self.pointer.is_some_and(|p| (p.0 - first.0).abs() < 3.) && !self.shift;
            self.editing.at = byte;
            if started {
                self.editing.from = byte;
            }
            self.editing.moved = Some(self.now);
        }
        if r.double_clicked {
            (self.editing.from, self.editing.at) = (0, text.len());
        }

        let line = (font.size * font.leading).round();
        let top = area.y + (area.h - line) / 2.;
        if out.focused {
            let x = caret(place(self.editing.at));
            let e = &mut self.editing;
            e.scroll = e.scroll.min(x).max(x - area.w + 2.).max(0.);
            let (scroll, chosen) = (e.scroll, e.chosen());
            let since = self.now.saturating_duration_since(e.moved.unwrap_or(self.now)).as_millis() as u64;
            self.clipped(area, |ui| {
                if !chosen.is_empty() {
                    let (a, b) = (caret(place(chosen.start)), caret(place(chosen.end)));
                    ui.paint.fill(rect(area.x + a - scroll, top, b - a, line), 2., theme.accent.alpha(0.35));
                }
                ui.paint.place(&layout, area.x - scroll, top, theme.text);
                if text.is_empty() {
                    ui.paint.text(area, hint, font, theme.third);
                }
                if since / 530 % 2 == 0 {
                    ui.paint.fill(rect(area.x + x - scroll, top, 1.5, line), 0., theme.accent);
                }
            });
            self.repaint_in(Duration::from_millis(530 - since % 530));
        } else if text.is_empty() {
            self.paint.text(area, hint, font, theme.second);
        } else {
            self.paint.text(area, &shown, font, theme.text);
        }
        out
    }

    fn edit(&mut self, text: &mut String, secret: bool) -> (bool, bool) {
        let (mut changed, mut entered) = (false, false);
        let mut rest = Vec::new();
        for press in std::mem::take(&mut self.keys) {
            let KeyPress { key, command, shift, alt, .. } = press;
            let e = &mut self.editing;
            let word = if cfg!(target_os = "macos") { alt } else { command };
            let chosen = e.chosen();
            let to = match key {
                Key::Left if !shift && !chosen.is_empty() => Some(chosen.start),
                Key::Right if !shift && !chosen.is_empty() => Some(chosen.end),
                Key::Left => Some(before(text, e.at, word)),
                Key::Right => Some(after(text, e.at, word)),
                Key::Home | Key::Up => Some(0),
                Key::End | Key::Down => Some(text.len()),
                _ => None,
            };
            if let Some(to) = to {
                e.at = to;
                if !shift {
                    e.from = to;
                }
                e.moved = Some(self.now);
                continue;
            }
            let mut put = None;
            match key {
                Key::Enter => entered = true,
                Key::Backspace if chosen.is_empty() => {
                    e.from = before(text, e.at, word);
                    put = Some(String::new());
                }
                Key::Delete if chosen.is_empty() => {
                    e.from = after(text, e.at, word);
                    put = Some(String::new());
                }
                Key::Backspace | Key::Delete => put = Some(String::new()),
                Key::Letter('a') if command => (e.from, e.at) = (0, text.len()),
                Key::Letter('c' | 'x') if command => {
                    if !chosen.is_empty() && !secret {
                        self.clipboard.set(&text[chosen]);
                        if key == Key::Letter('x') {
                            put = Some(String::new());
                        }
                    }
                }
                Key::Letter('v') if command => put = self.clipboard.get(),
                _ => match press.text.as_ref().filter(|t| !command && t.chars().all(|c| !c.is_control())) {
                    Some(t) => put = Some(t.clone()),
                    None => {
                        rest.push(press);
                        continue;
                    }
                },
            }
            changed |= self.put(text, put);
        }
        self.keys = rest;
        for typed in std::mem::take(&mut self.typed) {
            changed |= self.put(text, Some(typed));
        }
        (changed, entered)
    }

    /// Puts something in the place of what is chosen.
    fn put(&mut self, text: &mut String, new: Option<String>) -> bool {
        let Some(new) = new else { return false };
        let new: String = new.trim_matches(['\n', '\r']).chars().map(|c| if c.is_control() { ' ' } else { c }).take(4096).collect();
        let e = &mut self.editing;
        let chosen = e.chosen();
        if chosen.is_empty() && new.is_empty() {
            return false;
        }
        text.replace_range(chosen.clone(), &new);
        e.at = chosen.start + new.len();
        e.from = e.at;
        e.moved = Some(self.now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Button, Event};
    use std::time::Instant;

    fn key(key: Key, text: Option<&str>, command: bool, shift: bool) -> Event {
        Event::Key(KeyPress { key, text: text.map(Into::into), command, shift, alt: false, again: false })
    }

    #[test]
    fn writing_choosing_and_moving() {
        let (mut ui, mut text) = (Ui::default(), String::new());
        let id = Id::new("f");
        let mut now = Instant::now();
        let mut frame = |events: Vec<Event>, text: &mut String| {
            events.into_iter().for_each(|e| {
                ui.event(e);
            });
            now += Duration::from_millis(600);
            ui.begin((300., 100.), 1., now);
            let out = ui.field(id, rect(10., 10., 200., 30.), text, "Hint", Font::regular(14.), false);
            ui.end();
            out
        };
        assert!(!frame(vec![], &mut text).focused);
        assert!(!frame(vec![key(Key::Letter('x'), Some("x"), false, false)], &mut text).changed);
        frame(vec![Event::PointerMoved(20., 20.), Event::Press(Button::Left), Event::Release(Button::Left)], &mut text);
        // The press is seen in the frame where the button is down.
        frame(vec![Event::Press(Button::Left)], &mut text);
        assert!(frame(vec![Event::Release(Button::Left)], &mut text).focused);
        let write = |t: &str| t.chars().map(|c| key(Key::Other, Some(&c.to_string()), false, false)).collect::<Vec<_>>();
        assert!(frame(write("Пока не"), &mut text).changed);
        assert_eq!(text, "Пока не");
        // A whole word: with Option on a Mac, with Ctrl elsewhere.
        let mac = cfg!(target_os = "macos");
        frame(vec![Event::Key(KeyPress { key: Key::Backspace, text: None, command: !mac, shift: false, alt: mac, again: false })], &mut text);
        assert_eq!(text, "Пока ");
        frame(vec![key(Key::Home, None, false, false), key(Key::Right, None, false, true), key(Key::Letter('x'), None, true, false)], &mut text);
        assert_eq!(text, "ока ");
        frame(vec![key(Key::End, None, false, false), key(Key::Letter('v'), None, true, false), key(Key::Letter('v'), None, true, false)], &mut text);
        assert_eq!(text, "ока ПП");
        frame(vec![key(Key::Letter('a'), None, true, false), Event::Text("é\nb".into())], &mut text);
        assert_eq!(text, "é b");
        frame(vec![key(Key::Left, None, false, false), key(Key::Delete, None, false, false)], &mut text);
        assert_eq!(text, "é ");
        assert!(frame(vec![key(Key::Enter, None, false, false)], &mut text).entered);
        text.clear();
        assert!(!frame(vec![key(Key::Backspace, None, false, false)], &mut text).changed, "the text was changed from outside");
    }
}
