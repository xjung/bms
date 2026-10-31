//! Terminal progress bars for the [`ProgressReporter`] port.

use std::sync::{Mutex, PoisonError};

use bms_app::ProgressReporter;
use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};

const TEMPLATE: &str = "{spinner:.cyan} [{bar:24}] {pos}/{len} {msg}";

const PROGRESS_CHARS: &str = "=> ";

/// Progress reporter drawing to standard error.
///
/// Bars are drawn on standard error so they never mix into piped data, and
/// `indicatif` hides them automatically when standard error is not a
/// terminal.
pub struct TerminalProgress {
    bar: Mutex<ProgressBar>,
}

impl TerminalProgress {
    /// A reporter with no stage started yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            bar: Mutex::new(ProgressBar::hidden()),
        }
    }

    fn bar(&self) -> std::sync::MutexGuard<'_, ProgressBar> {
        self.bar.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for TerminalProgress {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgressReporter for TerminalProgress {
    fn start(&self, total: u64, message: &str) {
        let style = ProgressStyle::with_template(TEMPLATE)
            .expect("the progress template is a compile-time constant")
            .progress_chars(PROGRESS_CHARS);
        let bar = ProgressBar::with_draw_target(Some(total), ProgressDrawTarget::stderr())
            .with_style(style)
            .with_message(message.to_owned());
        let mut current = self.bar();
        current.finish_and_clear();
        *current = bar;
    }

    fn advance(&self, message: &str) {
        let bar = self.bar();
        bar.set_message(message.to_owned());
        bar.inc(1);
    }

    fn finish(&self, message: &str) {
        let bar = self.bar();
        bar.set_message(message.to_owned());
        bar.finish_and_clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_can_follow_each_other() {
        let progress = TerminalProgress::new();
        progress.start(2, "parsing");
        progress.advance("first");
        progress.advance("second");
        assert_eq!(progress.bar().position(), 2);
        progress.finish("done");

        progress.start(1, "storing");
        assert_eq!(progress.bar().position(), 0);
        progress.finish("done");
    }
}
