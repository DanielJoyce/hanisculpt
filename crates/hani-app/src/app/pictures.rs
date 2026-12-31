// SPDX-License-Identifier: AGPL-3.0-only

//! The pictures the panels show, kept so that a view does not make them again:
//! brushes on their tiles (`app/swatch.rs`), the models of an insert brush
//! (`app/insert_brushes.rs`) and paints (`app/paint_preview.rs`). Issue 460.
//!
//! Each is a [`Cache`](super::cache::Cache) with a bound of its own, and all
//! are told where a view begins, so that a panel of more pictures than a bound
//! holds keeps what it shows.

use super::insert_brushes::ModelPictures;
use super::paint_preview::PaintPictures;
use super::swatch::Tiles;

/// See the module documentation.
#[derive(Default)]
pub(super) struct Pictures {
    pub(super) tiles: Tiles,
    pub(super) models: ModelPictures,
    pub(super) paints: PaintPictures,
}

impl Pictures {
    /// A view begins: what it shows, and what the one before it showed, stays.
    pub(super) fn begin_view(&self) {
        self.tiles.0.begin_view();
        self.models.0.begin_view();
        self.paints.begin_view();
    }

    /// Let go every picture that a map, a model or a picture of the library is
    /// in: the library is read again, and a name may find another. One left
    /// without its model for good is drawn again with it so.
    pub(super) fn forget_the_library(&self) {
        self.tiles.0.clear();
        self.models.0.clear();
    }
}
