//! The short silent films that some songs have in place of a cover. Windows decodes them. Its media
//! libraries are loaded when the first film starts: some editions of Windows come without them.

use motter_ui::Image;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize, IStream};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Error, GUID, HRESULT, Interface, PCSTR, PCWSTR, Result, s, w};

const FIRST: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const VERSION: u32 = 0x0002_0070;
/// Without a look for this long the film stands still and costs nothing.
const PATIENCE: Duration = Duration::from_millis(400);

struct Shared {
    frame: Mutex<Option<Image>>,
    seen: Mutex<Instant>,
    stop: AtomicBool,
    large: AtomicBool,
}

pub struct Video {
    shared: Arc<Shared>,
    thread: Thread,
}

impl Video {
    /// `changed` is called for every new frame.
    pub fn start(film: Vec<u8>, changed: impl Fn() + Send + 'static) -> Option<Self> {
        let shared = Arc::new(Shared { frame: Mutex::default(), seen: Mutex::new(Instant::now()), stop: AtomicBool::new(false), large: AtomicBool::new(false) });
        let inside = shared.clone();
        let work = move || {
            // SAFETY: COM is left on the same thread, after everything made with it is gone.
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                    let _ = play(&film, &inside, &changed);
                    CoUninitialize();
                }
            }
        };
        let thread = thread::Builder::new().name("film".into()).spawn(work).ok()?.thread().clone();
        Some(Self { shared, thread })
    }

    /// The newest frame, if there is one that was not taken yet.
    pub fn frame(&self) -> Option<Image> {
        self.shared.frame.lock().ok()?.take()
    }

    /// Keeps the film going for a moment. A small place gets small frames.
    pub fn look(&self, large: bool) {
        self.shared.large.store(large, Ordering::Relaxed);
        if let Ok(mut seen) = self.shared.seen.lock() {
            *seen = Instant::now();
        }
        self.thread.unpark();
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.thread.unpark();
    }
}

/// The few functions that are needed of Windows' media libraries.
struct Library {
    platform: HMODULE,
    reader: HMODULE,
}

type Make = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;

impl Library {
    unsafe fn load() -> Result<Self> {
        let load = |name: PCWSTR| unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        Ok(Self { platform: load(w!("mfplat.dll"))?, reader: load(w!("mfreadwrite.dll"))? })
    }

    /// # Safety
    /// `F` must be the type of the function with this name.
    unsafe fn get<F: Copy>(module: HMODULE, name: PCSTR) -> Result<F> {
        const { assert!(size_of::<F>() == size_of::<usize>()) };
        unsafe {
            let f = GetProcAddress(module, name).ok_or_else(Error::from_thread)?;
            Ok(std::mem::transmute_copy(&f))
        }
    }

    unsafe fn start(&self) -> Result<()> {
        unsafe { Self::get::<unsafe extern "system" fn(u32, u32) -> HRESULT>(self.platform, s!("MFStartup"))?(VERSION, MFSTARTUP_LITE).ok() }
    }

    unsafe fn finish(&self) {
        unsafe {
            if let Ok(f) = Self::get::<unsafe extern "system" fn() -> HRESULT>(self.platform, s!("MFShutdown")) {
                let _ = f();
            }
        }
    }

    unsafe fn attributes(&self) -> Result<IMFAttributes> {
        unsafe {
            let mut out = std::ptr::null_mut();
            Self::get::<unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT>(self.platform, s!("MFCreateAttributes"))?(&mut out, 2).ok()?;
            Ok(IMFAttributes::from_raw(out))
        }
    }

    unsafe fn media_type(&self, format: &GUID) -> Result<IMFMediaType> {
        unsafe {
            let mut out = std::ptr::null_mut();
            Self::get::<Make>(self.platform, s!("MFCreateMediaType"))?(&mut out).ok()?;
            let kind = IMFMediaType::from_raw(out);
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, format)?;
            Ok(kind)
        }
    }

    unsafe fn open(&self, stream: &IStream) -> Result<IMFSourceReader> {
        type OnStream = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
        type OnBytes = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
        unsafe {
            let mut out = std::ptr::null_mut();
            Self::get::<OnStream>(self.platform, s!("MFCreateMFByteStreamOnStream"))?(stream.as_raw(), &mut out).ok()?;
            let bytes = IMFByteStream::from_raw(out);
            let options = self.attributes()?;
            options.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let mut out = std::ptr::null_mut();
            Self::get::<OnBytes>(self.reader, s!("MFCreateSourceReaderFromByteStream"))?(bytes.as_raw(), options.as_raw(), &mut out).ok()?;
            Ok(IMFSourceReader::from_raw(out))
        }
    }
}

