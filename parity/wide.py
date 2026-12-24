"""A table's own kind of whole number is no part of the answer.

R keeps a whole number in 32 bits and pandas in 64, a database keeps one in 8, 16
or 32, and some keep one that has nothing below 0. DuckDB works each out in the
kind it finds and stops where the result does not fit, so `[price] * [quantity]`
stopped in R and answered in Python (2026-12-24). Spark without ANSI does not
stop: it answered -1,794,967,296.

So every sentence of the corpus is asked twice, once of the tables in 64 bits and
once of the same numbers in a narrow kind, and the two answers are compared. The
numbers are made large enough that most arithmetic passes the kind they are in,
and the count of sentences that needed a wide query is printed: a run where it is
0 has tested nothing.

    python3 parity/wide.py            # from Python and from R, about a minute
    python3 parity/wide.py --grid     # every function in every seat, about a minute
    python3 parity/wide.py --spark    # on Spark, where nothing stops
"""

import os
import subprocess
import sys
import tempfile
import warnings
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "parity"))
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

from spark import CORPUS, FIXTURES, TABLES, as_rows, compare, sentences  # noqa: E402

# What the corpus does not say, because it was written over small numbers.
MORE = [
    "sales then add [x] as [revenue] * [cost]",
    "sales then add [x] as [cost] - [revenue]",
    "sales then add [x] as 0 - [revenue]",
    "sales then add [x] as [revenue] + [cost] + [revenue]",
    "sales then keep where [revenue] * 3 > 100 then sort [revenue], [cost]",
    "sales then summarize [x] as largest([revenue]) by [region] then add [y] as [x] * 2",
    "sales then summarize [x] as total([revenue] * 2) by [region]",
    "sales then rename [amount] as [revenue] then add [y] as [amount] * 5",
    "sales then add [n] as when([revenue] > 200, 50000, otherwise 40000) then add [y] as [n] * [n]",
    "sales then add [n] as 60000 then add [y] as [n] * [n]",
    "sales then add [y] as 1000 * 60 * 60 * 24 * 30",
    "sales then add [y] as [revenue] / (1000 * 60 * 60 * 24 * 30)",
    "sales then add [y] as characters([product]) * 1000000000",
    "sales then add [y] as year(to_date([ordered_on])) then add [z] as [y] * 3000000",
    "sales then sort [ordered_on] then add [y] as [revenue] - previous([revenue])",
    "sales then add [y] as rank([revenue]) * 2000000000",
    "sales then add [y] as remainder([revenue], 7) * [revenue]",
    "sales then add [y] as total(where kind is \"number\")",
    "sales then add_rows sales then add [y] as [cost] * [revenue]",
    "sales then add [y] as first_present([cost], 0) * [revenue]",
]

# Each kind, and the most a number in it is made: the narrowest DuckDB, pandas and
# a database share, the one R has, and the one with nothing below 0.
KINDS = {"Int16": 30_000, "Int32": 2_000_000_000, "UInt8": 250, "UInt32": 4_000_000_000}


def in_kind(frame, kind: str):
    """The frame with its whole numbers in one kind, and the same in 64 bits."""
    import pandas as pd

    whole = [c for c in frame.columns if pd.api.types.is_numeric_dtype(frame[c])]
    wide, narrow = frame.copy(), frame.copy()
    for c in whole:
        grown = (frame[c] / frame[c].max() * KINDS[kind]).round()
        wide[c], narrow[c] = grown.astype("Int64"), grown.astype(kind)
    return wide, narrow


def told(answer) -> object:
    if isinstance(answer, str):
        return answer
    return list(answer.columns), as_rows(answer.astype(object).where(answer.notna(), None).itertuples(index=False))


def in_python(kind: str) -> tuple[str, int, int, int, list[str]]:
    """The corpus and the rest in one kind: agreed, refused alike, asked wide, and
    what differed."""
    import pandas as pd

    import god
    from god import run

    warnings.simplefilter("ignore")
    asked = []
    call = god.run.__globals__["_call"]
    god.run.__globals__["_call"] = lambda args, pipeline: (asked.append(1) if "--wide" in args else None, call(args, pipeline))[1]

    def ask(sentence, tables):
        try:
            return told(run(sentence, **tables))
        except Exception as refusal:  # noqa: BLE001
            return str(refusal)

    agreed, alike, found = 0, 0, []
    for fixture in FIXTURES:
        both = {name: in_kind(pd.read_csv(fixture / f"{name}.csv"), kind) for name in TABLES}
        for sentence in sentences(CORPUS) + MORE:
            wide, narrow = (ask(sentence, {name: pair[k] for name, pair in both.items()}) for k in (0, 1))
            if isinstance(wide, str) and isinstance(narrow, str):
                alike += 1
            elif wide == narrow:
                agreed += 1
            else:
                found.append(f"{kind} {' '.join(sentence.split())[:90]}\n        64 bits: {str(wide)[:230]}\n        narrow : {str(narrow)[:230]}")
    return f"Python, {kind}", agreed, alike, len(asked), found


