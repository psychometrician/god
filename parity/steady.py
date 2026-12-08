"""The corpus run again and again at a size where DuckDB works in parallel,
with every answer compared to the first.

**An accepted sentence answers the same every time it runs.** Every other check
in this directory runs a fixture of seven rows, and seven rows sit in one of
DuckDB's row groups and reach every aggregate in the order they were written.
Past 122,880 rows that stops: the groups are read by several threads at once,
and an aggregate meets the rows in whatever order the threads hand them over.
So a query that leans on an order nobody set answers rightly on the fixture
and wrongly on a real table, and nothing small can tell.

**Three reviews on one day found that class by hand** (2026-12-06), each with a
throwaway script that ran one sentence a few times and counted the answers: a
`first` after a sort, a `widen` whose unsaid `by` held the sort's column, a
`where name ...` value no order rule read, a sort key written over by an `add`.
This is that script, made to read the whole corpus, so the next one fails here
rather than waiting for a reader.

**How it reads a table.** `sales` is repeated until it fills several row
groups, in blocks, one copy after another. A copy is the same row exactly, so
which copy an engine picks never changes an answer, and a tie between two
copies is no tie at all. The partner tables stay as they are, since a repeated
key would multiply a join. Each sentence runs once on one thread, the answer
everything is compared to, and then on several threads, three times.

**It compares values, never row order.** Rows are compared as a sorted list:
an order the sentence settles is `printed.py`'s to check, and here the
question is only whether the same rows, holding the same values, came back. A
value that reads an order, `first` or `join_rows`, carries its order inside
the cell, so it is compared after all.

**A tie the data holds is not the engine's.** Two different rows with one sort
key can come back either way round, and no check of a sentence can see that
before the rows are read. A sentence that varies for that reason is listed
below with the rows that tie, which is a decision on file, not a known bug.

**A sentence whose answer grows with the square of the table is not run.**
`add [sold] as join_rows([product], ", ") by [region]` gives every row its
group's whole text, which at this size is more than a machine holds, so it
was out of memory on the first run here. Each sentence is first run on the
table repeated to 700 rows and to 1,400; an answer that grows more than three
times when the rows double is counted and named, not run. Anything else that
needs more memory than the check allows is counted with them.

**No query may run for long.** Every sentence answers in under two seconds at
this size, and the second run of this check still sat on one query for
fourteen hours, one core busy inside DuckDB, until it was stopped by hand. A
query is interrupted after a minute and counted with the ones too large to run;
one that does not stop when interrupted stops the check, naming the sentence.

**One more list holds a ruling rather than a tie.** `join_rows` with no sort
anywhere reads the rows as they come, and the grammar allows it on purpose,
so a sentence of that kind is listed apart, where the decision can be seen.

**Twice: the plain fixture and `parity/holes/`.** A hole is a missing value, and
a missing sort key ties with every other missing one.

    python3 parity/steady.py
"""

import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

CORPUS = Path(__file__).parent / "corpus.god"
FIXTURES = [Path(__file__).parent, Path(__file__).parent / "holes"]
TABLES = ("sales", "products", "regions")

# DuckDB's row group. The head table is made at least three of them long, so
# at least three threads have a piece of it to read.
ROW_GROUP = 122_880
GROUPS = 2
# How often each sentence runs on several threads. One run on one thread is
# the answer the others are held to.
RUNS = 3
THREADS = max(4, min(8, os.cpu_count() or 4))

# The sentences whose answer is allowed to move, each with the reason. An
# entry is a decision on file: the sentence is right, and what moves is a tie
# in the data's own values, which the grammar cannot see before a row is read.
TIES: dict[str, str] = {
    # `parity/holes/` has two rows with no revenue, West's Widget and East's
    # Gizmo, and a sort puts both last, tied.
    "sales then sort [revenue] descending then add [n] as row_number() then pick [product, revenue, n]":
        "two rows have no revenue, and they tie",
    "sales then sort [revenue] then take_last 3 then pick [product, revenue]":
        "two rows have no revenue, and they tie",
}

