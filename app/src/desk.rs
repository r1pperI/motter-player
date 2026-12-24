//! The media panel and media keys of Windows, and the icon beside the clock. Both belong to a
//! small hidden window with a thread of its own, so they work without the large one.

use crate::shell::Wanted;
use motter_core::brand;
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use windows::core::{factory, HSTRING};
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs, SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::System::WinRT::{ISystemMediaTransportControlsInterop, RoInitialize, RO_INIT_MULTITHREADED};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// What both show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Only addresses on the web: files of the listener have none.
    pub cover: String,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub tray: bool,
    /// Show, play or pause, next, previous, quit.
    pub names: [String; 5],
}

pub struct Desk {
    now: Arc<Mutex<Now>>,
    window: Arc<AtomicUsize>,
}

type Tell = Arc<dyn Fn(Wanted) + Send + Sync>;

const CHANGED: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const COMMANDS: [Wanted; 5] = [Wanted::Show, Wanted::TogglePause, Wanted::Next, Wanted::Previous, Wanted::Quit];

struct Hidden {
    tell: Tell,
    now: Arc<Mutex<Now>>,
    controls: Option<SystemMediaTransportControls>,
    icon: HICON,
    in_tray: bool,
    shown: Now,
    /// Sent to every window when the task bar starts anew.
    task_bar: u32,
}

thread_local!(static HIDDEN: RefCell<Option<Hidden>> = const { RefCell::new(None) });

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The picture in the `.ico` that fits best.
fn icon_bytes(file: &[u8], side: u32) -> Option<&[u8]> {
    let number = |at: usize, n: usize| file.get(at..at + n).map(|b| b.iter().rev().fold(0u32, |a, b| a << 8 | u32::from(*b)));
    let count = number(4, 2)? as usize;
    let entries = (0..count).filter_map(|i| {
        let at = 6 + 16 * i;
        let width = match *file.get(at)? {
            0 => 256,
            w => u32::from(w),
        };
        Some((width, number(at + 8, 4)? as usize, number(at + 12, 4)? as usize))
    });
    let (_, size, from) = entries.min_by_key(|e| (e.0 < side, e.0.abs_diff(side)))?;
    file.get(from..from.checked_add(size)?)
}

impl Desk {
    pub fn start(wanted: Sender<Wanted>, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let now = Arc::new(Mutex::new(Now::default()));
        let window = Arc::new(AtomicUsize::new(0));
        let sender = Mutex::new(wanted);
        let tell: Tell = Arc::new(move |w| {
            if let Ok(sender) = sender.lock() {
                let _ = sender.send(w);
            }
            wake();
        });
        let (own_now, own_window) = (now.clone(), window.clone());
        let _ = std::thread::Builder::new().name("desk".into()).spawn(move || run(tell, own_now, own_window));
        Self { now, window }
    }

    pub fn show(&self, new: Now) {
        let Ok(mut now) = self.now.lock() else { return };
        if *now == new {
            return;
        }
        *now = new;
        drop(now);
        self.post(CHANGED);
    }

    fn post(&self, message: u32) {
        let window = self.window.load(Ordering::Acquire);
        if window != 0 {
            // SAFETY: a message to a window that is gone does nothing.
            unsafe { PostMessageW(window as HWND, message, 0, 0) };
        }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        // Otherwise the icon would stay until the pointer touches it.
        self.post(WM_CLOSE);
        for _ in 0..50 {
            if self.window.load(Ordering::Acquire) == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

fn run(tell: Tell, now: Arc<Mutex<Now>>, place: Arc<AtomicUsize>) {
    // SAFETY: the usual way to a window; every handle is checked before it is used, and the
    // window lives on this thread only.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        let name = wide(&format!("{}-desk", brand::DATA_DIR));
        let program = GetModuleHandleW(std::ptr::null());
        let class = WNDCLASSW { lpfnWndProc: Some(answer), hInstance: program, lpszClassName: name.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&class);
        let window = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), WS_OVERLAPPEDWINDOW, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), program, std::ptr::null());
        if window.is_null() {
            return;
        }
        let side = GetSystemMetrics(SM_CXSMICON).max(16);
        let icon = icon_bytes(include_bytes!("../../emblem/motter.ico"), side as u32)
            .map_or(std::ptr::null_mut(), |b| CreateIconFromResourceEx(b.as_ptr(), b.len() as u32, 1, 0x0003_0000, side, side, LR_DEFAULTCOLOR));
        let controls = controls(window, &tell).ok();
        let task_bar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        HIDDEN.with(|h| *h.borrow_mut() = Some(Hidden { tell, now, controls, icon, in_tray: false, shown: Now::default(), task_bar }));
        place.store(window as usize, Ordering::Release);
        PostMessageW(window, CHANGED, 0, 0);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        HIDDEN.with(|h| h.borrow_mut().take());
        if !icon.is_null() {
            DestroyIcon(icon);
        }
        place.store(0, Ordering::Release);
    }
}

