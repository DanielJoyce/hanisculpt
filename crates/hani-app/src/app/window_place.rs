// SPDX-License-Identifier: AGPL-3.0-only

//! The window comes up as it was left: as large, in the same place where the
//! system says the place (Wayland does not), and maximised if it was (issue
//! 454).
//!
//! It is one setting, [`WINDOW`], set at each move and resize and written once
//! it has been still (`app/still.rs`): a write at each step of a drag would
//! be some hundred. A maximised window keeps the size
//! and the place it goes back to.
//!
//! **In what units.** The system's logical pixels: iced gives a window's
//! size over the interface's own factor as well, which is undone here, or a
//! window would shrink by it at each start. The first window is made before
//! the monitor has been asked, so *Auto*'s factor is 1 then and another soon
//! after (`app/ui_scale.rs`): an answer carries the factor it was asked at,
//! and one out of date is asked again.
//!
//! **Off every screen**, where a screen it was on has gone, it would come up
//! where nobody can reach it. Where the screens are is known in pixels, and
//! how many of those a logical one is only once there is a window, so it is
//! looked at as soon as there is ([`Hani::bring_the_window_back`]), and one
//! that is off them is made as a new one is, in the middle of the main one.

use iced::{Point, Size, Task, window};

use super::Hani;
use crate::message::Message;
use crate::screens::Rect;
use crate::settings::{Settings, Value, WINDOW};

/// Where a window is, how large, and whether it is maximised.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowPlace {
    pub size: Size,
    pub at: Option<Point>,
    pub maximized: bool,
}

/// The least a window comes up at, and the most.
const LEAST: Size = Size::new(480.0, 320.0);
const MOST: Size = Size::new(16384.0, 16384.0);

/// How much of the bar along the top, which is what a window is moved by,
/// has to be on a screen: this wide, and this far down.
const HOLD: Size = Size::new(120.0, 24.0);

/// How far above a screen its top edge may be, for a border that is not seen.
const ABOVE: f32 = 8.0;

/// As X writes a geometry: `1280x800+40-10`, and `maximized` after it.
impl Value for WindowPlace {
    type Range = ();

    fn parsed(text: &str) -> Option<Self> {
        let (text, maximized) = match text.strip_suffix(" maximized") {
            Some(text) => (text, true),
            None => (text, false),
        };
        let number = |text: &str| text.parse::<i32>().ok().map(|number| number as f32);
        let (size, at) = match text.find(['+', '-']) {
            Some(at) => (&text[..at], Some(&text[at..])),
            None => (text, None),
        };
        let (width, height) = size.split_once('x')?;
        let at = match at {
            None => None,
            Some(at) => {
                let (x, y) = at.split_at(1 + at[1..].find(['+', '-'])?);
                Some(Point::new(number(x)?, number(y)?))
            }
        };
        Some(Self { size: Size::new(number(width)?, number(height)?), at, maximized })
    }

    fn written(&self) -> String {
        let mut text = format!("{:.0}x{:.0}", self.size.width, self.size.height);
        if let Some(at) = self.at {
            text += &format!("{:+}{:+}", at.x.round() as i32, at.y.round() as i32);
        }
        if self.maximized {
            text += " maximized";
        }
        text
    }

    fn held(self, (): &Self::Range) -> Self {
        let width = self.size.width.round().clamp(LEAST.width, MOST.width);
        let height = self.size.height.round().clamp(LEAST.height, MOST.height);
        let at = self.at.map(|at| Point::new(at.x.round(), at.y.round()));
        Self { size: Size::new(width, height), at, ..self }
    }

    #[cfg(test)]
    fn ends((): &Self::Range) -> Option<(f32, f32)> {
        None
    }
}

/// What a window says of itself, all of it in the system's logical pixels
/// but the size, which is over the interface's factor as well.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stands {
    pub size: Size,
    pub at: Option<Point>,
    pub maximized: bool,
    /// The system's factor: pixels to a logical one.
    pub scale: f32,
    /// The interface's factor when it was asked, which its size is over.
    pub interface: f32,
}

/// Ask the window how it stands.
pub(super) fn ask(id: window::Id, interface: f32) -> Task<Stands> {
    window::size(id).then(move |size| {
        window::position(id).then(move |at| {
            window::scale_factor(id).then(move |scale| {
                // Last: a window is as large as the screen before the system
                // says that it is maximised.
                window::is_maximized(id).map(move |maximized| Stands {
                    size,
                    at,
                    maximized,
                    scale,
                    interface,
                })
            })
        })
    })
}

