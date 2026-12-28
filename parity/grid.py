"""Every function in every seat it can stand in, through every printer.

The corpus is written by hand, one sentence for each thing somebody thought of,
and what nobody thought of is where a printer goes wrong. Printed pandas dropped
the `by` of a `row_number()` for four months because no sentence had both. So
the sentences here are not written, they are built: each function in the tables
below is put in an `add`, a `keep`, a `when`, a `look_up`, a `fill_missing` and
a `widen`, with a `by` and without, inside an aggregate and round one, on either
side of an operator, inside every other function that takes its kind, and in a
column that a later step reads. Each printed program is run and its table held
to the query's.

**Its first run found the query itself wrong**, 2026-12-21: `2 *
remainder([x], 7)` answered 2 where it is 10, on both engines, and every printer
said 10. That is what four independent spellings of one sentence are for.

The table has what a real one has and the corpus's does not: a time of day, a
truth with a hole in it, fractions below nought, text in both cases with spaces
round it, and a group of one row. It is run whole and with holes, and printed
pandas once more on columns of pandas' nullable kinds.

**A word in neither table fails the run**, so one added to the grammar is put in
every seat or somebody says why not.

    python3 parity/grid.py            # about a minute, on every core but two
    python3 parity/grid.py --spark    # printed PySpark and the Spark query too,
                                      # about ten minutes more
    python3 parity/grid.py --words    # only that every word is in the tables

Nothing runs this but a person: run it after changing how a word is printed, or
adding one. `--words` is run by the Python suite.
"""

import logging
import os
import re
import subprocess
import sys
import tempfile
import warnings
from collections import Counter, OrderedDict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "parity"))
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

import printed  # noqa: E402

COLUMNS = (
    "region:text,product:text,revenue:number,cost:number,x:number,code:text,"
    "note:text,ordered_on:text,ok:truth,at:timestamp"
)

ROWS = [
    ("West", "Widget", 100, 40, -2.5, "10", " Order 1,204 ", "2026-01-02", True, "2026-01-02 03:04:05"),
    ("West", "Widget", 200, 50, 0.125, "7.5", "ref 9.50 due", "2026-01-03", False, "2026-01-03 23:59:59"),
    ("West", "Gadget", 300, 100, 3.0, "-3", "none", "2026-01-04", True, "2026-01-04 00:00:00"),
    ("West", "Gadget", 150, 50, -0.75, "0", "x  y z", "2026-01-05", True, "2026-01-05 12:30:00"),
    ("East", "Widget", 500, 100, 2.5, "1200", "order 7", "2026-01-06", False, "2026-01-06 08:00:00"),
    ("East", "Gadget", 250, 75, 1.5, "3.25", "Red Rover", "2026-02-07", False, "2026-02-07 17:45:10"),
    ("East", "Gizmo", 400, 120, -1.0, "42", "r", "2027-12-31", True, "2027-12-31 09:09:09"),
    ("North", "Gizmo", 90, 30, 0.5, "5", "12 and 13", "2026-03-01", True, "2026-03-01 10:00:00"),
]
# Where the second table has a hole, as (row, column): one in every column, and
# a last row, a group of its own, that holds nothing but its two names.
HOLES = [(1, 2), (2, 3), (3, 0), (4, 4), (5, 1), (4, 7), (4, 9), (6, 5), (5, 6), (2, 8), (5, 8)] + [
    (7, c) for c in range(2, 10)
]

