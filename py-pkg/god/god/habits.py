"""What a reader's hands write from pandas and polars, told in god's words.

**A refusal here changes no answer** (2026-12-22). Each sentence was refused
before, by Python itself: `sort() got an unexpected keyword argument
'ascending'`, `keep() takes 1 positional argument but 2 were given`. That names
the word and nothing else, at the point where a reader from another library
starts, and never says what god calls the same thing.

The words themselves are the engine's. What stands here is only another
library's argument names, which the engine is never handed.
"""

import difflib
import inspect
import keyword

from .columns import Expr, GodError, _date_order_of, _in_python, _in_python_value, _spelled_name
from .verbs import _ordered


class Misfit(GodError, TypeError):
    """An argument a verb does not take.

    **A `TypeError` as well**, which is what Python raises for one, so code that
    catches that still does.
    """

    __module__ = "god"
    __qualname__ = "GodError"


def _shown(value) -> str:
    """A value as the reader would write it in an example, or the dots."""
    if isinstance(value, Expr):
        return _in_python(value._text) or "..."
    if isinstance(value, (list, tuple)):
        parts = [_shown(v) for v in value]
        return "..." if "..." in parts else f"[{', '.join(parts)}]"
    return _in_python_value(value) or "..."


def _column(value) -> str:
    """A column named the way another library takes one, in quotes, or a list
    of them, spelled as god's."""
    if isinstance(value, str):
        return _spelled_name(value)
    if isinstance(value, (list, tuple)):
        parts = [_column(v) for v in value]
        return parts[0] if len(parts) == 1 else f"[{', '.join(parts)}]"
    return _shown(value)


def _listed(value) -> str:
    """The same columns, one after another."""
    spelled = _column(value)
    return spelled[1:-1] if spelled.startswith("[") else spelled


def _keys(ours, theirs) -> str:
    ours = list(ours) if isinstance(ours, (list, tuple)) else [ours]
    theirs = list(theirs) if isinstance(theirs, (list, tuple)) else [theirs]
    pairs = [a if a == b else f"{a} == {b}" for a, b in zip(map(_column, ours), map(_column, theirs))]
    return pairs[0] if len(pairs) == 1 else f"[{', '.join(pairs)}]"


def _joined(given: dict) -> str | None:
    """What `on`, `left_on` and `right_on` are here."""
    if "left_on" in given and "right_on" in given:
        return f"The keys go in `by`, this table's name first: by={_keys(given['left_on'], given['right_on'])}"
    if "on" in given:
        return f"The keys go in `by`: by={_column(given['on'])}"
    if "left_on" in given or "right_on" in given:
        return "The keys go in `by`, this table's name first: by=col.customer_id == col.id"
    return None


_SURVIVORS = {
    "left": "The rows of this table all stay, which is what `join` does with nothing said",
    "inner": 'Keeping only the rows with a partner is unmatched="none"',
    "outer": 'Keeping every row of both tables is unmatched="both"',
    "full": 'Keeping every row of both tables is unmatched="both"',
    "right": "Keeping every row of the other table is this join with the two tables the other way round",
    "semi": "Keeping the rows with a partner, and no column of the other table, is `keep(matching(other, by=...))`",
    "anti": "Keeping the rows with no partner is `keep(~matching(other, by=...))`",
    "cross": "Every row beside every row of another table is a join god does not have",
}


