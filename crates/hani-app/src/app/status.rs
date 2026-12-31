// SPDX-License-Identifier: AGPL-3.0-only

//! The status line: its words, and whether they are a refusal (issue 536).
//!
//! The bar worked out that something had failed by looking for "could not" in
//! the words, so a refusal said another way was not coloured as one. A line
//! cannot be made now without saying which it is: [`Status::told`] or
//! [`Status::refused`], and the words are for showing. No code reads them to
//! decide anything:
//!
//! - whether it is a refusal is [`Status::is_a_refusal`];
//! - whether the line is still the one that was written, and not the same words
//!   written again, is [`Status::is`].
//!
//! **What was asked for and not got is a refusal**, however it is worded: a
//! file not read, a limit reached, nothing there to undo, a line that missed
//! the model. So is what was asked for and only partly got, and what a session
//! before lost. What long work is at, a hint, something put away or cancelled by
//! the person, and that it is so already (masked, shown, on the rack) are told.

use std::fmt;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Told,
    Refused,
}

/// See the module.
#[derive(Clone, Debug, Default)]
pub(crate) struct Status {
    words: Arc<str>,
    kind: Kind,
}

impl Status {
    /// What was done, what is going on, or what a press will do.
    pub(crate) fn told(words: impl Into<String>) -> Self {
        Self { words: words.into().into(), kind: Kind::Told }
    }

    /// What was asked for and not got.
    pub(crate) fn refused(words: impl Into<String>) -> Self {
        Self { words: words.into().into(), kind: Kind::Refused }
    }

    /// The lines one after another, those that say anything: a refusal if one of
    /// them is.
    pub(crate) fn joined(lines: impl IntoIterator<Item = Self>) -> Self {
        let lines: Vec<Self> = lines.into_iter().filter(|line| !line.is_none()).collect();
        let words = lines.iter().map(Self::words).collect::<Vec<_>>().join("; ");
        if lines.iter().any(Self::is_a_refusal) { Self::refused(words) } else { Self::told(words) }
    }

    /// The same kind of line with `more` after its words.
    pub(crate) fn and(&self, more: &str) -> Self {
        Self { words: format!("{}{more}", self.words).into(), kind: self.kind }
    }

    /// Whether nothing is said.
    pub(crate) fn is_none(&self) -> bool {
        self.words.is_empty()
    }

    pub(crate) fn is_a_refusal(&self) -> bool {
        self.kind == Kind::Refused
    }

    /// Whether this is the very line `other` is a copy of. Nothing said is
    /// nothing said, whenever that was.
    pub(crate) fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.words, &other.words) || (self.is_none() && other.is_none())
    }

    /// The words, to be drawn.
    pub(crate) fn words(&self) -> &str {
        &self.words
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.words)
    }
}

/// `Ok` is told and `Err` is refused.
impl<Done: Into<String>, Why: Into<String>> From<Result<Done, Why>> for Status {
    fn from(came: Result<Done, Why>) -> Self {
        match came {
            Ok(done) => Self::told(done),
            Err(why) => Self::refused(why),
        }
    }
}

/// A test may read the words; the application is not given the means.
#[cfg(test)]
impl std::ops::Deref for Status {
    type Target = str;

    fn deref(&self) -> &str {
        &self.words
    }
}

#[cfg(test)]
impl<Words: AsRef<str> + ?Sized> PartialEq<Words> for Status {
    fn eq(&self, words: &Words) -> bool {
        &*self.words == words.as_ref()
    }
}

#[cfg(test)]
impl AsRef<str> for Status {
    fn as_ref(&self) -> &str {
        &self.words
    }
}

#[cfg(test)]
impl PartialEq<Status> for String {
    fn eq(&self, line: &Status) -> bool {
        *self == *line.words
    }
}

#[cfg(test)]
impl PartialEq<Status> for &str {
    fn eq(&self, line: &Status) -> bool {
        **self == *line.words
    }
}
