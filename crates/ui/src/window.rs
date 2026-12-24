//! The window of the system: gives its events to a [`Ui`] and draws when something changed.

use crate::geometry::Color;
use crate::gpu::Gpu;
use crate::ui::{Button, Cursor, Event, Key, KeyPress, Ui, WindowCommand};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{CursorIcon, Fullscreen, ResizeDirection, Window, WindowId, WindowLevel};

pub trait App {
    fn frame(&mut self, ui: &mut Ui);
    /// Zoom of everything, on top of that of the system.
    fn zoom(&self) -> f32 {
        1.
    }
    /// Frames a second while the window is in front. `None` as many as the screen shows.
    fn frame_limit(&self) -> Option<u32> {
        None
    }
    /// The window is about to go away. `false` keeps the program running without it.
    fn closing(&mut self) -> bool {
        true
    }
    /// Its place and size in points of the system, whenever it changed.
    fn moved(&mut self, _place: Place) {}
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

pub struct Options {
    pub title: String,
    /// Pixels of the icon and their number in a row.
    pub icon: Option<(Vec<u8>, u32)>,
    pub place: Option<Place>,
    pub size: (f32, f32),
    pub min: (f32, f32),
    pub hidden: bool,
    pub background: Color,
}

/// Asks for a new frame, from any thread.
#[derive(Clone)]
pub struct Waker {
    proxy: EventLoopProxy<()>,
    asked: Arc<AtomicBool>,
}

impl Waker {
    pub fn wake(&self) {
        if !self.asked.swap(true, Ordering::AcqRel) {
            let _ = self.proxy.send_event(());
        }
    }
}

/// Runs the program until its window is closed.
pub fn run(options: Options, make: impl FnOnce(Waker) -> Box<dyn App>) -> Result<(), String> {
    let events = EventLoop::<()>::with_user_event().build().map_err(|e| e.to_string())?;
    let waker = Waker { proxy: events.create_proxy(), asked: Arc::default() };
    let app = make(waker.clone());
    let mut shell = Shell {
        options,
        app,
        ui: Ui::default(),
        asked: waker.asked,
        window: None,
        gpu: None,
        modifiers: ModifiersState::empty(),
        next: None,
        last: Instant::now(),
        minimized: false,
        hidden: false,
        edge: None,
        cursor: Cursor::Arrow,
        files: Vec::new(),
        failed: None,
        quit: false,
    };
    shell.hidden = shell.options.hidden;
    events.run_app(&mut shell).map_err(|e| e.to_string())?;
    shell.failed.map_or(Ok(()), Err)
}

struct Shell {
    options: Options,
    app: Box<dyn App>,
    ui: Ui,
    asked: Arc<AtomicBool>,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    modifiers: ModifiersState,
    /// When to draw next.
    next: Option<Instant>,
    last: Instant,
    minimized: bool,
    hidden: bool,
    edge: Option<ResizeDirection>,
    cursor: Cursor,
    files: Vec<std::path::PathBuf>,
    failed: Option<String>,
    quit: bool,
}

impl Shell {
    fn scale(&self) -> f32 {
        self.window.as_ref().map_or(1., |w| w.scale_factor() as f32) * self.app.zoom()
    }

    fn wish(&mut self, at: Instant) {
        self.next = Some(self.next.map_or(at, |n| n.min(at)));
    }

    fn send(&mut self, event: Event) {
        if self.ui.event(event) {
            self.wish(Instant::now());
        }
    }

