"""The same corpus, run on DuckDB and on a Databricks SQL warehouse.

**Named for what it tests rather than for whom.** It was `databricks.py` for
about a minute, which put a module called `databricks` first on the path and
made `from databricks import sql` import this file. The connector reported
itself missing and the run skipped, cleanly and wrongly, which is the shape of
failure this whole directory exists to refuse.

**`parity/spark.py` proves the Spark dialect runs on Spark. This proves it runs
on Databricks**, which is not the same claim and is the one the book makes: a
chapter tells the reader that a table living in a warehouse can be read where it
sits and the same sentence runs there unchanged. Until this file, nothing tested
that against a real warehouse. Local pyspark and Databricks SQL are different
engines behind one dialect name, and the differences that bite are the quiet
ones.

**It compares rows, never queries**, which is `spark.py`'s finding one level
along: `SELECT "region" FROM t` parses on Spark, runs, returns the right number
of rows, and every value is the text `region` rather than the column. A check
asking whether the query ran would pass while every cell was wrong.

**Every query is asked twice, once by hand and once through `run`** after
`use_engine(connection, dialect="spark")`, because that is the call the book
teaches. The first compares the rows the way `spark.py` does. The second compares
the data frame a reader is given, so it covers what god does around the query:
asking the connection for a table's columns, and reading the answer back.

**Nothing is left behind in the workspace.** The fixtures are temporary views on
one connection, so they exist for the length of the run and are gone when it
closes. Nothing is created in a catalog, and no file is uploaded.

**The corpus is shared among four connections**, each a process of its own because
`use_engine` holds one connection for a whole session. One connection asking 900
queries in turn would take several minutes. `--part 1/4` runs one of the four alone.

It skips cleanly without the connector or without credentials, the way the
pyspark check skips without a JVM. Credentials come from the environment and are
never read from a file in this tree:

    export DATABRICKS_SERVER_HOSTNAME=...
    export DATABRICKS_HTTP_PATH=/sql/1.0/warehouses/...
    export DATABRICKS_TOKEN=...
    python3 parity/warehouse.py
"""

import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

from spark import FIXTURES, TABLES, as_rows, compare, only_order  # noqa: E402

NEEDED = ("DATABRICKS_SERVER_HOSTNAME", "DATABRICKS_HTTP_PATH", "DATABRICKS_TOKEN")
CONNECTIONS = 4


def view(cursor, name: str, frame) -> None:
    """A fixture as a temporary view, built from literals rather than a file.

    **Uploading data to somebody's workspace to run a test is a larger act than
    the test.** These fixtures are a few rows each; written as `VALUES` they need
    no storage, no permission and no cleanup, and the view is scoped to this
    connection.

    Every column's kind is said. A warehouse reads `3.5` as a decimal rather than
    a double, and a column that is all holes as no kind at all.
    """
    import pandas as pd

    def kind(dtype) -> str:
        if pd.api.types.is_integer_dtype(dtype):
            return "BIGINT"
        return "DOUBLE" if pd.api.types.is_float_dtype(dtype) else "STRING"

    def cell(value) -> str:
        if pd.isna(value):
            return "NULL"
        if isinstance(value, str):
            return "'" + value.replace("\\", "\\\\").replace("'", "\\'") + "'"
        return str(value)

    kinds = {str(c): kind(t) for c, t in frame.dtypes.items()}
    rows = ", ".join(
        "(" + ", ".join(cell(v) for v in row) + ")" for row in frame.itertuples(index=False)
    )
    cursor.execute(
        f"CREATE OR REPLACE TEMPORARY VIEW {name} AS SELECT "
        + ", ".join(f"CAST(`{c}` AS {k}) AS `{c}`" for c, k in kinds.items())
        + f" FROM VALUES {rows} AS t("
        + ", ".join(f"`{c}`" for c in kinds)
        + ")"
    )


