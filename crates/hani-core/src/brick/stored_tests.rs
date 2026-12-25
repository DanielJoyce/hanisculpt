// SPDX-License-Identifier: AGPL-3.0-only

//! What must hold of a brick put away ([`super`]): it comes back to the
//! bit, it takes the bytes it says, and bytes no packer wrote are refused
//! before anything is set aside for them.

use proptest::prelude::*;

use super::super::{BRICK_DIM, INSIDE, OUTSIDE};
use super::*;
use crate::volume::Volume;

/// A refusal of [`read`], told apart.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Refusal {
    Malformed,
    CutShort,
    NotAdmitted,
}

impl From<Malformed> for Refusal {
    fn from(_: Malformed) -> Refusal {
        Refusal::Malformed
    }
}

impl From<std::io::Error> for Refusal {
    fn from(error: std::io::Error) -> Refusal {
        assert_eq!(error.kind(), std::io::ErrorKind::UnexpectedEof);
        Refusal::CutShort
    }
}

/// The brick in `bytes`, and how many of them it left.
fn back<B: Block>(bytes: &[u8]) -> Result<(B, usize), Refusal> {
    back_if(bytes, |_| true)
}

fn back_if<B: Block>(
    bytes: &[u8],
    admitted: impl Fn(&B::Value) -> bool,
) -> Result<(B, usize), Refusal> {
    let kind = Kind::of(bytes[0]).expect("a tag");
    let (mut rest, mut scratch) = (&bytes[1..], Vec::new());
    let admit = |value| if admitted(&value) { Ok(value) } else { Err(Refusal::NotAdmitted) };
    let brick = read(kind, &mut rest, &mut scratch, admit);
    assert!(scratch.capacity() <= whole::<B::Value>(), "more set aside than a block");
    brick.map(|brick| (brick, rest.len()))
}

fn written<T: Packs>(stored: &Stored<T>) -> Vec<u8> {
    let mut out = Vec::new();
    stored.write(&mut out);
    out
}

fn bytes_of<B: Block>(brick: &B) -> Vec<u8> {
    match brick.parts() {
        Parts::Tile(value) => bytemuck::bytes_of(&value).to_vec(),
        Parts::Dense(voxels) => bytemuck::cast_slice(&voxels[..]).to_vec(),
    }
}

/// Put away, brought back, written and read, `brick` is itself to the bit,
/// and costs what was said it would. The form it took comes back.
fn holds<B: Block>(brick: &B) -> Kind {
    let stored = Stored::of(brick);
    let same = |other: &B| {
        assert!(bytes_of(brick) == bytes_of(other), "not the bits that went in");
        assert_eq!(
            matches!(brick.parts(), Parts::Tile(_)),
            matches!(other.parts(), Parts::Tile(_)),
            "a tile and voxels are not told apart"
        );
    };
    same(&stored.brick());
    assert_eq!(Stored::predicted_bytes(brick), stored.heap_bytes());
    let mut bytes = written(&stored);
    let body = if stored.kind() == Kind::Uniform {
        size_of::<B::Value>()
    } else {
        assert!(stored.heap_bytes() <= whole::<B::Value>(), "larger than its voxels");
        stored.heap_bytes()
    };
    assert_eq!(bytes.len(), 1 + body);
    // Something after it, which is the next record's.
    bytes.push(0xAA);
    let (brick, left) = back::<B>(&bytes).expect("a brick just written");
    same(&brick);
    assert_eq!(left, 1, "the reader went on past its brick, or stopped short");
    stored.kind()
}

fn field(of: impl Fn(usize) -> f32) -> Brick {
    let mut brick = Brick::dense_filled(0.0);
    for (at, voxel) in brick.make_dense().iter_mut().enumerate() {
        *voxel = of(at);
    }
    brick
}

