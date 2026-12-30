"""The Python launcher, checked against the rows that come back.

Run from the repository root::

    GOD_CLI=target/release/god-cli python3 py-pkg/god/tests/test_basic.py

**Every assertion is about the frame**, not about the SQL that produced it.
A query can be exactly what was expected and the answer still wrong, and a suite
built on proxies passes for years while the thing it covers is broken.
"""

import contextlib
import copy
import io
import os
import doctest
import importlib
import pathlib
import pickle
import runpy
import inspect
import linecache
import math
import re
import shutil
import sys
import tempfile
import time
import warnings
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import numpy as np  # noqa: E402
import pandas as pd  # noqa: E402

import god  # noqa: E402
from god import GodError  # noqa: E402

passed = 0
failed = 0


def check(label, actual, expected):
    global passed, failed
    if actual == expected:
        passed += 1
        print(f"  ok    {label}")
    else:
        failed += 1
        print(f"  FAIL  {label}\n        wanted: {expected!r}\n        got:    {actual!r}")


def check_error(label, thunk, fragment):
    """Refusal cases hold thunks, not values.

    A table taking a *value* never sees an error raised while the argument is
    being built — the failure happens before the driver is called, and the case
    silently tests nothing.
    """
    global passed, failed
    try:
        thunk()
    except Exception as e:
        if fragment in str(e):
            passed += 1
            print(f"  ok    {label}")
        else:
            failed += 1
            print(f"  FAIL  {label}\n        wanted a message containing: {fragment}\n        got: {e}")
        return
    failed += 1
    print(f"  FAIL  {label}\n        it was accepted, and should not have been")


def _message_of(thunk):
    """The words of the refusal `thunk` meets, or "" where it is accepted."""
    try:
        thunk()
    except GodError as refusal:
        return str(refusal)
    return ""


def _unread(thunk):
    """The same asked where Python kept no source: in `exec`, and at a prompt before Python 3.13."""
    god.line._asking = True
    try:
        return thunk()
    finally:
        god.line._asking = False


# The same fixture the Rust and R suites use, so the three can be compared by eye.
sales = pd.DataFrame(
    {
        "region": ["West", "West", "West", "West", "East"],
        "product": ["Widget", "Widget", "Gadget", "Gadget", "Widget"],
        "revenue": [100.0, 200.0, 300.0, 150.0, 500.0],
        "cost": [40.0, 50.0, 100.0, 50.0, 100.0],
    }
)

print("\nthe pipeline, end to end")

answer = god.run(
    """
sales
  then keep where [region] is "West"
  then add [margin] as [revenue] - [cost]
  then summarize [margin] as total([margin]), [orders] as row_count() by [product]
  then sort [margin] descending
  then take 10
"""
)

check("columns come back in the grammar's order", list(answer.columns), ["product", "margin", "orders"])
check("two products survive the filter", len(answer), 2)
check("Gadget totals 300 and sorts first", list(answer["margin"]), [300.0, 210.0])
check("each product had two orders", [int(n) for n in answer["orders"]], [2, 2])
check("Gadget first, Widget second", list(answer["product"]), ["Gadget", "Widget"])

print("\nthe table is found where you are standing")


def in_a_function():
    elsewhere = pd.DataFrame({"a": [3.0, 1.0, 2.0]})
    return len(god.run("elsewhere then take 2"))


check("a table in a local scope needs no naming", in_a_function(), 2)
check(
    "a table can be passed by name",
    list(god.run("t then take 1", t=pd.DataFrame({"a": [1.0]}))["a"]),
    [1.0],
)

# A name with a space is written col["order date"], and the whole trip has to
# survive it: the sentence, the schema handed to the engine, and the query.
# The R launcher shipped a quoting defect exactly here, so both suites pin it.
spaced = pd.DataFrame({"order date": ["2026-01-02", "2026-01-05"], "total": [40, 90]})
check(
    "a column named with a space survives the launcher",
    list(god.collect(spaced >> god.keep(god.col["order date"] > "2026-01-03"))["total"]),
    [90],
)

# **A column's name reaches the engine whole**, the R suite's checks on the same
# names. A header written `id, revenue` gives pandas a column called
# ` revenue`; it was described as `revenue`, passed the check, and then failed
# in the engine, a sentence that checked and did not run.
odd = pd.DataFrame({" revenue": [10, 20], "price (USD, net)": [5, 7],
                    "a=b": [1, 0], "x:y": [3, 4]})
check("a table whose names hold , = : and a leading space is described",
      len(god.collect(odd >> god.take(2))), 2)
check("and names holding = and : can be named",
      (len(god.collect(odd >> god.keep(god.col["a=b"] == 1))),
       len(god.collect(odd >> god.keep(god.col["x:y"] > 3)))),
      (1, 1))
check_error("a misspelling near a name that needs quotes suggests the quotes",
            lambda: god.collect(odd >> god.keep(god.col.revenue > 15)),
            'Did you mean `col[" revenue"]`?')
# 2026-12-22: the word written as a function in the text form was told there is
# no such function. It is shown where the word goes.
check_error("contains() in the text form is shown where its word goes",
            lambda: god.run('sales then keep where contains([product], "dge")', sales=sales),
            'this question about text is written `[product] contains "dge"`')
# 2026-12-22: the slips most often made with a condition.
check_error("one = where == was meant is shown the ==",
            lambda: sales >> god.keep(region="West"),
            "`==` asks whether two values are the same: keep(col.region == \"West\")")
check_error("beside another condition, and with several values",
            lambda: sales >> god.keep(god.col.revenue > 100, region=["West", "East"]),
            'keep((col.revenue > 100) & is_in(col.region, "West", "East"))')
check_error("a comparison with no parentheses beside `&` is shown them",
            lambda: sales >> god.keep(god.col.revenue > 100 & god.col.cost < 50),
            "Python reads `&` before `>`, so each question needs parentheses of its own: `(god.col.revenue > 100) & (god.col.cost < 50)`")
check_error("and where the line cannot be read, the rule with an example",
            lambda: _unread(lambda: sales >> god.keep(god.col.revenue > 100 & god.col.cost < 50)),
            "each comparison in its own parentheses, as in `(col.revenue > 100) & (col.cost < 50)`")
# **And every one of them can be named** (§2.3), the R suite's same checks.
check("a name with a space at its start, or a comma, is written in quotes",
      (odd >> god.keep(god.col[" revenue"] > 15) >> god.pick(god.col["price (USD, net)"])).written(),
      'odd\n  then keep where ([" revenue"] > 15)\n  then pick ["price (USD, net)"]')
check("and the pipeline runs on them",
      god.collect(odd >> god.keep(god.col[" revenue"] > 15)
                  >> god.pick(god.col["price (USD, net)"])).iloc[0, 0],
      7)
check("a new column's name is quoted the same way",
      list(god.collect(odd >> god.add(**{"net, after": god.col["price (USD, net)"] * 2})
                       >> god.rename(**{"gross, before": god.col[" revenue"]})
                       >> god.pick(god.col["gross, before"], god.col["net, after"])).columns),
      ["gross, before", "net, after"])
# The engine trims Unicode's whitespace, so a name ending in a no-break space
# is quoted, as the R suite checks of R's binding.
spaced = pd.DataFrame({"x": [1], "x\u00a0": [2]})
check("a name ending in a no-break space is written in quotes, and named",
      ((spaced >> god.pick(god.col["x\u00a0"])).written(),
       god.collect(spaced >> god.pick(god.col["x\u00a0"])).iloc[0, 0]),
      ('spaced\n  then pick ["x\u00a0"]', 2))
check_error("two columns with one name are refused",
            lambda: god.collect(pd.DataFrame([[1, 2]], columns=["x", "x"]) >> god.take(1)),
            "two columns called `x`")
check_error("and a table passed by name is named in the refusal",
            lambda: god.run("dup then take 1", dup=pd.DataFrame([[1, 2]], columns=["x", "x"])),
            "the table `dup` has two columns called `x`")

# 2026-12-05: the engine reads a table's columns and never its index, so a
# pandas index holding data, a named one or one of several levels, was lost
# without a word. Row positions are not data and pass as before.
print("\na pandas index that holds data is refused where the table arrives")
by_region = sales.set_index("region")
check_error("a named index is refused at >>, with the reader's own names",
            lambda: by_region >> god.take(1),
            "the table `by_region` has `region` in its index, and god reads only a table's columns, so it "
            "would be lost without a word. `by_region.reset_index()` makes the index a column")
by_both = sales.set_index(["region", "product"])
check_error("an index of several levels names every one",
            lambda: by_both >> god.take(1),
            "the table `by_both` has `region` and `product` in its index, and god reads only a table's "
            "columns, so they would be lost without a word. `by_both.reset_index()` makes the index columns")
check_error("a groupby answer is one",
            lambda: god.run("totals then take 1", totals=sales.groupby("region").sum(numeric_only=True)),
            "the table `totals` has `region` in its index")
_indexed_products = pd.DataFrame({"product": ["Widget"], "maker": ["Acme"]}).set_index("product")
check_error("and a table a join brings is asked too",
            lambda: sales >> god.join(_indexed_products, by=god.col.product),
            "has `product` in its index")
check_error("a table passed under another name is told the reader's own name for it",
            lambda: god.run("s then take 1", s=by_region),
            "the table `s` has `region` in its index, and god reads only a table's columns, so it would be "
            "lost without a word. `by_region.reset_index()` makes the index a column")
check("the positions a filter leaves are not data, and pass",
      len(god.collect(sales[sales.revenue > 100] >> god.pick(god.col.region))), int((sales.revenue > 100).sum()))
check("and the fix it names answers, with the index as a column",
      list(god.collect(by_region.reset_index() >> god.take(1)).columns)[0], "region")
# 2026-12-06: a level that is a column too holds nothing that would be lost,
# and was refused, with a fix pandas refuses: `reset_index()` will not insert
# a column that is there already.
region_kept = sales.set_index("region", drop=False)
check("an index that is a column too is read, as it was before the refusal",
      list(god.collect(region_kept >> god.keep(god.col.region == "East"))["revenue"]), [500.0])
# The shape pandas 2's `groupby("region").apply(...)` answers with: the
# grouping column kept, and the row positions beside it in the index.
grouped_kept = sales.copy()
grouped_kept.index = pd.MultiIndex.from_arrays([sales["region"], sales.index], names=["region", None])
check("and so is a grouping column kept, with the row positions beside it",
      len(god.collect(grouped_kept >> god.take(10))), 5)
part_kept = sales.set_index("region", drop=False).set_index("product", append=True)
check_error("a level that is not a column is named alone, with a fix that pastes",
            lambda: part_kept >> god.take(1),
            "the table `part_kept` has `product` in its index, and god reads only a table's columns, so it "
            'would be lost without a word. `part_kept.reset_index("product")` makes that level a column')
check("and the fix it names answers",
      list(god.collect(part_kept.reset_index("product") >> god.take(1)).columns),
      ["product", "region", "revenue", "cost"])
# 2026-12-06: a level was let through wherever its name was a column's, and
# an unnamed level beside it wherever it had no name, so an index named
# `region` holding other values, and a level of text with no name, were lost
# without a word. A level goes through only where it holds the column's own
# values, and an unnamed one only where it holds row positions.
renamed_away = sales.copy()
renamed_away.index = pd.Index(["a", "b", "c", "d", "e"], name="region")
check_error("an index named as a column but holding other values is refused, with a fix that pastes",
            lambda: renamed_away >> god.take(1),
            "the table `renamed_away` has `region` in its index, and god reads only a table's columns, so it "
            'would be lost without a word. `renamed_away.reset_index(names="region_index")` makes the index a '
            "column, named apart from the column `region` the table has already")
check("and the fix it names answers, keeping both",
      list(god.collect(renamed_away.reset_index(names="region_index") >> god.take(1)).columns),
      ["region_index", "region", "product", "revenue", "cost"])
labelled = sales.copy()
labelled.index = pd.MultiIndex.from_arrays([["v", "w", "x", "y", "z"], sales["region"]], names=[None, "region"])
check_error("a level with no name that holds data is refused beside a column's level",
            lambda: labelled >> god.take(1),
            "the table `labelled` has a level with no name in its index, and god reads only a table's columns, so "
            "it would be lost without a word. `labelled.reset_index(0)` makes that level a column")
check("and the fix it names answers",
      list(god.collect(labelled.reset_index(0) >> god.take(1)).columns),
      ["level_0", "region", "product", "revenue", "cost"])
both_named = sales.copy()
both_named.index = pd.MultiIndex.from_arrays([sales["region"], sales["product"]], names=["region", "region"])
check_error("a level sharing its name with another is reset by its place, under a name of its own",
            lambda: both_named >> god.take(1),
            '`both_named.reset_index(1, names=["region", "region_index"])` makes that level a column')
check("and that fix answers too",
      list(god.collect(both_named.reset_index(1, names=["region", "region_index"]) >> god.take(1)).columns),
      ["region_index", "region", "product", "revenue", "cost"])
# The rows a groupby kept, from a table of row positions: whole numbers, each
# once, in any order.
kept_rows = sales.copy()
kept_rows.index = pd.MultiIndex.from_arrays([sales["region"], [4, 0, 2, 1, 3]], names=["region", None])
check("row positions in any order beside a column's level are still passed over",
      len(god.collect(kept_rows >> god.take(10))), 5)

# 2026-12-24: an index of labels with no name was passed over in silence, and so
# the people were gone from the answer. It is a note, as R's row names are.
print("\nlabels in an index with no name are said, with the line that keeps them")


def _noted(ask) -> list[str]:
    with warnings.catch_warnings(record=True) as said:
        warnings.simplefilter("always")
        ask()
    return [str(w.message) for w in said if w.category is god.GodNote]


heights = pd.DataFrame({"cm": [165, 170]}, index=["Ada", "Ben"])
check("labels the answer will not have are said, with the line that keeps them",
      _noted(lambda: god.collect(heights >> god.take(1))),
      ["note: `heights` has labels in its index, such as `Ada`. god reads only a table's columns, so the "
       'answer does not have them. To keep them, make them a column: heights = heights.reset_index(names="name")'])
check("in the text form too, where it was passed under another name",
      ["heights = heights.reset_index" in note for note in _noted(lambda: god.run("p then take 1", p=heights))], [True])
check("a table the reader gave no name is called the table",
      [note.startswith("note: the table has labels") and "your_data = " in note
       for note in _noted(lambda: god.collect(sales[["revenue"]].T >> god.take(1)))], [True])
check("the table a `join` brings is asked too",
      len(_noted(lambda: god.collect(pd.DataFrame({"cm": [165]}) >> god.join(heights, by=god.col.cm)))), 1)
titled = heights.assign(name=["x", "y"])
check("the column has a name no other column has",
      ['titled.reset_index(names="name_1")' in note for note in _noted(lambda: god.collect(titled >> god.take(1)))], [True])
check("a summary has rows of its own, and nothing is said",
      _noted(lambda: god.collect(heights >> god.summarize(tallest=god.largest(god.col.cm)))), [])
labelled_too = heights.assign(name=heights.index)
check("nor once the labels are a column", _noted(lambda: god.collect(labelled_too >> god.take(1))), [])
check("nor of row positions, as a filter leaves them or `concat` repeats them",
      _noted(lambda: (god.collect(sales[sales["revenue"] > 100] >> god.take(1)),
                      god.collect(pd.concat([sales, sales]) >> god.take(1)))), [])

print("\npandas' own types reach the grammar")

typed = pd.DataFrame(
    {
        "when": pd.to_datetime(["2026-01-01", "2026-06-01"]),
        "flag": [True, False],
        "label": ["a", "b"],
        "n": [1.5, 2.5],
    }
)

check("a boolean column compares against yes", len(god.run('typed then keep where [flag] is yes')), 1)
check("a text column compares against text", len(god.run('typed then keep where [label] is "a"')), 1)
check("a number column compares against a number", len(god.run("typed then keep where [n] > 2")), 1)
check_error(
    "comparing a number column to text is refused",
    lambda: god.run('typed then keep where [n] is "a"'),
    "can never match",
)
check_error(
    "totalling a text column is refused",
    lambda: god.run("typed then summarize [x] as total([label])"),
    "works on numbers",
)

# **A table goes to the engine as it is** (2026-12-26). DuckDB reads pandas' own text where it lies,
# as it does numbers and times. As Arrow's, a table with text and a length of time in it stopped the
# query, and a time in a zone lost its zone.
from god.rows import _handed as _road  # noqa: E402
check("a table goes to the engine as it is", [_road(t) is t for t in (typed, typed.astype({"label": object}), typed[["n"]].copy())], [True] * 3)
_beside_text = pd.DataFrame({
    "label": ["b", "a"], "n": [1, 2], "took": pd.Series(pd.to_timedelta([90, None], unit="s")), "at": pd.to_datetime(["2026-01-05 10:11", None]).tz_localize("UTC"),
})
_sorted = god.run("t then sort [label] then add [longest] as largest([took]), [latest] as largest([at])", t=_beside_text)
check("a length of time and a time in a zone stand beside text",
      ([str(v) for v in _sorted.took], str(_sorted.longest[0]), str(_sorted["at"][1]), str(_sorted.latest[0])),
      (["NaT", "0 days 00:01:30"], "0 days 00:01:30", "2026-01-05 10:11:00+00:00", "2026-01-05 10:11:00+00:00"))
if importlib.util.find_spec("pyarrow"):
    import pyarrow as _pa

    _of_arrow = pd.DataFrame({"n": pd.array([1, None], dtype=pd.ArrowDtype(_pa.int64())), "x": [1.5, None]})
    check("and one with a column of Arrow's kinds goes as Arrow's", (type(_road(_of_arrow)).__name__, _road(_of_arrow)["x"].null_count), ("Table", 1))

# **A categorical goes to the engine as the values it holds** (2026-12-08).
# DuckDB reads a pandas categorical as an ENUM and sorted it by its categories,
# but only on the road without Arrow: with a column of pandas' text type beside
# it, the same column was sorted by its letters. Now both roads, and R's
# factor, sort it as text.
_leveled = pd.DataFrame({"f": pd.Categorical(["b", "a", "c", "a"], categories=["c", "b", "a"])})
_beside = _leveled.assign(t=pd.Series(["w", "x", "y", "z"], dtype="string"))
check("a categorical sorts by its letters, on either road",
      (list(god.collect(_leveled >> god.sort(god.col.f)).f),
       list(god.collect(_beside >> god.sort(god.col.f)).f),
       god.collect(_leveled >> god.summarize(low=god.smallest(god.col.f))).low[0]),
      (["a", "a", "b", "c"], ["a", "a", "b", "c"], "a"))
check("and the frame held keeps its categories", list(_leveled.f.cat.categories), ["c", "b", "a"])
# A categorical is described by what it holds: one of numbers is a number, and
# a polars one is text, where they had been text and unknown.
_counted = pd.DataFrame({"n": pd.Categorical([1, 2, None])})
check("a categorical of numbers is a number",
      list(god.collect(_counted >> god.add(m=god.col.n * 2)).m.astype("Float64").fillna(-1)),
      [2.0, 4.0, -1.0])
try:
    import polars as _pl
    import pyarrow  # noqa: F401  (DuckDB reads a polars table through it)
    _pc = _pl.DataFrame({"f": ["b", "a"], "n": [1, 2]}).with_columns(_pl.col("f").cast(_pl.Categorical))
    check("a polars categorical is text",
          list(god.collect(_pc >> god.pick(god.where(god.kind == "text"))).columns), ["f"])
    _pe = _pl.DataFrame({"f": ["b", "a"]}, schema={"f": _pl.Enum(["b", "c", "a"])})
    check("and an Enum comes back with its order",
          (list(god.collect(_pe >> god.take(2)).f.cat.categories), god.collect(_pe >> god.take(2)).f.cat.ordered), (["b", "c", "a"], True))
except ImportError:
    print("  skip: a polars categorical (polars or pyarrow is not installed)")

# **What a sentence only carried comes back with the order it had** (2026-12-25). A plot
# drew Friday first, because `keep` gave plain text. Which columns are carried is the
# engine's to say, and `god-core/tests/carried.rs` holds it to every step.
_week = pd.CategoricalDtype(["Mon", "Tue", "Fri"], ordered=True)
weekday_visits = pd.DataFrame({"day": pd.Series(["Fri", None, "Mon"], dtype=_week), "n": [1, 2, 3]})
later_visits = pd.DataFrame({"day": pd.Series(["Tue"], dtype=_week), "n": [9]})
_order = lambda plan, name="day": (lambda c: (list(c.cat.categories), c.cat.ordered) if str(c.dtype) == "category" else str(c.dtype))(god.collect(plan)[name])
_kept = (["Mon", "Tue", "Fri"], True)
check("a category that is only carried keeps its order",
      [_order(weekday_visits >> god.keep(god.col.n > 1)), _order(weekday_visits >> god.rename(weekday=god.col.day), "weekday"),
       _order(weekday_visits >> god.summarize(n=god.total(god.col.n), by=god.col.day)), _order(weekday_visits >> god.keep(god.col.n > 9))], [_kept] * 4)
check("and its values and its holes", god.collect(weekday_visits >> god.take(3)).day.astype(object).where(weekday_visits.day.notna(), None).tolist(), ["Fri", None, "Mon"])
check("a column that a step makes is text", _order(weekday_visits >> god.add(day=god.upper(god.col.day))), "str" if pd.__version__ >= "3" else "object")
check("rows of two tables keep an order that both have", _order(weekday_visits >> god.add_rows(later_visits)), _kept)
check("and have none where the two differ",
      _order(weekday_visits >> god.add_rows(later_visits.assign(day=later_visits.day.cat.reorder_categories(["Fri", "Tue", "Mon"])))) == _kept, False)
check("nor where one is plain text", _order(weekday_visits >> god.add_rows(pd.DataFrame({"day": ["Holiday"], "n": [9]}))) == _kept, False)
check("the text form gives the same", _order(weekday_visits >> god.take(2)) == (lambda c: (list(c.cat.categories), c.cat.ordered))(god.run("v then take 2", v=weekday_visits).day), True)

# **An answer made of the reader's own rows takes them from the reader's table** (2026-12-25).
# Which columns are is the engine's to say, and `god-core/tests/places.rs` holds that to every
# step. Here the same sentences are answered both ways, and have to agree in every value and
# every kind of column.
print("\nan answer is put together from the reader's own rows")
_engine, _rows_of, _program = (importlib.import_module(f"god.{name}") for name in ("run", "rows", "engine"))
_n = 300
_some = lambda values: pd.Series([None if i % 5 == 0 else v for i, v in enumerate(values)])
kinds = pd.DataFrame({
    "n": range(_n), "small": np.arange(_n).astype("int16"), "whole": np.arange(_n).astype("uint64"), "part": np.arange(_n).astype("float32"),
    "holes": _some(np.arange(_n) * 1.5), "yes": np.arange(_n) % 3 == 0, "text": _some([f"é{i}" for i in range(_n)]).astype("str"),
    "held": _some([f"o{i}" for i in range(_n)]).astype(object), "maybe": _some(range(_n)).astype("Int64"), "at": pd.date_range("2026-01-01", periods=_n, freq="h"),
    "day": pd.Categorical([["Mon", "Tue", None][i % 3] for i in range(_n)], categories=["Tue", "Mon"], ordered=True), "k, %\t": range(_n),
}, index=range(_n, 0, -1))
seen = pd.DataFrame({"n": [3, 3, 5, 900], "by_whom": ["x", None, "z", "w"]})
_shown = lambda t: [(name, str(t[name].dtype), [repr(v) for v in t[name]]) for name in t]


def _both_ways(sentence):
    own, piece = _engine._own, _rows_of._PIECE
    # In pandas 2's text the reader's own `nan` is given back, and a query says `None`.
    shown = lambda t: [(name, kind, ["None" if v == "nan" and kind == "object" else v for v in said]) for name, kind, said in _shown(t)]
    try:
        _rows_of._PIECE = 7
        from_places = god.run(sentence, kinds=kinds, seen=seen)
        _engine._own = lambda *asked, **how: []
        return shown(from_places), shown(god.run(sentence, kinds=kinds, seen=seen))
    finally:
        _engine._own, _rows_of._PIECE = own, piece


for _sentence in ("kinds", "kinds then keep where [n] > 100", "kinds then keep where [n] > 999", "kinds then sort [holes] descending, [n]",
                  "kinds then add [n] as [n] * 2, [again] as [day]", "kinds then rename [m] as [n], [when] as [at] then pick all_but [held]",
                  "kinds then sort [n] descending then take 2 by [day]", "kinds then join seen by [n] then sort [n], [by_whom]",
                  'kinds then join seen by [n] unmatched "none" then sort [n], [by_whom]', 'kinds then join seen by [n] unmatched "both" then sort [n], [by_whom]',
                  "kinds then drop_missing [text] then sort [n] then add [r] as running_total([holes]) by [day]"):
    check(f"the same from places as whole: {_sentence}", *_both_ways(_sentence))
_answer = god.collect(kinds >> god.add(m=god.col.n * 2))
_answer.loc[0, "holes"], _answer.loc[1, "text"], _answer.loc[2, "m"] = -1.0, "changed", 7
check("an answer can be changed, a column that the sentence made too", (_answer.holes[0], _answer.text[1], _answer.m[2]), (-1.0, "changed", 7))
check("and that changes no table of the reader's", (-1.0 in set(kinds.holes), "changed" in set(kinds.text)), (False, False))
# pandas 2 keeps text as Python's own objects, which pandas 3 gives back as its own kind of text.
_loose = pd.DataFrame({"n": range(4), "x": pd.Series(["a", 1, None, 2.5], dtype=object), "y": pd.Series(["b", None, "", "é"], dtype=object)})
check("a column of Python objects comes back as the text the engine read",
      [[v if isinstance(v, str) else None for v in god.run("t then keep where [n] > 0", t=_loose)[c]] for c in ("x", "y")] + [[type(v) for v in god.run("t then take 1", t=_loose).x]], [["1", None, "2.5"], [None, "", "é"], [str]])
check("and as nothing where a row has no partner", [v if isinstance(v, str) else None for v in god.run("kinds then pick [n] then take 5 then join t by [n] then sort [n]", kinds=kinds, t=_loose).y], ["b", None, "", "é", None])
_strange = kinds.assign(odd=[1j] * _n, listed=[[i] for i in range(_n)])
check("a column that no engine takes is no matter where the sentence never reads it",
      list(god.collect(_strange >> god.keep(god.col.n > 297) >> god.pick(god.col.n)).n), [298, 299])
check_error("and is one where it does", lambda: god.collect(_strange >> god.pick(god.col.odd)), "DuckDB could not take the table")

# **A row stays where the reader's table has it until a sentence sorts** (2026-12-25).
_n = 6000
rides = pd.DataFrame({"id": range(_n), "zone": [str(i * 7919 % 501) for i in range(_n)]})
zones = pd.DataFrame({"zone": [str(i * 13 % 501) for i in range(501)], "size": range(501)})
for _name, _made in (("pandas", lambda t: t), ("polars", lambda t: importlib.import_module("polars").from_pandas(t)),
                     ("Arrow", lambda t: importlib.import_module("pyarrow").Table.from_pandas(t))):
    try:
        rides_held, zones_held = _made(rides), _made(zones)
    except ImportError:
        print(f"  skip  rows of a table of {_name} (not installed)")
        continue
    check(f"rows of a table of {_name} stay in their places",
          [list(god.collect(plan).id) == list(range(_n)) for plan in (
              rides_held >> god.add(usual=god.average(god.col.id), by=god.col.zone), rides_held >> god.join(zones_held, by=god.col.zone),
              rides_held >> god.keep(god.matching(zones_held, by=god.col.zone)))], [True] * 3)
# **Rows that a step adds stand behind them** (2026-12-27): the other table's in its order, and new
# combinations smallest first. A `sort` holds past the step that takes its column away.
_col, _ids = god.col, list(range(_n))
rides["day"] = [i * 31 % 40 for i in range(_n)]
_far = pd.concat([zones, pd.DataFrame({"zone": [f"far {i}" for i in range(300)], "size": range(900, 600, -1)})])
_both = god.collect(rides >> god.join(_far, by=_col.zone, unmatched="both"))
check("a join that keeps both tables puts the other table's rows behind this table's",
      [list(_both.id[:_n]) == _ids, _both.id[_n:].isna().sum(), list(_both["size"][_n:]) == list(range(900, 600, -1))], [True, 300, True])
_late = pd.DataFrame({"id": range(_n + 300, _n, -1), "zone": [str(i) for i in range(300)], "day": 7})
check("added rows stand behind the others, and stay there",
      list(god.collect(rides >> god.add_rows(_late) >> god.add(usual=god.average(_col.id), by=_col.zone)).id) == _ids + list(_late.id), True)
_seats = pd.DataFrame({"id": range(1, 7), "hall": [3, 1, 3, 2, 1, 2], "row": [2, 2, 1, 1, 3, 3]})
_seats = god.collect(_seats >> god.add_combinations(_col.hall, _col.row))
check("and so do new combinations, smallest first", [list(_seats.id[:6]), list(_seats.hall), list(_seats.row)],
      [list(range(1, 7)), [3, 1, 3, 2, 1, 2, 1, 2, 3], [2, 2, 1, 1, 3, 3, 1, 2, 3]])
_few, _many = rides[:12], pd.concat([zones, pd.DataFrame({"zone": [f"far {i}" for i in range(50_000)], "size": 1})])
check("a sort holds when its column goes", list(god.collect(_few >> god.sort(_col.day) >> god.pick(_col.id, _col.zone) >> god.join(_many, by=_col.zone)).id),
      list(_few.sort_values("day", kind="stable").id))
check("and when one table is joined twice behind it",
      list(god.collect(rides >> god.sort(_col.day) >> god.join(zones, by=_col.zone) >> god.rename(first=_col.size) >> god.join(zones, by=_col.zone)).id),
      list(rides.sort_values("day", kind="stable").id))
# Added rows stand behind the others where a hole goes first too, and tied groups in the groups' own order.
_jan, _feb = pd.DataFrame({"who": ["Ana", "Ben", "Cem"], "paid": [None, 20, None]}), pd.DataFrame({"who": ["Dee", "Eva"], "paid": [None, 5]})
_paid = _jan >> god.add_rows(_feb) >> god.sort(_col.paid, missing="first")
check("holes put first stay in their order", list(god.collect(_paid).who), ["Ana", "Cem", "Dee", "Eva", "Ben"])
check("and the first of them is this table's", list(god.collect(_paid >> god.take(1)).who), ["Ana"])
_shops = pd.DataFrame({"shop": ["Ulm", "Bonn", "Kiel", "Jena", "Hof", None] * 2, "paid": range(12)})
_top = (_shops >> god.summarize(n=god.row_count(), by=_col.shop) >> god.sort(_col.n, desc=True) >> god.fill_missing(shop="none")
        >> god.add(share=_col.n / god.total(_col.n)) >> god.take(3))
check("a top three of tied groups is one answer every time", {tuple(god.collect(_top).shop) for _ in range(20)}, {("Bonn", "Hof", "Jena")})
# A row of a group finds one row of another table, and that row's place is not the group's own.
_busiest = god.collect(rides >> god.summarize(trips=god.row_count(), by=[_col.zone, _col.day]) >> god.join(zones, by=_col.zone)
                       >> god.sort(_col.trips, desc=True) >> god.take(1, by=_col.day))
check("a grouped take after a group and a join keeps one row of each", sorted(_busiest.day), list(range(40)))

# **A long answer comes in any order, and each row is written where it goes** (2026-12-26). Past
# 122,880 rows DuckDB works a table out in parts, so pandas' own answers are what these are held to.
_where = _rows_of._where_each_goes
check("where each row goes",
      [None if (to := _where(np.array(at, dtype="int32"), rows)) is None else "shared" if to is _rows_of._SHARED else list(to)
       for at, rows in (([], 3), ([0, 1, 2], 3), ([1, 4], 5), ([2, 0, 1], 3), ([5, 0, 3], 6), ([1, 0, 1], 3), ([500, 3, 700], 1000), ([500, 3, 3], 1000))],
      [None, None, None, [2, 0, 1], [2, 0, 1], "shared", [1, 0, 2], "shared"])
_n, _dice = 300_000, np.random.default_rng(2)
rides = pd.DataFrame({"id": np.arange(_n), "zone": _dice.integers(0, 97, _n), "fare": _dice.random(_n).round(3), "good": _dice.random(_n) > 0.5,
                      "maybe": pd.Series([None if i % 7 == 0 else i % 1000 for i in range(_n)], dtype="Int64")})
# Each zone has a largest text of its own.
rides["name"] = pd.Series([None if i % 11 == 0 else f"é{zone * 31 % 97:02d}-{i % 5}" for i, zone in enumerate(rides.zone)], dtype="str")
stations = pd.DataFrame({"zone": range(90), "called": [None if i % 9 == 0 else f"s{i}" for i in range(90)], "tall": [i / 7 for i in range(90)], "lifts": range(90),
                         "opened": pd.Series(pd.date_range("2020-01-01", periods=90)).where(lambda day: day.dt.day > 3)})
_by_zone = rides.groupby("zone")
_col = god.col
_long = {
    "a number, a text and a truth for each group": (
        rides >> god.add(usual=god.average(_col.fare), most=god.largest(_col.name), all_good=god.smallest(_col.good), less=_col.maybe - god.smallest(_col.maybe), by=_col.zone),
        lambda: rides.assign(usual=_by_zone.fare.transform("mean"), most=rides.zone.map(rides.dropna(subset=["name"]).groupby("zone").name.max()), all_good=_by_zone.good.transform("min"), less=rides.maybe - _by_zone.maybe.transform("min"))),
    "a share of the whole": (rides >> god.add(share=_col.fare / god.total(_col.fare)), lambda: rides.assign(share=rides.fare / rides.fare.sum())),
    "a join, and rows with no partner": (rides >> god.join(stations, by=_col.zone), lambda: rides.merge(stations, how="left", on="zone")),
    "a join that gives a row two partners": (rides >> god.join(pd.concat([stations, stations.iloc[::-1]]), by=_col.zone), lambda: rides.merge(pd.concat([stations, stations.iloc[::-1]]), how="left", on="zone")),
    "a join with a table of no rows": (rides >> god.join(stations.iloc[:0], by=_col.zone) >> god.pick(_col.id, _col.tall), lambda: rides[["id"]].assign(tall=np.nan)),
    "the rows with a partner": (rides >> god.keep(god.matching(stations, by=_col.zone)), lambda: rides[rides.zone < 90].reset_index(drop=True)),
    "a few of them": (rides >> god.keep(god.matching(pd.DataFrame({"id": [250_000, 7, 130_000]}), by=_col.id)), lambda: rides.iloc[[7, 130_000, 250_000]].reset_index(drop=True)),
    # With no `sort`, `first` and `last` are the first row and the last one, as the table stands (2026-12-27).
    "its two ends, with no sort": (rides >> god.summarize(first=god.first(_col.fare), last=god.last(_col.id)), lambda: pd.DataFrame({"first": rides.fare.iloc[:1], "last": [_n - 1]})),
    "its two ends behind a rank": (rides >> god.add(place=god.rank(_col.fare)) >> god.add(first=god.first(_col.fare), last=god.last(_col.id)) >> god.pick(_col.id, _col.first, _col.last),
                                   lambda: rides[["id"]].assign(first=rides.fare.iloc[0], last=_n - 1)),
}


def _alike(got, wanted):
    try:
        # DuckDB has whole numbers with a hole of their own, and pandas' `merge` makes fractions of them.
        pd.testing.assert_frame_equal(got.assign(**{c: got[c].astype("float64") for c in got if c == "lifts"}),
                                      wanted.assign(**{c: wanted[c].astype("float64") for c in wanted if c == "lifts"}), check_dtype=False, rtol=1e-9)
    except AssertionError as apart:
        return str(apart)
    return True


for _what, (_plan, _wanted) in _long.items():
    check(f"a long answer in its order: {_what}", _alike(god.collect(_plan), _wanted()), True)
_sold = pd.DataFrame({"month": [3, 1, 2, 1, 3, 2, 4], "price": [30, 5, 20, 5, 1, 2, 7]})
check("an index against the first month, with no sort",
      god.collect(_sold >> god.summarize(rev=god.total(_col.price), by=_col.month) >> god.add(base=god.first(_col.rev), end=god.last(_col.rev))).astype(int).values.tolist(),
      [[1, 10, 10, 7], [2, 22, 10, 7], [3, 31, 10, 7], [4, 7, 10, 7]])
_rows_60 = pd.DataFrame({"v": [i * 37 % 61 for i in range(1, 61)], "shop": ["c", "b", "a"] * 20})
for _what, _step in (("a rank", god.add(place=god.rank(_col.v))), ("an answer for each group", god.add(part=_col.v / god.total(_col.v), by=_col.shop))):
    check(f"the first row and the last with no sort, behind {_what}",
          god.collect(_rows_60 >> _step >> god.summarize(first=god.first(_col.v), last=god.last(_col.v))).astype(int).values.tolist(), [[37, 24]])

# **Text whose letters a query never reads goes to DuckDB by number** (2026-12-26), numbered in the
# order of its letters. `god-core/tests/places.rs` holds that every step answers the same.
_words = ["b", "", "é", "10", "Z", "9", "a", "가", None]
_in_order = sorted(word for word in _words if word is not None)
_many_words = pd.Series(_words * 40_000, dtype="str", index=range(5, 360_005))
_by_number = _rows_of._by_number
_worn = pd.Series(pd.Categorical(_words * 9, categories=_in_order[::-1], ordered=True))
# Of the kinds of text, pandas 2 has one that is numbered, a category.
_numbered_text = (lambda values: pd.Series(values, dtype="str")) if _rows_of._text_kept() == "arrow" else (lambda values: pd.Series(values, dtype="category"))
_kinds_of_text = [_worn] + ([_many_words, _many_words[:9]] if _rows_of._text_kept() == "arrow" else [])
for _column in _kinds_of_text:
    _numbers, _texts = _by_number(_column)
    check(f"{len(_column)} texts by number, in the order of their letters",
          (_texts, [None if v is pd.NA else _texts[v] for v in _numbers[:18]], _numbers.index.equals(_column.index)), (_in_order, (_words * 2)[:len(_column)], True))
check("a column of many different texts stays text, and so does one with none and one of numbers",
      [_by_number(pd.Series(values, dtype=kind)) for values, kind in (([str(i) for i in range(60_000)], "str"), ([None, None], "str"), ([], "str"), (range(9), "int64"), ([1, 2], "category"))], [None] * 5)
_part = lambda *columns: round(float(_rows_of._differ([pd.Series(values) for values in columns], {})), 1)
check("how many of the rows differ in some columns, by a look at a part of them",
      [_part(range(60_000)), _part([i % 366 for i in range(60_000)], [i * 7 % 24 for i in range(60_000)]), _part([i % 7 for i in range(60_000)]),
       _part([f"n{i % 24}" for i in range(60_000)], [None] * 60_000), _part([[1]] * 60_000)], [1.0, 0.5, 0.0, 0.0, 0.0])


def _letters_and_numbers(sentence, tables):
    """The answer with text handed over as text, and by number wherever it can be."""
    long, numbered = _rows_of._LONG, _rows_of._numbered
    went = []

    def all_of_them(given, keys, known):
        made = {name: _by_number(given[name]) for name in keys}
        went.extend(name for name in made if made[name] is not None)
        return {name: made[name] for name in went if name in made}

    try:
        _rows_of._LONG = 1 << 60
        as_text = god.run(sentence, **tables)
        _rows_of._LONG, _rows_of._numbered = -1, all_of_them
        return _shown(as_text), _shown(god.run(sentence, **tables)), bool(went)
    finally:
        _rows_of._LONG, _rows_of._numbered = long, numbered


_worded = kinds.reset_index(drop=True).assign(word=_numbered_text((_words * 34)[:len(kinds)]))
_halls = pd.DataFrame({"n": [3, 3, 5, 900], "hall": pd.Series(["é", None, "z", "Z"], dtype="str")})
for _sentence in ("t then sort [word]", "t then sort [word] descending, [n] missing first then add [m] as [n] * 2", "t then summarize [k] as row_count(), [d] as unique_count([word]) by [day, yes]",
                  "t then pick [word, day, yes] then drop_duplicates", "t then sort [holes] then add [p] as previous([n]), [r] as rank([word]) by [day]", "t then sort [holes] then take 2 by [word]",
                  "t then add [usual] as average([holes]) by [word]", "t then join halls by [n] then sort [hall], [word]", 't then join halls by [n] unmatched "both" then sort [n], [hall] then pick [n, hall, word]',
                  "t then drop_missing [day] then widen name [day], value total([holes]) by [word]", "t then summarize [k] as row_count(), [listed] as unique_count([maybe]) by [word] then sort [k], [word] descending"):
    _as_text, _as_numbers, _went = _letters_and_numbers(_sentence, {"t": _worded, "halls": _halls})
    check(f"text by number answers the same: {_sentence}", (_as_numbers == _as_text, _went), (True, True))

# **A long table that stands in the order it is to be sorted in is not sorted** (2026-12-26). What
# stands so is asked of the values, with no missing one and in the order the engine has them.
def _stands(columns, *keys, of=None):
    long, _rows_of._LONG = _rows_of._LONG, -1
    try:
        table = of(columns) if of else pd.DataFrame(columns)
        return _rows_of._stand_in_order(table, [(key.lstrip("-"), key.startswith("-")) for key in keys], {})
    finally:
        _rows_of._LONG = long


_steps = np.repeat(np.arange(40), 5)
_days = pd.Timestamp("2026-01-05") + pd.to_timedelta(_steps, unit="D")
_in_order = {"whole": _steps, "small": _steps.astype("int8"), "part": _steps / 4, "nullable": pd.array(_steps, dtype="Int64"), "day": _days, "zoned": _days.tz_localize("Asia/Seoul"), "yes": _steps > 20,
             "word": _numbered_text([f"z{n:03}é" for n in _steps]), "kind": pd.Categorical([f"z{n:03}" for n in _steps], categories=[f"z{n:03}" for n in reversed(range(40))])}
_out = [3 if at == 140 else at for at in range(200)]
check("a table that stands in order is seen to, of any kind", [name for name in _in_order if not _stands(_in_order, name)], [])
check("and one row out of its place is seen, or one with nothing in it",
      [name for name, held in _in_order.items() if _stands({name: pd.Series(held).iloc[_out].reset_index(drop=True)}, name) or _stands({name: pd.Series(held).where(pd.Series(range(200)) != 77)}, name)], [])
check("the other way round it stands the other way round", (_stands({"n": -_steps}, "-n"), _stands({"n": -_steps}, "n"), _stands({"n": _steps}, "-n"), _stands({"n": _steps * 0}, "-n")), (True, False, False, True))
_second = {"n": _steps, "m": np.tile([3, 2, 2, 1, 0], 40), "x": np.tile([1.0, 1, 2, np.nan, 5], 40)}
check("a second column is asked about where the first is level", (_stands(_second, "n", "-m"), _stands(_second, "n", "m"), _stands(_second, "n", "-m", "x"), _stands(_second, "n", "x"), _stands(_second, "-m", "n")), (True, False, True, False, False))
check("a list is not in any order, and a length of time in one the engine rounds", (_stands({"n": [[1], [2]] * 100}, "n"), _stands({"n": pd.to_timedelta(_steps, unit="s")}, "n")), (False, False))
try:
    import polars as _polars_table
except ImportError:
    print("  skip: a polars table that stands in order (it needs polars)")
else:
    _as_polars = {name: list(_in_order[name]) for name in ("whole", "part", "day", "yes")}
    check("a polars table is asked too", [_stands({name: held}, name, of=_polars_table.DataFrame) for name, held in _as_polars.items()] + [_stands({"n": [2, 1]}, "n", of=_polars_table.DataFrame), _stands({"n": [1, None]}, "n", of=_polars_table.DataFrame)], [True] * 4 + [False] * 2)
check("and a short table is not asked", _rows_of._stand_in_order(pd.DataFrame({"n": _steps}), [("n", False)], {}), False)


_run = importlib.import_module("god.run")


def _sorted_and_not(sentence, **tables):
    """The answer with the look, whether the look said yes, and the answer without it."""
    long, stand = _rows_of._LONG, _run._stand_in_order
    said = []
    try:
        _rows_of._LONG, _run._stand_in_order = -1, lambda *asked: said.append(stand(*asked)) or said[-1]
        now = god.run(sentence, **tables)
        _run._stand_in_order = lambda *asked: False
        return _shown(now), said, _shown(god.run(sentence, **tables))
    finally:
        _rows_of._LONG, _run._stand_in_order = long, stand


_ordered = pd.DataFrame(_in_order).assign(n=range(200), x=np.where(np.arange(200) % 7 == 3, np.nan, np.arange(200) * 31 % 17), shop=[f"s{n % 3}" for n in range(200)])
_shops = pd.DataFrame({"shop": ["s2", "s0", "s2"], "town": ["é", None, "a"]})
for _sentence in ("t then sort [n]", "t then sort [word], [n] then add [b] as previous([x]), [s] as running_total([x]) by [shop]", "t then keep where [x] > 3 then sort [day] then take 9", "t then sort [part] then add [r] as rolling(average([x]), 3) then take 20",
                  "t then sort [kind] then summarize [a] as first([x]), [z] as last([x]) by [shop]", "t then sort [zoned] then take 2 by [shop]", "t then sort [whole] then take_last 4", "t then join shops by [shop] then sort [n] then add [k] as row_number()",
                  "t then sort [nullable] then join shops by [shop] then pick [n, town]", "t then sort [small] then sort [x] then pick [n, x]", "t then sort [yes], [n] then summarize [all] as join_rows([shop], \"-\") by [yes]"):
    _now, _said, _old = _sorted_and_not(_sentence, t=_ordered, shops=_shops)
    check(f"a table in order answers the same unsorted: {_sentence}", (_now == _old, _said), (True, [True]))
_now, _said, _old = _sorted_and_not("t then sort [x] then add [b] as previous([n])", t=_ordered)
check("and one that is not is sorted", (_now == _old, _said), (True, [False]))

# **The engine is called in this process, and started where it cannot be** (2026-12-26).
_at = _engine._binary()
_in_process = _program._library(_at)
if _in_process is None:
    print("  skip: the engine in this process (there is no library beside the program)")
else:
    _questions = [(["--columns", "region:text,revenue:number"], 'sales then keep where [region] is "é\t%\r" then take 3'), (["--columns", "region:text"], "sales then keep where [regoin] is 1"),
                  (["--vocabulary"], ""), (["--no-such-option"], ""), (["--columns", "aé b:number+,c:text", "--places"], "sales then add [d] as [aé b] * 2")]
    check("both ways it says the same", [_program._call(_in_process, *asked) for asked in _questions], [_program._start(_at, *asked) for asked in _questions])
    _long_one = "sales then keep where [n] > 0 " + "then keep where [n] > 0 " * 9000
    check("a very long question is left to the program", _program._call(_in_process, ["--columns", "n:number"], _long_one), None)
    with tempfile.TemporaryDirectory() as _folder:
        _alone = shutil.copy(_at, _folder)
        check("an engine with no library beside it is started", _program._library(_alone), None)
        _early = shutil.copy(Path(_at).parent / _program.NAME, _folder)
        os.utime(_early, (time.time() - 3600,) * 2)
        check("and so is one whose library is from an earlier build", _program._library(_alone), None)
        Path(_early).write_bytes(b"not a library")
        check("and one whose library is none", (_program._library(_alone), _program.ask(_alone, ["--version"], "")[0].strip()), (None, f"god-cli {god.__version__}"))
_returned = pd.DataFrame({"x": ["a\rb", "a\nb"], "n": [1, 2]})
check("a value with a line's end in it is asked for as it is",
      [list(god.run('t then keep where [x] is "a\rb"', t=_returned).n), list(god.run('t then keep where [x] is "a\nb"', t=_returned).n)], [[1], [2]])

# **A sentence asked again over the same columns is not asked twice** (2026-12-25), and what
# the grammar assumed is still said each time.
_started, _ask = [], _program.ask
_engine._ANSWERED.clear()
_program.ask = lambda *given: (_started.append(given), _ask(*given))[1]
try:
    _asked = lambda: god.run("kinds then keep where [n] < 3 then pick [n]", kinds=kinds).n.tolist()
    _answers = [_asked()]
    _once = len(_started)
    _answers += [_asked(), _asked()]
    _again = len(_started)
    god.run("kinds then keep where [n] < 4 then pick [n]", kinds=kinds)
    _other = len(_started)
    _told = [_noted(lambda: god.run("kinds then join seen", kinds=kinds, seen=seen)) for _ in range(2)]
finally:
    _program.ask = _ask
check("the engine is asked for a sentence once", (_answers, _once > 0, _again == _once, _other > _once), ([[0, 1, 2]] * 3, True, True, True))
check("and its note is said each time", (_told[0] == _told[1], len(_told[0]) > 0), (True, True))

# **An answer with text in it comes through Arrow, and is what `.df()` gives** (2026-12-25):
# every kind the short road takes, full, with a hole, with nothing in it and with no rows.
# A kind that differs is not on the list, and takes the old road.
from god.rows import _ALIKE, _rows, _text_kept  # noqa: E402

if _text_kept():
    import duckdb as _ddb

    _written = {"BOOLEAN": "true", "HUGEINT": "170141183460469231731687303715884105727", "UBIGINT": "18446744073709551615",
                "BIGINT": "9007199254740993", "FLOAT": "1.1", "DOUBLE": "0.1", "DECIMAL": "12345.678", "VARCHAR": "'é, a'",
                "DATE": "'2026-01-05'", "TIME": "'10:11:12.5'", "TIMESTAMP": "'2026-01-05 10:11:12.123456'",
                "TIMESTAMP_S": "'2026-01-05 10:11:12'", "TIMESTAMP_MS": "'2026-01-05 10:11:12.123'",
                "TIMESTAMP_NS": "'2026-01-05 10:11:12.123456789'", "TIMESTAMP WITH TIME ZONE": "'2026-01-05 10:11:12+02'"}
    _apart, _con = [], _ddb.connect()
    for _kind in sorted(_ALIKE) + ["UUID", "ENUM('x', 'y')", "BIT", "INTEGER[]"]:
        _one = _written.get(_kind, {"UUID": "'6f8c22ba-01de-47d5-a3ce-0ce1e0a0c5b3'", "ENUM('x', 'y')": "'y'", "BIT": "'101'", "INTEGER[]": "[1]"}.get(_kind, "7"))
        for _shape in (f"VALUES ({_one}), ({_one})", f"VALUES ({_one}), (NULL)", "VALUES (NULL), (NULL)", f"SELECT {_one} WHERE false"):
            _q = f"SELECT v::{_kind} AS v, 't' AS t, n FROM (SELECT v, row_number() OVER () AS n FROM ({_shape}) s(v))"
            _old, _new = _con.sql(_q).df(), _rows(_con, _q)
            _say = lambda f: (list(f.columns), [str(k) for k in f.dtypes], [[(type(v).__name__, repr(v)) for v in f[c]] for c in f])
            if _say(_old) != _say(_new):
                _apart.append((_kind, _shape))
    check(f"every kind comes back as `.df()` gives it, {len(_ALIKE)} of them the short way", _apart, [])
    check("and text alone, or with no text at all",
          [_say(_rows(_con, q)) == _say(_con.sql(q).df()) for q in ("SELECT 'a' AS a, NULL::VARCHAR AS b", "SELECT 1 AS a")], [True, True])
    _con.close()
else:
    print("  skip: an answer by way of Arrow (it needs pyarrow)")

print("\na refusal is the Python error, with its caret")

check_error(
    "an unknown column names the nearest one",
    lambda: god.run("sales then keep where [reveune] > 1"),
    "Did you mean `revenue`?",
)
check_error(
    "and the caret survives the trip",
    lambda: god.run("sales then keep where [reveune] > 1"),
    "^^^^^^^",
)
check_error(
    "a host habit is answered with the grammar's word",
    lambda: god.run("sales then keep where [region] is 'West'"),
    'Write `"West"`',
)
check_error(
    "None is answered with `missing`",
    lambda: god.run("sales then keep where [revenue] is None"),
    "Write `missing`",
)
check_error(
    "a missing table says how to pass one",
    lambda: god.run("no_such_table then take 1"),
    "Pass it by name",
)
check_error(
    "a window cannot fill a hole, and the repair is named",
    lambda: god.run("sales then fill_missing [revenue] as previous([revenue])"),
    "latest",
)

# -- what the test round of 2026-10-27 found ----------------------------------
#
# The bed drove installed copies through every refusal the engine can give, and
# these are the ones that read differently in the two languages or arrived in
# another program's words. R's suite asks the same of its own spelling.
print("\na refusal arrives in the grammar's words, whoever raised it")

import datetime  # noqa: E402

from god import (  # noqa: E402
    add, col, collect, keep, name, starts_with, pick, previous, show_as, show_steps, sort,
    summarize, take, total, row_count, value, where, where_any,
)

holed = pd.DataFrame({"region": ["West", None], "product": ["a", "b"], "revenue": [1.0, 2.0]})
try:
    god.run("holed then widen name [region], value [revenue] by [product]", holed=holed)
    guard = "answered"
except GodError as e:
    guard = str(e)
check("a refusal the query raises begins as every refusal does, on its own line",
      guard.startswith("\nillegal: a row has no `region`"), True)
check("and carries none of the driver's words around it",
      "Invalid" in guard or "Error:" in guard, False)
check_error(
    "a table with no columns is refused by name, in the engine's words",
    lambda: god.run("nocols then take 1", nocols=pd.DataFrame(index=[0, 1])),
    "the table `nocols` has no columns",
)
check_error("an empty sentence is refused by the parser",
            lambda: god.run("   "), "this one is empty")
try:
    god.run("")
    empty = ""
except GodError as e:
    empty = str(e)
check("and the engine's usage text is not shown", "Options" in empty, False)
check_error(
    "a join to a misspelled table names the table one letter away",
    lambda: god.run("sales then join prodcts by [product]",
                    sales=sales, products=pd.DataFrame({"product": ["Widget"]})),
    "Did you mean `products`?",
)
try:
    god.run("sales then pick")
except GodError as e:
    caret = str(e).splitlines()[-1]
check("the caret at the end of a sentence stands where R's does",
      caret, "  |" + " " * 15 + "^")
check_error(
    "a summarize over its own name on a table without it is a missing column",
    lambda: god.run("sales then summarize [margin] as total([margin]) by [product]"),
    "there is no column called `margin`",
)
check_error(
    "a brace inside a piece of a name pattern is refused",
    lambda: god.run('sales then lengthen [revenue] as name "{a_{b}", value [v]'),
    "opens inside another piece",
)
check_error("a column picked twice is refused",
            lambda: god.run("sales then pick [region, region]"),
            "is named twice in `pick`")
check_error("a quoted table name says quotes are for text",
            lambda: god.run('"sales" then take 1', sales=sales),
            "Quotes are for text: `sales then take 1`")
check_error("and a name that cannot be written plainly is given one that can",
            lambda: god.run('"sales data" then take 1', sales=sales),
            "Pass the table under a name that is, and write that: `sales_data then take 1`")
check_error("a quantifier outside a keep is told to name the columns, not to keep",
            lambda: collect(sales >> add(x=god.when(where_any(name == "revenue", value > 100), 1, otherwise=0))),
            "To ask it of each row here, write out the column it asks of: `when(col.revenue > 100, 1, otherwise = 0)`")
check_error(
    "a quantifier under ~ is pointed at the other quantifier",
    lambda: collect(sales >> keep(~where_any(starts_with(name, "r"), value > 1))),
    "Say it the other way round, with `where_every` and the test turned: `>> keep(where_every(starts_with(name, \"r\"), ~(value > 1)))`",
)
# Round 2: written bare beside `&`, the quantifier took the `and` into its own
# test and answered, where R wrote it as a group and the grammar refused.
check("a quantifier beside & is written as a group, as R writes it",
      (sales >> keep(where_any(starts_with(name, "r"), value > 1) & (col.cost > 1))).written(),
      'sales\n  then keep where ((any (name starts with "r") as (value > 1)) and ([cost] > 1))')
check_error("and is refused, as it is in R, saying to ask it on its own",
            lambda: collect(sales >> keep(where_any(starts_with(name, "r"), value > 1) & (col.cost > 1))),
            "Ask it in a `keep` of its own")
check_error(
    "previous given a column for its count is answered about previous",
    lambda: collect(sales >> sort(col.region) >> add(x=previous(col.revenue, col.cost))),
    "the second thing `previous` takes is how many rows to look",
)
check_error(
    "a table that is not one is refused by name, not with AttributeError",
    lambda: god.run("sales then take 1", sales=3),
    "`sales` is not a table",
)
check("a notebook shows a refusal as its message alone",
      GodError("\nillegal: x")._render_traceback_(), ["GodError: \nillegal: x"])

print("\na misspelled argument is refused by its own name")
# Python's own `TypeError` named the word and no more until 2026-12-22, and the
# next section holds what is said of the words other libraries use.
check_error("sort names the misspelled word, and says what the word is here",
            lambda: sales >> sort(col.revenue, desending=True),
            "`sort` takes no argument called `desending`. Largest first is `desc`: sort(col.revenue, desc=True)")
check_error("and so does a grammar function",
            lambda: add(x=god.join_rows(col.product, seperator=", ")),
            "`join_rows` takes no argument called `seperator`. Did you mean `separator`?")

print("\nwhat other libraries call it, told in god's words (2026-12-22)")
# Each was Python's own `TypeError` or `AttributeError`, or a refusal that named
# nothing to write. **What each is told is pasted**, because an example refused a
# second time is worse than none: `told` builds the table from it.
from god import (  # noqa: E402
    add, all_but, average, col, collect, drop_missing, join, keep, lengthen,
    pick, rename, sort, summarize, total, where, widen,
    is_in, is_missing, name, starts_with,
)

_makers = pd.DataFrame({"item": ["Widget", "Gadget"], "maker": ["Acme", "Globex"]})
_patchy = pd.DataFrame({"g": ["a", "a", "b"], "k": ["x", "y", "x"], "v": [1.0, 2.0, 3.0], "w": [5.0, None, 1.0]})
for _label, _thunk, _told, _paste in [
    ("ascending=False", lambda: _patchy >> sort(col.v, ascending=False),
     "sort(col.v, desc=True)", lambda: _patchy >> sort(col.v, desc=True)),
    ("ascending=False for two columns", lambda: _patchy >> sort(col.g, col.v, ascending=False),
     "sort(col.g, col.v, desc=[col.g, col.v])", lambda: _patchy >> sort(col.g, col.v, desc=[col.g, col.v])),
    ("one flag for each column", lambda: _patchy >> sort(col.g, col.v, descending=[False, True]),
     "sort(col.g, col.v, desc=col.v)", lambda: _patchy >> sort(col.g, col.v, desc=col.v)),
    ("by= and ascending=", lambda: _patchy >> sort(by=["g", "v"], ascending=[True, False]),
     "sort(col.g, col.v, desc=col.v)", lambda: _patchy >> sort(col.g, col.v, desc=col.v)),
    ("descending=True in a rank", lambda: _patchy >> add(r=god.rank(col.v, descending=True)),
     "rank(col.v, desc=True)", lambda: _patchy >> add(r=god.rank(col.v, desc=True))),
    ("a column's own .desc()", lambda: _patchy >> sort(col.v.desc()),
     "sort(col.v, desc=True)", lambda: _patchy >> sort(col.v, desc=True)),
    ("beside another column", lambda: _patchy >> sort(col.g, col.v.desc()),
     "`desc=col.v`", lambda: _patchy >> sort(col.g, col.v, desc=col.v)),
    # A group given to the function was told a `summarize` in an `add` too, and a `rank` a `summarize` that refuses it.
    ("a group given to a function", lambda: _patchy >> add(m=average(col.v, by=col.g)),
     "`add(answer = average(col.v), by = col.g)` gives it on every row, and `summarize(answer = average(col.v), by = col.g)` one row for each group",
     lambda: _patchy >> add(answer=average(col.v), by=col.g)),
    ("a group given to a rank", lambda: _patchy >> add(m=god.rank(col.v, by=col.g)), "beside the answer: `add(answer = rank(col.v), by = col.g)`",
     lambda: _patchy >> add(answer=god.rank(col.v), by=col.g)),
    # What the function takes stays in the line: without its `desc` the largest was the last.
    ("a group given to a rank with a desc", lambda: _patchy >> add(m=god.rank(col.v, desc=True, by=col.g)), "beside the answer: `add(answer = rank(col.v, desc = True), by = col.g)`",
     lambda: _patchy >> add(answer=god.rank(col.v, desc=True), by=col.g)),
    ("a group given to a rolling", lambda: _patchy >> add(m=god.rolling(average(col.v), rows=2, by=col.g)), "`add(answer = rolling(average(col.v), rows = 2), by = col.g)`", None),
    ("several columns called group", lambda: collect(_patchy >> add(m=god.largest(col.v), group=[col.g, col.k])), "`add(m = largest(col.v), by = [col.g, col.k])`",
     lambda: _patchy >> add(m=god.largest(col.v), by=[col.g, col.k])),
    ("the names of a group in quotes", lambda: collect(_patchy >> summarize(m=god.largest(col.v), group_by=["g", "k"])), "`summarize(m = largest(col.v), by = [col.g, col.k])`",
     lambda: _patchy >> summarize(m=god.largest(col.v), by=[col.g, col.k])),
    # Each of these had a `sort` of its own in the line, and the second undid the first.
    ("the values beside two ends", lambda: collect(_patchy >> summarize(a=col.g[col.v.idxmax()], b=col.g[col.w.idxmin()])), "the place of each one that is wanted", None),
    ("a group given to a count", lambda: _patchy >> summarize(m=god.row_count(by=[col.g, col.k])), "`summarize(answer = row_count(), by = [col.g, col.k])`",
     lambda: _patchy >> summarize(answer=god.row_count(), by=[col.g, col.k])),
    # `drop=col.v` was told to rename `v` to `drop`.
    ("pick and drop=", lambda: _patchy >> pick(col.g, drop=col.v), "The columns to leave out go in `all_but`: pick(all_but(col.v))", lambda: _patchy >> pick(all_but(col.v))),
    ("pick and exclude=", lambda: _patchy >> pick(exclude=["v", "w"]), "pick(all_but(col.v, col.w))", lambda: _patchy >> pick(all_but(col.v, col.w))),
    ("drop_duplicates and by=", lambda: collect(_patchy >> god.drop_duplicates(by=col.g)), "take(1, by = col.g)", None),
    ("widen and values_fill=", lambda: _patchy >> widen(name=col.k, value=col.v, values_fill=0), "What an empty cell holds is missing=0", None),
    # `with_ties=False` was told `ties=True`, the other way round.
    ("with_ties=False", lambda: _patchy >> god.take(2, with_ties=False), "`take` takes no argument called `with_ties`. Rows level with the last one are left out with nothing said",
     lambda: _patchy >> sort(col.v) >> god.take(2)),
    ("with_ties=True", lambda: _patchy >> god.take_last(2, with_ties=True), "Rows level with the last one are `ties`: ties=True",
     lambda: _patchy >> sort(col.v) >> god.take_last(2, ties=True)),
    ('keep="all"', lambda: _patchy >> god.take(2, keep="all"), "Rows level with the last one are `ties`: ties=True",
     lambda: _patchy >> sort(col.v) >> god.take(2, ties=True)),
    # `asc=True` was told that `sort` takes `desc`, and nothing of the way that needs no word (2026-12-28).
    ("a column's own .asc()", lambda: _patchy >> sort(col.g, col.v.asc()), "the column stands alone: `col.v`", None),
    ("ascending=True", lambda: _patchy >> sort(col.v, ascending=True),
     "Smallest first is what `sort` does with nothing said: sort(col.v)", lambda: _patchy >> sort(col.v)),
    ("asc=True", lambda: _patchy >> sort(col.g, col.v, asc=True),
     "Smallest first is what `sort` does with nothing said: sort(col.g, col.v)", lambda: _patchy >> sort(col.g, col.v)),
    ("asc=False", lambda: _patchy >> sort(col.v, asc=False), "sort(col.v, desc=True)", lambda: _patchy >> sort(col.v, desc=True)),
    ("ascending=True in a rank", lambda: _patchy >> add(r=god.rank(col.v, ascending=True)),
     "Smallest first is what `rank` does with nothing said: rank(col.v)", lambda: _patchy >> add(r=god.rank(col.v))),
    ("by= in a sort", lambda: _patchy >> sort(by=["g", "v"]),
     "sort(col.g, col.v)", lambda: _patchy >> sort(col.g, col.v)),
    ("na_position", lambda: _patchy >> sort(col.w, na_position="first"),
     'missing="first"', lambda: _patchy >> sort(col.w, missing="first")),
    ("on= in a join", lambda: _patchy >> join(_patchy, on="k"), "by=col.k", None),
    ("left_on and right_on", lambda: sales >> join(_makers, left_on="product", right_on="item"),
     "by=col.product == col.item", lambda: sales >> join(_makers, by=col.product == col.item)),
    ("a dictionary of keys", lambda: sales >> join(_makers, by={"product": "item"}),
     "by=col.product == col.item", None),
    ("how='inner'", lambda: sales >> join(_makers, by=col.product == col.item, how="inner"),
     'unmatched="none"', lambda: sales >> join(_makers, by=col.product == col.item, unmatched="none")),
    # `by`, `ties` and `unmatched` need their names, as they do in R.
    ("keys given by position", lambda: sales >> join(_makers, col.product == col.item, "none"),
     'join(other, by=col.product == col.item, unmatched="none")', None),
    ("matching's keys by position", lambda: sales >> keep(god.matching(_makers, col.product == col.item)),
     "matching(other, by=col.product == col.item)", None),
    ("a group by position", lambda: _patchy >> sort(col.v) >> god.take(1, col.g),
     "take(1, by=col.g)", lambda: _patchy >> sort(col.v) >> god.take(1, by=col.g)),
    ("two columns and ties by position", lambda: _patchy >> sort(col.v) >> god.take_last(1, "g", col.k, True),
     "take_last(1, by=[col.g, col.k], ties=True)",
     lambda: _patchy >> sort(col.v) >> god.take_last(1, by=[col.g, col.k], ties=True)),
    ("one argument too many", lambda: _patchy >> god.take(1, col.g, True, 5), "was handed more than it takes", None),
    ("melt's four words", lambda: _patchy >> pick(col.g, col.v, col.w) >> lengthen(
        id_vars="g", value_vars=["v", "w"], var_name="m", value_name="x"),
     "lengthen(all_but(col.g))", lambda: _patchy >> pick(col.g, col.v, col.w) >> lengthen(
         all_but(col.g), name=col.m, value=col.x)),
    ("pivot's three", lambda: _patchy >> pick(col.g, col.k, col.v) >> widen(index="g", columns="k", values="v"),
     "name=col.k", lambda: _patchy >> pick(col.g, col.k, col.v) >> widen(name=col.k, value=col.v, by=col.g)),
    ("subset=", lambda: _patchy >> drop_missing(subset=["w"]), "drop_missing(col.w)", lambda: _patchy >> drop_missing(col.w)),
    ("a dictionary of names", lambda: _patchy >> rename({"v": "price"}), "rename(price=col.v)",
     lambda: _patchy >> rename(price=col.v)),
    ("columns= in a rename", lambda: _patchy >> rename(columns={"v": "price"}), "rename(price=col.v)", None),
    ("a name in a pick", lambda: _patchy >> pick(price=col.v), "rename(price=col.v)", None),
    ("~ in a pick", lambda: collect(_patchy >> pick(~col.v)), "pick(all_but(col.v))", lambda: _patchy >> pick(all_but(col.v))),
    ("a minus sign in a pick", lambda: collect(_patchy >> pick(-col.v)), "pick(all_but(col.v))", None),
    ("a question outside where", lambda: collect(_patchy >> pick(god.starts_with(god.name, "v"))),
     'pick(where(starts_with(name, "v")))', lambda: _patchy >> pick(where(god.starts_with(god.name, "v")))),
    ("two questions", lambda: _patchy >> keep(col.v > 1, col.g == "a"),
     'keep((col.v > 1) & (col.g == "a"))', lambda: _patchy >> keep((col.v > 1) & (col.g == "a"))),
    ("a group given to the function", lambda: _patchy >> summarize(m=average(col.v, by=col.g)),
     "summarize(answer = average(col.v), by = col.g)", lambda: _patchy >> summarize(answer=average(col.v), by=col.g)),
    ("two columns in total", lambda: collect(_patchy >> add(m=total(col.v, col.w))), 'total(where(is_in(name, "v", "w")))',
     lambda: _patchy >> add(m=total(where(is_in(name, "v", "w"))))),
    ("two columns in largest", lambda: collect(_patchy >> add(m=god.largest(col.v, col.w))),
     'largest(where(is_in(name, "v", "w")))', lambda: _patchy >> add(m=god.largest(where(is_in(name, "v", "w"))))),
    ("pandas' named aggregates", lambda: _patchy >> summarize(m=("v", "mean")), "summarize(m=average(col.v))",
     lambda: _patchy >> summarize(m=average(col.v))),
    ("is_null", lambda: collect(_patchy >> keep(col.w.is_null())), "is_missing(col.w)", lambda: _patchy >> keep(is_missing(col.w))),
    ("n_unique", lambda: collect(_patchy >> summarize(n=col.g.n_unique())), "unique_count(col.g)", None),
    ("unique", lambda: collect(_patchy >> summarize(n=col.g.unique())), "unique_count(col.g)", None),
    ("mod", lambda: collect(_patchy >> add(m=col.v.mod(7))), "remainder(col.v, 7)", lambda: _patchy >> add(m=god.remainder(col.v, 7))),
    ("mode", lambda: collect(_patchy >> summarize(m=col.g.mode())),
     "`>> summarize(rows = row_count(), by = col.g) >> sort(col.rows, desc = True) >> take(1)`",
     lambda: _patchy >> summarize(rows=row_count(), by=col.g) >> sort(col.rows, desc=True) >> take(1)),
    ("np.fmod", lambda: collect(_patchy >> add(m=np.fmod(col.v, 7))), "remainder(col.v, 7)", None),
    ("fill_null", lambda: collect(_patchy >> add(w=col.w.fill_null(0))), "fill_missing(w = 0)", None),
    ("over", lambda: collect(_patchy >> add(m=average(col.v).over("g"))), "by = col.g", None),
    ("alias", lambda: _patchy >> add(col.v.alias("price")), "add(price = col.v)", None),
    ("startswith", lambda: collect(_patchy >> keep(col.g.startswith("a"))), 'starts_with(col.g, "a")', None),
    ("map", lambda: _patchy >> add(s=col.g.map({"a": 1, "b": 2})), 'look_up(col.g, "a", 1, "b", 2, otherwise = None)', None),
    ("diff", lambda: collect(_patchy >> sort(col.v) >> add(d=col.v.diff())), "col.v - previous(col.v)",
     lambda: _patchy >> sort(col.v) >> add(d=col.v - god.previous(col.v))),
    ("text put together with +", lambda: collect(_patchy >> add(s=col.g + "-" + col.k)), 'join_text(col.g, "-", col.k)',
     lambda: _patchy >> add(s=god.join_text(col.g, "-", col.k))),
    ("a column's name in quotes", lambda: collect(_patchy >> summarize(m=average("v"))), "`average(col.v)`", None),
    ("a wrong key", lambda: collect(sales >> join(_makers, by=col.product)),
     "by = col.product == col.their_name)`", None),
]:
    check_error(f"{_label} is told what to write", _thunk, _told)
    if _paste is not None:
        check(f"and it runs", len(collect(_paste()).columns) > 0, True)
try:
    sales >> sort(col.revenue, ascending=False)
except Exception as e:  # noqa: BLE001
    check("an argument god does not take is a GodError, and the TypeError it was",
          (isinstance(e, god.GodError), isinstance(e, TypeError)), (True, True))
check("a TypeError that is somebody else's goes on as it was",
      god.habits.misfit(god.sort, (col.revenue,), {}), None)

print("\na column with nothing in it fits beside any kind (2026-12-22)")
# pandas files one under `float64` when a file held nothing there, and under
# `object` when every value is None. Five verbs refused it over the difference.
for _kind, _nothing in [("float64", [float("nan")] * 2), ("object", [None, None])]:
    hollow = pd.DataFrame({"g": ["a", "b"], "v": [1.0, 2.0], "e": pd.Series(_nothing, dtype=_kind)})
    march = pd.DataFrame({"g": ["c"], "v": [3.0], "e": ["seen"]})
    check(f"{_kind}: it stacks with text",
          sorted(collect(hollow >> lengthen(col.g, col.e))["value"].dropna()), ["a", "b"])
    check(f"{_kind}: and with numbers",
          sorted(collect(hollow >> lengthen(col.v, col.e))["value"].dropna()), [1.0, 2.0])
    check(f"{_kind}: and goes under last month's text",
          list(collect(march >> god.add_rows(hollow))["e"].fillna("none")), ["seen", "none", "none"])
    check(f"{_kind}: and on top of it",
          list(collect(hollow >> god.add_rows(march))["e"].fillna("none")), ["none", "none", "seen"])
    check(f"{_kind}: and stands in for nothing",
          list(collect(hollow >> add(z=god.first_present(col.e, col.g)))["z"]), ["a", "b"])
    check(f"{_kind}: carried, it comes back as it was",
          str(collect(hollow >> keep(col.v > 1))["e"].dtype), _kind)
    check(f"{_kind}: `kind` calls it what pandas does",
          list(collect(hollow >> pick(where(god.kind == ("number" if _kind == "float64" else "text")))).columns),
          ["v", "e"] if _kind == "float64" else ["g", "e"])
    check_error(f"{_kind}: a part of its date is told to_date",
                lambda: collect(hollow >> add(y=god.year(col.e))), "year(to_date(col.e))")

print("\nseveral parts in one pick, and several rules in one step (2026-12-22)")
_parts = pd.DataFrame({"id": [1, 2, 3], "region": ["West", "East", "West"],
                       "q1": [1, 2, 3], "q2": [4, 5, 6], "Notes": ["a", "b", "c"]})
_q, _all = god.starts_with(god.name, "q"), god.all_but
check("a column named first goes first, and the rest follow",
      list(collect(_parts >> pick(col.Notes, _all(col.Notes))).columns), ["Notes", "id", "region", "q1", "q2"])
check("and one named last goes last",
      list(collect(_parts >> pick(_all(col.id), col.id)).columns), ["region", "q1", "q2", "Notes", "id"])
check("a rule stands between names",
      list(collect(_parts >> pick(col.id, where(_q), col.region)).columns), ["id", "q1", "q2", "region"])
check_error("a name after all_but could mean two things, and both are shown",
            lambda: collect(_parts >> pick(_all(col.id), col.region)),
            "pick(all_but(col.id, col.region), col.region)")
check("a rule passes over the columns in `by`",
      collect(_parts >> summarize(where(god.kind == "text", god.unique_count(god.value)), by=col.region)
              >> sort(col.region)).to_dict("list"), {"region": ["East", "West"], "Notes": [1, 2]})
_both = collect(_parts >> summarize(where(_q, average(god.value), name="{name}_average"),
                                    where(_q, god.largest(god.value), name="{name}_largest"),
                                    rows=row_count(), by=col.region) >> sort(col.region))
check("two rules and a named value stand in the order written", list(_both.columns),
      ["region", "q1_average", "q2_average", "q1_largest", "q2_largest", "rows"])
check("and each answers its own", list(_both["q2_average"]), [5, 5])
check_error("two rules with one set of names are told `name`",
            lambda: collect(_parts >> summarize(where(_q, average(god.value)), where(_q, god.largest(god.value)))),
            'name = "{name}_largest"')
check_error("a name with no `{name}` in it is told where it goes",
            lambda: collect(_parts >> add(where(_q, god.value * 2, name="twice"))), "{name}_twice")
check_error("a list of names is told the names, and `*`", lambda: collect(_parts >> pick(["q1", "q2"])),
            "`pick(col.q1, col.q2)`. A list that you keep as `names` goes in as `pick(*names)`")
check_error("a function of names is told the rule", lambda: collect(_parts >> god.rename(columns=str.upper)), "rename(upper(name))")
check_error("and so is one on its own", lambda: collect(_parts >> god.rename(str.lower)), "rename(lower(name))")
check_error("a method on `name` is told the word around it", lambda: collect(_parts >> god.rename(god.name.lower())), "`lower(name)`")
check("a rule renames every column", list(collect(_parts >> god.rename(god.upper(god.name))).columns),
      ["ID", "REGION", "Q1", "Q2", "NOTES"])
check("and the ones a question chooses",
      list(collect(_parts >> god.rename(where(_q, god.join_text("old_", god.name)))).columns),
      ["id", "region", "old_q1", "old_q2", "Notes"])
check_error("two columns cannot take one name",
            lambda: collect(_parts >> god.rename(where(_q, god.first_characters(god.name, 1)))),
            "would both be called `q`")
_marks = pd.DataFrame({"id": [1, 2, 3], "q1": [1, None, None], "q2": [4, 5, None]})
_seen = lambda frame, c: list(frame[c].fillna(-1))  # noqa: E731
check("a total across the columns of each row passes over a hole",
      _seen(collect(_marks >> add(s=total(where(_q)))), "s"), [5, 5, -1])
check("columns named in a list are asked for with is_in",
      _seen(collect(_marks >> add(s=average(where(god.is_in(god.name, "q1", "q2"))))), "s"), [2.5, 5, -1])
check("each column can be read through a value",
      _seen(collect(_marks >> add(s=total(where(_q, god.when(god.is_missing(god.value), 1, otherwise=0))))), "s"), [0, 1, 2])
check("pick asks the same question, turned round",
      list(collect(_marks >> pick(where(~god.is_in(god.name, "q1", "q2")))).columns), ["id"])
check_error("a word that reads across makes one answer, so a name has nothing to call",
            lambda: _marks >> add(s=total(where(_q, name="{name}_t"))), "nothing for `name` to call")
check_error("and a rule goes alone", lambda: _parts >> god.rename(god.lower(god.name), x=col.id),
            "one rule and nothing beside it")

# Large enough for DuckDB to read on several threads, where one tie was broken
# two ways by two steps. And 300 rows asked about a larger table, which moved
# the rows of a `keep(matching())`.
print("\nrows that tie, and an order already settled (2026-12-22)")
_at = pd.Series(range(1, 30001))
tied = pd.DataFrame({"id": _at, "day": _at * 7919 % 60, "big": _at * 10007 % 7 > 3, "region": "r" + (_at % 5).astype(str)})
_streaks = collect(tied >> sort(col.day) >> add(new=god.when(col.big == god.previous(col.big), 0, otherwise=1))
                   >> add(streak=god.running_total(col.new)) >> add(n=god.row_number()))
check("every step sees rows that tie in one order, so a streak holds one kind of row",
      int((_streaks.groupby("streak")["big"].nunique() > 1).sum()), 0)
check("and the rows come back in the order they were numbered", _streaks["n"].tolist() == _at.tolist(), True)
check("no column of god's own comes back with them", list(_streaks.columns), [*tied.columns, "new", "streak", "n"])
few = tied.head(300)
larger = pd.DataFrame({"region": ["r0", "r1", "r2", "r3"] * 25000})
check("a keep that asks a larger table keeps the order of the sort before it",
      collect(few >> sort(col.id, desc=True) >> keep(god.matching(larger, by=col.region)) >> take(5))["id"].tolist(),
      [300, 298, 297, 296, 295])
_shares = collect(tied >> summarize(n=row_count(), by=[col.region, col.day]) >> add(share=col.n / total(col.n), by=col.region))
check("and an add by group keeps a summarize's groups sorted",
      _shares.equals(_shares.sort_values(["region", "day"], ignore_index=True)), True)
_newest = few >> sort(col.id, desc=True)
check("an order outlives the pick that takes its column away",
      collect(_newest >> add(at=col.id * 2) >> pick(col.at, col.region) >> add(n=row_count(), by=col.region) >> take(5))["at"].tolist(),
      [600, 598, 596, 594, 592])
check("and the add that writes over it",
      collect(_newest >> add(at=col.id, id=0) >> add(n=row_count(), by=col.region) >> take(3))["at"].tolist(), [300, 299, 298])
check("and the rename that gives it another name",
      collect(_newest >> god.rename(at=col.id) >> add(n=row_count(), by=col.region) >> take(3))["at"].tolist(), [300, 299, 298])
_twice = pd.DataFrame({"zone": ["a", "a", "a", "b"], "day": [1, 1, 2, 1]})
check("two rows are alike in every column, also in one that no other step reads",
      collect(_twice >> god.drop_duplicates() >> summarize(n=row_count(), by=col.zone))["n"].tolist(), [2, 1])

print("\npercentiles, and dates in text (2026-12-22)")
_waits = pd.DataFrame({"ward": ["a", "a", "a", "b", "c"], "wait": [1, 2, 4, 9, None]})
check("a percentile is pandas' own quantile, for each group",
      list(collect(_waits >> summarize(p=god.percentile(col.wait, 90), by=col.ward) >> sort(col.ward))["p"].fillna(-1)),
      [_waits.wait[:3].quantile(0.9), 9, -1])
check_error("pandas' .quantile() is told percentile, with its share in a hundred",
            lambda: collect(_waits >> summarize(q=col.wait.quantile(0.25))), "`percentile(col.wait, 25)`")
check_error("and so is np.percentile, which counts to a hundred already",
            lambda: god.run("waits then summarize [p] as np.percentile([wait], 25)", waits=_waits), "`percentile([wait], 25)`")
_seen_at = pd.DataFrame({"id": [1, 2, 3], "us": ["1/2/2026", "01/15/2026 2:30 PM", None],
                         "iso": ["2026-01-02", "2026-01-15 14:30", None]})
_read = collect(_seen_at >> add(day=god.to_date(col.us, "month first"), at=god.to_datetime(col.us, "month first"),
                                same=god.to_datetime(col.iso)))
check("a date written month first is read when told so", _read["day"].astype(str).tolist()[:2], ["2026-01-02", "2026-01-15"])
check("and keeps its time of day in to_datetime", _read["at"].astype(str).tolist()[:2],
      ["2026-01-02 00:00:00", "2026-01-15 14:30:00"])
check("which answers as the year-first text does", _read["at"].equals(_read["same"]), True)
check("a time Python holds is compared by its moment",
      list(collect(_seen_at >> keep(god.to_datetime(col.iso) > datetime.datetime(2026, 1, 15, 12)))["id"]), [2])
check_error("pandas' format is told the order in words", lambda: pd.to_datetime(col.us, format="%m/%d/%Y"),
            '`to_datetime(col.us, "month first")`')
check_error("and so is its dayfirst", lambda: pd.to_datetime(col.us, dayfirst=True), '`to_datetime(col.us, "day first")`')
check_error("a format given to to_date is told the same", lambda: god.to_date(col.us, format="%d/%m/%Y"),
            'to_date(col.us, "day first")')
check_error("a date beside text shows the text made a date",
            lambda: collect(_seen_at >> add(d=god.to_date(col.iso)) >> keep(col.d > "2026-01-01")),
            '`col.d > to_date("2026-01-01")`')
check_error("a date read in the wrong order says what it met",
            lambda: collect(_seen_at >> add(d=god.to_date(col.us))),
            'Where the month or the day comes first, say so: `to_date(col.us, "month first")`')

print("\na pipeline answers no question a table answers, and says so")
plan = sales >> keep(col.region == "West")
check_error("a column asked of a plan points at collect",
            lambda: plan.region, "`collect(plan).region` asks the table it makes")
check_error("so does subsetting one", lambda: plan["region"], '`plan["region"]` asks the plan for a column')
check_error("and counting its rows", lambda: len(plan), "`len(collect(pipeline))`")
check("hasattr still answers as Python expects", hasattr(plan, "shape"), False)
check("and a plan is still true in an if", bool(plan), True)

print("\nhelp shows what an argument means, not where it lives")
check("look_up's required otherwise reads as required",
      str(inspect.signature(god.look_up).parameters["otherwise"].default), "<required>")

print("\ngod_table lists a table's names as a bracket writes them")
here = os.getcwd()
with tempfile.TemporaryDirectory() as scratch:
    (Path(scratch) / "data").mkdir()
    (Path(scratch) / "data" / "invoices.csv").write_text('id,"amount, net"\n1,2\n')
    os.chdir(scratch)
    try:
        check_error("a name with a comma is quoted in the list, so it reads as one name",
                    lambda: god.god_table("invoices", text=["cdoe"]),
                    'The table has: id, "amount, net"')
    finally:
        os.chdir(here)

print("\na replaced column keeps its place")
check("add over an existing column leaves it where it stood",
      list(god.run("sales then add [revenue] as [revenue] * 2 then add [n] as 1").columns),
      ["region", "product", "revenue", "cost", "n"])

print("\nwhat is passed by name is a table, and is read")
check_error("a misspelled argument to show_as is not taken for a table",
            lambda: show_as(sales >> take(1), ass="sql"),
            "`ass` is not a table. Apart from `as_`")
check_error("and what a table is, is said where no argument of god's is meant",
            lambda: god.run("sales then take 1", sales=[1, 2]),
            "`sales` is not a table. A table is a data frame, or one that `god_table` opens.")
with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    god.run("sales then take 1", slaes=sales)
check("a table passed and never read is warned about, by name",
      [str(w.message) for w in caught],
      ["god: `slaes` was given, and the pipeline never reads it. It reads: sales"])
check("and the warning points at the reader's own line",
      [Path(w.filename).name for w in caught], [Path(__file__).name])

# 2026-12-05: a note was printed, so nothing could silence it but taking all
# of standard output away, and a notebook showed it twice, because its text
# view and its HTML view each ran the query. It is a `GodNote` warning now,
# and a notebook's display runs the query once.
print("\na note is a warning of god's own, said once")
_wide = pd.DataFrame({"student": ["ann", "ann"], "question": ["q1", "q2"], "mark": [1, 2]})
_out = io.StringIO()
with warnings.catch_warnings(record=True) as caught, contextlib.redirect_stdout(_out):
    warnings.simplefilter("always")
    collect(_wide >> god.widen(name=col.question, value=col.mark))
check("a note is a GodNote warning", [w.category for w in caught], [god.GodNote])
check("which is a UserWarning, shown unless a reader filters it",
      issubclass(god.GodNote, UserWarning), True)
check("carrying the engine's words and its caret",
      str(caught[0].message).startswith("assumption: `by` was not given") and "^^^" in str(caught[0].message),
      True)
check("pointing at the reader's own line", Path(caught[0].filename).name, Path(__file__).name)
check("and nothing is printed", _out.getvalue(), "")
with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    warnings.simplefilter("ignore", god.GodNote)
    collect(_wide >> god.widen(name=col.question, value=col.mark))
check("a note is silenced as any warning is", caught, [])
# 2026-12-06: `warnings.filterwarnings("ignore")`, common at the top of a
# notebook, hides notes too. Python follows the filter added last, so one
# for GodNote after it shows them again.
with warnings.catch_warnings(record=True) as caught:
    warnings.filterwarnings("ignore")
    collect(_wide >> god.widen(name=col.question, value=col.mark))
check("a blanket ignore hides a note", caught, [])
with warnings.catch_warnings(record=True) as caught:
    warnings.filterwarnings("ignore")
    warnings.filterwarnings("always", category=god.GodNote)
    collect(_wide >> god.widen(name=col.question, value=col.mark))
check("and a filter for GodNote after it shows the note again", [w.category for w in caught], [god.GodNote])
with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    collect(_wide >> god.widen(name=col.question, value=col.mark, by=col.student))
check("and a sentence that says what it means has no note", caught, [])


class _Shell:
    shown = 0

    def showtraceback(self):
        _Shell.shown += 1


def _in_a_notebook(pipeline):
    """`pipeline` displayed as IPython displays it, with what reached the
    page and the warnings said on the way."""
    import types

    page = []
    display_module = types.ModuleType("IPython.display")
    display_module.display = lambda value, raw=False: page.append(value)
    ipython = types.ModuleType("IPython")
    ipython.get_ipython = lambda: _Shell()
    ipython.display = display_module
    saved = {k: sys.modules.get(k) for k in ("IPython", "IPython.display")}
    sys.modules.update({"IPython": ipython, "IPython.display": display_module})
    try:
        with warnings.catch_warnings(record=True) as said:
            warnings.simplefilter("always")
            pipeline._ipython_display_()
    finally:
        for k, v in saved.items():
            if v is None:
                sys.modules.pop(k, None)
            else:
                sys.modules[k] = v
    return page, said


_page, _said = _in_a_notebook(_wide >> god.widen(name=col.question, value=col.mark))
check("a notebook's display says a note once", [w.category for w in _said], [god.GodNote])
check("and shows the text and the HTML of one answer",
      sorted(_page[0]) if _page and isinstance(_page[0], dict) else _page, ["text/html", "text/plain"])
check("the HTML is the one `_repr_html_` gives",
      _page[0]["text/html"], (_wide >> god.widen(name=col.question, value=col.mark, by=col.student))._repr_html_())
_Shell.shown = 0
_page, _said = _in_a_notebook(_wide >> keep(col.mrak > 1))
check("a refusal in a notebook's display is shown once, and nothing else is",
      (_Shell.shown, _page), (1, []))


# 2026-12-06: IPython 8's formatter calls through the `decorator` package, so
# a note on a table it displayed pointed into `decorator/__init__.py` rather
# than at the cell, for every reader on Python 3.10.
def _a_function_of(module, filename):
    """A function of `module`'s, written in `filename`, that calls what it is
    handed: one frame of a notebook's display machinery."""
    space = {"__name__": module}
    exec(compile("def call(then, *rest):\n    return then(*rest)\n", filename, "exec"), space)
    return space["call"]


_formatter = _a_function_of("IPython.core.formatters", "IPython/core/formatters.py")
_decorator = _a_function_of("decorator", "decorator/__init__.py")
with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    # IPython 8's road, a frame at a time: its formatter, the decorator
    # package, its formatter again, and the table's own text.
    _formatter(_decorator, _formatter, repr, _wide >> god.widen(name=col.question, value=col.mark))
check("a note on a table IPython 8 shows points past the decorator package, at the reader's line",
      [Path(w.filename).name for w in caught], [Path(__file__).name])

# 2026-12-06: VS Code's terminal REPL shows a table through a display hook in
# its startup file, `pythonrc.py`, which runs as `__main__`, and the note
# pointed at that file's line 88.
_vscode = _a_function_of("__main__", "/home/reader/.vscode/extensions/ms-python.python/python_files/pythonrc.py")
with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    _vscode(repr, _wide >> god.widen(name=col.question, value=col.mark))
check("a note on a table VS Code's REPL shows points past its pythonrc.py, at the reader's line",
      [Path(w.filename).name for w in caught], [Path(__file__).name])

# 2026-12-06: code run with `exec` names its own globals, and a `__name__`
# that was not text stopped a note and `str(col.x)` with Python's
# `AttributeError` about `partition`.
_numbered = {"__name__": 3, "god": god, "col": col, "_wide": _wide}
with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    try:
        exec("god.collect(_wide >> god.widen(name=col.question, value=col.mark))", _numbered)
        _said = [w.category for w in caught]
    except Exception as _stopped:
        _said = repr(_stopped)
check("a note is said where the code's __name__ is not text", _said, [god.GodNote])
check_error("and str of a column is refused there in god's words",
            lambda: exec("god.add(x=str(col.region))", _numbered),
            "The grammar's word for text made from each row is `to_text`: `to_text(col.region)`")

check_error("a missing head table names the table that was passed under another name",
            lambda: god.run("no_such then take 3", slaes=sales),
            "It was given `slaes`, which it does not read.")


def _ledger_misspelled():
    ledgr = sales  # noqa: F841, found by the binding in this frame
    return god.run("ledger then take 3")


check_error("a missing head table suggests a table one letter away in scope",
            _ledger_misspelled, "there is no such table here. Did you mean `ledgr`?")


def _sales_from_a_function():
    return god.run("sales then take 3")


check("a function finds a table defined at the top, as R's does",
      len(_sales_from_a_function()), 3)


# Round 5: an argument called `sales` hides the table among the globals, and a
# list raised Python's own `AttributeError` from five frames.
def _sales_hidden(sales):
    return god.run("sales then take 3")


def _sales_hidden_misspelled(sales):
    return god.run("salse then take 3")


check_error("the nearest name is the one read, and a list there is not a table",
            lambda: _sales_hidden([1, 2, 3]), "and the `sales` nearest it is not a table.")
try:
    _sales_hidden_misspelled([1, 2])
    _hidden_said = ""
except god.GodError as e:
    _hidden_said = str(e)
check("so a name a list hides is not suggested", "Did you mean" in _hidden_said, False)

# Round 5: two names that differ only in case were two columns to the grammar
# and one to DuckDB, so `pick [Revenue]` answered with `revenue`.
check_error("a column named like another but for case is refused",
            lambda: god.run("sales then add [Revenue] as [revenue] * 2 then pick [Revenue]"),
            "`[Revenue]` differs from `[revenue]` only in case.")
check_error("in Python's own spelling too",
            lambda: collect(sales >> add(Revenue=col.revenue * 2)),
            "`col.Revenue` differs from `col.revenue` only in case.")
# 2026-12-08: a refusal's examples are written in the language the sentence
# was written in. The verbs are answered in Python; the text form, in the text
# form.
check_error("a refusal from Python's verbs shows its fix in Python",
            lambda: collect(sales >> sort(col.revenue) >> pick(col.region, col.product)
                            >> summarize(f = god.first(col.product))),
            "`>> sort(col.when) >> summarize(f = first(col.product))`. The `sort` before it ordered the rows by `col.revenue`")
check_error("and one from the text form shows it in the text form",
            lambda: god.run("sales then sort [revenue] then pick [region, product] then summarize [f] as first([product])"),
            "`then sort [when] then summarize [f] as first([product])`")
check_error("and a table holding two such names is refused in god's words",
            lambda: god.run("cased then take 1", cased=pd.DataFrame({"X": [1, 2], "x": [3, 4]})),
            "the table `cased` has `[X]` and `[x]`, names that differ only in case.")
# Round 6: a value only the data can refuse reached the reader in DuckDB's
# words with the query around them, and in R with rlang's lines too. Both
# languages now say one line. Text `to_number` cannot read was the example
# until it was refused in god's words (2026-12-09); a number too large to
# round to a whole one is DuckDB's still.
try:
    god.run("t then add [r] as round_below([n])", t=pd.DataFrame({"n": [1e20]}))
    _stopped_said = ""
except god.GodError as e:
    _stopped_said = str(e)
check("a query DuckDB stops as it runs is shown in DuckDB's words", _stopped_said,
      "\nDuckDB stopped the query as it ran: Conversion Error: Type DOUBLE with value 1e+20 can't be cast because the value is out of range for the destination type INT64")
# Text a conversion cannot read is refused in god's words, naming the call,
# the value and the way round (ruled 2026-10-30, built 2026-12-09), and the
# same text in R and in Python.
try:
    god.run("t then add [x] as to_number([product])", t=pd.DataFrame({"product": ["Widget", "Widget"]}))
    _stopped_said = ""
except god.GodError as e:
    _stopped_said = str(e)
check("text to_number cannot read is refused in god's words", _stopped_said,
      "\nillegal: `to_number([product])` met the text \"Widget\", which is not a number. If it means that there is no number, "
      "leave it missing: `to_number(when([product] is not \"Widget\", [product], otherwise missing))`")
check_error("and in Python's spelling, from Python",
            lambda: collect(pd.DataFrame({"day": ["soon"]}) >> add(d = god.to_date(col.day))),
            "illegal: `to_date(col.day)` met the text \"soon\", which is not a date. If it means that there is no date, leave it missing: `to_date(when(col.day != \"soon\", col.day, otherwise = None))`")
check("a missing value is not refused, and converts to missing",
      collect(pd.DataFrame({"x": ["1", None]}) >> add(n = god.to_number(col.x)))["n"].isna().tolist(), [False, True])
check_error("a line break in the value is shown, and the refusal kept whole",
            lambda: collect(pd.DataFrame({"x": ["N/A\r\n"]}) >> add(n = god.to_number(col.x))),
            'met the text "N/A\\r\\n", which is not a number. `digits_of(col.x)` reads')
check_error("and a form feed cuts it no more than R's does",
            lambda: collect(pd.DataFrame({"x": ["a\x0cb"]}) >> add(n = god.to_number(col.x))),
            "which is not a number. `digits_of(col.x)` reads")
check_error("a misspelled pipeline argument is named",
            lambda: god.run(pipelne="sales then take 1"),
            "`pipelne` was taken for a table. Did you mean `pipeline`?")
# Round 7: R took a table called `p` for `pipeline`; this is the half that
# always answered, held so the two stay one.
check("a table named by the start of an argument is a table",
      len(god.run("p then take 3", p=sales)), 3)
check("and show_as does not take a table called `a` for `as_`",
      'FROM "a"' in str(god.show_as("a then take 1", "sql", a=sales)), True)
# Round 8's own amendment, tried before the round: a table in place of the
# pipeline or the language reached Python's words about a frame's truth value.
check_error("a table in place of the pipeline is told so",
            lambda: god.run(sales), "`run` takes the pipeline first, as text, and what came first is a table.")
check_error("and a number",
            lambda: god.run(3), "`run` takes the pipeline first, as text, and what came first is not text.")
check_error("a built pipeline is sent to collect",
            lambda: god.run(sales >> god.take(1)),
            "`run` takes the pipeline as text, and a pipeline built from the verbs runs with `collect`.")
check_error("show_steps takes either",
            lambda: god.show_steps(3),
            "`show_steps` takes the pipeline first, as text or built from the verbs, and what came first is neither.")
check_error("a table where the language goes is told so",
            lambda: god.show_as("sales then take 1", sales),
            "`show_as` takes the language to write second, and was given a table there. A table is passed by name, under any name but `as_`, which is the language's own.")
# Round 8: anything else where the language goes reached Python's words about
# ``encode``, from inside the package.
_not_one = "`show_as` takes the language to write second, as one name in quotes such as `\"sql\"`, and what came second is not one."
check_error("None where the language goes", lambda: god.show_as("sales then take 1", None, sales=sales), _not_one)
check_error("a list", lambda: god.show_as("sales then take 1", ["sql", "dplyr"], sales=sales), _not_one)
check_error("a built pipeline", lambda: god.show_as("sales then take 1", sales >> god.take(1), sales=sales), _not_one)

print("\na pipeline answers from its table as it was built")
built = sales.copy()
plan = built >> keep(col.region == "West") >> summarize(t=total(col.revenue), n=row_count())
built.loc[0, "revenue"] = 10_000.0
built.loc[len(built)] = ["West", "Widget", 1.0, 1.0]
check("a change made in place after building is not read",
      collect(plan).to_dict("records"), [{"t": 750.0, "n": 4}])

print("\na time comes back in UTC, and a column of dates is dates")
zoned = pd.DataFrame({"x": pd.to_datetime(["2026-01-02 03:04:05"]).tz_localize("UTC")})
check("a zoned time is answered in UTC, whatever the machine is set to",
      str(god.run("zoned then take 1", zoned=zoned).x.dtype), "datetime64[us, UTC]")
# 2026-12-27: what a table shows as 08:30 in Chicago is 14:30 in UTC, where every engine works, so `hour` answered 14 and said
# nothing. The note gives the line that takes the zone away, and here each of those lines is run.
_shown = ["2026-01-15 08:30:00", "2026-01-15 19:45:00", "2026-01-16 09:10:00"]
visits = pd.DataFrame({"id": [1, 2, 3], "at": pd.to_datetime(_shown).tz_localize("America/Chicago"), "end": pd.to_datetime(_shown).tz_localize("UTC")})


def _of_the_clock(ask) -> list[str]:
    return [note.split("\n")[0] for note in _noted(ask) if "kept in the time zone" in note]


_told = _of_the_clock(lambda: collect(visits >> add(h=god.hour(col.at), d=god.to_date(col.at))))
check("a time in a zone of its own is said to be read in UTC, with the line that takes the zone away", _told,
      ["assumption: `col.at` is kept in the time zone America/Chicago, and god reads a time in UTC, so `hour(col.at)` and "
       "`to_date(col.at)` are worked out in UTC. To read the clock that `col.at` shows, take its zone away first: "
       'visits["at"] = visits["at"].dt.tz_localize(None)'])
check("nothing is said where only the moment counts, nor of a time in UTC",
      _of_the_clock(lambda: (collect(visits >> sort(col.at) >> take(2)), collect(visits >> summarize(n=row_count(), by=col.at)),
                             collect(visits >> add(h=god.hour(col.end))))), [])
check("a time written without a zone is one in UTC, and that is said",
      len(_of_the_clock(lambda: collect(visits >> keep(col.at < datetime.datetime(2026, 1, 15, 12))))), 1)
_noon = pd.Timestamp("2026-01-15 12:00", tz="America/Chicago")
_said = _message_of(lambda: collect(visits >> keep(col.at < _noon)))
check("a value in a zone is refused, with the line that writes it in UTC", "beside one write the value in UTC: `value.astimezone(" in _said, True)
_in_utc = eval(re.search(r"`(value\.astimezone[^`]*)`", _said)[1], {"value": _noon, "datetime": datetime})
with warnings.catch_warnings():
    warnings.simplefilter("ignore")
    check("and that line answers", list(collect(visits >> keep(col.at < _in_utc)).id), [1])


def _clock_taken_away(table, name: str = "visits"):
    """The hours god reads before the note's line is run on a table and after, and what is said then."""
    here = {"visits": table}
    if name == "visits":
        import pyarrow as pa, pyarrow.compute as pc, polars as pl  # noqa: E401  (what the line of each kind of table needs)
        here |= {"pa": pa, "pc": pc, "pl": pl, "pd": pd}
    before = []
    said = _of_the_clock(lambda: before.extend(god.run("visits then add [h] as hour([at])", visits=here["visits"]).h))
    exec(said[0].split("take its zone away first: ")[1], here)
    after = []
    again = _of_the_clock(lambda: after.extend(god.run("visits then add [h] as hour([at])", visits=here["visits"]).h))
    return before, after, again


_clocks = ([14, 1, 15], [8, 19, 9], [])
check("the line gives back the clock that the table shows", _clock_taken_away(visits.copy(), "frame"), _clocks)
try:
    import polars as _polars_clock
    import pyarrow as _arrow_clock

    check("and so do the lines for polars, for Arrow, and for pandas on Arrow's kinds",
          [_clock_taken_away(_polars_clock.from_pandas(visits)), _clock_taken_away(_arrow_clock.Table.from_pandas(visits)),
           _clock_taken_away(visits.astype({"at": pd.ArrowDtype(_arrow_clock.timestamp("us", tz="America/Chicago"))}))], [_clocks] * 3)
    _twice = _arrow_clock.Table.from_pandas(visits.assign(end=visits["at"]))
    check("two such columns in one Arrow table are each told the reader's own table",
          re.findall("first: (.*)", "\n".join(_noted(lambda: god.run("_twice then add [h] as hour([at]), [e] as hour([end])", _twice=_twice)))),
          [f'import pyarrow.compute as pc; _twice = _twice.set_column({place}, "{name}", pc.local_timestamp(_twice["{name}"]))'
           for place, name in ((1, "at"), (2, "end"))])
except ImportError as gone:
    print(f"  arrow: not checked here, because {gone.name} is not installed. A skip is not a pass.")
check("a table the reader gave no name is `your_data`",
      ["first: your_data[" in note for note in _of_the_clock(lambda: collect(visits.head(2) >> add(h=god.hour(col.at))))], [True])
check("and so is another table that a `join` brings",
      ["first: your_data[" in note for note in _of_the_clock(
          lambda: collect(visits >> god.join(visits[["id", "at"]].rename(columns={"at": "seen"}), by=col.id) >> add(h=god.hour(col.seen))))], [True])
dates = pd.DataFrame({"x": pd.Series([datetime.date(2026, 1, 2), None], dtype=object)})
check("a column of datetime.date is a date to the grammar",
      god.run("dates then add [y] as year([x])", dates=dates).y.tolist()[0], 2026)
# 2026-12-05: a day Python holds was refused as a value god could not write.
# It is written as the grammar writes a day, wherever a value goes.
_days = pd.DataFrame({"when": pd.to_datetime(["2025-11-03", "2026-01-15", "2026-03-03"]),
                      "n": [1, 2, 3]})
_jan15 = datetime.date(2026, 1, 15)
check("a datetime.date is written as to_date",
      (_days >> keep(col.when > _jan15)).written().splitlines()[-1],
      '  then keep where ([when] > to_date("2026-01-15"))')
check("and the comparison runs and answers",
      list(collect(_days >> keep(col.when > _jan15))["n"]), [3])
check("a day is a value in a set",
      list(collect(_days >> keep(is_in(col.when, _jan15, datetime.date(2025, 11, 3))))["n"]), [1, 2])
check("and a value add writes",
      collect(_days >> add(start=_jan15) >> take(1))["start"].astype(str).tolist(), ["2026-01-15"])
check("and a value fill_missing puts in a hole",
      collect(pd.DataFrame({"d": pd.to_datetime(["2026-01-01", None])}) >> god.fill_missing(d=_jan15))["d"]
      .astype(str).tolist(), ["2026-01-01", "2026-01-15"])
check("and an answer of when",
      (_days >> add(w=god.when(col.n > 1, _jan15, otherwise=datetime.date(2020, 1, 1)))).written().splitlines()[-1],
      '  then add [w] as when([n] > 1, to_date("2026-01-15"), otherwise to_date("2020-01-01"))')
check("a date with a time of day is written with it",
      [str(col.when > datetime.datetime(2026, 1, 15, 10)), str(col.when > pd.Timestamp("2026-01-15 10:30:05.250"))],
      ['([when] > to_datetime("2026-01-15 10:00:00"))', '([when] > to_datetime("2026-01-15 10:30:05.25"))'])
check_error("and refused in a time zone, which the grammar's times have none of",
            lambda: keep(col.when > pd.Timestamp("2026-01-15 10:30", tz="UTC")), "in a time zone")
check_error("and where it is finer than the engine keeps",
            lambda: keep(col.when > pd.Timestamp("2026-01-15 10:30:05.000000001")), "a millionth of a second")
check("and pandas' NaT is missing, as its NaN is",
      keep(col.when == pd.NaT)._write(), "keep where ([when] is missing)")
# 2026-12-06: pandas has no value for a day alone, so `pd.Timestamp` of a
# day, `pd.to_datetime` and `df.day.max()` were refused as a date with a time
# of day, 00:00:00. At midnight and with no time zone it is a day, as numpy's
# day is, and the answer is the one pandas gives.
import numpy as _np  # noqa: E402

_timed = pd.DataFrame({"when": pd.to_datetime(["2026-01-14 00:00", "2026-01-15 00:00", "2026-01-15 10:30",
                                               "2026-01-16 00:00"]),
                       "n": [1, 2, 3, 4]})
_midnight = pd.Timestamp("2026-01-15")
check("pandas' Timestamp at midnight is a day",
      keep(col.when > _midnight)._write(), 'keep where ([when] > to_date("2026-01-15"))')
check("and a datetime64 column compared with it answers as pandas does",
      [list(collect(_timed >> keep(ask(col.when, _midnight)))["n"]) for ask in (
          lambda a, b: a > b, lambda a, b: a >= b, lambda a, b: a < b, lambda a, b: a <= b, lambda a, b: a == b)],
      [list(_timed[ask(_timed.when, _midnight)]["n"]) for ask in (
          lambda a, b: a > b, lambda a, b: a >= b, lambda a, b: a < b, lambda a, b: a <= b, lambda a, b: a == b)])
check("and so does the largest day of a column, as pandas hands it back",
      list(collect(_timed >> keep(col.when < _timed.when.max()))["n"]), [1, 2, 3])
check("numpy's day is one, held to the day or to the nanosecond",
      [str(col.when > _np.datetime64("2026-01-15")), str(_np.datetime64("2026-01-15T00:00:00.000000000") < col.when)],
      ['([when] > to_date("2026-01-15"))'] * 2)
check("and numpy's NaT is missing", keep(col.when == _np.datetime64("NaT", "ns"))._write(),
      "keep where ([when] is missing)")
check("numpy's date with a time of day is written as pandas' is",
      str(col.when > _np.datetime64("2026-01-15T10:30")), '([when] > to_datetime("2026-01-15 10:30:00"))')
# 2026-12-06: numpy cannot make a day of a moment held to the picosecond or
# finer, and its `OverflowError` about a conversion factor reached the reader.
check("numpy's date held finer than a nanosecond is a day at midnight",
      [str(col.when > _np.datetime64(0, "as")), str(col.when > _np.datetime64(86400 * 10**12, "ps"))],
      ['([when] > to_date("1970-01-01"))', '([when] > to_date("1970-01-02"))'])
check("and is a date and a time where it has a time of day",
      str(col.when > _np.datetime64(3600 * 10**15, "fs")), '([when] > to_datetime("1970-01-01 01:00:00"))')
# 2026-12-06: numpy's length of time counts as a whole number to Python, and
# met `int()`: Python's own `TypeError`.
check("a length of time is refused by name, numpy's, Python's and pandas'",
      [_message_of(lambda: god.add(x=_np.timedelta64(2, "h"))),
       _message_of(lambda: god.add(x=datetime.timedelta(hours=2)))],
      ["a length of time, 2 hours, cannot be written into a sentence: the grammar has no value for one. "
       "A date moved by whole days is `days_after`, and the days between two dates are `days_between`",
       "a length of time, 2:00:00, cannot be written into a sentence: the grammar has no value for one. "
       "A date moved by whole days is `days_after`, and the days between two dates are `days_between`"])
check("and numpy's NaT of one is missing, as its date's is",
      god.add(x=_np.timedelta64("NaT", "h"))._write(), "add [x] as missing")

print("\nthe engine is the one GOD_CLI names, or GOD_CLI is refused")
try:
    os.environ["GOD_CLI"] = str(Path(tempfile.gettempdir()) / "no-engine-here")
    check_error("a GOD_CLI naming no file is refused, not passed over",
                lambda: god.run("sales then take 1"), "and no file is there")
    os.environ["GOD_CLI"] = tempfile.gettempdir()
    check_error("a GOD_CLI naming a folder says so",
                lambda: god.run("sales then take 1"), "which is a folder, not the engine")
finally:
    os.environ.pop("GOD_CLI", None)
import subprocess  # noqa: E402
import traceback  # noqa: E402
from god.run import _binary, _state  # noqa: E402

with tempfile.TemporaryDirectory() as scratch:
    # An engine of another version that GOD_CLI names is used, and said once a
    # session. The flag is cleared first, since an earlier check may have named
    # the right engine.
    stand_in = Path(scratch) / "old-god-cli"
    stand_in.write_text('#!/bin/sh\n[ "$1" = "--version" ] && { echo "god-cli 0.0.9"; exit 0; }\n'
                        f'exec "{_binary()}" "$@"\n')
    stand_in.chmod(0o755)
    _state.pop("named_checked", None)
    os.environ["GOD_CLI"] = str(stand_in)
    try:
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            god.run("sales then take 1")
            god.run("sales then take 1")
        check("a GOD_CLI engine of another version is used, and said once a session",
              sum("which is god-cli 0.0.9, and this package is" in str(w.message) for w in caught), 1)
        other = Path(scratch) / "older-god-cli"
        other.write_text(stand_in.read_text().replace("0.0.9", "0.0.8"))
        other.chmod(0o755)
        os.environ["GOD_CLI"] = str(other)
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            god.run("sales then take 1")
        check("and a second engine named partway through is said too",
              sum("which is god-cli 0.0.8, and this package is" in str(w.message) for w in caught), 1)
    finally:
        os.environ.pop("GOD_CLI", None)
        _state.pop("named_checked", None)

with tempfile.TemporaryDirectory() as scratch:
    # An engine built before `--language` refuses the flag, and is asked again
    # without it (2026-12-08), as R's binding asks it. The verbs answer, and a
    # refusal still arrives in god's words, in the text form.
    unspoken = Path(scratch) / "unspoken-god-cli"
    unspoken.write_text('#!/bin/sh\nfor a in "$@"; do [ "$a" = "--language" ] && '
                        '{ echo "god: \\`--language\\` is not an option" >&2; exit 2; }; done\n'
                        f'exec "{_binary()}" "$@"\n')
    unspoken.chmod(0o755)
    _state.pop("named_checked", None)
    os.environ["GOD_CLI"] = str(unspoken)
    try:
        check("an engine that does not know --language still answers the verbs",
              len(god.collect(god.god_table("sales") >> god.take(2))), 2)
        check_error("and still refuses in god's words",
                    lambda: god.collect(god.god_table("sales") >> god.keep(god.col.reveune > 1)),
                    "Did you mean `revenue`?")
    finally:
        os.environ.pop("GOD_CLI", None)
        _state.pop("named_checked", None)

with tempfile.TemporaryDirectory() as scratch:
    # The version check says nothing of an engine that cannot be started:
    # the refusal of the call does, with the fix (round 16).
    stuck = Path(scratch) / "not-an-engine"
    stuck.write_text("not a program\n")
    stuck.chmod(0o644)
    _state.pop("named_checked", None)
    os.environ["GOD_CLI"] = str(stuck)
    try:
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            try:
                god.run("sales then take 1")
            except GodError:
                pass
        check("an engine that cannot be started is not called too old to say its version",
              any("too old to say its version" in str(w.message) for w in caught), False)
    finally:
        os.environ.pop("GOD_CLI", None)
        _state.pop("named_checked", None)

# The everyday arithmetic shelf, dates in whole days, and text by position
# (2026-11-14): Python's own spellings where it has them, `abs` and `**`, and
# halves away from zero where Python's `round` takes them to the even.
words = pd.DataFrame({"n": [2.5, -2.5, 1234.0, 16.0, -4.0], "t": ["Order 1,204", "$9.50", "AB-12", "none", "v1.2.3"],
                      "a": ["2026-01-01"] * 5, "b": ["2026-01-31", "2026-01-01", "2025-12-25", "2026-03-01", "2026-01-02"]})
shelf = god.collect(words >> god.add(
    r=god.round_to(god.col.n, 0), h=god.round_to(god.col.n, -2), ab=abs(god.col.n), sq=god.square_root(god.col.n),
    p=god.col.n ** 2, l=god.log(god.col.n, 10),
    db=god.days_between(god.to_date(god.col.a), god.to_date(god.col.b)),
    f=god.first_characters(god.col.t, 2), la=god.last_characters(god.col.t, 2), m=god.characters_from(god.col.t, 2, 3),
    dg=god.digits_of(god.col.t)))
check("round_to takes a half away from zero", shelf["r"].tolist(), [3.0, -3.0, 1234.0, 16.0, -4.0])
check("and to hundreds with a negative count", shelf["h"].tolist(), [0.0, 0.0, 1200.0, 0.0, 0.0])
check("abs() is absolute", shelf["ab"].tolist(), [2.5, 2.5, 1234.0, 16.0, 4.0])
check("a square root of a negative is missing", [None if pd.isna(v) else v for v in shelf["sq"]], [1.5811388300841898, None, 35.12833614050059, 4.0, None])
check("** is power", shelf["p"].tolist(), [6.25, 6.25, 1522756.0, 256.0, 16.0])
check("days_between counts end minus start", shelf["db"].tolist(), [30, 0, -7, 59, 1])
check("first, last and from-a-position characters", [shelf["f"][0], shelf["la"][0], shelf["m"][0]], ["Or", "04", "rde"])
check("digits_of reads the first number, commas out, no sign", [None if pd.isna(v) else v for v in shelf["dg"]], [1204.0, 9.5, 12.0, None, 1.2])
_rounded = pd.DataFrame({"n": [2.55, 3.5]})
check_error("Python's round of a column names round_to", lambda: god.collect(_rounded >> god.add(x=round(god.col.n, 2))),
            "the grammar's word for it is `round_to`: `round_to(col.n, 2)`. It rounds a half away from zero, 2.5 to 3, and `round` rounds it to the even number, 2")
check_error("and writes the reader's own column and places", lambda: god.collect(_rounded >> god.add(x=round(god.col.n, 1))), "`round_to(col.n, 1)`")
check_error("a bare round is to a whole number", lambda: god.collect(_rounded >> god.add(x=round(god.col.n))), "`round_to(col.n, 0)`")
# Python's `%` and `//` (2026-12-04), which were Python's own TypeError: god's
# `remainder` and a division rounded below, with Python's own signs.
mods = pd.DataFrame({"n": [7.0, -7.0, 6.0, -6.0]})
moded = god.collect(mods >> god.add(r=god.col.n % 3, w=god.col.n // 2, z=10 % god.col.n, v=10 // god.col.n))
check("% is remainder, with the divisor's sign as Python's", moded["r"].tolist(), (mods["n"] % 3).tolist())
check("// is the whole number below, as Python's", moded["w"].tolist(), (mods["n"] // 2).tolist())
check("and a number before a column", [moded["z"].tolist(), moded["v"].tolist()],
      [(10 % mods["n"]).tolist(), (10 // mods["n"]).tolist()])
check("% and // are written as the grammar's words", str(god.col.n // 2 + god.col.n % 3),
      "(round_below([n] / 2) + remainder([n], 3))")

# A division by 0 is missing, however Python spells it, where pandas' own is `inf`.
nought = god.collect(pd.DataFrame({"n": [6, 0], "z": [0, 0]}) >> god.add(
    d=god.col.n / god.col.z, r=god.col.n % god.col.z, w=god.col.n // god.col.z, p=god.col.z ** -1,
    s=god.col.n / god.total(god.col.z), h=god.col.n / 2))
check("a division by 0 is missing in every spelling",
      [c for c in "drwps" if not nought[c].isna().all()], [])
check("and a division of 0 is 0", nought["h"].tolist(), [3.0, 0.0])
# 2026-12-05: an argument of a function was written inside the pair of
# parentheses its operator added, `round_below(([revenue] / 7))`, two pairs
# where the reader wrote one. R writes the same sentence.
check("an argument is written without its operator's own parentheses",
      [str(god.round_below(god.col.revenue / 7)), str(god.round_to(god.col.revenue * 2, 1)),
       str(god.when(god.col.revenue > 150, "large", otherwise="small")),
       str(god.total(god.col.revenue - god.col.cost)), str(abs(god.col.revenue - god.col.cost))],
      ["round_below([revenue] / 7)", "round_to([revenue] * 2, 1)",
       'when([revenue] > 150, "large", otherwise "small")', "total([revenue] - [cost])",
       "absolute([revenue] - [cost])"])
check("only a pair that holds the whole argument is left off",
      str(god.round_to((god.col.a - god.col.b) / (god.col.c - god.col.d), 1)),
      "round_to(([a] - [b]) / ([c] - [d]), 1)")
check("a parenthesis in a text value or a name is read past",
      [str(god.when(god.col.region == "(x)", "a", otherwise=None)), str(god.total(god.col["cost (net)"] + 1))],
      ['when([region] is "(x)", "a", otherwise missing)', "total([cost (net)] + 1)"])
check("and a value outside a function keeps its pair",
      (sales >> god.add(w=god.col.revenue / 7)).written().splitlines()[-1],
      "  then add [w] as ([revenue] / 7)")
check("an argument written so is read by the engine, and answers",
      god.collect(mods >> god.add(w=god.round_below(god.col.n / 2)))["w"].tolist(), (mods["n"] // 2).tolist())
# pandas' methods written on a column (2026-12-04), which were Python's
# AttributeError: each is told the grammar's word, with the reader's own
# column and values, when the pipeline runs. A name pandas does not have stays
# Python's own error.
_method = lambda value: lambda: god.collect(sales >> god.add(m=value))  # noqa: E731
check_error("pandas' .mean() is told average", _method(god.col.revenue.mean()),
            "the grammar's word for it is `average`: `average(col.revenue)`")
check_error("pandas' .round() is told round_to with the reader's places", _method(god.col.revenue.round(1)),
            "`round_to(col.revenue, 1)`")
check_error("pandas' .fillna() is told fill_missing with the reader's value",
            lambda: god.collect(sales >> god.add(cost=god.col.cost.fillna(0))), "`>> fill_missing(cost = 0)`")
check_error("pandas' .shift(-2) is told following, two rows on", _method(god.col.cost.shift(-2)), "following(col.cost, 2)")
check_error("pandas' .astype(str) is told to_text", _method(god.col.cost.astype(str)), "`to_text(col.cost)`")
check_error("pandas' .str is told the words for text", lambda: god.col.region.str, "`lower(col.region)`")
check("a name pandas does not have is still Python's own", hasattr(god.col.region, "foo"), False)
check("and .str answers hasattr with no, as before", hasattr(god.col.region, "str"), False)
check_error("pd.to_datetime is told god's own", lambda: pd.to_datetime(god.col.at),
            "`to_datetime(col.at)`. Where only the day is wanted, `to_date(col.at)`")
# A column given to `fill_missing` without its value (2026-12-05) was
# Python's own TypeError, "takes 0 positional arguments".
check_error("fill_missing without a value is told its shape, with the reader's column",
            lambda: god.collect(words >> god.fill_missing(god.col.n)),
            "`fill_missing` takes each column with the value to put in its holes: `fill_missing(n = 0)`")
try:
    god.collect(words >> god.fill_missing(god.col.n))
except Exception as caught:
    check("and is a GodError, so one except catches it", isinstance(caught, god.GodError), True)
# A refusal asking for a sort names a column the table has (2026-12-05).
check_error("a sort is asked for by the table's own time column",
            lambda: god.collect(pd.DataFrame({"year": [2001, 2002], "life": [1.0, 2.0]})
                                >> god.add(c=god.col.life - god.previous(god.col.life))),
            "Sort before it: `>> sort(col.year) >> add(c = col.life - previous(col.life))`")
check_error("round_to's places are written out", lambda: god.collect(words >> god.add(r=god.round_to(god.col.n, god.col.n))),
            "the second thing `round_to` takes is how many places to keep after the point")
# What the eighteenth test round found: a date's `-` is told the word for it,
# and a start counted from 0 is shown the reader's own call, counted from 1.
check_error("a date take a date is told days_between",
            lambda: god.collect(words >> god.add(da=god.to_date(god.col.a), db=god.to_date(god.col.b)) >> god.add(g=god.col.db - god.col.da)),
            "For the days between them: `days_between(col.da, col.db)`")
check_error("a start counted from 0 is shown the reader's own call from 1",
            lambda: god.collect(words >> god.add(c=god.characters_from(god.col.t, 0, 3))), "`characters_from(col.t, 1, 3)`")

# numpy's functions and Python's own, handed a column (round 18). numpy's
# four that mean a word are read as it, as R reads `sqrt()` and `abs()`; the
# rest are told the word by the engine, and Python's `sum`, `len` and `math`,
# which never hand god anything, by the binding. `np.mean` in an `add`
# answered each row's own value.
try:
    import numpy as np
    import math
except ImportError:
    print("  skip  numpy's functions on a column: numpy is not installed")
else:
    numpy_read = god.collect(words >> god.add(sq=np.sqrt(god.col.n), ab=np.abs(god.col.n), l=np.log(god.col.n),
                                              p=np.power(god.col.n, 2)) >> god.pick(god.col.sq, god.col.ab, god.col.l, god.col.p))
    spelled = god.collect(words >> god.add(sq=god.square_root(god.col.n), ab=god.absolute(god.col.n), l=god.log(god.col.n),
                                           p=god.power(god.col.n, 2)) >> god.pick(god.col.sq, god.col.ab, god.col.l, god.col.p))
    check("numpy's sqrt, abs, log and power are god's words", numpy_read.equals(spelled), True)
    check("numpy's number before a column is still an operator", str(np.int64(2) < god.col.n), "([n] > 2)")
    check("and a threshold numpy worked out", str(np.float64(2.5) * god.col.n), "(2.5 * [n])")
    check_error("np.mean of a column is told average, not answered row by row",
                lambda: god.collect(words >> god.add(m=np.mean(god.col.n))),
                "there is no function called `np.mean`; the grammar's word for it is `average`: `average(col.n)`")
    check_error("np.round is told round_to, with the reader's places",
                lambda: god.collect(words >> god.add(r=np.round(god.col.n, decimals=1))), "`round_to(col.n, 1)`")
    check_error("np.where is told when, with the reader's three",
                lambda: god.collect(words >> god.add(k=np.where(god.col.n > 2, "big", "small"))),
                "`when(col.n > 2, \"big\", otherwise = \"small\")`")
    check_error("Python's sum of a column is told total", lambda: sum(god.col.n), "`total(col.n)`")
    check_error("Python's len of a column is told row_count", lambda: len(god.col.t), "`row_count()`")
    check_error("math's sqrt of a column is told square_root", lambda: math.sqrt(god.col.n), "`square_root(col.n)`")
    check_error("Python's in is told is_in", lambda: "West" in god.col.t, "`is_in(col.t, ...)`")
    check("a column in a set is still one value", str(god.is_in(god.col.n, god.col.t)), "([n] is in {[t]})")

    # Round 19: numpy's operators in all but name answer again, as on 0.2.3,
    # and pandas' own functions, numpy's `select` and a length of time are
    # told the grammar's word.
    through = god.collect(words >> god.add(sq=np.square(god.col.n), rc=np.reciprocal(god.col.n), fa=np.fabs(god.col.n))
                          >> god.pick(god.col.sq, god.col.rc, god.col.fa))
    by_hand = god.collect(words >> god.add(sq=god.col.n * god.col.n, rc=1 / god.col.n, fa=god.absolute(god.col.n))
                          >> god.pick(god.col.sq, god.col.rc, god.col.fa))
    check("numpy's square, reciprocal and fabs answer as the operators", through.equals(by_hand), True)
    check("numpy's invert is not, as ~ is", str(np.invert(god.col.n > 2)), str(~(god.col.n > 2)))
    check("numpy's logical_and is and", str(np.logical_and(god.col.n > 2, god.col.n < 9)), "(([n] > 2) and ([n] < 9))")
    check_error("np.select is told when, with the reader's pairs and default",
                lambda: god.collect(words >> god.add(k=np.select([god.col.n > 9, god.col.n > 2], ["big", "mid"], "small"))),
                "`when(col.n > 9, \"big\", col.n > 2, \"mid\", otherwise = \"small\")`")
    check_error("and with no default, none is written",
                lambda: god.collect(words >> god.add(k=np.select([god.col.n > 9], ["big"]))),
                "`when(col.n > 9, \"big\", otherwise = None)`")
    holes = pd.DataFrame({"cost": [40.0, None, 50.0]})
    check_error("pd.isna of a column is told is_missing, not answered no",
                lambda: god.collect(holes >> god.keep(pd.isna(god.col.cost))),
                "pandas' `isna` reads the values a table holds, and a column in a pipeline holds none until the pipeline runs. "
                "The grammar asks it of every row: `is_missing(col.cost)`")
    check_error("pd.notna is told the other way", lambda: pd.notna(god.col.cost), "`~is_missing(col.cost)`")
    check_error("pd.to_datetime of a column is told to_datetime, not about len",
                lambda: pd.to_datetime(god.col.a), "The grammar asks it of every row: `to_datetime(col.a)`")
    check_error("pd.to_numeric is told to_number", lambda: pd.to_numeric(god.col.t), "`to_number(col.t)`")
    check_error("a column's position is told take and first", lambda: god.col.n[0], "`take(3)`, `first(col.n)`")
    check_error("Python's int of a column is told round_below", lambda: int(god.col.n), "`round_below(col.n)`")
    _dated = pd.DataFrame({"a": ["2026-01-30"], "d": pd.to_datetime(["2026-01-30"])})
    check_error("a length of time beside a date is told days_after",
                lambda: god.collect(_dated >> god.add(x=god.to_date(god.col.a) + pd.Timedelta(days=30))), "`days_after(to_date(col.a), 30)`")
    check_error("and taken away, the days before", lambda: god.collect(_dated >> god.add(x=god.col.d - pd.Timedelta(days=7))), "`days_after(to_date(col.d), -7)`")
    check("take counts with numpy's whole numbers", len(god.collect(words >> god.take(np.int64(2)))), 2)
    check_error("np.round of np.mean is told in the grammar's words at once",
                lambda: god.collect(words >> god.summarize(m=np.round(np.mean(god.col.n), 2))),
                "`round_to(average(col.n), 2)`")
    check_error("np.std is told standard_deviation, the sample's",
                lambda: god.collect(words >> god.summarize(m=np.std(god.col.n))), "numpy's is the population's")
    check("numpy's threshold beside a column still answers",
          len(god.collect(words >> god.keep(god.col.n > words.n.mean()))), 1)

    # Round 20: numpy handed a list of columns answers again, as on 0.2.3, and
    # an example keeps what numpy was told by name: the weights, the rows, the
    # default and the note.
    across = god.collect(words >> god.add(s=np.sum([god.col.n, god.col.n], axis=0), m=np.mean([god.col.n, god.col.n * 3], axis=0),
                                          d=np.dot([1, 2], [god.col.n, god.col.n])) >> god.pick(god.col.s, god.col.m, god.col.d))
    by_hand = god.collect(words >> god.add(s=god.col.n + god.col.n, m=(god.col.n + god.col.n * 3) / 2,
                                           d=1 * god.col.n + 2 * god.col.n) >> god.pick(god.col.s, god.col.m, god.col.d))
    check("numpy's sum, mean and dot of several columns answer as the operators", across.equals(by_hand), True)
    check("and numpy's stack of them is numpy's own", str(np.stack([god.col.n, god.col.t]).sum(axis=0)), "([n] + [t])")
    check_error("pd.isna still asks for an array and is told is_missing",
                lambda: god.collect(holes >> god.add(m=pd.isna(god.col.cost))), "`is_missing(col.cost)`")
    check_error("np.average with weights is told the weighted total",
                lambda: god.collect(words >> god.summarize(m=np.average(god.col.n, weights=god.col.n))),
                "`total(col.n * col.n) / total(when(~is_missing(col.n), col.n, otherwise = None))`")
    weighted = god.collect(words >> god.summarize(m=god.total(god.col.n * god.col.n) / god.total(god.when(~god.is_missing(god.col.n), god.col.n, otherwise=None))))
    check("and pasted, it answers numpy's own", round(float(weighted.m[0]), 9), round(float(np.average(words.n, weights=words.n)), 9))
    check_error("np.mean's where is the rows asked for",
                lambda: god.collect(words >> god.summarize(m=np.mean(god.col.n, where=god.col.n > 2))), "`average(when(col.n > 2, col.n, otherwise = None))`")
    check_error("np.std inside np.round keeps the note",
                lambda: god.collect(words >> god.summarize(m=np.round(np.std(god.col.n), 1))), "numpy's is the population's")
    check_error("np.select of numbers with no default is numpy's 0",
                lambda: god.collect(words >> god.add(k=np.select([god.col.n > 9, god.col.n > 2], [3, 2]))),
                "`when(col.n > 9, 3, col.n > 2, 2, otherwise = 0)`")
    check_error("Python's in on a list is told is_in, with the column",
                lambda: god.collect(words >> god.keep(god.col.t in ["a", "b"])),
                "Python's `in` asks for one yes or no, and a column has one on every row. The grammar's word asks each row: `god.is_in(god.col.t, \"a\", \"b\")`")
    check_error("and with no line to read, the column alone",
                lambda: _unread(lambda: god.collect(words >> god.keep(god.col.t in ["a", "b"]))), "`is_in(col.t, ...)`")
    # Round 21: `not in` is the same instruction as `in`, and was told the
    # example for `in`, which pasted keeps the rows the reader left out.
    check_error("Python's not in on a list is told ~is_in",
                lambda: god.collect(words >> god.keep(god.col.t not in ["a", "b"])), '`~god.is_in(god.col.t, "a", "b")`')
    check_error("and with no line to read, its own word for the question",
                lambda: _unread(lambda: god.collect(words >> god.keep(god.col.t not in ["a", "b"]))),
                "Python's `not in` asks each value whether it is the column, and wants one yes or no, "
                "where a column has one on every row. Ask it of each row: `~is_in(col.t, ...)`")
    check_error("Python's not in of a calculation is told the calculation",
                lambda: god.keep((god.col.n + 1) not in [2]), "`~god.is_in(god.col.n + 1, 2)`")
    check_error("and dots with no line to read",
                lambda: _unread(lambda: god.keep((god.col.n + 1) not in [2])),
                "`~is_in(..., ...)`, with what `not in` asked about where the dots are")
    check_error("a text not in a column is told ~is_in and ~contains",
                lambda: "West" not in god.col.t,
                "`~is_in(col.t, ...)` for one of several values, or `~contains(col.t, ...)`")
    check_error("numpy's length of time is told days_after, not int()",
                lambda: god.collect(_dated >> god.add(x=god.col.d + np.timedelta64(30, "D"))), "`days_after(to_date(col.d), 30)`")

check_error("add_rows to a misspelled table suggests the one it meant",
            lambda: god.run("sales then add_rows salse"), "Did you mean `sales`?")
# Round 16: a verb that refuses inside a helper shows its own frame alone.
try:
    god.collect(sales >> god.rename(**{"x": 3}))
except GodError as e:
    package = str(Path(god.__file__).parent)
    inside = [f for f in traceback.extract_tb(e.__traceback__) if f.filename.startswith(package)]
check("a verb that refuses inside a helper carries one of god's frames, its own",
      [f.name for f in inside], ["rename"])
check("a written truth is a question to when, as R's FALSE is",
      god.when(False, god.col.revenue, otherwise=god.col.revenue)._text, "when(no, [revenue], otherwise [revenue])")
# Round 20's finding 7: a truth Python's `is` made of a column was kept as a
# sentence, `keep(no)`, without a word. It is refused in each seat, its
# example in the reader's own spelling; a truth written out answers still.
check_error("Python's is None in keep is told is_missing, not kept as no",
            lambda: god.collect(sales >> god.keep(god.col.cost is None)),
            "Python answers `is` itself, of the column as a whole, so `keep` was handed one `False` "
            "for the whole table. Ask it of each row: `god.is_missing(god.col.cost)`")
check_error("is not None as when's question is told ~is_missing",
            lambda: god.when(god.col.cost is not None, god.col.cost, otherwise=0),
            "so `when` was handed one `True` for the whole table. Ask it of each row: `~god.is_missing(god.col.cost)`")
check_error("is None as add's value is told is_missing",
            lambda: god.add(gone=god.col.cost is None),
            "so `add` was handed one `False` for the whole table. Ask it of each row: `god.is_missing(god.col.cost)`")
# 2026-12-05: a column of another package, compared with Python's own `==`,
# handed `keep` one `False`, and `keep where no` kept no rows without a word.
# Any object without god's `==` does it; gog's `gog.col` is the one a page
# with both packages on it reaches for.
class _Elsewhere:
    pass


check_error("another package's column compared in keep is refused, not kept as no",
            lambda: god.collect(sales >> god.keep(_Elsewhere() == "West")),
            "`keep` was handed Python's own `False`: a comparison of two Python values")
check_error("and != is not kept as yes",
            lambda: god.keep(_Elsewhere() != "West"),
            "`keep` was handed Python's own `True`")
# 2026-12-06: two values of the reader's own, `n == 3`, were told "A column
# is written `col.region`", which read as a column written wrong.
_n = 3
check_error("two Python values compared in keep are told what they are",
            lambda: god.keep(_n == 3),
            "`keep` was handed Python's own `True`: a comparison of two Python values, which Python made "
            "before god saw it, so it is the same for every row. A condition on a column names the column "
            'with god\'s `col`: `keep(col.region == "West")`')
check("a truth written out is still a sentence",
      god.keep(True)._write(), "keep where yes")
# 2026-12-06: `keep(n > 3)` was `keep where yes`, every row kept without a
# word: only `==` and `!=` were read. The corpus writes `keep(True)` on
# purpose, so a truth written out stays a sentence.
_big = [3]
check("every comparison of Python's in keep is refused, with the words == is told",
      [_message_of(lambda: god.keep(_n > 3)), _message_of(lambda: god.keep(len(sales) >= 1)),
       _message_of(lambda: god.keep(_n < 3)), _message_of(lambda: god.keep(_n in _big))],
      ["`keep` was handed Python's own `False`: a comparison of two Python values, which Python made "
       "before god saw it, so it is the same for every row. A condition on a column names the column "
       'with god\'s `col`: `keep(col.region == "West")`',
       "`keep` was handed Python's own `True`: a comparison of two Python values, which Python made "
       "before god saw it, so it is the same for every row. A condition on a column names the column "
       'with god\'s `col`: `keep(col.region == "West")`',
       "`keep` was handed Python's own `False`: a comparison of two Python values, which Python made "
       "before god saw it, so it is the same for every row. A condition on a column names the column "
       'with god\'s `col`: `keep(col.region == "West")`',
       "`keep` was handed Python's own `True`: a comparison of two Python values, which Python made "
       "before god saw it, so it is the same for every row. A condition on a column names the column "
       'with god\'s `col`: `keep(col.region == "West")`'])
_everything = True
check("and a truth an or hands on past a comparison is the reader's to choose, and a sentence",
      [god.keep(_everything or god.col.region == "West")._write(),
       god.keep(_n > 1 or god.col.region == "West")._write()],
      ["keep where yes", "keep where yes"])
check("as are keep(True) and keep(False), the corpus's own",
      [god.keep(True)._write(), god.keep(False)._write()], ["keep where yes", "keep where no"])
# 2026-12-05: `str(col.x)` and an f-string with a column were the text
# `"[x]"`, kept as a value without a word.
check_error("str of a column is told to_text",
            lambda: god.add(x=str(god.col.region)),
            "so a column in it is only its name in brackets, not its values. The grammar's word for text "
            "made from each row is `to_text`: `to_text(col.region)`")
check_error("an f-string of columns is told join_text",
            lambda: god.add(x=f"{god.col.region}-{god.col.product}"),
            '`join_text(col.region, "-", col.product)`')
check_error("and so is text joined with +",
            lambda: god.add(x=str(god.col.region) + " " + str(god.col.product)),
            '`join_text(col.region, " ", col.product)`')
check("text a reader wrote with brackets in it is still text",
      god.collect(sales >> god.add(x="[draft]") >> god.take(1))["x"].tolist(), ["[draft]"])
check("str of an expression is still its text",
      str(god.col.revenue * 2), "([revenue] * 2)")
# 2026-12-06: a computed piece of an f-string was shown in the grammar's
# words, `join_text("Total: ", ([revenue] * 2))`, which Python cannot read.
_told = _message_of(lambda: god.add(x=f"Total: {god.col.revenue * 2}"))
# 2026-12-06: and a number was handed to `join_text` bare, an example the
# grammar refuses, since `join_text` joins text. Arithmetic goes through
# `to_text`, and the example answers.
check_error("a computed piece of an f-string is spelled as Python writes it, a number through to_text",
            lambda: god.add(x=f"Total: {god.col.revenue * 2}"), '`join_text("Total: ", to_text(col.revenue * 2))`')
check("and the example it gives is Python that builds the same piece",
      str(eval(_told[_told.index("`join_text(") + 1:_told.rindex("`")], vars(god))),
      'join_text("Total: ", to_text([revenue] * 2))')
check("and it runs, where the bare number was refused",
      god.collect(sales >> god.add(x=eval(_told[_told.index("`join_text(") + 1:_told.rindex("`")], vars(god)))
                  >> god.take(1))["x"].tolist(), ["Total: 200"])
check("a function that answers a number goes through to_text too, and a lone column as written",
      [_message_of(lambda: god.add(x=f"n={god.row_count()}")).rpartition(": ")[2],
       _message_of(lambda: god.add(x=f"r={god.col.revenue}")).rpartition(": ")[2]],
      ['`join_text("n=", to_text(row_count()))`', '`join_text("r=", col.revenue)`'])
check("and one piece alone is to_text already, so it is not wrapped twice",
      _message_of(lambda: god.add(x=f"{god.col.revenue * 2}")).rpartition(": ")[2], "`to_text(col.revenue * 2)`")
# 2026-12-06: a format after the colon was dropped without a word,
# `f"{col.revenue / 3:.2f}"` shown `to_text(col.revenue / 3)`.
check_error("a piece Python was given a format for stands as dots, and the format is said to be lost",
            lambda: god.add(x=f"{god.col.revenue / 3:.2f}"),
            "`to_text(...)`, with the expression you put in the text where the dots are. The format Python "
            "was given for it is not kept, since the grammar writes each value its own way")
check_error("and so does one of str(col.x) with a width",
            lambda: god.add(x=f"Region {str(god.col.region):>12}"),
            '`join_text("Region ", ...)`, with the expression you put in the text where the dots are. The format')
# 2026-12-06: a piece of text holding a double quote was offered in the
# example, which the grammar refuses again.
check_error("text holding a double quote is never offered in the example",
            lambda: god.add(x=f'say "{god.col.region}"'),
            "`join_text(..., col.region, ...)`, with your own text where the dots are, in their order. A text "
            "value cannot hold a double quote, because the grammar ends one at the first and has no escape")
# 2026-12-06: `_Written.__format__` dropped the format: `f"{str(col.x):>12}"`
# lost its width where it was printed.
_shown = f"{str(god.col.region):>12}|{god.col.region:<10}|"
check("a format is kept on the text a column shows, where it is printed",
      _shown.replace("\u2063", "").replace("\u2062", ""), "    [region]|[region]  |")
check_error("and a format text cannot take is Python's refusal, as a str's is",
            lambda: f"{str(god.col.region):.2f}", "Unknown format code 'f'")
_told = _message_of(lambda: god.add(x=f"Area {god.upper(god.col.region)}"))
check("and one of text is accepted, and runs",
      god.collect(sales >> god.add(x=eval(_told[_told.index("`join_text(") + 1:_told.rindex("`")], vars(god)))
                  >> god.take(1))["x"].tolist(), ["Area WEST"])
check_error("a piece it cannot spell stands as dots, with what goes there",
            lambda: god.add(x=f"Rank {god.rank(god.col.revenue, desc=True)}"),
            '`join_text("Rank ", ...)`, with the expression you put in the text where the dots are')
# 2026-12-06: Python's `%` made text of a column as `"Region [region]"`,
# handed to a pipeline without a word.
check_error("text made with % is told join_text",
            lambda: god.add(x="Region %s" % god.col.region), '`join_text("Region ", col.region)`')
check_error("and with a tuple, which Python 3.11 and later make an f-string",
            lambda: god.add(x="%s-%s" % (god.col.region, god.col.product)), '`join_text(col.region, "-", col.product)`')
check_error("and str of a column inside an f-string",
            lambda: god.add(x=f"Region {god.col.region!s}"), '`join_text("Region ", col.region)`')
check("% of a column is still its remainder", str(god.col.revenue % 2), "remainder([revenue], 2)")
# 2026-12-06: logging does the `%` in its own code, and its text goes to a
# log, never a pipeline; it was marked with invisible separators all the
# same. So were warnings, which format their message with `%` too.
import logging as _logging  # noqa: E402

_log = io.StringIO()
_logger = _logging.getLogger("god-test-marks")
_handler = _logging.StreamHandler(_log)
_handler.setFormatter(_logging.Formatter("%(message)s"))
_logger.addHandler(_handler)
_logger.propagate = False
_logger.warning("cond: %s, col: %s", god.col.revenue > 100, str(god.col.region))
_logger.removeHandler(_handler)
_warned = io.StringIO()
with warnings.catch_warnings():
    warnings.simplefilter("always")
    _shown_warning, warnings.showwarning = warnings.showwarning, (
        lambda message, category, filename, lineno, file=None, line=None: _warned.write(
            warnings.formatwarning(message, category, filename, lineno, line)))
    try:
        warnings.warn(UserWarning(god.col.x))
    finally:
        warnings.showwarning = _shown_warning
check("% in logging and warnings, Python's own code, leaves the text unmarked",
      [_log.getvalue(), "⁣" in _warned.getvalue(), "UserWarning: [x]" in _warned.getvalue()],
      ["cond: ([revenue] > 100), col: [region]\n", False, True])
check_error("while a % the reader wrote is still told join_text",
            lambda: god.add(x="Region %s" % str(god.col.region)), '`join_text("Region ", col.region)`')
# 2026-12-06: a column's text asked for with no Python frame above, as
# `atexit.register(print, str(col.x))` does after the reader's code has
# ended, was Python's `ValueError: call stack is not deep enough`.
_atexit = subprocess.run(
    [sys.executable, "-c",
     "import sys, atexit; sys.path.insert(0, sys.argv[1]); import god; "
     "atexit.register(print, str(god.col.region)); atexit.register(print, god.col.region)",
     str(Path(__file__).resolve().parents[1])],
    capture_output=True, text=True)
check("a column's text printed with no Python frame above it prints, and nothing is raised",
      [_atexit.stdout.split("\n"), "Error" in _atexit.stderr], [["[region]", "[region]", ""], False])
# 2026-12-05: pandas' accessor names the tests a reader reached for it to make.
check_error(".str is told the text tests as well as the functions",
            lambda: god.col.product.str,
            '`starts_with(col.product, "...")`, `ends_with(col.product, "...")` and `contains(col.product, "...")`')
check_error("a minus sign in sort is told desc",
            lambda: god.sort(-god.col.revenue),
            "does not turn the order round. Largest first is `desc`: sort(col.revenue, desc=True)")
check_error("a table in add_combinations is told add_rows",
            lambda: god.add_combinations(sales),
            "the verb is `add_rows`")
check_error("is True, as a linter writes == True, is told ==",
            lambda: god.keep(god.col.region is True),
            "Ask it of each row: `god.col.region == True`")
check_error("is None of a calculation is told (...)",
            lambda: god.keep((god.col.cost + 1) is None),
            "`is_missing(...)`, with what `is` asked about where the dots are")
check("a truth written out answers still, in keep and add",
      [len(god.collect(sales >> god.keep(True))), len(god.collect(sales >> god.keep(False))),
       list(god.collect(sales >> god.add(always=True))["always"].unique())],
      [len(sales), 0, [True]])
check("is_missing, pasted where the refusal points, answers",
      len(god.collect(sales >> god.keep(god.is_missing(god.col.cost)))), int(sales["cost"].isna().sum()))
# Round 22: the truth was read only where a verb was handed it whole. Python
# 3.14 writes `not … is` as `is` then `not`; `&`, `|` and god's functions
# were handed the truth as a plain `no`; `and` and `or` handed on the other
# side alone; and an `is` of no column, a setting of the reader's, was refused.
check_error("not … is None is told ~is_missing on every Python",
            lambda: god.keep(not god.col.cost is None),
            "Python answers `is not` itself, of the column as a whole, so `keep` was handed one `True` "
            "for the whole table. Ask it of each row: `~god.is_missing(god.col.cost)`")
check_error("is None joined by & is told is_missing, named by the &",
            lambda: god.keep((god.col.cost is None) & (god.col.revenue > 200)),
            "so `&` was handed one `False` for the whole table. Ask it of each row: `god.is_missing(god.col.cost)`")
check_error("is None inside a function is told is_missing, named by the function",
            lambda: god.summarize(missing=god.total(god.to_number(god.col.cost is None))),
            "so `to_number` was handed one `False` for the whole table. Ask it of each row: `god.is_missing(god.col.cost)`")
check_error("is None joined by and is told the whole question, asked of each row",
            lambda: god.keep(god.col.cost is None and god.col.revenue > 200),
            "for the whole table. Ask it of each row: `god.is_missing(god.col.cost) & (god.col.revenue > 200)`")
check_error("and joined by or, which hands on only its other side",
            lambda: god.keep(god.col.cost is None or god.col.revenue > 400),
            "Ask it of each row: `god.is_missing(god.col.cost) | (god.col.revenue > 400)`")
check_error("with no line to read, is_missing and & are told apart",
            lambda: _unread(lambda: god.keep(god.col.cost is None and god.col.revenue > 200)),
            "Python answers `is` itself, of the column as a whole, and `and` then reads one `False` for the "
            "whole table. Ask it of each row, with `god.is_missing(god.col.cost)` where the `is` stands and `&` for "
            "`and`, each side in parentheses")
check_error("and | for or",
            lambda: _unread(lambda: god.keep(god.col.cost is None or god.col.revenue > 400)),
            "with `god.is_missing(god.col.cost)` where the `is` stands and `|` for `or`")
check_error("is None compared again is told the example for the is alone",
            lambda: god.keep((god.col.cost is None) == False),  # noqa: E712
            "and makes one `False` for the whole table. Ask it of each row, with `god.is_missing(god.col.cost)` "
            "where the `is` stands")
check_error("two truths in one call name the one the is made",
            lambda: god.add(always=True, gone=god.col.cost is not None),
            "so `add` was handed one `True` for the whole table. Ask it of each row: `~god.is_missing(god.col.cost)`")
_limit = None
check("an is of no column is the reader's own truth, and answers",
      [list(god.collect(sales >> god.add(capped=_limit is not None))["capped"].unique()),
       len(god.collect((sales if sales is not None else None) >> god.keep(True)))],
      [[False], len(sales)])
# Round 23: an operand the binding could not read was taken for a column, so
# a setting kept in a dict, read by `.get` or two attributes deep, or loaded
# beside another name on 3.13 and 3.14, was refused; and an `or` handed to
# the reader's own loader was read as the verb's.
_opts, _cache = {"limit": 100}, {}
_conf = type("_Conf", (), {})()
_conf.db = type("_Db", (), {})()
_conf.db.limit = 100
_above = int((sales["revenue"] > 100).sum())
check("a setting kept in a dict, by .get or two attributes deep, is the reader's own",
      [len(god.collect(sales >> god.keep(_opts["limit"] is None or god.col.revenue > _opts["limit"]))),
       len(god.collect(sales >> god.keep(_opts.get("limit") is None or god.col.revenue > 100))),
       len(god.collect(sales >> god.keep(_conf.db.limit is None or god.col.revenue > _conf.db.limit))),
       list(god.collect(sales >> god.add(capped=_opts["limit"] is not None))["capped"].unique())],
      [_above, _above, _above, [True]])


def _table(t, **options):
    return t


def _built(sales):
    # 3.13 and 3.14 load `sales` and `sales` in one instruction here.
    return _table(sales, strict=sales is not None) >> god.add(always=True)


check("a name loaded beside another, in a function, is read for what it holds",
      list(god.collect(_built(sales))["always"].unique()), [True])
check("an or handed to the reader's own function is not the verb's",
      len(god.collect(_table(sales, fresh=_cache.get("sales") is None or False) >> god.keep(god.col.revenue > 100))),
      _above)
_cost = god.col.cost
check_error("a column kept in a name is still refused, by its name",
            lambda: god.keep(_cost is None),
            "so `keep` was handed one `False` for the whole table. Ask it of each row: `is_missing(_cost)`")
check_error("a column of the reader's own table is still refused",
            lambda: god.keep(sales.cost is None),
            "so `keep` was handed one `False` for the whole table. Ask it of each row: `is_missing(col.cost)`")
# Ruled 2026-12-02: the reader's own table's column, read directly, is told
# god's spelling of it, where the dots filled with `sales.cost` would be
# pandas' `AttributeError`. A Series kept in a name keeps the dots: the
# binding cannot tell `s` from `sales.cost * 2`.
check_error("a column of the reader's table read by its key is told god's spelling",
            lambda: god.keep(sales["cost"] is None),
            "Ask it of each row: `is_missing(col.cost)`")
check_error("and is not None is told its ~",
            lambda: god.keep(sales.cost is not None),
            "so `keep` was handed one `True` for the whole table. Ask it of each row: `~is_missing(col.cost)`")
_spaced = pd.DataFrame({"unit cost": [1.0, None]})
check_error("a name that is not a Python name is told in brackets",
            lambda: god.keep(_spaced["unit cost"] is None),
            'Ask it of each row: `is_missing(col["unit cost"])`')
check_error("and joined by and, it is told the same spelling",
            lambda: god.keep(sales.cost is None and god.col.revenue > 1),
            "Ask it of each row, with `is_missing(col.cost)` where the `is` stands and `&` for `and`")
_kept = sales.cost
check_error("a column of the reader's table kept in a name keeps the dots",
            lambda: god.keep(_kept is None),
            "Ask it of each row: `is_missing(...)`, with what `is` asked about where the dots are")
check("the spelling it is told is accepted, and answers",
      len(god.collect(sales >> god.keep(eval("is_missing(col.cost)", vars(god))))), int(sales["cost"].isna().sum()))
check_error("an is inside an and inside an or is read on every Python",
            lambda: god.keep((god.col.cost is None and god.col.revenue > 1) or god.col.revenue > 400),
            "and `and` then reads one `False` for the whole table")
# Round 24: Python writes an EXTENDED_ARG before any argument past 255, so
# far down a long script or function, or past a long right side, the step
# beside an `is` was that prefix: on 3.10 an `or` of a column kept other rows
# without a word, and from 3.12 a column of the reader's own table did too.
_FILLER = [f't{i} = "label {i}"' for i in range(300)]


def _far(sentence, function=False):
    """The sentence at the foot of 300 lines, each a name and a constant of
    its own, as a long report script has; at a module's top level or in a
    function."""
    scope = {"god": god, "col": god.col, "keep": god.keep, "collect": god.collect, "sales": sales,
             "opts": {"limit": 100}}
    if function:
        body = "\n".join("    " + line for line in _FILLER + [f"return {sentence}"])
        exec(compile(f"def report(sales, opts):\n{body}\n", "<report>", "exec"), scope)
        return scope["report"](sales, scope["opts"])
    exec(compile("\n".join(_FILLER + [f"answer = {sentence}"]), "<report>", "exec"), scope)
    return scope["answer"]


check_error("far down a long script, an is joined by or is read as at the top",
            lambda: _far("collect(sales >> keep(col.cost is None or col.revenue > 400))"),
            "and `or` then reads one `False` for the whole table. Ask it of each row, with `is_missing(col.cost)`")
check_error("far down a long script, a column of the reader's own table is still refused",
            lambda: _far("collect(sales >> keep(sales.cost is None))"),
            "Ask it of each row: `is_missing(col.cost)`")
check_error("far down a long function, god's column is told by its spelling",
            lambda: _far("collect(sales >> keep(col.cost is None))", function=True),
            "Ask it of each row: `is_missing(col.cost)`")
_long = " & ".join(f"(col.revenue > {i})" for i in range(1, 40))
check_error("an is joined by or to a long right side is read as a short one",
            lambda: _far(f"collect(sales >> keep(col.cost is None or {_long}))"),
            "and `or` then reads one `False` for the whole table")
check("far down a long script, a setting is still the reader's own",
      len(_far('collect(sales >> keep(opts["limit"] is None or col.revenue > opts["limit"]))')),
      _above)
check_error("a set holding a column is refused, each row asked apart",
            lambda: god.collect(sales >> god.keep(god.is_in(god.col.revenue, god.col.region, 100))),
            "a set holds values written out, and `col.region` is read from the table")
try:
    import importlib.util as _util
    import polars as _pl
except ImportError:
    print("  skip  polars is not installed, so a polars table never read is not asked")
else:
    # A table nothing reads is never asked whether god can read it (round
    # 16): a polars table where pyarrow is missing was refused for it right
    # after the warning that the pipeline never reads it.
    real = _util.find_spec
    _util.find_spec = lambda name, *rest: None if name == "pyarrow" else real(name, *rest)
    try:
        with warnings.catch_warnings(record=True):
            warnings.simplefilter("always")
            check("a polars table never read answers, pyarrow or not",
                  len(god.run("sales then take 2", sales=sales, products=_pl.DataFrame({"product": ["Widget"]}))), 2)
        check_error("and one the pipeline reads is told to install pyarrow",
                    lambda: god.run("sales then join products by [product]", sales=sales,
                                    products=_pl.DataFrame({"product": ["Widget"], "maker": ["Acme"]})),
                    "`products` is a polars table, which DuckDB reads through pyarrow")
    finally:
        _util.find_spec = real
try:
    repr(sales >> keep(col.reveune > 1))
except GodError as e:
    package = str(Path(god.__file__).parent)
    inside = [f for f in traceback.extract_tb(e.__traceback__) if f.filename.startswith(package)]
check("a refused pipeline shown at a prompt carries one of god's frames",
      [f.name for f in inside], ["__repr__"])
try:
    (sales >> take(1)).shape
except GodError as e:
    shown = f"{type(e).__module__}.{type(e).__qualname__}"
check("a table question asked of a plan is shown as god's one error", shown, "god.GodError")
try:
    collect(sales >> keep(col.reveune > 1))
except GodError as e:
    shown = f"{type(e).__module__}.{type(e).__qualname__}"
check("and so is every other refusal, under the one name", shown, "god.GodError")
# Round 4: a verb's own refusal was still shown by the name of the module that
# raised it. `god_table`'s is checked where the suite has a file to refuse.
try:
    god.rename(x=3)
except GodError as e:
    shown = traceback.format_exception_only(e)[0].split(":")[0]
check("a verb's own refusal is shown as god.GodError too", shown, "god.GodError")
try:
    (sales >> take(1)).shape
except GodError as e:
    shown = e._render_traceback_()[0].split(":")[0]
check("and a notebook shows a table question as GodError, not by its class's own name",
      shown, "GodError")
whole = pd.DataFrame({"x": pd.Series([1, None, 3], dtype=object)})
check("object whole numbers with a hole come back 64-bit",
      str(god.run("whole then take 3", whole=whole).x.dtype), "Int64")
check("help(name) opens a page about name",
      god.name.__doc__.splitlines()[0], "`name`: the name of the column being considered, inside `where(...)`.")
check("the engine says its version, and it is this package's",
      subprocess.run([_binary(), "--version"], capture_output=True, text=True).stdout.strip(),
      f"god-cli {god.__version__}")
wide = pd.DataFrame([[1] * 60000], columns=[f"gene_{i:06d}" for i in range(60000)])
check("a table too wide for the command line still answers",
      god.run("wide then take 1", wide=wide).shape[1], 60000)

print("\nthe same pipeline, written as dplyr")

check(
    "show_as returns the translation",
    god.show_as('sales then keep where [region] is "West" then take 10').strip(),
    'sales |>\n  filter((region == "West")) |>\n  head(10)',
)

# **It returns and does not print, and both halves matter.** A notebook and a
# prompt each show what an expression evaluates to, so a `show_as` that printed
# as well would show the query twice; the book had exactly that on two pages.
# The repr is the text rather than a quoted string with `\n` in it, because the
# thing being echoed is a query someone asked to read.
_written = god.show_as('sales then take 1', "sql")
check("show_as reprs as the query itself", repr(_written), str(_written))
check("show_as is still a string", isinstance(_written, str), True)
# The same text R returns, last newline and all: R's dropped it until round 9.
check("show_as's text ends in a newline, as R's does", _written.endswith("\n"), True)

_out = io.StringIO()
with contextlib.redirect_stdout(_out):
    god.show_as('sales then take 1', "sql")
check("show_as prints nothing of its own, and neither does R's", _out.getvalue(), "")

# **Every table a join names is described**, not only the head. The second is
# found in scope the way the first is, because `show_as` resolves the same
# names `run` does; describing the head alone left the grammar refusing a
# sentence the caller could run.
products = pd.DataFrame({"product": ["Widget", "Gadget"], "maker": ["Acme", "Bolt"]})
check(
    "show_as describes every table a join names",
    god.show_as("sales then join products by [product] then sort [revenue] then take 3").strip(),
    "sales |>\n  left_join(products, by = join_by(product), na_matches = \"never\") |>\n  arrange(revenue) |>\n  head(3)",
)

print("\nwhat a pipeline does to the table, drawn")

# **Nothing here runs the pipeline**, and that is the point of the feature: the
# grammar reads the whole sentence against the columns before anything executes,
# so the drawing is available while the answer is not.

_steps = god.show_steps("sales then summarize [gross] as total([revenue]) by [region]")

check("a column the step makes is marked", "+gross" in _steps.text, True)
check(
    "and the ones it takes away are marked where they leave",
    "-product" in _steps.text,
    True,
)

# **The drawing resolves the same names `show_as` does**, because both ask the
# one lookup. A join names a second table, and the drawing gives it a row of its
# own under the step that reads it.
check(
    "a table joining in gets a row of its own",
    "└ products" in god.show_steps("sales then join products by [product]").text,
    True,
)

# **A refused sentence is still drawn**, which is the thing an error message on
# its own cannot do: it says how far the pipeline got, and where the column went.
_refused = god.show_steps(
    'sales then summarize [g] as total([revenue]) by [region] then keep where [product] is "x"'
).text
check("a refused sentence is drawn as far as it checked", "+g" in _refused, True)
check(
    "and carries the refusal under the words that stopped it", "^^" in _refused, True
)

# **A prompt gets the ladder and a page gets the picture**, and neither is an
# argument anybody passes: the notebook asks for HTML and nothing else does.
check("the picture is a whole document", _steps.svg.startswith("<svg "), True)
check("the page hook is the picture", _steps._repr_html_(), _steps.svg)
check("the prompt gets the ladder", repr(_steps), _steps.text.rstrip("\n"))
check("and it does not end on a blank line", repr(_steps).endswith("\n"), False)

_out = io.StringIO()
with contextlib.redirect_stdout(_out):
    god.show_steps("sales then take 1")
check("show_steps prints nothing of its own", _out.getvalue(), "")

print("\nthe verbs write the grammar's own sentence")

# **Asserted on the text rather than on the rows**, deliberately. A verb's whole
# job is to write a sentence; checking the frame it eventually produces would
# pass just as happily on a sentence that meant something else and happened to
# agree on this fixture.

from god import (  # noqa: E402
    add, add_combinations, all_but, average, col, collect, keep,
    largest,
    fill_missing, first_present, kind, lengthen, lower, matching, name, pick,
    rank, row_count, row_number, smallest,
    sort, summarize, upper, value, when, where, widen,
    take, take_last, total,
    to_number, to_text, to_date, round_below, round_above,
    trim, characters, replace_text, split_text, between,
    starts_with, ends_with, contains, is_in, is_missing,
    year, month, day, weekday, hour,
    running_total, previous, following,
)

check("keep translates Python's equality",
      (sales >> keep(col.region == "West")).written(),
      'sales\n  then keep where ([region] is "West")')

check("pick names its columns",
      (sales >> pick(col.product, col.revenue)).written(),
      "sales\n  then pick [product, revenue]")

check("all_but inverts the list rather than adding a verb",
      (sales >> pick(all_but(col.cost))).written(),
      "sales\n  then pick all_but [cost]")

check("add names the column it makes",
      (sales >> add(margin = col.revenue - col.cost)).written(),
      "sales\n  then add [margin] as ([revenue] - [cost])")

check("summarize carries its grouping",
      (sales >> summarize(total = total(col.revenue), by = col.product)).written(),
      "sales\n  then summarize [total] as total([revenue]) by [product]")

check("several grouping columns are written as a list",
      (sales >> summarize(n = row_count(), by = [col.region, col.product])).written(),
      "sales\n  then summarize [n] as row_count() by [region, product]")

# 2026-12-06: a column kept as it is was refused here, in words of Python's
# own, where R writes `[revenue]` into the sentence and the grammar answers.
check("a bare column in summarize is written as R writes it",
      (sales >> summarize(col.revenue, t = total(col.revenue), by = col.region)).written(),
      "sales\n  then summarize [revenue], [t] as total([revenue]) by [region]")
check_error("and the grammar tells it, with a wrap that fits the column and the add that keeps every row",
            lambda: collect(sales >> summarize(col.product, t = total(col.revenue), by = col.region)),
            "`product = largest(col.product)`, or `smallest`, or `first` after a `sort`. To keep every "
            "row, with its group's value beside it, the verb is `add`: `add(t = total(col.revenue), by = col.region)`")

check("descending is a modifier on a column",
      (sales >> sort(col.revenue, col.cost, desc=col.revenue)).written(),
      "sales\n  then sort [revenue] descending, [cost]")

# **Which way an order runs is said once, in `desc`** (2026-12-22). It was a
# function around the column until then.
for _label, _made, _says in [
    ("one column takes True", sales >> sort(col.revenue, desc=True), "sort [revenue] descending"),
    ("False is what sort does anyway", sales >> sort(col.revenue, desc=False), "sort [revenue]"),
    ("one of several is named", sales >> sort(col.region, col.revenue, desc=col.revenue),
     "sort [region], [revenue] descending"),
    ("two of three are named in a list", sales >> sort(col.region, col.revenue, col.cost, desc=[col.region, col.cost]),
     "sort [region] descending, [revenue], [cost] descending"),
    ("an empty list turns nothing round", sales >> sort(col.region, desc=[]), "sort [region]"),
    ("missing goes beside it", sales >> sort(col.cost, desc=True, missing="first"), "sort [cost] descending missing first"),
    ("rank takes the same", sales >> add(r=rank(col.revenue, desc=True)), "add [r] as rank([revenue] descending)"),
]:
    check(f"desc: {_label}", _made.written(), f"sales\n  then {_says}")
for _label, _thunk, _told in [
    ("the text form's descending()", lambda: sales >> sort(god.descending(col.cost)),
     "Largest first is `desc` here: sort(col.cost, desc=True), or rank(col.cost, desc=True)"),
    ("a minus sign in rank", lambda: sales >> add(r=rank(-col.cost)), "rank(col.cost, desc=True)"),
    ("a minus sign beside another column", lambda: sales >> sort(col.region, -col.cost),
     "sort(col.region, col.cost, desc=col.cost)"),
    ("True for two columns", lambda: sales >> sort(col.region, col.cost, desc=True),
     "does not say which of the 2 columns runs largest first. Name it, as in sort(col.region, col.cost, desc=col.cost)"),
    ("a flag for each column", lambda: sales >> sort(col.region, col.cost, desc=[False, True]),
     "sort(col.region, col.cost, desc=col.cost)"),
    ("a column that is not in the order", lambda: sales >> sort(col.region, desc=col.cost),
     "Put it in the order too: sort(col.region, col.cost, desc=col.cost)"),
    ("a misspelled column", lambda: sales >> sort(col.region, col.cost, desc=col.regoin), "Did you mean `col.region`?"),
    ("desc with no column beside it", lambda: sales >> sort(desc=col.region), "sort(col.region, desc=True)"),
    ("a text that is no column", lambda: sales >> sort(col.region, desc="yes"), "`sort(desc=)` takes True, or the names"),
    ("a number", lambda: sales >> add(r=rank(col.cost, desc=1)), "`rank(desc=)` takes True, or the names"),
    ("rank told of another column", lambda: sales >> add(r=rank(col.cost, desc=col.revenue)), "rank(col.cost, desc=True)"),
]:
    check_error(f"desc: {_label} is told what to write", _thunk, _told)

check("take counts rows", (sales >> take(3)).written(), "sales\n  then take 3")

check("the steps chain in the order they were written",
      (sales >> keep(col.revenue > 100) >> take(2)).written(),
      "sales\n  then keep where ([revenue] > 100)\n  then take 2")

print("\nthe table's own name reaches the sentence")

# The one thing Python had to solve differently from R: `>>` hands over a frame
# with no name attached, so the caller's scope is read backwards to find it.
check("a named frame keeps its name",
      (sales >> take(1)).written().splitlines()[0], "sales")
check("a frame with no name of its own falls back, as R does",
      (pd.DataFrame({"a": [1]}) >> take(1)).written().splitlines()[0], "table")

print("\nPython's habits become the grammar's words")

def written(pipeline):
    return pipeline.written().replace("sales\n  then keep where ", "")

check("!= becomes is not", written(sales >> keep(col.region != "West")), '([region] is not "West")')
check("& becomes and", written(sales >> keep((col.revenue > 1) & (col.cost > 1))), "(([revenue] > 1) and ([cost] > 1))")
check("| becomes or", written(sales >> keep((col.revenue > 1) | (col.cost > 1))), "(([revenue] > 1) or ([cost] > 1))")
check("~ becomes not", written(sales >> keep(~(col.region == "West"))), '(not ([region] is "West"))')
check("is_in becomes a set", written(sales >> keep(is_in(col.region, "West", "East"))), '([region] is in {"West", "East"})')
check("a negated is_in is not in", written(sales >> keep(~is_in(col.region, "West"))), '([region] is not in {"West"})')
check("is_missing becomes is missing", written(sales >> keep(is_missing(col.cost))), "([cost] is missing)")
check("and its negation has its own words", written(sales >> keep(~is_missing(col.cost))), "([cost] is not missing)")
# **The five questions are functions with the column first, as R writes them**
# (2026-12-22). They were methods, and R wrote three other shapes, so the two
# languages differed in more than how a column is named.
check("a set held in a variable is taken whole, and values join it",
      [written(sales >> keep(is_in(col.region, _set))) for _set in (["West", "East"], ("West", "East"))]
      + [written(sales >> keep(~is_in(col.region, ["West"], "East")))],
      ['([region] is in {"West", "East"})'] * 2 + ['([region] is not in {"West", "East"})'])
check("starts with, ends with and contains put their word between the two",
      [written(sales >> keep(starts_with(col.region, "W"))), written(sales >> keep(~ends_with(col.region, col.product))),
       written(sales >> keep(contains(lower(col.region), "w")))],
      ['([region] starts with "W")', "(not ([region] ends with [product]))", '(lower([region]) contains "w")'])
check_error("a rename the other way round is told its order",
            lambda: collect(sales >> rename(revenue = col.earned)),
            "takes the new name first and then the old one: `earned = col.revenue`")
_priced = sales.rename(columns={"revenue": "unit cost"})
for _step, _told in [
    (lambda: keep(col.region.starts("W")), 'this question about text is written `starts_with(col.region, "W")`'),
    (lambda: keep(col["unit cost"].ends("W")), """this question about text is written `ends_with(col["unit cost"], "W")`"""),
    (lambda: keep(col.region.contains(col.product)),
     "`contains` is a function with the column in it, not a method of the column: `contains(col.region, col.product)`"),
    (lambda: keep(col.region.is_in(["West", "East"])),
     '`is_in` is a function with the column in it, not a method of the column: `is_in(col.region, "West", "East")`'),
    (lambda: keep(~col.cost.is_missing()),
     "`is_missing` is a function with the column in it, not a method of the column: `is_missing(col.cost)`"),
    (lambda: pick(where(name.starts("q"))), 'this question about text is written `starts_with(name, "q")`'),
]:
    check_error(f"a method is shown the function: {_told[-34:]}", lambda: collect(_priced >> _step()), _told)
check_error("is_in with nothing to look for says so", lambda: is_in(col.region),
            "`is_in` needs at least one value to look for: is_in(col.region, \"West\", \"East\")")
check("True becomes yes", written(sales >> keep(col.region == True)), "([region] is yes)")
check("False becomes no", written(sales >> keep(col.region == False)), "([region] is no)")
check("None becomes missing", written(sales >> keep(col.region == None)), "([region] is missing)")
check("a large number is never written in scientific notation",
      written(sales >> keep(col.revenue > 100000)), "([revenue] > 100000)")
# **And never with fewer digits than it holds.** Ten decimal places turned
# `1e-12` into `0.0`, and a numpy number, which is what a pandas reduction
# returns, was refused as a value god could not write.
check("a decimal keeps every digit it was written with",
      written(sales >> keep(col.revenue > 123456.78)), "([revenue] > 123456.78)")
check("a small one is written in digits",
      written(sales >> keep(col.revenue > 0.000000000001)), "([revenue] > 0.000000000001)")
check("a whole number of sixteen digits is not rounded",
      written(sales >> keep(col.revenue > 1234567890123456)), "([revenue] > 1234567890123456)")
check("a value that needs seventeen digits gets them",
      written(sales >> keep(col.revenue > 0.1 + 0.2)), "([revenue] > 0.30000000000000004)")
# Caught rather than left to raise, so a regression reads as one failed check
# instead of stopping the suite at this line.
try:
    _reduced = written(sales >> keep(col.revenue == pd.Series([300]).max()))
except GodError as _refusal:
    _reduced = f"refused: {_refusal}"
check("a pandas reduction is a number", _reduced, "([revenue] is 300)")

# Python's hashing is randomized per process, so a set written out as it came
# would emit a different sentence on every run.
check("a set is put in a settled order, so the sentence does not change between runs",
      written(sales >> keep(is_in(col.region, {"West", "East", "North"}))),
      '([region] is in {"East", "North", "West"})')

print("\nnothing runs until the answer is wanted")

check("a verb returns a pipeline, not a frame",
      isinstance(sales >> take(1), pd.DataFrame), False)
check("collect runs it", len(collect(sales >> take(2))), 2)
check("the rows are the ones the text form gives",
      list(collect(sales >> keep(col.region == "West") >> sort(col.revenue, desc=True) >> take(2))["revenue"]),
      list(god.run('sales then keep where [region] is "West" then sort [revenue] descending then take 2')["revenue"]))

print("\nthe Python form and the text form are the same sentence")

# The fourth witness, asserted here as well as in the parity harness so that the
# Python suite alone can catch a translator that has drifted.
def same_query(native, text):
    from god.run import _columns_of
    columns = _columns_of(sales)
    return god.god_sql(native.written(), columns) == god.god_sql(text, columns)

check("a filter agrees",
      same_query(sales >> keep(col.region == "West"), 'sales then keep where [region] is "West"'), True)
check("a grouped summary agrees",
      same_query(sales >> summarize(total = total(col.revenue), by = col.product),
                 "sales then summarize [total] as total([revenue]) by [product]"), True)
check("a sort agrees",
      same_query(sales >> sort(col.revenue, col.cost, desc=col.revenue),
                 "sales then sort [revenue] descending, [cost]"), True)

print("\none value applied to every column that matches")

survey = pd.DataFrame({
    "respondent": [1, 2],
    "q1_score":   [4, 5],
    "q2_score":   [2, 5],
    "region":     ["West", "East"],
})

check("add writes the pattern and the value",
      (survey >> add(where(starts_with(name, "q"), value * 2))).written(),
      'survey\n  then add where (name starts with "q") as (value * 2)')
# **And their places**, since 2026-10-27: a remade column stays where it stood,
# as `assign` and the code god prints for it both leave it. This answered
# `respondent, region, q1_score, q2_score` until then.
check("the matched columns keep their names and their places",
      list(collect(survey >> add(where(starts_with(name, "q"), value * 2))).columns),
      ["respondent", "q1_score", "q2_score", "region"])
check("and every one of them was doubled",
      list(collect(survey >> add(where(starts_with(name, "q"), value * 2)))["q1_score"]),
      [8, 10])
check("summarize takes the same shape",
      list(collect(survey >> summarize(where(ends_with(name, "_score"), average(value))))["q2_score"]),
      [3.5])
check("and it groups",
      len(collect(survey >> summarize(where(ends_with(name, "_score"), average(value)), by = col.region))),
      2)
# **`value` inside a `when`** (2026-12-21): the one kind of value it was not
# put into, so counting each column's missing values was refused.
gappy = pd.DataFrame({"a": [1, None, 3], "b": [None, None, 6], "region": ["West", None, "East"]})
check("how many values each column is missing is one step",
      collect(gappy >> summarize(where(kind == "number", total(when(is_missing(value), 1, otherwise = 0))))).to_dict("list"),
      {"a": [1.0], "b": [2.0]})
check("and a when can answer with the value itself",
      [None if pd.isna(v) else v for v in
       collect(gappy >> add(where(kind == "number", when(value > 2, 0, otherwise = value))))["a"]],
      [1.0, None, 0.0])

check_error("value is not a word outside where",
            lambda: collect(survey >> add(x = value * 2)),
            "`value` is what a column holds where a `where` chooses the columns, and here none does. Name the column you mean: `add(x = col.")
check_error("a pattern matching nothing makes nothing",
            lambda: collect(survey >> add(where(starts_with(name, "zzz"), value * 2))),
            "no column's name matches")
check_error("where has to say what to make of each column",
            lambda: collect(survey >> add(where(starts_with(name, "q")))),
            '`add` has to say what to make of each column, where `value` is the column in hand: `add(where(starts_with(name, "q"), value * 2))`')

print("\nchoosing columns by the shape of their name")

wide = pd.DataFrame({"q1": [1], "q2": [2], "region": ["W"], "revenue": [3]})

check("pick where writes a question about a name",
      (wide >> pick(where(starts_with(name, "q")))).written(),
      'wide\n  then pick where (name starts with "q")')
check("and the columns that matched come back",
      list(collect(wide >> pick(where(starts_with(name, "q")))).columns),
      ["q1", "q2"])
check("it joins with or",
      list(collect(wide >> pick(where(starts_with(name, "q") | (name == "region")))).columns),
      ["q1", "q2", "region"])
check("and with not",
      list(collect(wide >> pick(where(~starts_with(name, "q")))).columns),
      ["region", "revenue"])
check("ends and contains work on a name too",
      list(collect(wide >> pick(where(ends_with(name, "1") | contains(name, "ven")))).columns),
      ["q1", "revenue"])

check("columns can be chosen by what they hold",
      list(collect(wide >> pick(where(kind == "number"))).columns),
      ["q1", "q2", "revenue"])
check("and by what they do not hold",
      list(collect(wide >> pick(where(kind != "number"))).columns),
      ["region"])
check("kind and name join, which is the point of the where",
      list(collect(wide >> pick(where((kind == "number") & starts_with(name, "q")))).columns),
      ["q1", "q2"])
check("one aggregation over every number, whatever they are called",
      list(collect(wide >> summarize(where(kind == "number", average(value)))).columns),
      ["q1", "q2", "revenue"])
check_error("a kind the grammar does not have lists the ones it does",
            lambda: collect(wide >> pick(where(kind == "numeric"))),
            "`number`")

mixed = pd.DataFrame({"Q1": [1], "q2": [2], "Region": ["x"]})
check("a name test is case-sensitive on its own",
      list(collect(mixed >> pick(where(starts_with(name, "q")))).columns), ["q2"])
check("and folding the case catches both",
      list(collect(mixed >> pick(where(starts_with(lower(name), "q")))).columns), ["Q1", "q2"])
check("the same two words fold a value",
      len(collect(mixed >> keep(lower(col.Region) == "x"))), 1)
check_error("only text has a case",
            lambda: collect(mixed >> keep(lower(col.q2) == "x")),
            "Only text has a case")

check("the same three words test a value, with the subject written",
      (wide >> keep(starts_with(col.region, "W"))).written(),
      'wide\n  then keep where ([region] starts with "W")')
check("and they run",
      len(collect(wide >> keep(contains(col.region, "e")))), 0)

check_error("name is not a word outside pick where",
            lambda: collect(wide >> keep(starts_with(name, "q"))),
            "`pick where` is the one place")
check_error("a pattern matching nothing is refused",
            lambda: collect(wide >> pick(where(starts_with(name, "zzz")))),
            "no column's name matches")
print("\nthe first column that has a value")

patchy_three = pd.DataFrame({"a": [1.0, None, None], "b": [None, 2.0, None], "c": [9.0, 9.0, 9.0]})

check("it reads left to right and takes the first one present",
      list(collect(patchy_three >> add(best = first_present(col.a, col.b, col.c)))["best"]),
      [1.0, 2.0, 9.0])
check("order is priority, so swapping the arguments changes the answer",
      list(collect(patchy_three >> add(best = first_present(col.c, col.a, col.b)))["best"]),
      [9.0, 9.0, 9.0])
check("a zero is present, and only missing is skipped",
      list(collect(pd.DataFrame({"a": [0.0, None], "b": [5.0, 5.0]})
                   >> add(best = first_present(col.a, col.b)))["best"]),
      [0.0, 5.0])
# The last place to look is often a value, which is how a hole is filled
# inside a sentence. Python read every argument as a column name, so `"none"`
# became the column `[none]` and `0` was refused, where R built the value.
check("a value can be the last place to look, written as a value",
      (patchy_three >> add(best = first_present(col.a, 0))).written().splitlines()[-1].strip(),
      "then add [best] as first_present([a], 0)")
# A host's missing value is `missing`, in both languages: R writes its `NA`
# and `NaN` that way, and Python refused pandas' `NaN` and `pd.NA`.
for _hole in (float("nan"), pd.NA, None):
    check(f"`{_hole!r}` is written as missing",
          (patchy_three >> keep(col.a != _hole)).written().splitlines()[-1].strip(),
          "then keep where ([a] is not missing)")
check_error("infinity is a number with no digits, and is still refused",
            lambda: (patchy_three >> keep(col.a > float("inf"))).written(),
            "cannot write `inf`")
check("and text is text rather than a column's name",
      list(collect(pd.DataFrame({"who": ["ann", None]})
                   >> add(said = first_present(col.who, "nobody")))["said"]),
      ["ann", "nobody"])

check_error("one column is not a choice",
            lambda: collect(patchy_three >> add(best = first_present(col.a))),
            "at least two columns")
check_error("the columns have to hold the same kind of thing",
            lambda: collect(pd.DataFrame({"a": [1.0], "b": ["x"]})
                            >> add(best = first_present(col.a, col.b))),
            "same kind of thing")

print("\na place is worked out over the rows, not for one of them")

ranked = pd.DataFrame({
    "heat":  ["x", "x", "y", "y"],
    "name":  ["a", "b", "c", "d"],
    "score": [20.0, 20.0, 5.0, 50.0],
})

check("rank writes an ordering key, not a value",
      (ranked >> add(place = rank(col.score, desc = True))).written(),
      "ranked\n  then add [place] as rank([score] descending)")
check("ties share a place and the next one skips",
      list(collect(ranked >> add(place = rank(col.score)) >> sort(col.name))["place"]),
      [2, 2, 1, 4])
check("a group restarts the numbering",
      list(collect(ranked >> add(place = rank(col.score, desc = True), by = col.heat)
                   >> sort(col.name))["place"]),
      [1, 1, 2, 1])
check("row_number never ties where rank does",
      list(collect(ranked >> sort(col.score) >> add(n = row_number()) >> sort(col.n))["n"]),
      [1, 2, 3, 4])

check_error("row_number without a sort says what to write",
            lambda: collect(ranked >> add(n = row_number())),
            "nothing has said what that order is")
check_error("a window cannot choose the rows it is computed over",
            lambda: collect(ranked >> keep(rank(col.score) <= 2)),
            "Make it a column first: `>> add(place = rank(col.score)) >> keep(col.place <= 2)`")
check_error("a window in a summarize is refused in its own words",
            lambda: collect(ranked >> summarize(p = rank(col.score), by = col.heat)),
            "`rank` gives one value for each row, and `summarize` keeps one row for each group")

print("\na filtering join reads a second table from inside a condition")

# `matching` is the only expression that names a table, so the verb has to
# notice it and hand that table over. Nothing else in a sentence reaches outside
# the table at its head, which is why this is worth its own section.
catalog = pd.DataFrame({"product": ["Widget", "Gizmo"], "maker": ["Acme", "Globex"]})

check("a semi join keeps only the rows with a partner",
      list(collect(sales >> keep(matching(catalog, by = col.product)))["product"]),
      ["Widget", "Widget", "Widget"])
check("an anti join keeps exactly the others",
      sorted(set(collect(sales >> keep(~matching(catalog, by = col.product)))["product"])),
      ["Gadget"])
check("the table travels with the pipeline",
      "catalog" in (sales >> keep(matching(catalog, by = col.product))).tables, True)
check("the key can be left to the shared names",
      len(collect(sales >> keep(matching(catalog)))), 3)
check("a filtering join adds no columns",
      list(collect(sales >> keep(matching(catalog, by = col.product))).columns),
      list(sales.columns))
# The sentence rather than the query, because `same_query` describes only the
# table at the head and a filtering join names a second one.
check("an anti join writes the sentence R writes",
      (sales >> keep(~matching(catalog, by = col.product))).written(),
      "sales\n  then keep where (not matching(catalog, by [product]))")

check_error("matching cannot be half of a bigger question",
            lambda: collect(sales >> keep(matching(catalog, by = col.product) & (col.revenue > 100))),
            "Ask the two one after the other: `>> keep(matching(catalog, by = col.product)) >> keep(col.revenue > 100)`")
check_error("matching needs a table rather than a value",
            lambda: keep(matching("catalog")), "needs another table")

# **A pipeline refuses a table's questions before collect**, in the grammar's
# words. Python refused them of its own accord with `TypeError`s that never
# mentioned `collect`; since 2026-10-28 they say what R's methods say.
check_error("a plan has no length", lambda: len(sales >> take(1)), "a plan has no rows to count")
check_error("a plan cannot be subscripted",
            lambda: (sales >> take(1))["revenue"], '`collect(pipeline)["revenue"]` asks the table it makes. Inside a step the column is `col.revenue`')
check_error("a plan does not iterate", lambda: list(sales >> take(1)), "no rows to go through")


# **What pandas puts into a table is a step here** (2026-12-27). Each is told the step in god's words.
def _put(where, value):
    west = sales >> keep(col.region == "West")
    west[where] = value


def _set(name, value):
    west = sales >> keep(col.region == "West")
    setattr(west, name, value)


def _taken_out(name):
    west = sales >> keep(col.region == "West")
    del west[name]


# Where Python kept no source, the line is made of what the step was handed.
for _asked, _act, _told in (
        ("a condition", lambda: keep(sales, col.revenue > 100), "`keep` is a step, and the table goes in front of it: `sales >> keep(col.revenue > 100)`"),
        ("a pipeline and a number", lambda: take(sales >> keep(col.revenue > 100), 2), "`table >> take(2)`"),
        ("a list and a word", lambda: sort(sales, col.region, col.revenue, desc=col.revenue), "`sales >> sort(col.region, col.revenue, desc = col.revenue)`"),
        ("a second table", lambda: join(sales, products, by=col.product), "`sales >> join(products, by = col.product)`")):
    check_error(f"a table inside a step, {_asked}", lambda: _unread(_act), _told)
check_error("one table alone is what the other verbs say", lambda: sales >> pick(sales), "`pick` names a column, and this is a whole table")

for _asked, _act, _told in (
        ("a column put into a plan", lambda: _put("year", 2026),
         '`west["year"] =` changes a table. The step that makes a column is `add`: `west >> add(year=2026)`'),
        ("one worked out", lambda: _put("margin", col.revenue - col.cost), "`west >> add(margin=col.revenue - col.cost)`"),
        ("one that is no name in Python", lambda: _put("unit cost", [1, 2]), "`west >> add(**{'unit cost': [1, 2]})`"),
        ("rows put into a plan", lambda: _put(0, 2026), "`add`, with `when` for some of the rows, and `fill_missing` for the missing ones"),
        ("a column by a dot", lambda: _set("year", 2026), "`west.year =` changes a table. The step that makes a column is `add`: `west >> add(year=2026)`"),
        ("names for a plan", lambda: _set("columns", ["a", "b"]), "`west >> rename(new_name=col.old_name)`"),
        ("a column taken out of a plan", lambda: _taken_out("cost"), '`del west["cost"]` changes a table. The step that leaves a column out is `pick`: `west >> pick(all_but(col.cost))`')):
    check_error(f"{_asked} is told the step", _act, _told)

# **god makes what stands inside, and numpy the rest** (2026-12-27). The line had god's word on the table's own column, `average(log(sales["price"]))`.
_plain = pd.DataFrame({"shop": ["Ulm", "Hof", "Ulm", "Hof", "Jena"], "price": [10.0, 40, 5, 50, 30], "pages": [3, 1, 4, 1, 5]})
_groups = _plain.groupby("shop")
for _asked, _right in (
        ("_plain >> summarize(g = np.exp(average(log(col.price))))", pd.DataFrame({"g": [np.exp(np.log(_plain.price).mean())]})),
        ("_plain >> summarize(g = np.exp(np.log(col.price).mean()), by = col.shop)", np.exp(np.log(_plain.price).groupby(_plain.shop).mean()).reset_index(name="g")),
        ("_plain >> summarize(g = 100 * (np.exp(average(log(col.price))) - 1), n = row_count(), by = col.shop)",
         pd.DataFrame({"g": 100 * (np.exp(np.log(_plain.price).groupby(_plain.shop).mean()) - 1), "n": _groups.size()}).reset_index()),
        ("_plain >> keep(col.price > 5) >> add(g = np.exp(round_to(col.price / 10, 0)))", _plain[_plain.price > 5].assign(g=lambda d: np.exp(np.floor(d.price / 10 + 0.5)))),
        ("_plain >> add(z = np.tanh(average(col.pages)), by = col.shop)", _plain.assign(z=np.tanh(_groups.pages.transform("mean"))))):
    _names = {**{word: getattr(god, word) for word in god.__all__}, "np": np, "_plain": _plain}
    _kept = f"<{_asked}>"
    linecache.cache[_kept] = (len(_asked), None, [_asked + "\n"], _kept)
    try:
        _said = f"it was accepted: {collect(eval(compile(_asked, _kept, 'eval'), _names))}"
    except god.GodError as refusal:
        _said = str(refusal)
    try:
        for _line in re.findall("`(made[^`]*)`", _said):
            exec(_line, _names)
        pd.testing.assert_frame_equal(_names["made"].reset_index(drop=True), _right.reset_index(drop=True), check_dtype=False)
        _apart = ""
    except Exception as problem:
        _apart = f"{_said}\n{problem}"
    check(f"both lines run: {_asked}", _apart, "")

# What cannot be read is told to run on the table first, and a function that god reads runs nothing of the reader's.
_ran = []


def _counted(p):
    _ran.append(p)
    return p * 2


for _named, _act, _told in (
        ("a loop in it", lambda: col.cost.apply(lambda p: [each for each in str(p)]), "god runs no function of Python's on each row"),
        ("a list that it changes", lambda: col.cost.apply(_counted), "god runs no function of Python's on each row"),
        ("a function of the whole column that is not read", lambda: col.cost.agg(lambda s: s.iloc[0]), "god runs no function of Python's on a column")):
    check_error(f"a function with {_named} is told so", _act, _told)
check("and it was not run", _ran, [])

print("\nthe line a refusal gives, pasted and run")

# **A line that runs and answers another question is worse than no line** (2026-12-27). Each call here is
# one that pandas answers. It is refused, the refusal's own line is put where the reader's words were, and
# the rows are held to what pandas gives for what was asked. R's suite asks its own.
def _size(i):
    if i > 4:
        return "large"
    elif i > 2:
        return "middle"
    return "small"


_asked_of = {"size": _size, "rates": {"Ana": 0.3, "Ben": 0.2, "Cem": 0.1},
             "orders": pd.DataFrame({"id": range(1, 7), "customer": ["Ana", "Ben", "Ana", "Ana", "Ben", "Cem"], "price": [10, 40, None, 50, 30, 60],
                                     "day": pd.to_datetime("2026-01-30") + pd.to_timedelta([0, 3, 9, 20, 40, 41], "D")}),
             "vip": pd.DataFrame({"customer": ["Ana", "Zoe"], "level": [20, 90]}), "wanted": ["Ana", "Cem"], "pd": pd, "np": np,
             **{_word: getattr(god, _word) for _word in god.__all__}}


def _answer_to(line):
    """What the line answers, with its source kept as a notebook keeps a cell's."""
    _kept = f"<{line}>"
    linecache.cache[_kept] = (len(line), None, [line + "\n"], _kept)
    return collect(eval(compile(line, _kept, "eval"), dict(_asked_of))).reset_index(drop=True)


def _said_of(act):
    """What a refusal says, or nothing where there is none."""
    try:
        act()
    except god.GodError as refusal:
        return str(refusal)
    return ""


def _pasted(asked, starts, whole, right):
    try:
        said = f"it was accepted: {_answer_to(asked)}"
    except god.GodError as refusal:
        said = str(refusal).strip().split("\n")[0]
    given = re.findall("`([^`]*)`", said) + [re.split(": |write ", said)[-1]]
    mended = whole.replace("{}", next((each for each in given if each.startswith(starts)), "nothing"))
    try:
        # pandas 2 counts a date in nanoseconds and 3 in microseconds, and one day is the same day in both.
        plain = lambda table: table.assign(**{name: held.astype("datetime64[ns]") for name, held in table.items() if str(held.dtype).startswith("datetime64[") and held.dt.tz is None})
        pd.testing.assert_frame_equal(plain(_answer_to(mended)), plain(right.reset_index(drop=True)), check_dtype=False)
        apart = ""
    except Exception as problem:
        apart = f"{said}\n{mended}\n{problem}"
    check(f"pasted: {asked}", apart, "")


_o, _v = _asked_of["orders"], _asked_of["vip"]
_mean = _o.price.mean()
for _case in (
    # The table's own column, where a sentence names it.
    ("orders >> keep(orders.price > 30)", "keep(", "orders >> {}", _o[_o.price > 30]),
    ('orders >> keep((orders.price > 10) & (col.customer == "Ana"))', "keep(", "orders >> {}", _o[(_o.price > 10) & (_o.customer == "Ana")]),
    ('orders >> keep((col.customer == "Ana") | (orders["price"] > 30))', "keep(", "orders >> {}", _o[(_o.customer == "Ana") | (_o.price > 30)]),
    ('orders >> keep(orders.day > pd.Timestamp("2026-02-05"))', "keep(", "orders >> {}", _o[_o.day > "2026-02-05"]),
    ("orders >> keep(~orders.price.isna())", "is_missing(", "orders >> keep(~{})", _o[_o.price.notna()]),
    ("orders >> add(double = orders.price * 2)", "add(", "orders >> {}", _o.assign(double=_o.price * 2)),
    # One part of a sum or of a question, put where the call stood.
    ("orders >> add(x = col.price.sub(5) * 2)", "(col.price", "orders >> add(x = {} * 2)", _o.assign(x=(_o.price - 5) * 2)),
    ("orders >> add(x = 100 - col.price.add(5))", "(col.price", "orders >> add(x = 100 - {})", _o.assign(x=100 - (_o.price + 5))),
    ("orders >> add(x = col.price.sub(5) + 2)", "col.price", "orders >> add(x = {} + 2)", _o.assign(x=_o.price - 3)),
    ("orders >> keep(col.price.gt(20) & is_missing(col.day))", "(col.price", "orders >> keep({} & is_missing(col.day))", _o[(_o.price > 20) & _o.day.isna()]),
    ("orders >> keep(~col.price.gt(20))", "~(col.price > 20) |", "orders >> keep({})", _o[~_o.price.gt(20)]),
    ("orders >> keep(col.price.ne(40) & (col.id > 1))", "((col.price != 40) |", "orders >> keep({} & (col.id > 1))", _o[_o.price.ne(40) & (_o.id > 1)]),
    ('orders >> keep(~col.customer.isin(["Ana"]) & (col.price > 20))', "(~is_in(", "orders >> keep({} & (col.price > 20))", _o[~_o.customer.isin(["Ana"]) & (_o.price > 20)]),
    ("orders >> summarize(m = average(orders.price), by = col.customer)", "summarize(", "orders >> {}", _o.groupby("customer", as_index=False).agg(m=("price", "mean"))),
    ("orders >> summarize(m = orders.price.mean(), by = orders.customer)", "average(", "orders >> summarize(m = {}, by = col.customer)", _o.groupby("customer", as_index=False).agg(m=("price", "mean"))),
    ("orders >> sort(orders.price)", "col.", "orders >> sort({})", _o.sort_values("price", kind="stable")),
    # A table inside the parentheses, where R takes it and a function of pandas' own does.
    ("keep(orders, col.price > 30)", "orders >>", "{}", _o[_o.price > 30]),
    ('take(sort(keep(orders, (col.price > 5) & (col.customer != "Cem")), col.price, desc = True), 2)', "orders >>", "{}",
     _o[_o.customer != "Cem"].nlargest(2, "price")),
    ("join(orders, vip, by = col.customer, unmatched = 'none')", "orders >>", "{}", _o.merge(_v, on="customer")),
    ("join(keep(orders, col.price > 30), vip, by = col.customer)", "orders >>", "{}", _o[_o.price > 30].merge(_v, on="customer", how="left")),
    ("summarize(orders, spent = total(col.price), by = col.customer)", "orders >>", "{}",
     _o.groupby("customer", as_index=False).agg(spent=("price", "sum"))),
    ("add_rows(vip, vip)", "vip >>", "{}", pd.concat([_v, _v])),
    ("rename(vip, points = col.level)", "vip >>", "{}", _v.rename(columns={"level": "points"})),
    ("drop_missing(orders)", "orders >>", "{}", _o.dropna()),
    ("fill_missing(orders, price = 0)", "orders >>", "{}", _o.fillna({"price": 0})),
    ("add(orders, double = col.price * 2, by = col.customer)", "orders >>", "{}", _o.assign(double=_o.price * 2)),
    # A question about many rows.
    ("orders >> keep(orders.price > orders.price.mean()) >> pick(col.id)", ">> add", "orders {} >> pick(col.id)", _o[_o.price > _mean][["id"]]),
    ("orders >> keep(col.price == col.price.max()) >> pick(col.id)", ">> add", "orders {} >> pick(col.id)", _o[_o.price == _o.price.max()][["id"]]),
    ("orders >> keep(col.price > average(col.price), by = col.customer) >> pick(col.id)", ">> add", "orders {} >> pick(col.id)", _o[_o.price > _o.groupby("customer").price.transform("mean")][["id"]]),
    # Several values, and another table.
    ("orders >> keep(orders.customer.isin(wanted))", "is_in(", "orders >> keep({})", _o[_o.customer.isin(["Ana", "Cem"])]),
    ("orders >> keep(col.customer == wanted)", "keep(", "orders >> {}", _o[_o.customer.isin(["Ana", "Cem"])]),
    ("orders >> keep(col.customer == vip.customer)", "keep(", "orders >> {}", _o[_o.customer.isin(_v.customer)]),
    ('orders >> keep(col.customer != vip["customer"])', "keep(", "orders >> {}", _o[~_o.customer.isin(_v.customer)]),
    ("orders >> keep(col.price > vip.level)", ">> join", "orders {}", _o.merge(_v, how="left", on="customer").query("price > level")),
    ("orders >> add(level = vip.level)", ">> join", "orders {}", _o.merge(_v, how="left", on="customer")),
    ("orders >> join(vip, col.customer)", "join(", "orders >> {}", _o.merge(_v, how="left", on="customer")),
    # What stands behind `.str` and `.dt`, with everything that was given it (2026-12-27).
    *((f"orders >> add(x = {_asks})", _starts, "orders >> add(x = {})", _o.assign(x=_right)) for _asks, _starts, _right in (
        ("col.customer.str[0]", "first_characters(", _o.customer.str[0]),
        ("col.customer.str[0:2]", "first_characters(", _o.customer.str[0:2]),
        ("col.customer.str[1:]", "characters_from(", _o.customer.str[1:]),
        ("col.customer.str[-2:]", "last_characters(", _o.customer.str[-2:]),
        ("col.customer.str.slice(1, 3)", "characters_from(", _o.customer.str.slice(1, 3)),
        ('col.customer.str.split("n").str[0]', "split_text(", _o.customer.str.split("n").str[0]),
        ('col.customer.str.split("n", expand=True)[0]', "split_text(", _o.customer.str.split("n", expand=True)[0]),
        ('col.customer.str.replace("n", "m", regex=False)', "replace_text(", _o.customer.str.replace("n", "m", regex=False)),
        ('col.customer.str.removeprefix("A")', "when(", _o.customer.str.removeprefix("A")),
        ("col.customer.str.upper().str.len()", "characters(", _o.customer.str.len()),
        ("col.id.astype(str).str.zfill(3)", "last_characters(", _o.id.astype(str).str.zfill(3)),
        ('col.customer.str.cat(col.id.astype(str), sep="-")', "join_text(", _o.customer.str.cat(_o.id.astype(str), sep="-")),
        ("col.day.dt.month", "month(", _o.day.dt.month),
        ("col.day.dt.normalize()", "to_date(", _o.day.dt.normalize()),
        ('col.day.dt.strftime("%Y-%m")', "first_characters(", _o.day.dt.strftime("%Y-%m")),
        ('col.day.dt.strftime("%d/%m/%Y")', "join_text(", _o.day.dt.strftime("%d/%m/%Y")),
        ("col.day.dt.dayofyear", "days_between(", _o.day.dt.dayofyear),
        ('col.price.combine_first(col.id)', "first_present(", _o.price.combine_first(_o.id)),
    )),
    # **A function of the reader's own is read** (2026-12-27), and was told that god runs none.
    *((f"orders >> add(x = {_asks})", _starts, "orders >> add(x = {})", _o.assign(x=_right)) for _asks, _starts, _right in (
        ('col.id.apply(lambda i: "even" if i % 2 == 0 else "odd")', "when(", _o.id.map(lambda i: "even" if i % 2 == 0 else "odd")),
        ("col.id.apply(size)", "when(", _o.id.map(_size)),
        ("col.id.map(lambda i: 2 < i < 5)", "(col.id", _o.id.between(3, 4)),
        ("col.id.map(lambda i: i < 2 or i > 4)", "(col.id", (_o.id < 2) | (_o.id > 4)),
        ("col.customer.apply(len)", "characters(", _o.customer.map(len)),
        ("col.customer.map(str.upper)", "upper(", _o.customer.str.upper()),
        ('col.customer.apply(lambda c: c in {"Ana", "Cem"})', "is_in(", _o.customer.isin(["Ana", "Cem"])),
        ('col.customer.apply(lambda c: f"{c}!")', "join_text(", _o.customer + "!"),
        ('col.id.map("{:03d}".format)', "last_characters(", _o.id.map("{:03d}".format)),
        ("col.customer.apply(lambda c: rates[c])", "look_up(", _o.customer.map({"Ana": 0.3, "Ben": 0.2, "Cem": 0.1})),
        ("col.customer.apply(lambda c: rates.get(c, 0) * 2)", "look_up(", _o.customer.map({"Ana": 0.6, "Ben": 0.4, "Cem": 0.2})),
        ("col.price.apply(np.sqrt)", "square_root(", np.sqrt(_o.price)),
        ("col.price.apply(lambda p: 0 if pd.isna(p) else p)", "first_present(", _o.price.fillna(0)),
        ("col.day.apply(lambda d: d.year)", "year(", _o.day.dt.year),
        ("col.price.transform(lambda s: s - s.mean())", "col.price - average(", _o.price - _mean),
        ("col.price.transform(lambda s: (s - s.mean()) / s.std())", "(col.price", (_o.price - _mean) / _o.price.std()),
        ("col.price.pipe(np.sqrt)", "square_root(", np.sqrt(_o.price)),
    )),
    ("orders >> summarize(x = col.price.agg(lambda s: s.max() - s.min()), by = col.customer)", "largest(", "orders >> summarize(x = {}, by = col.customer)",
     _o.groupby("customer", as_index=False).agg(x=("price", lambda s: s.max() - s.min()))),
    ("orders >> summarize(x = col.id.agg(lambda s: (s > 2).sum()), by = col.customer)", "total(", "orders >> summarize(x = {}, by = col.customer)",
     _o.groupby("customer", as_index=False).agg(x=("id", lambda s: (s > 2).sum()))),
    # **`not`, `and` and `or` around a call of pandas'** are put right whole: `not col.shop.str.startswith("a")` was told without its `~`.
    ('orders >> keep(not col.customer.str.startswith("A"))', "~starts_with(", "orders >> keep({})", _o[~_o.customer.str.startswith("A")]),
    ('orders >> keep(col.price.isna() or col.customer.str.startswith("B"))', "is_missing(", "orders >> keep({})", _o[_o.price.isna() | _o.customer.str.startswith("B")]),
    ("orders >> keep(col.id > 1 and col.customer.str.len() == 3 and col.day.dt.month == 2)", "(col.id", "orders >> keep({})", _o[(_o.id > 1) & (_o.day.dt.month == 2)]),
    # A group in pandas' own places, and an answer that pandas names in quotes.
    ('orders >> add(x = col.price.groupby("customer").transform("mean"))', ">> add", "orders {}", _o.assign(x=_o.groupby("customer").price.transform("mean"))),
    ('orders.groupby("customer") >> summarize(n = row_count())', "orders >>", "{}", _o.groupby("customer", as_index=False).agg(n=("id", "size"))),
    ('orders >> summarize(m = ("price", "max"), by = "customer")', "summarize(", "orders >> {}", _o.groupby("customer", as_index=False).agg(m=("price", "max"))),
    ('orders >> summarize(price = ["min", "max"], by = col.customer)', "summarize(", "orders >> {}", _o.groupby("customer", as_index=False).agg(smallest_price=("price", "min"), largest_price=("price", "max"))),
    ('orders >> summarize(col.price.agg(["min", "max"]), by = col.customer)', ">> summarize", "orders {}", _o.groupby("customer", as_index=False).agg(smallest_price=("price", "min"), largest_price=("price", "max"))),
    # Arguments of pandas' and polars' own.
    ('orders >> sort([col.customer, col.price], ascending=[True, False])', "sort(", "orders >> {}", _o.sort_values(["customer", "price"], ascending=[True, False])),
    ('orders >> fill_missing(col.price, method="ffill")', ">> sort", "orders {}", _o.assign(price=_o.price.ffill())),
    # A name, a text and a kept row.
    ('orders >> rename(name.replace("pr", "Pr"))', "replace_text(", "orders >> rename({})", _o.rename(columns=lambda each: each.replace("pr", "Pr"))),
    ('orders >> add(s = col.customer.replace({"Ana": "A"}))', "look_up(", "orders >> add(s = {})", _o.assign(s=_o.customer.replace({"Ana": "A"}))),
    ('orders >> drop_duplicates("customer", keep = "last")', ">> sort", "orders {} >> sort(col.id)", _o.drop_duplicates("customer", keep="last")),
    ("orders >> summarize(s = col.price[col.customer == \"Ana\"].sum())", "total(", "orders >> summarize(s = {})", pd.DataFrame({"s": [_o.price[_o.customer == "Ana"].sum()]})),
    # Columns that a question chooses, where a step takes them by name (2026-12-27).
    ('orders >> drop_missing(where(kind == "number"))', "keep(", "orders >> {}", _o.dropna(subset=["id", "price"])),
    ('orders >> drop_missing(where(starts_with(name, "pr")))', "keep(", "orders >> {}", _o.dropna(subset=["price"])),
    ("orders >> pick(col.id, col.price) >> drop_missing(all_but(col.id))", "drop_missing(", "orders >> pick(col.id, col.price) >> {}", _o[["id", "price"]].dropna()),
    ('orders >> fill_missing(where(kind == "number", 5))', "add(", "orders >> {}", _o.fillna({"price": 5})),
    ('orders >> fill_missing(where(kind == "number"), 5)', "add(", "orders >> {}", _o.fillna({"price": 5})),
    ('orders >> drop_duplicates(where(name == "customer"))', "pick(", "orders >> {}", _o[["customer"]].drop_duplicates()),
    # A column and what goes in its holes, side by side, and one value for all of a kind.
    ("orders >> fill_missing(col.price, 5)", "fill_missing(", "orders >> {}", _o.fillna({"price": 5})),
    ('orders >> fill_missing("price", 5)', "fill_missing(", "orders >> {}", _o.fillna({"price": 5})),
    ("orders >> fill_missing([col.id, col.price], 5)", "fill_missing(", "orders >> {}", _o.fillna({"price": 5})),
    ("orders >> fill_missing(5)", "add(", "orders >> {}", _o.fillna({"price": 5})),
    # A list of columns as pandas and polars write one goes into the line whole (2026-12-27).
    *((f"orders >> {_step}", "pick(", "orders >> {}", _o[_kept]) for _step, _kept in (
        ("pick(~col.day, ~col.price)", ["id", "customer"]), ("pick(-col.day, -col.price)", ["id", "customer"]),
        ("pick(all_but([col.day, col.price]))", ["id", "customer"]), ('pick(all_but(["day", "price"]))', ["id", "customer"]),
        ("pick(col.id, [col.price, col.day])", ["id", "price", "day"]), ('pick(["id", "price"])', ["id", "price"]),
        ("pick([col.id], [col.price])", ["id", "price"]), ("pick(orders.columns[:2])", ["id", "customer"]),
        ('pick(col.id, starts_with(name, "p"))', ["id", "price"]), ('pick(starts_with(name, "c"), col.id)', ["customer", "id"]),
        ('pick(~starts_with(name, "c"))', ["id", "price", "day"]), ('pick(all_but(starts_with(name, "c")))', ["id", "price", "day"]),
        ('pick(kind == "number", ~col.price)', ["id"]))),
    *((f"orders >> pick(col.id, col.price) >> {_step}", "lengthen(", "orders >> pick(col.id, col.price) >> {}", _o.melt("id", ["price"], "name", "value")) for _step in (
        "lengthen([col.price])", "lengthen(~col.id)", "lengthen(all_but([col.id]))", 'lengthen(starts_with(name, "p"), ~col.id)', 'lengthen(["price"])')),
    ('orders >> pick(col.id, col.price) >> lengthen([col.price], name="k", value="v")', "lengthen(", "orders >> pick(col.id, col.price) >> {}", _o.melt("id", ["price"], "k", "v")),
    ("orders >> drop_missing([col.id, col.price])", "drop_missing(", "orders >> {}", _o.dropna(subset=["id", "price"])),
    ('orders >> drop_missing(col.id, starts_with(name, "p"))', "keep(", "orders >> {}", _o.dropna(subset=["id", "price"])),
    ('orders >> drop_duplicates(["customer"])', ">> sort", "orders {}", _o.sort_values("day").drop_duplicates("customer")),
    # A sort, its keys in a list, worked out, or turned round.
    ("orders >> sort([col.customer, col.price], desc=[False, True])", "sort(", "orders >> {}", _o.sort_values(["customer", "price"], ascending=[True, False])),
    ('orders >> sort(["customer", "price"], desc=True)', "sort(", "orders >> {}", _o.sort_values(["customer", "price"], ascending=False)),
    ('orders >> sort([col.customer, col.price], desc="price")', "sort(", "orders >> {}", _o.sort_values(["customer", "price"], ascending=[True, False])),
    ('orders >> sort(-col.price, missing="first")', "sort(", "orders >> {}", _o.sort_values("price", ascending=False, na_position="first")),
    ("orders >> sort(col.price / col.id, desc=True)", ">> add", "orders {} >> pick(col.id)", _o.assign(key=_o.price / _o.id).sort_values(["key", "id"], ascending=[False, True])[["id"]]),
    ("orders >> sort(col.customer, col.price / col.id, desc=[False, True])", ">> add", "orders {} >> pick(col.id)",
     _o.assign(key=_o.price / _o.id).sort_values(["customer", "key"], ascending=[True, False])[["id"]]),
    ("orders >> sort(-(col.price / col.id))", ">> add", "orders {} >> pick(col.id)", _o.assign(key=_o.price / _o.id).sort_values(["key", "id"], ascending=[False, True])[["id"]]),
    ("orders >> add(x=rank(col.price / col.id, desc=True))", ">> add", "orders {} >> pick(col.id, col.x)",
     _o[["id"]].assign(x=(_o.price / _o.id).rank(method="min", ascending=False))),
    ("orders >> add(x=rank([col.price], desc=True))", "rank(", "orders >> add(x={}) >> pick(col.id, col.x)", _o[["id"]].assign(x=_o.price.rank(method="min", ascending=False))),
    # A group that is worked out, beside one that is not, and a second question beside `by`.
    ("orders >> summarize(n=row_count(), by=[col.customer, month(col.day)])", ">> add", "orders {}",
     _o.assign(key=_o.day.dt.month).groupby(["customer", "key"], as_index=False).size().rename(columns={"size": "n"})),
    ("orders >> summarize(n=row_count(), by=col.day.dt.month)", ">> add", "orders {}", _o.assign(key=_o.day.dt.month).groupby("key", as_index=False).size().rename(columns={"size": "n"})),
    ("orders >> keep(col.price > average(col.price), col.id > 1, by=col.customer) >> pick(col.id)", ">> add", "orders {} >> pick(col.id)",
     _o[(_o.price > _o.groupby("customer").price.transform("mean")) & (_o.id > 1)][["id"]]),
    ("orders >> keep(matching(vip, by=col.customer) & (col.price > average(col.price))) >> pick(col.id)", ">> add", "orders {} >> pick(col.id)", _o[(_o.customer == "Ana") & (_o.price > _mean)][["id"]]),
    ("orders >> summarize(t=total(col.price), usual=col.t / row_count(), by=col.customer)", ">> summarize", "orders {} >> pick(col.customer, col.usual)",
     _o.groupby("customer", as_index=False).agg(t=("price", "sum"), n=("id", "size")).assign(usual=lambda each: each.t / each.n)[["customer", "usual"]]),
    ("orders >> summarize(t=total(col.price), group_by=[col.customer])", "summarize(", "orders >> {}", _o.groupby("customer", as_index=False).agg(t=("price", "sum"))),
    # A question in a sum is 1 or 0, a window may be short at the start, and `na=False` answers a missing text.
    ("orders >> add(x=(col.id > 2).mul(col.price))", "to_number(", "orders >> add(x={}) >> pick(col.id, col.x)", _o[["id"]].assign(x=(_o.id > 2).mul(_o.price))),
    ("orders >> add(x=col.id.gt(2).mul(col.price).sum())", "total(", "orders >> summarize(x={})", pd.DataFrame({"x": [(_o.id > 2).mul(_o.price).sum()]})),
    ("orders >> sort(col.id) >> add(x=col.id.rolling(3, min_periods=1).mean())", "when(", "orders >> sort(col.id) >> add(x={}) >> pick(col.id, col.x)",
     _o[["id"]].assign(x=_o.id.rolling(3, min_periods=1).mean())),
    ('orders >> keep(~col.customer.str.contains("e", na=False))', "first_present(", "orders >> keep(~{})", _o[~_o.customer.str.contains("e", na=False)]),
    # A question of pandas' inside another call is told in Python, and not in marks of the engine's own.
    *((f"orders >> summarize(x={_asks})", _starts, "orders >> summarize(x={})", pd.DataFrame({"x": [_right]})) for _asks, _starts, _right in (
        ('col.customer.isin(["Ana", "Cem"]).sum()', "total(", _o.customer.isin(["Ana", "Cem"]).sum()),
        ('np.sum(col.customer.isin(["Ana", "Cem"]))', "total(", _o.customer.isin(["Ana", "Cem"]).sum()),
        ('col.customer.isin(["Ana", "Cem"]).mean()', "average(", _o.customer.isin(["Ana", "Cem"]).mean()),
        ('col.customer.str.contains("n").sum()', "total(", _o.customer.str.contains("n").sum()),
        ("col.day.dt.month.max()", "largest(", _o.day.dt.month.max()),
        ("np.average(col.id > 2, weights=col.id)", "total(", ((_o.id > 2) * _o.id).sum() / _o.id.sum()),
    )),
    *((f"orders >> add(x={_asks})", _starts, "orders >> add(x={}) >> pick(col.id, col.x)", _o[["id"]].assign(x=_right)) for _asks, _starts, _right in (
        ('np.where(col.customer.isin(["Ana", "Cem"]), 1, 0)', "when(", _o.customer.isin(["Ana", "Cem"]).astype(int)),
        ('col.customer.isin(["Ana", "Cem"]).astype(int)', "to_number(", _o.customer.isin(["Ana", "Cem"]).astype(int)),
        ('(~col.customer.str.startswith("A")).astype(int)', "to_number(", (~_o.customer.str.startswith("A")).astype(int)),
        ("(col.price > 20).isna()", "is_missing(", _o.price.isna()),
        ('col.customer.map({"Ana": 1, "Ben": 2}).fillna(0)', "first_present(", _o.customer.map({"Ana": 1, "Ben": 2}).fillna(0)),
        ('col.customer.replace({"Ana": "A"}).str.lower()', "lower(", _o.customer.replace({"Ana": "A"}).str.lower()),
        ('col.price.replace(10, np.nan).fillna(0)', "first_present(", _o.price.replace(10, np.nan).fillna(0)),
        ("col.price.abs", "absolute(", _o.price.abs()),
        ("col.customer.str.upper", "upper(", _o.customer.str.upper()),
    )),
    *((f"orders >> keep({_asks})", _starts, "orders >> keep({})", _o[_right]) for _asks, _starts, _right in (
        ("col.day.dt.month.isin([1, 3])", "is_in(", _o.day.dt.month.isin([1, 3])),
        ('col.customer.str.lower().str.contains("a")', "contains(", _o.customer.str.lower().str.contains("a")),
        # `&` is read before `>`, so a comparison beside it needs its parentheses. The line asked something else.
        ("is_missing(col.price) & col.id > 2", "is_missing(", _o.price.isna() & (_o.id > 2)),
        ("~is_missing(col.price) & col.id < 5", "~is_missing(", _o.price.notna() & (_o.id < 5)),
        ("col.id > 2 & is_missing(col.price)", "(col.id", (_o.id > 2) & _o.price.isna()),
        ('col.customer == "Ana" & is_missing(col.price)', "(col.customer", (_o.customer == "Ana") & _o.price.isna()),
        ("is_missing(col.price) | col.id > 4", "is_missing(", _o.price.isna() | (_o.id > 4)),
    )),
    ('orders >> keep(col.customer.isin(["Ana"]) & (col.id > 1))', "is_in(", "orders >> keep({} & (col.id > 1))", _o[_o.customer.isin(["Ana"]) & (_o.id > 1)]),
    # The line stands where the call stood, so it has the brackets that the place needs.
    *((f"orders >> add(x=col.price.sub(5){_sign})", "(col.price - 5)", f"orders >> add(x={{}}{_sign}) >> pick(col.id, col.x)", _o[["id"]].assign(x=_right))
      for _sign, _right in ((" ** 2", (_o.price - 5) ** 2), (" % 7", (_o.price - 5) % 7), (" // 2", (_o.price - 5) // 2), (" * 2", (_o.price - 5) * 2))),
    ("orders >> add(x=pd.cut(col.id, [0, 2, 6]))", "when(", "orders >> add(x={}) >> pick(col.id, col.x)", _o[["id"]].assign(x=pd.cut(_o.id, [0, 2, 6]).astype(str))),
    ("orders >> summarize(m=col.price.mean)", "average(", "orders >> summarize(m={})", pd.DataFrame({"m": [_o.price.mean()]})),
    ("orders >> summarize(u=col.id.is_unique)", ">> summarize(", "orders {}", pd.DataFrame({"u": [_o.id.is_unique]})),
    ("orders >> summarize(n=row_count)", "row_count()", "orders >> summarize(n={})", pd.DataFrame({"n": [len(_o)]})),
    ('orders >> keep(~col.customer.duplicated(keep="last"))', ">> sort(", "orders {}", _o[~_o.customer.duplicated(keep="last")]),
    ("orders >> add(first=~col.customer.duplicated())", ">> sort(", "orders {} >> pick(col.id, col.first)", _o[["id"]].assign(first=~_o.customer.duplicated())),
    ("orders >> add(x=pd.cut(col.id, [0, 2, 7], right=False))", "when(", "orders >> add(x={}) >> pick(col.id, col.x)",
     _o[["id"]].assign(x=pd.cut(_o.id, [0, 2, 7], right=False).astype(str))),
    ('orders >> add(x=pd.cut(col.id, bins=[0, 2, 6], labels=["low", "high"]))', "when(", "orders >> add(x={}) >> pick(col.id, col.x)",
     _o[["id"]].assign(x=pd.cut(_o.id, [0, 2, 6], labels=["low", "high"]).astype(str))),
):
    _pasted(*_case)
# Columns as a bank or a spreadsheet writes them (2026-12-27). Each of these lines ran and gave another answer: 4320 for "43,20", 45 for
# "-$45.00", the whole title for its first word, one group for each second, Friday for Saturday.
_bank = pd.DataFrame({"id": range(1, 7), "paid": ["43,20", "1.480,00", "-12,5", "7", "0,99", None], "back": ["-$45.00", "$12.50", "-$12", "8", "-$45", None],
                      "note": ["the old River", "x-y", "a b-c d", "River", "one  two", None], "kind_of": ["Ulm", "Bonn", "Ulm", "Bonn", "Ulm", None],
                      "at": [*(pd.Timestamp("2026-12-04 08:15:00") + pd.to_timedelta([0, 1, 24, 48, 1464], "h")), pd.NaT], "cost": [3.0, 150.0, 100.0, 1.0, None, 20.0],
                      "open": [True, False, True, True, False, True]})
_asked_of["bank"] = _bank
try:
    import polars as _asked_of_polars

    _asked_of["pl"] = _asked_of_polars
except ImportError:
    print("  note: polars is not installed, so its own `pl.when` is not asked")
_day = _bank["at"].dt.normalize()
for _asks, _starts, _right in (
        ("to_number(col.paid)", "to_number(replace_text(", [43.2, 1480, -12.5, 7, 0.99, None]),
        ("to_number(col.back)", "to_number(replace_text(", [-45, 12.5, -12, 8, -45, None]),
        ('col.note.str.replace("-", ".", regex=True)', "replace_text(", _bank.note.str.replace("-", ".")),
        ('col.note.str.replace_all("-", " ")', "replace_text(", _bank.note.str.replace("-", " ")),
        ('col.note.str.replace(r"\\s+", " ", regex=True)', "replace_text(", _bank.note.str.replace(r"\s+", " ", regex=True)),
        ('col.note.str.replace(r"\\s", "", regex=True)', "replace_text(", _bank.note.str.replace(r"\s", "", regex=True)),
        ("col.note.str.split().str[0]", "split_text(", _bank.note.str.split().str[0]),
        ('col.note.str.split(" ").str.len()', "characters(", _bank.note.str.split(" ").str.len()),
        ("col.note.str.slice(stop=3)", "first_characters(", _bank.note.str[:3]),
        ('col.at.dt.strftime("%Y-%m-%d")', "to_text(", _bank["at"].dt.strftime("%Y-%m-%d")),
        ("np.where(col.at.dt.dayofweek < 5, 'work', 'free')", "when(", ["work" if each.dayofweek < 5 else "free" for each in _day]),
        ('col.open.replace({True: "yes", False: "no"})', "look_up(", _bank.open.map({True: "yes", False: "no"})),
        ('col.kind_of.replace({"Ulm": 1, "Bonn": 2})', "look_up(", _bank.kind_of.map({"Ulm": 1, "Bonn": 2})),
        ('col.id.replace_strict({1: "one", 2: "two"}, default="other")', "look_up(", _bank.id.map({1: "one", 2: "two"}).fillna("other")),
        ("pd.cut(col.cost, [0, 5, np.inf])", "when(", pd.cut(_bank.cost, [0, 5, np.inf]).astype(str).replace("nan", None)),
        ("pd.cut(col.cost, [0, 5, 100, 200], labels=False)", "when(", pd.cut(_bank.cost, [0, 5, 100, 200], labels=False)),
        ("col.cost.cut([5, 100])", "when(", [None if pd.isna(each) else "(-inf, 5]" if each <= 5 else "(5, 100]" if each <= 100 else "(100, inf]" for each in _bank.cost]),
        ('col.at.dt.offset_by("30d")', "days_after(", _day + pd.Timedelta(days=30)),
        ("(col.at - pd.Timestamp('2026-12-01')) // pd.Timedelta(weeks=1)", "round_below(", ((_day - pd.Timestamp("2026-12-01")).dt.days // 7)),
        *((('pl.when(col.cost > 5).then(pl.lit("big")).otherwise(pl.lit("small"))', "when(",
            ["big" if each > 5 else "small" for each in _bank.cost]),) if "pl" in _asked_of else ())):
    _pasted(f"bank >> add(x={_asks}) >> pick(col.id, col.x)", _starts, "bank >> add(x={}) >> pick(col.id, col.x)", pd.DataFrame({"id": _bank.id, "x": _right}))
for _asks, _starts, _right in (
        ("col.at.dt.weekday.isin([5, 6])", "is_in(", _day.dt.weekday.isin([5, 6])), ("col.at.dt.dayofweek.between(5, 6)", "between(", _day.dt.dayofweek.between(5, 6)),
        ("col.at.dt.weekday == 6", "weekday(", _day.dt.weekday == 6), ("col.at.dt.dayofweek.eq(4)", "weekday(", _day.dt.dayofweek.eq(4))):
    _pasted(f"bank >> keep({_asks}) >> pick(col.id)", _starts, "bank >> keep({}) >> pick(col.id)", _bank[_right][["id"]])
_pasted("bank >> summarize(m=np.mean, by=col.kind_of)", "average(", "bank >> keep(~is_missing(col.kind_of)) >> summarize(m={}, by=col.kind_of)".replace("{}", "average(col.cost)"),
        _bank.groupby("kind_of", as_index=False).agg(m=("cost", "mean")).sort_values("m", ascending=False))
# A page where a date stands on the first of its rows alone, and one in the order of months that are written as words.
_page = pd.DataFrame({"text": ["rent", "bread", "train", "books"], "date": pd.to_datetime(["2026-11-30", None, "2026-12-01", None])})
for _asks in ("col.date.ffill()", "latest(col.date)"):
    _said_there = _said_of(lambda: _answer_to(f"page >> add(date={_asks})")) if _asked_of.setdefault("page", _page) is _page else ""
    check(f"a filled column is not the one to sort by: {_asks}", ['page["when"] = range(len(page))' in _said_there, "sort(col.date)" in _said_there], [True, False])
# A date as people write it: the line that the message shows is run on the table, and reads every one of them.
_days = pd.Series(pd.to_datetime(["2026-12-03", "2027-01-15", None, "2026-05-09"]))
_times = pd.Series(pd.to_datetime(["2026-12-03 14:30", "2027-01-15 09:05", None, "2026-05-09 00:15"]))
_months = pd.Series(pd.to_datetime(["2026-12-01", "2027-01-01", None, "2026-05-01"]))
for _asks, _way, _right in (
        ("to_date(col.day)", "%d-%b-%y", _days), ("to_date(col.day)", "%d-%b-%Y", _days), ("to_date(col.day)", "%d %B %Y", _days), ('to_date(col.day, "day first")', "%d.%b.%Y", _days),
        ("to_date(col.day)", "%B %d, %Y", _days), ("to_date(col.day)", "%b %d %Y", _days), ("to_date(col.day)", "%d.%m.%y", _days), ('to_date(col.day, "month first")', "%m/%d/%y", _days),
        ("to_date(col.day)", "%d. %B %Y", _days), ("to_date(col.day)", "%a, %d %b %Y", _days), ("to_date(col.day)", "%A, %B %d, %Y", _days), ("to_date(col.day)", "%Y-%b-%d", _days),
        ("to_date(col.day)", "%d%b%Y", _days), ("to_date(col.day)", "%b-%y", _months), ("to_datetime(col.day)", "%d %b %Y %I:%M %p", _times), ("to_date(col.day)", "%d%b%Y:%H:%M:%S", _times), ("to_datetime(col.day)", "%d%b%Y:%H:%M:%S", _times),
        ("to_datetime(col.day)", "%d %B %Y %H:%M", _times), ("to_datetime(col.day)", "%B %d, %Y %H:%M:%S", _times), ("to_datetime(col.day)", "%d/%m/%y %H:%M", _times),
        ('to_date(col.day, format="%d-%b-%y")', "%d-%b-%y", _days), ('to_date(col.day, "%d %B %Y")', "%d %B %Y", _days), ('pd.to_datetime(col.day, format="%d-%b-%y")', "%d-%b-%y", _days)):
    _asked_of["sent"] = pd.DataFrame({"id": range(1, 5), "day": [None if pd.isna(each) else each.strftime(_way) for each in (_times if "%M" in _way else _days)]})
    _said_there = _said_of(lambda: _answer_to(f"sent >> add(x={_asks})"))
    try:
        exec(next(each for each in re.findall("`([^`]*)`", _said_there) if each.startswith('sent["day"] = ')), _asked_of)
        _reads = [str(each) for each in _asked_of["sent"]["day"]]
    except Exception as _problem:
        _reads = [_said_there, repr(_problem)]
    check(f"a date written {_way} is read before the pipeline: {_asks}", _reads, [str(each) for each in _right])
for _asks, _way, _right in (("to_date(col.day)", "%Y-%m", _months), ("to_date(col.day)", "%Y%m%d", _days), ('pd.to_datetime(col.day, format="%Y%m%d")', "%Y%m%d", _days)):
    _asked_of["sent"] = pd.DataFrame({"id": range(1, 5), "day": [None if pd.isna(each) else each.strftime(_way) for each in _days]})
    _pasted(f"sent >> add(x={_asks}) >> pick(col.id, col.x)", "to_date(join_text(", "sent >> add(x={}) >> pick(col.id, col.x)", pd.DataFrame({"id": range(1, 5), "x": _right}))
_sold = pd.DataFrame({"month": ["Jan", "Feb", "Mar", "Apr"], "sold": [10, 20, 30, 40]})
# The query has one message in a conversion, and is asked again with a line for each look of a text where it stopped (2026-12-28).
_fees = pd.DataFrame({"fee": ["12", "3 EUR"]})
_shown = str(show_as(_fees >> add(paid=to_number(col.fee)), "sql"))
check("a conversion is short in the query that is shown", [len(_shown) < 800, "replace_text" in _shown, "which is not a number" in _shown], [True, False, True])
check_error("and the line for the text is told", lambda: collect(_fees >> add(paid=to_number(col.fee))), '`to_number(replace_text(col.fee, "EUR", ""))`')
_asked_of["sold"] = _sold
_said_there = _said_of(lambda: _answer_to("sold >> add(so_far=col.sold.cumsum())"))
check("a column of text is not the one to sort by", ['sold["when"] = range(len(sold))' in _said_there, "sort(col.month)" in _said_there], [True, False])
# A question asked of the plan itself, which pandas and numpy answered with one False, or with nothing at all.
for _asked, _act in (("pd.isna", lambda: pd.isna(sales >> keep(col.revenue > 100))), ("np.shape", lambda: np.shape(sales >> keep(col.revenue > 100)))):
    check_error(f"{_asked} of a pipeline says that `collect` makes the table", _act, "collect(")
check_error("a pipeline beside `==` is told the step that asks each row", lambda: (sales >> keep(col.revenue > 100)) == 20, "a question about each row goes in `keep`")
# A row with no value is neither in a set nor out of it, and pandas keeps it. So the message says what becomes of it.
_town = pd.DataFrame({"id": range(1, 5), "town": ["Ulm", None, "Bonn", None]})
_asked_of["towns"] = _town
for _asks in ('~col.town.isin(["Ulm"])', '~col.town.str.contains("Ulm")'):
    _said_there = _said_of(lambda: _answer_to(f"towns >> keep({_asks})"))
    check(f"{_asks} says that a row with a missing value is left out", "has no answer, and is left out. To keep it too: `" in _said_there, True)
    _keeps = _said_there.split("To keep it too: `")[-1].split("`")[0]
    check("and its line keeps it, as pandas does", _answer_to(f"towns >> keep({_keeps})").id.tolist(), _town.id[_town.town != "Ulm"].tolist())
# The whole step with a `~` in it keeps the rows that pandas keeps. The `~` stood twice, and the line kept the others (2026-12-27).
_asked_of["kept_towns"] = _town >> keep(col.id > 0)
for _asks, _right in (
        ('kept_towns[~kept_towns.town.isin(["Ulm"])]', _town.town != "Ulm"), ('kept_towns.loc[~kept_towns["town"].isin(["Ulm"])]', _town.town != "Ulm"),
        ('kept_towns[~kept_towns.town.isin(["Ulm"]) & (kept_towns.id > 2)]', (_town.town != "Ulm") & (_town.id > 2)),
        ('kept_towns[(kept_towns.id > 2) & ~kept_towns.town.isin(["Ulm"])]', (_town.town != "Ulm") & (_town.id > 2)),
        ('kept_towns[~kept_towns.town.isin(["Ulm"]) | (kept_towns.id == 1)]', _town.id > 0),
        ('kept_towns[~kept_towns.town.str.startswith("U")]', _town.town != "Ulm"), ('kept_towns[~kept_towns.town.str.contains("lm")]', _town.town != "Ulm"),
        ('kept_towns[~(kept_towns.id > 2)]', _town.id <= 2), ('kept_towns[~kept_towns.town.isna()]', _town.town.notna()), ('kept_towns[~kept_towns.id.between(2, 3)]', ~_town.id.between(2, 3)),
        ('kept_towns[kept_towns.town.isin(["Ulm"])]', _town.town == "Ulm"),
        # The values of another table, by the name that the reader gave them (2026-12-28).
        ("kept_towns[kept_towns.town.isin(near.town)]", _town.town == "Ulm"), ('kept_towns[~kept_towns["town"].isin(near["town"])]', _town.town != "Ulm")):
    _asked_of["near"] = pd.DataFrame({"town": ["Ulm", "Hof"]})
    _pasted(_asks, "kept_towns >> keep(", "{}", _town[_right])
for _asks, _right in (
        # Some of the rows and some of the columns in one pair of brackets, which was told to collect the table.
        ('kept_towns.loc[kept_towns.id > 1, ["id", "town"]]', _town[_town.id > 1]), ('kept_towns.loc[kept_towns.id > 1, "town"]', _town[_town.id > 1][["town"]]),
        ('kept_towns.loc[kept_towns.town != "Ulm", ["id"]]', _town[_town.town != "Ulm"][["id"]]), ("kept_towns.loc[~kept_towns.town.isin(near.town), ['id']]", _town[_town.town != "Ulm"][["id"]]),
        ('kept_towns.loc[:, ["town"]]', _town[["town"]])):
    _pasted(_asks, "kept_towns >> ", "{}", _right)
_pasted('towns[~col.town.isin(["Ulm"])]', "towns >> keep(", "{}", _town[_town.town != "Ulm"])
# What a reader writes who has used pandas for years, on a table with gaps in every column (2026-12-27).
_shops = pd.DataFrame({"id": range(1, 5), "shop": ["Ulm", None, "Hof", "Ulm"], "q1": [1, 2, None, 4], "q2": [5, None, 7, 8], "price": [5, None, 9, 2.0],
                       "day": pd.to_datetime(["2026-11-29", "2026-11-30", None, "2026-12-05"]), "title": [" On the Road", "Emma", None, "The  Trial"]})
_asked_of["shops"], _asked_of["open_shops"] = _shops, _shops >> keep(col.id > 0)
_quarters = _shops[["q1", "q2"]]
for _asks, _starts, _whole, _right in (
        # The table asked of all its columns at once, which ended in a RecursionError.
        ("open_shops[open_shops.isna().any(axis=1)]", "open_shops >> keep(", "{}", _shops[_shops.isna().any(axis=1)]),
        ("open_shops[open_shops.notna().all(axis=1)]", "open_shops >> keep(", "{}", _shops[_shops.notna().all(axis=1)]),
        ('open_shops[open_shops[["q1", "q2"]].isna().any(axis=1)]', "open_shops >> keep(", "{}", _shops[_quarters.isna().any(axis=1)]),
        ('open_shops[(open_shops[["q1", "q2"]] > 3).all(axis=1)]', "open_shops >> keep(", "{}", _shops[(_quarters > 3).all(axis=1)]),
        # The table's own columns inside the word that changes it.
        ("open_shops.assign(total=open_shops.price * open_shops.id)", "open_shops >> add(", "{}", _shops.assign(total=_shops.price * _shops.id)),
        ("open_shops.assign(total=lambda d: d.price * d.id)", "open_shops >> add(", "{}", _shops.assign(total=_shops.price * _shops.id)),
        ('open_shops.assign(most=open_shops.groupby("shop").price.transform("max"))', "open_shops >> add(", "{} >> keep(~is_missing(col.shop))",
         _shops.assign(most=_shops.groupby("shop").price.transform("max")).dropna(subset=["shop"])),
        # A group that is a comparison: pandas answers no where there is nothing to compare, and here the gap was a group more (2026-12-28).
        ("open_shops.groupby(open_shops.price > 4).id.sum()", "open_shops >> add(", "{} >> sort(col.key)", _shops.groupby(_shops.price > 4).id.sum().rename_axis("key").reset_index()),
        ('open_shops.groupby(open_shops["price"] != 9).id.sum()', "open_shops >> add(", "{} >> sort(col.key)", _shops.groupby(_shops.price != 9).id.sum().rename_axis("key").reset_index()),
        ("open_shops.groupby(open_shops.id > 2).id.sum()", "open_shops >> add(", "{} >> sort(col.key)", _shops.groupby(_shops.id > 2).id.sum().rename_axis("key").reset_index()),
        # A question about the reader's group, whose groups were left out of the line (2026-12-28), and groups that are worked out.
        ('open_shops[open_shops.price < open_shops.groupby("shop").price.transform("max")]', "open_shops >> drop_missing(", "{} >> pick(all_but(col.largest_price))",
         _shops[_shops.price < _shops.groupby("shop").price.transform("max")]),
        ('open_shops[(open_shops.price == open_shops.groupby("shop").price.transform("max")) & (open_shops.id < 4)]', "open_shops >> drop_missing(", "{} >> pick(all_but(col.largest_price))",
         _shops[(_shops.price == _shops.groupby("shop").price.transform("max")) & (_shops.id < 4)]),
        # pandas leaves out the rows whose group is empty, and here they are a group (2026-12-28).
        ('open_shops.groupby("shop").price.sum()', "open_shops >> drop_missing(col.shop) >> summarize(", "{}", _shops.groupby("shop", as_index=False).price.sum()),
        ('open_shops.groupby("shop", dropna=False).id.sum()', "open_shops >> summarize(", "{} >> sort(col.shop)", _shops.groupby("shop", as_index=False, dropna=False).id.sum()),
        ('open_shops.groupby("shop").filter(lambda d: len(d) > 0)', "open_shops >> drop_missing(", "{} >> pick(all_but(col.rows))", _shops.groupby("shop").filter(lambda d: len(d) > 0)),
        ('open_shops.pivot_table(index="shop", values="id", aggfunc="sum")', "open_shops >> drop_missing(", "{}", _shops.groupby("shop", as_index=False).id.sum()),
        ('open_shops.value_counts("shop")', "open_shops >> drop_missing(", "{}", _shops.value_counts("shop").reset_index()),
        ('open_shops[open_shops.day.dt.date > pd.Timestamp("2026-11-29").date()]', "open_shops >> keep(", "{}", _shops[_shops.day > "2026-11-29"]),
        ("open_shops.groupby(open_shops.day.dt.month).id.sum()", "open_shops >> drop_missing(", "{}",
         _shops.groupby(_shops.day.dt.month).id.sum().rename_axis("key").reset_index()),
        ('open_shops.groupby(["shop", open_shops.day.dt.year]).id.agg(["min", "max"])', "open_shops >> drop_missing(", "{}",
         _shops.groupby(["shop", _shops.day.dt.year.rename("key")], as_index=False).id.agg(["min", "max"])),
        # Every part of a question about a group, and its groups behind each (2026-12-28).
        ('open_shops.groupby("shop").filter(lambda d: (d.price > 4).any() & (len(d) > 1))', "open_shops >> drop_missing(", "{} >> pick(all_but(col.result, col.rows))",
         _shops.groupby("shop").filter(lambda d: (d.price > 4).any() and len(d) > 1)),
        ('open_shops.groupby("shop").filter(lambda d: (len(d) > 1) & (d.price > 4).any())', "open_shops >> drop_missing(", "{} >> pick(all_but(col.result, col.rows))",
         _shops.groupby("shop").filter(lambda d: (d.price > 4).any() and len(d) > 1)),
        ('open_shops.groupby("shop").filter(lambda d: (d.q1 > 0).all())', "open_shops >> drop_missing(", "{} >> pick(all_but(col.result, col.rows))",
         _shops.groupby("shop").filter(lambda d: (d.q1 > 0).all())),
        ('open_shops.groupby("shop").filter(lambda d: len(d) > 1 and not d.price.isna().any())', "open_shops >> drop_missing(", "{} >> pick(all_but(col.result, col.rows))",
         _shops.groupby("shop").filter(lambda d: len(d) > 1 and not d.price.isna().any())),
        ('open_shops.groupby("shop").filter(lambda d: "Emma" in d.title.values or d.shape[0] > 1)', "open_shops >> drop_missing(", "{} >> pick(all_but(col.result, col.rows))",
         _shops.groupby("shop").filter(lambda d: "Emma" in d.title.values or d.shape[0] > 1)),
        # A group that is worked out is empty where its column is.
        ("open_shops.groupby(open_shops.shop.str[0]).id.sum()", "open_shops >> drop_missing(", "{}", _shops.groupby(_shops.shop.str[0]).id.sum().rename_axis("key").reset_index()),
        # pandas keeps the gap where the question is a `!=`.
        ('open_shops.assign(z=lambda d: d.title.where(d.title != "Emma", "none"))', "open_shops >> add(", "{}", _shops.assign(z=_shops.title.where(_shops.title != "Emma", "none"))),
        ('open_shops.assign(z=lambda d: d.title.where(d.title == "Emma", "none"))', "open_shops >> add(", "{}", _shops.assign(z=_shops.title.where(_shops.title == "Emma", "none"))),
        # Several columns in one word, where one of them is missing.
        ("shops >> add(s=total(col.q1, col.q2)) >> pick(col.id, col.s)", "total(where(", "shops >> add(s={}) >> pick(col.id, col.s)", _shops[["id"]].assign(s=_quarters.sum(axis=1))),
        ("shops >> add(s=average([col.q1, col.q2])) >> pick(col.id, col.s)", "add(", "shops >> {} >> pick(col.id, col.s)", _shops[["id"]].assign(s=_quarters.mean(axis=1))),
        ("shops >> keep(where_any(is_missing(value))) >> pick(col.id)", "keep(", "shops >> {} >> pick(col.id)", _shops[_shops.isna().any(axis=1)][["id"]]),
        # A `not` over a gap, which pandas answers with yes.
        ('shops >> keep(~col.price.isin([5, 2])) >> pick(col.id)', "~is_in(col.price, 5, 2) |", "shops >> keep({}) >> pick(col.id)", _shops[~_shops.price.isin([5, 2])][["id"]]),
        # The first word of a text that has a space in front, or two between.
        ("shops >> add(w=col.title.str.split().str[0]) >> pick(col.id, col.w)", "split_text(", "shops >> add(w={}) >> pick(col.id, col.w)", _shops[["id"]].assign(w=_shops.title.str.split().str[0])),
        # Small letters and capitals.
        ("open_shops.rename(columns=lambda n: n.upper())", "open_shops >> rename(", "{}", _shops.rename(columns=str.upper)),
        ("open_shops.rename(columns=str.upper)", "open_shops >> rename(", "{}", _shops.rename(columns=str.upper)),
        ('open_shops.groupby("shop").price.agg(lambda s: s.max() - s.min())', "open_shops >> drop_missing(", "{}",
         _shops.groupby("shop", as_index=False).price.agg(lambda s: s.max() - s.min()))):
    _pasted(_asks, _starts, _whole, _right)
# Every column of a group, over gaps, and the groups that a step has made (2026-12-28).
_visits = pd.DataFrame({"id": range(1, 10), "vet": ["Ada", "Ada", "Ben", "Ben", "Cem", "Cem", None, "Dia", "Dia"], "kind": ["dog", "cat", None, "cat", "dog", "dog", "cat", None, None],
                        "fee": [45.0, None, 20, 60, None, None, 12, 45, 45], "seen": pd.to_datetime(["2026-09-03", "2026-09-01", "2026-09-02", None, "2026-09-05", "2026-09-04", "2026-09-07", "2026-10-08", "2026-10-06"])})
_rooms = pd.DataFrame({"vet": ["Ada", "Ben", "Cem"], "room": [1, 2, 2]})
_asked_of["visits"], _asked_of["open_visits"], _asked_of["rooms"] = _visits, _visits >> keep(col.id > 0), _rooms
_asked_of["by_month"], _asked_of["in_rooms"] = _visits >> add(month=month(col.seen)), _visits >> join(_rooms, by=col.vet)
_by_vet = _visits.groupby("vet")
_of_month = _visits.assign(month=_visits.seen.dt.month)
_in_rooms = _visits.merge(_rooms, on="vet", how="left")
for _asks, _whole, _right in (
        ('open_visits.groupby("vet").max(numeric_only=False)', "{}", _by_vet[["id", "fee", "seen"]].max().assign(kind=["dog", "cat", "dog", None]).reset_index()[["vet", "id", "kind", "fee", "seen"]]),
        ('open_visits.groupby("vet").nunique()', "{}", _by_vet.nunique().reset_index()),
        ('open_visits.groupby("vet").count()', "{}", _by_vet.count().reset_index()),
        ('open_visits.groupby("vet").fee.count()', "{}", _by_vet.fee.count().reset_index()),
        ('open_visits.groupby("vet").id.count()', "{}", _by_vet.id.count().reset_index()),
        ('open_visits.groupby("vet").agg(n=("fee", "count"), most=("fee", "max"))', "{}", _by_vet.agg(n=("fee", "count"), most=("fee", "max")).reset_index()),
        ('open_visits.groupby("vet")[["id", "fee"]].agg(["min", "max"])', "{}", _by_vet.agg(id_min=("id", "min"), id_max=("id", "max"), fee_min=("fee", "min"), fee_max=("fee", "max")).reset_index()),
        ('open_visits.groupby("vet").kind.nunique(dropna=False)', "{}", _by_vet.kind.nunique(dropna=False).reset_index()),
        ('open_visits.groupby("vet").filter(lambda g: g.kind.nunique(dropna=False) > 1)', "{} >> pick(col.id)", _by_vet.filter(lambda g: g.kind.nunique(dropna=False) > 1)[["id"]]),
        ('by_month.groupby("month").id.sum()', "{}", _of_month.groupby("month").id.sum().reset_index()),
        ('in_rooms.groupby("room").id.sum()', "{}", _in_rooms.groupby("room").id.sum().reset_index()),
        ("open_visits.groupby(~(open_visits.fee > 40)).id.sum()", "{} >> sort(col.key)", _visits.groupby(~(_visits.fee > 40)).id.sum().rename_axis("key").reset_index()),
        ("open_visits.groupby(open_visits.fee.between(20, 50)).id.sum()", "{} >> sort(col.key)", _visits.groupby(_visits.fee.between(20, 50)).id.sum().rename_axis("key").reset_index()),
        ('open_visits.groupby((open_visits.kind != "cat") & (open_visits.fee > 20)).id.sum()', "{} >> sort(col.key)",
         _visits.groupby((_visits.kind != "cat") & (_visits.fee > 20)).id.sum().rename_axis("key").reset_index()),
        ('open_visits.groupby(np.where(open_visits.fee > 40, "big", "small")).id.sum()', "{} >> sort(col.key)",
         _visits.groupby(np.where(_visits.fee > 40, "big", "small")).id.sum().rename_axis("key").reset_index()),
        ("open_visits.assign(big=open_visits.fee > 40)", "{}", _visits.assign(big=_visits.fee > 40)),
        ('open_visits.assign(other=lambda d: d.kind != "cat", twice=lambda d: d.fee * 2)', "{}", _visits.assign(other=_visits.kind != "cat", twice=_visits.fee * 2)),
        # A question of a whole group, in each of the ways that pandas has.
        *((f'open_visits.groupby("vet").filter(lambda g: {_asked})', "{} >> pick(col.id)", _by_vet.filter(eval(f"lambda g: {_asked}", {"pd": pd}))[["id"]]) for _asked in (
            'any(g.kind == "cat")', "not all(g.fee > 30)", "g.fee.gt(40).any()", 'g.kind.str.startswith("c").any()', "45 not in g.fee.values", "(g.fee > 40).sum() == 0",
            '{"cat", "dog"} <= set(g.kind)', 'not (g.kind != "cat").all()', 'not ((g.kind == "dog").any() and (g.fee > 40).any())', "not g.fee.isna().all()", "g.fee.isna().any() and len(g) > 1"))):
    _pasted(_asks, re.match(r"\w+", _asks)[0] + " >> ", _whole, _right)
# A row with no vet is in no group of pandas', a vet with no fee has no largest one, and two questions each have an answer first (2026-12-28).
_vs = _visits
for _asks, _whole, _right in (
        ('open_visits.assign(m=open_visits.groupby("vet").fee.transform("mean"))', "{}", _vs.assign(m=_by_vet.fee.transform("mean"))),
        ('open_visits.assign(m=open_visits.groupby("vet").fee.transform("size"))', "{}", _vs.assign(m=_by_vet.fee.transform("size"))),
        ('open_visits.assign(m=open_visits.groupby(["vet", "kind"]).fee.transform("max"))', "{}", _vs.assign(m=_vs.groupby(["vet", "kind"]).fee.transform("max"))),
        ('open_visits.assign(r=open_visits.groupby("vet").fee.rank(method="min"))', "{}", _vs.assign(r=_by_vet.fee.rank(method="min"))),
        ('open_visits.assign(share=open_visits.id / open_visits.groupby("vet").id.transform("sum"))', "{}", _vs.assign(share=_vs.id / _by_vet.id.transform("sum"))),
        ('open_visits.assign(off=open_visits.groupby("vet").fee.transform(lambda s: s - s.mean()))', "{}", _vs.assign(off=_by_vet.fee.transform(lambda s: s - s.mean()))),
        ('open_visits.assign(dear=open_visits.id >= open_visits.groupby("vet").id.transform("max"))', "{}", _vs.assign(dear=_vs.id >= _by_vet.id.transform("max"))),
        ('open_visits.assign(dear=open_visits.id != open_visits.groupby("vet").id.transform("max"))', "{}", _vs.assign(dear=_vs.id != _by_vet.id.transform("max"))),
        ('open_visits[open_visits.id != open_visits.groupby("vet").id.transform("max")]', "{} >> pick(col.id)", _vs[_vs.id != _by_vet.id.transform("max")][["id"]]),
        ('open_visits[~(open_visits.fee > open_visits.groupby("vet").fee.transform("mean"))]', "{} >> pick(col.id)", _vs[~(_vs.fee > _by_vet.fee.transform("mean"))][["id"]]),
        *((f'open_visits.groupby("vet").filter(lambda g: {_asked})', "{} >> pick(col.id)", _by_vet.filter(eval(f"lambda g: {_asked}"))[["id"]]) for _asked in (
            "not g.fee.max() > 50", "not (g.fee.mean() > 50)", "g.fee.max() != 45", "not g.fee.sum() > 50", "not g.fee.sum() < 50", "g.fee.sum() < 70", "not g.fee.std() > 5", "not g.fee.count() > 1",
            "g.fee.max() > 40", "g.id.min() > 2 and not g.fee.min() < 30", "g.kind.is_unique", "not g.kind.is_unique",
            # Two questions inside one `not`, a sum that is not held to a plain number, and how many fees there are.
            "not (g.fee.max() > 50 and len(g) > 1)", "not (len(g) > 1 and g.fee.max() > 50)", "not (g.fee.sum() > 50 and len(g) > 1)", "not (g.fee.max() > 50 or len(g) > 2)",
            "not (g.fee.max() > 50) and len(g) > 1", "not (g.fee.max() > 50) or g.id.sum() < 12", "g.fee.sum() < g.id.sum()", "not g.fee.sum() < g.id.sum()", "g.fee.sum() / len(g) < 40",
            "g.fee.sum() - 10 < 50", "g.fee.sum() < g.fee.max()", "not g.fee.sum() < g.fee.max()", "0 <= g.fee.sum() <= 80", "g.fee.dropna().size > 1", "len(g.fee.dropna()) > 1",
            "(g.fee.max() > 50) != (len(g) > 2)", "(g.fee.max() > 50) == (g.id.max() > 6)")),
        ('open_visits.groupby("vet").kind.agg(lambda s: s.is_unique)', "{}", _by_vet.kind.agg(lambda s: s.is_unique).reset_index()),
        *((f"open_visits[{_asked.replace('_vs.', 'open_visits.')}]", "{} >> pick(col.id)", _vs[eval(_asked, {"_vs": _vs})][["id"]]) for _asked in (
            "(_vs.fee > 40) != (_vs.id > 4)", "(_vs.fee > 40) == (_vs.id > 4)", "~((_vs.fee > 40) == (_vs.id > 4))", "(_vs.fee > 40) == False", "(_vs.fee > 40).ne(_vs.id > 4)",
            '((_vs.fee > 40) != (_vs.kind == "cat")) & (_vs.id > 2)', "(_vs.id > 4) == (_vs.id > 7)")),
        ("open_visits.assign(odd=(open_visits.fee > 40) != (open_visits.id > 4))", "{}", _vs.assign(odd=(_vs.fee > 40) != (_vs.id > 4)))):
    _pasted(_asks, "open_visits >> ", _whole, _right)
# A column of yes and no is one side of it, `paid` with gaps and `ok` without.
_kept = _visits.assign(ok=[True, False, True, True, False, True, False, False, True], paid=[True, None, False, None, True, False, None, None, True])
_asked_of["open_kept"], _asked_of["kept"] = _kept >> keep(col.id > 0), _kept
for _asked in ("(_k.fee > 40) != _k.ok", "(_k.fee > 40) == _k.ok", "_k.ok != (_k.fee > 40)", "~((_k.fee > 40) == _k.ok)", "(_k.kind == 'dog') == _k.ok", "((_k.fee > 40) != _k.ok) & (_k.id > 2)",
               "(_k.fee > 40) != _k.paid", "(_k.fee > 40) == _k.paid", "(_k.fee > 40) != _k.paid.fillna(False)", "_k.paid.fillna(False) == (_k.fee > 40)", "~((_k.fee > 40) == _k.paid.fillna(True))"):
    _pasted(f"open_kept[{_asked.replace('_k.', 'open_kept.')}]", "open_kept >> ", "{} >> pick(col.id)", _kept[eval(_asked, {"_k": _kept})][["id"]])
# The row with the largest fee of each vet, and the first of some of a group's rows (2026-12-28). `first(when(...))` is the first row's, which may be none of them.
_full = _kept[_kept.vet.notna() & _kept.fee.notna()].drop_duplicates(["vet", "fee"]).drop(columns="paid")
_asked_of["open_full"] = _full >> keep(col.id > 0)
for _asked in ('v.loc[v.groupby("vet").fee.idxmax()]', 'v.loc[v.groupby("vet")["fee"].idxmin()]', 'v.loc[v.groupby("vet").fee.idxmax(), ["id", "fee"]]'):
    _pasted(_asked.replace("v.", "open_full.").replace("[v", "[open_full"), "open_full >> ", "{} >> sort(col.id)", eval(_asked, {"v": _full}).sort_values("id"))
# A `!=` is a yes over a missing value there, and so is a row of `s[s != "dog"]`. A vet with one fee missing has a largest one all the same.
_some = pd.DataFrame({"id": [1, 2, 3, 4, 5], "vet": ["Ada", "Ada", "Ben", "Ben", "Ben"], "kind": ["dog", None, "cat", None, "dog"], "fee": [5.0, np.nan, np.nan, 3, 9]})
_asked_of["open_some"] = _some >> keep(col.id > 0)
_pasted('open_some.groupby("vet").agg(k=("kind", lambda s: s[s != "dog"].size))', "open_some >> ", "{} >> sort(col.vet)", _some.groupby("vet", as_index=False).agg(k=("kind", lambda s: s[s != "dog"].size)))
_pasted('open_some.groupby("vet").agg(k=("fee", lambda s: s[s > 4].size))', "open_some >> ", "{} >> sort(col.vet)", _some.groupby("vet", as_index=False).agg(k=("fee", lambda s: s[s > 4].size)))
_none = pd.DataFrame({"id": [1, 2, 3], "vet": ["Ada", "Ben", "Ben"], "fee": [5.0, np.nan, np.nan]})
_asked_of["open_none"] = _none >> keep(col.id > 0)
_pasted('open_none.groupby("vet").agg(k=("fee", lambda s: s[s.between(2, 6)].size))', "open_none >> ", "{} >> sort(col.vet)", _none.groupby("vet", as_index=False).agg(k=("fee", lambda s: s[s.between(2, 6)].size)))
_pasted('open_some.loc[open_some.groupby("vet").fee.idxmax()]', "open_some >> drop_missing(col.fee) >> ", "{} >> sort(col.id)", _some.loc[_some.groupby("vet").fee.idxmax()].sort_values("id"))
check_error("a group with no such row is not in the answer", lambda: collect(_full >> summarize(x=col.kind.filter(col.fee > 40).first(), by=col.vet)), "keep(col.fee > 40) >> sort(")
# **Every kind of question in every place that it can stand** (2026-12-28). pandas has an answer for a missing value, and a line without one was
# mended here for `~q`, there for `q == ok`, and still wrong for `~(q | ok)` and inside `np.where`. So they are built and not listed.
for _q in ("(v.fee > 40)", '(v.vet == "Ada")', '(v.vet != "Ada")', 'v.vet.isin(["Ada", "Ben"])', "v.fee.between(20, 50)", "v.fee.gt(40)", "(~(v.fee > 40))", "((v.fee > 40) | (v.vet == \"Ada\"))", "v.fee.isna()"):
    for _place in ("v[Q]", "v[~Q]", "v[~(Q | v.ok)]", "v[~(Q & v.ok)]", "v[Q == v.ok]", "v[~(Q != v.ok)]", "v[(v.id > 2) & ~Q]", "v.loc[~(v.ok | Q)]", "v.assign(z=Q)", "v.assign(z=~(Q | v.ok))", "v.assign(z=Q == v.ok)",
                   "v.assign(z=Q.astype(int))", 'v.assign(z=np.where(Q, "a", "b"))', 'v.assign(z=np.where(~Q & v.ok, "a", "b"))', 'v.assign(z=np.where(~(Q | v.ok), "a", "b"))', 'v.assign(z=np.where(Q != v.ok, "a", "b"))',
                   'v.assign(z=np.select([~Q, v.ok], ["a", "b"], "c"))', "v.assign(z=v.id.where(~Q & v.ok, 0))", "v.assign(z=v.id.mask(Q, 0))", 'v.groupby("vet").filter(lambda g: Q.any() != g.ok.all())', 'v.groupby("vet").filter(lambda g: not Q.any())'):
        _asked = _place.replace("Q", _q.replace("v.", "g.") if "lambda" in _place else _q)
        _right = eval(_asked, {"v": _kept, "np": np})
        _columns = ["id", "z"] if "assign" in _place else ["id"]
        _pasted(_asked.replace("v.", "open_kept.").replace("v[", "open_kept["), "open_kept >> ", "{} >> pick(" + ", ".join(f"col.{each}" for each in _columns) + ")", _right[_columns])
# A column of pandas' `Int64` has no answer there either, so the line gives it none.
_asked_of["open_whole"] = _kept.assign(fee=_kept.fee.astype("Float64")) >> keep(col.id > 0)
for _asked in ("v[~(v.fee > 40)]", "v[(v.fee > 40) == v.ok]", "v[~((v.fee > 40) | v.ok)]"):
    _right = eval(_asked, {"v": _kept.assign(fee=_kept.fee.astype("Float64"))})[["id"]]
    _pasted(_asked.replace("v.", "open_whole.").replace("v[", "open_whole["), "open_whole >> ", "{} >> pick(col.id)", _right)
# The column by itself is the question, and it is the first thing that a pandas reader asks of one (2026-12-28).
for _asked in ("open_kept[open_kept.ok]", 'open_kept[open_kept["ok"]]', "open_kept.loc[open_kept.ok]", 'open_kept.query("ok")', "open_kept[open_kept.ok & (open_kept.id > 2)]", "open_kept[~open_kept.ok]"):
    _pasted(_asked, "open_kept >> ", "{} >> pick(col.id)", eval(_asked.replace("open_kept", "_k"), {"_k": _kept})[["id"]])
_pasted('open_kept.loc[open_kept.ok, ["id", "fee"]]', "open_kept >> ", "{}", _kept.loc[_kept.ok, ["id", "fee"]])
_asked_of["with_old"] = _kept >> add(old=col.id > 4)
_pasted("with_old[with_old.old]", "with_old >> ", "{} >> pick(col.id)", _kept[_kept.id > 4][["id"]])
for _asked in ("(g.fee.max() > 50) == g.ok.all()", "(g.fee.max() > 50) != g.ok.any()", "g.ok.any() != (g.fee.max() > 50)", "not (g.fee.max() > 50 and g.ok.all())", "not (g.ok.any() and g.fee.max() > 50)"):
    _pasted(f'open_kept.groupby("vet").filter(lambda g: {_asked})', "open_kept >> ", "{} >> pick(col.id)", _kept.groupby("vet").filter(eval(f"lambda g: {_asked}"))[["id"]])
for _asked in ('(_k.vet.isin(["Ada", "Cem"])) == _k.ok', "_k.paid.fillna(False) != _k.ok"):
    _pasted(f"open_kept[{_asked.replace('_k.', 'open_kept.')}]", "open_kept >> ", "{} >> pick(col.id)", _kept[eval(_asked, {"_k": _kept})][["id"]])
for _asked in ("(fee > 40) != ok", "(fee > 40) == ok"):
    _pasted(f'open_kept.query("{_asked}")', "open_kept >> ", "{} >> pick(col.id)", _kept.query(_asked)[["id"]])
for _asked in ("(_k.fee > 40) != _k.ok", "(_k.fee > 40) != _k.paid", "(_k.fee > 40) != _k.paid.fillna(False)"):
    _pasted(f"open_kept.assign(odd={_asked.replace('_k.', 'open_kept.')})", "open_kept >> ", "{} >> pick(col.id, col.odd)", _kept.assign(odd=eval(_asked, {"_k": _kept}))[["id", "odd"]])
for _asks, _parts in (
        ('open_visits.merge(rooms, on="vet", how="left", indicator=True)', ["`open_visits >> join(rooms, by = col.vet)`", "There is no `_merge` here", "`matching(rooms, by = col.vet)`"]),
        ('open_visits.merge(rooms, on="vet", how="outer", indicator=True)', ['`open_visits >> join(rooms, by = col.vet, unmatched = "both")`']),
        ('open_visits.merge(rooms, on="vet", how="left", other=1)', ["`open_visits >> join(...)`"]),
        ('open_visits.assign(m=open_visits.groupby("vet").fee.transform("mean"))', ["pandas has no value for a row with no `vet`. Without the `when` those rows are a group of their own"])):
    _said_there = _said_of(lambda: _answer_to(_asks))
    check(f"what is said beside the line: {_asks}", [each in _said_there for each in _parts], [True] * len(_parts))
check("no gap, and no more in the line", "`open_visits >> keep((col.id > 4) == (col.id > 7))`" in _said_of(lambda: _answer_to("open_visits[(open_visits.id > 4) == (open_visits.id > 7)]")), True)
_said_there = _said_of(lambda: _answer_to('open_visits.pivot_table(index="vet", columns="kind", values="fee", aggfunc="count")'))
check("a count in a pivot leaves out the missing values", "value = total(to_number(~is_missing(col.fee)))" in _said_there, True)
# polars passes over a missing value where pandas has a no (2026-12-28), and a `~` in front of the question had the list of every word.
try:
    import polars as _pl
except ImportError:
    _pl = None
if _pl is not None:
    _seen_there = _pl.from_pandas(_visits)
    _asked_of["pl_visits"] = _seen_there >> keep(col.id > 0)
    for _asked in ('(pl.col("fee") > 30).all()', '~(pl.col("fee") > 30).all()', '(pl.col("kind") != "cat").all()', '(pl.col("kind") == "cat").any()', '~(pl.col("kind") == "cat").any()'):
        _asked = f'{_asked}.over("vet")'
        _said_there = _said_of(lambda: _answer_to(f"pl_visits.filter({_asked})"))
        _line = next((each for each in re.findall("`([^`]*)`", _said_there) if each.startswith("pl_visits >> ")), _said_there)
        check(f"polars' own answer over a gap: {_asked}", sorted(collect(eval(_line, dict(_asked_of)))["id"]), sorted(_seen_there.filter(eval(_asked, {"pl": _pl}))["id"]))
# What stands round a length of time stays in the step (2026-12-28). A `~` in front of it was left out.
_stays = pd.DataFrame({"id": [1, 2, 3], "came": pd.to_datetime(["2026-01-03 07:00"] * 3), "went": pd.to_datetime(["2026-01-03 07:58", "2026-01-03 09:10", "2026-01-03 12:10"])})
_asked_of["stays"], _asked_of["open_stays"] = _stays, _stays >> keep(col.id > 0)
for _asks, _then in (("open_stays[~((open_stays.went - open_stays.came) > pd.Timedelta(hours=2))]", "~(col.hours > 2)"),
                     ("open_stays[((open_stays.went - open_stays.came) > pd.Timedelta(hours=2)) & (open_stays.id > 1)]", "(col.hours > 2) & (col.id > 1)"),
                     ("open_stays[(open_stays.went - open_stays.came) > pd.Timedelta(hours=2)]", "col.hours > 2")):
    check(f"what stands round a length of time: {_asks}", _said_of(lambda: _answer_to(_asks)).split("The step then has ")[-1], f"`{_then}`")
# And where the second time is missing, pandas says no to a `>` and yes to a `!=` (2026-12-28).
_gone = _stays.assign(went=_stays.went.where(_stays.id != 2))
for _asks in ("~((gone.went - gone.came) > pd.Timedelta(hours=2))", "(gone.went - gone.came) != pd.Timedelta(hours=4)", "((gone.went - gone.came) != pd.Timedelta(hours=4)) & (gone.id > 1)"):
    _asked_of["gone"], _asked_of["open_gone"] = _gone, _gone >> keep(col.id > 0)
    _said_there = _said_of(lambda: _answer_to(f"open_gone[{_asks.replace('gone', 'open_gone')}]"))
    _table = {"table": _gone.copy()}
    exec(next(each for each in re.findall("`([^`]*)`", _said_there) if each.startswith("table[")), _table)
    _then = _said_there.split("The step then has `")[-1].split("`")[0]
    check(f"a missing time answers as pandas': {_asks}", sorted(collect(_table["table"] >> eval(f"keep({_then})", dict(_asked_of))).id), sorted(_gone[eval(_asks, {"gone": _gone, "pd": pd})].id))
# pandas' `first` is of the values that are there, and god's of the rows (2026-12-28).
_said_there = _said_of(lambda: _answer_to('open_shops.groupby("shop").q1.first()'))
check("pandas' `first` over a gap is told the step that takes the gap out",
      ["`open_shops >> drop_missing(col.shop, col.q1) >> sort(" in _said_there, "pandas' `first` passes over a missing value, and god's gives it" in _said_there], [True, True])
_said_there = _said_of(lambda: _answer_to('open_shops.groupby("shop").agg(f=("q1", "first"), n=("id", "sum"))'))
check("and beside another value the rows stay",
      ["`open_shops >> drop_missing(col.shop) >> sort(" in _said_there, "`drop_missing(col.q1)` in a step before takes those rows out" in _said_there], [True, True])
# The minutes between two times (2026-12-28), which were told `days_between`.
_runs = pd.DataFrame({"id": [1, 2], "start": pd.to_datetime(["2026-01-03 07:00", "2026-01-03 07:10"]), "finish": pd.to_datetime(["2026-01-03 07:58", "2026-01-03 09:10"])})
_asked_of["runs"], _asked_of["open_runs"] = _runs, _runs >> keep(col.id > 0)
_said_there = _said_of(lambda: _answer_to("open_runs.assign(minutes=lambda d: (d.finish - d.start) / pd.Timedelta(minutes=1))"))
exec(next(each for each in re.findall("`([^`]*)`", _said_there) if each.startswith("table[")), {"table": _runs})
check("the minutes between two times are made before the pipeline", collect(_runs >> summarize(m=total(col.minutes))).m.tolist(), [178.0])
# A script that is edited and run again in the same session (2026-12-28) was told from its old text, and a module that is edited and not run again would be told from its new one.
with tempfile.TemporaryDirectory() as _folder:
    _script = os.path.join(_folder, "edited_script.py")
    _before = "import pandas as pd\nfrom god import *\nobs = pd.DataFrame({'rain': [3, 5]}) >> keep(col.rain > 0)\ndef asked():\n    return obs[obs.rain > 2]\n"
    _lines = []
    for _text in (_before + "asked()\n", _before.replace("> 2", "> 4") + "asked()\n"):
        with open(_script, "w") as _file:
            _file.write(_text)
        os.utime(_script, (1_700_000_000 + len(_lines), 1_700_000_000 + len(_lines)))
        _lines.append(_said_of(lambda: runpy.run_path(_script)))
    check("a script that was edited and run again is told from the text that ran", ["`obs >> keep(col.rain > 2)`" in _lines[0], "`obs >> keep(col.rain > 4)`" in _lines[1]], [True, True])
    _ran_before = {}
    exec(compile(_before.replace("> 2", "> 4"), _script, "exec"), _ran_before)
    _said_of(_ran_before["asked"])
    with open(_script, "w") as _file:
        _file.write(_before)
    os.utime(_script, (1_700_000_009, 1_700_000_009))
    check("and one that was edited and not run again from the text before the edit, each time",
          ["`obs >> keep(col.rain > 4)`" in _said_of(_ran_before["asked"]) for _ in range(2)], [True, True])
# A function of the reader's own is not run by a refusal: it may write a file, or ask a server.
_ran = []


def _of_the_readers(what):
    _ran.append(what)
    return what


_asked_of["of_the_readers"] = _of_the_readers
for _asks in ("open_shops.assign(z=of_the_readers)", "open_shops.agg(of_the_readers)", 'open_shops.groupby("shop").price.agg(of_the_readers)', 'open_shops.groupby("shop").price.transform(of_the_readers)',
              'open_shops.groupby("shop").agg(z=("price", of_the_readers))', "shops >> add(z=col.price.apply(of_the_readers))",
              "shops >> add(z=lambda d: of_the_readers(d))", "shops >> keep(lambda d: of_the_readers(d))", "shops >> summarize(z=lambda d: of_the_readers(d))",
              "shops >> fill_missing(price=lambda d: of_the_readers(d))"):
    _said_there = _said_of(lambda: _answer_to(_asks))
    check(f"a refusal runs no function of the reader's: {_asks}", [bool(_said_there), len(_ran)], [True, 0])
# A column that is copied, or sent to another process, is the same column.
for _way, _twin in (("copied", copy.copy(col.price)), ("copied whole", copy.deepcopy(col.price * 2)), ("pickled", pickle.loads(pickle.dumps(col.price)))):
    check(f"a column {_way} is a column", collect(_shops >> add(x=_twin) >> pick(col.x)).x.tolist()[0], 10.0 if _way == "copied whole" else 5.0)
# A column put into a table of the reader's own, and the functions of `math`.
_asked_of["math"] = math
_shops_too = _shops.copy()
_asked_of["shops_too"] = _shops_too
_line = 'shops_too["z"] = col.price * 2'
linecache.cache["<put>"] = (len(_line), None, [_line + "\n"], "<put>")
check_error("a column put into a table is told the step that adds it", lambda: exec(compile(_line, "<put>", "exec"), _asked_of), "shops_too >> add(z = col.price * 2)")
check_error("`math.exp` is told that it has no word here", lambda: _answer_to("shops >> summarize(g=math.exp(average(log(col.price))))"), "exp")
# polars' own words, asked of a pipeline (2026-12-27): a total is one row, and a choice of columns is a `where`.
if "pl" in _asked_of:
    import polars.selectors as _selectors

    _asked_of["cs"] = _selectors
    for _asks, _starts, _whole, _right in (
            ('open_shops.select(pl.col("price").sum())', "open_shops >> summarize(", "{}", pd.DataFrame({"price": [16.0]})),
            ('open_shops.select(pl.col("price").max(), pl.col("price").min().alias("lo"))', "open_shops >> summarize(", "{}", pd.DataFrame({"price": [9.0], "lo": [2.0]})),
            ('open_shops.select("id", pl.col("price").sum())', "open_shops >> add(", "{}", _shops[["id"]].assign(price=16.0)),
            ('open_shops.select(pl.col("shop", "price"))', "open_shops >> pick(", "{}", _shops[["shop", "price"]]),
            ("open_shops.select(pl.all())", "open_shops >> pick(", "{}", _shops), ('open_shops.select(pl.exclude("price"))', "open_shops >> pick(", "{}", _shops.drop(columns="price")),
            ("open_shops.select(cs.numeric())", "open_shops >> pick(", "{}", _shops[["id", "q1", "q2", "price"]]), ("open_shops.select(~cs.numeric())", "open_shops >> pick(", "{}", _shops[["shop", "day", "title"]]),
            ('open_shops.select(cs.starts_with("q"))', "open_shops >> pick(", "{}", _quarters), ('open_shops.select(pl.col("^q.*$"))', "open_shops >> pick(", "{}", _quarters),
            # A group that is worked out, whose line had `.sum` in it and was in the text form (2026-12-28).
            ('open_shops.group_by(pl.col("day").dt.month()).agg(pl.col("price").sum())', "open_shops >> add(", "{} >> drop_missing(col.key)",
             _shops.groupby(_shops.day.dt.month).price.sum().rename_axis("key").reset_index()),
            ('open_shops.group_by(pl.col("day").dt.month().alias("month"), "shop").agg(n=pl.len())', "open_shops >> add(", "{} >> drop_missing()",
             _shops.groupby([_shops.day.dt.month.rename("month"), "shop"], as_index=False).size().rename(columns={"size": "n"})),
            ('open_shops.select(pl.col("price").null_count())', "open_shops >> summarize(", "{}", pd.DataFrame({"price": [1]})),
            ('open_shops.filter(pl.col("day") > pl.date(2026, 11, 29))', "open_shops >> keep(", "{}", _shops[_shops.day > "2026-11-29"]),
            ('open_shops.filter(pl.col("day") < pl.datetime(2026, 11, 29, 12))', "open_shops >> keep(", "{}", _shops[_shops.day < "2026-11-29 12:00"]),
            ("open_shops.select(cs.numeric().sum())", "open_shops >> summarize(", "{}", pd.DataFrame({"id": [10], "q1": [7.0], "q2": [20.0], "price": [16.0]})),
            ('open_shops.with_columns(pl.col("price", "id") * 2)', "open_shops >> add(", "{}", _shops.assign(price=_shops.price * 2, id=_shops.id * 2)),
            ("open_shops.with_columns(pl.all().fill_null(0))", "open_shops >> add(", "{}", _shops.fillna({"q1": 0, "q2": 0, "price": 0})),
            ("open_shops.filter(pl.any_horizontal(pl.all().is_null()))", "open_shops >> keep(", "{}", _shops[_shops.isna().any(axis=1)]),
            ("shops >> add(cs.numeric() * 2)", "add(", "shops >> {}", _shops.assign(**{_name: _shops[_name] * 2 for _name in ("id", "q1", "q2", "price")})),
            ('open_shops.filter(pl.col("price") == pl.col("price").max().over("shop")) >> pick(col.id)', "open_shops >> add(", "{} >> pick(col.id)", _shops[_shops.price == _shops.groupby("shop").price.transform("max")][["id"]])):
        _pasted(_asks, _starts, _whole, _right)
    check_error("what a table of polars' alone has is asked of one", lambda: _answer_to("open_shops.height"), "`pl.from_pandas(collect(open_shops)).height` asks the table it makes")
    check_error("and what pandas has too, of the table that `collect` makes", lambda: _answer_to("open_shops.shape"), "`collect(open_shops).shape` asks the table it makes")
# A list that is kept by a name goes in with Python's own `*`, inside `all_but` too.
_kept_names = ["day", "price"]
check_error("a list kept by a name is told the star", lambda: collect(_o >> pick(_kept_names)), "goes in as `pick(*names)`")
check_error("inside all_but, where the star goes too", lambda: collect(_o >> pick(all_but(_kept_names))), "goes in as `pick(all_but(*names))`")
check("and so it does", list(collect(_o >> pick(all_but(*_kept_names))).columns), ["id", "customer"])
check_error("a step's own word where a column goes", lambda: _o >> pick(name), "A column that is called name is written `col.name`")
check_error("a where turned round", lambda: _o >> pick(~where(starts_with(name, "p"))), 'where(~starts_with(name, "p"))')
check_error("a list with nothing in it", lambda: _o >> pick([]), "this is a list with nothing in it")
check_error("`by` has no word for every column but one", lambda: collect(_o >> summarize(n=row_count(), by=all_but(col.id))), "has no word for every column but `col.id`")
check_error("one name, in a list of one", lambda: _o >> widen(name=[col.customer], value=col.price), "with no list around it: name=col.customer")
check("a written value in a where goes in as it does everywhere", _answer_to('orders >> pick(col.id, col.price) >> add(where(name == "price", 0))').price.tolist(), [0] * len(_o))

# Where no step does it, the message says where a `where` goes. The engine says the same in the text form.
for _line, _seat in (('orders >> sort(where(kind == "text"))', "sort"), ('orders >> summarize(n = row_count(), by = where(kind == "text"))', "by"),
                     ('orders >> summarize(n = row_count(), by = [col.customer, where(kind == "text")])', "by"), ('orders >> add(r = rank(where(kind == "number")))', "rank")):
    check_error(f"a where in {_line}", (lambda line: lambda: _answer_to(line))(_line),
                f"`{_seat}` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`")
check_error("and in the text form", lambda: god.run('orders then summarize [n] as row_count() by where kind is "text"', orders=_o),
            "`by` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`")
# The second part of a `where` was passed over without a word.
for _line in ('orders >> pick(where(starts_with(name, "pr"), value * 2))', 'orders >> pick(col.id, where(starts_with(name, "pr"), name = "{name}_2"))'):
    check_error(f"a pick that asks for more than columns: {_line}", (lambda line: lambda: _answer_to(line))(_line),
                'in `pick` a `where` only chooses the columns, so it takes the question alone: pick(where(starts_with(name, "pr"))). To make something of each of them, the verb is `add`')

# **A step after a dot, as pandas and polars write one** (2026-12-27).
dear = _o >> keep(col.price > 20)
for _word, _said in (("sort", "a step goes after `>>`, and not after a dot: `dear >> sort(...)`"),
                     ("rename", "`dear >> rename(...)`"),
                     ("sort_values", "a step goes after `>>`, and not after a dot. god's word for `.sort_values` is `sort`: `dear >> sort(...)`"),
                     ("fillna", "god's word for `.fillna` is `fill_missing`"),
                     ("merge", 'keeps only the rows with a partner, as pandas does: `dear >> join(..., unmatched="none")`'),
                     ("with_columns", "god's word for `.with_columns` is `add`"),
                     ("groupby", "The groups go in the step that works on them: `dear >> summarize(rows = row_count(), by = col.group)`"),
                     ("value_counts", "counted in a `summarize`: `dear >> summarize(rows = row_count(), by = ...)`"),
                     ("nlargest", "The largest come first after a `sort`: `dear >> sort(..., desc=True) >> take(...)`"),
                     ("nsmallest", "The smallest come first after a `sort`: `dear >> sort(...) >> take(...)`"),
                     ("drop", "A `pick` leaves columns out: `dear >> pick(all_but(...))`"),
                     ("columns", "`collect(dear).columns` asks the table it makes"),
                     ("price", "`collect(dear).price` asks the table it makes. Inside a step the column is `col.price`"),
                     ("reset_index", "has no index, and its groups are columns, so there is nothing to reset"),
                     ("collect", "`collect(dear)` runs it and gives the table")):
    # Shown at a prompt, a word without its parentheses says what it is.
    check_error(f"a pipeline's .{_word}", (lambda word: lambda: repr(getattr(dear, word)))(_word), _said)
# With its parentheses it is the reader's whole step, and the line does what pandas does.
_asked_of |= {"kept": _o >> keep(col.id > 0), "limit": 20}
for _case in (
    ('kept.sort_values("price", ascending=False)', "kept >> sort(", "{}", _o.sort_values("price", ascending=False, kind="stable")),
    ('kept.sort_values(["customer", "price"], ascending=[True, False])', "kept >> sort(", "{}", _o.sort_values(["customer", "price"], ascending=[True, False])),
    ('kept.sort_values("price", na_position="first")', "kept >> sort(", "{}", _o.sort_values("price", na_position="first")),
    ("kept.head(2)", "kept >> take(", "{}", _o.head(2)),
    ('kept.nlargest(2, "price")', "kept >> sort(", "{}", _o.nlargest(2, "price")),
    ('kept.query("price > 20 and customer == \'Ana\'")', "kept >> keep(", "{}", _o.query("price > 20 and customer == 'Ana'")),
    ('kept.query("price > @limit")', "kept >> keep(", "{}", _o[_o.price > 20]),
    ('kept.query("customer in @wanted and not (10 < price < 50)")', "kept >> keep(", "{}", _o[_o.customer.isin(["Ana", "Cem"]) & ~((_o.price > 10) & (_o.price < 50))]),
    ('kept.filter(["id", "price"])', "kept >> pick(", "{}", _o[["id", "price"]]),
    ('kept.filter(like="pri")', "kept >> pick(", "{}", _o[["price"]]),
    ('kept.drop(columns=["day", "id"])', "kept >> pick(", "{}", _o.drop(columns=["day", "id"])),
    ("kept.assign(double=lambda d: d.price * 2, more=lambda d: d.double + 1)", "kept >> add(", "{}", _o.assign(double=_o.price * 2, more=_o.price * 2 + 1)),
    ("kept.assign(share=lambda d: d.price / d.price.sum())", "kept >> add(", "{}", _o.assign(share=_o.price / _o.price.sum())),
    ('kept.rename(columns={"price": "cost", "day": "on this day"})', "kept >> rename(", "{}", _o.rename(columns={"price": "cost", "day": "on this day"})),
    ('kept.fillna({"price": 0})', "kept >> fill_missing(", "{}", _o.fillna({"price": 0})),
    ("kept.fillna(0)", "kept >> add(where(", "{}", _o.assign(price=_o.price.fillna(0))),
    ('kept.dropna(subset=["price"])', "kept >> drop_missing(", "{}", _o.dropna(subset=["price"])),
    ("kept.dropna()", "kept >> drop_missing(", "{}", _o.dropna()),
    ('kept.dropna(how="all", subset=["price", "customer"])', "kept >> keep(", "{}", _o.dropna(how="all", subset=["price", "customer"])),
    ('kept.dropna(how="all")', "kept >> keep(", "{}", _o),
    ('kept.drop_duplicates(subset=["customer"])', "kept >> sort(", "{}", _o.drop_duplicates("customer")),
    ('kept.groupby("customer")["price"].sum()', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False)["price"].sum()),
    ('kept.groupby("customer").price.max()', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False)["price"].max()),
    ('kept.groupby(["customer", "day"], as_index=False)[["price", "id"]].mean()', "kept >> summarize(", "{}", _o.groupby(["customer", "day"], as_index=False)[["price", "id"]].mean()),
    ('kept.groupby("customer").agg({"price": "sum", "id": ["min", "max"]})', "kept >> summarize(", "{}",
     _o.groupby("customer", as_index=False).agg(price=("price", "sum"), id_min=("id", "min"), id_max=("id", "max"))),
    ('kept.groupby("customer").agg(spent=("price", "sum"), most=("price", "max"))', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False).agg(spent=("price", "sum"), most=("price", "max"))),
    ('kept.groupby("customer")["price"].agg(lambda s: s.max() - s.min())', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False).agg(price=("price", lambda s: s.max() - s.min()))),
    ('kept.groupby("customer").size()', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False).size().rename(columns={"size": "rows"})),
    ('kept.groupby("customer")["price"].quantile(0.5)', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False)["price"].median()),
    ('kept.groupby("customer")["price"].transform("mean")', "kept >> add(", "{}", _o.assign(average_price=_o.groupby("customer").price.transform("mean"))),
    ('kept.groupby("customer").filter(lambda d: d.price.mean() > 32)', "kept >> add(", "{} >> pick(all_but(col.average_price))", _o.groupby("customer").filter(lambda d: d.price.mean() > 32)),
    ('kept.value_counts("customer")', "kept >> summarize(", "{}", _o.value_counts("customer").reset_index()),
    ('kept.agg({"price": "mean"})', "kept >> summarize(", "{}", pd.DataFrame({"price": [_mean]})),
    ('kept.merge(vip, on="customer")', "kept >> join(", "{}", _o.merge(_v, on="customer")),
    ('kept.merge(vip, on="customer", how="left")', "kept >> join(", "{}", _o.merge(_v, on="customer", how="left")),
    ('kept.join(vip, on="customer", how="anti")', "kept >> keep(", "{}", _o[_o.customer != "Ana"]),
    ("kept.append(orders)", "kept >> add_rows(", "{}", pd.concat([_o, _o])),
    ('kept.melt(id_vars="id", value_vars=["price"], value_name="paid")', "kept >> pick(", "{}", _o.melt(id_vars="id", value_vars=["price"], value_name="paid")),
    ('kept.pivot_table(index="customer", values="price", aggfunc="sum")', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False)["price"].sum()),
    # A verb of god's behind a dot, and what is asked in brackets.
    ("kept.keep(col.price > 20)", "kept >> keep(", "{}", _o[_o.price > 20]),
    ("kept.summarize(spent=total(col.price), by=col.customer)", "kept >> summarize(", "{}", _o.groupby("customer", as_index=False).agg(spent=("price", "sum"))),
    ("kept[kept.price > 20]", "kept >> keep(", "{}", _o[_o.price > 20]),
    ('kept[(kept["price"] > 20) & kept.customer.isin(["Ana"])]', "kept >> keep(", "{}", _o[(_o.price > 20) & (_o.customer == "Ana")]),
    ("kept.loc[kept.price > 20]", "kept >> keep(", "{}", _o[_o.price > 20]),
    ('kept[["id", "price"]]', "kept >> pick(", "{}", _o[["id", "price"]]),
    ("kept[:2]", "kept >> take(", "{}", _o[:2]),
    # The same questions asked of god's own step.
    ('orders >> keep("price > 20")', "keep(", "orders >> {}", _o[_o.price > 20]),
    ("orders >> keep(lambda d: d.price > 20)", "keep(", "orders >> {}", _o[_o.price > 20]),
    ("orders >> add(share=lambda d: d.price / d.price.sum())", "col.price /", "orders >> add(share={})", _o.assign(share=_o.price / _o.price.sum())),
    ("orders >> add(loud=lambda d: d.customer.str.upper())", "upper(", "orders >> add(loud={})", _o.assign(loud=_o.customer.str.upper())),
):
    _pasted(*_case)


# **A choice of columns in a place of the reader's own** (2026-12-27): each way of writing it, the line it is told, and what that line answers.
_survey = pd.DataFrame({"id": [1, 2, 3, 4], "q1": [1, None, 5, None], "q2": [2, None, None, 9], "note": ["a", None, None, "b"]})
_numbers = ["id", "q1", "q2"]
_asked_here = {**{each: getattr(god, each) for each in god.__all__}, "survey": _survey, "np": np, "pd": pd}
_long = pd.DataFrame({"id": [1, 1, 2, 2, 3, 3, 4, 4], "note": ["a", "a", None, None, None, None, "b", "b"], "item": ["q1", "q2"] * 4,
                      "answer": [1, 2, None, None, 5, None, None, 9]})
for _line, _right, _ways in (
    ('summarize(where(kind == "number", average(value)))', pd.DataFrame({"id": [2.5], "q1": [3.0], "q2": [5.5]}), (
        'summarize(average(where(kind == "number")))', 'summarize(where(kind == "number"), average(value))', 'summarize(where(kind == "number", average))',
        'summarize(where(kind == "number", np.mean))', 'summarize(where(kind == "number", lambda x: x.mean()))', 'summarize(where(kind == "number").mean())')),
    ('summarize(where(is_in(name, "q1", "q2"), average(value)))', pd.DataFrame({"q1": [3.0], "q2": [5.5]}), (
        "summarize(average(col.q1, col.q2))", "summarize(average([col.q1, col.q2]))", "summarize(where([col.q1, col.q2], average(value)))",
        'summarize(where(["q1", "q2"], average(value)))')),
    ('summarize(where(starts_with(name, "q"), average(value)))', pd.DataFrame({"q1": [3.0], "q2": [5.5]}), ('summarize(where(starts_with("q"), average(value)))',)),
    ("summarize(t = total(col.q1) + total(col.q2))", pd.DataFrame({"t": [17]}), ("summarize(t=total(col.q1, col.q2))",)),
    ('add(where(kind == "number", value * 2))', _survey.assign(**{each: _survey[each] * 2 for each in _numbers}), (
        'add(where(kind == "number") * 2)', 'add(where(kind == "number"), value * 2)', 'add(where(kind == "number", lambda x: x * 2))')),
    ('add(mean = average(where(is_in(name, "q1", "q2"))))', _survey.assign(mean=[1.5, None, 5, 9]), ("add(mean=average([col.q1, col.q2]))",)),
    ('add(mean = average(where(starts_with(name, "q"))))', _survey.assign(mean=[1.5, None, 5, 9]), ('add(mean=average(starts_with(name, "q")))',)),
    ('pick(col.id, where(starts_with(name, "q")))', _survey[_numbers], ('pick(col.id, starts_with("q"))',)),
    ("pick(col.q1, col.q2)", _survey[["q1", "q2"]], ("pick(where([col.q1, col.q2]))",)),
    ('rename(where(starts_with(name, "q"), upper(name)))', _survey.rename(columns={"q1": "Q1", "q2": "Q2"}), (
        'rename(where(starts_with(name, "q")), upper(name))', 'rename(where(starts_with(name, "q"), upper))', 'rename(upper(where(starts_with(name, "q"))))',
        'rename(where(starts_with("q"), upper(name)))', 'rename(where(starts_with(name, "q"), lambda each: upper(each)))')),
    ("lengthen(col.q1, col.q2, name = col.item, value = col.answer)", _long, ("lengthen(where([col.q1, col.q2]), name=col.item, value=col.answer)",)),
    ('lengthen(where(starts_with(name, "q")), name = col.item, value = col.answer)', _long, ('lengthen(where(starts_with("q")), name=col.item, value=col.answer)',)),
    ('keep(where_any(starts_with(name, "q"), value > 3))', _survey[2:], (
        'keep(where(starts_with(name, "q"), value > 3))', 'keep(where(starts_with(name, "q")) > 3)', 'keep(where_any(where(starts_with(name, "q")), value > 3))',
        'keep(where_any(starts_with(name, "q")) > 3)', 'keep(where_any(starts_with("q"), value > 3))')),
    ('keep(where_any(is_in(name, "q1", "q2"), value > 3))', _survey[2:], ("keep(where_any([col.q1, col.q2], value > 3))",)),
    ('keep(where_any(is_in(name, "q1", "q2"), is_missing(value)))', _survey[1:], ("keep(is_missing([col.q1, col.q2]))",)),
    ('keep(average(where(is_in(name, "q1", "q2"))) > 3)', _survey[2:], ("keep(average([col.q1, col.q2]) > 3)",)),
    ('keep(where_every(starts_with(name, "q"), ~is_missing(value)))', _survey[:1], ('drop_missing(where(starts_with(name, "q")))', 'drop_missing(starts_with("q"))')),
    ('keep(where_any(kind == "number", value > 3))', _survey[2:], ("keep(value > 3)",)),
    ('add(where(name != "note", value * 2))', _survey.assign(**{each: _survey[each] * 2 for each in _numbers}), ("add(where(all_but(col.note), value * 2))",)),
):
    try:
        pd.testing.assert_frame_equal(god.collect(eval(f"survey >> {_line}", dict(_asked_here))), _right.reset_index(drop=True), check_dtype=False)
        _apart = ""
    except Exception as problem:
        _apart = str(problem)
    check(f"the line answers: {_line}", _apart, "")
    for _way in _ways:
        # A space beside the `=` of an argument is the engine's, and the reader's own is read alike.
        check_error(f"told whole: {_way}", lambda: god.collect(eval(f"survey >> {_way}", dict(_asked_here))), f"`{_line}`")
check_error("Python's own any of a choice", lambda: any(where(god.starts_with(name, "q"), god.value > 3)), '`where_any(starts_with(name, "q"), value > 3)`')
check_error("and its sum", lambda: sum(where(god.starts_with(name, "q"))), '`total(where(starts_with(name, "q")))`')
check_error("a list beside the name", lambda: where(name == [col.q1, col.q2], average(god.value)), '`is_in(name, "q1", "q2")`')
check_error("a choice asked for a yes or no", lambda: where(god.kind == "number") and 1, "asks for one yes or no")


def _changes(asked):
    """A statement that changes a table, asked of a pipeline."""
    _kept = f"<{asked}>"
    linecache.cache[_kept] = (len(asked), None, [asked + "\n"], _kept)
    exec(compile(asked, _kept, "exec"), dict(_asked_of))


for _asked, _told in (
        ('kept["double"] = kept.price * 2', '`kept["double"] =` changes a table. The step that makes a column is `add`: `kept >> add(double = col.price * 2)`'),
        ('kept["price"] *= 2', '`kept["price"] *=` changes a table. The step that makes a column is `add`: `kept >> add(price = col.price * 2)`'),
        ('kept.loc[kept.price > 20, "size"] = "big"', '`kept >> add(size = when(col.price > 20, "big", otherwise = None))`'),
        ('kept.loc[kept.price > 20, "price"] = 0', "`kept >> add(price = when(col.price > 20, 0, otherwise = col.price))`"),
        ('kept["price"] = kept.price.fillna(0)', "`kept >> fill_missing(price = 0)`"),
        ('kept["mean"] = kept.groupby("customer")["price"].transform("mean")', "`kept >> add(mean = average(col.price), by = col.customer)`"),
        ('kept["place"] = kept.groupby("customer")["price"].rank()', "`kept >> add(place = rank(col.price), by = col.customer)`")):
    check_error(f"a table's own way to change it: {_asked}", lambda: _changes(_asked), _told)
for _asked, _told in (
        ('kept.query("prise > 20")', "There is no column called `prise`. Did you mean `price`?"),
        ('kept["prise"]', '`kept["prise"]` asks the plan for a column. There is no column called `prise`. Did you mean `price`?'),
        ('kept.groupby("customer")', "`kept >> summarize(rows = row_count(), by = col.customer)`"),
        ('kept.groupby("customer").apply(len)', "`kept >> summarize(rows = row_count(), by = col.customer)`"),
        ('[name for name, rows in kept.groupby("customer")]', "`kept >> summarize(rows = row_count(), by = col.customer)`"),
        ('kept.filter(regex="^pr")', "the grammar reads no patterns"),
        ('kept.dropna(thresh=2)', "god's word for `.dropna` is `drop_missing`: `kept >> drop_missing(...)`"),
        ('kept.merge(kept, on="id")', "`join` takes a table, and `kept` is a pipeline. `collect(kept)` runs it and gives its table")):
    check_error(f"asked of a pipeline: {_asked}", lambda: repr(eval(_asked, dict(_asked_of))), _told)
check("a word of theirs is there to be asked", [hasattr(dear, each) for each in ("sort_values", "groupby", "shape", "nothing")], [True, True, False, False])
check_error("a dot after a verb is read before the `>>`", lambda: _o >> keep(col.price > 20).sort(col.price),
            "a step goes after `>>`, and not after a dot: `>> keep(...) >> sort(...)`")
check_error("and pandas' method there", lambda: _o >> keep(col.price > 20).sort_values("price"), "`>> keep(...) >> sort(...)`")
check_error("and the question for the table", lambda: _o >> keep(col.price > 20).collect(), "The whole pipeline goes inside `collect`: `collect(table >> keep(...))`")
check_error("and what a table has", lambda: (keep(col.price > 20)).shape, "`keep(...)` is a step of a pipeline and holds no table, so it has no `.shape`")
check("a verb still answers hasattr with no", [hasattr(keep(col.price > 20), each) for each in ("sort", "shape", "_repr_html_")], [False] * 3)
# The words are the ones that the engine tells in the text form.
from god.verbs import _THEIR_STEPS, _VERBS  # noqa: E402

for _word, _ours in _THEIR_STEPS.items():
    check_error(f"the engine's word for {_word} is the same", (lambda word: lambda: god.run(f"orders then {word} [price]", orders=_o))(_word),
                f"`{_word}` is not one of the verbs. The grammar's word for it is `{_ours}`")
check("and every verb is one of them", sorted(_VERBS), sorted(line.split("\t")[1] for line in _program.ask(_engine._binary(), ["--vocabulary"], "")[0].splitlines() if line.startswith("verb\t")))

# A computed value where a column's name goes: the step before it, and then the name (2026-12-27).
_asks_orders = lambda line: lambda: _answer_to(line)  # noqa: E731
check_error("a computed key is told the step that makes it", _asks_orders("orders >> summarize(sold = total(col.price), by = year(col.day))"),
            "`by` takes columns, and `year(col.day)` is a computed value. Make it a column first: `>> add(key = year(col.day)) >> summarize(sold = total(col.price), by = col.key)`")
check_error("in a sort too", _asks_orders("orders >> sort(col.price / 2)"), "`>> add(key = col.price / 2) >> sort(col.key)`")
check_error("and a question", _asks_orders('orders >> summarize(n = row_count(), by = col.customer == "Ana")'), '`>> add(key = col.customer == "Ana") >> summarize(n = row_count(), by = col.key)`')
check_error("a method of pandas' goes into the line as god's word", _asks_orders("orders >> summarize(n = row_count(), by = col.day.dt.year)"),
            "`>> add(key = year(col.day)) >> summarize(n = row_count(), by = col.key)`")
check_error("a method of a text that no word answers is told the words for a text", _asks_orders("orders >> add(x = col.customer.str.swapcase())"),
            "a column has no method called `str.swapcase`. For a text the grammar has: lower, upper, trim")
check("and not every function", "standard_deviation" in _said_of(_asks_orders("orders >> add(x = col.customer.str.swapcase())")), False)
check_error("a text that is a number is asked of `to_number`", _asks_orders("orders >> keep(col.customer.str.isdigit())"), """`orders["is_number"] = orders["customer"].str.isdigit()`""")
check_error("a pattern is not shown as itself", _asks_orders('orders >> add(x = col.customer.str.replace("[A-Z]+", "", regex=True))'), "`replace_text` takes plain text, not a pattern")
try:
    import polars as _polars_column

    _asked_of["pl"] = _polars_column
    check_error("polars' own column is told god's", _asks_orders('orders >> keep(pl.col("price") > 3)'),
                "this is polars' column, which only polars reads. With god's columns the step is `keep(col.price > 3)`")
    check_error("and god's alone where Python kept no line", lambda: _unread(lambda: _o >> keep(_polars_column.col("price") > 3)), "god's is written `col.price`")
    check_error("the first column where it reads two", _asks_orders('orders >> add(m=pl.col("price").mean().over("customer"))'),
                "god's is written `col.price`. A column has no method called `over`. The group goes in the verb, after its values: `add(m = average(col.price), by = col.customer)`")
    for _case in (
        ('orders >> keep((pl.col("price") > limit) & pl.col("customer").is_in(["Ana"]))', "keep(", "orders >> {}", _o[(_o.price > 20) & (_o.customer == "Ana")]),
        ('orders >> add((pl.col("price") * 2).alias("double"), (pl.col("id") + 1).alias("next"))', "add(", "orders >> {}", _o.assign(double=_o.price * 2, next=_o.id + 1)),
        ('orders >> add(size=pl.when(pl.col("price") > 20).then(pl.lit("big")).otherwise(pl.lit("small")))', "add(", "orders >> {}", _o.assign(size=np.where(_o.price > 20, "big", "small"))),
        ('orders >> summarize(spent=pl.col("price").sum(), by="customer")', "summarize(", "orders >> {}", _o.groupby("customer", as_index=False).agg(spent=("price", "sum"))),
        ('orders >> add(year=pl.col("day").dt.year())', "add(", "orders >> {}", _o.assign(year=_o.day.dt.year)),
        ('kept.filter(pl.col("price") > 20, pl.col("customer") == "Ana")', "kept >> keep(", "{}", _o[(_o.price > 20) & (_o.customer == "Ana")]),
        ('kept.with_columns((pl.col("price") * 2).alias("double"))', "kept >> add(", "{}", _o.assign(double=_o.price * 2)),
        ('kept.with_columns([pl.col("price") * 2, (pl.col("id") + 1).alias("next")])', "kept >> add(", "{}", _o.assign(price=_o.price * 2, next=_o.id + 1)),
        ('kept.with_columns(pl.col("price").mean().over("customer").alias("mean"))', "kept >> add(", "{}", _o.assign(mean=_o.groupby("customer").price.transform("mean"))),
        ('kept.select("id", (pl.col("price") * 2).alias("double"))', "kept >> add(", "{}", _o.assign(double=_o.price * 2)[["id", "double"]]),
        ('kept.group_by("customer").agg(pl.col("price").sum().alias("spent"), pl.len())', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False).agg(spent=("price", "sum"), rows=("id", "size"))),
        ('kept.group_by("customer").agg(pl.sum("price"))', "kept >> summarize(", "{}", _o.groupby("customer", as_index=False)["price"].sum()),
        ('kept.sort(pl.col("price"), descending=True)', "kept >> sort(", "{}", _o.sort_values("price", ascending=False)),
        ('orders >> add(size=pl.when(pl.col("price") > 20).then(pl.lit("big")))', "add(", "orders >> {}", _o.assign(size=np.where(_o.price > 20, "big", None))),
        ('orders >> add(size=pl.when(pl.col("price") > 45).then(pl.lit("big")).when(pl.col("price") > 20).then(pl.lit("middle")).otherwise(pl.lit("small")))', "add(", "orders >> {}",
         _o.assign(size=np.select([_o.price > 45, _o.price > 20], ["big", "middle"], "small"))),
        ('orders >> add(x=pl.coalesce("price", "id"))', "add(", "orders >> {}", _o.assign(x=_o.price.fillna(_o.id))),
        ('orders >> add(x=pl.coalesce(pl.col("price"), pl.lit(0)))', "add(", "orders >> {}", _o.assign(x=_o.price.fillna(0))),
        ('orders >> add(x=pl.concat_str([pl.col("customer"), pl.lit("-"), pl.col("id")]))', "add(", "orders >> {}", _o.assign(x=_o.customer + "-" + _o.id.astype(str))),
        ('orders >> add(x=pl.concat_str("customer", "id", separator="-"))', "add(", "orders >> {}", _o.assign(x=_o.customer + "-" + _o.id.astype(str))),
        ('orders >> add(x=pl.max_horizontal("price", "id"))', "add(", "orders >> {}", _o.assign(x=_o[["price", "id"]].max(axis=1))),
        ('orders >> pick(pl.exclude("day", "price"))', "pick(", "orders >> {}", _o[["id", "customer"]]),
    ):
        _pasted(*_case)
    # **The table is polars' too, where a reader of polars writes such a step** (2026-12-27). It was taken for something of theirs that has
    # no words here, and the message had the column alone.
    _asked_of["towns"] = _polars_column.DataFrame({"id": [1, 2, 3], "shop": ["Ulm", "Bonn", None], "price": [3.0, 9.0, None]})
    _t = _asked_of["towns"].to_pandas()
    for _case in (
        ('towns >> keep(pl.col("price") > 5)', "keep(", "towns >> {}", _t[_t.price > 5]),
        ('towns >> add(double=pl.col("price") * 2)', "add(", "towns >> {}", _t.assign(double=_t.price * 2)),
        ('towns >> add(size=pl.when(pl.col("price") > 5).then(pl.lit("big")).otherwise(pl.lit("small")))', "add(", "towns >> {}", _t.assign(size=np.where(_t.price > 5, "big", "small"))),
        # polars' sum of no value is 0, and god's `total` of none is missing.
        ('towns >> summarize(spent=pl.col("price").sum(), by=pl.col("shop"))', "summarize(", "towns >> {}",
         _t.groupby("shop", as_index=False, dropna=False).agg(spent=("price", lambda each: each.sum(min_count=1)))),
        ('towns >> keep(pl.col("shop").is_in(["Ulm"]))', "keep(", "towns >> {}", _t[_t.shop == "Ulm"]),
        ('towns >> sort(pl.col("price"), desc=True)', "sort(", "towns >> {}", _t.sort_values("price", ascending=False)),
        ('towns >> pick(pl.exclude("id"))', "pick(", "towns >> {}", _t[["shop", "price"]]),
    ):
        _pasted(*_case)
except ImportError:
    print("  note: polars is not installed, so its own column was not tried")

print("\nafter a join, the words that read the rows' order wait for a sort")

# The R suite's checks, on the same sentences: `take` after a join waits for a
# sort, and rows that tie on a sort stay where the table has them (2026-12-26).
_managers = pd.DataFrame({"area": ["West", "East"], "manager": ["Ada", "Grace"]})
check_error("take after a join waits for a sort",
            lambda: collect(sales >> god.join(_managers, by=col.region == col.area) >> take(2)),
            "Sort after the join")
check("and a sort after the join is enough",
      len(collect(sales >> god.join(_managers, by=col.region == col.area)
                  >> sort(col.revenue, desc=True) >> take(2))), 2)
_tied = pd.DataFrame({"id": [3, 1, 2, 1, 3, 2], "revenue": [200, 50, 200, 200, 10, 5]})
check("groups that tie come back in the order the table has them",
      list(collect(_tied >> sort(col.revenue, desc=True) >> take(1, by=col.id))["id"]),
      [3, 2, 1])
check("and so do rows that tie", list(collect(_tied >> sort(col.revenue, desc=True))["id"]), [3, 2, 1, 1, 3, 2])
check("after a second sort, in the order of the first",
      list(collect(_tied.assign(k=[1, 1, 0, 0, 1, 0]) >> sort(col.id) >> sort(col.k))["id"]), [1, 2, 2, 1, 3, 3])

print("\ndates, and looking along the rows")

diary = pd.DataFrame({
    "g": ["a", "a", "b"],
    "on_": ["2026-01-02", "2026-01-05", "2026-01-06"],
    "x": [10, 20, 30],
})

dated = collect(diary >> add(d = to_date(col.on_))
                      >> add(y = year(col.d), m = month(col.d), wd = weekday(col.d)))
check("year and month read what they say",
      [int(dated["y"][0]), int(dated["m"][0])], [2026, 1])
# Monday is 1, and it is the grammar's numbering rather than the engine's.
check("weekday counts Monday as 1", [int(n) for n in dated["wd"]], [5, 1, 2])

check_error("a date part refuses a number, which holds no date",
            lambda: collect(diary >> add(y = year(col.x))), "It holds no date to read")
check_error("and names the conversion of text",
            lambda: collect(diary >> add(y = year(col.on_))), "`to_date(col.on_)`")

running = collect(diary >> sort(col.on_) >> add(so_far = running_total(col.x)))
check("the running total adds up as it goes",
      [int(n) for n in running["so_far"]], [10, 30, 60])

grouped = collect(diary >> sort(col.on_) >> add(so_far = running_total(col.x), by = col.g))
check("by restarts it", [int(n) for n in grouped["so_far"]], [10, 30, 30])
check("and the order that was asked for survives", list(grouped["on_"]),
      ["2026-01-02", "2026-01-05", "2026-01-06"])

steps = collect(diary >> sort(col.on_) >> add(before = previous(col.x), after = following(col.x)))
check("previous looks one row back",
      [None if pd.isna(v) else int(v) for v in steps["before"]], [None, 10, 20])
check("following looks one row on",
      [None if pd.isna(v) else int(v) for v in steps["after"]], [20, 30, None])

check_error("a window that is not told an order needs a sort",
            lambda: collect(diary >> add(v = running_total(col.x))),
            "nothing has said what that order is")

print("\nconverting, text, and between")

messy = pd.DataFrame({"raw": ["  ann marie  ", "  bob  "], "n": [7, 99]})

tidied = collect(
    messy
    >> add(name = trim(col.raw))
    >> add(first = split_text(col.name, " ", 1), size = characters(col.name),
           fixed = replace_text(col.name, "a", "A"))
)
check("trim takes the spaces off both ends", list(tidied["name"]), ["ann marie", "bob"])
check("split_text says which piece it wants", list(tidied["first"]), ["ann", "bob"])
check("characters counts them", [int(n) for n in tidied["size"]], [9, 3])
check("replace_text looks for text, not a pattern", list(tidied["fixed"]), ["Ann mArie", "bob"])

check("between counts both ends",
      [int(n) for n in collect(messy >> keep(between(col.n, 7, 99)))["n"]], [7, 99])
check("and nothing is between the ends when they exclude everything",
      len(collect(messy >> keep(between(col.n, 8, 98)))), 0)
check("a conversion says what it gives",
      [int(n) for n in collect(messy >> add(word = to_text(col.n))
                                     >> add(size = characters(col.word)))["size"]],
      [1, 2])
# The same with floats, which is how R holds every number: the storage used to
# decide, and a float 7.0 answered "7.0" where an integer answered "7".
_as_text = collect(pd.DataFrame({"n": [7.0, 99.0]}) >> add(word = to_text(col.n))
                   >> add(size = characters(col.word)))
check("and a whole number is written whole when it is held as a float",
      (list(_as_text["word"]), [int(n) for n in _as_text["size"]]),
      (["7", "99"], [1, 2]))

check_error("a text function refuses a number and names the conversion",
            lambda: collect(messy >> add(x = trim(col.n))), "`to_text(col.n)`")
check_error("between needs all three to be the same kind of thing",
            lambda: collect(messy >> keep(between(col.n, 1, "ten"))), "same kind of thing")

print("\nthe conditional")

pupils = pd.DataFrame({"name": ["ann", "bob", "cat"], "score": [95, 75, 50]})

check("the first question that is true wins",
      list(collect(pupils >> add(band = when(col.score >= 90, "A", col.score >= 70, "B",
                                             otherwise = "C")))["band"]),
      ["A", "B", "C"])
# Order is the meaning, and it is the thing people get wrong, so it is asserted
# rather than left implied by the example above.
check("so the same questions the other way round answer differently",
      list(collect(pupils >> add(band = when(col.score >= 70, "B", col.score >= 90, "A",
                                             otherwise = "C")))["band"]),
      ["B", "B", "C"])
check_error("a when without its otherwise is refused, and shown the line that leaves the rest empty",
            lambda: collect(pupils >> add(top = when(col.score >= 90, "yes"))), '`when(col.score >= 90, "yes", otherwise = None)`')
check_error("and where only the word is not there, the line with it",
            lambda: collect(pupils >> add(top = when(col.score >= 90, "yes", "no"))), '`when(col.score >= 90, "yes", otherwise = "no")`')
check("a row matching nothing is missing where otherwise says so",
      [v if isinstance(v, str) else "missing"
       for v in collect(pupils >> add(top = when(col.score >= 90, "yes", otherwise = None)))["top"]],
      ["yes", "missing", "missing"])

check_error("every answer has to be the same kind of thing",
            lambda: collect(pupils >> add(band = when(col.score >= 90, "A", otherwise = 0))),
            "same kind of thing")
check_error("a question with no answer beside it is refused",
            lambda: collect(pupils >> add(band = when(col.score >= 90, "A", col.score >= 70))),
            "needs the answer that goes with it")
# Python's own conditional cannot carry this, which is why the word exists.
check_error("something that is not a question is refused",
            lambda: when("A", "B"), "is not a question")

print("\nreshaping, in both directions")

# A survey in the shape people actually receive one: a row per person, a column
# per question.
answers = pd.DataFrame({
    "student": ["ann", "bob"],
    "q1": [1, 4], "q2": [2, 5], "q3": [3, 6],
})

tall = collect(answers >> lengthen(col.q1, col.q2, col.q3))
check("the two new columns take the grammar's own words",
      list(tall.columns), ["student", "name", "value"])
check("every column becomes a row", len(tall), 6)
check("each row's answers stay together", list(tall["name"][:3]), ["q1", "q2", "q3"])
check("and carry their values", [int(v) for v in tall["value"][:3]], [1, 2, 3])

check("the two verbs are inverses, spelled with nothing at all",
      collect(answers >> lengthen(col.q1, col.q2, col.q3) >> widen()).to_dict("list"),
      answers.to_dict("list"))

check("all_but chooses the same columns as listing them",
      collect(answers >> lengthen(all_but(col.student))).to_dict("list"),
      tall.to_dict("list"))
check("and so does a question about the name",
      collect(answers >> lengthen(where(starts_with(name, "q")))).to_dict("list"),
      tall.to_dict("list"))

# Names that hold two things, which is where `pivot_longer` stops being easy.
terms = pd.DataFrame({"id": [1], "q1_2020": [10], "q1_2021": [11]})
split = collect(terms >> lengthen(all_but(col.id), name = "{question}_{year}", value = col.answer))
check("a pattern splits one name into two columns",
      list(split.columns), ["id", "question", "year", "answer"])
check("and the pieces are the pieces", list(split["year"]), ["2020", "2021"])

wide = collect(
    answers
    >> lengthen(col.q1, col.q2, col.q3)
    >> widen(name = col.name, value = col.value, by = col.student,
             giving = [col.q1, col.q2, col.q3])
    >> add(gain = col.q3 - col.q1)
)
check("a widen that says what it makes can be carried on from",
      list(wide.columns), ["student", "q1", "q2", "q3", "gain"])
check("and the arithmetic after it is real", [int(g) for g in wide["gain"]], [2, 2])

check_error("stacking two kinds of column is refused",
            lambda: collect(answers >> lengthen(col.student, col.q1)),
            "two kinds of thing in one column")
check_error("a step after a widen that declares nothing is refused",
            lambda: collect(answers >> lengthen(col.q1, col.q2, col.q3) >> widen() >> take(1)),
            "`giving = [col.q1, col.q2, col.q3]`")
check_error("lengthen needs the columns that become rows",
            lambda: lengthen(), "lengthen(col.q1")

# A missing name names no column, so widening would lose the row without a
# word; the engine refuses it as it refuses a name `giving` does not list.
unnamed = pd.DataFrame({"student": ["ann", "ann", "bob"], "question": ["q1", None, "q1"],
                        "mark": [1.0, 2.0, 3.0]})
check_error("a row with no name to widen under is refused, not dropped",
            lambda: collect(unnamed >> widen(name = col.question, value = col.mark,
                                             by = col.student, giving = [col.q1])),
            "a row has no `question`")
filled = collect(unnamed >> fill_missing(question = "none")
                 >> widen(name = col.question, value = col.mark, by = col.student,
                          giving = [col.q1, col.none]))
check("and filling the hole first names the row",
      [None if pd.isna(v) else v for v in filled["none"]], [2.0, None])

# A cell keeps every argument its aggregate was given. `join_rows` lost its
# separator here, and this DuckDB read the query that was left with `,`.
sold = pd.DataFrame({"g": [1, 1, 1], "region": ["West", "West", "East"],
                     "product": ["Widget", "Widget", "Widget"]})
check("a widen's join_rows keeps the reader's separator",
      list(collect(sold >> widen(name = col.product, value = god.join_rows(col.region, " & "),
                                 by = col.g))["Widget"]),
      ["East & West & West"])
check("and its row_count() counts each cell's rows",
      [float(v) for v in collect(sold >> widen(name = col.region, value = row_count(), by = col.g,
                                               giving = [col.West, col.East]))["West"]],
      [2.0])

# Round 12: pandas' grouped summarize of a computed value had aggregated the
# group column and answered its name, `by region` was shown `by [product]`,
# and `upper("x")` was read as a column here and as text in R.
check("pandas works a computed group answer out over each group's rows",
      "apply(lambda d: pd.Series" in str(god.show_as(
          sold >> summarize(n = god.total(col.g) / row_count(), by = col.region), "pandas")),
      True)
check_error("a bare word after by is shown in brackets, the reader's own",
            lambda: god.run("sold then summarize [n] as row_count() by region", sold=sold),
            "`by [region]`")
check("a written value in upper() is text, as in R",
      list(collect(sold >> add(label = god.upper("x")))["label"])[0], "X")

# A function round a group's answer answers, as arithmetic round one does: it
# was told it "is already asking about a whole group". A column read from one
# row beside an aggregate is the checker's to refuse, where DuckDB refused it.
priced = pd.DataFrame({"region": ["West", "West", "East"], "cost": [40.0, 51.0, 100.0]})
check("a function round a group's answer answers",
      [float(v) for v in collect(priced >> summarize(x = god.round_below(god.average(col.cost)),
                                                     by = col.region) >> god.sort(col.region))["x"]],
      [100.0, 45.0])
check("and in an add, every row its group's",
      [float(v) for v in collect(priced >> add(x = god.round_below(god.average(col.cost)), by = col.region)
                                 >> god.sort(col.region, col.cost))["x"]],
      [100.0, 45.0, 45.0])
check_error("a column read from one row beside a group's answer is told to be wrapped",
            lambda: god.run("priced then summarize [x] as total([cost]) + [cost] by [region]", priced=priced),
            "`total([cost])`, `average([cost])` or `largest([cost])`")

# A table DuckDB cannot take leaves nothing behind it, and is named in god's
# words: it raised DuckDB's own exception, and its view stayed on the
# connection until a later call named it (round 13).
odd = pd.DataFrame({"region": ["West", "East"], "z": [1 + 0j, 2 + 0j]})
check_error("a table DuckDB cannot take is named, in god's words",
            lambda: god.run("priced then join odd by [region]", priced=priced, odd=odd),
            "DuckDB could not take the table `odd`: its column `z` holds complex numbers")

# **A kind that only pandas has** (2026-12-27). `.dt.to_period("M")` is how a pandas reader takes the
# month of a date, and `pd.cut` how they make bands. A sentence that leaves such a column alone gives it
# back as it was, and one that uses it is told the line that makes it text.
_paid = pd.DataFrame({"id": [1, 2, 3, 4], "price": [30, 10, 20, 40], "who": ["Ana", "Ben", "Ana", "Cem"],
                      "day": pd.to_datetime(["2026-01-05", "2026-02-06", "2026-02-07", "2026-03-01"])})
_paid = _paid.assign(month=_paid.day.dt.to_period("M"), band=pd.cut(_paid.price, [0, 15, 45]), width=pd.arrays.IntervalArray.from_breaks([0, 1, 2, 3, 4]))
_kept = collect(_paid >> keep(col.price > 10) >> sort(col.price) >> add(half=col.price / 2))
check("a period, a band and an interval come back as they were",
      ([str(m) for m in _kept.month], [str(b) for b in _kept.band], [str(w) for w in _kept.width], _kept.month.dtype == _paid.month.dtype, _kept.width.dtype == _paid.width.dtype),
      (["2026-02", "2026-01", "2026-03"], ["(15, 45]"] * 3, ["(2, 3]", "(0, 1]", "(3, 4]"], True, True))
_people = pd.DataFrame({"who": ["Ana", "Dan"]})
_met = collect(_people >> join(_paid[["who", "month", "width"]], by=col.who))
check("and where a joined row has no partner, they are missing",
      ([None if pd.isna(m) else str(m) for m in _met.month], [bool(pd.isna(w)) for w in _met.width]), (["2026-01", "2026-02", None], [False, False, True]))
for _name, _kind in (("month", "periods"), ("band", "intervals"), ("width", "intervals")):
    payments = _paid.copy()
    _said = _message_of(lambda: collect(payments >> summarize(n=row_count(), by=col[_name])))
    check(f"a {_name} that is used is told how to be text", _said,
          f"DuckDB could not take the table `payments`: its column `{_name}` holds {_kind}, a kind that only pandas has. A sentence "
          f'can carry it along, and to use it, make it text first: `payments["{_name}"] = payments["{_name}"].astype(str)`')
    exec(_said.split("`")[-2])
    check(f"and that line makes a {_name} that answers", int(collect(payments >> summarize(n=row_count(), by=col[_name])).n.sum()), 4)
check("and where the table has no name, the line says whose it is",
      _message_of(lambda: collect(_paid.head(3) >> sort(col.month))).endswith('`your_data["month"] = your_data["month"].astype(str)`'), True)
check("and the next run answers",
      len(god.run("priced then take 1", priced=priced)), 1)
# A whole table, or a column of one, is named in a message, never printed in it.
check_error("a whole table handed to upper is told the column it takes",
            lambda: collect(priced >> add(x = god.upper(priced))),
            "`upper` names a column, and this is a whole table. A column of it is written `col.name`")
check_error("a column of a table, as its values, is told its own name",
            lambda: collect(priced >> add(x = god.lower(priced["region"]))),
            """`priced["region"]` is a whole column of values. Name the column alone: `col.region`""")
check_error("a whole table where a value goes is named, not printed",
            lambda: collect(priced >> add(x = priced)),
            "god writes a value here, and this is a whole table")
# Neither the module nor `col` is a table, though each has a `columns`.
check_error("the god module is not taken for a table",
            lambda: god.run("god then take 3"), "the `god` nearest it is not a table")
check_error("nor is col",
            lambda: god.run("col then take 3"), "the `col` nearest it is not a table")
# `col` alone, where a column or a value goes, is named as that, not as its
# class (2026-12-09).
check_error("col alone where a column goes is named as that",
            lambda: collect(priced >> god.pick(col)),
            "`pick` names a column, and this is `col` alone, with no column named after it")
check_error("and where a value goes",
            lambda: collect(priced >> add(x = col)),
            "god writes a value here, and this is `col` alone")
# A whole table in a set kept no row and said nothing: Python read it as its
# column names. It is pointed at `matching`, as R's is (2026-12-09).
check_error("a whole table in is_in is pointed at matching",
            lambda: collect(priced >> keep(is_in(col.region, odd))),
            "god cannot read a whole table as a set of values. To keep the rows that have a partner in another table, write `keep(matching(other, by=col.region))`")
# A pipeline is collected first, since `matching` takes a table, and a key is
# spelled as `col` spells it (found by a review).
check_error("and a pipeline, collected first",
            lambda: collect(priced >> keep(is_in(col.region, odd >> take(1)))),
            "god cannot read a pipeline as a set of values. To keep the rows that have a partner in another table, write `keep(matching(collect(other), by=col.region))`")
partners = pd.DataFrame({"region": ["West", "North"]})
check("which answers as told",
      list(collect(priced >> keep(matching(collect(partners >> keep(col.region == "West")), by=col.region)))["region"]),
      ["West", "West"])
check_error("a key Python reserves is spelled in brackets",
            lambda: is_in(col["class"], odd), "by=col['class']")
check_error("and one beginning with two underscores",
            lambda: is_in(col["__x"], odd), "by=col['__x']")
check_error("a key that is worked out is left as dots, because a key is a column",
            lambda: is_in(col.cost + 1, odd), "by=...))`, and `keep(~matching(...))` for the rows that have none, with the key column where the dots are")
check_error("col alone in join's by is named as that",
            lambda: collect(priced >> god.join(partners, by=col)), "`by` names a column, and this is `col` alone")
check_error("and where a table goes",
            lambda: collect(priced >> keep(matching(col))), "`matching` needs another table, and this is `col` alone")
check("a column of another table is its values, and answers",
      list(collect(priced >> keep(is_in(col.region, odd["region"])) >> sort(col.cost))["cost"]), [40, 51, 100])
# A conversion with nothing to convert, and a hole with no kind, are refused
# before any row is read (both ruled 2026-11-10).
check_error("a number holds no date",
            lambda: collect(priced >> add(d = god.to_date(col.cost))), "which holds no date")
check_error("a missing value alone is told to say its kind",
            lambda: collect(priced >> add(a = None)), "`to_number(None)`")
check("and said, it answers",
      [bool(v) for v in collect(priced >> add(a = god.to_number(None)))["a"].isna()], [True, True, True])
check_error("a list in parentheses after by is the reader's names",
            lambda: god.run("priced then summarize [n] as row_count() by (region, cost)", priced=priced),
            "`by [region, cost]`")

# What the binding is handed is named, in its own words, and never printed
# whole (round 14): `collect` raised `UnboundLocalError`, a list was written
# out value by value, and four flags asked pandas for the truth of a table.
check_error("collect handed a table says what it runs",
            lambda: collect(priced), "`collect` runs a god pipeline, and this is a whole table")
check_error("a list where one value goes is named by its length",
            lambda: collect(priced >> add(x = ["West", "East"])), '`["West", "East"]` is 2 values, and this place takes one')
check_error("col takes a column's name as text",
            lambda: col[priced], "`col[...]` takes a column's name, as text, and this is a whole table")
check_error("sort's missing takes last or first, asked as text",
            lambda: priced >> god.sort(col.cost, missing=priced), '`sort(missing=)` takes "last" or "first"')
check_error("take's ties takes True or False",
            lambda: priced >> god.take(1, ties="yes"), "`take(ties=)` takes True or False")
check_error("god_sql takes its pipeline as text",
            lambda: god.god_sql(["priced then take 1"], "region:text"), "`god_sql` takes the pipeline as text")
check_error("a function handed a missing value is told to write the hole with its kind",
            lambda: collect(priced >> add(y = god.year(None))), "Write the hole with its kind: `year(to_date(None))`")
check_error("an operator handed a missing value is told the hole with its kind",
            lambda: collect(priced >> add(y = col.cost + None)), "Write the hole with its kind: `col.cost + to_number(None)`")
check_error("a hole in a set is told to ask about holes apart",
            lambda: collect(priced >> keep(is_in(col.cost, 40, None))), "To ask about holes too: `is_in(col.cost, 40) | is_missing(col.cost)`")

# Round 15: the binding names what it was handed, and is a `GodError`.
check_error("when's question names a table rather than printing it",
            lambda: when(priced, "big", otherwise = None), "and a whole table is not a question")
try:
    (priced >> god.take(1)) >> 3
except Exception as e:
    check("the right side of >> is a GodError and a TypeError", (isinstance(e, god.GodError), isinstance(e, TypeError)), (True, True))
else:
    check("the right side of >> is refused", "answered", "refused")

class _FakeLazy:
    """A stand-in with polars' class name, asked nothing by the binding."""
    @property
    def columns(self):
        raise AssertionError("a lazy frame's columns were read")
_FakeLazy.__name__ = "LazyFrame"
_FakeLazy.__module__ = "polars.lazyframe.frame"
check_error("a polars lazy frame is told to be collected, in god's words",
            lambda: god.run("t then take 1", t=_FakeLazy()), "`t` is a polars LazyFrame, which has not read its rows yet. Hand it over read: `t.collect()`")
try:
    import pyarrow as _pa
except ImportError:
    _pa = None
if _pa is not None:
    # **An Arrow table answers as a pandas one does** (2026-12-24), and the R suite asks
    # the same of `arrow`'s. `parity/tables.py` asks the whole corpus.
    arrowed = _pa.Table.from_pandas(priced, preserve_index=False)
    check("an Arrow table answers, by its own name",
          (arrowed >> god.take(1)).written(), "arrowed\n  then take 1")
    check("with a pandas table, the one a pandas table gives",
          (type(god.collect(arrowed >> god.take(2))).__name__,
           god.collect(arrowed >> god.take(2)).to_dict("list")),
          ("DataFrame", god.collect(priced >> god.take(2)).to_dict("list")))
    check("and so does a record batch, as the second table of a verb",
          len(god.collect(arrowed >> god.add_rows(arrowed.to_batches()[0]))), 2 * len(priced))
    _kinds_held = _pa.table({
        "word": _pa.array(["z", "a", None]).dictionary_encode(), "size": _pa.array([5, 3, 1]).dictionary_encode(),
        "many": [[1], [2], [3]], "nothing": _pa.nulls(3), "n": _pa.array([1, 2, 3], _pa.int8()),
    })
    check("each column is described as what it holds",
          god.run.__globals__["_columns_of"](god.run.__globals__["_arrow_as_pandas"]({"t": _kinds_held})["t"]),
          "word:text,size:number,many:unknown,nothing:empty-text,n:narrow-number")
    check("and text in Arrow's categories is ordered by its letters",
          list(god.collect(_kinds_held >> god.sort(god.col.word)).word)[:2], ["a", "z"])
    from decimal import Decimal as _Decimal

    _odd = _pa.table({"n": [1], "half": _pa.array(np.array([1.5], dtype="float16")),
                      "long": _pa.array([_Decimal("2.5")], _pa.decimal256(50, 2))})
    # pyarrow before 16 makes no other number of a fraction in 16 bits.
    if int(_pa.__version__.partition(".")[0]) >= 16:
        check("a fraction in a kind DuckDB lacks is a fraction",
              god.collect(_odd >> god.add(both=god.col.half + god.col.long)).both[0], 4.0)
    _by = _pa.Table.from_pandas(__import__("pandas").DataFrame({"g": ["W", "E"], "n": [1, 2]}).set_index("g"))
    check("a column that was once a pandas index is a column",
          list(god.collect(_by >> god.keep(god.col.g == "E")).n), [2])
    check_error("a reader whose rows are not read yet is told to be read",
                lambda: god.run("t then take 1", t=arrowed.to_reader()),
                "`t` is a pyarrow RecordBatchReader, which has not read its rows yet. Hand it over read: `t.read_all()`")
else:
    print("  skip  an Arrow table (pyarrow is not installed here)")

import os as _os, stat as _stat, tempfile as _tempfile
_stuck = _tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
_stuck.write("not a program\n")
_stuck.close()
_saved = _os.environ.get("GOD_CLI")
try:
    _os.environ["GOD_CLI"] = "/usr/bin/false"
    import warnings as _warnings
    with _warnings.catch_warnings():
        _warnings.simplefilter("ignore")
        check_error("an engine that stops with nothing to say is named",
                    lambda: god.run("priced then take 1", priced=priced), "the engine at /usr/bin/false could not be started. GOD_CLI names it: unset GOD_CLI")
finally:
    if _saved is None:
        _os.environ.pop("GOD_CLI", None)
    else:
        _os.environ["GOD_CLI"] = _saved
    _os.unlink(_stuck.name)
# An engine that will not start names its fix by where it came from
# (2026-12-09): the package's own is installed again, a source build is built.
import importlib as _importlib
_run_module = _importlib.import_module("god.run")
_saved = _os.environ.pop("GOD_CLI", None)
try:
    check("the engine the package carries is told to install it again",
          _run_module._unset(str(Path(_run_module.__file__).parent / "bin" / "god-cli")),
          ". It is the engine this package carries: installing grammar-of-data again puts a working one back")
    check("a source build is told to build again",
          _run_module._unset("/somewhere/target/release/god-cli"),
          ". It is a build in a source tree: build it again with `cargo build --release`")
    check("one on the PATH is the reader's own", _run_module._unset("/nowhere/bin/god-cli"), "")
finally:
    if _saved is not None:
        _os.environ["GOD_CLI"] = _saved
check("a table read backwards answers",
      list(god.run("priced then take 1", priced=priced.iloc[::-1])["cost"]), [100.0])

print("\nthe rows at the far end")

ends = pd.DataFrame({"region": ["West", "East", "West", "East"],
                     "revenue": [100.0, 120.0, 150.0, 90.0]})
check("take_last gives the far end, in the order the sort asked for",
      [float(v) for v in collect(ends >> sort(col.revenue) >> take_last(2))["revenue"]],
      [120.0, 150.0])
check("and take still gives the near end",
      [float(v) for v in collect(ends >> sort(col.revenue) >> take(2))["revenue"]],
      [90.0, 100.0])
check("by takes the last of each group",
      [float(v) for v in collect(ends >> sort(col.revenue) >> take_last(1, by=col.region)
                                      >> sort(col.region))["revenue"]],
      [120.0, 150.0])
check_error("take_last needs a sort even ungrouped",
            lambda: collect(ends >> take_last(2)),
            "nothing has said which end that is")
check_error("and it names take as the verb that does not",
            lambda: collect(ends >> take_last(2)), "`take` needs no sort")
check_error("take_last wants a whole number",
            lambda: take_last("two"), "whole number of rows")

print("\nthe combinations that are not there")

# One region sells one product and the other sells two, so exactly one pair of
# the four is absent, and it can be named rather than counted.
shop = pd.DataFrame({
    "region":  ["West", "West", "East"],
    "product": ["Widget", "Gadget", "Widget"],
    "revenue": [100.0, 200.0, 300.0],
})

filled = collect(shop >> add_combinations(col.region, col.product))
check("the pair that was absent arrives", len(filled), 4)
check("and the rows that were there are untouched, in order",
      [float(v) for v in filled["revenue"][:3]], [100.0, 200.0, 300.0])
check("the new row is East and Gadget",
      [filled["region"][3], filled["product"][3]], ["East", "Gadget"])
check("and it holds nothing anywhere else", bool(pd.isna(filled["revenue"][3])), True)

check("what a new row holds is a second step",
      [float(v) for v in collect(
          shop >> add_combinations(col.region, col.product)
               >> fill_missing(revenue = 0))["revenue"]],
      [100.0, 200.0, 300.0, 0.0])

# `by` holds a column fixed and crosses inside it. ann sat two questions and
# bob one, both at the same school, so bob gains q2 and nobody crosses schools.
sittings = pd.DataFrame({
    "school":   ["east", "east", "east", "west"],
    "student":  ["ann", "ann", "bob", "cal"],
    "question": ["q1", "q2", "q1", "q3"],
})
inside = collect(sittings >> add_combinations(col.student, col.question, by = col.school))
check("by crosses inside each group only", len(inside), 5)
check("and the new row keeps its group rather than going missing",
      [inside["school"][4], inside["student"][4], inside["question"][4]],
      ["east", "bob", "q2"])

check_error("one column has no combinations to make",
            lambda: collect(shop >> add_combinations(col.region)),
            "two columns or more")
check_error("and a column cannot be crossed and held fixed at once",
            lambda: collect(shop >> add_combinations(col.region, col.product, by = col.region)),
            "crossed and held fixed")
check_error("add_combinations needs the columns whose combinations to make",
            lambda: add_combinations(), "add_combinations(col.region")

print("\na pipeline printed in a notebook is a table, not console text")

rendered = (sales >> keep(col.region == "West") >> take(2))._repr_html_()
check("a pipeline offers HTML to anything that asks for it",
      "<table" in rendered, True)
check("and the table holds the answer", "West" in rendered, True)
# pandas' row numbers are its bookkeeping rather than anything the table says,
# and R's side of the same example does not show them.
check("without the row numbers", "<th>0</th>" not in rendered, True)
check("repr is still console text, because a prompt is not a document",
      "<table" in repr(sales >> take(1)), False)

print("\nthe grammar still owns every refusal")

check_error("an unknown column is caught by the grammar, not the verbs",
            lambda: collect(sales >> keep(col.reveune > 1)), "Did you mean `revenue`?")
check_error("a column made in a step is not there yet for that step",
            lambda: collect(sales >> add(margin = col.revenue - col.cost, doubled = col.margin * 2)),
            "is made by this same `add`")

print("\nthe verbs refuse what they cannot write")

# **A column position says what it was handed, rather than printing it.** The
# case that forced this was a whole table: `repr` of a DataFrame is the frame,
# so the message arrived with rows and columns inside it and the reader had to
# find the sentence around them. Every verb taking columns could produce it.
check_error("pick takes columns, not expressions",
            lambda: sales >> pick(col.revenue + col.cost), "is a computed value")
check_error("and the repair for one is named",
            lambda: sales >> pick(col.revenue + col.cost), "Make it a column first with `add`")
check_error("a whole table is named rather than printed",
            lambda: sales >> pick(products), "this is a whole table")
check_error("and the frame is not in the message",
            lambda: sales >> pick(products), "col.name")
check_error("columns come one at a time, not in a list",
            lambda: collect(sales >> pick([col.region, col.cost])), "the columns go in one after another and not in a list: `pick(col.region, col.cost)`")
check_error("and anything else is named with its kind",
            lambda: sales >> sort(3.14), "is float, not a column name")
check_error("a name after all_but is told both ways",
            lambda: collect(sales >> pick(god.all_but(col.cost), col.region)),
            "pick(all_but(col.cost, col.region))")
# 2026-12-06: these showed Python's name for the object,
# `<god.verbs._AllBut object at 0x...>`, where the reader wrote `all_but`.
check("all_but where one column goes is shown as the reader wrote it",
      _message_of(lambda: sales >> sort(all_but(col.revenue))), "`sort` names a column, and `all_but(col.revenue)` is not a column name")
check_error("and in drop_duplicates it is told the step that chooses",
            lambda: collect(sales >> god.drop_duplicates(all_but(col.revenue))),
            "choose them first: `pick(all_but(col.revenue)) >> drop_duplicates()`")
check("and where is shown as the reader wrote it",
      repr(where(starts_with(name, "q"), value * 10)), 'where(starts_with(name, "q"), value * 10)')
# 2026-12-06: a pipeline where a column goes was run, to print its rows into
# the message, and a bare verb was shown as `god verb: take` of kind _Verb.
check("a pipeline where a column goes is named, not run",
      _message_of(lambda: sales >> sort(sales >> take(1))),
      "`sort` names a column, and this is a pipeline, which makes a whole table. A column is written `col.region`")
check_error("and a bare verb is named as a step",
            lambda: sales >> sort(take(1)), "this is the verb `take`, a step of a pipeline")
check_error("take wants a whole number", lambda: sales >> take(2.5), "take(10)")
check_error("a verb needs a table", lambda: 3 >> take(1), "works on a table")
# pandas and polars group a table before they ask about the groups. A sentence names them in the step.
check_error("a table in groups is told where the groups go",
            lambda: sales.groupby(["region", "product"]) >> summarize(n = row_count()),
            "`summarize` works on a table, and this is a table in groups. The groups go in the step that works on them, "
            "as `by`: `sales >> summarize(n = row_count(), by = [col.region, col.product])`")
check_error("and one group is not in a list", lambda: sales.groupby("region") >> take(1), "by = col.region)`")
check_error("a column where a table goes is named", lambda: sales >> join(col.region),
            "`join` needs another table, and this is `col.region`")
# 2026-12-05: columns named in drop_duplicates were Python's own TypeError.
# They are written into the sentence, and the grammar says which sentence
# asks for what.
check("columns named in drop_duplicates are written into the sentence",
      god.drop_duplicates(col.region, col.product)._write(), "drop_duplicates [region, product]")
check("and with none, the sentence is as it was", god.drop_duplicates()._write(), "drop_duplicates")
check_error("and the grammar refuses them in its own words, naming both sentences",
            lambda: collect(sales >> god.drop_duplicates(col.region)),
            "`>> sort(col.when) >> take(1, by = col.region)`. For those values alone, once each: `>> pick(col.region) >> drop_duplicates()`")
# 2026-12-06: a list of them in a column's place was written as its columns,
# where `pick` and `sort` refuse a list and R refuses `c(region, product)`:
# the two bindings wrote different sentences for one pipeline.
check_error("a list where the columns go is told the same as the columns are",
            lambda: collect(sales >> god.drop_duplicates([col.region, col.product])),
            "`>> sort(col.when) >> take(1, by = [col.region, col.product])`. For those values alone, once each: `>> pick(col.region, col.product) >> drop_duplicates()`")
check("and its message offers no sentence the grammar refuses",
      "drop_duplicates(col" in _message_of(lambda: collect(sales >> god.drop_duplicates([col.region, col.product]))), False)
# 2026-12-06: pandas' `subset=` was Python's own TypeError.
check("pandas' subset= is written as the same columns",
      god.drop_duplicates(subset=[col.region, col.product])._write(), "drop_duplicates [region, product]")
check_error("so the grammar's own refusal speaks for it too",
            lambda: collect(sales >> god.drop_duplicates(subset=[col.region])),
            "`>> pick(col.region) >> drop_duplicates()`")
# 2026-12-06: pandas' own list of names, an `Index`, was refused as a column
# of a table's values.
check("and pandas' own list of names is read as names, in its order",
      [god.drop_duplicates(subset=pd.Index(["product", "region"]))._write(),
       god.drop_duplicates(subset=sales.columns[:2])._write()],
      ["drop_duplicates [product, region]", "drop_duplicates [region, product]"])
check_error("and a column of values as subset= is told to name the column",
            lambda: god.drop_duplicates(subset=sales.region), "Name the column alone: `god.col.region`")
check_error("and pandas' keep= with no columns is told that it makes no difference",
            lambda: collect(sales >> god.drop_duplicates(keep="first")),
            "the rows of each set are the same in every column, so it makes no difference which of them stays: `>> drop_duplicates()`")
check_error("and a keep= that pandas has not is refused",
            lambda: god.drop_duplicates(keep="best"),
            '`drop_duplicates(keep=)` is pandas\' word, which takes "first", "last" or False, and this is the text "best"')
check_error("as is ignore_index=", lambda: god.drop_duplicates(ignore_index=True),
            "`drop_duplicates` takes no argument called `ignore_index`")
# 2026-12-06: with columns named, `keep="first"` asks for one whole row of
# each group, and was told `drop_duplicates()`, a different table. The
# grammar's refusal of the columns, which names the sentence that answers,
# speaks instead.
check_error("keep= beside columns lets the grammar's refusal name the sentence that answers",
            lambda: collect(sales >> god.drop_duplicates(subset=[col.region], keep="first")),
            "To keep the first whole row for each `col.region`, by the column that holds the order: `>> sort(col.when) >> take(1, by = col.region)`")
check_error("and keep='last' beside a column given one at a time is told the other end",
            lambda: collect(sales >> god.drop_duplicates(col.region, keep="last")),
            "To keep the last whole row for each `col.region`, by the column that holds the order: `>> sort(col.when) >> take_last(1, by = col.region)`")
check("and no argument beside columns is told the plain verb",
      "`drop_duplicates()`" in _message_of(lambda: god.drop_duplicates(subset=[col.region], ignore_index=True)),
      False)
# keep=False drops every copy, which is a count of each and a question about it.
check_error("keep=False is told to count the rows of each, and keep the ones that stand alone",
            lambda: collect(sales >> god.drop_duplicates(subset=[col.region], keep=False)),
            "`>> add(rows = row_count(), by = col.region) >> keep(col.rows == 1)`")
check_error("and with no columns it counts by all of them",
            lambda: collect(sales[["region", "product"]] >> god.drop_duplicates(keep=False)),
            "`>> add(rows = row_count(), by = [col.region, col.product]) >> keep(col.rows == 1)`")
check_error("a text value holding a double quote is refused, with the way round",
            lambda: keep(col.note == 'say "hi"'),
            "a text value cannot hold a double quote, because the grammar ends a text value at the first "
            "one and has no escape. Replace the double quote in Python before the pipeline")
check_error("an expression is not a yes or no",
            lambda: bool(col.revenue == 100), "not a yes or no")
# 2026-12-05: Python's `... if ... else ...` was told only `&`, `|` and `~`,
# which never reach a choice made on each row. It is told `when`, with the
# reader's own condition and the two values it chose between.
check_error("Python's if ... else is told when, with the reader's condition and values",
            lambda: add(s="large" if col.revenue > 150 else "small"),
            "this is a column expression, and Python asked it for one yes or no, where a column has a "
            "yes or no on every row. The grammar's word for a choice on each row is `when`: "
            '`when(col.revenue > 150, "large", otherwise="small")`')
check_error("a test turned round with not is turned round with ~",
            lambda: add(s="large" if not col.revenue > 150 else "small"),
            '`when(~(col.revenue > 150), "large", otherwise="small")`')
check_error("and with no line to read, by the order of its values",
            lambda: _unread(lambda: add(s="large" if not col.revenue > 150 else "small")),
            '`when(col.revenue > 150, "small", otherwise="large")`')
check_error("a condition spelled back as Python writes it",
            lambda: add(s=1 if col.region == "West" else 0),
            "`when(col.region == \"West\", 1, otherwise=0)`")
check_error("a condition with a word of god's in it is the reader's own",
            lambda: add(s="a" if rank(col.revenue, desc=True) > 1 else "b"), '`when(rank(col.revenue, desc=True) > 1, "a", otherwise="b")`')
check_error("a condition it cannot spell back stands as dots",
            lambda: _unread(lambda: add(s="a" if rank(col.revenue, desc=True) > 1 else "b")),
            '`when(..., "a", otherwise="b")`, with the condition where the dots are')
# 2026-12-06: the condition is spelled as an f-string's pieces are, so `&`,
# `|`, `~` and arithmetic are read too.
check_error("and a condition joined with & is spelled back with its parentheses",
            lambda: add(s="a" if (col.revenue > 1) & (col.cost < 2) else "b"),
            '`when((col.revenue > 1) & (col.cost < 2), "a", otherwise="b")`')
check_error("values that are columns stand in the line",
            lambda: add(s=col.region if col.revenue > 150 else col.product), "`when(col.revenue > 150, col.region, otherwise=col.product)`")
check_error("and with no line to read, as dots",
            lambda: _unread(lambda: add(s=col.region if col.revenue > 150 else col.product)),
            '`when(col.revenue > 150, "...", otherwise="...")`, with the value for yes and the value '
            "for no where the dots are. Combine conditions with `&`, `|` and `~`")


# 2026-12-06: the values were read from the three steps after each, which ran
# past the end of the code where the choice ended it. A `return` of one, on
# every Python but 3.11, and an assignment ending a script or a notebook's
# statement, on 3.12 and 3.13, were told dots for values written out; and
# three equal steps named the values of an `if` whose branches went on to
# differ.
def _returned():
    return "large" if col.revenue > 150 else "small"


def _branches_that_differ():
    if col.revenue > 150:
        size = "large"
        a = 1
        b = 2
        c = 3
    else:
        size = "small"
        a = 1
        b = 2
        c = 4
    return size, a, b, c


def _loop_that_returns():
    while col.revenue > 150:
        return 1


check_error("a choice returned is read for its values",
            _returned, '`when(col.revenue > 150, "large", otherwise="small")`')
check_error("and one that ends the code, as a notebook's every statement does",
            lambda: exec(compile('size = "large" if col.revenue > 150 else "small"', "<cell>", "exec"),
                         {"col": col}),
            '`when(col.revenue > 150, "large", otherwise="small")`')
check_error("an if whose branches go on to differ keeps its values as dots",
            _branches_that_differ, '`when(col.revenue > 150, "...", otherwise="...")`')
check_error("and the None Python returns for the reader is not a value they wrote",
            _loop_that_returns, '`when(col.revenue > 150, "...", otherwise="...")`')
# 2026-12-06: a value was shown wherever both branches went on alike, so
# `"large" + unit`, `2 * rate`, `"large".upper()` and an `if` assigning
# `1 + k` were each shown as the value alone, and `when` pasted answered the
# value without the rest. A value is shown only where it is all of its branch.
_unit, _rate, _k = " units", 10, 5


def _plus_each():
    if col.revenue > 150:
        bonus = 1 + _k
    else:
        bonus = 2 + _k
    return bonus


check("a value with more done to it in its branch stands with it",
      [_message_of(thunk).partition("`when(")[2].rpartition(")`")[0] for thunk in (
          lambda: add(size="large" + _unit if col.revenue > 150 else "small" + _unit),
          lambda: add(bonus=2 * _rate if col.revenue > 150 else 1 * _rate),
          lambda: add(size="large".upper() if col.revenue > 150 else "small".upper()),
          _plus_each)],
      ['col.revenue > 150, "large" + _unit, otherwise="small" + _unit', "col.revenue > 150, 2 * _rate, otherwise=1 * _rate",
       'col.revenue > 150, "large".upper(), otherwise="small".upper()', "col.revenue > 150, 1 + _k, otherwise=2 + _k"])
check("and with no line to read, as dots, on every Python",
      [_message_of(lambda: _unread(thunk)).partition("`when(")[2].partition(")`")[0] for thunk in (
          lambda: add(size="large" + _unit if col.revenue > 150 else "small" + _unit),
          lambda: add(bonus=2 * _rate if col.revenue > 150 else 1 * _rate),
          lambda: add(size="large".upper() if col.revenue > 150 else "small".upper()),
          _plus_each)],
      ['col.revenue > 150, "...", otherwise="..."'] * 4)


def _enclosed():
    return ("large" if col.revenue > 150 else "small") + _unit


def _stored():
    held = {}
    if col.revenue > 150:
        held["size"] = "large"
    else:
        held["size"] = "small"


check_error("a choice with more done to it is put right where it stands", _enclosed,
            '`(when(col.revenue > 150, "large", otherwise="small")) + _unit`')
check("while one handed whole to what holds the choice keeps its values",
      [_message_of(lambda: _unread(thunk)).partition("`when(")[2].partition(")`")[0] for thunk in (
          lambda: add(n=1, size="large" if col.revenue > 150 else "small"),
          lambda: print("large" if col.revenue > 150 else "small"),
          _enclosed, _stored)],
      ['col.revenue > 150, "large", otherwise="small"'] * 2
      # Python 3.10 writes `("large" if ...) + unit` step for step as it
      # writes `"large" + unit if ...`, and places steps by line alone, so
      # there the two cannot be told apart and the values stand as dots.
      + ['col.revenue > 150, ' + ('"large", otherwise="small"' if sys.version_info >= (3, 11) else '"...", otherwise="..."')]
      + ['col.revenue > 150, "large", otherwise="small"'])
# 2026-12-06: a function in the condition asks the column for its yes or no
# itself, so the condition read from it was one piece of the reader's, from
# `any([...])`, or its opposite, from `operator.not_`.
import operator as _operator  # noqa: E402


def _any_of():
    return "a" if any([col.revenue > 1, col.cost > 2]) else "b"


def _not_of():
    return "a" if _operator.not_(col.revenue > 1) else "b"


def _any_of_each():
    return "a" if any(c > 1 for c in (col.revenue, col.cost)) else "b"


check("a condition that a function asked is put in the grammar's own signs",
      [_message_of(thunk).partition("`when(")[2] for thunk in (_any_of, _not_of)],
      ['(col.revenue > 1) | (col.cost > 2), "a", otherwise="b")`', '~(col.revenue > 1), "a", otherwise="b")`'])
check("and with no line to read it stands as dots, with &, | and ~ named",
      [_message_of(lambda: _unread(thunk)).partition("`when(")[2] for thunk in (_any_of, _not_of)],
      ['..., "a", otherwise="b")`, with the condition where the dots are. Combine conditions with `&`, `|` '
       "and `~`, and hand the whole expression to a verb"] * 2)
check("and so does one asked of each value of a generator, on every Python",
      _message_of(_any_of_each).partition("`when(")[2].partition(",")[0], "...")


def _if_statement():
    if col.revenue > 150:
        print("large")


def _message(thunk):
    try:
        thunk()
    except GodError as refusal:
        return str(refusal)
    return ""


check_error("an if statement is told when, and the &, | and ~ it was told before",
            _if_statement,
            "and Python asked it for one yes or no, where a column has a yes or no on every row. The "
            "grammar's word for a choice on each row is `when`")


# 2026-12-06: a loop and an assert ask a column for one yes or no with the
# step an `if` uses, and were told about an `if` they did not write; an `if`
# statement whose two values were read was told about `if ... else`.
def _loop_asks():
    while col.revenue > 150:
        pass


def _assert_asks():
    assert col.revenue > 150


def _if_with_values():
    if col.revenue > 150:
        size = "large"
    else:
        size = "small"
    return size


_asking = [_loop_asks, _if_with_values] + ([_assert_asks] if __debug__ else [])
check("a while, an assert and an if statement are each told that Python asked for one yes or no",
      ["Python asked it for one yes or no" in _message(thunk) for thunk in _asking], [True] * len(_asking))
check("and none of them is told about a statement by name",
      [any(said in _message(thunk) for said in ("Python's `if", "`while`", "`assert`")) for thunk in _asking],
      [False] * len(_asking))
check_error("and with no line to read, the &, | and ~ too",
            lambda: _unread(_if_statement), "Combine conditions with `&`, `|` and `~`, and hand the whole expression to a verb")
check_error("Python's and is told the reader's own question with &",
            lambda: keep(col.revenue > 1 and col.cost < 2),
            "Python's `and` asks for one yes or no, and a column has one on every row. `&` asks each row, with each question in parentheses: `(col.revenue > 1) & (col.cost < 2)`")
check_error("and with no line to read, &, | and ~ alone",
            lambda: _unread(lambda: keep(col.revenue > 1 and col.cost < 2)),
            "this is a column expression, not a yes or no. Combine conditions with `&`")
check("and its message says nothing of when",
      "`when`" in _message(lambda: keep(col.revenue > 1 and col.cost < 2)), False)
_told = _message(lambda: add(s="large" if col.revenue > 150 else "small"))
_example = _told[_told.index("`when(") + 1:_told.rindex("`")]
check("the example it gives is accepted, and runs",
      list(collect(sales >> add(s=eval(_example, vars(god))) >> god.sort(col.revenue))["s"])[-1], "large")
check("a notebook's probe is not a column",
      hasattr(col, "_ipython_canary_method_should_not_exist_"), False)

print("\nwhich engine answers")

# The order is the contract, and it is the same in R: GOD_CLI, then a source
# tree's own build, then the bundled copy, then the working directory's tree,
# then the PATH. The second check is the one with a history: a bundled copy
# left behind by a wheel build used to outrank everything, so a harness could
# spend a day testing last week's engine.
import os as _os  # noqa: E402
import tempfile as _tempfile  # noqa: E402
from god.run import _EXE as _exe, _binary as _resolve  # noqa: E402

with _tempfile.NamedTemporaryFile(delete=False) as _f:
    _named_engine = _f.name
_old_god_cli = _os.environ.pop("GOD_CLI", None)
_os.environ["GOD_CLI"] = _named_engine
check("an explicit GOD_CLI outranks everything", _resolve(), _named_engine)
_os.environ.pop("GOD_CLI", None)
check("a source tree's build outranks a bundled copy",
      _resolve().endswith(_os.path.join("target", "release", _exe)), True)
if _old_god_cli is not None:
    _os.environ["GOD_CLI"] = _old_god_cli
_os.unlink(_named_engine)

print("\nwhat gog reads of god, by name")

# **gog draws from a pipeline and reads a column by these names**, so that the two work
# in one sentence whichever was imported first. A name that moved here would break a plot
# there and nothing in this suite, so each is held to what it is. That the two draw
# together is tested on gog's side.
_shop = pd.DataFrame({"region": ["West", "East"], "revenue": [100, 120]})
check("the module and its column", (god.__name__, type(god.col).__name__, type(god.col.x) is god.Expr), ("god", "_Columns", True))
check("a column says its name", god.col["unit cost"]._column, "unit cost")
check("and a calculation has none", (god.col.a + 1)._column, None)
check("median is known by its module and its name",
      (god.median.__module__.partition(".")[0], god.median.__name__), ("god", "median"))
from god.connection import _Connected as _connected_kind  # noqa: E402

_plan = _shop >> god.take(1)
check("a pipeline, and a table in a connection, are of one kind",
      (type(_plan).__name__, issubclass(_connected_kind, type(_plan))), ("Pipeline", True))
check("a pipeline says the table it began with, and collects",
      (type(_plan.source), len(god.collect(_plan)), issubclass(god.GodError, Exception)), (str, 1, True))


def _of_module(module, **has):
    return type("Plot", (), {"__module__": module, **has})()


_takes = {"__rrshift__": lambda self, table: ("drawn from", type(table).__name__)}
check("a plot of gog's is handed the pipeline", _plan >> _of_module("gog.atoms", **_takes), ("drawn from", "Pipeline"))
check_error("a gog that takes no table is told god's words", lambda: _plan >> _of_module("gog.atoms"), "has to be a god verb, and this is Plot")
check_error("and so is another module's plot", lambda: _plan >> _of_module("gogh.atoms", **_takes), "has to be a god verb, and this is Plot")
check_error("and a number", lambda: _plan >> 5, "has to be a god verb, and this is int")

print("\nthe two bindings agree with the engine about every word")

# **Run here rather than left to whoever remembers.** The R suite runs the book
# guards for the same reason: a check nobody runs is a check that does not exist,
# and this one covers a defect that shipped for a day and was found by a person
# reading the manual.
import subprocess  # noqa: E402

_guard = subprocess.run(
    [sys.executable, str(Path(__file__).resolve().parents[3] / "parity" / "vocabulary.py")],
    capture_output=True, text=True,
)
if _guard.returncode == 0:
    passed += 1
    print("  ok    the vocabulary guard agrees")
else:
    failed += 1
    print("  FAIL  the vocabulary guard disagrees\n" + _guard.stdout.rstrip())

# The grid puts every function in every seat and runs what each printer writes,
# which takes a minute and is run by hand. That it knows every function takes no
# time, and a new one left out of it would be tested in no seat but the one its
# author thought of.
_grid = subprocess.run(
    [sys.executable, str(Path(__file__).resolve().parents[3] / "parity" / "grid.py"), "--words"],
    capture_output=True, text=True,
)
if _grid.returncode == 0:
    passed += 1
    print("  ok    every function is in the grid of seats")
else:
    failed += 1
    print("  FAIL  a function is in no seat of the grid\n" + (_grid.stdout + _grid.stderr).rstrip()[-2000:])

# **And Julia has every word, with every argument by the same name.** The corpus in
# Julia is `parity/julia.py` with no `--words`, half a minute, and run by hand. Without
# Julia nothing was asked, and a skip is not a pass.
_julia_words = subprocess.run(
    [sys.executable, str(Path(__file__).resolve().parents[3] / "parity" / "julia.py"), "--words"],
    capture_output=True, text=True,
)
if _julia_words.returncode == 0 and _julia_words.stdout.startswith("SKIPPED"):
    print("  note  " + _julia_words.stdout.strip())
elif _julia_words.returncode == 0:
    passed += 1
    print("  ok    Julia has every word and every argument, and reads the book's tables alike")
else:
    failed += 1
    print("  FAIL  Julia lacks a word or an argument, or reads a table as something else\n" + (_julia_words.stdout + _julia_words.stderr).rstrip()[-2000:])

# **Every word, in every seat, is one text in R, in Python and in Julia** (2026-12-22),
# apart from the column and what the languages force. The book's tabs are
# held to that further down, and they are one use of a word each.
_parity = Path(__file__).resolve().parents[3] / "parity"
_same_words = subprocess.run([sys.executable, str(_parity / "same.py")], capture_output=True, text=True)
check("every word of the grammar is spelled alike in R, in Python and in Julia",
      (_same_words.stdout + _same_words.stderr).strip()[-2000:] if _same_words.returncode else 0, 0)
_same_probe = subprocess.run(
    [sys.executable, "-c", f"""
import sys; sys.path.insert(0, {str(_parity)!r})
import same, spelled
spelled.shutil.rmtree(spelled.SCRATCH, ignore_errors=True)
for lines in [("sales |> keep(!is_missing(`a b`))", 'sales >> keep(~is_missing(col["a b"]))', 'sales |> keep(!is_missing(col["a b"]))'),
              ("sales |> keep(is.na(cost))", "sales >> keep(is_missing(col.cost))", "sales |> keep(is_missing(col.cost))"),
              ("sales |> take(2, by = region)", "sales >> take(2, col.region)", "sales |> take(2, by = col.region)"),
              ("! R cannot", "sales >> take(2)", "sales |> take(2)"),
              ("sales |> take(2)", "sales >> take(2)", "sales |> first(2)"),
              ("sales |> take(2)", "sales >> take(2)", "! Julia cannot")]:
    print(len(same.compared([("a sentence", dict(zip(same.READ, lines)))], {{}})[0]), end=" ")
"""], capture_output=True, text=True)
check("and that comparison fails on a word, an argument and a language that cannot",
      _same_probe.stdout.split() or _same_probe.stderr[-800:], ["0", "1", "1", "1", "1", "1"])

# The corpus on both engines, for the same reason and with one difference: this
# one needs pyspark and a JVM, so where they are missing it says so rather than
# failing. **A skip is not a pass**, and it prints as neither, because the whole
# defect it covers is the kind that looks like success.
try:
    import pyspark  # noqa: F401

    _has_spark = True
except ImportError:
    _has_spark = False

if _has_spark:
    _spark = subprocess.run(
        [sys.executable, str(Path(__file__).resolve().parents[3] / "parity" / "spark.py")],
        capture_output=True, text=True,
    )
    if _spark.returncode == 0:
        passed += 1
        print("  ok    the corpus returns the same tables on DuckDB and on Spark")
    else:
        failed += 1
        print("  FAIL  the two engines disagree\n" + _spark.stdout.rstrip()[-2000:])
else:
    print("  note: pyspark is not installed here, so the Spark dialect is unchecked.")
    print("        Two of its five differences from DuckDB do not raise anything,")
    print("        so this is worth installing: pip install pyspark")

# **A warehouse is a different engine behind the same dialect name**, and the
# book tells a reader the same sentence runs there unchanged. Local pyspark
# cannot answer that. This runs where credentials are in the environment and
# says it was skipped where they are not, because most machines will never have
# them and a missing warehouse is not a failing one.
#
# **The harness is started either way**, since 2026-12-23. It was run only with
# credentials, so an import that broke on 2026-10-01 was found by the next person
# to have some, twelve weeks later.
_warehouse = subprocess.run(
    [sys.executable, str(Path(__file__).resolve().parents[3] / "parity" / "warehouse.py")],
    capture_output=True, text=True,
)
if _warehouse.returncode != 0:
    failed += 1
    print("  FAIL  the warehouse disagrees, or its check does not start\n"
          + (_warehouse.stdout + _warehouse.stderr).rstrip()[-2000:])
elif " agreed, " in _warehouse.stdout:
    passed += 1
    print("  ok    the corpus returns the same tables on DuckDB and on a warehouse")
else:
    passed += 1
    print("  ok    the check against a warehouse starts, and had none to ask")

# **A tenth of the corpus on an attached PostgreSQL**, in both languages, where one is
# installed. The whole of it is a minute, and a tenth proves the check still runs.
# Two more tenths go beside it: SQLite, which needs no server, and the tables a session
# can hold that are not pandas and not a data frame.
_beside = {
    what: subprocess.Popen(
        [sys.executable, str(Path(__file__).resolve().parents[3] / "parity" / script), *said, "--part", "1/10"],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    )
    for what, script, *said in (("a SQLite file", "attached.py", "--sqlite"),
                                ("polars, Arrow, data.table and tibble", "tables.py"))
}
_attached = subprocess.run(
    [sys.executable, str(Path(__file__).resolve().parents[3] / "parity" / "attached.py"), "--part", "1/10"],
    capture_output=True, text=True,
)
if _attached.returncode != 0:
    failed += 1
    print("  FAIL  an attached PostgreSQL disagrees, or its check does not start\n"
          + (_attached.stdout + _attached.stderr).rstrip()[-2000:])
elif " agreed, " in _attached.stdout:
    passed += 1
    print("  ok    a tenth of the corpus returns the same tables from an attached PostgreSQL")
else:
    print("  note: " + _attached.stdout.strip())
for _what, _asked in _beside.items():
    _said, _wrong = _asked.communicate()
    if _asked.returncode != 0:
        failed += 1
        print(f"  FAIL  {_what}: an answer differs, or the check does not start\n" + (_said + _wrong).rstrip()[-2000:])
        continue
    passed += 1
    print(f"  ok    a tenth of the corpus returns the same tables from {_what}")
    for _line in _said.splitlines():
        if "A skip is not a pass" in _line:
            print("  note: " + _line)

# The printing backends, run rather than read. **Nothing else executes them**,
# which is why a rendering can read perfectly and mean something else: a bare
# string is a column name to polars, so `then("big")` is not the word "big".
# Each target skips cleanly when its library is missing and the guard says so.
if pd.__version__ < "3":
    print("  skip: the printed code run (its pandas is written for pandas 3). A skip is not a pass")
else:
    _printed = subprocess.run(
        [sys.executable, str(Path(__file__).resolve().parents[3] / "parity" / "printed.py")],
        capture_output=True, text=True,
    )
    if _printed.returncode == 0:
        passed += 1
        print("  ok    the printed code returns what the sentence meant")
    else:
        failed += 1
        print("  FAIL  a printing backend renders something else\n"
              + _printed.stdout.rstrip()[-2000:])

# The Python half of every documented refusal. The R suite forces the
# `error: true` chunks; the try/except twins beside them were proved by
# nothing until this guard, and a binding can drift visibly on a page while
# parity stays green — `show_as` did exactly that for a day.
#
# **With the network unplugged, because this is the guard that once needed
# one.** It ran the book's setup from the repository root, where `god_table`
# finds no `data/` and fetches the published copy, so it failed with no
# connection, graded the site rather than the tree with one, and never returned
# on a connection that never answered. Every proxy variable points at a port
# nobody answers, so a fetch fails at once instead.
_offline = {k: v for k, v in os.environ.items() if k.lower() != "no_proxy"}
_offline.update(dict.fromkeys(
    ("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY"), "http://127.0.0.1:9"))
_refusals = subprocess.run(
    [sys.executable, str(Path(__file__).resolve().parents[3] / "book" / "check_refusals.py")],
    capture_output=True, text=True, env=_offline,
)
if _refusals.returncode == 0:
    passed += 1
    print("  ok    every Python refusal in the book still refuses, with no network")
else:
    failed += 1
    print("  FAIL  a Python refusal in the book stopped refusing\n"
          + _refusals.stdout.rstrip()[-2000:])


# **A table that could not be read is not a refusal.** The guard counted every
# exception a refusal chunk raised as the refusal, so a page whose table did not
# exist passed, while the page itself would have shown a traceback. It is handed
# two pages built for it, offline: one whose refusal is the grammar's, which
# must pass, and one whose table exists nowhere, which must not.
def _refusal_page(body: str) -> int:
    with _tempfile.TemporaryDirectory() as _dir:
        _book = pathlib.Path(_dir)
        (_book / "_setup.qmd").write_text(
            "```{python}\n"
            f"import sys; sys.path.insert(0, {str(Path(__file__).resolve().parents[1])!r})\n"
            "import pandas as pd\n"
            "from god import *\n"
            "```\n")
        (_book / "page.qmd").write_text(
            "```{python}\n#| classes: refusal\ntry:\n"
            + "".join(f"    {line}\n" for line in body.splitlines())
            + "except GodError as refusal:\n    print(refusal)\n```\n")
        return subprocess.run(
            [sys.executable,
             str(Path(__file__).resolve().parents[3] / "book" / "check_refusals.py"),
             str(_book)],
            capture_output=True, text=True, env=_offline,
        ).returncode


check("the refusal guard passes a page whose refusal is the grammar's",
      _refusal_page('collect(pd.DataFrame({"x": [1]}) >> keep(col.x > "a"))'), 0)
check("and fails a page whose table could not be read",
      _refusal_page('gone = god_table("no-such-table")\ncollect(gone >> take(1))'), 1)

# **The R, Python and Julia tabs are one sentence, word for word** (2026-12-22).
# Both tabs were there and both gave the same rows while R asked `grepl` and
# Python asked a method, so a check of the rows could not see it.
_same_guard = [sys.executable, str(Path(__file__).resolve().parents[3] / "book" / "check_same.py")]
_same = subprocess.run(_same_guard, capture_output=True, text=True)
check("the tabs of every example in the book are one sentence", _same.stdout.strip()[-2000:] if _same.returncode else 0, 0)


def _tabs_page(r, python, julia=None):
    """What the guard returns for a book of one page with these tabs."""
    with tempfile.TemporaryDirectory() as _book:
        Path(_book, "page.qmd").write_text("::: {.panel-tabset}\n\n" + "".join(
            f"### {_name}\n\n```{{{_name.lower()}}}\n{_code}\n```\n\n"
            for _name, _code in (("R", r), ("Python", python), ("Julia", julia)) if _code) + ":::\n")
        return subprocess.run([*_same_guard, _book], capture_output=True, text=True).returncode


check("and that guard passes what the two languages force",
      _tabs_page('top <- collect(sales |>\n  keep(!(`unit cost` > 1 & ok == TRUE)) |>  # note\n  sort(a, desc = c(a, b)))',
                 'top = collect(sales\n  >> keep(~((col["unit cost"] > 1) & (col.ok == True)))\n  >> sort(col.a, desc = [col.a, col.b]))'), 0)
check("and what Julia forces",
      _tabs_page('top <- collect(sales |>\n  keep(!(`unit cost` > 1 & ok == TRUE)) |>\n  add(`a b` = NA, m = x^2) |>\n  widen(q, v, missing = 0))',
                 'top = collect(sales\n  >> keep(~((col["unit cost"] > 1) & (col.ok == True)))\n  >> add(**{"a b": None}, m = col.x ** 2)\n  >> widen(col.q, col.v, missing = 0))',
                 'top = collect(sales |>\n  keep(!((col."unit cost" > 1) & (col.ok == true))) |>\n  add(var"a b" = missing, m = col.x^2) |>\n  widen(col.q, col.v, missing = 0))'), 0)
check("and fails a Julia tab that says it another way, or says less",
      [_tabs_page('sales |> keep(is_missing(cost))', 'sales >> keep(is_missing(col.cost))', 'sales |> keep(ismissing(col.cost))'),
       _tabs_page('sales |> keep(a > 1) |> take(2)', 'sales >> keep(col.a > 1) >> take(2)', 'sales |> keep(col.a > 1)')], [1, 1])
check("and fails a call around the sentence that only one of them writes",
      [_tabs_page('sales |> take(2) |> collect()', 'collect(sales >> take(2))'),
       _tabs_page('cat(format(sales |> take(2)))', 'print((sales >> take(2)).written())')], [1, 1])
check("and fails a word spelled two ways, a missing step and another order",
      [_tabs_page('sales |> keep(is.na(cost))', 'sales >> keep(is_missing(col.cost))'),
       _tabs_page('sales |> keep(a > 1) |> take(2)', 'sales >> keep(col.a > 1)'),
       _tabs_page('sales |> add(m = log(10, a))', 'sales >> add(m = log(col.a, 10))')], [1, 1, 1])

print("\nwhat the package exports")

check("the six verbs are exported",
      [v for v in ["keep", "pick", "add", "summarize", "sort", "take"] if v not in god.__all__], [])
check("so is every function the grammar has",
      [f for f in ["total", "average", "median", "smallest", "largest",
                   "first", "last", "unique_count", "row_count"] if f not in god.__all__], [])
check("and the text form is still there",
      [n for n in ["run", "show_as", "god_sql", "col", "collect"] if n not in god.__all__], [])

print("\nthe guard can fail")
_before = failed
check("a deliberately wrong expectation fails", 1 + 1, 3)
if failed == _before:
    print("  FAIL  the checker cannot fail, so nothing above is evidence")
    failed += 1
else:
    failed = _before
    passed += 1
    print("  ok    (the failure above was deliberate, and the checker caught it)")

print("\na table named in parts, for a catalog")

# **The whole of `main.sales.orders` quoted as one name is a table nobody has.**
# The query parses and then fails looking for something that was never there, so
# this is a mistake that reads correctly and cannot work.
_parts = god.show_as("shop.orders then take 1", "spark", **{"shop.orders": pd.DataFrame({"a": [1]})})
check("each part of the name is quoted on its own", "`shop`.`orders`" in _parts, True)
check("and the whole name is not quoted as one", "`shop.orders`" in _parts, False)

# Spark is the one printing target with a catalog to look a name up in.
_py = god.show_as("shop.orders then take 1", "pyspark", **{"shop.orders": pd.DataFrame({"a": [1]})})
check("pyspark asks the session for it", 'spark.table("shop.orders")' in _py, True)

# **And the other table in a join is one too.** It was written bare, so
# `shop.products` printed as a Python name nothing defined; and the SQL reached
# its columns through `"shop"."products".*`, which DuckDB will not parse.
_shop = {"shop.orders": pd.DataFrame({"product": ["Widget"]}),
         "shop.products": pd.DataFrame({"product": ["Widget"], "maker": ["Acme"]})}
_joined = god.show_as("shop.orders then join shop.products by [product]", "pyspark", **_shop)
check("pyspark asks the session for the other table too",
      'spark.table("shop.products")' in _joined, True)
_joined_sql = god.show_as("shop.orders then join shop.products by [product]", "sql", **_shop)
check("and the SQL joins it under a name of its own",
      ('"shop"."products" AS partner' in _joined_sql, '"shop"."products".*' in _joined_sql),
      (True, False))

check_error("a dot with nothing after it says so",
            lambda: god.show_as("shop. then take 1", "sql", **{"shop": pd.DataFrame({"a": [1]})}),
            "names a table in parts")


# --- a table in a database ---------------------------------------------------
#
# **A table in the connection starts a sentence as a pandas table does**
# (2026-12-23). The R suite asks the same of it, line for line.
print("\na table in a database")

import duckdb as _duckdb  # noqa: E402

_con = _duckdb.connect()
_con.execute("ATTACH ':memory:' AS far")
_con.execute("CREATE SCHEMA far.shop")
_con.execute("CREATE TABLE far.shop.orders AS SELECT * FROM "
             "(VALUES ('West', 100, 1), ('West', 250, 2), ('East', 400, 1)) t(region, revenue, customer)")
_con.execute("CREATE TABLE far.shop.customers AS SELECT 1 AS id, 'Ada' AS person")
_con.execute("CREATE TABLE far.shop.broken AS SELECT 1e300::DOUBLE AS big, 'a' AS word")
_con.execute("CREATE TABLE clients AS SELECT 'there' AS place, 1 AS customer")
_con.execute("CREATE TABLE only_there AS SELECT 'there' AS place, 1 AS customer, true AS paid")

check_error("a table in parts needs a connection",
            lambda: god.god_table("far.shop.orders"), "no connection is in use. Give god the connection first")
check_error("and so does a sentence that begins with one",
            lambda: god.run("far.shop.orders then take 1"),
            "is the name of a table in a database, and no connection is in use.\n  Give god the connection first: use_engine(connection)")
god.use_engine(_con)
orders = god.god_table("far.shop.orders")
customers = god.god_table("far.shop.customers")

check("printing a table there shows its columns and no rows", repr(orders),
      "far.shop.orders, a table in the connection\ncolumns: region, revenue, customer")
check("and a notebook asks it for nothing else",
      (hasattr(orders, "_repr_html_"), hasattr(orders, "_ipython_display_")), (False, False))
check("a verb on it runs there",
      list(collect(orders >> keep(col.region == "West") >> summarize(total = total(col.revenue)))["total"]), [350])
check("its name in the sentence is its name there",
      (orders >> take(1)).written(), "far.shop.orders\n  then take 1")

# **SQL Server and MySQL call `West` and `west` one value** (2026-12-24), so DuckDB is
# told to compare a text itself. MySQL also gives a text back as bytes and a truth as
# 1 or 0, so DuckDB is told to make those too. No server is here, so the connection
# is said to hold one: the query changes and the answer does not.
# `parity/attached.py`, with `--sql-server` and with `--mysql`, asks real ones.
from god import connection as _connections  # noqa: E402
from god.run import _god_type_named  # noqa: E402

check("no other attached database needs anything of a query", orders.table.needs, [])
_asked = _connections._query_needs
_connections._query_needs = lambda connection: _connections._NEEDS["mssql"]
_loose = god.god_table("far.shop.orders")
_connections._query_needs = lambda connection: _connections._NEEDS["mysql"]
_other_kinds = god.god_table("far.shop.orders")
_connections._query_needs = _asked
_exact = _loose >> keep(col.region == "West") >> summarize(total = total(col.revenue))
check("text in a loose database is read exactly",
      '["region"][1] AS "region") FROM "far"."shop"."orders" WHERE ("region" = \'West\')' in show_as(_exact, "sql"), True)
check("with the same answer", list(collect(_exact)["total"]), [350])
check("a total there is still asked whole", show_as(_loose >> summarize(total = total(col.revenue)), "sql"),
      show_as(orders >> summarize(total = total(col.revenue)), "sql"))
check("a table in MySQL is described the same", (_other_kinds.table.columns, _other_kinds.table.kinds),
      (orders.table.columns, orders.table.kinds))
_sized = _other_kinds >> add(large = col.revenue > 100) >> pick(col.revenue, col.large)
check("a truth from MySQL is made here", 'SELECT * REPLACE (["large"][1] AS "large") FROM' in show_as(_sized, "sql"), True)
check("with the same answer there too", list(collect(_sized)["large"]),
      list(collect(orders >> add(large = col.revenue > 100))["large"]))
check("SQL Server's kinds of text are text",
      [_god_type_named(kind) for kind in ("MSSQL_NVARCHAR(20)", "MSSQL_VARCHAR(9)", "MSSQL_NCHAR(3)")], ["text"] * 3)
_con.execute("""CREATE TABLE far.shop.notes AS SELECT 1 AS id, '{"a": 1}'::JSON AS said, 'West' AS region""")
check("JSON in a table there is text, as it is once it is here",
      list(collect(god.god_table("far.shop.notes") >> pick(where(kind == "text"))).columns), ["said", "region"])

# **A table's own kind of whole number is no part of the answer** (2026-12-24). DuckDB
# works one out in the 8, 16 or 32 bits it is kept in and stops where the result does
# not fit, so the query is asked again in 64. `parity/wide.py` asks the whole corpus.
_con.execute("CREATE TABLE far.shop.stock AS SELECT 50000::INTEGER AS price, 5::UTINYINT AS held, 7::BIGINT AS id, 1.5 AS cost")
_stock = god.god_table("far.shop.stock")
check("a whole number of fewer than 64 bits is described as one", _stock.table.kinds,
      ["narrow-number", "narrow-number", "number", "number"])
_grown = _stock >> add(squared = col.price * col.price, short = col.held - 10, thrice = col.cost * 3)
check("a number that does not fit the column is answered there",
      collect(_grown).iloc[0].tolist(), [50000, 5, 7, 1.5, 2_500_000_000, -5, 4.5])
_kept = collect(_stock >> add(short = col.held - 10))
check("a column the sentence does not use keeps its kind", (str(_kept["price"].dtype), str(_kept["held"].dtype)), ("int32", "int64"))
check("and the query shown is the plain one", "CAST" in show_as(_grown, "sql"), False)
for _kind in ("int8", "uint8", "Int16", "uint32", "UInt64"):
    _here = pd.DataFrame({"held": pd.Series([5, 3], dtype=_kind)})
    check(f"and here, from {_kind}", list(collect(_here >> add(short = col.held - 10))["short"]), [-5, -7])
check("numbers the sentence wrote are answered too",
      list(god.run("t then add [ms] as 1000 * 60 * 60 * 24 * 30", t=pd.DataFrame({"n": [1]}))["ms"]), [2_592_000_000])
check_error("one past 64 bits stops, in DuckDB's words",
            lambda: collect(pd.DataFrame({"n": [2**62]}) >> add(more = col.n * 4)), "Overflow in multiplication of INT64")
_con.execute("BEGIN")
check_error("and inside a transaction the first error is the one told",
            lambda: collect(_grown), "Overflow in")
_con.execute("ROLLBACK")

check("and the sentence runs as the text form",
      list(god.run((orders >> sort(col.revenue) >> take(1)).written())["revenue"]), [100])
check("`join` takes a second table there",
      list(collect(orders >> join(customers, by = col.customer == col.id) >> sort(col.revenue))["person"].fillna("-")),
      ["Ada", "-", "Ada"])
check("and `matching`",
      list(collect(orders >> keep(~matching(customers, by = col.customer == col.id)))["revenue"]), [250])
check("and `add_rows`", len(collect(orders >> god.add_rows(orders))), 6)
check("two openings of one table are one table",
      len(collect(orders >> god.add_rows(god.god_table("far.shop.orders")))), 6)
check("`collect` alone brings the whole table", len(collect(orders)), 3)
check("`show_as` writes it with no steps", str(god.show_as(orders, "god")), "far.shop.orders\n")
check_error("a question only its rows answer says where they are",
            lambda: orders.region, "none of its rows are here")
check_error("and so does one about its shape", lambda: len(orders), "none of its rows are here")
check_error("a column it lacks is refused by name",
            lambda: collect(orders >> keep(col.regin == "West")), "Did you mean `region`?")

check_error("a sentence calls it by its name there",
            lambda: god.run("orders then take 1"), "Write `far.shop.orders` in place of `orders`")
check_error("and so does a table handed over",
            lambda: god.run("o then take 1", o=orders), "Write `far.shop.orders` in place of `o`")

people = pd.DataFrame({"customer": [1], "who": ["Bo"]})
clients = pd.DataFrame({"place": ["here"], "customer": [1]})
check("a table here is answered from here, with a connection in use",
      list(collect(clients >> take(1))["place"]), ["here"])
check("and so is `run` when the table is handed over",
      list(god.run("clients then take 1", clients=clients)["place"]), ["here"])
check("a table only here is found, and runs here", list(god.run("people then take 1")["who"]), ["Bo"])
check("a table only there is found, and runs there",
      list(god.run("only_there then keep where [paid]")["place"]), ["there"])
check_error("a bare name in both places is refused",
            lambda: god.run("clients then take 1"), "is a table here and a table in the connection")
check_error("a table in neither place says what the connection said",
            lambda: god.run("nowhere then take 1"), "no such table here or in the connection, which said: Catalog Error")
check_error("a table here and a table there are never read together",
            lambda: god.run("only_there then join people by [customer]"), "Bring them to the same place first")
check("writing the mixed sentence out reads no rows, so it is allowed",
      "only_there" in god.show_as("only_there then join people by [customer]", "sql"), True)
check_error("the verbs refuse a table here beside a table there",
            lambda: collect(orders >> join(people, by = col.customer)),
            'brought = collect(god_table("far.shop.orders") >> keep(...))')
_con.execute("CREATE TABLE people_there AS FROM people")
check("and one put there joins there",
      list(god.run("only_there then join people_there by [customer]")["who"]), ["Bo"])

_second = _duckdb.connect()
_second.execute("CREATE SCHEMA shop")
_second.execute("CREATE TABLE shop.returns AS SELECT 1 AS customer")
god.use_engine(_second)
returns = god.god_table("shop.returns")
check_error("and tables in two connections",
            lambda: collect(orders >> join(returns, by = col.customer)),
            "in one connection and `shop.returns` in another")
god.use_engine()
check("a table keeps the connection it was opened from", len(collect(orders)), 3)
god.use_engine(_con)

check_error("a table that is not there says what the connection said",
            lambda: god.god_table("far.shop.nowhere"), "could not read `far.shop.nowhere`. It said: Catalog Error")
check_error("a part god cannot write is refused",
            lambda: god.god_table("far.shop.order-lines"), "god cannot write one of the parts")
check_error("a file's name is still not a table's", lambda: god.god_table("sales.csv"), "not a file name")
# **A time with a zone is read and shown in UTC there as it is here**, and the
# connection is given back in the zone it was in (2026-12-23).
_con.execute("SET TimeZone = 'America/Chicago'")
_con.execute("CREATE TABLE far.shop.visits AS SELECT TIMESTAMPTZ '2026-01-03 23:30:15-06' AS at")
_visit = collect(god.god_table("far.shop.visits") >> god.add(h=god.hour(col.at), d=god.day(col.at)))
check("a time with a zone is shown in UTC, and its hour is the one shown",
      [str(_visit["at"][0]), _visit["h"][0], _visit["d"][0]], ["2026-01-04 05:30:15+00:00", 5, 4])
check("and the connection keeps its own zone",
      _con.execute("SELECT current_setting('TimeZone')").fetchone()[0], "America/Chicago")
_con.execute("SELECT 42")
check_error("a result the reader has not fetched yet stops the next question, and says so",
            lambda: collect(orders), "unfinished result")
check("and it is still there to fetch", _con.fetchall(), [(42,)])

# **DuckDB before 2.0 is refused** (2026-12-23), in the words R uses.
from god.run import _check_duckdb  # noqa: E402

for _version in ("2.0.0", "2.1.0.dev3", "10.0.1"):
    check(f"DuckDB {_version} is one god runs on", _check_duckdb(_version), None)
check_error("DuckDB 1.5.5 is told of, with what to run",
            lambda: _check_duckdb("1.5.5"),
            "god needs DuckDB 2.0 or later, and this Python has 1.5.5. Run `pip install --upgrade duckdb`")
check_error("a plain name the connection holds is not read as a file",
            lambda: god.god_table("clients"), 'write its schema in front: god_table("main.clients")')
_con.execute("CREATE SCHEMA apart")
_con.execute("CREATE TABLE apart.parcels AS SELECT 1 AS id")
_con.execute("SET search_path = 'main,apart'")
check_error("where the schema is neither the one in use nor `main`, the word stands for it",
            lambda: god.god_table("parcels"), 'write its schema in front: god_table("schema.parcels")')
_con.execute("RESET search_path")
_con.execute("USE far.shop")
check_error("and the schema in use is the one that is named",
            lambda: god.god_table("orders"), 'write its schema in front: god_table("shop.orders")')
_con.execute("USE memory.main")
clients = pd.DataFrame({"id": [1]})
check_error("a sentence over a name in both places says the same",
            lambda: god.run("clients then take 1"), "For the one in the connection, write its schema in front: `main.clients`")
del clients
check_error("and `text` is for a file",
            lambda: god.god_table("far.shop.orders", text="region"), "Leave `text` out")

# An error that only the running query can meet, in god's words.
_broken = god.god_table("far.shop.broken")
check_error("a query the connection stops says so",
            lambda: collect(_broken >> add(n = god.round_below(col.big))),
            "The connection stopped the query as it ran: Conversion Error")
check_error("and a refusal inside it is god's own",
            lambda: collect(_broken >> add(n = god.to_number(col.word))),
            'illegal: `to_number(col.word)` met the text "a"')

# **A connection god cannot write for is refused as it is given**, and the one
# in use stays.
import sqlite3 as _sqlite3  # noqa: E402

check_error("DuckDB is not Spark", lambda: god.use_engine(_con, dialect="spark"), "Leave `dialect` out")
_lite = _sqlite3.connect(":memory:")
check_error("SQLite is refused, with the way there",
            lambda: god.use_engine(_lite),
            "this connection is to SQLite.\n  DuckDB can attach that database")
_lite.close()
check_error("a table is not a connection", lambda: god.use_engine(people), "takes a database connection")
check_error("nor is a dialect god lacks", lambda: god.use_engine(_con, dialect="mssql"), 'takes "sql" or "spark"')
check("a refused connection leaves the one in use", len(collect(god.god_table("far.shop.orders"))), 3)


# **A Databricks connection answers through a cursor**, and quotes a name in its
# own way. This one keeps what it was asked, and refuses what Spark would.
class _Cursor:
    asked = []

    def execute(self, query):
        self.asked.append(query)
        if '"' in query:
            raise RuntimeError("[PARSE_SYNTAX_ERROR] Syntax error at or near '\"'.\nmore of it")
        if "nowhere" in query:
            raise RuntimeError("[TABLE_OR_VIEW_NOT_FOUND] It cannot be found.\nTry another name.")
        self.description = [("region", "string"), ("units", "bigint"), ("price", "decimal"), ("paid", "boolean")]

    def fetchall(self):
        import decimal
        return [("West", 1, decimal.Decimal("1.50"), True), ("East", None, None, None)]

    def close(self):
        pass


_Bricks = type("Connection", (), {"__module__": "databricks.sql.client", "cursor": lambda self: _Cursor()})
check_error("Databricks needs its dialect named", lambda: god.use_engine(_Bricks()),
            'this connection is to Databricks, so say which SQL to write for it: use_engine(connection, dialect="spark")')
god.use_engine(_Bricks(), dialect="spark")
_bricks = god.god_table("main.sales.orders")
check("a table in Databricks is opened by its name in Spark's quotes",
      _Cursor.asked[0], "SELECT * FROM `main`.`sales`.`orders` WHERE 1 = 0")
check("and its columns arrive with their kinds", _bricks.table.kinds, ["text", "number", "number", "truth"])
_rows = collect(_bricks >> take(2))
check("its rows arrive in the kinds a table here has",
      [str(kind) for kind in _rows.dtypes][1:], ["Int64", "float64", "boolean"])
check("and hold what the cursor gave", (_rows["units"][0], _rows["price"][0]), (1, 1.5))
check_error("a table that is not there is told in Spark's first line",
            lambda: god.god_table("main.sales.nowhere"), "It said: [TABLE_OR_VIEW_NOT_FOUND] It cannot be found.")
god.use_engine()
_con.close()
_second.close()


# --- several sentences at the same moment ------------------------------------
#
# **Two people on one web page are two threads, and god kept one connection for both**
# (2026-12-26). DuckDB refused the second, and once in nine thousand tries a thread was answered
# from the table that the other had just registered. So each thread here has a table of its own under
# one name, and they are made to change places far more often than they do by themselves.
from concurrent.futures import ThreadPoolExecutor as _Pool  # noqa: E402

import duckdb as _duckdb  # noqa: E402


def _by_four(ask):
    """What four threads were told, asking at the same moment: a set, `{True}` where each is right."""
    def told(number):
        try:
            return {ask(number) for _ in range(60)}
        except Exception as e:
            return {str(e).strip().splitlines()[0]}
    usual = sys.getswitchinterval()
    sys.setswitchinterval(1e-6)
    try:
        with _Pool(4) as pool:
            return set().union(*pool.map(told, range(1, 5)))
    finally:
        sys.setswitchinterval(usual)


def _their_own(number):
    sales = pd.DataFrame({"revenue": range(1000 * number, 1000 * number + 50)})
    return int(god.collect(sales >> god.summarize(t=god.total(god.col.revenue)))["t"][0]) == int(sales["revenue"].sum())


check("four threads each get the answer from their own table", _by_four(_their_own), {True})
_theirs = _duckdb.connect()
try:
    _theirs.execute("CREATE SCHEMA shop")
    _theirs.execute("SET TimeZone = 'America/Chicago'")
    for _i in range(1, 5):
        _theirs.execute(f"CREATE TABLE shop.t{_i} AS SELECT {_i} AS who FROM range(100)")
    god.use_engine(_theirs)
    check("and four threads take turns on the one connection that they were given",
          _by_four(lambda i: god.collect(god.god_table(f"shop.t{i}") >> god.summarize(who=god.largest(god.col.who)))["who"][0] == i),
          {True})
    check("which works in its own time zone afterwards",
          _theirs.sql("SELECT current_setting('TimeZone')").fetchall()[0][0], "America/Chicago")
finally:
    god.use_engine(None)
    _theirs.close()


def _apart(code):
    """What a program of its own prints, asking god as it goes."""
    start = f"import sys; sys.path.insert(0, {str(Path(__file__).resolve().parents[1])!r})\nimport os, signal, threading\n" \
            "import pandas as pd\nimport god\nfrom god import col\nt = pd.DataFrame({'few': [1, 2, 3], 'one': [1, 1, 1]})\n" \
            "def rows(): return len(god.collect(t >> god.keep(col.few > 1)))\n"
    said = subprocess.run([sys.executable, "-W", "ignore", "-c", start + code], capture_output=True, text=True, timeout=120)
    return (said.stdout + said.stderr[-600:]).split("\n")[:-1]


# **A process made by a fork holds its parent's DuckDB and none of its threads**, so its first
# sentence never came back, and nor did its end. The clock stops one that hangs.
if hasattr(os, "fork"):
    check("a process made by a fork answers, and ends by itself",
          _apart("print(rows(), flush=True)\nchild = os.fork()\nif child == 0:\n    signal.alarm(20)\n    print(rows(), flush=True)\n"
                 "else:\n    print('ended with', os.waitpid(child, 0)[1], flush=True)\n"), ["2", "2", "ended with 0"])

# DuckDB's error for Ctrl-C is a fault like any other, and Python has a kind of its own for it. It
# looks for one between its pieces of work, so each row here has 500 partners: with 200,000 one
# piece took a minute, and so did the test (2026-12-26).
check("Ctrl-C stops a sentence with Python's own KeyboardInterrupt, and the next one answers",
      _apart("import _thread\nlong = pd.DataFrame({'k': range(4_000_000)}) % 8_000\nthreading.Timer(0.3, _thread.interrupt_main).start()\n"
             "try: god.collect(long >> god.join(long.assign(v=1), by=col.k) >> god.summarize(n=god.total(col.v)))\n"
             "except KeyboardInterrupt: print('stopped')\nprint(rows())\n"), ["stopped", "2"])


# --- a refusal arrives as words, not as a bug report -------------------------
#
# **R shows `Error:` and the refusal. Python used to show three frames of this
# package's plumbing first** — `verbs.collect`, `run._query`, `run._call` — and
# only then the words. The same sentence refused the same way looked like a
# defect in one language and an answer in the other, and the book's whole claim
# is that the two spellings are one grammar.
#
# The boundary's own frame stays and is meant to: it names the call the reader
# made. What must not come back is the plumbing underneath it.
import traceback as _traceback  # noqa: E402

_sales = pd.DataFrame({"region": ["West"], "revenue": [100]})


def _frames_of(thunk):
    """The function names on the traceback of the refusal a thunk raises.

    Names rather than files, because `run` and `show_as` are themselves defined
    in `run.py`: their own frame belongs there and is the one frame meant to
    survive. What must not come back is the plumbing under it.
    """
    try:
        thunk()
    except GodError as refusal:
        return [f.name for f in _traceback.extract_tb(refusal.__traceback__)]
    return []


_PLUMBING = {"_query", "_call", "_columns_args", "_draw"}

for _label, _thunk in [
    ("collect", lambda: god.collect(_sales >> god.keep(god.col.nope > 1))),
    ("run", lambda: god.run("sales then keep where [nope] > 1", sales=_sales)),
    ("show_as", lambda: god.show_as("sales then keep where [nope] > 1", "dplyr",
                                    sales=_sales)),
]:
    _names = _frames_of(_thunk)
    check(f"{_label} refuses with no plumbing on the traceback",
          sorted(set(_names) & _PLUMBING), [])
    check(f"and {_label}'s own frame is the one that survives",
          _names[-1], _label)


# --- god_table(): the book's tables, fetched by name -------------------------
# Binding plumbing rather than a word of the grammar. The offline checks always
# run; the fetch itself is never in the suite, because a suite has to pass on a
# laptop with no network. The sibling package ships book_table for its own
# book, and the two names differ on purpose: loaded together, neither masks
# the other's tables.
check("the tables come from the published book",
      god.tables.GOD_BOOK_DATA_URL,
      "https://psychometrician.github.io/god-book/data/")
check_error("god_table with something that is not a name",
            lambda: god.god_table(42), "god_table")

# **A local `data/` wins, and that is the half the network cannot be asked
# about.** The fetch stays out of the suite; what is checked here is the
# resolution — that a `data/<name>.csv` above the working directory is found,
# read, and returned without anything reaching for a connection.
with _tempfile.TemporaryDirectory() as _root:
    _top = pathlib.Path(_root)
    (_top / "data").mkdir()
    (_top / "data" / "local_only.csv").write_text("region,revenue\nWest,10\nEast,20\n")
    # The R half of this helper used to rename a header that is not a syntactic
    # name, so the same file gave `order date` here and `order.date` there.
    # Checked from both sides now, because one side passing proved nothing.
    (_top / "data" / "spaced.csv").write_text(
        "order date,total\n2026-01-02,40\n2026-01-05,90\n")
    _nest = _top / "one" / "two"
    _nest.mkdir(parents=True)

    _was = os.getcwd()
    os.chdir(_nest)
    try:
        _found = god.god_table("local_only")
        check("a data/ above the working directory is read", len(_found), 2)
        check("and it is the local file, not a fetch", _found["region"][0], "West")

        # A name is a name. Before the walk-up, the worst a bad one could do was
        # make a 404; now it names a file, so `..` has to stop at the check
        # rather than at the filesystem.
        check_error("god_table with a path", lambda: god.god_table("../secrets"),
                    "not a table name")
        check_error("and it says what a name is",
                    lambda: god.god_table("../secrets"), "letters, digits")

        _spaced = god.god_table("spaced")
        check("a column name with a space survives the read",
              list(_spaced.columns)[0], "order date")
        check("and the pipeline can name it",
              len(god.collect(_spaced >> god.keep(god.col["order date"] > "2026-01-03"))), 1)

        # **`text` keeps a column as text, and is held to the file.** A bare
        # string was read one letter at a time, so `text="code"` kept nothing
        # as text here while R kept the column; a misspelt name said nothing
        # here and warned there. Both refuse one now, in the same words.
        # The codes were `01` and `02` until 2026-12-24, which DuckDB keeps as text
        # by itself since 2.0, so naming them changed nothing.
        (_top / "data" / "zips.csv").write_text("code,product,area\n1001,Widget,01\n1002,Gadget,02\n")
        check("a column named in text stays text, named as one string",
              list(god.god_table("zips", text="code")["code"]), ["1001", "1002"])
        check("or in a list",
              list(god.god_table("zips", text=["code"])["code"]), ["1001", "1002"])
        check("and reads as numbers unless it is named", list(god.god_table("zips")["code"]), [1001, 1002])
        check("while codes that begin with a zero stay text by themselves",
              list(god.god_table("zips")["area"]), ["01", "02"])
        check_error("a text column the file does not have is refused",
                    lambda: god.god_table("zips", text="cdoe"),
                    "god: `zips` has no column called `cdoe` to keep as text. "
                    "The table has: code, product, area")
        check_error("a name with a newline is not a name",
                    lambda: god.god_table("zips\n"), "not a table name")

        # Round 4: a file that would not read was shown as
        # `god.tables.GodTableError`, a name nobody can import.
        (_top / "data" / "ragged.csv").write_text("a,b\n1,2,3\n")
        try:
            god.god_table("ragged")
        except GodError as e:
            shown = traceback.format_exception_only(e)[0].split(":")[0]
        check("a file that will not read is shown as god.GodError", shown, "god.GodError")

        # What the help says of a header that cannot be kept as written.
        (_top / "data" / "indexed.csv").write_text(",a\n0,1\n")
        (_top / "data" / "twice.csv").write_text("x,y,x\n1,2,3\n")
        check("a blank header is named by its place, from zero",
              list(god.god_table("indexed").columns), ["column0", "a"])
        check("and a name written twice is given _1 the second time",
              list(god.god_table("twice").columns), ["x", "y", "x_1"])
        (_top / "data" / "cased.csv").write_text("Id,ID\n1,2\n")
        check("and so is one that differs from an earlier name only in case",
              list(god.god_table("cased").columns), ["Id", "ID_1"])
        check_error("and a refusal offers every name it could be, in either case",
                    lambda: god.run("cased then pick [ID]", cased=god.god_table("cased")),
                    "Did you mean `Id` or `ID_1`?")
        (_top / "data" / "taken.csv").write_text("x,x,x_1\n1,2,3\n")
        check("a name already taken to its left gains another _1, even the file's own",
              list(god.god_table("taken").columns), ["x", "x_1", "x_1_1"])
        (_top / "data" / "again.csv").write_text("x,x,x_1,x_1\n1,2,3,4\n")
        check("and its second repeat gains _2, not a third _1",
              list(god.god_table("again").columns), ["x", "x_1", "x_1_1", "x_1_2"])
        (_top / "data" / "moved.csv").write_text("X,x_1,x\n1,2,3\n")
        check_error("where the names cannot say which column a header became, each that fits is offered",
                    lambda: god.run("moved then pick [x]", moved=god.god_table("moved")),
                    "Did you mean `X`, `x_1` or `x_1_1`? If the table was read from a file")
        (_top / "data" / "spaced_end.csv").write_text("revenue,revenue \n1,2\n")
        check("and the spaces at a header's ends are dropped first",
              list(god.god_table("spaced_end").columns), ["revenue", "revenue_1"])

        # The other direction: no `data/` anywhere above, so the published copy
        # is what it would reach for. Checked through the resolver rather than
        # by fetching, because the suite stays offline.
        check("with no local data/, nothing is found and the URL is the fallback",
              god.tables._walk_up_data(pathlib.Path.cwd(), "sales"), None)

        # **One file is one table in both languages**: the file the R suite
        # reads, and the same expectations. pandas and R's `read.csv`
        # disagreed about it in nearly every column.
        (_top / "data" / "tricky.csv").write_text(
            "x,x,,flag,yn,note,blank,city,when,code\n"
            "1,2,a,T,true,None,,Zürich,2026-01-02,01\n"
            "3,NA,b,F,false,,,Köln,2026-01-03,02\n", encoding="utf-8")
        _tricky = god.god_table("tricky", text="code")

        # `.get`, so a column the reader names differently fails its check
        # rather than stopping the suite.
        def _plain(values):
            return [None if pd.isna(v) else v for v in values]

        check("a repeated and a blank header get names, the same in both languages",
              list(_tricky.columns),
              ["x", "x_1", "column2", "flag", "yn", "note", "blank", "city", "when", "code"])
        check("NA and an empty field are missing, and None is text",
              (_plain(_tricky.get("x_1", [])), _plain(_tricky.get("note", []))), ([2, None], ["None", None]))
        check("T and true are truth, dates stay text, and a kept code keeps its zero",
              (list(_tricky.get("flag", [])), list(_tricky.get("yn", [])), list(_tricky.get("when", [])),
               list(_tricky.get("code", []))),
              ([True, False], [True, False], ["2026-01-02", "2026-01-03"], ["01", "02"]))
        check("accented text arrives as it was written",
              list(_tricky.get("city", [])), ["Zürich", "Köln"])

        (_top / "data" / "ragged.csv").write_text("name,n\nann,5\nfay,6,late\n")
        check_error("a row with the wrong number of fields is refused, not guessed at",
                    lambda: god.god_table("ragged"), "could not be read as a table")

        # The name as written, letter for letter, on every filesystem.
        (_top / "data" / "Sales.csv").write_text("region,revenue\nWest,10\n")
        check("a file is found by its exact name", len(god.god_table("Sales")), 1)
        _url = god.tables.GOD_BOOK_DATA_URL
        god.tables.GOD_BOOK_DATA_URL = "http://127.0.0.1:9/"
        try:
            check_error("and not by a name that differs only in case",
                        lambda: god.god_table("sales"),
                        "god: no `data/sales.csv` was found here or in a folder above, "
                        "and the copy published beside the book could not be fetched.")
        finally:
            god.tables.GOD_BOOK_DATA_URL = _url
    finally:
        os.chdir(_was)

# **A fetch gives up, and says so in god's words.** With no limit, a server that
# accepted and never answered held the session for as long as anybody waited.
# And a name the book does not publish is told apart from a connection that
# failed. Both against servers on this machine, so the suite stays offline.
import http.server  # noqa: E402
import socket  # noqa: E402
import threading  # noqa: E402


class _NotPublished(http.server.BaseHTTPRequestHandler):
    def do_GET(self):  # noqa: N802
        self.send_error(404)

    def log_message(self, *args):
        pass


_stalled = socket.socket()
_stalled.bind(("127.0.0.1", 0))
_stalled.listen(1)
_server = http.server.HTTPServer(("127.0.0.1", 0), _NotPublished)
threading.Thread(target=_server.serve_forever, daemon=True).start()
_saved = (god.tables.GOD_BOOK_DATA_URL, god.tables._TIMEOUT, os.getcwd())
with _tempfile.TemporaryDirectory() as _nowhere:
    os.chdir(_nowhere)
    try:
        god.tables.GOD_BOOK_DATA_URL = f"http://127.0.0.1:{_stalled.getsockname()[1]}/"
        god.tables._TIMEOUT = 1
        check_error("a fetch that never answers gives up, in god's words",
                    lambda: god.god_table("anything"), "could not be fetched")
        # The book's own table is said to be the book's, once: a reader's `orders.csv` lies elsewhere.
        (Path(_nowhere) / "web").mkdir()
        (Path(_nowhere) / "web" / "orders.csv").write_text("id\n1\n")
        god.tables.GOD_BOOK_DATA_URL = (Path(_nowhere) / "web").as_uri() + "/"
        with warnings.catch_warnings(record=True) as _said:
            warnings.simplefilter("always")
            _twice = [len(god.god_table("orders")), len(god.god_table("orders"))]
        check("a table that came from the book's website is said to be the book's, once",
              [_twice, [str(each.message) for each in _said], {each.category.__name__ for each in _said}],
              [[1, 1], ["note: `orders` is loaded from the book's website, because there is no file `data/orders.csv` here"],
               {"GodNote"}])
        god.tables.GOD_BOOK_DATA_URL = f"http://127.0.0.1:{_server.server_address[1]}/"
        check_error("and a name the book does not publish is told apart",
                    lambda: god.god_table("slaes"), "the book publishes no table by that name")
    finally:
        god.tables.GOD_BOOK_DATA_URL, god.tables._TIMEOUT = _saved[0], _saved[1]
        os.chdir(_saved[2])
        _server.shutdown()
        _stalled.close()

# --- every example in every docstring, run ----------------------------------
#
# **A help page is a manual page, and this project does not ship a manual page
# nothing runs.** `help(god.summarize)` shows a table; if the answer printed
# there is not the answer the engine gives today, the docstring is teaching
# something false to the one reader who went looking.
#
# The expected blocks were never typed. Each was produced by executing the
# example and capturing what it printed, so they started correct; this is what
# keeps them so. NORMALIZE_WHITESPACE because pandas lines a column up to its
# widest value and that width is not the answer.
#
# `sys.modules[...]` rather than `import god.run as _`, and that is not
# fussiness: `god/__init__.py` does `from .run import run`, so `god.run` is the
# *function* and the submodule of that name is shadowed by it. The obvious
# spelling hands doctest a function and it raises.
print("\nevery example in every docstring")

_doc_flags = doctest.NORMALIZE_WHITESPACE | doctest.ELLIPSIS
_attempted = _doc_failed = 0
for _module in ("god.verbs", "god.run", "god.tables", "god.columns"):
    __import__(_module)
    _result = doctest.testmod(sys.modules[_module], optionflags=_doc_flags, verbose=False)
    _attempted += _result.attempted
    _doc_failed += _result.failed
    check(f"the examples in {_module} still return what they print",
          _result.failed, 0)

# **`testmod` reads a module's own names, and `GodError` is headed `god`**,
# so the loop above passed its page by while the engine's caret moved from
# under `reveune` to over `[reveune]` (round 17). Every exported name whose
# home reads `god` is run here, where `help(god.GodError)` finds it.
_finder, _runner = doctest.DocTestFinder(), doctest.DocTestRunner(optionflags=_doc_flags)
for _name in god.__all__:
    _object = getattr(god, _name, None)
    if getattr(_object, "__module__", None) == "god":
        for _test in _finder.find(_object, _name, globs={}):
            _runner.run(_test, out=lambda _text: None)
_headed = _runner.summarize(verbose=False)
_attempted += _headed.attempted
check("the examples on pages headed `module god` still return what they print",
      _headed.failed, 0)

# A count nobody maintains, guarding against the failure this whole block
# would otherwise have: a docstring that loses its examples and passes.
check("every exported name shows an example",
      [n for n in god.__all__
       if ">>>" not in (inspect.getdoc(getattr(god, n, None)) or "")],
      [])
print(f"  ({_attempted} examples run)")


# --- the front page is one text, in three places ---------------------------
#
# **Three sites show it, and nobody reads all three.** A person deciding whether
# to install god sees GitHub's page, R-universe's or PyPI's, so drift between
# them is invisible from any one side. That is how the R page came to be a note
# to contributors titled after a directory, while PyPI's said what god is.
#
# So there is one text (2026-12-28), and `.github/front-pages.py` makes four pages of it: GitHub's with all three
# languages, and one for each package. Every example on them runs: Python's here, and the others in their own suites.
print("\nthe front pages are one text, on GitHub, R-universe and PyPI and in Julia's package")

_here = pathlib.Path(__file__).resolve().parents[3]
if (_here / ".github" / "front-pages.py").exists():
    import ast as _ast
    import importlib.util as _util
    import re as _re

    _spec = _util.spec_from_file_location("front_pages", _here / ".github" / "front-pages.py")
    _front = _util.module_from_spec(_spec)
    _keeps, sys.dont_write_bytecode = sys.dont_write_bytecode, True
    _spec.loader.exec_module(_front)
    sys.dont_write_bytecode = _keeps
    _pages = {name: (_here / name).read_text(encoding="utf-8") for name in _front.PAGES}
    check("every page is what .github/front-pages.py makes, so edit that file and run it",
          [name for name, language in _front.PAGES.items() if _pages[name] != _front.page(language)], [])
    # A registry shows the page without the repository around it, so a relative
    # link or picture works on GitHub and is broken on the others.
    check("and every link and picture on them is a whole address",
          [t for page in _pages.values() for t in _re.findall(r"\]\(([^)]+)\)|src=\"([^\"]+)\"", page) if not "".join(t).startswith("https://")], [])
    check("and every link into the book leads to a page of it",
          sorted({t for page in _pages.values() for t in _re.findall(r"god-book/([^)#>]+)\.html", page) if not (_here / "book" / f"{t}.qmd").exists()}), [])
    check("each says what god is, then where the book is, and then how to install it",
          [name for name, page in _pages.items() if not -1 < page.find(_front.SHORT) < page.find("Read the book") < page.find("## Install")], [])
    check("GitHub's page has all three languages",
          [_re.findall(rf"```{language}\n", _pages["README.md"]) != [] for language in ("r", "python", "julia")], [True, True, True])

    _home = os.getcwd()
    os.chdir(_here / "book")
    try:
        for _name in ("README.md", "py-pkg/god/README.md"):
            _page, _names, _answers = _pages[_name], {}, []
            # The plain text line has no language, because it is the same in all three.
            _code = _re.findall(r"```python\n(.*?)```", _page, _re.S) + _re.findall(r"```\n(run\(.*?)```", _page, _re.S)
            for _step in _ast.parse("\n".join(_code)).body:
                _text = _ast.unparse(_step)
                if isinstance(_step, _ast.Expr):
                    _answer = eval(_text, _names)
                    # `run` gives the table, and a sentence with a pipe gives it when it is asked.
                    _answers.append(_answer if isinstance(_answer, pd.DataFrame) else god.collect(_answer))
                else:
                    exec(_text, _names)
            check(f"{_name}: Python's answer is the one shown",
                  [(product, float(margin)) for product, margin in _answers[0].itertuples(index=False)],
                  [(product, float(margin)) for product, margin in _re.findall(r"^  (\w+) +(\d+)$", _page, _re.M)])
            check(f"{_name}: and the line of plain text answers", [len(a) for a in _answers[1:]], [3])
            check_error(f"{_name}: and the message it quotes is the one god gives",
                        lambda: god.collect(_names["sales"] >> god.keep(god.col.reveune > 100)),
                        _re.search(r'god says: "([^"]+)"', _page).group(1))
            for _library in ("dplyr", "pandas", "polars", "pyspark", "sql"):
                check(f"{_name}: and the sentence can leave as {_library}", len(god.show_as(_names["sales"] >> god.take(2), _library)) > 10, True)
    finally:
        os.chdir(_home)

    # What a registry lists beside the name begins the way the page does.
    _plain = lambda t: _re.sub(r"\s+", " ", t)
    check("R-universe's description begins as the page does",
          "Description: " + _front.SHORT in _plain((_here / "r-pkg" / "god" / "DESCRIPTION").read_text(encoding="utf-8")), True)
    check("and PyPI's summary is its two sentences",
          f'description = "{_front.SHORT}"' in (_here / "py-pkg" / "god" / "pyproject.toml").read_text(encoding="utf-8"), True)
else:
    print("  skip  the front page (not run from the repository root)")


print(f"\n{passed} passed, {failed} failed")
sys.exit(1 if failed else 0)
