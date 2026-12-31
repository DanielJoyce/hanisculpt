// SPDX-License-Identifier: AGPL-3.0-only

//! The workbench: somewhere to try a brush that is not the model.
//!
//! A brush is made by changing
//! its settings and seeing what a stroke of it does, and the only thing
//! there was to stroke was the work. On the workbench the document is set
//! aside, whole, and a piece that does not matter takes its place: a ball,
//! or a copy of the body in hand, for a brush that is being made for that
//! body's kind of surface. Everything works there as it does anywhere,
//! undo included. Leaving puts the document back exactly as it was, and
//! the brush that was made comes back in hand.
//!
//! # The document is set aside, and not edited and undone
//!
//! Trying a brush on the model and undoing it afterwards is what a user
//! does without this, and it costs them their redo, a place in an undo
//! history that has an end, and the nerve to press hard. So the workbench
//! does not touch the document at all: it, its undo history, where it is
//! saved, whether it has unsaved work and the view of it are lifted out of
//! the application and held ([`Bench`]), and put back on the way out.
//!
//! # Nothing that is for keeping happens here
//!
//! Saving, exporting, opening, importing, a new sculpt and closing the
//! window, from the File menu or from the browser's shelf, recovering the
//! crash net and installing an update are about the document, and with a
//! test piece standing where the document was they would save the test
//! piece under the document's name or ask whether to discard work that is
//! not the work. Each of them first leaves the workbench
//! ([`leaves_the_bench`], answered for every message in
//! `app/message_class.rs`) and then does what it does. The crash net is
//! not written while the workbench is up, for the same reason.

use glam::Vec3;
use hani_core::{Document, History, Volume};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length, Task};

use super::status::Status;
use super::{Hani, MODEL_RADIUS_MM};
use crate::camera::OrbitCamera;
use crate::message::Message;
use crate::theme;

/// What is on the workbench to try a brush on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// A ball the size a new sculpt starts at.
    Ball,
    /// A copy of the body that was in hand.
    Copy,
}

/// The document, set aside while the workbench is up.
pub(super) struct Bench {
    pub(super) doc: super::lost_card::Lendable,
    history: History,
    camera: OrbitCamera,
    /// Which one it is (`Hani::document`).
    pub(super) document: u64,
    /// These two are also set by a save that is answered with the bench up
    /// (`app/saving.rs`).
    pub(super) unsaved: bool,
    pub(super) project_path: Option<std::path::PathBuf>,
    /// The shapes placed in it that could not be joined, which wait there
    /// (`app/placed.rs`).
    placed: Vec<super::placed::Placed>,
    piece: Piece,
}

/// Whether a message is about the document as something to keep, and so
/// has to find the document where it expects it. See the module
/// documentation.
pub(super) fn leaves_the_bench(message: &Message) -> bool {
    message.class().leaves_the_bench()
}

/// The bench's two buttons, the same words in the panel and over the view.
const FRESH: &str = "A fresh piece";
const BACK: &str = "Back to the model";

/// The workbench's controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkbenchMessage {
    /// Set the document aside and put a piece to try a brush on in its
    /// place.
    Opened(crate::app::Piece),
    /// Throw the piece away for a fresh one.
    Fresh,
    /// Put the document back.
    Left,
}

impl Hani {
    /// Whether the workbench is up, and what is in the document's place is
    /// a piece to try a brush on.
    pub(super) fn on_the_bench(&self) -> bool {
        self.bench.is_some()
    }

    /// Whether the document has work not saved: its own flag where the
    /// workbench has set it aside, since what is done to the piece is
    /// never kept. Work in a save not yet down is in no file, and counts
    /// (`app/saving.rs`), and so does work let go and not yet replaced
    /// (`app/let_go.rs`).
    pub(super) fn document_unsaved(&self) -> bool {
        self.document_marked() || self.saves.hold_a_change() || self.let_go_of_a_change()
    }

    /// Whether the title bar marks what is on the screen as not saved.
    pub(super) fn marked_unsaved(&self) -> bool {
        if self.on_the_bench() { self.unsaved } else { self.document_unsaved() }
    }

    pub(super) fn workbench_changed(&mut self, message: WorkbenchMessage) -> Task<Message> {
        match message {
            WorkbenchMessage::Opened(piece) => self.enter_workbench(piece),
            WorkbenchMessage::Fresh => match self.bench.as_ref().map(|bench| bench.piece) {
                Some(piece) => self.enter_workbench(piece),
                None => Task::none(),
            },
            WorkbenchMessage::Left => self.leave_workbench(),
        }
    }

