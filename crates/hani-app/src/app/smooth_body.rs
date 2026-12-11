// SPDX-License-Identifier: AGPL-3.0-only

//! Smooth the whole body in hand, a click at a time.
//!
//! Asked for by the maintainer on 2026-11-29: "there should be a 'smooth'
//! transformation that is a button you can click to apply smoothing to the
//! current object at some strength, repeatedly." A *Smooth* button and a
//! *Strength* beside it, at the foot of RESHAPE (DEFORM in Transform until
//! issue 270's piece 2), where the verbs that change the whole body in
//! hand are.
//!
//! The smoothing is the Smooth brush's own, `Volume::smooth_all_over` in
//! `hani_core::brush::reach`: one stamp of it laid over the whole body at
//! once at the strength, with no falloff, so that the brush and the button
//! cannot come apart. Less what the mask protects, and the paint carried
//! onto the surface as a sculpting stroke carries it. One click is one undo
//! entry, of the bricks it changed, as a stroke's is.
//!
//! # Off the window's thread
//!
//! A body is smoothed all over, and on a figure of any size that is longer
//! than a frame: measured in `docs/PERFORMANCE.md`. So a click copies the
//! body and smooths the copy on a thread of its own, as the measuring of the
//! worker threads does (`app/cores.rs`), and the status line says so. Each
//! frame looks for it; when it is done it takes the body's place and its
//! undo entry is pushed. A second click while one runs is refused, and the
//! status line says why. If the body changed while it ran (a stroke, an
//! undo, anything that went into the history), the smoothing is thrown away
//! and the status line says that too: it was made from a body that is no
//! longer there. In the web build, which has no threads to start, the click
//! smooths on the window's thread and the window waits for it.
//!
//! # In a combining folder
//!
//! As the deformers and the shell do: the body in hand is smoothed, the
//! body itself and not what the folder makes of it, and the folder's result
//! follows from its member as it does after any edit of one.
//!
//! The strength is not kept in a file: it is this session's, as the
//! deformers' amounts and the shell's wall are.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use glam::IVec3;
use std::sync::Arc;

use hani_core::brush::reach::{PressProgress, SmoothedAllOver};
use hani_core::{NodeId, Volume};
use iced::Element;
use web_time::Instant;

use super::Hani;
use crate::message::{Message, SmoothBodyMessage};

/// The range of the strength, which a setting is clamped to.
pub(super) const STRENGTH_RANGE: std::ops::RangeInclusive<f32> = 0.05..=1.0;

/// A smoothing worked out on its own thread.
#[derive(Debug)]
struct Running {
    body: NodeId,
    name: String,
    strength: f32,
    started: Instant,
    /// What the body and the history were when it began: if either has
    /// moved on, the smoothing is of a body that is no longer there.
    generation: u64,
    history: hani_core::HistoryStats,
    done: Receiver<(Volume, SmoothedAllOver)>,
    /// How far through it the worker is: the status line's.
    progress: Arc<PressProgress>,
}

/// What the application holds for the button.
#[derive(Debug)]
pub(super) struct SmoothBodyState {
    pub strength: f32,
    running: Option<Running>,
}

impl Default for SmoothBodyState {
    fn default() -> Self {
        Self { strength: 0.5, running: None }
    }
}

impl SmoothBodyState {
    /// Whether a smoothing is being worked out: a reason for frames, as
    /// the frame looks for it (`app/redraw.rs`).
    pub(super) fn is_running(&self) -> bool {
        self.running.is_some()
    }
}

impl Hani {
    pub(super) fn smooth_body_changed(&mut self, message: SmoothBodyMessage) {
        match message {
            SmoothBodyMessage::Strength(strength) => {
                self.smooth_body.strength = if strength.is_nan() {
                    *STRENGTH_RANGE.start()
                } else {
                    strength.clamp(*STRENGTH_RANGE.start(), *STRENGTH_RANGE.end())
                };
            }
            SmoothBodyMessage::Applied => self.smooth_active_body(),
        }
    }

