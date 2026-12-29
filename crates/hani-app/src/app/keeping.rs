// SPDX-License-Identifier: AGPL-3.0-only

//! Save, Save as new and Revert for the brush in hand.
//!
//! Asked for by the maintainer on 2026-11-27: "some kind of per items
//! settings system (brush / tool dirty, save or save as new button)".
//!
//! A brush is taken up from the palette, by its button or its key, and
//! then changed: its size, its profile, what it does, its picture. Before
//! this the panel's heading said `DRAW, CHANGED` and the only way to keep
//! the change was to open *+ Add a brush* on the palette and keep it under
//! a new name. Now the brush remembers which brush it was taken up as, and
//! while it differs from that one, the top of its section offers:
//!
//! * **Save**, over the brush it came from. One of the user's own is
//!   rewritten; one that comes with the application is kept as the user's
//!   own version of it, marked on the palette, and *Restore the one that
//!   came with it* puts the original back, as it already did.
//! * **Save as new…**, under a name typed there, which no brush has yet
//!   (`app/presets/new_name.rs`, issue 326).
//! * **Revert**, the brush as it was kept.
//!
//! "Changed" is what the palette already meant by it: the brush in hand is
//! none of the palette's (`Hani::lit`). A brush that says nothing of its
//! size, as most that come with the application do, is not changed by a
//! change of size, and saving it over itself does not start saying one.
//!
//! The brushes that add are brushes on the palette like the rest, so the
//! same three buttons stand at the top of PLACE. The tools that are not
//! brushes on the palette (the mask, the cut, the deformers) have no kept
//! versions to differ from, and are not covered.
//!
//! **Save never turns a kept brush into another kind** (issue 297).
//! Place in Transform takes a ball up without the palette, and the brush
//! in hand went on being reckoned as the one last taken up, or, with none,
//! as Draw: Save wrote Draw over as a ball, and Draw added balls from
//! then on. A brush in hand of another sort than the one it was taken up
//! as ([`Sort`]) has changed from nothing, so Save is greyed and Save as
//! new is what keeps it, under the part's own name; and Save itself
//! refuses to write a kept brush over with one of another sort, however
//! it was sent. Revert writes nothing, and still takes up the brush the
//! one in hand was taken up as, of whatever sort.

use iced::widget::{row, text_input};
use iced::{Element, Length};

use hani_core::BrushKind;

use super::Hani;
use super::adding::Kind;
use super::presets::{Place, Preset, Presets};
use crate::message::{KeepMessage, Message, StudioMessage};
use crate::theme;

/// Which brush is in hand as, and the name being typed for a new one.
#[derive(Debug, Default)]
pub(super) struct KeepingState {
    /// The palette brush last taken up or kept, by name.
    pub from: Option<String>,
    /// The name typed for Save as new, while it is open.
    pub naming: Option<String>,
    /// How many brushes have been taken up, from the palette or held: which
    /// brush is in hand, for the prompt of `app/said.rs`. Saving does not
    /// count, since the brush in hand is the same one.
    pub taken: u32,
}

impl KeepingState {
    /// Another brush taken up.
    pub fn took_up(&mut self) {
        self.taken = self.taken.wrapping_add(1);
    }
}

/// The kind of brush a brush is, by what a drag with it does. Save never
/// changes it (issue 297).
///
/// A brush on the field is one sort whatever it does: what it does is
/// among its settings (EFFECT, on the Tool tab), and a change there may change its
/// family (`Actions::family`). A brush that adds is a sort by what
/// a drag with it adds, since PLACE offers every one of them to whatever
/// is in hand: a part set down, a cable, a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sort {
    /// Shapes the field.
    Strokes,
    /// Drags the surface along: [`BrushKind::Move`].
    Moves,
    /// Lays paint: [`BrushKind::Paint`].
    Paints,
    /// Sets down a shape, or one of an insert brush's models.
    SetsDown,
    /// Lays a cable, along the model or hung.
    Cable,
    /// Presses a vector displacement map.
    Map,
    /// Adds a copy of a body, which a brush never keeps.
    Body,
}

impl Sort {
    pub(super) fn of(preset: &Preset) -> Sort {
        match preset.add.map(|setup| setup.what) {
            None => match preset.kind {
                BrushKind::Move => Sort::Moves,
                BrushKind::Paint => Sort::Paints,
                _ => Sort::Strokes,
            },
            Some(Kind::Shape(_) | Kind::Model(_) | Kind::Nothing) => Sort::SetsDown,
            Some(Kind::Laid | Kind::Hung) => Sort::Cable,
            Some(Kind::Map(_)) => Sort::Map,
            Some(Kind::Body) => Sort::Body,
        }
    }
}

