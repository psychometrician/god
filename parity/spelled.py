"""Does each binding read the engine's spelling of a sentence back as that
sentence?

Run from the repository root::

    python3 parity/spelled.py

**The engine can write a sentence the way R or Python writes it**, so that a
reader can be answered in the language they wrote. `god-core/tests/spelling.rs`
holds those spellings to the corpus's own lines. This hands them to the
bindings themselves, which are the only authority on what a spelling means.

For every sentence in `corpus.god`, and for a few more below that the corpus
does not reach:

1. The engine prints it in R and in Python. It does this through the `spelled`
   example in `god-core/examples/`, which is a door for this check and nothing
   else.
2. R evaluates the R line, with the package loaded from the tree. Python
   evaluates the Python line. Each has the fixture's three tables in scope, and
   each is asked what sentence it built. Nothing runs: the verbs only build.
3. The built sentence is parsed, and so is the original. The two plans are
   compared with their spans flattened. A spelling that comes back as another
   plan is a disagreement, even where the other plan means the same thing.

**A few sentences are known to come back as another plan with the same
meaning**, and the engine's printer says so. One example is `not ([a] in
{1})`, which both bindings write as `[a] is not in {1}`. Those are listed below
with the answer each language gives, so the check fails if the claim stops
being true in either direction.
"""

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Each run gets its own directory, as `check.py`'s does, so two runs at once
# do not read each other's files.
SCRATCH = Path(tempfile.mkdtemp(prefix="god-spelled-"))
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

import pandas as pd  # noqa: E402

import god  # noqa: E402

CORPUS = ROOT / "parity" / "corpus.god"
FIXTURE = ROOT / "parity"
SEPARATOR = "\n---\n"

# **What the corpus does not reach**, with what each language should give back:
# `same` is the plan the text parses to, `another` a different plan with the
# same meaning. Names neither host reads bare, the parentheses each host needs,
# a text value holding a backslash, and every road the printer's documentation
# says comes back as another plan.
EXTRA = [
    ('sales then add ["unit cost"] as [a`b] * 2, [if] as [_x] then sort ["unit cost"] descending', "same", "same"),
    ('sales then add [a] as 1, ["b c"] as 2, [d] as 3', "same", "same"),
    ('sales then pick [TRUE, "x y", __len__, in]', "same", "same"),
    ('sales then rename ["new name"] as [old], [ok] as ["x,y"]', "same", "same"),
    ("sales then keep where ([revenue] > 1 or [cost] > 2) and not [b]", "same", "same"),
    ("sales then add [x] as [a] - ([b] - [c]), [y] as -([a] + [b]) * 2, [z] as [c] - -1", "same", "same"),
    ("sales then keep where (not [b]) is yes", "same", "same"),
    ("sales then keep where not (not [b])", "same", "same"),
    ("sales then keep where ([a] + 1) is in {2, 3} and [c] is not missing", "same", "same"),
    ("sales then keep where ([a] and [b]) is yes", "same", "same"),
    ("sales then keep where -[a] is in {1} or [b] * -2 > 3", "same", "same"),
    ('sales then keep where [region] is "a\\b\tc" or [region] is "x"', "same", "same"),
    (
        'sales then lengthen all_but [id] as name "{q}_{year}", value [answer] then widen name "{q}_{year}", value [answer]',
        "same",
        "same",
    ),
    ('sales then lengthen where lower(name) starts with "q" and kind is not "number"', "same", "same"),
    ("sales then widen name [q], value total([x]) missing 0", "same", "same"),
    ('sales then keep where any upper(name) starts with "Q" as value > 3', "same", "same"),
    ('sales then summarize where name ends with "x" as total(value) by [region]', "same", "same"),
    ("sales then add [r] as rank([a] descending), [n] as row_number() by [g]", "same", "same"),
    ("sales then keep where not matching(regions, by [region] is [area], [x])", "same", "same"),
    ('sales then join products by [a, b], [c] is [d] unmatched "both"', "same", "same"),
    ("sales then add [x] as 1 - [a], [y] as 2 * [a]", "same", "same"),
    # The roads the printer documents as another plan with the same meaning.
    ("sales then keep where not ([a] is in {1})", "another", "another"),
    ("sales then keep where not ([a] is missing)", "another", "another"),
    ("sales then add [x] as 2.0", "another", "same"),
    ("sales then keep where 5 < [a]", "same", "another"),
    ("sales then add [x] as when([a] > 1, 2, otherwise missing)", "same", "another"),
    ("sales then widen name [q], value [v] missing missing", "same", "another"),
    ("sales then add [x] as previous([a], 1)", "same", "another"),
    ("sales then add [x] as following([a], 1)", "same", "another"),
    ("sales then add [x] as -0", "same", "another"),
    ("sales then add [x] as [a] * -0.0", "another", "another"),
    # The roads a review found back to a different sentence, each now refused
    # by the printer in the language that misread it (2026-12-08): a
    # comparison with a hole read back as the test for one, a table whose name
    # Python's binding passes over, a decimal R's reader rounds otherwise, and
    # a column called `value` written bare where R reads `value` as the column
    # being worked on.
    ("sales then keep where [a] is (missing)", "printer", "printer"),
    ("sales then keep where [b] or (missing) is not [a]", "printer", "printer"),
    ("_sales then take 3", "same", "printer"),
    ("total then summarize [t] as total([revenue])", "same", "printer"),
    ("sales then join take by [region]", "same", "printer"),
    ("sales then add [x] as [a] * 0.011799167941955081, [y] as [a] * 0.123456789012345", "printer", "same"),
    ('sales then add where name is "a" as value + rank([value])', "printer", "same"),
    ('sales then keep where any name is "a" as matching(products, by [value])', "printer", "same"),
]