    /// Start smoothing the body in hand, or say why not.
    fn smooth_active_body(&mut self) {
        if let Some(running) = &self.smooth_body.running {
            self.status = format!("still smoothing {}", running.name);
            return;
        }
        let body = self.doc.active();
        let name = self.active_body_name();
        let volume = self.doc.active_volume();
        if volume.surface_bounds().is_none() {
            self.status = format!("{name} not smoothed: it has no surface");
            return;
        }
        if volume.is_recording() {
            self.status = format!("{name} not smoothed: a stroke on it is not finished");
            return;
        }
        let strength = self.smooth_body.strength;
        let generation = volume.field_generation();
        let mut copy = volume.duplicated(IVec3::ZERO);
        let (send, done) = mpsc::channel();
        let progress = Arc::new(PressProgress::default());
        let telling = Arc::clone(&progress);
        let work = move || {
            // A copy comes with every brick marked for the mesher; only
            // those the smoothing writes are to be meshed again. A press
            // writes every brick the surface is in, so that is most of
            // what is meshed: the deep inside and the far outside are not.
            copy.take_dirty(&mut Vec::new());
            let smoothed = copy.smooth_all_over_telling(strength, &telling);
            // The window may have closed; nothing then waits for it.
            let _ = send.send((copy, smoothed));
        };
        // The web build has no thread to hand it to, so there the window
        // waits for it, and the next frame puts it in place.
        #[cfg(target_arch = "wasm32")]
        work();
        #[cfg(not(target_arch = "wasm32"))]
        if std::thread::Builder::new().name("smooth body".to_string()).spawn(work).is_err() {
            self.status = format!("{name} not smoothed: no thread could be started for it");
            return;
        }
        self.status = format!("smoothing {name}");
        self.smooth_body.running = Some(Running {
            body,
            name,
            strength,
            started: Instant::now(),
            generation,
            history: self.history.stats(),
            done,
            progress,
        });
    }

    /// Once a frame: put a finished smoothing in place, as one undo entry.
    pub(super) fn smooth_body_frame(&mut self) {
        let Some(running) = &self.smooth_body.running else {
            return;
        };
        // A stroke on the body is finished before its smoothing is looked at.
        if self.doc.volume(running.body).is_some_and(Volume::is_recording) {
            return;
        }
        let (volume, smoothed) = match running.done.try_recv() {
            Ok(done) => done,
            // How far it is, on the status line, a frame at a time: the
            // window asks for frames while it runs (`app/redraw.rs`).
            Err(TryRecvError::Empty) => {
                let percent = running.progress.thousandths() / 10;
                self.status = format!("smoothing {} {percent}%", running.name);
                return;
            }
            Err(TryRecvError::Disconnected) => {
                self.status = format!("{} not smoothed: the smoothing stopped", running.name);
                self.smooth_body.running = None;
                return;
            }
        };
        let Some(running) = self.smooth_body.running.take() else {
            return;
        };
        let unchanged = self.history.stats() == running.history
            && self.doc.volume(running.body).map(Volume::field_generation)
                == Some(running.generation);
        if !unchanged {
            self.status =
                format!("{} not smoothed: it changed while it was being smoothed", running.name);
            return;
        }
        let Some(edit) = smoothed.edit else {
            self.status = format!("{} not smoothed: nothing there to smooth", running.name);
            return;
        };
        let body = running.body;
        let Some(previous) = self.doc.replace_volume(body, volume) else {
            return;
        };
        // The bricks the old field held and the new one does not, marked
        // in it, as `swap_in` does, or the renderer goes on drawing what
        // nothing overwrites. The rest are as they were but for those the
        // smoothing wrote, which it marked: every brick marked was the whole
        // body meshed again on the window's thread (the review of pull
        // request 250).
        let held: std::collections::HashSet<hani_core::BrickCoord> =
            self.doc.volume(body).map(|landed| landed.brick_coords().collect()).unwrap_or_default();
        let stale: Vec<hani_core::BrickCoord> =
            previous.brick_coords().filter(|coord| !held.contains(coord)).collect();
        if let Some(landed) = self.doc.volume_mut(body) {
            for coord in stale {
                landed.mark_dirty(coord);
            }
        }
        drop(previous);
        let before = self.history.stats();
        self.history.push(hani_core::Entry::new(vec![hani_core::Change::Bricks { body, edit }]));
        self.record_history(before);
        self.unsaved = true;
        self.thumbs.geometry_changed(body);
        self.remesh_dirty();
        self.status = format!(
            "smoothed {} at {:.2} ({:.0} ms)",
            running.name,
            running.strength,
            running.started.elapsed().as_secs_f64() * 1000.0
        );
    }