impl Hani {
    /// The palette brush the brush in hand was taken up as, if it has
    /// changed since: its place on the palette, and it.
    ///
    /// The one last taken up, if it is still there, and otherwise the
    /// classic brush of the family in hand, which is what a brush chosen by
    /// its family's own button is.
    ///
    /// None when that brush is of another [`Sort`] than the one in hand: a
    /// part in hand in Transform is not a changed Draw (issue 297).
    pub(super) fn changed_from(&self) -> Option<(usize, Preset, Place)> {
        let now = self.preset_now(String::new());
        Self::of_its_sort(self.taken_up_as(&now), &now)
    }

    /// `taken`, if it is of the sort of `now`, the brush in hand.
    fn of_its_sort(
        taken: Option<(usize, Preset, Place)>,
        now: &Preset,
    ) -> Option<(usize, Preset, Place)> {
        taken.filter(|(_, from, _)| Sort::of(from) == Sort::of(now))
    }

    /// The palette brush that `now`, the brush in hand, was taken up as,
    /// if it has changed since, whatever sort of brush either is.
    fn taken_up_as(&self, now: &Preset) -> Option<(usize, Preset, Place)> {
        if self.tool == super::Tool::Mask {
            return None;
        }
        let palette = self.studio.presets.palette();
        if Self::lit(&palette, now).is_some() {
            return None;
        }
        let named = |name: &str| palette.iter().position(|(preset, _)| preset.name == name);
        let at = self
            .kept_as
            .from
            .as_deref()
            .and_then(named)
            .or_else(|| named(self.brush.kind.label()))?;
        let (preset, place) = palette[at];
        Some((at, preset.clone(), place))
    }

    pub(super) fn keep_changed(&mut self, message: KeepMessage) {
        match message {
            KeepMessage::Save => {
                // Asked without the sort, which is asked below whatever
                // sent the message.
                let now = self.preset_now(String::new());
                let Some((_, from, _)) = self.taken_up_as(&now) else {
                    return;
                };
                let mut preset = Preset { name: from.name.clone(), ..now };
                // What the kept brush left to the hand, it leaves still.
                if from.size_mm.is_none() {
                    preset.size_mm = None;
                }
                if from.strength.is_none() {
                    preset.strength = None;
                }
                if preset.add.is_some_and(|setup| setup.what == super::adding::Kind::Body) {
                    self.status = "a copy of a body cannot be kept as a brush: the body is this \
                                   document's"
                        .to_string();
                    return;
                }
                // A kept brush keeps what it does. See [`Sort`].
                if Sort::of(&preset) != Sort::of(&from) {
                    self.status = format!("not saved: {} is another kind of brush", from.name);
                    return;
                }
                if !self.studio.presets.put(preset.clone()) {
                    self.status = "no room for another brush: forget one first".to_string();
                    return;
                }
                self.kept_as.from = Some(from.name.clone());
                self.status = match Presets::write(&self.places, &preset) {
                    Ok(()) => format!("brush saved: {}", from.name),
                    Err(why) => format!("brush saved until the application closes: {why}"),
                };
            }
            KeepMessage::SaveAsOpened => {
                // A part taken up over a brush of another sort is named for
                // itself: "Ball 2", and not "Draw 2".
                let suggested = self
                    .changed_from()
                    .map(|(_, from, _)| from.name)
                    .or_else(|| self.lit_name())
                    .or_else(|| self.part_name())
                    .map(|name| self.studio.presets.numbered(&self.places, &name))
                    .unwrap_or_default();
                self.kept_as.naming = Some(suggested);
            }
            KeepMessage::SaveAsNamed(name) => {
                if self.kept_as.naming.is_some() {
                    self.kept_as.naming = Some(name.chars().take(96).collect());
                }
            }
            KeepMessage::SaveAsKept => {
                let Some(name) = self.kept_as.naming.clone() else {
                    return;
                };
                if self.keep_as_new(&name) {
                    self.kept_as.naming = None;
                }
            }
            KeepMessage::SaveAsClosed => self.kept_as.naming = None,
            KeepMessage::Revert => {
                // Of whatever sort: it writes nothing.
                let now = self.preset_now(String::new());
                if let Some((at, from, _)) = self.taken_up_as(&now) {
                    drop(self.studio_changed(StudioMessage::PresetChosen(at)));
                    self.status = format!("brush back as it was kept: {}", from.name);
                }
            }
        }
    }