R_DRIVER = r"""
suppressMessages(pkgload::load_all("r-pkg/god", export_all = FALSE, quiet = TRUE))
args <- commandArgs(trailingOnly = TRUE)
holes <- c("", "NA")
sales <- read.csv(file.path(args[[1]], "sales.csv"), stringsAsFactors = FALSE, na.strings = holes)
products <- read.csv(file.path(args[[1]], "products.csv"), stringsAsFactors = FALSE, na.strings = holes)
regions <- read.csv(file.path(args[[1]], "regions.csv"), stringsAsFactors = FALSE, na.strings = holes)
`_sales` <- sales
# Tables held by god's own names: R looks a call's name up among functions
# only, so these stand beside god's `total` and `take` without hiding them.
total <- sales
take <- products
spelled <- readLines(args[[2]], warn = FALSE, encoding = "UTF-8")
# Each line evaluated, and asked what sentence it built. A refusal is kept as
# its message, on one line, so it can stand where the sentence would.
written <- vapply(spelled, function(line) {
  tryCatch(
    paste(format(eval(parse(text = line, encoding = "UTF-8"))), collapse = "\n"),
    error = function(e) paste("!", gsub("[[:space:]]+", " ", conditionMessage(e)))
  )
}, character(1), USE.NAMES = FALSE)
writeLines(enc2utf8(paste(written, collapse = "\n---\n")), args[[3]], useBytes = TRUE)
"""


def sentences(path: Path) -> list[str]:
    """The sentences in a corpus file, read the way `check.py` reads them."""
    out = []
    for chunk in path.read_text().split(SEPARATOR):
        body = "\n".join(
            line for line in chunk.splitlines() if not line.lstrip().startswith("#")
        ).strip()
        if body:
            out.append(body)
    return out


def cargo() -> str:
    """Cargo, from the path or from where rustup puts it, since a fresh shell
    may not have sourced its environment."""
    found = shutil.which("cargo")
    if found:
        return found
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "bin" / "cargo"
    if home.exists():
        return str(home)
    raise RuntimeError("cargo is neither on the path nor in ~/.cargo/bin")


def engine(mode: str, texts: list[str]) -> list[str]:
    """The `spelled` example's answer to each text, in order."""
    result = subprocess.run(
        [cargo(), "run", "--release", "-q", "-p", "god-core", "--example", "spelled", "--", mode],
        input=SEPARATOR.join(texts),
        capture_output=True,
        text=True,
        cwd=ROOT,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip())
    answers = result.stdout.rstrip("\n").split(SEPARATOR)
    if len(answers) != len(texts):
        raise RuntimeError(f"asked about {len(texts)} sentences and was answered about {len(answers)}")
    return answers


