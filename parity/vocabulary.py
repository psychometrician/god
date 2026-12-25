"""Every word the grammar has, checked against what each binding exposes.

**The engine is the only list, and this proves the bindings agree with it.**
`god-cli --vocabulary` prints the verbs, the functions and the grammar words
straight out of `god-core`, so nothing here writes down a vocabulary of its own.
That is the failure this file exists to catch: a list copied into a binding, or
into a test, goes stale the day a word is added and says nothing about it.

It has already happened. `except_` was the one word spelled differently in the
two languages, from M6 until it was noticed by a person reading the manual, and
no test could have found it because no test compared the two.

Three things are checked.

1. **Every verb the engine has is exported by both bindings.** A verb is the one
   kind of word both languages must bind: R exports its verbs and reads
   everything else out of a syntax tree, and Python exports both.
2. **Every function and marker Python exports is a word the engine has.** Python
   evaluates expressions, so its whole vocabulary is real bindings, and a name
   there that the grammar does not know is a name that cannot survive the trip.
3. **Every verb takes the same arguments in both**: the same names, the same
   ones without a name, and the same answer where one is left out. R took
   `take(2, region)` and Python refused it until 2026-12-22, and a comparison of
   sentences cannot see that, because both are written with the name.

What is deliberately *not* checked is that R exports the functions. It does not,
and must not: R captures an expression unevaluated, so `total` is read out of the
tree and defining one would mask a name for nothing.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Python exports these and the grammar does not know them, each for a reason
# that is about Python rather than about the vocabulary.
PYTHON_ONLY = {
    "col": "how Python names a column; R writes a bare name",
    "Expr": "the type a column expression has; R uses no class",
    "GodError": "the exception a refusal becomes; R uses a condition",
    "collect": "materializing, which is a launcher word rather than a verb",
    "run": "the text form",
    "show_as": "the text form",
    "show_steps": "what a pipeline does to the table, drawn; a launcher word rather than a verb",
    "god_sql": "the text form",
    "god_table": "a table by its name: one of the book's, or one in the connection",
    "use_engine": "gives god the connection to a database; the vocabulary is the same there",
}

# A grammar word both bindings spell differently, and identically to each other.
#
# **This is not `PYTHON_ONLY` and the difference matters.** That list is for
# names Python has and the grammar does not. These are the grammar's own words
# reached through a host that cannot say them: the text form writes `any` and
# `every`, which it may because it evaluates nothing, and Python evaluates —
# `any` is one of its builtins, and the vocabulary has avoided shadowing a
# builtin since `total` was chosen over `sum`.
#
# **R could have used the short words and does not, on purpose.** R never
# evaluates a condition either, so `any(...)` inside `keep` would only ever be a
# symbol. One spelling across both bindings is worth more than each binding
# matching the text form on its own, so R compounds them too — the way
# `take_last` and `first_present` are already compounded.
#
# **`is_in` and `is_missing` are the same case** (2026-12-22): `in` is a keyword
# of both languages, and `is missing` is two words. So are `starts with` and
# `ends with`. `contains` needs no line here, being the same word in all three.
#
# Each entry maps the binding's spelling to the grammar word it carries, so this
# file cannot drift into a place to hide a name nobody checked.
BINDING_SPELLING = {
    "where_any": "any",
    "where_every": "every",
    "is_in": "in",
    "starts_with": "starts",
    "ends_with": "ends",
    "is_missing": "missing",
}

# The five questions, which are words between two values in the text form and
# functions with the column first in both bindings.
QUESTIONS = {"starts_with", "ends_with", "contains", "is_in", "is_missing"}


# The launcher names R exports beside its verbs, for the same reason.
#
# **Each one has to be in both languages.** `use_engine` was R's alone until
# 2026-12-23, and this file called that idiom.
R_EXTRA = {"collect", "run", "show_as", "show_steps", "god_sql", "god_table", "use_engine"}


def engine_vocabulary() -> dict[str, set[str]]:
    # The binding's own resolution, `GOD_CLI` included, rather than a private
    # copy of the path. A private copy is how this harness once asked a
    # different engine than the one the sentences ran on.
    sys.path.insert(0, str(ROOT / "py-pkg" / "god"))
    from god.run import GodError, _binary

    try:
        engine = _binary()
    except GodError as refusal:
        print(refusal, file=sys.stderr)
        raise SystemExit(1)
    out = subprocess.run(
        [engine, "--vocabulary"], capture_output=True, text=True, check=True
    ).stdout
    words: dict[str, set[str]] = {}
    for line in out.splitlines():
        if not line.strip():
            continue
        role, word = line.split("\t", 1)
        words.setdefault(role, set()).add(word)
    return words


def r_exports() -> set[str]:
    namespace = (ROOT / "r-pkg" / "god" / "NAMESPACE").read_text()
    return set(re.findall(r"^export\(([^)]+)\)", namespace, re.MULTILINE))


def python_exports() -> set[str]:
    sys.path.insert(0, str(ROOT / "py-pkg" / "god"))
    import god

    return set(god.__all__)


def python_argument_names(word: str) -> list[str]:
    """The names a Python function takes its arguments by, in order."""
    import inspect

    import god

    takes = inspect.signature(getattr(god, word)).parameters.values()
    return [p.name for p in takes if p.kind is p.POSITIONAL_OR_KEYWORD]


def r_argument_names() -> dict[str, list[str]]:
    """R's `god_arguments`, read from the source the way the suite loads it."""
    probe = (
        'suppressMessages(pkgload::load_all("r-pkg/god", quiet = TRUE)); '
        'a <- god:::god_arguments; '
        'for (n in names(a)) cat(n, paste(a[[n]], collapse = ","), "\\n", sep = "\\t")'
    )
    out = subprocess.run(["Rscript", "-e", probe], capture_output=True, text=True,
                         check=True, cwd=ROOT).stdout
    names: dict[str, list[str]] = {}
    for line in out.splitlines():
        if line.strip():
            word, takes = line.split("\t")[:2]
            names[word] = takes.split(",") if takes else []
    return names


