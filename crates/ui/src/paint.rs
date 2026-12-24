//! Collects what a frame shows as a list of boxes for the graphics card. One texture holds all
//! glyphs and icons, every picture has its own.

use crate::geometry::{rect, Color, Rect};
use crate::icons::{self, Icon};
use crate::text::{Align, Font, Layout, Texts};
use cosmic_text::{CacheKey, SwashContent};
use std::collections::{BTreeMap, HashMap};

/// Pixels with their color already multiplied by how visible they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(pub(crate) u32);

pub(crate) const ATLAS: TextureId = TextureId(0);
pub(crate) const ATLAS_SIZE: u32 = 1024;

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(crate) struct Instance {
    pub rect: [f32; 4],
    /// Left, top, right, bottom.
    pub clip: [f32; 4],
    pub uv: [f32; 4],
    /// Radius, width of the border, softness, kind.
    pub shape: [f32; 4],
    /// Direction of the gradient, or start and length of an arc in the last two.
    pub more: [f32; 4],
    pub a: Color,
    pub b: Color,
    pub line: Color,
}

const BOX: f32 = 0.;
const TEXTURE: f32 = 1.;
const SHADOW: f32 = 2.;
const ARC: f32 = 3.;

#[derive(Default)]
pub(crate) struct List {
    pub boxes: Vec<Instance>,
    /// Which texture from which box on.
    pub batches: Vec<(TextureId, usize)>,
}

#[derive(Clone, Copy)]
struct Slot {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    left: i32,
    top: i32,
    colored: bool,
}

#[derive(Default)]
struct Atlas {
    glyphs: HashMap<CacheKey, Option<Slot>>,
    icons: HashMap<(Icon, u32), Slot>,
    /// Rows of the same height: top, height, how far they are filled.
    rows: Vec<(u32, u32, u32)>,
    overflow: bool,
}

impl Atlas {
    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let (w, h) = (w + 1, h + 1);
        let fits = |r: &&mut (u32, u32, u32)| r.1 >= h && r.1 <= h + h / 4 + 2 && r.2 + w <= ATLAS_SIZE;
        if let Some(row) = self.rows.iter_mut().find(fits) {
            row.2 += w;
            return Some((row.2 - w, row.0));
        }
        let top = self.rows.last().map_or(0, |r| r.0 + r.1);
        if top + h > ATLAS_SIZE || w > ATLAS_SIZE {
            self.overflow = true;
            return None;
        }
        self.rows.push((top, h, w));
        Some((0, top))
    }
}

/// How a box is filled.
#[derive(Clone, Copy)]
pub struct Fill {
    from: Color,
    to: Color,
    direction: (f32, f32),
}

impl From<Color> for Fill {
    fn from(c: Color) -> Self {
        Self { from: c, to: c, direction: (0., 1.) }
    }
}

impl Fill {
    pub fn down(from: Color, to: Color) -> Self {
        Self { from, to, direction: (0., 1.) }
    }
    pub fn across(from: Color, to: Color) -> Self {
        Self { from, to, direction: (1., 0.) }
    }
    pub fn slope(from: Color, to: Color) -> Self {
        Self { from, to, direction: (0.5, 0.5) }
    }
}

pub struct Painter {
    pub texts: Texts,
    pub(crate) scale: f32,
    pub(crate) lists: BTreeMap<u8, List>,
    pub(crate) level: u8,
    pub(crate) clip: Rect,
    pub(crate) opacity: f32,
    atlas: Atlas,
    /// Pieces of the atlas to send.
    pub(crate) pieces: Vec<(u32, u32, Image)>,
    pub(crate) created: Vec<(TextureId, Image)>,
    pub(crate) dropped: Vec<TextureId>,
    last_id: u32,
}

impl Default for Painter {
    fn default() -> Self {
        Self {
            texts: Texts::default(),
            scale: 1.,
            lists: BTreeMap::new(),
            level: 0,
            clip: Rect::default(),
            opacity: 1.,
            atlas: Atlas::default(),
            pieces: Vec::new(),
            created: Vec::new(),
            dropped: Vec::new(),
            last_id: 0,
        }
    }
}

