// SPDX-License-Identifier: AGPL-3.0-only

//! What reading a project takes of the machine's memory at its height, for
//! each kind of brick, against what the document is charged (issue 557).
//!
//! All but the last are of bricks of one value: 17 bytes and less in the file,
//! some 28 charged, and so the ones where what a map takes beside the bricks
//! weighs the most. Counted at the allocator. One test, in a binary of its
//! own, since the allocator is the whole process's.

mod counting;

use counting::counted;
use hani_core::project::{MAX_DOCUMENT_BYTES, ProjectState, Section, charged, read_under, write};
use hani_core::{Document, Volume};

/// One more than a map of 2^18 places takes before it doubles, so that each
/// map is at its largest for what is in it.
const BRICKS: usize = (1 << 18) / 8 * 7 + 1;

/// The bytes of a body with nothing in it: how many bricks, the mask's flags
/// and how many of its bricks.
const BARE: usize = 8 + 1 + 8;

/// `count` bricks of one value, packed side by side as a body's are.
fn uniform(count: usize, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(count * (13 + value.len()));
    for index in 0..count as i32 {
        for component in [index % 61, index / 61 % 61, index / (61 * 61)] {
            out.extend(component.to_le_bytes());
        }
        out.push(0);
        out.extend(value);
    }
    out
}

/// A file of `bodies` bodies, each of these streams after its head, and what
/// comes after the last.
fn file(bodies: usize, field: usize, mask: usize, after: &[u8]) -> Vec<u8> {
    let mut doc = Document::new(0.5);
    for _ in 1..bodies {
        doc.add_body("Another", Volume::new(0.5));
    }
    let mut out = Vec::new();
    write(&mut out, &doc, &ProjectState::default()).expect("an empty document is written");
    out.truncate(out.len() - bodies * BARE);
    for _ in 0..bodies {
        out.extend((field as u64).to_le_bytes());
        out.extend(uniform(field, &(-1.0_f32).to_le_bytes()));
        out.push(0);
        out.extend((mask as u64).to_le_bytes());
        out.extend(uniform(mask, &[200]));
    }
    out.extend(after);
    out
}

/// The paint section's bytes for one body of `count` bricks of one paint, or
/// of a different paint in every voxel.
fn paint(count: usize, whole: bool) -> Vec<u8> {
    let mut out = [1_u32.to_le_bytes(), (count as u32).to_le_bytes()].concat();
    if !whole {
        out.extend(uniform(count, &[200, 30, 20, 255]));
        return out;
    }
    for index in 0..count as i32 {
        out.extend([index, 0, 0].iter().flat_map(|component| component.to_le_bytes()));
        out.push(2);
        out.extend((0..32_768_u32).flat_map(|voxel| [voxel as u8, (voxel >> 8) as u8, 3, 255]));
    }
    out
}

fn section(of: Section, bytes: Vec<u8>) -> Vec<u8> {
    let mut out = of.tag().to_vec();
    out.extend((bytes.len() as u64).to_le_bytes());
    out.extend(bytes);
    out
}

#[test]
fn a_read_takes_little_beside_what_it_is_charged() {
    // Each a little over what was measured, and under what it was with a
    // section held whole while it was decoded and the maps grown as the bricks
    // came: 7.2, 5.9, 9.4, 6.8 and 2.3 times the charge.
    let cases = [
        ("a body", file(1, BRICKS, 0, &[]), 6.0),
        ("eight bodies", file(8, BRICKS / 8 + 1, 0, &[]), 5.8),
        ("a mask", file(1, 0, BRICKS, &[]), 8.0),
        ("paint", file(1, 0, 0, &section(Section::Paint, paint(BRICKS, false))), 3.5),
        ("whole paint", file(1, 0, 0, &section(Section::Paint, paint(100, true))), 1.05),
    ];
    for (what, file, bound) in cases {
        let read = || read_under(&mut &file[..], Some(file.len() as u64), MAX_DOCUMENT_BYTES);
        let (read, took) = counted(read);
        let (doc, _) = read.expect("the file is whole");
        let charge = charged(&doc) as f64;
        let (most, kept) = (took.most as f64 / charge, took.kept as f64 / charge);
        println!("{what}: {charge} charged, {most:.2} times it at most and {kept:.2} kept");
        assert!(most < bound, "{what}: {most:.2} times its charge of {charge}");
    }
}
