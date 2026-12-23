"""check_same.py — the R tab and the Python tab of an example are one sentence.

Run from the repository root; run by the Python test suite.

**god is one grammar of data in two languages, so one rule decides every
spelling: R and Python differ in how a column is written, and in what the two
languages force.** `check_tabs.R` proves both tabs are there, and
`check_agreement.R` that they give one table. Neither reads the words. Until
2026-12-22 R asked `grepl("dge", product, fixed = TRUE)` where Python asked
`col.product.contains("dge")`, both tabs gave the same rows, and every guard
passed.

So this one takes away what the languages force, listed here in full, and what
is left has to be the same text:

    a column            revenue, `unit cost`     col.revenue, col["unit cost"]
    the pipe            |>                       >>
    not                 !                        ~
    yes, no, missing    TRUE FALSE NA            True False None
    several columns     c(region, product)       [col.region, col.product]
    grouping            parentheses that hold a comparison or a whole sentence
    arithmetic          %% %/% ^                 % // **
    a name with a space `unit cost` = ...        **{"unit cost": ...}
    keeping an answer   <-                       =

A few of the package's own calls stand around a sentence rather than in it, and
each language reaches them its own way: `|> collect()` and `collect(...)`,
`format(p)` and `p.written()`. Those are set aside too, and so is a statement
with no pipeline in it, which is the language's own code.

**Add to this list only what a language makes necessary.** A word that is
spelled two ways is a defect in a binding, and this is where it shows.

Pass a directory to check a book other than this one; the suite does, to prove
this guard fails on a page built to fail it.
"""

import re
import sys
from pathlib import Path

BOOK = Path(__file__).resolve().parent

TOKEN = re.compile(
    r"""\n|[^\S\n]+|\#[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`[^`]+`"""
    r"""|\|>|>>|\*\*|==|!=|<=|>=|%%|%/%|//|<-|[^\W\d][\w.]*|\.?\d[\w.]*|.""",
    re.S,
)
R_WORDS = {"|>": ">>", "TRUE": "True", "FALSE": "False", "NA": "None", "!": "~",
           "^": "**", "%%": "%", "%/%": "//", "<-": "="}
# A line ending in one of these goes on to the next.
OPEN_ENDED = {">>", "+", "-", "*", "/", "&", "|", "=", ",", "~", "**", "%", "//"}


def statements(code):
    """The statements of a chunk, each as its tokens, without comments.

    A newline ends one unless a bracket is open or the line asks for more,
    which is the rule both languages follow in the code this book writes."""
    held, depth = [], 0
    for token in TOKEN.findall(code):
        if token == "\n":
            if held and depth == 0 and R_WORDS.get(held[-1], held[-1]) not in OPEN_ENDED:
                yield held
                held = []
        elif not token.isspace() and token[0] not in "#\\":
            depth += (token in "([{") - (token in ")]}")
            held.append(token)
    if held:
        yield held


def bare(token):
    """A quoted name without its backticks, and text in double quotes."""
    if token[0] == "`":
        return token[1:-1]
    return f'"{token[1:-1]}"' if token[0] in "\"'" else token


def ungrouped(tokens):
    """The tokens without the parentheses that group, which each language needs
    in different places. The ones after a name hold a call's arguments."""
    out, calls = [], []
    for token in tokens:
        if token == "(":
            calls.append(bool(out) and (out[-1][0].isalpha() or out[-1][0] == "_"))
            if not calls[-1]:
                continue
        elif token == ")" and not calls.pop():
            continue
        out.append(token)
    return out


def from_r(tokens):
    out, ends = [], []
    for i, token in enumerate(tokens):
        token = R_WORDS.get(token, token)
        if token == "c" and tokens[i + 1:i + 2] == ["("]:
            continue
        if token == "(":
            several = i > 0 and tokens[i - 1] == "c"
            ends.append("]" if several else ")")
            token = "[" if several else "("
        elif token == ")":
            token = ends.pop()
        out.append(bare(token))
    return "".join(ungrouped(out))