    /// The row: the strength and the button.
    pub(super) fn smooth_body_row(&self) -> Element<'_, Message> {
        let strength = self.smooth_body.strength;
        crate::ui::number(
            &self.drafts,
            "smooth.body",
            "Strength",
            strength,
            STRENGTH_RANGE,
            |value| Message::SmoothBody(SmoothBodyMessage::Strength(value)),
        )
        .step(0.05)
        .shown(format!("{strength:.2}"))
        .tip("How much one click of Smooth smooths: higher takes away larger forms")
        .trailing(crate::ui::tip(
            crate::ui::button_secondary(
                "Smooth",
                Some(Message::SmoothBody(SmoothBodyMessage::Applied)),
            ),
            "Smooth the whole body once, less what the mask protects; click again for more",
        ))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    /// Frames until the smoothing is in.
    fn settle(app: &mut Hani) {
        for _ in 0..20_000 {
            if !app.smooth_body.is_running() {
                return;
            }
            update(app, Message::Frame);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the smoothing did not come in");
    }

    fn click(app: &mut Hani) {
        update(app, Message::SmoothBody(SmoothBodyMessage::Applied));
        settle(app);
    }

    /// The starting ball with a bump on its top: a small ball let into it.
    /// Its middle on the ball's surface: a knob on a neck, with its middle
    /// above it, keeps its top the first click while its neck fills (see
    /// `hani_core::brush::reach`, `a_knob_on_a_neck_comes_down_and_never_up`).
    fn bumped() -> (Hani, Vec3, f32) {
        let mut app = app();
        let (low, high) = app.doc.active_volume().surface_bounds().expect("the ball");
        let centre = (low + high) * 0.5;
        let top = centre + Vec3::Y * height(&app, centre);
        let voxel = app.doc.voxel_size();
        let bump = 2.0;
        let volume = app.doc.active_volume_mut();
        let reach = Vec3::splat(bump + 4.0 * voxel);
        let (lo, hi) = volume.voxel_bounds(top - reach, top + reach);
        volume.edit_voxels(lo, hi, |_, position, value| {
            value.min((position.distance(top) - bump) / voxel)
        });
        volume.take_dirty(&mut Vec::new());
        (app, centre, bump)
    }

    /// How far above `centre` the surface is, in millimetres.
    fn height(app: &Hani, centre: Vec3) -> f32 {
        let volume = app.doc.active_volume();
        let (mut low, mut high) = (0.0_f32, 200.0_f32);
        // Out from the middle until outside.
        while volume.sample_world(centre + Vec3::Y * high) <= 0.0 {
            high *= 2.0;
        }
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            // The outermost crossing: the bump stands on the ball.
            if volume.sample_world(centre + Vec3::Y * middle) > 0.0
                && (0..20).all(|k| {
                    volume.sample_world(centre + Vec3::Y * (middle + k as f32 * 0.2)) > 0.0
                })
            {
                high = middle;
            } else {
                low = middle;
            }
        }
        0.5 * (low + high)
    }