fn controls(window: HWND, tell: &Tell) -> windows::core::Result<SystemMediaTransportControls> {
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    // SAFETY: the window was just made by this thread.
    let c: SystemMediaTransportControls = unsafe { interop.GetForWindow(windows::Win32::Foundation::HWND(window))? };
    c.SetIsPlayEnabled(true)?;
    c.SetIsPauseEnabled(true)?;
    c.SetIsNextEnabled(true)?;
    c.SetIsPreviousEnabled(true)?;
    let own = tell.clone();
    c.ButtonPressed(&TypedEventHandler::new(move |_, args: windows::core::Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
        let wanted = match args.ok()?.Button()? {
            SystemMediaTransportControlsButton::Play => Wanted::SetPaused(false),
            SystemMediaTransportControlsButton::Pause | SystemMediaTransportControlsButton::Stop => Wanted::SetPaused(true),
            SystemMediaTransportControlsButton::Next => Wanted::Next,
            SystemMediaTransportControlsButton::Previous => Wanted::Previous,
            _ => return Ok(()),
        };
        own(wanted);
        Ok(())
    }))?;
    let own = tell.clone();
    c.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, args: windows::core::Ref<PlaybackPositionChangeRequestedEventArgs>| {
        own(Wanted::Seek((args.ok()?.RequestedPlaybackPosition()?.Duration / 10_000).max(0) as u64));
        Ok(())
    }))?;
    c.SetIsEnabled(false)?;
    Ok(c)
}

impl Hidden {
    fn show_media(&self, now: &Now) -> windows::core::Result<()> {
        let Some(c) = &self.controls else { return Ok(()) };
        c.SetIsEnabled(!now.title.is_empty())?;
        if now.title.is_empty() {
            return Ok(());
        }
        c.SetPlaybackStatus(if now.playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
        if (&now.title, &now.artist, &now.album, &now.cover) != (&self.shown.title, &self.shown.artist, &self.shown.album, &self.shown.cover) {
            let display = c.DisplayUpdater()?;
            display.ClearAll()?;
            display.SetType(MediaPlaybackType::Music)?;
            let song = display.MusicProperties()?;
            song.SetTitle(&HSTRING::from(&now.title))?;
            song.SetArtist(&HSTRING::from(&now.artist))?;
            song.SetAlbumTitle(&HSTRING::from(&now.album))?;
            if now.cover.starts_with("https://") {
                display.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&Uri::CreateUri(&HSTRING::from(&now.cover))?)?)?;
            }
            display.Update()?;
        }
        let time = |ms: u64| TimeSpan { Duration: ms as i64 * 10_000 };
        let line = SystemMediaTransportControlsTimelineProperties::new()?;
        line.SetStartTime(time(0))?;
        line.SetMinSeekTime(time(0))?;
        line.SetPosition(time(now.position_ms))?;
        line.SetMaxSeekTime(time(now.duration_ms))?;
        line.SetEndTime(time(now.duration_ms))?;
        c.UpdateTimelineProperties(&line)
    }

    fn show_tray(&mut self, window: HWND, now: &Now) {
        // SAFETY: the structure is valid when zeroed, its size is set and the text ends with 0.
        unsafe {
            let mut data: NOTIFYICONDATAW = std::mem::zeroed();
            data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = window;
            data.uID = 1;
            if !now.tray {
                if std::mem::take(&mut self.in_tray) {
                    Shell_NotifyIconW(NIM_DELETE, &data);
                }
                return;
            }
            data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            data.uCallbackMessage = TRAY;
            data.hIcon = self.icon;
            let text = if now.title.is_empty() { brand::NAME.to_owned() } else { format!("{}\n{}", now.title, now.artist) };
            let most = data.szTip.len() - 1;
            for (to, from) in data.szTip.iter_mut().zip(text.encode_utf16().take(most)) {
                *to = from;
            }
            self.in_tray = Shell_NotifyIconW(if self.in_tray { NIM_MODIFY } else { NIM_ADD }, &data) != 0;
        }
    }

    fn changed(&mut self, window: HWND) {
        let now = self.now.lock().map(|n| n.clone()).unwrap_or_default();
        let _ = self.show_media(&now);
        self.show_tray(window, &now);
        self.shown = now;
    }
}

