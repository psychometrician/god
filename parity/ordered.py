"""The corpus on larger tables, with the query's row order held to a second
opinion.

**A query cannot be asked whether it kept its own order.** `printed.py` compares
order wherever the query settles it, and finds that out by running the query
again on shuffled rows. So a query that *lost* an order looks like one that never
had any, and its rows are compared as a set. Five faults stood behind that on
2026-12-22: a `sort` lost by `keep where matching(...)`, the sorted groups of a
`summarize` shuffled by an `add ... by` after it, and three more. `steady.py`
compares values and never order, and seven rows are too few to show any of them.

**So the second opinion is printed polars**, which keeps rows where they are and is
written by another printer for another engine. Each sentence is printed and run
several times, each on the tables' rows shuffled another way. A column that comes
back in one sequence every time is one whose order the sentence settles, and the
query has to give it back in that sequence.

**The rows are shuffled again before every sort in the printed code.** A sort
promises its keys and nothing about rows level on them, but polars breaks a tie the
same way twice where it is handed the same rows twice, as it is after a
`summarize`. Without this, twelve ties looked like orders lost.

**Each column is judged alone, which is what makes a tie fair.** After `sort
[region]` the regions stand in one order and the rows inside a region in any, so
`region` is held to the order and the rest is not.

**Twice for size.** 400 rows beside partner tables of 5,000 show an order lost
to a join or to a window's groups. 250,000 rows are more than two of DuckDB's row
groups, so several threads read them. Both again with a hole in every column.

    python3 parity/ordered.py

To see it fail, give it the query of another build and this one's printed polars:

    GOD_QUERY_CLI=<another build> python3 parity/ordered.py

An answer that grows with the square of the table is run at the smaller size
only, as `steady.py` does not run it at all.
"""

import os
import re
import subprocess
import sys
import warnings
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))
sys.path.insert(0, str(Path(__file__).parent))

import steady  # noqa: E402
from printed import render  # noqa: E402

# How many rows are sold, how many extra keys each partner table holds, and how
# many times the printed code is run. One pair of tied rows stands the same way
# round in half of all shuffles, so where few rows tie it takes many shuffles to
# see that they do.
SIZES = ((400, 5_000, 12), (steady.ROW_GROUP * steady.GROUPS, 300_000, 4))

# How often the query runs. An order lost to several threads is lost some of
# the time.
RUNS = 2

# Sentences whose rows polars keeps in an order the grammar does not promise,
# each with the reason: a decision on file, not a known bug.
NOT_PROMISED: dict[str, str] = {}


def tables(rows: int, partner: int, holed: bool) -> dict:
    """`sales` and its two partners, made up at a size, from one seed.

    The regions the corpus asks for by value are the common ones, and the rest are
    there so that a grouped answer has many groups. The products are the fixture's
    three, always filled, because a `widen` lists the names it expects and is
    refused where it meets another. A partner's extra keys match nothing, so a
    join multiplies no row.
    """
    import numpy as np
    import pandas as pd

    chance = np.random.default_rng(7)
    regions = ["West", "East", "North", "South"] + [f"r{i}" for i in range(20)]
    often = [0.15] * 4 + [0.02] * 20
    days = pd.Timestamp("2026-01-01") + pd.to_timedelta(chance.integers(0, 300, rows), unit="D")
    made = {
        "sales": pd.DataFrame({
            "region": chance.choice(np.array(regions, dtype=object), rows, p=often),
            "product": chance.choice(np.array(["Widget", "Gadget", "Gizmo"], dtype=object), rows),
            "revenue": chance.integers(5, 60, rows) * 10, "cost": chance.integers(8, 40, rows) * 5,
            "ordered_on": days.strftime("%Y-%m-%d").to_numpy(dtype=object),
        }),
        # Gizmo and eight of the regions have no partner.
        "products": pd.DataFrame({
            "product": ["Widget", "Gadget"] + [f"unsold {i}" for i in range(partner)],
            "maker": [f"m{i % 5}" for i in range(2 + partner)],
        }),
        "regions": pd.DataFrame({
            "area": regions[:16] + [f"empty {i}" for i in range(partner)],
            "manager": [f"m{i % 5}" for i in range(16 + partner)],
        }),
    }
    for frame in made.values():
        order = chance.permutation(len(frame))
        frame[:] = frame.iloc[order].to_numpy()
    made = {name: frame.infer_objects() for name, frame in made.items()}
    if holed:
        for name, frame in made.items():
            for column in frame.columns:
                if (name, column) != ("sales", "product"):
                    frame[column] = frame[column].mask(chance.random(len(frame)) < 0.05)
    return made


def asked(sentence: str, columns: list[str]) -> tuple[bool, str]:
    """The query, or the refusal, from the build that is being checked."""
    another = os.environ.get("GOD_QUERY_CLI")
    if not another:
        return steady.compile_to(sentence, columns)
    said = [another] + [word for c in columns for word in ("--columns", c)]
    done = subprocess.run(said, input=sentence, capture_output=True, text=True)
    return done.returncode == 0, (done.stdout or done.stderr).strip()


def shaken(printed: str, seed: int) -> str:
    """The printed code, with the rows shuffled before each step that sorts."""
    return re.sub(r"(\n    )(\.sort\()", rf"\1.sample(fraction=1, shuffle=True, seed={seed})\2", printed)


def answered(con, query: str):
    """The query's table, its rows as they came."""
    import polars as pl

    done = con.execute(query)
    with warnings.catch_warnings():
        # It says that a copy is made, for every sentence.
        warnings.simplefilter("ignore")
        # DuckDB 2.0 renamed the method.
        held = done.to_arrow_table() if hasattr(done, "to_arrow_table") else done.fetch_arrow_table()
    return pl.from_arrow(held)