# R has one whole number, of 32 bits, and one that is not whole, of 64.
R_ASKS = r"""
args <- commandArgs(trailingOnly = TRUE)
suppressMessages(pkgload::load_all("r-pkg/god", export_all = FALSE, quiet = TRUE))
asked <- 0L
call <- god:::god_call
counted <- function(args, pipeline) {
  if ("--wide" %in% args) asked <<- asked + 1L
  call(args, pipeline)
}
utils::assignInNamespace("god_call", counted, "god")
chunks <- strsplit(paste(readLines(args[[1]]), collapse = "\n"), "\n---\n", fixed = TRUE)[[1]]
ask <- function(sentence, tables) {
  suppressMessages(suppressWarnings(tryCatch(do.call(god::run, c(list(sentence), tables)), error = conditionMessage)))
}
plain <- function(answer) {
  for (j in which(vapply(answer, is.numeric, logical(1)))) answer[[j]] <- as.double(answer[[j]])
  answer
}
agreed <- alike <- 0L
for (fixture in args[-1]) {
  wide <- lapply(c(sales = "sales", products = "products", regions = "regions"), function(name) {
    table <- utils::read.csv(file.path(fixture, paste0(name, ".csv")), stringsAsFactors = FALSE, na.strings = c("", "NA"))
    for (j in which(vapply(table, is.numeric, logical(1)))) {
      table[[j]] <- round(table[[j]] / max(table[[j]], na.rm = TRUE) * 2e9)
    }
    table
  })
  narrow <- lapply(wide, function(table) {
    for (j in which(vapply(table, is.double, logical(1)))) table[[j]] <- as.integer(table[[j]])
    table
  })
  for (sentence in chunks) {
    one <- ask(sentence, wide)
    other <- ask(sentence, narrow)
    if (is.character(one) && is.character(other)) {
      alike <- alike + 1L
    } else if (is.data.frame(one) && is.data.frame(other) && isTRUE(all.equal(plain(one), plain(other), tolerance = 1e-12))) {
      agreed <- agreed + 1L
    } else {
      cat("DIFFER ", gsub("[[:space:]]+", " ", substr(sentence, 1, 90)), "\n")
      cat("        64 bits: ", substr(paste(utils::capture.output(utils::str(one)), collapse = " "), 1, 230), "\n")
      cat("        narrow : ", substr(paste(utils::capture.output(utils::str(other)), collapse = " "), 1, 230), "\n")
    }
  }
}
cat(sprintf("COUNTS %d %d %d\n", agreed, alike, asked))
"""


def in_r(_: str) -> tuple[str, int, int, int, list[str]]:
    with tempfile.TemporaryDirectory(prefix="god-wide-") as place:
        driver, corpus = Path(place) / "asks.R", Path(place) / "corpus.god"
        driver.write_text(R_ASKS)
        corpus.write_text("\n---\n".join(sentences(CORPUS) + MORE))
        done = subprocess.run(
            ["Rscript", str(driver), str(corpus), *map(str, FIXTURES)], cwd=ROOT, capture_output=True, text=True)
    lines = done.stdout.splitlines()
    counts = next((line.split()[1:] for line in lines if line.startswith("COUNTS ")), None)
    if counts is None:
        return "R, its whole numbers", 0, 0, 0, ["R did not finish: " + done.stderr.strip()[-600:]]
    text = "\n".join(line for line in lines if not line.startswith("COUNTS "))
    return "R, its whole numbers", *map(int, counts), [part.strip() for part in text.split("DIFFER ")[1:]]


