// SPDX-License-Identifier: AGPL-3.0-only

//! What reading a project takes of the machine's memory when the file is
//! refused: no more than it may come to, and next to nothing for a count it
//! only claims (issues 666 and 757).
//!
//! Counted at the allocator and not from the reader's own charge, which is
//! what is being held to account. One test, in a binary of its own, since
//! the allocator is the whole process's.

mod counting;

use counting::counted;
use glam::Vec3;
use hani_core::project::{ProjectState, Section, read_under, write};
use hani_core::{Document, ProjectError, Volume};

/// The refusal of `file` read under `ceiling`, and the most bytes the read
/// had out at once.
fn refused(file: &[u8], ceiling: u64) -> (ProjectError, u64) {
    let (read, took) = counted(|| read_under(&mut &file[..], Some(file.len() as u64), ceiling));
    match read {
        Err(why) => {
            assert!(took.kept < 64 << 10, "{} bytes were left behind", took.kept);
            (why, took.most)
        }
        Ok(_) => panic!("read whole under a ceiling of {ceiling}, taking {} bytes", took.most),
    }
}

/// A paint section of `bricks` bricks, each of one run: 23 bytes that are
/// 131,072 once read.
fn paint_of_runs(bricks: u32) -> Vec<u8> {
    let mut out = [1_u32.to_le_bytes(), bricks.to_le_bytes()].concat();
    for index in 0..bricks {
        for component in [index % 16, index / 16, 0] {
            out.extend(component.to_le_bytes());
        }
        out.push(1);
        out.extend(1_u32.to_le_bytes());
        out.extend(32_768_u16.to_le_bytes());
        out.extend([200, 30, 20, 255]);
    }
    out
}

#[test]
fn a_refused_file_takes_no_more_than_it_was_allowed() {
    let mut volume = Volume::new(0.5);
    volume.seed_sphere(Vec3::ZERO, 6.0);
    let bricks = volume.brick_count() as u64;
    let doc = Document::from_volume(volume);
    let mut small = Vec::new();
    write(&mut small, &doc, &ProjectState::default()).expect("a small document is written");

    // 92 kB of paint that would be 524 MB, read under 64 MiB: more than is
    // allowed by far, and still what a machine survives where a reader
    // charges nothing for it.
    const CEILING: u64 = 64 << 20;
    let mut large = small.clone();
    let paint = paint_of_runs(4_000);
    large.extend(Section::Paint.tag());
    large.extend((paint.len() as u64).to_le_bytes());
    large.extend(paint);
    assert!(large.len() < 1 << 20, "the file is {} bytes", large.len());
    let (why, most) = refused(&large, CEILING);
    assert!(matches!(why, ProjectError::TooMuchData { .. }), "{why:?}");
    assert!(most > CEILING / 2, "only {most} bytes were taken, so nothing was asked");
    assert!(most < CEILING + (4 << 20), "{most} bytes were taken under a ceiling of {CEILING}");

    // The body's brick count, claimed to be more than there can be.
    let claims = bricks.to_le_bytes();
    let at = small.windows(8).position(|eight| eight == claims).expect("the body's brick count");
    for claim in [u64::MAX, u64::MAX / 131_072, 1 << 40] {
        let mut hostile = small.clone();
        hostile[at..at + 8].copy_from_slice(&claim.to_le_bytes());
        let (why, most) = refused(&hostile, CEILING);
        assert!(matches!(why, ProjectError::Truncated), "{claim} bricks: {why:?}");
        assert!(most < 64 << 10, "{most} bytes were taken for a claim of {claim} bricks");
    }
}