def from_python(tokens):
    text = " ".join(tokens)
    text = re.sub(r'\bcol \[ "([^"]*)" \]', r"`\1`", text)
    text = re.sub(r"\bcol\.(?=\w)", "", text)
    # `**{"unit cost": ...}` names an argument R writes in backticks.
    text = re.sub(r'\*\* \{ "([^"]*)" : (.*?) \}', r"`\1` = \2", text)
    # numpy's functions are the ones R has without a package.
    text = re.sub(r"\bnp\.", "", text)
    out = [bare(t) for t in TOKEN.findall(text) if not t.isspace()]
    return "".join(ungrouped(out))


def sentence(text):
    """The sentence, without the call that asks for its answer or its text."""
    # An answer kept in a name is `top = ...` in both, and a pipe hands its
    # table to the call after it where Python writes the call around it.
    name, rest = re.match(r"^(\w+=(?!=))?(.*)$", text, re.S).groups(default="")
    while True:
        before = rest
        rest = re.sub(r"^(?:collect|print|cat|format|len|nrow)\((.*)\)$", r"\1", rest)
        rest = re.sub(r">>(?:collect|nrow)\(\)$", "", rest)
        rest = re.sub(r"\.written(?:\(\))?$", "", rest)
        rest = re.sub(r"^(.*)>>(show_as|show_steps)\((.*)\)$",
                      lambda m: f"{m[2]}({m[1]}{',' + m[3] if m[3] else ''})", rest)
        # `format(steps, "text")` is Python's `steps.text`.
        rest = re.sub(r'^(show_steps\(.*\))(?:,"text"|\.text)$', r"\1", rest)
        if rest == before:
            return name + rest


def pipelines(code, read):
    code = "\n".join(line for line in code.split("\n") if not line.startswith("#|"))
    # A refusal's tab in Python is the sentence inside `try`.
    code = re.sub(r"(?ms)^try:\n(.*?)^except GodError.*", r"\1", code)
    found = [read(tokens) for tokens in statements(code)]
    return [sentence(text) for text in found if ">>" in text]


def tabs(page):
    """Each tabset's line, and the code of its R and Python tabs."""
    text = page.read_text(encoding="utf-8")
    for tabset in re.finditer(r"(?ms)^::: \{\.panel-tabset\}\n(.*?)^:::\s*$", text):
        sides = {}
        for label, body in re.findall(r"(?ms)^### (\w+)\n(.*?)(?=^### |\Z)", tabset[1]):
            sides[label] = re.findall(r"(?ms)^```\{(?:r|python)\}\n(.*?)^```", body)
        if {"R", "Python"} <= set(sides):
            yield text[:tabset.start()].count("\n") + 1, sides["R"], sides["Python"]


def main(book=BOOK):
    compared, bad = 0, []
    for page in sorted([*book.glob("*.qmd"), *book.glob("*/*.qmd")]):
        for line, r_chunks, py_chunks in tabs(page):
            r = [p for chunk in r_chunks for p in pipelines(chunk, from_r)]
            py = [p for chunk in py_chunks for p in pipelines(chunk, from_python)]
            compared += len(r)
            if r != py:
                where = f"{page.relative_to(book)}:{line}"
                for ours, theirs in zip(r + [""] * len(py), py + [""] * len(r)):
                    if ours != theirs:
                        bad.append(f"  {where}\n    R       {ours}\n    Python  {theirs}")
    if bad:
        print("\n".join(bad))
        print("FAIL: an example is not one sentence in both languages. R and Python differ in how a\n"
              "      column is written and in what the languages force, and in nothing else")
        return 1
    print(f"PASS: both tabs of every example are one sentence ( {compared} pipelines )")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(Path(sys.argv[1]) if len(sys.argv) > 1 else BOOK))
