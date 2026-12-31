// SPDX-License-Identifier: AGPL-3.0-only

//! What the frame stats say over the viewport, while they are open: the frame,
//! the model, the history, and where the time went (`app/phases.rs`);
//! and the card that says the mesh pool is full.

use iced::Element;
use iced::widget::{button, column, container, opaque, text};

use super::Hani;
use crate::app::ViewMessage;
use crate::message::Message;
use crate::theme;

impl Hani {
    /// What history is holding, for the stats readout: asked of the history
    /// as the line is drawn, so that no change to it can leave the line
    /// behind (issue 655).
    pub(super) fn history_line(&self) -> String {
        let history = self.history.stats();
        let history_mb = history.bytes as f64 / (1024.0 * 1024.0);
        format!(
            "history {} undo / {} redo   {history_mb:.1} MB of {} MB{}{}",
            history.undo_entries,
            history.redo_entries,
            history.budget_bytes / (1024 * 1024),
            // Only when there is one, because a deleted body is the
            // uncommon case and a permanent "+ 0 MB" would read as noise --
            // but while history IS holding one, the number it holds is not
            // in the figure to its left and has its own allowance.
            if history.reclaim_bytes > 0 {
                format!(
                    "   + {:.1} MB of {} MB deleted",
                    history.reclaim_bytes as f64 / (1024.0 * 1024.0),
                    history.reclaim_budget_bytes / (1024 * 1024)
                )
            } else {
                String::new()
            },
            if history.dropped > 0 {
                format!("   {} dropped", history.dropped)
            } else {
                String::new()
            }
        )
    }

    /// What the stats readout says: frame rate, frame time, triangles, bricks,
    /// resident memory and what history is holding.
    pub(super) fn stats_readout(&self, pool: hani_gpu::PoolStats) -> Element<'_, Message> {
        let volume_mb = self.doc_stats.resident_bytes as f64 / (1024.0 * 1024.0);
        let pool_mb =
            (pool.vertices as f64 * 24.0 + pool.triangles as f64 * 12.0) / (1024.0 * 1024.0);

        let lines = vec![
            // Or idle, when no frames are asked for. See `app/redraw.rs`.
            self.frame_rate_said(),
            format!(
                "edit {:5.3} ms   remesh {:5.3} ms   {} stamps   {} dirty   (load {:.0} ms)",
                self.perf.edit_ms,
                self.perf.remesh_ms,
                self.perf.stamps,
                self.perf.dirty_bricks,
                self.perf.load_ms
            ),
            format!(
                "{} triangles   {} drawn / {} culled / {} hidden bricks",
                pool.triangles, pool.drawn, pool.culled, pool.hidden
            ),
            // Where the last frame's time went and the worst of the last
            // second, phase by phase. See `app/phases.rs`.
            self.phase_line("last ", self.phases.last()),
            self.phase_line("worst", self.phases.worst()),
            format!(
                "brush {}   mirror {}   radius {:.2} mm",
                self.effective_brush().kind,
                self.symmetry_settings().label(),
                self.brush.radius
            ),
            format!(
                "{} meshed bricks   pen {}",
                pool.bricks,
                match self.tablet.devices().first() {
                    Some(device) => format!("{:.2} ({})", self.perf.pressure, device.name),
                    None => self.tablet.describe(),
                }
            ),
            format!(
                "{} dense + {} uniform bricks   {volume_mb:.1} MB volume   {pool_mb:.1} MB mesh",
                self.doc_stats.dense_bricks, self.doc_stats.uniform_bricks
            ),
            self.history_line(),
        ];

        lines
            .into_iter()
            .fold(column![].spacing(2), |stacked, line| {
                stacked.push(text(line).size(theme::TEXT_SIZE_SMALL).font(theme::MONO))
            })
            .into()
    }

    /// One line of the readout's phase timings.
    fn phase_line(&self, label: &str, frame: super::phases::Frame) -> String {
        use super::phases::Phase;
        format!(
            "{label} pick {:.2}  edit {:.2}  mesh {:.2}  after {:.2}  ring {:.2}  end {:.2}  \
             view {:.2}  upload {:.2} ({} bricks, {} KB)  draw {:.2} ms",
            frame.of(Phase::Pick),
            frame.of(Phase::Edit),
            frame.of(Phase::Remesh),
            frame.of(Phase::After),
            frame.of(Phase::Overlay),
            frame.of(Phase::Finish),
            frame.of(Phase::View),
            frame.of(Phase::Upload),
            frame.uploaded,
            frame.uploaded_bytes / 1024,
            frame.of(Phase::Encode),
        )
    }
}

/// That part of the model is not on the screen, since the mesh pool is full,
/// and what frees space in it. Drawn whether the readout is open or not.
pub(super) fn pool_full_card<'a>(pool: hani_gpu::PoolStats) -> Element<'a, Message> {
    // What frees space is named, because the obvious remedy does not
    // work: hiding a body is a draw-time skip and it keeps every slice
    // it holds. A user reading "the pool is full" and reaching for the
    // eye would see the count stay exactly where it is.
    //
    // **And there are two ways to be full, which need different
    // sentences.** The allocator never splits or merges blocks and it
    // is the bump watermark, not what is live, that fails a request --
    // so an editing session that only ever SHRINKS meshes walks the
    // watermark up while the live total falls. Thirty trims measures
    // 1.45x on the render bench. In that state "delete a body or
    // resample coarser" is advice about a problem the user does not
    // have: there is room, it is just stranded, and only a full rebuild
    // of the view gets it back.
    let fragmented = pool.vertices_watermark > (pool.vertices as u64).saturating_mul(5) / 4;
    let remedy = if fragmented {
        "the pool is fragmented by editing, not full"
    } else {
        "delete a body or resample coarser (hiding one frees nothing)"
    };
    let warning =
        format!("MESH POOL FULL: {} bricks missing from the view\n{remedy}", pool.overflowed);
    let card =
        column![text(warning).size(theme::TEXT_SIZE_SMALL).font(theme::MONO).color(theme::ERROR)]
            .spacing(theme::S2);
    // **The remedy is a button, and only in the state it answers.**
    // This used to say "reopen the file to recover it", which is advice
    // to close a document with unsaved work in order to fix a display
    // problem -- and the fix is three statements the application can do
    // in place. Offered only when the pool is FRAGMENTED: on a pool
    // that is genuinely full a rebuild is a multi-second freeze that
    // refuses exactly the same bricks again, so there the sentence
    // above is the whole answer and a button would be a trap.
    //
    // **`opaque`, but only in the state that has a button.** The
    // button captures its own bounds; the card's PADDING does not, and
    // a press that lands a few pixels off a button the banner is
    // inviting you to hit would fall straight through to the shader and
    // carve a divot out of the model behind it. That is this project's
    // own recorded gotcha, and it is why `mask_card` is wrapped.
    //
    // Only when fragmented, so the warning-without-a-button keeps
    // exactly the fall-through behaviour it has today: making a region
    // of the viewport unsculptable is a real cost, and it is worth
    // paying only where there is something to click.
    if fragmented {
        opaque(
            container(
                card.push(crate::ui::tip(
                    button(text("Rebuild view").size(theme::CAPTION_SIZE))
                        .padding(theme::S1)
                        .style(theme::tool_button)
                        .on_press(Message::View(ViewMessage::Rebuilt)),
                    "Mesh every body again from its voxels",
                )),
            )
            .padding(theme::S3)
            .style(theme::overlay_card),
        )
    } else {
        container(card).padding(theme::S3).style(theme::overlay_card).into()
    }
}
