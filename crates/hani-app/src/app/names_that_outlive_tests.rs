// SPDX-License-Identifier: AGPL-3.0-only

//! What the application keeps that names a row, a layer or a point of the
//! document, held past the thing it names (issues 360, 584, 346, 339 and
//! 364), and the tools' own sizes, which were for the model that went (579).
//!
//! The rows of every document are numbered from one, so a name kept past its
//! document names a row of the next one. Each rule here is held on every
//! road that puts another document in place, by [`Road`]; the door they all
//! go through is `Hani::replace_document` (`app/flush.rs`).

use glam::{Vec2, Vec3};
use hani_core::paint::layers::Blend;
use hani_core::solid::Form;
use hani_core::{BrushKind, Facing, FalloffCurve, NodeId, PrimitiveKind, Volume};

use super::adding::{Insert, PLACED};
use super::at_pointer::OpenMenu;
use super::booleans::BooleanMessage;
use super::row_tests::{CENTRE, SIZE, drag, line, moved, pressed, released};
use super::test_support::{
    Scratch, app_of_its_own_over, digest, imported_with, solid_voxels, update, with_ball,
};
use super::top_card::Question;
use super::workbench::Piece;
use super::{CubeMenu, Hani, Tool};
use crate::app::KeepMessage;
use crate::app::{
    AddMessage, AfterFetch, BrushMessage, FacingMessage, HollowMessage, LayersMessage,
    MeasureMessage, OrientMessage, PaintMode, PaintingMessage, PanelSection, RackMessage, Rail,
    ShelfMessage, StudioMessage, WorkbenchMessage, Workspace, WorkspaceMessage,
};
use crate::app::{
    ConfirmChoice, DocumentMessage, ExplodeMessage, ImportPayload, MaskMessage, OutlinerMessage,
    SaveMessage,
};
use crate::message::{Message, PointerButton, PointerEvent};

/// Every road that puts another document in this one's place for good.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Road {
    NewSculpt,
    ResetSphere,
    Open,
    Recent,
    Shelf,
    Recover,
    Import,
}

const ROADS: [Road; 7] = [
    Road::NewSculpt,
    Road::ResetSphere,
    Road::Open,
    Road::Recent,
    Road::Shelf,
    Road::Recover,
    Road::Import,
];

/// A plain sculpt saved in a folder of its own, for the roads that open one.
struct Kept {
    _folder: Scratch,
    path: std::path::PathBuf,
}

fn kept(name: &str) -> Kept {
    let folder = Scratch::new(name);
    let path = folder.join("plain.hani");
    with_ball(6.0).save_project(&path);
    assert!(path.exists(), "the fixture saved nothing");
    Kept { _folder: folder, path }
}

impl Road {
    /// The road taken with nothing unsaved. An import over more bodies than
    /// one asks all the same, as every road does over a stroke under way,
    /// and is told to go on.
    fn take(self, app: &mut Hani, kept: &Kept) {
        app.unsaved = false;
        let asks = self == Road::Import || app.has_a_body_in_hand();
        let documents = app.documents;
        let path = kept.path.clone();
        let message = match self {
            Road::NewSculpt => Message::Document(DocumentMessage::NewSculpt),
            Road::ResetSphere => Message::Document(DocumentMessage::ResetSphere),
            Road::Open => Message::Document(DocumentMessage::OpenChosen(Some(path))),
            Road::Recent => Message::Document(DocumentMessage::OpenRecent(path)),
            Road::Shelf => Message::Shelf(ShelfMessage::Fetched {
                name: "plain".to_string(),
                result: Ok(Some(crate::web::Found {
                    bytes: std::sync::Arc::new(std::fs::read(&path).expect("the fixture")),
                    stamp: crate::web::Stamp(1),
                })),
                then: AfterFetch::Open { changes: 0 },
            }),
            Road::Recover => {
                app.net = super::net::Net::offering(path);
                Message::Document(DocumentMessage::RecoverAutosave)
            }
            Road::Import => {
                let mut read = imported_with(None);
                read.volume.seed_sphere(Vec3::ZERO, 6.0);
                read.volume.mark_everything_dirty();
                read.report.longest_mm = 12.0;
                Message::Document(DocumentMessage::ImportLoaded(ImportPayload::new(Ok(read))))
            }
        };
        update(app, message);
        if asks && app.confirm.is_some() {
            update(app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
        }
        assert!(app.confirm.is_none(), "{self:?}: a card asked");
        assert_ne!(app.documents, documents, "{self:?}: no other document: {}", app.status);
    }
}

/// A small ball in Sculpt with a ball to bake in in hand, and BODIES shut.
fn a_shape_in_hand() -> Hani {
    let mut app = with_ball(8.0);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert!(app.inserting(), "{}", app.status);
    shut_bodies(&mut app);
    app
}

fn shut_bodies(app: &mut Hani) {
    if app.expanded[PanelSection::Bodies as usize] {
        update(app, Message::SectionToggled(PanelSection::Bodies));
    }
}

/// A shape set down on the middle of the model, `aside` pixels from it.
fn set_one_down(app: &mut Hani, aside: f32) {
    let from = [CENTRE[0] + aside, CENTRE[1]];
    drag(app, &line(from, [from[0] + 30.0, from[1] + 10.0], 5), 1);
}

/// A drag of the shape in hand begun, and given up by a press of another
/// button: the press joins what waits, and the drag places nothing.
fn give_one_up(app: &mut Hani) {
    // Beside the shape that waits: a press on it takes it in hand.
    let from = [CENTRE[0] - 40.0, CENTRE[1]];
    update(app, pressed(from));
    update(app, moved([from[0] + 30.0, from[1]]));
    assert!(app.inserts.press.is_some(), "nothing was dragged");
    let button = PointerButton::Right;
    let position = iced::Vector::new(CENTRE[0] + 30.0, CENTRE[1]);
    update(app, Message::Pointer(PointerEvent::Pressed { button, position, size: SIZE }));
    update(app, Message::Pointer(PointerEvent::Released { button }));
    update(app, released());
    assert!(app.inserts.press.is_none() && app.inserting(), "the shape was put down with it");
}

fn a_folder(app: &Hani) -> NodeId {
    app.doc.nodes().iter().find(|node| !node.is_body()).map(|node| node.id).expect("a folder")
}

/// How the panel says that a shape waits to be joined.
fn waits(app: &Hani) -> bool {
    app.insert_prompt() == Some(PLACED)
}

/// A shape placed and not joined, and then another document: the shape went
/// with the one that went. A folder the user makes there is theirs, though
/// it has the number the shape's folder had: it opens BODIES as any row
/// added does, and neither the next press of the shape in hand nor putting
/// it away joins it (issue 360).
#[test]
fn a_shape_placed_goes_with_its_document() {
    let kept = kept("360-placed");
    for road in ROADS {
        let mut app = a_shape_in_hand();
        set_one_down(&mut app, 0.0);
        assert!(waits(&app), "{road:?}: no shape was placed: {}", app.status);
        let placed = a_folder(&app);
        road.take(&mut app, &kept);
        assert!(app.inserting(), "{road:?}: the shape in hand is no part of the document");
        assert!(!waits(&app), "{road:?}: the panel says a shape waits in the new document");

        shut_bodies(&mut app);
        update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
        let theirs = a_folder(&app);
        assert_eq!(theirs, placed, "{road:?}: the numbers do not meet, and this says nothing");
        assert!(
            app.expanded[PanelSection::Bodies as usize],
            "{road:?}: the user's own folder did not open BODIES"
        );
        update(&mut app, Message::Boolean(BooleanMessage::Combine(theirs)));
        assert!(app.doc.combines(theirs), "{road:?}");
        assert!(!waits(&app), "{road:?}: the user's own folder waits to be joined");

        let (rows, entries) = (app.doc.node_count(), app.history.stats().undo_entries);
        set_one_down(&mut app, 0.0);
        assert!(app.doc.node(theirs).is_some(), "{road:?}: the next press joined it");
        assert_eq!(app.doc.node_count(), rows + 2, "{road:?}: {}", app.status);
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{road:?}");
        update(&mut app, Message::Undo);
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert!(app.doc.node(theirs).is_some(), "{road:?}: putting the shape away joined it");
        assert_eq!(app.history.stats().undo_entries, entries, "{road:?}: an entry unasked");
    }
}

/// Undo says which of the steps of a shape it took back: that it was joined,
/// that it was set down, or that it was cut, which is one step. Two that
/// waited are joined as one, called by the body both went into.
#[test]
fn undo_names_the_steps_of_a_shape() {
    let mut app = a_shape_in_hand();
    let body = app.active_body_name();
    set_one_down(&mut app, 0.0);
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    update(&mut app, Message::Undo);
    assert_eq!(app.status, format!("undid: baked {body}"));
    update(&mut app, Message::Undo);
    assert_eq!(app.status, "undid: placed Ball");
    update(&mut app, Message::Redo);
    assert_eq!(app.status, "redid: placed Ball");

    let mut app = a_shape_in_hand();
    let from = [CENTRE[0], CENTRE[1]];
    let alt = PointerEvent::Modifiers { shift: false, control: false, alt: true };
    update(&mut app, Message::Pointer(alt));
    drag(&mut app, &line(from, [from[0] + 30.0, from[1] + 10.0], 5), 1);
    assert_eq!(app.status, "Ball cut from the body", "the fixture cut nothing");
    update(&mut app, Message::Undo);
    assert_eq!(app.status, format!("undid: cut Ball from {body}"));
}

/// The workbench is another document for a while. The shape placed is joined
/// before it comes up, in the document it was placed in, so that nothing
/// waits across it: the way back finds one body, with the shape in it, and
/// the piece on the bench loses nothing to it.
#[test]
fn a_shape_placed_is_joined_before_the_workbench() {
    let joined = {
        let mut app = a_shape_in_hand();
        set_one_down(&mut app, 0.0);
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        app
    };
    for piece in [Piece::Ball, Piece::Copy] {
        let mut app = a_shape_in_hand();
        let plain = solid_voxels(&app);
        set_one_down(&mut app, 0.0);
        app.unsaved = false;
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(piece)));
        assert!(app.on_the_bench(), "{}", app.status);
        assert_eq!(app.history.stats().undo_entries, 0, "{piece:?}: an entry on the bench");
        if piece == Piece::Copy {
            assert!(solid_voxels(&app) > plain, "the copy is of the model without the shape");
        }

