"""Does the same text mean the same thing in R and in Python?

Run from the repository root::

    GOD_CLI=target/release/god-cli python3 parity/check.py

**This is the check the whole project rests on.** Everything else proves the
grammar works in one language at a time; this proves the claim, which is that a
pipeline written once means the same thing wherever it is read.

Two things are compared for every sentence in the corpus:

1. **The query.** Both launchers should produce byte-identical SQL. There is one
   parser and one backend, so this holds by construction — and it is asserted
   anyway, because "by construction" is a belief until something checks it.
2. **The table.** Same rows, same order, same column order, same values.

The second is where a real disagreement could hide, and there is exactly one
place it could come from: **each launcher decides what its host calls a column's
type**, and that is the only judgement either of them makes. If R reads a column
as text where pandas reads it as a number, the grammar checks two different
sentences and nobody would know. That is what this catches.

The fixture is one CSV read by both, so the two are not comparing different data
and calling it agreement.

**Twice since 2026-10-01: the plain fixture and `parity/holes/`**, the same
tables with a hole in every column, because a missing value is where the hosts
differ most: R's `NA` and pandas' `NaN` reach the engine by different roads, and
a column that is all holes is a different type in each. On the second fixture
the query and the table are compared, and a sentence both refuse on that data
agrees; the native witnesses are about spelling rather than data and run once.

**Several sentences are read at once** (2026-12-22), in processes that each have a
directory of their own and one R, which answers sentence after sentence
(2026-12-26): a sentence asks R up to three times, and to start it for each took
three minutes where the answers take half of one. The report is printed in the
corpus's order.
"""

import atexit
import contextlib
import io
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# **Each run gets its own directory, so two of these can run at once.** They
# could not before: the driver and the sentence under test were written to
# `parity/.driver.R` and `parity/.pipeline.god`, fixed names, so a second run
# overwrote the sentence between the write and the `Rscript` that read it and
# each witness answered the other run's question. Nothing raised. The tables
# simply disagreed — 57 of 75 in the run that found this, and 52 of 75 in the
# one it was racing — which reads exactly like a regression and is not one.
#
# Two runs at once are ordinary, in two terminals or from two suites, so this was
# a live way to lose an afternoon chasing a
# break that did not exist.
#
# It also cannot leave a stray behind in the repository, which is what the fixed
# names were being cleaned up to avoid.
SCRATCH = Path(tempfile.mkdtemp(prefix="god-parity-"))
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

import pandas as pd  # noqa: E402

import god  # noqa: E402

CORPUS = ROOT / "parity" / "corpus.god"
R_CORPUS = ROOT / "parity" / "corpus.R"
PY_CORPUS = ROOT / "parity" / "corpus.py"
# The fixture being read, set for each pass. A third table, `regions`, has a
# key *not* called what `sales` calls it: `regions.area` against
# `sales.region`. That mismatch is the ordinary shape of a schema, and it is the
# only thing that exercises `by [a] is [b]` end to end.
FIXTURES = [ROOT / "parity", ROOT / "parity" / "holes"]
FIXTURE = FIXTURES[0] / "sales.csv"
OTHER = FIXTURES[0] / "products.csv"
REGIONS = FIXTURES[0] / "regions.csv"


def use(fixture: Path) -> None:
    """Read the three tables from this fixture from now on."""
    global FIXTURE, OTHER, REGIONS
    FIXTURE = fixture / "sales.csv"
    OTHER = fixture / "products.csv"
    REGIONS = fixture / "regions.csv"

