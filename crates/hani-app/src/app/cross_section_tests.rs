// SPDX-License-Identifier: AGPL-3.0-only

//! A brush does what its ring and FALLOFF show (issue 440): the Round shape
//! and the flat middle, under every tool that offers them, by the
//! application's messages and pointer events. Before it Move and the mask
//! worked with the falloff curve alone, and the ring drew the curve alone
//! for every brush.

use glam::Vec3;
use hani_core::brush::compound::{Profile, Shape};
use hani_core::{BrushKind, FalloffCurve};

use super::Hani;
use super::row_tests::{CENTRE, drag, line, moved};
use super::test_support::{app, same_field, update};
use super::tool_own::Owner;
use crate::app::{BrushMessage, Rail, StudioMessage, WorkspaceMessage};
use crate::message::Message;

/// The voxels of these fixtures, in millimetres, coarse for the sake of
/// speed.
pub(super) const VOXEL: f32 = 0.5;

/// Looking straight down -Z at a ball, so that a drag across the screen is
/// a drag along X.
fn in_front() -> Hani {
    let mut app = app();
    super::test_support::resampled_to(&mut app, VOXEL);
    app.camera.yaw = 0.0;
    app.camera.pitch = 0.0;
    app.publish_camera();
    // The viewport's size comes with the pointer, and `pixels` reads it.
    update(&mut app, moved(CENTRE));
    update(&mut app, Message::Frame);
    app
}

/// The tool in hand given the cross-section `profile`, by FALLOFF's
/// messages.
fn shaped(app: &mut Hani, profile: Profile) {
    update(
        app,
        match profile.shape {
            Shape::Round => Message::Studio(StudioMessage::RoundChosen),
            Shape::Smooth => Message::Brush(BrushMessage::Falloff(FalloffCurve::Smooth)),
            Shape::Linear => Message::Brush(BrushMessage::Falloff(FalloffCurve::Linear)),
            Shape::Sharp => Message::Brush(BrushMessage::Falloff(FalloffCurve::Sharp)),
            Shape::Wide => Message::Brush(BrushMessage::Falloff(FalloffCurve::Wide)),
        },
    );
    update(app, Message::Studio(StudioMessage::PlateauChanged(profile.plateau)));
    assert_eq!(app.profile_in_hand(), profile, "not the cross-section set");
}

/// The Draw brush, Move and the mask: a brush on the field, and the two
/// tools that had the curve alone.
const TOOLS: [Rail; 3] = [Rail::Brush, Rail::Move, Rail::Mask];

/// The inner ring stands where the cross-section in hand has fallen to
/// half, under every tool that has one.
///
/// Before, it stood at 0.5 of the radius for the smooth curve whatever flat
/// middle FALLOFF drew, where a middle flat to 0.5 falls to half at 0.75; and
/// past 0.92 of the radius, which a middle flat to 0.84 reaches and the Round
/// shape flat to 0.4, there was none.
#[test]
fn the_ring_shows_the_cross_section_in_hand() {
    for rail in TOOLS {
        for shape in Shape::ALL {
            for plateau in [0.0, 0.5, 0.8, 0.95] {
                let mut app = in_front();
                update(&mut app, Message::RailChosen(rail));
                update(&mut app, Message::Brush(BrushMessage::Radius(6.0)));
                let profile = Profile { shape, plateau };
                shaped(&mut app, profile);
                update(&mut app, moved(CENTRE));
                update(&mut app, Message::Frame);
                let centre = app.hover.expect("the pointer is on the ball");
                // The inner ring's own lines, which are the faint ones.
                let drawn = app.shared.overlay_snapshot();
                let away: Vec<f32> = drawn
                    .lines
                    .iter()
                    .filter(|vertex| vertex.colour[3] == 0.45)
                    .map(|vertex| Vec3::from(vertex.position).distance(centre) / 6.0)
                    .collect();
                let half = away.iter().sum::<f32>() / away.len() as f32;
                assert!(!away.is_empty(), "{rail:?} {profile:?}: no inner ring");
                assert!(
                    profile.weight(half - 0.05) > 0.5 && profile.weight(half + 0.05) < 0.5,
                    "{rail:?} {profile:?}: the ring stands at {half} of the radius"
                );
            }
        }
    }
}