        // One placed on the bench goes with the bench, and is not joined to
        // the document on the way back.
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        set_one_down(&mut app, 20.0);
        assert!(waits(&app), "{piece:?}: {}", app.status);
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert!(!app.on_the_bench());
        assert_eq!(app.doc.node_count(), 1, "{piece:?}: the shape was left placed");
        assert_eq!(digest(&app), digest(&joined), "{piece:?}: not what the join leaves");
        assert!(app.unsaved, "{piece:?}: a join is something to save");
        assert_eq!(app.history.stats().undo_entries, 2, "{piece:?}: the shape, and its join");
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.node_count(), 3, "{piece:?}: one undo is not the join's");
    }
}

/// What is typed for a number of one document is not typed in the next's,
/// whose first body and layer have the same names and values (issue 459).
#[test]
fn a_number_half_typed_goes_with_the_document() {
    let kept = kept("a_number_half_typed");
    for road in ROADS {
        let mut app = with_ball(6.0);
        let field = super::layers::opacity_field(app.doc.active(), 1);
        update(&mut app, super::test_support::typed_in(field, "0.3", 1.0));
        assert!(!app.drafts.is_empty());
        app.unsaved = false;
        road.take(&mut app, &kept);
        assert!(app.drafts.is_empty(), "{road:?}");
    }
}

/// An undo past the shape's own entry takes the shape away, and nothing
/// waits (issue 360). A redo brings it back, and it waits as it did: the next
/// press or the shape put away joins it, as Help says of every shape placed.
#[test]
fn a_shape_undone_does_not_wait_and_one_redone_does() {
    let there_and_back = || {
        let mut app = a_shape_in_hand();
        set_one_down(&mut app, 0.0);
        assert!(waits(&app));
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.node_count(), 1);
        assert!(!waits(&app), "the panel says a shape waits, and there is none");
        update(&mut app, Message::Redo);
        assert_eq!(app.doc.node_count(), 3);
        assert!(waits(&app), "the redo has the shape back and not waiting");
        app
    };
    let mut app = there_and_back();
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1, "putting the shape away did not join it");
    assert_eq!(app.history.stats().undo_entries, 2);

    let mut app = there_and_back();
    set_one_down(&mut app, -40.0);
    assert_eq!(app.doc.node_count(), 3, "the next press did not join it: {}", app.status);
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1);
}

/// Two shapes placed, and both undone step by step: each waits while it is
/// there, the first too once its join is taken back, and each redo is the
/// same the other way. Undone wholly and put away, there is nothing to join.
#[test]
fn two_shapes_undone_wait_again_as_they_come_back() {
    let mut app = a_shape_in_hand();
    let plain = digest(&app);
    set_one_down(&mut app, 0.0);
    let first = digest(&app);
    set_one_down(&mut app, -40.0);
    let both = digest(&app);
    // The second's own entry, the first's join, and the first's own.
    let steps = [(1, false), (3, true), (1, false)];
    for (step, (rows, waiting)) in steps.into_iter().enumerate() {
        update(&mut app, Message::Undo);
        assert_eq!((app.doc.node_count(), waits(&app)), (rows, waiting), "undo {step}");
        if step == 1 {
            assert_eq!(digest(&app), first);
        }
    }
    assert_eq!(digest(&app), plain);
    for (step, (rows, waiting)) in [(3, true), (1, false), (3, true)].into_iter().enumerate() {
        update(&mut app, Message::Redo);
        assert_eq!((app.doc.node_count(), waits(&app)), (rows, waiting), "redo {step}");
    }
    assert_eq!(digest(&app), both);

    // The first is back, and putting the shape away joins it.
    update(&mut app, Message::Undo);
    update(&mut app, Message::Undo);
    assert!(waits(&app));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1, "the first shape was left in its folder");
}

/// A shape hidden in the list is not joined, for it would be lost. Put away,
/// it is said once and left as it is; the next shape taken up finds it
/// waiting still, and joins it once it is shown.
#[test]
fn a_shape_that_could_not_be_joined_still_waits() {
    let mut app = a_shape_in_hand();
    let ball = app.doc.active();
    set_one_down(&mut app, 0.0);
    let shape = app.doc.bodies().map(|(id, _)| id).find(|id| *id != ball).expect("the shape");
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(shape)));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 3, "a hidden shape was joined");
    assert!(app.status.starts_with("not baked"), "{}", app.status);
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(shape)));
    assert_eq!(app.doc.node_count(), 3, "it was joined with nothing in hand");
    assert!(!app.status.starts_with("not baked"), "it is said again after every message");
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert!(waits(&app), "the shape is forgotten in its folder");
    let entries = app.history.stats().undo_entries;
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1);
    assert_eq!(app.history.stats().undo_entries, entries + 1);

    // With another set down over the hidden one, both wait, and are joined
    // by the one put away, as one step.
    let mut app = a_shape_in_hand();
    let ball = app.doc.active();
    set_one_down(&mut app, 0.0);
    let shape = app.doc.bodies().map(|(id, _)| id).find(|id| *id != ball).expect("the shape");
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(shape)));
    set_one_down(&mut app, -40.0);
    assert_eq!(app.doc.node_count(), 5, "{}", app.status);
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(shape)));
    // The first of them taken in hand, which goes with its join: an undo puts
    // it back in hand.
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(shape)));
    let entries = app.history.stats().undo_entries;
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1, "one of the two was left: {}", app.status);
    assert_eq!(app.history.stats().undo_entries, entries + 1, "not one step");
    update(&mut app, Message::Undo);
    assert_eq!(app.doc.node_count(), 5);
    assert_eq!(app.doc.active(), shape, "the join of both forgot the hand: {}", app.status);

    // And both hidden: neither can be joined when the insert is put away, and
    // both are remembered, the folder of the first with the second's in it.
    let (mut app, first) = one_hidden();
    let before: Vec<NodeId> = app.doc.bodies().map(|(id, _)| id).collect();
    set_one_down(&mut app, -40.0);
    let second = app.doc.bodies().map(|(id, _)| id).find(|id| !before.contains(id));
    let second = second.expect("the second shape");
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(second)));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 5, "{}", app.status);
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(first)));
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(second)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1, "one of the two was forgotten: {}", app.status);
}

/// A shape placed in Sculpt, hidden, and the insert put away: it could not be
/// joined, and is remembered. Shown again, and its row given.
fn one_remembered() -> (Hani, NodeId) {
    let (mut app, shape) = one_hidden();
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 3, "a hidden shape was joined");
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(shape)));
    (app, shape)
}

/// A shape placed in Sculpt and hidden, the insert still in hand.
fn one_hidden() -> (Hani, NodeId) {
    let mut app = a_shape_in_hand();
    let ball = app.doc.active();
    set_one_down(&mut app, 0.0);
    let shape = app.doc.bodies().map(|(id, _)| id).find(|id| *id != ball).expect("the shape");
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(shape)));
    (app, shape)
}

/// In Transform a part set down is a body of its own, and nothing there joins
/// a shape placed in Sculpt: Place taken up, a part set down with it, and the
/// gizmo taken up after leave the rows as they are, and make no undo entry of
/// their own. Back in Sculpt the shape waits as it did, but where the part
/// was set down on the body in the shape's folder: a part goes in beside the
/// body it was set down on, and that folder holds a row more than the shape
/// left, which a join would swallow.
#[test]
fn a_shape_that_waits_is_left_alone_in_transform() {
    for part in [false, true] {
        let (mut app, _) = one_remembered();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        let (mut rows, mut entries) = (app.doc.node_count(), app.history.stats().undo_entries);
        update(&mut app, Message::RailChosen(Rail::Place));
        assert!(app.inserting(), "Place took nothing up: {}", app.status);
        assert!(!waits(&app), "Transform says a shape waits to be joined");
        if part {
            set_one_down(&mut app, -40.0);
            (rows, entries) = (rows + 1, entries + 1);
            assert_eq!(app.doc.node_count(), rows, "a press joined it: {}", app.status);
        }
        update(&mut app, Message::RailChosen(Rail::Transform));
        assert!(!app.inserting());
        assert_eq!(app.doc.node_count(), rows, "part {part}: the gizmo joined it");
        assert_eq!(app.history.stats().undo_entries, entries, "part {part}: an entry unasked");

        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        assert_eq!(waits(&app), !part, "part {part}: {}", app.status);
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        let left = if part { rows } else { 1 };
        assert_eq!(app.doc.node_count(), left, "part {part}: {}", app.status);
    }
}

