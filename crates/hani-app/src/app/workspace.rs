// SPDX-License-Identifier: AGPL-3.0-only

//! Workspaces: Sculpt, Transform, Paint and Print, and moving between them
//! and back.
//!
//! `docs/WORKSPACES.md` is the design (stage U4), and the maintainer's
//! decisions of 2026-11-25 are its frame: four workspaces, Print one of
//! them, the keys 1 to 8 picking the first eight of the open workspace's
//! library.
//!
//! A workspace changes what the rail, the bar and the dock offer, and what
//! a left drag on the model does. It does not change the document: the
//! camera, the bodies, which is chosen, the mask, the mirror planes and the
//! one undo history are the same whichever is open, and a switch touches
//! none of them. Each workspace remembers its own tool, its dock's tab and
//! which of its sections are open, so Sculpt, then Paint, then Sculpt again
//! lands where it was left.

use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Element, Length, Task};

use super::brush_in_hand::Held;
use super::dropped_drag::Ending;
use super::folds::{Block, Panel};
use super::picture_in_hand::Bench;
use super::status::Status;
use super::{Hani, Tool};
use crate::app::{
    AddMessage, MeasureMessage, OutlinerMessage, PanelSection, Rail, RevolveMessage, StudioMessage,
};
use crate::message::Message;
use crate::theme;

/// What a workspace keeps while another is open.
#[derive(Debug, Clone, Copy)]
pub(super) struct Memory {
    /// The rail's lit button when it was left: put back on the way in.
    pub rail: Option<Rail>,
    /// The thing to add that was in hand in Transform.
    pub insert: Option<super::Insert>,
    /// How that part goes on, of Transform's and of Sculpt's: each its own
    /// (issue 332).
    pub setup: super::adding::PartSetup,
    pub tab: DockTab,
    pub expanded: [bool; PanelSection::ALL.len()],
}

impl Memory {
    /// What a workspace starts with: its Pick tab, and each panel open or
    /// shut as `PanelSection::open_by_default` says for it. Held in memory
    /// only; nothing of the dock is kept in a file.
    pub fn new(workspace: Workspace) -> Self {
        Self {
            rail: None,
            insert: None,
            setup: super::adding::PartSetup::default(),
            tab: DockTab::Pick,
            expanded: PanelSection::ALL.map(|which| which.open_by_default(workspace)),
        }
    }
}

/// Where the window is: the open workspace, the one before it, and what
/// each remembers.
#[derive(Debug, Clone, Copy)]
pub(super) struct Desk {
    pub now: Workspace,
    pub last: Workspace,
    pub memory: [Memory; Workspace::ALL.len()],
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            now: Workspace::default(),
            last: Workspace::default(),
            memory: Workspace::ALL.map(Memory::new),
        }
    }
}

impl Workspace {
    /// The rail's buttons in this mode, in order. Paint has no button
    /// for painting: painting is what Paint does when neither the mask nor
    /// a measurement is up. Print has none for having nothing in hand.
    ///
    /// Sculpt's Cut carves and Transform's Part parts, and neither is on
    /// the other's rail (issue 270, piece 3c). Print cuts nothing.
    pub(super) fn rail(self) -> &'static [Rail] {
        match self {
            Workspace::Sculpt => &[Rail::Brush, Rail::Move, Rail::Mask, Rail::Cut, Rail::Measure],
            Workspace::Transform => &[Rail::Transform, Rail::Place, Rail::Part, Rail::Measure],
            Workspace::Paint => &[Rail::Mask, Rail::Measure],
            Workspace::Print => &[Rail::Measure],
        }
    }

    /// Every tool the mode may have lit: its rail's, Paint's painting and
    /// Print's nothing in hand, which have no button.
    pub(super) fn tools(self) -> &'static [Rail] {
        match self {
            Workspace::Paint => &[Rail::Paint, Rail::Mask, Rail::Measure],
            Workspace::Print => &[Rail::Look, Rail::Measure],
            other => other.rail(),
        }
    }

    /// Whether a tool may be taken up in this mode at all: the cut only in
    /// Sculpt, Part only in Transform, nothing in hand only in Print. The
    /// one place each is asked, whatever sent the message (a key, the
    /// rail, the memory of a workspace, a test). The brush, the mask and
    /// the gizmo are not held to it here: `keep_to_the_mode` and the keys
    /// (`Workspace::allows`) keep those to their modes.
    pub(super) fn holds(self, tool: Tool) -> bool {
        match tool {
            Tool::Cut => self == Workspace::Sculpt,
            Tool::Part => self == Workspace::Transform,
            Tool::Look => self == Workspace::Print,
            Tool::Sculpt | Tool::Mask | Tool::Transform => true,
        }
    }

    /// The tool a mode opens with the first time, and falls back to when
    /// what is lit is none of its own.
    fn first_tool(self) -> Rail {
        match self {
            Workspace::Sculpt => Rail::Brush,
            Workspace::Transform => Rail::Transform,
            Workspace::Paint => Rail::Paint,
            // Print is for measuring and looking, and opens with nothing in
            // hand: a left drag turns the view (issue 270, piece 3c). It
            // opened measuring until 2026-11-27, and then measuring came back
            // every time a cut was made or measuring was put down, since this
            // is what Print falls back to: "Measure seems to be stuck on all
            // the time in print mode", the maintainer found. It opened with
            // the cut, which parted there, until piece 3c moved parting to
            // Transform's Part.
            Workspace::Print => Rail::Look,
        }
    }

    /// What a key means in this mode, before it is asked whether the mode
    /// allows it: C is the cut in Sculpt and Part in Transform (issue 270,
    /// piece 3c). Part is taken up by its rail button's road, which puts a
    /// part in hand down first, as the Gizmo button does; by the tool's
    /// message alone, `keep_to_the_mode` would take Place up again.
    pub(super) fn key_in(self, message: Message) -> Message {
        match message {
            Message::ToolChanged(Tool::Cut) if self == Workspace::Transform => {
                Message::RailChosen(Rail::Part)
            }
            other => other,
        }
    }

    /// Whether a key's message belongs to this mode. W is Transform's; C
    /// is Sculpt's, and Transform's as Part (`Workspace::key_in`), and
    /// nothing in Paint or Print; M is Sculpt's and Paint's; grouping
    /// bodies is Transform's. Anything else goes everywhere.
    pub(super) fn allows(self, message: &Message) -> bool {
        match message {
            Message::ToolChanged(Tool::Transform) => self == Workspace::Transform,
            Message::ToolChanged(tool @ (Tool::Cut | Tool::Part | Tool::Look)) => self.holds(*tool),
            Message::RailChosen(Rail::Part) => self == Workspace::Transform,
            Message::ToolChanged(Tool::Mask) => {
                matches!(self, Workspace::Sculpt | Workspace::Paint)
            }
            Message::Outliner(OutlinerMessage::Grouped)
            | Message::Outliner(OutlinerMessage::Ungrouped) => self == Workspace::Transform,
            _ => true,
        }
    }

    /// Where the palette's tiles of this workspace's library begin, and
    /// how many there are: the keys 1 to 8 index into them. `None` for a
    /// workspace whose library is not the palette's.
    pub(super) fn palette_places(self) -> Option<std::ops::Range<usize>> {
        let named = |heading: &str| {
            super::presets::groups().find(|(group, _)| *group == heading).map(|(_, at)| at)
        };
        match self {
            Workspace::Sculpt => named("Sculpt"),
            Workspace::Transform => named("Add"),
            Workspace::Paint | Workspace::Print => None,
        }
    }
}

