// SPDX-License-Identifier: AGPL-3.0-only

//! What the engine's reports are on the status line: an export, what a
//! decimation did to it, why it was not written, an import, and how much
//! overhangs (issue 463). The engine counts, and the words are here.

use hani_core::export::decimate::DecimateReport;
use hani_core::overhang::Overhangs;
use hani_core::part::PartPlan;
use hani_core::voxelise::VoxeliseReport;
use hani_core::{MeshReport, NotExported};

/// What a mesh, or several added together, turned out to be.
pub(super) fn mesh(report: &MeshReport) -> String {
    if report.boundary_edges > 0 {
        return format!(
            "{} triangles, {} vertices, NOT watertight: {} holes",
            report.triangles, report.vertices, report.boundary_edges
        );
    }
    // Closed, but the two sides disagree about which is out. Named
    // separately because "NOT watertight: 0 holes" is the sort of message
    // that sends the next person looking for a hole that is not there.
    if report.inconsistent_edges > 0 {
        return format!(
            "{} triangles, {} vertices, closed but wound inconsistently: \
             {} edges where neighbouring triangles disagree which side is out",
            report.triangles, report.vertices, report.inconsistent_edges
        );
    }
    if report.triangles == 0 {
        return "nothing to export".to_string();
    }
    if report.non_manifold_edges > 0 {
        // Worth saying out loud even though it does not stop an export, so
        // a model that really is coming apart is not silent.
        return format!(
            "{} triangles, {} vertices, watertight ({} non manifold edges)",
            report.triangles, report.vertices, report.non_manifold_edges
        );
    }
    format!("{} triangles, {} vertices, watertight", report.triangles, report.vertices)
}

/// Why nothing was written. It names the body, since "not watertight" over
/// twelve of them is no answer that anybody can act on.
pub(super) fn not_exported(why: &NotExported) -> String {
    match why {
        NotExported::EveryBodyHidden => "nothing to export: every body is hidden".to_string(),
        NotExported::Unprintable { body, report } => format!("{body}: {}", mesh(report)),
    }
}

/// What a parting's plan found: its cut faces and keys, and the faces too
/// small to have one.
pub(super) fn parted(plan: &PartPlan) -> String {
    let plural = |count: usize| if count == 1 { "" } else { "s" };
    let (faces, keys) = (plan.islands.len(), plan.keys.len());
    let mut line = format!("{faces} cut face{}, {keys} key{}", plural(faces), plural(keys));
    let unkeyed = || plan.islands.iter().filter(|island| island.keys == 0);
    let count = unkeyed().count();
    if count > 0 {
        let narrowest =
            unkeyed().map(|island| island.inscribed_mm * 2.0).fold(f32::INFINITY, f32::min);
        line += &format!(
            "; {count} too small to key (the narrowest is {narrowest:.1} mm across): glue only"
        );
    }
    line
}

/// What a decimation did.
pub(super) fn decimated(report: &DecimateReport) -> String {
    if report.fell_back {
        return format!(
            "decimation gave a mesh that would not print, so the full {} triangles were kept",
            report.triangles_before
        );
    }
    if report.dense_deviation_mm > report.tolerance_mm {
        // Said outright, because otherwise the two numbers read as a
        // broken promise: the result is further out than the tolerance,
        // and it is so only where the full mesh already was.
        return format!(
            "{} to {} triangles, within {:.3} mm of the sculpt except where the full mesh \
             is already further (up to {:.3} mm)",
            report.triangles_before,
            report.triangles_after,
            report.tolerance_mm,
            report.dense_deviation_mm
        );
    }
    format!(
        "{} to {} triangles, within {:.3} mm of the sculpt (measured {:.3} mm)",
        report.triangles_before,
        report.triangles_after,
        report.tolerance_mm,
        report.max_deviation_mm
    )
}

