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

from .columns import Expr, GodError, _date_order_of, _in_python, _in_python_value, _spelled_name, piece
from .verbs import _name_in_caller, _ordered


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
    "right": "Keeping every row of the other table is the same join, starting from the other table",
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

    # `sort([col.customer, col.price], ascending=[True, False])`: the columns in a list of their own.
    if verb == "sort" and len(positional) == 1 and isinstance(positional[0], (list, tuple)):
        positional = tuple(positional[0])
    first = _column(positional[0]) if positional and isinstance(positional[0], (str, Expr)) else None
    if verb in ("sort", "rank"):
        keys = [_column(k) for k in positional if isinstance(k, (str, Expr))]
        if verb == "sort" and "by" in given:
            tell("by", f"Its columns go in unnamed: sort({_listed(given['by'])})")
            by = given["by"]
            keys = keys or [_column(k) for k in (by if isinstance(by, (list, tuple)) else [by])]
        turned = given.get("descending", given.get("reverse", None))
        if turned is None and "ascending" in given:
            up = given["ascending"]
            turned = [not u for u in up] if isinstance(up, (list, tuple)) else not up
        # One answer for every column, or a list with one for each.
        turned = list(turned) if isinstance(turned, (list, tuple)) else [bool(turned)] * max(len(keys), 1)
        if not any(turned):
            tell(("ascending", "descending", "reverse"), f"Smallest first is what `{verb}` does with nothing said")
        elif not keys:
            tell(("ascending", "descending", "reverse"), "Largest first is `desc=True`, beside the column")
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
        # Named by the reader's own `values`, or by `value` where they wrote god's.
        cells = _column(of("values")) if "values" in given else "col.value"
        made = of("aggfunc", "aggregate_function")
        made = _aggregate_of(made if isinstance(made, str) or callable(made) else "mean", cells) or f"average({cells})"
        tell(("aggfunc", "aggregate_function"), f"What to do with several values in one cell goes in `value`: value={made}")
        tell("fill_value", f"What an empty cell holds is missing={_shown(of('fill_value'))}. It needs `giving` beside it, "
                           "with the names of the columns that `widen` makes")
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
        tell("fill_value", "Fill the new rows in the next step, with `fill_missing`")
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
    # A table with no name is called what the signature calls it.
    what, first = ("a number of rows", _shown(first)) if verb.startswith("take") else \
        ("the other table", _name_in_caller(first, None) or "other")
    return f"`{verb}` takes {what}, and anything after it by name: {verb}({', '.join([first, *named])})"


# The functions that reduce a group to one value, whose group is the verb's.
_REDUCES = ("total", "average", "median", "smallest", "largest", "standard_deviation",
            "first", "last", "unique_count", "row_count", "join_rows", "rank", "running_total",
            "previous", "following", "rolling", "latest")


# The other libraries' words most often misspelled, by the verb they reach.
_THEIRS = {"sort": ("ascending", "descending", "reverse"), "join": ("how", "suffixes"),
           "widen": ("columns", "values", "aggfunc"), "lengthen": ("id_vars", "value_vars", "var_name", "value_name")}


def misfit(function, args: tuple, kwargs: dict):
    """Why the arguments do not fit the function, in god's words. None where
    they do, and the `TypeError` came from somewhere else.

    **A `keep` with a `by` goes on to the engine** (2026-12-26), as a verb of its own that no
    sentence allows: the engine shows the step that makes the group's answer a column, and the
    question asked of it."""
    name = function.__name__
    if name == "keep" and args and all(isinstance(each, Expr) for each in args) and set(kwargs) == {"by"}:
        from .verbs import _Verb, _grouping

        grouping = _grouping(kwargs["by"])
        # Two questions beside a `by` go on as one (2026-12-27).
        asked = args[0]
        for each in args[1:]:
            asked = asked & each
        return _Verb("keep", lambda: f"keep where {asked._text}{grouping}", brings=asked._brings)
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


def _aggregate_of(word, column: str) -> str | None:
    """pandas' word for an aggregate, `"mean"` or `np.mean`, called on a column as god writes it."""
    word = word if isinstance(word, str) else getattr(word, "__name__", "")
    if word in ("size", "count", "len"):
        return "row_count()"
    return f"{_AGGREGATES[word]}({column})" if word in _AGGREGATES else None


def aggregated_all(given: dict, verb: str) -> str:
    """pandas' `agg({"price": "mean", "n": ["sum", "max"]})`, as the engine is handed it: values
    with no name, which it shows with one each. A dictionary of values is told where a name goes."""
    parts = []
    for column, words in given.items():
        for word in words if isinstance(words, (list, tuple)) else [words]:
            made = None if isinstance(word, Expr) or not isinstance(column, str) else _aggregate_of(word, f"[{piece(column)}]")
            if made is None:
                raise GodError(f"`{verb}` takes each new column's name in front of its value, and not a dictionary: {_pairs(given, verb)}")
            parts.append(made)
    if verb != "summarize" or not parts:
        raise GodError(f"`{verb}` takes each new column's name in front of its value, and not a dictionary: {_pairs(given, verb)}")
    return ", ".join(parts)


def _pairs(given: dict, verb: str) -> str:
    """A dictionary's names and values, as the verb takes them."""
    said = []
    for name, value in given.items():
        if not isinstance(name, str):
            return f"{verb}(margin=col.revenue - col.cost)"
        shown = _shown(value)
        said.append(f"{name}={shown}" if name.isidentifier() and not keyword.iskeyword(name) else f"**{{{name!r}: {shown}}}")
    return f"{verb}({', '.join(said)})"


def aggregated(values: dict, by) -> str | None:
    """pandas' `agg(most=("revenue", "max"))` and `agg(revenue="max")`, as god
    writes each, or None where no value is either. The second is a text value
    to god, which `summarize` refuses whatever it says.

    **The whole step is written** (2026-12-27), with each value beside it and its `by`:
    `summarize(n="count", by="customer")` was shown with no `by`, which counts the whole table."""
    said, counts, found = [], None, False
    for name, value in values.items():
        made = None
        if isinstance(value, tuple) and len(value) == 2 and isinstance(value[0], str) and (isinstance(value[1], str) or callable(value[1])):
            made = _aggregate_of(value[1], _spelled_name(value[0]))
            if value[1] == "count" and counts is None:
                counts = value[0]
        elif isinstance(value, str):
            made = _aggregate_of(value, _spelled_name(name))
        found |= made is not None
        said.append(f"{name}={made or _shown(value)}")
    if not found:
        return None
    if by is not None:
        said.append(f"by={_column(by)}")
    # pandas' `count` leaves out the missing values, and a count of rows does not.
    beside = f". `count` leaves out the rows where `{counts}` is missing, which is total(to_number(~is_missing({_spelled_name(counts)})))" \
        if counts is not None else ""
    return f"pandas names an aggregate in quotes, and god calls it as a function: summarize({', '.join(said)}){beside}"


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