/// The pane of the dock that scrolls: whichever tab is forward. One pane,
/// so its place is kept from one tab to the next.
const DOCK_PANE: &str = "dock-pane";

/// Bring the head of the dock's pane into view.
///
/// For a control that puts something first on a tab and brings the tab
/// forward: the pane keeps the place it was scrolled to, on every tab and
/// in whichever mode (it is one pane for all of them), and what was asked
/// for would come up out of sight above it. Seen on a screen on
/// 2026-11-30: with the brushes scrolled down in Sculpt, the chip for a
/// folder's soft joins brought the Inspector forward part way down, and
/// SOFT JOINS was above the pane's top. The two such controls are that
/// chip, to the Model tab (Layers in Paint), and View > Lighting, to the
/// Scene tab.
pub(super) fn dock_to_its_head() -> Task<Message> {
    iced::widget::operation::snap_to(DOCK_PANE, scrollable::RelativeOffset::START)
}

/// A workspace of the window: what the rail, the bar and the dock offer.
/// See `app/workspace.rs` and `docs/WORKSPACES.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Workspace {
    #[default]
    Sculpt,
    Transform,
    Paint,
    Print,
}

impl Workspace {
    pub const ALL: [Workspace; 4] =
        [Workspace::Sculpt, Workspace::Transform, Workspace::Paint, Workspace::Print];

    pub fn label(self) -> &'static str {
        match self {
            Workspace::Sculpt => "Sculpt",
            Workspace::Transform => "Transform",
            Workspace::Paint => "Paint",
            Workspace::Print => "Print",
        }
    }

    /// Its key, as the switcher's tooltip says it.
    pub fn key(self) -> &'static str {
        match self {
            Workspace::Sculpt => "Ctrl 1",
            Workspace::Transform => "Ctrl 2",
            Workspace::Paint => "Ctrl 3",
            Workspace::Print => "Ctrl 4",
        }
    }
}

/// The tabs of the dock (issue 270, piece 2): what the workspace offers to
/// pick from, the tool in hand, the model (in Paint its layers), and the
/// scene it is seen in. See `docs/WORKSPACES.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockTab {
    /// What the workspace offers to pick from, named for what is in it.
    #[default]
    Pick,
    /// The settings of the brush or the part in hand.
    Tool,
    /// The bodies as a whole. In Paint, the layers and the coats.
    Model,
    /// What the model is seen in.
    Scene,
}

impl DockTab {
    pub const ALL: [DockTab; 4] = [DockTab::Pick, DockTab::Tool, DockTab::Model, DockTab::Scene];

    /// The tabs a workspace has, in order. Print has no Tool tab: nothing
    /// in hand there has settings of its own.
    pub fn of(workspace: Workspace) -> &'static [DockTab] {
        match workspace {
            Workspace::Print => &[DockTab::Pick, DockTab::Model, DockTab::Scene],
            _ => &Self::ALL,
        }
    }

    /// The tab's name in a workspace: the Pick tab is named for what is in
    /// it, and Paint's Model tab is its layers.
    pub fn label(self, workspace: Workspace) -> &'static str {
        match (self, workspace) {
            (DockTab::Pick, Workspace::Sculpt) => "Brushes",
            (DockTab::Pick, Workspace::Transform) => "Parts",
            (DockTab::Pick, Workspace::Paint) => "Paints",
            (DockTab::Pick, Workspace::Print) => "Export",
            (DockTab::Tool, _) => "Tool",
            (DockTab::Model, Workspace::Paint) => "Layers",
            (DockTab::Model, _) => "Model",
            (DockTab::Scene, _) => "Scene",
        }
    }
}

/// Which workspace is open, and which tab of the dock.
#[derive(Debug, Clone)]
pub enum WorkspaceMessage {
    /// Open a workspace. See `app/workspace.rs`.
    Chosen(Workspace),
    /// Back to the workspace before this one: Tab.
    Back,
    /// A tab of the dock.
    TabChosen(DockTab),
}

