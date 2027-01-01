// SPDX-License-Identifier: AGPL-3.0-only

//! What every case counts, held to `counts.txt`.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::all;
use crate::tally::{Grid, counted};

/// How far a count may be from what is written down, as a share of it: a
/// voxel at a brush's rim falls one way or the other by how a machine rounds.
const ALIKE: f64 = 0.01;

/// Set, the counts are written down anew in place of being held.
const WRITE: &str = "HANI_WRITE_COUNTS";

/// An operation visits, copies and marks what it did when its line of
/// `counts.txt` was written. More is a cost that every stroke pays, and less
/// is an improvement to be kept by writing it down:
///
/// ```text
/// HANI_WRITE_COUNTS=1 scripts/cargo-serial.sh nextest run -p hani-core every_operation_counts
/// ```
#[test]
fn every_operation_counts_what_is_written_down() {
    let mut said = String::from(
        "# case, field visited, mask visited, paint visited, bytes copied, bricks marked, relief chunks\n",
    );
    let mut found = BTreeMap::new();
    for case in all() {
        let mut work = case.ready();
        let ((), tally) = counted(&mut work);
        let counts = [
            tally.visited_in(Grid::Field),
            tally.visited_in(Grid::Mask),
            tally.visited_in(Grid::Paint),
            tally.copied_bytes,
            tally.marked,
            tally.rolled,
        ];
        let numbers = counts.map(|count| count.to_string()).join(" ");
        writeln!(said, "{} {numbers}", case.name).expect("a string takes it");
        assert!(found.insert(case.name.clone(), counts).is_none(), "two cases are {}", case.name);
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/testing/operations/counts.txt");
    if std::env::var_os(WRITE).is_some() {
        std::fs::write(path, said).expect("counts.txt is written");
        return;
    }

    let mut wrong = String::new();
    let mut held = 0;
    for line in include_str!("counts.txt").lines().filter(|line| !line.starts_with('#')) {
        let (name, numbers) = line.split_once(' ').expect("a name and its counts");
        let was: Vec<u64> = numbers.split(' ').map(|n| n.parse().expect("a count")).collect();
        let Some(is) = found.remove(name) else {
            writeln!(wrong, "{name}: no such case").expect("a string takes it");
            continue;
        };
        held += 1;
        let alike =
            |(was, is): (&u64, &u64)| was.abs_diff(*is) as f64 <= (*was).max(*is) as f64 * ALIKE;
        if was.len() != is.len() || !was.iter().zip(&is).all(alike) {
            writeln!(wrong, "{name}:\n  was {was:?}\n  is  {is:?}").expect("a string takes it");
        }
    }
    for name in found.keys() {
        writeln!(wrong, "{name}: not written down").expect("a string takes it");
    }
    assert!(held > 0, "counts.txt holds nothing");
    assert!(
        wrong.is_empty(),
        "counts differ (see the test's own words on how to write them):\n{wrong}"
    );
}
