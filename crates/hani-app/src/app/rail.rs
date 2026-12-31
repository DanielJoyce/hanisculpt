// SPDX-License-Identifier: AGPL-3.0-only

//! The tool rail: the kinds of tool, down the left of the window.
//!
//! `docs/WORKSPACES.md` is the design (stage U3). It was a strip of the
//! eight brush kinds, then the mirror planes, then three modes. Brushes are
//! picked from the palette now, where every one of them is, and the keys 1
//! to 8 pick its first eight; the mirror planes are on the context bar over
//! the viewport. What is left is a kind of tool a button: the brush in
//! hand, upstream's Move and the paint brush (which are not brushes of the
//! palette), the mask, the transform gizmo, Sculpt's cut and Transform's
//! Part (issue 270, piece 3c, `app/part_tool.rs`).
//!
//! Each button keeps the word under its icon, and for the three modes the
//! word is a state, as it was on the strip: "armed" where the cut is about
//! to go off, "blur" where a mask drag will blur, "free" where a transform
//! will not snap. An icon says which tool; the word says whether the next
//! drag will cost the surface anything.

use hani_core::BrushKind;
use iced::widget::{column, container, scrollable};
use iced::{Element, Length, Task};

use super::status::Status;
use super::{Hani, Tool};
use crate::app::{BrushMessage, StudioMessage};
use crate::icon::IconName;
use crate::message::Message;
use crate::theme;

/// How wide the rail is: room for "Transform" at the caption size and the
/// scrollbar. Measured on the screen.
pub(super) const RAIL_WIDTH: f32 = 64.0;

/// A button of the tool rail down the left of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rail {
    /// Whichever brush of the palette is in hand.
    Brush,
    /// Transform's: a part to add is in hand, and a drag sets it down as a
    /// body of its own.
    Place,
    /// A click on the model is a point of a measurement.
    Measure,
    /// Upstream's Move: a drag carries the surface along.
    Move,
    /// The paint brush.
    Paint,
    Mask,
    Transform,
    /// Sculpt's cut, which carves and never parts.
    Cut,
    /// Transform's Part: the ring and the straight line that part a body
    /// in two (issue 270, piece 3c).
    Part,
    /// Nothing in hand: Print's, and it has no button. A left drag turns
    /// the view.
    Look,
}

impl Rail {
    pub const ALL: [Rail; 10] = [
        Rail::Brush,
        Rail::Place,
        Rail::Move,
        Rail::Paint,
        Rail::Mask,
        Rail::Transform,
        Rail::Cut,
        Rail::Part,
        Rail::Look,
        Rail::Measure,
    ];

    /// The word under its icon. Look has no button.
    pub fn name(self) -> &'static str {
        match self {
            Rail::Brush => "Brush",
            Rail::Place => "Place",
            Rail::Measure => "Measure",
            Rail::Move => "Move",
            Rail::Paint => "Paint",
            Rail::Mask => "Mask",
            Rail::Transform => "Gizmo",
            Rail::Cut => "Cut",
            Rail::Part => "Part",
            Rail::Look => "",
        }
    }
}

