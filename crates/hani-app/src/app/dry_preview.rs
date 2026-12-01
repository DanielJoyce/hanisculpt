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
//! not the specks.

//!
//! # Off the window's thread
//!
//! On a figure 30 mm tall at 0.1 mm a voxel, what a 10 mm drybrush would
//! catch took 200 ms to work out and a 5 mm one 34 ms, the least of
//! fifteen (issue 240, `what_the_catch_costs_on_a_figure` in
//! `app/stroke_costs.rs`), and it was worked out on the window's thread at
//! every move of the pointer. Now the window copies the part of the body
//! under the ring ([`hani_core::Volume::part_to_read`], a few milliseconds)
//! and the question is asked of the copy on another thread; the window
//! goes on drawing what was last worked out until the answer arrives, and
//! a frame then draws it ([`Hani::catch_frame`]). While it is being worked
//! out the window asks for frames (`app/redraw.rs`, `Why::Catch`). A move
//! made meanwhile is asked next, the last of them only. What is drawn is
//! what the body itself answers, to the bit: the copy reads as the body
//! does under the ring, the relief worked out for paint included.
//!
//! In a browser there is no other thread, and it is worked out as it was.

use hani_core::paint::touch::{CatchMesh, Dab, Drybrush, Sponge, TouchScratch};

use super::Hani;
use crate::message::PaintTouch;

/// The tint: the brush ring's own orange, so that it reads over any paint.
const TINT: [f32; 3] = [1.0, 0.45, 0.1];

/// How opaque the tint is where a dab leaves its whole touch, so that the
/// surface reads through. Less paint is tinted by its square root: what a
/// dab leaves fades with the brush's falloff to nothing at the ring, and
/// the root keeps a little paint from vanishing while still fading to
/// nothing there. Until the third review of pull request 248 each touch
/// had a ramp with a floor (0.25 for the drybrush, 0.05 for the sponge)
/// over a share that left the falloff out; with the falloff in, a floor
/// tints the ring's rim where a dab leaves next to nothing.
const MOST: f32 = 0.85;

/// The scratch the question is asked in, kept from one move to the next,
/// and the question worked out on another thread.
#[derive(Debug, Default)]
pub(super) struct DryPreview {
    scratch: TouchScratch,
    /// What is drawn: the last answer, and what it answers.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) shown: Option<(Asked, CatchMesh)>,
    /// The question being worked out, and where its answer is put.
    #[cfg(not(target_arch = "wasm32"))]
    running: Option<(Asked, std::sync::Arc<std::sync::Mutex<Option<CatchMesh>>>)>,
}

impl DryPreview {
    /// Whether an answer is being worked out: a reason for frames
    /// (`app/redraw.rs`), as a frame is what draws it when it comes.
    pub(super) fn is_working(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.running.is_some();
        #[cfg(target_arch = "wasm32")]
        false
    }
}

/// What a catch is asked of, all of it: the dab and the touch, and which
/// body as it stood, its field and its mask. Two the same have the same
/// answer.
#[derive(Debug, Clone, Copy, PartialEq)]
// In a browser it is asked on the window's thread and never compared.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) struct Asked {
    brush: hani_core::Brush,
    centre: glam::Vec3,
    normal: glam::Vec3,
    opacity: f32,
    sponge: bool,
    dry: Drybrush,
    foam: Sponge,
    body: hani_core::NodeId,
    field: u64,
    mask: u64,
}

impl Asked {
    fn dab(&self) -> Dab {
        let stamp = hani_core::Stamp::new(self.centre, self.normal, hani_core::BrushDirection::Add);
        Dab { brush: self.brush, stamp, opacity: self.opacity }
    }

    /// The answer, asked of `volume`.
    fn of(&self, volume: &hani_core::Volume, scratch: &mut TouchScratch) -> CatchMesh {
        if self.sponge {
            volume.sponge_would_catch(&self.dab(), self.foam, scratch)
        } else {
            volume.drybrush_would_catch(&self.dab(), self.dry, scratch)
        }
    }
}

impl Hani {
    /// Whether the catch is to be shown: the paint brush with the Drybrush
    /// or the Sponge touch, over the model, with no stroke under way.
    pub(super) fn shows_the_catch(&self) -> bool {
        self.effective_brush().kind == hani_core::BrushKind::Paint
            && matches!(self.touch.kind, PaintTouch::Drybrush | PaintTouch::Sponge)
            && self.drag.is_none()
            && self.hover.is_some()
    }

    /// The part of the drawn surface under the ring the drybrush or the
    /// sponge would catch, and how much: what the preview draws, and
    /// nothing where it is not shown. What one dab at the pointer would
    /// lay, set down as a press there sets down the first stamp of a
    /// stroke (`Hani::paint_to`): the brush in hand at a mouse's full
    /// pressure, square to the surface but for the pen's lean, and the
    /// paint's opacity.
    pub(super) fn catch_points(&mut self) -> CatchMesh {
        let Some(asked) = self.catch_asked() else {
            return CatchMesh::default();
        };
        let Hani { doc, dry_preview, .. } = self;
        asked.of(doc.active_volume(), &mut dry_preview.scratch)
    }