def r_built(lines: list[str]) -> list[str]:
    """What R's binding builds from each line, or `! ` and its refusal."""
    driver = SCRATCH / "driver.R"
    driver.write_text(R_DRIVER)
    given = SCRATCH / "spelled.R"
    given.write_text("\n".join(lines) + "\n", encoding="utf-8")
    out = SCRATCH / "built.txt"
    result = subprocess.run(
        ["Rscript", str(driver), str(FIXTURE), str(given), str(out)],
        capture_output=True,
        text=True,
        cwd=ROOT,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or result.stdout.strip())
    built = out.read_text(encoding="utf-8").rstrip("\n").split(SEPARATOR)
    if len(built) != len(lines):
        raise RuntimeError(f"R was handed {len(lines)} lines and built {len(built)} sentences")
    return built


def py_built(line: str) -> str:
    """What Python's binding builds from the line, or `! ` and its refusal.

    The tables are bound to the names the sentences use, so that the verbs can
    recover them, as `check.py` does."""
    scope = dict(vars(god))
    scope["sales"] = pd.read_csv(FIXTURE / "sales.csv")
    scope["products"] = pd.read_csv(FIXTURE / "products.csv")
    scope["regions"] = pd.read_csv(FIXTURE / "regions.csv")
    try:
        return eval(line, scope).written()
    except Exception as e:  # noqa: BLE001 - a refusal is an answer here
        return "! " + " ".join(str(e).split())


def main() -> int:
    try:
        return _main()
    finally:
        shutil.rmtree(SCRATCH, ignore_errors=True)


def _main() -> int:
    corpus = sentences(CORPUS)
    texts = corpus + [sentence for sentence, _, _ in EXTRA]
    expected = [("same", "same")] * len(corpus) + [(r, py) for _, r, py in EXTRA]

    spelled = [answer.split("\n") for answer in engine("spell", texts)]
    if any(len(pair) != 2 for pair in spelled):
        print("the printer answered a sentence with other than two lines")
        return 1
    r_lines = [pair[0] for pair in spelled]
    py_lines = [pair[1] for pair in spelled]

    # The printer's refusals are not handed on: there is nothing to evaluate.
    r_answers = r_built([line if not line.startswith("! ") else "NULL" for line in r_lines])
    py_answers = [py_built(line) if not line.startswith("! ") else "" for line in py_lines]

    # Every plan in one run of the engine: the originals, then what each
    # binding built.
    plans = engine("plan", texts + r_answers + py_answers)
    want = plans[: len(texts)]
    got = {"R": plans[len(texts) : 2 * len(texts)], "Python": plans[2 * len(texts) :]}

    print(f"{len(corpus)} corpus sentences and {len(EXTRA)} more, each spelled in R and in Python\n")
    failed = 0
    for language, lines, answers in (("R", r_lines, r_answers), ("Python", py_lines, py_answers)):
        tally = {"same": 0, "another": 0, "printer": 0, "binding": 0}
        for i, text in enumerate(texts):
            expect = expected[i][0 if language == "R" else 1]
            line, built, plan = lines[i], answers[i], got[language][i]
            if line.startswith("! "):
                outcome, note = "printer", line[2:]
            elif built.startswith("! "):
                outcome, note = "binding", built[2:]
            elif plan.startswith("! "):
                outcome, note = "binding", f"built a sentence the engine does not read: {plan[2:]}"
            else:
                outcome = "same" if plan == want[i] else "another"
                note = " ".join(built.split())
            tally[outcome] += 1
            if outcome != expect:
                failed += 1
                where = f"corpus {i + 1}" if i < len(corpus) else f"extra {i + 1 - len(corpus)}"
                print(f"  {language:6} {where}: expected {expect}, got {outcome}")
                print(f"         text    | {' '.join(text.split())}")
                print(f"         spelled | {line}")
                print(f"         {'reason ' if outcome in ('printer', 'binding') else 'built  '} | {note}")
        print(
            f"{language:6}  {tally['same']} came back as the same plan, {tally['another']} as another, "
            f"{tally['printer']} refused by the printer, {tally['binding']} refused by the binding"
        )

    print(f"\n{failed} disagreed with what was expected")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