/// A voxel's values that a coding could take for one another.
fn awkward() -> impl Strategy<Value = f32> {
    prop_oneof![
        4 => Just(INSIDE),
        4 => Just(OUTSIDE),
        1 => prop::sample::select(vec![0.0, -0.0, f32::NAN, -f32::NAN, f32::INFINITY]),
        1 => any::<u32>().prop_map(f32::from_bits),
        // A neighbour of a constant, by one bit.
        1 => any::<bool>().prop_map(|up| f32::from_bits(OUTSIDE.to_bits() ^ u32::from(up))),
    ]
}

/// A block of stretches of one value, of stretches that change at every
/// voxel, and of lines and layers over again, which is every shape a head
/// can say and every seam between two.
fn any_block() -> impl Strategy<Value = Brick> {
    let stretch = (1usize..3 * BRICK_DIM, awkward(), any::<bool>());
    let copied = (any::<bool>(), 1usize..200);
    prop::collection::vec((stretch, prop::option::of(copied)), 1..120).prop_map(|parts| {
        let mut brick = Brick::dense_filled(OUTSIDE);
        let voxels = brick.make_dense();
        let mut at = 0;
        for ((length, value, changes), copied) in parts.iter().cycle() {
            for step in 0..*length {
                let Some(voxel) = voxels.get_mut(at) else { return brick };
                let bits = value.to_bits() ^ if *changes { step as u32 } else { 0 };
                *voxel = f32::from_bits(bits);
                at += 1;
            }
            if let Some((layer, lines)) = copied {
                let back = if *layer { BRICK_DIM * BRICK_DIM } else { BRICK_DIM };
                at = at.next_multiple_of(BRICK_DIM);
                for _ in 0..lines * BRICK_DIM {
                    if at >= BRICK_VOXELS {
                        return brick;
                    }
                    voxels[at] = if at >= back { voxels[at - back] } else { INSIDE };
                    at += 1;
                }
            }
        }
        brick
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Any block at all comes back to the bit, not-a-numbers and minus
    /// nought among it, and takes the bytes it was said to.
    #[test]
    fn any_block_comes_back_to_the_bit(brick in any_block()) {
        holds(&brick);
    }

    /// The same of a mask's bytes and a paint's colours.
    #[test]
    fn any_mask_and_any_paint_come_back(
        runs in prop::collection::vec((1usize..9000, any::<[u8; 4]>()), 1..40),
        ragged in 0usize..BRICK_VOXELS,
    ) {
        let mut mask = MaskBrick::dense_filled(0);
        let mut paint = PaintBrick::dense_filled([0; 4]);
        let values = runs.iter().cycle().flat_map(|(length, value)| {
            std::iter::repeat_n(*value, *length)
        });
        let voxels = mask.make_dense().iter_mut().zip(paint.make_dense());
        for (at, ((mask, paint), value)) in voxels.zip(values).enumerate() {
            // And a stretch where no two neighbours are alike.
            let step = if at < ragged { at as u8 } else { 0 };
            *mask = value[0] ^ step;
            *paint = value.map(|part| part ^ step);
        }
        holds(&mask);
        holds(&paint);
    }

    /// Bodies as they are made, small and large in the lattice, near its
    /// middle and far from it: every brick to the bit, and none of a ball's
    /// or a box's kept whole.
    #[test]
    fn every_brick_of_a_body_comes_back(
        centre in prop::array::uniform3(-3.0e5f32..3.0e5),
        near in any::<bool>(),
        radius in 3.0f32..40.0,
        boxed in any::<bool>(),
    ) {
        let centre = glam::Vec3::from(centre) * if near { 1.0e-4 } else { 1.0 };
        let mut volume = Volume::new(1.0);
        if boxed {
            let reach = glam::Vec3::splat(radius + OUTSIDE);
            let (low, high) = ((centre - reach).floor(), (centre + reach).ceil());
            volume.edit_voxels(low.as_ivec3(), high.as_ivec3(), |voxel, _, _| {
                let outside = (voxel.as_vec3() - centre).abs() - radius;
                let beyond = outside.max(glam::Vec3::ZERO).length();
                (beyond + outside.max_element().min(0.0)).clamp(INSIDE, OUTSIDE)
            });
        } else {
            volume.seed_sphere(centre, radius);
        }
        prop_assert!(volume.brick_coords().count() > 0);
        for coord in volume.brick_coords() {
            let kind = holds(volume.brick(coord).expect("listed"));
            prop_assert!(kind != Kind::Whole, "{coord:?} was kept whole");
        }
    }

    /// Bytes damaged in any way get an answer: a refusal, or a brick whose
    /// every value was admitted. Never a panic, and never more set aside
    /// than a block ([`back_if`] looks).
    #[test]
    fn damaged_bytes_get_an_answer(
        brick in any_block(),
        damage in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>(), 0u8..4), 1..4),
        in_front in any::<bool>(),
    ) {
        let mut mask = MaskBrick::dense_filled(0);
        for (at, voxel) in mask.make_dense().iter_mut().enumerate() {
            *voxel = (at / 700) as u8;
        }
        let shapes = [written(&Stored::of(&brick)), written(&Stored::of(&mask))];
        for (which, mut bytes) in shapes.into_iter().enumerate() {
            for (at, value, how) in &damage {
                // The heads, where a wrong byte says the most, are in front.
                let reach = if in_front { bytes.len().min(300) } else { bytes.len() };
                let at = 1 + at.index(reach.max(2) - 1);
                match how {
                    0 => bytes[at] = *value,
                    1 => bytes[at] ^= 1 << (value % 8),
                    2 => bytes.insert(at, *value),
                    _ => bytes.truncate(at + 1),
                }
            }
            if which == 0 {
                let fits = |value: &f32| (INSIDE..=OUTSIDE).contains(value);
                if let Ok((read, _)) = back_if::<Brick>(&bytes, fits) {
                    let all = match read.parts() {
                        Parts::Tile(value) => fits(&value),
                        Parts::Dense(voxels) => voxels.iter().all(fits),
                    };
                    prop_assert!(all, "a value that was not admitted");
                }
            } else {
                let _ = back::<MaskBrick>(&bytes);
            }
        }
    }
}