/// What an import made of the file.
pub(super) fn imported(report: &VoxeliseReport) -> String {
    let mut out = format!(
        "{} triangles, {:.1} mm across, {} dense + {} uniform bricks",
        report.triangles, report.longest_mm, report.dense_bricks, report.uniform_bricks
    );
    if (report.rescaled_by - 1.0).abs() > 1.0e-6 {
        out.push_str(&format!(", rescaled {:.4}x", report.rescaled_by));
    }
    if report.lost_triangles > 0 {
        let percent = 100.0 * report.lost_triangles as f64 / report.triangles.max(1) as f64;
        out.push_str(&format!(
            ", {percent:.1}% of the surface was thinner than a voxel and was lost"
        ));
    }
    if report.isolated_sign_flips > 0 {
        out.push_str(&format!(", {} isolated sign flips", report.isolated_sign_flips));
    }
    if report.filled_voxels > 0 {
        out.push_str(&format!(", filled a sealed cavity of {} voxels", report.filled_voxels));
    }
    if report.refined_from_mm > 0.0 {
        out.push_str(&format!(
            ", built at {:.3} mm instead of {:.3} to keep walls thinner than a voxel",
            report.voxel_mm, report.refined_from_mm
        ));
    }
    if report.coarsened_from_mm > 0.0 {
        out.push_str(&format!(
            ", voxel coarsened {:.3} -> {:.3} mm to fit",
            report.coarsened_from_mm, report.voxel_mm
        ));
    }
    out
}

