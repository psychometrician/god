"""Does the same text mean the same thing in Julia?

Run from the repository root::

    python3 parity/julia.py            # everything, about 25 seconds
    python3 parity/julia.py --words    # the vocabulary and the tables, which the Python suite runs

`check.py` holds R and Python to one answer. This holds Julia to Python's, so the
three agree. Every sentence of the corpus is read on both fixtures, the plain one and
`parity/holes/`, and two things are compared:

1. **The query**, byte for byte. It is the same when Julia describes a table to the
   engine as Python does, which is the one thing each language decides for itself.
2. **The table**: the same rows, in the same order, with the same columns and values.
   Where both refuse, the two refusals are compared word for word.

**And `corpus.jl`, the same sentences built from Julia's verbs**: each must build the
sentence that Python's verbs build, character for character, and answer with the table
that the text form answers with. A refusal has to be the text form's as well, word for
word, with its examples written in Julia.

**And the vocabulary**: every word that Python exports is there in Julia, and every
argument behind the first goes in by the name that it has in Python.

**And the book's tables**: `god_table` gives the same columns and values in both.

One Julia process reads the whole corpus, because starting Julia takes longer than a
sentence does, and the two fixtures are read at once. Without Julia this says so, and a skip is not a pass.
"""

import inspect
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path

import check
import god
import pandas as pd
from check import CORPUS, FIXTURES, PY_CORPUS, ROOT, normalize_table, py, py_native, sentences, use
from god.run import _needs, _query

JL_CORPUS = ROOT / "parity" / "corpus.jl"

# What Python has and Julia has not, each with its reason.
PYTHON_ONLY = {
    "Expr": "the type of a column's expression, which a reader in Julia never names",
}


def julia(fixture: Path | None, scratch: Path) -> tuple[list, list, dict, str]:
    """For each sentence of both corpora: its query or what it built, and its table or its
    refusal. For each word, the arguments it takes by name, or `None` where it is missing.
    And the book's tables."""
    out = scratch / "answers.txt"
    done = subprocess.run(
        ["julia", "--startup-file=no", f"--project={ROOT / 'jl-pkg' / 'GrammarOfData'}",
         str(ROOT / "parity" / "julia_driver.jl"), str(fixture or "-"), str(out), ",".join(god.__all__)],
        capture_output=True, text=True, cwd=ROOT,
    )
    if done.returncode:
        raise RuntimeError(done.stderr.strip()[:3000])
    *corpora, words, tables = out.read_text().split("\x1c\n")
    read = [[answer_of(each) for each in corpus.split("\x1f\n")[:-1]] for corpus in corpora]
    known = {}
    for line in words.splitlines():
        word, there, arguments = line.split("\t")
        known[word] = set(arguments.split(",")) if there == "true" else None
    return *(read or ([], [])), known, tables


def other_tables(theirs: str) -> list[str]:
    """Each column of the book's tables that Julia reads as something else."""
    def told(value) -> str:
        return "<missing>" if pd.isna(value) else str(value)

    def alike(column, kind: str, got: list[str]) -> bool:
        number = pd.api.types.is_numeric_dtype(column) and column.dtype != bool
        # A column of whole numbers with one missing is a column of decimals in pandas.
        as_read = (lambda v: v if v == "<missing>" else float(v)) if number else str
        return number == (kind == "number") and [as_read(told(v)) for v in column] == [as_read(v) for v in got]

    read = {}
    for name, column, *values in (line.split("\x1f") for line in theirs.split("\x1e") if line.strip()):
        read.setdefault(name, {})[column] = values
    wrong, home = [], Path.cwd()
    os.chdir(ROOT / "book")
    try:
        for name in sorted(path.stem for path in Path("data").glob("*.csv")):
            table, got = god.god_table(name), read.get(name, {})
            if list(table.columns) != list(got):
                wrong.append(f"  `{name}` has {list(table.columns)} in Python and {list(got)} in Julia")
                continue
            wrong += [f"  `{name}`, column `{column}` is not what Python reads" for column in table.columns
                      if not alike(table[column], got[column][0], got[column][1:])]
    finally:
        os.chdir(home)
    return wrong


def not_in_julia(known: dict) -> list[str]:
    """Each word of Python's that Julia lacks, and each argument by name."""
    missed = []
    for word in god.__all__:
        if known[word] is None or word in PYTHON_ONLY:
            if (known[word] is None) != (word in PYTHON_ONLY):
                missed.append(f"  `{word}` is in {'Python' if known[word] is None else 'both, and is listed as only in Python'}")
            continue
        value = getattr(god, word)
        if not inspect.isfunction(value) or word == "show_as":
            continue
        # The first argument goes by its place alone in Julia, and so do both dates of `days_between`, whose second is
        # called `end`: that word closes a block there.
        named = [p.name for i, p in enumerate(inspect.signature(value).parameters.values())
                 if p.kind in (p.POSITIONAL_OR_KEYWORD, p.KEYWORD_ONLY) and (i > 0 and word != "days_between" or p.default is not p.empty)
                 and p.name not in ("pipeline", "column", "text", "connection")]
        missed += [f"  `{word}({name} = )` is in Python only" for name in named if name not in known[word]]
    return missed


def answer_of(each: str) -> tuple[str, str | None, str | None]:
    said, _, answer = each.rpartition("\x1e\n")
    refused = answer.startswith("\x1d")
    return said.strip(), None if refused else answer.strip(), answer[1:].strip() if refused else None


