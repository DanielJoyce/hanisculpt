// SPDX-License-Identifier: AGPL-3.0-only

//! The items whose files may not be what was taken in: another program can
//! change them (issue 460).
//!
//! Taken in hand, an item's file is hashed as it is read, and refused there. A
//! view reads all that comes into sight at once, 24 brushes with a picture each
//! at the worst, and hashing those held the window for 0.11 s. So what a view
//! reads is used as it is and hashed after, beside the window, one file at a
//! time. Until then the item is in doubt, and whoever takes it in hand reads it
//! again; found changed, it is refused, and the view after draws without it.
//!
//! A refusal stands until the item is read whole, is taken in again, or the
//! library is read again: no view reads a file that is gone over and over.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::sha256::Hash;

/// See the module documentation. One of a library's, and shared with what was
/// located in it, which is read with the library let go.
#[derive(Debug, Default)]
pub(super) struct Doubts {
    known: Mutex<Known>,
    /// The hashing has come to its end: what a test waits for.
    #[cfg(test)]
    at_rest: std::sync::Condvar,
}

#[derive(Debug, Default)]
struct Known {
    of: HashMap<Hash, Doubt>,
    waiting: Vec<Unhashed>,
    /// Whether a thread is at them.
    under_way: bool,
    asked: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doubt {
    /// Used as it was read, by the reading of this number.
    Unchecked(u64),
    Refused,
}

#[derive(Debug)]
struct Unhashed {
    hash: Hash,
    bytes: Arc<[u8]>,
    number: u64,
}

impl Doubts {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_refused(&self, hash: Hash) -> bool {
        self.known().of.get(&hash) == Some(&Doubt::Refused)
    }

    /// Whether it is refused, or not hashed yet.
    pub(super) fn is_any(&self, hash: Hash) -> bool {
        self.known().of.contains_key(&hash)
    }

    pub(super) fn refuse(&self, hash: Hash) {
        self.known().of.insert(hash, Doubt::Refused);
    }

    /// Its file is what was taken in.
    pub(super) fn settle(&self, hash: Hash) {
        self.known().of.remove(&hash);
    }

    /// `bytes` were read for the item `hash`, and are to be hashed.
    pub(super) fn hash_beside(self: &Arc<Self>, hash: Hash, bytes: Arc<[u8]>) {
        if self.is_to_begin(hash, bytes) {
            let doubts = Arc::clone(self);
            if !crate::app::long_work::start(move || doubts.hash_what_waits()) {
                // In doubt still, and hashed when it is taken in hand.
                let mut known = self.known();
                known.waiting.clear();
                known.under_way = false;
            }
        }
    }

    /// Note them, and say whether a thread is to be started for them.
    fn is_to_begin(&self, hash: Hash, bytes: Arc<[u8]>) -> bool {
        let mut known = self.known();
        known.asked += 1;
        let number = known.asked;
        known.of.insert(hash, Doubt::Unchecked(number));
        known.waiting.push(Unhashed { hash, bytes, number });
        !std::mem::replace(&mut known.under_way, true)
    }

    fn hash_what_waits(&self) {
        while let Some(Unhashed { hash, bytes, number }) = self.next() {
            let is_it = Hash::of(&bytes) == hash;
            let mut known = self.known();
            // Unless it was settled meanwhile, or read again.
            if known.of.get(&hash) == Some(&Doubt::Unchecked(number)) {
                if is_it {
                    known.of.remove(&hash);
                } else {
                    known.of.insert(hash, Doubt::Refused);
                }
            }
        }
    }

    fn next(&self) -> Option<Unhashed> {
        let mut known = self.known();
        let next = known.waiting.pop();
        if next.is_none() {
            known.under_way = false;
            #[cfg(test)]
            self.at_rest.notify_all();
        }
        next
    }

    /// As if a thread were at them, and never came to them.
    #[cfg(test)]
    pub(super) fn hash_nothing(&self) {
        self.known().under_way = true;
    }

    /// Wait until all that was read is hashed.
    #[cfg(test)]
    pub(super) fn wait(&self) {
        let known = self.known();
        drop(self.at_rest.wait_while(known, |known| known.under_way).expect("no panic"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is hashed says of the item what its bytes are, but nothing of one
    /// that was settled or read again meanwhile; and one thread does them all.
    #[test]
    fn a_doubt_is_settled_by_the_bytes_last_read() {
        let doubts = Doubts::default();
        let (right, wrong): (Arc<[u8]>, Arc<[u8]>) = (Arc::from(*b"right"), Arc::from(*b"wrong"));
        let hash = Hash::of(&right);
        let other = Hash::of(b"another");
        assert!(doubts.is_to_begin(hash, right.clone()));
        assert!(!doubts.is_to_begin(other, wrong.clone()), "a second thread is begun");
        assert!(doubts.is_any(hash) && !doubts.is_refused(hash));
        doubts.hash_what_waits();
        assert!(!doubts.is_any(hash) && doubts.is_refused(other));

        assert!(doubts.is_to_begin(hash, wrong.clone()), "none is begun after the first");
        doubts.settle(hash);
        doubts.hash_what_waits();
        assert!(!doubts.is_any(hash), "bytes from before it was put right refuse it");

        // The last read is hashed first.
        doubts.is_to_begin(hash, wrong);
        doubts.is_to_begin(hash, right);
        doubts.hash_what_waits();
        assert!(!doubts.is_any(hash), "bytes from before it was read again refuse it");
    }
}
