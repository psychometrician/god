"""Every sentence the book runs, and the corpus, on tables whose rows are
stored in another order, with every answer compared to the first.

**An answer is a fact about the table, not about where its rows happen to
sit.** A table read from a file keeps the file's order, and nothing in a
sentence says that order means anything, so the same rows stored the other
way round have to give the same answer. A sentence that does not is leaning
on an order nobody set.

**A reading of the book found one that did** (2026-12-08). The best-selling
product for East came from a sort on revenue, and East has two sales of 200:
which product the page named depended on which of the two the file held
first. Every check here passed, because every check reads each table in the
one order it was written. This is the throwaway script that found it, made to
read the whole book and the whole corpus, so the next one fails here.

**What it reads.** Every `run('...')` in the book, on the tables in
`book/data/`, and every sentence of `corpus.god` on the plain fixture and on
`holes/`. Each sentence runs on its tables as stored, then reversed, then
shuffled four times with a fixed seed, and stops at the first order that
answers differently. A sentence that cannot run here, because its table is
made inside a chapter rather than read from `book/data/`, or because it is a
refusal, is counted and not compared.

**It compares values, never row order**, the way `steady.py` does: rows are
compared as a sorted list. Where a sentence keeps the rows in the order they
came, they come out in the order they went in, which is what keeping an order
means; an order the sentence settles is `printed.py`'s to check. A value that
reads an order, `first` or `join_rows`, carries its order inside the cell, so
it is compared after all. Numbers are compared to twelve significant digits,
since a total added up in another order can differ in its last place.

**Two kinds of move are allowed, and both are counted and named.**

- **A peek.** `take` or `take_last` with nothing before it that sets an
  order reads the rows as they are stored, and that is what it is for: a look
  at a few rows. Found by reading the sentence. `sort` sets an order, and so
  do `summarize` and `lengthen`, whose rows come out in an order of their own;
  a `take` after any of them is not a peek, so if that order ever broke, this
  check fails rather than excusing it (found by a review).
- **A tie on file.** Two different rows that agree on every key of a sort can
  come back either way round, and the grammar leaves that to the engine: the
  reader adds a second key to say which. A sentence that shows such a tie on
  purpose, to teach it, is listed below with the rows that tie. An entry is a
  decision on file, not a known bug.

Anything else that moves fails the check, naming the sentence and where it
came from. **So does an entry on file that is no longer needed**: one the book
no longer runs, or one whose rows no longer move, is stale, and a stale entry
would excuse whatever moves in its sentence next.

**A sentence that does not run here is named, with why.** Most are refusals
the book shows on purpose, or read a table a chapter builds in its own code;
listing them is what shows that nothing else is being skipped.

Python only, and that is enough: the query is the engine's, the same from
both languages, and `check.py` holds the two languages to one answer.

    python3 parity/shuffled.py            # --peeks names each peek too
"""

import glob
import os
import re
import sys
import warnings
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HERE = Path(__file__).parent
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))
sys.path.insert(0, str(HERE))

from steady import TIES as CORPUS_TIES  # noqa: E402
from steady import cell, sentences  # noqa: E402

FIXTURES = [HERE, HERE / "holes"]
FIXTURE_TABLES = ("sales", "products", "regions")

# Orders tried after the stored one: the reverse, then this many shuffles.
SHUFFLES = 4
SEED = 7

# The sentences the book shows a tie in on purpose, each with the rows that
# tie. Written as the book writes them, with the spacing collapsed. The
# corpus's ties are `steady.py`'s, which are the same ties met another way.
TIES: dict[str, str] = {
    "races then sort [score] descending then take 1 by [heat]":
        "heat x's two rows both score 20; the page says the engine kept one",
    "sales then sort [revenue] descending then take 3":
        "the third and fourth largest sales are both 200; the page says so",
    "sales then sort [revenue] then take_last 3 then pick [product, revenue]":
        "the same two sales of 200, from the other end; the page says so",
    "sales then sort [revenue] then take_last 1 by [region] then pick [region, product, revenue]":
        "East's two sales of 200 tie for its last row; the page says so",
    "sales then sort [revenue] descending then take 5":
        "the fifth and sixth largest sales are both 150; the page says so",
    "sales then sort [revenue] descending then take 1 by [region]":
        "East's two sales of 200 tie for its first row; the page says so",
}


def book_sentences() -> list[tuple[str, str]]:
    """Every sentence the book hands to `run`, with the page it is on, once
    each."""
    seen: set[str] = set()
    out = []
    for qmd in sorted(glob.glob(str(ROOT / "book" / "**" / "*.qmd"), recursive=True)):
        page = os.path.relpath(qmd, ROOT / "book")
        if os.path.basename(page).startswith("_"):
            continue
        text = Path(qmd).read_text()
        for m in re.finditer(r"\brun\(\s*(['\"])(.*?)(?<!\\)\1", text, re.S):
            sentence = " ".join(m.group(2).split())
            if sentence and sentence not in seen:
                seen.add(sentence)
                out.append((page, sentence))
    return out