    fn open(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        let o = &self.options;
        let mut wanted = Window::default_attributes()
            .with_title(&o.title)
            .with_visible(false)
            .with_min_inner_size(LogicalSize::new(o.min.0, o.min.1))
            .with_inner_size(LogicalSize::new(o.size.0, o.size.1));
        if let Some(p) = o.place {
            // A screen may have been unplugged.
            let seen = events.available_monitors().any(|m| {
                let (at, size) = (m.position().to_logical::<f32>(m.scale_factor()), m.size().to_logical::<f32>(m.scale_factor()));
                p.x + p.width > at.x + 80. && p.x < at.x + size.width - 80. && p.y >= at.y - 10. && p.y < at.y + size.height - 80.
            });
            wanted = wanted.with_inner_size(LogicalSize::new(p.width.max(o.min.0), p.height.max(o.min.1))).with_maximized(p.maximized);
            if seen {
                wanted = wanted.with_position(LogicalPosition::new(p.x, p.y));
            }
        }
        if let Some((rgba, side)) = &o.icon {
            wanted = wanted.with_window_icon(winit::window::Icon::from_rgba(rgba.clone(), *side, rgba.len() as u32 / 4 / side).ok());
        }
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            wanted = wanted.with_decorations(false).with_undecorated_shadow(true);
        }
        let window = Arc::new(events.create_window(wanted).map_err(|e| e.to_string())?);
        window.set_ime_allowed(true);
        let size = window.inner_size();
        let mut gpu = Gpu::for_window(window.clone(), size.width, size.height)?;
        gpu.background = o.background;
        self.ui.maximized = window.is_maximized();
        (self.window, self.gpu) = (Some(window), Some(gpu));
        // The first frame is there before the window is.
        self.draw();
        if let Some(window) = self.window.as_ref().filter(|_| !self.hidden) {
            window.set_visible(true);
        }
        Ok(())
    }

    fn draw(&mut self) {
        let Some(window) = self.window.clone() else { return };
        let size = window.inner_size();
        self.next = None;
        self.asked.store(false, Ordering::Release);
        if size.width == 0 || size.height == 0 {
            return;
        }
        let scale = self.scale();
        self.last = Instant::now();
        for _ in 0..2 {
            self.ui.begin((size.width as f32 / scale, size.height as f32 / scale), scale, Instant::now());
            self.app.frame(&mut self.ui);
            if !self.ui.end() {
                break;
            }
        }
        if let Some(gpu) = &mut self.gpu {
            gpu.resize(size.width, size.height);
            if !gpu.show(&mut self.ui.paint, || window.pre_present_notify()) {
                let later = Instant::now() + Duration::from_millis(100);
                self.wish(later);
            }
        }
        if let Some(at) = self.ui.wake {
            self.wish(at);
        }
        self.show_cursor(&window);
        for command in std::mem::take(&mut self.ui.commands) {
            self.obey(&window, command);
        }
    }

    fn show_cursor(&mut self, window: &Window) {
        if self.edge.is_some() || self.cursor == self.ui.cursor {
            return;
        }
        self.cursor = self.ui.cursor;
        window.set_cursor_visible(self.cursor != Cursor::Hidden);
        window.set_cursor(match self.cursor {
            Cursor::Hand => CursorIcon::Pointer,
            Cursor::Text => CursorIcon::Text,
            Cursor::Columns => CursorIcon::ColResize,
            Cursor::Arrow | Cursor::Hidden => CursorIcon::Default,
        });
    }