/// Nor is it forgotten there: a shape undone in Sculpt, and Place taken up and
/// put down in Transform, waits again once it is redone.
#[test]
fn a_shape_undone_is_not_forgotten_in_transform() {
    let (mut app, _) = one_remembered();
    let mut steps = 0;
    while app.doc.node_count() > 1 {
        update(&mut app, Message::Undo);
        steps += 1;
    }
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::RailChosen(Rail::Place));
    assert!(app.inserting(), "Place took nothing up: {}", app.status);
    update(&mut app, Message::RailChosen(Rail::Transform));
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    for _ in 0..steps {
        update(&mut app, Message::Redo);
    }
    assert_eq!(app.doc.node_count(), 3, "{}", app.status);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert!(waits(&app), "Transform had the shape forgotten");
}

/// Nor is it joined on the way out with Place still in hand, to whichever
/// workspace: the part is Transform's until it is put away. In Sculpt again
/// the shape waits, and is joined as any other.
#[test]
fn a_shape_that_waits_is_left_alone_on_the_way_out_of_transform() {
    for to in [Workspace::Sculpt, Workspace::Paint, Workspace::Print] {
        let (mut app, _) = one_remembered();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        let entries = app.history.stats().undo_entries;
        update(&mut app, Message::RailChosen(Rail::Place));
        assert!(app.inserting(), "Place took nothing up: {}", app.status);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(to)));
        assert!(!app.inserting(), "{to:?}: the part came along");
        assert_eq!(app.doc.node_count(), 3, "{to:?}: joined unasked");
        assert_eq!(app.history.stats().undo_entries, entries, "{to:?}: an entry unasked");

        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        assert!(waits(&app), "{to:?}: the shape is forgotten in its folder");
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert_eq!(app.doc.node_count(), 1, "{to:?}: {}", app.status);
    }
}

/// And one undone in Transform is not forgotten on that way out: redone in
/// Sculpt, it waits again.
#[test]
fn a_shape_undone_in_transform_waits_once_it_is_redone_in_sculpt() {
    let (mut app, _) = one_remembered();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::RailChosen(Rail::Place));
    let mut steps = 0;
    while app.doc.node_count() > 1 {
        update(&mut app, Message::Undo);
        steps += 1;
    }
    assert!(app.inserting(), "the undo put Place down: {}", app.status);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    for _ in 0..steps {
        update(&mut app, Message::Redo);
    }
    assert_eq!(app.doc.node_count(), 3, "{}", app.status);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert!(waits(&app), "the way out of Transform had the shape forgotten");
}

/// Leaving Sculpt is an insert put away, for Transform too, and though Place
/// is what Transform takes up on the way in: the shape is joined.
#[test]
fn a_shape_placed_is_joined_on_the_way_into_transform() {
    for place in [false, true] {
        let mut app = with_ball(8.0);
        if place {
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
            update(&mut app, Message::RailChosen(Rail::Place));
        }
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        set_one_down(&mut app, 0.0);
        assert!(waits(&app), "{}", app.status);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        assert_eq!(app.inserting(), place, "the fixture is not what it says");
        assert_eq!(app.doc.node_count(), 1, "Place {place}: left in its folder");
        assert!(app.inserts.placed.is_empty(), "Place {place}: a joined shape is remembered");
    }
}

/// A shape's folder the user has made something else of is theirs: a row of
/// it duplicated, one moved out, one deleted, a row of another's moved in, or
/// the folder no longer combining. It is not offered, the next press and the
/// insert put away leave it, and then it is forgotten. A duplicate undone
/// before that has the shape wait again.
#[test]
fn a_folder_changed_by_hand_is_the_user_s_own() {
    type Change = fn(&mut Hani, NodeId);
    let changes: [(&str, Change); 6] = [
        ("duplicated", |app, shape| {
            update(app, Message::Outliner(OutlinerMessage::Selected(shape)));
            update(app, Message::Outliner(OutlinerMessage::Duplicated));
        }),
        ("moved out", |app, shape| {
            app.doc.move_to_folder(shape, None).expect("it moves");
        }),
        ("deleted", |app, shape| {
            update(app, Message::Outliner(OutlinerMessage::Selected(shape)));
            update(app, Message::Outliner(OutlinerMessage::Deleted));
        }),
        ("moved in", |app, _| {
            let folder = a_folder(app);
            update(app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
            let cube = app.doc.active();
            app.doc.move_to_folder(cube, Some(folder)).expect("it moves");
        }),
        ("moved out for another", |app, shape| {
            let folder = a_folder(app);
            update(app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
            let cube = app.doc.active();
            app.doc.move_to_folder(cube, Some(folder)).expect("it moves");
            app.doc.move_to_folder(shape, None).expect("it moves");
        }),
        ("not combining", |app, _| {
            let folder = a_folder(app);
            update(app, Message::Boolean(BooleanMessage::Combine(folder)));
        }),
    ];
    for (what, change) in changes {
        let (mut app, shape) = one_remembered();
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        assert!(waits(&app), "{what}: the fixture does not wait");
        let folder = a_folder(&app);
        change(&mut app, shape);
        assert!(!waits(&app), "{what}: the user's folder waits to be joined");
        if what == "duplicated" {
            update(&mut app, Message::Undo);
            assert!(waits(&app), "undone, the shape does not wait again");
            update(&mut app, Message::Redo);
            assert!(!waits(&app));
        }
        let (rows, entries) = (app.doc.node_count(), app.history.stats().undo_entries);
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert!(app.doc.node(folder).is_some(), "{what}: it was joined");
        assert_eq!(app.doc.node_count(), rows, "{what}");
        assert_eq!(app.history.stats().undo_entries, entries, "{what}: an entry unasked");
        assert!(app.inserts.placed.is_empty(), "{what}: it is not forgotten");
    }
}

/// A shape set down over a hidden one is in the hidden one's folder. The user
/// moves the hidden one into the folder of the second: neither folder is as it
/// was left, though between them they hold the same rows.
#[test]
fn a_folder_within_a_folder_changed_by_hand_is_the_user_s_own() {
    let (mut app, first) = one_hidden();
    set_one_down(&mut app, -40.0);
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(first)));
    let inner = app.waiting_shape().expect("the second waits");
    app.doc.move_to_folder(first, Some(inner)).expect("it moves");
    assert_eq!(app.doc.subtree_of(inner).map(|rows| rows.len()), Some(4));
    assert!(app.waiting_shape().is_none(), "one of the two still waits");
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 5, "{}", app.status);
}

/// A hidden shape is set aside with its document when the workbench comes up,
/// and waits in it when the document is back. What is taken up and put away
/// on the bench does not touch it. One undone before the bench has no folder
/// to come back to, and is forgotten.
#[test]
fn a_hidden_shape_waits_across_the_workbench() {
    for in_hand in [true, false] {
        let (mut app, shape) = one_hidden();
        if !in_hand {
            update(&mut app, Message::Add(AddMessage::Chosen(None)));
        }
        app.unsaved = false;
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        assert!(app.on_the_bench(), "{}", app.status);
        assert!(app.inserts.placed.is_empty(), "it waits on the piece");
        update(&mut app, Message::Workbench(WorkbenchMessage::Fresh));
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert!(app.status.starts_with("back at the model"), "{}", app.status);
        assert_eq!(app.doc.node_count(), 3);

        update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(shape)));
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        assert!(waits(&app), "in hand {in_hand}: the bench had it forgotten");
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert_eq!(app.doc.node_count(), 1, "in hand {in_hand}: {}", app.status);
    }

    let (mut app, _) = one_remembered();
    while app.doc.node_count() > 1 {
        update(&mut app, Message::Undo);
    }
    assert_eq!(app.inserts.placed.len(), 1, "the fixture remembers nothing");
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    update(&mut app, Message::Workbench(WorkbenchMessage::Left));
    assert!(app.inserts.placed.is_empty(), "a shape with no folder came back");
}

/// A shape shown again waits for the next insert taken up in Sculpt, and the
/// workbench is not one: the document comes back as it was set aside, with
/// nothing joined in it.
#[test]
fn the_workbench_joins_nothing_with_nothing_in_hand() {
    let (mut app, _) = one_remembered();
    let (before, entries) = (digest(&app), app.history.stats().undo_entries);
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    update(&mut app, Message::Workbench(WorkbenchMessage::Left));
    assert_eq!(app.doc.node_count(), 3, "it was joined: {}", app.status);
    assert_eq!(digest(&app), before);
    assert_eq!(app.history.stats().undo_entries, entries);
}

