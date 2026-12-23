"""Every word of the grammar, spelled in R and in Python and compared as text.

Run from the repository root; the Python suite runs it too::

    python3 parity/same.py

**god is one grammar in two languages, so the only difference between a
sentence in R and the same sentence in Python is how a column is written,
apart from what the languages force.** `book/check_same.py` holds the book's
examples to that, and lists what is forced. An example is one use of a word, and
a word has many: this compares the corpus, the sentences `spelled.py` adds, and
every sentence `grid.py` builds, which puts each function in every place it can
stand.

The spellings are the engine's own, the ones a refusal's examples are written
by, and `spelled.py` proves that each binding reads them back as the sentence
they came from. So the two together say that what is compared here is what a
reader can type.

It fails when the two texts differ, when one language can write a sentence and
the other cannot (`spelled.py` lists the few names and numbers where that is so,
such as a table called `take`), and when a word of the grammar is in no sentence
that was compared.

What text cannot show is an argument that R takes by position and Python only by
name, since both are written with the name here. `vocabulary.py` compares those.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / "parity"), str(ROOT / "book")]

import check_same  # noqa: E402
import grid  # noqa: E402
import spelled  # noqa: E402
import vocabulary  # noqa: E402

# The words that choose columns, which stand in no list the engine prints as
# functions.
CHOOSERS = {"where", "where_any", "where_every", "all_but"}
REFUSED = "! "


def one_text(line: str, read) -> str:
    """A line with everything the two languages force taken away."""
    return "".join(read(tokens) for tokens in check_same.statements(line))


def compared(pairs: list[tuple[str, str, str]], known: dict[str, tuple[bool, bool]]):
    """The differences among the pairs, and the words in those with none."""
    wrong, said = [], set()
    for text, r, python in pairs:
        cannot = (r.startswith(REFUSED), python.startswith(REFUSED))
        if cannot != known.get(text, (False, False)):
            wrong.append((text, r, python))
        elif not any(cannot):
            ours, theirs = one_text(r, check_same.from_r), one_text(python, check_same.from_python)
            if ours == theirs:
                said |= set(re.findall(r"[a-z_]+(?=\()", ours))
            else:
                wrong.append((text, r, python))
    return wrong, said


def main() -> int:
    known = {text: (r == "printer", python == "printer") for text, r, python in spelled.EXTRA}
    texts = list(dict.fromkeys(
        [*spelled.sentences(spelled.CORPUS), *known, *(body for _, body in grid.sentences())]
    ))
    try:
        answers = [answer.split("\n") for answer in spelled.engine("spell", texts)]
    finally:
        spelled.shutil.rmtree(spelled.SCRATCH, ignore_errors=True)
    wrong, said = compared([(text, *answer) for text, answer in zip(texts, answers)], known)

    engine = vocabulary.engine_vocabulary()
    words = set().union(*(engine[role] for role in ("verb", "aggregate", "scalar", "window")))
    words |= vocabulary.QUESTIONS | CHOOSERS
    unsaid = sorted(words - said)

    for text, r, python in wrong[:20]:
        print(f"  {' '.join(text.split())}\n    R       {r}\n    Python  {python}")
    if wrong:
        print(f"FAIL: {len(wrong)} of {len(texts)} sentences are not one text in both languages. R and Python differ\n"
              "      in how a column is written and in what the languages force, and in nothing else")
    if unsaid:
        print(f"FAIL: no sentence compared here says {', '.join(unsaid)}. Give it one in the corpus or in grid.py")
    if wrong or unsaid:
        return 1
    print(f"PASS: R and Python say {len(words)} words and {len(texts)} sentences alike, but for the column")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