    fn obey(&mut self, window: &Window, command: WindowCommand) {
        match command {
            WindowCommand::Drag => {
                let _ = window.drag_window();
                // The system keeps the button that ends the move.
                self.ui.event(Event::Release(Button::Left));
            }
            WindowCommand::Minimize => window.set_minimized(true),
            WindowCommand::ToggleMaximize => window.set_maximized(!window.is_maximized()),
            WindowCommand::Close => self.close(window),
            WindowCommand::Quit => self.quit = true,
            WindowCommand::Hide => {
                self.hidden = true;
                window.set_visible(false);
            }
            WindowCommand::Show => {
                self.hidden = false;
                window.set_visible(true);
                window.set_minimized(false);
                window.focus_window();
                self.wish(Instant::now());
            }
            WindowCommand::FullScreen(on) => {
                window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
                self.ui.full_screen = on;
            }
            WindowCommand::Shape { width, height, min, on_top } => {
                window.set_maximized(false);
                window.set_min_inner_size(Some(LogicalSize::new(min.0, min.1)));
                let _ = window.request_inner_size(LogicalSize::new(width, height));
                window.set_window_level(if on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
            }
        }
    }

    fn close(&mut self, window: &Window) {
        if self.app.closing() {
            self.quit = true;
        } else {
            self.hidden = true;
            window.set_visible(false);
        }
    }

    fn tell_place(&mut self, window: &Window) {
        if self.minimized || self.hidden {
            return;
        }
        let scale = window.scale_factor();
        let size = window.inner_size().to_logical::<f32>(scale);
        let at = window.outer_position().map(|p| p.to_logical::<f32>(scale)).unwrap_or_default();
        self.app.moved(Place { x: at.x, y: at.y, width: size.width, height: size.height, maximized: window.is_maximized() });
    }

    /// Which edge of a window without a frame is under the pointer.
    fn edge_at(&self, window: &Window, x: f64, y: f64) -> Option<ResizeDirection> {
        if !cfg!(windows) || window.is_maximized() || window.fullscreen().is_some() {
            return None;
        }
        let size = window.inner_size();
        let near = 5. * window.scale_factor();
        let (left, right) = (x < near, x >= f64::from(size.width) - near);
        let (top, bottom) = (y < near, y >= f64::from(size.height) - near);
        Some(match (left, right, top, bottom) {
            (true, _, true, _) => ResizeDirection::NorthWest,
            (_, true, true, _) => ResizeDirection::NorthEast,
            (true, _, _, true) => ResizeDirection::SouthWest,
            (_, true, _, true) => ResizeDirection::SouthEast,
            (true, ..) => ResizeDirection::West,
            (_, true, ..) => ResizeDirection::East,
            (_, _, true, _) => ResizeDirection::North,
            (_, _, _, true) => ResizeDirection::South,
            _ => return None,
        })
    }

    /// Not before the next frame is due.
    fn due(&self) -> Option<Instant> {
        if self.minimized || self.hidden {
            return None;
        }
        // A window behind another one is scrolled too, when the pointer is over it.
        let used = self.ui.window_focused || self.ui.pointer.is_some();
        let limit = if used { self.app.frame_limit() } else { Some(self.app.frame_limit().unwrap_or(30).min(30)) };
        let step = limit.map_or(Duration::ZERO, |l| Duration::from_secs(1) / l.max(1));
        self.next.map(|n| n.max(self.last + step))
    }
}

impl ApplicationHandler<()> for Shell {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(e) = self.open(events) {
                self.failed = Some(e);
                events.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, (): ()) {
        if self.minimized || self.hidden {
            // The program goes on without being seen: it still has to take its news.
            self.asked.store(false, Ordering::Release);
            self.ui.begin((self.options.size.0, self.options.size.1), 1., Instant::now());
            self.app.frame(&mut self.ui);
            self.ui.end();
            if let Some(window) = self.window.clone() {
                for command in std::mem::take(&mut self.ui.commands) {
                    self.obey(&window, command);
                }
            }
        } else {
            self.wish(Instant::now());
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(window) = self.window.clone() else { return };
        let scale = self.scale();
        match event {
            WindowEvent::CloseRequested => self.close(&window),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(size) => {
                self.minimized = size.width == 0 || size.height == 0 || window.is_minimized() == Some(true);
                self.ui.maximized = window.is_maximized();
                if !self.minimized {
                    self.draw();
                    self.tell_place(&window);
                }
            }
            WindowEvent::Moved(_) => self.tell_place(&window),
            WindowEvent::ScaleFactorChanged { .. } => self.wish(Instant::now()),
            WindowEvent::Occluded(hidden) if cfg!(target_os = "macos") => {
                self.minimized = hidden;
                self.wish(Instant::now());
            }
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.modifiers = ModifiersState::empty();
                    self.ui.event(Event::Shift(false));
                }
                self.send(Event::Focus(focused));
            }
            WindowEvent::CursorMoved { position, .. } => {
                let edge = if self.ui.active.is_some() { None } else { self.edge_at(&window, position.x, position.y) };
                if edge != self.edge {
                    self.edge = edge;
                    match edge {
                        Some(edge) => window.set_cursor(CursorIcon::from(edge)),
                        None => {
                            // Set again by the next frame.
                            self.cursor = Cursor::Hidden;
                            self.ui.cursor = Cursor::Arrow;
                            self.show_cursor(&window);
                        }
                    }
                }
                self.send(Event::PointerMoved(position.x as f32 / scale, position.y as f32 / scale));
            }
            WindowEvent::CursorLeft { .. } => self.send(Event::PointerLeft),
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Right => Button::Right,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Back => Button::Back,
                    MouseButton::Forward => Button::Forward,
                    MouseButton::Other(_) => return,
                };
                match (state, self.edge) {
                    (ElementState::Pressed, Some(edge)) if button == Button::Left => {
                        let _ = window.drag_resize_window(edge);
                    }
                    (ElementState::Pressed, _) => self.send(Event::Press(button)),
                    (ElementState::Released, _) => self.send(Event::Release(button)),
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y, exact) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * 100., y * 100., false),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32 / scale, p.y as f32 / scale, true),
                };
                self.send(Event::Wheel { x, y, exact });
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                self.send(Event::Shift(self.modifiers.shift_key()));
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed => {
                let m = self.modifiers;
                let command = if cfg!(target_os = "macos") { m.super_key() } else { m.control_key() };
                // Alt together with Ctrl writes letters on many keyboards.
                let writes = m.control_key() && m.alt_key() && event.text.is_some();
                self.send(Event::Key(KeyPress {
                    key: key_of(event.physical_key),
                    text: event.text.map(|t| t.to_string()),
                    command: command && !writes,
                    shift: m.shift_key(),
                    alt: m.alt_key() && !writes,
                    again: event.repeat,
                }));
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.send(Event::Text(text)),
            WindowEvent::HoveredFile(_) => self.send(Event::FilesOver(true)),
            WindowEvent::HoveredFileCancelled => self.send(Event::FilesOver(false)),
            WindowEvent::DroppedFile(path) => {
                self.files.push(path);
                self.wish(Instant::now());
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.quit {
            // Hidden at once, while the program saves and ends its threads.
            if let Some(window) = &self.window {
                window.set_visible(false);
            }
            // Without this winit waits for one more message, which may never come.
            events.set_control_flow(ControlFlow::Poll);
            return events.exit();
        }
        if !self.files.is_empty() {
            let files = std::mem::take(&mut self.files);
            self.send(Event::Files(files));
        }
        match self.due() {
            Some(at) if at <= Instant::now() => {
                self.next = None;
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
                events.set_control_flow(ControlFlow::Wait);
            }
            Some(at) => events.set_control_flow(ControlFlow::WaitUntil(at)),
            None => events.set_control_flow(ControlFlow::Wait),
        }
    }
}

