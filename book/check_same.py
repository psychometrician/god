"""check_same.py — the R, Python and Julia tabs of an example are one sentence.

Run from the repository root; run by the Python test suite.

**god is one grammar of data in three languages, so one rule decides every
spelling: the languages differ in how a column is written, and in what each of
them forces.** `check_tabs.R` proves the tabs are there, and
`check_agreement.R` that they give one table. Neither reads the words. Until
2026-12-22 R asked `grepl("dge", product, fixed = TRUE)` where Python asked
`col.product.contains("dge")`, both tabs gave the same rows, and every guard
passed.

So this one takes away what the languages force, listed here in full, and what
is left has to be the same text:

                        R                     Python                  Julia
    a column            revenue, `unit cost`  col.revenue, col["unit cost"], in both
    the pipe            |>                    >>                      |>
    not                 !                     ~                       !
    yes, no, missing    TRUE FALSE NA         True False None         true false missing
    several columns     c(region, product)    [col.region, col.product], in both
    grouping            parentheses that hold a comparison or a whole sentence
    arithmetic          %% %/% ^              % // **                 mod(a, b) fld(a, b) ^
    a name with a space `unit cost` = ...     **{"unit cost": ...}    var"unit cost" = ...
    keeping an answer   <-                    =                       =

The calls that stand around a sentence are compared with it, `collect(...)` and
`show_as(..., "god")` among them. They were set aside at first, because R piped
into them and wrote `format(p)` where Python wrote `p.written()`.

A page also shows what happens to a language's own function, so numpy's
`np.mean` is R's `mean`, and Julia's `round(x, digits = 1)` is `round(x, 1)`.

What each language uses to print or count is its own: `cat`, `print` and
`println`, `nrow` and `len`. So is the drawing kept as text, `format(steps,
"text")` and `steps.text`. Those are set aside, and so is a statement with no
pipeline in it.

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
    r"""\n|[^\S\n]+|\#[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])+`"""
    r"""|\|>|>>|\*\*|==|!=|<=|>=|%%|%/%|//|<-|[^\W\d][\w.]*|\.?\d[\w.]*|.""",
    re.S,
)
R_WORDS = {"|>": ">>", "TRUE": "True", "FALSE": "False", "NA": "None", "!": "~",
           "^": "**", "%%": "%", "%/%": "//", "<-": "="}
JULIA_WORDS = {"|>": ">>", "true": "True", "false": "False", "missing": "None", "!": "~", "^": "**"}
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
        return token[1:-1].replace("\\`", "`")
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
    text = re.sub(r'\bcol \[ "([^"]*)" \]', lambda m: "`" + m[1].replace("`", "\\`") + "`", text)
    text = re.sub(r"\bcol\.(?=\w)", "", text)
    # `**{"unit cost": ...}` names an argument R writes in backticks.
    text = re.sub(r"\*\* \{ (.*?) \}", lambda m: re.sub(r'"([^"]*)" :', r"`\1` =", m[1]), text)
    # numpy's functions are the ones R has without a package.
    text = re.sub(r"\bnp\.", "", text)
    out = [bare(t) for t in TOKEN.findall(text) if not t.isspace()]
    return "".join(ungrouped(out))


def raw(token):
    """The name in Julia's `var"..."`, with its backslashes doubled as R and Python write
    them. Julia reads one there as itself, unless a quote comes after it."""
    name = re.sub(r'(\\*)"', lambda m: "\\" * (len(m[1]) // 2) + '"', token[1:])[:-1]
    return name.replace("\\", "\\\\").replace("`", "\\`")


def from_julia(tokens):
    """Julia writes what Python writes, but for a few words, and `var"unit cost" = ...`
    where a name has a space."""
    out = []
    for i, token in enumerate(tokens):
        # `missing = 0` is the name of an argument, and `missing` alone the value.
        if token in JULIA_WORDS and not (token == "missing" and tokens[i + 1:i + 2] == ["="]):
            token = JULIA_WORDS[token]
        elif token[0] == '"':
            token = token.replace("\\$", "$")
            if out and out[-1] == "var":
                out.pop()
                token = f"`{raw(token)}`"
            elif out and out[-1] == "col.":
                out[-1:], token = ["col", "[", token], "]"
        out.append(token)
    # Julia's own `round` names its places, where R's and Python's take a second value. Its `%` and
    # `÷` answer otherwise below zero, so what R and Python have a sign for are two functions there.
    text = re.sub(r"\bround\((.*?),digits=", r"round(\1,", from_python(out))
    return re.sub(r"\b(mod|fld)\((\w+),(\w+)\)", lambda m: m[2] + {"mod": "%", "fld": "//"}[m[1]] + m[3], text)


def sentence(text):
    """The sentence, without the language's own call that prints or counts."""
    # An answer kept in a name is `top = ...` in both.
    name, rest = re.match(r"^(\w+=(?!=))?(.*)$", text, re.S).groups(default="")
    while True:
        before = rest
        rest = re.sub(r"^(?:print|println|cat|len|nrow)\((.*)\)$", r"\1", rest)
        rest = re.sub(r'^format\((show_steps\(.*\)),"text"\)$', r"\1", rest)
        rest = re.sub(r"^(show_steps\(.*\))\.text$", r"\1", rest)
        if rest == before:
            return name + rest


def pipelines(code, read):
    code = "\n".join(line for line in code.split("\n") if not line.startswith("#|"))
    # A refusal's tab in Python is the sentence inside `try`.
    code = re.sub(r"(?ms)^try:\n(.*?)^except GodError.*", r"\1", code)
    found = [read(tokens) for tokens in statements(code)]
    return [sentence(text) for text in found if ">>" in text]


def tabs(page):
    """Each tabset's line, and the code of its R, Python and Julia tabs."""
    text = page.read_text(encoding="utf-8")
    for tabset in re.finditer(r"(?ms)^::: \{\.panel-tabset\}\n(.*?)^:::\s*$", text):
        sides = {}
        for label, body in re.findall(r"(?ms)^### (\w+)\n(.*?)(?=^### |\Z)", tabset[1]):
            sides[label] = re.findall(r"(?ms)^```\{(?:r|python|julia)\}\n(.*?)^```", body)
        if {"R", "Python"} <= set(sides):
            yield text[:tabset.start()].count("\n") + 1, {each: sides[each] for each in READ if each in sides}


READ = {"R": from_r, "Python": from_python, "Julia": from_julia}


def main(book=BOOK):
    compared, bad = 0, []
    for page in sorted([*book.glob("*.qmd"), *book.glob("*/*.qmd")]):
        for line, sides in tabs(page):
            said = {each: [p for chunk in chunks for p in pipelines(chunk, READ[each])]
                    for each, chunks in sides.items()}
            r = said["R"]
            compared += len(r)
            for language, theirs in said.items():
                for i in range(max(len(r), len(theirs))):
                    ours, other = (each[i] if i < len(each) else "" for each in (r, theirs))
                    if ours != other:
                        bad.append(f"  {page.relative_to(book)}:{line}\n    {'R':7} {ours}\n    {language:7} {other}")
    if bad:
        print("\n".join(bad))
        print("FAIL: an example is not one sentence in every language. The languages differ in how a\n"
              "      column is written and in what each forces, and in nothing else")
        return 1
    print(f"PASS: the tabs of every example are one sentence ( {compared} pipelines )")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(Path(sys.argv[1]) if len(sys.argv) > 1 else BOOK))