# Each function of one row, as it is written, and the kind it answers: a
# number, a text, a truth, a date, or a date and a time ("w", for when). An
# operator is a function here too.
SCALARS = [
    ("absolute([x])", "n"), ("round_below([x])", "n"), ("round_above([x])", "n"), ("round_to([x], 1)", "n"),
    ("round_to([revenue], -2)", "n"), ("square_root([revenue])", "n"), ("square_root([x])", "n"),
    ("power([x], 2)", "n"), ("power([x], 0.5)", "n"), ("log([revenue])", "n"), ("log([x], 10)", "n"),
    ("remainder([revenue], 7)", "n"), ("remainder([x], 2)", "n"), ("[revenue] - [cost]", "n"),
    ("[revenue] / [cost]", "n"), ("[x] * 2 + 1", "n"), ("first_present([cost], [revenue])", "n"),
    ("first_present([cost], 0)", "n"), ("to_number([code])", "n"), ("to_number([ok])", "n"),
    ("characters([note])", "n"), ("digits_of([note])", "n"), ('days_between([d], to_date("2026-02-01"))', "n"),
    ("year([d])", "n"), ("month([d])", "n"), ("day([d])", "n"), ("weekday([d])", "n"), ("hour([at])", "n"),
    ("year([at])", "n"), ("weekday([at])", "n"), ('look_up([region], "West", 1, "East", 2, otherwise 0)', "n"),
    ('look_up([region], "West", 1, otherwise missing)', "n"), ("when([revenue] > 200, [cost], otherwise 0)", "n"),
    ("when([x] > 0, [revenue], otherwise missing)", "n"), ("when([x] > 0, missing, otherwise [cost])", "n"),
    ("lower([region])", "t"), ("upper([product])", "t"), ("trim([note])", "t"),
    ('replace_text([note], "r", "R")', "t"), ('split_text([note], " ", 2)', "t"),
    ('join_text([region], "-", [product])', "t"), ("to_text([x])", "t"), ("to_text([revenue])", "t"),
    ("to_text([d])", "t"), ("to_text([ok])", "t"), ('first_present([product], "none")', "t"),
    ("first_characters([product], 3)", "t"), ("last_characters([product], 3)", "t"),
    ("characters_from([product], 2)", "t"), ("characters_from([product], 2, 3)", "t"),
    ('look_up([region], "West", "W", otherwise [region])', "t"),
    ('look_up([region], "West", "home", otherwise missing)', "t"),
    ('when([x] > 0, "up", otherwise "down")', "t"), ("when([x] > 0, [region], otherwise missing)", "t"),
    ('total(where name is in {"revenue", "cost", "x"})', "n"), ('average(where name is in {"cost", "x"})', "n"),
    ('largest(where name is in {"cost", "x"})', "n"), ('smallest(where name is in {"cost", "x"} as value * 2)', "n"),
    ('total(where kind is "number" as when(value is missing, 1, otherwise 0))', "n"),
    ('total(where name is in {"cost"})', "n"), ('largest(where name is in {"region", "product"})', "t"),
    ("between([cost], 50, 100)", "b"), ("[x] > 0", "b"), ('[region] is "West"', "b"),
    ('[region] is not "West"', "b"), ('[region] is in {"West", "North"}', "b"), ('not ([region] is in {"West"})', "b"),
    ("[cost] is missing", "b"), ("[cost] is not missing", "b"), ('[note] starts with "r"', "b"),
    ('[note] ends with "e"', "b"), ('[note] contains "r"', "b"), ("[ok]", "b"), ("not [ok]", "b"),
    ("[ok] and [x] > 0", "b"), ("[ok] or [x] > 0", "b"), ("not ([x] > 0)", "b"),
    ("[x] > 0 and [cost] > 50", "b"), ("[x] > 0 or [ok] and [cost] > 50", "b"),
    ("([x] > 0 or [ok]) and [cost] > 50", "b"), ("not ([ok] or [x] > 0)", "b"), ("not [ok] and [cost] > 50", "b"),
    ("when([x] > 0, [ok], otherwise missing)", "b"), ("first_present([ok], no)", "b"),
    ('to_date(join_text(to_text(month([d])), "/", to_text(day([d])), "/", to_text(year([d]))), "month first")', "d"),
    ('to_date(join_text(to_text(day([d])), "-", to_text(month([d])), "-", to_text(year([d])), " 23:59"), "day first")', "d"),
    ("to_datetime(to_text([at]))", "w"), ("hour(to_datetime(to_text([at])))", "n"),
    ('hour(to_datetime(join_text(to_text(month([d])), ".", to_text(day([d])), ".2026 7:05 PM"), "month first"))', "n"),
    ('to_datetime([ordered_on]) < to_datetime("2026-01-05 12:00")', "b"),
    ("to_date([ordered_on])", "d"), ("to_date([at])", "d"), ("days_after([d], 10)", "d"),
    ('first_present([d], to_date("2026-01-01"))', "d"), ("when([x] > 0, [d], otherwise missing)", "d"),
    ('look_up([region], "West", to_date("2026-01-01"), otherwise missing)', "d"),
]
# What takes each kind, `{}` standing for the function put inside it.
OUTER = {
    "n": [
        "{} * 60", "2 * {}", "{} - 100", "100 - {}", "{} / 2", "[revenue] / {}", "{} + 1", "{} * 1000 + {}",
        "{} - {} * 2", "{} is {}", "[cost] > {}", "absolute({})", "round_below({})", "round_above({})",
        "round_to({}, 1)", "square_root({})", "power({}, 2)", "log({})", "remainder({}, 3)", "first_present({}, -1)",
        "remainder([revenue], {})", "power({}, -1)", "power({}, -0.5)", "[revenue] / ({} - {})",
        "to_text({})", "between({}, 1, 3)", "days_after([d], {})", 'join_text([region], "-", to_text({}))',
    ],
    "t": [
        "lower({})", "upper({})", "trim({})", 'replace_text({}, "e", "_")', 'split_text({}, "e", 1)',
        "characters({})", "digits_of({})", 'join_text({}, "-", "x")', 'first_present({}, "none")',
        "first_characters({}, 2)", "last_characters({}, 2)", "characters_from({}, 2)", "characters_from({}, 2, 1)",
    ],
    "b": ["to_text({})", "to_number({})", "first_present({}, no)", "{} is missing", "{} is yes"],
    "d": [
        "year({})", "month({})", "day({})", "weekday({})", "to_text({})", 'days_between({}, to_date("2026-02-01"))',
        "days_after({}, -3)", "first_present({}, [d])",
    ],
    "w": [
        "year({})", "month({})", "weekday({})", "hour({})", "to_text({})", "to_date({})", "first_present({}, [at])",
        '{} > to_datetime("2026-01-04 12:00")', '{} is in {to_datetime("2026-01-04 00:00")}',
    ],
}
ASKED = {
    "n": ["{} > 2", "{} is not 3", "not ({} >= 2)"],
    "t": ['{} is "West"', '{} is not "up"', '{} contains "e"'],
    "b": ["{}", "not ({})"],
    "d": ['{} > to_date("2026-01-04")'],
    "w": ['{} > to_datetime("2026-01-04 12:00")'],
}
AGGREGATES = {
    "n": ["total", "average", "median"], "t": ["largest", "unique_count"],
    "b": ["unique_count", "largest"], "d": ["smallest", "unique_count"],
    "w": ["largest", "unique_count"],
}
FILLED = {"n": "cost", "t": "product", "b": "ok", "d": "d", "w": "at"}
LOOKED_UP = {"n": '2, "two", 1', "t": '"West", "w", "up"', "b": 'yes, "y", no'}
# Each word that reads a group or a place along the rows, over columns of each
# kind it takes. `rolling` reads another aggregate and has a loop of its own.
OF_ROWS = {"n": ["revenue", "x"], "t": ["product"], "b": ["ok"], "d": ["d", "at"]}
OF_ANY = ["smallest", "largest", "unique_count", "first", "last"]
OF_NUMBERS = ["total", "average", "median", "standard_deviation", "percentile"]
# What a word is told beside its column.
TOLD = {"join_rows": ', "+"', "percentile": ", 90"}
WINDOWS = ["previous", "following", "latest", "rank"]
PLACES = [
    "row_number()", "row_number() * 2", "row_number() <= 2", "row_number() is in {1, 3}", "row_number() - 100",
    'when(row_number() is 1, "first", otherwise missing)', "row_number() / row_count()", "row_number() - rank([revenue])",
    "row_number() is missing", "row_count()", "row_count() > 2", "rank([revenue]) - 100", "2 * rank([revenue])",
    "[revenue] / total([revenue])", "[revenue] - average([revenue])", "[revenue] - previous([revenue])",
    "([revenue] - previous([revenue])) / previous([revenue])", "running_total([revenue]) / total([revenue])",
    "[revenue] is largest([revenue])", "[revenue] - first([revenue]) > 0", "last([x]) * 2 - [x]",
]
COUNTED = [
    "{} - 100", "100 - {}", "{} * 1000", "2 / {}", "{} / ({} - {})", "remainder(7, {})", "round_to({}, 1)", "power({}, 2)", "{} - row_count()",
    "remainder({}, 3) * 2", "to_text({})", "{} > 2 and {} < 100", "not ({} > 2)",
]