impl Hani {
    /// Another tool taken up. Pressing the live tool goes back to sculpting,
    /// which is what makes one message cover arming and disarming both.
    pub(super) fn tool_changed(&mut self, tool: Tool) -> Task<Message> {
        // Pressed again, a tool is put down; but not from under
        // measuring or the revolve's axis, which have the press over
        // it: then it is the tool that is wanted.
        let covered = self.measure.armed || self.revolve.armed;
        let tool = if tool == self.tool && !covered { Tool::Sculpt } else { tool };
        // The cut is Sculpt's, Part Transform's and nothing in hand
        // Print's, by whatever road the message came: a key, the
        // rail, a test. See `Workspace::holds`.
        if !self.desk.now.holds(tool) {
            return Task::none();
        }
        // Leaving the gizmo COMMITS, where Escape abandons. That split
        // is the convention every modelling tool already has, and it is
        // the safe way round: choosing another tool is not a statement
        // about the placement, and silently undoing it would throw away
        // work the user can see on screen.
        if self.tool == Tool::Transform && tool != Tool::Transform {
            self.disarm_gizmo(true);
        }
        if tool == Tool::Transform
            && self.gizmo.is_none()
            && let Err(why) = self.arm_gizmo()
        {
            // Refused BEFORE the tool changes, so the strip does not
            // light a mode that has no gizmo under it.
            self.status = Status::refused(why);
            return Task::none();
        }
        // Another tool than measuring and the axis, by whatever road.
        self.put_measuring_down();
        // Over a part in hand, which goes down for either, or the mode
        // would take the part up again and leave the key dead.
        if matches!(tool, Tool::Transform | Tool::Part) {
            self.put_the_part_down_for_a_tool();
        }
        if self.revolve.armed && self.tool == tool {
            self.revolve_changed(crate::app::RevolveMessage::Armed(false));
        }
        // Through the swap so the mask's own numbers are put away and
        // the brush's are brought back, and vice versa. See `owned`.
        self.retool(|app| app.tool = tool);
        self.status = Status::told(match tool {
            Tool::Cut => {
                // Names all three readings, because the shape is
                // inferred and a user who is not told a loop is
                // available will never draw one. The line is named
                // first: it is the default, and it is what the tool
                // did before it learned the other two.
                "cut armed: drag a line and the left of the arrow goes, or draw a \
                 loop around what to remove"
                    .to_string()
            }
            Tool::Part => self.part_armed_status().to_string(),
            Tool::Look => String::new(),
            // With a shape chosen on its strip, the mask draws it
            // (issue 388).
            Tool::Mask => match self.sketch_settings().mask_shape {
                Some(shape) => format!(
                    "mask: draw a {}, ctrl or alt to unprotect, shift to soften",
                    shape.name().to_lowercase()
                ),
                None => "mask: drag to protect, ctrl or alt to unprotect, \
                         shift to soften"
                    .to_string(),
            },
            Tool::Transform => "move: drag an arrow, a square or a ring, snapped to \
                                the voxel and to quarter turns; hold shift for free"
                .to_string(),
            Tool::Sculpt => String::new(),
        });
        Task::none()
    }

    /// Which rail button is lit.
    pub(super) fn rail_lit(&self) -> Rail {
        // Measuring takes the left click from every tool, so it is lit over
        // them; and something to add in hand is Transform's Place.
        if self.measure.armed {
            return Rail::Measure;
        }
        // A part to add is Transform's Place; a shape baked in is a brush
        // of Sculpt's palette.
        if self.tool == Tool::Sculpt && self.inserting() {
            return if self.desk.now == crate::app::Workspace::Transform {
                Rail::Place
            } else {
                Rail::Brush
            };
        }
        match self.tool {
            Tool::Mask => Rail::Mask,
            Tool::Transform => Rail::Transform,
            Tool::Cut => Rail::Cut,
            Tool::Part => Rail::Part,
            Tool::Look => Rail::Look,
            Tool::Sculpt => match self.brush.kind {
                BrushKind::Move => Rail::Move,
                BrushKind::Paint => Rail::Paint,
                _ => Rail::Brush,
            },
        }
    }