    /// Keep the brush in hand as a new one under the name `typed`, and say
    /// so: what *Save as new* and the palette's *Keep* both do. `false`,
    /// with nothing kept and the status line saying why, when it is not.
    /// The field the name was typed in is the caller's, and is cleared only
    /// for a brush that was kept.
    pub(super) fn keep_as_new(&mut self, typed: &str) -> bool {
        let name = match self.studio.presets.new_name(&self.places, typed) {
            Ok(name) => name,
            Err(refused) => {
                self.status = refused.to_string();
                return false;
            }
        };
        let preset = self.preset_now(name.clone());
        if preset.add.is_some_and(|setup| setup.what == Kind::Body) {
            self.status = "a copy of a body cannot be kept as a brush: the body is this document's"
                .to_string();
            return false;
        }
        if !self.studio.presets.put(preset.clone()) {
            self.status = "no room for another brush: forget one first".to_string();
            return false;
        }
        // It is what is in hand.
        self.kept_as.from = Some(name.clone());
        self.status = match Presets::write(&self.places, &preset) {
            Ok(()) => format!("brush kept: {name}"),
            Err(why) => format!("brush kept until the application closes: {why}"),
        };
        true
    }

    /// The name of the palette brush in hand, unchanged.
    fn lit_name(&self) -> Option<String> {
        let now = self.preset_now(String::new());
        let palette = self.studio.presets.palette();
        Self::lit(&palette, &now).map(|at| palette[at].0.name.clone())
    }

    /// The name of the part in hand, as PLACE and the bar name it.
    fn part_name(&self) -> Option<String> {
        let what = self.preset_now(String::new()).add?.what;
        Some(match what {
            Kind::Model(name) => name.as_str().to_string(),
            Kind::Map(map) => map.label().to_string(),
            what => what.label().to_string(),
        })
    }

    /// Save, Save as new and Revert, the first and last pressable while the
    /// brush in hand has changed; the name field while Save as new is open.
    ///
    /// **Always there for a brush, and not only once it has changed**: seen
    /// on a screen, a row that came and went moved every control under it
    /// by a row's height, under the pointer that was about to press one.
    pub(super) fn keeping_bar(&self) -> Option<Element<'_, Message>> {
        if self.tool == super::Tool::Mask {
            return None;
        }
        let keep = |message: KeepMessage| Message::Keep(message);
        if let Some(name) = &self.kept_as.naming {
            return Some(
                row![
                    text_input("name the new brush", name)
                        .on_input(move |name| keep(KeepMessage::SaveAsNamed(name)))
                        .on_submit(keep(KeepMessage::SaveAsKept))
                        .padding(theme::PAD_FIELD)
                        .size(theme::LABEL_SIZE)
                        .width(Length::Fill),
                    crate::ui::tip(
                        crate::ui::button_secondary("Keep", Some(keep(KeepMessage::SaveAsKept))),
                        "Keep it as a new one under this name"
                    ),
                    crate::ui::tip(
                        crate::ui::button_secondary(
                            "Cancel",
                            Some(keep(KeepMessage::SaveAsClosed))
                        ),
                        "Keep nothing new"
                    ),
                ]
                .spacing(theme::S1)
                .into(),
            );
        }
        let now = self.preset_now(String::new());
        let taken = self.taken_up_as(&now);
        let revert = taken.is_some().then(|| keep(KeepMessage::Revert));
        let place = Self::of_its_sort(taken, &now).map(|(_, _, place)| place);
        let save = crate::ui::tip(
            crate::ui::button_secondary("Save", place.map(|_| keep(KeepMessage::Save))),
            match place {
                Some(Place::Core) => "Keep these settings as your version of this brush",
                _ => "Keep these settings in this brush",
            },
        );
        Some(
            row![
                save,
                crate::ui::tip(
                    crate::ui::button_secondary(
                        "Save as new…",
                        Some(keep(KeepMessage::SaveAsOpened))
                    ),
                    "Keep these settings as a new brush of their own",
                ),
                crate::ui::tip(
                    crate::ui::button_secondary("Revert", revert),
                    "Put this brush back as it was kept",
                ),
            ]
            .spacing(theme::S1)
            .into(),
        )
    }
}

