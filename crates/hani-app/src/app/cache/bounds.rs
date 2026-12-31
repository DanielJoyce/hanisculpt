// SPDX-License-Identifier: AGPL-3.0-only

//! The bounds of the caches that are counted in hundreds of megabytes, in one
//! place, for the desktop and for a browser.
//!
//! A page has 4 GiB for everything it holds, and its memory grows and never
//! shrinks: what a cache let go is there for the page's own use again, and is
//! never the machine's. So the three come to less there: 408 MiB, a tenth of
//! the page, where the desktop's come to 1,216 MiB (arithmetic). None is
//! taken before there is something to keep, and what is in hand is held by the
//! hand whatever the bound.

use crate::app::in_browser::BROWSER;

const MIB: usize = 1 << 20;

/// The most each cache keeps, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) struct Bounds {
    /// The models made ready, in bytes of field (`app/models.rs`).
    pub(in crate::app) models: usize,
    /// The shapes of maps, every size of each (`app/maps.rs`).
    pub(in crate::app) shapes: usize,
    /// The brush pictures read (`app/brush_pictures.rs`).
    pub(in crate::app) pictures: usize,
}

/// Those of this build.
pub(in crate::app) const HERE: Bounds = Bounds::of(BROWSER);

impl Bounds {
    /// Those of the browser build, or of the desktop's.
    pub(in crate::app) const fn of(browser: bool) -> Self {
        if browser {
            Self {
                // A figure 75 mm tall at 0.1 mm is 130 MB kept as a project
                // (`docs/LIBRARY.md`), and one from a mesh 19 MB for the drag
                // and 114 MB set down: any one of them, and its drag.
                models: 256 * MIB,
                // A map that leans three half-widths past its square is
                // 115 MB. The largest there is, 330 MB, is held by the hand
                // and not kept.
                shapes: 128 * MIB,
                // 24 of the largest, at 1 MiB each.
                pictures: 24 * MIB,
            }
        } else {
            Self {
                // A few such figures.
                models: 768 * MIB,
                // The three that come with the application are 35 MB together:
                // any one map with them, the largest too, and two of the
                // largest by turns are each made again.
                shapes: 384 * MIB,
                // 64 of the largest, 512 heights a side at 4 bytes each.
                pictures: 64 * MIB,
            }
        }
    }
}