    /// What the catch under the ring is asked of now, if it is shown.
    fn catch_asked(&self) -> Option<Asked> {
        if !self.shows_the_catch() {
            return None;
        }
        let centre = self.hover?;
        let volume = self.doc.active_volume();
        let normal = hani_core::lean_normal(volume.gradient_world(centre), self.pen_lean());
        Some(Asked {
            brush: self.studio.sized(self.effective_brush(), 1.0),
            centre,
            normal,
            opacity: self.pigment(hani_core::BrushDirection::Add).opacity,
            sponge: self.touch.kind == PaintTouch::Sponge,
            dry: self.touch.dry,
            foam: self.touch.sponge,
            body: self.doc.active(),
            field: volume.field_generation(),
            mask: volume.mask().revision(),
        })
    }

    /// The catch under the ring, for the overlay: what was last worked out,
    /// and the question asked again off the window's thread when it has
    /// changed. See the module documentation.
    pub(super) fn add_catch_preview_as_it_comes(&mut self, batch: &mut hani_gpu::OverlayBatch) {
        #[cfg(target_arch = "wasm32")]
        {
            self.add_catch_preview(batch);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(asked) = self.catch_asked() else {
                self.dry_preview.shown = None;
                return;
            };
            // One at a time: a question asked while another is worked out is
            // asked when that one's answer comes (`catch_frame`).
            let answered =
                self.dry_preview.shown.as_ref().is_some_and(|(shown, _)| *shown == asked);
            if !answered && self.dry_preview.running.is_none() {
                self.ask_for_the_catch(asked);
            }
            // The last answer while the next is worked out, if it is of the
            // body as it stands: an answer for a field a stroke has since
            // changed is not drawn over the new one.
            if let Some((shown, caught)) = &self.dry_preview.shown
                && (shown.body, shown.field, shown.mask) == (asked.body, asked.field, asked.mask)
            {
                tint(batch, caught);
            }
        }
    }

    /// Send `asked` off to be worked out on another thread, of a copy of
    /// the part of the body under the ring. Not until the relief under the
    /// ring is worked out: it is asked for, and its arrival draws the
    /// overlay again (`app/shape_reading.rs`), which asks again.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask_for_the_catch(&mut self, asked: Asked) {
        let volume = self.doc.active_volume();
        let (voxel, radius) = (volume.voxel_size(), asked.brush.radius);
        let (lo, hi) = volume.voxel_bounds(
            asked.centre - glam::Vec3::splat(radius),
            asked.centre + glam::Vec3::splat(radius),
        );
        let ball = hani_core::paint::touch::ball_for(voxel, radius);
        if !volume.relief_ready(ball, lo.as_vec3() * voxel, hi.as_vec3() * voxel) {
            return;
        }
        let part = volume.part_to_read(lo, hi);
        let answer = std::sync::Arc::new(std::sync::Mutex::new(None));
        let put = std::sync::Arc::clone(&answer);
        rayon::spawn(move || {
            // An answer whatever happens, so that the window does not ask
            // for frames for one that never comes: nothing drawn, if the
            // question panicked.
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                asked.of(&part, &mut TouchScratch::new())
            }))
            .unwrap_or_default();
            *put.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(caught);
        });
        self.dry_preview.running = Some((asked, answer));
    }

    /// A frame: an answer that has come is drawn, and the question asked
    /// again if it has changed while it was worked out.
    pub(super) fn catch_frame(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some((asked, answer)) = &self.dry_preview.running else {
                return;
            };
            let Some(caught) =
                answer.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
            else {
                return;
            };
            let asked = *asked;
            self.dry_preview.running = None;
            self.dry_preview.shown = Some((asked, caught));
            self.refresh_overlay();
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
        tint(batch, &caught);
    }
}

