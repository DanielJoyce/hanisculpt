// SPDX-License-Identifier: AGPL-3.0-only

//! Issue 270, piece 4: where Paint's numbers are drawn, by the draft key of
//! each one made an element ([`crate::ui::numbers_drawn_by`]). PAINT IN HAND and
//! TOUCH went to the Tool tab, FILM and VARNISH to the Layers tab, and
//! Pooling, Pooling reach and Sparkle came out of LAYERS, the Wash and
//! Contrast touches and Preferences into FILM. Two fields of one draft key
//! on one tab type into each other (issue 348), and a number in two places
//! is a number the user cannot find twice the same way.

use super::*;
use crate::message::{DockTab, PaintMode, PaintTouch, PaintingMessage, Rail, Workspace};
use crate::ui::DRAWN_TIPS;

/// The three numbers FILM holds, and nothing else draws.
const FILM: [&str; 3] = ["paint.pooling", "paint.pooling_reach", "paint.sparkle"];

fn app() -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    app.welcome = false;
    app
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

/// Every panel open, so that each draws all it has.
fn open_everything(app: &mut Hani) {
    app.expanded = [true; PanelSection::ALL.len()];
}

/// The draft keys of the numbers `draw` makes, in the order made.
fn keys_of<T>(draw: impl FnOnce() -> T) -> Vec<&'static str> {
    crate::ui::numbers_drawn_by(draw).into_iter().map(|drawn| drawn.key).collect()
}

/// What the tips `draw` makes say, in the order made.
fn tips_of<T>(draw: impl FnOnce() -> T) -> Vec<String> {
    DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
    drop(draw());
    DRAWN_TIPS.with(|tips| tips.take())
}

/// The keys of the dock on `tab` of the open workspace, BODIES with it.
fn tab_keys(app: &Hani, tab: DockTab) -> Vec<&'static str> {
    keys_of(|| (app.dock_blocks(app.desk.now, tab), app.bodies_block()))
}

/// The keys drawn more than once in `keys`.
fn twice(keys: &[&'static str]) -> Vec<&'static str> {
    let mut seen = Vec::new();
    let mut again = Vec::new();
    for key in keys {
        if seen.contains(key) {
            again.push(*key);
        }
        seen.push(*key);
    }
    again
}

/// The weight a touch lays with: the colour brush's Opacity, and
/// Strength for Smooth, which lays no colour.
fn weight_of(touch: PaintTouch) -> &'static str {
    if touch == PaintTouch::Smooth { "brush.strength" } else { "paint.opacity" }
}

/// On no tab of Paint is a number drawn twice, with every panel open, for
/// every way of painting and every touch with the paint brush in hand,
/// and with the mask. Until piece 4 the Library tab drew the colour
/// brush's Opacity in PAINT IN HAND, and the Tool tab drew it in SIZE; the
/// two are on one tab now, so PAINT IN HAND draws none of its own. The Tool
/// tab drawing the Opacity each time is what shows that the recorder heard
/// the numbers at all (the review of pull request 354: with it deaf, the
/// test passed).
#[test]
fn no_number_is_drawn_twice_on_a_tab_of_paint() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    open_everything(&mut app);
    for mode in PaintMode::ALL {
        update(&mut app, Message::Painting(PaintingMessage::Mode(mode)));
        for touch in PaintTouch::ALL {
            update(&mut app, Message::PaintTouchChosen(touch));
            for tab in DockTab::of(Workspace::Paint) {
                let keys = tab_keys(&app, *tab);
                assert!(twice(&keys).is_empty(), "{mode:?}, {touch:?}, {tab:?}: twice {keys:?}");
                if *tab == DockTab::Tool {
                    assert!(keys.contains(&weight_of(touch)), "{mode:?}, {touch:?}: {keys:?}");
                }
            }
        }
    }
    update(&mut app, Message::RailChosen(Rail::Mask));
    for tab in DockTab::of(Workspace::Paint) {
        let keys = tab_keys(&app, *tab);
        assert!(twice(&keys).is_empty(), "the mask, {tab:?}: twice {keys:?}");
        if *tab == DockTab::Tool {
            assert!(keys.contains(&"brush.strength"), "the mask's Tool tab: {keys:?}");
        }
    }
}

/// The colour brush's Opacity is drawn on Paint's Tool tab once, in SIZE,
/// and PAINT IN HAND draws no number at all.
#[test]
fn the_opacity_is_sizes_alone() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    open_everything(&mut app);
    let keys = tab_keys(&app, DockTab::Tool);
    assert_eq!(keys.iter().filter(|key| **key == "paint.opacity").count(), 1, "{keys:?}");
    assert_eq!(keys_of(|| app.paint_in_hand()), Vec::<&str>::new());
}