def refused_by_design() -> list[bool]:
    """Which sentences of `corpus.jl` say `# refused`, in its order."""
    chunks = [c for c in JL_CORPUS.read_text().split("\n---\n")
              if any(line.strip() and not line.lstrip().startswith("#") for line in c.split("\n"))]
    return [any(line.startswith("# refused") for line in c.split("\n")) for c in chunks]


def compared(fixture: Path) -> tuple[dict, list[str]]:
    """Both corpora on one fixture: how many of each outcome, and every difference."""
    use(fixture)
    counts = {"agreed": 0, "refused alike": 0, "refused in Julia": 0, "differed": 0}
    differences = []

    def note(place: str, sentence: str, said: str) -> None:
        counts[said if said in counts else "differed"] += 1
        if said not in counts:
            differences.append(f"  {fixture.name} {place} {' '.join(sentence.split())[:90]}\n{said}")

    try:
        # Python works its own answers out while Julia works out Julia's.
        with tempfile.TemporaryDirectory(prefix="god-julia-") as scratch, ThreadPoolExecutor(1) as beside:
            asked = beside.submit(julia, fixture, Path(scratch))
            pipelines = sentences(CORPUS)
            wanted = [python(each) for each in pipelines]
            answered, built, known, tables = asked.result()
        for i, (pipeline, want, got) in enumerate(zip(pipelines, wanted, answered, strict=True), 1):
            note(f"{i:3}.", pipeline, one(want, got))
        if fixture == FIXTURES[0]:
            missed = not_in_julia(known) + other_tables(tables)
            counts["differed"] += len(missed)
            differences += missed
        lines = zip(pipelines, sentences(PY_CORPUS), refused_by_design(), answered, built, strict=True)
        for i, (pipeline, theirs, by_design, text, ours) in enumerate(lines, 1):
            note(f"{i:3}. as Julia writes it:", theirs, spelled(pipeline, theirs, by_design, text, ours))
    finally:
        shutil.rmtree(check.SCRATCH, ignore_errors=True)
    return counts, differences


def python(pipeline: str) -> tuple[str, str | None, str | None]:
    """The query and the table, or the refusal, as `julia` gives them."""
    sql = py(pipeline, "sql")
    try:
        return sql, py(pipeline, "table"), None
    except Exception as e:
        return sql, None, str(e).strip()


def told_in_julia(pipeline: str) -> str:
    """What a reader in Julia is told where this sentence is refused."""
    reads = _needs(pipeline)
    try:
        _query(pipeline, {name: pd.read_csv(check.FIXTURE.parent / f"{name}.csv") for name in reads}, reads[0], reads, "julia")
    except Exception as e:
        return str(e).strip()
    return "nothing, because it was answered"


def main() -> int:
    if shutil.which("julia") is None:
        print("SKIPPED: Julia is not installed, so nothing was compared")
        return 0
    if "--words" in sys.argv[1:]:
        with tempfile.TemporaryDirectory(prefix="god-julia-") as scratch:
            known, tables = julia(None, Path(scratch))[2:]
        missed = not_in_julia(known) + other_tables(tables)
        print("\n".join(missed) or f"Julia has every word and every argument of {len(god.__all__)}, but {len(PYTHON_ONLY)} "
              f"with a reason, and reads {len(list((ROOT / 'book' / 'data').glob('*.csv')))} tables of the book alike")
        return 1 if missed else 0
    with ProcessPoolExecutor(len(FIXTURES)) as pool:
        found = list(pool.map(compared, FIXTURES))
    for _, differences in found:
        print("\n".join(differences), end="\n" if differences else "")
    counts = {said: sum(each[said] for each, _ in found) for said in found[0][0]}
    print(f"{counts['agreed']} agreed, {counts['refused alike']} refused alike, "
          f"{counts['refused in Julia']} refused in Julia by design, {counts['differed']} differed")
    return 1 if counts["differed"] else 0


def one(want: tuple, got: tuple) -> str:
    (their_sql, expected, words), (sql, table, refused) = want, got
    if their_sql != sql:
        return f"       query, Python: {their_sql}\n       query, Julia:  {sql}"
    if words is not None:
        return "refused alike" if words == refused else f"       Python refused: {words}\n       Julia: {refused or table}"
    if refused is not None:
        return f"       Julia refused: {refused}\n       Python: {expected[:300]}"
    ours, theirs = normalize_table(table), normalize_table(expected)
    if ours == theirs:
        return "agreed"
    apart = next((pair for pair in zip(theirs, ours) if pair[0] != pair[1]), (len(theirs), len(ours)))
    return f"       Python: {apart[0]}\n       Julia:  {apart[1]}"


def spelled(pipeline: str, python: str, by_design: bool, text: tuple, ours: tuple) -> str:
    said, table, refused = ours
    if by_design:
        return "refused in Julia" if refused and not said else f"       Julia answered a sentence marked refused: {said}"
    want = py_native(python)
    if said != want:
        return f"       Python built: {want}\n       Julia built:  {said or refused}"
    if refused is not None:
        told = told_in_julia(pipeline)
        return "refused alike" if refused == told else f"       Julia refused: {refused}\n       its text form: {told}"
    return "agreed" if table == text[1] else f"       its text form: {text[1][:300]}\n       Julia:         {table[:300]}"


if __name__ == "__main__":
    try:
        sys.exit(main())
    finally:
        shutil.rmtree(check.SCRATCH, ignore_errors=True)