/// How much overhangs past `steepest_degrees`, of a mesh in millimetres.
pub(super) fn overhangs(found: &Overhangs, steepest_degrees: f32) -> String {
    if found.area <= 0.0 {
        return format!("nothing overhangs past {steepest_degrees:.0} degrees");
    }
    format!(
        "{:.1} cm² overhangs past {steepest_degrees:.0} degrees, {:.0}% of the surface",
        found.area / 100.0,
        found.share() * 100.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parting_says_its_faces_its_keys_and_what_got_none() {
        use glam::Vec3;
        use hani_core::ClipPlane;
        use hani_core::part::{Island, KeySpec, NoKey};

        let plane = ClipPlane { point: Vec3::ZERO, normal: Vec3::Y };
        let island = |inscribed_mm: f32, keys: usize| Island {
            widest: Vec3::ZERO,
            inscribed_mm,
            area_mm2: 1.0,
            keys,
            refused: (keys == 0).then_some(NoKey::TooNarrow { inscribed_mm }),
        };
        // A real key, and as many of it as a case wants.
        let mut ball = hani_core::Volume::new(0.5);
        ball.seed_sphere(Vec3::ZERO, 10.0);
        let key = ball.part_plan(plane, KeySpec::peg()).keys[0];
        let said = |islands: Vec<Island>, keys: usize| {
            parted(&PartPlan { plane, islands, keys: vec![key; keys] })
        };
        assert_eq!(said(vec![island(9.0, 1)], 1), "1 cut face, 1 key");
        assert_eq!(said(vec![island(9.0, 2), island(9.0, 1)], 3), "2 cut faces, 3 keys");
        assert_eq!(
            said(vec![island(9.0, 1), island(1.5, 0), island(1.2, 0)], 1),
            "3 cut faces, 1 key; 2 too small to key (the narrowest is 2.4 mm across): glue only"
        );
    }

    /// An export says what it wrote, and of a mesh that is not fit to print
    /// which of the ways it is not.
    #[test]
    fn a_mesh_is_said_by_what_is_wrong_with_it() {
        let whole = MeshReport { triangles: 12, vertices: 8, ..MeshReport::default() };
        assert_eq!(mesh(&whole), "12 triangles, 8 vertices, watertight");
        let meets_itself = MeshReport { non_manifold_edges: 3, ..whole };
        assert_eq!(
            mesh(&meets_itself),
            "12 triangles, 8 vertices, watertight (3 non manifold edges)"
        );
        let wound = MeshReport { inconsistent_edges: 2, ..meets_itself };
        assert_eq!(
            mesh(&wound),
            "12 triangles, 8 vertices, closed but wound inconsistently: 2 edges where \
             neighbouring triangles disagree which side is out"
        );
        let open = MeshReport { boundary_edges: 5, ..wound };
        assert_eq!(mesh(&open), "12 triangles, 8 vertices, NOT watertight: 5 holes");
        assert_eq!(mesh(&MeshReport::default()), "nothing to export");
    }

    /// An export refused names the body it was refused for.
    #[test]
    fn an_export_refused_names_the_body() {
        assert_eq!(
            not_exported(&NotExported::EveryBodyHidden),
            "nothing to export: every body is hidden"
        );
        let empty =
            NotExported::Unprintable { body: "Body 2".into(), report: MeshReport::default() };
        assert_eq!(not_exported(&empty), "Body 2: nothing to export");
    }

    /// A decimation says how near the sculpt it kept, where it could not
    /// keep nearer than the full mesh was, and that it was not used.
    #[test]
    fn a_decimation_says_how_near_it_kept() {
        let near = DecimateReport {
            triangles_before: 900,
            triangles_after: 40,
            tolerance_mm: 0.05,
            max_deviation_mm: 0.041,
            dense_deviation_mm: 0.02,
            ..DecimateReport::default()
        };
        assert_eq!(
            decimated(&near),
            "900 to 40 triangles, within 0.050 mm of the sculpt (measured 0.041 mm)"
        );
        let coarse = DecimateReport { dense_deviation_mm: 0.12, ..near };
        assert_eq!(
            decimated(&coarse),
            "900 to 40 triangles, within 0.050 mm of the sculpt except where the full mesh is \
             already further (up to 0.120 mm)"
        );
        let unused = DecimateReport { fell_back: true, ..coarse };
        assert_eq!(
            decimated(&unused),
            "decimation gave a mesh that would not print, so the full 900 triangles were kept"
        );
    }

    /// An import says what it made, and then only what it had to do to the
    /// file on the way.
    #[test]
    fn an_import_says_what_it_did_to_the_file() {
        let plain = VoxeliseReport {
            triangles: 200,
            dense_bricks: 30,
            uniform_bricks: 4,
            rescaled_by: 1.0,
            longest_mm: 60.0,
            voxel_mm: 0.4,
            ..VoxeliseReport::default()
        };
        let said = "200 triangles, 60.0 mm across, 30 dense + 4 uniform bricks";
        assert_eq!(imported(&plain), said);
        // Each by itself, so that no clause is said for another's reason.
        let each = [
            (VoxeliseReport { rescaled_by: 25.4, ..plain }, ", rescaled 25.4000x"),
            (
                VoxeliseReport { lost_triangles: 3, ..plain },
                ", 1.5% of the surface was thinner than a voxel and was lost",
            ),
            (VoxeliseReport { isolated_sign_flips: 7, ..plain }, ", 7 isolated sign flips"),
            (
                VoxeliseReport { filled_voxels: 11, ..plain },
                ", filled a sealed cavity of 11 voxels",
            ),
            (
                VoxeliseReport { refined_from_mm: 0.5, ..plain },
                ", built at 0.400 mm instead of 0.500 to keep walls thinner than a voxel",
            ),
            (
                VoxeliseReport { coarsened_from_mm: 0.2, ..plain },
                ", voxel coarsened 0.200 -> 0.400 mm to fit",
            ),
        ];
        for (report, clause) in &each {
            assert_eq!(imported(report), format!("{said}{clause}"));
        }
        // And all of them together, in that order.
        let all = VoxeliseReport {
            rescaled_by: 25.4,
            lost_triangles: 3,
            isolated_sign_flips: 7,
            filled_voxels: 11,
            refined_from_mm: 0.5,
            coarsened_from_mm: 0.2,
            ..plain
        };
        assert_eq!(imported(&all), format!("{said}{}", each.map(|(_, clause)| clause).concat()));
    }

    /// The overhangs are said in the units a person thinks of a print in,
    /// and it is said when there are none.
    #[test]
    fn the_overhangs_say_how_much_or_that_there_are_none() {
        let some = Overhangs { area: 1234.0, total: 12340.0 };
        assert_eq!(
            overhangs(&some, 45.0),
            "12.3 cm² overhangs past 45 degrees, 10% of the surface"
        );
        assert_eq!(overhangs(&Overhangs::default(), 60.0), "nothing overhangs past 60 degrees");
    }
}