impl Painter {
    pub(crate) fn begin(&mut self, size: (f32, f32), scale: f32) {
        if scale != self.scale {
            self.texts.forget();
        }
        self.scale = scale;
        self.level = 0;
        self.opacity = 1.;
        self.clip = rect(0., 0., size.0, size.1);
        for list in self.lists.values_mut() {
            list.boxes.clear();
            list.batches.clear();
        }
    }

    /// The atlas was full: `true` when it was emptied and the frame must be built again.
    pub(crate) fn recover(&mut self) -> bool {
        if !self.atlas.overflow {
            return false;
        }
        self.atlas = Atlas::default();
        self.pieces.clear();
        true
    }

    fn pixels(&self, r: Rect) -> [f32; 4] {
        // Whole pixels, so that edges are sharp and neighbours don't overlap.
        let (x, y) = ((r.x * self.scale).round(), (r.y * self.scale).round());
        [x, y, (r.right() * self.scale).round() - x, (r.bottom() * self.scale).round() - y]
    }

    fn push(&mut self, texture: Option<TextureId>, mut one: Instance) {
        let c = self.pixels(self.clip);
        one.clip = [c[0], c[1], c[0] + c[2], c[1] + c[3]];
        let grow = one.shape[2] + 1.;
        let r = one.rect;
        let outside = r[0] - grow >= one.clip[2] || r[1] - grow >= one.clip[3] || r[0] + r[2] + grow <= one.clip[0] || r[1] + r[3] + grow <= one.clip[1];
        if outside || r[2] <= 0. || r[3] <= 0. {
            return;
        }
        for c in [&mut one.a, &mut one.b, &mut one.line] {
            *c = c.alpha(self.opacity);
        }
        let list = self.lists.entry(self.level).or_default();
        match (texture, list.batches.last()) {
            (Some(t), Some((last, _))) if *last == t => {}
            (Some(t), _) => list.batches.push((t, list.boxes.len())),
            (None, None) => list.batches.push((ATLAS, 0)),
            (None, Some(_)) => {}
        }
        list.boxes.push(one);
    }

    fn plain(&self, r: Rect, fill: Fill, radius: f32, kind: f32) -> Instance {
        let px = self.pixels(r);
        let radius = (radius * self.scale).min(px[2].min(px[3]) / 2.);
        Instance {
            rect: px,
            clip: [0.; 4],
            uv: [0., 0., 1., 1.],
            shape: [radius, 0., 0., kind],
            more: [fill.direction.0, fill.direction.1, 0., 0.],
            a: fill.from,
            b: fill.to,
            line: Color::CLEAR,
        }
    }

    pub fn fill(&mut self, r: Rect, radius: f32, fill: impl Into<Fill>) {
        let one = self.plain(r, fill.into(), radius, BOX);
        self.push(None, one);
    }

    /// A box with a line inside its edge.
    pub fn outline(&mut self, r: Rect, radius: f32, fill: impl Into<Fill>, width: f32, line: Color) {
        let mut one = self.plain(r, fill.into(), radius, BOX);
        one.shape[1] = (width * self.scale).max(1.);
        one.line = line;
        self.push(None, one);
    }

    pub fn shadow(&mut self, r: Rect, radius: f32, soft: f32, color: Color) {
        let mut one = self.plain(r, color.into(), radius, SHADOW);
        one.shape[2] = soft * self.scale;
        self.push(None, one);
    }

    pub fn circle(&mut self, (x, y): (f32, f32), radius: f32, fill: impl Into<Fill>) {
        // Not on whole pixels, or small ones would jump while they move.
        let mut one = self.plain(rect(0., 0., 2. * radius, 2. * radius), fill.into(), radius, BOX);
        let s = self.scale;
        one.rect = [(x - radius) * s, (y - radius) * s, 2. * radius * s, 2. * radius * s];
        one.shape[0] = radius * s;
        self.push(None, one);
    }