/// How the bytes of a frame lie.
#[derive(Clone, Copy)]
struct Shape {
    width: usize,
    height: usize,
    row: usize,
    upside_down: bool,
}

unsafe fn shape(reader: &IMFSourceReader) -> Result<Shape> {
    unsafe {
        let kind = reader.GetCurrentMediaType(FIRST)?;
        let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (width, height) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
        let row = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(width as i32 * 4, |s| s as i32);
        Ok(Shape { width, height, row: row.unsigned_abs() as usize, upside_down: row < 0 })
    }
}

unsafe fn play(film: &[u8], shared: &Shared, changed: &dyn Fn()) -> Result<()> {
    unsafe {
        let library = Library::load()?;
        library.start()?;
        let done = show(&library, film, shared, changed);
        library.finish();
        done
    }
}

unsafe fn show(library: &Library, film: &[u8], shared: &Shared, changed: &dyn Fn()) -> Result<()> {
    unsafe {
        let stream = SHCreateMemStream(Some(film)).ok_or_else(Error::from_thread)?;
        let reader = library.open(&stream)?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(FIRST, true)?;
        reader.SetCurrentMediaType(FIRST, None, &library.media_type(&MFVideoFormat_RGB32)?)?;
        let mut shape = shape(&reader)?;
        let mut start = Instant::now();
        let mut frames = 0;
        loop {
            // Nobody looks: wait without decoding, and go on from the same place.
            let asleep = Instant::now();
            while !shared.stop.load(Ordering::Relaxed) && shared.seen.lock().is_ok_and(|s| s.elapsed() > PATIENCE) {
                thread::park();
            }
            if shared.stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            start += asleep.elapsed();
            let (mut flags, mut time, mut sample) = (0, 0, None);
            reader.ReadSample(FIRST, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                shape = self::shape(&reader)?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                if frames == 0 {
                    return Ok(());
                }
                frames = 0;
                reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64))?;
                start = Instant::now();
                continue;
            }
            let Some(sample) = sample else { continue };
            let at = Duration::from_nanos(time.max(0) as u64 * 100);
            while let Some(left) = at.checked_sub(start.elapsed()).filter(|l| !l.is_zero()) {
                if shared.stop.load(Ordering::Relaxed) {
                    return Ok(());
                }
                thread::park_timeout(left.min(Duration::from_millis(100)));
            }
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut length))?;
            let image = image(std::slice::from_raw_parts(data, length as usize), shape, shared.large.load(Ordering::Relaxed));
            buffer.Unlock()?;
            frames += 1;
            if let (Some(image), Ok(mut frame)) = (image, shared.frame.lock()) {
                *frame = Some(image);
            }
            changed();
        }
    }
}

