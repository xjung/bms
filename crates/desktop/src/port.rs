//! Which port the server answered on last time.
//!
//! One number in a file beside the database, read back as defensively as the
//! window's size is. It is not a setting and not an interface — nobody outside
//! this program ever needs to know the port, and nothing outside this program
//! writes this file.
//!
//! It exists because the page remembers things in the browser's own storage:
//! the theme, and the filters it was last left under. That storage belongs to
//! an origin, and an origin is a scheme, a host *and* a port. A port the
//! operating system picks afresh every run is a new origin every run, so the
//! page opens each time having never been used before. Asking for the same
//! port as last time is what makes it the same page.

use std::path::Path;
use std::{fs, io};

/// Lowest port worth asking for.
///
/// Below this are the well known ones, which this program has no business with
/// and, on most machines, no privilege for. A file naming one is a file to
/// ignore rather than a request to honour.
const LOWEST: u16 = 1024;

/// Read a port back from `text`, or nothing if it does not hold one.
///
/// Anything unreadable — an empty file, a half-written line, a file from a
/// version that wrote something else — is nothing rather than a failure. The
/// worst it costs is a run on a port of the operating system's choosing, which
/// is what every run did before this file existed.
#[must_use]
pub fn parse(text: &str) -> Option<u16> {
    text.split_whitespace()
        .next()?
        .parse::<u16>()
        .ok()
        .filter(|port| *port >= LOWEST)
}

/// The port remembered in `path`, if one is.
#[must_use]
pub fn read(path: &Path) -> Option<u16> {
    fs::read_to_string(path).ok().as_deref().and_then(parse)
}

/// Remember `port` in `path`.
///
/// # Errors
///
/// Returns [`io::Error`] if the file cannot be written, which the caller is
/// expected to shrug at: the cost is a window that opens as it always did.
pub fn write(path: &Path, port: u16) -> io::Result<()> {
    fs::write(path, format!("{port}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_survives_being_written_down_and_read_back() {
        let path = std::env::temp_dir().join(format!("bms-port-{}.txt", std::process::id()));
        let _ = fs::remove_file(&path);

        assert_eq!(read(&path), None, "nothing is remembered yet");
        write(&path, 54_321).expect("the file is writable");
        assert_eq!(read(&path), Some(54_321));

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn nothing_usable_is_nothing_rather_than_a_failure() {
        for rubbish in ["", "   ", "port", "-1", "99999", "12.5"] {
            assert_eq!(parse(rubbish), None, "{rubbish:?} is not a port");
        }
    }

    #[test]
    fn a_port_this_program_could_not_have_been_given_is_ignored() {
        // Zero is "choose one for me", which is the question rather than the
        // answer; the rest are the well known ports, which this program is not
        // entitled to and never chose.
        assert_eq!(parse("0"), None);
        assert_eq!(parse("80"), None);
        assert_eq!(parse("1023"), None);
        assert_eq!(parse("1024"), Some(1024));
    }

    #[test]
    fn a_line_with_more_on_it_than_a_port_still_reads() {
        // Written with a newline, and a later version may write more beside it.
        assert_eq!(parse("54321\n"), Some(54_321));
        assert_eq!(parse("54321 something else\n"), Some(54_321));
    }
}