    /// A part of a ring. `from` and `length` are turns, clockwise from the top.
    pub fn arc(&mut self, r: Rect, width: f32, from: f32, length: f32, color: Color) {
        let mut one = self.plain(r, color.into(), r.w / 2., ARC);
        one.shape[1] = width * self.scale;
        one.more = [0., 0., from.fract(), length];
        self.push(None, one);
    }

    pub fn measure(&mut self, text: &str, font: Font) -> f32 {
        let font = Font { size: font.size * self.scale, ..font };
        self.texts.layout(text, font, None, 1, Align::Left).width / self.scale
    }

    /// How high the text is when it is this wide.
    pub fn measure_height(&mut self, text: &str, font: Font, width: f32, lines: usize) -> f32 {
        let font = Font { size: font.size * self.scale, ..font };
        self.texts.layout(text, font, Some(width * self.scale), lines, Align::Left).height / self.scale
    }

    /// One line, in the middle of the height of the box. Ends with "…" when there is no room.
    /// Returns how wide it is.
    pub fn text(&mut self, r: Rect, text: &str, font: Font, color: Color) -> f32 {
        self.text_aligned(r, text, font, color, Align::Left)
    }

    pub fn text_aligned(&mut self, r: Rect, text: &str, font: Font, color: Color, align: Align) -> f32 {
        if r.w <= 0. || text.is_empty() {
            return 0.;
        }
        let big = Font { size: font.size * self.scale, ..font };
        let width = (r.w * self.scale).ceil();
        let mut layout = self.texts.layout(text, big, None, 1, Align::Left);
        if layout.width > width {
            layout = self.texts.layout(text, big, Some(width), 1, Align::Left);
        }
        let w = layout.width / self.scale;
        let x = match align {
            Align::Left => r.x,
            Align::Center => r.x + (r.w - w) / 2.,
            Align::Right => r.right() - w,
        };
        self.place(&layout, x, r.y + (r.h - layout.height / self.scale) / 2., color);
        w
    }

    /// Several lines from the top of the box. Returns how high they are.
    pub fn paragraph(&mut self, r: Rect, text: &str, font: Font, color: Color, lines: usize, align: Align) -> f32 {
        if text.is_empty() {
            return 0.;
        }
        let big = Font { size: font.size * self.scale, ..font };
        let layout = self.texts.layout(text, big, Some((r.w * self.scale).floor()), lines, align);
        self.place(&layout, r.x, r.y, color);
        layout.height / self.scale
    }

    /// A paragraph whose color depends on the byte of the text.
    pub fn paragraph_with(&mut self, r: Rect, text: &str, font: Font, align: Align, color: impl Fn(usize) -> Color) {
        let big = Font { size: font.size * self.scale, ..font };
        let layout = self.texts.layout(text, big, Some((r.w * self.scale).floor()), 0, align);
        self.place_with(&layout, r.x, r.y, |byte, _| color(byte));
    }

    pub fn place(&mut self, layout: &Layout, x: f32, y: f32, color: Color) {
        self.place_with(layout, x, y, |_, _| color);
    }

    /// `color` gets the byte of the text a glyph belongs to, and its line.
    pub fn place_with(&mut self, layout: &Layout, x: f32, y: f32, color: impl Fn(usize, usize) -> Color) {
        let (x, y) = ((x * self.scale).round() as i32, (y * self.scale).round() as i32);
        for g in &layout.glyphs {
            let Some(slot) = self.glyph(g.key) else { continue };
            let color = color(g.from, g.line);
            let color = if slot.colored { Color::WHITE.alpha(f32::from(color.a) / 255.) } else { color };
            let at = [(x + g.x + slot.left) as f32, (y + g.y - slot.top) as f32];
            self.stamp(slot, at, color);
        }
    }

    fn stamp(&mut self, slot: Slot, at: [f32; 2], color: Color) {
        let size = ATLAS_SIZE as f32;
        let (x, y, w, h) = (slot.x as f32, slot.y as f32, slot.w as f32, slot.h as f32);
        let one = Instance {
            rect: [at[0], at[1], w, h],
            clip: [0.; 4],
            uv: [x / size, y / size, (x + w) / size, (y + h) / size],
            shape: [0., 0., 0., TEXTURE],
            more: [0.; 4],
            a: color,
            b: color,
            line: Color::CLEAR,
        };
        self.push(Some(ATLAS), one);
    }