# Differences that are known and lived with: which printers, which sentences,
# what was said, and why. A line that no longer matches anything is reported, so
# the list stays true.
KNOWN = [
    (
        "pandas|polars|dplyr|pyspark",
        r'split_text\(\[note\], " ", 2\) then drop_missing \[k\] then widen',
        "",
        "a column named for an empty text: the query names it with two quote marks, and tidyr refuses it",
    ),
    ("dplyr", r"then widen name \[k\]", "another order", "tidyr sorts names by the reader's locale, the query by bytes"),
    (
        "polars",
        r"remainder\(\[revenue\], (\(\[revenue\] / \[cost\]\)|round_to\(\[x\], 1\))\)",
        "'0.000000') for",
        "100 / 30 goes into 100, and 0.1 into 100, a whole number of times but for the last digit, and polars rounds to it",
    ),
    ("pandas", r"split_text\(", "Can only use .str", "a piece of text in a group with no text at all"),
]

# A fraction written as text, agreeing to twelve digits and not to the last.
DIGITS = "the last digits of a fraction as text"
# 0 left over from a divisor below 0 is -0 in some engines and 0 in others. The
# two are one number, so a remainder may part there. Rounding may not: the
# grammar's own promises that a small negative rounds to 0.
SIGN = "the sign of a 0 left over"
BYS = ["", " by [region]", " by [region, product]", " by [ok]"]
SORTED = "sort [ordered_on], [revenue] then "
CELL = "drop_missing [product] then widen name [product], value {} by [region]"


