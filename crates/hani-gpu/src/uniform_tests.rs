// SPDX-License-Identifier: AGPL-3.0-only

//! What the renderer writes into a shader's uniform block is what the shader
//! reads out of it (issue 487).
//!
//! The two sides are declared apart, one in Rust and one in WGSL, and nothing
//! joins them but their bytes. Two members swapped on one side, or one read
//! as another type of the same size, passes every check of a size, draws,
//! and draws wrongly. So each block is taken from naga, member by member, and
//! held to the struct that fills it by name, offset, size and type.
//!
//! **A shader's block is a line of [`BLOCKS`].** A shader with a block and
//! no line there fails the test, which reads the folder and not a list. A
//! struct in it needs a [`told_as!`], which does not compile while a field of
//! the struct is missing from it.

use std::fmt;
use std::mem::{offset_of, size_of};
use std::path::Path;

use crate::overlay::OverlayUniforms;
use crate::{LightBlock, Uniforms};

/// A shader, the variable its uniform block is bound to, and the struct the
/// renderer fills it from.
type Line = (&'static str, &'static str, fn() -> Block);

/// Every uniform block of `src/shaders`.
const BLOCKS: [Line; 3] = [
    ("sculpt.wgsl", "uniforms", Block::of::<Uniforms>),
    ("overlay.wgsl", "uniforms", Block::of::<OverlayUniforms>),
    ("reference.wgsl", "uniforms", Block::of::<OverlayUniforms>),
];

told_as!(Uniforms {
    view_projection as matrix,
    view as matrix,
    srgb_target,
    mask_inverted,
    mask_tint,
    paint_shown,
    cavity,
    ghost_plane,
    ghost_keep,
    ghost,
    sparkle,
    lights,
});

told_as!(LightBlock {
    direction,
    colour,
    wrap,
    falloff,
    sky,
    ground,
    key,
    shade,
    f0,
    rim,
    through,
    paint,
    matcap,
});

told_as!(OverlayUniforms { view_projection as matrix, srgb_target, _pad0, _pad1, _pad2 });

/// One member of a block. Of a struct inside it each member is one, by a
/// name like `lights.sky` and an offset from the start of the whole, and
/// then the struct is: so what is said to differ is the member, and not the
/// size it gives the struct.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Member {
    name: String,
    offset: usize,
    size: usize,
    /// In WGSL's words, with an array's stride.
    kind: String,
}

impl fmt::Display for Member {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { name, offset, size, kind } = self;
        write!(f, "`{name}` ({kind}, {size} bytes at {offset})")
    }
}

/// A block as one of the two sides has it, its members by their offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Block {
    /// What the whole is: a struct, or a vector or an array that is bound
    /// with no struct round it, which has no members to tell it by.
    kind: String,
    size: usize,
    members: Vec<Member>,
}

impl Block {
    /// As Rust lays `T` out.
    fn of<T: Told>() -> Self {
        Self { kind: T::kind(), size: size_of::<T>(), members: T::members() }
    }

    /// Where the shader, `self`, disagrees with the struct that fills it:
    /// the first member that is not the same on both sides, as each has it.
    fn disagrees_with(&self, written: &Self) -> Option<String> {
        for at in 0..self.members.len().max(written.members.len()) {
            match (self.members.get(at), written.members.get(at)) {
                (reads, writes) if reads == writes => {}
                (Some(reads), Some(writes)) => {
                    return Some(format!("the shader reads {reads}, and Rust writes {writes}"));
                }
                (Some(reads), None) => {
                    return Some(format!("the shader reads {reads}, which Rust does not write"));
                }
                (None, writes) => {
                    let writes = writes.expect("one side has a member here");
                    return Some(format!("Rust writes {writes}, which the shader does not read"));
                }
            }
        }
        let whole = |block: &Self| format!("{}, {} bytes", block.kind, block.size);
        ((&self.kind, self.size) != (&written.kind, written.size)).then(|| {
            format!("the shader's block is {}, and Rust's {}", whole(self), whole(written))
        })
    }
}

