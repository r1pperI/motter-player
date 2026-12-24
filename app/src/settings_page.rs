//! The page with the settings.

use crate::menus::{repeat_name, sleep_left};
use crate::model::*;
use crate::parts::*;
use crate::settings::Highlight;
use crate::texts::{self, t, Language, T};
use motter_core::{brand, soloist_key, update};
use motter_player_engine::engine::PlayerCommand;
use motter_player_engine::queue::RepeatMode;
use motter_player_engine::soloist::SoloistStatus;
use motter_ui::*;

struct Rows {
    x: f32,
    y: f32,
    w: f32,
    n: usize,
}

impl Rows {
    fn head(&mut self, ui: &mut Ui, name: T) {
        self.y += 22.;
        ui.paint.text(rect(self.x, self.y, self.w, 32.), t(name), Font::bold(18.), ui.theme.text);
        self.y += 42.;
    }

    /// A line with a name, and the place for its control at the right.
    fn row(&mut self, ui: &mut Ui, name: &str, why: &str, control: f32) -> (Rect, Id) {
        let theme = ui.theme;
        let high = if why.is_empty() { 52. } else { 64. };
        let area = rect(self.x, self.y, self.w, high);
        ui.paint.fill(rect(area.x, area.bottom(), area.w, 1.), 0., theme.line.alpha(0.7));
        let room = area.w - control - 20.;
        if why.is_empty() {
            ui.paint.text(rect(area.x, area.y, room, high), name, Font::regular(14.5), theme.text);
        } else {
            ui.paint.text(rect(area.x, area.y + 10., room, 22.), name, Font::regular(14.5), theme.text);
            ui.paint.text(rect(area.x, area.y + 32., room, 20.), why, Font::regular(12.5), theme.second);
        }
        self.y += high + 1.;
        self.n += 1;
        (rect(area.right() - control, area.y, control, high), Id::new(("setting", self.n)))
    }

    /// `true` when it was turned.
    fn switch(&mut self, ui: &mut Ui, name: T, why: Option<T>, on: bool) -> bool {
        let (place, id) = self.row(ui, t(name), why.map_or("", t), 48.);
        let area = place.middle(44., 24.);
        let r = ui.button(id, area.inset(-6.));
        let part = ui.glide(id.with("on"), if on { 1. } else { 0. }, 20.);
        let glow = ui.glow(id, r.hovered);
        ui.paint.fill(area, 12., Color::WHITE.alpha(0.16 + 0.06 * glow).mix(ui.theme.accent, part));
        ui.paint.circle((area.x + 12. + 20. * part, area.center().1), 9., Color::WHITE);
        r.clicked
    }

    /// Some answers beside each other. Returns the one that was pressed.
    fn choose(&mut self, ui: &mut Ui, name: T, why: Option<T>, answers: &[&str], now: usize) -> Option<usize> {
        let font = Font::medium(13.);
        let widths: Vec<f32> = answers.iter().map(|a| ui.paint.measure(a, font) + 26.).collect();
        let whole: f32 = widths.iter().sum();
        let (place, id) = self.row(ui, t(name), why.map_or("", t), whole + 6.);
        let area = place.middle(whole + 6., 34.);
        ui.paint.fill(area, 9., ui.theme.button);
        let mut x = area.x + 3.;
        let mut pressed = None;
        for (i, (answer, w)) in answers.iter().zip(widths).enumerate() {
            let one = rect(x, area.y + 3., w, 28.);
            let r = ui.button(id.with(i), one);
            if i == now {
                ui.paint.fill(one, 7., ui.theme.accent);
            }
            ui.paint.text_aligned(one, answer, font, if i == now { ui.theme.on_accent } else if r.hovered { ui.theme.text } else { ui.theme.second }, Align::Center);
            if r.clicked {
                pressed = Some(i);
            }
            x += w;
        }
        pressed
    }

    fn button(&mut self, ui: &mut Ui, name: &str, why: &str, text: T) -> bool {
        let w = ui.paint.measure(t(text), Font::medium(14.5)) + 36.;
        let (place, id) = self.row(ui, name, why, w);
        text_button(ui, id, place.x, place.center().1 - 20., None, t(text), false).1.clicked
    }