def python_verb(verb: str) -> dict[str, list]:
    """What a verb takes without a name, and what it takes by name with the
    value each has when it is left out."""
    import inspect

    import god

    takes = inspect.signature(getattr(god, verb)).parameters.values()
    left_out = {p.name: None if p.default is p.empty else p.default for p in takes}
    free = [p.name for p in takes if p.kind is p.POSITIONAL_OR_KEYWORD]
    named = sorted(p.name for p in takes if p.kind is p.KEYWORD_ONLY)
    return {"without a name": [(n, left_out[n]) for n in free], "by name": [(n, left_out[n]) for n in named]}


def r_verbs(verbs: set[str]) -> dict[str, dict[str, list]]:
    """The same, read from R's own list of each verb's arguments. The ones
    before `...` go in without a name, and the ones after it need theirs."""
    probe = (
        'suppressMessages(pkgload::load_all("r-pkg/god", quiet = TRUE)); '
        f'for (v in c({", ".join(chr(34) + v + chr(34) for v in sorted(verbs))})) {{ '
        'f <- formals(getExportedValue("god", v)); '
        'for (n in names(f)) cat(v, n, if (identical(f[[n]], quote(expr = ))) "NULL" else deparse(f[[n]]), "\\n", sep = "\\t") }'
    )
    out = subprocess.run(["Rscript", "-e", probe], capture_output=True, text=True,
                         check=True, cwd=ROOT).stdout
    values = {"NULL": None, "TRUE": True, "FALSE": False}
    taken: dict[str, dict[str, list]] = {}
    for line in out.splitlines():
        if line.count("\t") < 3:
            continue
        verb, name, value = line.split("\t")[:3]
        verb_takes = taken.setdefault(verb, {"without a name": [], "by name": [], "rest": False})
        if name == "...":
            verb_takes["rest"] = True
        elif name != ".data":
            place = "by name" if verb_takes["rest"] else "without a name"
            verb_takes[place].append((name, values.get(value, value.strip('"'))))
    for verb_takes in taken.values():
        del verb_takes["rest"]
        verb_takes["by name"].sort()
    return taken


