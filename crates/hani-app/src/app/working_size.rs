// SPDX-License-Identifier: AGPL-3.0-only

//! The voxel size and the working size: resampling, scaling the model to a
//! length, and what the resolution means for a print; and their panels.
//! Moved out of `app.rs` (issue 189).

use super::gigabytes::Gigabytes;
use super::long_work::{Of, Words, made_then_meshed};
use super::*;
use crate::theme;
use crate::ui::Spec;
use iced::Element;
use iced::widget::{button, column, row, text};

/// Roughly what a consumer resin printer resolves in XY, in millimetres.
///
/// A reference point for the detail advice, not a limit on anything. Mono LCD
/// panels in the 8K class land near this; the exact figure varies by machine
/// and it is used only to say "you are at or below this", which does not need
/// to be exact.
const RESIN_XY_MM: f32 = 0.035;

/// A typical filament nozzle's extrusion width, in millimetres. The other end
/// of the same comparison: detail finer than this cannot be printed by FDM at
/// all, so a voxel well under it is being spent on nothing unless the model is
/// bound for resin.
const FDM_LINE_MM: f32 = 0.4;

/// How much of a resample, in thousandths, is the bodies rebuilt: the rest is
/// their meshes. Half and half within a tenth, going finer; by
/// `what_a_stop_takes` (`app/engine_profile.rs`).
const REBUILDING: u32 = 500;

/// The voxel size, and the size of the print.
#[derive(Debug, Clone)]
pub enum SizeMessage {
    /// Rebuild the volume at a different voxel size, which is the explicit
    /// operation that increases or reduces detail.
    Resample(f32),
    /// Scale the model so its longest dimension is that many millimetres.
    /// Free, and buys no detail -- see `Volume::rescale`.
    Longest(f32),
    /// *set* pressed beside the print size: what is typed in its field is
    /// entered, as *Enter* does. Read when it is pressed and not when the
    /// button was drawn, or the digits since would be lost.
    LongestSet,
}

impl Hani {
    /// What a message of the sizes does.
    pub(super) fn size_changed(&mut self, message: SizeMessage) -> Task<Message> {
        match message {
            SizeMessage::Resample(voxel_size) => self.resample(voxel_size),
            SizeMessage::Longest(longest_mm) => self.set_working_size(longest_mm),
            SizeMessage::LongestSet => {
                let entered = self.working_size().submitted();
                return self.update(entered);
            }
        }
        Task::none()
    }

    /// The voxel size a request actually lands on.
    pub(super) fn clamped_voxel_size(requested: f32) -> f32 {
        requested.clamp(FINEST_VOXEL_MM, COARSEST_VOXEL_MM)
    }

    /// Rebuild every body at a different voxel size, beside the window
    /// (`app/long_work.rs`). The document is as it was until that is done.
    pub(super) fn resample(&mut self, voxel_size: f32) {
        if self.still_at_long_work() {
            return;
        }
        let voxel_size = Self::clamped_voxel_size(voxel_size);
        if (voxel_size - self.doc.voxel_size()).abs() < 1.0e-6 {
            return;
        }

        // A step the pool cannot hold LANDS ON THE FINEST THAT FITS instead
        // of refusing. The refusal named that size and then made the user go
        // there by hand -- which they could not: the button only halves, so
        // the message pointed at a rung the interface had no way to reach.
        // Observed live at 0.062 mm with 0.043 mm reachable and no path to it.
        match self.too_fine_to_hold(voxel_size) {
            Some(too_fine) => self.resample_as_far_as_fits(voxel_size, too_fine),
            None => self.begin_the_resample(voxel_size, None),
        }
    }

    /// Resample at the finest size that fits where `wanted` does not, or say
    /// why not where the document is at that size already. What one of the
    /// memory ceiling and the mesh pool leaves room for may still be too fine
    /// for the other.
    fn resample_as_far_as_fits(&mut self, wanted: f32, too_fine: (String, f32)) {
        let (why, finest) = match self.past_the_pool(wanted) {
            Some(pool) if pool.1 > too_fine.1 => pool,
            _ => too_fine,
        };
        let finest = Self::clamped_voxel_size(finest);
        if finest < self.doc.voxel_size() * 0.98 {
            self.begin_the_resample(finest, Some(wanted));
        } else {
            self.say(Status::refused(why));
            log::warn!("{}", self.status);
        }
    }

