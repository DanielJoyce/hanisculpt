#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""No property test draws a float from a range that proptest's sampler trips on.

    scripts/float_ranges.py             # the workspace
    scripts/float_ranges.py --all       # and what was looked at and let by
    scripts/float_ranges.py FILE...     # these files, with the workspace's constants

proptest 1.12's float sampler fails a debug assertion of its own, one draw in
millions or one in eight, for a range `low..high` where `|low| < |high|` and
`|low|` is not a whole number of the steps between the floats just below
`|high|` (issue 534). `hani_core::testing::float_in` draws from any range and
has no such fault. So a range that can trip goes through it, and one that
cannot may stay as it is: `0.0..x`, `-x..x`, `0.5..2.0`. A rule without that
distinction would move the committed seeds of sound properties (issue 550).

**What is looked at** is the test code of every file that names proptest: the
items under `#[cfg(test)]`, or the whole file where it names proptest outside
of those. In it, every `low..high`, `low..=high`, `low..` and
`RangeInclusive::new(low, high)` with a float for an end, wherever it stands:
in a tuple, in a macro, in `prop::collection::vec`, bound by a `let`. Each end
is worked out from literals, constants and arithmetic on them. A constant that
holds a range is looked at where it is used. An end that cannot be worked out
is refused, unless the range is safe whatever it is.

**What is let by** besides: the argument of `float_in`, a range asked whether
it `contains`, a pattern of a `match` or a `matches!`, an index, and what a
`for` or an iterator's method counts through, which is never of floats.