/// A Rust type that a uniform block may hold, and what it is in WGSL.
trait Told {
    fn kind() -> String;

    /// A struct's own members, from its start, as they lie.
    fn members() -> Vec<Member> {
        Vec::new()
    }
}

impl Told for u32 {
    fn kind() -> String {
        "u32".into()
    }
}

impl Told for f32 {
    fn kind() -> String {
        "f32".into()
    }
}

impl Told for [f32; 4] {
    fn kind() -> String {
        "vec4<f32>".into()
    }
}

impl Told for [u32; 4] {
    fn kind() -> String {
        "vec4<u32>".into()
    }
}

/// An array of vectors, or a matrix by its columns, which is the same in
/// Rust: a field that is a matrix says `as matrix` in its [`told_as!`].
impl<const N: usize> Told for [[f32; 4]; N] {
    fn kind() -> String {
        array(&<[f32; 4]>::kind(), N, size_of::<[f32; 4]>())
    }
}

/// An array as both sides write it.
fn array(of: &str, count: usize, stride: usize) -> String {
    format!("array<{of}, {count}> every {stride} bytes")
}

/// The type of a field that is `as matrix`: its columns, read as one. Of a
/// field that is no longer four columns of four, what it is.
fn matrix(kind: String) -> String {
    if kind == <[[f32; 4]; 4]>::kind() { "mat4x4<f32>".into() } else { kind }
}

/// The member `name` at `offset` that `field` takes out of `S`, after what
/// is inside it. `field` is there for its type, which is the struct's own and
/// not one written a second time.
fn member<S, T: Told>(
    name: &str,
    offset: usize,
    _field: fn(&S) -> &T,
    kind: fn(String) -> String,
) -> Vec<Member> {
    let whole = Member { name: name.into(), offset, size: size_of::<T>(), kind: kind(T::kind()) };
    let inside = T::members().into_iter().map(|inner| Member {
        name: format!("{name}.{}", inner.name),
        offset: offset + inner.offset,
        ..inner
    });
    inside.chain([whole]).collect()
}

/// Says what a struct's fields are to a shader. Every field is named, or it
/// does not compile, saying which is missing; the order is no matter. `Pod`
/// refuses a struct with padding of its own, so nothing lies between them.
macro_rules! told_as {
    (@kind) => { std::convert::identity };
    (@kind matrix) => { matrix };
    ($of:ident { $($field:ident $(as $kind:ident)?),+ $(,)? }) => {
        impl Told for $of {
            fn kind() -> String {
                "a struct".into()
            }

            fn members() -> Vec<Member> {
                fn pod<T: bytemuck::Pod>() {}
                pod::<Self>();
                let _every_field = |whole: Self| { let Self { $($field: _),+ } = whole; };
                let mut fields = [$((offset_of!(Self, $field), member(
                    stringify!($field),
                    offset_of!(Self, $field),
                    |whole: &Self| &whole.$field,
                    told_as!(@kind $($kind)?),
                ))),+];
                // As they lie, not as they are listed: two fields that
                // change places in the struct change places here.
                fields.sort_by_key(|(offset, _)| *offset);
                fields.into_iter().flat_map(|(_, members)| members).collect()
            }
        }
    };
}
use told_as;