/// The triangles of `caught`, each corner tinted by what a stroke would lay
/// there.
fn tint(batch: &mut hani_gpu::OverlayBatch, caught: &CatchMesh) {
    if caught.is_empty() {
        return;
    }
    let colour = |amount: f32| {
        let alpha = MOST * amount.clamp(0.0, 1.0).sqrt();
        [TINT[0], TINT[1], TINT[2], alpha]
    };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{Message, TouchSetting};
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
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Drybrush));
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
        app.doc.replace_active_volume(body);
        app.hover = Some(Vec3::new(half, half, 0.0));
        let shown = |app: &mut Hani| {
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_catch_preview(&mut batch);
            batch.on_surface.len()
        };
        let mut last = 0;
        for catch in [0.2, 0.6, 1.0] {
            update(&mut app, Message::PaintTouchChanged(TouchSetting::DryCatch(catch)));
            let now = shown(&mut app);
            assert!(now >= last, "catch {catch} tinted {now}, less than {last}");
            last = now;
        }
        assert!(last > 0, "a drybrush at full catch tints nothing on a ball");
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Loaded));
        assert_eq!(shown(&mut app), 0);
        app.hover = Some(Vec3::new(0.0, half, 0.0));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Drybrush));
        update(&mut app, Message::PaintTouchChanged(TouchSetting::DryCatch(0.4)));
        assert_eq!(shown(&mut app), 0, "the middle of a face was tinted");
    }

    /// With the Sponge, the ring is tinted wherever the sponge would lay
    /// anything, and a sponge that wants the light wholly tints nothing on
    /// the face of a box turned from it.
    #[test]
    fn the_sponge_shows_what_it_would_catch() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Sponge));
        let voxel = app.doc.voxel_size();
        let half = 8.0;
        let mut body = hani_core::Volume::new(voxel);
        let reach = Vec3::splat(half + 3.0);
        body.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(half);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        app.doc.replace_active_volume(body);
        let shown = |app: &mut Hani| {
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_catch_preview(&mut batch);
            batch.on_surface.len()
        };
        // The light is overhead, up the Y axis, unless a zenithal says
        // otherwise: the top face is lit and the bottom is not.
        let light = app.touch.sponge.light;
        app.hover = Some(light * half);
        assert!(shown(&mut app) > 0, "the lit face showed nothing");
        update(&mut app, Message::PaintTouchChanged(TouchSetting::SpongeLight(1.0)));
        app.hover = Some(-light * half);
        assert_eq!(shown(&mut app), 0, "the face from the light was tinted");
        app.hover = Some(light * half);
        assert!(shown(&mut app) > 0, "the lit face showed nothing wanting the light");
    }

    /// What is drawn under the ring, worked out on another thread of a copy
    /// of the part of the body under it, is what the body answers here and
    /// now, to the bit: for the drybrush and the sponge, small and large,
    /// on the edge of a box. And while it is worked out the last answer is
    /// drawn, and none of a field a stroke has since changed.
    #[test]
    fn the_catch_drawn_is_what_the_body_answers() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        let voxel = app.doc.voxel_size();
        let half = 8.0;
        let mut body = hani_core::Volume::new(voxel);
        let reach = Vec3::splat(half + 3.0);
        body.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(half);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        app.doc.replace_active_volume(body);
        let drawn = |app: &mut Hani| {
            app.refresh_overlay();
            let began = web_time::Instant::now();
            while app.dry_preview.is_working() {
                assert!(began.elapsed().as_secs() < 60, "the catch never came");
                std::thread::sleep(std::time::Duration::from_millis(1));
                app.catch_frame();
            }
            app.dry_preview.shown.as_ref().map(|(_, caught)| caught.clone()).unwrap_or_default()
        };
        for touch in [PaintTouch::Drybrush, PaintTouch::Sponge] {
            update(&mut app, Message::PaintTouchChosen(touch));
            for radius in [1.5, 4.0] {
                app.brush.radius = radius;
                app.hover = Some(Vec3::new(half, half, 0.5));
                let caught = drawn(&mut app);
                assert!(!caught.is_empty(), "{touch:?} at {radius} drew nothing");
                assert_eq!(caught, app.catch_points(), "{touch:?} at {radius}");
            }
        }
        // Moved, the answer before is drawn until the next comes.
        app.hover = Some(Vec3::new(half, half - 1.0, 0.5));
        app.refresh_overlay();
        assert!(app.dry_preview.is_working(), "a move asked nothing");
        let mut batch = hani_gpu::OverlayBatch::default();
        app.add_catch_preview_as_it_comes(&mut batch);
        assert!(!batch.on_surface.is_empty(), "nothing drawn while the next is worked out");
        // Not over a field that has changed since.
        let _ = drawn(&mut app);
        app.doc
            .active_volume_mut()
            .edit_box(Vec3::splat(6.0), Vec3::splat(9.0), |_, _| hani_core::brick::INSIDE);
        let mut batch = hani_gpu::OverlayBatch::default();
        app.add_catch_preview_as_it_comes(&mut batch);
        assert!(batch.on_surface.is_empty(), "an answer of the field as it was was drawn");
        let caught = drawn(&mut app);
        assert_eq!(caught, app.catch_points(), "after the field changed");
    }

    /// What showing the catch costs a pointer move, on the edge of a box,
    /// at brush sizes from small to large. A measurement, run by hand:
    /// `cargo test --release -p hani-app -- --ignored what_the_catch_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn what_the_catch_costs() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Drybrush));
        let voxel = app.doc.voxel_size();
        let half = 12.0;
        let mut body = hani_core::Volume::new(voxel);
        let reach = Vec3::splat(half + 3.0);
        body.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(half);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        app.doc.replace_active_volume(body);
        app.hover = Some(Vec3::new(half, half, 0.0));
        for radius in [2.0, 5.0, 10.0] {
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
            eprintln!("radius {radius} mm: {each:.2} ms, {} triangles", batch.on_surface.len() / 3);
        }
    }
}