impl Hani {
    /// What a message of the workspaces does.
    pub(super) fn workspace_changed(&mut self, message: WorkspaceMessage) -> Task<Message> {
        match message {
            WorkspaceMessage::Chosen(which) => return self.enter_workspace(which),
            WorkspaceMessage::Back => return self.enter_workspace(self.desk.last),
            // Only a tab the workspace has: Print has no Tool tab.
            WorkspaceMessage::TabChosen(tab) => {
                if crate::app::DockTab::of(self.desk.now).contains(&tab) {
                    self.desk.memory[self.desk.now as usize].tab = tab;
                }
            }
        }
        Task::none()
    }

    /// Open a workspace, keeping what the one being left had.
    pub(super) fn enter_workspace(&mut self, to: Workspace) -> Task<Message> {
        if to == self.desk.now {
            return iced::Task::none();
        }
        // One change of tool, from the one in hand in the workspace left to
        // the one in hand in the workspace entered, whatever is taken up
        // and put down between: each tool's own radius, falloff and
        // strength are put away and brought out once, and none is first
        // taken up on the way (issue 585). See `app/tool_own.rs`.
        self.retool(|app| app.workspace_entered(to))
    }

    /// [`Self::enter_workspace`], within one change of tool.
    fn workspace_entered(&mut self, to: Workspace) -> Task<Message> {
        let from = self.desk.now;
        // A stroke is not carried from one workspace's brush to another's,
        // nor any other drag. See `app/dropped_drag.rs`.
        self.end_the_drag(Ending::Dropped);
        // Nor a sketch up in Edit, which the mask can carry from Sculpt to
        // Paint with the mask still in hand (issue 388). See
        // `app/sketching.rs`.
        self.drop_the_sketch();
        // A ring proposed, or being dragged, is Part's in Transform, and
        // goes with no undo entry and nothing left on screen (issue 270,
        // piece 3c). See `app/part_tool.rs`.
        self.drop_the_ring();
        // A shape placed in Sculpt is joined in Sculpt, before the workspace
        // is another: in Transform it is not. See `app/placed.rs`.
        if self.placing_in().is_some() {
            self.done_placing();
        }
        let rail = self.rail_lit();
        let expanded = self.expanded;
        let insert = self.inserts.what;
        // The brush in hand is the bench's being left, whole, or the one
        // under the part in hand: read now, before anything of the change
        // touches it. See `app/brush_in_hand.rs`.
        let was = self.brush_under();
        let crossed = Bench::of(from) != Bench::of(to);
        let leaving = &mut self.desk.memory[from as usize];
        leaving.rail = Some(rail);
        leaving.expanded = expanded;
        // Transform's part is Place's, and Sculpt's a shape baked in: each
        // is its own workspace's to take up again.
        if matches!(from, Workspace::Transform | Workspace::Sculpt) {
            leaving.insert = insert;
            leaving.setup = self.inserts.part_setup();
        }
        let mut tasks = Vec::new();
        // What was being added is put away in the workspace it was in hand
        // in: put away under the next one's name, Place's part would be
        // Sculpt's, and join a shape that waits (`app/placed.rs`).
        if self.inserts.what.is_some() {
            tasks.push(self.update(Message::Add(AddMessage::Chosen(None))));
        }
        self.desk.last = from;
        self.desk.now = to;
        self.expanded = self.desk.memory[to as usize].expanded;
        // What a left drag does belongs to the workspace: measuring and the
        // revolve's axis are put down on the way out of any, so neither is
        // left armed under another workspace's tools. The revolve is only
        // to be had in Transform (issue 266).
        if self.measure.armed {
            tasks.push(self.update(Message::Measure(MeasureMessage::Armed(false))));
        }
        if self.revolve.armed {
            tasks.push(self.update(Message::Revolve(RevolveMessage::Armed(false))));
        }
        if matches!(to, Workspace::Transform | Workspace::Sculpt) {
            self.inserts.set_part_setup(self.desk.memory[to as usize].setup);
            self.refresh_turn_picture();
        }
        // The bench entered has its own brush back, before the rail takes
        // its tool up, so that the tool is taken up over it; and again
        // after, over whatever the tool's way in did to it.
        let entering = if crossed {
            // The first time Paint is opened its brush is made from the
            // shaping brush.
            let first = Held::paint_from(&was);

            self.studio.other.replace(was).unwrap_or(first)
        } else {
            was
        };
        self.take_back(&entering);
        let tool = self.desk.memory[to as usize]
            .rail
            .filter(|rail| to.tools().contains(rail))
            .unwrap_or(to.first_tool());
        tasks.push(self.rail_chosen_in(tool));
        let part = match to {
            Workspace::Sculpt => self.desk.memory[to as usize].insert,
            _ => None,
        };
        // Sculpt left with no part in hand has none again, whatever the
        // rail's way in took up: a tool the rail does not offer there (the
        // paint brush, by a message) falls back to Brush, which takes up
        // the brush kept under it with its part.
        if to == Workspace::Sculpt && part.is_none() && self.inserts.what.is_some() {
            tasks.push(self.update(Message::Add(AddMessage::Chosen(None))));
        }
        tasks.push(self.take_up_again(&entering, part));
        // A part taken up puts measuring down, and here it is Measure that
        // the workspace was left with, over the part.
        if tool == Rail::Measure && !self.measure.armed {
            self.measure_changed(MeasureMessage::Armed(true));
        }
        self.status = Status::told(format!("{} workspace", to.label()));
        // The shape read ahead of the first stamp. See
        // `app/shape_reading.rs`.
        if to == Workspace::Paint {
            self.read_the_shape_ahead();
        }
        iced::Task::batch(tasks)
    }

