//! What the system knows: its language, the date, starting with it, and one running copy.

#[cfg(windows)]
use crate::shell::Wanted;
#[cfg(windows)]
use motter_core::brand;
#[cfg(windows)]
use std::sync::mpsc::Sender;

/// Year, month and day where the user is.
pub fn today() -> (u32, u32, u32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
        let mut now = SYSTEMTIME::default();
        // SAFETY: the function only fills the structure.
        unsafe { GetLocalTime(&mut now) };
        (u32::from(now.wYear), u32::from(now.wMonth), u32::from(now.wDay))
    }
    #[cfg(not(windows))]
    {
        let mut now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as libc::time_t;
        // SAFETY: both pointers are valid, and all zeros are a valid value of the structure.
        let t = unsafe {
            let mut t: libc::tm = std::mem::zeroed();
            libc::localtime_r(&mut now, &mut t);
            t
        };
        ((t.tm_year + 1900) as u32, (t.tm_mon + 1) as u32, t.tm_mday as u32)
    }
}

/// Such as `uk-UA`.
pub fn locale() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
        let mut name = [0u16; 85];
        // SAFETY: the length is that of the buffer.
        let n = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
        String::from_utf16_lossy(&name[..usize::try_from(n - 1).unwrap_or(0)])
    }
    #[cfg(not(windows))]
    {
        let out = std::process::Command::new("defaults").args(["read", "-g", "AppleLocale"]).output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default()
    }
}

/// Windows keeps the name of the program and its buttons on the task bar together by this.
#[cfg(windows)]
pub fn name_program() {
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    let id: Vec<u16> = brand::NAME.replace(' ', ".").encode_utf16().chain([0]).collect();
    // SAFETY: the text ends with 0.
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
}

/// `false` when it could not be changed.
#[cfg(windows)]
pub fn start_with_system(on: bool) -> bool {
    use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), wide(brand::NAME));
    let Ok(program) = std::env::current_exe() else { return false };
    let value = wide(&format!("\"{}\" --hidden", program.display()));
    // SAFETY: all texts end with 0, and the size is that of the value in bytes.
    unsafe {
        if on {
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), value.len() as u32 * 2) == 0
        } else {
            matches!(RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()), 0 | 2)
        }
    }
}

#[cfg(not(windows))]
pub fn start_with_system(_: bool) -> bool {
    false
}

/// Held as long as the program runs.
#[cfg(windows)]
pub struct Single(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for Single {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and is closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// `None` when another copy runs. That one then shows its window.
#[cfg(windows)]
pub fn only_one(wanted: Sender<Wanted>, wake: impl Fn() + Send + 'static) -> Option<Single> {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
    // Another folder for the data, as in tests, is another program.
    let sum = motter_core::user_data::data_dir().display().to_string().bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    let name: Vec<u16> = format!("Local\\{}-{sum:08x}", brand::DATA_DIR).encode_utf16().chain([0]).collect();
    // After an update the program before this one is still closing.
    let mut waits = if std::env::args().any(|a| a == "--replace-instance") { 100 } else { 0 };
    // SAFETY: the name ends with 0, the handle is checked and lives until the program ends.
    unsafe {
        let mut event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        let mut known = GetLastError() == ERROR_ALREADY_EXISTS;
        while known && waits > 0 {
            waits -= 1;
            drop(Single(event));
            std::thread::sleep(std::time::Duration::from_millis(100));
            event = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
            known = GetLastError() == ERROR_ALREADY_EXISTS;
        }
        if event.is_null() {
            return Some(Single(event));
        }
        if known {
            AllowSetForegroundWindow(ASFW_ANY);
            SetEvent(event);
            drop(Single(event));
            return None;
        }
        let address = event as usize;
        std::thread::spawn(move || {
            while WaitForSingleObject(address as _, INFINITE) == WAIT_OBJECT_0 {
                if wanted.send(Wanted::Show).is_err() {
                    return;
                }
                wake();
            }
        });
        Some(Single(event))
    }
}
