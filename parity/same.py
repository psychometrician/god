"""Every word of the grammar, spelled in R, in Python and in Julia, and compared as text.

Run from the repository root; the Python suite runs it too::

    python3 parity/same.py

**god is one grammar in three languages, so the only difference between a
sentence in R and the same sentence in Python or in Julia is how a column is
written, apart from what the languages force.** `book/check_same.py` holds the
book's examples to that, and lists what is forced. An example is one use of a
word, and a word has many: this compares the corpus, the sentences `spelled.py`
adds, and every sentence `grid.py` builds, which puts each function in every
place it can stand.

The spellings are the engine's own, the ones a refusal's examples are written
by, and `spelled.py` proves that each binding reads them back as the sentence
they came from. So the two together say that what is compared here is what a
reader can type.

It fails when the texts differ, when one language can write a sentence and
another cannot (`spelled.py` lists the few names and numbers where that is so,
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


READ = {"R": check_same.from_r, "Python": check_same.from_python, "Julia": check_same.from_julia}


def compared(answers: list[tuple[str, dict[str, str]]], known: dict[str, set[str]]):
    """The sentences that differ, and the words in those that do not. `known` has the
    languages that cannot write a sentence."""
    wrong, said = [], set()
    for text, lines in answers:
        cannot = {language for language, line in lines.items() if line.startswith(REFUSED)}
        read = {one_text(line, READ[language]) for language, line in lines.items() if language not in cannot}
        if cannot != known.get(text, set()) or len(read) > 1:
            wrong.append((text, lines))
        elif not cannot:
            said |= set(re.findall(r"[a-z_]+(?=\()", read.pop()))
    return wrong, said


def main() -> int:
    known = {text: {language for language, answer in wanted.items() if answer == "printer"}
             for text, wanted in spelled.expected()}
    texts = list(dict.fromkeys([*known, *(body for _, body in grid.sentences())]))
    try:
        answers = [answer.split("\n") for answer in spelled.engine("spell", texts)]
    finally:
        spelled.shutil.rmtree(spelled.SCRATCH, ignore_errors=True)
    wrong, said = compared([(text, dict(zip(READ, lines))) for text, lines in zip(texts, answers)], known)

    engine = vocabulary.engine_vocabulary()
    words = set().union(*(engine[role] for role in ("verb", "aggregate", "scalar", "window")))
    words |= vocabulary.QUESTIONS | CHOOSERS
    unsaid = sorted(words - said)

    for text, lines in wrong[:20]:
        print("  " + " ".join(text.split()))
        print("\n".join(f"    {language:7} {line}" for language, line in lines.items()))
    if wrong:
        print(f"FAIL: {len(wrong)} of {len(texts)} sentences are not one text in every language. The languages differ\n"
              "      in how a column is written and in what each forces, and in nothing else")
    if unsaid:
        print(f"FAIL: no sentence compared here says {', '.join(unsaid)}. Give it one in the corpus or in grid.py")
    if wrong or unsaid:
        return 1
    print(f"PASS: R, Python and Julia say {len(words)} words and {len(texts)} sentences alike, but for the column")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
