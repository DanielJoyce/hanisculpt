// SPDX-License-Identifier: AGPL-3.0-only

//! What the status line says when a mesh is not imported.
//!
//! The engine refuses a file with an [`ImportError`] and has no words for it
//! (`docs/guidelines/core.md`); these are the words, one arm a refusal, so a
//! new refusal does not compile until it has some. As `refused_project.rs`
//! is for a project (issue 463).

use hani_core::import::{
    Extension, ImportError, MAX_INPUT_BYTES, ObjFault, Place, StlFault, ThreeMfFault, ZipFault,
};

const MIB: f64 = 1024.0 * 1024.0;
const GIB: f64 = 1024.0 * MIB;

/// The words for a mesh refused, after `could not import: `.
pub(crate) fn words(error: &ImportError) -> String {
    match error {
        ImportError::Io(error) => error.to_string(),
        ImportError::CadTree => "a .sindri file holds a CAD feature tree, not a mesh: export STL \
                                 from SindriCAD and import that"
            .into(),
        ImportError::NoReader { extension } => {
            format!("there is no reader for a .{extension} file")
        }
        ImportError::TooLarge { bytes } => format!(
            "it is {:.1} GB, over the {:.0} MB import limit",
            *bytes as f64 / GIB,
            MAX_INPUT_BYTES as f64 / MIB,
        ),
        ImportError::Stl(fault) => stl(fault),
        ImportError::Obj(fault) => obj(fault),
        ImportError::ThreeMf(fault) => threemf(fault),
        ImportError::Zip(fault) => zip(fault),
        ImportError::NotANumber(place) => {
            let place = match place {
                Place::Line(line) => format!("line {line}"),
                Place::Triangle(index) => format!("triangle {index}"),
                Place::Vertex(index) => format!("vertex {index}"),
            };
            format!("{place} has a coordinate that is not a number")
        }
        ImportError::Empty => "there are no triangles in it".into(),
        ImportError::VoxelSize => "the voxel size is not a positive number".into(),
        ImportError::NoSize => "the mesh has no size in any direction".into(),
        ImportError::NotEnclosed => {
            "there is no enclosed volume in it, only an open surface".into()
        }
        ImportError::TooThin => "it is too thin at this size: nothing would be left of it".into(),
        ImportError::TooFine { extent, voxel_mm, bytes, workable_mm } => format!(
            "it is {:.0} x {:.0} x {:.0} mm, which at {voxel_mm:.3} mm would need about {:.1} GB: \
             resample to {workable_mm:.3} mm or coarser first",
            extent.x,
            extent.y,
            extent.z,
            bytes / GIB,
        ),
    }
}

fn stl(fault: &StlFault) -> String {
    match fault {
        StlFault::HeaderCutShort => "the STL header is truncated".into(),
        StlFault::NeitherKind => {
            "it is neither a binary STL of the declared size nor valid text".into()
        }
        StlFault::BadVertex { line } => format!("line {line}: bad vertex"),
        StlFault::EndsInATriangle { corners } => {
            format!("it ends part way through a triangle, with {corners} of 3 corners")
        }
    }
}

fn obj(fault: &ObjFault) -> String {
    match fault {
        ObjFault::NotText => "an OBJ file must be text, and this is not".into(),
        ObjFault::BadVertex { line } => format!("line {line}: bad vertex"),
        ObjFault::NotAFaceIndex { line, word } => {
            format!("line {line}: `{word}` is not a face index")
        }
        ObjFault::TooFewCorners { line, corners } => {
            format!("line {line}: a face needs at least three corners, this one has {corners}")
        }
        ObjFault::IndexZero { line } => format!("line {line}: index 0 is not valid in OBJ"),
        ObjFault::IndexOutside { line, index, vertices } => {
            format!("line {line}: index {index} is outside the {vertices} vertices declared so far")
        }
    }
}

