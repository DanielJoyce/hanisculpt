// SPDX-License-Identifier: AGPL-3.0-only

//! The models of the insert brushes made ready beside the window. Issue 230.
//!
//! A model is read, parsed and made a field the first time it is wanted
//! (`app/models.rs`), which for a mesh of 300,000 triangles is most of a
//! second. It was done on the thread that draws, by the press that took it in
//! hand or by the panel that drew its picture.
//!
//! * **Taken in hand**, it is in hand at once, and is made ready on a thread of
//!   its own. A press before that sets nothing down, and says why. One that
//!   cannot be made ready is put away again, with the reason.
//! * **Its picture** is asked for when the place for it comes into view, and
//!   is made after what is in hand, one model at a time. Until then the model's
//!   name stands there, or on a brush's tile the bare ground.
//! * **Of no more use, it ends**: another model taken in hand, or none, unless
//!   its picture is wanted; and a picture's gives way to the one in hand, and
//!   is begun again after it.
//! * **What is made** goes where every made model is held
//!   (`models::forget_made`), within the same bytes. One too large to be held
//!   there is handed to what waits for it: the brush in hand, which holds it,
//!   and the pictures, drawn as it comes ([`Hani::model_made`]).
//!
//! The finer making, as a model is set down, is a long work
//! (`Hani::set_down_beside`): it changes the document, and there is one writer
//! of history.
//!
//! In a browser there are no threads, and a model is made where it is wanted,
//! as it was. So it is in a test that does not ask for this
//! ([`Makings::beside`]).

use std::sync::Arc;

use hani_core::progress::Progress;
use iced::Task;
use iced::futures::channel::oneshot;

use super::adding::{AddState, Insert};
use super::in_browser::BROWSER;
use super::maps::MapName;
use super::models::{self, Asking, Fineness, Model, Ready};
use super::status::Status;
use super::{Hani, long_work};
use crate::app::{AddMessage, ModelsMessage};
use crate::message::Message;

/// The models being made ready, and those that wait to be.
pub(super) struct Makings {
    /// Whether they are made on a thread of their own. See the module
    /// documentation.
    pub(super) beside: bool,
    /// Those whose pictures are wanted, the first asked for first.
    wanted: Vec<MapName>,
    under_way: Option<UnderWay>,
    begun: u64,
    /// What was in hand before the model that waits, to go back to if that
    /// cannot be made ready.
    pub(super) before: Option<Insert>,
}

impl Default for Makings {
    fn default() -> Self {
        Self {
            beside: !BROWSER && !cfg!(test),
            wanted: Vec::new(),
            under_way: None,
            begun: 0,
            before: None,
        }
    }
}

struct UnderWay {
    name: MapName,
    /// Which it is, for the answer of one that was ended not to be taken for
    /// it.
    number: u64,
    progress: Arc<Progress>,
}

impl AddState {
    /// The model in hand, while it is not ready.
    pub(super) fn waits_for(&self) -> Option<MapName> {
        match self.what {
            Some(Insert::Model(name)) if self.lent.is_none() => Some(name),
            _ => None,
        }
    }
}

impl Hani {
    /// What a picture of a model is asked for with.
    pub(super) fn asking(&self) -> Asking {
        Asking {
            room: self.read_room(),
            beside: self.makings.beside,
            holding: self.inserts.lent.clone(),
        }
    }

    /// The place for a picture of `name` came into view, and there is none.
    pub(super) fn picture_wanted(&mut self, name: MapName) {
        if self.makings.beside && !self.makings.wanted.contains(&name) {
            self.makings.wanted.push(name);
        }
    }

