// SPDX-License-Identifier: AGPL-3.0-only

//! What the brush grid offers in the open workspace: which brushes of the
//! palette, under which headings. In Sculpt and Transform the grid on the
//! dock's Brushes and Parts tabs and the palette at the pointer are drawn
//! from it, and the palette at the pointer's height is worked out from
//! it. Paint's palette at the pointer draws the rack and not this grid,
//! but its height is still worked out from this (`popup_height`).

use super::presets::{Place, Preset};
use crate::message::Workspace;

/// The heading of the user's own brushes.
pub(super) const YOURS: &str = "Yours";

/// One heading of the grid and the brushes under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Group {
    pub heading: &'static str,
    /// Their places on the whole palette, which is what a press on a tile
    /// carries: not their places in the group.
    pub places: Vec<usize>,
    /// Whether these are the user's own, which the Library lays out
    /// fewer to a row.
    pub own: bool,
}

/// The groups of the palette offered in `workspace`, in the order they
/// are drawn.
pub(super) fn offered(palette: &[(&Preset, Place)], workspace: Workspace) -> Vec<Group> {
    let came = super::presets::core().len();
    // Transform's are the parts, which are the shapes that add, set down
    // as bodies of their own; Sculpt's are every group, the shapes among
    // them baked in. See `app/workspace.rs`.
    let parts = workspace == Workspace::Transform;
    let mut groups: Vec<Group> = super::presets::groups()
        .filter(|(group, _)| !parts || *group == "Add")
        .map(|(group, places)| Group {
            heading: if group == "Add" && !parts { "Add, baked in" } else { group },
            places: places.collect(),
            own: false,
        })
        .collect();
    // Then the user's own: in Transform those that add, which are parts
    // there as the Add group's are, and no heading at all when none does.
    // Issue 267: they were all left out of Transform, one kept there
    // included.
    let yours: Vec<usize> =
        (came..palette.len()).filter(|at| !parts || palette[*at].0.add.is_some()).collect();
    if !yours.is_empty() {
        groups.push(Group { heading: YOURS, places: yours, own: true });
    }
    groups
}

impl super::Hani {
    /// The groups of the palette offered in the open workspace.
    pub(super) fn offered(&self) -> Vec<Group> {
        offered(&self.studio.presets.palette(), self.desk.now)
    }
}

#[cfg(test)]
mod tests;