fn threemf(fault: &ThreeMfFault) -> String {
    match fault {
        ThreeMfFault::NoRelationships => {
            "it is a ZIP but has no `_rels/.rels`, so it is not an OPC package".into()
        }
        ThreeMfFault::RelationshipsNotText => "its relationships part is not valid UTF-8".into(),
        ThreeMfFault::RelationshipsNotXml(error) => {
            format!("its relationships part is not valid XML: {error}")
        }
        ThreeMfFault::NoModel => {
            "it has no 3D model relationship, so there is nothing in it to import".into()
        }
        ThreeMfFault::RelationshipWithoutTarget => "its model relationship has no target".into(),
        ThreeMfFault::TooManyParts { limit } => {
            format!("it is split across more than {limit} model parts")
        }
        ThreeMfFault::NoSuchPart { name } => {
            format!("it points at model part `{name}`, which is not in the package")
        }
        ThreeMfFault::PartNotText { name } => {
            format!("its model part `{name}` is not valid UTF-8")
        }
        ThreeMfFault::ModelNotXml(error) => format!("its model part is not valid XML: {error}"),
        ThreeMfFault::NotAModel { found } => {
            format!("its model part starts with `<{found}>` rather than `<model>`")
        }
        ThreeMfFault::Requires(extension) => {
            let what = match extension {
                Extension::BeamLattice => {
                    "the beam lattice extension, whose geometry is a strut graph rather than the \
                     mesh"
                }
                Extension::Slice => {
                    "the slice extension, whose geometry is stacked contours rather than the mesh"
                }
            };
            format!(
                "it requires {what}: importing it would produce a different solid than the file \
                 describes"
            )
        }
        ThreeMfFault::UnknownUnit { unit } => {
            format!("it is measured in `{unit}`, which is not one of the units 3MF defines")
        }
        ThreeMfFault::UnitsDisagree { part, root } => {
            format!("its model parts disagree about units, `{part}` against the root's `{root}`")
        }
        ThreeMfFault::NoResources => "its model part has no resources section".into(),
        ThreeMfFault::NothingToBuild => {
            "its build section is empty, so the file describes nothing to print".into()
        }
        ThreeMfFault::ObjectWithoutId => "an object in it has no id".into(),
        ThreeMfFault::ItemWithoutObject => "a build item in it names no object".into(),
        ThreeMfFault::ComponentWithoutObject => "a component in it names no object".into(),
        ThreeMfFault::NoSuchObject { object } => {
            format!("it references object {object}, which it does not contain")
        }
        ThreeMfFault::ContainsItself { object } => {
            format!("object {object} in it contains itself, so it cannot be flattened")
        }
        ThreeMfFault::TooDeep { limit } => format!("its components nest more than {limit} deep"),
        ThreeMfFault::TransformTooShort => {
            "a transform in it has fewer than the twelve numbers 3MF transforms have".into()
        }
        ThreeMfFault::TransformTooLong => {
            "a transform in it has more than the twelve numbers 3MF transforms have".into()
        }
        ThreeMfFault::TransformNotANumber { word } => {
            format!("`{word}` in a transform is not a usable number")
        }
        ThreeMfFault::BadCoordinate { vertex, axis } => {
            format!("vertex {vertex} in it has no usable {axis}")
        }
        ThreeMfFault::BadCorner { corner } => format!("a triangle in it has no usable {corner}"),
        ThreeMfFault::NoSuchVertex { index, vertices } => {
            format!("a triangle in it uses vertex {index} of an object with {vertices} vertices")
        }
    }
}

