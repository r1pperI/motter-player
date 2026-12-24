//! Pictures on the graphics card: asked for when they are seen, dropped a while after.

use crate::geometry::{Color, Rect};
use crate::icons::Icon;
use crate::paint::{Fill, Image, TextureId};
use crate::ui::Ui;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

struct Ready {
    /// It was asked for this many pixels.
    px: u32,
    id: TextureId,
    size: (u32, u32),
    main: Color,
    since: Instant,
    seen: Instant,
}

/// Somebody else loads them: takes `wanted` after a frame and gives them to [`Ui::provide`].
pub struct Pictures {
    ready: HashMap<String, Vec<Ready>>,
    asked: HashSet<(String, u32)>,
    failed: HashMap<(String, u32), Instant>,
    pub wanted: Vec<(String, u32)>,
    now: Instant,
}

impl Default for Pictures {
    fn default() -> Self {
        Self { ready: HashMap::new(), asked: HashSet::new(), failed: HashMap::new(), wanted: Vec::new(), now: Instant::now() }
    }
}

const KEEP: Duration = Duration::from_secs(8);
const TRY_AGAIN: Duration = Duration::from_secs(30);

pub struct Picture {
    pub id: TextureId,
    pub size: (u32, u32),
    /// The strongest color in it.
    pub main: Color,
    /// 0 to 1 while it appears.
    pub shown: f32,
}

impl Pictures {
    pub(crate) fn begin(&mut self, now: Instant) {
        self.now = now;
    }

    pub(crate) fn end(&mut self, mut drop: impl FnMut(TextureId)) {
        let now = self.now;
        self.ready.retain(|_, all| {
            all.retain(|r| {
                let keep = now.saturating_duration_since(r.seen) < KEEP;
                if !keep {
                    drop(r.id);
                }
                keep
            });
            !all.is_empty()
        });
    }

    /// The picture, sharp for this many pixels as soon as it is there.
    pub fn get(&mut self, url: &str, px: u32) -> Option<Picture> {
        // A window that is made larger doesn't need every size in between.
        let px = px.next_multiple_of(if px > 256 { 128 } else { 16 });
        let now = self.now;
        let known = self.ready.get_mut(url);
        // One that is a little larger does as well.
        let exact = known.as_ref().is_some_and(|all| all.iter().any(|r| (px..=px * 2).contains(&r.px)));
        if !exact {
            let key = (url.to_owned(), px);
            let failed = self.failed.get(&key).is_some_and(|at| now.saturating_duration_since(*at) < TRY_AGAIN);
            if !failed && self.asked.insert(key.clone()) {
                self.wanted.push(key);
            }
        }
        let best = known?.iter_mut().min_by_key(|r| (r.px < px, r.px.abs_diff(px)))?;
        best.seen = now;
        let shown = (now.saturating_duration_since(best.since).as_secs_f32() / 0.18).min(1.);
        Some(Picture { id: best.id, size: best.size, main: best.main, shown })
    }

    pub fn count(&self) -> usize {
        self.ready.values().map(Vec::len).sum()
    }
}

impl Ui {
    /// The answer to one of [`Pictures::wanted`].
    pub fn provide(&mut self, url: String, px: u32, image: Option<Image>) {
        let key = (url, px);
        self.pictures.asked.remove(&key);
        let now = self.pictures.now;
        let Some(image) = image else {
            self.pictures.failed.insert(key, now);
            return;
        };
        let (size, main) = ((image.width, image.height), image.main_color());
        let id = self.paint.add_texture(image);
        let all = self.pictures.ready.entry(key.0).or_default();
        // It only gets sharper: no need to appear anew.
        let since = all.iter().map(|r| r.since).min().unwrap_or(now);
        for old in std::mem::take(all) {
            if old.px <= px && px - old.px < 48 {
                self.paint.drop_texture(old.id);
            } else {
                all.push(old);
            }
        }
        all.push(Ready { px, id, size, main, since, seen: now });
    }

    /// A cover, or its place with an icon until it is there.
    pub fn cover(&mut self, area: Rect, radius: f32, url: Option<&str>, icon: Icon) {
        if !self.is_visible(area) {
            return;
        }
        let px = (area.w.max(area.h) * self.paint.scale).ceil() as u32;
        let picture = url.and_then(|u| self.pictures.get(u, px));
        let shown = picture.as_ref().map_or(0., |p| if self.still { 1. } else { p.shown });
        if shown < 1. {
            // The heart stands for Liked Songs.
            let (from, to) = if icon == Icon::Heart { (0x5a34e6, 0xecd0ff) } else { (0x303033, 0x242427) };
            self.paint.fill(area, radius, Fill::slope(Color::hex(from), Color::hex(to)));
            let size = (area.w.min(area.h) * 0.42).clamp(10., 96.);
            self.paint.icon(area, icon, size, Color::WHITE.alpha(if url.is_some() { 0.35 } else { 0.95 }));
        }
        if let Some(p) = picture {
            self.paint.picture(area, radius, p.id, p.size, Color::WHITE.alpha(shown));
            if shown < 1. {
                self.repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::rect;

    #[test]
    fn pictures_come_and_go() {
        let mut ui = Ui::default();
        let mut now = Instant::now();
        let mut frame = |ui: &mut Ui, draw: bool, ms: u64| {
            now += Duration::from_millis(ms);
            ui.begin((200., 200.), 1., now);
            if draw {
                ui.cover(rect(0., 0., 40., 40.), 4., Some("a"), Icon::Note);
            }
            ui.cover(rect(0., 500., 40., 40.), 4., Some("far away"), Icon::Note);
            ui.end();
            std::mem::take(&mut ui.pictures.wanted)
        };
        assert_eq!(frame(&mut ui, true, 0), [("a".to_owned(), 48)]);
        assert!(frame(&mut ui, true, 1).is_empty(), "asked once");
        ui.provide("a".into(), 48, Some(Image { width: 48, height: 48, rgba: vec![9; 48 * 48 * 4] }));
        frame(&mut ui, true, 1);
        assert_eq!(ui.pictures.count(), 1);
        frame(&mut ui, false, 9_000);
        assert_eq!((ui.pictures.count(), ui.paint.dropped.len()), (0, 1));
        assert_eq!(frame(&mut ui, true, 1).len(), 1);
        ui.provide("a".into(), 48, None);
        assert!(frame(&mut ui, true, 1).is_empty());
        assert_eq!(frame(&mut ui, true, 31_000).len(), 1, "tries again later");
    }

    #[test]
    fn sizes_of_one_picture_do_not_push_each_other_out() {
        let mut ui = Ui::default();
        let now = Instant::now();
        let mut asked = Vec::new();
        for i in 0..6 {
            ui.begin((400., 400.), 1., now + Duration::from_millis(i * 20));
            for side in [46., 72., 44., 300.] {
                ui.cover(rect(0., 0., side, side), 4., Some("a"), Icon::Note);
            }
            ui.end();
            for (url, px) in std::mem::take(&mut ui.pictures.wanted) {
                asked.push(px);
                ui.provide(url, px, Some(Image { width: px, height: px, rgba: vec![9; (px * px * 4) as usize] }));
            }
        }
        assert_eq!(asked, [48, 80, 384]);
        assert_eq!(ui.pictures.count(), 2);
    }
}