/// What iced multiplies the first window's size by: the interface's factor,
/// before the monitor is measured.
fn factor_at_the_start(kept: &Settings) -> f32 {
    super::ui_scale::UiScale::of(kept.get(&crate::settings::INTERFACE_SCALE)).factor()
}

/// `settings` for the window the application starts in, over the size and
/// the place kept, if any is.
pub fn as_kept(kept: &Settings, settings: &mut window::Settings) {
    let Some(place) = kept.get(&WINDOW) else { return };
    settings.size = place.size * (1.0 / factor_at_the_start(kept));
    settings.maximized = place.maximized;
    if let Some(at) = place.at {
        settings.position = window::Position::Specific(at);
    }
}

/// Where a window at `window` is to be moved to, if no screen has enough of
/// its top to move it by: the middle of the main one. Not where nothing is
/// known of the screens.
fn brought_back(window: Rect, new: Size, scale: f32, screens: &[Rect]) -> Option<Point> {
    let main = screens.first()?;
    let hold = HOLD * scale;
    let shared = |from: f32, long: f32, other: f32, other_long: f32| {
        (from + long).min(other + other_long) - from.max(other)
    };
    let held = screens.iter().any(|screen| {
        shared(window.x, window.width, screen.x, screen.width) >= hold.width
            && window.y >= screen.y - ABOVE * scale
            && window.y + hold.height <= screen.y + screen.height
    });
    let middle = |from: f32, long: f32, own: f32| from + ((long - own) / 2.0).max(0.0);
    (!held).then(|| {
        Point::new(middle(main.x, main.width, new.width), middle(main.y, main.height, new.height))
    })
}

/// The window itself.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowMessage {
    /// It is there.
    Opened(iced::window::Id),
    /// It was moved or resized.
    Changed(iced::window::Id),
    /// How it stands, asked after that.
    Stands(iced::window::Id, crate::app::window_place::Stands),
    /// How it stands as it comes up where it was left.
    CameUp(iced::window::Id, crate::app::window_place::Stands),
}

impl Hani {
    /// The window was moved or resized: what it is now is asked of it.
    pub(super) fn window_changed(&mut self, message: WindowMessage) -> Task<Message> {
        match message {
            WindowMessage::Opened(id) => return self.look_where_the_window_is(id),
            WindowMessage::Changed(id) => return self.ask_how_it_stands(id),
            // Its size is over a factor that is another by now, as where the
            // monitor was measured meanwhile.
            WindowMessage::Stands(id, stands) if self.is_out_of_date(stands) => {
                return self.ask_how_it_stands(id);
            }
            WindowMessage::CameUp(id, stands) if self.is_out_of_date(stands) => {
                return self.look_where_the_window_is(id);
            }
            WindowMessage::Stands(_, stands) => self.note_the_window(stands),
            WindowMessage::CameUp(id, stands) => {
                return self.bring_the_window_back(id, stands, &crate::screens::all());
            }
        }
        Task::none()
    }

    fn ask_how_it_stands(&self, id: window::Id) -> Task<Message> {
        ask(id, self.interface_scale())
            .map(move |stands| Message::Window(WindowMessage::Stands(id, stands)))
    }

    fn is_out_of_date(&self, stands: Stands) -> bool {
        stands.interface != self.interface_scale()
    }

    fn note_the_window(&mut self, stands: Stands) {
        let size = stands.size * self.interface_scale();
        // Windows moves a minimised window far off and makes it nothing.
        if size.width < 1.0 || size.height < 1.0 {
            return;
        }
        let before = self.settings.get(&WINDOW);
        let now = match before {
            Some(before) if stands.maximized => WindowPlace { maximized: true, ..before },
            // What a new one is, to go back to.
            None if stands.maximized => {
                WindowPlace { size: self.a_new_ones_size(), at: None, maximized: true }
            }
            _ => WindowPlace { size, at: stands.at, maximized: false },
        }
        .held(&());
        if before != Some(now) {
            self.settings.set(&WINDOW, Some(now));
        }
    }