    /// A piece to try a brush on: a ball at the document's own voxel size,
    /// so that a brush behaves on it as it will on the model, or a copy of
    /// the document's body in hand.
    fn test_piece(&self, piece: Piece) -> Volume {
        // The document is the one set aside, if the workbench is up.
        let doc = self.bench.as_ref().map_or(&self.doc, |bench| &bench.doc);
        match piece {
            Piece::Ball => super::starting_ball::ball(doc.voxel_size(), MODEL_RADIUS_MM),
            Piece::Copy => doc.active_volume().duplicated(glam::IVec3::ZERO),
        }
    }

    /// Put a test piece where the document is, setting the document aside
    /// if it is not aside already: with the workbench up, this is a fresh
    /// piece and the old one is thrown away.
    fn enter_workbench(&mut self, piece: Piece) -> Task<Message> {
        // Whatever gesture is in flight is on the document being set aside
        // (or the piece about to go), and ends there before the piece is
        // made of it (`app/flush.rs`).
        let document = self.document;
        let ended = self.end_gestures();
        // And a shape placed in the document is joined in it, the insert in
        // hand being put away for the piece (issue 360). One that could not
        // be is set aside with the document. One placed on a piece goes with
        // the piece.
        if !self.on_the_bench() && self.placing_in().is_some() {
            self.done_placing();
        }
        let placed = std::mem::take(&mut self.inserts.placed);
        let (doc, paid) =
            self.replace_document(|app| Document::from_volume(app.test_piece(piece)).into());
        let paid = Task::batch([ended, paid]);
        match &mut self.bench {
            Some(bench) => bench.piece = piece,
            None => {
                self.bench = Some(Box::new(Bench {
                    doc,
                    document,
                    history: std::mem::take(&mut self.history),
                    camera: self.camera,
                    unsaved: self.unsaved,
                    project_path: self.project_path.take(),
                    placed,
                    piece,
                }));
            }
        }
        // The piece's history is its own, and begins empty.
        self.history.clear();
        self.unsaved = false;
        // A ball is looked at as a new sculpt is. A copy of the body in
        // hand is looked at as that body was.
        if piece == Piece::Ball {
            self.camera = self.framed(Vec3::ZERO, MODEL_RADIUS_MM);
            self.refresh_camera_lattice();
            self.publish_camera();
        }
        self.swapped();
        self.status = Status::told("on the workbench: nothing done here is kept, but the brush is");
        paid
    }

    /// Put the document back as it was, and throw the test piece away. The
    /// brush in hand stays in hand: making it was what this was for.
    pub(super) fn leave_workbench(&mut self) -> Task<Message> {
        let Some(bench) = self.bench.take() else {
            return Task::none();
        };
        let bench = *bench;
        // A gesture in flight is the piece's, and ends on the piece, whose
        // history goes with it (`app/flush.rs`).
        let (_piece, paid) = self.replace_document(|_| bench.doc);
        self.document = bench.document;
        self.history = bench.history;
        // What the piece's history let go went with the piece.
        self.let_a_body_go = false;
        // Through the lens as it is now, which may have changed on the
        // bench: the same size at the target (`app/view_lens.rs`).
        self.camera = bench.camera.with_lens(self.camera.lens());
        self.refresh_camera_lattice();
        self.publish_camera();
        self.unsaved = bench.unsaved;
        self.project_path = bench.project_path;
        // What waits in it waits again, but for one whose folder is gone.
        self.inserts.placed = bench.placed;
        self.forget_what_does_not_wait();
        self.swapped();
        self.status = Status::told("back at the model, with the brush in hand");
        paid
    }

    /// What every swap of the document owes the rest of the application.
    fn swapped(&mut self) {
        // The bench is for the brush: a shape in hand is put away with the
        // swap, for the brush under it, and so is the measure. What names a
        // body or a point of the other document went in `replace_document`.
        self.put_the_part_away();
        self.measure.armed = false;
        self.rebuild_everything();
        self.refresh_overlay();
    }

