//! The first start: the language, the way into the account, and the steps to Soloist.

use crate::model::*;
use crate::parts::*;
use crate::texts::{self, t, Language, T};
use motter_core::catalog::Plan;
use motter_core::{brand, soloist_key};
use motter_player_engine::soloist::SoloistStatus;
use motter_ui::*;
use std::time::Duration;

pub fn draw(ui: &mut Ui, m: &mut Model, emblem: Option<(TextureId, (u32, u32))>) {
    let theme = ui.theme;
    let mid = ui.width / 2.;
    let mut y = ((ui.height - 490.) * 0.4).max(24.);
    if let Some((id, size)) = emblem {
        ui.paint.picture(rect(mid - 44., y, 88., 88.), 44., id, size, Color::WHITE);
        ui.paint.outline(rect(mid - 44., y, 88., 88.), 44., Color::CLEAR, 2., theme.accent);
    }
    y += 104.;
    ui.paint.text_aligned(rect(0., y, ui.width, 46.), &brand::NAME.to_uppercase(), Font::title(38.), theme.text, Align::Center);
    ui.paint.text_aligned(rect(0., y + 46., ui.width, 20.), brand::BY, Font::regular(13.), theme.second, Align::Center);
    y += 92.;
    if m.settings.language.is_none() { language(ui, m, y) } else { sign_in(ui, m, y) }
}

fn language(ui: &mut Ui, m: &mut Model, mut y: f32) {
    let mid = ui.width / 2.;
    ui.paint.text_aligned(rect(0., y, ui.width, 30.), t(T::ChooseLanguage), Font::bold(20.), ui.theme.text, Align::Center);
    y += 48.;
    let own = texts::language();
    for (i, l) in Language::ALL.into_iter().enumerate() {
        let place = rect(mid - 218. + (i % 2) as f32 * 222., y + (i / 2) as f32 * 54., 214., 46.);
        let id = Id::new(("language", i));
        let r = ui.button(id, place);
        let glow = ui.glow(id, r.hovered);
        let on = l == own;
        ui.paint.outline(place, 10., Color::WHITE.alpha(0.06 + 0.06 * glow), if on { 1.6 } else { 1. }, if on { ui.theme.accent } else { ui.theme.line });
        ui.paint.text_aligned(place, l.name(), Font::medium(15.), ui.theme.text, Align::Center);
        if r.clicked {
            texts::set_language(l);
        }
    }
    y += 184.;
    let w = ui.paint.measure(t(T::Continue), Font::medium(14.5)) + 36.;
    if text_button(ui, Id::new("continue"), mid - w / 2., y, None, t(T::Continue), true).1.clicked {
        m.settings.language = Some(own);
        m.settings.save_now();
    }
}