def held(e: str) -> str:
    """An expression in parentheses where something is about to stand beside it."""
    # Each call is taken out from the inside, so what stands between two is still seen.
    bare, before = e, None
    while bare != before:
        bare, before = re.sub(r"\([^()]*\)", "", bare), bare
    loose = re.search(r" (and|or|is|in|starts|ends|contains|[-+*/<>]=?) ", bare)
    return f"({e})" if loose or e.startswith("not ") else e


def sentences() -> list[tuple[str, str]]:
    """Every sentence, with the seat it is asking about."""
    out: OrderedDict[str, str] = OrderedDict()

    def ask(seat: str, body: str) -> None:
        start = "sales then add [d] as to_date([ordered_on]) then " if "[d]" in body else "sales then "
        out.setdefault(start + body, seat)

    for f, kind in SCALARS:
        p = held(f)
        made = f"add [k] as {f} then "
        ask("add", f"add [k] as {f}")
        ask("add by", f"add [k] as {f} by [region]")
        ask("two at once", f"add [k] as {f}, [m] as {f} by [region, product]")
        for c in ASKED[kind]:
            ask("keep", f"keep where {c.format(p)}")
            ask("keep, and", f"keep where [region] is not missing and {c.format(p)}")
            ask("when's test", f'add [k] as when({c.format(p)}, "a", otherwise "b")')
            ask("a column kept", f"{made}keep where {c.format('[k]')}")
            ask("a column in a when", f"{made}add [m] as when({c.format('[k]')}, 1, otherwise 0)")
        ask("when's answer", f"add [k] as when([revenue] >= 200, {f}, otherwise missing)")
        ask("when's otherwise", f"add [k] as when([revenue] >= 200, {f}, otherwise {f})")
        if kind in LOOKED_UP:
            ask("look_up", f'add [k] as look_up({f}, {LOOKED_UP[kind]}, "one", otherwise "other")')
        ask("fill_missing", f"fill_missing [{FILLED[kind]}] as {f}")
        for g in AGGREGATES[kind]:
            ask(f"in {g}, summarize", f"summarize [k] as {g}({f})")
            ask(f"in {g}, summarize by", f"summarize [k] as {g}({f}) by [region]")
            ask(f"in {g}, add", f"add [k] as {g}({f})")
            ask(f"in {g}, add by", f"add [k] as {g}({f}) by [region]")
            ask(f"in {g}, widen", CELL.format(f"{g}({f})"))
            ask(f"a column in {g}", f"{made}summarize [m] as {g}([k]) by [region]")
            ask(f"a column in {g}, add by", f"{made}add [m] as {g}([k]) by [region]")
        # The same function round a group's answer.
        g = re.sub(r"\[(\w+)\]", lambda m: f"largest([{m[1]}])", f)
        if g != f:  # a word read across a row has no column in brackets
            ask("round an aggregate, summarize", f"summarize [k] as {g}")
            ask("round an aggregate, summarize by", f"summarize [k] as {g} by [region]")
            ask("round an aggregate, add", f"add [k] as {g}")
            ask("round an aggregate, add by", f"add [k] as {g} by [region]")
            ask("round an aggregate, widen", CELL.format(g))
            ask("round an aggregate, when", f"add [k] as when([x] > 0, {g}, otherwise {g}) by [region]")
            ask("round an aggregate, look_up", f'add [k] as look_up([product], "Widget", missing, otherwise {g}) by [region]')
        for w in ["previous", "following", "latest"] + (["running_total"] if kind == "n" else []):
            ask(f"in {w}", f"{SORTED}add [k] as {w}({f})")
            ask(f"in {w} by", f"{SORTED}add [k] as {w}({f}) by [region]")
            ask(f"a column in {w} by", f"{SORTED}{made}add [m] as {w}([k]) by [region]")
        ask("a column in rank by", f"{SORTED}{made}add [m] as rank([k]) by [region]")
        if kind == "n":
            ask("a column in rolling by", f"{SORTED}{made}add [m] as rolling(average([k]), 2) by [region]")
            ask(
                "a column in arithmetic",
                f"{SORTED}{made}add [m] as [k] - previous([k]), [p] as [k] * 60, [q] as round_to([k], 1), [r] as [k] - 100",
            )
        if kind == "b":
            ask("a column in logic", f"{made}add [m] as not [k], [p] as [k] and [x] > 0, [q] as [k] or [x] > 0")
        ask("grouped by", f"{made}summarize [n] as row_count(), [t] as total([revenue]) by [k]")
        ask("sorted by", f"{made}sort [k], [revenue] then pick [k, revenue]")
        ask("sorted down by", f"{made}sort [k] descending, [revenue] missing first then pick [k, revenue]")
        ask("made distinct", f"{made}pick [region, k] then drop_duplicates")
        if kind != "w":  # a column named for a midnight is `2026-01-04` in dplyr
            ask("widened by", f"{made}drop_missing [k] then widen name [k], value total([revenue]) by [region]")
        for o in OUTER[kind]:
            ask(f"in {o}", "add [k] as " + o.replace("{}", p))

    for kind, columns in OF_ROWS.items():
        for c in columns:
            words = OF_ANY + (OF_NUMBERS if kind == "n" else []) + (["join_rows"] if kind == "t" else [])
            for g in words:
                call = f"{g}([{c}]{TOLD.get(g, '')})"
                start = SORTED if g in ("first", "last", "join_rows") else ""
                for by in BYS:
                    ask(f"add{by}", f"{start}add [k] as {call}{by}")
                    ask(f"summarize{by}", f"{start}summarize [k] as {call}{by}")
                    ask(f"summarize, beside a count{by}", f"{start}summarize [k] as {call}, [n] as row_count(){by}")
                    ask(f"is missing{by}", f"{start}add [k] as {call} is missing{by}")
                    if g not in ("unique_count", "join_rows"):
                        ask(f"compared{by}", f"{start}add [k] as [{c}] is {call}{by}")
                    ask(f"when's test{by}", f'{start}add [k] as when({call} is missing, "none", otherwise "some"){by}')
                    ask(f"when's answer{by}", f"{start}add [k] as when([x] > 0, {call}, otherwise missing){by}")
                ask("widen", start + CELL.format(call))
            for w in WINDOWS + (["running_total"] if kind == "n" else []):
                forms = [f"[{c}]"]
                forms += [f"[{c}], 2"] if w in ("previous", "following") else []
                forms += [f"[{c}] descending"] if w == "rank" else []
                for form in forms:
                    call = f"{w}({form})"
                    for by in BYS:
                        ask(f"add{by}", f"{SORTED}add [k] as {call}{by}")
                        ask(f"is missing{by}", f"{SORTED}add [k] as {call} is missing{by}")
                        ask(f"when's test{by}", f'{SORTED}add [k] as when({call} is missing, "none", otherwise "some"){by}')
                        ask(f"when's answer{by}", f"{SORTED}add [k] as when([x] > 0, {call}, otherwise missing){by}")
                        ask(f"a column dropped{by}", f"{SORTED}add [k] as {call}{by} then drop_missing [k]")
                        if w != "rank":
                            ask(f"compared{by}", f"{SORTED}add [k] as [{c}] is {call}{by}")
    for g in OF_NUMBERS + ["smallest", "largest"]:
        for n in (2, 3):
            for by in BYS:
                ask(f"rolling{by}", f"{SORTED}add [k] as rolling({g}([x]{TOLD.get(g, '')}), {n}){by}")
    for by in BYS:
        for g in ("first", "last"):
            for step in ("add", "summarize"):
                ask(f"a pick read a step later{by}", f"{SORTED}{step} [k] as {g}([revenue]){by} then add [m] as [k] > 150, [n] as [k] - 100")
        for e in PLACES:
            ask(f"a place{by}", f"{SORTED}add [k] as {e}{by}")
            ask(f"a place kept{by}", f"{SORTED}add [k] as {e}{by} then keep where [k] is not missing")
        for g in ["row_count()", "unique_count([product])", "unique_count([ok])", "total([cost])", "median([x])",
                  "smallest([cost])", "standard_deviation([x])", "percentile([x], 25)"]:
            for o in COUNTED:
                e = o.replace("{}", g)
                ask(f"counted, summarize{by}", f"summarize [k] as {e}{by}")
                ask(f"counted, add{by}", f"add [k] as {e}{by}")
                ask("counted, widen", CELL.format(e))
            if by:
                keys = by[4:].replace(", ", "], [")
                ask(
                    f"a count stepped{by}",
                    f"summarize [n] as {g}{by} then sort {keys} then add [m] as [n] - previous([n]), "
                    "[p] as [n] - 100, [q] as [n] * 1000000, [r] as previous([n]) - [n]",
                )
    return [(seat, body) for body, seat in out.items()]