    fn glyph(&mut self, key: CacheKey) -> Option<Slot> {
        if let Some(slot) = self.atlas.glyphs.get(&key) {
            return *slot;
        }
        let image = self.texts.shapes.get_image_uncached(&mut self.texts.fonts, key);
        let mut slot = None;
        if let Some(image) = image.filter(|i| i.placement.width > 0 && i.placement.height > 0) {
            let (w, h) = (image.placement.width, image.placement.height);
            let colored = matches!(image.content, SwashContent::Color);
            let rgba = match image.content {
                SwashContent::Color => image.data.chunks_exact(4).flat_map(|p| [mul(p[0], p[3]), mul(p[1], p[3]), mul(p[2], p[3]), p[3]]).collect(),
                _ => image.data.iter().flat_map(|a| [*a; 4]).collect(),
            };
            let (x, y) = self.atlas.place(w, h)?;
            self.pieces.push((x, y, Image { width: w, height: h, rgba }));
            slot = Some(Slot { x, y, w, h, left: image.placement.left, top: image.placement.top, colored });
        }
        self.atlas.glyphs.insert(key, slot);
        slot
    }

    /// An icon this large in the middle of the box.
    pub fn icon(&mut self, r: Rect, icon: Icon, size: f32, color: Color) {
        let px = (size * self.scale).round().max(1.) as u32;
        let slot = match self.atlas.icons.get(&(icon, px)) {
            Some(slot) => *slot,
            None => {
                let Some((x, y)) = self.atlas.place(px, px) else { return };
                let rgba = icons::draw(icon, px).into_iter().flat_map(|a| [a; 4]).collect();
                self.pieces.push((x, y, Image { width: px, height: px, rgba }));
                let slot = Slot { x, y, w: px, h: px, left: 0, top: 0, colored: false };
                self.atlas.icons.insert((icon, px), slot);
                slot
            }
        };
        let (x, y) = r.center();
        let at = [(x * self.scale - px as f32 / 2.).round(), (y * self.scale - px as f32 / 2.).round()];
        self.stamp(slot, at, color);
    }

    pub fn add_texture(&mut self, image: Image) -> TextureId {
        self.last_id += 1;
        let id = TextureId(self.last_id);
        self.created.push((id, image));
        id
    }

    /// New content for a texture, of any size.
    pub fn change_texture(&mut self, id: TextureId, image: Image) {
        self.created.push((id, image));
    }

    pub fn drop_texture(&mut self, id: TextureId) {
        self.dropped.push(id);
    }

    /// Fills the box with the picture and cuts off what is too much. `size` is that of the picture.
    pub fn picture(&mut self, r: Rect, radius: f32, id: TextureId, size: (u32, u32), color: Color) {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let zoom = (r.w / w).max(r.h / h);
        let (u, v) = ((r.w / zoom / w).min(1.), (r.h / zoom / h).min(1.));
        let mut one = self.plain(r, color.into(), radius, TEXTURE);
        one.uv = [(1. - u) / 2., (1. - v) / 2., (1. + u) / 2., (1. + v) / 2.];
        self.push(Some(id), one);
    }
}

fn mul(c: u8, a: u8) -> u8 {
    ((u16::from(c) * u16::from(a) + 127) / 255) as u8
}

impl Image {
    /// From a PNG, JPEG or WebP file, no side longer than `most`, and cut to a square if wanted.
    pub fn decode(bytes: &[u8], most: u32, square: bool) -> Option<Image> {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(12_000);
        limits.max_image_height = Some(12_000);
        limits.max_alloc = Some(400 << 20);
        reader.limits(limits);
        let mut picture = reader.decode().ok()?;
        if square && picture.width() != picture.height() {
            let side = picture.width().min(picture.height());
            picture = picture.crop_imm((picture.width() - side) / 2, (picture.height() - side) / 2, side, side);
        }
        if picture.width().max(picture.height()) > most {
            picture = picture.resize(most, most, image::imageops::FilterType::CatmullRom);
        }
        let mut rgba = picture.into_rgba8();
        for p in rgba.pixels_mut() {
            let a = p.0[3];
            if a < 255 {
                p.0 = [mul(p.0[0], a), mul(p.0[1], a), mul(p.0[2], a), a];
            }
        }
        Some(Image { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() })
    }

