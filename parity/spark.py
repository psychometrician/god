"""The same corpus, run on DuckDB and on Spark, with the two tables compared.

**This is what makes the multi-engine claim true rather than promised.** Every
other check in this directory proves the two *hosts* agree; this one proves the
two *engines* do. It is the same argument one level down: a sentence that means
one thing on a laptop and another on a cluster is worse than a sentence that
refuses, because nobody notices.

**It compares rows, never queries.** That is not a style preference here, it is
the finding that produced this file. `SELECT "region" FROM t` parses on Spark,
runs, returns the right number of rows, and every value in it is the text
`'region'` rather than the column, because Spark reads a double-quoted name as a
string. A check that asked "did the query run" would have passed while the
answer was wrong in every cell.

It needs pyspark and a JVM, which most machines will not have. It skips cleanly
when they are missing rather than failing, the way the sibling check does.

**Twice since 2026-10-01: the plain fixture and `parity/holes/`**, the same
tables with a hole in every column. A hole is where two engines' defaults part:
the first run on it found Spark joining nothing into an empty text where DuckDB
answers missing. A query both engines refuse on that data, a `widen` with a
missing name, agrees.

    python3 parity/spark.py
"""

import math
import os
import re
import subprocess
import tempfile
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

CORPUS = Path(__file__).parent / "corpus.god"
FIXTURES = [Path(__file__).parent, Path(__file__).parent / "holes"]
TABLES = ("sales", "products", "regions")

# The sentences in the corpus a dialect is *expected* to turn away, each with
# the reason. An entry here is a decision on file, not a known bug: it says the
# engine cannot express what the sentence means, and that saying so is right.
# Every one today is a `widen` that takes its new columns from the data.
EXPECTED_REFUSALS: dict[str, str] = {
    # Spark's pivot is asked for its columns before it runs, and these take
    # theirs from the data, so the Spark dialect refuses them and says to
    # name them with `giving`. DuckDB works the list out itself.
    "sales then drop_missing [product] then widen name [product], value row_count() by [region]":
        "Spark has to be told which columns a widen makes",
    "sales then drop_missing [product] then widen name [product], value round_below(average([cost])) by [region]":
        "Spark has to be told which columns a widen makes",
    # The two that hold the order of columns named from numbers to the query's.
    "sales then drop_missing [cost] then widen name \"c{cost}\", value total([revenue]) by [region]":
        "Spark has to be told which columns a widen makes",
    "sales then drop_missing [cost] then widen name [cost], value total([revenue]) by [region]":
        "Spark has to be told which columns a widen makes",
    # And the one that holds a column named from a date to the query's text.
    "sales then add [day] as to_date([ordered_on]) then drop_missing [day] then widen name [day], value total([revenue]) by [region]":
        "Spark has to be told which columns a widen makes",
}


# After one of these a row stands where the reader's own tables have it, and a table in a database has
# no order to keep. The others put their rows in an order of their own, which every engine gives back.
BROUGHT = {"join", "add_rows", "add_combinations"}
ORDERED = {"sort", "summarize", "widen", "drop_duplicates", "lengthen"}


def ends_unsorted(sentence: str) -> bool:
    """Whether the rows come back in an order that the engine chooses, so that they are compared as a set."""
    steps = [step for step in re.findall(r"\bthen\s+(\w+)", sentence) if step in BROUGHT | ORDERED]
    return bool(steps) and steps[-1] in BROUGHT


def sentences(path: Path) -> list[str]:
    """The sentences in a corpus file, read the way `check.py` reads them.

    Comment lines are dropped here too: three harnesses reading one file three
    ways is how a comment in the corpus would break two of them and not the
    third.
    """
    out = []
    for chunk in path.read_text().split("\n---\n"):
        body = "\n".join(
            line for line in chunk.splitlines() if not line.lstrip().startswith("#")
        ).strip()
        if body:
            out.append(body)
    return out


