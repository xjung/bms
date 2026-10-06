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
use tao::window::{Icon, WindowBuilder};
use wry::WebViewBuilder;

use crate::geometry::{self, SMALLEST, Window};

/// The icon the window wears, as the pixels behind the executable's own.
const ICON: &[u8] = include_bytes!("../assets/icon-64.rgba");

/// Width and height of [`ICON`], which is square.
const ICON_SIDE: u32 = 64;

/// Show `url` in a window the size it was left at, remembered in `shape`.
///
/// # Errors
///
/// Returns a failure if the window or the webview cannot be created. The
/// likeliest reason by far is a machine with no WebView2 runtime, which is
/// every Windows 11 and almost every Windows 10.
pub fn show(url: &str, shape: &Path) -> Result<()> {
    let remembered = geometry::read(shape);
    let events = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("bms")
        .with_inner_size(LogicalSize::new(remembered.width, remembered.height))
        .with_min_inner_size(LogicalSize::new(SMALLEST.0, SMALLEST.1))
        .with_maximized(remembered.maximized)
        .with_window_icon(icon())
        .build(&events)
        .context("opening the window")?;

    let _webview = WebViewBuilder::new()
        .with_url(url)
        // Nothing here is a web page from the internet; it is this program's
        // own page, served from this program.
        .with_devtools(cfg!(debug_assertions))
        .build(&window)
        .context("starting the webview — is the Microsoft Edge WebView2 runtime installed?")?;

    // What to write down when the window goes away. Kept here rather than
    // written on every `Resized`, which arrives continuously while a window is
    // being dragged.
    let shape = shape.to_path_buf();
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

/// The window's shape now, keeping the size it had before it was maximised.
///
/// A maximised window's own size is the whole screen, and restoring *that* as
/// an ordinary window would fill the screen without being maximised — and
/// leave no way back to the size the person actually chose.
fn measure(window: &tao::window::Window, before: Window) -> Window {
    let maximized = window.is_maximized();
    if maximized {
        return Window {
            maximized,
            ..before
        };
    }
    let size: LogicalSize<f64> = window.inner_size().to_logical(window.scale_factor());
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