/// The forms, each by a brick that takes it: a tile is free, a shell and
/// flat faces pack, and what packing would make no smaller stays the voxels
/// it is, shared both ways and not copied.
#[test]
fn a_brick_takes_the_smallest_form_and_shares_what_does_not_pack() {
    for value in [INSIDE, OUTSIDE, 0.5, -0.0, f32::NAN] {
        let tile = Brick::Uniform(value);
        assert_eq!(holds(&tile), Kind::Uniform);
        assert_eq!(Stored::of(&tile).heap_bytes(), 0);
        assert_eq!(holds(&field(|_| value)), Kind::Packed);
    }
    let all_different = field(|at| at as f32);
    assert_eq!(holds(&all_different), Kind::Whole);
    let Brick::Dense(voxels) = &all_different else { unreachable!() };
    let stored = Stored::of(&all_different);
    let Stored::Whole(kept) = &stored else { panic!("it was packed") };
    assert!(std::ptr::eq(&voxels[..], &kept[..]), "putting it away copied it");
    let Brick::Dense(again) = stored.brick() else { panic!("a tile came back") };
    assert!(std::ptr::eq(&voxels[..], &again[..]), "bringing it back copied it");
}

/// A box's flat faces, and a flat cut, are one layer over and over: a few
/// hundred bytes and not 131,072.
#[test]
fn flat_faces_pack_to_almost_nothing() {
    let across = |axis: u32| {
        let step = BRICK_DIM.pow(axis);
        field(move |at| ((at / step % BRICK_DIM) as f32 - 15.5).clamp(INSIDE, OUTSIDE))
    };
    for axis in 0..3 {
        assert_eq!(holds(&across(axis)), Kind::Packed);
        let bytes = Stored::of(&across(axis)).heap_bytes();
        assert!(bytes < 1000, "a face across axis {axis} is {bytes} bytes");
    }
}