    /// The workbench's own block of the panel: the way onto it, and with
    /// it up, a fresh piece and the way back.
    pub(super) fn workbench_panel(&self) -> Element<'_, Message> {
        let changed = |message: WorkbenchMessage| Message::Workbench(message);
        let wide = |label: &'static str, what: Option<&'static str>, message: WorkbenchMessage| {
            crate::ui::tip_maybe(
                button(text(label).size(theme::LABEL_SIZE).width(Length::Fill).center())
                    .width(Length::Fill)
                    .padding(theme::PAD_CHOICE)
                    .style(theme::tool_button)
                    .on_press(changed(message)),
                what,
            )
        };
        if self.on_the_bench() {
            column![
                row![
                    wide(FRESH, None, WorkbenchMessage::Fresh),
                    wide(BACK, Some("Nothing on it is kept"), WorkbenchMessage::Left),
                ]
                .spacing(theme::S1),
            ]
        } else {
            column![
                row![
                    wide(
                        "Try on a ball",
                        Some("Apart from the model, which is not touched"),
                        WorkbenchMessage::Opened(Piece::Ball)
                    ),
                    wide(
                        "On a copy of this",
                        Some("The model is not touched"),
                        WorkbenchMessage::Opened(Piece::Copy)
                    ),
                ]
                .spacing(theme::S1),
            ]
        }
        .spacing(theme::S1)
        .into()
    }

    /// Over the top of the viewport while the workbench is up: what this
    /// is, so that a piece that is not the model is never taken for it,
    /// and the way back.
    pub(super) fn workbench_banner(&self) -> Option<Element<'_, Message>> {
        let piece = self.bench.as_ref()?.piece;
        let card = row![
            text(match piece {
                // Short, to stay clear of the view cube in the corner: seen
                // on a screen, a longer line ran under it.
                Piece::Ball => "WORKBENCH   a ball. nothing here is kept",
                Piece::Copy => "WORKBENCH   a copy. nothing here is kept",
            })
            .size(theme::LABEL_SIZE)
            .color(theme::ACCENT_HOT),
            button(text(FRESH).size(theme::LABEL_SIZE))
                .padding(theme::S2)
                .style(theme::tool_button)
                .on_press(Message::Workbench(WorkbenchMessage::Fresh)),
            crate::ui::tip(
                button(text(BACK).size(theme::LABEL_SIZE))
                    .padding(theme::S2)
                    .style(theme::tool_button_active)
                    .on_press(Message::Workbench(WorkbenchMessage::Left)),
                "Nothing on it is kept",
            ),
        ]
        .spacing(theme::S3)
        .align_y(Alignment::Center);
        Some(
            container(container(card).padding(theme::S2).style(theme::overlay_card))
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .padding(theme::S4)
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        BrushMessage, DocumentMessage, LayersMessage, OutlinerMessage, PaintTouch,
        PaintTouchMessage, PaintingMessage, PendingAction, SaveMessage, ShelfMessage,
        StudioMessage, TitleBarMessage, UpdateMessage,
    };
    use crate::app::{LensMessage, PrintMessage};
    use crate::message::{PointerButton, PointerEvent};

    const SIZE: iced::Vector = iced::Vector { x: 800.0, y: 600.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn stroke(app: &mut Hani) {
        let at = |x: f32| iced::Vector::new(x, 300.0);
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: at(400.0),
                size: SIZE,
            }),
        );
        for step in 1..=4 {
            let position = at(400.0 + 12.0 * step as f32);
            update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
        }
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// Every value of every body, the bodies in their order.
    fn fields(app: &Hani) -> Vec<Vec<u32>> {
        app.doc
            .nodes()
            .iter()
            .filter_map(|node| node.volume())
            .map(|volume| {
                let mut values = Vec::new();
                for z in (-140..=140).step_by(2) {
                    for y in (-140..=140).step_by(4) {
                        for x in (-140..=140).step_by(4) {
                            values.push(volume.sample_voxel(glam::IVec3::new(x, y, z)).to_bits());
                        }
                    }
                }
                values
            })
            .collect()
    }

    /// Where a camera is looking from and at: what "the same view" means.
    fn seen_from(camera: &OrbitCamera) -> (Vec3, Vec3, f32) {
        (camera.eye(), camera.target, camera.distance)
    }

    /// A document worth setting aside: two bodies, a stroke on one of
    /// them, something to undo, unsaved work and a view of its own.
    fn at_work() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        stroke(&mut app);
        update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Clay)));
        stroke(&mut app);
        app.camera.orbit_radians(glam::Vec2::new(0.4, 0.2));
        app.camera.zoom_by(0.8);
        app
    }

    /// A deleted body let go is said of the push that let it go, and not each
    /// time the document's own history is put back; and one the piece's
    /// history let go is nobody's to be told of back at the model.
    #[test]
    fn coming_back_from_the_bench_says_no_body_went() {
        use crate::app::test_support::with_a_deleted_body_next_to_go;
        let back = "back at the model, with the brush in hand";
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        with_a_deleted_body_next_to_go(&mut app);
        stroke(&mut app);
        assert!(app.status.contains("deleted body"), "the fixture let none go: {}", app.status);
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        assert!(app.status.starts_with("on the workbench"), "{}", app.status);
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert_eq!(app.status, back);

        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        with_a_deleted_body_next_to_go(&mut app);
        // A stroke in hand still, which ends as the bench is left.
        let at = |x: f32| iced::Vector::new(x, 300.0);
        let pressed =
            PointerEvent::Pressed { button: PointerButton::Left, position: at(400.0), size: SIZE };
        update(&mut app, Message::Pointer(pressed));
        update(&mut app, Message::Pointer(PointerEvent::Moved { position: at(430.0), size: SIZE }));
        let gone = app.history.stats().dropped_bodies;
        assert_eq!(gone, 0, "the stroke ended before the bench was left");
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert_eq!(app.status, back);
    }

    /// The workbench sets the document aside whole and puts it back
    /// whole: its bodies, bit for bit, its undo history, its unsaved work
    /// and the view of it. What is done on the bench is done to the piece
    /// and to nothing else, and the brush made there comes back in hand.
    #[test]
    fn the_workbench_sets_the_document_aside_and_puts_it_back() {
        let mut app = at_work();
        let (before, bodies) = (fields(&app), app.doc.body_count());
        let (camera, unsaved) = (app.camera, app.unsaved);
        assert!(bodies == 2 && unsaved && app.history.can_undo(), "the fixture is not at work");
        let undo_entries = app.history.stats().undo_entries;
        drop(app.workbench_panel());
        assert!(app.workbench_banner().is_none());

        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        assert!(app.on_the_bench());
        assert_eq!(app.doc.body_count(), 1, "the bench holds one piece");
        assert!(!app.history.can_undo(), "the piece came with something to undo");
        assert!(app.status.starts_with("on the workbench"), "{}", app.status);
        drop(app.workbench_panel());
        assert!(app.workbench_banner().is_some());
        drop(app.view());
        // The piece is a ball nobody has touched.
        let fresh = fields(&Hani::with_tablet(crate::tablet::Tablet::inert()));
        assert!(fields(&app) == fresh);

        // A brush is made and tried: strokes land on the piece, and undo
        // there undoes them and nothing of the document's.
        let crease = super::super::presets::core()
            .iter()
            .position(|preset| preset.name == "Crease")
            .expect("Crease comes with the application");
        update(&mut app, Message::Studio(StudioMessage::PresetChosen(crease)));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
        stroke(&mut app);
        stroke(&mut app);
        assert!(fields(&app) != fresh, "a stroke on the bench did nothing");
        update(&mut app, Message::Undo);
        update(&mut app, Message::Undo);
        assert!(fields(&app) == fresh);
        assert!(!app.history.can_undo(), "undo on the bench reached past the piece");
        stroke(&mut app);

        // A fresh piece is a fresh piece.
        update(&mut app, Message::Workbench(WorkbenchMessage::Fresh));
        assert!(app.on_the_bench());
        assert!(fields(&app) == fresh);

        stroke(&mut app);
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert!(!app.on_the_bench());
        assert_eq!(app.doc.body_count(), bodies);
        assert!(fields(&app) == before, "the document did not come back as it was");
        assert_eq!(app.history.stats().undo_entries, undo_entries);
        assert_eq!(app.unsaved, unsaved);
        assert_eq!(seen_from(&app.camera), seen_from(&camera), "the view of the document moved");
        assert_eq!(app.status, "back at the model, with the brush in hand");
        // The brush made on the bench is in hand, its strength changed.
        assert_eq!(app.live_brush_name(), "CREASE, CHANGED");
        assert_eq!(app.brush.strength, 0.6);
        // And the document's own undo still undoes the document.
        update(&mut app, Message::Undo);
        assert!(fields(&app) != before);

        // Leaving when not there, and a fresh piece when not there, are
        // nothing.
        let now = fields(&app);
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        update(&mut app, Message::Workbench(WorkbenchMessage::Fresh));
        assert!(!app.on_the_bench());
        assert!(fields(&app) == now);
    }

    /// The field of view changed on the bench is the field of view the
    /// document comes back under, and the document comes back the same
    /// size at its target (`app/view_lens.rs`).
    #[test]
    fn the_field_of_view_set_on_the_bench_stays() {
        let mut app = at_work();
        let camera = app.camera;
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        update(&mut app, Message::Lens(LensMessage::FieldOfView(70.0)));
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert!((app.camera.lens().degrees() - 70.0).abs() < 1.0e-3, "{:?}", app.camera.lens());
        assert_eq!(app.camera.target, camera.target);
        let (now, then) = (app.camera.half_height(), camera.half_height());
        assert!((now - then).abs() < then * 1.0e-4, "{then} mm high at the target came back {now}");
    }

    /// A copy of the body in hand is that body, to be tried on without
    /// being touched, seen from where it was being seen.
    #[test]
    fn a_copy_of_the_body_in_hand_is_tried_on_and_not_touched() {
        let mut app = at_work();
        let before = fields(&app);
        let camera = app.camera;
        let active = app.doc.index_of(app.doc.active()).expect("a body in hand");
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Copy)));
        assert_eq!(app.doc.body_count(), 1);
        assert!(fields(&app)[0] == before[active], "the piece is not a copy of the body in hand");
        assert_eq!(seen_from(&app.camera), seen_from(&camera), "the view moved");
        stroke(&mut app);
        assert!(fields(&app)[0] != before[active]);
        // A fresh piece is the body again, as the document has it.
        update(&mut app, Message::Workbench(WorkbenchMessage::Fresh));
        assert!(fields(&app)[0] == before[active]);
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert!(fields(&app) == before);
    }

    /// Anything that is about the document as something to keep puts the
    /// document back first: a save from the workbench saves the work, and
    /// never the test piece.
    #[test]
    fn keeping_the_document_leaves_the_workbench_first() {
        for message in [
            Message::Save(SaveMessage::Requested),
            Message::Save(SaveMessage::AsRequested),
            Message::Document(DocumentMessage::NewSculpt),
            Message::Document(DocumentMessage::OpenRequested),
            Message::Document(DocumentMessage::ImportRequested),
            Message::TitleBar(TitleBarMessage::Close),
        ] {
            assert!(leaves_the_bench(&message), "{message:?}");
        }
        for message in
            [Message::Undo, Message::Frame, Message::Outliner(OutlinerMessage::Duplicated)]
        {
            assert!(!leaves_the_bench(&message), "{message:?}");
        }
        let mut app = at_work();
        let before = fields(&app);
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        stroke(&mut app);
        // The dialog this asks for is never answered here: what matters
        // is what it would have been asked about.
        update(&mut app, Message::Save(SaveMessage::AsRequested));
        assert!(
            !app.on_the_bench(),
            "a save was begun with the test piece in the document's place"
        );
        assert!(fields(&app) == before);
        assert!(app.unsaved, "the document's unsaved work was forgotten");
    }

    /// Saving from the shelf is keeping the document, as Save is: on the
    /// workbench it leaves the bench first, so what is saved is the model
    /// and not the piece, and the model's work is what is marked saved.
    #[test]
    fn saving_from_the_shelf_saves_the_model_and_not_the_piece() {
        let mut app = at_work();
        let before = fields(&app);
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        stroke(&mut app);
        update(&mut app, Message::Shelf(ShelfMessage::NameTyped("kept".to_string())));
        assert!(app.on_the_bench(), "typing a name left the workbench");
        update(&mut app, Message::Shelf(ShelfMessage::SaveHere));
        assert!(!app.on_the_bench(), "the shelf saved with the test piece in the model's place");
        assert!(fields(&app) == before, "what was saved is not the model");
        assert!(!app.unsaved, "the model's work is still marked unsaved after the save");
        assert_eq!(app.status, "saving kept…");
    }

    /// The shelf's card offers to save under the sculpt's own name, which
    /// is the model's, and not a fresh one made up for the piece.
    #[test]
    fn the_shelf_opened_on_the_workbench_offers_the_models_name() {
        let mut app = at_work();
        app.project_path = Some(std::path::PathBuf::from("figure.hani"));
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        update(&mut app, Message::Shelf(ShelfMessage::Opened));
        assert!(!app.on_the_bench(), "the shelf was opened over the test piece");
        assert_eq!(app.shelf.name, "figure");
    }

    /// What replaces the document, or closes the window over it, asks
    /// about the model's work, and not about the piece's: from the bench
    /// each leaves it first, and the model has work to lose.
    #[test]
    fn what_would_lose_the_model_asks_about_the_model() {
        let window = iced::window::Id::unique();
        for (message, asked) in [
            (Message::Document(DocumentMessage::RecoverAutosave), PendingAction::RecoverAutosave),
            (
                Message::Update(UpdateMessage::InstallRequested(window)),
                PendingAction::Restart(window),
            ),
            (
                Message::Shelf(ShelfMessage::Open("kept".to_string())),
                PendingAction::OpenStored("kept".to_string()),
            ),
        ] {
            let mut app = at_work();
            // Something to install, from an offer that has gone: were it
            // carried out, it would refuse, and restart nothing.
            app.downloaded_update = Some(std::path::PathBuf::from("does-not-matter"));
            app.offer = None;
            update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
            assert!(!app.unsaved, "the piece began with work of its own");
            update(&mut app, message.clone());
            assert!(!app.on_the_bench(), "{message:?} was carried out over the test piece");
            assert!(app.unsaved, "{message:?} forgot the model's unsaved work");
            assert_eq!(app.confirm, Some(asked), "{message:?} did not ask about the model's work");
        }
    }

    /// Install with nothing downloaded is refused where it is pressed, and
    /// the piece stays.
    #[test]
    fn an_install_of_nothing_is_refused_on_the_bench() {
        let mut app = at_work();
        app.downloaded_update = None;
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        let window = iced::window::Id::unique();
        update(&mut app, Message::Update(UpdateMessage::InstallPressed));
        assert!(app.on_the_bench(), "the refusal threw the person off the workbench");
        let said = app.update_failure.take();
        assert_eq!(said.as_deref(), Some("download the update first"));
        // Which is why the press refuses: what it asks for leaves the bench.
        update(&mut app, Message::Update(UpdateMessage::InstallRequested(window)));
        assert!(!app.on_the_bench());
    }

    /// Save to computer is about the model: the file holds its bodies.
    #[test]
    fn a_save_to_the_computer_is_of_the_model_and_not_the_piece() {
        use crate::app::test_support::{PlacesIn as _, Scratch};
        let scratch = Scratch::new("bench-to-computer");
        let written = scratch.places().data_file("figure.hani").expect("a data folder");
        std::fs::create_dir_all(written.parent().expect("a folder")).expect("a data folder");
        let mut app = crate::app::test_support::app_over(scratch.places());
        update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
        app.project_path = Some(std::path::PathBuf::from("figure.hani"));
        let before = fields(&app);
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        update(&mut app, Message::Shelf(ShelfMessage::ToComputer));
        assert!(!app.on_the_bench(), "the piece was handed over");
        assert_eq!(app.status, "saved figure.hani to the computer");
        let mut opened = Hani::with_tablet(crate::tablet::Tablet::inert());
        opened.open_project(&written);
        assert!(fields(&opened) == before, "what was handed over is not the model");
    }

    /// Open in slicer from the bench hands over the model, with the model's
    /// films finished and not the piece's (issue 491). The body is hidden,
    /// so that nothing is exported and no slicer of this machine is started.
    #[test]
    fn a_slicer_is_handed_the_models_films_finished() {
        use hani_core::paint::ball::set_relief_in_background;
        let mut app = crate::app::test_support::with_ball(6.0);
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(&mut app, Message::Layers(LayersMessage::Added));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
        update(&mut app, Message::Painting(PaintingMessage::FillLike(255)));
        stroke(&mut app);
        let body = app.doc.active();
        update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(body)));
        set_relief_in_background(true);
        let wash = hani_core::paint::layers::Blend::Wash;
        update(&mut app, Message::Layers(LayersMessage::Blended(1, wash)));
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        let waits = |doc: &hani_core::Document| {
            doc.bodies().any(|(_, volume)| volume.films_wait_for_relief())
        };
        let aside = app.bench.as_ref().is_some_and(|bench| waits(&bench.doc));
        update(&mut app, Message::Print(PrintMessage::SlicerOpened));
        set_relief_in_background(false);
        assert!(aside, "no film of the model waited");
        assert!(!app.on_the_bench());
        assert!(!waits(&app.doc), "the model was handed over with its films waiting");
    }
}
