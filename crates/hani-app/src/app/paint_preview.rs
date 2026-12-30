// SPDX-License-Identifier: AGPL-3.0-only

//! A picture of a paint: the paint on a slapchopped ball, as a brush's
//! button shows a stroke of the brush (`app/swatch.rs`).
//!
//! Asked for by the maintainer on 2026-11-25: paints should be shown the way
//! brushes are, on a textured ball, and the ball slapchopped (dark grey in
//! the recesses, near white on the highlights) so that what a paint does
//! over a figure prepared that way can be seen: a wash pools, a contrast
//! takes its light from what is under it, a metal reflects.
//!
//! # Made by the engine
//!
//! The ball is a real body: a ball with shallow bumps joined over its
//! face, so that it has recesses where they meet. It is looked at once, and
//! each pixel's surface kept: the way it faces, and what the rolling ball a
//! wash pools by finds there (`hani_core::paint::ball`). Its
//! undercoat is a slapchop of that: dark grey to near white by how much it
//! faces up and how far out of a recess it is. A paint's picture is then
//! each pixel's undercoat with the paint laid over it by its kind's blend,
//! by the stack's own arithmetic
//! ([`hani_core::paint::layers::over_undercoat`]), lit; a metal, metallic or
//! chrome, is lit as the viewport lights one, by the viewport's own model
//! in Rust ([`hani_gpu::lights::shade`], which the offscreen tests hold to
//! the shader) under its default rig. That is a few thousand pixels of
//! arithmetic, so every paint on a rack has its picture, made the first
//! time it is drawn and kept. A metallic's flakes are not drawn here: the
//! picture is too small for them.
//!
//! A varnish has no colour to lay over the slapchop, and a clear coat over
//! white cannot be seen: its picture is the same ball painted a mid slate
//! and varnished with its finish, lit by the viewport's model as a metal is
//! ([`varnish_pixels`], issue 240).

use std::sync::Arc;

use glam::{Vec2, Vec3};
use iced::widget::image::Handle;

use super::cache::Cache;
use crate::paint_index::Kind;

/// The slapchop's two ends: a dark grey in the recesses, a near white on
/// the highlights.
const DARK: [u8; 3] = [52, 52, 56];
const LIGHT: [u8; 3] = [236, 234, 228];

/// How many bumps the ball has.
const BUMPS: usize = 22;

/// Where the light is, toward it, in the picture's frame: up, a little left
/// and toward the eye. The viewport's highlight is from the same side.
const LIGHT_FROM: Vec3 = Vec3::new(-0.4, 0.7, 0.6);

/// One pixel of the ball as it is looked at: which way it faces, how shut
/// in it is, and its undercoat. `None` off the ball.
#[derive(Debug, Clone, Copy)]
struct Seen {
    normal: Vec3,
    /// What the rolling ball at the usual pooling reach finds there: the
    /// crease is made of it by the pooling in hand.
    rolled: hani_core::paint::ball::Rolled,
    under: [u8; 3],
}

