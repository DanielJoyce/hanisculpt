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
//! "Changed" is that *Save* would write something else than is kept
//! ([`Hani::taken_up`]), and the heading, Save and Revert all ask it. The
//! brush in hand goes on being the one it was taken up as while it is of
//! its sort, also where it has come to be the same as another of the
//! palette: Draw with Stamp on is Draw changed, and not Rivets, since Draw
//! is what Save writes over (issue 325).
//!
//! A brush that says nothing of its size, as most that come with the
//! application do, takes up the size in hand. Moved since then it is
//! changed, Save gives the brush that size as its own, and Revert puts back
//! the one it was taken up at (issue 819, `app/tool_own/since_taken.rs`).
//! Its strength is the same. Until 2026-12-29 Save left both out.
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
use crate::message::{KeepMessage, Message, StudioMessage, Workspace};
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

/// The palette brush the brush in hand was taken up as.
pub(super) struct TakenUp {
    /// Its place on the palette.
    at: usize,
    /// It, as it is kept.
    pub preset: Preset,
    place: Place,
    /// The brush in hand, as *Save* writes it over this one.
    saved: Preset,
    /// Whether that differs from what is kept.
    pub changed: bool,
}

impl TakenUp {
    /// Whether the brush in hand is of the sort of the kept one.
    fn keeps_its_sort(&self) -> bool {
        Sort::of(&self.preset) == Sort::of(&self.saved)
    }
}

impl Hani {
    /// The palette brush the brush in hand was taken up as, if it is of
    /// its [`Sort`]: a part in hand in Transform is not a changed Draw
    /// (issue 297).
    pub(super) fn taken_up(&self) -> Option<TakenUp> {
        self.taken_up_of_any_sort().filter(TakenUp::keeps_its_sort)
    }

    /// The place on the palette of the brush that a brush of `kind` is in
    /// hand as: the one it was taken up as, `from`, if that is still there,
    /// and otherwise the classic brush of its family, which is what a brush
    /// chosen by its family's own button is.
    pub(super) fn in_hand_as_at(&self, from: Option<&str>, kind: BrushKind) -> Option<usize> {
        let palette = self.studio.presets.palette();
        let named = |name: &str| palette.iter().position(|(preset, _)| preset.name == name);
        from.and_then(named).or_else(|| named(kind.label()))
    }

    /// The palette brush the brush in hand is in hand as, whatever sort
    /// either is ([`Self::in_hand_as_at`]).
    fn taken_up_of_any_sort(&self) -> Option<TakenUp> {
        let at = self.in_hand_as_at(self.kept_as.from.as_deref(), self.brush.kind)?;
        let (preset, place) = self.studio.presets.palette()[at];
        let saved = self.saved_over(preset);
        let changed = saved.size_mm != preset.size_mm
            || saved.strength != preset.strength
            || !preset.is(&saved);
        Some(TakenUp { at, preset: preset.clone(), place, saved, changed })
    }

    /// The size and the strength the palette brush in hand says it has.
    pub(super) fn kept_says(&self) -> (Option<f32>, Option<f32>) {
        let taken = self.taken_up_of_any_sort();
        taken.map_or((None, None), |taken| (taken.preset.size_mm, taken.preset.strength))
    }

    /// The brush in hand as *Save* writes it over `kept`. Its size and its
    /// strength are what `kept` says of them, or that it says nothing,
    /// until the person changes them (issue 819): a size the model scaled,
    /// a file opened set or the lattice holds down is not the brush's. Nor
    /// is one said of it since, by its file read again or the first
    /// restored, what is in hand.
    fn saved_over(&self, kept: &Preset) -> Preset {
        let now = self.preset_now(kept.name.clone());
        let number = |kept: Option<f32>, now: Option<f32>, moved: bool| {
            if moved { now } else { kept }
        };
        Preset {
            size_mm: number(kept.size_mm, now.size_mm, self.size_moved(kept.size_mm)),
            strength: number(kept.strength, now.strength, self.strength_moved(kept.strength)),
            ..now
        }
    }

    /// The palette brush in hand, which the grid lights: the one it was
    /// taken up as while its settings are that one's, and for a brush of
    /// another sort than that the one it is the same as. None for a
    /// changed brush.
    ///
    /// A brush that leaves its size to the hand is still that brush at
    /// another size, and stays lit.
    pub(super) fn lit(&self) -> Option<usize> {
        match self.taken_up() {
            Some(taken) => {
                let own_numbers =
                    |kept: Option<f32>, saved: Option<f32>| kept.is_none() || kept == saved;
                let same = own_numbers(taken.preset.size_mm, taken.saved.size_mm)
                    && own_numbers(taken.preset.strength, taken.saved.strength)
                    && taken.preset.is(&taken.saved);
                same.then_some(taken.at)
            }
            None => {
                let palette = self.studio.presets.palette();
                Self::same_as(&palette, &self.preset_now(String::new()))
            }
        }
    }