/// With the mask in hand SIZE has the mask's strength, so the opacity *Coat
/// the body* lays by is drawn over the button, once on the tab, and it is
/// what the coat lays by. On a Varnish layer and under Smooth, where the coat
/// reads none, it is greyed (issue 355).
#[test]
fn coat_the_bodys_opacity_is_drawn_with_the_mask_in_hand() {
    let mut app = crate::app::test_support::with_ball(10.0);
    app.welcome = false;
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    open_everything(&mut app);
    update(&mut app, Message::RailChosen(Rail::Mask));
    let opacity = |app: &Hani| -> Vec<bool> {
        crate::ui::numbers_drawn_by(|| app.dock_blocks(app.desk.now, DockTab::Tool))
            .into_iter()
            .filter(|drawn| drawn.key == "paint.opacity")
            .map(|drawn| drawn.greyed)
            .collect()
    };
    assert_eq!(opacity(&app), [false], "one live opacity");
    assert!(tab_keys(&app, DockTab::Tool).contains(&"brush.strength"), "the mask's strength");
    update(&mut app, Message::Painting(PaintingMessage::Opacity(0.5)));
    update(&mut app, Message::Painting(PaintingMessage::Coated));
    let most = crate::app::test_support::most_covered(&crate::app::test_support::painted(&app));
    assert!((127..=128).contains(&most), "laid by {most} of 255, and not by half");

    update(&mut app, Message::Layers(crate::message::LayersMessage::Added));
    let varnish = hani_core::paint::layers::Blend::Varnish;
    update(&mut app, Message::Layers(crate::message::LayersMessage::Blended(1, varnish)));
    assert_eq!(opacity(&app), [true], "live on a Varnish layer, where nothing reads it");
    update(&mut app, Message::Layers(crate::message::LayersMessage::Chosen(0)));
    assert_eq!(opacity(&app), [false]);
    app.touch.kind = PaintTouch::Smooth;
    assert_eq!(opacity(&app), [true], "live under Smooth, with the coat greyed");
}

/// On a Varnish layer the brush lays its finish, and takes it off, at full
/// strength, so the opacity is greyed on every surface and its drag refused;
/// a decal stamped in a colour goes on a layer of its own by the opacity, and
/// has it.
#[test]
fn a_varnish_greys_the_opacity_it_does_not_read() {
    use super::takes::{Heeds, State, why};
    use crate::message::LayersMessage;
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    let weight = |app: &Hani| {
        let weight = app.takes().weight;
        (weight.number.on.bar, weight.number.on.dock, weight.drag)
    };
    let (live, greyed) =
        ((State::Live, State::Live, Heeds::Heeded), (State::Greyed, State::Greyed, Heeds::Refused));
    assert_eq!(weight(&app), live);
    let varnish = hani_core::paint::layers::Blend::Varnish;
    update(&mut app, Message::Layers(LayersMessage::Blended(0, varnish)));
    for mode in [PaintMode::Paint, PaintMode::Erase] {
        app.painting.mode = mode;
        assert_eq!(weight(&app), greyed, "{mode:?}");
        assert_eq!(app.why_greyed(super::takes::Greyable::Weight), why::VARNISH_UNWEIGHED);
    }
    app.painting.mode = PaintMode::Paint;
    app.touch.kind = PaintTouch::Decal;
    app.painting.decal.as_stamp = true;
    app.painting.varnish = false;
    assert_eq!(weight(&app), live, "a stamp in a colour");
    app.painting.varnish = true;
    assert_eq!(weight(&app), greyed, "a stamp of the varnish");
    app.touch.kind = PaintTouch::Smooth;
    assert_eq!(weight(&app), live, "Smooth's strength");
}