    fn slider(&mut self, ui: &mut Ui, name: T, shown: &str, value: f32) -> Option<f32> {
        let (place, id) = self.row(ui, t(name), "", 260.);
        ui.paint.text_aligned(rect(place.x, place.y, 60., place.h), shown, Font::regular(13.), ui.theme.second, Align::Right);
        ui.slider(id, rect(place.x + 76., place.center().1 - 14., 178., 28.), value)
    }
}

fn status_text(m: &Model) -> String {
    let s = &m.state.soloist;
    let mut out = t(match s.status {
        SoloistStatus::Off => T::SoloistOff,
        SoloistStatus::NoProgram => T::SoloistNoProgram,
        SoloistStatus::NoKey => T::SoloistNoKey,
        SoloistStatus::Starting => T::SoloistStarting,
        SoloistStatus::Pairing => T::SoloistPairing,
        SoloistStatus::Ready => T::SoloistReady,
        SoloistStatus::Expired => T::SoloistOld,
        SoloistStatus::Failed => T::SoloistFailed,
    })
    .to_owned();
    if !s.version.is_empty() {
        out += &format!("  ·  {}", s.version);
    }
    if let Some(days) = s.days_left {
        out += &format!("  ·  {}", texts::days_left(u64::from(days)));
    }
    out
}