fn sign_in(ui: &mut Ui, m: &mut Model, mut y: f32) {
    let theme = ui.theme;
    let mid = ui.width / 2.;
    let w = 460f32.min(ui.width - 40.);
    let button = |ui: &mut Ui, id: &str, y: f32, text: T, strong: bool| {
        let wide = ui.paint.measure(t(text), Font::medium(14.5)) + 36.;
        text_button(ui, Id::new(id), mid - wide / 2., y, None, t(text), strong).1.clicked
    };
    let say = |ui: &mut Ui, y: f32, text: &str| ui.paint.paragraph(rect(mid - w / 2., y, w, 0.), text, Font::regular(14.5).leading(1.5), theme.second, 0, Align::Center);
    match m.sign_in.clone() {
        SignIn::Start | SignIn::Failed(_) => {
            ui.paint.text_aligned(rect(0., y, ui.width, 30.), t(T::SignInTitle), Font::bold(20.), theme.text, Align::Center);
            y += 40.;
            if let SignIn::Failed(why) = &m.sign_in {
                let text = format!("{} {why}", t(T::SignInFailed));
                y += ui.paint.paragraph(rect(mid - w / 2., y, w, 0.), &text, Font::regular(14.5), theme.danger, 3, Align::Center) + 10.;
            }
            y += say(ui, y, t(T::SignInWhy)) + 24.;
            if button(ui, "sign in", y, T::SignIn, true) {
                m.ask_code();
            }
        }
        SignIn::Asking => {
            spinner(ui, rect(mid - 18., y + 30., 36., 36.), theme.accent);
            y += 60.;
        }
        SignIn::Code(code, since) => {
            y += say(ui, y, t(T::CodeHow)) + 18.;
            let place = rect(mid - 170., y, 340., 78.);
            ui.paint.outline(place, 14., theme.button, 1., theme.line);
            ui.paint.text_aligned(place, &code.user_code, Font::bold(36.), theme.text, Align::Center);
            y += 98.;
            let (a, b) = (t(T::OpenPage), t(T::CopyCode));
            let font = Font::medium(14.5);
            let both = ui.paint.measure(a, font) + ui.paint.measure(b, font) + 72. + 10.;
            let (end, r) = text_button(ui, Id::new("open page"), mid - both / 2., y, None, a, true);
            if r.clicked {
                if let Some(page) = code.page() {
                    open_page(page);
                }
            }
            if text_button(ui, Id::new("copy code"), end + 10., y, None, b, false).1.clicked {
                ui.copy(&code.user_code);
                m.say(t(T::Copied));
            }
            y += 62.;
            let left = Duration::from_secs(code.expires_in).saturating_sub(ui.now.saturating_duration_since(since));
            let text = format!("{}  {}", t(T::WaitingForYou), texts::clock(left.as_millis() as u64));
            let wide = ui.paint.measure(&text, Font::regular(13.5));
            spinner(ui, rect(mid - wide / 2. - 28., y + 2., 18., 18.), theme.accent);
            ui.paint.text_aligned(rect(0., y, ui.width, 22.), &text, Font::regular(13.5), theme.second, Align::Center);
            y -= 10.;
        }
    }
    y += 64.;
    let text = t(T::WithoutAccount);
    let wide = ui.paint.measure(text, Font::regular(13.5));
    if link(ui, Id::new("without"), rect(mid - wide / 2., y, wide + 2., 24.), text, Font::regular(13.5), theme.second).clicked {
        m.without_account = true;
        m.go(Route::Local);
    }
}

/// Whether the home page shows the steps.
pub fn soloist_wants_attention(m: &Model) -> bool {
    m.signed_in && (!m.may_play() || matches!(m.install, Install::Running(_) | Install::Failed(_)) || matches!(m.state.soloist.status, SoloistStatus::NoProgram | SoloistStatus::NoKey | SoloistStatus::Pairing | SoloistStatus::Expired | SoloistStatus::Failed))
}

/// How far the user is: 1 the program, 2 the key, 3 the phone.
fn step_of(status: SoloistStatus) -> usize {
    match status {
        SoloistStatus::Off | SoloistStatus::NoProgram | SoloistStatus::Expired | SoloistStatus::Failed => 1,
        SoloistStatus::NoKey => 2,
        SoloistStatus::Pairing | SoloistStatus::Starting => 3,
        SoloistStatus::Ready => 4,
    }
}

/// The steps in a box. Returns how high it is.
pub fn steps(ui: &mut Ui, m: &mut Model, a: Rect) -> f32 {
    let theme = ui.theme;
    if m.signed_in && !m.may_play() && m.plan == Some(Plan::Free) {
        let area = rect(a.x, a.y, a.w, 188.);
        ui.paint.outline(area, 16., theme.raised, 1., theme.line);
        ui.paint.text(rect(area.x + 28., area.y + 24., a.w - 56., 30.), t(T::NeedsPremium), Font::bold(20.), theme.text);
        ui.paint.paragraph(rect(area.x + 28., area.y + 60., a.w - 56., 50.), t(T::NeedsPremiumWhy), Font::regular(14.), theme.second, 2, Align::Left);
        let (end, r) = text_button(ui, Id::new("own files"), area.x + 28., area.y + 122., Some(Icon::Folder), t(T::PlayMyFiles), true);
        if r.clicked {
            m.go(Route::Local);
        }
        if text_button(ui, Id::new("check plan"), end + 10., area.y + 122., Some(Icon::Refresh), t(T::CheckAgain), false).1.clicked {
            m.check_plan();
        }
        return area.h;
    }
    let status = m.state.soloist.status;
    let step = step_of(status);
    let wide = a.w > 760.;
    let high = if wide { 286. } else { 78. + 3. * 180. };
    let area = rect(a.x, a.y, a.w, high);
    ui.paint.outline(area, 16., theme.raised, 1., theme.line);
    ui.paint.text(rect(area.x + 28., area.y + 20., a.w - 56., 30.), t(T::SoloistTitle), Font::bold(20.), theme.text);
    ui.paint.text(rect(area.x + 28., area.y + 50., a.w - 56., 20.), t(T::SoloistWhy), Font::regular(13.5), theme.second);
    for i in 1..=3 {
        let place = if wide {
            let w = (a.w - 56. - 32.) / 3.;
            rect(area.x + 28. + (i - 1) as f32 * (w + 16.), area.y + 84., w, 180.)
        } else {
            rect(area.x + 28., area.y + 84. + (i - 1) as f32 * 178., a.w - 56., 168.)
        };
        one_step(ui, m, place, i, step);
    }
    area.h
}