/// Pooling, Pooling reach and Sparkle are drawn once, on Paint's Layers
/// tab, in FILM, and nowhere else: not on another tab or in another
/// workspace, whatever touch is in hand, and not in Preferences, the Space
/// card or the PAINTS menu at the pointer.
#[test]
fn the_films_numbers_are_drawn_in_film_alone() {
    let mut app = app();
    open_everything(&mut app);
    for now in Workspace::ALL {
        update(&mut app, Message::WorkspaceChosen(now));
        for touch in PaintTouch::ALL {
            update(&mut app, Message::PaintTouchChosen(touch));
            for tab in DockTab::of(now) {
                let keys = tab_keys(&app, *tab);
                let wanted = usize::from(now == Workspace::Paint && *tab == DockTab::Model);
                for film in FILM {
                    let drawn = keys.iter().filter(|key| **key == film).count();
                    assert_eq!(drawn, wanted, "{film} in {now:?}, {tab:?}, {touch:?}: {keys:?}");
                }
            }
        }
    }
    assert_eq!(keys_of(|| app.film_block()), FILM, "FILM does not draw its three");
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    app.studio.popup = Some(glam::Vec2::new(300.0, 200.0));
    let elsewhere = [
        ("Preferences", keys_of(|| app.preferences_card())),
        ("the Space card", keys_of(|| app.colour_picker(app.takes().weight.number.on.card))),
        ("the PAINTS menu", keys_of(|| app.palette_popup())),
    ];
    for (what, keys) in elsewhere {
        assert!(!keys.iter().any(|key| FILM.contains(key)), "{what} draws {keys:?}");
    }
}

/// The Space card and the PAINTS menu draw what they drew before piece 4:
/// the card the touch's weight and no touch's settings, the menu no
/// number at all, for every touch.
#[test]
fn the_space_card_and_the_paints_menu_are_as_they_were() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    for touch in PaintTouch::ALL {
        update(&mut app, Message::PaintTouchChosen(touch));
        // Up at the pointer, as P puts it.
        app.studio.popup = Some(glam::Vec2::new(300.0, 200.0));
        assert!(app.palette_popup().is_some(), "the PAINTS menu is not up");
        assert_eq!(
            keys_of(|| app.colour_picker(app.takes().weight.number.on.card)),
            [weight_of(touch)],
            "{touch:?}"
        );
        assert_eq!(keys_of(|| app.palette_popup()), Vec::<&str>::new(), "{touch:?}");
    }
}

/// TOUCH draws the chosen touch's settings, and nothing for Loaded, Wash
/// or Contrast, which have none since their Pooling and Pooling reach went
/// to FILM, nor for Smooth, whose numbers are the brush's.
#[test]
fn touch_draws_the_settings_of_the_touch_chosen() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    open_everything(&mut app);
    for touch in [PaintTouch::Loaded, PaintTouch::Wash, PaintTouch::Contrast, PaintTouch::Smooth] {
        update(&mut app, Message::PaintTouchChosen(touch));
        assert_eq!(keys_of(|| app.touch_block()), Vec::<&str>::new(), "{touch:?}");
    }
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Drybrush));
    let keys = keys_of(|| app.touch_block());
    assert!(keys.contains(&"paints.catches"), "the drybrush's settings: {keys:?}");
}

/// VARNISH's Apply is drawn once on Paint's Layers tab, in VARNISH, and
/// COATS draws it no more (it was COATS' last block until piece 4); LAYERS
/// draws Metal and Chrome; and Paint's Pick tab is RACK alone, with
/// nothing of PAINT IN HAND on it. The Layers tab's FILM numbers and its
/// tips heard first are what show that the recorders are listening (the
/// review of pull request 354: with the keys' deaf, the test passed).
#[test]
fn the_layers_tab_has_each_control_once() {
    const APPLY: &str = "Varnish the whole body with this finish";
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    open_everything(&mut app);
    let count = |tips: &[String], wanted: &str| tips.iter().filter(|tip| *tip == wanted).count();
    let tab = tips_of(|| app.dock_blocks(Workspace::Paint, DockTab::Model));
    assert_eq!(count(&tab, APPLY), 1, "{tab:?}");
    let keys = keys_of(|| app.dock_blocks(Workspace::Paint, DockTab::Model));
    assert!(FILM.iter().all(|film| keys.contains(film)), "the keys heard: {keys:?}");
    assert_eq!(count(&tips_of(|| app.coats_block()), APPLY), 0, "COATS still draws the varnish");
    assert_eq!(count(&tips_of(|| app.varnish_block()), APPLY), 1);
    let layers = tips_of(|| app.layers_block());
    assert!(layers.iter().any(|tip| tip.contains("is metal")), "no Metal in LAYERS: {layers:?}");
    assert!(layers.iter().any(|tip| tip.contains("a mirror")), "no Chrome in LAYERS: {layers:?}");
    let pick = tips_of(|| app.dock_blocks(Workspace::Paint, DockTab::Pick));
    assert_eq!(count(&pick, app.coat_tip()), 0, "PAINT IN HAND is on the Pick tab");
    assert_eq!(keys_of(|| app.dock_blocks(Workspace::Paint, DockTab::Pick)), Vec::<&str>::new());
}
