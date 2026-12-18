// SPDX-License-Identifier: AGPL-3.0-only

//! The tests of the brush kinds (`brush/kind.rs`).

use super::*;

#[test]
fn smooth_and_flatten_declare_themselves_non_directional() {
    assert!(!BrushKind::Smooth.is_directional());
    assert!(!BrushKind::Flatten.is_directional());
    assert!(BrushKind::Draw.is_directional());
}
