// SPDX-License-Identifier: AGPL-3.0-only

//! An answer that takes a scan of a whole body, kept until the body is
//! written.
//!
//! Kept by the body and not by who asks, so that one made on another thread is
//! asked there ([`crate::mesh::MeshedAhead::of`]), and the first to ask on the
//! window's thread has it for nothing.

use std::sync::{Mutex, PoisonError};

/// The last answer, and what it was of.
#[derive(Debug)]
pub(super) struct Kept<Of, Answer>(Mutex<Option<(Of, Answer)>>);

impl<Of, Answer> Default for Kept<Of, Answer> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<Of: PartialEq, Answer: Copy + PartialEq + std::fmt::Debug> Kept<Of, Answer> {
    /// What `scan` answers, had without it if it was last asked `of` the same.
    ///
    /// Where debug assertions are on it is scanned for all the same and the
    /// two compared: a write that `of` does not count is then a failure and
    /// not a stale answer.
    pub(super) fn or_scan(&self, of: Of, scan: impl Fn() -> Answer) -> Answer {
        // Never held over a scan: what waits for its share of one may be given
        // other work, and that may ask here.
        let kept = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let had = kept().as_ref().and_then(|(then, answer)| (*then == of).then_some(*answer));
        if let Some(answer) = had {
            debug_assert_eq!(answer, scan(), "written, and not counted");
            return answer;
        }
        let answer = scan();
        *kept() = Some((of, answer));
        answer
    }
}