    /// What a press on a rail button does.
    pub(super) fn rail_chosen(&mut self, chosen: Rail) -> Task<Message> {
        let to_sculpt = |app: &mut Self| -> Task<Message> {
            if app.tool == Tool::Sculpt {
                iced::Task::none()
            } else {
                app.update(Message::ToolChanged(Tool::Sculpt))
            }
        };
        // Measuring is put down by any other button. A button that is a
        // change of tool leaves it to that, which has to see what is over the
        // tool it is given (`Message::ToolChanged`).
        if matches!(chosen, Rail::Brush | Rail::Place | Rail::Move | Rail::Paint | Rail::Look) {
            self.put_measuring_down();
        }
        match chosen {
            Rail::Measure => {
                // Print has nothing in hand under Measure, as it has
                // nothing in hand without it: the brush put in hand there
                // came back with Print, and the Space card said DRAW (the
                // review of pull request 352, T3).
                let arming = !self.measure.armed;
                let task = if self.desk.now.holds(Tool::Look) {
                    if self.tool == Tool::Look {
                        iced::Task::none()
                    } else {
                        self.update(Message::ToolChanged(Tool::Look))
                    }
                } else {
                    to_sculpt(self)
                };
                iced::Task::batch([
                    task,
                    self.update(Message::Measure(crate::app::MeasureMessage::Armed(arming))),
                ])
            }
            Rail::Place => {
                let task = to_sculpt(self);
                let insert = self.kitbash_insert();
                iced::Task::batch([
                    task,
                    self.update(Message::Add(crate::app::AddMessage::Chosen(Some(insert)))),
                ])
            }
            Rail::Brush => {
                let task = to_sculpt(self);
                // Back from Move or Paint to the brush that was in hand when
                // the rail left it, whole, or the palette's first if there
                // was none. See `app/brush_in_hand.rs`.
                if self.away_from_the_brush() {
                    let again = match self.rail_last_brush.clone() {
                        (Some(held), part) => self.take_up_again(&held, part),
                        (None, part) => {
                            let first = Message::Studio(StudioMessage::PresetChosen(0));
                            let first = self.update(first);
                            if part.is_some() {
                                self.add_changed(crate::app::AddMessage::Chosen(part));
                            }
                            first
                        }
                    };
                    return iced::Task::batch([task, again]);
                }
                task
            }
            Rail::Move | Rail::Paint => {
                // The shaping bench's brush in hand is kept, whole, for the
                // Brush button to take up again. Paint's own brush is
                // Paint's to keep (`app/brush_in_hand.rs`).
                if !self.away_from_the_brush()
                    && self.bench() == super::picture_in_hand::Bench::Shaping
                {
                    // A part taken up again over Move or Paint has that
                    // under it, which is no brush to come back to: the one
                    // kept before it stays, now under this part.
                    let under = self.brush_under();
                    let held = if matches!(under.kind, BrushKind::Move | BrushKind::Paint) {
                        let was = self.rail_last_brush.0.take();
                        was.map(|was| super::brush_in_hand::Held {
                            part_from: under.part_from,
                            ..was
                        })
                    } else {
                        Some(under)
                    };
                    self.rail_last_brush = (held, self.inserts.what);
                }
                let task = to_sculpt(self);
                let kind = if chosen == Rail::Move { BrushKind::Move } else { BrushKind::Paint };
                // In hand already, under the mask or as the workspace gave
                // it back, it stays the kept brush it was taken up as.
                if self.brush.kind == kind && !self.inserting() {
                    return task;
                }
                iced::Task::batch([task, self.update(Message::Brush(BrushMessage::Kind(kind)))])
            }
            Rail::Mask => self.update(Message::ToolChanged(Tool::Mask)),
            Rail::Transform => {
                self.put_the_part_down_for_a_tool();
                self.update(Message::ToolChanged(Tool::Transform))
            }
            Rail::Cut => self.update(Message::ToolChanged(Tool::Cut)),
            Rail::Part => {
                // Transform's alone; the rail of no other has it, and a
                // message from elsewhere is refused (`Workspace::allows`).
                if self.desk.now != crate::app::Workspace::Transform {
                    return iced::Task::none();
                }
                // Part with a part in hand would otherwise be Place again at
                // once (`keep_to_the_mode` lights Place over it).
                self.put_the_part_down_for_a_tool();
                self.update(Message::ToolChanged(Tool::Part))
            }
            // Print's nothing in hand: never on a rail, lit when nothing else
            // is (`Workspace::first_tool`).
            Rail::Look => {
                if self.tool == Tool::Look {
                    iced::Task::none()
                } else {
                    self.update(Message::ToolChanged(Tool::Look))
                }
            }
        }
    }