def comparable(column):
    """A column two engines can be compared on: numbers as numbers, dates as
    times, and everything else as text."""
    import polars as pl

    kind = column.dtype
    if kind.is_numeric():
        return column.cast(pl.Float64).fill_nan(None)
    if kind in (pl.Date, pl.Datetime) or isinstance(kind, pl.Datetime):
        return column.cast(pl.Datetime("us"))
    return column.cast(pl.String)


def same(one, other) -> bool:
    """Whether two columns hold the same values in the same places, a number to
    its first nine digits."""
    import polars as pl

    if len(one) != len(other):
        return False
    if one.dtype != other.dtype:
        # A column of nothing has no kind to disagree about.
        return one.null_count() == len(one) and other.null_count() == len(other)
    if not (one.is_null() == other.is_null()).all():
        return False
    if one.dtype == pl.Float64:
        near = (one - other).abs() <= 1e-9 * pl.select(pl.max_horizontal(one.abs(), pl.lit(1.0))).to_series()
        return bool(near.fill_null(True).all())
    return bool((one == other).fill_null(True).all())


def first_apart(one, other) -> str:
    for at, (a, b) in enumerate(zip(one, other)):
        if a != b:
            return f"row {at + 1} holds {a!r}, and polars has {b!r} there"
    return f"{len(one)} rows, and polars has {len(other)}"


def run_size(rows: int, partner: int, times: int, holed: bool) -> dict[str, int]:
    """The corpus at one size, counted by what each sentence did."""
    import polars as pl
    from god.run import _columns_of

    frames = tables(rows, partner, holed)
    columns = [_columns_of(frames["sales"]), f"products={_columns_of(frames['products'])}",
               f"regions={_columns_of(frames['regions'])}"]
    print(f"\n{rows:,} rows{', with holes' if holed else ''}\n", flush=True)
    con = steady.connect(frames, steady.THREADS)
    probe = [steady.connect(dict(frames, sales=frames["sales"].head(n)), 1) for n in (150, 300)]
    held = {name: pl.from_pandas(frame) for name, frame in frames.items()}
    scopes = [{"pl": pl, **held}] + [
        {"pl": pl, **{name: frame.sample(fraction=1, shuffle=True, seed=seed) for name, frame in held.items()}}
        for seed in range(1, times)
    ]

    counts = dict(kept=0, free=0, promised=0, skipped=0, broken=0, lost=0)
    for n, sentence in enumerate(steady.sentences(steady.CORPUS), 1):
        short = " ".join(sentence.split())[:88]
        ok, query = asked(sentence, columns)
        printed = render(sentence, "polars", columns) if ok else None
        if printed is None:
            counts["skipped"] += 1
            print(f"  not run {n:4d}. {short}\n          (refused, or not a sentence polars can write)")
            continue
        if rows > 1_000:
            smaller, larger = (steady.size(steady.answer(c, query, sentence)) for c in probe)
            if smaller and larger > steady.SQUARE * smaller:
                counts["skipped"] += 1
                print(f"  not run {n:4d}. {short}\n          (its answer grew {larger / smaller:.1f} times as the rows doubled)")
                continue
        try:
            answers = [answered(con, query) for _ in range(RUNS)]
        except Exception as e:  # noqa: BLE001
            # Refused on this data, a `widen` by a missing name, is no answer to
            # compare. Anything else is a query that would not run, and counting
            # that as a skip let the first run of this file pass on nothing.
            if "illegal" in str(e):
                counts["skipped"] += 1
                print(f"  not run {n:4d}. {short}\n          ({' '.join(str(e).split())[:120]})")
            else:
                counts["broken"] += 1
                print(f"  BROKEN  {n:4d}. {short}\n          {' '.join(str(e).split())[:200]}", flush=True)
            continue
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            opinions = [eval(shaken(printed, seed), dict(scope)) for seed, scope in enumerate(scopes)]
        opinion = opinions[0]
        apart, settles = None, False
        for name in opinion.columns:
            wanted = comparable(opinion[name])
            if not all(same(wanted, comparable(other[name])) for other in opinions[1:]):
                continue
            settles = settles or wanted.n_unique() > 1
            for got in answers:
                mine = comparable(got[name])
                if not same(mine, wanted):
                    apart = apart or (name, mine, wanted)
        if apart is None:
            counts["kept" if settles else "free"] += 1
        elif sentence in NOT_PROMISED:
            counts["promised"] += 1
            print(f"  on file {n:4d}. {short}\n          ({NOT_PROMISED[sentence]})")
        else:
            counts["lost"] += 1
            name, mine, wanted = apart
            what = "is out of order" if same(mine.sort(), wanted.sort()) else "holds other values"
            print(f"  LOST    {n:4d}. {short}\n          `{name}` {what}: {first_apart(mine, wanted)}", flush=True)
    return counts


def main() -> int:
    try:
        import duckdb  # noqa: F401
        import polars  # noqa: F401
        import pyarrow  # noqa: F401
    except ImportError as missing:
        print(f"{missing.name} is needed to compare row order; skipped. A skip is not a pass.")
        return 0

    total: dict[str, int] = {}
    for rows, partner, times in SIZES:
        for holed in (False, True):
            for k, v in run_size(rows, partner, times, holed).items():
                total[k] = total.get(k, 0) + v
    print(
        f"\n{total['kept']} kept the order the sentence settles, {total['free']} settle none, "
        f"{total['promised']} on file, {total['skipped']} not run here, {total['broken']} would not run, "
        f"{total['lost']} lost"
    )
    return 1 if total["lost"] or total["broken"] or not total["kept"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