def words_missing() -> list[str]:
    """The functions the engine has and no sentence here calls."""
    from god.run import _binary

    listed = subprocess.run([_binary(), "--vocabulary"], capture_output=True, text=True, check=True).stdout
    functions = [w for kind, w in (line.split()[:2] for line in listed.splitlines()) if kind in ("scalar", "aggregate", "window")]
    called = set(re.findall(r"\b([a-z_]+)\(", " ".join(body for _, body in sentences())))
    return [w for w in functions if w not in called]


def table(holed: bool):
    import pandas as pd

    rows = [list(r) for r in ROWS]
    if holed:
        for r, c in HOLES:
            rows[r][c] = None
    frame = pd.DataFrame(rows, columns=[c.split(":")[0] for c in COLUMNS.split(",")])
    for c in ("revenue", "cost", "x"):
        frame[c] = pd.to_numeric(frame[c])
    frame["at"] = pd.to_datetime(frame["at"])
    return frame


# The table is written with its kinds spelled out, because `read.csv` would read
# a code as a number; the answers go back the way `printed.py` reads them.
R_DRIVER = r"""
suppressMessages({library(dplyr, warn.conflicts = FALSE); library(tidyr, warn.conflicts = FALSE)})
Sys.setenv(TZ = "UTC")
args <- commandArgs(trailingOnly = TRUE)
sales <- read.csv(file.path(args[[1]], "sales.csv"), colClasses = "character", na.strings = "__god_missing__")
for (c in c("revenue", "cost", "x")) sales[[c]] <- as.numeric(sales[[c]])
sales$ok <- sales$ok == "True"
sales$at <- as.POSIXct(sales$at, tz = "UTC", format = "%Y-%m-%d %H:%M:%S")
for (code in sort(list.files(args[[2]], pattern = "^[0-9]+\\.R$", full.names = TRUE))) {
  out <- sub("\\.R$", ".csv", code)
  tryCatch({
    answer <- as.data.frame(eval(parse(text = paste(readLines(code, warn = FALSE), collapse = "\n"))))
    classes <- vapply(answer, function(x) class(x)[[1]], character(1))
    for (i in seq_along(answer)) if (inherits(answer[[i]], "POSIXct")) {
      answer[[i]] <- format(answer[[i]], "%Y-%m-%d %H:%M:%S", tz = "UTC")
    }
    con <- file(out, "w")
    writeLines(paste(classes, collapse = ","), con)
    write.csv(answer, con, row.names = FALSE, na = "__god_missing__")
    close(con)
  }, error = function(e) writeLines(paste0("ERROR ", conditionMessage(e)), sub("\\.csv$", ".err", out)))
}
"""


