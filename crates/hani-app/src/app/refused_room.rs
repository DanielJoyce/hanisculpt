// SPDX-License-Identifier: AGPL-3.0-only

//! What the status line says of a body, a mask or a split that there is no
//! room for, or nothing to split by.
//!
//! The engine refuses with numbers and has no words for them
//! (`docs/guidelines/core.md`); these are the words, after what the caller
//! says was not done (issue 463). A stroke's and a paint's are `ceiling.rs`.

use hani_core::{MaskPastCeiling, NoRoom, NotSplit, Shortfall};

use super::gigabytes::Gigabytes;

/// What a body needs and what is left: for a copy, which can be no other
/// size.
pub(super) fn copy(short: &Shortfall) -> String {
    match *short {
        Shortfall::Memory { needs, left, ceiling } => format!(
            "it needs about {} of memory and the document has {} left of a {:.0} ceiling",
            Gigabytes(needs),
            Gigabytes(left),
            Gigabytes(ceiling),
        ),
        Shortfall::Vertices { needs, left } => format!(
            "it needs about {:.1}M vertices and the mesh pool has {:.1}M left",
            needs / 1.0e6,
            left / 1.0e6,
        ),
    }
}

/// Of a body that could be asked for smaller.
pub(super) fn body(why: &NoRoom) -> String {
    format!("{}. {:.0}% of that size would fit", copy(&why.short), why.workable * 100.0)
}

pub(super) fn mask(why: &MaskPastCeiling) -> String {
    format!(
        "it needs about {} of memory against a {:.0} ceiling. {:.3} mm is the finest voxel that \
         fits",
        Gigabytes::rounded_up(why.bytes),
        Gigabytes(why.ceiling),
        why.coarser_mm,
    )
}

/// Of the body called `name`.
pub(super) fn split(why: &NotSplit, name: &str) -> String {
    let no_row = |held: usize, most: usize, what: &str| {
        format!(
            "this document holds {held} of its {most} {what}, and a split holds the source row \
             while it builds the parts, so it needs two free rows before it can make even two \
             bodies. Delete or merge a row first"
        )
    };
    match why {
        NotSplit::NoMask => format!("{name} carries no mask to split along"),
        NotSplit::AllMasked => {
            format!("the mask covers all of {name}, so there is nothing on the other side of it")
        }
        NotSplit::NoBodiesLeft { held, most } => no_row(*held, *most, "bodies"),
        NotSplit::NoRowsLeft { held, most } => no_row(*held, *most, "rows"),
        NotSplit::TooBig { short, coarser_mm } => {
            let first = coarser_mm.map_or_else(String::new, |mm| {
                format!(", so resampling to about {mm:.3} mm first is what would fit")
            });
            format!(
                "{}. A split holds the original and the parts at the same time{first}",
                copy(short)
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const SHORT: Shortfall =
        Shortfall::Memory { needs: 4.0 * GB, left: 2.0 * GB, ceiling: 6.0 * GB };

    /// Every refusal for room, and of a split, as a person reads it. A copy
    /// is offered no size: it can have none but its own.
    #[test]
    fn what_there_is_no_room_for_says_why() {
        let too_big = |coarser_mm| split(&NotSplit::TooBig { short: SHORT, coarser_mm }, "Head");
        for (words, wanted) in [
            (
                copy(&SHORT),
                "it needs about 4.0 GB of memory and the document has 2.0 GB left of a 6 GB \
                 ceiling",
            ),
            (
                copy(&Shortfall::Vertices { needs: 8.0e6, left: 2.0e6 }),
                "it needs about 8.0M vertices and the mesh pool has 2.0M left",
            ),
            (
                body(&NoRoom { short: SHORT, workable: 0.6859 }),
                "it needs about 4.0 GB of memory and the document has 2.0 GB left of a 6 GB \
                 ceiling. 69% of that size would fit",
            ),
            (
                mask(&MaskPastCeiling {
                    bytes: 6.0 * GB + 1.0,
                    ceiling: 6.0 * GB,
                    coarser_mm: 0.0582,
                }),
                "it needs about 6.1 GB of memory against a 6 GB ceiling. 0.058 mm is the finest \
                 voxel that fits",
            ),
            (split(&NotSplit::NoMask, "Head"), "Head carries no mask to split along"),
            (
                split(&NotSplit::AllMasked, "Head"),
                "the mask covers all of Head, so there is nothing on the other side of it",
            ),
            (
                split(&NotSplit::NoBodiesLeft { held: 63, most: 64 }, "Head"),
                "this document holds 63 of its 64 bodies, and a split holds the source row while \
                 it builds the parts, so it needs two free rows before it can make even two \
                 bodies. Delete or merge a row first",
            ),
            (
                split(&NotSplit::NoRowsLeft { held: 127, most: 128 }, "Head"),
                "this document holds 127 of its 128 rows, and a split holds the source row while \
                 it builds the parts, so it needs two free rows before it can make even two \
                 bodies. Delete or merge a row first",
            ),
            (
                too_big(Some(0.1165)),
                "it needs about 4.0 GB of memory and the document has 2.0 GB left of a 6 GB \
                 ceiling. A split holds the original and the parts at the same time, so \
                 resampling to about 0.117 mm first is what would fit",
            ),
            (
                too_big(None),
                "it needs about 4.0 GB of memory and the document has 2.0 GB left of a 6 GB \
                 ceiling. A split holds the original and the parts at the same time",
            ),
        ] {
            assert_eq!(words, wanted);
        }
    }
}