    /// Whether Move or Paint is in hand, and not a part over it, which is
    /// the Brush button's own ([`Hani::rail_lit`]).
    fn away_from_the_brush(&self) -> bool {
        !self.inserting() && matches!(self.brush.kind, BrushKind::Move | BrushKind::Paint)
    }

    /// The part in hand in Transform put down for another of its tools (the
    /// gizmo, Part, the revolve's axis), and kept for Place to take up again:
    /// put away as every part is ([`Hani::put_the_part_away`]), and remembered.
    pub(super) fn put_the_part_down_for_a_tool(&mut self) {
        if self.inserting() {
            self.desk.memory[crate::app::Workspace::Transform as usize].insert = self.inserts.what;
            self.put_the_part_away();
        }
    }

    /// The Cut button's tip: Sculpt's cut carves, and that is all it does
    /// since issue 270, piece 3c: what it cuts off goes, and with Ctrl it
    /// is masked instead (`Hani::apply_sketch`). The ring and the line that
    /// parts are Part's ([`Self::part_tip`]).
    pub(super) fn cut_tip(&self) -> &'static str {
        "What a line or a loop cuts off goes; with Ctrl it is masked  C"
    }

    /// The Part button's tip, in Transform: what Part does in the way it is
    /// set to (issue 269 item 2, and review of pull request 337, which
    /// asked it of the cut).
    ///
    /// - The ring: a ring round a part, and then *Split in two* or *Part
    ///   with pegs* (`app/ring_cut.rs`). Nothing is taken away.
    /// - The line: one straight line, and the body is two, with keys on a
    ///   cut face wide enough for one (`Hani::part_along`, `PartPlan`); a
    ///   thin one is left to glue.
    pub(super) fn part_tip(&self) -> &'static str {
        if self.ring_cut.way == super::ring_cut::CutWay::Ring {
            "A ring round a part, then Split in two or Part with pegs  C"
        } else {
            "A line across the body parts it in two, with keys where the cut is wide enough  C"
        }
    }

    /// The rail itself.
    pub(super) fn rail(&self) -> Element<'_, Message> {
        let lit = self.rail_lit();
        // Shift, or a pen's button set to smooth, as the stroke under way
        // took it at its press. See `app/shift_smooths.rs`.
        let smoothing = self.smoothing();
        let button_of = |which: Rail| -> Element<'static, Message> {
            let on = lit == which;
            let name = which.name();
            // What it does where its word does not say it, and the word in
            // place of its name while it is lit, or none.
            let (icon, tip, lit_word): (IconName, Option<&'static str>, Option<&'static str>) =
                match which {
                    // While shift is held every stroke smooths, so the button
                    // says so, as the strip's Smooth lit up for it.
                    // The icon is the kind of the brush in hand, so the button
                    // says which brush the palette has lit.
                    Rail::Brush => (
                        IconName::for_brush(match self.brush.kind {
                            BrushKind::Move | BrushKind::Paint => BrushKind::Draw,
                            kind => kind,
                        }),
                        None,
                        smoothing.then_some("smooth"),
                    ),
                    Rail::Place => {
                        (IconName::Plus, Some("A drag on the model sets the part down"), None)
                    }
                    Rail::Measure => (
                        IconName::Ruler,
                        Some("The distance between two points you click"),
                        Some("on"),
                    ),
                    Rail::Move => (IconName::BrushMove, Some("A drag carries the surface"), None),
                    Rail::Paint => (IconName::BrushPaint, None, smoothing.then_some("smooth")),
                    Rail::Mask => (
                        IconName::Mask,
                        Some("Protects what it covers  M"),
                        Some(if smoothing { "blur" } else { "on" }),
                    ),
                    Rail::Transform => (
                        IconName::Gizmo,
                        Some("Move, turn and scale the body  W"),
                        Some(if smoothing { "free" } else { "snap" }),
                    ),
                    Rail::Cut => (IconName::CutPlane, Some(self.cut_tip()), Some("armed")),
                    Rail::Part => (IconName::Split, Some(self.part_tip()), Some("armed")),
                    // On no rail, so never drawn.
                    Rail::Look => (IconName::Info, None, None),
                };
            let made = crate::ui::captioned_button(icon, lit_word.filter(|_| on).unwrap_or(name))
                .drawing(crate::ui::Drawing::Tool)
                .lit(on)
                .on_press(Message::RailChosen(which));
            match rail_tip(name, tip, on && lit_word.is_some()) {
                Some(said) => made.tip(said).into(),
                None => made.into(),
            }
        };
        let buttons = self
            .desk
            .now
            .rail()
            .iter()
            .copied()
            .fold(column![].spacing(theme::S2), |assembled, which| {
                assembled.push(button_of(which))
            });
        container(scrollable(buttons).height(Length::Fill))
            .padding(theme::S2)
            .width(Length::Fixed(RAIL_WIDTH))
            .height(Length::Fill)
            .style(theme::tool_strip)
            .into()
    }
}

