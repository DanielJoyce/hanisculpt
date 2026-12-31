// SPDX-License-Identifier: AGPL-3.0-only

//! The crash net, written without stopping the drawing or waiting for the
//! hand to stop (issue 661).
//!
//! It is written as a save is, by the same thread and the same road
//! (`app/writer.rs`): from a copy of the document taken when it begins, which
//! shares every brick until one is changed. So whatever is done to the
//! document meanwhile, the net is the document as it was then, and the write
//! goes on to its end. It used to be encoded a piece a frame from the document
//! itself, and given up at the first thing done to it, so that somebody who
//! did not stop working got none.
//!
//! It is given up ([`Hani::give_up_autosave`]) where nobody wants it any
//! more: a save is asked for, the document is let go, the window closes. The
//! thread looks at the word for it at every megabyte it writes, no part is
//! left, and the net before it stays. The thread that draws waits for none of
//! that, which on a slow disk may take a second and more (issue 702); only
//! what needs the file does ([`Autosave::stop`], and a save's own thread).
//!
//! **Where the memory ceiling has no room** for the document and the copy it
//! is given up as well, before the document changes: a brick changed while a
//! copy shares it is a second brick. That is asked at every change, of what
//! the document has come to since (`Hani::make_room_to_change`, in
//! `app/ceiling.rs`).

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;
use web_time::Instant;

use contracts::{debug_ensures, debug_requires};
use iced::widget::column;
use iced::{Element, Task};

use super::Hani;
use super::save_waits::PATIENCE;
use super::status::Status;
use super::writer::{Unsaved, Writer, Writing, nobody_answered};
use crate::app::{SaveMessage, TitleBarMessage};
use crate::files::{Links, Replacement};
use crate::message::Message;
use crate::settings::{AUTOSAVE_EVERY, AUTOSAVE_PAUSE, Described, Setting};
use crate::ui::Spec;

/// How long from one crash net to the next. By tens: a second of up to half an
/// hour is nothing anybody sets.
pub(super) fn every_spec() -> Spec {
    Spec::whole(AUTOSAVE_EVERY.range().clone()).step(10.0, 0).unit(" s")
}

/// How long the hand is still first.
pub(super) fn pause_spec() -> Spec {
    Spec::whole(AUTOSAVE_PAUSE.range().clone()).unit(" s")
}

/// An autosave begun and not heard of since.
struct UnderWay {
    writing: Writing,
    /// Where the writing thread says what it came to
    /// ([`Hani::hear_the_autosave`]).
    answer: Receiver<Result<(), Unsaved>>,
}

/// The autosave's state between messages.
#[derive(Default)]
pub(super) struct Autosave {
    under_way: Option<UnderWay>,
    /// The last one given up, whose thread may still be reading its copy.
    given_up: Option<Writing>,
    /// The thread that writes, a save's as well as the net's, so that the
    /// two are never written at one time.
    pub(super) writer: Writer,
    /// Whether the status line has said that the autosave fails, since the
    /// document was last known to be in a file or was put in place
    /// ([`Autosave::next_failure_is_news`]).
    failure_said: bool,
}

/// How long an update that is in place waits for a net still being written, of
/// work in no file, before the window closes without it. Longer than
/// [`PATIENCE`], which is for what nobody wants any more.
const A_NETS_TIME: Duration = Duration::from_secs(30);

impl Autosave {
    /// The document in place went into a file, or is another document: the
    /// next failure is said anew. The one place the flag is cleared, asked by
    /// the three doors that know it: an autosave that is down
    /// ([`Hani::hear_the_autosave`]), a save that went through
    /// (`app/saving.rs`), and a document put in place of another
    /// ([`Hani::replace_document`]: New, Open, Recover, an import, the
    /// workbench).
    pub(super) fn next_failure_is_news(&mut self) {
        self.failure_said = false;
    }

    /// Whether an autosave was begun and has yet to say what it came to.
    pub(super) fn in_flight(&self) -> bool {
        self.under_way.is_some()
    }

    /// The one under way, for whoever may have to give it up from outside an
    /// update (`app/lost_card.rs`).
    pub(super) fn writing(&self) -> Option<Writing> {
        self.under_way.as_ref().map(|under_way| under_way.writing.clone())
    }

    /// What the copy of one under way may come to hold of its own
    /// ([`Writing::copy_held`]): nothing once it is all encoded, with only the
    /// disk and the reading back to wait for.
    pub(super) fn copy_held(&self) -> u64 {
        self.under_way.as_ref().map_or(0, |under_way| under_way.writing.copy_held())
    }

    /// Whether the thread is still reading the copy of one given up, on a
    /// slow disk for some while. No other is begun until it has left it, or
    /// there would be two copies beside the document. Its end is told
    /// ([`SaveMessage::Answered`]), and what is due is asked again then.
    pub(super) fn still_letting_go(&self) -> bool {
        self.given_up.as_ref().is_some_and(Writing::holds_a_copy)
    }

    /// Give a write in flight up, and hear no more of it: one that fails
    /// after this fails unsaid. Its part is removed by its thread, and the net
    /// before it stays.
    #[debug_ensures(!self.in_flight())]
    fn give_up(&mut self) {
        if let Some(under_way) = self.under_way.take() {
            log::debug!("an autosave was given up");
            under_way.writing.give_up();
            self.given_up = Some(under_way.writing);
        }
    }

    /// Give a write in flight up and wait until its thread has stopped: for
    /// the moments the net is about to be read, moved or removed, so that a
    /// write just ending does not land after.
    pub(super) fn stop(&mut self) {
        self.give_up();
        self.writer.settle();
    }

    /// [`Self::stop`], waiting no longer than `most`: whether no thread is
    /// writing.
    pub(super) fn stop_within(&mut self, most: Duration) -> bool {
        self.give_up();
        self.writer.settle_within(most)
    }
}

/// The part the net is written to. The net is the application's own file:
/// a link at its name is refused, not written through to a file of
/// somebody's.
pub(super) fn net_part(path: &Path) -> std::io::Result<Replacement> {
    Replacement::begin(path, Links::Refuse)
}

/// When the crash net is written, in Preferences.
#[derive(Debug, Clone, PartialEq)]
pub enum AutosaveMessage {
    /// The seconds from one to the next, as the number is dragged or typed.
    Every(f32),
    /// The seconds the hand is still first.
    Pause(f32),
    /// Either let go, or entered: the settings written.
    Kept,
}