/// The edge between packed and whole, for each value: the largest that is
/// packed is smaller than the voxels, and one more voxel makes it whole.
#[test]
fn a_block_is_packed_only_while_that_is_smaller() {
    // Distances all different up to a voxel, and outside after it.
    let up_to =
        |near: usize| field(move |at| if at < near { at as f32 / 65536.0 } else { OUTSIDE });
    let most = (0..=BRICK_VOXELS)
        .rev()
        .find(|near| Stored::of(&up_to(*near)).kind() == Kind::Packed)
        .expect("a block of one constant packs");
    assert_eq!(holds(&up_to(most)), Kind::Packed);
    assert_eq!(holds(&up_to(most + 1)), Kind::Whole);
    assert!(Stored::of(&up_to(most)).heap_bytes() + 8 >= whole::<f32>());
    // Runs of a mask: three bytes each, after four.
    let runs = |count: usize| {
        let mut mask = MaskBrick::dense_filled(0);
        for (at, voxel) in mask.make_dense().iter_mut().enumerate() {
            *voxel = (at.min(count - 1) % 2) as u8;
        }
        mask
    };
    let most = (whole::<u8>() - HEADING - 1) / 3;
    assert_eq!(holds(&runs(most)), Kind::Packed);
    assert_eq!(holds(&runs(most + 1)), Kind::Whole);
}

/// A record cut short anywhere is refused as cut short: every form of every
/// grid, at every length.
#[test]
fn a_record_cut_short_anywhere_is_refused() {
    fn each<B: Block>(brick: &B, by: usize) {
        let bytes = written(&Stored::of(brick));
        for length in (1..bytes.len()).step_by(by).chain([bytes.len() - 1]) {
            assert_eq!(back::<B>(&bytes[..length]).err(), Some(Refusal::CutShort), "{length}");
        }
    }
    let mut ball = Volume::new(1.0);
    ball.seed_sphere(glam::Vec3::ZERO, 20.0);
    each(ball.brick(crate::BrickCoord::new(0, 0, 0)).expect("its surface"), 1);
    each(&Brick::Uniform(0.5), 1);
    each(&field(|at| at as f32), 997);
    let mut mask = MaskBrick::dense_filled(3);
    mask.make_dense()[5] = 4;
    each(&mask, 1);
    let mut paint = PaintBrick::dense_filled([3; 4]);
    paint.make_dense()[5] = [4; 4];
    each(&paint, 1);
}

/// A packed block of the field with these heads and distances.
fn lines(heads: &[u8], distances: &[f32]) -> Vec<u8> {
    let mut out = vec![Kind::Packed as u8];
    out.extend((heads.len() as u16).to_le_bytes());
    out.extend((distances.len() as u16).to_le_bytes());
    out.extend(heads);
    distances.iter().for_each(|distance| out.extend(distance.to_le_bytes()));
    out
}

/// A compact head, and then the line over again to the block's end.
fn one_line(head: u16) -> Vec<u8> {
    let [low, high] = head.to_le_bytes();
    let mut heads = vec![2 << 6, low, high];
    heads.extend([63; 15]);
    // 1,023 lines more: 15 groups of 64, and 63.
    heads.push(62);
    heads
}