    /// After every message: end the making that is of no more use, and begin
    /// the next.
    pub(super) fn go_on_making(&mut self) -> Option<Task<Message>> {
        let in_hand = self.inserts.waits_for();
        let Makings { wanted, under_way, .. } = &self.makings;
        if in_hand.is_none() && wanted.is_empty() && under_way.is_none() {
            return None;
        }
        let asking = self.asking();
        let room = asking.room;
        // Made or refused meanwhile, by a set-down or by a file taken in.
        self.makings.wanted.retain(|name| models::is_yet_to_be_made(*name, &asking));
        let next = in_hand.or_else(|| self.makings.wanted.first().copied());
        if let Some(under_way) = &self.makings.under_way {
            if next == Some(under_way.name) {
                return None;
            }
            under_way.progress.stop();
            self.makings.under_way = None;
        }
        let name = next.filter(|_| self.makings.beside)?;
        self.makings.begun += 1;
        let number = self.makings.begun;
        let progress = Arc::new(Progress::default());
        let telling = Arc::clone(&progress);
        self.makings.under_way = Some(UnderWay { name, number, progress });
        let (say, said) = oneshot::channel();
        let begun = long_work::beside_the_window(move || {
            let made = models::made_ready(name, Fineness::Preview, room, telling.whole());
            // Nobody waits for one that was ended.
            let _ = say.send(match made {
                Ok(Some(ready)) => Ok(ready),
                Ok(None) => Err("its making was ended".to_string()),
                Err(refused) => Err(refused.why),
            });
        });
        if !begun {
            let why = "no thread could be started".to_string();
            return Some(Task::done(made(name, number, Err(why))));
        }
        Some(Task::perform(said, move |said| {
            made(name, number, said.unwrap_or_else(|_| Err("its making stopped".to_string())))
        }))
    }

    /// A model was made ready, or could not be.
    pub(super) fn model_made(
        &mut self,
        name: MapName,
        number: u64,
        made: Result<Arc<Ready>, String>,
    ) {
        if self.makings.under_way.take_if(|under_way| under_way.number == number).is_none() {
            return;
        }
        // Another by now, or over the ceiling: still wanted, and begun again.
        let ceiling = self.read_room().ceiling();
        if made.as_ref().is_ok_and(|ready| !ready.is_still(name, ceiling)) {
            return;
        }
        self.makings.wanted.retain(|wanted| *wanted != name);
        let waits = self.inserts.waits_for() == Some(name);
        match made {
            Ok(ready) if !waits => self.picture_while_it_is_there(name, ready),
            Err(_) if !waits => {}
            made => self.what_waits_was_made(name, made),
        }
    }

    /// The model kept as `name`, which is in hand and waits, is ready; or it
    /// cannot be, and is put away again with the reason.
    fn what_waits_was_made(&mut self, name: MapName, made: Result<Arc<Ready>, String>) {
        match made {
            Ok(ready) => {
                self.inserts.lent = Some(ready);
                self.refresh_turn_picture();
            }
            Err(why) => {
                // As it was before, where that is of the same insert brush.
                let before = self.makings.before.take();
                let before = before.filter(|what| self.inserts.group_holds(*what));
                self.add_changed(AddMessage::Chosen(before));
                // That one was refused too, where it is made at once.
                if !self.makings.beside && self.inserts.waits_for() == Some(name) {
                    self.add_changed(AddMessage::Chosen(None));
                }
                self.say(Status::refused(format!("{}: {why}", name.as_str())));
            }
        }
    }

    /// The library was read again, and the name of the model in hand may find
    /// another file, or none: it is taken up again, as a press would make it,
    /// and one that is what it was stays in hand.
    pub(super) fn take_the_model_up_again(&mut self) {
        // What is being made may be of the file from before. If it is wanted
        // still, it is begun again after this message.
        if let Some(under_way) = self.makings.under_way.take() {
            under_way.progress.stop();
        }
        let Some(Insert::Model(name)) = self.inserts.what else {
            return;
        };
        let room = self.read_room();
        if self.inserts.lent.as_ref().is_some_and(|ready| ready.is_still(name, room.ceiling())) {
            return;
        }
        self.inserts.lent = None;
        if !self.makings.beside {
            let made = models::ready(name, Fineness::Preview, room);
            self.what_waits_was_made(name, made);
        }
    }

    /// `ready`, the model kept as `name`, was made for its pictures. One too
    /// large to be kept is gone before the next view draws them, so they are
    /// drawn now.
    fn picture_while_it_is_there(&self, name: MapName, ready: Arc<Ready>) {
        if !models::is_yet_to_be_made(name, &self.asking()) {
            return;
        }
        let asking = Asking { holding: Some(ready), ..self.asking() };
        let model = Model::Kept(name);
        let _ = self.model_picture_of(model, &asking);
        for (preset, _) in self.studio.presets.palette() {
            if preset.add.and_then(|setup| Model::of_kind(setup.what)) == Some(model) {
                let _ = self.tile_picture_of(preset, &asking);
            }
        }
    }
}

fn made(name: MapName, number: u64, made: Result<Arc<Ready>, String>) -> Message {
    Message::Models(ModelsMessage::Made { name, number, made })
}

#[cfg(test)]
#[path = "making_tests.rs"]
mod making_tests;