def other_arguments(verb: str, given: dict, positional: tuple = ()) -> str:
    """What god calls the arguments of another library's, all told at once, or
    nothing where there is nothing to say of any of them."""
    said, named = [], []

    def tell(words, sentence):
        words = [w for w in ((words,) if isinstance(words, str) else words) if w in given]
        if words:
            named.extend(words)
            if sentence not in said:
                said.append(sentence)

    def of(*words):
        return next((given[w] for w in words if w in given), None)

    first = _column(positional[0]) if positional and isinstance(positional[0], (str, Expr)) else None
    if verb in ("sort", "rank"):
        keys = [_column(k) for k in positional if isinstance(k, (str, Expr))]
        if verb == "sort" and "by" in given:
            tell("by", f"Its columns go in unnamed: sort({_listed(given['by'])})")
            by = given["by"]
            keys = keys or [_column(k) for k in (by if isinstance(by, (list, tuple)) else [by])]
        keys = keys or ["col.revenue"]
        turned = given.get("descending", given.get("reverse", None))
        if turned is None and "ascending" in given:
            up = given["ascending"]
            turned = [not u for u in up] if isinstance(up, (list, tuple)) else not up
        # One answer for every column, or a list with one for each.
        turned = list(turned) if isinstance(turned, (list, tuple)) else [bool(turned)] * len(keys)
        if not any(turned):
            tell(("ascending", "descending", "reverse"), f"Smallest first is what `{verb}` does with nothing said")
        else:
            turned = turned if len(turned) == len(keys) else [True] * len(keys)
            tell(("ascending", "descending", "reverse"), f"Largest first is `desc`: {_ordered(keys, turned, verb)}")
    if verb == "sort":
        if "na_position" in given or "nulls_last" in given:
            last = given.get("na_position") == "last" or given.get("nulls_last") is True
            tell(("na_position", "nulls_last"), f'Where the rows with no value go is missing="{"last" if last else "first"}"')
    elif verb in ("join", "matching"):
        keys = _joined(given)
        if keys:
            tell(("on", "left_on", "right_on"), keys)
        if "how" in given:
            tell("how", _SURVIVORS.get(given["how"] if isinstance(given["how"], str) else "",
                                       'Whose unmatched rows stay is `unmatched`: "this", "none" or "both"'))
        tell(("suffixes", "suffix", "lsuffix", "rsuffix"),
             "Two columns of one name never arrive here, so rename one before the join: rename(new_name=col.old_name)")
    elif verb == "lengthen":
        tell(("id_vars", "index"), f"The columns that stay go in `all_but`: lengthen(all_but({_listed(of('id_vars', 'index'))}))")
        tell(("value_vars", "on"), f"The columns that become rows go in unnamed: lengthen({_listed(of('value_vars', 'on'))})")
        tell(("var_name", "variable_name"), f"The column of names is `name`: name={_column(of('var_name', 'variable_name'))}")
        tell("value_name", f"The column of values is `value`: value={_column(of('value_name'))}")
    elif verb == "widen":
        tell(("columns", "on"), f"The column the new names come from is `name`: name={_column(of('columns', 'on'))}")
        tell("values", f"What fills the cells is `value`: value={_column(of('values'))}")
        tell("index", f"The columns that say which rows go together are `by`: by={_column(of('index'))}")
        tell(("aggfunc", "aggregate_function"), "What to do with several values in one cell goes in `value`: value=average(col.mark)")
        tell("fill_value", f"What an empty cell holds is `missing`, and `giving` names the columns it makes: "
                           f"missing={_shown(of('fill_value'))}, giving=[col.q1, col.q2]")
    elif verb in ("pick", "drop_missing"):
        word = next((w for w in ("columns", "subset", "items", "axis", "how") if w in given), None)
        if word in ("columns", "subset", "items"):
            tell(word, f"Its columns go in unnamed: {verb}({_listed(given[word])})")
        elif verb == "pick" and word is None:
            new, old = next(iter(given.items()))
            if isinstance(old, Expr) and old._column is not None:
                tell(new, f"It chooses columns by the names they have, and a new name is a step of its own: rename({new}={_shown(old)})")
    elif verb in ("take", "take_last"):
        tell(("with_ties", "keep"), "Rows level with the last one are `ties`: ties=True")
    elif verb == "add_combinations":
        tell("fill_value", "The new rows are filled in the next step: fill_missing(revenue=0)")
    elif verb in ("to_date", "to_datetime"):
        order = _date_order_of(of("format"), of("dayfirst", "day_first") is True)
        if "format" in given or order:
            tell(("format", "dayfirst", "day_first"),
                 f"Which part comes first is said in words, and year first needs none: {verb}({first or 'col.date'}{order})")
    elif verb in _REDUCES and "by" in given:
        tell("by", f"The group goes in the verb, beside the answer: summarize(answer={verb}({first or 'col.revenue'}), by={_column(given['by'])})")
    if not said:
        return ""
    words = [f"`{w}`" for w in given if w in named]
    listed = f"no argument called {words[0]}" if len(words) == 1 else \
        f"no arguments called {', '.join(words[:-1])} and {words[-1]}"
    return f"`{verb}` takes {listed}. {'. '.join(said)}"