/// A shape set down over one that could not be joined is no more a row the
/// user added than the first was: BODIES stays shut. A copy of a shape in its
/// folder is the user's own row, and opens it.
#[test]
fn a_shape_set_down_over_a_hidden_one_leaves_bodies_shut() {
    let (mut app, shape) = one_hidden();
    shut_bodies(&mut app);
    set_one_down(&mut app, -40.0);
    assert_eq!(app.doc.node_count(), 5, "{}", app.status);
    assert!(!app.expanded[PanelSection::Bodies as usize], "the second opened BODIES");
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(shape)));
    update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
    assert_eq!(app.doc.node_count(), 6, "{}", app.status);
    assert!(app.expanded[PanelSection::Bodies as usize], "a copy did not open BODIES");
}

/// The next press joins the shape that waits, and is then given up. One undo
/// takes back that join, and the shape waits as it did before the press: the
/// panel says so, it counts for no row the user added, and the next press or
/// the shape put away joins it (issue 584).
#[test]
fn an_undo_of_a_drag_given_up_leaves_the_shape_waiting() {
    let mut app = a_shape_in_hand();
    let (rows, plain) = (app.doc.node_count(), digest(&app));
    set_one_down(&mut app, 0.0);
    give_one_up(&mut app);
    assert_eq!(app.doc.node_count(), rows, "the press joined nothing");
    let joined = digest(&app);
    assert_ne!(joined, plain);
    assert!(!waits(&app));
    assert_eq!(app.history.stats().undo_entries, 2);

    update(&mut app, Message::Undo);
    assert_eq!(app.doc.node_count(), 3);
    assert!(waits(&app), "the shape is back and does not wait");
    // A redo joins it again, and another undo has it waiting again.
    update(&mut app, Message::Redo);
    assert!(!waits(&app));
    update(&mut app, Message::Undo);
    assert!(waits(&app));

    // And a join made by Bake, under the list, is a join like the press's.
    update(&mut app, Message::Boolean(crate::app::booleans::BooleanMessage::Bake));
    assert_eq!(app.doc.node_count(), rows, "{}", app.status);
    assert!(!waits(&app));
    update(&mut app, Message::Undo);
    assert!(waits(&app), "an undo of Bake has the shape back and not waiting");

    shut_bodies(&mut app);
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), rows, "putting it away did not join it");
    assert_eq!(digest(&app), joined);
    assert!(!app.expanded[PanelSection::Bodies as usize], "the join opened BODIES");

    // Put away, it is done, and an undo of that join is a step like any
    // other: a folder with no shape in hand to wait for.
    update(&mut app, Message::Undo);
    assert_eq!(app.doc.node_count(), 3);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert!(!waits(&app));
}

/// A folder in hand goes with its document: Transform's gizmo in the next
/// one is on the body in hand, not on a folder the user made there with the
/// same number (issue 360, from 342).
#[test]
fn a_folder_in_hand_goes_with_its_document() {
    let kept = kept("360-folder");
    for road in ROADS {
        let mut app = with_ball(8.0);
        update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
        let folder = a_folder(&app);
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(folder)));
        assert_eq!(app.gizmo_folder(), Some(folder));
        road.take(&mut app, &kept);
        update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
        assert_eq!(a_folder(&app), folder, "{road:?}: the numbers do not meet");
        assert_eq!(app.gizmo_folder(), None, "{road:?}: a folder nobody pressed is in hand");
    }
    let mut app = with_ball(8.0);
    update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
    let folder = a_folder(&app);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(folder)));
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
    assert_eq!(app.gizmo_folder(), None, "a folder in hand crossed to the bench");
}

fn face(app: &mut Hani, from: Facing, to: Facing) {
    update(app, Message::Facing(FacingMessage::From(from)));
    update(app, Message::Facing(FacingMessage::To(to)));
    update(app, Message::Facing(FacingMessage::Turned));
}

/// Whether *Turn* turns the model as it stands.
fn turns(app: &mut Hani) -> bool {
    // Off the middle, so that a turn shows.
    let mut volume = Volume::new(app.doc.voxel_size());
    volume.seed_sphere(Vec3::new(0.0, 10.0, 0.0), 4.0);
    volume.mark_everything_dirty();
    crate::app::test_support::with_field(app, volume);
    let before = digest(app);
    update(app, Message::Facing(FacingMessage::Turned));
    digest(app) != before
}

/// A choice of SIZE AND FACING is spent on the model it turned, as it
/// stands: another document, or a turn by the cube, and *Turn* turns again
/// with neither list touched (issue 346).
#[test]
fn a_turn_is_spent_on_the_model_it_turned() {
    let kept = kept("346-facing");
    let turned = || {
        let mut app = with_ball(8.0);
        face(&mut app, Facing::Up, Facing::Front);
        assert!(!turns(&mut app), "a choice turned is not spent");
        app
    };
    for road in ROADS {
        let mut app = turned();
        road.take(&mut app, &kept);
        assert!(turns(&mut app), "{road:?}: Turn is greyed on a model it never turned");
        assert!(!turns(&mut app), "{road:?}: and is not spent by that");
    }
    let mut app = turned();
    app.menu = Some(OpenMenu::Cube(CubeMenu { at: Vec2::ZERO, facing: Facing::Front }));
    update(&mut app, Message::Orient(OrientMessage::Face(Facing::Up)));
    assert!(turns(&mut app), "Turn is greyed after the cube turned the model back");
    assert!(!turns(&mut app));
}

/// The varnish in hand and a second body, whose layer is paint.
fn a_varnish_and_a_second_body() -> (Hani, NodeId, NodeId) {
    let mut app = with_ball(8.0);
    update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
    let second = app.doc.active();
    let first = app.doc.bodies().map(|(id, _)| id).find(|id| *id != second).expect("two");
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    // The body in hand has a varnish layer over its paint.
    update(&mut app, Message::Layers(LayersMessage::Added));
    take_up_gloss(&mut app);
    assert!(app.painting.varnish && active_blend(&app) == Blend::Varnish, "{}", app.status);
    (app, first, second)
}

/// A gloss varnish put on the rack and taken from it.
fn take_up_gloss(app: &mut Hani) {
    let gloss = crate::paint_index::index()
        .iter()
        .position(|paint| paint.brand == "AKRC" && paint.name == "Gloss Varnish")
        .expect("AK's gloss varnish is in the index");
    update(app, Message::Rack(RackMessage::Added(gloss)));
    let at = app.painting.rack.rack().paints.len() - 1;
    update(app, Message::Rack(RackMessage::Picked(at)));
}

fn active_blend(app: &Hani) -> Blend {
    app.doc.active_volume().layers().active_blend()
}

fn layers_of(app: &Hani, body: NodeId) -> usize {
    app.doc.volume(body).expect("the body").layers().len()
}

/// A change of body puts the varnish in hand or out of it as a change of
/// layer does, by every road to another body: Paint pressed on it then adds
/// no layer (issue 339).
#[test]
fn a_varnish_follows_a_change_of_body() {
    type To = (&'static str, fn(&mut Hani, NodeId));
    let roads: [To; 5] = [
        ("its row", |app, second| {
            update(app, Message::Outliner(OutlinerMessage::Selected(second)))
        }),
        ("a body added", |app, _| {
            update(app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Sphere)))
        }),
        ("the body deleted", |app, _| update(app, Message::Outliner(OutlinerMessage::Deleted))),
        ("a split's undo", |app, second| {
            update(app, Message::Outliner(OutlinerMessage::Selected(second)));
            update(app, Message::Outliner(OutlinerMessage::Duplicated));
            update(app, Message::Undo);
        }),
        ("a new sculpt", |app, _| {
            app.unsaved = false;
            update(app, Message::Document(DocumentMessage::NewSculpt));
        }),
    ];
    for (says, to) in roads {
        let (mut app, first, second) = a_varnish_and_a_second_body();
        to(&mut app, second);
        let now = app.doc.active();
        assert!(now != first || says == "a new sculpt", "{says}: the body in hand is the first");
        assert_eq!(active_blend(&app), Blend::Normal, "{says}");
        assert!(!app.painting.varnish, "{says}: the varnish stayed in hand over a layer of paint");
        let layers = layers_of(&app, now);
        update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Paint)));
        assert_eq!(layers_of(&app, now), layers, "{says}: Paint added a layer unasked");
        if says == "its row" {
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
            assert!(app.painting.varnish, "the varnish's own layer left it out of hand");
        }
    }
}

/// A varnish taken up while erasing is in hand over a layer of paint, and
/// waits for Paint. It does not wait across documents, where Paint would lay
/// a Varnish layer nobody asked for in the new one: its first body and that
/// body's first layer are numbered as the old one's were.
#[test]
fn a_varnish_waiting_goes_with_its_document() {
    let kept = kept("339-waiting");
    for road in ROADS {
        let mut app = with_ball(8.0);
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
        update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Erase)));
        take_up_gloss(&mut app);
        assert!(app.painting.varnish && active_blend(&app) == Blend::Normal, "{road:?}");
        road.take(&mut app, &kept);
        assert!(!app.painting.varnish, "{road:?}: the varnish waits in the new document");
    }
}