/// What a shader declares, without its functions. A member that is another
/// type than its use wants stops naga where it is used, in words about an
/// expression; without the uses, what speaks is the comparison.
fn declarations(source: &str) -> String {
    assert!(!source.contains("/*"), "a shader's comments are `//`: a brace in another is counted");
    let mut kept = String::new();
    let (mut item, mut depth) = (String::new(), 0);
    for line in source.lines() {
        let code = line.split_once("//").map_or(line, |(code, _)| code);
        for letter in code.chars().chain(['\n']) {
            item.push(letter);
            match letter {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth == 0 && matches!(letter, '}' | ';') {
                let item = std::mem::take(&mut item);
                if !item.split_whitespace().any(|word| word == "fn") {
                    kept.push_str(&item);
                }
            }
        }
    }
    kept
}

/// Every uniform block of a shader, by the variable bound to it, as naga
/// lays it out.
fn blocks_of(shader: &str, source: &str) -> Vec<(String, Block)> {
    let source = declarations(source);
    let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|why| {
        panic!("{shader} does not parse: {}", why.emit_to_string_with_path(&source, shader))
    });
    let blocks = module
        .global_variables
        .iter()
        .filter(|(_, variable)| variable.space == naga::AddressSpace::Uniform);
    blocks
        .map(|(_, variable)| {
            let mut members = Vec::new();
            read_members(&module, variable.ty, "", 0, &mut members);
            let size = module.types[variable.ty].inner.size(module.to_ctx()) as usize;
            let kind = kind_of(&module, variable.ty);
            (variable.name.clone().unwrap_or_default(), Block { kind, size, members })
        })
        .collect()
}

/// The members of the struct `ty`, and of those in it, onto `members`.
fn read_members(
    module: &naga::Module,
    ty: naga::Handle<naga::Type>,
    within: &str,
    start: usize,
    members: &mut Vec<Member>,
) {
    let naga::TypeInner::Struct { members: own, .. } = &module.types[ty].inner else {
        return;
    };
    for member in own {
        let name = format!("{within}{}", member.name.as_deref().unwrap_or("?"));
        let offset = start + member.offset as usize;
        let size = module.types[member.ty].inner.size(module.to_ctx()) as usize;
        read_members(module, member.ty, &format!("{name}."), offset, members);
        members.push(Member { name, offset, size, kind: kind_of(module, member.ty) });
    }
}

/// A shader's type in WGSL's words, with an array's stride. One that no
/// struct here is told as comes out as naga has it, and so equals none.
fn kind_of(module: &naga::Module, ty: naga::Handle<naga::Type>) -> String {
    use naga::{ArraySize, ScalarKind, TypeInner};
    let scalar = |scalar: naga::Scalar| match (scalar.kind, scalar.width) {
        (ScalarKind::Float, 4) => "f32".to_string(),
        (ScalarKind::Uint, 4) => "u32".to_string(),
        (ScalarKind::Sint, 4) => "i32".to_string(),
        _ => format!("{scalar:?}"),
    };
    match &module.types[ty].inner {
        TypeInner::Scalar(of) => scalar(*of),
        TypeInner::Vector { size, scalar: of } => format!("vec{}<{}>", *size as u8, scalar(*of)),
        TypeInner::Matrix { columns, rows, scalar: of } => {
            format!("mat{}x{}<{}>", *columns as u8, *rows as u8, scalar(*of))
        }
        TypeInner::Array { base, size: ArraySize::Constant(count), stride } => {
            array(&kind_of(module, *base), count.get() as usize, *stride as usize)
        }
        TypeInner::Struct { .. } => "a struct".into(),
        other => format!("{other:?}"),
    }
}

/// What is wrong between the shaders of a folder, by name and source, and
/// the structs that fill their blocks.
fn faults(shaders: &[(String, String)], told: &[Line]) -> Vec<String> {
    let mut faults = Vec::new();
    let mut met = Vec::new();
    for (shader, source) in shaders {
        for (variable, read) in blocks_of(shader, source) {
            let line = told.iter().find(|(file, name, _)| file == shader && *name == variable);
            let Some((.., written)) = line else {
                faults.push(format!(
                    "{shader}: nothing holds its uniform block `{variable}` to the struct that \
                     fills it: give it a line in BLOCKS (uniform_tests.rs)"
                ));
                continue;
            };
            met.push((shader.as_str(), variable.clone()));
            if let Some(why) = read.disagrees_with(&written()) {
                faults.push(format!("{shader}, `{variable}`: {why}"));
            }
        }
    }
    for (shader, variable, _) in told {
        if !met.contains(&(*shader, variable.to_string())) {
            faults.push(format!("{shader}: BLOCKS has a uniform block `{variable}` it has not"));
        }
    }
    faults
}