/// The ball, looked at `size` pixels across.
fn ball(size: usize) -> Vec<Option<Seen>> {
    use hani_core::solid::{Form, Placed, Solid};
    let voxel = 0.25;
    let radius = 4.0;
    // Shallow bumps over the side that faces the eye, laid on a spiral so
    // they are even: recesses for a wash to pool in, between surfaces that
    // still read as one ball. Eight big ones, the first try, read as a
    // cluster of berries at the rack's size.
    let bumps: Vec<(Vec3, f32)> = (0..BUMPS)
        .map(|at| {
            let height = 1.0 - 1.3 * (at as f32 + 0.5) / BUMPS as f32;
            let round = (1.0 - height * height).max(0.0).sqrt();
            let turn = at as f32 * std::f32::consts::PI * (3.0 - 5f32.sqrt());
            // The spiral runs from the eye outward: z is toward the eye.
            // Sizes varied, so it reads as a texture and not a pattern.
            let size = 0.7 + 0.45 * (at as f32 * 0.618).fract();
            (Vec3::new(round * turn.cos(), round * turn.sin(), height), size)
        })
        .collect();
    // The ball itself seeded whole, and the bumps joined on: a ball placed
    // as a shape is one set on a surface, and the first pictures had its
    // top cut flat.
    let mut body = hani_core::Volume::new(voxel);
    body.seed_sphere(Vec3::ZERO, radius);
    let mut join = hani_core::solid::Join::new();
    body.begin_stroke();
    for (way, size) in bumps {
        let out = way.normalize();
        if let Some(bump) = Placed::on(Form::Ball, out * radius * 0.97, out, Vec3::Y, size, 0.0) {
            join.add(&mut body, &bump as &dyn Solid, hani_core::solid::How::ADD);
        }
    }
    drop(body.end_stroke());

    // Room for the bumps, which stand out of the ball: at 1.3 the top
    // ones were cut off flat, seen on a strip of the pictures.
    let reach = radius * 1.5;
    let light = LIGHT_FROM.normalize();
    let ball = hani_core::paint::occlusion::POOLING_REACH;
    let relief = body.relief(ball);
    let mut seen = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let flat =
                (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / size as f32 - 0.5) * 2.0 * reach;
            let mut at = Vec3::new(flat.x, -flat.y, reach * 1.5);
            let mut hit = None;
            for _ in 0..96 {
                let distance = body.sample_world(at) * voxel;
                if distance < voxel * 0.1 {
                    hit = Some(at);
                    break;
                }
                at.z -= distance.max(voxel * 0.25);
                if at.z < -reach * 1.5 {
                    break;
                }
            }
            seen.push(hit.map(|point| {
                let normal = body.gradient_world(point).normalize_or(Vec3::Z);
                let rolled = relief.rolled(point, ball);
                let crease = hani_core::paint::occlusion::crease_of(
                    rolled,
                    hani_core::paint::occlusion::POOLING,
                );
                // The slapchop: a dark coat everywhere, and the light dabbed
                // on where the surface faces up and stands out of a recess.
                let up = (normal.y + 1.0) * 0.5;
                let lit = (normal.dot(light) + 1.0) * 0.5;
                let open = 1.0 - crease.max(0.0);
                let weight = (0.45 * up + 0.25 * lit + 0.3 * open).clamp(0.0, 1.0);
                let t = ((weight - 0.3) / 0.5).clamp(0.0, 1.0);
                let t = t * t * (3.0 - 2.0 * t);
                let under = std::array::from_fn(|c| {
                    (f32::from(DARK[c]) + (f32::from(LIGHT[c]) - f32::from(DARK[c])) * t) as u8
                });
                Seen { normal, rolled, under }
            }));
        }
    }
    seen
}

/// The ball as looked at, a pixel a place.
type Looked = Arc<Vec<Option<Seen>>>;