impl Hani {
    /// One message of the two numbers in Preferences.
    pub(super) fn autosave_changed(&mut self, message: AutosaveMessage) {
        match message {
            // Owed, and written when the number is let go or entered.
            AutosaveMessage::Every(seconds) => {
                self.settings.set(&AUTOSAVE_EVERY, every_spec().held(seconds));
            }
            AutosaveMessage::Pause(seconds) => {
                self.settings.set(&AUTOSAVE_PAUSE, pause_spec().held(seconds));
            }
            AutosaveMessage::Kept => {
                self.keep_settings();
            }
        }
    }

    /// The two numbers in Preferences: how long from one crash net to the
    /// next, and how long the hand is still first.
    pub(super) fn autosave_rows(&self) -> Element<'_, Message> {
        let number =
            |label, setting: &'static Setting<f32>, spec, set: fn(f32) -> AutosaveMessage| {
                let now = self.settings.get(setting);
                crate::ui::number(&self.drafts, setting.key(), label, now, spec, move |seconds| {
                    Message::Autosave(set(seconds))
                })
                .on_release(Message::Autosave(AutosaveMessage::Kept))
            };
        column![
            number("Autosave every", &AUTOSAVE_EVERY, every_spec(), AutosaveMessage::Every),
            number("After a pause of", &AUTOSAVE_PAUSE, pause_spec(), AutosaveMessage::Pause)
                .tip("How long the pointer has been still before an autosave begins"),
        ]
        .spacing(crate::theme::S2)
        .into()
    }

    /// Begin writing the crash net, and return at once with it being written.
    ///
    /// Deliberately does NOT clear `unsaved` and does NOT touch
    /// `project_path`: this is not a save, it is something to recover from,
    /// and treating it as a save would suppress the very prompt that protects
    /// the real file. It also never writes over the user's own file.
    ///
    /// One that cannot be begun has failed ([`Hani::autosave_failed`]), like
    /// one that ends badly on the writing thread. None is begun while one is
    /// not heard of or a save is written ([`Hani::autosave_due`]).
    ///
    /// `last_autosave` is not set by the beginning: one that begins and is
    /// given up is no autosave, and is tried again at the next pause.
    #[debug_requires(!self.saves.under_way() && !self.autosave.in_flight())]
    pub(super) fn begin_autosave(&mut self) -> Task<Message> {
        let Some(path) = self.net.tried().map(Path::to_path_buf) else {
            return Task::none();
        };
        // Before the net is looked at: a folder that is gone, or is a file,
        // is no net refused.
        let folder = path.parent().unwrap_or(Path::new(""));
        if let Err(error) = std::fs::create_dir_all(folder) {
            self.autosave_failed(&format!("{}: {error}", crate::files::shown_path(folder)));
            return Task::none();
        }
        // Not over a net this build refuses, whoever put it there since the
        // start settled it (issue 535): it is settled again, and the write
        // goes where that says an interval later (`settings::AUTOSAVE_EVERY`). So is
        // one that had nowhere to go the last time, and one whose name
        // another copy came to while no claim was on it (issue 569).
        let claimed = self.net.claimed();
        let refused = claimed && matches!(super::net::look(&path), super::net::Found::Refused(_));
        if refused || !claimed || self.net.written().is_none() {
            // One given up may be just landing there.
            self.autosave.writer.settle();
            let said = self.settle_the_nets(folder, super::net::look);
            if refused {
                log::warn!("the autosave found a net it refuses at {}{said}", path.display());
            }
            if self.net.written().is_none() {
                let folder = crate::files::shown_path(folder);
                self.autosave_failed(&format!("nothing can be written in {folder}"));
                return Task::none();
            }
            if refused {
                // So that it is not looked at again on every frame after this.
                self.last_autosave = Instant::now();
                return Task::none();
            }
        }
        let Some(path) = self.net.written().map(Path::to_path_buf) else {
            return Task::none();
        };
        let part = match net_part(&path) {
            Ok(part) => part,
            Err(error) => {
                self.autosave_failed(&error);
                return Task::none();
            }
        };
        let writing = Writing::of(self.copied());
        let (answer_out, answer) = channel();
        self.autosave.under_way = Some(UnderWay { writing: writing.clone(), answer });
        self.autosave.writer.start("autosave", move || {
            let began = Instant::now();
            let written = writing.write(Ok(part));
            if written.is_ok() {
                let took = began.elapsed().as_secs_f64();
                log::info!("autosaved to {} in {took:.2} s", path.display());
            }
            let _ = answer_out.send(written);
        })
    }

    /// Take what the autosave under way came to, if it has been said.
    pub(super) fn hear_the_autosave(&mut self) {
        let Some(under_way) = &self.autosave.under_way else {
            return;
        };
        let written = match under_way.answer.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(nobody_answered()),
            Ok(written) => written,
        };
        self.autosave.under_way = None;
        self.last_autosave = Instant::now();
        match written {
            Ok(()) => self.autosave.next_failure_is_news(),
            // Whoever gives one up hears no more of it.
            Err(Unsaved::GivenUp | Unsaved::Overtaken) => {}
            Err(Unsaved::Written(why)) => self.autosave_failed(&why),
            Err(Unsaved::Replaced(why)) => self.autosave_failed(&why),
        }
    }

    /// An autosave failed: refused, as a document no file can hold (past the
    /// memory ceiling, most likely by its paint), or in the writing, as on a
    /// full disk. **The one end of every failure,** wherever it is found.
    ///
    /// It is tried again an interval from now and not before: a disk that is
    /// full now is full on the next frame. And it is **said on the status
    /// line once.** `status` is the line a person reads for what they asked
    /// for, and an autosave is not that, but one that fails goes on failing,
    /// so the net goes stale while they work and nothing else they can see
    /// says so. It is said again only once the document has been in a file
    /// since ([`Autosave::next_failure_is_news`]); between, the log has it.
    /// Nor is it said over the failure of a save they asked for, which stands
    /// until something they do is said in its place (issue 702): then it is
    /// kept for the next time it fails.
    fn autosave_failed(&mut self, why: &dyn std::fmt::Display) {
        let net = self.net.tried().unwrap_or(Path::new("nowhere"));
        log::warn!("could not autosave to {}: {why}", net.display());
        self.last_autosave = Instant::now();
        if !self.autosave.failure_said && !self.saves.say_a_failure_in(&self.status) {
            self.autosave.failure_said = true;
            self.status = Status::refused(format!("could not autosave: {why}"));
        }
    }

    /// Wait for a net of work in no file that is still being written, for the
    /// window to close on that work, and no longer than [`A_NETS_TIME`]. Why
    /// it is not down, if it is not: the net before it stands then.
    pub(super) fn wait_for_the_net(&mut self) -> Result<(), String> {
        if !self.autosave.writer.settle_within(A_NETS_TIME) {
            // It is not to land once the net's name is let go.
            self.autosave.give_up();
            return Err(format!("still being written after {} s", A_NETS_TIME.as_secs()));
        }
        let Some(under_way) = self.autosave.under_way.take() else {
            return Ok(());
        };
        match under_way.answer.try_recv().unwrap_or_else(|_| Err(nobody_answered())) {
            Ok(()) | Err(Unsaved::GivenUp | Unsaved::Overtaken) => Ok(()),
            Err(Unsaved::Written(why)) => Err(why),
            Err(Unsaved::Replaced(why)) => Err(why.to_string()),
        }
    }

    /// Give a write in flight up, because nobody wants its file any more: a
    /// save is asked for, or the document is let go. One that is down already
    /// is heard instead. The pause the next one waits for is counted from now.
    pub(super) fn give_up_autosave(&mut self) {
        self.hear_the_autosave();
        if self.autosave.in_flight() {
            self.autosave.give_up();
            self.last_activity = Instant::now();
        }
    }

    /// Whether `message` may change the document: any may but the answer of a
    /// write, a pointer that only moves ([`Hani::only_hovers`]) and the frame,
    /// and a frame by what is under way
    /// ([`Hani::a_frame_may_change_the_document`]). The moves of the pointer
    /// kept for the frame say so for themselves (`Hani::handle_moves`).
    pub(super) fn may_change_the_document(&self, message: &Message) -> bool {
        match message {
            Message::Frame => self.a_frame_may_change_the_document(),
            Message::Save(SaveMessage::Answered) | Message::Save(SaveMessage::WaitAnswered(_)) => {
                false
            }
            // Held until the saves are answered (`Hani::held_for_a_save`),
            // so that a close waits for a disk that does not answer where
            // it can be called off (`app/save_waits.rs`), and not here.
            message if self.saves.under_way() && super::saving::waits_for_a_save(message) => false,
            Message::TitleBar(TitleBarMessage::Close) => false,
            Message::Pointer(event) => !self.only_hovers(event),
            _ => true,
        }
    }

    /// Write the crash net and do not return until it is on the disk. What a
    /// test wants, and nothing in the running application does.
    #[cfg(test)]
    pub(super) fn write_autosave(&mut self) {
        let _ = self.begin_autosave();
        self.autosave.writer.settle_or_fail();
        self.hear_the_autosave();
    }

    /// Throw the crash net away, once its work is safely somewhere else, for
    /// the window to close. On a disk that does not answer within
    /// [`PATIENCE`] the net is left, and the next start offers it: to take it
    /// away would wait for that disk too (issue 747).
    pub(super) fn clear_autosave(&mut self) {
        // A write in flight is of a document that is saved or let go.
        if !self.autosave.stop_within(PATIENCE) {
            log::warn!("the autosave given up is still being written, and is left");
            return;
        }
        // Only where this session writes: never a net that stands, offered
        // and not dealt with (issue 558), nor a refused net left at its name.
        if let Some(path) = self.net.written() {
            std::fs::remove_file(path).ok();
        }
    }

    /// Whether a part is left in the autosave's folder, for a test to look
    /// for.
    #[cfg(test)]
    pub(super) fn autosave_left_a_part(&self) -> bool {
        let path = self.net.written().expect("an autosave file");
        !crate::files::parts_in(path.parent().expect("a folder")).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::adding::Insert;
    use crate::app::test_support::{
        HeldBack, Scratch, StuckDisk, busy_until_waited_for, centre_of_viewport,
        interval_and_pause_gone_by, painted_all_over, update, waited_for, with_ceiling,
        wrote_a_net,
    };
    use crate::app::top_card::Page;
    use crate::app::{
        BrushMessage, MaskGenerator, MaskMessage, OutlinerMessage, PaintTouch, PaintTouchMessage,
        PaintingMessage, PenButtonMessage, SaveMessage, SizeMessage, Tool,
    };
    use crate::message::{Message, PointerButton, PointerEvent};
    use crate::tablet::Tablet;
    use hani_core::BrushKind;
    use iced::Vector;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

    /// An application with something unsaved in it and somewhere of its own
    /// to autosave to.
    fn app(name: &str) -> (Hani, Scratch) {
        let directory = Scratch::new(&format!("autosave-{name}"));
        let mut app = Hani::with_tablet(Tablet::inert());
        app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
        carve(&mut app);
        (app, directory)
    }

    fn carve(app: &mut Hani) {
        let at = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
        app.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: at,
            size: SIZE,
        });
        app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
        assert!(app.unsaved, "the press carved nothing");
    }

    fn frame(app: &mut Hani) {
        drop(app.update(Message::Frame));
    }

    fn bytes_of(app: &Hani) -> Vec<u8> {
        let mut bytes = Vec::new();
        hani_core::project::write(&mut bytes, &app.doc, &app.project_state()).unwrap();
        bytes
    }

    /// The crash net begun with the writing thread held back until the hold is
    /// let go, so that whatever a test does comes while it is written.
    fn begun_and_held(app: &mut Hani) -> HeldBack {
        let held = HeldBack::of(app);
        begun(app);
        held
    }

    /// An autosave begun by a frame.
    fn begun(app: &mut Hani) {
        interval_and_pause_gone_by(app);
        frame(app);
        assert!(app.autosave.in_flight(), "an overdue autosave did not begin");
    }

    /// Let the thread end, and hear what it came to.
    fn ended(app: &mut Hani, held: HeldBack) {
        drop(held);
        app.autosave.writer.settle_or_fail();
        update(app, Message::Save(SaveMessage::Answered));
        assert!(!app.autosave.in_flight(), "nothing was heard of it");
    }

    fn net_of(app: &Hani) -> Vec<u8> {
        std::fs::read(app.net.written().expect("the tests' crash net")).unwrap()
    }

    fn dab(app: &mut Hani, brush: BrushKind) {
        update(app, Message::Brush(BrushMessage::Kind(brush)));
        press(app);
    }

    /// A press and a release of the tool in hand on the middle of the model.
    fn press(app: &mut Hani) {
        for event in [
            PointerEvent::Pressed {
                button: PointerButton::Left,
                position: centre_of_viewport(),
                size: SIZE,
            },
            PointerEvent::Released { button: PointerButton::Left },
        ] {
            update(app, Message::Pointer(event));
        }
    }

    fn seconds(app: &Hani, setting: &Setting<f32>) -> Duration {
        Duration::from_secs_f32(app.settings.get(setting))
    }

    /// The crash net is due as long after the last, and after the hand was
    /// last still, as Preferences says.
    #[test]
    fn the_net_is_due_when_preferences_says() {
        let mut app = crate::app::test_support::with_ball(5.0);
        app.unsaved = true;
        update(&mut app, Message::Autosave(AutosaveMessage::Every(600.0)));
        app.last_activity = app.last_autosave;
        assert_eq!(app.autosave_due(), Some(app.last_autosave + Duration::from_secs(600)));
        update(&mut app, Message::Autosave(AutosaveMessage::Pause(20.0)));
        app.last_activity = app.last_autosave + Duration::from_secs(590);
        assert_eq!(app.autosave_due(), Some(app.last_activity + Duration::from_secs(20)));
    }

    /// Whatever is done to the document after the crash net was begun, the
    /// net goes on to its end and is the bytes a save would have written as it
    /// began. It is not a save, and the next is not begun at once.
    #[test]
    fn the_crash_net_is_the_document_as_it_was_when_it_was_begun() {
        let (mut app, _directory) = app("as-it-began");
        app.write_autosave();
        let before = net_of(&app);
        dab(&mut app, BrushKind::Draw);
        let held = begun_and_held(&mut app);
        let as_it_began = bytes_of(&app);
        assert!(before != as_it_began, "the fixture needs a net to write over");

        let mut was = as_it_began.clone();
        let mut changed = |app: &mut Hani, what: &str| {
            frame(app);
            assert!(app.autosave.in_flight(), "{what} gave the write up");
            let is = bytes_of(app);
            assert!(is != was, "{what} changed nothing, so the test shows nothing");
            was = is;
        };
        dab(&mut app, BrushKind::Draw);
        changed(&mut app, "a stroke");
        dab(&mut app, BrushKind::Paint);
        changed(&mut app, "a stroke of paint");
        update(&mut app, Message::ToolChanged(Tool::Mask));
        press(&mut app);
        changed(&mut app, "a stroke of the mask");
        update(&mut app, Message::Undo);
        changed(&mut app, "an undo");
        app.doc.mark_everything_dirty();
        app.remesh_dirty();
        assert!(app.autosave.in_flight(), "a remesh gave the write up");
        assert!(net_of(&app) == before, "the net from before was touched");

        ended(&mut app, held);
        assert!(net_of(&app) == as_it_began, "the net is not the document as it began");
        assert!(!app.autosave_left_a_part(), "the part was left");
        assert!(app.unsaved, "an autosave is not a save");
        app.last_activity = hani_core::testing::ago(Duration::from_secs(600));
        frame(&mut app);
        assert!(!app.autosave.in_flight(), "it began again at once");
    }

    /// Where there is nowhere to write a net, none is begun and the clock is
    /// not set for one, which would wake a window at rest without end.
    #[test]
    fn with_nowhere_to_write_no_net_is_due() {
        let (mut app, _directory) = app("off");
        dab(&mut app, BrushKind::Draw);
        app.last_activity = hani_core::testing::ago(Duration::from_secs(600));
        app.last_autosave = app.last_activity;
        assert!(app.autosave_due().is_some(), "the fixture owes no net");
        app.net = super::super::net::Net::off();
        assert_eq!(app.autosave_due(), None, "a net is due with nowhere to write it");
        frame(&mut app);
        assert!(!app.autosave.in_flight(), "a net was begun with nowhere to write it");
    }

    /// Past half the memory ceiling the net lets its copy go before the
    /// document changes, by a message or by a frame that lands work done
    /// beside the window; and the next pause writes it. A frame that changes
    /// nothing leaves it be.
    #[test]
    fn past_half_the_ceiling_a_change_gives_the_net_up_first() {
        let (mut app, _directory) = app("crowded");
        app.write_autosave();
        dab(&mut app, BrushKind::Draw);
        let before = net_of(&app);
        // The resample asks for the room it knows it takes, and the Smooth of
        // the whole body takes none that is known.
        let smooth = Message::SmoothBody(crate::app::SmoothBodyMessage::Applied);
        let resample = Message::Size(SizeMessage::Resample(2.0 * super::super::VOXEL_SIZE_MM));
        for (how, lands) in [
            ("a stroke", None),
            ("an undo", None),
            ("a redo", None),
            ("a Smooth that lands", Some(smooth)),
            ("a resample that lands", Some(resample)),
        ] {
            let work = lands.map(|message| {
                let hold = app.long_work.hold_the_next();
                update(&mut app, message);
                assert!(app.long_work.is_running(), "it was not begun: {}", app.status);
                hold
            });
            let charged = hani_core::project::charged(&app.doc);
            with_ceiling(&mut app, charged * 2 - 1);
            let held = begun_and_held(&mut app);
            let writing = app.autosave.under_way.as_ref().unwrap().writing.clone();
            frame(&mut app);
            update(&mut app, Message::Save(SaveMessage::Answered));
            assert!(app.autosave.in_flight() && writing.holds_a_copy(), "{how}: given up early");
            match work {
                Some(hold) => {
                    drop(hold);
                    crate::app::test_support::settle_long_work(&mut app);
                }
                None if how == "an undo" => update(&mut app, Message::Undo),
                None if how == "a redo" => update(&mut app, Message::Redo),
                None => dab(&mut app, BrushKind::Draw),
            }
            assert!(!app.autosave.in_flight(), "{how} did not give the net up");
            assert!(!writing.holds_a_copy(), "{how}: the copy still shares the bricks");
            // Not at once, with the hand still on the model, and not an
            // interval off.
            let next_pause = app.last_activity + seconds(&app, &AUTOSAVE_PAUSE);
            assert_eq!(app.autosave_due(), Some(next_pause), "{how}: when the next is due");
            drop(held);
            app.autosave.writer.settle_or_fail();
            assert!(net_of(&app) == before, "{how}: the net from before was touched");
            assert!(!app.autosave_left_a_part(), "{how}: its part was left");
        }

        app.last_activity = hani_core::testing::ago(Duration::from_secs(600));
        frame(&mut app);
        assert!(app.autosave.in_flight(), "the next pause did not begin it");
        app.autosave.writer.settle_or_fail();
        frame(&mut app);
        assert!(net_of(&app) == bytes_of(&app), "the next pause did not write it");

        // With room for the copy nothing gives it up.
        let charged = hani_core::project::charged(&app.doc);
        with_ceiling(&mut app, charged * 2);
        let held = begun_and_held(&mut app);
        dab(&mut app, BrushKind::Draw);
        assert!(app.autosave.in_flight(), "with room for a copy a stroke gave it up");
        ended(&mut app, held);
    }

    /// A move of the pointer kept for the frame, and past half the ceiling a
    /// net begun by the clock before that frame comes: the move only hovers,
    /// since none is begun with a drag under way, and whichever message has it
    /// handled leaves the net to go on.
    #[test]
    fn past_half_the_ceiling_a_hover_leaves_a_net_begun_since() {
        let (mut app, _directory) = app("kept-move");
        let charged = hani_core::project::charged(&app.doc);
        with_ceiling(&mut app, charged * 2 - 1);
        let button = crate::pen::PenButton::Lower;
        for (preferences, next) in [
            (false, Message::Frame),
            (false, Message::Save(SaveMessage::Answered)),
            (
                false,
                Message::PenButton(PenButtonMessage::Pressed(button, crate::pen::PenPress::Up)),
            ),
            (
                true,
                Message::PenButton(PenButtonMessage::Pressed(button, crate::pen::PenPress::Down)),
            ),
        ] {
            app.page = preferences.then_some(Page::Preferences);
            interval_and_pause_gone_by(&mut app);
            let position = centre_of_viewport();
            update(&mut app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
            assert!(!app.moves.is_empty(), "the fixture needs a move kept");
            let held = HeldBack::of(&app);
            update(&mut app, Message::Wake);
            assert!(app.autosave.in_flight(), "the clock began none");
            assert!(!app.moves.is_empty(), "the clock handled the move");
            update(&mut app, next.clone());
            assert!(app.moves.is_empty(), "{next:?} did not handle the move");
            assert!(app.autosave.in_flight(), "{next:?}: a hover gave the net up");
            ended(&mut app, held);
        }
    }

    /// A button of the SpaceMouse is taken in the middle of a frame, from the
    /// thread that reads it, and past half the ceiling gives the net up before
    /// what it does.
    #[test]
    fn past_half_the_ceiling_a_button_of_the_puck_gives_the_net_up_first() {
        use crate::spacemouse::ButtonAction;
        let (mut app, _directory) = app("puck");
        dab(&mut app, BrushKind::Draw);
        let charged = hani_core::project::charged(&app.doc);
        with_ceiling(&mut app, charged * 2 - 1);
        for how in [ButtonAction::Undo, ButtonAction::Redo, ButtonAction::ToggleSymmetry] {
            app.spacemouse.config.buttons[0] = how;
            let _held = begun_and_held(&mut app);
            let before = bytes_of(&app);
            app.spacemouse.simulate_press(0);
            frame(&mut app);
            assert!(bytes_of(&app) != before, "{how:?} changed nothing");
            assert!(!app.autosave.in_flight(), "{how:?}: the net went on beside it");
        }
    }

    /// No net is begun while a replay is played: the frame that would begin it
    /// plays the replay's next events after it. The next pause has it.
    #[test]
    fn no_net_is_begun_while_a_replay_plays() {
        let (mut app, _directory) = app("replay");
        dab(&mut app, BrushKind::Draw);
        let charged = hani_core::project::charged(&app.doc);
        with_ceiling(&mut app, charged * 2 - 1);
        let recording = "hani-stroke 2\nframe\npress left 400 300 800 600\n\
                         move 410 300 800 600\nframe\nrelease left\nframe\nframe\n";
        let recording = crate::app::replay::Recording::parse(recording).expect("a recording");
        app.begin_replay(recording, 0, false);
        let _held = HeldBack::of(&app);
        let mut frames = 0;
        while app.replay.playing() {
            interval_and_pause_gone_by(&mut app);
            frame(&mut app);
            assert!(!app.autosave.in_flight(), "frame {frames} of the replay began one");
            frames += 1;
        }
        assert!(frames > 3, "the replay played nothing: {frames}");
        interval_and_pause_gone_by(&mut app);
        frame(&mut app);
        assert!(app.autosave.in_flight(), "none was begun once the replay was over");
    }

    /// Past half the ceiling a net is given up for its copy's sake, and so not
    /// once the copy is let go: with only the disk and the reading back to
    /// come, it goes on beside a change and is put down.
    #[test]
    fn past_half_the_ceiling_a_net_that_is_encoded_is_not_given_up() {
        let (mut app, _directory) = app("encoded");
        let as_it_began = bytes_of(&app);
        let part = net_part(app.net.written().expect("the tests' crash net")).unwrap();
        let charged = hani_core::project::charged(&app.doc);
        with_ceiling(&mut app, charged * 2 - 1);
        // As `begin_autosave` has it, and held where it is all encoded.
        let writing = Writing::of(app.copied());
        let (answer_out, answer) = channel();
        let under_way = UnderWay { writing: writing.clone(), answer };
        app.autosave.under_way = Some(under_way);
        assert!(app.autosave.copy_held() > 0, "the copy is there, and nobody has read it");
        let (encoded, is_encoded) = channel();
        let (let_go, held) = channel::<()>();
        let _ = app.autosave.writer.start("autosave", move || {
            let written = writing.write_checked(part, |out| {
                let outline = writing.encode(out);
                let _ = encoded.send(());
                let _ = held.recv();
                outline
            });
            let _ = answer_out.send(written);
        });
        waited_for("the encoding", move || is_encoded.recv()).unwrap();

        dab(&mut app, BrushKind::Draw);
        assert!(app.autosave.in_flight(), "it was given up with its copy let go");
        assert!(bytes_of(&app) != as_it_began, "the stroke changed nothing");
        drop(let_go);
        app.autosave.writer.settle_or_fail();
        update(&mut app, Message::Save(SaveMessage::Answered));
        assert!(!app.autosave.in_flight(), "nothing was heard of it");
        assert!(net_of(&app) == as_it_began, "it is not the document as it began");
    }

    /// A ball dragged out on the model and set down.
    fn a_ball_set_down(app: &mut Hani, own_body: bool) {
        set_down(app, Insert::Shape(hani_core::solid::Form::Ball), own_body);
    }

    /// The same of a model of the user's, a gear kept once for the tests.
    fn a_model_set_down(app: &mut Hani, own_body: bool) {
        use crate::app::models;
        static GEAR: std::sync::OnceLock<crate::app::maps::MapName> = std::sync::OnceLock::new();
        let gear = *GEAR.get_or_init(|| {
            let obj = models::tests::gear_obj(12, 9.0, 12.0, 4.0);
            models::keep("Gear of every door", obj.as_bytes(), "obj").expect("kept")
        });
        set_down(app, Insert::Model(gear), own_body);
    }

    fn set_down(app: &mut Hani, what: Insert, own_body: bool) {
        update(app, Message::Add(crate::app::AddMessage::Chosen(Some(what))));
        update(app, Message::Add(crate::app::AddMessage::SeparateToggled(own_body)));
        crate::app::test_support::press(app, centre_of_viewport());
        let position = centre_of_viewport() + Vector::new(45.0, 10.0);
        update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
        update(app, Message::Frame);
        crate::app::test_support::release(app);
    }

    /// A net begun with room for its copy is given up by what makes the
    /// document grow past it, before it grows where that is known: a change
    /// the ceiling has room for without the copy is made, and is not made
    /// beside it.
    #[test]
    fn a_net_begun_with_room_is_given_up_by_the_change_that_takes_it() {
        use crate::app::test_support::{charged, settle_long_work};
        type Does = fn(&mut Hani);
        let painted: Does = |app| {
            update(app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
            update(app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
            update(app, Message::Painting(PaintingMessage::FillLike(255)));
            // The press alone: the release after it would ask again.
            let (button, position) = (PointerButton::Left, centre_of_viewport());
            let pressed = PointerEvent::Pressed { button, position, size: SIZE };
            update(app, Message::Pointer(pressed));
        };
        let coated: Does = |app| {
            update(app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
            update(app, Message::Painting(PaintingMessage::Coated));
        };
        let resampled: Does = |app| {
            let finer = app.doc.voxel_size() / 2.0;
            update(app, Message::Size(SizeMessage::Resample(finer)));
            settle_long_work(app);
        };
        let duplicated: Does = |app| {
            update(app, Message::Outliner(OutlinerMessage::Duplicated));
        };
        let added: Does = |app| {
            update(
                app,
                Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
            )
        };
        let masked: Does =
            |app| update(app, Message::Mask(MaskMessage::Generated(MaskGenerator::Smoothness)));
        let filtering: Does = |app| {
            update(app, Message::Mask(MaskMessage::Generated(MaskGenerator::Smoothness)));
            update(app, Message::Mask(MaskMessage::FilterChosen(hani_core::MaskFilter::Grow)));
        };
        let filtered: Does = |app| update(app, crate::app::test_support::amount_step(1.0));
        let armed: Does = |app| {
            update(app, Message::ToolChanged(Tool::Transform));
            assert!(app.gizmo.is_some(), "{}", app.status);
        };
        let armed_on_a_folder: Does = |app| {
            update(app, Message::Outliner(OutlinerMessage::Grouped));
            let folder = app.doc.nodes().iter().find(|node| !node.is_body()).expect("a folder").id;
            update(app, Message::ToolChanged(Tool::Transform));
            update(app, Message::Outliner(OutlinerMessage::Selected(folder)));
            assert_eq!(app.gizmo.map(|gizmo| gizmo.body), Some(folder), "{}", app.status);
        };
        // As a handle would leave it, and made larger, so that it grows.
        let baked: Does = |app| {
            let gizmo = app.gizmo.as_mut().expect("armed");
            gizmo.placement.scale = glam::Vec3::splat(1.2);
            app.rebake_gizmo();
        };
        // Another part, clear of the ball that is there, and the parts found.
        let in_two_parts: Does = |app| {
            app.doc.active_volume_mut().seed_sphere(glam::Vec3::X * 16.0, 4.0);
            app.remesh_dirty();
            crate::app::test_support::look_for_parts(app);
        };
        let taken_apart: Does = |app| {
            update(app, Message::Outliner(OutlinerMessage::SplitConfirmed));
            settle_long_work(app);
        };
        let capped: Does = |app| {
            let volume = app.doc.active_volume_mut();
            hani_core::testing::mask_where(volume, |world| world.y > 3.0);
        };
        let extracted: Does =
            |app| update(app, Message::Hollow(crate::app::HollowMessage::ExtractApplied));
        let nothing: Does = |_| {};
        for (what, ready, does) in [
            ("a fill of paint", nothing, painted),
            ("a coat of paint", nothing, coated),
            ("a finer resample", nothing, resampled),
            ("a duplicate", nothing, duplicated),
            ("a body added", nothing, added),
            ("a generated mask", nothing, masked),
            ("a mask's filter", filtering, filtered),
            ("a shape set down", nothing, |app| a_ball_set_down(app, false)),
            ("a shape set down as a body", nothing, |app| a_ball_set_down(app, true)),
            ("a model set down", nothing, |app| a_model_set_down(app, false)),
            ("a model set down as a body", nothing, |app| a_model_set_down(app, true)),
            ("a body taken apart", in_two_parts, taken_apart),
            ("a plate extracted", capped, extracted),
            ("a gizmo's bake", armed, baked),
            ("a gizmo's bake of a folder", armed_on_a_folder, baked),
        ] {
            // What it comes to, from one that is not written.
            let (mut alone, _folder) = app("grows-alone");
            ready(&mut alone);
            let (before, as_it_was) = (charged(&alone), bytes_of(&alone));
            does(&mut alone);
            let (after, done) = (charged(&alone), bytes_of(&alone));
            assert!(done != as_it_was, "{what} changed nothing: {}", alone.status);

            let (mut app, _directory) = app("grows");
            ready(&mut app);
            assert_eq!(charged(&app), before);
            // Room for it alone, and for the copy beside the document as it
            // is: one byte short of the two of them, or, of what is put in
            // place of something as large, no more than those two.
            with_ceiling(&mut app, before + before.max(after - 1));
            let _held = begun_and_held(&mut app);
            frame(&mut app);
            assert!(app.autosave.in_flight(), "{what}: given up with room for it");
            does(&mut app);
            assert!(bytes_of(&app) == done, "{what} was not done: {}", app.status);
            assert!(!app.autosave.in_flight(), "{what}: past the ceiling with the copy");
        }
    }

    /// An autosave given up on a disk that does not answer holds nobody up:
    /// the change is made, another document is put in place and a save is
    /// begun with its thread still at the copy. No other autosave is begun
    /// until it has left it, and then one is.
    #[test]
    fn a_net_given_up_on_a_slow_disk_is_not_waited_for() {
        let (mut app, directory) = app("slow-disk");
        let charged = hani_core::project::charged(&app.doc);
        with_ceiling(&mut app, charged * 2 - 1);
        // As `begin_autosave` has it, with a disk of the test's.
        let writing = Writing::of(app.copied());
        let (answer_out, answer) = channel();
        app.autosave.under_way = Some(UnderWay { writing: writing.clone(), answer });
        let (mut disk, stuck) = StuckDisk::new();
        let encoding = writing.clone();
        let _ = app.autosave.writer.start("autosave", move || {
            let _ = answer_out.send(encoding.encode(&mut disk).map(|_| ()));
        });
        let stuck = stuck.reached();

        let before = bytes_of(&app);
        dab(&mut app, BrushKind::Draw);
        assert!(bytes_of(&app) != before, "the stroke changed nothing");
        assert!(!app.autosave.in_flight() && writing.holds_a_copy(), "the fixture is not stuck");
        interval_and_pause_gone_by(&mut app);
        assert_eq!(app.autosave_due(), None, "two copies beside the document");
        frame(&mut app);
        assert!(!app.autosave.in_flight(), "two copies beside the document");

        with_ceiling(&mut app, u64::MAX);
        let path = directory.join("sculpt.hani");
        let _ = app.begin_save(path.clone());
        assert!(app.saves.under_way(), "the save was waited for: {}", app.status);
        dab(&mut app, BrushKind::Draw);
        assert!(!path.exists() && writing.holds_a_copy(), "the disk came back by itself");

        drop(stuck);
        let _ = app.settle_saves();
        assert!(path.is_file(), "{}", app.status);
        update(&mut app, Message::Save(SaveMessage::Answered));
        interval_and_pause_gone_by(&mut app);
        frame(&mut app);
        assert!(app.autosave.in_flight(), "none was begun once the disk was back");
        app.autosave.writer.settle_or_fail();
    }

    /// The autosave's folder gone while the application runs, and a file in
    /// its place: said once, tried again an interval on, and used once it is
    /// back. The same of a folder in which nothing can be written any more,
    /// every name of a net being held.
    #[test]
    fn a_folder_that_is_back_is_autosaved_to_again() {
        for how in ["a file for the folder", "every name held"] {
            let (mut app, directory) = app("folder-back");
            let folder = directory.join("state");
            app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
            app.write_autosave();
            assert!(wrote_a_net(&app), "{how}: {}", app.status);
            std::fs::remove_dir_all(&folder).unwrap();
            if how == "every name held" {
                for number in 1..=crate::app::net::NET_NAMES {
                    let held = folder.join(crate::app::net::net_name(number));
                    std::fs::create_dir_all(held.join("in the way")).unwrap();
                }
            } else {
                std::fs::write(&folder, b"no folder").unwrap();
            }

            for said in ["could not autosave: ", "quiet"] {
                app.status = Status::told("quiet");
                interval_and_pause_gone_by(&mut app);
                update(&mut app, Message::Wake);
                assert!(app.status.starts_with(said), "{how}: {}", app.status);
                // The reason, and not only that nothing can be written.
                let exists = app.status.contains("exists");
                assert_eq!(exists, said != "quiet" && folder.is_file(), "{how}: {}", app.status);
                waits_for_the_interval(&mut app, how);
            }
            // A save and a net cleared touch nothing that is in the way.
            app.clear_autosave();
            assert!(folder.exists(), "{how}: what was in the way was removed");

            if folder.is_dir() {
                std::fs::remove_dir_all(&folder).unwrap();
            } else {
                std::fs::remove_file(&folder).unwrap();
            }
            begun(&mut app);
            app.autosave.writer.settle_or_fail();
            update(&mut app, Message::Save(SaveMessage::Answered));
            assert!(net_of(&app) == bytes_of(&app), "{how}: {}", app.status);
        }
    }

    /// Another document put in place of the one a net is written of: nobody
    /// wants that net, and it does not land.
    #[test]
    fn a_document_let_go_takes_its_net_under_way_with_it() {
        let (mut app, _directory) = app("let-go");
        let held = begun_and_held(&mut app);
        app.reset_sculpt_to(6.0);
        assert!(!app.autosave.in_flight(), "the net of a document let go is still written");
        drop(held);
        app.autosave.writer.settle_or_fail();
        assert!(!wrote_a_net(&app), "the net of a document let go was put down");
        assert!(!app.autosave_left_a_part());
    }

    /// A save clears the crash net, and a write in flight is told so and
    /// waited for, or it might put one back after it.
    #[test]
    fn clearing_the_crash_net_ends_a_write_in_flight() {
        let (mut app, _directory) = app("cleared");
        app.write_autosave();
        assert!(wrote_a_net(&app));
        let waited_for = busy_until_waited_for(&app);
        begun(&mut app);
        let writing = app.autosave.under_way.as_ref().expect("one under way").writing.clone();
        app.clear_autosave();
        assert!(!app.autosave.in_flight());
        assert!(writing.given_up(), "the whole of the net was waited for");
        assert!(waited_for.load(Ordering::Acquire), "the thread that writes was not waited for");
        assert!(!wrote_a_net(&app), "the crash net is still there after it was cleared");
        assert!(!app.autosave_left_a_part());
    }

    /// It failed, and has been heard: none is begun by the frames after it,
    /// though the hand is long off the model, and the next is due an interval
    /// from the failure.
    fn waits_for_the_interval(app: &mut Hani, how: &str) {
        let long_ago = hani_core::testing::ago(Duration::from_secs(600));
        app.last_activity = long_ago;
        for _ in 0..3 {
            frame(app);
            assert!(!app.autosave.in_flight(), "{how}: it began again at once");
        }
        assert!(app.last_autosave > long_ago, "{how}: the failure was not noted");
        assert_eq!(
            app.autosave_due(),
            Some(app.last_autosave + seconds(app, &AUTOSAVE_EVERY)),
            "{how}"
        );
    }

    /// A net that cannot be written is tried again at the next interval and
    /// not on the next frame, and the status line says it once, until one has
    /// gone through: one that cannot be begun, one written whole that cannot
    /// be put in its place, one that no file holds, and one whose thread
    /// stopped.
    #[test]
    fn a_failed_autosave_waits_for_the_next_interval_and_is_said_once() {
        let (mut app, directory) = app("failed");
        app.reset_sculpt_to(6.0);
        carve(&mut app);
        let fails = |app: &mut Hani, how: &str, said: &str| {
            app.status = Status::told("quiet");
            app.autosave.writer.settle_or_fail();
            update(app, Message::Save(SaveMessage::Answered));
            waits_for_the_interval(app, how);
            assert!(app.status.starts_with(said), "{how}: {}", app.status);
            assert!(!app.autosave_left_a_part(), "{how}: the part was left");
        };

        // No part can be made for it. None is ever under way, so the note of
        // the failure is all that keeps the next frame from trying again.
        let blocked = crate::files::InTheWay::of(&directory.join("autosave.hani"));
        interval_and_pause_gone_by(&mut app);
        let before = app.last_autosave;
        update(&mut app, Message::Wake);
        assert!(app.status.starts_with("could not autosave: "), "{}", app.status);
        assert!(app.last_autosave > before, "it is tried again on every frame after");
        waits_for_the_interval(&mut app, "in the beginning");
        drop(blocked);
        interval_and_pause_gone_by(&mut app);
        app.write_autosave();
        assert!(wrote_a_net(&app), "{}", app.status);

        // A folder with something in it, where the net goes, put there while
        // it is written.
        let in_the_way = directory.join("autosave.hani");
        std::fs::remove_file(&in_the_way).unwrap();
        for said in ["could not autosave: ", "quiet"] {
            let held = begun_and_held(&mut app);
            std::fs::create_dir_all(in_the_way.join("in the way")).unwrap();
            drop(held);
            fails(&mut app, "in the replacing", said);
            std::fs::remove_dir_all(&in_the_way).unwrap();
        }
        interval_and_pause_gone_by(&mut app);
        app.write_autosave();
        assert!(wrote_a_net(&app), "{}", app.status);

        // More pictures than a file holds, which is found when they are come
        // to and not at the beginning.
        let too_much = hani_core::reference::MOST_SECTION_BYTES as usize;
        let picture = hani_core::reference::Reference::new(
            "too much".into(),
            vec![0; too_much].into(),
            0.0,
            1.0,
        );
        let kept = app.references.planes[0].replace(picture);
        begun(&mut app);
        fails(&mut app, "in the writing", "could not autosave: ");
        app.references.planes[0] = kept;
        interval_and_pause_gone_by(&mut app);
        app.write_autosave();

        begun(&mut app);
        // Its thread ends with nothing said.
        app.autosave.under_way.as_mut().unwrap().answer = channel().1;
        fails(&mut app, "no answer", "could not autosave: the thread that writes it stopped");
    }

    /// What an autosave costs the thread that draws (issue 661), for the two
    /// documents of `what_a_save_holds`: the frame that begins it, the longest
    /// of the frames after that, the time until the net is on the disk with a
    /// frame every sixtieth of a second, and a dab of Draw made at once after
    /// the beginning, beside one made with no autosave. And, with a dab every
    /// tenth of a second from the beginning on, whether the net was down
    /// within three seconds, and when. And how long one given up is waited
    /// for, at moments spread over the write, and how long giving it up takes
    /// with nobody waiting. Printed, not asserted; the folder is named as there.
    ///
    /// ```text
    /// HANI_MEASURE_IN=<folder> cargo test --release -p hani-app -- --ignored --nocapture what_an_autosave_costs
    /// ```
    #[test]
    #[ignore = "a measurement, not a test"]
    fn what_an_autosave_costs() {
        let folder = match std::env::var_os("HANI_MEASURE_IN") {
            Some(parent) => Scratch::under(std::path::Path::new(&parent), "autosave"),
            None => Scratch::new("autosave"),
        };
        let mut app = painted_all_over();
        app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Draw)));
        let dab = |app: &mut Hani| {
            let began = Instant::now();
            for event in [
                PointerEvent::Pressed {
                    button: PointerButton::Left,
                    position: centre_of_viewport(),
                    size: SIZE,
                },
                PointerEvent::Released { button: PointerButton::Left },
            ] {
                update(app, Message::Pointer(event));
            }
            began.elapsed()
        };
        let timed_frame = |app: &mut Hani| {
            let began = Instant::now();
            frame(app);
            began.elapsed()
        };
        let sixtieth = Duration::from_micros(16_667);
        for (what, finer) in [
            ("painted ball", None),
            ("a third of the voxel", Some(super::super::VOXEL_SIZE_MM / 3.0)),
        ] {
            if let Some(voxel) = finer {
                crate::app::test_support::resampled_to(&mut app, voxel);
            }
            let mut spent = [const { Vec::new() }; 9];
            for _ in 0..11 {
                app.last_activity = Instant::now();
                spent[0].push(timed_frame(&mut app));
                interval_and_pause_gone_by(&mut app);
                let began = Instant::now();
                spent[1].push(timed_frame(&mut app));
                let mut longest = Duration::ZERO;
                while app.autosave.in_flight() {
                    let one = timed_frame(&mut app);
                    longest = longest.max(one);
                    std::thread::sleep(sixtieth.saturating_sub(one));
                }
                spent[2].push(longest);
                spent[3].push(began.elapsed());
                assert!(wrote_a_net(&app), "{}", app.status);
            }
            for _ in 0..11 {
                app.last_activity = Instant::now();
                spent[4].push(dab(&mut app));
                update(&mut app, Message::Undo);
                interval_and_pause_gone_by(&mut app);
                frame(&mut app);
                spent[5].push(dab(&mut app));
                app.autosave.writer.settle();
                frame(&mut app);
                update(&mut app, Message::Undo);
            }
            let mut never = 0;
            for _ in 0..5 {
                interval_and_pause_gone_by(&mut app);
                let net = app.net.written().expect("somewhere to save to").to_path_buf();
                std::fs::remove_file(&net).expect("the net before it");
                let began = Instant::now();
                frame(&mut app);
                let mut next = began;
                while !wrote_a_net(&app) && began.elapsed() < Duration::from_secs(3) {
                    if Instant::now() >= next {
                        dab(&mut app);
                        update(&mut app, Message::Undo);
                        next += Duration::from_millis(100);
                    }
                    let one = timed_frame(&mut app);
                    std::thread::sleep(sixtieth.saturating_sub(one));
                }
                if wrote_a_net(&app) {
                    spent[6].push(began.elapsed());
                } else {
                    never += 1;
                }
                app.autosave.writer.settle();
                frame(&mut app);
            }
            // Spread over the whole of a write.
            let whole = spent[3].iter().max().copied().expect("eleven of them");
            for part in 0..11 {
                interval_and_pause_gone_by(&mut app);
                frame(&mut app);
                std::thread::sleep(whole * part / 11);
                let began = Instant::now();
                app.give_up_autosave();
                spent[8].push(began.elapsed());
                app.autosave.stop();
                spent[7].push(began.elapsed());
            }
            println!("{what}, {} bytes:", bytes_of(&app).len());
            let named = [
                "a frame with no autosave",
                "the frame that begins it",
                "the longest frame after",
                "until it is down, the hand still",
                "a dab with no autosave",
                "a dab at once after it began",
                "until it is down, the hand at work",
                "given up, and waited for",
                "given up, and not waited for",
            ];
            for (name, mut spent) in named.into_iter().zip(spent) {
                spent.sort();
                let ms = |at: usize| spent[at].as_secs_f64() * 1000.0;
                if let Some(last) = spent.len().checked_sub(1) {
                    println!("  {name}: median {:.2} ms, worst {:.2} ms", ms(last / 2), ms(last));
                }
            }
            println!("  not down in three seconds of the hand at work: {never} of 5");
        }
    }
}
