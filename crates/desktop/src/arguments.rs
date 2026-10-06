//! The one thing the program takes from its command line.
//!
//! A hand-written reader rather than a parser: there is one flag, it is an
//! escape hatch rather than an interface, and a dependency for it would be a
//! dependency carried to Windows for fifteen lines.

use std::path::PathBuf;

/// The database `--db` names, if it names one.
///
/// Both spellings a person might type are read: `--db path` and `--db=path`.
/// Anything else on the line is ignored — this is not an interface, it is a way
/// out of the default for one run.
#[must_use]
pub fn database(arguments: impl IntoIterator<Item = String>) -> Option<PathBuf> {
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        if argument == "--db" {
            // Nothing after `--db` is a person who meant to type a path, which
            // is not the same as a person who wants the default.
            return arguments.next().map(PathBuf::from);
        }
        if let Some(path) = argument.strip_prefix("--db=") {
            return Some(PathBuf::from(path));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `std::env::args().skip(1)` would hand over.
    fn typed(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn both_ways_of_writing_it_name_the_same_database() {
        let expected = Some(PathBuf::from(r"D:\Мои деньги\bms.sqlite"));

        assert_eq!(
            database(typed(&["--db", r"D:\Мои деньги\bms.sqlite"])),
            expected
        );
        assert_eq!(
            database(typed(&[r"--db=D:\Мои деньги\bms.sqlite"])),
            expected
        );
    }

    #[test]
    fn nothing_said_is_the_default() {
        assert_eq!(database(typed(&[])), None);
        assert_eq!(database(typed(&["--something-else", "x"])), None);
        // `--db` with nothing after it is a typo, not a request for the
        // default: it reads as nothing, and the default is what follows.
        assert_eq!(database(typed(&["--db"])), None);
    }

    #[test]
    fn a_path_that_looks_like_a_flag_is_still_a_path() {
        assert_eq!(
            database(typed(&["--db", "--db"])),
            Some(PathBuf::from("--db")),
            "whatever follows the flag is the answer to it"
        );
    }
}