/// The picture's pixels: red, green, blue and alpha, on the ball as it was
/// `seen`, the paint pooled as strongly as `pooling` says. `chrome` draws a metallic as
/// chrome.
fn pixels(
    seen: &[Option<Seen>],
    colour: [u8; 3],
    kind: Kind,
    chrome: bool,
    pooling: f32,
) -> Vec<u8> {
    let light = LIGHT_FROM.normalize();
    let toward_eye = Vec3::Z;
    let half_way = (light + toward_eye).normalize();
    let metal = (kind == Kind::Metallic).then(|| {
        let finish = if chrome {
            hani_core::paint::Finish::Chrome
        } else {
            hani_core::paint::Finish::Metallic
        };
        hani_core::paint::finish::FinishAmounts::pure(finish)
    });
    let block = hani_gpu::LightBlock::default();
    let mut out = Vec::with_capacity(seen.len() * 4);
    for pixel in seen.iter() {
        let Some(seen) = pixel else {
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        };
        let laid = hani_core::paint::layers::over_undercoat(
            seen.under,
            colour,
            kind.blend(),
            hani_core::paint::occlusion::crease_of(seen.rolled, pooling),
        );
        let albedo = laid.map(|c| f32::from(c) / 255.0);
        let facing = seen.normal.dot(light).max(0.0);
        let shine = seen.normal.dot(half_way).max(0.0);
        if let Some(finish) = metal {
            // As the viewport draws a metal: its colour is what it
            // reflects. The picture looks down the view's own axis with the
            // world upright, so the view is the identity.
            let colour = Vec3::from(hani_core::paint::linear(laid));
            let surface = hani_gpu::Surface::paint(colour).finished(colour, finish);
            let lit = hani_gpu::lights::shade(
                &block,
                glam::Mat4::IDENTITY,
                &surface,
                seen.normal,
                seen.normal,
                seen.normal,
                0.0,
            );
            out.extend(hani_core::paint::srgb(lit.to_array()));
            out.push(255);
            continue;
        }
        let rgb: [f32; 3] = {
            let lit = 0.35 + 0.75 * facing;
            let caught = shine.powf(12.0) * 0.06;
            std::array::from_fn(|c| albedo[c] * lit + caught)
        };
        out.extend(rgb.iter().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        out.push(255);
    }
    out
}

/// What a varnish's picture is painted over, so that a clear coat can be
/// seen at all: a mid slate, dark enough for a highlight and a reflection
/// to show on it and plain enough not to be taken for the varnish's own
/// colour. A varnish has none (issue 240: its picture was the white of its
/// index colour on the slapchop, a white ball).
pub(super) const UNDER_A_VARNISH: [u8; 3] = [70, 78, 92];

/// The picture's pixels for a varnish of `finish`: the ball painted
/// [`UNDER_A_VARNISH`] and varnished, lit as the viewport lights a varnish
/// ([`hani_gpu::lights::shade`] under the default rig), so a gloss shows
/// its tight highlights and the sky in its upper half, and a matte none.
fn varnish_pixels(seen: &[Option<Seen>], finish: hani_core::paint::Finish) -> Vec<u8> {
    let block = hani_gpu::LightBlock::default();
    let colour = Vec3::from(hani_core::paint::linear(UNDER_A_VARNISH));
    let coat = hani_core::paint::finish::FinishAmounts::pure(finish);
    let surface = hani_gpu::Surface::paint(colour).finished(colour, coat);
    let mut out = Vec::with_capacity(seen.len() * 4);
    for pixel in seen.iter() {
        let Some(seen) = pixel else {
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        };
        let normal = seen.normal;
        let lit = hani_gpu::lights::shade(
            &block,
            glam::Mat4::IDENTITY,
            &surface,
            normal,
            normal,
            normal,
            0.0,
        );
        out.extend(hani_core::paint::srgb(lit.to_array()));
        out.push(255);
    }
    out
}

/// What a picture is of: a paint, by its colour, its kind, whether chrome, its
/// size and the pooling, by its bits; or a varnish, by its finish and the size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Made {
    Paint([u8; 3], Kind, bool, usize, u32),
    Varnish(u8, usize),
}

/// The most the pictures of paints come to, in bytes: over 4,000 at the 44
/// pixels a rack's swatch has at 200%, and with more on the rack all it shows
/// (arithmetic).
const MOST_PAINT_BYTES: usize = 32 << 20;

/// The most the balls looked at come to, in bytes. One size is made for the
/// racks and one for the designer.
const MOST_BALL_BYTES: usize = 32 << 20;

/// The pictures of paints and of varnishes, and the balls they are made on,
/// in the window's own caches of them (`app/pictures.rs`).
pub(super) struct PaintPictures {
    /// The balls looked at, by the pixels across.
    balls: Cache<usize, Looked>,
    paints: Cache<Made, Handle>,
    /// The designer's, of which the last alone is kept: a drag of its colour is
    /// a picture a step, each 0.4 MB at 200% (arithmetic), and none is asked
    /// for again.
    designed: Cache<Made, Handle>,
}