R_DRIVER = r"""
suppressMessages(pkgload::load_all("r-pkg/god", export_all = FALSE, quiet = TRUE))
folder <- commandArgs(trailingOnly = TRUE)[[1]]
# An empty cell is missing, the way pandas reads it.
holes <- c("", "NA")
answer <- function(fixture, mode) {
  read <- function(name) read.csv(file.path(fixture, paste0(name, ".csv")), stringsAsFactors = FALSE, na.strings = holes)
  sales <- read("sales")
  products <- read("products")
  regions <- read("regions")
  pipeline <- paste(readLines(file.path(folder, "pipeline.god"), warn = FALSE), collapse = "\n")
  if (mode == "native") {
    # The R spelling, evaluated, and asked what it wrote. Nothing runs: the verbs
    # build a sentence and this prints it.
    return(format(eval(parse(text = pipeline))))
  }
  # Only the tables the sentence reads: one passed and never read is warned
  # about, and three tables for every sentence would warn on most of them.
  wanted <- god:::god_needs(pipeline)
  have <- list(sales = sales, products = products, regions = regions)[wanted]
  if (mode == "sql") return(god:::god_call(god:::columns_args(have, wanted[[1]]), pipeline))
  utils::capture.output(write.csv(do.call(run, c(list(pipeline), have)), row.names = FALSE, na = "<missing>"))
}
asked <- file("stdin", "r")
while (length(line <- readLines(asked, n = 1L))) {
  line <- strsplit(line, "\t", fixed = TRUE)[[1]]
  said <- tryCatch(list("ok", answer(line[[1]], line[[2]])), error = function(e) list("stopped", conditionMessage(e)))
  writeLines(enc2utf8(said[[2]]), file.path(folder, "answer.txt"), useBytes = TRUE)
  cat("god answered:", said[[1]], "\n")
  flush(stdout())
}
"""

# The R of this process, which answers one sentence after another.
_R = None