/// Every shader of the renderer, read from its folder.
fn shaders() -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shaders");
    let entries = std::fs::read_dir(&folder).expect("the shaders' folder is read");
    let paths = entries.map(|entry| entry.expect("an entry of the shaders' folder").path());
    let mut shaders: Vec<_> = paths
        .filter(|path| path.extension().is_some_and(|end| end == "wgsl"))
        .map(|path| {
            let name = path.file_name().expect("a file has a name").to_string_lossy().into_owned();
            // As it is compiled, with the constants put before it.
            let source = if name == "sculpt.wgsl" {
                crate::shaders::sculpt()
            } else {
                std::fs::read_to_string(&path).expect("a shader is read")
            };
            (name, source)
        })
        .collect();
    shaders.sort();
    shaders
}

/// The rule, for every shader there is.
#[test]
fn every_uniform_block_is_the_struct_that_fills_it() {
    let faults = faults(&shaders(), &BLOCKS);
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A struct as the fixtures below have it, with one of each kind of member.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Small {
    turn: [[f32; 4]; 4],
    rows: [[f32; 4]; 4],
    count: u32,
    share: f32,
    spare0: u32,
    spare1: u32,
    inner: Inner,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Inner {
    near: [f32; 4],
    far: [f32; 4],
}

told_as!(Small { turn as matrix, rows, count, share, spare0, spare1, inner });
told_as!(Inner { near, far });

const SMALL: &str = "
struct Inner { near: vec4<f32>, far: vec4<f32>, }
struct Small {
    turn: mat4x4<f32>,
    rows: array<vec4<f32>, 4>,
    count: u32, // { a brace in a comment
    share: f32,
    spare0: u32,
    spare1: u32,
    inner: Inner,
}
@group(0) @binding(0) var<uniform> small: Small;
@fragment
fn fragment_main() -> @location(0) vec4<f32> {
    return small.inner.near * small.share;
}
";

/// What is said of [`SMALL`] with `from` written as `to`.
fn said_of(from: &str, to: &str) -> String {
    assert_eq!(SMALL.matches(from).count(), 1, "`{from}` is not once in the fixture");
    let shaders = [("small.wgsl".to_string(), SMALL.replace(from, to))];
    faults(&shaders, &[("small.wgsl", "small", Block::of::<Small>)]).join("\n")
}

/// Each way the two sides can part is said, by the member's name, and by the
/// comparison: in some the function no longer type-checks as well.
#[test]
fn a_block_that_is_not_the_struct_is_said_by_its_member() {
    assert_eq!(said_of("share: f32", "share: f32"), "");
    for (what, from, to, says) in [
        (
            "two members of one type swapped, inside a struct",
            "near: vec4<f32>, far: vec4<f32>",
            "far: vec4<f32>, near: vec4<f32>",
            "the shader reads `inner.far` (vec4<f32>, 16 bytes at 144), and Rust writes \
             `inner.near` (vec4<f32>, 16 bytes at 144)",
        ),
        (
            "a scalar of the same size",
            "share: f32",
            "share: u32",
            "the shader reads `share` (u32, 4 bytes at 132), and Rust writes `share` (f32,",
        ),
        (
            "a vector of the same size",
            "near: vec4<f32>",
            "near: vec4<i32>",
            "the shader reads `inner.near` (vec4<i32>, 16 bytes at 144), and Rust writes",
        ),
        (
            "a matrix of other rows, in the same 64 bytes",
            "turn: mat4x4<f32>",
            "turn: mat4x3<f32>",
            "the shader reads `turn` (mat4x3<f32>, 64 bytes at 0), and Rust writes `turn` (mat4x4",
        ),
        (
            "an array for a matrix",
            "turn: mat4x4<f32>",
            "turn: array<vec4<f32>, 4>",
            "reads `turn` (array<vec4<f32>, 4> every 16 bytes, 64 bytes at 0), and Rust writes \
             `turn` (mat4x4<f32>,",
        ),
        (
            "a matrix for an array",
            "rows: array<vec4<f32>, 4>",
            "rows: mat4x4<f32>",
            "the shader reads `rows` (mat4x4<f32>, 64 bytes at 64), and Rust writes `rows` (array",
        ),
        (
            "an array of another stride, in the same 64 bytes",
            "rows: array<vec4<f32>, 4>",
            "rows: array<mat2x4<f32>, 2>",
            "reads `rows` (array<mat2x4<f32>, 2> every 32 bytes, 64 bytes at 64), and Rust",
        ),
        (
            "an array of elements with a hole in each, in the same stride",
            "rows: array<vec4<f32>, 4>",
            "rows: array<vec3<f32>, 4>",
            "reads `rows` (array<vec3<f32>, 4> every 16 bytes, 64 bytes at 64), and Rust",
        ),
        (
            "a member put on the end",
            "inner: Inner,\n",
            "inner: Inner,\n    more: vec4<f32>,\n",
            "the shader reads `more` (vec4<f32>, 16 bytes at 176), which Rust does not write",
        ),
        (
            "a member put on the end of a struct inside",
            ", far: vec4<f32>",
            ", far: vec4<f32>, more: vec4<f32>",
            "the shader reads `inner.more` (vec4<f32>, 16 bytes at 176), and Rust writes `inner` (",
        ),
        (
            "the last member of a struct inside gone",
            ", far: vec4<f32>",
            "",
            "the shader reads `inner` (a struct, 16 bytes at 144), and Rust writes `inner.far` (vec4",
        ),
        (
            "a member gone, and the hole it leaves padded over",
            "    spare1: u32,\n",
            "",
            "the shader reads `inner.near` (vec4<f32>, 16 bytes at 144), and Rust writes `spare1` (",
        ),
        (
            "a member that takes the hole after it",
            "spare0: u32",
            "@size(8) spare0: u32",
            "the shader reads `spare1` (u32, 4 bytes at 144), and Rust writes `spare1` (u32,",
        ),
        (
            "a block longer than its members",
            "inner: Inner,\n",
            "@size(48) inner: Inner,\n",
            "the shader's block is a struct, 192 bytes, and Rust's a struct, 176 bytes",
        ),
        (
            "a block nothing is told of",
            "var<uniform> small",
            "var<uniform> other",
            "nothing holds its uniform block `other` to the struct that fills it",
        ),
    ] {
        let said = said_of(from, to);
        assert!(said.contains(says), "{what} said {said:?}, without {says:?}");
    }
}

/// A block with no struct round it has no members: it is held by its own
/// type, and not by its size alone.
#[test]
fn a_block_that_is_no_struct_is_held_by_its_type() {
    let said_of = |bound: &str, line: Line| {
        let source = format!(
            "struct One {{ one: vec4<u32>, }}\n@group(0) @binding(0) var<uniform> bare: {bound};\n"
        );
        faults(&[("bare.wgsl".to_string(), source)], &[line]).join("\n")
    };
    let vector: Line = ("bare.wgsl", "bare", Block::of::<[f32; 4]>);
    let two: Line = ("bare.wgsl", "bare", Block::of::<[[f32; 4]; 2]>);
    assert_eq!(said_of("vec4<f32>", vector), "");
    assert_eq!(said_of("array<vec4<f32>, 2>", two), "");
    for (bound, line, reads, writes) in [
        ("vec4<u32>", vector, "vec4<u32>, 16 bytes", "vec4<f32>, 16 bytes"),
        ("vec4<i32>", vector, "vec4<i32>, 16 bytes", "vec4<f32>, 16 bytes"),
        ("mat2x4<f32>", two, "mat2x4<f32>, 32 bytes", "array<vec4<f32>, 2> every 16 bytes"),
        ("array<One, 2>", two, "array<a struct, 2> every 16 bytes", "array<vec4<f32>, 2> every"),
    ] {
        let says = format!("bare.wgsl, `bare`: the shader's block is {reads}");
        let said = said_of(bound, line);
        assert!(said.starts_with(&says), "{bound} said {said:?}");
        assert!(said.contains(&format!("and Rust's {writes}")), "{bound} said {said:?}");
    }
}
