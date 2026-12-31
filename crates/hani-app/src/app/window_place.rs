// SPDX-License-Identifier: AGPL-3.0-only

//! The window comes up as it was left: as large, in the same place where the
//! system says the place (Wayland does not), and maximised if it was (issue
//! 454).
//!
//! It is one setting, [`WINDOW`], set at each move and resize and written at
//! the close with whatever else is owed (`app/flush.rs`): a write at each
//! step of a drag would be some hundred. A maximised window keeps the size
//! and the place it goes back to.
//!
//! **In what units.** The system's logical pixels: iced gives a window's
//! size over the interface's own factor as well, which is undone here, or a
//! window would shrink by it at each start. The first window is made before
//! the monitor has been asked, so *Auto*'s factor is 1 then
//! (`app/ui_scale.rs`).
//!
//! **Off every screen**, where a screen it was on has gone, it would come up
//! where nobody can reach it. Where the screens are is known in pixels, and
//! how many of those a logical one is only once there is a window, so it is
//! looked at as soon as there is ([`Hani::bring_the_window_back`]), and one
//! that is off them is put in the middle of the main one.

use iced::{Point, Size, Task, window};

use super::Hani;
use super::in_browser::BROWSER;
use crate::message::{Message, WindowMessage};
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
}

/// Ask the window how it stands.
pub(super) fn ask(id: window::Id) -> Task<Stands> {
    window::size(id).then(move |size| {
        window::is_maximized(id).then(move |maximized| {
            window::position(id).then(move |at| {
                window::scale_factor(id).map(move |scale| Stands { size, at, maximized, scale })
            })
        })
    })
}

/// `settings` for the window the application starts in, over the size and
/// the place kept, if any is.
pub fn as_kept(kept: &Settings, settings: &mut window::Settings) {
    let Some(place) = kept.get(&WINDOW) else { return };
    // iced multiplies it by the interface's factor, as that is at the start.
    let factor = super::ui_scale::UiScale::of(kept.get(&crate::settings::INTERFACE_SCALE)).factor();
    settings.size = place.size * (1.0 / factor);
    settings.maximized = place.maximized;
    if let Some(at) = place.at {
        settings.position = window::Position::Specific(at);
    }
}

/// Where a window at `window` is to be moved to, if no screen has enough of
/// its top to move it by: the middle of the main one. Not where nothing is
/// known of the screens.
fn brought_back(window: Rect, scale: f32, screens: &[Rect]) -> Option<Point> {
    let main = screens.first()?;
    let hold = HOLD * scale;
    let shared = |from: f32, long: f32, other: f32, other_long: f32| {
        (from + long).min(other + other_long) - from.max(other)
    };
    let held = screens.iter().any(|screen| {
        shared(window.x, window.width, screen.x, screen.width) >= hold.width
            && window.y >= screen.y
            && window.y + hold.height <= screen.y + screen.height
    });
    let middle = |from: f32, long: f32, own: f32| from + ((long - own) / 2.0).max(0.0);
    (!held).then(|| {
        Point::new(
            middle(main.x, main.width, window.width),
            middle(main.y, main.height, window.height),
        )
    })
}

