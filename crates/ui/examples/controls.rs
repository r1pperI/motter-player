//! The test page: every control and icon, drawn into `shots/controls.png` without a window.
//! With `--window` it opens and can be tried.

use motter_ui::window::{run, App, Options};
use motter_ui::*;

#[derive(Default)]
struct Page {
    value: f32,
    text: String,
}

impl App for Page {
    fn frame(&mut self, ui: &mut Ui) {
        let t = ui.theme;
        let area = rect(0., 0., ui.width, ui.height);
        let id = Id::new("page");
        let at = ui.begin_scroll(id, area, Axis::Y);
        ui.paint.text(rect(30., 20. - at, 600., 70.), "Daily Mix 1".to_uppercase().as_str(), Font::title(56.), Color::hex(0xfff3e6));
        ui.paint.text(rect(30., 95. - at, 600., 24.), "Regular: Пока не рассвело, Étude for Two Chairs, Їжак, 東京, 🎵", Font::regular(15.), t.text);
        ui.paint.text(rect(30., 120. - at, 600., 24.), "Medium: Long Way Down to Water", Font::medium(15.), t.text);
        ui.paint.text(rect(30., 145. - at, 600., 24.), "Bold: Long Way Down to Water", Font::bold(15.), t.second);
        ui.paint.paragraph(rect(30., 175. - at, 260., 80.), "Several lines of text that end when there is no more room for them, as here at the end of two.", Font::regular(13.), t.third, 2, Align::Left);
        let button = rect(30., 225. - at, 108., 44.);
        let r = ui.button(Id::new("listen"), button);
        ui.paint.fill(button, 10., if r.hovered { t.accent.mix(Color::WHITE, 0.12) } else { t.accent });
        ui.paint.icon(rect(button.x + 12., button.y, 26., 44.), Icon::Play, 18., t.on_accent);
        ui.paint.text(rect(button.x + 42., button.y, 60., 44.), "Listen", Font::medium(15.), t.on_accent);
        ui.paint.outline(rect(150., 225. - at, 44., 44.), 22., Color::CLEAR, 1.5, Color::WHITE.alpha(0.6));
        ui.paint.icon(rect(150., 225. - at, 44., 44.), Icon::Plus, 20., t.text);
        ui.paint.arc(rect(210., 229. - at, 36., 36.), 3., 0.1, 0.7, t.accent);
        if let Some(v) = ui.slider(Id::new("slider"), rect(270., 235. - at, 300., 24.), self.value) {
            self.value = v;
        }
        let field = rect(30., 285. - at, 400., 42.);
        ui.paint.fill(field, 8., t.button);
        ui.field(Id::new("field"), field.pad(14., 4.), &mut self.text, "What do you want to play?", Font::regular(15.), false);
        ui.cover(rect(640., 30. - at, 180., 180.), 10., None, Icon::Note);
        ui.paint.shadow(rect(640., 240. - at, 180., 80.), 10., 24., Color::BLACK);
        ui.paint.outline(rect(640., 240. - at, 180., 80.), 10., t.menu, 1., t.line);
        for (i, icon) in Icon::ALL.iter().enumerate() {
            let (x, y) = (30. + (i % 14) as f32 * 58., 350. + (i / 14) as f32 * 58. - at);
            ui.paint.icon(rect(x, y, 40., 40.), *icon, 22., t.text);
            ui.paint.icon(rect(x + 30., y + 14., 16., 16.), *icon, 14., t.second);
        }
        ui.end_scroll(area, 1000.);
    }
}

fn main() {
    if std::env::args().any(|a| a == "--window") {
        let options = Options { title: "Test page".into(), icon: None, place: None, size: (860., 640.), min: (400., 300.), hidden: false, background: theme().background };
        return run(options, |_| Box::new(Page { value: 0.4, ..Default::default() })).unwrap();
    }
    let (mut ui, mut page) = (Ui::default(), Page { value: 0.4, ..Default::default() });
    let mut gpu = gpu::Gpu::for_pictures().unwrap();
    gpu.background = ui.theme.background;
    ui.begin((860., 700.), 1., std::time::Instant::now());
    page.frame(&mut ui);
    ui.end();
    let picture = gpu.picture(&mut ui.paint, 860, 700).unwrap();
    std::fs::create_dir_all("shots").unwrap();
    image::save_buffer("shots/controls.png", &picture.rgba, picture.width, picture.height, image::ExtendedColorType::Rgba8).unwrap();
}