/// What a button of the rail says on hover: its tip, and first its name while
/// another word stands in the name's place.
fn rail_tip(name: &str, tip: Option<&str>, unnamed: bool) -> Option<String> {
    match (unnamed, tip) {
        (false, tip) => tip.map(str::to_string),
        (true, None) => Some(name.to_string()),
        (true, Some(tip)) => {
            let (first, rest) = tip.split_at(1);
            Some(format!("{name}: {}{rest}", first.to_lowercase()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{RingMessage, Workspace, WorkspaceMessage};

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    fn press(app: &mut Hani, which: Rail) {
        drop(app.update(Message::RailChosen(which)));
    }

    /// Lit, a button whose word is "armed" or "on" says on hover which it is.
    #[test]
    fn a_word_in_a_names_place_leaves_the_name_in_the_tip() {
        assert_eq!(rail_tip("Brush", None, false), None);
        assert_eq!(rail_tip("Brush", None, true).as_deref(), Some("Brush"));
        assert_eq!(rail_tip("Mask", Some("Protects  M"), false).as_deref(), Some("Protects  M"));
        let said = rail_tip("Mask", Some("Protects  M"), true);
        assert_eq!(said.as_deref(), Some("Mask: protects  M"));
    }

    /// Every rail button lights itself when pressed, from any other one,
    /// and the Brush button brings back the palette's brush that was in
    /// hand before Move or Paint.
    #[test]
    fn each_rail_button_lights_itself_and_brush_comes_back() {
        let mut app = app();
        app.page = None;
        // A brush of the palette other than the first, so coming back to
        // the first would not pass for coming back to it.
        drop(app.update(Message::Studio(StudioMessage::PresetChosen(3))));
        let held = app.lit();
        assert_eq!(held, Some(3));
        // The brush under the modes: what the rail lights when a mode is
        // put down again.
        let mut under = Rail::Brush;
        let note = |app: &Hani, under: &mut Rail| {
            if matches!(app.rail_lit(), Rail::Brush | Rail::Move | Rail::Paint) {
                *under = app.rail_lit();
            }
        };
        for from in [Rail::Move, Rail::Paint, Rail::Mask, Rail::Cut, Rail::Brush] {
            for to in [Rail::Move, Rail::Paint, Rail::Mask, Rail::Cut, Rail::Brush] {
                press(&mut app, from);
                assert_eq!(app.rail_lit(), from, "{from:?} did not light itself");
                note(&app, &mut under);
                press(&mut app, to);
                // Pressing a mode that is up puts it down, as its key does,
                // and the brush that was in hand under it is lit again.
                if from == to && matches!(to, Rail::Mask | Rail::Cut) {
                    assert_eq!(app.rail_lit(), under, "{to:?} pressed twice stayed up");
                } else {
                    assert_eq!(app.rail_lit(), to, "{from:?} then {to:?} lit the wrong one");
                }
                note(&app, &mut under);
            }
        }
        press(&mut app, Rail::Paint);
        press(&mut app, Rail::Brush);
        let back = app.lit();
        assert_eq!(back, Some(3), "Brush did not bring back the brush in hand");
    }

    /// The Part button's tip names the way Part is set to, Ring or Line,
    /// with Alt held and without, and never Alt, which changes nothing
    /// (issue 269, item 2); the Cut button's names the line and never the
    /// ring, which Sculpt's cut never draws. Cut is on Sculpt's rail alone
    /// and Part on Transform's alone. What each tip claims of a cut is
    /// held to what the cut then does by
    /// `ring_cut::tests::the_cut_tip_says_what_the_cut_then_does`.
    ///
    /// It meant until issue 270, piece 3c, that the Cut button's tip named
    /// the way, in Sculpt and in Print, whose rails both had Cut: eight
    /// tips. It is four of Part's and two of Cut's now.
    #[test]
    fn the_cut_tip_names_the_way_in_hand() {
        use super::super::ring_cut::CutWay;
        let mut seen = 0;
        for workspace in
            [Workspace::Sculpt, Workspace::Transform, Workspace::Paint, Workspace::Print]
        {
            assert_eq!(
                workspace.rail().contains(&Rail::Cut),
                workspace == Workspace::Sculpt,
                "{workspace:?}"
            );
            assert_eq!(
                workspace.rail().contains(&Rail::Part),
                workspace == Workspace::Transform,
                "{workspace:?}"
            );
            for way in [CutWay::Ring, CutWay::Line] {
                for alt in [false, true] {
                    let mut app = app();
                    app.page = None;
                    drop(app.update(Message::Workspace(WorkspaceMessage::Chosen(workspace))));
                    press(&mut app, Rail::Part);
                    drop(app.update(Message::Ring(RingMessage::Way(way))));
                    app.alt = alt;
                    let tip = match workspace {
                        Workspace::Sculpt => app.cut_tip(),
                        Workspace::Transform => app.part_tip(),
                        _ => continue,
                    };
                    let names = match (workspace, way) {
                        (Workspace::Transform, CutWay::Ring) => "ring",
                        _ => "line",
                    };
                    assert!(tip.contains(names), "{workspace:?}, {way:?}: {tip:?}");
                    if workspace == Workspace::Sculpt {
                        assert!(!tip.contains("ring"), "Sculpt's cut tip names a ring: {tip:?}");
                    }
                    assert!(!tip.contains("Alt"), "{workspace:?}, {way:?}: {tip:?}");
                    assert!(tip.ends_with("  C"), "{tip:?}");
                    seen += 1;
                }
            }
        }
        assert_eq!(seen, 8, "Cut is on Sculpt's rail and Part on Transform's");
    }

    /// What arming a tool writes to the status line has no em-dash in it:
    /// the move hint of the Transform tool had one (issue 269).
    #[test]
    fn a_tool_hint_has_no_em_dash() {
        for (workspace, tool, opens) in [
            (Workspace::Sculpt, Tool::Cut, "cut armed"),
            (Workspace::Transform, Tool::Part, "part armed"),
            (Workspace::Sculpt, Tool::Mask, "mask:"),
            (Workspace::Transform, Tool::Transform, "move:"),
        ] {
            let mut app = app();
            app.page = None;
            drop(app.update(Message::Workspace(WorkspaceMessage::Chosen(workspace))));
            // A tool already up is put down by its own message first.
            if app.tool == tool {
                drop(app.update(Message::ToolChanged(tool)));
            }
            drop(app.update(Message::ToolChanged(tool)));
            assert_eq!(app.tool, tool, "{tool:?} was not armed in {workspace:?}");
            assert!(app.status.starts_with(opens), "{tool:?} said {:?}", app.status);
            assert!(!app.status.contains('\u{2014}'), "{tool:?} said {:?}", app.status);
        }
    }
}
