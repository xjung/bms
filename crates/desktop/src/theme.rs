//! Which theme the page was last in.
//!
//! One word in a file beside the database. The page is where the theme really
//! lives — it is a choice about a page, remembered in the browser's own storage
//! along with the filters — and this is a copy of it kept for the one question
//! the program has to answer before there is a page to ask: what colour to
//! paint a window that has nothing in it yet.
//!
//! Without it the window is whatever Windows paints an empty window, which is
//! white, and a dark ledger opens with a second of glare in front of it. The
//! page announces its theme over the webview's own channel, which is how this
//! file comes to be written; a run that finds no file paints what Windows is
//! set to, which is also what a page that has never been told anything uses.

use std::path::Path;
use std::{fs, io};

/// What the page can be set to.
///
/// The same three the toggle in the corner cycles through, named the same way,
/// because this file is written from what the page says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    /// Whatever the machine is set to.
    System,
    /// Light, whatever the machine is set to.
    Light,
    /// Dark, whatever the machine is set to.
    Dark,
}

impl Theme {
    /// The word the page calls this, which is the word written down.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// Read a theme back from `text`, or nothing if it does not name one.
///
/// Anything else — an empty file, a word from a version of the page that
/// offered a fourth theme — is nothing rather than a failure, and nothing
/// means the machine's own setting.
#[must_use]
pub fn parse(text: &str) -> Option<Theme> {
    match text.trim() {
        "system" => Some(Theme::System),
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    }
}

/// The theme a message from the page announces, if it announces one.
///
/// The page says `theme:dark` and, so far, nothing else at all; a message this
/// program does not recognise is one from a page newer than it, and is ignored
/// rather than guessed at.
#[must_use]
pub fn announced(message: &str) -> Option<Theme> {
    parse(message.strip_prefix("theme:")?)
}

/// The theme remembered in `path`, if one is.
#[must_use]
pub fn read(path: &Path) -> Option<Theme> {
    fs::read_to_string(path).ok().as_deref().and_then(parse)
}

/// Remember `theme` in `path`.
///
/// # Errors
///
/// Returns [`io::Error`] if the file cannot be written, which the caller is
/// expected to shrug at: the cost is one white flash on the next launch.
pub fn write(path: &Path, theme: Theme) -> io::Result<()> {
    fs::write(path, format!("{}\n", theme.word()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_the_page_offers_survives_being_written_down() {
        let path = std::env::temp_dir().join(format!("bms-theme-{}.txt", std::process::id()));
        let _ = fs::remove_file(&path);
        assert_eq!(read(&path), None, "nothing is remembered yet");

        for theme in [Theme::System, Theme::Light, Theme::Dark] {
            write(&path, theme).expect("the file is writable");
            assert_eq!(read(&path), Some(theme), "{}", theme.word());
        }

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn nothing_usable_is_nothing_rather_than_a_failure() {
        for rubbish in ["", "   ", "Dark", "midnight", "theme:dark", "0"] {
            assert_eq!(parse(rubbish), None, "{rubbish:?} is not a theme");
        }
        // Written with a newline, and read back through whitespace.
        assert_eq!(parse("dark\n"), Some(Theme::Dark));
        assert_eq!(parse("  light  "), Some(Theme::Light));
    }

    #[test]
    fn the_page_is_heard_only_when_it_says_something_known() {
        assert_eq!(announced("theme:dark"), Some(Theme::Dark));
        assert_eq!(announced("theme:system"), Some(Theme::System));
        // A page from a later version, talking about something else.
        assert_eq!(announced("zoom:1.25"), None);
        assert_eq!(announced("theme:sepia"), None);
        assert_eq!(announced("dark"), None);
        assert_eq!(announced(""), None);
    }
}
