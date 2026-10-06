//! How large the window was last time.
//!
//! One line of text in the folder the database lives in. Not a format and not a
//! dependency: three numbers, read back defensively, because this file is
//! written by one version of the program and read by the next — and because a
//! window that cannot be trusted to open at a usable size is worse than one
//! that always opens at the same size.

use std::path::Path;
use std::{fs, io};

/// How large the window opens when nothing has been remembered: enough for the
/// ledger's seven columns without a horizontal scrollbar.
pub const DEFAULT: Window = Window {
    width: 1280.0,
    height: 860.0,
    maximized: false,
};

/// Smallest the window may be, dragged or remembered, before the page starts
/// stacking its columns.
pub const SMALLEST: (f64, f64) = (720.0, 520.0);

/// Largest a remembered size is believed.
///
/// Not a limit on windows — a window can be any size the person drags it to —
/// but on what a *file* may claim. Four times a large monitor is past the point
/// where the number came from anywhere real.
const LARGEST: f64 = 16_000.0;

/// A window's shape, in logical pixels.
///
/// Logical rather than physical, so moving the program to a screen that scales
/// differently reopens a window of the same apparent size rather than one
/// twice as wide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// Width, in logical pixels.
    pub width: f64,
    /// Height, in logical pixels.
    pub height: f64,
    /// Whether it filled the screen, which is how most people choose a size.
    pub maximized: bool,
}

impl Window {
    /// The same shape, with any figure a window could not really have brought
    /// back into range.
    #[must_use]
    pub fn sane(self) -> Self {
        Self {
            width: self.width.clamp(SMALLEST.0, LARGEST),
            height: self.height.clamp(SMALLEST.1, LARGEST),
            maximized: self.maximized,
        }
    }

    /// The line this is written as.
    #[must_use]
    pub fn line(&self) -> String {
        format!(
            "{} {} {}\n",
            self.width.round(),
            self.height.round(),
            u8::from(self.maximized)
        )
    }
}

/// Read a shape back from `text`, or nothing if it does not hold one.
///
/// Anything unreadable — an empty file, a half-written line, a file from a
/// version that wrote something else — is nothing rather than a failure. The
/// worst it costs is a window of the usual size.
#[must_use]
pub fn parse(text: &str) -> Option<Window> {
    let mut figures = text.split_whitespace();
    let width: f64 = figures.next()?.parse().ok()?;
    let height: f64 = figures.next()?.parse().ok()?;
    // A missing third figure is a file from before maximising was remembered,
    // which is a perfectly good answer to the first two questions.
    let maximized = figures.next().is_some_and(|flag| flag == "1");
    if !width.is_finite() || !height.is_finite() {
        return None;
    }
    Some(
        Window {
            width,
            height,
            maximized,
        }
        .sane(),
    )
}

/// The shape remembered in `path`, or the usual one.
#[must_use]
pub fn read(path: &Path) -> Window {
    fs::read_to_string(path)
        .ok()
        .as_deref()
        .and_then(parse)
        .unwrap_or(DEFAULT)
}

/// Remember `window` in `path`.
///
/// # Errors
///
/// Returns [`io::Error`] if the file cannot be written — which the caller is
/// expected to shrug at, since a window closing is a poor moment to report
/// that its size could not be written down.
pub fn write(path: &Path, window: &Window) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, window.line())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_survives_being_written_down_and_read_back() {
        let window = Window {
            width: 1100.0,
            height: 700.0,
            maximized: true,
        };

        assert_eq!(window.line(), "1100 700 1\n");
        assert_eq!(parse(&window.line()), Some(window));
    }

    #[test]
    fn a_file_from_before_maximising_was_remembered_still_reads() {
        assert_eq!(
            parse("1100 700\n"),
            Some(Window {
                width: 1100.0,
                height: 700.0,
                maximized: false,
            })
        );
    }

    #[test]
    fn nothing_usable_is_nothing_rather_than_a_failure() {
        for rubbish in [
            "",
            "   ",
            "wide tall",
            "1100",
            "1100 tall",
            "nan nan",
            "inf 700",
        ] {
            assert_eq!(parse(rubbish), None, "{rubbish:?} is not a window");
        }
    }

    #[test]
    fn a_window_too_small_to_use_is_brought_back_into_range() {
        // A monitor that is gone, a file half written, a person who dragged it
        // to nothing: whatever the reason, the window has to open usably.
        let tiny = parse("1 1 0").expect("two numbers are a shape");
        assert_eq!((tiny.width, tiny.height), SMALLEST);

        let absurd = parse("999999 999999 0").expect("two numbers are a shape");
        assert!(absurd.width <= LARGEST && absurd.height <= LARGEST);
    }

    #[test]
    fn the_usual_size_is_one_the_ledger_fits_in() {
        assert_eq!(
            DEFAULT.sane(),
            DEFAULT,
            "the default must survive its own check"
        );
        assert!(DEFAULT.width >= SMALLEST.0 && DEFAULT.height >= SMALLEST.1);
    }

    #[test]
    fn a_folder_that_is_not_there_yet_is_made_on_the_way() {
        let folder = std::env::temp_dir().join(format!("bms-window-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let path = folder.join("nested").join("window.txt");

        write(&path, &DEFAULT).expect("the folder above it is made");

        assert_eq!(read(&path), DEFAULT);
        // And a path nobody wrote reads as the usual size.
        assert_eq!(read(&folder.join("nothing-here")), DEFAULT);
        let _ = fs::remove_dir_all(&folder);
    }
}