impl Hani {
    /// The window was moved or resized: what it is now is asked of it.
    pub(super) fn window_changed(&mut self, message: WindowMessage) -> Task<Message> {
        match message {
            WindowMessage::Changed(id) => {
                return ask(id).map(|stands| Message::Window(WindowMessage::Stands(stands)));
            }
            WindowMessage::Stands(stands) => self.note_the_window(stands),
            WindowMessage::CameUp(id, stands) => {
                return self.bring_the_window_back(id, stands, &crate::screens::all());
            }
        }
        Task::none()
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
            _ => WindowPlace { size, at: stands.at, maximized: stands.maximized },
        }
        .held(&());
        if before != Some(now) {
            self.settings.set(&WINDOW, Some(now));
        }
    }

    /// Once, when there is a window, if it came up where it was left: look
    /// whether that is on a screen.
    pub(super) fn look_where_the_window_is(&mut self) -> Task<Message> {
        if std::mem::replace(&mut self.window_looked_at, true) || BROWSER {
            return Task::none();
        }
        if self.settings.get(&WINDOW).is_none_or(|place| place.at.is_none()) {
            return Task::none();
        }
        window::latest().and_then(|id| {
            ask(id).map(move |stands| Message::Window(WindowMessage::CameUp(id, stands)))
        })
    }

    fn bring_the_window_back(
        &self,
        id: window::Id,
        stands: Stands,
        screens: &[Rect],
    ) -> Task<Message> {
        match self.where_to_bring_it(stands, screens) {
            Some(to) => window::move_to(id, to),
            None => Task::none(),
        }
    }

    /// Where a window that stands so is to be moved to, in the system's
    /// logical pixels, if it is off every one of `screens`.
    fn where_to_bring_it(&self, stands: Stands, screens: &[Rect]) -> Option<Point> {
        let at = stands.at.filter(|_| !stands.maximized)?;
        let scale = if crate::screens::IN_POINTS { 1.0 } else { stands.scale };
        let size = stands.size * self.interface_scale() * scale;
        let window =
            Rect { x: at.x * scale, y: at.y * scale, width: size.width, height: size.height };
        let to = brought_back(window, scale, screens)?;
        Some(Point::new(to.x / scale, to.y / scale))
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use proptest::prelude::*;

    fn stands(width: f32, height: f32, at: (f32, f32)) -> Stands {
        let (size, at) = (Size::new(width, height), Some(Point::new(at.0, at.1)));
        Stands { size, at, maximized: false, scale: 1.0 }
    }

    fn say(app: &mut Hani, stands: Stands) {
        update(app, Message::Window(WindowMessage::Stands(stands)));
    }

    /// The window the next start makes, after `app` is closed.
    fn next_window(app: &mut Hani) -> window::Settings {
        update(app, Message::CloseRequested(window::Id::unique()));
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
                update(&mut app, Message::Scale(crate::message::ScaleMessage::Previewed(scale)));
                update(&mut app, Message::Scale(crate::message::ScaleMessage::Applied));
            }
            let factor = app.interface_scale();
            say(&mut app, stands(1200.0 / factor, 900.0 / factor, (-300.0, 40.0)));
            let next = next_window(&mut app);
            assert_eq!(made_at(&app, &next), Size::new(1200.0, 900.0), "{scale:?}");
            assert!(!next.maximized);
            let at = |settings: &window::Settings| match settings.position {
                window::Position::Specific(at) => (at.x, at.y),
                _ => panic!("no place"),
            };
            assert_eq!(at(&next), (-300.0, 40.0));

            let filled = Stands { maximized: true, ..stands(2560.0, 1440.0, (0.0, 0.0)) };
            say(&mut app, filled);
            let next = next_window(&mut app);
            assert!(next.maximized);
            assert_eq!(
                (made_at(&app, &next), at(&next)),
                (Size::new(1200.0, 900.0), (-300.0, 40.0))
            );
            // As Windows says of one minimised.
            say(&mut app, stands(0.0, 0.0, (-32000.0, -32000.0)));
            assert_eq!(at(&next_window(&mut app)), (-300.0, 40.0));
        }
    }

    /// A window off every screen is brought to the main one, and one that can
    /// be taken hold of on any of them is left, at any factor of the system's.
    #[test]
    fn a_window_off_every_screen_is_brought_back_and_no_other_is_moved() {
        let app = app();
        for scale in [1.0, 2.0] {
            let screen = |x: f32, width: f32| Rect {
                x: x * scale,
                y: 0.0,
                width: width * scale,
                height: 1080.0 * scale,
            };
            let screens = [screen(0.0, 1920.0), screen(-1280.0, 1280.0)];
            let asked = |at| {
                let stands = Stands { scale, ..stands(1000.0, 800.0, at) };
                let stands = Stands { size: stands.size * (1.0 / app.interface_scale()), ..stands };
                app.where_to_bring_it(stands, &screens).map(|to| (to.x, to.y))
            };
            for on in [(100.0, 50.0), (-900.0, 0.0), (1700.0, 900.0), (-2100.0, 10.0)] {
                assert_eq!(asked(on), None, "{on:?} is moved, at {scale}");
            }
            for off in [(1900.0, 50.0), (3000.0, 50.0), (100.0, 1075.0), (100.0, -200.0)] {
                assert_eq!(asked(off), Some((460.0, 140.0)), "{off:?} is left, at {scale}");
            }
            assert_eq!(app.where_to_bring_it(stands(9.0, 9.0, (9e5, 0.0)), &[]), None);
        }
    }

    /// The folder a file was saved to is where the next run's dialogs start,
    /// whatever it is called; and a name the settings could not give back is
    /// not kept, and what was kept before it is.
    #[test]
    fn the_next_run_starts_its_dialogs_in_the_last_folder() {
        let mut app = app_of_its_own();
        let mut last = None;
        for (name, kept) in [
            ("models", true),
            ("a = b # c", true),
            ("\"q\" d\u{e9}j\u{e0}", true),
            ("ends ", false),
        ] {
            let folder = app.places.data_file(name).expect("a data folder");
            std::fs::create_dir_all(&folder).expect("a folder");
            app.last_folder.used(&folder.join("a.hani"));
            update(&mut app, Message::CloseRequested(window::Id::unique()));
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
