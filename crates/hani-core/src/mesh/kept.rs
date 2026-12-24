// SPDX-License-Identifier: AGPL-3.0-only

//! The working memory of the mesher, kept by each thread from one remesh to
//! the next.
//!
//! A remesh over the cores was given its scratch by rayon's `for_each_init`,
//! which makes one for every piece the work is split into and not one for
//! every worker. So a remesh of some tens of bricks made tens of scratches,
//! each with an apron to clear and six vectors to grow from nothing.

use std::cell::Cell;
use std::ops::{Deref, DerefMut};

use super::MeshScratch;

thread_local! {
    static KEPT: Cell<Option<Box<MeshScratch>>> = const { Cell::new(None) };
}

/// This thread's [`MeshScratch`], given back when it is dropped.
///
/// Taken and given back, and not borrowed in place: a worker that waits
/// inside one piece of work may be given another, which then finds nothing
/// kept and makes its own.
pub(crate) struct KeptScratch(Option<Box<MeshScratch>>);

impl KeptScratch {
    pub(crate) fn take() -> Self {
        Self(Some(KEPT.take().unwrap_or_default()))
    }
}

impl Deref for KeptScratch {
    type Target = MeshScratch;

    fn deref(&self) -> &MeshScratch {
        self.0.as_ref().expect("held until it is dropped")
    }
}

impl DerefMut for KeptScratch {
    fn deref_mut(&mut self) -> &mut MeshScratch {
        self.0.as_mut().expect("held until it is dropped")
    }
}

impl Drop for KeptScratch {
    fn drop(&mut self) {
        // A thread that is ending has nowhere to keep it.
        let _ = KEPT.try_with(|kept| kept.set(self.0.take()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The second remesh of a thread has the memory of the first, and one
    /// begun inside another has memory of its own.
    #[test]
    fn a_thread_keeps_its_scratch_and_never_shares_it() {
        let place = |scratch: &MeshScratch| scratch.apron().samples().as_ptr();
        let first = KeptScratch::take();
        let was = place(&first);
        let inside = KeptScratch::take();
        assert_ne!(place(&inside), was, "two remeshes at once in one scratch");
        drop(inside);
        drop(first);
        // Asked of what is kept: a new one may be given the same place.
        let kept = KEPT.take().expect("nothing was kept");
        assert_eq!(place(&kept), was, "the scratch was not kept");
    }
}