    /// Rebuild every body at `voxel_size`, the finest that fits where `capped`
    /// was asked for.
    fn begin_the_resample(&mut self, voxel_size: f32, capped: Option<f32>) {
        let copy = self.doc.snapshot();
        let ahead = self.meshing_ahead();
        let words = Words {
            doing: format!("resampling to {voxel_size:.3} mm"),
            not_done: "not resampled".to_string(),
            stopped: "the resampling stopped",
            changed: "the model changed while it was being resampled",
        };
        self.begin_long_work(words, Of::Document, move |progress| {
            let (rebuilding, meshing) = made_then_meshed(ahead, REBUILDING);
            let resampled = copy.resampled(voxel_size, progress.stretch(rebuilding))?;
            // Here and not in the frame that lands it, which would hold the
            // window for it.
            drop(copy);
            let resampled = match ahead {
                Some(cavity) => resampled.meshed(cavity, progress.stretch(meshing))?,
                None => resampled,
            };
            Some(Box::new(move |app: &mut Hani, took| {
                app.put_resampled_in_place(resampled, capped, took);
            }))
        });
    }

    /// Put the bodies rebuilt at another voxel size in the document, which is
    /// as it was when they were copied (`app/long_work.rs`).
    fn put_resampled_in_place(
        &mut self,
        resampled: hani_core::Resampled,
        capped: Option<f32>,
        took: std::time::Duration,
    ) {
        // Asked of what was made, before anything is let go: how many bricks a
        // finer lattice wants is a guess until then, and a document past the
        // ceiling is one Save refuses, with no undo to go back by (issue 607).
        if let Some(too_fine) = self.past_what_is_held(&resampled) {
            let wanted = capped.unwrap_or(resampled.voxel_size());
            super::cores::drop_beside(resampled);
            return self.resample_as_far_as_fits(wanted, too_fine);
        }
        // Every body at once, because they share the lattice: the old bricks
        // have to be cleared out of the renderer's pool, and after a resample
        // their coordinates mean something different, so they are marked in the
        // new volume to remesh to nothing. The pool is emptied below, which
        // does the same for bodies already meshed.
        self.make_room_to_change(resampled.charged().saturating_sub(self.bodies_charged()));
        let hani_core::Taken { drawn, replaced } = self.doc.take_resampled(resampled);
        super::cores::drop_beside(replaced);
        self.unsaved = true;
        // History refers to bricks of a volume that no longer exists, and at a
        // different resolution, so keeping it would splice nonsense back in.
        self.history.clear();
        self.rebuild_everything_from(drawn);

        let voxel_size = self.doc.voxel_size();
        // Said over a tool's prompt, as when the press itself said it.
        self.say(match capped {
            Some(wanted) => Status::refused(format!(
                "resampled to {voxel_size:.3} mm, the finest that fits \
                 ({wanted:.3} mm did not fit), {} dense bricks, {:.0} MB, {:.0} ms",
                self.doc_stats.dense_bricks,
                self.doc_stats.resident_bytes as f64 / (1024.0 * 1024.0),
                took.as_secs_f64() * 1000.0
            )),
            None => Status::told(format!(
                "resampled to {voxel_size:.3} mm, {} dense bricks, {:.0} MB, {:.0} ms",
                self.doc_stats.dense_bricks,
                self.doc_stats.resident_bytes as f64 / (1024.0 * 1024.0),
                took.as_secs_f64() * 1000.0
            )),
        });
        log::info!("{}", self.status);
    }

    /// Why bodies rebuilt at another voxel size are more than the memory
    /// ceiling takes, and the finest size that would not be. A document past
    /// the ceiling already may still be made smaller.
    fn past_what_is_held(&self, resampled: &hani_core::Resampled) -> Option<(String, f32)> {
        let bodies = resampled.charged();
        let growth = bodies.saturating_sub(self.bodies_charged());
        let past = self.room().past_the_ceiling(growth)?;
        let over = self.room().times_over(bodies as f64);
        Some(self.no_memory_for(resampled.voxel_size(), past.bytes as f64, over))
    }

    /// The words for a voxel size that comes to `bytes`, its bodies `over` times
    /// what the ceiling has for them, and the finest size that would fit: by the square law
    /// from `wanted`, and three percent on top. That size is not said of a
    /// coarser voxel, to someone who did not ask for a fine one.
    pub(super) fn no_memory_for(&self, wanted: f32, bytes: f64, over: f64) -> (String, f32) {
        let finest = wanted * over.sqrt() as f32 * 1.03;
        let mut why = format!(
            "could not resample to {wanted:.3} mm: it needs about {} of memory against a {:.0} \
             ceiling",
            Gigabytes::rounded_up(bytes),
            Gigabytes(self.ceiling as f64),
        );
        if wanted < self.doc.voxel_size() {
            why.push_str(&format!(". {finest:.3} mm is the finest that fits"));
        }
        (why, finest)
    }