def differs(wanted, got) -> tuple[str, str] | None:
    """How an answer differs from the query's, or None. Rows are compared as a
    set: a sentence with no `sort` promises no order, and `printed.py` holds the
    corpus to the order where one is promised."""
    if isinstance(got, Exception):
        return "would not run", (str(got).splitlines() or [type(got).__name__])[0][:110]
    a, b = printed.as_rows(wanted), printed.as_rows(got)
    if a == b:
        return None
    if digits(a) == digits(b):
        return DIGITS, ""
    if unsigned(a) == unsigned(b):
        return SIGN, "0 for -0, or -0 for 0"
    if a[1] != b[1] and sorted(a[1]) == sorted(b[1]):
        return "differs", "the columns in another order"
    if a[1] != b[1]:
        return "differs", f"columns {[c for c in b[1] if c not in a[1]][:3]} for {[c for c in a[1] if c not in b[1]][:3]}"
    row = next(((p, q) for p, q in zip(a[0], b[0]) if p != q), (a[0][-1:], b[0][-1:]))
    return "differs", f"{row[1][-2:]} for {row[0][-2:]}"


def unsigned(rows_and_columns: tuple) -> tuple:
    """The same answer with every -0 in it written 0."""
    rows, columns = rows_and_columns
    return sorted(tuple("0.000000" if v == "-0.000000" else v for v in row) for row in rows), columns