def _by_name(verb: str, args: tuple) -> str:
    """`take(2, col.region)`, with the group's name left out, shown with it, as
    R shows its own. Empty where there is no telling what was meant."""

    def kind(value) -> str:
        if isinstance(value, bool):
            return "ties"
        if verb == "join" and isinstance(value, str) and value in ("this", "none", "both"):
            return "unmatched"
        return "by"

    first, *given = args
    columns = [v for v in given if kind(v) == "by"]
    rest = [(kind(v), v) for v in given if kind(v) != "by"]
    if any(isinstance(v, (int, float)) and not isinstance(v, bool) for v in given):
        return ""
    if len({k for k, _ in rest}) < len(rest) or (not verb.startswith("take") and "ties" in dict(rest)):
        return ""
    named = [f"by={_column(columns[0] if len(columns) == 1 else columns)}"] if columns else []
    named += [f"{k}={_shown(v)}" for k, v in rest]
    # A table has no name here, so the other one is called what the signature calls it.
    what, first = ("a number of rows", _shown(first)) if verb.startswith("take") else ("the other table", "other")
    return f"`{verb}` takes {what}, and anything after it by name: {verb}({', '.join([first, *named])})"


# The functions that reduce a group to one value, whose group is the verb's.
_REDUCES = ("total", "average", "median", "smallest", "largest", "standard_deviation",
            "first", "last", "unique_count", "row_count", "join_rows", "rank", "running_total",
            "previous", "following", "rolling", "latest")


# The other libraries' words most often misspelled, by the verb they reach.
_THEIRS = {"sort": ("ascending", "descending", "reverse"), "join": ("how", "suffixes"),
           "widen": ("columns", "values", "aggfunc"), "lengthen": ("id_vars", "value_vars", "var_name", "value_name")}