    /// Why a resample to `wanted` would not fit the memory ceiling or the mesh
    /// pool, if it would not, and the finest that would.
    ///
    /// This is the guard the import path has had all along and this one never
    /// did, and its absence was not theoretical: on the Nightwing dragon the
    /// "finer" button resampled correctly in 296 ms and then reserved 8,525,824
    /// vertices against a pool of 8,000,000. The volume was right, the model on
    /// screen lost parts of itself, and the only thing that said so was a line
    /// on stderr. From the user's chair the button did nothing.
    ///
    /// The prediction is a square law over what is ACTUALLY on the GPU right
    /// now, not an estimate from surface area. A surface has a fixed area, so
    /// halving the voxel size quadruples the vertices on it -- and starting
    /// from a measured reservation means the allocator's own padding is already
    /// baked into the figure rather than guessed at.
    fn too_fine_to_hold(&self, wanted: f32) -> Option<(String, f32)> {
        if wanted >= self.doc.voxel_size() {
            return None;
        }

        // System memory first, because the GPU pool is no longer the tighter
        // of the two. Measured on the dragon: 0.0565 mm fits the pool at 48%
        // and costs 4.15 GB of RAM, so a pool-only guard would happily walk a
        // machine into swap or the OOM killer. Same square law -- a surface
        // has fixed area, so halving the voxel quadruples the shell.
        let growth = (self.doc.voxel_size() / wanted).powi(2) as f64;
        let bodies = self.bodies_charged() as f64 * growth;
        let bytes = bodies + self.pictures_held() as f64;
        if bytes > self.ceiling as f64 {
            return Some(self.no_memory_for(wanted, bytes, self.room().times_over(bodies)));
        }
        self.past_the_pool(wanted)
    }

    /// [`Self::too_fine_to_hold`], of the mesh pool alone.
    fn past_the_pool(&self, wanted: f32) -> Option<(String, f32)> {
        let growth = (self.doc.voxel_size() / wanted).powi(2) as f64;
        let pool = self.shared.stats();
        if pool.vertices_reserved == 0 {
            return None;
        }
        // Predicted from what is LIVE, because a resample resets the pool and
        // so starts from a clean bump pointer -- the watermark before the
        // reset says nothing about the space after it. Scaling `live` is
        // therefore the honest basis, and it is only honest BECAUSE of the
        // reset; before that existed this prediction was blind to
        // fragmentation and let the pool overflow.
        let vertices = pool.vertices_reserved as f64 * growth;
        let indices = pool.indices_reserved as f64 * growth;
        if vertices <= pool.vertex_capacity as f64 && indices <= pool.index_capacity as f64 {
            return None;
        }

        // The finest size that would fit, from the same square law, with three
        // percent on top because a prediction that lands at exactly 100% of a
        // ceiling helps nobody. Returned so `resample` can GO there rather
        // than tell the user to.
        let headroom = (pool.vertex_capacity as f64 / pool.vertices_reserved as f64)
            .min(pool.index_capacity as f64 / pool.indices_reserved as f64);
        let finest = self.doc.voxel_size() / headroom.sqrt() as f32 * 1.03;
        let why = format!(
            "could not resample to {wanted:.3} mm: it needs about {:.1}M vertices against a pool \
             of {:.1}M. {finest:.3} mm is the finest that fits at this size",
            vertices / 1.0e6,
            pool.vertex_capacity as f64 / 1.0e6,
        );
        Some((why, finest))
    }

