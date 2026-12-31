---
title: paint
paths:
  - crates/hani-core/src/paint.rs
  - crates/hani-core/src/paint/
  - crates/hani-core/src/result_paint.rs
  - crates/hani-app/src/app/painting.rs
  - crates/hani-app/src/app/paints.rs
  - crates/hani-app/src/app/coats.rs
  - crates/hani-app/src/app/airbrush.rs
  - crates/hani-app/src/app/decal.rs
  - crates/hani-app/src/app/layers.rs
  - crates/hani-app/src/app/paint_carry.rs
  - crates/hani-app/src/app/paint_preview.rs
  - crates/hani-app/src/app/colour_field.rs
---
# Paint

**What is live:** colour in layers. A layer is a `PaintField` of four bytes a voxel (`paint/field.rs`), composited by blend mode in `paint/layers.rs`, where an edit changed it (under a sculpt stroke, films only where a mesh reads: `lines_read`); a finish (metal, chrome, varnish) is a layer's flags or a Varnish layer's code. **What is not:** a filament slot a voxel (gone, issue 190). What Print uses stays: `palette.rs`, `filaments.conf`, and `printed_slots` for 3MF.

- **Every paint tool answers the same questions** (448): is the layer locked or hidden (`why_no_paint`); what does the mask leave free; what does pressure drive; how are dabs spaced; are the mirrors honoured; is Opacity multiplied in. All weigh by Opacity, but for a varnish; all but a Fill are mirrored; the brush alone takes the pattern. A new tool answers all six, and what it does not take is greyed by `ToolInHand::reads` (`app/takes.rs`) (333).
- **A lone layer:** `Layers::is_plain` asks if its paint is what is seen; `is_implicit`, by every field, if it may be dropped or not filed (708).
- **The mask leaves a share free, in proportion:** `mask::free(protection)`, one rule for a stroke, a spray, a decal, a coat, a drybrush or sponge, and a Fill, whose flood stops where the masked region begins, at half (`mask::masked`), and says so when begun inside it (`Ended::OnTheMask`) (431). A Fill is the same in any order of its walk (686).
- **Paint is written through the doors of `paint/field.rs`**, which record for undo and mark the bricks: `edit_paint_bricks` for a stroke, a blend, the airbrush and a decal, `edit_paint` and `edit_paint_where` for a box. One gesture, one undo entry. A change of layers ends a stroke (684).
- **What paint would add is asked before it is written** against the memory ceiling (`app/ceiling.rs`, issue 557): `Hani::no_room_to_paint` with a `PaintChange`, which `Volume::paint_growth` (`paint/growth.rs`) counts as dense, and not where the mask holds a brick whole; it errs early, a spongechop (`Hani::coat_change`) by up to 25 percent. Growth 0 passes. A layer added, copied or recomposed, a coat, a Fill and a decal's layer ask so; a stroke asks at its press (`no_room_for_a_stroke`) and may pass by one stroke. What a stack is put together into, its relief too, is `most_composed` (`tests/what_composing_takes.rs`); a flatten is never more.
- **The walk over the paintable voxels of a brick** is `each_paintable` (`paint/field.rs`), which gives the field's `Slope` with each. `edit_paint_by_slope` walks as it lays.
- **A stamp's side** is `behind::takes` (`brush/behind.rs`): the way it faces (`brush/facing.rs`, no lean), and what is behind. `speaks` for reads.
- **A crease is what the composite says it is:** rolling-ball occlusion, `crease_of` in `paint/occlusion.rs`. It is flooded a part at a time, to the bit as in one (`paint/far_field.rs`). A spongechop reads it too. What is drawn and stops a Fill is `signals.rs`, by `crease_gain`.
- **A finish code is a category.** A `Pigment` is a colour and a `Finish`, and the layer decides which is laid (`LayerMeta::holds`): a painted layer keeps what it holds (`LayerMeta::blends`). A voxel holds one finish, never a mix (434), and what has gathered of a second until that takes over (509): `paint/varnish.rs` alone reads and writes those bytes; any others are no finish. A Fill of a finish takes another finish to be alike, however faint, only at the most tolerance (`alike` in `paint/fill.rs`).
- **A body merged or baked into another keeps its look** (`paint/joined.rs`, issue 243): put together as a flatten is, each kind on a layer of its own. A decal's layers: `LayerMeta::decal` (355).
- **Smooth in Paint blends paint, never the shape** (575): `paint/smooth.rs` takes the active layer under a stamp toward its mean, masked paint neither read nor written. Shift means it under any touch, so a stroke asks `Hani::stroke_touch`, not `catch.kind`.
- **A preview asks what the stroke asks:** `drybrush_would_catch` and `sponge_would_catch` in `paint/catch.rs`, with the twins, by `Pigment::changes`. A twin asks as the stamp (`paint/mirror.rs`): the side pressed decides.
- **In the application** the weight and the finish of what is laid come from `Hani::pigment` (`app/coats.rs`), and with the size under pressure and the mirrors from `Hani::paint_hand` (`app/paint_hand.rs`). Spacing is `Brush::spacing`: Paint has no dabs.
- **`docs/PAINT-RACK.md` and `docs/help/paints.md` say what paint does**, kept true with it.