    /// After every message: what the open mode does with a drag stays the
    /// mode's.
    ///
    /// - A part taken up in Transform puts the gizmo down, so a drag sets
    ///   it down.
    /// - In Transform and in Print a drag never strokes the field: when a
    ///   tool of theirs puts itself down (Part is one shot, the gizmo can
    ///   be refused, measuring is put down) and the brush would be what is
    ///   left, the mode's own first tool is taken up, or measuring if that
    ///   is refused. Only the gizmo is ever refused: Print's first tool,
    ///   nothing in hand, never is, so Print never falls back to measuring.
    /// - In Paint a drag never strokes the field either, Shift held or not:
    ///   Shift blends paint there (`app/shift_smooths.rs`). Paint's tools
    ///   are painting, the mask and measuring (`Workspace::tools`), and
    ///   nothing in it offers a brush of the palette. One could be left in
    ///   hand all the same.
    ///   Paint remembers the mask as its tool, and come back to with the
    ///   mask up, the brush under the mask was Sculpt's: the mask put down
    ///   left it in hand, and a drag sculpted (issue 265; *Rivets*, Paint,
    ///   Mask, Sculpt, Paint, Mask, by the messages on `e3a8520`). Whatever
    ///   leaves a tool in hand that is not Paint's, the paint brush is
    ///   taken up.
    /// - None of this while the revolve's axis is up: a drag draws its
    ///   profile, whatever is in hand (issue 389).
    ///
    /// Asked once a message, of the tool it ends with, and not of one it
    /// passes through: Measure put down for Part was armed again before Part
    /// was in hand, on a body the gizmo is refused for, and had Part's drag
    /// (issue 721).
    ///
    /// The tool taken up here is nobody's press, so its hint is not written
    /// over what the message said, `before` being the status line as it was
    /// before it (issue 327).
    pub(super) fn keep_to_the_mode(&mut self, before: &Status) -> Task<Message> {
        if self.keeping {
            return iced::Task::none();
        }
        self.keeping = true;
        let said = (!self.status.is_none() && !self.status.is(before)).then(|| self.status.clone());
        let now = self.desk.now;
        let mut task = iced::Task::none();
        // A part taken up in Transform, from its palette or by a key, is
        // set down by a drag: the gizmo goes down so the drag reaches it.
        if now == Workspace::Transform && self.inserting() && self.tool != Tool::Sculpt {
            task = self.update(Message::ToolChanged(Tool::Sculpt));
        }
        // Not while the revolve's axis is up: a drag draws its profile,
        // and measuring taken up would have the press first.
        if matches!(now, Workspace::Transform | Workspace::Print | Workspace::Paint)
            && !self.revolve.armed
            && !now.tools().contains(&self.rail_lit())
        {
            task = iced::Task::batch([task, self.rail_chosen_in(now.first_tool())]);
            if !now.tools().contains(&self.rail_lit()) {
                task = iced::Task::batch([task, self.rail_chosen_in(Rail::Measure)]);
            }
        }
        self.keeping = false;
        if let Some(said) = said {
            self.status = said;
        }
        task
    }

    /// A rail button, pressed by the workspace on the way in rather than
    /// by a hand: a mode already up is left up rather than put down.
    fn rail_chosen_in(&mut self, tool: Rail) -> Task<Message> {
        if self.rail_lit() == tool {
            return iced::Task::none();
        }
        self.rail_chosen(tool)
    }

    /// The thing to add that Transform's Place button takes up: the one in
    /// hand when Transform was left, or a ball.
    pub(super) fn kitbash_insert(&self) -> super::Insert {
        self.desk.memory[Workspace::Transform as usize]
            .insert
            .unwrap_or(super::Insert::Shape(hani_core::solid::Form::Ball))
    }

    /// A key from 1 to 8: the open workspace's library's brush of that
    /// place, if it has one.
    pub(super) fn library_key(&mut self, index: usize) -> Task<Message> {
        match self.desk.now {
            Workspace::Sculpt | Workspace::Transform => {
                // The brush the user put on this key, or the palette's own
                // in that place; found on the palette by its name, so a
                // brush added before it does not move the key. See
                // `app/keys.rs`.
                let Some(place) = self.keyed_place(index) else {
                    return iced::Task::none();
                };
                self.update(Message::Studio(StudioMessage::PresetChosen(place)))
            }
            // The rack in hand's paints. See `app/rack.rs`.
            Workspace::Paint => {
                self.rack_key(index);
                iced::Task::none()
            }
            Workspace::Print => iced::Task::none(),
        }
    }

    /// The name of the palette's brush in the open mode's place `key`,
    /// which is what a key nobody has set picks.
    fn default_key_name(&self, key: usize) -> Option<String> {
        let places = self.desk.now.palette_places()?;
        if key >= places.len() {
            return None;
        }
        let palette = self.studio.presets.palette();
        palette.get(places.start + key).map(|(preset, _)| preset.name.clone())
    }

    /// The names of the open mode's palette places 1 to 8, for the keys.
    fn default_key_names(&self) -> Vec<Option<String>> {
        (0..super::keys::KEYS).map(|key| self.default_key_name(key)).collect()
    }

    /// Where on the palette the brush on `key` is, in the open mode.
    pub(super) fn keyed_place(&self, key: usize) -> Option<usize> {
        let defaults = self.default_key_names();
        let name = self.keys.name(self.desk.now, key, |at| defaults.get(at).cloned().flatten())?;
        let palette = self.studio.presets.palette();
        palette.iter().position(|(preset, _)| preset.name == name)
    }

    /// Which key picks the palette's brush at `place` in the open mode.
    pub(super) fn key_of_place(&self, place: usize) -> Option<usize> {
        let palette = self.studio.presets.palette();
        let name = palette.get(place)?.0.name.clone();
        let defaults = self.default_key_names();
        self.keys.key_of(self.desk.now, &name, |at| defaults.get(at).cloned().flatten())
    }