    /// Scale the model so its longest dimension is `longest_mm`.
    ///
    /// Free and lossless: distances are stored in voxels, so this is a change
    /// to `voxel_size` and nothing else, and the bricks are bit-identical
    /// afterwards. It buys **no** detail -- the model has the same number of
    /// voxels across it as before. What it changes is what one voxel measures,
    /// which is what decides whether the detail already there is enough for a
    /// given printer. [`Hani::detail_advice`] is what tells the user that.
    pub(super) fn set_working_size(&mut self, longest_mm: f32) {
        if !(longest_mm.is_finite() && longest_mm > 0.0) {
            self.status = Status::refused("could not resize: that is not a length");
            return;
        }
        let Some((lo, hi)) = self.doc.active_volume().surface_bounds() else {
            self.status = Status::refused("could not resize: there is no model");
            return;
        };
        let current = (hi - lo).max_element();
        if current <= 0.0 {
            self.status = Status::refused("could not resize: the model has no size");
            return;
        }

        let factor = longest_mm / current;
        // The voxel size travels with the model, so the range that bounds it
        // bounds this too -- otherwise a resize could land somewhere the finer
        // and coarser buttons can never get back from.
        let wanted_voxel = self.doc.voxel_size() * factor;
        let clamped = Self::clamped_voxel_size(wanted_voxel);
        if (clamped - wanted_voxel).abs() > 1.0e-9 {
            self.status = Status::refused(format!(
                "could not resize to {longest_mm:.1} mm: that would put the voxel at {:.4} mm, \
                 outside the {FINEST_VOXEL_MM:.2}-{COARSEST_VOXEL_MM:.2} mm range",
                wanted_voxel,
            ));
            return;
        }

        let previous_radius = self.model_radius;
        // Every body, because they share the lattice: scaling one alone would
        // hand it a lattice its siblings do not have.
        // The history too: what an undo puts back is on the lattice then.
        self.doc.rescale(factor, &mut self.history);
        // What is up over the model, in its millimetres, and the pictures
        // it is lined up with (issue 774): not by the size of a piece on the
        // workbench, which goes and leaves them with the model.
        if !self.on_the_bench() {
            self.references.rescale(factor);
            self.publish_reference_quads();
        }
        self.drop_the_ring();
        self.measure.rescale(factor);
        self.explode.rescale(factor);
        // The brush is in millimetres, so without this a resize leaves it the
        // wrong size relative to the model it is about to be used on.
        self.brush.radius = self.radius_spec().held(self.brush.radius * factor);
        // And every other tool's size, kept while it is not in hand
        // (`app/tool_own.rs`).
        self.sizes_kept(|radius| radius * factor);
        self.unsaved = true;
        // Every brick's world position moved, so everything has to be redrawn
        // even though not one voxel changed.
        self.doc.mark_everything_dirty();
        self.rebuild_everything();
        let _ = previous_radius;
        self.camera = self.framed(Vec3::ZERO, self.model_radius.max(1.0e-3));
        // `framing` leaves the default lattice behind, and the floor is a
        // number of voxels, so it has to be told the real one,
        // which publishes the camera too.
        self.refresh_camera_lattice();
        self.refresh_overlay();
        self.status =
            Status::told(format!("working size {longest_mm:.1} mm, {}", self.detail_advice()));
        log::info!("{}", self.status);
    }

    /// The longest side of the body in hand, in millimetres; 0 with no surface.
    /// Of the last stroke while another is under way. See the field.
    pub(super) fn longest_mm(&self) -> f32 {
        *self.longest_mm.get_or_init(|| {
            let bounds = self.doc.active_volume().surface_bounds();
            bounds.map_or(0.0, |(lo, hi)| (hi - lo).max_element())
        })
    }

    /// What the current resolution actually means for a print, in one line.
    ///
    /// Detail is decided by how many voxels lie across the model, which does
    /// not change when it is scaled. What a printer cares about is what one
    /// voxel MEASURES. Saying both, side by side, is the whole point: it turns
    /// "is 0.25 mm fine enough?" from a guess into arithmetic.
    ///
    /// The resin figure is the comparison worth drawing because it is the
    /// demanding one -- a consumer resin printer resolves around 0.03 mm in XY,
    /// where a filament nozzle lays down 0.4 mm lines and cannot use anything
    /// like this much.
    pub(super) fn detail_advice(&self) -> String {
        let longest = self.longest_mm();
        if longest <= 0.0 {
            return "no model".into();
        }
        let voxel_size = self.doc.voxel_size();
        let across = (longest / voxel_size).round() as i64;
        let verdict = if voxel_size <= RESIN_XY_MM {
            "at or below what a resin printer resolves"
        } else if voxel_size <= FDM_LINE_MM {
            "finer than a filament nozzle, coarser than resin"
        } else {
            "coarse: a filament nozzle would not see the difference"
        };
        format!("{longest:.1} mm across, voxel {voxel_size:.3} mm, {across} voxels wide: {verdict}")
    }
}

/// The working size's draft key.
const WORKING_SIZE_KEY: &str = "model.working_size";