pub fn draw(ui: &mut Ui, m: &mut Model, area: Rect) {
    page(ui, m, area, |ui, m, a| {
        let w = a.w.min(860.);
        ui.paint.text(rect(a.x, a.y, w, 40.), t(T::Settings), Font::bold(28.), ui.theme.text);
        let mut r = Rows { x: a.x, y: a.y + 44., w, n: 0 };
        let mut changed = false;

        r.head(ui, T::Account);
        if m.signed_in {
            let name = m.account.as_ref().map_or(String::new(), |a| a.name.clone());
            let plan = match m.plan {
                Some(motter_core::catalog::Plan::Premium) => "Spotify Premium",
                Some(motter_core::catalog::Plan::Free) => "Spotify Free",
                _ => "Spotify",
            };
            if r.button(ui, &name, plan, T::SignOut) {
                m.dialog = Some(Dialog::SignOut);
            }
        } else if r.button(ui, t(T::SignInTitle), "", T::SignIn) {
            m.without_account = false;
        }
        let names: Vec<&str> = Language::ALL.iter().map(|l| l.name()).collect();
        let now = Language::ALL.iter().position(|l| *l == texts::language()).unwrap_or(0);
        if let Some(i) = r.choose(ui, T::LanguageName, None, &names, now) {
            texts::set_language(Language::ALL[i]);
            m.settings.language = Some(Language::ALL[i]);
            changed = true;
        }

        r.head(ui, T::SoloistHead);
        let status = status_text(m);
        if r.button(ui, t(T::Status), &status, T::Restart) {
            m.set_soloist(true);
        }
        let program = soloist_key::find_program(m.settings.soloist.as_deref().unwrap_or_default());
        match &m.install {
            Install::Running(part) => {
                let text = format!("{} %", (part * 100.) as u32);
                r.row(ui, t(T::SoloistProgram), &text, 40.);
            }
            state => {
                let why = match (state, &program) {
                    (Install::Failed(why), _) => t(*why).to_owned(),
                    (_, Some(p)) => p.display().to_string(),
                    _ => t(T::SoloistNoProgram).to_owned(),
                };
                if r.button(ui, t(T::SoloistProgram), &why, if program.is_some() { T::Update } else { T::Install }) {
                    m.install_soloist();
                }
                if r.button(ui, t(T::OwnSoloist), "", T::ChooseFile) {
                    m.choose_soloist();
                }
            }
        }
        if soloist_key::has_key() {
            if r.button(ui, t(T::SoloistKey), t(T::KeyStored), T::RemoveKey) {
                m.remove_key();
            }
        } else {
            let why = t(if m.key_wrong { T::KeyWrong } else { T::KeyNone });
            if r.button(ui, t(T::SoloistKey), why, T::Paste) {
                m.key_text = ui.clipboard_text().unwrap_or_default();
                m.save_key();
            }
            if r.button(ui, t(T::NoKeyYet), "", T::GetKey) {
                open_page(soloist_key::KEY_PAGE);
            }
        }

        r.head(ui, T::Playback);
        let v = m.state.volume;
        if let Some(v) = r.slider(ui, T::Volume, &format!("{} %", (v * 100.).round()), v) {
            m.set_volume(v);
        }
        let output = m.settings.output.as_ref().map_or(t(T::SystemOutput).to_owned(), |id| m.outputs.iter().find(|o| o.0 == *id).map_or(t(T::ChosenOutput).to_owned(), |o| o.1.clone()));
        if r.button(ui, t(T::Output), &output, T::Change) {
            m.find_outputs();
            let at = ui.pointer.unwrap_or_default();
            open_menu_at(ui, m, Item::Devices, at);
        }
        if r.switch(ui, T::Shuffle, None, m.state.shuffle) {
            m.send(PlayerCommand::SetShuffle(!m.state.shuffle));
        }
        let modes = [RepeatMode::Off, RepeatMode::Context, RepeatMode::Track];
        if let Some(i) = r.choose(ui, T::Repeat, None, &modes.map(repeat_name), m.state.repeat as usize) {
            m.send(PlayerCommand::SetRepeat(modes[i]));
        }
        if r.switch(ui, T::Autoplay, Some(T::AutoplayWhy), m.settings.autoplay) {
            m.settings.autoplay ^= true;
            m.send(PlayerCommand::SetAutoplay(m.settings.autoplay));
            changed = true;
        }
        if cfg!(windows) && m.signed_in && r.switch(ui, T::Films, Some(T::FilmsWhy), m.settings.canvas) {
            m.settings.canvas ^= true;
            changed = true;
        }
        if m.signed_in && r.switch(ui, T::OtherDevices, Some(T::OtherDevicesWhy), m.settings.connect) {
            m.settings.connect ^= true;
            m.set_connect();
            changed = true;
        }
        if brand::DISCORD_CLIENT_ID.is_some() && r.switch(ui, T::InDiscord, Some(T::InDiscordWhy), m.settings.discord) {
            m.settings.discord ^= true;
            m.set_discord();
            changed = true;
        }
        let sleep = match (sleep_left(m), m.state.sleep_after_track) {
            (Some(left), _) => texts::minutes(left.as_secs().div_ceil(60)),
            (_, true) => t(T::EndOfTrack).to_owned(),
            _ => t(T::Off).to_owned(),
        };
        if r.button(ui, t(T::SleepTimer), &sleep, T::Change) {
            let at = ui.pointer.unwrap_or_default();
            open_menu_at(ui, m, Item::Sleep, at);
        }

        r.head(ui, T::Appearance);
        let zooms = [70, 80, 90, 100, 110, 120, 130];
        let names = zooms.map(|z| z.to_string());
        let names = names.each_ref().map(String::as_str);
        if let Some(i) = r.choose(ui, T::Zoom, Some(T::ZoomWhy), &names, zooms.iter().position(|z| *z == m.settings.zoom).unwrap_or(3)) {
            m.settings.zoom = zooms[i];
            changed = true;
        }
        if r.switch(ui, T::SharpCovers, Some(T::SharpCoversWhy), m.settings.sharp_covers) {
            m.settings.sharp_covers ^= true;
            changed = true;
        }
        let limits = [Some(30), Some(60), None];
        if let Some(i) = r.choose(ui, T::FrameLimit, Some(T::FrameLimitWhy), &["30", "60", t(T::LikeScreen)], limits.iter().position(|l| *l == m.settings.frame_limit).unwrap_or(2)) {
            m.settings.frame_limit = limits[i];
            changed = true;
        }
        if r.switch(ui, T::LessMotion, None, m.settings.still) {
            m.settings.still ^= true;
            changed = true;
        }

        r.head(ui, T::Lyrics);
        let size = m.settings.lyrics_size;
        if let Some(v) = r.slider(ui, T::TextSize, &size.to_string(), (size - 14) as f32 / 22.) {
            m.settings.lyrics_size = 14 + (v * 22.).round() as u32;
            m.settings.save_soon();
        }
        let ways = [Highlight::Fill, Highlight::Word, Highlight::Line];
        if let Some(i) = r.choose(ui, T::HighlightBy, None, &[T::ByFill, T::ByWord, T::ByLine].map(t), ways.iter().position(|h| *h == m.settings.highlight).unwrap_or(0)) {
            m.settings.highlight = ways[i];
            changed = true;
        }
        let shift = m.settings.lyrics_shift_ms;
        if let Some(v) = r.slider(ui, T::LyricsShift, &format!("{:+.1} s", shift as f32 / 1000.), (shift + 3000) as f32 / 6000.) {
            m.settings.lyrics_shift_ms = ((v * 60.).round() as i32 - 30) * 100;
            m.settings.save_soon();
        }

        r.head(ui, T::LocalFiles);
        for folder in m.settings.folders.clone() {
            if r.button(ui, &folder, "", T::Remove) {
                m.settings.folders.retain(|f| *f != folder);
                changed = true;
                m.scan_local();
            }
        }
        if r.button(ui, t(T::MusicFolders), t(T::NoFoldersWhy), T::AddFolder) {
            m.choose_folder();
        }

        r.head(ui, T::Program);
        if cfg!(windows) {
            if r.switch(ui, T::StartWithSystem, None, m.settings.start_with_system) {
                let on = !m.settings.start_with_system;
                if crate::system::start_with_system(on) {
                    m.settings.start_with_system = on;
                    changed = true;
                } else {
                    m.say(t(T::DidNotWork));
                }
            }
            if r.switch(ui, T::CloseToTray, Some(T::CloseToTrayWhy), m.settings.close_to_tray) {
                m.settings.close_to_tray ^= true;
                changed = true;
            }
        }
        let sizes = [256, 512, 1024, 2048];
        if let Some(i) = r.choose(ui, T::CoverSpace, Some(T::CoverSpaceWhy), &["256", "512", "1024", "2048"], sizes.iter().position(|s| *s == m.settings.covers_mb).unwrap_or(1)) {
            m.settings.covers_mb = sizes[i];
            changed = true;
        }
        if r.button(ui, t(T::ClearCovers), "", T::Clear) {
            m.clear_covers();
        }

        r.head(ui, T::Keyboard);
        let command = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
        for (keys, what) in [
            ("Space".to_owned(), T::KeyPlay),
            (format!("{command} ←  {command} →"), T::KeySkip),
            ("Shift ←  Shift →".into(), T::KeySeek),
            (format!("{command} ↑  {command} ↓"), T::Volume),
            ("M".into(), T::Mute),
            (format!("{command} S"), T::Shuffle),
            (format!("{command} R"), T::Repeat),
            ("L".into(), T::Lyrics),
            ("Q".into(), T::Queue),
            (format!("{command} F  {command} K"), T::Search),
            ("Alt ←  Alt →".into(), T::KeyWay),
            (format!("{command} Shift M"), T::MiniPlayer),
            ("F11".into(), T::FullScreen),
            (format!("{command} +  {command} −  {command} 0"), T::Zoom),
        ] {
            let (place, _) = r.row(ui, t(what), "", 240.);
            ui.paint.text_aligned(place, &keys, Font::medium(13.5), ui.theme.second, Align::Right);
        }

        r.head(ui, T::AboutProgram);
        let version = format!("{} {}", brand::NAME, brand::VERSION);
        if r.button(ui, &version, t(T::NotFromSpotify), T::CopyDebug) {
            let s = &m.state.soloist;
            let info = format!("{version}\n{} {}\nSoloist {:?} {}\nPremium {:?}\nZoom {}", std::env::consts::OS, std::env::consts::ARCH, s.status, s.version, m.plan, m.settings.zoom);
            ui.copy(&info);
            m.say(t(T::Copied));
        }
        if let Some(address) = update::page() {
            let newer = m.newer.as_ref().map(|n| texts::fill(T::NewVersion, &n.version));
            match (newer, m.updating.clone()) {
                (Some(name), Install::Running(part)) => {
                    r.row(ui, &name, &format!("{} %", (part * 100.) as u32), 40.);
                }
                // Only Windows replaces the program by itself.
                (Some(name), state) if cfg!(windows) => {
                    let why = if let Install::Failed(why) = state { t(why) } else { "" };
                    if r.button(ui, &name, why, T::Update) {
                        m.update_program();
                    }
                }
                (newer, _) => {
                    if r.button(ui, newer.as_deref().unwrap_or(t(T::Updates)), "", T::Open) {
                        open_page(&address);
                    }
                }
            }
        }
        if changed {
            m.settings.save_now();
            ui.repaint();
        }
        r.y - a.y + 10.
    });
}