# The sentences whose answer moves because the grammar lets them read the rows
# as they come, each with the ruling that allows it. Every entry is a question
# the grammar has answered on purpose, listed so the answer can be seen.
AS_THEY_COME: dict[str, str] = {
    "sales then drop_missing [region] then add [period] as month(to_date([ordered_on])) then widen name [region], value join_rows([product], \" & \") by [period] giving [West, East]":
        "`join_rows` with no sort reads the rows as they come",
}

OUT_OF_MEMORY = "error: out of memory"
TOO_SLOW = "error: too slow"

# How long one query may run, in seconds, before it is interrupted. The check
# gives up altogether at three times this.
LIMIT = 60

# What one connection may hold. Four are open at a time.
MEMORY = "2GB"

# How much more an answer may hold when the table doubles before it counts as
# growing with the table's square.
SQUARE = 3.0


def sentences(path: Path) -> list[str]:
    """The sentences in a corpus file, read the way `check.py` reads them."""
    out = []
    for chunk in path.read_text().split("\n---\n"):
        body = "\n".join(
            line for line in chunk.splitlines() if not line.lstrip().startswith("#")
        ).strip()
        if body:
            out.append(body)
    return out


def compile_to(pipeline: str, columns: list[str]) -> tuple[bool, str]:
    """The query, or the refusal."""
    from god.run import _binary

    args = [_binary()]
    for c in columns:
        args += ["--columns", c]
    done = subprocess.run(args, input=pipeline, capture_output=True, text=True)
    if done.returncode != 0:
        return False, done.stderr.strip()
    return True, done.stdout.strip()


def cell(v) -> str:
    """One value as comparable text, rounded where engines round apart."""
    import datetime
    import decimal
    import math

    if v is None:
        return "missing"
    if isinstance(v, bool):
        return "yes" if v else "no"
    if isinstance(v, float):
        if math.isnan(v):
            return "missing"
        return str(int(v)) if v == int(v) else f"{v:.12g}"
    if isinstance(v, decimal.Decimal):
        return cell(float(v))
    if isinstance(v, datetime.datetime):
        return v.isoformat(sep=" ")
    return str(v)


def size(got) -> int:
    """How much an answer holds, in characters."""
    if isinstance(got, str):
        return 0
    return sum(len(c) for row in got[1] for c in row)


def answer(con, query: str, sentence: str):
    """The table as (column names, sorted rows), or the error's own words."""
    import threading

    import duckdb

    stop = threading.Timer(LIMIT, con.interrupt)
    give_up = threading.Timer(3 * LIMIT, abandon, args=(sentence,))
    for timer in (stop, give_up):
        timer.daemon = True
        timer.start()
    try:
        cursor = con.execute(query)
        names = [d[0] for d in cursor.description]
        rows = sorted(tuple(cell(v) for v in row) for row in cursor.fetchall())
        return names, rows
    except duckdb.InterruptException:
        return TOO_SLOW
    except Exception as e:  # noqa: BLE001
        said = " ".join(str(e).split())
        # How much memory was in use when it ran out differs between runs,
        # and is not the sentence's answer.
        return OUT_OF_MEMORY if "Out of Memory" in said else f"error: {said[:160]}"
    finally:
        stop.cancel()
        give_up.cancel()


def abandon(sentence: str) -> None:
    """Stop the whole check, when a query would not stop by itself."""
    print(
        f"\nthe check stopped: this sentence ran past {3 * LIMIT} seconds and did not "
        f"stop when interrupted\n  {' '.join(sentence.split())}",
        file=sys.stderr,
        flush=True,
    )
    os._exit(2)


def connect(frames: dict, threads: int):
    import duckdb

    con = duckdb.connect()
    con.execute(f"SET threads = {threads}")
    # **A sentence too large for the check fails at once**, rather than taking
    # the machine with it. The first run here let DuckDB take all 12.7 GiB on
    # one sentence and write the overflow to disk, and the second filled the
    # disk before anything was stopped. Two gigabytes is far past what any
    # sentence the check can compare needs.
    con.execute(f"SET memory_limit = '{MEMORY}'")
    con.execute("SET temp_directory = ''")
    for name, frame in frames.items():
        con.register(name, frame)
    return con