#[cfg(test)]
mod new_name_tests;
#[cfg(test)]
mod sort_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::StudioMessage;
    use hani_core::brush::compound::Actions;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    fn choose(app: &mut Hani, name: &str) {
        let at = app
            .studio
            .presets
            .palette()
            .iter()
            .position(|(preset, _)| preset.name == name)
            .expect("the brush is on the palette");
        update(app, Message::Studio(StudioMessage::PresetChosen(at)));
    }

    fn place_of(app: &Hani, name: &str) -> Option<Place> {
        app.studio
            .presets
            .palette()
            .iter()
            .find(|(preset, _)| preset.name == name)
            .map(|(_, place)| *place)
    }

    /// Something only a changed brush does: what it is made of.
    fn change(app: &mut Hani) {
        let actions = Actions { push: 0.4, inflate: 0.3, ..Actions::default() };
        update(app, Message::Studio(StudioMessage::ActionsChosen(actions)));
    }

    #[test]
    fn a_brush_taken_up_and_changed_says_so_and_offers_to_keep_it() {
        let mut app = app();
        choose(&mut app, "Clay");
        assert!(app.changed_from().is_none(), "a brush just taken up is not changed");
        // The row stands, so that nothing under it moves when it changes.
        assert!(app.keeping_bar().is_some());
        change(&mut app);
        let (_, from, place) = app.changed_from().expect("the change was not seen");
        assert_eq!(from.name, "Clay");
        assert_eq!(place, Place::Core);
        assert!(app.keeping_bar().is_some());
        assert!(app.live_brush_name().ends_with("CHANGED"), "{}", app.live_brush_name());

        // Revert puts it back as it was kept.
        update(&mut app, Message::Keep(KeepMessage::Revert));
        assert!(app.changed_from().is_none(), "Revert left it changed");
        assert_eq!(app.live_brush_name(), "CLAY");
    }

    #[test]
    fn save_over_a_brush_that_came_keeps_the_users_version_of_it() {
        let mut app = app();
        choose(&mut app, "Clay");
        change(&mut app);
        update(&mut app, Message::Keep(KeepMessage::Save));
        assert!(app.status.starts_with("brush saved: Clay"), "{}", app.status);
        assert_eq!(place_of(&app, "Clay"), Some(Place::Changed));
        assert!(app.changed_from().is_none(), "saved, it is still changed");
        assert_eq!(app.live_brush_name(), "CLAY");
        // The size was the hand's before, and is still.
        let kept = app.studio.presets.list.iter().find(|preset| preset.name == "Clay").unwrap();
        assert_eq!(kept.size_mm, None);
    }

    #[test]
    fn save_as_new_keeps_a_brush_under_the_name_typed_and_takes_it_up() {
        let mut app = app();
        choose(&mut app, "Draw");
        change(&mut app);
        update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
        assert_eq!(app.kept_as.naming.as_deref(), Some("Draw 2"));
        update(&mut app, Message::Keep(KeepMessage::SaveAsNamed("Puffy draw".to_string())));
        update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
        assert_eq!(app.kept_as.naming, None, "the name field is still open");
        assert_eq!(place_of(&app, "Puffy draw"), Some(Place::Own));
        assert_eq!(place_of(&app, "Draw"), Some(Place::Core), "the brush it came from changed");
        assert!(app.changed_from().is_none());
        assert_eq!(app.live_brush_name(), "PUFFY DRAW");

        // Changed again, Save is over the new one.
        change(&mut app);
        let actions = Actions { push: 0.9, ..Actions::default() };
        update(&mut app, Message::Studio(StudioMessage::ActionsChosen(actions)));
        assert_eq!(app.changed_from().map(|(_, from, _)| from.name), Some("Puffy draw".into()));
    }

    #[test]
    fn save_as_new_without_a_name_stays_open_and_cancel_closes_it() {
        let mut app = app();
        choose(&mut app, "Draw");
        change(&mut app);
        update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
        update(&mut app, Message::Keep(KeepMessage::SaveAsNamed("  ".to_string())));
        update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
        assert!(app.kept_as.naming.is_some(), "a nameless brush closed the field");
        assert!(app.status.contains("name"), "{}", app.status);
        update(&mut app, Message::Keep(KeepMessage::SaveAsClosed));
        assert!(app.kept_as.naming.is_none());
        assert!(app.changed_from().is_some(), "cancel lost the change");
    }

    #[test]
    fn the_mask_is_not_a_brush_to_keep() {
        let mut app = app();
        choose(&mut app, "Draw");
        change(&mut app);
        update(&mut app, Message::ToolChanged(super::super::Tool::Mask));
        assert!(app.changed_from().is_none());
        assert!(app.keeping_bar().is_none());
    }
}