/// Each way a packed block can lie is refused, beside the one it is a
/// change of, which reads.
#[test]
fn each_way_a_packed_block_can_lie_is_refused() {
    let read = |bytes: &[u8]| back::<Brick>(bytes).map(|_| ());
    let lie = Err(Refusal::Malformed);
    // Outside, a distance at voxel 4, and outside.
    let head = 4 | 1 << 6 | 3 << 12;
    let good = one_line(head);
    assert_eq!(read(&lines(&good, &[1.5])), Ok(()));

    let lied = |what: &str, heads: &[u8], distances: &[f32]| {
        assert_eq!(read(&lines(heads, distances)), lie, "{what}");
    };
    lied("a distance too few", &good, &[]);
    lied("a distance too many", &good, &[1.5, 1.5]);
    lied("a line too few", &good[..good.len() - 1], &[1.5]);
    lied("a line too many", &[&good[..], &[0]].concat(), &[1.5]);
    lied("the line before the first", &[&[0], &good[..]].concat(), &[1.5]);
    let mut early = good.clone();
    early[3] = 1 << 6;
    lied("the layer before the first", &early, &[1.5]);
    lied("a line that ends past its end", &one_line(30 | 3 << 6), &[1.5; 3]);
    lied("a start past the line", &one_line(33), &[]);
    lied("a bit no head has", &one_line(head | 1 << 15), &[1.5]);
    lied("a general head with more in it", &one_line(head | 1 << 14), &[1.5]);
    lied("a head cut short", &good[..2], &[]);
    lied("a group of no kind there is", &[3 << 6], &[]);

    // A general head: distances at voxels 1 and 30, outside at 2 and 3.
    let general = |near: u32, outside: u32| {
        let mut heads = one_line(1 << 14);
        let sets = [near.to_le_bytes(), outside.to_le_bytes()].concat();
        heads.splice(3..3, sets);
        heads
    };
    let good = general(1 << 1 | 1 << 30, 0b1100);
    assert_eq!(read(&lines(&good, &[1.5, 2.5])), Ok(()));
    lied("a voxel both near and outside", &general(1 << 1 | 1 << 30, 0b1110), &[1.5, 2.5]);

    // A block that claims as much as its voxels, or more, is refused by its
    // heading: nothing after that is there to be read.
    for heading in [[0xFF; 4], [0, 0, 0xFF, 0x7F]] {
        let bytes = [&[Kind::Packed as u8], &heading[..]].concat();
        assert_eq!(read(&bytes), lie, "{heading:?}");
        assert_eq!(back::<PaintBrick>(&[&[1], &[0xFF; 4][..]].concat()).err(), lie.err());
        assert_eq!(back::<MaskBrick>(&[&[1], &[0xFF; 4][..]].concat()).err(), lie.err());
    }
    assert_eq!(read(&[1, 0, 0, 0, 0]), lie, "a block of nothing");
    assert_eq!(Kind::of(3), None);

    // The runs of a mask: lengths that do not come to a block.
    let runs = |lengths: &[u16]| {
        let mut bytes = vec![Kind::Packed as u8];
        bytes.extend((lengths.len() as u32).to_le_bytes());
        for length in lengths {
            bytes.extend(length.to_le_bytes());
            bytes.push(7);
        }
        back::<MaskBrick>(&bytes).map(|_| ())
    };
    assert_eq!(runs(&[32768]), Ok(()));
    assert_eq!(runs(&[1, 32767]), Ok(()));
    for lied in [&[][..], &[32767], &[32768, 1], &[0, 32768], &[32768, 0], &[65535]] {
        assert_eq!(runs(lied), lie, "{lied:?}");
    }
}

/// Every value in the bytes is put to the reader's own rule, in each form.
#[test]
fn a_value_that_is_not_admitted_is_refused_in_every_form() {
    let bad = |value: &f32| value.to_bits() != 9.0f32.to_bits();
    let one = |of: fn(usize) -> f32| written(&Stored::of(&field(of)));
    let tile = written(&Stored::of(&Brick::Uniform(9.0)));
    let packed = one(|at| if at == 40 { 9.0 } else { OUTSIDE });
    let kept = one(|at| at as f32);
    for (bytes, kind) in [(tile, Kind::Uniform), (packed, Kind::Packed), (kept, Kind::Whole)] {
        assert_eq!(bytes[0], kind as u8);
        assert!(back::<Brick>(&bytes).is_ok());
        assert_eq!(back_if::<Brick>(&bytes, bad).err(), Some(Refusal::NotAdmitted), "{kind:?}");
    }
}