/// Whether a varnish is in hand is asked inside the message that changed the
/// body, where whose the radius, the falloff and the strength are is held
/// (`app/tool_own.rs`). The varnish is the paint brush's and no tool of its
/// own, so going down it takes none of the three with it, nor coming back.
#[test]
fn a_varnish_put_down_leaves_the_tool_its_numbers() {
    let (mut app, first, second) = a_varnish_and_a_second_body();
    update(&mut app, Message::Brush(BrushMessage::Radius(3.25)));
    let numbers = |app: &Hani| {
        (app.brush.radius, app.brush.falloff, app.brush.strength, app.studio.round, app.owners())
    };
    let was = numbers(&app);
    for (body, varnish) in [(second, false), (first, true)] {
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
        assert_eq!(app.painting.varnish, varnish);
        assert_eq!(numbers(&app), was, "varnish {varnish}");
    }
    // One taken up while erasing waits for Paint on the layer it was taken
    // up over: a change of body puts it down, as a change of layer does.
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(second)));
    update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Erase)));
    take_up_gloss(&mut app);
    assert!(app.painting.varnish && active_blend(&app) == Blend::Normal, "{}", app.status);
    update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
    assert!(!app.painting.varnish, "it waits over another body");
}

/// The card that says how much is masked is of the document in place, though
/// the body and the count of its mask's changes are those of the one that
/// went: here, one file opened twice.
#[test]
fn the_mask_s_card_goes_with_its_document() {
    let folder = Scratch::new("360-mask");
    let path = folder.join("masked.hani");
    let mut app = with_ball(8.0);
    update(&mut app, Message::Mask(MaskMessage::AllApplied));
    app.save_project(&path);
    let open = |app: &mut Hani| {
        update(app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
        update(app, Message::Frame);
    };
    open(&mut app);
    let key = |app: &Hani| (app.doc.active(), app.doc.active_volume().mask().revision());
    let was = key(&app);
    app.mask_card.as_mut().expect("a mask shows a card").headline = "the old one's".to_string();
    open(&mut app);
    assert_eq!(key(&app), was, "the numbers do not meet, and this says nothing");
    let headline = app.mask_card.as_ref().map(|card| card.headline.as_str());
    assert_ne!(headline, Some("the old one's"), "the old document's card is still up");
}

/// A row's picture is kept by the row's number, so every picture is drawn
/// anew for another document: a row folded into a folder's shape too, which
/// has no mesh of its own.
#[test]
fn a_row_s_picture_goes_with_its_document() {
    let folder = Scratch::new("360-pictures");
    let path = folder.join("two.hani");
    let mut app = with_ball(8.0);
    update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
    update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
    let made = a_folder(&app);
    update(&mut app, Message::Boolean(BooleanMessage::Combine(made)));
    app.save_project(&path);
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
    let bodies: Vec<NodeId> = app.doc.bodies().map(|(id, _)| id).collect();
    for body in &bodies {
        app.thumbs.requested(*body);
    }
    assert_eq!(app.thumbs.stale_count(), 0);
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path))));
    assert_eq!(app.thumbs.stale_count(), bodies.len(), "a row shows the old document's body");
}

/// A body added in Transform comes under the gizmo, from the gizmo and from
/// the measure Transform falls back on where the body in hand is hidden and
/// can take none; in Print and in Sculpt the tool in hand stays. With a folder
/// in hand or none: the new body is the one in hand, and the folder is let go
/// (issue 364).
#[test]
fn a_body_added_comes_under_the_gizmo_in_transform_alone() {
    for now in [Workspace::Transform, Workspace::Print, Workspace::Sculpt] {
        for folder in [false, true] {
            for hidden in [false, true] {
                // A folder pressed is in hand in the hidden body's place.
                if hidden && (folder || now != Workspace::Transform) {
                    continue;
                }
                let case = format!("{now:?}, folder {folder}, hidden {hidden}");
                let mut app = with_ball(8.0);
                update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
                if folder {
                    update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
                    let made = a_folder(&app);
                    update(&mut app, Message::Outliner(OutlinerMessage::Selected(made)));
                    assert_eq!(app.gizmo_folder(), Some(made), "{case}");
                }
                if hidden {
                    let body = app.doc.active();
                    update(
                        &mut app,
                        Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)),
                    );
                    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(body)));
                    update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
                    assert!(app.hidden_bodies.contains(&body), "{case}");
                    // The measure is taken up with the next message.
                    shut_bodies(&mut app);
                    update(&mut app, Message::SectionToggled(PanelSection::Bodies));
                    assert!(app.measure.armed && app.tool == Tool::Sculpt, "{case}");
                }
                let (tool, bodies) = (app.tool, app.doc.body_count());
                assert!(!app.inserting(), "{case}");
                update(
                    &mut app,
                    Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)),
                );
                let added = app.doc.active();
                assert_eq!(app.doc.body_count(), bodies + 1, "{case}: {}", app.status);
                assert_eq!(app.gizmo_folder(), None, "{case}: the folder is still in hand");
                let on = app.gizmo.as_ref().map(|gizmo| gizmo.body);
                if now == Workspace::Transform {
                    assert_eq!(app.tool, Tool::Transform, "{case}: {}", app.status);
                    assert_eq!(on, Some(added), "{case}: the gizmo is not on the new body");
                    assert!(!app.measure.armed, "{case}: the measure has the next press");
                } else {
                    assert_eq!((app.tool, on), (tool, None), "{case}");
                }
                assert!(app.status.starts_with("added a cube"), "{case}: {}", app.status);
            }
        }
    }
}

/// A shape to set down in hand in Transform stays in hand over a body added:
/// what the next drag does is not changed under the hand.
#[test]
fn a_body_added_keeps_a_shape_in_hand() {
    let mut app = with_ball(8.0);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert_eq!(app.tool, Tool::Sculpt);
    update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
    assert_eq!(app.doc.body_count(), 2);
    assert!(app.inserting() && app.tool == Tool::Sculpt && app.gizmo.is_none());
    assert!(app.status.starts_with("added a cube"), "{}", app.status);
}

/// A body picked on the model with a brush in hand puts the folder down, as
/// one picked in Transform does and its row does; and so does a copy of the
/// body, which is the one in hand.
#[test]
fn a_body_taken_in_hand_puts_the_folder_down() {
    let in_hand = || {
        let mut app = with_ball(8.0);
        let ball = app.doc.active();
        update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
        let cube = app.doc.active();
        update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
        let folder = a_folder(&app);
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(folder)));
        assert_eq!((app.gizmo_folder(), app.doc.active()), (Some(folder), cube));
        (app, ball)
    };
    let (mut app, ball) = in_hand();
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    update(&mut app, pressed(CENTRE));
    update(&mut app, released());
    assert_eq!(app.doc.active(), ball, "the press picked no body: {}", app.status);
    assert_eq!(app.gizmo_folder(), None, "a press on another body left the folder in hand");

    let (mut app, _) = in_hand();
    update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
    assert_eq!(app.gizmo_folder(), None, "a copy made left the folder in hand");

    let (mut app, _) = in_hand();
    let bodies = app.doc.body_count();
    hani_core::testing::mask_where(app.doc.active_volume_mut(), |_| true);
    update(&mut app, Message::Hollow(HollowMessage::ExtractApplied));
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
    assert_eq!(app.gizmo_folder(), None, "a plate extracted left the folder in hand");
}

/// A shape dragged out in Transform is a body added, and puts the folder down
/// like any other: back at the gizmo, it is on the body in hand, which is
/// still the one the shape was set down on, for the next drag on it.
#[test]
fn a_shape_set_down_as_a_body_puts_the_folder_down() {
    let mut app = with_ball(8.0);
    let ball = app.doc.active();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
    let folder = a_folder(&app);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(folder)));
    update(&mut app, Message::RailChosen(Rail::Place));
    assert_eq!(app.gizmo_folder(), Some(folder), "taking a shape up puts no folder down");
    set_one_down(&mut app, 0.0);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
    assert_eq!(app.gizmo_folder(), None, "the folder is still in hand");
    assert_eq!(app.doc.active(), ball);
    update(&mut app, Message::RailChosen(Rail::Transform));
    assert_eq!(app.gizmo.as_ref().map(|gizmo| gizmo.body), Some(ball));
}

/// Two bodies drawn apart, and then another document: it is drawn as it
/// would be had they never been apart, and nothing of the view that was is
/// put back over it later.
#[test]
fn bodies_drawn_apart_go_with_their_document() {
    let kept = kept("360-explode");
    let two = || {
        let mut app = with_ball(8.0);
        update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
        app
    };
    let seen = |app: &Hani| (app.camera.target, app.camera.distance);
    for road in ROADS {
        // Read and let go: two applications do not recover one autosave.
        let together = {
            let mut app = two();
            road.take(&mut app, &kept);
            seen(&app)
        };
        let mut app = two();
        update(&mut app, Message::Explode(ExplodeMessage::Toggled));
        app.settle_explode();
        assert!(app.exploded(), "{}", app.status);
        road.take(&mut app, &kept);
        assert!(!app.exploded(), "{road:?}: the new document is drawn apart");
        assert_eq!(seen(&app), together, "{road:?}: the view of the parts apart stayed");
        let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape);
        let modifiers = iced::keyboard::Modifiers::empty();
        update(&mut app, Message::KeyPressed { key, modifiers });
        app.settle_explode();
        assert_eq!(seen(&app), together, "{road:?}: the old document's view came back");
    }
    // The bench, and the way back from it: the view as it was together.
    let (mut app, together) = (two(), seen(&two()));
    update(&mut app, Message::Explode(ExplodeMessage::Toggled));
    app.settle_explode();
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Copy)));
    assert!(!app.exploded(), "the piece on the bench is drawn apart");
    assert_eq!(seen(&app), together);
    update(&mut app, Message::Workbench(WorkbenchMessage::Left));
    assert_eq!((app.exploded(), seen(&app)), (false, together));
}