    /// The window came up: look whether that is on a screen, if it is where it
    /// was left.
    fn look_where_the_window_is(&self, id: window::Id) -> Task<Message> {
        if self.settings.get(&WINDOW).is_none_or(|place| place.at.is_none()) {
            return Task::none();
        }
        ask(id, self.interface_scale())
            .map(move |stands| Message::Window(WindowMessage::CameUp(id, stands)))
    }

    /// The size a new window is made at, in the system's logical pixels.
    fn a_new_ones_size(&self) -> Size {
        crate::window_settings().size * factor_at_the_start(&self.settings)
    }

    /// One off every screen is as a new one is: as large, and on the main
    /// screen. One that is maximised is on a screen, and it is what it goes
    /// back to that may be off them: that is forgotten.
    fn bring_the_window_back(
        &mut self,
        id: window::Id,
        stands: Stands,
        screens: &[Rect],
    ) -> Task<Message> {
        let Some(place) = self.settings.get(&WINDOW).filter(|_| stands.maximized) else {
            return match self.where_to_bring_it(stands, screens) {
                Some(to) => {
                    window::resize(id, self.a_new_ones_size() * (1.0 / self.interface_scale()))
                        .chain(window::move_to(id, to))
                }
                None => Task::none(),
            };
        };
        let size = place.size * (1.0 / self.interface_scale());
        if self.where_to_bring_it(Stands { size, at: place.at, ..stands }, screens).is_some() {
            let size = self.a_new_ones_size();
            self.settings.set(&WINDOW, Some(WindowPlace { size, at: None, maximized: true }));
        }
        Task::none()
    }