/// Blue, green, red, nothing: into what the drawing takes. Small ones get half the size.
fn image(bytes: &[u8], s: Shape, large: bool) -> Option<Image> {
    if s.width == 0 || s.height == 0 || s.row < s.width * 4 || bytes.len() < s.row * (s.height - 1) + s.width * 4 {
        return None;
    }
    let step = if !large && s.width >= 640 { 2 } else { 1 };
    let (width, height) = (s.width / step, s.height / step);
    let line = |y: usize| {
        let y = if s.upside_down { s.height - 1 - y } else { y };
        &bytes[y * s.row..][..s.width * 4]
    };
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        if step == 1 {
            rgba.extend(line(y).chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]));
        } else {
            let (a, b) = (line(y * 2).chunks_exact(8), line(y * 2 + 1).chunks_exact(8));
            rgba.extend(a.zip(b).flat_map(|(a, b)| {
                let mean = |i: usize| ((u16::from(a[i]) + u16::from(a[i + 4]) + u16::from(b[i]) + u16::from(b[i + 4]) + 2) / 4) as u8;
                [mean(2), mean(1), mean(0), 255]
            }));
        }
    }
    Some(Image { width: width as u32, height: height as u32, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A film of one second, 25 frames: red above, blue below.
    unsafe fn film(library: &Library, path: &std::path::Path, width: u32, height: u32) -> Result<()> {
        type Writer = unsafe extern "system" fn(PCWSTR, *mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
        type Buffer = unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT;
        unsafe {
            let name: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
            let mut out = std::ptr::null_mut();
            Library::get::<Writer>(library.reader, s!("MFCreateSinkWriterFromURL"))?(PCWSTR(name.as_ptr()), std::ptr::null_mut(), std::ptr::null_mut(), &mut out).ok()?;
            let writer = IMFSinkWriter::from_raw(out);
            let pair = |a: u32, b: u32| u64::from(a) << 32 | u64::from(b);
            let kind = |format: &GUID| -> Result<IMFMediaType> {
                let k = library.media_type(format)?;
                k.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
                k.SetUINT64(&MF_MT_FRAME_RATE, pair(25, 1))?;
                k.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                k.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                Ok(k)
            };
            let coded = kind(&MFVideoFormat_H264)?;
            coded.SetUINT32(&MF_MT_AVG_BITRATE, 1_000_000)?;
            let stream = writer.AddStream(&coded)?;
            let plain = kind(&MFVideoFormat_RGB32)?;
            plain.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4)?;
            writer.SetInputMediaType(stream, &plain, None)?;
            writer.BeginWriting()?;
            let half = (width * height * 2) as usize;
            let pixels: Vec<u8> = [0u8, 0, 255, 0].repeat(half / 4).into_iter().chain([255u8, 0, 0, 0].repeat(half / 4)).collect();
            for n in 0..25 {
                let mut out = std::ptr::null_mut();
                Library::get::<Buffer>(library.platform, s!("MFCreateMemoryBuffer"))?(pixels.len() as u32, &mut out).ok()?;
                let buffer = IMFMediaBuffer::from_raw(out);
                let mut data = std::ptr::null_mut();
                buffer.Lock(&mut data, None, None)?;
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), data, pixels.len());
                buffer.Unlock()?;
                buffer.SetCurrentLength(pixels.len() as u32)?;
                let mut out = std::ptr::null_mut();
                Library::get::<Make>(library.platform, s!("MFCreateSample"))?(&mut out).ok()?;
                let sample = IMFSample::from_raw(out);
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(n * 400_000)?;
                sample.SetSampleDuration(400_000)?;
                writer.WriteSample(stream, &sample)?;
            }
            writer.Finalize()
        }
    }

    #[test]
    fn a_film_plays_the_right_way_up_and_rests_when_nobody_looks() {
        let path = std::env::temp_dir().join(format!("motter-film-{}.mp4", std::process::id()));
        // SAFETY: COM stays on for this thread.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            let library = Library::load().unwrap();
            library.start().unwrap();
            film(&library, &path, 720, 1280).unwrap();
        }
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let inside = count.clone();
        let video = Video::start(bytes, move || {
            inside.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        let mut last = None;
        // Longer than the film, so that it begins again.
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1800) {
            video.look(false);
            last = video.frame().or(last);
            thread::sleep(Duration::from_millis(10));
        }
        let image = last.expect("frames");
        assert_eq!((image.width, image.height), (360, 640));
        let at = |y: usize| &image.rgba[(y * 360 + 180) * 4..][..4];
        assert!(at(20)[0] > 200 && at(20)[2] < 60, "red above: {:?}", at(20));
        assert!(at(620)[2] > 200 && at(620)[0] < 60, "blue below: {:?}", at(620));
        let shown = count.load(Ordering::Relaxed);
        assert!((30..60).contains(&shown), "at its own speed: {shown}");
        thread::sleep(Duration::from_millis(700));
        let rested = count.load(Ordering::Relaxed);
        thread::sleep(Duration::from_millis(400));
        assert_eq!(count.load(Ordering::Relaxed), rested);
    }

    #[test]
    fn what_is_no_film_is_left_alone() {
        let video = Video::start(b"no film".to_vec(), || {}).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(video.frame().is_none());
        let odd = Shape { width: 4, height: 4, row: 16, upside_down: false };
        assert!(image(&[0; 8], odd, true).is_none());
    }
}