/// The rest that names a row or a point of the document that went: points
/// measured, the folder whose soft joins are up, a row held to be dragged,
/// the question whether a model that lay down is to be stood up, and the
/// plate the overhangs were told from.
#[test]
fn what_is_measured_shown_or_asked_goes_with_its_document() {
    let kept = kept("360-rest");
    for road in ROADS {
        let mut app = with_ball(8.0);
        update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
        let folder = a_folder(&app);
        update(&mut app, Message::Boolean(BooleanMessage::Combine(folder)));
        update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
        update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
        update(&mut app, pressed(CENTRE));
        update(&mut app, released());
        assert!(app.measure.from.is_some(), "{road:?}: nothing was measured from");
        app.question = Some(Question::Orient(Facing::Front));
        // A row pressed, the button still down, and the ring over the model.
        let body = app.doc.active();
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
        app.hover = Some(Vec3::ZERO);
        app.hover_body = Some(body);
        app.overhang.plate = Some(((app.history.revision(), app.doc.world_bounds()), 0.0));
        assert!(app.row_drag.is_some(), "{road:?}: no row was taken up");
        road.take(&mut app, &kept);
        assert!(app.hover.is_none() && app.hover_body.is_none(), "{road:?}: the ring stayed");
        assert!(app.overhang.plate.is_none(), "{road:?}: the old model's plate stayed");
        assert!(app.measure.from.is_none(), "{road:?}: a point of the old model stayed");
        assert!(app.measure.armed, "{road:?}: the measure was put down");
        assert!(app.question.is_none(), "{road:?}: the question outlived its model");
        assert!(app.row_drag.is_none(), "{road:?}");
        update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
        let theirs = a_folder(&app);
        update(&mut app, Message::Boolean(BooleanMessage::Combine(theirs)));
        assert_eq!(theirs, folder);
        assert!(!app.joins_shown().is_some(), "{road:?}: joins nobody asked for are up");
    }
}

/// The model turned, and what is drawn on it by points of it goes: a
/// distance measured, and the bodies drawn apart come together first.
#[test]
fn a_turn_of_the_model_leaves_no_point_of_it_behind() {
    let mut app = with_ball(8.0);
    update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
    let view = (app.camera.target, app.camera.distance);
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    update(&mut app, pressed(CENTRE));
    update(&mut app, released());
    assert!(app.measure.from.is_some(), "nothing was measured from");
    update(&mut app, Message::Explode(ExplodeMessage::Toggled));
    app.settle_explode();
    face(&mut app, Facing::Up, Facing::Front);
    assert!(app.measure.from.is_none(), "a point of the model as it stood stayed");
    assert!(app.measure.armed, "the measure was put down");
    assert!(!app.exploded(), "the parts are apart by where they were");
    assert_eq!((app.camera.target, app.camera.distance), view);
}

/// Where a body lent as a shape is when its document goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lent {
    InHand,
    /// Kept for Sculpt's way back in.
    InSculpt,
    /// Kept for the rail's Brush, from Move or from Paint.
    ByTheRail(Rail),
}

/// A body lent as a shape is a body of its document, and is let go with it:
/// the next drag would set down a copy of a body that is not there, and the
/// way back to it, into the workspace or by the rail's Brush, took up
/// whatever body had its number.
#[test]
fn a_body_lent_as_a_shape_goes_with_its_document() {
    let kept = kept("360-lent");
    let places =
        [Lent::InHand, Lent::InSculpt, Lent::ByTheRail(Rail::Move), Lent::ByTheRail(Rail::Paint)];
    for road in ROADS {
        for place in places {
            let case = format!("{road:?}, {place:?}");
            let mut app = with_ball(8.0);
            let lent = app.doc.active();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Clay)));
            update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Body(lent)))));
            assert_eq!(app.inserts.what, Some(Insert::Body(lent)), "{}", app.status);
            match place {
                Lent::InHand => {}
                Lent::InSculpt => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)))
                }
                Lent::ByTheRail(rail) => {
                    update(&mut app, Message::RailChosen(rail));
                    assert!(!app.inserting(), "{case}: the rail left it in hand");
                }
            }
            road.take(&mut app, &kept);
            let picture = app.inserts.view.picture.is_none();
            assert!(picture, "{case}: its picture would be the next body's");
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
            update(&mut app, Message::RailChosen(Rail::Brush));
            assert_eq!(app.inserts.what, None, "{case}");
            assert!(app.inserts.lent.is_none(), "{case}");
            assert_eq!(app.brush.kind, BrushKind::Clay, "{case}: the brush went with the body");
        }
    }
}

/// The part goes and the brush under it does not: put away by another
/// document or by the workbench, it leaves the brush as it was, as one put
/// away by hand does.
#[test]
fn the_brush_under_a_part_let_go_comes_back() {
    let kept = kept("360-under");
    let set = |app: &Hani| {
        let studio = &app.studio;
        (app.brush.kind, app.brush.radius, studio.plateau, studio.dabs, studio.under_part.is_some())
    };
    let with = |what: fn(&Hani) -> Insert| {
        let mut app = with_ball(8.0);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Clay)));
        update(&mut app, Message::Studio(StudioMessage::PlateauChanged(0.4)));
        update(&mut app, Message::Studio(StudioMessage::DabsChanged(0.7)));
        let brush = set(&app);
        assert_eq!((brush.2, brush.3, brush.4), (0.4, 0.7, false));
        let what = what(&app);
        update(&mut app, Message::Add(AddMessage::Chosen(Some(what))));
        assert_eq!(app.studio.dabs, 0.0, "a part takes no dabs");
        (app, brush)
    };
    // The radius is held to what the document in place allows, and an import
    // sets it by the mesh: neither is this rule's.
    let but_the_radius = |now: (BrushKind, f32, f32, f32, bool)| (now.0, now.2, now.3, now.4);
    for road in ROADS {
        let (mut app, brush) = with(|app| Insert::Body(app.doc.active()));
        road.take(&mut app, &kept);
        assert!(!app.inserting(), "{road:?}");
        assert_eq!(but_the_radius(set(&app)), but_the_radius(brush), "{road:?}");
    }
    let whats: [fn(&Hani) -> Insert; 2] =
        [|app| Insert::Body(app.doc.active()), |_| Insert::Shape(Form::Ball)];
    for (which, what) in whats.into_iter().enumerate() {
        let (mut app, brush) = with(what);
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        assert!(app.on_the_bench() && !app.inserting(), "{which}");
        assert_eq!(set(&app), brush, "{which}: onto the bench");
        // And one taken up on the bench, on the way back.
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        update(&mut app, Message::Workbench(WorkbenchMessage::Left));
        assert!(!app.on_the_bench() && !app.inserting(), "{which}");
        assert_eq!(set(&app), brush, "{which}: back from the bench");
    }
}

/// A tool by its name, and how it is taken up.
type Tooled = (&'static str, fn(&mut Hani));

/// The tools of the test below, each taken up by the messages a person's
/// clicks send, over whatever was in hand.
const TOOLS: [Tooled; 5] = [
    ("Draw", |app| take_a_brush(app, BrushKind::Draw)),
    ("Smooth", |app| take_a_brush(app, BrushKind::Smooth)),
    ("Move", |app| {
        update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(app, Message::RailChosen(Rail::Move));
    }),
    ("the mask", |app| {
        update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        // Pressed again it is put down, and Sculpt may have come back with it.
        if app.tool != Tool::Mask {
            update(app, Message::RailChosen(Rail::Mask));
        }
    }),
    ("the paint brush", |app| {
        update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)))
    }),
];

fn take_a_brush(app: &mut Hani, kind: BrushKind) {
    update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(app, Message::RailChosen(Rail::Brush));
    update(app, Message::Brush(BrushMessage::Kind(kind)));
}