/// How protected the ball's surface is `across` of the way from the middle
/// of the viewport to the rim of a brush of 6 mm, from 0 to 1.
fn masked_at(app: &Hani, across: f32) -> f32 {
    let at = Vec3::new(across * 6.0, 0.0, 0.0);
    let on_the_ball = at.with_z((super::MODEL_RADIUS_MM.powi(2) - at.x * at.x).sqrt());
    let cell = (on_the_ball / VOXEL).round().as_ivec3();
    f32::from(app.doc.active_volume().mask().at(cell)) / 255.0
}

/// A press of the mask protects as the cross-section in hand falls: with a
/// flat middle as much most of the way out as in the middle.
///
/// With the curve alone it protected 0.73 of what it did in the middle at
/// 0.3 of the way, under a middle set flat to 0.7.
#[test]
fn a_mask_has_the_cross_section_in_hand() {
    for shape in Shape::ALL {
        for plateau in [0.0, 0.7] {
            let mut app = in_front();
            update(&mut app, Message::RailChosen(Rail::Mask));
            update(&mut app, Message::Brush(BrushMessage::Radius(6.0)));
            update(&mut app, Message::Brush(BrushMessage::Strength(0.5)));
            let profile = Profile { shape, plateau };
            shaped(&mut app, profile);
            drag(&mut app, &[CENTRE], 1);
            let middle = masked_at(&app, 0.0);
            assert!(middle > 0.05, "{profile:?}: the press masked nothing");
            for across in [0.3, 0.6, 0.85] {
                let (is, wants) = (masked_at(&app, across) / middle, profile.weight(across));
                assert!(
                    (is - wants).abs() < 0.12,
                    "{profile:?}: {is} of the middle's at {across}, and the ring says {wants}"
                );
            }
        }
    }
}

/// Where along X a small bump on the ball is: the middle of what stands up
/// from the surface a brush's width to either side of it. Above the surface
/// there and not above the ball, since a wide flat middle dragged along a
/// ball takes a cap of the ball with it, which stands above it in front.
pub(super) fn bump(app: &Hani) -> f32 {
    const BESIDE: f32 = 2.5;
    let height = |x: f32| {
        let mut z = super::MODEL_RADIUS_MM + 8.0;
        while app.doc.active_volume().sample_world(Vec3::new(x, 0.0, z)) >= 0.0 {
            z -= 0.02;
        }
        z
    };
    // As far as the drag goes and somewhat past it, and short of the edge of
    // what is carried.
    let raised: Vec<(f32, f32)> = (-8..=24)
        .map(|step| step as f32 * 0.25)
        .map(|x| (x, height(x) - (height(x - BESIDE) + height(x + BESIDE)) / 2.0))
        .collect();
    let most = raised.iter().map(|&(_, up)| up).fold(0.0, f32::max);
    assert!(most > 0.3, "there is no bump to measure: {most} mm");
    let top = raised.iter().map(|&(x, up)| (x, (up - most / 2.0).max(0.0)));
    let (weighted, total) = top.fold((0.0, 0.0), |(w, t), (x, up)| (w + x * up, t + up));
    weighted / total
}

/// Move in hand with the cross-section `profile` at full strength, over a
/// bump in the middle of the view, on a ball half masked beside it or free.
pub(super) fn pulled(profile: Profile, radius: f32, masked: bool) -> Hani {
    let mut app = in_front();
    if masked {
        // Beside the bump and away from where it goes.
        update(&mut app, Message::RailChosen(Rail::Mask));
        update(&mut app, Message::Brush(BrushMessage::Radius(5.0)));
        let left = CENTRE[0] - pixels(&app, 9.0);
        let half = pixels(&app, 6.0);
        drag(&mut app, &line([left, CENTRE[1] - half], [left, CENTRE[1] + half], 8), 1);
        assert!(!app.doc.active_volume().mask().is_free(), "the fixture masked nothing");
    }
    update(&mut app, Message::RailChosen(Rail::Brush));
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    update(&mut app, Message::Brush(BrushMessage::Radius(2.0)));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.8)));
    for _ in 0..4 {
        drag(&mut app, &[CENTRE], 1);
    }
    update(&mut app, Message::RailChosen(Rail::Move));
    update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
    update(&mut app, Message::Brush(BrushMessage::Strength(1.0)));
    shaped(&mut app, profile);
    app
}

/// How far Move with the cross-section `profile` carries that bump, of a drag
/// [`DRAGGED`] long in ten events.
fn carried(profile: Profile, radius: f32, masked: bool) -> f32 {
    let mut app = pulled(profile, radius, masked);
    let before = bump(&app);
    let to = [CENTRE[0] + pixels(&app, DRAGGED), CENTRE[1]];
    drag(&mut app, &line(CENTRE, to, 10), 1);
    bump(&app) - before
}

