// SPDX-License-Identifier: AGPL-3.0-only

//! A painted body as something a printer can use: a colour at every vertex,
//! or a filament for every vertex.
//!
//! A body painted in colour ([`crate::paint::field`]) holds a colour and a
//! coverage at each voxel. A file has to hold something else, and there are
//! two things a file can hold, for two kinds of machine.
//!
//! * **A full colour process** (binder jet, material jet, a colour print
//!   service) takes a colour at every point. [`Bake::vertex_colours`] lays
//!   the paint over the unpainted colour by its coverage, in linear light:
//!   [`Bake::over`], which is the shader's compositing line again. What is
//!   exported is what was on screen, with the viewport's light left out.
//! * **A filament printer** takes a filament for every triangle, and has a
//!   handful of them. A vertex that is at least half covered prints in the
//!   loaded filament nearest the colour it was painted
//!   ([`Bake::printed_slots`]): a machine with four spools cannot print a
//!   glaze, and half is where a coat stops being a tint.
//!
//! Neither changes the document. Both are worked out for one export and
//! thrown away.

use glam::Vec3;

use super::{linear, srgb};
use crate::export::ExportMesh;
use crate::progress::{Progress, Steps};
use crate::volume::Volume;

/// What a bake needs to know that the document does not hold.
#[derive(Debug, Clone, Copy)]
pub struct Bake<'a> {
    /// The colour of each filament slot on the machine, sRGB, slot 1 first.
    pub filaments: &'a [[u8; 3]],
    /// The colour of a surface nobody painted, sRGB.
    pub unpainted: [u8; 3],
}

impl Bake<'_> {
    /// The colour of the surface nearest a point in the world, sRGB.
    ///
    /// For a texture, which asks at a great many points that are not
    /// vertices of anything. `position` should be on the surface or within
    /// a voxel of it; a texel on a decimated triangle is, by the tolerance
    /// the decimation was held to.
    pub fn surface_colour(&self, volume: &Volume, position: Vec3) -> [u8; 3] {
        self.over(volume, position, self.unpainted)
    }

    /// `under`, sRGB, with the body's own paint at `position` laid over it
    /// by its coverage. The paint is blended from the voxels round the
    /// point ([`crate::paint::field::PaintField::sample`]), since a texel
    /// or a vertex of a thinned mesh is not at a voxel. Free for a body
    /// that has none.
    pub fn over(&self, volume: &Volume, position: Vec3, under: [u8; 3]) -> [u8; 3] {
        let paint = volume.display_paint();
        if paint.is_empty() {
            return under;
        }
        let [red, green, blue, coverage] = paint.sample(position / volume.voxel_size());
        if coverage <= 0.0 {
            return under;
        }
        let base = linear(under);
        let laid = [red, green, blue];
        srgb(std::array::from_fn(|channel| base[channel] * (1.0 - coverage) + laid[channel]))
    }

    /// One sRGB colour for each vertex of `mesh`, which must be a mesh of
    /// `volume`: the body's paint at it over the unpainted colour.
    ///
    /// The paint is read from the body at the vertex and not carried by the
    /// mesh, so this is as good for a decimated mesh as for a dense one.
    pub fn vertex_colours(&self, volume: &Volume, mesh: &ExportMesh) -> Vec<[u8; 3]> {
        let progress = Progress::default();
        self.vertex_colours_telling(volume, mesh, &Steps::new(progress.whole(), 0))
            .expect("nobody has this progress to stop it by")
    }

    /// [`Bake::vertex_colours`], a step a vertex. `None` if it was stopped.
    pub fn vertex_colours_telling(
        &self,
        volume: &Volume,
        mesh: &ExportMesh,
        steps: &Steps<'_>,
    ) -> Option<Vec<[u8; 3]>> {
        let of = mesh.positions.len();
        if volume.display_paint().is_empty() {
            steps.step(of);
            return Some(vec![self.unpainted; of]);
        }
        let colour = |(index, position): (usize, &Vec3)| {
            steps.goes_on_to(index).then(|| self.surface_colour(volume, *position))
        };
        let colours = mesh.positions.iter().enumerate().map(colour).collect::<Option<_>>()?;
        steps.through(of);
        Some(colours)
    }

    /// The filament each vertex of `mesh` prints in, 1-based, or 0 for
    /// none: what the 3MF writer is handed as [`ExportMesh::slots`]. A
    /// vertex at least half covered by paint prints in the loaded filament
    /// nearest the colour it was painted, and one less covered than that in
    /// none.
    ///
    /// The nearest voxel's paint and not a blend: a filament is one or
    /// another, and a blend across the edge of a patch would send a rim of
    /// it to whichever filament is nearest the colour between.
    ///
    /// Empty when nothing is assigned, on [`ExportMesh::slots`]' own rule
    /// that an unassigned mesh carries no slots at all.
    pub fn printed_slots(&self, volume: &Volume, mesh: &ExportMesh) -> Vec<u8> {
        let progress = Progress::default();
        self.printed_slots_telling(volume, mesh, &Steps::new(progress.whole(), 0))
            .expect("nobody has this progress to stop it by")
    }

    /// [`Bake::printed_slots`], a step a vertex. `None` if it was stopped.
    pub fn printed_slots_telling(
        &self,
        volume: &Volume,
        mesh: &ExportMesh,
        steps: &Steps<'_>,
    ) -> Option<Vec<u8>> {
        let paint = volume.display_paint();
        if paint.is_empty() {
            steps.step(mesh.positions.len());
            return Some(Vec::new());
        }
        let voxel_size = volume.voxel_size();
        let slots: Vec<u8> = mesh
            .positions
            .iter()
            .enumerate()
            .map(|(index, position)| {
                if !steps.goes_on_to(index) {
                    return None;
                }
                let [red, green, blue, coverage] =
                    paint.at((*position / voxel_size).round().as_ivec3());
                Some(if coverage >= HALF_COVERED {
                    nearest([red, green, blue], self.filaments)
                } else {
                    0
                })
            })
            .collect::<Option<_>>()?;
        steps.through(mesh.positions.len());
        Some(if slots.iter().all(|slot| *slot == 0) { Vec::new() } else { slots })
    }
}