def digits(rows_and_columns: tuple) -> tuple:
    """The same answer with every fraction in it, a text's and a column name's
    too, cut to twelve digits: R writes fifteen, and two libraries' logarithms
    part at the sixteenth."""
    rows, columns = rows_and_columns
    cut = lambda t: re.sub(r"\d+\.\d{9,}", lambda m: f"{float(m[0]):.12g}", t)  # noqa: E731
    return sorted(tuple(cut(v) for v in row) for row in rows), [cut(c) for c in columns]


def attempt(run):
    try:
        return run()
    except Exception as e:  # noqa: BLE001
        return e


def judged(chunk: list[tuple[int, str]]) -> tuple[Counter, list]:
    """One chunk of sentences through every printer but Spark's, on both tables."""
    warnings.filterwarnings("ignore")
    import duckdb
    import numpy as np
    import pandas as pd

    ran: Counter = Counter()
    found = []
    code = {n: {b: printed.render(s, b, [COLUMNS]) for b in ("sql", "pandas", "polars", "dplyr")} for n, s in chunk}
    use_r = printed.have_r()
    for holed in (False, True):
        frame = table(holed)
        # One connection for the chunk: opening one costs more than the query.
        duck = duckdb.connect()
        duck.execute("SET threads = 1")
        duck.register("sales", frame)
        wanted = {n: attempt(lambda n=n: duck.execute(code[n]["sql"]).fetch_df()) for n, _ in chunk if code[n]["sql"]}
        ran["not a sentence"] += len(chunk) - len(wanted)
        for n in [n for n, w in wanted.items() if isinstance(w, Exception)]:
            found.append(("the query", n, holed, "would not run", str(wanted.pop(n)).splitlines()[0][:110]))
        answers: dict[str, dict[int, object]] = {}
        scope = {"pd": pd, "np": np, "sales": frame}
        answers["pandas"] = {n: attempt(lambda: eval(code[n]["pandas"], dict(scope))) for n in wanted if code[n]["pandas"]}
        scope["sales"] = frame.convert_dtypes()
        answers[printed.NULLABLE] = {n: attempt(lambda: eval(code[n]["pandas"], dict(scope))) for n in wanted if code[n]["pandas"]}
        try:
            import polars as pl

            wide = pl.from_pandas(frame)
            answers["polars"] = {n: attempt(lambda: eval(code[n]["polars"], {"pl": pl, "sales": wide}).to_pandas()) for n in wanted if code[n]["polars"]}
        except ImportError:
            pass
        if use_r:
            with tempfile.TemporaryDirectory(prefix="god-grid-") as tmp:
                scratch = Path(tmp) / "sentences"
                scratch.mkdir()
                written = frame.assign(at=frame["at"].dt.strftime("%Y-%m-%d %H:%M:%S"))
                written.to_csv(Path(tmp) / "sales.csv", index=False, na_rep=printed.MISSING)
                asked = {n: code[n]["dplyr"] for n in wanted if code[n]["dplyr"]}
                answers["dplyr"] = printed.dplyr_answers(asked, Path(tmp), scratch, R_DRIVER)
        for printer, given in answers.items():
            ran[printer] += len(given)
            for n, got in given.items():
                how = differs(wanted[n], got)
                if how:
                    found.append((printer, n, holed, *how))
    return ran, found