def in_seats(bodies: list[str]) -> tuple[str, int, int, int, list[str]]:
    """Sentences `grid.py` builds: the wide query over narrow columns, held to the
    plain one over the same numbers in 64 bits."""
    import duckdb

    import grid
    import printed

    warnings.simplefilter("ignore")
    described = grid.COLUMNS.replace("revenue:number,cost:number", "revenue:narrow-number,cost:narrow-number")
    agreed, alike, found = 0, 0, []
    queries = [(b, printed.render(b, "sql", [grid.COLUMNS]), printed.render(b, "sql", [described], ["--wide"])) for b in bodies]
    for holed in (False, True):
        frame = grid.table(holed)
        tables = {}
        for kind in ("Int64", "Int32"):
            tables[kind] = frame.copy()
            for c in ("revenue", "cost"):
                tables[kind][c] = (frame[c] * 1_000).astype(kind)
        duck = duckdb.connect()
        duck.execute("SET threads = 1")
        for body, plain, wide in queries:
            if not plain:
                continue
            answers = []
            for kind, query in (("Int64", plain), ("Int32", wide)):
                duck.register("sales", tables[kind])
                answers.append(grid.attempt(lambda: duck.sql(query).df()))
            one, other = answers
            if isinstance(one, Exception) and isinstance(other, Exception):
                alike += 1
                continue
            how = ("stops in 64 bits", str(one)[:110]) if isinstance(one, Exception) else grid.differs(one, other)
            if how:
                found.append(f"{body}\n        {how[0]}: {how[1]}")
            else:
                agreed += 1
    return "built", agreed, alike, agreed, found


def on_spark() -> int:
    """The corpus on Spark without ANSI, over narrow columns, held to DuckDB over 64
    bits. **Nothing stops there**, so a number that did not fit is a wrong answer."""
    try:
        from pyspark.sql import SparkSession
    except ImportError:
        print("SKIP: pyspark is not installed, so nothing was asked of Spark, and a skip is not a pass.")
        return 0
    import duckdb
    import pandas as pd
    from pyspark.sql.types import IntegerType, LongType, ShortType, StructField, StructType

    from god.run import _columns_of
    from spark import spark_schema

    os.environ.setdefault("PYSPARK_PYTHON", sys.executable)
    session = (
        SparkSession.builder.master("local[2]").appName("god-wide")
        .config("spark.ui.enabled", "false").config("spark.sql.shuffle.partitions", "1")
        .config("spark.sql.ansi.enabled", "false")
        .config("spark.sql.warehouse.dir", tempfile.mkdtemp(prefix="god-spark-"))
        .getOrCreate()
    )
    session.sparkContext.setLogLevel("OFF")
    total = [0, 0, 0, 0]
    # Days are added to a date in some, and a thousand million of them pass the
    # year 9999, where Spark's rows cannot be read here. The narrower kind has them.
    corpora = {kind: Path(tempfile.mkdtemp(prefix="god-wide-")) / "corpus.god" for kind in ("Int32", "Int16")}
    for kind, corpus in corpora.items():
        corpus.write_text("\n---\n".join(s for s in sentences(CORPUS) + MORE if kind == "Int16" or "days_after" not in s))
    for kind, held in (("Int32", IntegerType()), ("Int16", ShortType())):
        both = {name: in_kind(pd.read_csv(FIXTURES[0] / f"{name}.csv"), kind) for name in TABLES}
        columns = [("" if name == "sales" else f"{name}=") + _columns_of(narrow) for name, (_, narrow) in both.items()]
        duck = duckdb.connect()
        for name, (wide, narrow) in both.items():
            duck.register(name, wide)
            schema = StructType([StructField(f.name, held if f.dataType == LongType() else f.dataType, True)
                                 for f in spark_schema(narrow)])
            ready = narrow.astype(object).where(narrow.notna(), None)
            session.createDataFrame(ready, schema=schema).createOrReplaceTempView(name)
        counts = compare(duck, lambda query, _: as_rows([tuple(r) for r in session.sql(query).collect()]),
                         columns, True, corpus=corpora[kind])
        total = [a + b for a, b in zip(total, counts)]
    session.stop()
    print(f"\n{total[0]} agreed, {total[2]} refused as designed, {total[3]} refused alike, {total[1]} disagreed")
    return 1 if total[1] else 0


def main() -> int:
    if "--spark" in sys.argv:
        return on_spark()
    cores = max(1, (os.cpu_count() or 4) // 2)
    with ProcessPoolExecutor(cores) as pool:
        if "--grid" in sys.argv:
            import grid

            bodies = [body for _, body in grid.sentences()]
            each = list(pool.map(in_seats, [bodies[n::cores] for n in range(cores)]))
            done = [("built", *(sum(part[k] for part in each) for k in (1, 2, 3)), [line for part in each for line in part[4]])]
        else:
            from_r = pool.submit(in_r, "")
            done = [*pool.map(in_python, KINDS), from_r.result()]
    wrong = 0
    for who, agreed, alike, wide, found in done:
        print(f"{who}: {agreed} agreed, {alike} refused alike, {len(found)} differed, {wide} wide queries")
        for line in found[:12]:
            print("  DIFFER", line)
        wrong += len(found) + (wide == 0)
    return 1 if wrong else 0


if __name__ == "__main__":
    raise SystemExit(main())