fn key_of(key: PhysicalKey) -> Key {
    let PhysicalKey::Code(code) = key else { return Key::Other };
    use KeyCode::*;
    match code {
        ArrowLeft => Key::Left,
        ArrowRight => Key::Right,
        ArrowUp => Key::Up,
        ArrowDown => Key::Down,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Enter | NumpadEnter => Key::Enter,
        KeyCode::Escape => Key::Escape,
        KeyCode::Tab => Key::Tab,
        KeyCode::Space => Key::Space,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        Equal | NumpadAdd => Key::Plus,
        KeyCode::Minus | NumpadSubtract => Key::Minus,
        F11 => Key::F(11),
        F5 => Key::F(5),
        F1 => Key::F(1),
        KeyA => Key::Letter('a'),
        KeyB => Key::Letter('b'),
        KeyC => Key::Letter('c'),
        KeyD => Key::Letter('d'),
        KeyF => Key::Letter('f'),
        KeyK => Key::Letter('k'),
        KeyL => Key::Letter('l'),
        KeyM => Key::Letter('m'),
        KeyQ => Key::Letter('q'),
        KeyR => Key::Letter('r'),
        KeyS => Key::Letter('s'),
        KeyV => Key::Letter('v'),
        KeyX => Key::Letter('x'),
        KeyW => Key::Letter('w'),
        KeyZ => Key::Letter('z'),
        Digit0 | Numpad0 => Key::Letter('0'),
        _ => Key::Other,
    }
}