def judged_on_spark(chunk: list[tuple[int, str]]) -> tuple[Counter, list]:
    """The same for printed PySpark and Spark's own query, on the table with
    holes, which has every value the whole one has but a few."""
    warnings.filterwarnings("ignore")
    import pandas as pd
    from pyspark.sql import Window
    from pyspark.sql import functions as F
    from pyspark.sql import types as T

    # Spark writes a page for each query that stops, and `differs` says it in a line.
    logging.getLogger("SQLQueryContextLogger").setLevel(logging.CRITICAL + 1)
    spark = printed.spark_session()
    spark.sparkContext.setLogLevel("OFF")
    frame = table(True)
    kinds = {"text": T.StringType(), "number": T.DoubleType(), "truth": T.BooleanType(), "timestamp": T.TimestampType()}
    schema = T.StructType([T.StructField(n, kinds[k]) for n, k in (c.split(":") for c in COLUMNS.split(","))])

    def plain(v, kind):
        if v is None or pd.isna(v):
            return None
        return float(v) if kind == "number" else pd.Timestamp(v).to_pydatetime() if kind == "timestamp" else v

    each = [c.split(":")[1] for c in COLUMNS.split(",")]
    rows = [tuple(plain(v, k) for v, k in zip(r, each)) for r in frame.itertuples(index=False)]
    sales = spark.createDataFrame(rows, schema).cache()
    sales.createOrReplaceTempView("sales")
    ran: Counter = Counter()
    found = []
    for n, s in chunk:
        query = printed.render(s, "sql", [COLUMNS])
        wanted = attempt(lambda: printed.query_answer(query, {"sales": frame})) if query else None
        if wanted is None or isinstance(wanted, Exception):
            continue
        runs = {
            "pyspark": lambda code: eval(code, {"F": F, "Window": Window, "sales": sales}).toPandas(),
            "spark": lambda code: spark.sql(code).toPandas(),
        }
        for printer, run in runs.items():
            code = printed.render(s, printer, [COLUMNS])
            if code is None:
                continue
            ran[printer] += 1
            how = differs(wanted, attempt(lambda: run(code)))
            if how:
                found.append((printer, n, True, *how))
    return ran, found


def main() -> int:
    missing = words_missing()
    if missing:
        print(f"no sentence here calls {', '.join(missing)}: put it in the tables at the top of this file")
        return 1
    if "--words" in sys.argv:
        print("every function the engine has is in the grid")
        return 0

    asked = sentences()
    numbered = [(n, body) for n, (_, body) in enumerate(asked)]
    workers = max(1, (os.cpu_count() or 4) - 2)
    parts = workers * 2
    ran: Counter = Counter()
    found = []
    with ProcessPoolExecutor(workers) as pool:
        for r, f in pool.map(judged, [numbered[i::parts] for i in range(parts)]):
            ran += r
            found += f
    if "--spark" in sys.argv:
        # A JVM each, so three and not one for every core.
        with ProcessPoolExecutor(3) as pool:
            for r, f in pool.map(judged_on_spark, [numbered[i::3] for i in range(3)]):
                ran += r
                found += f

    used = set()
    groups: OrderedDict[tuple, list] = OrderedDict()
    lived_with: Counter = Counter()
    parted: Counter = Counter()  # by printer and why
    for printer, n, holed, how, what in sorted(found, key=lambda f: (f[0], f[1])):
        body = asked[n][1]
        if how == DIGITS or (how == SIGN and "remainder(" in body):
            parted[printer, how] += 1
            continue
        known = next((k for k in KNOWN if re.match(k[0], printer) and re.search(k[1], body) and k[2] in what), None)
        if known:
            used.add(known)
            lived_with[known] += 1
            continue
        groups.setdefault((printer, how, what if how == "would not run" else asked[n][0]), []).append((body, holed, what))
    for (printer, how, about), cases in groups.items():
        print(f"  {printer} {how}, {len(cases)} times: {about}")
        for body, holed, what in cases[:2]:
            print(f"      {body}\n        {'with holes' if holed else 'whole'}: {what}")
    print(f"\n{len(asked)} sentences, {ran.pop('not a sentence', 0) // 2} of them refused by the grammar")
    for printer, n in ran.items():
        print(f"{printer}: {n} run, {sum(len(c) for k, c in groups.items() if k[0] == printer)} wrong")
    for (printer, why), n in parted.items():
        print(f"known, {printer}, {n} times: {why}")
    for known, n in lived_with.items():
        print(f"known, {known[0]}, {n} times: {known[3]}")
    for known in KNOWN:
        if known not in used:
            print(f"no longer seen, take it off the list: {known[0]}, {known[3]}")
            groups.setdefault(("list", "stale", known[3]), [])
    if "--spark" not in sys.argv:
        print("Spark was not asked: add --spark. A skip is not a pass.")
    return 1 if groups else 0


if __name__ == "__main__":
    raise SystemExit(main())