impl Hani {
    /// RESOLUTION: the voxel, halved or doubled. The first half of what
    /// DETAIL was until issue 270's piece 2; the print size is the other,
    /// in SIZE AND FACING (`app/model_tab.rs`).
    ///
    /// Halving and doubling rather than a free slider: the voxel size sets
    /// memory by its inverse cube, so a dragged slider would walk a model
    /// straight past what the mesh pool holds. Two steps make the cost of each
    /// one obvious.
    pub(super) fn resolution_panel(&self) -> Element<'_, Message> {
        let finer = self.doc.voxel_size() / 2.0;
        let coarser = self.doc.voxel_size() * 2.0;

        column![
            text(format!("Voxel  {:.3} mm", self.doc.voxel_size()))
                .size(theme::LABEL_SIZE)
                .color(theme::TEXT_DIM),
            row![
                crate::ui::tip(
                    button(text("finer").size(theme::LABEL_SIZE))
                        .style(theme::tool_button)
                        .on_press_maybe(
                            (finer >= FINEST_VOXEL_MM)
                                .then_some(Message::Size(SizeMessage::Resample(finer)))
                        ),
                    "Halve the voxel: more detail, more memory",
                ),
                crate::ui::tip(
                    button(text("coarser").size(theme::LABEL_SIZE))
                        .style(theme::tool_button)
                        .on_press_maybe(
                            (coarser <= COARSEST_VOXEL_MM)
                                .then_some(Message::Size(SizeMessage::Resample(coarser)))
                        ),
                    "Double the voxel: less detail, less memory",
                ),
            ]
            .spacing(theme::S2),
        ]
        .spacing(theme::S2)
        .into()
    }

    /// The model's longest side, which entered scales the model to it.
    pub(super) fn working_size(&self) -> crate::ui::Number<'_> {
        let longest = self.longest_mm();
        crate::ui::number(
            &self.drafts,
            WORKING_SIZE_KEY,
            "Print size",
            longest,
            // What the voxel's range refuses is said, and not held to. It has
            // no slider to take a step: a tenth is what it is shown to.
            Spec::millimetres(0.0..=f32::MAX).step(0.1, 1),
            |mm| Message::Size(SizeMessage::Longest(mm)),
        )
        .tip("How long the model's longest side is")
        .typed_only()
        .greyed(self.nothing_to_size())
    }

    /// Why the print size is greyed, when it is.
    fn nothing_to_size(&self) -> Option<&'static str> {
        (self.longest_mm() <= 0.0).then_some("There is no model to size")
    }

    /// The print size, and what the voxel means at it: the second half of
    /// DETAIL, now the head of SIZE AND FACING.
    pub(super) fn print_size_panel(&self) -> Element<'_, Message> {
        let size = self.working_size();
        let greyed = self.nothing_to_size();
        let set = crate::ui::tip_unless(
            button(text("set").size(theme::LABEL_SIZE))
                .style(theme::tool_button)
                .on_press_maybe(greyed.is_none().then_some(Message::Size(SizeMessage::LongestSet))),
            "Scale the model so its longest side is this long",
            greyed,
        );
        column![
            size.trailing(set),
            // Scaling is free and changes no voxel, so the only honest thing to
            // show beside it is what the current resolution MEANS at that size.
            // Without this the field reads as a detail control, which it is not.
            text(self.detail_advice()).size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
        ]
        .spacing(theme::S2)
        .into()
    }
}

#[cfg(test)]
mod working_size_tests {
    use super::*;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    fn longest(app: &Hani) -> f32 {
        let (low, high) = app.doc.active_volume().surface_bounds().expect("a surface");
        (high - low).max_element()
    }