    /// Every voxel of the body's field, in order.
    fn field(app: &Hani) -> Vec<f32> {
        let volume = app.doc.active_volume();
        let (low, high) = volume.world_bounds().expect("a field");
        let (lo, hi) = volume.voxel_bounds(low, high);
        let mut values = Vec::new();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    values.push(volume.sample_voxel(IVec3::new(x, y, z)));
                }
            }
        }
        values
    }

    #[test]
    fn a_click_lowers_a_bump_and_undo_puts_it_back_to_the_bit() {
        let (mut app, centre, _) = bumped();
        let was = height(&app, centre);
        let original = field(&app);
        let entries = app.history.stats();
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Strength(1.0)));
        click(&mut app);
        assert!(app.status.starts_with("smoothed"), "{}", app.status);
        let once = height(&app, centre);
        assert!(once < was - 0.05, "the bump stood {was:.3} mm and stands {once:.3} after a click");
        assert_ne!(app.history.stats(), entries, "a click is an undo entry");
        update(&mut app, Message::Undo);
        assert!(field(&app) == original, "undo puts the field back to the bit");
    }

    #[test]
    fn a_second_click_smooths_further() {
        let (mut app, centre, _) = bumped();
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Strength(1.0)));
        click(&mut app);
        let once = height(&app, centre);
        click(&mut app);
        let twice = height(&app, centre);
        assert!(twice < once - 0.02, "once {once:.3} mm, twice {twice:.3}");
        update(&mut app, Message::Undo);
        assert!((height(&app, centre) - once).abs() < 1e-4, "one undo takes off one click");
    }

    #[test]
    fn a_click_while_one_runs_is_refused() {
        let (mut app, _, _) = bumped();
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Applied));
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Applied));
        assert!(app.status.starts_with("still smoothing"), "{}", app.status);
        settle(&mut app);
        let one = app.history.stats();
        update(&mut app, Message::Undo);
        assert_ne!(app.history.stats(), one);
    }

    #[test]
    fn what_the_mask_protects_is_not_smoothed() {
        // The lower half protected: the bump on top comes down, and not a
        // voxel below the middle moves.
        let (mut app, centre, _) = bumped();
        let below = |app: &Hani| -> Vec<f32> {
            let volume = app.doc.active_volume();
            let (low, high) = volume.world_bounds().expect("a field");
            let (lo, hi) = volume.voxel_bounds(low, Vec3::new(high.x, centre.y, high.z));
            let mut values = Vec::new();
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        values.push(volume.sample_voxel(IVec3::new(x, y, z)));
                    }
                }
            }
            values
        };
        {
            let volume = app.doc.active_volume_mut();
            let (low, high) = volume.world_bounds().expect("a field");
            // A brick's worth past the middle, so the voxels the edit reads
            // round the middle are protected too.
            let edge = Vec3::new(high.x, centre.y + 1.0, high.z);
            let (lo, hi) = volume.voxel_bounds(low, edge);
            volume.edit_mask(lo, hi, |_, _, _| hani_core::PROTECTED);
        }
        let was = height(&app, centre);
        let kept = below(&app);
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Strength(1.0)));
        click(&mut app);
        assert!(height(&app, centre) < was - 0.05, "{}", app.status);
        assert!(below(&app) == kept, "a protected voxel moved");

        // All of it protected: nothing moves at all.
        update(&mut app, Message::MaskAllApplied);
        let original = field(&app);
        click(&mut app);
        assert!(field(&app) == original, "{}", app.status);
    }

    #[test]
    fn the_paint_stays_on() {
        use crate::message::PaintingMessage;
        let (mut app, centre, _) = bumped();
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        update(&mut app, Message::Painting(PaintingMessage::Colour([200, 0, 0])));
        update(&mut app, Message::Painting(PaintingMessage::Coated));
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Strength(1.0)));
        for _ in 0..4 {
            click(&mut app);
        }
        let top = centre + Vec3::Y * height(&app, centre);
        let voxel = (top / app.doc.voxel_size()).round().as_ivec3();
        let shown = app.doc.active_volume().display_paint().at(voxel);
        assert!(shown[3] > 0 && shown[0] > shown[1], "the top is bare: {shown:?}");
    }

    #[test]
    fn the_strength_is_held_to_its_range_and_the_row_draws() {
        let mut app = app();
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Strength(7.0)));
        assert_eq!(app.smooth_body.strength, 1.0);
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Strength(f32::NAN)));
        assert_eq!(app.smooth_body.strength, *STRENGTH_RANGE.start());
        drop(app.smooth_body_row());
    }
}
