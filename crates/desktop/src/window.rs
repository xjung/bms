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

const ICON: &[u8] = include_bytes!("../assets/icon-64.rgba");

const ICON_SIDE: u32 = 64;

const LIGHT: RGBA = (0xfb, 0xfa, 0xf7, 0xff);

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

    let surface = match theme::read(kept.theme).unwrap_or(theme::Theme::System) {
        theme::Theme::Light => LIGHT,
        theme::Theme::Dark => DARK,
        theme::Theme::System if window.theme() == Theme::Dark => DARK,
        theme::Theme::System => LIGHT,
    };
    window.set_background_color(Some(surface));

    let mut profile = WebContext::new(Some(kept.profile.to_path_buf()));

    let announced = kept.theme.to_path_buf();
    let _webview = WebViewBuilder::new_with_web_context(&mut profile)
        .with_url(url)
        .with_background_color(surface)
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |request| {
            if let Some(chosen) = theme::announced(request.body()) {
                let _ = theme::write(&announced, chosen);
            }
        })
        .build(&window)
        .context("starting the webview — is the Microsoft Edge WebView2 runtime installed?")?;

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
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    })
}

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

fn remember(shape: &Path, window: Window) {
    let _ = geometry::write(shape, &window);
}

fn icon() -> Option<Icon> {
    Icon::from_rgba(ICON.to_vec(), ICON_SIDE, ICON_SIDE).ok()
}