def main() -> int:
    engine = engine_vocabulary()
    verbs = engine.get("verb", set())
    functions = set().union(
        engine.get("aggregate", set()),
        engine.get("scalar", set()),
        engine.get("window", set()),
    )
    words = engine.get("word", set())

    r = r_exports()
    py = python_exports()
    problems: list[str] = []

    print(f"the engine has {len(verbs)} verbs, {len(functions)} functions, "
          f"{len(words)} grammar words")

    for missing in sorted(verbs - r):
        problems.append(f"R does not export the verb `{missing}`")
    for missing in sorted(verbs - py):
        problems.append(f"Python does not export the verb `{missing}`")

    # R exports verbs and the launcher, and nothing else.
    for extra in sorted(r - verbs - R_EXTRA - set(BINDING_SPELLING)):
        problems.append(
            f"R exports `{extra}`, which is not a verb. R reads expressions out "
            "of the syntax tree and should bind none of them"
        )
    for extra in sorted(R_EXTRA - r):
        problems.append(f"R does not export `{extra}`")
    for extra in sorted(R_EXTRA - py):
        problems.append(f"Python does not export `{extra}`, which R does")

    # Everything Python exports is a verb, a function, a grammar word, or on the
    # short list above with its reason.
    known = verbs | functions | words | set(PYTHON_ONLY) | set(BINDING_SPELLING)
    for extra in sorted(py - known):
        problems.append(
            f"Python exports `{extra}`, which the grammar does not have. Add it "
            "to the vocabulary, or to PYTHON_ONLY with the reason it is Python's"
        )

    # **A binding spelling is only allowed while the word it carries is real.**
    # Otherwise this list becomes a place to park a name nothing checks — which
    # is the failure every other list in this file is shaped to prevent.
    #
    # Only Python has to *export* one. R reads its conditions out of the syntax
    # tree and binds no expression name at all, so `where_any` is a symbol there
    # exactly as `where` and `value` already are, and looking for it in
    # `NAMESPACE` would be looking in the wrong place.
    for spelled, word in sorted(BINDING_SPELLING.items()):
        if word not in words:
            problems.append(
                f"`{spelled}` is recorded as the binding spelling of `{word}`, "
                f"and the grammar has no word `{word}`"
            )
        if spelled not in py:
            problems.append(f"Python does not export `{spelled}`")

    # And every function the engine has is reachable from Python, since Python
    # evaluates expressions and cannot read one out of a tree.
    for missing in sorted(functions - py):
        problems.append(f"Python does not export the function `{missing}`")

    # **Every function takes its arguments by the same names in both.** Python
    # declares them; R reads the call unevaluated and keeps a list,
    # `god_arguments`, to match them by. A list is the thing that drifts, so it
    # is held to Python's signatures here, for every function the engine has
    # for the three column choosers, and for the five questions.
    r_names = r_argument_names()
    for word in sorted(functions | QUESTIONS | {"where", "where_any", "where_every"}):
        said_py = python_argument_names(word)
        said_r = r_names.get(word, [])
        if said_py != said_r:
            problems.append(
                f"`{word}` takes {said_py or 'no names'} in Python and "
                f"{said_r or 'no names'} in R"
            )

    # **Every verb takes the same arguments, with a name and without.**
    r_takes = r_verbs(verbs & r)
    for verb in sorted(verbs & r & py):
        for how, said_py in python_verb(verb).items():
            said_r = r_takes.get(verb, {}).get(how)
            if said_py != said_r:
                problems.append(f"`{verb}` takes {said_py} {how} in Python and {said_r} in R")

    if problems:
        for p in problems:
            print(f"  DISAGREE  {p}")
        print(f"\n{len(problems)} disagreement(s) between the engine and a binding")
        return 1

    print(f"the two bindings agree with the engine: {len(r)} R exports, "
          f"{len(py)} Python")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