    /// Put the brush whose key row is up on `key`, and keep the keys.
    pub(super) fn put_on_key(&mut self, key: usize) {
        let Some(place) = self.key_menu.take() else {
            return;
        };
        let palette = self.studio.presets.palette();
        let Some(name) = palette.get(place).map(|(preset, _)| preset.name.clone()) else {
            return;
        };
        let defaults = self.default_key_names();
        let mode = self.desk.now;
        self.keys.put(mode, key, &name, |at| defaults.get(at).cloned().flatten());
        self.keep_keys(format!("{name} is on the key {}", key + 1));
    }

    /// The key of the brush whose key row is up, if a user put it there.
    pub(super) fn key_to_clear(&self) -> Option<usize> {
        let key = self.key_of_place(self.key_menu?)?;
        self.keys.is_set(self.desk.now, key).then_some(key)
    }

    /// Whether a user has put a brush on any key of the open mode.
    pub(super) fn keys_set(&self) -> bool {
        (0..super::keys::KEYS).any(|key| self.keys.is_set(self.desk.now, key))
    }

    /// That key back to the palette's own brush, and keep the keys.
    pub(super) fn clear_key(&mut self) {
        let Some(key) = self.key_to_clear() else {
            return;
        };
        self.key_menu = None;
        let defaults = self.default_key_names();
        let own = |at: usize| defaults.get(at).cloned().flatten();
        self.keys.clear(self.desk.now, key, own);
        let said = match own(key) {
            Some(name) => format!("{name} is on the key {}", key + 1),
            None => format!("nothing is on the key {}", key + 1),
        };
        self.keep_keys(said);
    }

    /// Every key of the open mode back to the palette's own.
    pub(super) fn reset_keys(&mut self) {
        self.key_menu = None;
        self.keys.reset(self.desk.now);
        self.keep_keys("the keys pick the palette's own brushes".to_string());
    }

    fn keep_keys(&mut self, said: String) {
        self.status = match self.keys.save(&self.places) {
            Ok(()) => Status::told(said),
            Err(why) => Status::refused(crate::files::not_kept("the keys", why)),
        };
    }