impl Default for PaintPictures {
    fn default() -> Self {
        Self::of_bytes(MOST_PAINT_BYTES)
    }
}

impl PaintPictures {
    /// Of which the paints come to `most` bytes.
    pub(super) fn of_bytes(most: usize) -> Self {
        let of_a_ball = |ball: &Looked| ball.len() * size_of::<Option<Seen>>();
        let of_a_picture = |handle: &Handle| match handle {
            Handle::Rgba { pixels, .. } => pixels.len(),
            Handle::Path(..) | Handle::Bytes(..) => 0,
        };
        Self {
            balls: Cache::of_bytes(MOST_BALL_BYTES, of_a_ball),
            paints: Cache::of_bytes(most, of_a_picture),
            designed: Cache::of_count(1),
        }
    }

    /// A view begins. See `app/cache.rs`. The designer's is not told: its last
    /// is the one it shows.
    pub(super) fn begin_view(&self) {
        self.balls.begin_view();
        self.paints.begin_view();
    }

    /// The ball looked at `size` across, made once a size.
    fn looked_at(&self, size: usize) -> Looked {
        self.balls.get_or_make(&size, || Arc::new(ball(size)))
    }

    /// The picture of a paint of any kind, `size` pixels across: a varnish's
    /// by its finish ([`varnish_pixels`]), any other's by its colour, kind and
    /// chrome ([`pixels`]). Made the first time it is asked for and kept.
    pub(super) fn of_paint(
        &self,
        colour: [u8; 3],
        kind: Kind,
        chrome: bool,
        finish: hani_core::paint::Finish,
        size: usize,
        pooling: f32,
    ) -> Handle {
        let made = made(colour, kind, chrome, finish, size, pooling);
        self.paints.get_or_make(&made, || self.drawn(made, finish))
    }

    /// [`PaintPictures::of_paint`] for the paint designer, whose last alone is
    /// kept.
    pub(super) fn designed(
        &self,
        colour: [u8; 3],
        kind: Kind,
        chrome: bool,
        finish: hani_core::paint::Finish,
        size: usize,
        pooling: f32,
    ) -> Handle {
        let made = made(colour, kind, chrome, finish, size, pooling);
        self.designed.get_or_make(&made, || self.drawn(made, finish))
    }

    fn drawn(&self, made: Made, finish: hani_core::paint::Finish) -> Handle {
        let (size, drawn) = match made {
            Made::Varnish(_, size) => (size, varnish_pixels(&self.looked_at(size), finish)),
            Made::Paint(colour, kind, chrome, size, pooling) => {
                let pooling = f32::from_bits(pooling);
                (size, pixels(&self.looked_at(size), colour, kind, chrome, pooling))
            }
        };
        Handle::from_rgba(size as u32, size as u32, drawn)
    }

    /// Let every picture kept go. Called when the pixels the screen has per
    /// logical pixel change (the interface's size applied, the window moved to
    /// a screen of another density): the pictures are made at those pixels, so
    /// the ones kept are of a size nothing asks for now. They are made again,
    /// at the new size, as they are asked for.
    pub(super) fn forget(&self) {
        self.balls.clear();
        self.paints.clear();
        self.designed.clear();
    }

    /// How many pictures are kept, and how many were ever made, but for the
    /// designer's.
    #[cfg(test)]
    pub(super) fn kept_and_made(&self) -> (usize, usize) {
        (self.paints.len(), self.paints.made())
    }
}

/// What a picture of this paint is kept under.
fn made(
    colour: [u8; 3],
    kind: Kind,
    chrome: bool,
    finish: hani_core::paint::Finish,
    size: usize,
    pooling: f32,
) -> Made {
    match kind {
        Kind::Varnish => Made::Varnish(finish.code(), size),
        _ => Made::Paint(colour, kind, chrome, size, to_a_tenth(pooling).to_bits()),
    }
}

