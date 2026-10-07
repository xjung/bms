//! The window, and the webview filling it.
//!
//! The page is already written, so nothing here draws anything: it opens a
//! native window, points Edge's WebView2 at the server running on this
//! program's own thread, and waits for the window to be closed. Closing it
//! ends the process, and the server with it — which is the whole reason the
//! two live in one program.

use std::path::Path;

use anyhow::{Context, Result};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Icon, RGBA, Theme, WindowBuilder};
use wry::{WebContext, WebViewBuilder};

use crate::geometry::{self, SMALLEST, Window};
use crate::theme;

/// The icon the window wears, as the pixels behind the executable's own.
const ICON: &[u8] = include_bytes!("../assets/icon-64.rgba");

/// Width and height of [`ICON`], which is square.
const ICON_SIDE: u32 = 64;

/// `--ledger-surface` as the page's light theme sets it.
const LIGHT: RGBA = (0xfb, 0xfa, 0xf7, 0xff);

/// `--ledger-surface` as its dark theme sets it.
const DARK: RGBA = (0x13, 0x13, 0x11, 0xff);

/// What the window keeps between runs, and where.
pub struct Remembered<'a> {
    /// The size it was left at, and whether it filled the screen.
    pub shape: &'a Path,
    /// The webview's own files: cookies, caches, local storage.
    pub profile: &'a Path,
    /// The theme the page last said it was in.
    pub theme: &'a Path,
}

/// Show `url` in a window the shape and colour it was left in.
///
/// # Errors
///
/// Returns a failure if the window or the webview cannot be created. The
/// likeliest reason by far is a machine with no WebView2 runtime, which is
/// every Windows 11 and almost every Windows 10.
pub fn show(url: &str, kept: &Remembered<'_>) -> Result<()> {
    let remembered = geometry::read(kept.shape);
    let events = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("bms")
        .with_inner_size(LogicalSize::new(remembered.width, remembered.height))
        .with_min_inner_size(LogicalSize::new(SMALLEST.0, SMALLEST.1))
        .with_maximized(remembered.maximized)
        .with_window_icon(icon())
        .build(&events)
        .context("opening the window")?;

    // Starting the webview takes about a second, and for that second the
    // window is whatever Windows paints an empty one: white. Painting it the
    // colour the page is about to paint itself turns that second from a flash
    // of glare into a window that has simply not finished opening. Which
    // colour is the one thing the program cannot work out on its own, so the
    // page tells it — see `theme` — and until it has, the machine's own
    // setting is both the best guess and what the page itself would use.
    let surface = match theme::read(kept.theme).unwrap_or(theme::Theme::System) {
        theme::Theme::Light => LIGHT,
        theme::Theme::Dark => DARK,
        theme::Theme::System if window.theme() == Theme::Dark => DARK,
        theme::Theme::System => LIGHT,
    };
    window.set_background_color(Some(surface));

    // WebView2 keeps a browser profile on disk — cookies, caches, local
    // storage — and it keeps one whether it is asked to or not. Asked nothing,
    // it writes `bms-desktop.exe.WebView2` into the folder the executable is
    // sitting in: a folder beside a file that was meant to travel alone, in a
    // place that is read-only as often as not. Named here, it goes where the
    // rest of this program's files go, which is beside the database.
    let mut profile = WebContext::new(Some(kept.profile.to_path_buf()));

    let announced = kept.theme.to_path_buf();
    let _webview = WebViewBuilder::new_with_web_context(&mut profile)
        .with_url(url)
        // The same colour again: between the webview appearing and the page
        // painting there is a surface of its own, and its own idea of what an
        // empty one looks like is white too.
        .with_background_color(surface)
        // Nothing here is a web page from the internet; it is this program's
        // own page, served from this program.
        .with_devtools(cfg!(debug_assertions))
        // The page says which theme it is in, every time it sets one. Nothing
        // is done with it now — the page has already painted itself — it is
        // written down for the run after this one, which has to choose a
        // colour before there is a page to ask.
        .with_ipc_handler(move |request| {
            if let Some(chosen) = theme::announced(request.body()) {
                let _ = theme::write(&announced, chosen);
            }
        })
        .build(&window)
        .context("starting the webview — is the Microsoft Edge WebView2 runtime installed?")?;

    // What to write down when the window goes away. Kept here rather than
    // written on every `Resized`, which arrives continuously while a window is
    // being dragged.
    let shape = kept.shape.to_path_buf();
    let mut last = remembered;
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => last = measure(&window, last),
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                remember(&shape, last);
                // Ends the process, and the server thread with it: nothing is
                // left listening once the window is gone.
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    })
}

/// The window's shape now, keeping the size it had before it was maximised —
/// and the shape it had before it was minimised.
///
/// A maximised window's own size is the whole screen, and restoring *that* as
/// an ordinary window would fill the screen without being maximised — and
/// leave no way back to the size the person actually chose.
///
/// Minimising is not resizing, but Windows reports it as one: the window goes
/// to the taskbar, the resize says its client area is nothing at all, and the
/// maximised flag is cleared on the way down. Written down, that would hand a
/// small plain window back to somebody who closed a large one — or a maximised
/// one — from the taskbar, which is an ordinary way to close a program. A
/// window that is not on screen keeps the shape it had while it was.
fn measure(window: &tao::window::Window, before: Window) -> Window {
    let physical = window.inner_size();
    if window.is_minimized() || physical.width == 0 || physical.height == 0 {
        return before;
    }

    let maximized = window.is_maximized();
    if maximized {
        return Window {
            maximized,
            ..before
        };
    }
    let size: LogicalSize<f64> = physical.to_logical(window.scale_factor());
    Window {
        width: size.width,
        height: size.height,
        maximized,
    }
    .sane()
}

/// Write the shape down, and shrug if it cannot be written.
///
/// A window closing is a poor moment to tell somebody that its size could not
/// be recorded, and the cost of failing silently is a window that opens at the
/// usual size next time.
fn remember(shape: &Path, window: Window) {
    let _ = geometry::write(shape, &window);
}

/// The window's icon, or none if the pixels cannot be read as one.
fn icon() -> Option<Icon> {
    Icon::from_rgba(ICON.to_vec(), ICON_SIDE, ICON_SIDE).ok()
}