def r(pipeline: str, mode: str) -> str:
    global _R
    if _R is None or _R.poll() is not None:
        driver = SCRATCH / "driver.R"
        driver.write_text(R_DRIVER)
        _R = subprocess.Popen(["Rscript", str(driver), str(SCRATCH)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, text=True, cwd=ROOT)
        atexit.register(_R.kill)
    (SCRATCH / "pipeline.god").write_text(pipeline)
    _R.stdin.write(f"{FIXTURE.parent}\t{mode}\n")
    _R.stdin.flush()
    # What R says besides is shown only where it stops.
    said = []
    for line in _R.stdout:
        if line.startswith("god answered:"):
            text = (SCRATCH / "answer.txt").read_text().strip()
            if line.split()[-1] == "ok":
                return text
            raise RuntimeError(text)
        said.append(line)
    raise RuntimeError("R stopped: " + "".join(said).strip())


def py(pipeline: str, mode: str) -> str:
    sales = pd.read_csv(FIXTURE)
    products = pd.read_csv(OTHER)
    regions = pd.read_csv(REGIONS)
    if mode == "sql":
        from god.run import _columns_args, _needs

        tables = {"sales": sales, "products": products, "regions": regions}
        wanted = _needs(pipeline)
        from god.run import _call

        return _call(_columns_args({k: tables[k] for k in wanted}, wanted[0]), pipeline).strip()
    from god.run import _needs

    # Only the tables the sentence reads, as R's driver passes them: one passed
    # and never read is warned about.
    tables = {"sales": sales, "products": products, "regions": regions}
    answer = god.run(pipeline, **{k: tables[k] for k in _needs(pipeline)})
    return answer.to_csv(index=False, na_rep="<missing>").strip()


def py_native(sentence: str) -> str:
    """The Python spelling, evaluated, and asked what it wrote.

    Nothing runs: the verbs build a sentence and this reads it back. The frame is
    bound to the name `sales` so that the verbs can recover it, which is the one
    thing Python had to solve differently from R.
    """
    scope = dict(vars(god))
    scope["sales"] = pd.read_csv(FIXTURE)
    scope["products"] = pd.read_csv(OTHER)
    scope["regions"] = pd.read_csv(REGIONS)
    return eval(sentence, scope).written()


def canonical(pipeline: str) -> str:
    """A pipeline printed back as the grammar itself.

    Both witnesses go through this before they are compared, so the comparison
    is about **what the sentence means** rather than how it was spaced. The R
    front end parenthesizes defensively and writes one step per line; a person
    writing the text form does neither. Printing both from their plans takes
    that difference out, and cannot hide a real one: the printer is a function of
    the plan, so two plans that differ anywhere print differently.
    """
    sales = pd.read_csv(FIXTURE)
    products = pd.read_csv(OTHER)
    regions = pd.read_csv(REGIONS)
    from god.run import _binary, _columns_of

    result = subprocess.run(
        [
            _binary(),
            "--columns", _columns_of(sales),
            "--columns", f"products={_columns_of(products)}",
            "--columns", f"regions={_columns_of(regions)}",
            "--as", "god",
        ],
        input=pipeline,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip())
    return result.stdout.strip()


def normalize_table(csv: str) -> list[list[str]]:
    """A table as text, with the two hosts' formatting differences taken out.

    R quotes text columns and writes 300 where pandas writes 300.0. Neither is a
    disagreement about the answer, so neither should be reported as one — and
    normalizing here is safe because the values themselves are still compared.

    **Truth values joined that list when `when` arrived**, which was the first
    thing in the corpus to put one in an answer. R writes `TRUE` and pandas
    writes `True`, and both are the same value out of the same query: the engine
    returned a boolean and each driver rendered it in its own language. That is
    the host's business and not the grammar's, exactly as the number formatting
    above is.
    """
    truth = {"TRUE": "yes", "True": "yes", "FALSE": "no", "False": "no"}
    rows = []
    for line in csv.splitlines():
        cells = []
        for cell in line.split(","):
            cell = cell.strip().strip('"')
            if cell in truth:
                cell = truth[cell]
            else:
                try:
                    number = float(cell)
                    cell = f"{number:g}"
                except ValueError:
                    pass
            cells.append(cell)
        rows.append(cells)
    return rows


def sentences(path: Path) -> list[str]:
    """The sentences in a corpus file, with its header comment dropped."""
    out = []
    for chunk in path.read_text().split("\n---\n"):
        body = "\n".join(
            line for line in chunk.splitlines() if not line.lstrip().startswith("#")
        ).strip()
        if body:
            out.append(body)
    return out


def main() -> int:
    # The working directory goes even when a witness dies mid-loop: an exception
    # used to leak the working files past the cleanup at the loop's end, back
    # when they were written into the repository and a leftover was a visible
    # stray in `git status`.
    try:
        return _main()
    finally:
        shutil.rmtree(SCRATCH, ignore_errors=True)


# How many sentences are read at once. Each holds one R and one Python.
AT_ONCE = max(1, min(5, (os.cpu_count() or 1) // 2))


def _own_directory(parent: Path) -> None:
    """Give this process a directory inside the run's, which the run removes."""
    global SCRATCH
    shutil.rmtree(SCRATCH, ignore_errors=True)
    SCRATCH = Path(tempfile.mkdtemp(dir=parent))


def _read(job: tuple) -> tuple[str, tuple[int, int, int]]:
    """One sentence on one fixture: what it printed, and what it counted."""
    fixture, *sentence = job
    use(fixture)
    said = io.StringIO()
    with contextlib.redirect_stdout(said):
        counted = witness(*sentence, fixture != FIXTURES[0])
    return said.getvalue(), counted


def _main() -> int:
    pipelines = sentences(CORPUS)
    r_native = sentences(R_CORPUS)
    py_corpus = sentences(PY_CORPUS)

    # Corpora that have drifted apart would silently test whichever is shortest,
    # and report agreement on the sentences that survived.
    counts = {
        "corpus.god": len(pipelines),
        "corpus.R": len(r_native),
        "corpus.py": len(py_corpus),
    }
    if len(set(counts.values())) != 1:
        print("the corpora disagree on how many sentences there are:")
        for name, count in counts.items():
            print(f"  {name}: {count}")
        return 1

    print(f"{len(pipelines)} sentences, each written four ways\n")

    agreed = 0
    disagreed = 0
    refused = 0

    with ProcessPoolExecutor(AT_ONCE, initializer=_own_directory, initargs=(SCRATCH,)) as pool:
        for fixture in FIXTURES:
            if fixture != FIXTURES[0]:
                print(f"\nthe same sentences on {fixture.relative_to(ROOT)}, query and table\n")
            jobs = [(fixture, i, *each) for i, each in enumerate(zip(pipelines, r_native, py_corpus), 1)]
            for said, (a, d, r_) in pool.map(_read, jobs):
                print(said, end="", flush=True)
                agreed, disagreed, refused = agreed + a, disagreed + d, refused + r_

    print(f"\n{agreed} agreed, {refused} refused alike on the data with holes, {disagreed} disagreed")
    return 1 if disagreed else 0


def witness(i: int, pipeline: str, native: str, native_py: str, holed: bool) -> tuple[int, int, int]:
    """One sentence, every witness: (agreed, disagreed, refused alike)."""
    one_line = " ".join(pipeline.split())
    label = one_line if len(one_line) <= 62 else one_line[:59] + "..."
    try:
        r_sql, py_sql = r(pipeline, "sql"), py(pipeline, "sql")
    except Exception as e:
        print(f"  ERROR  {i:2}. {label}\n         {e}")
        return 0, 1, 0
    # **A query both refuse on this data agrees**, a `widen` with a
    # missing name, as long as the two refusals are the same words.
    try:
        r_table = r(pipeline, "table")
    except Exception as e:
        r_table = e
    try:
        py_table = py(pipeline, "table")
    except Exception as e:
        py_table = e
    if isinstance(r_table, Exception) or isinstance(py_table, Exception):
        said = [str(t).strip() if isinstance(t, Exception) else None for t in (r_table, py_table)]
        # **The whole refusal, word for word.** This compared the first sixty
        # characters, found anywhere in R's report, and so counted the `widen`
        # guard alike while R wrapped it in three of its driver's lines and
        # Python in one. The installed packages showed it on 2026-10-27; this could not.
        if holed and all(said) and said[0] == said[1]:
            print(f"  refused alike {i:2}. {label}")
            return 0, 0, 1
        print(f"  ERROR  {i:2}. {label}\n         R: {said[0]}\n         Py: {said[1]}")
        return 0, 1, 0
    if not holed:
        try:
            written = r(native, "native")
            written_py = py_native(native_py)
        except Exception as e:
            print(f"  ERROR  {i:2}. {label}\n         {e}")
            return 0, 1, 0

    if r_sql != py_sql:
        print(f"  QUERY  {i:2}. {label}\n      R: {r_sql}\n     Py: {py_sql}")
        return 0, 1, 0

    if normalize_table(r_table) != normalize_table(py_table):
        print(f"  TABLE  {i:2}. {label}")
        print("         R  |", " / ".join(",".join(row) for row in normalize_table(r_table)))
        print("         Py |", " / ".join(",".join(row) for row in normalize_table(py_table)))
        return 0, 1, 0

    if not holed:
        # The third and fourth witnesses. The text arrives at the plan by
        # being parsed; each native form arrives by being built, in a
        # different language, by a translator written separately. None can
        # borrow another's answer, so agreement is evidence rather than
        # tautology.
        want = canonical(pipeline)
        got_r = canonical(written)
        got_py = canonical(written_py)
        if want != got_r or want != got_py:
            print(f"  NATIVE {i:2}. {label}")
            print("         text |", " ".join(want.split()))
            if got_r != want:
                print("         R    |", " ".join(got_r.split()))
            if got_py != want:
                print("         Py   |", " ".join(got_py.split()))
            return 0, 1, 0

    print(f"  ok     {i:2}. {label}")
    return 1, 0, 0


if __name__ == "__main__":
    sys.exit(main())
