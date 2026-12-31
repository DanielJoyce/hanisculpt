// SPDX-License-Identifier: AGPL-3.0-only

//! What a drybrush would catch, drawn under the brush before a stroke.
//!
//! Asked for by the maintainer on 2026-11-25: "dry brushes need to show how
//! high you are above a surface so you can see what parts you are gonna
//! hit." A drybrush here is not held at a height: it catches what stands
//! up into it by as much as its *Catch* says, from the sharpest edges at
//! the least to every raised form at the most. So what is shown is the
//! answer itself: while the pointer is over the model with the Drybrush
//! touch and no button down, each point of the surface under the ring that
//! a stroke would leave paint on is tinted, the more it would take the
//! stronger, asked as a stroke asks it
//! ([`hani_core::Volume::drybrush_would_catch`]). Moving *Catch* moves
//! what is tinted.
//!
//! The Sponge is shown the same way (asked for in the same request, and
//! done on 2026-11-28): each point under the ring is tinted by the share
//! of it the sponge would cover ([`hani_core::Volume::sponge_would_catch`]),
//! so edges, recesses and faces from the light read before a dab. Where
//! each speck falls is drawn afresh each stroke, so the share is shown and
//! not the specks; and a drybrush's bristles are shown on average likewise.
//!
//! What is tinted is what the dab would change (issue 261): over paint, what
//! it would add to it, and under an eraser or an inverted stroke, in
//! [`TAKEN`], what it would take off. A layer that refuses paint is not
//! tinted, and each of a symmetry's twins is.

use hani_core::paint::catch::CatchScratch;
use hani_core::paint::stroke::Mode;

use super::Hani;
use super::takes::ToolInHand;
use crate::app::PaintTouch;

/// The tint: the brush ring's own orange, so that it reads over any paint.
const TINT: [f32; 3] = [1.0, 0.45, 0.1];

/// The tint of what an eraser would take off: a blue, across from [`TINT`],
/// so that the two are not taken for each other.
const TAKEN: [f32; 3] = [0.2, 0.6, 1.0];

/// How opaque the tint is where a dab leaves its whole touch, so that the
/// surface reads through. Less paint is tinted by its square root: what a
/// dab leaves fades with the brush's falloff to nothing at the ring, and
/// the root keeps a little paint from vanishing while still fading to
/// nothing there. Until the third review of pull request 248 each touch
/// had a ramp with a floor (0.25 for the drybrush, 0.05 for the sponge)
/// over a share that left the falloff out; with the falloff in, a floor
/// tints the ring's rim where a dab leaves next to nothing.
const MOST: f32 = 0.85;

/// The scratch the question is asked in, kept from one move to the next.
#[derive(Debug, Default)]
pub(super) struct DryPreview {
    scratch: CatchScratch,
}

impl Hani {
    /// Whether the catch is to be shown: a stroke of the paint brush is
    /// what a press would make, with the Drybrush or the Sponge touch, over
    /// the model, with no stroke under way. Not with another tool over the
    /// paint brush, the mask's among them (issue 585), and not under Shift,
    /// which blends paint in Paint and smooths the shape in Sculpt. Nor on a
    /// layer that refuses paint, nor with the eyedropper armed, when a press
    /// takes a colour.
    pub(super) fn shows_the_catch(&self) -> bool {
        matches!(self.tool_in_hand(), ToolInHand::PaintStroke { .. })
            && self.effective_brush().kind == hani_core::BrushKind::Paint
            && matches!(self.stroke_touch(), PaintTouch::Drybrush | PaintTouch::Sponge)
            && self.drag.is_none()
            && self.hover.is_some()
            && self.why_no_paint().is_none()
    }