/// The coverage at which a coat of paint is the surface's colour, for a
/// machine that prints one filament or another: half.
pub const HALF_COVERED: u8 = 128;

/// The 1-based index of the filament nearest a colour, or 0 when there are
/// no filaments.
///
/// Nearest by the "redmean" distance, a weighted distance in sRGB that
/// follows the eye better than a plain one and needs no colour space
/// (Thiadmer Riemersma, "Colour metric", compuphase.com). Good enough to
/// tell which of four spools a paint is closest to, which is all it is
/// asked. On a tie the lower slot wins, so the answer does not depend on
/// the order anything was iterated in.
pub fn nearest(colour: [u8; 3], filaments: &[[u8; 3]]) -> u8 {
    let distance = |other: &[u8; 3]| {
        let mean_red = (i32::from(colour[0]) + i32::from(other[0])) / 2;
        let red = i32::from(colour[0]) - i32::from(other[0]);
        let green = i32::from(colour[1]) - i32::from(other[1]);
        let blue = i32::from(colour[2]) - i32::from(other[2]);
        (((512 + mean_red) * red * red) >> 8)
            + 4 * green * green
            + (((767 - mean_red) * blue * blue) >> 8)
    };
    filaments
        .iter()
        .take(usize::from(u8::MAX))
        .enumerate()
        .min_by_key(|(index, filament)| (distance(filament), *index))
        .map_or(0, |(index, _)| index as u8 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{INSIDE, NARROW_BAND, OUTSIDE};
    use crate::clip::ClipPlane;
    use crate::paint::fill::Fill;
    use crate::paint::stroke::{Mode, Pigment};

    const VOXEL: f32 = 0.5;
    const HALF: f32 = 12.0;
    const CLAY: [u8; 3] = [150, 140, 130];
    const FILAMENTS: [[u8; 3]; 3] = [[230, 230, 230], [20, 20, 20], [200, 30, 30]];

    /// A cube with a groove cut down the middle of its +z face: flats,
    /// convex edges, and two concave corners along the groove's floor.
    fn grooved_cube() -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(HALF);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume.clip_convex(&[
            ClipPlane { point: Vec3::new(-3.0, 0.0, 0.0), normal: Vec3::X },
            ClipPlane { point: Vec3::new(3.0, 0.0, 0.0), normal: -Vec3::X },
            ClipPlane { point: Vec3::new(0.0, 0.0, HALF - 5.0), normal: Vec3::Z },
        ]);
        volume
    }

    fn bake() -> Bake<'static> {
        Bake { filaments: &FILAMENTS, unpainted: CLAY }
    }

    /// The body's own paint is in what is exported. A stroke of red across
    /// one face of the cube: a colour at every vertex is the red under the
    /// stroke, the clay away from it, and something between along its
    /// soft edge; and for a filament printer, what is at least half
    /// covered prints in the filament nearest the red and the rest in none.
    #[test]
    fn painted_colour_is_laid_over_the_clay() {
        use crate::brush::{Brush, BrushDirection, BrushKind, FalloffCurve, Stamp};
        use crate::paint::stroke::{Lay, PaintStroke};

        const RED: [u8; 3] = [200, 30, 30];
        assert_eq!(nearest(RED, &FILAMENTS), 3, "the fixture: red is the third filament");
        let brush = Brush {
            kind: BrushKind::Paint,
            radius: 4.0,
            falloff: FalloffCurve::Wide,
            ..Brush::default()
        };
        // Along y on the +x face, from y = -4 to y = 4.
        let stroked = |opacity: f32| {
            let mut volume = grooved_cube();
            let lay =
                Lay::loaded(Pigment { colour: RED, opacity, mode: Mode::Paint, ..Pigment::PLAIN });
            let mut stroke = PaintStroke::new();
            volume.begin_stroke();
            for step in 0..=8 {
                let centre = Vec3::new(HALF, step as f32 - 4.0, -4.0);
                stroke.stamp(
                    &mut volume,
                    &brush,
                    &Stamp::new(centre, Vec3::X, BrushDirection::Add),
                    &lay,
                );
            }
            volume.end_stroke().expect("a stroke that painted");
            let (mesh, report) = volume.export_mesh();
            assert!(report.is_printable());
            (volume, mesh)
        };
        // How far a point of the +x face is from the stroke, across the
        // face, or nothing for a point of another face.
        let from_the_stroke = |position: Vec3| {
            (position.x > HALF - 0.3).then(|| {
                let along = position.y.clamp(-4.0, 4.0);
                Vec3::new(0.0, position.y - along, position.z + 4.0).length()
            })
        };
        let close = |one: [u8; 3], other: [u8; 3], by: i32| {
            (0..3).all(|c| (i32::from(one[c]) - i32::from(other[c])).abs() <= by)
        };

        let bake = bake();
        let (volume, mesh) = stroked(1.0);
        assert!(mesh.slots.is_empty(), "an export carries no slots of its own");
        let colours = bake.vertex_colours(&volume, &mesh);
        let filaments = bake.printed_slots(&volume, &mesh);
        assert_eq!(filaments.len(), mesh.positions.len(), "one filament a vertex");
        let (mut under, mut edge, mut away) = (0, 0, 0);
        for ((position, colour), filament) in mesh.positions.iter().zip(&colours).zip(&filaments) {
            match from_the_stroke(*position) {
                // A fifth of the radius from the path, where a wide brush
                // lays all but a hundredth of what it has.
                Some(across) if across < 0.8 => {
                    assert!(close(*colour, RED, 6), "{colour:?} under the stroke at {position}");
                    assert_eq!(*filament, 3, "under the stroke at {position}");
                    under += 1;
                }
                Some(across) if across < 4.0 => {
                    // Between the two, channel by channel, and a filament
                    // or none.
                    for c in 0..3 {
                        let (low, high) = (CLAY[c].min(RED[c]), CLAY[c].max(RED[c]));
                        assert!((low..=high).contains(&colour[c]), "{colour:?} at {position}");
                    }
                    assert!(*filament == 3 || *filament == 0);
                    edge += usize::from(!close(*colour, RED, 6) && !close(*colour, CLAY, 6));
                }
                Some(across) if across < 4.8 => {}
                _ => {
                    assert_eq!(*colour, CLAY, "away from the stroke at {position}");
                    assert_eq!(*filament, 0, "away from the stroke at {position}");
                    away += 1;
                }
            }
        }
        assert!(under > 40 && edge > 100 && away > 1000, "{under} {edge} {away}");
        // A point that is not a vertex, as a texture asks: the same.
        assert!(close(bake.surface_colour(&volume, Vec3::new(HALF, 0.3, -3.8)), RED, 6));
        assert_eq!(bake.surface_colour(&volume, Vec3::new(HALF, 0.3, 8.2)), CLAY);

        // A thin coat tints and prints in nothing: no vertex of it is half
        // covered, so no filament is assigned and the mesh carries none.
        let (volume, mesh) = stroked(0.3);
        assert!(bake.printed_slots(&volume, &mesh).is_empty(), "a thin coat chose a filament");
        let colours = bake.vertex_colours(&volume, &mesh);
        let tinted = colours.iter().filter(|colour| **colour != CLAY).count();
        assert!(tinted > 100, "a thin coat is not in the colours: {tinted} vertices");

        // With no paint on the body, clay throughout and no filaments.
        let volume = grooved_cube();
        let (mesh, _) = volume.export_mesh();
        assert!(bake.printed_slots(&volume, &mesh).is_empty());
        let colours = bake.vertex_colours(&volume, &mesh);
        assert_eq!(colours.len(), mesh.positions.len());
        assert!(colours.iter().all(|colour| *colour == CLAY));
    }

    /// Both give nothing once they are stopped, and look at it as they go.
    #[test]
    fn a_stopped_bake_gives_nothing() {
        let mut volume = grooved_cube();
        let red = Pigment { colour: [200, 30, 30], mode: Mode::Paint, ..Pigment::PLAIN };
        let lines = Fill {
            stop_at_creases: None,
            stop_at_edges: None,
            crease_gain: 1.0,
            limit: usize::MAX,
            into_the_line: 0,
            room: crate::GrowthGuard::of(0.0, 0.0),
        };
        assert!(volume.fill_colour(Vec3::X * HALF, red, 255, lines).voxels > 0);
        let (mesh, _) = volume.export_mesh();
        // Not stopped, each tells a step a vertex, of a body with no paint too.
        for volume in [&volume, &grooved_cube()] {
            let progress = Progress::default();
            let of = mesh.positions.len();
            let steps = Steps::new(progress.whole(), 2 * of);
            assert!(bake().vertex_colours_telling(volume, &mesh, &steps).is_some());
            assert_eq!(steps.done(), of);
            assert!(bake().printed_slots_telling(volume, &mesh, &steps).is_some());
            assert_eq!(steps.done(), 2 * of);
        }
        for stops_at in [0, 500] {
            let (colours, slots) =
                (Progress::that_stops_at(stops_at), Progress::that_stops_at(stops_at));
            let of = mesh.positions.len();
            let steps = Steps::new(colours.whole(), of);
            assert!(bake().vertex_colours_telling(&volume, &mesh, &steps).is_none());
            assert!(steps.done() < of, "every vertex was coloured");
            let steps = Steps::new(slots.whole(), of);
            assert!(bake().printed_slots_telling(&volume, &mesh, &steps).is_none());
            assert!(steps.done() < of, "every vertex was given a filament");
        }
    }

    #[test]
    fn the_nearest_filament_is_the_one_an_eye_would_pick() {
        let spools = [[255, 255, 255], [0, 0, 0], [200, 30, 30], [30, 60, 200], [240, 200, 40]];
        assert_eq!(nearest([250, 250, 245], &spools), 1);
        assert_eq!(nearest([30, 25, 20], &spools), 2);
        assert_eq!(nearest([150, 20, 20], &spools), 3);
        assert_eq!(nearest([60, 90, 220], &spools), 4);
        assert_eq!(nearest([230, 180, 60], &spools), 5);
        // Green counts for most, as it does to an eye: a green is nearer a
        // paler green than a grey of the same red and blue.
        assert_eq!(nearest([100, 200, 100], &[[100, 100, 100], [160, 200, 160]]), 2);
        assert_eq!(nearest([1, 2, 3], &[]), 0, "no filaments, and one was picked");
        // A tie goes to the lower slot, whichever order they are in.
        assert_eq!(nearest([100, 100, 100], &[[90, 100, 100], [90, 100, 100]]), 1);
        assert_eq!(nearest([100, 100, 100], &[[0, 0, 0], [0, 0, 0], [255, 255, 255]]), 1);
        assert_eq!(nearest([100, 100, 100], &[[255, 255, 255], [0, 0, 0], [0, 0, 0]]), 2);
    }
}
