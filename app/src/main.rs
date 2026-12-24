#![cfg_attr(not(any(debug_assertions, feature = "pictures")), windows_subsystem = "windows")]

#[cfg(windows)]
mod desk;
mod menus;
mod model;
mod pages;
mod parts;
#[cfg(any(test, feature = "pictures"))]
mod pictures;
mod settings;
mod settings_page;
mod shell;
mod start;
mod system;
mod texts;
#[cfg(windows)]
mod video;
#[cfg(not(windows))]
#[path = "video_none.rs"]
mod video;

use model::Model;
use settings::Settings;
use shell::Shell;

fn main() {
    #[cfg(feature = "pictures")]
    if std::env::args().any(|a| a == "--pictures") {
        return pictures::draw_all();
    }
    #[cfg(feature = "pictures")]
    if std::env::args().any(|a| a == "--measure") {
        return pictures::measure();
    }
    let settings = Settings::load();
    texts::set_language(settings.language.unwrap_or_else(|| texts::Language::of_locale(&system::locale())));
    let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).max_blocking_threads(6).enable_all().build() {
        Ok(runtime) => runtime,
        Err(_) => return,
    };
    let mut options = shell::options(&settings);
    options.hidden = std::env::args().any(|a| a == "--hidden") && settings.close_to_tray;
    let (sender, wanted) = std::sync::mpsc::channel();
    let handle = runtime.handle().clone();
    #[cfg(windows)]
    {
        let waker = std::sync::Arc::new(std::sync::OnceLock::<motter_ui::window::Waker>::new());
        let wake = move |waker: &std::sync::OnceLock<motter_ui::window::Waker>| {
            if let Some(waker) = waker.get() {
                waker.wake();
            }
        };
        let (first, second) = (waker.clone(), waker.clone());
        let single = system::only_one(sender.clone(), move || wake(&first));
        if single.is_none() {
            return;
        }
        system::name_program();
        let desk = Some(desk::Desk::start(sender, move || wake(&second)));
        let _ = motter_ui::window::run(options, move |own| {
            let _ = waker.set(own.clone());
            Box::new(Shell { m: Model::start(settings, handle, own), emblem: None, wanted: Some(wanted), desk })
        });
        drop(single);
    }
    #[cfg(not(windows))]
    {
        drop(sender);
        let _ = motter_ui::window::run(options, move |own| Box::new(Shell { m: Model::start(settings, handle, own), emblem: None, wanted: Some(wanted) }));
    }
    runtime.shutdown_timeout(std::time::Duration::from_secs(1));
}