    /// The part of the drawn surface under the ring the drybrush or the
    /// sponge would catch, and how much: what the preview draws, and
    /// nothing where it is not shown. What one dab at the pointer would
    /// lay, set down as a press there sets down the first stamp of a
    /// stroke (`Hani::paint_to`): the brush in hand as hard as the pen is
    /// pressed, or fully for a mouse and for a pen that hovers, square to the
    /// surface but for the pen's lean, with the paint a press now would lay
    /// and the symmetry.
    pub(super) fn catch_points(&mut self) -> hani_core::paint::catch::CatchMesh {
        if !self.shows_the_catch() {
            self.dry_preview.scratch.rest();
            return Default::default();
        }
        let Some(centre) = self.hover else {
            return Default::default();
        };
        let pressed = self.pen_pressure();
        let pressure = if pressed > 0.0 { pressed } else { 1.0 };
        let normal = self.doc.active_volume().gradient_world(centre);
        let direction = self.stroke_direction();
        let super::paint_hand::PaintHand { brush, pigment, symmetry } =
            self.paint_hand(direction, pressure);
        let stamp = hani_core::Stamp::new(centre, normal, direction)
            .leaned(self.pen_lean())
            .with_pressure(pressure);
        let dab = hani_core::paint::catch::Dab {
            brush,
            stamp,
            pigment,
            symmetry,
            centre: super::MIRROR_CENTRE,
        };
        let (kind, dry, sponge) = (self.catch.kind, self.catch.dry, self.catch.sponge);
        let Hani { doc, dry_preview, .. } = self;
        let volume = doc.active_volume();
        let scratch = &mut dry_preview.scratch;
        if kind == PaintTouch::Sponge {
            volume.sponge_would_catch(&dab, sponge, scratch)
        } else {
            volume.drybrush_would_catch(&dab, dry, scratch)
        }
    }