def compile_to(pipeline: str, backend: str, columns: list[str]) -> tuple[bool, str]:
    """The query, or the refusal. Both are answers."""
    from god.run import _binary

    args = [_binary()]
    for c in columns:
        args += ["--columns", c]
    args += ["--as", backend]
    done = subprocess.run(args, input=pipeline, capture_output=True, text=True)
    if done.returncode != 0:
        return False, done.stderr.strip()
    # An assumption is printed on stderr and is not part of the query.
    return True, done.stdout.strip()


def as_rows(frame) -> list[list[str]]:
    """A table as text, so two engines are compared on values rather than types.

    DuckDB hands back a numpy int64 where Spark hands back a Python int, and a
    test that failed on that would be reporting on the drivers rather than on
    the grammar.
    """
    out = []
    for row in frame:
        out.append([_scalar(v) for v in row])
    return out


def only_order(sentence: str, there: list[list[str]], here: list[list[str]], upside_down) -> bool:
    """Whether two answers hold the same rows, in an order that the sentence leaves open.

    A row that ties on a ``sort`` stays where the reader's own table has it, and a table in a
    database has no order to keep. ``upside_down`` is this sentence's answer from the reader's
    tables with their last row first. Where that is in another order too, the sentence settles none.
    """
    return sorted(there) == sorted(here) and (ends_unsorted(sentence) or upside_down() != here)


def _scalar(v) -> str:
    if v is None:
        return "missing"
    # **Twelve significant digits.** A logarithm is not rounded the same way
    # by every maths library: Spark's `log2(100)` is 6.643856189774725 and
    # DuckDB's 6.643856189774724, one unit in the last place (2026-11-14),
    # and at fifteen digits the two still round apart, ...472 and ...473. That
    # is the libraries', and no dialect's spelling makes a difference so small;
    # twelve digits keep every one a spelling could.
    if isinstance(v, float) and math.isfinite(v):
        return str(int(v)) if v == int(v) else f"{v:.12g}"
    if isinstance(v, float):
        return str(v)
    try:
        import decimal

        if isinstance(v, decimal.Decimal):
            return _scalar(float(v))
    except ImportError:
        pass
    return str(v)


def main() -> int:
    try:
        from pyspark.sql import SparkSession
    except ImportError:
        print("pyspark is not installed, so the Spark dialect is unchecked here.")
        print("It is not a required dependency; nothing else in the suite needs it.")
        return 0

    os.environ.setdefault("PYSPARK_PYTHON", sys.executable)
    spark = (
        SparkSession.builder.master("local[1]")
        .appName("god-parity")
        .config("spark.ui.enabled", "false")
        .config("spark.sql.shuffle.partitions", "1")
        # **Spark writes a warehouse directory wherever it is started**, so without
        # this a `spark-warehouse/` folder appears at the repository root every time
        # the suite runs. The root ignore file is an allowlist, so git never showed
        # it and it simply accumulated. Nothing in it is worth keeping: these
        # harnesses register temporary views and never save a table.
        .config("spark.sql.warehouse.dir", tempfile.mkdtemp(prefix="god-spark-"))
        .getOrCreate()
    )
    spark.sparkContext.setLogLevel("ERROR")

    agreed = disagreed = refused = alike = 0
    for fixture in FIXTURES:
        a, d, r, b = run_fixture(spark, fixture, fixture != FIXTURES[0])
        agreed, disagreed, refused, alike = agreed + a, disagreed + d, refused + r, alike + b

    spark.stop()
    print(f"\n{agreed} agreed, {refused} refused as designed, {alike} refused alike on the data with holes, {disagreed} disagreed")
    return 1 if disagreed else 0