/// Another document starts the size of every tool but the one in hand afresh,
/// at the one in hand (issue 579): what the tools were left at over a large
/// model was brought out over a small one. A falloff and a strength are shares
/// and stay each tool's own (issue 588). With each tool in hand at the swap in
/// turn, on every road; and with the workbench gone to and left, which is no
/// other document, each tool is as it was.
#[test]
fn the_tools_sizes_go_with_their_document() {
    let kept = kept("579-tools");
    let falloffs = [
        FalloffCurve::Sharp,
        FalloffCurve::Wide,
        FalloffCurve::Linear,
        FalloffCurve::Sharp,
        FalloffCurve::Wide,
    ];
    let set_up = |last: usize| {
        let mut app = with_ball(8.0);
        // The one in hand at the swap last.
        for at in (0..TOOLS.len()).map(|step| (last + 1 + step) % TOOLS.len()) {
            TOOLS[at].1(&mut app);
            update(&mut app, Message::Brush(BrushMessage::Radius(1.0 + at as f32 * 0.5)));
            update(&mut app, Message::Brush(BrushMessage::Strength(0.11 + at as f32 * 0.02)));
            update(&mut app, Message::Brush(BrushMessage::Falloff(falloffs[at])));
        }
        app
    };
    let numbers = |app: &Hani| (app.brush.radius, app.brush.falloff, app.brush.strength);
    // One tool in hand at the swap on every road, and every tool on one.
    let ways = (0..ROADS.len()).map(|at| (ROADS[at], at % TOOLS.len()));
    let ways = ways.chain((0..TOOLS.len()).map(|last| (Road::Open, last)));
    for (road, last) in ways {
        let (held, _) = TOOLS[last];
        for (at, (tool, take_up)) in TOOLS.iter().enumerate().filter(|(at, _)| *at != last) {
            let mut app = set_up(last);
            road.take(&mut app, &kept);
            let (radius, falloff, _) = numbers(&app);
            assert_eq!(falloff, falloffs[last], "{road:?}: {held} was in hand, and lost its own");
            take_up(&mut app);
            let own = (radius, falloffs[at], 0.11 + at as f32 * 0.02);
            assert_eq!(numbers(&app), own, "{road:?} with {held} in hand: {tool}");
        }
    }
    let mut app = set_up(0);
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    update(&mut app, Message::Workbench(WorkbenchMessage::Left));
    for (at, (tool, take_up)) in TOOLS.iter().enumerate() {
        take_up(&mut app);
        let left = (1.0 + at as f32 * 0.5, falloffs[at], 0.11 + at as f32 * 0.02);
        assert_eq!(numbers(&app), left, "{tool}, back from the workbench");
    }
}

/// A file opened in the middle of a stroke: the stroke ends on the document it
/// was on, with the numbers it had, and the sizes start afresh over the next.
/// The brush in hand is one kept, changed, and a part is in hand over it.
#[test]
fn a_file_opened_in_the_middle_of_a_stroke_starts_the_sizes_afresh() {
    let kept = kept("579-stroke");
    for part in [None, Some(Insert::Shape(Form::Ball))] {
        let mut app = with_ball(8.0);
        take_a_brush(&mut app, BrushKind::Smooth);
        update(&mut app, Message::Brush(BrushMessage::Radius(3.5)));
        let at = |app: &Hani| {
            let brushes = app.studio.presets.palette();
            brushes.iter().position(|(brush, _)| brush.name == "Clay").expect("Clay")
        };
        let clay = at(&app);
        update(&mut app, Message::Studio(StudioMessage::PresetChosen(clay)));
        update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
        update(&mut app, Message::Add(AddMessage::Chosen(part)));
        update(&mut app, pressed(CENTRE));
        update(&mut app, moved([CENTRE[0] + 12.0, CENTRE[1]]));
        assert!(app.has_a_body_in_hand(), "{part:?}: no stroke is under way");
        Road::Open.take(&mut app, &kept);
        assert!(!app.has_a_body_in_hand(), "{part:?}: the stroke went on over the next");
        assert_eq!(app.brush.kind, BrushKind::Clay, "{part:?}");
        assert_eq!(app.inserting(), part.is_some(), "{part:?}: a shape is no document's");
        update(&mut app, released());
        let radius = app.brush.radius;
        assert_ne!(radius, 3.5);
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert_eq!((app.brush.kind, app.brush.radius), (BrushKind::Clay, radius), "{part:?}");
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Smooth)));
        assert_eq!(app.brush.radius, radius, "{part:?}: Smooth kept the last model's size");
    }
}

/// A changed Clay with a ball kept over it as a brush of its own: the hand
/// is that brush, and Clay is under it, changed.
fn a_part_kept_over_a_changed_clay() -> Hani {
    let mut app = app_of_its_own_over(8.0);
    app.page = None;
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    let clay = app.studio.presets.palette().iter().position(|(held, _)| held.name == "Clay");
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(clay.expect("Clay"))));
    update(&mut app, Message::Studio(StudioMessage::LazyChanged(9.0)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    keep_as(&mut app, "My part");
    assert_eq!(in_hand_as(&app), ("My part".to_string(), false), "{}", app.status);
    app
}

/// *Save as new*, under `name`.
fn keep_as(app: &mut Hani, name: &str) {
    for message in [
        KeepMessage::SaveAsOpened,
        KeepMessage::SaveAsNamed(name.to_string()),
        KeepMessage::SaveAsKept,
    ] {
        update(app, Message::Keep(message));
    }
}

/// The kept brush in hand, and whether it is changed.
fn in_hand_as(app: &Hani) -> (String, bool) {
    let taken = app.taken_up();
    let taken = taken.unwrap_or_else(|| panic!("no kept brush in hand: {}", app.status));
    (taken.preset.name, taken.changed)
}

/// A part kept as a brush, put away by another document or by the workbench
/// and not by hand, wherever it is remembered: Clay under it is Clay still,
/// and changed; and the next part over it is not the one that went. A
/// document takes with it a body lent in the kept part's place, which is no
/// brush to keep.
#[test]
fn the_brush_under_a_kept_part_let_go_is_the_brush_it_was() {
    let clay = || ("Clay".to_string(), true);
    let is_clay = |app: &mut Hani, case: &str| {
        assert!(!app.inserting(), "{case}");
        assert_eq!((in_hand_as(app), app.studio.lazy_px), (clay(), 9.0), "{case}");
        update(app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        let next = app.taken_up().map(|taken| taken.preset.name);
        assert_ne!(next.as_deref(), Some("My part"), "{case}: taken for the one that went");
        update(app, Message::Add(AddMessage::Chosen(None)));
        assert_eq!(in_hand_as(app), clay(), "{case}: after another part");
    };
    let kept = kept("360-kept-under");
    let places = [Lent::InHand, Lent::InSculpt]
        .into_iter()
        .chain([Rail::Move, Rail::Paint].map(Lent::ByTheRail));
    for place in places {
        for road in ROADS {
            let mut app = a_part_kept_over_a_changed_clay();
            let lent = Insert::Body(app.doc.active());
            update(&mut app, Message::Add(AddMessage::Chosen(Some(lent))));
            assert_eq!(app.inserts.what, Some(lent), "{}", app.status);
            match place {
                Lent::InHand => {}
                Lent::InSculpt => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)))
                }
                Lent::ByTheRail(rail) => update(&mut app, Message::RailChosen(rail)),
            }
            road.take(&mut app, &kept);
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
            update(&mut app, Message::RailChosen(Rail::Brush));
            is_clay(&mut app, &format!("{road:?}, {place:?}"));
        }
    }
    let mut app = a_part_kept_over_a_changed_clay();
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    assert!(app.on_the_bench());
    is_clay(&mut app, "onto the bench");
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    update(&mut app, Message::Workbench(WorkbenchMessage::Left));
    assert!(!app.on_the_bench());
    is_clay(&mut app, "back from the bench");
}

/// A part kept as a brush in Transform, a body lent in its place, and the
/// document gone from another workspace: the part Place then has in hand is
/// not the kept one, which *Save* would write it over.
#[test]
fn a_kept_parts_name_does_not_pass_to_another_part() {
    let kept = kept("360-kept-name");
    for road in ROADS {
        for lent in [false, true] {
            let mut app = app_of_its_own_over(8.0);
            app.page = None;
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
            update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Cone)))));
            keep_as(&mut app, "My cone");
            if lent {
                let body = Insert::Body(app.doc.active());
                update(&mut app, Message::Add(AddMessage::Chosen(Some(body))));
            }
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
            road.take(&mut app, &kept);
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
            update(&mut app, Message::RailChosen(Rail::Place));
            let cone = app.inserts.what == Some(Insert::Shape(Form::Cone));
            assert_eq!(cone, !lent, "{road:?}");
            let as_the_cone = app.kept_as.from.as_deref() == Some("My cone");
            assert_eq!(as_the_cone, !lent, "{road:?}, {:?} in hand", app.inserts.what);
        }
    }
}