    /// The strongest color of the picture.
    pub fn main_color(&self) -> Color {
        let mut buckets: HashMap<u16, ([u64; 3], u64)> = HashMap::new();
        for p in self.rgba.chunks_exact(4).step_by((self.rgba.len() / 4 / 4096).max(1)) {
            let key = u16::from(p[0] >> 5) << 6 | u16::from(p[1] >> 5) << 3 | u16::from(p[2] >> 5);
            let entry = buckets.entry(key).or_default();
            (0..3).for_each(|i| entry.0[i] += u64::from(p[i]));
            entry.1 += 1;
        }
        let score = |(sum, count): &([u64; 3], u64)| {
            let c = sum.map(|s| s as f32 / *count as f32);
            let (high, low) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
            (*count as f32).sqrt() * (0.15 + (high - low) / 255.)
        };
        let best = buckets.values().max_by(|a, b| score(a).total_cmp(&score(b)));
        best.map_or(Color::hex(0x202020), |(sum, count)| Color { r: (sum[0] / count) as u8, g: (sum[1] / count) as u8, b: (sum[2] / count) as u8, a: 255 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_outside_are_not_drawn_and_textures_are_grouped() {
        let mut p = Painter::default();
        p.begin((100., 100.), 1.);
        p.fill(rect(200., 0., 10., 10.), 0., Color::WHITE);
        assert!(p.lists.is_empty() || p.lists[&0].boxes.is_empty());
        let id = p.add_texture(Image { width: 2, height: 1, rgba: vec![255; 8] });
        p.fill(rect(0., 0., 10., 10.), 0., Color::WHITE);
        p.icon(rect(0., 0., 20., 20.), Icon::Play, 16., Color::WHITE);
        p.picture(rect(0., 0., 10., 10.), 2., id, (2, 1), Color::WHITE);
        p.fill(rect(0., 0., 10., 10.), 0., Color::WHITE);
        p.text(rect(0., 0., 50., 20.), "Hi", Font::regular(14.), Color::WHITE);
        let list = &p.lists[&0];
        assert_eq!(list.batches, [(ATLAS, 0), (id, 2), (ATLAS, 4)]);
        assert_eq!(list.boxes[2].uv, [0.25, 0., 0.75, 1.], "the middle of a wide picture");
        assert_eq!(p.pieces.len(), 3);
        assert!(!p.recover());
    }

    #[test]
    fn a_full_atlas_starts_again() {
        let mut p = Painter::default();
        p.begin((9000., 100.), 1.);
        for size in 100..160 {
            p.icon(rect(0., 0., 200., 200.), Icon::Play, size as f32, Color::WHITE);
        }
        for size in 160..220 {
            p.icon(rect(0., 0., 200., 200.), Icon::Play, size as f32, Color::WHITE);
        }
        assert!(p.recover() && !p.recover());
    }

    #[test]
    fn pictures_are_cut_and_made_small() {
        let mut png = Vec::new();
        let source = image::RgbaImage::from_fn(60, 40, |x, _| image::Rgba(if x < 5 { [0, 0, 0, 0] } else { [250, 90, 10, 255] }));
        source.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let small = Image::decode(&png, 20, true).unwrap();
        assert_eq!((small.width, small.height, small.rgba.len()), (20, 20, 1600));
        assert_eq!(small.main_color(), Color { r: 250, g: 90, b: 10, a: 255 });
        let wide = Image::decode(&png, 30, false).unwrap();
        assert_eq!((wide.width, wide.height, &wide.rgba[..4]), (30, 20, &[0; 4][..]));
        assert!(Image::decode(b"no picture", 10, false).is_none());
    }
}