def one_part(this: int, of: int) -> int:
    """One share of the corpus, on one connection of its own."""
    import duckdb
    import pandas as pd
    from databricks import sql as dbsql

    from god import run, use_engine
    from god.run import _columns_of

    connection = dbsql.connect(
        server_hostname=os.environ["DATABRICKS_SERVER_HOSTNAME"],
        http_path=os.environ["DATABRICKS_HTTP_PATH"],
        access_token=os.environ["DATABRICKS_TOKEN"],
    )
    cursor = connection.cursor()
    # A workspace can choose another zone for its sessions, and a time would
    # then come back as another hour. Every engine here is asked in UTC.
    cursor.execute("SET TIME ZONE 'UTC'")
    use_engine(connection, dialect="spark")
    frames: dict = {}

    def in_utc(value):
        """A time as the clock reads in UTC. A warehouse's own type for one
        carries a zone, and DuckDB's does not."""
        zone = getattr(value, "tzinfo", None)
        if zone is None:
            return value
        if value.utcoffset():
            raise ValueError(f"a time came back outside UTC: {value}")
        return value.replace(tzinfo=None)

    def rows(table) -> list[list[str]]:
        return as_rows([in_utc(v) for v in row] for row in table)

    def frame_rows(frame) -> list[list[str]]:
        """A data frame's rows, where a hole is `NaN`, `NaT` or `None` alike."""
        return rows(frame.astype(object).where(frame.notna(), None).itertuples(index=False))

    def ask(query: str, sentence: str) -> list[list[str]]:
        cursor.execute(query)
        got = rows(cursor.fetchall())
        # The same call with the tables handed over runs on this machine.
        there, here = run(sentence), run(sentence, **frames)
        turned = lambda: frame_rows(run(sentence, **{name: held.iloc[::-1] for name, held in frames.items()}))
        same = list(there.columns) == list(here.columns)
        if same and frame_rows(there) != frame_rows(here) and only_order(sentence, frame_rows(there), frame_rows(here), turned):
            print(f"  tied   {' '.join(sentence.split())[:90]}")
        elif not same or frame_rows(there) != frame_rows(here):
            raise ValueError(f"`run` gave {frame_rows(there)[:2]} there and {frame_rows(here)[:2]} here")
        return got

    totals = [0, 0, 0, 0]
    for fixture in FIXTURES:
        frames.clear()
        frames.update({name: pd.read_csv(fixture / f"{name}.csv") for name in TABLES})
        columns = [_columns_of(frames["sales"]), f"products={_columns_of(frames['products'])}",
                   f"regions={_columns_of(frames['regions'])}"]
        duck = duckdb.connect()
        for name, frame in frames.items():
            duck.register(name, frame)
            view(cursor, name, frame)
        holed = fixture != FIXTURES[0]
        if holed:
            print(f"\nthe same sentences on {fixture.parent.name}/{fixture.name}\n")
        counts = compare(duck, ask, columns, holed, "warehouse", (this, of))
        totals = [a + b for a, b in zip(totals, counts)]

    cursor.close()
    connection.close()
    print("counts", *totals)
    return 1 if totals[1] else 0


def main() -> int:
    try:
        from databricks import sql as dbsql  # noqa: F401
    except ImportError:
        print("databricks-sql-connector is not installed, so the warehouse is unchecked here.")
        print("It is not a required dependency; nothing else in the suite needs it.")
        return 0

    missing = [name for name in NEEDED if not os.environ.get(name)]
    if missing:
        print("no warehouse credentials in the environment, so nothing was checked.")
        print("Missing: " + ", ".join(missing))
        return 0

    if "--part" in sys.argv:
        this, of = sys.argv[sys.argv.index("--part") + 1].split("/")
        return one_part(int(this), int(of))

    def part(this: int) -> subprocess.CompletedProcess:
        return subprocess.run(
            [sys.executable, __file__, "--part", f"{this}/{CONNECTIONS}"],
            capture_output=True, text=True,
        )

    totals, broken = [0, 0, 0, 0], False
    with ThreadPoolExecutor(CONNECTIONS) as pool:
        for done in pool.map(part, range(1, CONNECTIONS + 1)):
            *lines, last = done.stdout.rstrip().splitlines() or [""]
            print("\n".join(lines))
            # A part that stopped early says no counts, and its sentences went
            # unasked, which is a failure and not a smaller corpus.
            if not last.startswith("counts "):
                broken = True
                print(last, done.stderr.strip()[-1500:], sep="\n")
                continue
            totals = [a + int(b) for a, b in zip(totals, last.split()[1:])]

    agreed, disagreed, refused, alike = totals
    print(f"\n{agreed} agreed, {refused} refused as designed, {alike} refused alike on the data with holes, {disagreed} disagreed")
    if broken:
        print("A connection stopped before its share was done, so this is not the whole corpus.")
    return 1 if disagreed or broken else 0


if __name__ == "__main__":
    raise SystemExit(main())