**What it does not see**: a range that a function returns, or that is made in
test code of a file that does not name proptest; and one away from where it is
drawn (`let sizes = low..high;`) if nothing in its file says that an end of it
is a float.
"""

import functools
import os
import re
import struct
import subprocess
import sys
from fractions import Fraction

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))

TOKEN = re.compile(
    r"""
    (?P<space>\s+)
  | (?P<comment>//[^\n]*)
  | (?P<block>/\*)
  | (?P<raw>[bc]?r(?P<h>\#*)".*?"(?P=h))
  | (?P<string>[bc]?"(?:\\.|[^"\\])*")
  | (?P<char>b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.)|[^\\'])')
  | (?P<life>'\w+)
  | (?P<number>0[xob][\da-fA-F_]+\w*
      |\d[\d_]*(?:\.\d[\d_]*|\.(?![.\w]))?(?:[eE][+-]?[\d_]+)?(?:[fiu]\w+)?)
  | (?P<ident>(?:r\#)?[A-Za-z_]\w*)
  | (?P<op>\.\.=|\.\.|::|=>|->|==|!=|<=|>=|&&|\|\||[^\s\w])
    """,
    re.X | re.S,
)
PAIR = {"(": ")", "[": "]", "{": "}"}
ENDS = set(PAIR.values())
# What an end of a range cannot hold outside a bracket of its own.
STOP = {",", ";", "=", "=>", "|", "||", "&&", "==", "<=", ">=", "!=", ":", "->", "<", ">", "..", "..="}
WORDS = {"in", "return", "if", "while", "match", "let", "else", "for", "move", "break"}
INTEGERS = {"usize", "isize"} | {f"{sign}{bits}" for sign in "iu" for bits in (8, 16, 32, 64, 128)}
FLOATS = {"f32", "f64"}
# A float's methods that answer with a float.
KEEPS = {
    "abs", "ceil", "clamp", "cos", "exp", "exp2", "floor", "ln", "max", "min", "mul_add", "next_down",
    "next_up", "powf", "powi", "recip", "round", "sin", "sqrt", "tan", "to_degrees", "to_radians",
}  # fmt: skip
PI = 3.14159265358979323846
KNOWN = {
    "PI": PI,
    "TAU": 2 * PI,
    "FRAC_PI_2": PI / 2,
    "FRAC_PI_3": PI / 3,
    "FRAC_PI_4": PI / 4,
    "FRAC_PI_6": PI / 6,
    "FRAC_PI_8": PI / 8,
    "E": 2.71828182845904523536,
    "SQRT_2": 2**0.5,
}


def tokens(text):
    """The Rust tokens of `text` as `(kind, text, line)`, comments left out."""
    out, at, line = [], 0, 1
    while at < len(text):
        found = TOKEN.match(text, at)
        if not found:
            at += 1
            continue
        end, kind = found.end(), found.lastgroup
        if kind == "op":
            out.append((kind, found[0], line))
            at = end
            continue
        if kind == "block":
            depth = 1
            while depth and end < len(text):
                pair = text[end : end + 2]
                depth += (pair == "/*") - (pair == "*/")
                end += 2 if pair in ("/*", "*/") else 1
        elif kind not in ("space", "comment"):
            out.append((kind, found[0], line))
        line += text.count("\n", at, end)
        at = end
    return out


def closes(toks):
    """For each opening bracket's place, the place of the one that closes it."""
    where, open_ones = {}, []
    for at, (kind, text, _) in enumerate(toks):
        if kind == "op" and text in PAIR:
            open_ones.append(at)
        elif kind == "op" and text in ENDS and open_ones:
            where[open_ones.pop()] = at
    for at in open_ones:
        where[at] = len(toks)
    return where


def as_f32(value):
    try:
        return struct.unpack("f", struct.pack("f", value))[0]
    except OverflowError:
        return float("inf")


def held(value, kind):
    """`value` as a float of `kind` holds it."""
    return as_f32(value) if kind == "f32" else float(value)


def step_below(high, kind):
    """The distance from `high`, which is above zero, to the float below it."""
    code, whole = ("<f", "<I") if kind == "f32" else ("<d", "<Q")
    bits = struct.unpack(whole, struct.pack(code, high))[0]
    return Fraction(high) - Fraction(struct.unpack(code, struct.pack(whole, bits - 1))[0])


def trips(low, high, kind):
    """Whether proptest's sampler can fail on `low..high`, or `low..=high`, of
    floats of `kind`: "f32", "f64", or "float" where nothing says which, for
    which either will do."""
    if kind == "float":
        return trips(low, high, "f32") or trips(low, high, "f64")
    low, high = abs(held(low, kind)), abs(held(high, kind))
    if low >= high or high == float("inf"):
        return low < high
    return Fraction(low) % step_below(high, kind) != 0


class Unread(Exception):
    """An expression this file's reader does not follow."""


class Reader:
    """Works out one end of a range from its tokens: `(type, value)`, where the
    type is "f32", "f64", "float" for a literal without a suffix, "int" or
    None for not known, and the value is None where it cannot be worked out."""

    def __init__(self, toks, names):
        self.toks, self.at, self.names = toks, 0, names

    def next(self):
        return self.toks[self.at][1] if self.at < len(self.toks) else None

    def take(self, *what):
        if self.next() in what:
            self.at += 1
            return self.toks[self.at - 1][1]
        return None

    def read(self):
        value = self.sum()
        if self.next() is not None:
            raise Unread
        return value

    def sum(self):
        left = self.product()
        while sign := self.take("+", "-"):
            left = self.join(left, sign, self.product())
        return left

    def product(self):
        left = self.cast()
        while sign := self.take("*", "/", "%"):
            left = self.join(left, sign, self.cast())
        return left

    def join(self, left, sign, right):
        kinds = {left[0], right[0]}
        kind = next((kind for kind in ("f32", "f64", "float", None, "int") if kind in kinds))
        if left[1] is None or right[1] is None or kind in (None, "int") or sign == "%":
            return kind, None
        if sign == "/" and right[1] == 0:
            return kind, None
        a, b = left[1], right[1]
        value = {"+": lambda: a + b, "-": lambda: a - b, "*": lambda: a * b, "/": lambda: a / b}[sign]()
        return kind, held(value, kind)

    def cast(self):
        value = self.unary()
        while self.take("as"):
            kind = self.next()
            self.at += 1
            if kind in FLOATS:
                value = kind, None if value[1] is None else held(value[1], kind)
            else:
                value = ("int" if kind in INTEGERS else None), None
        return value

    def unary(self):
        if self.take("-"):
            kind, value = self.unary()
            return kind, None if value is None else -value
        if self.take("&", "*"):
            return self.unary()
        return self.after(self.primary())

    def primary(self):
        if self.next() is None:
            raise Unread
        kind, text, _ = self.toks[self.at]
        if kind == "number":
            self.at += 1
            return number(text)
        if text == "(":
            self.at += 1
            value = self.sum()
            if not self.take(")"):
                raise Unread
            return value
        if kind != "ident":
            raise Unread
        path = [text]
        self.at += 1
        while self.take("::"):
            path.append(self.next())
            self.at += 1
        if self.next() in ("(", "!", "{"):
            self.at += self.next() == "!"
            self.skip()
            return (path[0] if path[0] in FLOATS and path[-1] == "from" else None), None
        return self.names.of(path)

    def after(self, value):
        """Fields, methods and indices."""
        while True:
            if self.take("."):
                name = self.next()
                self.at += 1
                if self.next() == "(":
                    self.skip()
                    value = (value[0] if name in KEEPS else None), None
                else:
                    value = self.names.field(name)
            elif self.next() == "[":
                self.skip()
                value = None, None
            elif not self.take("?"):
                return value

    def skip(self):
        """Past a bracket and what it holds."""
        depth = 0
        while self.next() is not None:
            depth += (self.next() in PAIR) - (self.next() in ENDS)
            self.at += 1
            if depth == 0:
                return
        raise Unread


def number(text):
    text = text.replace("_", "")
    found = re.fullmatch(r"(\d+(?:\.\d*)?(?:[eE][+-]?\d+)?)(f32|f64)?", text)
    if not found or not (found[2] or re.search(r"[.eE]", found[1])):
        return "int", None if not found else float(found[1])
    kind = found[2] or "float"
    return kind, held(float(found[1]), kind)


class Names:
    """What a name of one file is: its constants, those of the workspace, and
    the names it gives a float's type (`strength: f32`)."""

    def __init__(self, text, everywhere):
        self.text = text
        self.here = constants(text)
        self.everywhere = everywhere

    @functools.cached_property
    def typed(self):
        return {found[1]: found[2] for found in re.finditer(r"\b([a-z_]\w*)\s*:\s*&?(f32|f64)\b", self.text)}

    def held_by(self, name):
        """The definitions a constant's name may mean: `(type, value, Names)`."""
        if name in self.here:
            return [(kind, value, self) for kind, value in self.here[name]]
        return self.everywhere.get(name, [])

    def of(self, path):
        name = path[-1]
        if len(path) > 1 and path[-2] in FLOATS | {"consts"}:
            kind = next((part for part in path if part in FLOATS), "float")
            most = (2 - 2**-23) * 2.0**127 if kind == "f32" else sys.float_info.max
            least = 2.0**-23 if kind == "f32" else 2.0**-52
            found = {**KNOWN, "MAX": most, "MIN": -most, "EPSILON": least}.get(name)
            return kind, None if found is None else held(found, kind)
        found = [held for held in self.held_by(name) if held[0] in FLOATS | INTEGERS]
        kinds = {kind if kind in FLOATS else "int" for kind, _, _ in found}
        if not found:
            return (self.typed.get(name) if len(path) == 1 else None), None
        if len(kinds) > 1:
            return ("f32" if "f32" in kinds else "f64" if "f64" in kinds else None), None
        values = {worked_out(tokens(value), names)[1] for _, value, names in found}
        return kinds.pop(), values.pop() if len(values) == 1 else None

    def field(self, name):
        return self.typed.get(name), None


def worked_out(toks, names):
    try:
        return Reader(toks, names).read()
    except (Unread, RecursionError):
        # Not followed: a float all the same if one is written in it.
        kinds = [number(text)[0] for kind, text, _ in toks if kind == "number"]
        return ("float" if "float" in kinds or FLOATS & set(kinds) else None), None


CONSTANT = re.compile(r"\b(?:const|static)\s+([A-Z_]\w*)\s*:\s*([^=;]+?)\s*=\s*([^;]*);")


def constants(text):
    """`{name: [(type, value)]}` of the constants whose type is a number, or a
    range of floats, whose type is then given as "range"."""
    out = {}
    for name, kind, value in CONSTANT.findall(text):
        kind = kind.split("::")[-1] if "<" not in kind else kind
        if re.search(r"\bRange\w*\s*<\s*f(32|64)\s*>$", kind):
            kind = "range"
        if kind in FLOATS | INTEGERS | {"range"}:
            out.setdefault(name, []).append((kind, value))
    return out


def is_a_sum(words):
    """Whether a sign stands outside the brackets of an end, so that one put
    before it is of its first part alone: `-a + b` is not `-(a + b)`. The sign
    of a factor, as in `a * -2.0`, is none of these."""
    depth = 0
    for before, word in zip([None, *words], words):
        depth += (word in PAIR) - (word in ENDS)
        if depth == 0 and word in ("+", "-") and before not in ("*", "/"):
            return True
    return False


def ends_of(toks, dots, close):
    """The tokens on each side of the `..` at `dots`."""
    begin, depth = dots, 0
    while begin > 0:
        kind, text, _ = toks[begin - 1]
        if kind == "op" and text in ENDS:
            depth += 1
        elif kind == "op" and text in PAIR:
            if depth == 0:
                break
            depth -= 1
        elif depth == 0 and (kind == "op" and text in STOP or kind == "ident" and text in WORDS):
            break
        begin -= 1
    end = dots + 1
    while end < len(toks):
        kind, text, _ = toks[end]
        if kind == "op" and (text in ENDS or text == "{" or text in STOP) or text in WORDS:
            break
        end = close.get(end, end) + 1 if kind == "op" and text in PAIR else end + 1
    return begin, end


def test_code(toks, close):
    """The places of the tokens that are test code, as `(from, to)`: all of a
    file that names proptest outside its `#[cfg(test)]` items, and those items
    otherwise."""
    items = []
    at = 0
    while at < len(toks):
        if [text for _, text, _ in toks[at : at + 2]] == ["#", "["]:
            shut = close[at + 1]
            inside = [text for _, text, _ in toks[at + 2 : shut]]
            if inside[:2] == ["cfg", "("] and "test" in inside and "not" not in inside:
                end = shut + 1
                while end < len(toks) and toks[end][1] not in ("{", ";"):
                    end = close.get(end, end) + 1
                items.append((at, close.get(end, end)))
                at = items[-1][1]
        at += 1
    covered = 0
    for begin, end in items + [(len(toks), len(toks))]:
        if any(re.match(r"proptest|prop_|Strategy$", text) for _, text, _ in toks[covered:begin]):
            return [(0, len(toks))]
        covered = end
    return items


class Source:
    """One file that names proptest, and the float ranges in its test code."""

    def __init__(self, text, everywhere):
        self.toks = tokens(text)
        self.close = closes(self.toks)
        self.names = Names(text, everywhere)
        # For each token, the place of the bracket it stands in, or None.
        self.around, open_ones = [], []
        for at, (kind, word, _) in enumerate(self.toks):
            if kind == "op" and word in ENDS and open_ones:
                open_ones.pop()
            self.around.append(open_ones[-1] if open_ones else None)
            if kind == "op" and word in PAIR:
                open_ones.append(at)

    def word(self, at):
        return self.toks[at][1] if 0 <= at < len(self.toks) else None

    def ranges(self):
        """Each as `(line, range, why)`, where `why` is None for one that is
        refused."""
        for first, last in test_code(self.toks, self.close):
            for at in range(first, last):
                kind, word, line = self.toks[at]
                if kind == "op" and word in ("..", "..="):
                    found = self.written(at)
                elif kind != "ident":
                    continue
                elif word in ("Range", "RangeInclusive"):
                    found = self.made(at)
                elif word in ("sample_uniform", "sample_uniform_incl"):
                    found = at, at + 1, None
                else:
                    found = self.named(at)
                if found:
                    begin, end, why = found
                    yield line, self.said(begin, end), why

    def written(self, dots):
        """`low..high`, `low..=high` and `low..`."""
        begin, end = ends_of(self.toks, dots, self.close)
        if begin == dots:  # `..high`, which cannot trip, and `..Default::default()`
            return None
        low, high = self.toks[begin:dots], self.toks[dots + 1 : end]
        if not high:  # `low..` ends at the largest float.
            kind = worked_out(low, self.names)[0]
            if kind not in FLOATS | {"float"}:
                return None
            high = tokens("f64::MAX" if kind == "f64" else "f32::MAX")
        if self.word(begin - 1) == "=" and self.word(begin - 2) == ">":
            named = begin - 3
            while self.word(named) not in ("const", "static", ";", "{", "}", None):
                named -= 1
            if self.word(named) in ("const", "static"):
                return None  # Looked at where it is used.
        return self.found(begin, end, low, high, self.names)

    def made(self, at):
        """`RangeInclusive::new(low, high)`."""
        opened = at + 1
        while self.word(opened) in ("::", "<", ">", "f32", "f64"):
            opened += 1
        if self.word(opened) != "new" or self.word(opened + 1) != "(":
            return None
        shut = self.close[opened + 1]
        comma = opened + 2
        while comma < shut and self.word(comma) != ",":
            comma = self.close.get(comma, comma) + 1
        high = self.toks[comma + 1 : shut - (self.word(shut - 1) == ",")]
        return self.found(at, shut + 1, self.toks[opened + 2 : comma], high, self.names)

    def named(self, at):
        """A constant that holds a range, where it is used."""
        meant = [held for held in self.names.held_by(self.word(at)) if held[0] == "range"]
        if not meant or self.word(at - 1) in ("const", "static", "."):
            return None
        after = self.word(at + 1)
        if after in ("::", ":") or after == "." and self.word(at + 2) in ("contains", "start", "end"):
            return None
        begin = at
        while self.word(begin - 1) == "::":
            begin -= 2
        using = begin
        while self.toks[using][0] == "ident" and self.word(using) != "use" or self.word(using) in ("::", ",", "{"):
            using -= 1
        if self.word(using) == "use":
            return None
        for _, value, names in meant:
            held = tokens(value)
            dots = next((i for i, tok in enumerate(held) if tok[1] in ("..", "..=")), None)
            if dots is None:
                return begin, at + 1, self.let_by(begin, at + 1)
            found = self.found(begin, at + 1, held[:dots], held[dots + 1 :], names)
            if found and found[2] is None:
                return found
        return begin, at + 1, "cannot trip"

    def found(self, begin, end, low, high, names):
        """The range written from `begin` to `end`, from `low` to `high`, if
        it is of floats."""
        let_by = self.let_by(begin, end)
        (low_kind, low_is), (high_kind, high_is) = worked_out(low, names), worked_out(high, names)
        kinds = {low_kind, high_kind}
        kind = next((kind for kind in ("f32", "f64", "float") if kind in kinds), None)
        if "int" in kinds or kind is None and (let_by or not self.is_drawn(begin)):
            return None
        if let_by:
            return begin, end, let_by
        if low_is == 0:
            return begin, end, "from zero"
        words = [[word for _, word, _ in side] for side in (low, high)]
        if words[0] == ["-", *words[1]] and not is_a_sum(words[1]):
            return begin, end, "as far below zero as above"
        if low_is is None or high_is is None or trips(low_is, high_is, kind):
            return begin, end, None
        return begin, end, "as far below zero as above" if abs(low_is) >= abs(high_is) else "in whole steps"

    def let_by(self, begin, end):
        """Why the range from `begin` to `end` is no strategy, if it is none."""
        word, opened = self.word, self.around[begin]
        bracket = None if opened is None else word(opened)
        if bracket == "(" and opened == begin - 1:
            if word(opened - 1) == "float_in":
                return "drawn by float_in"
            if word(end) == ")" and word(end + 1) == ".":
                if word(end + 2) == "contains":
                    return "asked what it contains"
                if word(end + 2) in ("map", "flat_map", "filter", "rev", "step_by"):
                    return "counted through"
        if bracket == "[" and re.match(r"[\w)\]]", word(opened - 1) or "") and word(opened - 1) not in WORDS:
            return "an index"  # And not an array of strategies: `x in [low..high, ..]`.
        if word(begin - 1) == "in":
            loop = begin - 2
            while word(loop) not in ("for", "in", "{", "}", ";", "|", None):
                loop -= 1
            if word(loop) == "for":
                return "counted through"
        if word(end) == "=>" or word(begin - 1) == "|" and word(end) in ("|", "if"):
            return "a pattern"
        if bracket == "(" and (word(opened - 2), word(opened - 1)) == ("matches", "!"):
            return "a pattern"
        return None

    def is_drawn(self, begin):
        """Whether a range that begins there stands where only a strategy
        does, so that it is looked at though nothing says what its ends are."""
        if self.word(begin - 1) == "in":
            return True
        opened = self.around[begin]
        while opened is not None and self.word(opened) != "{":
            shut = self.close[opened]
            if self.word(shut + 1) == "." and (self.word(shut + 2) or "").startswith("prop_"):
                return True
            path = opened - 1
            if self.word(path) == "!" and self.word(path - 1) == "prop_oneof":
                return True
            while self.word(path - 1) == "::":
                path -= 2
            if self.word(path) == "prop" and path < opened - 1:
                return True
            opened = self.around[opened]
        return False

    def said(self, begin, end):
        words = [word for _, word, _ in self.toks[begin:end]]
        return "".join(f" {word} " if word in ("+", "*", "/", "as") else word for word in words)


def looked_at(text, everywhere):
    """Every float range in the test code of `text`: see `Source.ranges`."""
    if not re.search(r"proptest|\bprop_|\bStrategy\b", text):
        return []
    return Source(text, everywhere).ranges()


def the_files(root):
    listed = subprocess.run(
        ["git", "-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.rs"],
        capture_output=True,
        text=True,
        check=True,
    )
    names = [name for name in listed.stdout.split("\0") if name]
    return [name for name in names if os.path.isfile(os.path.join(root, name))]


def scan(root, only=()):
    """`(file, line, range, why)` of every float range looked at."""
    texts = {}
    for name in the_files(root):
        with open(os.path.join(root, name), encoding="utf-8") as source:
            texts[name] = source.read()
    everywhere = {}
    for text in texts.values():
        names = Names(text, everywhere)
        for name, found in names.here.items():
            everywhere.setdefault(name, []).extend((kind, value, names) for kind, value in found)
    for name in only or texts:
        for line, said, why in looked_at(texts[name], everywhere):
            yield name, line, said, why


def main(arguments):
    show = "--all" in arguments
    found = list(scan(ROOT, [name for name in arguments if name != "--all"]))
    if not found:
        # There are hundreds. None means that the reader has stopped reading.
        print("float_ranges.py found no float range in any property test: it reads nothing")
        return 1
    refused = [(name, line, said) for name, line, said, why in found if why is None]
    if show:
        for name, line, said, why in found:
            if why is not None:
                print(f"{name}:{line}: {said}: {why}")
    for name, line, said in refused:
        print(f"{name}:{line}: {said}")
    if refused:
        print(
            f"{len(refused)} float ranges that can trip proptest's sampler (issue 534), or whose ends\n"
            "cannot be worked out here. Draw them with float_in(low..high) of hani_core::testing."
        )
        return 1
    print(f"no float range of a property test can trip proptest's sampler ({len(found)} looked at)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
