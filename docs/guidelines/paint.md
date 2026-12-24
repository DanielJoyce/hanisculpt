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

**What is live:** colour in layers. A layer is a `PaintField` of four bytes a voxel (`paint/field.rs`), composited by blend mode in `paint/layers.rs`; a finish (metal, chrome, varnish) is a layer's flags or a Varnish layer's code. **What is not:** a filament slot a voxel. That channel went whole in issue 190: a sculpt stores colour and never a slot, and since issue 436 no file that held them is read at all. Nothing reads or writes a slot. What Print uses stays: `palette.rs`, `filaments.conf`, and `printed_slots` for 3MF.

- **Every paint tool answers the same questions**, and today each answers for itself (issue 448): is the layer locked or hidden; what does the mask leave free; what does pressure drive; how are dabs spaced; are the mirrors honoured; is Opacity multiplied in. Only the brush honours symmetry and the pattern; the airbrush, a Fill and a decal pass them by, and those controls are greyed for them (issue 443). A new tool, or a change to one, answers all six, and what it does not take is greyed by `ToolInHand::reads` (`app/takes.rs`), the rule of issue 333.
- **The mask leaves a share free, in proportion:** `mask::free(protection)`, the one rule for a stroke, a spray, a decal, a coat, a drybrush or sponge, and a Fill, whose flood stops where the masked region begins, at half (`mask::masked`), and says so when begun inside it (`Ended::OnTheMask`) (issue 431). What a Fill takes never hangs on the order of its walk (issue 686).
- **Paint is written through the doors of `paint/field.rs`**, which record for undo and mark the bricks: `edit_paint_bricks` for a stroke, a blend, the airbrush and a decal, `edit_paint` and `edit_paint_where` for a box. One stroke, one hold of the airbrush, one Fill, one coat, one dab of a decal: one undo entry each.
- **What paint would add is asked before it is written** against the memory ceiling (`app/ceiling.rs`, issue 557): `Hani::no_room_to_paint` with a `PaintChange`, which `Volume::paint_growth` (`paint/growth.rs`) counts as dense, and not where the mask holds a brick whole; it errs early by a uniform brick already holding what is laid, and a spongechop (`Hani::coat_change`) by up to 25 percent. Growth 0 passes. A layer added, copied or recomposed, a coat, a Fill and a decal's layer ask so; a stroke asks at its press (`no_room_for_a_stroke`) and may pass by one stroke. A new road asks too.
- **The walk over the paintable voxels of a brick** (the paintable test, a normal by central difference, facing) is written in `paint/spray.rs`, in `dab_takes` of `paint/decal.rs` and in `surface_at` of `paint/coats.rs`. Use one of them, not a fourth (issue 449). `paint/smooth.rs` walks to read a mean.
- **Which side of the model a stamp is on** is `paint/facing.rs` (issue 648): `takes` for what is laid, none if turned away from `Stamp::surface` (`on_its_side`: the footprint, never the lean); `speaks` for what is read.
- **A crease is what the composite says it is:** rolling-ball occlusion, `crease_of` in `paint/occlusion.rs`. One other measure exists, a one-cell `crease_from` in `paint/layers.rs`, and is to go (issue 449).
- **A finish code is a category.** What a pigment lays is `Lays` (`paint/stroke.rs`): a colour, or a `Finish`, and a finish never goes through the arithmetic of colour. Laid over another finish, the coverage is laid as a colour's is and the voxel keeps the finish with the larger share of it, so a soft edge never reads as a third (issue 434). A Varnish voxel's code is read with `Finish::held` and written with `Finish::coat` (`paint.rs`), and a Fill of a finish takes another finish to be alike, however faint, only at the most tolerance (`alike` in `paint/fill.rs`). Over a whole coat of another finish a pass of under half a coat leaves the old finish, so a finish does not build up under the airbrush (issue 509).
- **Smooth in Paint blends paint, never the shape** (issue 575): `paint/smooth.rs` takes the active layer under a stamp toward its mean, masked paint neither read nor written. Shift means it under any touch, so a stroke asks `Hani::stroke_touch`, not `touch.kind`.
- **A preview asks the function the stroke asks:** `drybrush_would_catch` and `sponge_would_catch` in `paint/catch.rs`. Where the two part is issue 261.
- **In the application** the weight and the finish of what is laid come from `Hani::pigment` (`app/coats.rs`); a brush's size under pressure from `studio.sized`; spacing from `stroke_spacing`.
- **`docs/PAINT-RACK.md` and `docs/help/paints.md` say what paint does** and are kept true in the same pull request.