/// The menu of the icon. Returns what was chosen.
fn menu(window: HWND, names: &[String; 5]) -> Option<Wanted> {
    // SAFETY: the menu is ours and is destroyed at the end; all texts end with 0.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (i, name) in names.iter().enumerate() {
            if i == 1 || i == 4 {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
            AppendMenuW(menu, MF_STRING, i + 1, wide(name).as_ptr());
        }
        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        // Otherwise it would stay open when the user clicks elsewhere.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, 0, window, std::ptr::null());
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
        COMMANDS.get((chosen as usize).wrapping_sub(1)).copied()
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // `menu` takes messages while it is open, so nothing may stay borrowed around it.
    let with = |f: &mut dyn FnMut(&mut Hidden)| {
        HIDDEN.with(|h| {
            if let Ok(mut h) = h.try_borrow_mut() {
                if let Some(h) = h.as_mut() {
                    f(h);
                }
            }
        })
    };
    match message {
        CHANGED => with(&mut |h| h.changed(window)),
        TRAY => match l as u32 {
            WM_LBUTTONUP => with(&mut |h| (h.tell)(Wanted::Show)),
            WM_RBUTTONUP => {
                let mut names = None;
                with(&mut |h| names = Some(h.shown.names.clone()));
                if let Some(chosen) = names.and_then(|n| menu(window, &n)) {
                    // SAFETY: allows the large window to come to the front.
                    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
                    with(&mut |h| (h.tell)(chosen));
                }
            }
            _ => {}
        },
        WM_CLOSE => {
            with(&mut |h| h.show_tray(window, &Now::default()));
            // SAFETY: the window belongs to this thread.
            unsafe { DestroyWindow(window) };
        }
        // SAFETY: ends the loop of this thread.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => {
            let mut done = false;
            with(&mut |h| {
                if message == h.task_bar && message != 0 {
                    h.in_tray = false;
                    let now = h.shown.clone();
                    h.show_tray(window, &now);
                    done = true;
                }
            });
            if !done {
                // SAFETY: hands on exactly what came.
                return unsafe { DefWindowProcW(window, message, w, l) };
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_file_has_a_picture_for_every_size() {
        let file = include_bytes!("../../emblem/motter.ico");
        for side in [16, 20, 32, 33, 256, 999] {
            assert!(icon_bytes(file, side).unwrap().starts_with(b"\x89PNG"), "{side}");
        }
        assert_eq!(icon_bytes(&file[..20], 16), None);
        assert_eq!(icon_bytes(b"", 16), None);
    }

    #[test]
    fn it_starts_and_ends() {
        let (sender, _wanted) = std::sync::mpsc::channel();
        let desk = Desk::start(sender, || ());
        let since = std::time::Instant::now();
        while desk.window.load(Ordering::Acquire) == 0 && since.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let place = desk.window.clone();
        assert_ne!(place.load(Ordering::Acquire), 0);
        desk.show(Now::default());
        drop(desk);
        assert_eq!(place.load(Ordering::Acquire), 0);
    }
}