    /// Where a window that stands so is to be moved to, in the system's
    /// logical pixels, if it is off every one of `screens`.
    fn where_to_bring_it(&self, stands: Stands, screens: &[Rect]) -> Option<Point> {
        let at = stands.at?;
        let scale = if crate::screens::IN_POINTS { 1.0 } else { stands.scale };
        let size = stands.size * self.interface_scale() * scale;
        let window =
            Rect { x: at.x * scale, y: at.y * scale, width: size.width, height: size.height };
        let to = brought_back(window, self.a_new_ones_size() * scale, scale, screens)?;
        Some(Point::new(to.x / scale, to.y / scale))
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use crate::app::{DocumentMessage, SaveMessage, TitleBarMessage};
    use proptest::prelude::*;

    fn stands(width: f32, height: f32, at: (f32, f32)) -> Stands {
        let (size, at) = (Size::new(width, height), Some(Point::new(at.0, at.1)));
        Stands { size, at, maximized: false, scale: 1.0, interface: 1.0 }
    }

    fn say(app: &mut Hani, stands: Stands) {
        update(app, Message::Window(WindowMessage::Stands(window::Id::unique(), stands)));
    }

    /// The window the next start makes, after `app` is closed.
    fn next_window(app: &mut Hani) -> window::Settings {
        update(app, Message::TitleBar(TitleBarMessage::CloseRequested(window::Id::unique())));
        let mut settings = window::Settings::default();
        as_kept(&Settings::load(&app.places), &mut settings);
        settings
    }

    /// The size iced makes it at, over the system's factor alone.
    fn made_at(app: &Hani, settings: &window::Settings) -> Size {
        let again = app_over(app.places.clone());
        settings.size * again.interface_scale()
    }

    /// The next window is as large as the last and where it was, whatever
    /// the interface is drawn at; and one maximised goes back to what it was
    /// before that.
    #[test]
    fn the_next_window_is_where_and_as_large_as_the_last() {
        for scale in [None, Some(1.5)] {
            let mut app = app_of_its_own();
            assert_eq!(next_window(&mut app).size, window::Settings::default().size);
            if let Some(scale) = scale {
                update(&mut app, Message::Scale(crate::app::ScaleMessage::Previewed(scale)));
                update(&mut app, Message::Scale(crate::app::ScaleMessage::Applied));
            }
            let factor = app.interface_scale();
            let asked = |stands| Stands { interface: factor, ..stands };
            say(&mut app, asked(stands(1200.0 / factor, 900.0 / factor, (-300.0, 40.0))));
            let next = next_window(&mut app);
            assert_eq!(made_at(&app, &next), Size::new(1200.0, 900.0), "{scale:?}");
            assert!(!next.maximized);
            let at = |settings: &window::Settings| match settings.position {
                window::Position::Specific(at) => (at.x, at.y),
                _ => panic!("no place"),
            };
            assert_eq!(at(&next), (-300.0, 40.0));

            let filled = Stands { maximized: true, ..stands(2560.0, 1440.0, (0.0, 0.0)) };
            say(&mut app, asked(filled));
            let next = next_window(&mut app);
            assert!(next.maximized);
            assert_eq!(
                (made_at(&app, &next), at(&next)),
                (Size::new(1200.0, 900.0), (-300.0, 40.0))
            );
            // As Windows says of one minimised.
            say(&mut app, asked(stands(0.0, 0.0, (-32000.0, -32000.0))));
            assert_eq!(at(&next_window(&mut app)), (-300.0, 40.0));
        }
    }

    /// The monitor is measured between a size being asked and its answer, and
    /// *Auto* draws the interface larger from then on: the size is over the
    /// factor it was asked at, so it is asked again and nothing is taken.
    #[test]
    fn a_size_asked_before_the_monitor_was_measured_is_asked_again() {
        let id = window::Id::unique();
        let mut app = app_of_its_own();
        say(&mut app, stands(1200.0, 900.0, (-5000.0, 40.0)));
        let kept = app.settings.get(&WINDOW);
        let early = stands(1000.0, 800.0, (-5000.0, 40.0));
        update(&mut app, Message::Scale(crate::app::ScaleMessage::MonitorMeasured(Some(2160.0))));
        assert_eq!(app.interface_scale(), 2.0);
        for early in [WindowMessage::Stands(id, early), WindowMessage::CameUp(id, early)] {
            assert_eq!(app.update(Message::Window(early.clone())).units(), 1, "{early:?}");
            assert_eq!(app.settings.get(&WINDOW), kept, "{early:?}");
        }
        say(&mut app, Stands { interface: 2.0, ..stands(500.0, 400.0, (9.0, 9.0)) });
        assert_eq!(app.settings.get(&WINDOW).expect("a place").size, Size::new(1000.0, 800.0));
    }

    /// One maximised at the first start goes back to what a new one is, not to
    /// the size of the screen.
    #[test]
    fn a_window_only_ever_maximised_goes_back_to_a_new_ones_size() {
        let mut app = app_of_its_own();
        // A new one is made before *Auto* has measured the monitor.
        update(&mut app, Message::Scale(crate::app::ScaleMessage::MonitorMeasured(Some(2160.0))));
        let filled = stands(1280.0, 720.0, (0.0, 0.0));
        say(&mut app, Stands { maximized: true, interface: 2.0, ..filled });
        let next = next_window(&mut app);
        assert!(next.maximized && matches!(next.position, window::Position::Default));
        assert_eq!(next.size, window::Settings::default().size);
    }

    /// A window off every screen is brought to the main one, and one that can
    /// be taken hold of on any of them is left, at any factor of the system's.
    #[test]
    fn a_window_off_every_screen_is_brought_back_and_no_other_is_moved() {
        let app = app();
        for scale in [1.0, 2.0] {
            let screens = two_screens(scale);
            let asked = |at| {
                app.where_to_bring_it(Stands { scale, ..stands(1000.0, 800.0, at) }, &screens)
                    .map(|to| (to.x, to.y))
            };
            for on in
                [(100.0, 50.0), (-900.0, 0.0), (1700.0, 900.0), (-2100.0, 10.0), (100.0, -7.0)]
            {
                assert_eq!(asked(on), None, "{on:?} is moved, at {scale}");
            }
            // In the middle by a new one's size, which it is given.
            let new = app.a_new_ones_size();
            let middle = ((1920.0 - new.width) / 2.0, (1080.0 - new.height) / 2.0);
            for off in [(1900.0, 50.0), (3000.0, 50.0), (100.0, 1075.0), (100.0, -200.0)] {
                assert_eq!(asked(off), Some(middle), "{off:?} is left, at {scale}");
            }
            assert_eq!(app.where_to_bring_it(stands(9.0, 9.0, (9e5, 0.0)), &[]), None);
        }
    }

    /// Two, in the units this system lays them out in.
    fn two_screens(scale: f32) -> [Rect; 2] {
        let scale = if crate::screens::IN_POINTS { 1.0 } else { scale };
        [(0.0, 1920.0), (-1280.0, 1280.0)].map(|(x, width)| Rect {
            x: x * scale,
            y: 0.0,
            width: width * scale,
            height: 1080.0 * scale,
        })
    }

    /// A maximised window is left, and forgets the place it would go back to if that is off
    /// them, and only then.
    #[test]
    fn a_maximised_window_is_left_and_forgets_a_place_off_every_screen() {
        let id = window::Id::unique();
        for (x, off) in [(5000.0, true), (100.0, false)] {
            let mut app = app_of_its_own();
            let place = stands(1200.0, 900.0, (x, 40.0));
            say(&mut app, place);
            let kept = app.settings.get(&WINDOW);
            let moved = app.bring_the_window_back(id, place, &two_screens(1.0)).units();
            assert_eq!(moved > 0, off, "at {x}");
            assert_eq!(app.settings.get(&WINDOW), kept);

            let filled = Stands { maximized: true, ..stands(1920.0, 1080.0, (x, 0.0)) };
            assert_eq!(app.bring_the_window_back(id, filled, &two_screens(1.0)).units(), 0);
            let forgot = app.settings.get(&WINDOW).is_some_and(|place| place.at.is_none());
            assert_eq!(forgot, off, "at {x}");
        }
    }

    /// One off the screens is made as large as the first window ever was,
    /// whatever the interface is drawn at now, and put in the middle: iced
    /// multiplies a size it is given by the factor there is, and no place.
    #[test]
    fn a_window_brought_back_is_as_large_as_a_new_one() {
        use iced_runtime::{Action, window::Action as Asked};
        let id = window::Id::unique();
        for (chosen, at_the_start) in [(None, 1.0), (Some(1.5), 1.5)] {
            let mut app = app_of_its_own();
            if let Some(scale) = chosen {
                update(&mut app, Message::Scale(crate::app::ScaleMessage::Previewed(scale)));
                update(&mut app, Message::Scale(crate::app::ScaleMessage::Applied));
            } else {
                let measured = crate::app::ScaleMessage::MonitorMeasured(Some(2160.0));
                update(&mut app, Message::Scale(measured));
            }
            let interface = app.interface_scale();
            let off = Stands { interface, ..stands(600.0, 450.0, (5000.0, 40.0)) };
            let new = window::Settings::default().size * at_the_start;
            let to = Point::new((1920.0 - new.width) / 2.0, (1080.0 - new.height).max(0.0) / 2.0);
            let asked = answers_of(app.bring_the_window_back(id, off, &two_screens(1.0)));
            let [Action::Window(Asked::Resize(_, size)), Action::Window(Asked::Move(_, at))] =
                &asked[..]
            else {
                panic!("it was asked {} things", asked.len());
            };
            assert_eq!((*size * interface, *at), (new, to), "{chosen:?}");
        }
    }

    /// It is looked for as it opens, if it is where one was left.
    #[test]
    fn a_window_that_opens_where_one_was_left_is_looked_for() {
        let mut app = app_of_its_own();
        let opened = || Message::Window(WindowMessage::Opened(window::Id::unique()));
        assert_eq!(app.update(opened()).units(), 0);
        say(&mut app, stands(1200.0, 900.0, (5000.0, 40.0)));
        assert_eq!(app.update(opened()).units(), 1);
    }

    /// What changes once the question of a close is up is kept as well: the
    /// window moved, and the folder of the save that answers it; and a card
    /// lost twice, which asks nothing, keeps the window.
    #[test]
    fn what_changes_while_a_close_asks_is_kept() {
        let moved = stands(1000.0, 700.0, (333.0, 40.0));
        for choice in [crate::app::ConfirmChoice::Discard, crate::app::ConfirmChoice::Save] {
            let mut app = app_of_its_own();
            let [one, two] = ["one", "two"].map(|name| {
                let folder = app.places.data_file(name).expect("a data folder");
                std::fs::create_dir_all(&folder).expect("a folder");
                folder
            });
            update(&mut app, Message::Save(SaveMessage::Chosen(Some(one.join("a.hani")))));
            drop(app.settle_saves());
            app.last_folder.used(&two.join("p.png"));
            say(&mut app, stands(1200.0, 900.0, (50.0, 40.0)));
            app.unsaved = true;
            update(
                &mut app,
                Message::TitleBar(TitleBarMessage::CloseRequested(window::Id::unique())),
            );
            assert!(app.confirm.is_some());
            say(&mut app, moved);
            update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(choice)));
            drop(app.settle_saves());
            assert!(app.is_leaving(), "{choice:?}");
            let kept = Settings::load(&app.places);
            assert_eq!(kept.get(&WINDOW).expect("a place").at, moved.at, "{choice:?}");
            let saved_last = choice == crate::app::ConfirmChoice::Save;
            let folder = kept.get(&crate::settings::LAST_FOLDER);
            assert_eq!(folder, Some(if saved_last { one } else { two }), "{choice:?}");
        }
        let mut app = app_of_its_own();
        say(&mut app, moved);
        update(&mut app, Message::CardLost);
        update(&mut app, Message::CardLost);
        assert!(app.is_leaving());
        assert_eq!(Settings::load(&app.places).get(&WINDOW).expect("a place").at, moved.at);
    }

    /// A document saved, or one the person opened, says which folder is the
    /// last; a crash net recovered does not, being in the application's own.
    #[test]
    fn the_last_folder_is_of_files_the_person_chose() {
        let mut app = app_of_its_own();
        let folder = |app: &Hani, name| {
            let folder = app.places.data_file(name).expect("a data folder");
            std::fs::create_dir_all(&folder).expect("a folder");
            folder
        };
        let (saved, opened) = (folder(&app, "saved"), folder(&app, "opened"));
        update(&mut app, Message::Save(SaveMessage::Chosen(Some(saved.join("a.hani")))));
        drop(app.settle_saves());
        assert_eq!(app.last_folder.there(), Some(saved.clone()));
        std::fs::copy(saved.join("a.hani"), opened.join("b.hani")).expect("a copy");
        app.unsaved = false;
        update(
            &mut app,
            Message::Document(DocumentMessage::OpenChosen(Some(opened.join("b.hani")))),
        );
        assert_eq!(app.last_folder.there(), Some(opened.clone()), "{}", app.status);

        let net = app.places.state_file("autosave.hani").expect("a state folder");
        std::fs::create_dir_all(net.parent().expect("a folder")).expect("a state folder");
        std::fs::copy(saved.join("a.hani"), &net).expect("a net");
        app.net = crate::app::net::Net::offering(net);
        update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
        assert!(app.status.contains("recovered"), "{}", app.status);
        assert_eq!(app.last_folder.there(), Some(opened));
    }

    /// The folder a file was saved to is where the next run's dialogs start,
    /// whatever it is called; and a name the settings could not give back is
    /// not kept, and what was kept before it is.
    #[test]
    fn the_next_run_starts_its_dialogs_in_the_last_folder() {
        let mut app = app_of_its_own();
        let mut last = None;
        // Windows has no folder with a double quote in its name.
        let quoted = if cfg!(windows) { "'q' d\u{e9}j\u{e0}" } else { "\"q\" d\u{e9}j\u{e0}" };
        for (name, kept) in
            [("models", true), ("a = b # c", true), (quoted, true), ("ends ", false)]
        {
            let folder = app.places.data_file(name).expect("a data folder");
            std::fs::create_dir_all(&folder).expect("a folder");
            app.last_folder.used(&folder.join("a.hani"));
            update(
                &mut app,
                Message::TitleBar(TitleBarMessage::CloseRequested(window::Id::unique())),
            );
            last = if kept { Some(folder) } else { last };
            let next = app_over(app.places.clone());
            assert_eq!(next.last_folder.there(), last, "after {name:?}");
        }
    }

    proptest! {
        /// What is written is read back the same.
        #[test]
        fn a_place_is_read_back_as_it_was_written(
            size in (480_i32..8000, 320_i32..8000),
            at in proptest::option::of((-9000_i32..9000, -9000_i32..9000)),
            maximized: bool,
        ) {
            let place = WindowPlace {
                size: Size::new(size.0 as f32, size.1 as f32),
                at: at.map(|(x, y)| Point::new(x as f32, y as f32)),
                maximized,
            };
            prop_assert_eq!(WindowPlace::parsed(&place.written()), Some(place));
        }

        #[test]
        fn whatever_the_file_says_is_a_place_or_is_not(text in "[0-9x+ -]{0,12}( maximized)?") {
            let _ = WindowPlace::parsed(&text);
        }
    }
}