/// A kept brush put by, its size moved, is not in hand as changed over another
/// document: the size a hand moved went with the one that was here, and *Save*
/// would write what the tool starts with there over the brush's own (issues
/// 579 and 819). Its strength is a share and stays (issue 588): one that was
/// moved is a change still, and one that was not is none. Put by in each way
/// there is: the other bench open, Move over it, and the mask, whose own size
/// and strength are moved while it waits.
#[test]
fn a_kept_brush_put_by_is_not_changed_by_another_document() {
    let kept = kept("579-kept-brush");
    for road in ROADS {
        let ways =
            [(Rail::Paint, false), (Rail::Paint, true), (Rail::Move, false), (Rail::Mask, false)];
        for (away, by_workspace) in ways {
            for strength in [0.42, 0.11] {
                let case =
                    format!("{road:?}, {away:?}, by the workspace {by_workspace}, {strength}");
                let mut app = app_of_its_own_over(8.0);
                app.page = None;
                update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
                update(&mut app, Message::Brush(BrushMessage::Radius(2.5)));
                take_a_brush(&mut app, BrushKind::Clay);
                update(&mut app, Message::Brush(BrushMessage::Strength(0.42)));
                keep_as(&mut app, "My clay");
                let says = |app: &Hani| {
                    let kept = app.taken_up().expect("a kept brush").preset;
                    (kept.size_mm, kept.strength)
                };
                let said = says(&app);
                assert_eq!(said, (Some(2.5), Some(0.42)), "{case}: what the fixture's brush says");
                update(&mut app, Message::Brush(BrushMessage::Radius(1.25)));
                update(&mut app, Message::Brush(BrushMessage::Strength(strength)));
                assert_eq!(in_hand_as(&app), ("My clay".to_string(), true), "{case}");
                if by_workspace {
                    update(
                        &mut app,
                        Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)),
                    );
                } else {
                    update(&mut app, Message::RailChosen(away));
                }
                road.take(&mut app, &kept);
                let still = ("My clay".to_string(), strength != 0.42);
                if away == Rail::Mask {
                    assert_eq!(in_hand_as(&app), still, "{case}: under the mask");
                    update(&mut app, Message::Brush(BrushMessage::Radius(1.75)));
                    update(&mut app, Message::Brush(BrushMessage::Strength(0.4)));
                    assert_eq!(in_hand_as(&app), still, "{case}: the mask's size moved");
                }
                if by_workspace {
                    update(
                        &mut app,
                        Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)),
                    );
                }
                update(&mut app, Message::RailChosen(Rail::Brush));
                assert_eq!(in_hand_as(&app), still, "{case}");
                assert_eq!(app.brush.strength, strength, "{case}: not the strength it was left at");
                // Something else of it changed and saved leaves its size be.
                update(&mut app, Message::Studio(StudioMessage::LazyChanged(7.0)));
                update(&mut app, Message::Keep(KeepMessage::Save));
                let saved = (said.0, Some(strength));
                assert_eq!((says(&app), app.studio.lazy_px), (saved, 7.0), "{case}: saved");
                // And a hand that moves one from here changes it.
                update(&mut app, Message::Brush(BrushMessage::Strength(0.13)));
                assert_eq!(in_hand_as(&app), ("My clay".to_string(), true), "{case}: moved");
            }
        }
    }
}

/// The brush of the palette called `name`, taken up in Sculpt.
fn take_up(app: &mut Hani, name: &str) {
    update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    let palette = app.studio.presets.palette();
    let at = palette.iter().position(|(brush, _)| brush.name == name).expect(name);
    update(app, Message::Studio(StudioMessage::PresetChosen(at)));
}

/// Away from the brush in hand to another tool, which is given a falloff of
/// its own that no brush here has; and back.
#[derive(Debug, Clone, Copy)]
enum Away {
    Mask,
    Move,
    PaintInSculpt,
    Paint,
}

impl Away {
    const ALL: [Self; 4] = [Self::Mask, Self::Move, Self::PaintInSculpt, Self::Paint];

    fn go(self, app: &mut Hani) {
        update(
            app,
            match self {
                Self::Mask => Message::RailChosen(Rail::Mask),
                Self::Move => Message::RailChosen(Rail::Move),
                Self::PaintInSculpt => Message::RailChosen(Rail::Paint),
                Self::Paint => Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)),
            },
        );
        update(app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Sharp)));
    }

    fn back(app: &mut Hani) {
        update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(app, Message::RailChosen(Rail::Brush));
    }
}

/// A brush put by while another document comes in keeps its whole
/// cross-section, the Round shape and the flat middle among it: it is the
/// brush's own, and no more the document's than what the brush does. It came
/// back with the falloff of the tool that was in hand, was said to be changed,
/// and *Save* wrote that over it (the review of pull request 848). On every
/// road, and over the workbench; the brushes that come with the application,
/// Draw as the application starts with it, and one of the person's own.
#[test]
fn a_brush_put_by_keeps_its_cross_section_over_another_document() {
    let kept = kept("579-cross-section");
    let brushes = ["Bead", "Band", "Clay", "My clay", "Draw"];
    let start = |name: &str| {
        let mut app = app_of_its_own_over(8.0);
        app.page = None;
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        if name == "My clay" {
            take_up(&mut app, "Clay");
            update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Linear)));
            update(&mut app, Message::Studio(StudioMessage::PlateauChanged(0.3)));
            keep_as(&mut app, name);
        } else if name != "Draw" {
            take_up(&mut app, name);
        }
        assert_eq!(in_hand_as(&app), (name.to_string(), false));
        app
    };
    let says = |app: &Hani| app.taken_up().expect("a kept brush").preset.profile;
    // Every road and every way away for each brush, and each road with each
    // way for one of them.
    let roads = ROADS.map(Some).into_iter().chain([None]).enumerate();
    for (at, road) in roads {
        for (turn, away) in Away::ALL.into_iter().enumerate() {
            let name = brushes[(at + turn) % brushes.len()];
            let case = format!("{name}, away to {away:?}, {road:?}");
            let mut app = start(name);
            let profile = app.profile_in_hand();
            assert_eq!(says(&app), profile, "{case}: the fixture's brush is changed");
            away.go(&mut app);
            match road {
                Some(road) => road.take(&mut app, &kept),
                None => {
                    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
                    update(&mut app, Message::Workbench(WorkbenchMessage::Left));
                }
            }
            Away::back(&mut app);
            assert_eq!(app.profile_in_hand(), profile, "{case}");
            assert_eq!(in_hand_as(&app), (name.to_string(), false), "{case}");
            // Something else of it changed: *Save* writes that, and *Revert*
            // has nothing of the falloff to put back.
            update(&mut app, Message::Studio(StudioMessage::LazyChanged(7.0)));
            update(&mut app, Message::Keep(KeepMessage::Save));
            assert_eq!((says(&app), app.studio.lazy_px), (profile, 7.0), "{case}: saved");
            update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Wide)));
            assert_eq!(in_hand_as(&app), (name.to_string(), true), "{case}");
            update(&mut app, Message::Keep(KeepMessage::Revert));
            assert_eq!(app.profile_in_hand(), profile, "{case}: taken up again");
        }
    }
}

/// The same of a brush whose cross-section was changed before it was put by:
/// it comes back so, and *Revert* has the kept one still to give back. And of
/// one with a part over it, which is a brush put by twice.
#[test]
fn a_changed_brush_put_by_comes_back_as_changed() {
    let kept = kept("579-changed-section");
    for part in [None, Some(Insert::Shape(Form::Ball))] {
        for away in Away::ALL {
            let case = format!("away to {away:?}, over it {part:?}");
            let mut app = app_of_its_own_over(8.0);
            app.page = None;
            take_up(&mut app, "Bead");
            let round = app.profile_in_hand();
            update(&mut app, Message::Studio(StudioMessage::PlateauChanged(0.25)));
            let changed = app.profile_in_hand();
            assert_ne!(changed, round);
            update(&mut app, Message::Add(AddMessage::Chosen(part)));
            away.go(&mut app);
            Road::Recent.take(&mut app, &kept);
            Away::back(&mut app);
            update(&mut app, Message::Add(AddMessage::Chosen(None)));
            assert_eq!(in_hand_as(&app), ("Bead".to_string(), true), "{case}");
            assert_eq!(app.profile_in_hand(), changed, "{case}");
            update(&mut app, Message::Keep(KeepMessage::Revert));
            assert_eq!(app.profile_in_hand(), round, "{case}");
        }
    }
}

/// A brush that was in hand, and is not put by but put down for another, has
/// the falloff it was left with, and the size in hand: the rail still holds the
/// one it last brought back, which is no brush to come back to.
#[test]
fn a_brush_put_down_for_another_keeps_its_falloff_alone() {
    let kept = kept("579-put-down");
    let mut app = app_of_its_own_over(8.0);
    app.page = None;
    take_up(&mut app, "Clay");
    update(&mut app, Message::Brush(BrushMessage::Radius(2.5)));
    update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Sharp)));
    Away::Move.go(&mut app);
    Away::back(&mut app);
    assert_eq!(app.brush.kind, BrushKind::Clay);
    take_up(&mut app, "Draw");
    update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Linear)));
    Road::Recent.take(&mut app, &kept);
    let radius = app.brush.radius;
    assert_ne!(radius, 2.5);
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Clay)));
    assert_eq!((app.brush.falloff, app.brush.radius), (FalloffCurve::Sharp, radius));
}

/// A mesh taken in sets the size in hand to a twentieth of itself: that is no
/// change of the kept brush in hand, which *Save* would write it over.
#[test]
fn a_mesh_taken_in_does_not_change_the_kept_brush_in_hand() {
    let kept = kept("579-import");
    let mut app = app_of_its_own_over(8.0);
    app.page = None;
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    take_a_brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::Brush(BrushMessage::Radius(2.5)));
    keep_as(&mut app, "My clay");
    Road::Import.take(&mut app, &kept);
    assert_ne!(app.brush.radius, 2.5, "the fixture's mesh leaves the size as it was");
    assert_eq!(in_hand_as(&app), ("My clay".to_string(), false));
}