fn zip(fault: &ZipFault) -> String {
    match fault {
        ZipFault::TooShort => "it is too short to be a ZIP container, so it is not a 3MF".into(),
        ZipFault::NoDirectory => {
            "it has no ZIP directory at the end, so it is not a 3MF package".into()
        }
        ZipFault::Truncated => "the ZIP container inside it is truncated".into(),
        ZipFault::NoZip64Locator => "it claims to be ZIP64 but has no ZIP64 locator".into(),
        ZipFault::NoZip64Directory => {
            "its ZIP64 locator does not point at a ZIP64 directory".into()
        }
        ZipFault::FewerEntries => "its ZIP directory has fewer entries than it says".into(),
        ZipFault::UnpacksToTooMuch { bytes, limit } => format!(
            "it declares that it unpacks to {:.1} GB, over the {:.0} GB limit: either it is \
             corrupt or it is built to exhaust memory",
            *bytes as f64 / GIB,
            *limit as f64 / GIB,
        ),
        ZipFault::NoFileHeader { name } => {
            format!("the entry for `{name}` does not point at a file header")
        }
        ZipFault::SizesDisagree { name } => {
            format!("`{name}` is stored but its two sizes disagree")
        }
        ZipFault::Method { name, method } => format!(
            "`{name}` inside it is compressed with method {method}, and only stored and deflate \
             are read"
        ),
        ZipFault::Checksum { name } => {
            format!("`{name}` inside it is corrupt: its checksum does not match")
        }
        ZipFault::InflatesPastItsSize { name } => format!(
            "`{name}` inside it inflates to more than it declares, which is how a zip bomb hides"
        ),
        ZipFault::NotDeflate { name } => {
            format!("`{name}` inside it is not valid deflate data")
        }
        ZipFault::CutShort { name, declared, inflated } => format!(
            "`{name}` inside it is truncated: it declares {declared} bytes and inflates to \
             {inflated}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every refusal, as a person reads it after `could not import: `.
    #[test]
    fn a_mesh_refused_says_why() {
        let name = || "3D/a.model".to_string();
        let not_xml = || roxmltree::Document::parse("<a>").unwrap_err();
        let said: Vec<(ImportError, String)> = vec![
            (std::io::Error::other("the disk is gone").into(), "the disk is gone".into()),
            (ImportError::CadTree, "a .sindri file holds a CAD feature tree, not a mesh: export STL from SindriCAD and import that".into()),
            (ImportError::NoReader { extension: "step".into() }, "there is no reader for a .step file".into()),
            (ImportError::TooLarge { bytes: 3 << 29 }, "it is 1.5 GB, over the 512 MB import limit".into()),
            (ImportError::NotANumber(Place::Line(4)), "line 4 has a coordinate that is not a number".into()),
            (ImportError::NotANumber(Place::Triangle(4)), "triangle 4 has a coordinate that is not a number".into()),
            (ImportError::NotANumber(Place::Vertex(4)), "vertex 4 has a coordinate that is not a number".into()),
            (ImportError::Empty, "there are no triangles in it".into()),
            (ImportError::VoxelSize, "the voxel size is not a positive number".into()),
            (ImportError::NoSize, "the mesh has no size in any direction".into()),
            (ImportError::NotEnclosed, "there is no enclosed volume in it, only an open surface".into()),
            (ImportError::TooThin, "it is too thin at this size: nothing would be left of it".into()),
            (ImportError::TooFine { extent: glam::Vec3::new(10.0, 20.0, 30.0), voxel_mm: 0.05, bytes: 2.5 * GIB, workable_mm: 0.125 }, "it is 10 x 20 x 30 mm, which at 0.050 mm would need about 2.5 GB: resample to 0.125 mm or coarser first".into()),
            (StlFault::HeaderCutShort.into(), "the STL header is truncated".into()),
            (StlFault::NeitherKind.into(), "it is neither a binary STL of the declared size nor valid text".into()),
            (StlFault::BadVertex { line: 7 }.into(), "line 7: bad vertex".into()),
            (StlFault::EndsInATriangle { corners: 2 }.into(), "it ends part way through a triangle, with 2 of 3 corners".into()),
            (ObjFault::NotText.into(), "an OBJ file must be text, and this is not".into()),
            (ObjFault::BadVertex { line: 7 }.into(), "line 7: bad vertex".into()),
            (ObjFault::NotAFaceIndex { line: 7, word: "x/1".into() }.into(), "line 7: `x/1` is not a face index".into()),
            (ObjFault::TooFewCorners { line: 7, corners: 2 }.into(), "line 7: a face needs at least three corners, this one has 2".into()),
            (ObjFault::IndexZero { line: 7 }.into(), "line 7: index 0 is not valid in OBJ".into()),
            (ObjFault::IndexOutside { line: 7, index: -9, vertices: 3 }.into(), "line 7: index -9 is outside the 3 vertices declared so far".into()),
            (ThreeMfFault::NoRelationships.into(), "it is a ZIP but has no `_rels/.rels`, so it is not an OPC package".into()),
            (ThreeMfFault::RelationshipsNotText.into(), "its relationships part is not valid UTF-8".into()),
            (ThreeMfFault::RelationshipsNotXml(not_xml()).into(), format!("its relationships part is not valid XML: {}", not_xml())),
            (ThreeMfFault::NoModel.into(), "it has no 3D model relationship, so there is nothing in it to import".into()),
            (ThreeMfFault::RelationshipWithoutTarget.into(), "its model relationship has no target".into()),
            (ThreeMfFault::TooManyParts { limit: 256 }.into(), "it is split across more than 256 model parts".into()),
            (ThreeMfFault::NoSuchPart { name: name() }.into(), "it points at model part `3D/a.model`, which is not in the package".into()),
            (ThreeMfFault::PartNotText { name: name() }.into(), "its model part `3D/a.model` is not valid UTF-8".into()),
            (ThreeMfFault::ModelNotXml(not_xml()).into(), format!("its model part is not valid XML: {}", not_xml())),
            (ThreeMfFault::NotAModel { found: "svg".into() }.into(), "its model part starts with `<svg>` rather than `<model>`".into()),
            (ThreeMfFault::Requires(Extension::BeamLattice).into(), "it requires the beam lattice extension, whose geometry is a strut graph rather than the mesh: importing it would produce a different solid than the file describes".into()),
            (ThreeMfFault::Requires(Extension::Slice).into(), "it requires the slice extension, whose geometry is stacked contours rather than the mesh: importing it would produce a different solid than the file describes".into()),
            (ThreeMfFault::UnknownUnit { unit: "ell".into() }.into(), "it is measured in `ell`, which is not one of the units 3MF defines".into()),
            (ThreeMfFault::UnitsDisagree { part: "inch".into(), root: "foot".into() }.into(), "its model parts disagree about units, `inch` against the root's `foot`".into()),
            (ThreeMfFault::NoResources.into(), "its model part has no resources section".into()),
            (ThreeMfFault::NothingToBuild.into(), "its build section is empty, so the file describes nothing to print".into()),
            (ThreeMfFault::ObjectWithoutId.into(), "an object in it has no id".into()),
            (ThreeMfFault::ItemWithoutObject.into(), "a build item in it names no object".into()),
            (ThreeMfFault::ComponentWithoutObject.into(), "a component in it names no object".into()),
            (ThreeMfFault::NoSuchObject { object: "5".into() }.into(), "it references object 5, which it does not contain".into()),
            (ThreeMfFault::ContainsItself { object: "5".into() }.into(), "object 5 in it contains itself, so it cannot be flattened".into()),
            (ThreeMfFault::TooDeep { limit: 64 }.into(), "its components nest more than 64 deep".into()),
            (ThreeMfFault::TransformTooShort.into(), "a transform in it has fewer than the twelve numbers 3MF transforms have".into()),
            (ThreeMfFault::TransformTooLong.into(), "a transform in it has more than the twelve numbers 3MF transforms have".into()),
            (ThreeMfFault::TransformNotANumber { word: "nope".into() }.into(), "`nope` in a transform is not a usable number".into()),
            (ThreeMfFault::BadCoordinate { vertex: 6, axis: "y" }.into(), "vertex 6 in it has no usable y".into()),
            (ThreeMfFault::BadCorner { corner: "v2" }.into(), "a triangle in it has no usable v2".into()),
            (ThreeMfFault::NoSuchVertex { index: 9, vertices: 3 }.into(), "a triangle in it uses vertex 9 of an object with 3 vertices".into()),
            (ZipFault::TooShort.into(), "it is too short to be a ZIP container, so it is not a 3MF".into()),
            (ZipFault::NoDirectory.into(), "it has no ZIP directory at the end, so it is not a 3MF package".into()),
            (ZipFault::Truncated.into(), "the ZIP container inside it is truncated".into()),
            (ZipFault::NoZip64Locator.into(), "it claims to be ZIP64 but has no ZIP64 locator".into()),
            (ZipFault::NoZip64Directory.into(), "its ZIP64 locator does not point at a ZIP64 directory".into()),
            (ZipFault::FewerEntries.into(), "its ZIP directory has fewer entries than it says".into()),
            (ZipFault::UnpacksToTooMuch { bytes: 3 << 30, limit: 2 << 30 }.into(), "it declares that it unpacks to 3.0 GB, over the 2 GB limit: either it is corrupt or it is built to exhaust memory".into()),
            (ZipFault::NoFileHeader { name: name() }.into(), "the entry for `3D/a.model` does not point at a file header".into()),
            (ZipFault::SizesDisagree { name: name() }.into(), "`3D/a.model` is stored but its two sizes disagree".into()),
            (ZipFault::Method { name: name(), method: 14 }.into(), "`3D/a.model` inside it is compressed with method 14, and only stored and deflate are read".into()),
            (ZipFault::Checksum { name: name() }.into(), "`3D/a.model` inside it is corrupt: its checksum does not match".into()),
            (ZipFault::InflatesPastItsSize { name: name() }.into(), "`3D/a.model` inside it inflates to more than it declares, which is how a zip bomb hides".into()),
            (ZipFault::NotDeflate { name: name() }.into(), "`3D/a.model` inside it is not valid deflate data".into()),
            (ZipFault::CutShort { name: name(), declared: 90, inflated: 40 }.into(), "`3D/a.model` inside it is truncated: it declares 90 bytes and inflates to 40".into()),
        ];
        for (error, wanted) in said {
            assert_eq!(words(&error), wanted, "{error:?}");
        }
    }
}