    /// Tint what the drybrush or the sponge would catch under the ring:
    /// the mesher's own triangles, each corner tinted by what a stroke
    /// would lay there.
    ///
    /// Issue 240. Until 2026-11-30 this drew a square a voxel across at a
    /// point of the surface for each voxel of a layer, turned its own way
    /// and lifted 0.6 of a voxel off it. Seen on a screen by the lead, on
    /// the untouched ball the squares overlapped in zigzag rows and left
    /// gaps between the rows, and on the horns set down on it they stood
    /// off the surface like scales: squares at points of a tilted surface
    /// cannot tile it. The mesher's quads tile what is drawn exactly, so
    /// these lie on it, kept in front of it by the depth bias of the
    /// overlay's pipeline for triangles on the surface
    /// (`OverlayBatch::on_surface`) and not by a lift.
    pub(super) fn add_catch_preview(&mut self, batch: &mut hani_gpu::OverlayBatch) {
        let caught = self.catch_points();
        if caught.is_empty() {
            return;
        }
        let taken = self.pigment(self.stroke_direction()).mode == Mode::Erase;
        let [r, g, b] = if taken { TAKEN } else { TINT };
        let colour = |amount: f32| [r, g, b, MOST * amount.clamp(0.0, 1.0).sqrt()];
        batch.on_surface.reserve(caught.triangles.len() * 3);
        for triangle in &caught.triangles {
            for index in triangle {
                let index = *index as usize;
                batch.on_surface.push(hani_gpu::OverlayVertex::new(
                    caught.points[index],
                    colour(caught.amounts[index]),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        BrushMessage, LayersMessage, PaintMode, PaintTouchMessage, PaintingMessage, Rail,
        TouchSetting, Workspace, WorkspaceMessage,
    };
    use crate::message::Message;
    use glam::Vec3;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// Over the model with the Drybrush, something is tinted only when the
    /// brush can catch anything there, and more catch tints no less; with
    /// another touch nothing is.
    #[test]
    fn the_drybrush_shows_what_it_would_catch() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Drybrush)));
        // A box for a body, and the pointer on one of its edges: a smooth
        // ball stands up nowhere, and a drybrush rightly catches nothing on
        // it.
        let voxel = app.doc.voxel_size();
        let half = 8.0;
        let mut body = hani_core::Volume::new(voxel);
        let reach = Vec3::splat(half + 3.0);
        body.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(half);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        crate::app::test_support::with_field(&mut app, body);
        app.hover = Some(Vec3::new(half, half, 0.0));
        let shown = |app: &mut Hani| {
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_catch_preview(&mut batch);
            batch.on_surface.len()
        };
        let mut last = 0;
        for catch in [0.2, 0.6, 1.0] {
            update(
                &mut app,
                Message::PaintTouch(PaintTouchMessage::Changed(TouchSetting::DryCatch(catch))),
            );
            let now = shown(&mut app);
            assert!(now >= last, "catch {catch} tinted {now}, less than {last}");
            last = now;
        }
        assert!(last > 0, "a drybrush at full catch tints nothing on a ball");
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Loaded)));
        assert_eq!(shown(&mut app), 0);
        app.hover = Some(Vec3::new(0.0, half, 0.0));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Drybrush)));
        update(
            &mut app,
            Message::PaintTouch(PaintTouchMessage::Changed(TouchSetting::DryCatch(0.4))),
        );
        assert_eq!(shown(&mut app), 0, "the middle of a face was tinted");
    }

    /// What a stamp keeps for the next is let go when there is none to come:
    /// at the end of a stroke, and when the preview is not shown (issue 839).
    #[test]
    fn nothing_is_kept_for_a_stamp_that_does_not_come() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Drybrush)));
        // A sheet with its edges and its back under the brush: what is behind it is
        // asked, and there is an edge to catch.
        let voxel = app.doc.voxel_size();
        let half = Vec3::new(2.0, 2.0, voxel * 2.0);
        app.brush.radius = 4.0;
        let mut body = hani_core::Volume::new(voxel);
        let reach = half + Vec3::splat(3.0);
        body.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - half;
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        crate::app::test_support::with_field(&mut app, body);
        app.hover = Some(Vec3::new(half.x * 0.5, 0.0, half.z));
        let previewed = |app: &mut Hani| {
            app.add_catch_preview(&mut hani_gpu::OverlayBatch::default());
            app.dry_preview.scratch.held()
        };
        assert!(previewed(&mut app) > 0, "the fixture: the preview keeps nothing");
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Loaded)));
        assert_eq!(previewed(&mut app), 0, "kept, with no preview shown");

        use crate::message::{PointerButton, PointerEvent};
        let size = iced::Vector::new(800.0, 600.0);
        let at = |along: f32| iced::Vector::new(400.0 + along, 300.0);
        let button = PointerButton::Left;
        let press = PointerEvent::Pressed { button, position: at(0.0), size };
        update(&mut app, Message::Pointer(press));
        update(&mut app, Message::Pointer(PointerEvent::Moved { position: at(20.0), size }));
        assert!(app.painting.stroke.held() > 0, "the fixture: the stroke keeps nothing");
        update(&mut app, Message::Pointer(PointerEvent::Released { button }));
        assert_eq!(app.painting.stroke.held(), 0, "kept, with the stroke at its end");
    }

    /// With the Sponge, the ring is tinted wherever the sponge would lay
    /// anything, and a sponge that wants the light wholly tints nothing on
    /// the face of a box turned from it.
    #[test]
    fn the_sponge_shows_what_it_would_catch() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Sponge)));
        let voxel = app.doc.voxel_size();
        let half = 8.0;
        let mut body = hani_core::Volume::new(voxel);
        let reach = Vec3::splat(half + 3.0);
        body.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(half);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        crate::app::test_support::with_field(&mut app, body);
        let shown = |app: &mut Hani| {
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_catch_preview(&mut batch);
            batch.on_surface.len()
        };
        // The light is overhead, up the Y axis, unless a zenithal says
        // otherwise: the top face is lit and the bottom is not.
        let light = app.catch.sponge.light;
        app.hover = Some(light * half);
        assert!(shown(&mut app) > 0, "the lit face showed nothing");
        update(
            &mut app,
            Message::PaintTouch(PaintTouchMessage::Changed(TouchSetting::SpongeLight(1.0))),
        );
        app.hover = Some(-light * half);
        assert_eq!(shown(&mut app), 0, "the face from the light was tinted");
        app.hover = Some(light * half);
        assert!(shown(&mut app) > 0, "the lit face showed nothing wanting the light");
    }

    /// Under a pen that leans the preview is what a press there then lays,
    /// which reaches further the way it leans than an upright one does.
    #[test]
    fn a_leaning_pen_is_shown_what_it_would_lay() {
        use super::super::test_support::{press, release, with_ball};
        let mut app = with_ball(10.0);
        app.viewport_size = glam::Vec2::new(800.0, 600.0);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Sponge)));
        // No specks: what is shown is then what is laid, and not its mean.
        app.catch.sponge = hani_core::paint::catch::Sponge {
            foam: hani_core::paint::catch::Foam::Smooth,
            density: 1.0,
            ..hani_core::paint::catch::Sponge::PLAIN
        };
        app.brush.radius = 4.0;
        let pen = crate::tablet::PenState {
            in_proximity: true,
            pressure: 1.0,
            eraser: false,
            tilt: glam::Vec2::new(0.9, 0.0),
        };
        app.tablet.simulate(pen);
        assert!(app.pen_lean().length() > 0.5, "the pen does not lean");
        let at = super::super::test_support::centre_of_viewport();
        app.hover = app.surface_under(glam::Vec2::new(at.x, at.y));
        let shown = app.catch_points();
        assert!(shown.points.len() > 200, "{} points shown", shown.points.len());
        press(&mut app, at);
        release(&mut app);
        // The paint the mesh is drawn with at the same vertices.
        let volume = app.doc.active_volume();
        let bricks: Vec<_> = volume.brick_coords().collect();
        let mut meshes = vec![hani_core::BrickMesh::default(); bricks.len()];
        volume.mesh_bricks(&bricks, &mut meshes);
        let laid: std::collections::HashMap<[u32; 3], f32> = meshes
            .iter()
            .flat_map(|mesh| mesh.vertices.iter().zip(&mesh.paint))
            .map(|(vertex, rgba)| (vertex.position.map(f32::to_bits), f32::from(rgba[3]) / 255.0))
            .collect();
        for (point, amount) in shown.points.iter().zip(&shown.amounts) {
            let laid = laid[&point.to_array().map(f32::to_bits)];
            assert!((laid - amount).abs() < 0.01, "{amount} shown at {point}, {laid} laid");
        }
    }

    /// A press of the pen is shown as hard as it is, and on the other side of
    /// a mirror as well; what is painted already is shown as nothing to paint
    /// and, to an eraser or under Ctrl, as what it takes off, in its own tint;
    /// and a layer that is locked or hidden shows nothing, nor does an armed
    /// eyedropper.
    #[test]
    fn the_catch_shows_what_a_press_would_change() {
        use super::super::test_support::with_ball;
        let mut app = with_ball(10.0);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Sponge)));
        app.catch.sponge = hani_core::paint::catch::Sponge {
            foam: hani_core::paint::catch::Foam::Smooth,
            density: 1.0,
            ..hani_core::paint::catch::Sponge::PLAIN
        };
        app.brush.radius = 2.0;
        app.hover = Some(Vec3::new(6.0, 8.0, 0.0));
        let most = |app: &mut Hani| {
            app.catch_points().amounts.iter().fold(0.0_f32, |most, amount| most.max(*amount))
        };
        let tint = |app: &mut Hani| {
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_catch_preview(&mut batch);
            batch.on_surface.first().map(|vertex| {
                let [r, g, b, _] = vertex.colour;
                [r, g, b]
            })
        };
        let full = most(&mut app);
        assert!(full > 0.95, "{full} shown of a whole coat");
        let pen = |pressure| crate::tablet::PenState {
            in_proximity: true,
            pressure,
            eraser: false,
            tilt: glam::Vec2::ZERO,
        };
        app.pressure_curve = 1.0;
        app.tablet.simulate(pen(0.0));
        assert_eq!(most(&mut app), full, "a pen that hovers");
        app.tablet.simulate(pen(0.4));
        let light = most(&mut app);
        assert!((light - full * 0.4).abs() < 0.02, "{light} shown of a light touch");
        app.tablet.simulate(pen(0.0));

        let sides = |app: &mut Hani| {
            let shown = app.catch_points().points;
            let near = shown.iter().filter(|at| at.x > 0.0).count();
            (near, shown.len() - near)
        };
        let (near, far) = sides(&mut app);
        assert!(near > 100 && far == 0, "{near} and {far} with no mirror");
        let mirrored = app.symmetry_settings().with_axis(hani_core::MirrorAxis::X, true);
        app.set_symmetry(mirrored);
        let (near, far) = sides(&mut app);
        assert!(near > 100 && far > 100, "{near} and {far} with a mirror");

        assert_eq!(tint(&mut app), Some(TINT));
        let [r, g, b] = app.painting.colour;
        let all = glam::IVec3::splat(80);
        app.doc.active_volume_mut().edit_paint(-all, all, |_, _, _, _| [r, g, b, 255]);
        assert_eq!(tint(&mut app), None, "its own colour was shown to be laid again");
        for (control, shown) in [(true, Some(TAKEN)), (false, None)] {
            let held =
                crate::message::PointerEvent::Modifiers { shift: false, control, alt: false };
            update(&mut app, Message::Pointer(held));
            assert_eq!(tint(&mut app), shown, "Ctrl {control}, over its own colour");
        }
        update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Erase)));
        assert_eq!(tint(&mut app), Some(TAKEN));
        for armed in [true, false] {
            update(&mut app, Message::Painting(PaintingMessage::PickArmed));
            assert_eq!(tint(&mut app).is_none(), armed, "with the eyedropper armed: {armed}");
        }
        for message in [LayersMessage::Locked(0), LayersMessage::Shown(0)] {
            update(&mut app, Message::Layers(message.clone()));
            assert_eq!(tint(&mut app), None, "shown on a layer after {message:?}");
            update(&mut app, Message::Layers(message));
            assert_eq!(tint(&mut app), Some(TAKEN));
        }
    }

    /// The catch is drawn only where a press would lay a stroke of the
    /// drybrush or the sponge: with the paint brush lit on the rail, in
    /// Paint or taken up in Sculpt, and Shift not held, which in Paint
    /// blends in its place and in Sculpt smooths. Over every other tool of
    /// every workspace, with the paint brush under it or not, it is not
    /// (issue 585).
    ///
    /// On `main` it failed at Paint with the mask up (Shift held or not),
    /// the maintainer's own case, at Paint with Measure, and at Transform
    /// and Print with the paint brush's button pressed, where Transform and
    /// Look are lit: each drew the catch, which asked only the brush's
    /// kind.
    #[test]
    fn the_catch_is_shown_only_where_a_press_would_paint() {
        use super::super::test_support::app;
        use crate::message::PointerEvent;
        let mut wrong = Vec::new();
        for workspace in Workspace::ALL {
            for rail in Rail::ALL {
                for touch in [PaintTouch::Drybrush, PaintTouch::Sponge, PaintTouch::Loaded] {
                    let mut app = app();
                    update(
                        &mut app,
                        Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)),
                    );
                    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
                    update(&mut app, Message::RailChosen(rail));
                    app.hover = Some(Vec3::ZERO);
                    for shift in [false, true] {
                        let modifiers =
                            PointerEvent::Modifiers { shift, control: false, alt: false };
                        update(&mut app, Message::Pointer(modifiers));
                        let paints = app.rail_lit() == Rail::Paint
                            && matches!(touch, PaintTouch::Drybrush | PaintTouch::Sponge)
                            && !shift;
                        if app.shows_the_catch() != paints {
                            wrong.push(format!(
                                "{workspace:?}, {rail:?} pressed, {:?} lit, {touch:?}, Shift \
                                 {shift}: the catch {}",
                                app.rail_lit(),
                                if paints { "not shown" } else { "shown" },
                            ));
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// What showing the catch costs a pointer move, on the edge of a box,
    /// at brush sizes from small to large. A measurement, run by hand:
    /// `cargo test --release -p hani-app -- --ignored what_the_catch_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn what_the_catch_costs() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Drybrush)));
        let voxel = app.doc.voxel_size();
        let half = 12.0;
        let mut body = hani_core::Volume::new(voxel);
        let reach = Vec3::splat(half + 3.0);
        body.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(half);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        crate::app::test_support::with_field(&mut app, body);
        app.hover = Some(Vec3::new(half, half, 0.0));
        let off = app.symmetry_settings().with_axis(hani_core::MirrorAxis::X, false);
        let x = off.with_axis(hani_core::MirrorAxis::X, true);
        let three =
            x.with_axis(hani_core::MirrorAxis::Y, true).with_axis(hani_core::MirrorAxis::Z, true);
        let cases = [("no mirror", off), ("one plane", x), ("three planes", three)];
        for (radius, (name, symmetry)) in
            [2.0, 5.0, 10.0].into_iter().flat_map(|radius| cases.map(|case| (radius, case)))
        {
            app.set_symmetry(symmetry);
            app.brush.radius = radius;
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_catch_preview(&mut batch);
            let runs = 10;
            let started = web_time::Instant::now();
            for _ in 0..runs {
                batch.on_surface.clear();
                app.add_catch_preview(&mut batch);
            }
            let each = started.elapsed().as_secs_f32() * 1000.0 / runs as f32;
            let triangles = batch.on_surface.len() / 3;
            eprintln!("{name}, radius {radius} mm: {each:.2} ms, {triangles} triangles");
        }
    }
}