def rows(frame) -> tuple:
    """The answer as its column names and its rows, sorted."""
    held = frame.astype(object).where(frame.notna(), None)
    return list(held.columns), sorted(tuple(cell(v) for v in row) for row in held.itertuples(index=False))


def answer(sentence: str, tables: dict):
    """The answer, or the first line of why it does not run here, as text."""
    import god

    try:
        return rows(god.run(sentence, **tables))
    except Exception as e:  # noqa: BLE001
        said = [line for line in str(e).splitlines() if line.strip()]
        return said[0].strip()[:100] if said else type(e).__name__


def peeks(sentence: str) -> bool:
    """Whether a `take` or `take_last` comes before any step that sets an
    order: `sort`, `summarize` or `lengthen`."""
    take = re.search(r"\bthen take(_last)?\b", sentence)
    order = re.search(r"\bthen (sort|summarize|lengthen)\b", sentence)
    return bool(take) and (order is None or take.start() < order.start())


def where_it_parts(want, got) -> str:
    names, mine = want
    if names != got[0]:
        return f"columns {', '.join(got[0])} where there were {', '.join(names)}"
    for a, b in zip(mine, got[1]):
        if a != b:
            return f"the first row that differs was {tuple(c[:30] for c in a)}, and is {tuple(c[:30] for c in b)}"
    return f"{len(mine)} rows became {len(got[1])}"


def run_all(label: str, cases: list[tuple[str, str]], tables: dict, ties: dict, counts: dict,
            used: set) -> None:
    import numpy as np

    print(f"\n{label}\n")
    for where, sentence in cases:
        want = answer(sentence, tables)
        short = sentence if len(sentence) <= 90 else sentence[:87] + "..."
        if isinstance(want, str):
            counts["not run"] += 1
            print(f"  not run  {short}\n           {where}: {want}")
            continue
        rng = np.random.default_rng(SEED)
        moved = None
        # The reverse first, then the shuffles.
        for attempt in range(SHUFFLES + 1):
            shuffled = {}
            for name, frame in tables.items():
                order = np.arange(len(frame))[::-1] if attempt == 0 else rng.permutation(len(frame))
                shuffled[name] = frame.iloc[order].reset_index(drop=True)
            got = answer(sentence, shuffled)
            if got != want:
                moved = "stopped" if isinstance(got, str) else got
                break
        if moved is None:
            counts["steady"] += 1
        elif peeks(sentence):
            counts["peek"] += 1
            if "--peeks" in sys.argv:
                print(f"  peek   {short}")
        elif sentence in ties:
            used.add(sentence)
            counts["tied"] += 1
            print(f"  tied   {short}\n         ({ties[sentence]})")
        else:
            counts["moved"] += 1
            print(f"  MOVED  {short}\n         {where}")
            print(f"         {'it stopped running' if moved == 'stopped' else where_it_parts(want, moved)}")


def main() -> int:
    try:
        import numpy  # noqa: F401
        import pandas as pd
    except ImportError:
        print("numpy and pandas are needed to shuffle the tables; skipped.")
        return 0
    import god

    warnings.simplefilter("ignore")
    counts = dict(steady=0, peek=0, tied=0, moved=0)
    counts["not run"] = 0
    used: set[str] = set()

    # The book's tables are read the way a chapter reads them, from the book.
    os.chdir(ROOT / "book")
    names = sorted(Path(p).stem for p in glob.glob("data/*.csv"))
    book_tables = {name: god.god_table(name) for name in names}
    run_all("the book's sentences, on book/data", book_sentences(), book_tables, TIES, counts, used)

    for fixture in FIXTURES:
        tables = {name: pd.read_csv(fixture / f"{name}.csv") for name in FIXTURE_TABLES}
        cases = [(f"corpus sentence {n}", " ".join(s.split())) for n, s in enumerate(sentences(HERE / "corpus.god"), 1)]
        run_all(f"the corpus, on {os.path.relpath(fixture, ROOT)}", cases, tables, CORPUS_TIES, counts, set())

    # The corpus's entries are `steady.py`'s, kept for ties met across
    # threads, so only the book's are held to moving here.
    stale = [sentence for sentence in TIES if sentence not in used]
    if stale:
        print("\nties on file that nothing here needs, which would excuse the next move in them:\n")
        for sentence in stale:
            print(f"  STALE  {sentence}")
    print(
        f"\n{counts['steady']} steady, {counts['peek']} peeks, {counts['tied']} ties on file, "
        f"{counts['not run']} not run here, {counts['moved']} moved, {len(stale)} stale"
    )
    return 1 if counts["moved"] or stale else 0


if __name__ == "__main__":
    raise SystemExit(main())
