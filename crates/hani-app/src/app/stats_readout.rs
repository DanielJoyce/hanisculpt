// SPDX-License-Identifier: AGPL-3.0-only

//! What the frame stats say over the viewport, while they are open: the frame,
//! the model, the history, and where the time went (`app/phases.rs`).

use iced::Element;
use iced::widget::{column, text};

use super::Hani;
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