/// The pooling a picture is made with, to a tenth: a drag of its slider
/// would otherwise make a picture of every paint at every step of it, and
/// keep them all.
fn to_a_tenth(pooling: f32) -> f32 {
    (pooling * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    /// The designer's picture is the rack's of the same paint, is not made
    /// again while the paint is the same, and none but the last is kept.
    #[test]
    fn the_designer_keeps_its_last_picture_alone() {
        use super::*;
        use hani_core::paint::Finish;
        let pictures = PaintPictures::default();
        let of = |red| pictures.designed([red, 8, 7], Kind::Paint, false, Finish::Gloss, 40, 0.5);
        let first = of(9);
        assert_eq!(of(9).id(), first.id(), "the same paint was drawn again");
        let bytes = |handle: &Handle| match handle {
            Handle::Rgba { pixels, .. } => pixels.to_vec(),
            other => panic!("not pixels: {other:?}"),
        };
        let racked = pictures.of_paint([9, 8, 7], Kind::Paint, false, Finish::Gloss, 40, 0.5);
        assert!(bytes(&racked) == bytes(&first), "the rack's picture is another");
        of(10);
        assert_ne!(of(9).id(), first.id(), "more than the last is kept");
    }

    /// `cargo nextest run -p hani-app --run-ignored only --no-capture what_a_paint_s_picture_costs`
    #[test]
    #[ignore = "a measurement, not a claim: run by hand"]
    fn what_a_paint_s_picture_costs() {
        use super::*;
        use hani_core::paint::Finish;
        let pictures = PaintPictures::default();
        for size in [160, 240, 320] {
            let began = web_time::Instant::now();
            std::hint::black_box(pictures.looked_at(size));
            let ball = began.elapsed().as_secs_f64() * 1000.0;
            let mut took = Vec::new();
            for kind in [Kind::Paint, Kind::Metallic, Kind::Varnish] {
                let began = web_time::Instant::now();
                std::hint::black_box(pictures.of_paint(
                    [9, 8, 7],
                    kind,
                    false,
                    Finish::Gloss,
                    size,
                    0.5,
                ));
                took.push((kind, began.elapsed().as_secs_f64() * 1000.0));
            }
            println!("{size} across: the ball {ball:.1} ms, then {took:.1?}");
        }
    }

    /// Pictures of the stack's arithmetic, to be looked at: each kind of
    /// paint on the slapchopped ball, and each translucent blend over each
    /// of a row of undercoats, across a cell from an edge to a crease.
    /// `HANI_PAINT_CHART=/some/dir cargo nextest run -p hani-app
    /// --run-ignored only charts_of_the_paints`.
    #[test]
    #[ignore = "pictures, written to a directory"]
    fn charts_of_the_paints() {
        use hani_core::paint::layers::{Blend, over_undercoat};
        let Ok(to) = std::env::var("HANI_PAINT_CHART") else {
            return;
        };
        let to = std::path::PathBuf::from(to);
        let paints: [(&str, [u8; 3]); 8] = [
            ("red", [150, 20, 25]),
            ("blue", [30, 50, 150]),
            ("yellow", [240, 200, 30]),
            ("green", [40, 120, 50]),
            ("purple", [110, 40, 130]),
            ("flesh", [200, 120, 90]),
            ("sepia", [90, 60, 35]),
            ("black", [30, 25, 22]),
        ];
        // The balls: a row a kind, a column a paint.
        let kinds = [Kind::Paint, Kind::Stain, Kind::Wash, Kind::Contrast];
        let ball = 128usize;
        let mut sheet = image::RgbaImage::from_pixel(
            (ball * paints.len()) as u32,
            (ball * kinds.len()) as u32,
            image::Rgba([40, 40, 44, 255]),
        );
        for (row, kind) in kinds.iter().enumerate() {
            for (column, (_, colour)) in paints.iter().enumerate() {
                let pixels = pixels(*colour, *kind, false, ball, POOLING);
                for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                    if pixel[3] == 0 {
                        continue;
                    }
                    let (x, y) = (index % ball + column * ball, index / ball + row * ball);
                    sheet.put_pixel(
                        x as u32,
                        y as u32,
                        image::Rgba([pixel[0], pixel[1], pixel[2], 255]),
                    );
                }
            }
        }
        sheet.save(to.join("balls.png")).expect("the balls are written");

        // The flats: a column an undercoat, a row a blend and a paint, and
        // across each cell the surface from an edge to a crease.
        let unders: [[u8; 3]; 10] = [
            [245, 245, 240],
            [190, 190, 190],
            [128, 128, 128],
            [52, 52, 56],
            [12, 12, 12],
            [235, 205, 50],
            [185, 35, 35],
            [35, 65, 165],
            [45, 135, 65],
            [222, 172, 142],
        ];
        let (w, h) = (64usize, 40usize);
        let blends = [Blend::Glaze, Blend::Wash, Blend::Contrast];
        let rows = 1 + blends.len() * paints.len();
        let mut sheet = image::RgbaImage::from_pixel(
            (w * (unders.len() + 1)) as u32,
            (h * rows) as u32,
            image::Rgba([40, 40, 44, 255]),
        );
        let mut fill = |column: usize, row: usize, colour: &dyn Fn(f32) -> [u8; 3]| {
            for x in 2..w - 2 {
                let crease = (x - 2) as f32 / (w - 5) as f32 * 2.0 - 1.0;
                let [r, g, b] = colour(crease);
                for y in 2..h - 2 {
                    sheet.put_pixel(
                        (column * w + x) as u32,
                        (row * h + y) as u32,
                        image::Rgba([r, g, b, 255]),
                    );
                }
            }
        };
        for (column, under) in unders.iter().enumerate() {
            fill(column + 1, 0, &|_| *under);
        }
        for (b, blend) in blends.iter().enumerate() {
            for (p, (_, paint)) in paints.iter().enumerate() {
                let row = 1 + b * paints.len() + p;
                fill(0, row, &|_| *paint);
                for (column, under) in unders.iter().enumerate() {
                    fill(column + 1, row, &|crease| over_undercoat(*under, *paint, *blend, crease));
                }
            }
        }
        sheet.save(to.join("flats.png")).expect("the flats are written");
    }

    use super::*;
    use hani_core::paint::occlusion::POOLING;

    thread_local! {
        /// So that a test looks at each ball once.
        static PICTURES: PaintPictures = PaintPictures::default();
    }

    fn looked_at(size: usize) -> Looked {
        PICTURES.with(|pictures| pictures.looked_at(size))
    }

    fn pixels(colour: [u8; 3], kind: Kind, chrome: bool, size: usize, pooling: f32) -> Vec<u8> {
        super::pixels(&looked_at(size), colour, kind, chrome, pooling)
    }

    fn varnish_pixels(finish: hani_core::paint::Finish, size: usize) -> Vec<u8> {
        super::varnish_pixels(&looked_at(size), finish)
    }

    fn lightness(pixels: &[u8]) -> Vec<u32> {
        pixels
            .chunks(4)
            .filter(|pixel| pixel[3] > 0)
            .map(|pixel| u32::from(pixel[0]) + u32::from(pixel[1]) + u32::from(pixel[2]))
            .collect()
    }

    /// The ball is a ball: about as much of the picture as a disc, and the
    /// undercoat is slapchopped, dark in places and near white in others.
    #[test]
    fn the_ball_is_slapchopped() {
        let seen = looked_at(48);
        let on = seen.iter().filter(|pixel| pixel.is_some()).count();
        let share = on as f32 / (48 * 48) as f32;
        assert!((0.35..0.75).contains(&share), "the ball covers {share} of its picture");
        let unders: Vec<u32> = seen
            .iter()
            .flatten()
            .map(|seen| seen.under.iter().map(|c| u32::from(*c)).sum())
            .collect();
        assert!(unders.iter().any(|value| *value < 250), "no dark recess");
        assert!(unders.iter().any(|value| *value > 600), "no near white highlight");
        assert!(seen.iter().flatten().any(|seen| seen.rolled.shut_mm > 0.1), "nothing is shut in");
        assert!(seen.iter().flatten().any(|seen| seen.rolled.convex > 0.1), "nothing is convex");
    }

    /// A paint covers; a wash leaves the highlights lighter than the
    /// recesses by more than a paint does; a metal, with nothing of it
    /// diffuse, is darker than the same colour as paint wherever it is not
    /// toward a light (until 2026-11-27 this said it spanned more light,
    /// which the old formula's was and the viewport's model's is not, by 2
    /// levels in 324); chrome is a different picture with harder light.
    #[test]
    fn each_kind_is_drawn_its_own_way() {
        let spread = |values: &[u32]| {
            let mut sorted = values.to_vec();
            sorted.sort_unstable();
            sorted[sorted.len() * 98 / 100] - sorted[sorted.len() * 2 / 100]
        };
        let blue = [30, 60, 160];
        let paint = lightness(&pixels(blue, Kind::Paint, false, 48, POOLING));
        let wash = lightness(&pixels(blue, Kind::Wash, false, 48, POOLING));
        assert!(spread(&wash) > spread(&paint), "a wash did not keep the slapchop showing");
        let gold = [200, 160, 50];
        let flat = lightness(&pixels(gold, Kind::Paint, false, 48, POOLING));
        let metal = lightness(&pixels(gold, Kind::Metallic, false, 48, POOLING));
        let at = |values: &[u32], share: usize| {
            let mut sorted = values.to_vec();
            sorted.sort_unstable();
            sorted[(sorted.len() - 1) * share / 100]
        };
        assert!(
            at(&metal, 5) < at(&flat, 5) && at(&metal, 50) + 30 < at(&flat, 50),
            "a metal is lit as paint is: {} and {} against {} and {}",
            at(&metal, 5),
            at(&metal, 50),
            at(&flat, 5),
            at(&flat, 50)
        );
        // Chrome is the metallic nearly a mirror: a different picture, and
        // one with harder light in it, its brightest brighter.
        let chrome = lightness(&pixels(gold, Kind::Metallic, true, 48, POOLING));
        assert_ne!(chrome, metal, "chrome is drawn as the metallic is");
        let top = |values: &[u32]| values.iter().copied().max().unwrap_or(0);
        assert!(top(&chrome) > top(&metal), "chrome's brightest is no brighter");
        // The box means nothing on any other kind.
        assert_eq!(
            pixels(blue, Kind::Paint, true, 48, POOLING),
            pixels(blue, Kind::Paint, false, 48, POOLING)
        );
        assert_eq!(pixels(blue, Kind::Paint, false, 48, POOLING).len(), 48 * 48 * 4);
    }

    /// A varnish's picture is a varnished ball and not a white one (issue
    /// 240: a gloss varnish's was its index colour, E5E5E5, on the
    /// slapchop): its middle is the slate under it, a gloss's brightest is
    /// brighter than a matte's, and a matte's is no lighter than the slate
    /// as paint anywhere by more than a level or two.
    #[test]
    fn a_varnish_is_drawn_varnished_and_not_white() {
        use hani_core::paint::Finish;
        let middle = |values: &[u32]| {
            let mut sorted = values.to_vec();
            sorted.sort_unstable();
            sorted[sorted.len() / 2]
        };
        let top = |values: &[u32]| values.iter().copied().max().unwrap_or(0);
        let matte = lightness(&varnish_pixels(Finish::Matte, 48));
        let gloss = lightness(&varnish_pixels(Finish::Gloss, 48));
        let slate: u32 = UNDER_A_VARNISH.iter().map(|c| u32::from(*c)).sum();
        for (finish, values) in [("matte", &matte), ("gloss", &gloss)] {
            assert!(
                middle(values) < slate + 60,
                "the {finish} is {} against {slate}",
                middle(values)
            );
        }
        assert!(top(&gloss) > top(&matte) + 150, "gloss {} matte {}", top(&gloss), top(&matte));
        let white = lightness(&pixels([0xE5; 3], Kind::Paint, false, 48, POOLING));
        assert!(middle(&gloss) + 200 < middle(&white), "a varnish is drawn as white paint is");
        let pictures = PaintPictures::default();
        let of = |finish| pictures.of_paint([0xE5; 3], Kind::Varnish, false, finish, 48, POOLING);
        assert_ne!(of(Finish::Gloss), of(Finish::Matte));
    }

    /// A strip of every kind, written where `HANI_DUMP_FRAMES` says: to
    /// look at, not a claim.
    #[test]
    #[ignore = "a picture to look at, run by hand"]
    fn a_strip_of_every_kind() {
        let Ok(directory) = std::env::var("HANI_DUMP_FRAMES") else {
            return;
        };
        let size = 96;
        let kinds = [
            ([180, 30, 30], Kind::Paint, false),
            ([30, 25, 20], Kind::Wash, false),
            ([150, 20, 25], Kind::Contrast, false),
            ([60, 120, 40], Kind::Stain, false),
            ([200, 160, 50], Kind::Metallic, false),
            ([200, 200, 205], Kind::Metallic, false),
            ([200, 200, 205], Kind::Metallic, true),
        ];
        let mut strip = vec![0u8; size * size * 4 * kinds.len()];
        for (at, (colour, kind, chrome)) in kinds.iter().enumerate() {
            let one = pixels(*colour, *kind, *chrome, size, POOLING);
            for y in 0..size {
                let from = &one[y * size * 4..(y + 1) * size * 4];
                let to = (y * size * kinds.len() + at * size) * 4;
                strip[to..to + size * 4].copy_from_slice(from);
            }
        }
        // A wash and a contrast at no pooling, the usual and the most.
        let poolings = [0.0, POOLING, 3.0];
        let pooled = [([30, 25, 20], Kind::Wash), ([150, 20, 25], Kind::Contrast)];
        let across = poolings.len() * pooled.len();
        let mut grid = vec![0u8; size * size * 4 * across];
        for (at, ((colour, kind), pooling)) in pooled
            .iter()
            .flat_map(|paint| poolings.iter().map(move |pooling| (paint, pooling)))
            .enumerate()
        {
            let one = pixels(*colour, *kind, false, size, *pooling);
            for y in 0..size {
                let to = (y * size * across + at * size) * 4;
                grid[to..to + size * 4].copy_from_slice(&one[y * size * 4..(y + 1) * size * 4]);
            }
        }
        image::save_buffer(
            std::path::Path::new(&directory).join("paint-pooling.png"),
            &grid,
            (size * across) as u32,
            size as u32,
            image::ColorType::Rgba8,
        )
        .expect("written");
        image::save_buffer(
            std::path::Path::new(&directory).join("paint-previews.png"),
            &strip,
            (size * kinds.len()) as u32,
            size as u32,
            image::ColorType::Rgba8,
        )
        .expect("written");

        // The varnishes, matte, satin and gloss, at the size given and at
        // the rack's.
        use hani_core::paint::Finish;
        for size in [size, 22] {
            let finishes = [Finish::Matte, Finish::Satin, Finish::Gloss];
            let mut row = vec![0u8; size * size * 4 * finishes.len()];
            for (at, finish) in finishes.iter().enumerate() {
                let one = varnish_pixels(*finish, size);
                for y in 0..size {
                    let to = (y * size * finishes.len() + at * size) * 4;
                    row[to..to + size * 4].copy_from_slice(&one[y * size * 4..(y + 1) * size * 4]);
                }
            }
            image::save_buffer(
                std::path::Path::new(&directory).join(format!("varnish-previews-{size}.png")),
                &row,
                (size * finishes.len()) as u32,
                size as u32,
                image::ColorType::Rgba8,
            )
            .expect("written");
        }
    }
}