def misfit(function, args: tuple, kwargs: dict) -> str | None:
    """Why the arguments do not fit the function, in god's words. None where
    they do, and the `TypeError` came from somewhere else."""
    name = function.__name__
    signature = inspect.signature(function)
    try:
        signature.bind(*args, **kwargs)
        return None
    except TypeError as error:
        plain = str(error)
    takes = signature.parameters
    if any(p.kind is p.VAR_KEYWORD for p in takes.values()):
        extra = {}
    else:
        extra = {k: v for k, v in kwargs.items() if k not in takes}
    if extra:
        told = other_arguments(name, extra, args)
        if told:
            return told
        # A misspelling of another library's word, `desending`, is told what the
        # word itself is.
        wrong, value = next(iter(extra.items()))
        meant = difflib.get_close_matches(wrong, _THEIRS.get(name, ()), n=1, cutoff=0.8)
        if meant:
            told = other_arguments(name, {meant[0]: value}, args)
            return f"`{name}` takes no argument called `{wrong}`.{told.partition('.')[2]}"
        near = difflib.get_close_matches(wrong, list(takes), n=1)
        # **One `=` where `==` was meant** (2026-12-22), the slip most often
        # made with a condition: `keep(region="West")` was told that `keep`
        # takes no argument called `region`, and nothing of the second `=`.
        if name == "keep" and not near and wrong not in ("by", "axis", "inplace"):
            asked = [_shown(a) for a in args] + [
                f"is_in({_spelled_name(k)}, {_shown(list(v))[1:-1]})" if isinstance(v, (list, tuple, set)) else f"{_spelled_name(k)} == {_shown(v)}"
                for k, v in extra.items()
            ]
            # A comparison needs its own parentheses beside `&`, and a call has its own.
            joined = asked[0] if len(asked) == 1 else " & ".join(a if a.startswith("is_in(") else f"({a})" for a in asked)
            return (f"`keep` takes no argument called `{wrong}`. One `=` names an argument, and `==` asks whether "
                    f"two values are the same: keep({joined})")
        words = ", ".join(f"`{p.name}`" for p in takes.values() if p.kind is not p.VAR_POSITIONAL)
        then = f" Did you mean `{near[0]}`?" if near else f" It takes {words}" if words else ""
        return f"`{name}` takes no argument called `{wrong}`.{then}"
    room = [p for p in takes.values() if p.kind in (p.POSITIONAL_ONLY, p.POSITIONAL_OR_KEYWORD)]
    if len(args) > len(room) and not any(p.kind is p.VAR_POSITIONAL for p in takes.values()):
        if name == "keep":
            # A quantifier and `matching` cannot be spelled back, and are the
            # whole question a `keep` asks, so a second one is its own step.
            questions = [_shown(a) for a in args]
            if "..." not in questions:
                joined = " & ".join(f"({q})" for q in questions)
                return f"`keep` takes one question. Two that both have to hold are joined by `&`: keep({joined})"
            return "`keep` takes one question. Two that both have to hold are joined by `&`, or asked in a step each"
        if name == "add_rows":
            return "`add_rows` takes one table. Another is a step of its own: add_rows(first) >> add_rows(second)"
        if name == "rename" and isinstance(args[0], dict):
            return renamed(args[0])
        if name in ("take", "take_last", "join", "matching"):
            told = _by_name(name, args)
            if told:
                return told
        if name == "total" and all(isinstance(a, Expr) for a in args):
            return ("`total` adds one column down its rows. Across the columns of each row, the grammar writes it "
                    f"out: {' + '.join(_shown(a) for a in args)}")
        if name in ("average", "smallest", "largest") and all(isinstance(a, Expr) and a._column is not None for a in args):
            listed = ", ".join(f'"{a._column}"' for a in args)
            return (f"`{name}` reads one column down its rows. To read across the columns of each row, ask for them "
                    f"with `where`: {name}(where(is_in(name, {listed})))")
        if name in ("smallest", "largest") and len(args) == 2 and all(isinstance(a, Expr) for a in args):
            a, b = (_shown(x) for x in args)
            sign = ">" if name == "largest" else "<"
            return (f"`{name}` reads one column down its rows. Across the columns of each row, the grammar writes it "
                    f"out: when(({a} {sign} {b}) | is_missing({b}), {a}, otherwise={b})")
        words = ", ".join(f"`{p.name}`" for p in takes.values())
        return f"`{name}` was handed more than it takes. It takes {words}" if words else f"`{name}` takes nothing"
    # A place left empty: Python names it, and its words are plain enough.
    return f"`{name}`" + plain.removeprefix(name) if plain.startswith(name) else f"`{name}`: {plain}"


# pandas' names for the aggregates, as `agg` takes them in quotes.
_AGGREGATES = {
    "mean": "average", "sum": "total", "min": "smallest", "max": "largest", "median": "median",
    "std": "standard_deviation", "nunique": "unique_count", "first": "first", "last": "last",
}


def aggregated(name: str, value) -> str | None:
    """pandas' `agg(most=("revenue", "max"))` and `agg(revenue="max")`, as god
    writes each, or None where the value is neither. The second is a text value
    to god, which `summarize` refuses whatever it says."""
    if isinstance(value, tuple) and len(value) == 2 and all(isinstance(v, str) for v in value):
        column, word = value
    elif isinstance(value, str):
        column, word = name, value
    else:
        return None
    if word in ("size", "count"):
        said = "row_count()"
    elif word in _AGGREGATES:
        said = f"{_AGGREGATES[word]}({_spelled_name(column)})"
    else:
        return None
    return f"pandas names an aggregate in quotes, and god calls it as a function: summarize({name}={said})"


def renamed(pairs: dict) -> str:
    """pandas' and polars' `rename({"old": "new"})`, as god writes it."""
    said = []
    for old, new in pairs.items():
        if not isinstance(old, str) or not isinstance(new, str):
            said = []
            break
        if new.isidentifier() and not keyword.iskeyword(new):
            said.append(f"{new}={_spelled_name(old)}")
        else:
            said.append(f"**{{{new!r}: {_spelled_name(old)}}}")
    return ("`rename` takes the new name first and the column after it, not a dictionary: "
            f"rename({', '.join(said) or 'area=col.region'})")
