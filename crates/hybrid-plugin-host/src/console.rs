//! Parts of log lines in the colours of Minecraft's `§` codes, which server consoles show as
//! terminal colours and log files strip.

use std::fmt;

/// A part of a log line in one colour.
#[derive(Debug)]
pub(crate) struct Console<T>(char, T);

impl<T: fmt::Display> fmt::Display for Console<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\u{a7}{}{}\u{a7}r", self.0, self.1)
    }
}

/// A name: yellow.
pub(crate) fn name<T: fmt::Display>(text: T) -> Console<T> {
    Console('e', text)
}

/// A success: green.
pub(crate) fn success<T: fmt::Display>(text: T) -> Console<T> {
    Console('a', text)
}