    /// The palette brush the brush in hand was taken up as, if *Save* and
    /// *Revert* have something to do: its place on the palette, and it. For
    /// the tests, which ask what the row and the heading both show.
    #[cfg(test)]
    pub(super) fn changed_from(&self) -> Option<(usize, Preset, Place)> {
        self.changed(self.taken_up()).map(|taken| (taken.at, taken.preset, taken.place))
    }

    /// The place of the brush the application starts with, if it is kept
    /// otherwise than it is in hand.
    pub(super) fn start_brush_kept_otherwise(&self) -> Option<usize> {
        self.changed(self.taken_up()).map(|taken| taken.at)
    }

    /// `taken`, if the brush in hand differs from it. The mask is no brush
    /// to keep.
    fn changed(&self, taken: Option<TakenUp>) -> Option<TakenUp> {
        taken.filter(|taken| taken.changed && self.tool != super::Tool::Mask)
    }

    /// Whether a new brush kept in the open workspace is one it shows: in
    /// Transform, whose palette is the parts, a brush that adds (issue
    /// 329, `app/offered.rs`).
    pub(super) fn keeps_here(&self) -> bool {
        self.desk.now != Workspace::Transform || self.inserts.setup().is_some()
    }

    pub(super) fn keep_changed(&mut self, message: KeepMessage) {
        match message {
            KeepMessage::Save => {
                // Asked without the sort, which is asked below whatever
                // sent the message.
                let Some(taken) = self.changed(self.taken_up_of_any_sort()) else {
                    return;
                };
                let keeps_its_sort = taken.keeps_its_sort();
                let (from, preset) = (taken.preset, taken.saved);
                if preset.add.is_some_and(|setup| setup.what == super::adding::Kind::Body) {
                    self.status = "a copy of a body cannot be kept as a brush: the body is this \
                                   document's"
                        .to_string();
                    return;
                }
                // A kept brush keeps what it does. See [`Sort`].
                if !keeps_its_sort {
                    self.status = format!("not saved: {} is another kind of brush", from.name);
                    return;
                }
                if !self.studio.presets.put(preset.clone()) {
                    self.status = "no room for another brush: forget one first".to_string();
                    return;
                }
                self.kept_as.from = Some(from.name.clone());
                self.numbers_kept();
                self.status = match Presets::write(&self.places, &preset) {
                    Ok(()) => format!("brush saved: {}", from.name),
                    Err(why) => format!("brush saved until the application closes: {why}"),
                };
            }
            KeepMessage::SaveAsOpened => {
                // A part taken up over a brush of another sort is named for
                // itself: "Ball 2", and not "Draw 2".
                let suggested = self
                    .taken_up()
                    .map(|taken| taken.preset.name)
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
                if let Some(taken) = self.changed(self.taken_up_of_any_sort()) {
                    let (at, from) = (taken.at, taken.preset);
                    let says = (from.size_mm.is_some(), from.strength.is_some());
                    self.taking_up_again(says, |app| {
                        drop(app.studio_changed(StudioMessage::PresetChosen(at)));
                    });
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
        if !self.keeps_here() {
            self.status = "a brush kept in Transform is one that adds".to_string();
            return false;
        }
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
        self.numbers_kept();
        self.status = match Presets::write(&self.places, &preset) {
            Ok(()) => format!("brush kept: {name}"),
            Err(why) => format!("brush kept until the application closes: {why}"),
        };
        true
    }

    /// The name of the palette brush in hand, unchanged.
    fn lit_name(&self) -> Option<String> {
        self.lit().map(|at| self.studio.presets.palette()[at].0.name.clone())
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
                        crate::ui::button_secondary(
                            "Keep",
                            self.keeps_here().then(|| keep(KeepMessage::SaveAsKept))
                        ),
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
        let taken = self.changed(self.taken_up_of_any_sort());
        let revert = taken.is_some().then(|| keep(KeepMessage::Revert));
        let place = taken.filter(TakenUp::keeps_its_sort).map(|taken| taken.place);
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
                        self.keeps_here().then(|| keep(KeepMessage::SaveAsOpened))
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
mod changed_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod new_name_tests;
#[cfg(test)]
mod sort_tests;
#[cfg(test)]
mod walk_tests;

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