    /// The print size is the body's as it is now: after a stroke, its undo,
    /// and with another body in hand. Entered as it is shown it would
    /// otherwise scale the model.
    #[test]
    fn the_print_size_is_the_size_now() {
        use crate::app::test_support::{centre_of_viewport, press, release};
        let mut app = app();
        app.brush.radius = 12.0;
        app.brush.strength = 1.0;
        app.camera.yaw = 0.0;
        app.camera.pitch = 0.0;
        app.publish_camera();
        let first = app.longest_mm();
        assert_eq!(first, longest(&app));
        for _ in 0..12 {
            press(&mut app, centre_of_viewport());
            release(&mut app);
        }
        let grown = longest(&app);
        assert!(grown > first + 0.5, "the fixture grew nothing: {first} to {grown}");
        assert_eq!(app.longest_mm(), grown, "after a stroke");
        for _ in 0..12 {
            update(&mut app, Message::Undo);
        }
        assert_eq!(longest(&app), first);
        assert_eq!(app.longest_mm(), first, "after its undo");
        let ball = app.doc.active();
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        assert!((longest(&app) - first).abs() > 1.0, "the cube is as long as the ball");
        assert_eq!(app.longest_mm(), longest(&app), "with the cube in hand");
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(ball)));
        assert_eq!(app.longest_mm(), first, "with the ball in hand again");
    }

    /// *set* enters what is typed when it is pressed: it was made with the
    /// button, and lost the digits typed since. With no model it is greyed,
    /// and the field with it.
    #[test]
    fn set_enters_what_is_typed_when_it_is_pressed() {
        use crate::app::pressing::{Screen, stands_down};
        if stands_down("set pressed") {
            return;
        }
        let mut app = app();
        let pressed = {
            let mut screen = Screen::of(app.print_size_panel());
            screen.press("set")
        };
        let typed = app.working_size().typing("30 mm");
        update(&mut app, typed);
        for message in pressed {
            update(&mut app, message);
        }
        assert!((app.longest_mm() - 30.0).abs() < 0.5, "{} mm: {}", app.longest_mm(), app.status);

        let empty = Volume::new(app.doc.voxel_size());
        let body = app.doc.active();
        app.doc.replace_volume(body, empty);
        app.refresh_model_radius();
        assert!(Screen::of(app.print_size_panel()).press("set").is_empty(), "nothing to size");
    }

    /// Scaling is a change to `voxel_size` and nothing else, so the field has
    /// to come through it untouched. If this ever fails, the operation stopped
    /// being free and started resampling.
    #[test]
    fn resizing_scales_the_model_without_touching_a_voxel() {
        let mut app = app();
        let before: Vec<_> = app
            .doc
            .active_volume()
            .brick_coords()
            .map(|c| (c, app.doc.active_volume().sample_voxel(c.origin())))
            .collect();
        let was =
            app.doc.active_volume().surface_bounds().expect("the starting ball has a surface");
        let longest_before = (was.1 - was.0).max_element();
        let voxel_before = app.doc.voxel_size();

        update(&mut app, Message::Size(SizeMessage::Longest(30.0)));

        let now = app.doc.active_volume().surface_bounds().expect("still a surface");
        let longest_after = (now.1 - now.0).max_element();
        assert!(
            (longest_after - 30.0).abs() < 0.5,
            "asked for 30 mm and got {longest_after:.2} mm (from {longest_before:.2})"
        );

        let factor = 30.0 / longest_before;
        assert!(
            (app.doc.voxel_size() - voxel_before * factor).abs() < 1.0e-6,
            "the voxel size should have scaled with the model"
        );
        for (coord, value) in before {
            assert_eq!(
                app.doc.active_volume().sample_voxel(coord.origin()),
                value,
                "a voxel changed, so this resampled instead of rescaling"
            );
        }
    }

    /// What was measured, and the parts drawn apart, are the model's at its
    /// new size.
    #[test]
    fn what_is_up_over_the_model_is_resized_with_it() {
        let mut app = app();
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        let ball = app.doc.bodies().next().expect("a ball").0;
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(ball)));
        app.measure.from = Some(Vec3::new(1.0, 2.0, 3.0));
        app.measure.to = Some(Vec3::new(1.0, 2.0, 7.0));
        app.toggle_explode();
        app.settle_explode();
        let boxes = app.explode.boxes.clone();
        assert_eq!(boxes.len(), 2, "nothing was drawn apart");
        let before = app.explode.view_before.expect("a view to go back to");

        let was = app.doc.voxel_size();
        let bounds = app.doc.active_volume().surface_bounds().expect("a surface");
        app.set_working_size((bounds.1 - bounds.0).max_element() * 0.5);
        let factor = app.doc.voxel_size() / was;
        assert!((factor - 0.5).abs() < 1.0e-6, "resized by {factor}");

        let measured = app.measure.distance().expect("a measurement");
        assert!((measured - 2.0).abs() < 1.0e-5, "{measured} mm");
        for ((_, was), (_, now)) in boxes.iter().zip(&app.explode.boxes) {
            assert!(now.0.distance(was.0 * factor) < 1.0e-4, "{was:?} became {now:?}");
            assert!(now.1.distance(was.1 * factor) < 1.0e-4, "{was:?} became {now:?}");
        }
        let after = app.explode.view_before.expect("a view to go back to");
        assert!((after.1 - before.1 * factor).abs() < 1.0e-3, "{before:?} became {after:?}");
    }

    /// The detail did NOT improve, and the interface must not imply it did.
    #[test]
    fn resizing_buys_no_extra_detail() {
        let mut app = app();
        let bounds = app.doc.active_volume().surface_bounds().expect("a surface");
        let across_before =
            ((bounds.1 - bounds.0).max_element() / app.doc.voxel_size()).round() as i64;

        update(&mut app, Message::Size(SizeMessage::Longest(12.0)));

        let bounds = app.doc.active_volume().surface_bounds().expect("a surface");
        let across_after =
            ((bounds.1 - bounds.0).max_element() / app.doc.voxel_size()).round() as i64;
        assert_eq!(
            across_before, across_after,
            "the model has the same number of voxels across it, whatever size it is"
        );
    }

    /// A size that would push the voxel outside the range the finer and coarser
    /// buttons work in has to be refused, or the model lands somewhere those
    /// buttons can never bring it back from.
    #[test]
    fn a_size_that_would_put_the_voxel_out_of_range_is_refused() {
        let mut app = app();
        let voxel_before = app.doc.voxel_size();

        update(&mut app, Message::Size(SizeMessage::Longest(0.001)));

        assert_eq!(app.doc.voxel_size(), voxel_before, "the model was resized anyway");
        assert!(app.status.contains("could not resize"), "no refusal shown: {}", app.status);
    }

    /// Type `typed` in the working size's field and press *Enter*.
    fn type_a_size(app: &mut Hani, typed: &str) {
        let typing = app.working_size().typing(typed);
        update(app, typing);
        let entered = app.working_size().submitted();
        update(app, entered);
    }

    /// As in every number's field, a unit is no harm (issue 459).
    #[test]
    fn a_size_is_read_past_its_unit() {
        let mut app = app();
        type_a_size(&mut app, "30 mm");
        assert!((app.longest_mm() - 30.0).abs() < 0.5, "{} mm: {}", app.longest_mm(), app.status);
        assert!(app.drafts.is_empty());
    }

    #[test]
    fn nonsense_in_the_field_is_refused_rather_than_parsed_as_zero() {
        let mut app = app();
        let voxel_before = app.doc.voxel_size();
        type_a_size(&mut app, "big");
        assert_eq!(app.doc.voxel_size(), voxel_before);
        // Said, for a number that reads and is no length.
        type_a_size(&mut app, "0");
        assert_eq!(app.doc.voxel_size(), voxel_before);
        assert!(app.status.contains("could not resize"), "{}", app.status);
    }

    /// The radius ceiling at the default voxel size must be **exactly what it
    /// always was**. The voxel rule is there to stop a fine lattice reaching an
    /// unusable brush, not to change the tool anyone is using today.
    #[test]
    fn the_voxel_rule_does_not_touch_the_brush_at_the_default_size() {
        let app = app();
        assert_eq!(app.doc.voxel_size(), VOXEL_SIZE_MM);
        assert_eq!(
            app.max_radius(),
            MAX_RADIUS_MM,
            "100 voxels is 25 mm at the default, above the millimetre ceiling, so nothing moves"
        );
    }

    /// And at a resin lattice it must bite, because the millimetre ceiling
    /// there is 640 voxels of radius -- measured at roughly a quarter of a
    /// second per stamp.
    ///
    /// The lattice is reached with [`Document::rescale`], which multiplies
    /// `voxel_size` and touches no voxel, rather than with `resample`, which
    /// rebuilds the default sphere's narrow band eight times finer.
    /// `max_radius` reads nothing but `doc.voxel_size()`, and `0.25 * 0.125`
    /// is `0.03125` to the bit, so the resample bought this assertion nothing
    /// and was refused rather than merely not chosen: measured on the built
    /// test binary it cost 4.6 s and 2.4 GB of peak RSS for one test, against
    /// 0.08 s and 75 MB through `rescale`. Cargo runs test binaries and their
    /// threads in parallel, so a 2.4 GB spike here is a spike beside the GPU
    /// offscreen suite on a CI runner. If a later change gives `max_radius` a
    /// reason to read actual voxels, this has to become a real resample --
    /// and then say so here.
    #[test]
    fn the_voxel_rule_caps_the_brush_at_a_resin_lattice() {
        let mut app = app();
        app.doc.rescale(0.125, &mut app.history);
        assert!(
            (app.max_radius() - 3.125).abs() < 1.0e-6,
            "expected 100 voxels of radius, got {} mm",
            app.max_radius()
        );

        // And a request past it is actually clamped, not merely reported.
        drop(app.update(Message::Brush(BrushMessage::Radius(MAX_RADIUS_MM))));
        assert!(
            app.brush.radius <= app.max_radius() + 1.0e-6,
            "the slider handed out {} mm past a {} mm ceiling",
            app.brush.radius,
            app.max_radius()
        );
    }

    /// A finer step the pool cannot hold lands on the finest that fits,
    /// rather than refusing with directions to a rung the buttons cannot
    /// reach. The refusal is kept only for when there is nowhere finer left.
    #[test]
    fn a_step_that_does_not_fit_lands_on_the_finest_that_does() {
        let mut app = app();
        // A pool measured at 6M of 11M vertices: one halving would predict
        // 24M, far over, but there is real room above the current size.
        app.shared.set_stats_for_tests(hani_gpu::PoolStats {
            vertices_reserved: 6_000_000,
            indices_reserved: 33_000_000,
            vertex_capacity: 11_000_000,
            index_capacity: 66_000_000,
            ..Default::default()
        });

        update(&mut app, Message::Size(SizeMessage::Resample(VOXEL_SIZE_MM / 2.0)));
        crate::app::test_support::settle_long_work(&mut app);

        let expected = VOXEL_SIZE_MM / (11.0f32 / 6.0).sqrt() * 1.03;
        assert!(
            (app.doc.voxel_size() - expected).abs() < 1.0e-3,
            "expected to land near {expected:.3} mm, landed at {:.3}",
            app.doc.voxel_size()
        );
        assert!(
            app.status.contains("the finest that fits"),
            "the status must say the step was capped: {}",
            app.status
        );
    }

    /// Memory is checked before the pool, because since the pool grew itself
    /// buffers it is no longer the tighter of the two. A step the pool would
    /// happily hold can still be one that walks the machine into swap.
    #[test]
    fn a_step_that_would_exhaust_memory_is_capped_even_when_the_pool_has_room() {
        let mut app = app();
        // Plenty of pool...
        app.shared.set_stats_for_tests(hani_gpu::PoolStats {
            vertices_reserved: 1_000_000,
            indices_reserved: 6_000_000,
            vertex_capacity: hani_gpu::TOTAL_VERTEX_CAPACITY,
            index_capacity: hani_gpu::TOTAL_INDEX_CAPACITY,
            ..Default::default()
        });
        // ...but the ceiling holds half as much again as there is, and one
        // halving would want four times it.
        app.ceiling = app.charged() * 3 / 2;
        let before = app.doc.voxel_size();

        update(&mut app, Message::Size(SizeMessage::Resample(before / 2.0)));
        crate::app::test_support::settle_long_work(&mut app);

        assert!(app.doc.voxel_size() < before, "it should still go finer, just not that fine");
        assert!(app.doc.voxel_size() > before / 2.0, "and not all the way to the requested size");
        assert!(
            app.status.contains("the finest that fits"),
            "the cap should be reported: {}",
            app.status
        );
    }

    /// And when the current size already sits at the fit limit, the refusal
    /// stays a refusal -- there is nowhere finer to land.
    #[test]
    fn at_the_fit_limit_the_refusal_remains() {
        let mut app = app();
        app.shared.set_stats_for_tests(hani_gpu::PoolStats {
            vertices_reserved: 10_800_000,
            indices_reserved: 64_000_000,
            vertex_capacity: 11_000_000,
            index_capacity: 66_000_000,
            ..Default::default()
        });
        let before = app.doc.voxel_size();

        update(&mut app, Message::Size(SizeMessage::Resample(before / 2.0)));

        assert!(!app.long_work.is_running(), "a refused step was begun");
        assert_eq!(app.doc.voxel_size(), before, "there was no room, so nothing should move");
        assert!(app.status.contains("could not resample"), "{}", app.status);
    }

    /// The readout has to name both numbers, because either alone is the
    /// scaling changed no detail, and voxels-across without millimetres cannot
    /// answer "is this enough for my printer".
    #[test]
    fn the_advice_names_both_the_resolution_and_what_it_measures() {
        let app = app();
        let advice = app.detail_advice();
        assert!(advice.contains("voxels wide"), "no voxel count: {advice}");
        assert!(advice.contains("mm across"), "no physical size: {advice}");
        assert!(advice.contains("voxel "), "no voxel size: {advice}");
    }
}