/// The drag of [`carried`], in millimetres.
pub(super) const DRAGGED: f32 = 4.0;

/// How many pixels from the middle of the viewport `mm` along X on the
/// front of the ball are.
pub(super) fn pixels(app: &Hani, mm: f32) -> f32 {
    let mut out = 0.0;
    loop {
        let at = glam::Vec2::new(CENTRE[0] + out, CENTRE[1]);
        if app.surface_under(at).expect("still on the ball").x >= mm {
            return out;
        }
        out += 0.5;
    }
}

/// Move carries what the ring shows it holding, and keeps up with the
/// pointer: with a flat middle, over a mask and free, the bump under it goes
/// where the pointer went. With every shape, and with the steep edges a
/// wide middle leaves, of which each lock lets the drag go a little way
/// only.
///
/// With one lock an event the widest middle carried it 1.8 of the 4 mm over
/// the mask, and with the curve alone it went 2.8 to 3.0 of them.
#[test]
fn move_carries_the_cross_section_in_hand_as_far_as_the_pointer() {
    let mut short = Vec::new();
    for (shape, plateau) in [
        (Shape::Smooth, 0.6),
        (Shape::Smooth, 0.95),
        (Shape::Sharp, 0.6),
        (Shape::Round, 0.6),
        (Shape::Round, 0.95),
    ] {
        for (radius, masked) in [(6.0, false), (6.0, true), (8.0, false)] {
            let profile = Profile { shape, plateau };
            let went = carried(profile, radius, masked);
            if (went - DRAGGED).abs() > 0.2 * DRAGGED {
                short.push(format!("{profile:?} {radius} mm, masked {masked}: {went} mm"));
            }
        }
    }
    assert!(short.is_empty(), "of {DRAGGED} mm:\n{}", short.join("\n"));
}

/// A flat middle set with one tool is that tool's: the others come up with
/// the ones they were left at, and it with its own again.
#[test]
fn a_flat_middle_is_the_tools_own() {
    let mut app = in_front();
    let set = [0.2, 0.5, 0.8];
    for (rail, plateau) in TOOLS.into_iter().zip(set) {
        update(&mut app, Message::RailChosen(rail));
        update(&mut app, Message::Studio(StudioMessage::PlateauChanged(plateau)));
    }
    for (rail, plateau) in TOOLS.into_iter().zip(set) {
        update(&mut app, Message::RailChosen(rail));
        assert_eq!(app.profile_in_hand().plateau, plateau, "{rail:?}");
    }
}

/// A brush of the palette taken up with the mask in hand is the brush's
/// cross-section, and leaves the mask's.
#[test]
fn a_brush_taken_up_over_the_mask_leaves_the_masks_cross_section() {
    let mut app = in_front();
    let flat = super::presets::core()
        .iter()
        .position(|preset| preset.profile.plateau > 0.0)
        .expect("a brush with a flat middle comes with the application");
    let wants = super::presets::core()[flat].profile;
    update(&mut app, Message::RailChosen(Rail::Mask));
    let masks = Profile { shape: Shape::Sharp, plateau: 0.15 };
    shaped(&mut app, masks);
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(flat)));
    assert_eq!(app.profile_of(Owner::Mask), masks, "the brush was written over the mask's");
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!(app.profile_in_hand(), wants, "the brush came up with another cross-section");
}

/// A paint tool has a curve alone: with a brush of a flat middle and the
/// Round shape in hand before it, it paints as it does without.
#[test]
fn a_paint_tool_reads_no_flat_middle() {
    let painted = |profile: Profile| {
        let mut app = in_front();
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        shaped(&mut app, profile);
        update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Smooth)));
        update(
            &mut app,
            Message::Workspace(WorkspaceMessage::Chosen(crate::app::Workspace::Paint)),
        );
        assert_eq!(app.profile_in_hand(), Profile::default());
        drag(&mut app, &line(CENTRE, [CENTRE[0] + 40.0, CENTRE[1]], 6), 1);
        app
    };
    let (flat, plain) =
        (painted(Profile { shape: Shape::Round, plateau: 0.6 }), painted(Profile::default()));
    assert!(same_field(&flat, &plain));
    let bytes = super::test_support::paint_bytes(&flat);
    assert!(bytes == super::test_support::paint_bytes(&plain), "the flat middle was painted with");
}