def grown(frame, rows: int):
    """The frame repeated in blocks until it holds at least `rows` rows."""
    import pandas as pd

    copies = -(-rows // len(frame))
    return pd.concat([frame] * copies, ignore_index=True)


def run_fixture(fixture: Path, holed: bool) -> dict[str, int]:
    """The corpus on one fixture, counted by what each sentence did."""
    import pandas as pd
    from god.run import _columns_of

    small = {name: pd.read_csv(fixture / f"{name}.csv") for name in TABLES}
    columns = [_columns_of(small["sales"]), f"products={_columns_of(small['products'])}",
               f"regions={_columns_of(small['regions'])}"]
    frames = dict(small, sales=grown(small["sales"], ROW_GROUP * GROUPS))
    # The connections are made once: registering a frame is the slow part, and
    # a sentence reads the same tables each time.
    one = connect(frames, 1)
    many = connect(frames, THREADS)
    probe = [connect(dict(small, sales=grown(small["sales"], rows)), 1) for rows in (700, 1400)]
    if holed:
        print(f"\nthe same sentences on {fixture.parent.name}/{fixture.name}\n")

    counts = dict(steady=0, moved=0, tied=0, as_they_come=0, square=0, refused=0)
    for n, sentence in enumerate(sentences(CORPUS), 1):
        short = " ".join(sentence.split())[:64]
        ok, query = compile_to(sentence, columns)
        if not ok:
            counts["refused"] += 1
            continue
        smaller, larger = (size(answer(con, query, sentence)) for con in probe)
        if smaller and larger > SQUARE * smaller:
            counts["square"] += 1
            print(f"  square {n:4d}. {short}...  (its answer grew {larger / smaller:.1f} times as the rows doubled)")
            continue
        want = answer(one, query, sentence)
        apart = [got for got in (answer(many, query, sentence) for _ in range(RUNS)) if got != want]
        if OUT_OF_MEMORY in (want, *apart):
            counts["square"] += 1
            print(f"  large  {n:4d}. {short}...  (it needs more than {MEMORY} at this size)")
            continue
        if TOO_SLOW in (want, *apart):
            counts["square"] += 1
            print(f"  slow   {n:4d}. {short}...  (it ran past {LIMIT} seconds at this size)")
            continue
        if not apart:
            counts["steady"] += 1
            continue
        if sentence in TIES:
            counts["tied"] += 1
            print(f"  tied   {n:4d}. {short}...  ({TIES[sentence]})")
            continue
        if sentence in AS_THEY_COME:
            counts["as_they_come"] += 1
            print(f"  ruled  {n:4d}. {short}...  ({AS_THEY_COME[sentence]})")
            continue
        counts["moved"] += 1
        print(f"  MOVED  {n:4d}. {short}")
        print(f"         {len(apart)} of {RUNS} runs on {THREADS} threads answered differently")
        print(f"         one thread: {describe(want, apart[0])}")
        print(f"         several   : {describe(apart[0], want)}")
    return counts


def describe(got, other) -> str:
    """Where one answer parts from the other, short enough to read."""
    if isinstance(got, str):
        return got[:160]
    if isinstance(other, str):
        return f"{len(got[1])} rows"
    names, rows = got
    if names != other[0]:
        return f"columns {', '.join(names)}"
    for mine, theirs in zip(rows, other[1]):
        if mine != theirs:
            return f"{len(rows)} rows; the first that differs is {tuple(c[:40] for c in mine)}"
    return f"{len(rows)} rows"


def main() -> int:
    try:
        import duckdb  # noqa: F401
        import pandas  # noqa: F401
    except ImportError:
        print("duckdb and pandas are needed to run the corpus; skipped.")
        return 0

    total: dict[str, int] = {}
    for fixture in FIXTURES:
        for k, v in run_fixture(fixture, fixture != FIXTURES[0]).items():
            total[k] = total.get(k, 0) + v
    print(
        f"\n{total['steady']} steady, {total['tied']} moved on a tie the data holds, "
        f"{total['as_they_come']} moved reading the rows as they come, "
        f"{total['square']} too large to run, {total['refused']} refused by the grammar, "
        f"{total['moved']} moved"
    )
    return 1 if total["moved"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