    /// The switcher in the title bar.
    pub(super) fn workspace_switcher(&self) -> Element<'_, Message> {
        let choices = Workspace::ALL.into_iter().fold(row![].spacing(2), |assembled, which| {
            let on = which == self.desk.now;
            assembled.push(crate::ui::tip(
                button(text(which.label()).size(theme::LABEL_SIZE))
                    .padding(iced::Padding { top: 3.0, bottom: 3.0, left: 12.0, right: 12.0 })
                    .style(if on { theme::tool_button_active } else { theme::window_control })
                    .on_press(Message::Workspace(WorkspaceMessage::Chosen(which))),
                which.key(),
            ))
        });
        container(choices).padding(2).style(theme::groove).into()
    }

    /// The dock down the right: the workspace's tabs (Pick, Tool, Model or
    /// Layers, and Scene; Print has no Tool), and the bodies under them.
    pub(super) fn dock(&self) -> Element<'_, Message> {
        let now = self.desk.now;
        let tab = self.desk.memory[now as usize].tab;
        let tabs =
            DockTab::of(now).iter().copied().fold(row![].spacing(theme::S1), |assembled, which| {
                let on = which == tab;
                assembled.push(
                    button(text(which.label(now)).size(theme::LABEL_SIZE).color(if on {
                        theme::TEXT
                    } else {
                        theme::TEXT_MUTE
                    }))
                    .padding(iced::Padding { top: 2.0, bottom: 4.0, left: 6.0, right: 6.0 })
                    .style(if on { theme::tool_button } else { theme::section_heading })
                    .on_press(Message::Workspace(WorkspaceMessage::TabChosen(which))),
                )
            });
        let body =
            column(self.dock_blocks(now, tab).into_iter().map(Element::from)).spacing(theme::S4);
        container(
            column![
                tabs,
                scrollable(
                    container(body)
                        .padding(iced::Padding { right: theme::S4, ..iced::Padding::ZERO })
                )
                .id(DOCK_PANE)
                .height(Length::Fill),
                // The bodies, under every tab: which part a stroke, a coat,
                // a move or a cut goes to is chosen here in every mode.
                // Shut, it is its heading, with its view buttons on it. See
                // `docs/WORKSPACES.md`.
                Element::from(self.bodies_block()),
            ]
            .spacing(theme::S3),
        )
        .padding(theme::PANEL_PADDING)
        .width(Length::Fixed(self.dock_width()))
        .height(Length::Fill)
        .style(theme::panel)
        .into()
    }

    /// The bodies list at the foot of every mode's dock: a heading that
    /// folds, beside it the SOLO badge and the view buttons, and the list.
    /// The badge and the buttons are there with the list shut.
    pub(super) fn bodies_block(&self) -> Panel<'_> {
        // Explode and Solo active, in every mode, on the heading so that
        // they are there with the list shut. See `app/explode.rs`.
        self.fold(
            PanelSection::Bodies,
            self.solo_badge(PanelSection::Bodies),
            Some(self.hierarchy_view_buttons()),
            || self.bodies_panel(),
        )
    }

    /// What is on a tab of the dock in a workspace, in order, BODIES under
    /// them aside.
    pub(super) fn dock_blocks(&self, now: Workspace, tab: DockTab) -> Vec<Block<'_>> {
        let panels = match tab {
            DockTab::Pick => return self.library(now),
            // See `app/tool_tab.rs`.
            DockTab::Tool => return self.tool_tab(now),
            // See `app/model_tab.rs`.
            DockTab::Model => self.model_tab(now),
            // See `app/scene_tab.rs`.
            DockTab::Scene => self.scene_tab(),
        };
        panels.into_iter().map(Block::Panel).collect()
    }

    /// What a workspace offers to pick from.
    pub(super) fn library(&self, now: Workspace) -> Vec<Block<'_>> {
        match now {
            Workspace::Sculpt => self.palette_blocks(),
            Workspace::Transform => {
                let mut blocks = self.palette_blocks();
                blocks.extend(self.adding_library().into_iter().map(Block::Panel));
                // A body made by drawing, beside the bodies taken up whole,
                // and last, so that nothing above it moves when it opens
                // (issue 270, piece 3b). See `app/revolve.rs`.
                blocks.push(self.section(PanelSection::Revolve, || self.revolve_panel()).into());
                blocks
            }
            Workspace::Paint => vec![
                // The library is the rack. See `app/rack.rs`. PAINT IN HAND
                // was under it until issue 270, piece 4 took it to the Tool
                // tab (`app/tool_tab.rs`).
                self.section(PanelSection::Rack, || self.rack_panel()).into(),
            ],
            Workspace::Print => self.export_panels().into_iter().map(Block::Panel).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::KeysMessage;
    use hani_core::BrushKind;
    use proptest::prelude::*;

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.page = None;
        app
    }

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// The parts of the document and the view that no switch may touch,
    /// written out so two can be compared.
    fn kept(app: &Hani) -> String {
        let volume = app.doc.active_volume();
        let samples: Vec<f32> = [
            glam::Vec3::ZERO,
            glam::Vec3::new(9.0, 0.0, 0.0),
            glam::Vec3::new(0.0, 9.9, 0.0),
            glam::Vec3::new(3.0, -4.0, 8.0),
        ]
        .iter()
        .map(|at| volume.sample_world(*at))
        .collect();
        format!(
            "{:?} {:?} {:?} {:?} {} {} {} {:?}",
            app.camera.target,
            (app.camera.distance, app.camera.yaw),
            app.symmetry_settings(),
            app.doc.active(),
            app.doc.node_count(),
            app.history.can_undo(),
            app.history.can_redo(),
            samples,
        )
    }

    fn workspace() -> impl Strategy<Value = Option<Workspace>> {
        prop_oneof![
            Just(Some(Workspace::Sculpt)),
            Just(Some(Workspace::Transform)),
            Just(Some(Workspace::Paint)),
            Just(Some(Workspace::Print)),
            // Tab: back to the one before.
            Just(None),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// Any run of switches, by the switcher or by Tab, leaves the
        /// camera, the mirror planes, the bodies, the field and the undo
        /// history as they were.
        #[test]
        fn no_switch_changes_the_document(path in proptest::collection::vec(workspace(), 1..10)) {
            let mut app = app();
            // A mirror plane on first, so there is a setting to keep.
            update(&mut app, Message::SymmetryAxisToggled(hani_core::MirrorAxis::X));
            let before = kept(&app);
            for step in path {
                update(&mut app, match step {
                    Some(to) => Message::Workspace(WorkspaceMessage::Chosen(to)),
                    None => Message::Workspace(WorkspaceMessage::Back),
                });
                prop_assert_eq!(&kept(&app), &before);
                prop_assert!(app.desk.now.tools().contains(&app.rail_lit()),
                    "{:?} lit {:?}, which it does not have", app.desk.now, app.rail_lit());
            }
        }
    }

    /// Sculpt, then Paint, then Sculpt: the palette's brush in hand, the
    /// tab and an open section come back.
    #[test]
    fn a_workspace_is_found_as_it_was_left() {
        let mut app = app();
        update(&mut app, Message::Studio(StudioMessage::PresetChosen(4)));
        update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Model)));
        let form = app.expanded[PanelSection::Reshape as usize];
        update(&mut app, Message::SectionToggled(PanelSection::Reshape));
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
        assert_eq!(app.rail_lit(), Rail::Paint);
        assert_eq!(app.brush.kind, BrushKind::Paint);
        assert_eq!(app.desk.memory[Workspace::Paint as usize].tab, DockTab::Pick);
        update(&mut app, Message::Workspace(WorkspaceMessage::Back));
        assert_eq!(app.desk.now, Workspace::Sculpt);
        assert_eq!(app.rail_lit(), Rail::Brush);
        assert_eq!(app.lit(), Some(4), "the brush in hand did not come back");
        assert_eq!(app.desk.memory[Workspace::Sculpt as usize].tab, DockTab::Model);
        assert_eq!(app.expanded[PanelSection::Reshape as usize], !form);
    }

    /// Transform takes something to add up on the way in and puts it away
    /// on the way out, so a drag in Sculpt is a stroke again; going back
    /// takes the same thing up.
    #[test]
    fn transform_holds_its_part_and_only_there() {
        let mut app = app();
        assert!(!app.inserting());
        // Transform opens on the gizmo, and Place takes a part up as a body
        // of its own.
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        assert_eq!(app.rail_lit(), Rail::Transform);
        update(&mut app, Message::RailChosen(Rail::Place));
        assert!(app.inserting(), "Place took nothing up");
        assert!(app.inserts.separate, "a part in Transform was baked in");
        assert_eq!(app.rail_lit(), Rail::Place);
        let box_ = super::super::Insert::Shape(hani_core::solid::Form::Box);
        update(&mut app, Message::Add(AddMessage::Chosen(Some(box_))));
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        assert!(!app.inserting(), "Sculpt kept Transform's part in hand");
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        assert_eq!(app.inserts.what, Some(box_));
        // The gizmo puts the part down and Place takes the same one up.
        update(&mut app, Message::RailChosen(Rail::Transform));
        assert!(!app.inserting());
        update(&mut app, Message::RailChosen(Rail::Place));
        assert_eq!(app.inserts.what, Some(box_));
    }

    /// A shape chosen in Sculpt is baked into the body, and the same shape
    /// chosen in Transform is a body of its own.
    #[test]
    fn the_mode_says_baked_in_or_its_own_body() {
        let mut app = app();
        let ball = super::super::Insert::Shape(hani_core::solid::Form::Ball);
        update(&mut app, Message::Add(AddMessage::Chosen(Some(ball))));
        assert!(!app.inserts.separate, "a shape in Sculpt is not baked in");
        assert_eq!(app.rail_lit(), Rail::Brush);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        update(&mut app, Message::Add(AddMessage::Chosen(Some(ball))));
        assert!(app.inserts.separate, "a part in Transform is baked in");
        assert_eq!(app.rail_lit(), Rail::Place, "a part taken up left the gizmo up");
    }

    /// The keys that belong to one mode do nothing in another, and C arms
    /// what cuts where there is one: Sculpt's cut, which carves, Transform's
    /// Part, which parts, and nothing in Paint or Print, with Alt held or
    /// not.
    ///
    /// It meant until issue 270, piece 3c, that a cut parted in Print and
    /// never in Sculpt, Alt held or not, by `parting_cut()`. That asked the
    /// workspace at the release; the tool in hand says it now, and this
    /// holds the tool C takes up in each.
    #[test]
    fn keys_and_the_cut_follow_the_mode() {
        let key = |character: &str| Message::KeyPressed {
            key: iced::keyboard::Key::Character(character.into()),
            modifiers: iced::keyboard::Modifiers::default(),
        };
        let mut app = app();
        update(&mut app, key("w"));
        assert_ne!(app.tool, Tool::Transform, "W raised the gizmo in Sculpt");
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        update(&mut app, key("m"));
        assert_ne!(app.tool, Tool::Mask, "M masked in Transform");
        for (workspace, armed) in [
            (Workspace::Sculpt, Some(Tool::Cut)),
            (Workspace::Transform, Some(Tool::Part)),
            (Workspace::Paint, None),
            (Workspace::Print, None),
        ] {
            for alt in [false, true] {
                let mut app = self::app();
                update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
                let before = app.tool;
                app.alt = alt;
                update(&mut app, key("c"));
                match armed {
                    Some(tool) => assert_eq!(app.tool, tool, "C in {workspace:?}, Alt {alt}"),
                    None => assert_eq!(app.tool, before, "C took something up in {workspace:?}"),
                }
                assert!(workspace.holds(app.tool), "C in {workspace:?} left {:?}", app.tool);
            }
        }
        // And in Print a drag never strokes: what is lit is Print's.
        let mut app = self::app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
        assert!(Workspace::Print.tools().contains(&app.rail_lit()));
    }

    /// Print opens with nothing in hand, and comes back to it: measuring
    /// put down, by its button or by Escape, leaves nothing in hand, not
    /// measuring again. Found by the maintainer on 2026-11-27: "Measure
    /// seems to be stuck on all the time in print mode".
    ///
    /// It meant until issue 270, piece 3c, that Print opened with the cut
    /// and came back to it. Print cuts nothing now; the rule it held, that
    /// Measure does not stick, is the same.
    #[test]
    fn print_opens_with_nothing_in_hand_and_measuring_put_down_leaves_it() {
        let escape = Message::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            modifiers: iced::keyboard::Modifiers::default(),
        };
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
        assert_eq!(app.tool, Tool::Look, "Print did not open with nothing in hand");
        assert!(!app.measure.armed, "Print opened measuring");
        assert_eq!(Workspace::Print.rail(), &[Rail::Measure]);
        update(&mut app, Message::RailChosen(Rail::Measure));
        assert!(app.measure.armed, "Measure did not arm");
        assert_eq!(app.rail_lit(), Rail::Measure, "Measure pressed did not light");
        update(&mut app, Message::RailChosen(Rail::Measure));
        assert!(!app.measure.armed, "Measure pressed again stayed on");
        assert_eq!(app.tool, Tool::Look, "measuring put down left {:?} in hand", app.tool);
        assert_ne!(app.rail_lit(), Rail::Measure, "Measure stuck");
        update(&mut app, Message::RailChosen(Rail::Measure));
        update(&mut app, escape);
        assert!(!app.measure.armed, "Escape left Measure on");
        assert_eq!(app.tool, Tool::Look, "Escape left {:?} in hand", app.tool);
    }

    /// Measure in Print keeps nothing in hand under it, whatever road Print
    /// is entered by: Measure taken up, Sculpt, and Print again, which takes
    /// Measure up again as it was left. Measure put the brush in hand, as
    /// it does in Sculpt, and the brush came back to Print with it: the
    /// Space card said DRAW (the review of pull request 352, T3).
    #[test]
    fn measure_in_print_keeps_nothing_in_hand() {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
        update(&mut app, Message::RailChosen(Rail::Measure));
        assert!(app.measure.armed, "Measure did not arm");
        assert_eq!(app.tool, Tool::Look, "Measure put {:?} in hand in Print", app.tool);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
        assert_eq!(app.tool, Tool::Look, "Print came back with {:?} in hand", app.tool);
        assert_ne!(app.live_tool_label(), "DRAW", "the Space card names the brush in Print");
        // And Sculpt's Measure still puts the brush in hand there.
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(&mut app, Message::ToolChanged(Tool::Mask));
        update(&mut app, Message::RailChosen(Rail::Measure));
        assert_eq!(app.tool, Tool::Sculpt, "Measure in Sculpt left {:?} in hand", app.tool);
    }

    /// The keys 1 to 8 pick from the open workspace's library: the
    /// palette's Sculpt group, its Add group, the paint's touches.
    #[test]
    fn the_number_keys_follow_the_workspace() {
        let mut app = app();
        update(&mut app, Message::Keys(KeysMessage::Library(2)));
        assert_eq!(app.lit(), Some(2));
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
        update(&mut app, Message::Keys(KeysMessage::Library(2)));
        assert_eq!(app.painting.colour, app.painting.rack.rack().paints[2].rgb);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        update(&mut app, Message::Keys(KeysMessage::Library(2)));
        let places =
            Workspace::Transform.palette_places().expect("Transform's library is the palette's");
        assert_eq!(app.lit(), Some(places.start + 2));
        // Print has no library of brushes: a key there does nothing.
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
        let before = kept(&app);
        update(&mut app, Message::Keys(KeysMessage::Library(0)));
        assert_eq!(kept(&app), before);
    }

    /// Tab goes back to the workspace before, and under a card does
    /// nothing.
    #[test]
    fn tab_goes_back_and_a_card_holds_it() {
        let tab = Message::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
            modifiers: iced::keyboard::Modifiers::default(),
        };
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
        update(&mut app, tab.clone());
        assert_eq!(app.desk.now, Workspace::Sculpt);
        update(&mut app, tab.clone());
        assert_eq!(app.desk.now, Workspace::Paint);
        update(&mut app, Message::ShortcutsOpened);
        update(&mut app, tab);
        assert_eq!(app.desk.now, Workspace::Paint, "Tab went past a card");
    }

    /// A brush right clicked and put on a key is what that key picks,
    /// in that mode only, and the tile shows its number; two keyed brushes
    /// put on each other's keys swap.
    #[test]
    fn a_brush_put_on_a_key_is_picked_by_it() {
        let mut app = app();
        let place_of = |app: &Hani, name: &str| {
            app.studio.presets.palette().iter().position(|(preset, _)| preset.name == name)
        };
        let strips = place_of(&app, "Clay strips").expect("Clay strips is on the palette");
        update(&mut app, Message::Keys(KeysMessage::MenuOpened(strips)));
        update(&mut app, Message::Keys(KeysMessage::Put(0)));
        assert!(app.key_menu.is_none(), "the key row stayed up");
        assert_eq!(app.key_of_place(strips), Some(0));
        update(&mut app, Message::Keys(KeysMessage::Library(0)));
        assert_eq!(app.lit(), Some(strips), "the key 1 did not pick it");
        // Clay is on 2; put it on 1 and Clay strips goes to 2.
        let clay = place_of(&app, "Clay").expect("Clay");
        update(&mut app, Message::Keys(KeysMessage::MenuOpened(clay)));
        update(&mut app, Message::Keys(KeysMessage::Put(0)));
        assert_eq!(app.key_of_place(clay), Some(0));
        assert_eq!(app.key_of_place(strips), Some(1));
        // Transform's keys are its own.
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        assert_eq!(app.key_of_place(clay), None);
    }

    /// A key cleared picks the palette's own brush again, and another brush
    /// can then be put on it; every key of a mode goes back at once, and
    /// another mode's stay. A brush on the key the palette gives it has
    /// nothing to clear (issue 268).
    #[test]
    fn a_key_is_cleared_and_all_of_them_and_taken_by_another_brush() {
        let mut app = app();
        let place_of = |app: &Hani, name: &str| {
            app.studio.presets.palette().iter().position(|(preset, _)| preset.name == name)
        };
        let named = |app: &Hani| {
            (0..super::super::keys::KEYS).map(|key| app.keyed_place(key)).collect::<Vec<_>>()
        };
        let usual = named(&app);
        let strips = place_of(&app, "Clay strips").expect("Clay strips");
        let clay = place_of(&app, "Clay").expect("Clay");
        let clear = |app: &mut Hani, place: usize| {
            update(app, Message::Keys(KeysMessage::MenuOpened(place)));
            update(app, Message::Keys(KeysMessage::Cleared));
        };
        assert!(!app.keys_set());
        clear(&mut app, clay);
        assert!(app.key_menu.is_some(), "a brush with no key of its own was cleared");
        assert_eq!(named(&app), usual);

        update(&mut app, Message::Keys(KeysMessage::MenuOpened(strips)));
        update(&mut app, Message::Keys(KeysMessage::Put(0)));
        clear(&mut app, strips);
        assert!(app.key_menu.is_none(), "the key row stayed up");
        assert_eq!(named(&app), usual, "{}", app.status);
        update(&mut app, Message::Keys(KeysMessage::MenuOpened(clay)));
        update(&mut app, Message::Keys(KeysMessage::Put(0)));
        assert_eq!(app.key_of_place(clay), Some(0));

        // Reset is the open mode's.
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        update(&mut app, Message::Keys(KeysMessage::Reset));
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        assert_eq!(app.key_of_place(clay), Some(0), "another mode's keys were reset");
        update(&mut app, Message::Keys(KeysMessage::Reset));
        assert_eq!(named(&app), usual);
        assert!(!app.keys_set());
    }

    /// Ctrl with 1 to 4 picks a workspace; the bare digits stay the
    /// library's.
    #[test]
    fn ctrl_and_a_digit_is_a_workspace() {
        for (index, which) in Workspace::ALL.into_iter().enumerate() {
            let digit = (index + 1).to_string();
            assert!(matches!(
                crate::viewport::shortcut(&digit, true, false, false),
                Some(Message::Workspace(WorkspaceMessage::Chosen(chosen))) if chosen == which
            ));
            assert!(matches!(
                crate::viewport::shortcut(&digit, false, false, false),
                Some(Message::Keys(KeysMessage::Library(at))) if at == index
            ));
        }
    }
}