def run_fixture(spark, fixture: Path, holed: bool) -> tuple[int, int, int, int]:
    """The corpus on one fixture: (agreed, disagreed, refused, refused alike)."""
    import duckdb
    import pandas as pd
    from god.run import _columns_of

    frames = {name: pd.read_csv(fixture / f"{name}.csv") for name in TABLES}
    columns = [_columns_of(frames["sales"]), f"products={_columns_of(frames['products'])}",
               f"regions={_columns_of(frames['regions'])}"]
    duck = duckdb.connect()
    for name, frame in frames.items():
        duck.register(name, frame)
        # **A hole reaches Spark as a null**, and pandas holds a missing
        # number as NaN, which Spark keeps as a number of its own. So every
        # hole is handed over as `None`.
        ready = frame.astype(object).where(frame.notna(), None)
        spark.createDataFrame(ready, schema=spark_schema(frame)).createOrReplaceTempView(name)
    if holed:
        print(f"\nthe same sentences on {fixture.parent.name}/{fixture.name}\n")

    def ask(query: str, sentence: str) -> list[list[str]]:
        return as_rows([tuple(r) for r in spark.sql(query).collect()])

    return compare(duck, ask, columns, holed)


def compare(duck, ask, columns: list[str], holed: bool, engine: str = "spark",
            part: tuple[int, int] = (1, 1), corpus: Path = CORPUS) -> tuple[int, int, int, int]:
    """The corpus on DuckDB and on another engine, which `ask` puts a query to.

    `warehouse.py` calls this too. It had a copy of its own until 2026-12-23,
    and the copy stopped running the day this file learned a second fixture.
    """
    this, of = part
    agreed = disagreed = refused = alike = 0
    for n, sentence in enumerate(sentences(corpus), 1):
        if n % of != this % of:
            continue
        short = " ".join(sentence.split())[:58]
        ok_duck, duck_text = compile_to(sentence, "sql", columns)
        ok_spark, spark_text = compile_to(sentence, "spark", columns)

        if not ok_spark:
            if sentence in EXPECTED_REFUSALS:
                refused += 1
                print(f"  refused{n:4d}. {short}...  ({EXPECTED_REFUSALS[sentence]})")
            else:
                disagreed += 1
                print(f"  {engine.upper()} REFUSED {n}. {short}\n        {spark_text}")
            continue
        if not ok_duck:
            disagreed += 1
            print(f"  DUCKDB REFUSED {n}. {short}\n        {duck_text}")
            continue

        try:
            want = as_rows(duck.execute(duck_text).fetchall())
        except Exception as e:  # noqa: BLE001
            want = e
        try:
            got = ask(spark_text, sentence)
        except Exception as e:  # noqa: BLE001
            got = e
        if isinstance(want, Exception) and isinstance(got, Exception) and holed:
            alike += 1
            print(f"  refused alike {n:4d}. {short}...")
            continue
        if isinstance(want, Exception):
            disagreed += 1
            print(f"  DUCKDB FAILED {n}. {short}\n        {want}")
            continue
        if isinstance(got, Exception):
            disagreed += 1
            print(f"  {engine.upper()} FAILED {n}. {short}\n        {' '.join(str(got).split())[:150]}")
            continue

        if want == got or (ends_unsorted(sentence) and sorted(want) == sorted(got)):
            agreed += 1
            print(f"  ok     {n:4d}. {short}...")
        else:
            disagreed += 1
            print(f"  DIFFER {n:4d}. {short}")
            print(f"        duckdb: {want[:3]}")
            print(f"        {engine}: {got[:3]}")

    return agreed, disagreed, refused, alike


def spark_schema(frame):
    """The frame's columns as Spark types, so a column with a hole keeps its kind.

    Inferring from `None` and Python objects reads a whole number column with a
    hole as a long and a text column as a string, which is right; one that is
    all holes it cannot infer at all, so the kinds are said.
    """
    from pyspark.sql.types import DoubleType, LongType, StringType, StructField, StructType
    import pandas as pd

    fields = []
    for name, dtype in frame.dtypes.items():
        if pd.api.types.is_integer_dtype(dtype):
            kind = LongType()
        elif pd.api.types.is_float_dtype(dtype):
            kind = DoubleType()
        else:
            kind = StringType()
        fields.append(StructField(str(name), kind, True))
    return StructType(fields)


if __name__ == "__main__":
    raise SystemExit(main())
