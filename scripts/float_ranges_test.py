#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Tests of scripts/float_ranges.py, and its answer for this repository: no
property test draws a float from a range that proptest's sampler trips on. In
CI and in scripts/gate.sh; nothing is built."""

import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
import float_ranges

# Strategies that can trip, each as it stands in a property test, with the
# range that is to be named.
REFUSED = {
    "a plain one": ("proptest! { fn a(x in 0.3_f32..3.0) {} }", "0.3_f32..3.0"),
    "with its end in it": ("proptest! { fn a(x in 0.1..=1.0f64) {} }", "0.1..=1.0f64"),
    "below zero": ("proptest! { fn a(x in -0.3f32..3.0) {} }", "-0.3f32..3.0"),
    "in a tuple": ("proptest! { fn a(p in (0.0f32..1.0, 0.3f32..3.0)) {} }", "0.3f32..3.0"),
    "after another": ("proptest! { fn a(n in 0..3usize, x in 0.3f32..3.0, y in 0..2u8) {} }", "0.3f32..3.0"),
    "in prop_oneof": ("fn s() -> impl Strategy { prop_oneof![Just(1.0f32), 0.3f32..3.0] }", "0.3f32..3.0"),
    "weighted in prop_oneof": ("fn s() -> impl Strategy { prop_oneof![2 => 0.3f32..3.0] }", "0.3f32..3.0"),
    "in prop_compose": ("prop_compose! { fn s()(x in 0.3f32..3.0) -> f32 { x } }", "0.3f32..3.0"),
    "of a collection": ("proptest! { fn a(v in prop::collection::vec(0.3f32..3.0, 1..9)) {} }", "0.3f32..3.0"),
    "of an array": ("proptest! { fn a(v in prop::array::uniform3(0.3f32..3.0)) {} }", "0.3f32..3.0"),
    "in an array": ("proptest! { fn a(v in [0.0f32..1.0, 0.3f32..3.0]) {} }", "0.3f32..3.0"),
    "in an array of so many": ("proptest! { fn a(v in [0.3f32..3.0; 2]) {} }", "0.3f32..3.0"),
    "in an array that is returned": ("fn s() -> impl Strategy { return [0.3f32..3.0; 2]; }", "0.3f32..3.0"),
    "a sum that looks mirrored": (
        "proptest! { fn a(x in -1.0_f32 + 0.3..1.0_f32 + 0.3) {} }",
        "-1.0_f32 + 0.3..1.0_f32 + 0.3",
    ),
    "the same, of names": ("fn s(a: f32, b: f32) -> impl Strategy { -a - b..a - b }", "-a-b..a-b"),
    "of an option": ("proptest! { fn a(v in proptest::option::of(0.3f32..3.0)) {} }", "0.3f32..3.0"),
    "mapped": ("fn s() -> impl Strategy { (0.3f32..3.0).prop_map(|x| x) }", "0.3f32..3.0"),
    "from a closure": ("fn s() -> impl Strategy { t().prop_flat_map(|n| 0.3f32..3.0) }", "0.3f32..3.0"),
    "returned": ("fn s() -> impl Strategy { 0.3f32..3.0 }", "0.3f32..3.0"),
    "held by a let": ("fn s() -> impl Strategy { let size = 0.3f32..3.0; size }", "0.3f32..3.0"),
    "in a macro of one's own": ("macro_rules! m { () => { proptest! { fn a(x in 0.3f32..3.0) {} } } }", "0.3f32..3.0"),
    "over two lines": ("proptest! { fn a(x in 0.3f32\n    ..3.0) {} }", "0.3f32..3.0"),
    "round a comment": ("proptest! { fn a(x in 0.3f32 /* low */ .. 3.0) {} }", "0.3f32..3.0"),
    "without an end": ("proptest! { fn a(x in 0.3f32..) {} }", "0.3f32.."),
    "made by a call": ("proptest! { fn a(x in RangeInclusive::new(0.3f32, 3.0)) {} }", "RangeInclusive::new(0.3f32,3.0)"),
    "with a constant's end": ("const LOW: f32 = 0.3; proptest! { fn a(x in LOW..3.0) {} }", "LOW..3.0"),
    "with arithmetic": ("const LOW: f32 = 0.1; proptest! { fn a(x in LOW * 3.0..3.0) {} }", "LOW * 3.0..3.0"),
    "a named constant": (
        "const SIZES: std::ops::Range<f32> = 0.3..3.0; proptest! { fn a(x in SIZES) {} }",
        "SIZES",
    ),
    "a constant of another file": ("proptest! { fn a(x in crate::SPANS) {} }", "crate::SPANS"),
    "with ends of another file": ("proptest! { fn a(x in LEAST..MOST) {} }", "LEAST..MOST"),
    "with an end not known": ("proptest! { fn a(x in 0.3f32..most()) {} }", "0.3f32..most()"),
    "with neither end known": ("proptest! { fn a(x in least()..most()) {} }", "least()..most()"),
    "bare names": ("fn s(low: f32, high: f32) -> impl Strategy { low..high }", "low..high"),
    "by proptest's own sampler": (
        "fn s(r: &mut TestRng) -> impl Strategy { f32::sample_uniform_incl(r, 0.3, 3.0) }",
        "sample_uniform_incl",
    ),
}
# What is no fault, and is let by.
ALLOWED = {
    "through float_in": "proptest! { fn a(x in float_in(0.3f32..3.0)) {} }",
    "through float_in by its path": "proptest! { fn a(x in hani_core::testing::float_in(0.3..3.0)) {} }",
    "from zero": "proptest! { fn a(x in 0.0f32..0.3) {} }",
    "from zero to what is not known": "proptest! { fn a(x in 0.0f32..most()) {} }",
    "as far below zero as above": "proptest! { fn a(x in -0.3f32..0.3) {} }",
    "the same, of a name": "const FAR: f32 = 0.3; proptest! { fn a(x in -FAR..FAR) {} }",
    "the same, of a sum in brackets": "fn s(a: f32, b: f32) -> impl Strategy { -(a + b)..(a + b) }",
    "the same, of a factor's sign": "fn s(a: f32) -> impl Strategy { -a * -2.0f32..a * -2.0f32 }",
    "in whole steps": "proptest! { fn a(x in 0.5f32..2.0) {} }",
    "of whole numbers": "proptest! { fn a(n in 3..70usize, m in 1..=9, i in -7i32..90) {} }",
    "all the floats of a kind": "proptest! { fn a(x in prop::num::f32::NORMAL, y in any::<f32>()) {} }",
    "what a range contains": "fn a() { prop_assert!((0.3f32..3.0).contains(&x)); }",
    "a pattern": "fn a() { prop_assert!(matches!(x, 0.3..3.0)); }",
    "an arm": "fn s() -> impl Strategy { match x { 0.3..=3.0 => t(), _ => u() } }",
    "an index": "proptest! { fn a(v in t()) { v[first..last]; } }",
    "an index of what a call gives": "proptest! { fn a(v in t()) { f(v)[0.3f32..3.0]; } }",
    "a loop": "proptest! { fn a(v in t()) { for i in first..last {} } }",
    "the rest of a struct": "proptest! { fn a(v in t()) { Brush { size: 0.3f32, ..Brush::default() }; } }",
    "a comment": "proptest! { fn a(v in t()) {} } // 0.3f32..3.0",
    "a comment within a comment": "proptest! { fn a(v in t()) {} } /* /* */ x in 0.3f32..3.0 */",
    "a string": 'proptest! { fn a(v in t()) { say("0.3f32..3.0"); } }',
}
ELSEWHERE = "pub const SPANS: Range<f32> = 0.3..3.0;\npub const LEAST: f32 = 0.3;\npub const MOST: f32 = 3.0;\n"


def refused(text):
    """The ranges refused in the test code of a file, beside `ELSEWHERE`."""
    names = float_ranges.Names(ELSEWHERE, {})
    everywhere = {name: [(*one, names) for one in held] for name, held in names.here.items()}
    return [said for _, said, why in float_ranges.looked_at(text, everywhere) if why is None]


class WhatTrips(unittest.TestCase):
    def test_a_range_trips_when_its_low_end_is_no_whole_number_of_steps(self):
        for low, high, kind in ((0.3, 3.0, "f32"), (0.1, 1.0, "f64"), (-0.3, 3.0, "f32"), (0.1, 1.0, "float")):
            self.assertTrue(float_ranges.trips(low, high, kind), (low, high, kind))
        for low, high, kind in (
            (0.0, 0.3, "f32"),
            (-0.3, 0.3, "f32"),
            (-3.0, 0.3, "f32"),
            (0.5, 2.0, "f32"),
            (-1.0, 2.0, "f64"),
            (0.6, 1.1, "f32"),
        ):
            self.assertFalse(float_ranges.trips(low, high, kind), (low, high, kind))


class WhatIsRefused(unittest.TestCase):
    def test_each_way_of_writing_a_strategy_that_can_trip_is_refused(self):
        for name, (text, said) in REFUSED.items():
            with self.subTest(name):
                # Not judged by the space the reader puts in or leaves out.
                self.assertEqual([one.replace(" ", "") for one in refused(text)], [said.replace(" ", "")])

    def test_what_cannot_trip_or_is_no_strategy_is_let_by(self):
        for name, text in ALLOWED.items():
            with self.subTest(name):
                self.assertEqual(refused(text), [])

    def test_only_test_code_is_looked_at(self):
        raw = "0.3f32..3.0"
        tests = "#[cfg(test)]\nmod tests { use proptest::prelude::*; proptest! { fn a(x in RAW) {} } }"
        self.assertEqual(refused(f"fn f() {{ g({raw}); }}\n" + tests.replace("RAW", "0.0f32..1.0")), [])
        self.assertEqual(refused("fn f() {}\n" + tests.replace("RAW", raw)), [raw])
        # A file of tests alone has no such item, and one without proptest no
        # strategy.
        self.assertEqual(refused(f"use proptest::prelude::*;\nfn s() {{ t({raw}); }}"), [raw])
        self.assertEqual(refused(f"fn f() {{ g({raw}); }}"), [])


class TheRepository(unittest.TestCase):
    def main(self, *arguments):
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            status = float_ranges.main(list(arguments))
        return status, said.getvalue()

    def planted(self, text):
        """What is said of a repository with one file of tests."""
        with tempfile.TemporaryDirectory(prefix="hani-float-ranges-") as root:
            subprocess.run(["git", "init", "-q", root], check=True)
            with open(os.path.join(root, "tests.rs"), "w", encoding="utf-8") as file:
                file.write(text)
            with mock.patch.object(float_ranges, "ROOT", root):
                return self.main()

    def test_no_property_test_here_draws_from_a_range_that_can_trip(self):
        status, said = self.main()
        self.assertEqual(status, 0, "\n" + said)

    def test_a_planted_strategy_fails_and_is_named_by_its_line(self):
        status, said = self.planted("use proptest::prelude::*;\nproptest! {\n    fn a(x in 0.3_f32..3.0) {}\n}\n")
        self.assertEqual(status, 1)
        self.assertIn("tests.rs:3: 0.3_f32..3.0\n", said)
        self.assertIn("float_in", said)

    def test_finding_no_range_at_all_is_a_failure(self):
        status, said = self.planted("fn main() {}\n")
        self.assertEqual(status, 1)
        self.assertIn("reads nothing", said)


if __name__ == "__main__":
    unittest.main()