fn one_step(ui: &mut Ui, m: &mut Model, area: Rect, i: usize, now: usize) {
    let theme = ui.theme;
    let (done, active) = (i < now, i == now);
    ui.paint.outline(area, 12., Color::WHITE.alpha(if active { 0.05 } else { 0.02 }), 1., if active { theme.accent.alpha(0.6) } else { theme.line });
    let mark = (area.x + 28., area.y + 28.);
    ui.paint.circle(mark, 13., if done || active { theme.accent } else { Color::WHITE.alpha(0.12) });
    let number = rect(mark.0 - 13., mark.1 - 13., 26., 26.);
    if done {
        ui.paint.icon(number, Icon::Check, 14., theme.on_accent);
    } else {
        ui.paint.text_aligned(number, &i.to_string(), Font::bold(13.), if active { theme.on_accent } else { theme.second }, Align::Center);
    }
    let name = t([T::StepInstall, T::StepKey, T::StepPhone][i - 1]);
    ui.paint.text(rect(area.x + 52., area.y + 15., area.w - 64., 26.), name, Font::medium(15.), if active { theme.text } else { theme.second });
    let inner = rect(area.x + 16., area.y + 50., area.w - 32., area.h - 60.);
    let mut say = t([T::StepInstallWhy, T::StepKeyWhy, T::StepPhoneWhy][i - 1]).to_owned();
    let mut color = theme.second;
    if i == 1 && active {
        let trouble = match (&m.install, m.state.soloist.status) {
            (Install::Failed(why), _) => Some(*why),
            (_, SoloistStatus::Expired) => Some(T::SoloistOld),
            (_, SoloistStatus::Failed) => Some(T::SoloistFailed),
            _ => None,
        };
        if let Some(why) = trouble {
            (say, color) = (t(why).to_owned(), theme.danger);
        }
    }
    if i == 2 && active && m.key_wrong {
        (say, color) = (t(T::KeyWrong).to_owned(), theme.danger);
    }
    if i == 3 {
        say = say.replace("{}", brand::NAME);
    }
    ui.paint.paragraph(inner, &say, Font::regular(13.).leading(1.4), color, 4, Align::Left);
    let y = area.bottom() - 54.;
    match i {
        1 if active => match m.install.clone() {
            Install::Running(part) => {
                let bar = rect(inner.x, y + 18., inner.w, 5.);
                ui.paint.fill(bar, 2.5, Color::WHITE.alpha(0.15));
                ui.paint.fill(rect(bar.x, bar.y, bar.w * part.clamp(0.02, 1.), bar.h), 2.5, theme.accent);
            }
            _ => {
                let (end, r) = text_button(ui, Id::new("install"), inner.x, y, None, t(T::Install), true);
                if r.clicked {
                    m.install_soloist();
                }
                if text_button(ui, Id::new("choose soloist"), end + 8., y, None, t(T::ChooseFile), false).1.clicked {
                    m.choose_soloist();
                }
            }
        },
        2 if active => {
            let (end, r) = text_button(ui, Id::new("get key"), inner.x, y, None, t(T::GetKey), false);
            if r.clicked {
                open_page(soloist_key::KEY_PAGE);
            }
            // The key goes from the clipboard straight into the encrypted file and is not shown.
            if text_button(ui, Id::new("paste key"), end + 8., y, None, t(T::Paste), true).1.clicked {
                m.key_text = ui.clipboard_text().unwrap_or_default();
                m.save_key();
            }
        }
        3 if active => spinner(ui, rect(inner.x, y + 8., 22., 22.), theme.accent),
        _ => {}
    }
}
