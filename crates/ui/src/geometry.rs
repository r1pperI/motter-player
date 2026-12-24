//! Rectangles and colors. Lengths are in points: pixels of a screen without scaling.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0. || self.h <= 0.
    }
    pub fn meet(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0.), (self.bottom().min(o.bottom()) - y).max(0.))
    }
    pub fn moved(&self, x: f32, y: f32) -> Rect {
        rect(self.x + x, self.y + y, self.w, self.h)
    }
    /// Smaller by this much on every side, or larger.
    pub fn inset(&self, by: f32) -> Rect {
        self.pad(by, by)
    }
    pub fn pad(&self, x: f32, y: f32) -> Rect {
        rect(self.x + x, self.y + y, (self.w - 2. * x).max(0.), (self.h - 2. * y).max(0.))
    }
    /// A box of this size in the middle.
    pub fn middle(&self, w: f32, h: f32) -> Rect {
        rect(self.x + (self.w - w) / 2., self.y + (self.h - h) / 2., w, h)
    }
    /// Takes a piece off the left.
    pub fn cut_left(&mut self, w: f32) -> Rect {
        let w = w.min(self.w).max(0.);
        let out = rect(self.x, self.y, w, self.h);
        self.x += w;
        self.w -= w;
        out
    }
    pub fn cut_right(&mut self, w: f32) -> Rect {
        let w = w.min(self.w).max(0.);
        self.w -= w;
        rect(self.right(), self.y, w, self.h)
    }
    pub fn cut_top(&mut self, h: f32) -> Rect {
        let h = h.min(self.h).max(0.);
        let out = rect(self.x, self.y, self.w, h);
        self.y += h;
        self.h -= h;
        out
    }
    pub fn cut_bottom(&mut self, h: f32) -> Rect {
        let h = h.min(self.h).max(0.);
        self.h -= h;
        rect(self.x, self.bottom(), self.w, h)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const CLEAR: Color = Color { r: 0, g: 0, b: 0, a: 0 };
    pub const WHITE: Color = Color::hex(0xffffff);
    pub const BLACK: Color = Color::hex(0);

    pub const fn hex(v: u32) -> Self {
        Self { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8, a: 255 }
    }
    /// The same color, this much visible.
    pub fn alpha(self, a: f32) -> Self {
        Self { a: (f32::from(self.a) * a.clamp(0., 1.)).round() as u8, ..self }
    }
    pub fn mix(self, to: Color, t: f32) -> Self {
        let m = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t.clamp(0., 1.)).round() as u8;
        Self { r: m(self.r, to.r), g: m(self.g, to.g), b: m(self.b, to.b), a: m(self.a, to.a) }
    }
    pub fn light(self) -> f32 {
        (0.299 * f32::from(self.r) + 0.587 * f32::from(self.g) + 0.114 * f32::from(self.b)) / 255.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutting_and_meeting() {
        let mut r = rect(0., 0., 100., 50.);
        assert_eq!(r.cut_left(10.), rect(0., 0., 10., 50.));
        assert_eq!(r.cut_right(20.), rect(80., 0., 20., 50.));
        assert_eq!(r.cut_top(5.), rect(10., 0., 70., 5.));
        assert_eq!(r.cut_bottom(100.), rect(10., 5., 70., 45.));
        assert!(r.is_empty());
        assert!(rect(0., 0., 5., 5.).meet(&rect(6., 0., 5., 5.)).is_empty());
        assert!(rect(0., 0., 5., 5.).contains((4.9, 0.)) && !rect(0., 0., 5., 5.).contains((5., 0.)));
        assert_eq!(Color::BLACK.mix(Color::WHITE, 0.5), Color::hex(0x808080));
    }
}
