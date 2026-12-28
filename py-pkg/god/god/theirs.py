"""The steps of pandas and of polars, asked of a pipeline: `west.sort_values("price", ascending=False)`, `west[west.price > 5]`.

A pipeline has none of these, and the most that was said was god's word with dots behind it. **What stands here runs nothing.**
What the reader gave goes behind their word in the grammar's text form, and the engine answers with god's word for it and with the
whole step, tried on the pipeline's own columns. R's half does this for dplyr's verbs, and Julia's for the functions of
DataFrames.jl (2026-12-27).
"""

from __future__ import annotations

import ast
import functools
import operator
import re
import types
from typing import NamedTuple

from . import verbs
from .columns import Expr, GodError, _bare, _spelled_name, _value, as_a_reader_writes, col, is_frame, name_of, piece
from .each import asked_of, made_of
from .habits import _aggregate_of
from .line import _COMPARES, _JOINS, _SIGNS, Named, Several, _names_of, _part_of, _Unread, asked_of_the_plan, in_gods_columns, in_gods_words
from .line import _Questioned, _RowOfEach, name_it_gets, readers_frame
from .verbs import _UNGIVEN, _VERBS, Pipeline, _grouping, _in_a_list, _key, _name_in_caller, _NotYetATable, _other, _Verb

_AFTER = "a step goes after `>>`, and not after a dot"


class _Step(NamedTuple):
    """A step in another library's word: the word, what stands behind it, and the table that it brings."""

    word: str
    rest: str = ""
    brings: tuple | None = None
    # The columns that it leaves in the table, where it leaves the others out.
    only: tuple = ()
    # What is said behind the line.
    beside: str = ""
    # The columns whose empty rows it leaves out, as pandas' `groupby` does with the ones it goes by.
    without: tuple = ()
    # The columns whose missing values a `first` or a `last` of theirs passes over, each behind its word.
    past: tuple = ()


# A verb of another library's for each of god's. The engine reads what stands behind it as god's own, and shows the step that it
# stands for: that is how a step in the text form is written in Python's spelling.
_ANOTHERS = {
    "keep": "filter", "pick": "select", "add": "mutate", "summarize": "summarise", "sort": "arrange", "take": "head",
    "take_last": "tail", "join": "left_join", "add_rows": "bind_rows", "drop_duplicates": "distinct", "rename": "rename_with",
    "drop_missing": "drop_na", "fill_missing": "replace_na", "add_combinations": "complete", "lengthen": "melt", "widen": "pivot",
}


class After:
    """`west.sort_values`, waiting for what stands in its parentheses."""

    __slots__ = ("_plan", "_called", "_front")

    def __init__(self, plan: Pipeline, called: str):
        # The reader's name for the pipeline is found where they wrote it, and not where a notebook shows this.
        self._plan, self._called, self._front = plan, called, f"{_name_in_caller(plan, 'pipeline')} >> "

    def __call__(self, *args, **kwargs):
        if self._called in ("groupby", "group_by"):
            return _in_groups(self._plan, self._called, self._front, args, kwargs)
        raise _NotYetATable(_said(self._plan, self._called, self._front, args, kwargs))

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        raise _NotYetATable(_alone(self._called, self._front))

    # Shown at a prompt without its parentheses.
    def __repr__(self):
        raise _NotYetATable(_alone(self._called, self._front))


def _alone(called: str, front: str, how=None) -> str:
    """The word without what it was given, where that has no words here. `how` is what a `merge` was given by that name."""
    said, step = verbs._step_after_a_dot(called)
    if called == "merge" and how not in (None, "inner"):
        # It was told `unmatched="none"`, which drops the rows that `how="left"` keeps.
        said, step = ". god's word for `.merge` is `join`", 'join(..., unmatched="both")' if how in ("outer", "full") else "join(...)"
    return f"{_AFTER}{said}: `{front}{step}`"


def _said(plan: Pipeline, called: str, front: str, args: tuple, kwargs: dict, whole: _OfAll | None = None) -> str:
    """What is said of `plan.called(*args, **kwargs)`: god's word for it, and the reader's own step. `whole` has the groups that a value
    in it was worked out in."""
    try:
        args, kwargs = in_gods_columns(args, kwargs)
        try:
            # `west.sort(col.price, desc=True)`, a verb of god's with what it takes.
            given = getattr(verbs, called)(*args, **kwargs) if called in _VERBS else None
        except GodError:
            # What pandas and polars give a method of that name is read below.
            if called not in _READ:
                raise
            given = None
        if given is None and called not in _READ:
            raise _Unread
        if given is None:
            step = _READ[called](*args, **kwargs)
            if called == "assign":
                step = _with_its_answers(plan, step, whole)
            if whole is not None:
                step = step._replace(rest=step.rest + whole._step(*kwargs.values()))
        else:
            rest = given._write().removeprefix(called).lstrip()
            # god's own word has the line for a function of the names.
            step = _Step(called if rest.startswith("as function(") else _ANOTHERS[called], rest, given._brings)
        ours, told = _of(plan, step, front)
    except (_Unread, TypeError):
        return _alone(called, front, kwargs.get("how"))
    except GodError as refusal:
        return f"{_AFTER}. {_first_line(refusal)}"
    if called == "rename":
        # The engine's word for it is dplyr's `rename_with`, and says that one alone.
        told = told.removeprefix(", which makes each new name from the old one, `name`")
    if ours is None or called in _VERBS:
        return f"{_AFTER}{told}"
    return f"{_AFTER}. god's word for `.{called}` is `{ours}`{told}"


def _with_counts(plan: Pipeline, step: _Step) -> str:
    """What stands behind the word, with each `how_many([price])` as the rows that have a price, or all of them where none is empty, and with
    `different([kind])` as pandas' `nunique(dropna=False)`."""
    def rows(found) -> str:
        there = found[1] == "value" or _is_empty_somewhere(plan, found[1].strip("[]"))
        return f"total(to_number({found[1]} is not missing))" if there else "row_count()"

    def kinds(found) -> str:
        there = found[1] == "value" or _is_empty_somewhere(plan, found[1].strip("[]"))
        return f"unique_count({found[1]})" + (f" + to_number(total(to_number({found[1]} is missing)) > 0)" if there else "")

    rest = re.sub(r"\bdifferent\((\[[^\[\]]+\]|value)\)", kinds, re.sub(r"\bhow_many\((\[[^\[\]]+\]|value)\)", rows, step.rest))
    # The largest of a yes and a no is no word's here.
    if step.rest.startswith('where name is not "" as ') and re.search(r"as (?:largest|smallest)\(", rest):
        try:
            _names_of(plan._then(f"summarize {rest}"))
        except GodError:
            rest = rest.replace('where name is not ""', 'where kind is not "truth"')
    return rest


def _first_line(refusal: GodError) -> str:
    """What the engine said, without the place it points at, which is in no line of the reader's."""
    return str(refusal).strip().split("\n")[0].removeprefix("illegal: ")


def _of(plan: Pipeline, step: _Step, front: str) -> tuple[str | None, str]:
    """God's verb for the step, or None where several do it, and what the engine says behind that word, with `front`, the
    pipeline, in front of each line."""
    if step.only and set(_columns_of(plan)) - set(step.only):
        # pandas' `melt` leaves out every column that it was not given.
        plan = plan._then(f"pick [{', '.join(step.only)}]")
        front += f"pick({', '.join(map(_spelled_name, step.only))}) >> "
    # **The line answered with a row more** (2026-12-28), for the rows with no shop, which are a group of their own here.
    gone = [each for each in dict.fromkeys(step.without) if _is_empty_somewhere(plan, each)]
    beside = f"{step.beside}. pandas leaves out the rows with no {' and no '.join(f'`{each}`' for each in gone)}. Without the `drop_missing` they are a group of their own" if gone else step.beside
    if past := [(word, each) for word, each in step.past if _is_empty_somewhere(plan, each)]:
        # pandas' `first` is of the values that are there, and god's of the rows.
        word, each = past[0]
        beside += f". pandas' `{word}` passes over a missing value, and god's gives it where it stands {word}"
        if step.word != "mutate" and step.rest.count("] as ") == 1:
            gone = list(dict.fromkeys([*gone, each]))
            beside += f". So the `drop_missing` takes out the rows with no `{each}`, and a group that has none"
        elif step.word != "mutate" and "(value)" not in step.rest:
            named = ", ".join(_spelled_name(each) for each in dict.fromkeys(each for _, each in past))
            beside += f". `drop_missing({named})` in a step before takes those rows out, for every value of this step"
    if gone:
        plan = plan._then(f"drop_missing [{', '.join(gone)}]")
        front += f"drop_missing({', '.join(map(_spelled_name, gone))}) >> "
    step = step._replace(beside=beside, rest=_with_counts(plan, step))
    asked = _Verb(step.word, lambda: f"{step.word} {step.rest}".rstrip(), step.brings)._apply(plan)
    try:
        _names_of(asked)
    except GodError as refusal:
        said, mark = _first_line(refusal), f"`{step.word}` is not one of the verbs. "
        if step.word in _VERBS and "`: " not in said and re.search(rf": `{step.word}\(", said):
            # The word is god's too, and what is wrong is what it was given.
            mark, said = "", f"{said[:1].upper()}{said[1:]}"
        elif not said.startswith(mark):
            # A step in front of this one is wrong.
            raise
    else:
        raise _Unread
    said = said.removeprefix(mark)
    ours = re.match(r"The grammar's word for it is `(\w+)`", said)
    told = f". {said}" if ours is None else said[ours.end():]
    if ours is not None and not step.rest:
        told += f": `{ours[1]}()`"
    told = re.sub(rf"`(?:>> )?(?=(?:{'|'.join(_VERBS)})\()", f"`{front}", told) + step.beside
    return ours and ours[1], told


def _has_a_gap(table, name: str) -> bool:
    """Whether the column has a gap in a table that is held here. Only such a table is asked."""
    from .run import _has_gaps, _names

    names = _names(table) if is_frame(table) else []
    return name in names and _has_gaps(table, names.index(name))


# What makes a value where there is none, and what may make none where there is a value.
_GIVES_AN_ANSWER = re.compile(r"\b(?:first_present|row_count|row_number|unique_count|join_text|matching)\(| is (?:not )?missing\b")
_MAY_GIVE_NONE = re.compile(r"\b(?:previous|next|change|rolling\w*|when|look_up|to_number|to_date|to_datetime|split_text|digits_of|remainder|running_\w+|matching_part)\(|/")


def _is_empty_somewhere(plan: Pipeline, name: str) -> bool:
    """Whether the column may have a gap where the pipeline has come to.

    **A column that a step has made, or that a join has brought, was never asked about** (2026-12-28), so a group by one of these had a row
    more than pandas' own and no word of it. What it is made of is asked instead."""
    steps = list(plan.steps)
    while steps:
        step = steps.pop()
        verb = step.partition(" ")[0]
        if verb == "drop_missing" and (step == verb or f"[{name}]" in step or re.search(rf"[\[ ]{re.escape(name)}[,\]]", step)):
            return False
        if verb == "fill_missing" and f"[{name}]" in step:
            return False
        if verb == "rename" and (old := re.search(rf"\[{re.escape(name)}\] as \[([^\[\]]+)\]", step)):
            name = old[1]
        elif verb in ("add", "summarize") and (made := _what_makes(step, name)) is not None:
            if _GIVES_AN_ANSWER.search(made):
                return False
            before = Pipeline(plan.source, plan.tables, tuple(steps), plan.origins)
            return _MAY_GIVE_NONE.search(made) is not None or any(_is_empty_somewhere(before, each) for each in re.findall(r"\[([^\[\]]+)\]", made))
        elif verb == "join" and name not in _columns_of(Pipeline(plan.source, plan.tables, tuple(steps), plan.origins)):
            # A row with no partner has nothing in the columns that the other table brings.
            other = re.match(r"join \[?([^\[\] ]+)", step)
            return 'unmatched "none"' not in step or other is None or _has_a_gap(plan.tables.get(other[1]), name)
    return _has_a_gap(plan.tables.get(plan.source), name)


def _what_makes(step: str, name: str) -> str | None:
    """The value of a new column in a step of the text form, `[price] * 2` in `add [double] as [price] * 2, [n] as 1`."""
    begins = f"[{name}] as "
    at = step.find(begins)
    if at < 0:
        return None
    text, depth, quoted = step[at + len(begins):], 0, False
    for i, sign in enumerate(text):
        quoted ^= sign == '"'
        depth += 0 if quoted else {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(sign, 0)
        if not quoted and depth == 0 and (sign == "," or text.startswith(" by ", i)):
            return text[:i]
    return text


def _columns_gone_by(keys: list) -> tuple:
    """The columns of `groupby("shop")` and `groupby(col.day.dt.to_period("M"))`, whose value is empty where the column's is."""
    names = []
    for each in keys:
        text = each._text if isinstance(each, Expr) else ""
        if isinstance(each, str):
            names.append(each)
        # A question has an answer for a missing value too, and these fill it.
        elif not re.search(r" (?:is|in|and|or) |[<>]|(?<!\w)not |(?:is_?na|is_?null|not_?na|fill\w*|where|mask|is_?in|contains|startswith|endswith|match|between"
                           r"|combine_first|first_present|is_missing|when|select|replace|map|apply)\(", text):
            names += re.findall(r"\[([^\[\]]+)\]", text)
    return tuple(names)


def with_gods_columns(ours: str) -> str | None:
    """What is said of a step of god's with polars' columns in it: the reader's own step with god's. `ours` is said first where the
    engine has more to say of that step. None where the line does not show one."""
    found = in_gods_words()
    if found is None:
        return None
    step, made = found
    try:
        if isinstance(made, Pipeline):
            _names_of(made)
    except GodError:
        verb, _, rest = made.steps[-1].partition(" ")
        return ours + _of(Pipeline(made.source, made.tables, made.steps[:-1], made.origins), _Step(_ANOTHERS[verb], rest), front="")[1]
    return f"With god's columns the step is `{step}`"


# -- what was given, in the grammar's words ------------------------------------


def _names(*given) -> list[str]:
    """The columns in `"price"`, `["id", "price"]` and `col.price`, as a bracket holds them."""
    found = []
    for each in given:
        listed = _in_a_list(each)
        if listed is not None:
            found += _names(*listed)
        elif isinstance(each, str) or isinstance(each, Expr) and each._column is not None:
            found.append(name_of(each, "pick"))
        else:
            raise _Unread
    if not found:
        raise _Unread
    return found


def _bracket(*given) -> str:
    return f"[{', '.join(_names(*given))}]"


def _flat(given) -> list:
    """`select("id", "price")` and `select(["id", "price"])` give the same columns."""
    return [each for one in given for each in (_in_a_list(one) or [one])]


def _piece(value):
    """A value of theirs as a piece of god's. A function of the reader's is asked once, of the columns' names and not of their
    values: `lambda d: d.price * 2` of `col` is `col.price * 2`."""
    if callable(value) and not isinstance(value, (Expr, type)):
        value = _asked_once(value, col)
        if value is col or callable(value) and not isinstance(value, Expr):
            raise _Unread
    return value


def _asked_once(function, what):
    try:
        made = asked_of(function, what)
    except GodError:
        raise
    except Exception:  # noqa: BLE001 - it wants the values, and there are none
        raise _Unread from None
    if made is None:
        raise _Unread
    return made


def _text(value) -> str:
    value = _piece(value)
    return _bare(value._text) if isinstance(value, Expr) else _value(value)


def _no_more(others: dict, *passed_over) -> None:
    """An argument that changes the answer and has no words here leaves the word alone."""
    if any(word not in passed_over for word in others):
        raise _Unread


def _made(name: str, value) -> str:
    """A new column as the text form makes it, `[double] as [price] * 2`."""
    return f"[{piece(name)}] as {_text(value)}"


def _new(each) -> str:
    """polars' `pl.col("price") * 2` is called what the first column is called that it reads, where it is given no name."""
    if isinstance(each, Several):
        return verbs.add(each._each())._write().removeprefix("add").lstrip()
    if isinstance(each, Named):
        return _made(each.name, each.value)
    if not isinstance(each, Expr) or each._column is not None:
        raise _Unread
    reads = re.search(r"\[([^\[\]]+)\]", each._text)
    return f"[{reads[1] if reads else 'rows'}] as {_text(each)}"


# -- the rows ------------------------------------------------------------------


def _filter(*asked, items=None, like=None, regex=None, axis=None, **same) -> _Step:
    listed = _flat(asked)
    if items is None and listed and all(isinstance(each, str) for each in listed):
        # pandas' `filter(["id", "price"])` chooses columns.
        items = listed
    if items is not None:
        return _Step("select", _bracket(items))
    if like is not None:
        return _Step("select", f"where name contains {_value(like)}")
    questions = [_piece(each) for each in listed] + [col[name] == value for name, value in same.items()]
    if regex is not None:
        # The grammar has no patterns, and these are what its columns are chosen by.
        raise GodError("The step that chooses columns is `pick`, and the grammar reads no patterns. `starts_with`, `ends_with` and "
                       '`contains` ask about a column\'s name: `pick(where(starts_with(name, "q")))`')
    if not questions or not all(isinstance(each, Expr) for each in questions):
        raise _Unread
    return _asks("filter", *questions)


def _asks(word: str, *questions) -> _Step:
    return _Step(word, f"where {_bare(functools.reduce(operator.and_, questions)._text)}", questions[0]._brings)


def _query(text, **others) -> _Step:
    _no_more(others, "inplace", "engine", "parser")
    return _asks("query", in_quotes(text, alone=True))


def in_quotes(text, alone: bool = False) -> Expr:
    """pandas' question in quotes, `"price > 5 and shop == 'Ulm'"`, asked of god's columns.

    `@limit` is a name of the reader's, and a name between backticks is a column that Python could not write."""
    names = {}

    def called(match) -> str:
        names[word := f"in_backticks_{len(names)}"] = match[1]
        return word

    if not isinstance(text, str):
        raise _Unread
    written = re.sub(r"`([^`]+)`", called, re.sub(r"@(?=[^\W\d])", "held_by_", text))
    try:
        asked = _worked_out(ast.parse(written.strip(), mode="eval").body, names)
    except (_Unread, GodError):
        raise
    except Exception:  # noqa: BLE001 - a question that these words do not hold
        raise _Unread from None
    # `west.query("member")` is a column of yes and no by itself.
    if not isinstance(asked, Expr) or asked._column is not None and not alone:
        raise _Unread
    return asked


def asked_in_quotes(text: str) -> tuple | None:
    """What `keep("price > 5")` asks, as a reader writes it, or None for a text that is no question."""
    try:
        return as_a_reader_writes(in_quotes(text), "keep")
    except (_Unread, GodError):
        return None


def _worked_out(node, names: dict):
    """A piece of a question in quotes, with god's columns where it names one."""
    def of(piece):
        return _worked_out(piece, names)

    if isinstance(node, ast.Constant):
        return node.value
    if isinstance(node, ast.Name):
        return _held(node.id.removeprefix("held_by_")) if node.id.startswith("held_by_") else col[names.get(node.id, node.id)]
    if isinstance(node, (ast.List, ast.Tuple)):
        return [of(each) for each in node.elts]
    if isinstance(node, ast.BoolOp):
        return functools.reduce(operator.and_ if isinstance(node.op, ast.And) else operator.or_, map(of, node.values))
    if isinstance(node, ast.UnaryOp):
        return ~of(node.operand) if isinstance(node.op, ast.Not) else _SIGNS[type(node.op)](of(node.operand))
    if isinstance(node, ast.BinOp):
        return _JOINS[type(node.op)](of(node.left), of(node.right))
    if isinstance(node, ast.Attribute):
        return _part_of(of(node.value), node.attr)
    if isinstance(node, ast.Call):
        return of(node.func)(*map(of, node.args), **{each.arg: of(each.value) for each in node.keywords})
    if not isinstance(node, ast.Compare):
        raise _Unread
    sides, asked = [of(each) for each in (node.left, *node.comparators)], []
    for asks, left, right in zip(node.ops, sides, sides[1:]):
        # `shop == ["Ulm", "Hof"]` is pandas' second way to write `in`.
        if isinstance(asks, (ast.In, ast.NotIn)) or isinstance(right, list):
            one = verbs.is_in(left, right)
            asked.append(~one if isinstance(asks, (ast.NotIn, ast.NotEq)) else one)
        else:
            asked.append(_COMPARES[type(asks)](left, right))
    return functools.reduce(operator.and_, asked)


def _held(name: str):
    """What a name of the reader's holds, for `@limit`."""
    frame = readers_frame()
    for names in () if frame is None else (frame.f_locals, frame.f_globals):
        if name in names:
            return names[name]
    raise _Unread


def _sorted(by=None, *more, ascending=True, descending=None, na_position=None, nulls_last=None, **others) -> _Step:
    _no_more(others, "axis", "inplace", "kind", "ignore_index", "maintain_order", "multithreaded")
    keys = [_key(_piece(each), "sort") for each in _flat([one for one in (by, *more) if one is not None])]
    if descending is None:
        descending = [not up for up in ascending] if isinstance(ascending, (list, tuple)) else not ascending
    turned = list(descending) if isinstance(descending, (list, tuple)) else [descending] * len(keys)
    if not keys or len(turned) != len(keys):
        raise _Unread
    first = " missing first" if na_position == "first" or nulls_last is False else ""
    return _Step("sort_values", ", ".join(key + (" descending" if down else "") for key, down in zip(keys, turned)) + first)


def _rows(n) -> str:
    if isinstance(n, bool) or not isinstance(n, int) or n < 0:
        raise _Unread
    return str(n)


def _ends(word: str):
    return lambda n=5: _Step(word, _rows(n))


def _top(word: str, tied: str | None = None):
    def step(n=5, columns=None, keep="first", *, k=None, by=None, reverse=None) -> _Step:
        columns = by if columns is None else columns
        if columns is None or reverse is not None:
            raise _Unread
        # `keep="all"` has every row that ties with the last one.
        return _Step(tied if tied and keep == "all" else word, f"{_bracket(columns)}, {_rows(n if k is None else k)}")

    return step


def _once(subset=None, *, keep=_UNGIVEN, **others) -> _Step:
    _no_more(others, "inplace", "ignore_index", "maintain_order")
    asked = verbs.drop_duplicates(subset=subset, **({} if keep is _UNGIVEN or subset is None else {"keep": keep}))
    return _Step("unique", asked._write().removeprefix("drop_duplicates").lstrip())


def _no_holes(subset=None, *, how="any", axis=0, thresh=None, **others) -> _Step:
    _no_more(others, "inplace", "ignore_index")
    if thresh is not None or axis not in (0, "index"):
        raise _Unread
    if how == "all":
        # A row with a value in one of them stays, and `drop_missing` keeps the rows with a value in each.
        each = [] if subset is None else [one if isinstance(one, str) else one._column for one in _flat([subset]) if _names(one)]
        named = f"name is in {{{', '.join(map(_value, each))}}}" if each else 'name is not ""'
        return _Step("filter", f"where any {named} as value is not missing")
    if how != "any":
        raise _Unread
    return _Step("dropna", "" if subset is None else _bracket(subset))


# -- the columns ---------------------------------------------------------------


def _assigned(**new) -> _Step:
    # Each one reads the ones in front of it, as in dplyr's word.
    return _Step("mutate", ", ".join(_made(*each) for each in new.items())) if new else _Step("assign")


def _with_columns(*given, **new) -> _Step:
    return _Step("with_columns", ", ".join(map(_new, [*_flat(given), *(Named(*each) for each in new.items())])))


# What makes one value of a whole column, in the grammar's words and in polars'.
_ONE_VALUE = re.compile(r"\.?\b(?:total|average|median|percentile|smallest|largest|standard_deviation|unique_count|row_count|first|last|"
                        r"sum|mean|min|max|std|var|n_unique|nunique|null_count|count|len|quantile)\(")


def _one_value(each) -> bool:
    """Whether a value is one for the whole table, `pl.col("price").sum()`: each column in it stands inside a word that makes one value."""
    value = each.value if isinstance(each, Named) else each._made if isinstance(each, Several) else each
    if not isinstance(value, Expr):
        return False
    text, found = value._text, False
    while (word := _ONE_VALUE.search(text)) is not None:
        depth, end, quoted = 1, word.end(), False
        while depth and end < len(text):
            quoted ^= text[end] == '"'
            depth += 0 if quoted else {"(": 1, ")": -1}.get(text[end], 0)
            end += 1
        text, found = text[:word.start()] + text[end:], True
    return found and not re.search(r"\[|\bvalue\b|\.over\(", text)


def _select(*given, **new) -> _Step:
    chosen = [*_flat(given), *(Named(*each) for each in new.items())]
    if all(map(_one_value, chosen)):
        # polars answers with one row, and an `add` with that value on every row (2026-12-27).
        return _Step("summarise", ", ".join(map(_new, chosen)))
    if any(isinstance(each, Several) for each in chosen):
        taken = [one for each in chosen for one in (each._alone() if isinstance(each, Several) else [each])]
        if any(isinstance(each, Named) or isinstance(each, Expr) and each._column is None for each in taken):
            raise _Unread
        return _Step("select", verbs.pick(*taken)._write().removeprefix("pick").lstrip())
    there = [isinstance(each, str) or isinstance(each, Expr) and each._column is not None for each in chosen]
    if all(there):
        return _Step("select", _bracket(*chosen))
    # A column that is made on the way is an `add`, and dplyr's `transmute` is the one word for the two together.
    return _Step("transmute", ", ".join(_bracket(each) if old else _new(each) for each, old in zip(chosen, there)))


def _drop(labels=None, *more, columns=None, axis=0, index=None, **others) -> _Step:
    _no_more(others, "inplace", "errors", "strict")
    if index is not None:
        raise _Unread
    return _Step("drop", _bracket(*([columns] if columns is not None else [labels, *more])))


def _rename(mapping=None, *, columns=None, axis=None, **others) -> _Step:
    _no_more(others, "inplace", "errors", "copy", "strict")
    pairs = mapping if columns is None else columns
    if isinstance(pairs, dict) and pairs and all(isinstance(each, str) for pair in pairs.items() for each in pair):
        return _Step("rename_with", ", ".join(f"[{piece(new)}] as [{piece(old)}]" for old, new in pairs.items()))
    if not callable(pairs):
        raise _Unread
    # god's own word has the line for a function of the names, `rename as function(...)`.
    return _Step("rename", verbs.rename(pairs)._write().removeprefix("rename").lstrip())


def _fill(value=None, *, method=None, strategy=None, **others) -> _Step:
    _no_more(others, "inplace", "axis", "limit", "matches_supertype")
    if value is None:
        # A value carried down, which the verb has words for.
        verbs.fill_missing(**({"strategy": strategy} if method is None else {"method": method}))
        raise _Unread
    return _Step("fillna", ", ".join(_made(*each) for each in value.items()) if isinstance(value, dict) else _text(value))


# -- a summary, and the groups --------------------------------------------------

# What reduces a group to one value, in pandas' words and in polars'.
_REDUCE = ("sum", "mean", "median", "min", "max", "std", "var", "nunique", "n_unique", "count", "size", "len", "first", "last", "quantile")


def _reduced(how, column: str) -> str:
    """`"mean"`, `np.mean` or `lambda s: s.max() - s.min()` of a column, in the grammar's words where it has them."""
    word = how if isinstance(how, str) else getattr(how, "__name__", "")
    if word in ("count", "different"):
        # pandas' and polars' `count` leaves out the missing values, and a count of the rows does not.
        return f"{'how_many' if word == 'count' else word}([{column}])"
    made = _aggregate_of({"n_unique": "nunique"}.get(word, word), f"[{column}]")
    if made is not None:
        return made
    if isinstance(how, str):
        return f"{how}([{column}])"
    if not callable(how):
        raise _Unread
    return _text(_asked_once(how, col[column]))


def _of_the_columns(how, beside: bool = False) -> str:
    """One value of each column, `groupby("shop").max()`. A total and an average are of the ones that hold numbers, and the others have an
    answer of every column: the texts and the dates were left out (2026-12-28). `beside` where another one stands beside it."""
    word = how if isinstance(how, str) else getattr(how, "__name__", "")
    every = word in ("first", "last", "min", "max", "amin", "amax", "nunique", "n_unique", "count", "different")
    which = 'name is not ""' if every else 'kind is "number"'
    named = f' name "{{name}}_{_called(how)}"' if beside else ""
    return f"where {which} as {_reduced(how, 'value').replace('[value]', 'value')}{named}"


def _called(how) -> str:
    return how if isinstance(how, str) else getattr(how, "__name__", "").strip("<>") or "value"


def _aggregated(columns: tuple, *given, **new) -> _Step:
    """`agg({"price": "sum"})`, `agg(spent=("price", "sum"))`, `["price"].agg(["min", "max"])` and polars' `agg(col.price.sum())`."""
    parts = []

    def put(name: str, how, column: str):
        parts.append(f"[{name}] as {_reduced(how, column)}")

    def one_way(how) -> bool:
        return isinstance(how, str) or callable(how) and not isinstance(how, Expr)

    # `[["fee", "kg"]].agg(["min", "max"])` has both answers of the first column, and then both of the second (2026-12-28).
    if len(columns) > 1 and len(_flat(given)) > 1 and all(one_way(each) for each in _flat(given)):
        for column in columns:
            for each in _flat(given):
                put(f"{column}_{_called(each)}", each, column)
        given = ()
    for each in _flat(given):
        if isinstance(each, dict):
            for column, hows in each.items():
                several = _in_a_list(hows)
                for how in several or [hows]:
                    put(piece(f"{column}_{_called(how)}" if several else column), how, piece(column))
        elif isinstance(each, (Named, Expr, Several)):
            parts.append(_new(each))
        elif one_way(each) and columns:
            for column in columns:
                put(column if len(_flat(given)) == 1 else _called(each) if len(columns) == 1 else f"{column}_{_called(each)}", each, column)
        elif each is len or isinstance(each, str) and each == "size":
            parts.append("[rows] as row_count()")
        elif one_way(each):
            parts.append(_of_the_columns(each, beside=len(_flat(given)) > 1))
        else:
            raise _Unread
    for name, value in new.items():
        if isinstance(value, tuple) and len(value) == 2 and isinstance(value[0], str):
            put(piece(name), value[1], piece(value[0]))
        elif len(columns) == 1 and one_way(value):
            put(piece(name), value, columns[0])
        else:
            parts.append(_made(name, value))
    if not parts:
        raise _Unread
    return _Step("agg", ", ".join(parts))


def _grouped_by(keys: list) -> str:
    """The groups as the engine reads them. `pl.col("day").dt.month().alias("month")` names the one that it works out."""
    if not any(isinstance(each, Named) for each in keys):
        return _grouping(keys)
    if any(isinstance(each, Named) and (not isinstance(each.value, Expr) or each.value._column is not None) for each in keys):
        raise _Unread
    return " by " + ", ".join(f"[{piece(each.name)}] as {_key(each.value, 'by')}" if isinstance(each, Named) else _key(each, "by") for each in keys)


def _with_a_no(plan: Pipeline, key) -> tuple:
    """A group that is a question, `west.groupby(west.price > 5)`, with pandas' answer where the price is missing, and what is said of it
    (2026-12-28). A comparison with nothing is a no there, and has no answer in god, so its rows were a group of their own."""
    text = key._text if isinstance(key, Expr) and key._column is None else ""
    said, beside = _with_every_answer(plan, text)
    return (Expr(said), beside) if beside else (key, "")


def _with_its_answers(plan: Pipeline, step: _Step, whole: _OfAll | None = None) -> _Step:
    """`assign(share = west.price / west.groupby("shop").price.transform("sum"))`, whose groups leave out a row with no shop.

    `whole` has what was worked out in groups, `west.price / west.groupby("shop").price.transform("sum")`, which is nothing for a row in none."""
    if gone := _in_no_group(plan, whole._without) if whole is not None and whole._by else []:
        value, said = _of_a_row_in_a_group(whole._in_groups, gone)
        step = step._replace(rest=step.rest.replace(whole._in_groups, value, 1), beside=step.beside + said)
    return step


def _in_no_group(plan: Pipeline, keys: tuple) -> list[str]:
    """The columns of the groups that are empty somewhere. pandas has no group for such a row."""
    return [each for each in dict.fromkeys(keys) if _is_empty_somewhere(plan, each)]


def _of_a_row_in_a_group(value: str, gone: list[str]) -> tuple[str, str]:
    """A value worked out in groups, for the rows that are in one, and what is said of it.

    **The rows with no shop had the average of all the rows with no shop** (2026-12-28), and pandas leaves them empty."""
    there = " and ".join(f"[{each}] is not missing" for each in gone)
    return (f"when({there}, {value}, otherwise missing)", f". pandas has no value for a row with no {' or no '.join(f'`{each}`' for each in gone)}. "
                                       "Without the `when` those rows are a group of their own")


def _with_every_answer(plan: Pipeline, text: str, in_groups: str = "", gone: list | tuple = ()) -> tuple[str, str]:
    """A question of the text form, with a name in front of it or none, that has pandas' answer for every row, and what is said of it.

    `in_groups` is a value in it that is missing where a column of `gone` is."""
    named = re.match(r"\[[^\[\]]+\] as ", text)
    name, text = (named[0], text[named.end():]) if named else ("", text)
    empty = [each for each in dict.fromkeys(re.findall(r"\[([^\[\]]+)\]", text)) if not _answers_with_nothing(plan, each) and _is_empty_somewhere(plan, each)]
    holds = [f"[{each}]" for each in empty]
    if in_groups and in_groups in text:
        empty, holds = list(dict.fromkeys([*empty, *gone])), [*holds, in_groups]
    answers: list[bool] = []
    said = _answered(text, holds, answers, plan) if empty else text
    if not answers:
        return name + text, ""
    gives = f"`{answers[0]}`" if len(set(answers)) == 1 else "yes or no"
    return name + said, f". pandas answers {gives} where {' or '.join(f'`{each}`' for each in empty)} is missing, and god gives no answer, so `first_present` gives it"


def _answers_with_nothing(plan: Pipeline, name: str) -> bool:
    """Whether the column is one of pandas' nullable ones, `Int64` or `boolean`, whose questions have no answer for a missing value either."""
    kinds = getattr(plan.tables.get(plan.source), "dtypes", None)
    from .run import _answers_with_nothing as of_the_kind

    return of_the_kind(kinds.get(name) if hasattr(kinds, "get") else None)


# A value that is chosen by a question is none itself, and has an answer already.
_CHOOSES = re.compile(r"\b(?:when|where|select|if_else|look_up|map|apply|replace|cut|matching|first_present|fillna|fill_null)\(| missing\b|\bis_?(?:missing|na|null)\(")
_ASKS_ONE = re.compile(r" (?:is|[<>]=?) |\b(?:is_?in|between|eq|ne|gt|ge|lt|le|contains|startswith|endswith|starts_with|ends_with)\(")


# Two questions held to each other, which pandas answers one by one first.
_HELD = re.compile(r"\.(eq|ne)\((.*)\)")


# A question whose missing answer the reader has filled, `.fillna([paid], no)`, and one of a whole group, `.any([paid])`.
_FILLED = re.compile(r"(?:not )?\.?(?:(?:first_present|fillna|fill_null)\(.*, (?:value = )?(?:yes|no)\)|(?:any|all)\(.*\))")


def _two_questions(bare: str, plan: Pipeline | None = None) -> tuple[str, str, str] | None:
    """The two of `([fee] > 40) is not ([kg] > 20)`, with the words between them. A column of yes and no is one of two as well, and so is
    a question that has been filled (2026-12-28)."""
    if (called := _HELD.fullmatch(bare)) and len(parts := _parts_of(called[2], ", ")) == 2:
        parts, word = [f"({each})" for each in parts], " is not " if called[1] == "ne" else " is "
    else:
        word = next((word for word in (" is not ", " is ") if len(_parts_of(bare, word)) == 2), None)
        parts = _parts_of(bare, word) if word else []
    asks = [each.startswith("(") and _ASKS_ONE.search(each) is not None for each in parts]
    held = [each in ("yes", "no") or _FILLED.fullmatch(_bare_question(each)) is not None or _is_yes_or_no(plan, each) for each in parts]
    return (parts[0], word, parts[1]) if any(asks) and all(a or b for a, b in zip(asks, held)) else None


def may_be_a_question(plan: Pipeline, column: str) -> bool:
    """Whether a column can stand alone in a `keep`: it holds yes and no, or a step of the pipeline made it, where the engine knows."""
    kinds = getattr(plan.tables.get(plan.source), "dtypes", None)
    return _is_yes_or_no(plan, f"[{column}]") or hasattr(kinds, "get") and column not in kinds and column in _columns_of(plan)


def _is_yes_or_no(plan: Pipeline | None, text: str) -> bool:
    """Whether it is a column of the reader's own table that holds yes and no."""
    if plan is None or not (named := re.fullmatch(r"\(?\[([^\[\]]+)\]\)?", text)):
        return False
    table = plan.tables.get(plan.source)
    kinds = getattr(table, "dtypes", None)
    kind = kinds.get(named[1]) if hasattr(kinds, "get") else None
    if str(kind) == "object":
        # pandas keeps yes, no and None as objects.
        return any(each is True or each is False for each in table[named[1]].dropna().head(1))
    return str(kind) in ("bool", "boolean", "bool[pyarrow]")


def _answered(text: str, empty: list[str], answers: list[bool], plan: Pipeline | None = None) -> str:
    """A question of the text form with pandas' answer in each part of it that has none where a value is missing: a no, and a yes where it
    asks whether one is not another. The answers go into `answers`. `empty` is what has no value in some rows, as it is written."""
    bare = _bare_question(text)
    for word in (" or ", " and "):
        if len(parts := _parts_of(bare, word)) > 1:
            return "(" + word.join(_answered(each, empty, answers, plan) for each in parts) + ")"
    if bare.startswith("not "):
        return f"(not {_answered(bare[4:], empty, answers, plan)})"
    if two := _two_questions(bare, plan):
        both = f"({_answered(two[0], empty, answers, plan)}{two[1]}{_answered(two[2], empty, answers, plan)})"
        # A column of yes and no that is empty is not the other answer, and is not it.
        if any(each in empty for each in (two[0].strip("()"), two[2].strip("()"))):
            answers.append(two[1] == " is not ")
            return f"first_present({_bare_question(both)}, {'yes' if answers[-1] else 'no'})"
        return both
    if _CHOOSES.search(bare) or not _ASKS_ONE.search(bare) or not any(each in bare for each in empty):
        return text
    answers.append(re.search(r"\] is not |\.ne\(", bare) is not None)
    return f"first_present({bare}, {'yes' if answers[-1] else 'no'})"


def _parts_of(text: str, between: str) -> list[str]:
    """The parts of a text where a word stands between them, outside every bracket and quote."""
    parts, begins, depth, quoted = [], 0, 0, False
    for i, sign in enumerate(text):
        quoted ^= sign == '"'
        depth += 0 if quoted else {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(sign, 0)
        if depth == 0 and not quoted and text.startswith(between, i):
            parts.append(text[begins:i])
            begins = i + len(between)
    return [*parts, text[begins:]]


def _bare_question(text: str) -> str:
    """The question without the brackets round all of it."""
    while text.startswith("(") and text.endswith(")"):
        depth = 0
        for i, sign in enumerate(text):
            depth += {"(": 1, ")": -1}.get(sign, 0)
            if depth == 0:
                break
        if i < len(text) - 1:
            break
        text = text[1:-1]
    return text


def _in_groups(plan: Pipeline, called: str, front: str, args: tuple, kwargs: dict) -> "Groups":
    without, beside = (), ""
    try:
        args, kwargs = in_gods_columns(args, kwargs)
        by = kwargs.get("by", args if called == "group_by" else args[:1])
        by = [_piece(each) for each in _flat(by if type(by) is tuple else [by])]
        if called == "groupby":
            answers = [_with_a_no(plan, each) for each in by]
            by, beside = [each for each, _ in answers], "".join(dict.fromkeys(said for _, said in answers))
        keys = _grouped_by(by)
        if called == "groupby" and kwargs.get("dropna", True):
            without = _columns_gone_by(by)
    except (_Unread, GodError):
        keys = ""
    return Groups(plan, called, front, keys, without=without, beside=beside)


class Groups:
    """The groups of `west.groupby("shop")`, waiting for the step that works in them.

    Groups are a part of a step here, so `west.groupby("shop")["price"].sum()` is told in one answer."""

    __slots__ = ("_plan", "_word", "_front", "_keys", "_columns", "_without", "_beside")

    def __init__(self, plan: Pipeline, word: str, front: str, keys: str, columns: tuple = (), without: tuple = (), beside: str = ""):
        self._plan, self._word, self._front, self._keys, self._columns, self._without = plan, word, front, keys, columns, without
        self._beside = beside

    def __getitem__(self, columns):
        try:
            return Groups(self._plan, self._word, self._front, self._keys, tuple(_names(columns)), self._without, self._beside)
        except (_Unread, GodError):
            raise self._waiting() from None

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        if name in ("ngroups", "groups", "indices"):
            raise self._no_words(name)
        # pandas' `west.groupby("shop").price` is one column of them.
        if name not in _REDUCE and name not in _IN_GROUPS and not self._columns and name in _columns_of(self._plan):
            return self[name]
        return functools.partial(self._asked, name)

    def _asked(self, name: str, *args, **kwargs):
        try:
            args, kwargs = in_gods_columns(args, kwargs)
            # polars' `group_by("shop").count()` is its `len`.
            reduced = "len" if name == "count" and self._word == "group_by" and not self._columns else name
            step = _IN_GROUPS[name](self._columns, *args, **kwargs) if name in _IN_GROUPS else _each_reduced(reduced, self._columns, *args, **kwargs)
            if not self._keys:
                raise _Unread
            # Each of these has a value for every row, and pandas leaves it empty where the group is.
            without = self._without
            if name in ("transform", "cumsum", "shift", "diff", "rank", "cumcount"):
                without = ()
                if gone := _in_no_group(self._plan, self._without):
                    made = [re.fullmatch(r"(\[[^\[\]]+\] as )(.*)", each) for each in _parts_of(step.rest, ", ")]
                    said = _of_a_row_in_a_group("", gone)[1]
                    step = step._replace(rest=", ".join(each[1] + _of_a_row_in_a_group(each[2], gone)[0] for each in made), beside=step.beside + said)
            elif name == "filter" and self._word == "groupby":
                step = _groups_answered(self._plan, step)
            past = re.findall(r"\b(first|last)\(\[([^\[\]]+)\]\)", step.rest) if self._word == "groupby" else []
            if self._word == "groupby" and (every := re.search(r"\b(first|last)\(value\)", step.rest)):
                past = [(every[1], each) for each in _columns_of(self._plan)]
            ours, told = _of(self._plan, step._replace(rest=step.rest + self._keys, without=without, past=tuple(past), beside=step.beside + self._beside), self._front)
        except (_Unread, TypeError):
            raise self._no_words(name) from None
        except GodError as refusal:
            raise _NotYetATable(f"{_AFTER}. {_first_line(refusal)}") from None
        word = f". god's word for `.{self._word}(...).{name}` is `{ours}`" if ours else ""
        raise _NotYetATable(f"{_AFTER}{word}{told}")

    def _no_words(self, name: str) -> _NotYetATable:
        """What is said of a step that has no words here, or that nobody could read: where the groups go.

        **A count of the rows is no answer to it** (2026-12-27). It ran, and counted rows, where the reader had asked for `.nth(1)`."""
        by = re.search(r"summarize\(rows = row_count\(\), (by = .*)\)`$", str(self._waiting()))
        if by is None:
            return self._waiting()
        if name == "ngroups" and re.fullmatch(r"by = col\.\w+", by[1]):
            return _NotYetATable(f"{_AFTER}. How many groups there are is a question about their column: "
                                 f"`{self._front}summarize(groups = unique_count({by[1].removeprefix('by = ')}))`")
        return _NotYetATable(f"{_AFTER}. The groups go at the end of the step that works on them, as `{by[1]}`. `summarize` makes one row of "
                             "each group, and `add` puts its answer beside every row")

    def _waiting(self) -> _NotYetATable:
        if not self._keys:
            return _NotYetATable(_alone(self._word, self._front))
        try:
            return _NotYetATable(f"{_AFTER}{_of(self._plan, _Step(self._word, self._keys.removeprefix(' by ')), self._front)[1]}")
        except GodError as refusal:
            return _NotYetATable(f"{_AFTER}. {_first_line(refusal)}")

    def __iter__(self):
        raise self._waiting()

    def __len__(self):
        raise self._waiting()

    def __repr__(self):
        raise self._waiting()


def _columns_of(plan: Pipeline) -> list[str]:
    try:
        return _names_of(plan)
    except GodError:
        return []


def _each_reduced(name: str, columns: tuple, *args, **others) -> _Step:
    """`groupby("shop")["price"].sum()`, and `groupby("shop").sum()` of every column that holds numbers."""
    _no_more(others, "numeric_only", "min_count", "skipna", "dropna")
    if name not in _REDUCE or args and not columns:
        raise _Unread
    if args:
        # `.quantile(0.9)`
        return _Step("agg", ", ".join(_made(one, getattr(col[one], name)(*args)) for one in columns))
    if name in ("size", "len"):
        return _Step("agg", "[rows] as row_count()")
    if name == "nunique" and others.get("dropna", True) is False:
        name = "different"
    if not columns:
        return _Step("agg", _of_the_columns(name))
    return _Step("agg", ", ".join(f"[{one}] as {_reduced(name, one)}" for one in columns))


def _beside_each_row(columns: tuple, how, **others) -> _Step:
    """`groupby("shop")["price"].transform("mean")`: the answer of its group beside each row, which is an `add`."""
    _no_more(others)
    if not columns:
        raise _Unread
    made = [(_reduced(how, one), one) for one in columns]
    return _Step("mutate", ", ".join(f"[{_name_for(text.partition('(')[0] if isinstance(how, str) else 'value', one, columns)}] as {text}"
                                     for text, one in made))


def _name_for(word: str, column: str, columns: tuple) -> str:
    """What the new column is called: `share` in `west["share"] = west.groupby("shop")["price"].transform("sum")`."""
    return (piece(name_it_gets() or "") if len(columns) == 1 else "") or f"{word}_{column}"


def _along(name: str, ours: str):
    """`groupby("shop")["price"].cumsum()`, a word that reads the rows in their order. The engine has the grammar's for it."""
    def step(columns: tuple, *args, **others) -> _Step:
        if not columns:
            raise _Unread
        return _Step("mutate", ", ".join(f"[{_name_for(ours, one, columns)}] as {_text(getattr(col[one], name)(*args, **others))}" for one in columns))

    return step


def _ends_of_each(word: str):
    def step(columns: tuple, n=5) -> _Step:
        if columns:
            raise _Unread
        return _Step(word, _rows(n))

    return step


def _groups_kept(columns: tuple, asked, **others) -> _Step:
    """`groupby("shop").filter(lambda d: d.price.mean() > 5)`, a question about each group."""
    _no_more(others)
    made = _of_each_group(asked)
    return _asks("filter", _piece(asked) if made is None else made)


# What pandas makes of a group's values, which is nothing where the group has none, and what is nothing for one row too.
_OF_A_GROUP = re.compile(r"\.(mean|sum|max|min|median|quantile|first|last|std|var)\(\[([^\[\]]+)\]")


_SUM_OF_A_GROUP = re.compile(r"\.sum\(\[[^\[\]]+\]\)")
_FILLED_SUM = re.compile(r"first_present\(\.sum\(\[[^\[\]]+\]\), 0\)")
_SUM_TO_A_NUMBER = re.compile(r"\.sum\(\[[^\[\]]+\]\) (?:is not|is|[<>]=?) -?\d+(?:\.\d+)?")


def _groups_answered(plan: Pipeline, step: _Step) -> _Step:
    """`groupby("shop").filter(lambda d: not d.price.max() > 5)`, with pandas' answer for a shop that has no price.

    **The shop was left out** (2026-12-28). The largest of no prices is no number, so pandas says no to the question and keeps the shop
    for the `not` in front of it."""
    answers: list[bool] = []
    empty: list[str] = []
    sums: list[str] = []

    def nothing(bare: str) -> list[str]:
        return [column for word, column in _OF_A_GROUP.findall(bare) if word in ("std", "var") or _is_empty_somewhere(plan, column)]

    def put(text: str, kept: bool) -> str:
        bare = _bare_question(text)
        for word in (" or ", " and "):
            if len(parts := _parts_of(bare, word)) > 1:
                return "(" + word.join(put(each, kept) for each in parts) + ")"
        if bare.startswith("not "):
            return f"(not {put(bare[4:], False)})"
        if two := _two_questions(bare):
            return f"({put(two[0], False)}{two[1]}{put(two[2], False)})"
        if _CHOOSES.search(bare) or not nothing(bare):
            return text
        held = re.fullmatch(r"(.+?) (is not|is|[<>]=?) (.+)", bare)
        if held is not None and len(_parts_of(bare, f" {held[2]} ")) != 2:
            held = None
        if held is None or not _SUM_TO_A_NUMBER.fullmatch(bare):
            # `g.price.sum() / len(g) < 20`: the sum of no prices is 0 there, and the 0 is given to the `total` itself.
            filled = _SUM_OF_A_GROUP.sub(lambda sum: f"first_present({sum[0]}, 0)" if nothing(sum[0]) else sum[0], bare)
            if filled != bare:
                sums.append(bare)
                text = f"({filled})"
                if not nothing(_FILLED_SUM.sub("", filled)):
                    return text
                bare = filled
        if held is None:
            return text
        columns, yes = nothing(_FILLED_SUM.sub("", bare)), _of_no_values(held)
        if kept and not yes:
            # A `keep` leaves out what has no answer, as it does a no.
            return text
        answers.append(yes)
        empty.extend(columns)
        return f"first_present({bare}, {'yes' if yes else 'no'})"

    asked = put(step.rest.removeprefix("where "), True)
    if not answers and not sums:
        return step
    beside = step.beside
    if answers:
        gives = f"`{answers[0]}`" if len(set(answers)) == 1 else "yes or no"
        beside += (f". pandas answers {gives} for a group with no {' or no '.join(f'`{each}`' for each in dict.fromkeys(empty))}, "
                   "and god gives no answer, so `first_present` gives it")
    if sums:
        beside += ". A sum of no values is 0 in pandas and missing here, so `first_present` gives the 0"
    return step._replace(rest=f"where {_bare_question(asked)}", beside=beside)


def _of_no_values(held: re.Match) -> bool:
    """What pandas answers of a group with no values: no, and yes where it asks whether one is not another. A `sum` of none is 0 there."""
    if re.fullmatch(r"\.sum\(\[[^\[\]]+\]\)", held[1]) and re.fullmatch(r"-?\d+(?:\.\d+)?", held[3]):
        asks = {"is": operator.eq, "is not": operator.ne, "<": operator.lt, "<=": operator.le, ">": operator.gt, ">=": operator.ge}[held[2]]
        return asks(0, float(held[3]))
    return held[2] == "is not"


def _of_each_group(function) -> Expr | None:
    """What a function makes of a group, `lambda g: len(g) > 2` and `lambda g: g.price.sum()`. None where that is no function of a group."""
    return made_of(function, None, all_of_it=True) if isinstance(function, types.FunctionType) else None


def _applied(columns: tuple, function, **others) -> _Step:
    """`groupby("shop").apply(lambda g: g.price.sum())`, and `groupby("shop").price.apply(...)`, whose function is given the whole column."""
    _no_more(others, "include_groups")
    if function is len and not columns:
        return _aggregated((), len)
    if columns:
        return _aggregated(columns, function)
    made = _of_each_group(function)
    if made is None:
        raise _Unread
    return _aggregated((), made)


def _one_of_each(columns: tuple, n) -> _Step:
    """`groupby("shop").nth(0)`, the first row of each, and `.nth(-1)`."""
    if columns or n not in (0, -1):
        raise _Unread
    return _Step("head" if n == 0 else "tail", _rows(1))


def _counted_along(columns: tuple, ascending=True) -> _Step:
    if not ascending:
        raise _Unread
    return _Step("mutate", f"[{piece(name_it_gets() or 'place')}] as cumcount()")


_IN_GROUPS = {
    "filter": _groups_kept, "agg": _aggregated, "aggregate": _aggregated, "transform": _beside_each_row, "head": _ends_of_each("head"), "tail": _ends_of_each("tail"),
    "cumsum": _along("cumsum", "running_total"), "shift": _along("shift", "previous"), "diff": _along("diff", "change"),
    "rank": _along("rank", "rank"), "apply": _applied, "nth": _one_of_each, "cumcount": _counted_along,
}


def _counted(subset=None, *, sort=True, ascending=False, normalize=False, dropna=True) -> _Step:
    if normalize or subset is None:
        raise _Unread
    return _Step("value_counts", f"{_bracket(subset)} name [count]" + (" descending" if sort and not ascending else ""), without=tuple(_names(subset)) if dropna else ())


# -- two tables, and another shape ----------------------------------------------

_HOW = {"inner": "inner_join", "left": "left_join", "outer": "full_join", "full": "full_join", "right": "right_join", "semi": "semi_join",
        "anti": "anti_join"}


def _merge(right, how="inner", on=None, left_on=None, right_on=None, indicator=False, **others) -> _Step:
    _no_more(others, "sort", "suffixes", "copy", "validate")
    step = _two(right, "merge" if how == "inner" else _HOW.get(how), on, left_on, right_on)
    if indicator:
        # `_merge` says who had a partner, which is a question here.
        table, _, keys = step.rest.partition(" by ")
        names = [_spelled_name(each) for each in re.findall(r"\[([^\[\]]+)\]", keys)]
        asked = f"`matching({table}, by = {names[0] if len(names) == 1 else '[' + ', '.join(names) + ']'})`" if names and " is " not in keys else "`matching`"
        step = step._replace(beside=f". There is no `{indicator if isinstance(indicator, str) else '_merge'}` here. Whether a row has a partner is a question, "
                                    f"which an `add` or a `keep` asks before the join: {asked}")
    return step


def _join(other, on=None, how=None, *, left_on=None, right_on=None, **others) -> _Step:
    _no_more(others, "suffix", "lsuffix", "rsuffix", "sort", "validate", "nulls_equal", "coalesce", "maintain_order")
    # Where nothing is said, polars keeps the rows with a partner, and pandas every row of the first table.
    if how is None:
        how = "inner" if type(other).__module__.startswith("polars") else "left"
    return _two(other, _HOW.get(how), on, left_on, right_on)


def _two(other, word: str | None, on, left_on, right_on) -> _Step:
    if word is None or (left_on is None) != (right_on is None):
        raise _Unread
    keys = "" if on is None else _bracket(on)
    if left_on is not None:
        ours, theirs = _names(left_on), _names(right_on)
        if len(ours) != len(theirs):
            raise _Unread
        keys = ", ".join(f"[{a}]" if a == b else f"[{a}] is [{b}]" for a, b in zip(ours, theirs))
    name, frame = _other(other, "join")
    between = ", by " if word in ("semi_join", "anti_join") else " by "
    return _Step(word, (name or "other_table") + (between + keys if keys else ""), (name, frame))


def _under(other=None, **others) -> _Step:
    _no_more(others, "ignore_index", "sort", "in_place", "verify_integrity")
    if other is None:
        raise _Unread
    name, frame = _other(other, "add_rows")
    return _Step("append", name or "other_table", (name, frame))


def _long(stay, turned, name, value) -> _Step:
    stay, turned = ([] if each is None else _names(each) for each in (stay, turned))
    if not stay and not turned:
        raise _Unread
    columns = f"[{', '.join(turned)}]" if turned else f"all_but [{', '.join(stay)}]"
    return _Step("melt", f"{columns} as name [{piece(name or 'variable')}], value [{piece(value or 'value')}]",
                 only=(*stay, *turned) if turned else ())


def _melt(id_vars=None, value_vars=None, var_name=None, value_name=None, *, variable_name=None, **others) -> _Step:
    _no_more(others, "ignore_index")
    return _long(id_vars, value_vars, var_name or variable_name, value_name)


def _unpivot(on=None, *, index=None, variable_name=None, value_name=None, **others) -> _Step:
    _no_more(others, "streamable")
    return _long(index, on, variable_name, value_name)


def _wide(names, index, values, how, fill=None) -> _Step:
    if names is None or values is None:
        raise _Unread
    names, values = _names(names), _names(values)
    if len(names) != 1 or len(values) != 1:
        raise _Unread
    cell = f"[{values[0]}]" if how is None else _reduced(how, values[0])
    return _Step("pivot", f"name [{names[0]}], value {cell}" + ("" if index is None else f" by {_bracket(index)}")
                 + ("" if fill is None else f" missing {_value(fill)}"))


def _pivot(on=None, *, columns=None, index=None, values=None, aggregate_function=None, **others) -> _Step:
    _no_more(others, "maintain_order", "sort_columns", "separator")
    return _wide(on if columns is None else columns, index, values, aggregate_function)


def _pivot_table(values=None, index=None, columns=None, aggfunc="mean", fill_value=None, **others) -> _Step:
    _no_more(others, "dropna", "observed", "sort")
    if isinstance(aggfunc, (list, dict)):
        raise _Unread
    if columns is None:
        # With no names to make columns of, it is a summary of each group.
        step = _aggregated(() if values is None else tuple(_names(values)), aggfunc)
        return step._replace(rest=step.rest + ("" if index is None else f" by {_bracket(index)}"), without=() if index is None else tuple(_names(index)))
    return _wide(columns, index, values, aggfunc, fill_value)._replace(without=(*([] if index is None else _names(index)), *_names(columns)))


# Each word of theirs, with what reads its arguments.
_READ = {
    "filter": _filter, "query": _query, "sort_values": _sorted, "sort": _sorted, "head": _ends("head"), "limit": _ends("limit"),
    "tail": _ends("tail"), "nlargest": _top("nlargest", "slice_max"), "nsmallest": _top("nsmallest", "slice_min"), "top_k": _top("top_k"),
    "bottom_k": _top("bottom_k"), "drop_duplicates": _once, "unique": _once, "dropna": _no_holes, "drop_nulls": _no_holes,
    "select": _select, "drop": _drop, "assign": _assigned, "with_columns": _with_columns, "rename": _rename, "fillna": _fill,
    "fill_null": _fill, "agg": functools.partial(_aggregated, ()), "aggregate": functools.partial(_aggregated, ()),
    "value_counts": _counted, "merge": _merge, "join": _join, "append": _under, "vstack": _under, "melt": _melt, "unpivot": _unpivot,
    "pivot": _pivot, "pivot_table": _pivot_table,
}


def asked_of_a_table() -> str | None:
    """What is said of `sales[col.price > 5]` and `sales.assign(double = col.price * 2)`, a table of pandas' own that was handed god's
    columns: the step of god's that does it. None where the line does not show the table."""
    from . import line as lines

    line = None if lines._asking else lines._read()
    here = None if line is None else line.here
    if isinstance(here, ast.Subscript):
        called, of = "", here.value
        if isinstance(of, ast.Attribute) and of.attr == "loc":
            called, of = "loc", of.value
        if isinstance(here.ctx, ast.Store):
            return _put_in_a_table(line, line.held(of)) if isinstance(of, ast.Name) else None
    elif isinstance(here, ast.Call) and isinstance(here.func, ast.Attribute):
        called, of = here.func.attr, here.func.value
    else:
        return None
    table, name = line.held(of), line.text(of)
    if not isinstance(of, ast.Name) or not is_frame(table):
        return None
    lead = f"god's columns go in a step of god's, and `{name}{f'.{called}' if called else ''}{'(...)' if called not in ('', 'loc') else '[...]'}` is pandas' own"
    try:
        plan = verbs._open(table, "keep")
        front = f"{name} >> "
        if isinstance(here, ast.Subscript):
            asked, taken = here.slice, None
            if called == "loc" and isinstance(asked, ast.Tuple) and len(asked.elts) == 2:
                asked, taken = asked.elts
            key = line.worked_out(asked, {})
            question = isinstance(key, Expr) and key._column is None
            if taken is not None:
                if not question:
                    return None
                chosen = _step_in_python(plan, _Step("select", _bracket(*_flat([line.worked_out(taken, {})]))))
                kept = _step_in_python(plan, _asks("query", key))
                return None if None in (chosen, kept) else f"{lead}. The steps are `{front}{kept} >> {chosen}`"
            step = _asks("query", key) if question else _Step("select", _bracket(*_flat([key])))
            return f"{lead}{_of(plan, step, front)[1]}"
        args = tuple(line.worked_out(each, {}) for each in here.args)
        kwargs = {word.arg: line.worked_out(word.value, {}) for word in here.keywords if word.arg}
        if called in ("groupby", "group_by"):
            said = _said_behind(line, here, _in_groups(plan, called, front, args, kwargs))
            return lead + said.removeprefix(_AFTER) if said else \
                f"{lead}. The group goes in the step that uses it, as `by`: `{front}summarize(rows = row_count(), by = {_by_in_python(args)})`"
        if called in ("where", "mask", "query"):
            return None if called != "query" else f"{lead}{_of(plan, _asks('query', *args), front)[1]}"
        said = _said(plan, called, front, args, kwargs)
        return lead + said.removeprefix(_AFTER)
    except (_Unread, GodError, TypeError):
        return None


def _put_in_a_table(line, table) -> str | None:
    """`sales["double"] = col.price * 2`, god's column in a table of pandas' own, as the `add` that makes it (2026-12-27). It was told that
    there is no column called `double`, and where there was one, to `pick` it."""
    from . import line as lines

    if not is_frame(table):
        return None
    lines._asking = True
    try:
        plan = verbs._open(table, "add")
        columns = _columns_of(plan)
        found = lines._asked_of_it(line, table, columns, _OfAll(columns))
        if found is None or len(found) != 4 or found[1] is None:
            return None
        written, name, asked, value = found
        front = f"{written.partition('[')[0].partition('.')[0]} >> "
        return (f"god's columns go in a step of god's, and `{written} ...` changes a table of pandas' own. The step that makes a column is `add`"
                f"{_of(plan, _Step('mutate', _made(name, _where_it_holds(plan, name, asked, value))), front)[1]}")
    except (_Unread, GodError, TypeError, AttributeError):
        return None
    finally:
        lines._asking = False


def _where_it_holds(plan: Pipeline, name: str, asked: Expr | None, value):
    """`west.loc[west.price > 5, "size"] = "big"` changes some of the rows, and leaves the others as they are."""
    if asked is None:
        return value
    return verbs.when(asked, value, otherwise=col[name] if name in _columns_of(plan) else None)


def _said_of_the_chain(called: str, made) -> str | None:
    """What is said of the reader's own chain from `.groupby(...)` on, where Python has stopped inside its parentheses."""
    from . import line as lines

    line = lines._read()
    calls = [] if line is None else [up for up in lines._around(line, line.here) if isinstance(up, ast.Call) and getattr(up.func, "attr", "") == called]
    return _said_behind(line, calls[0], made) if calls else None


def _said_behind(line, node, made) -> str | None:
    """What is said of the reader's own chain behind a group, `sales.groupby(col.shop).price.sum()`. None where it asks for nothing yet."""
    try:
        while isinstance(up := line.above.get(node), (ast.Attribute, ast.Subscript, ast.Call)) and (up.func if isinstance(up, ast.Call) else up.value) is node:
            if isinstance(up, ast.Attribute):
                made = getattr(made, up.attr)
            elif isinstance(up, ast.Subscript):
                made = made[line.worked_out(up.slice, {})]
            else:
                made = made(*(line.worked_out(each, {}) for each in up.args), **{word.arg: line.worked_out(word.value, {}) for word in up.keywords if word.arg})
            node = up
    except _NotYetATable as said:
        return str(said)
    return None


def _step_in_python(plan: Pipeline, step: _Step) -> str | None:
    """The step alone, as the engine writes it in Python's spelling."""
    found = re.findall(r"`>> ([^`]+)`", _of(plan, step, ">> ")[1])
    return found[-1] if found else None


def _by_in_python(given: tuple) -> str:
    names = [_spelled_name(each) for each in _names(*given)]
    return names[0] if len(names) == 1 else f"[{', '.join(names)}]"


# -- what is asked in brackets, and what is put in them ---------------------------


def taken_from(plan: Pipeline, key) -> str:
    """What is said of `west["price"]`, `west[["id", "price"]]` and `west[west.price > 5]`."""
    table = _name_in_caller(plan, "pipeline")
    front = f"{table} >> "
    plain = f"a pipeline is a plan for a table, and `{table}[...]` asks the plan for rows or columns"
    try:
        listed = _in_a_list(key)
        if isinstance(key, Expr) and (key._column is None or may_be_a_question(plan, key._column)):
            return f"{plain}. The step that keeps rows is `keep`{_of(plan, _asks('query', key), front)[1]}"
        if listed and all(isinstance(each, str) for each in listed):
            said = put_right(plan)
            if said is not None:
                return said
            return f"{plain}. The step that keeps columns is `pick`{_of(plan, _Step('select', _bracket(listed)), front)[1]}"
        if isinstance(key, slice) and key.start in (None, 0) and key.step is None and isinstance(key.stop, int) and key.stop > 0:
            return f"{plain}. The step that keeps the first rows is `take`: `{front}take({key.stop})`"
    except (_Unread, GodError):
        pass
    if isinstance(key, str):
        said = put_right(plan)
        if said is not None:
            return said
        plain = f'a pipeline is a plan for a table, and `{table}["{key}"]` asks the plan for a column'
        if key in _columns_of(plan):
            return f'{plain}. Nothing has run yet: `collect({table})["{key}"]` asks the table it makes. Inside a step the column is `{_spelled_name(key)}`'
        try:
            return plain + _of(plan, _Step("select", _bracket(key)), front)[1]
        except (_Unread, GodError):
            pass
    return f"{plain}. Nothing has run yet: collect the pipeline first, then take them from the table"


def _with_the_rows_in_no_group(plan: Pipeline, asks: _Step, gone: list[str]) -> _Step:
    """`west[west.price != west.groupby("shop").price.transform("max")]`, where a row with no shop has nothing to be compared with, and
    pandas keeps it."""
    text = asks.rest.removeprefix("where ")
    if any(len(_parts_of(text, word)) > 1 for word in (" and ", " or ")):
        return asks
    empty = [each for each in dict.fromkeys(re.findall(r"\[([^\[\]]+)\]", text)) if _is_empty_somewhere(plan, each)]
    empty = list(dict.fromkeys([*empty, *gone]))
    return asks._replace(rest=f"where ({text}) or " + " or ".join(f"[{each}] is missing" for each in empty),
                         beside=f"{asks.beside}. pandas keeps a row where {' or '.join(f'`{each}`' for each in empty)} is missing, and `is_missing` does the same")


def inside_a_step(plan: Pipeline, name: str) -> str:
    """What is added for `west.price`, where the pipeline has a column of that name."""
    return f". Inside a step the column is `{_spelled_name(name)}`" if name in _columns_of(plan) else ""


class _OfAll:
    """The pipeline where a pandas reader asks something of all its columns, `west.isna().any(axis=1)`, or of its rows,
    `west.duplicated("shop")` (2026-12-27). What it answers is a question or a value of god's.

    `test` is what is asked of each column. A value that pandas works out in groups, `west.groupby("shop").price.transform("sum")`, leaves
    the groups in `by`, because they go at the end of the step."""

    def __init__(self, columns: list, chosen=None, test: Expr | None = None):
        self._columns, self._chosen, self._test, self._by, self._in_groups, self._without = columns, chosen, test, "", "", ()

    def _asked(self, test) -> _OfAll:
        if self._test is not None:
            raise _Unread
        return _OfAll(self._columns, self._chosen, test)

    def isna(self):
        return self._asked(verbs.is_missing(verbs.value))

    def notna(self):
        return self._asked(~verbs.is_missing(verbs.value))

    isnull, notnull = isna, notna

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        raise _Unread

    def __getitem__(self, key):
        listed = _in_a_list(key)
        if not listed or not all(each in self._columns for each in listed) or self._test is not None:
            raise _Unread
        return _OfAll(self._columns, listed)

    def _of_each_row(self, ours, axis) -> Expr:
        if self._test is None or axis not in (1, "columns"):
            raise _Unread
        return ours(verbs.name != "" if self._chosen is None else verbs.is_in(verbs.name, *self._chosen), self._test)

    def any(self, axis=0):
        return self._of_each_row(verbs.where_any, axis)

    def all(self, axis=0):
        return self._of_each_row(verbs.where_every, axis)

    def duplicated(self, subset=None, keep="first"):
        names = self._columns if subset is None else _names(subset)
        return Expr(f".duplicated({', '.join(f'[{each}]' for each in names)}, keep = {_value(keep)})")

    def groupby(self, *keys, **others):
        _no_more(others, "as_index", "sort", "observed", "dropna")
        self._without = tuple(_names(*keys)) if others.get("dropna", True) else ()
        return _OfTheirGroups(self, f" by {_bracket(*keys)}", _names(*keys))

    def _step(self, *values) -> str:
        """The groups that go behind the step with these values in it."""
        if self._by:
            text = " ".join(each._text for each in values if isinstance(each, Expr))
            left = text.replace(self._in_groups, "")
            # The same total a second time is the whole table's: `transform` is read once.
            if text.count(self._in_groups) != 1 or re.search(rf"(?<![\w])(?:{'|'.join(_REDUCE)}|cumsum|shift|diff|rank)\(", left):
                # `west.price.sum()` beside it is a total of the whole table.
                raise _Unread
        return self._by


def _signs_of_all() -> None:
    """`west[["q1", "q2"]] > 5`, asked of each of the columns."""
    def sign(name):
        def asked(self, other):
            return self._asked(getattr(verbs.value, name)(other))

        asked.__name__ = name
        return asked

    for each in ("eq", "ne", "lt", "le", "gt", "ge"):
        setattr(_OfAll, f"__{each}__", sign(f"__{each}__"))
    _OfAll.__hash__ = object.__hash__


_signs_of_all()


class _OfTheirGroups:
    """`west.groupby("shop").price` inside a value."""

    def __init__(self, whole: _OfAll, by: str, keys: list, column: str | None = None):
        self._whole, self._by, self._keys, self._column = whole, by, keys, column

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        return self[name]

    def __getitem__(self, name):
        if self._column is not None or name not in self._whole._columns:
            raise _Unread
        return _OfTheirGroups(self._whole, self._by, self._keys, name)

    def _row(self, largest: bool) -> _RowOfEach:
        if self._column is None:
            raise _Unread
        return _RowOfEach(self._keys, self._column, largest)

    def idxmax(self) -> _RowOfEach:
        return self._row(True)

    def idxmin(self) -> _RowOfEach:
        return self._row(False)

    def transform(self, how) -> Expr:
        if self._column is None or self._whole._by:
            raise _Unread
        self._whole._by, self._whole._in_groups = self._by, _reduced(how, piece(self._column))
        return Expr(self._whole._in_groups)


def put_right(plan: Pipeline) -> str | None:
    """The reader's own `west[west.price > 5]` and `west["double"] = west.price * 2`, as the step that does it. None where the line does
    not show one."""
    try:
        columns = _columns_of(plan)
        whole = _OfAll(columns)
        found = asked_of_the_plan(plan, columns, whole)
        if found is None:
            return None
        table = _name_in_caller(plan, "pipeline")
        if len(found) == 3:
            # `west.assign(total = west.price * west.id)`, where Python asks for `west.price` first.
            called, args, kwargs = found
            if verbs._step_after_a_dot(called) is None:
                return None
            front = f"{table} >> "
            if called in ("groupby", "group_by"):
                # `west.groupby(west.day.dt.month).price.sum()`, whose groups are worked out.
                return None if args is None else _said_of_the_chain(called, _in_groups(plan, called, front, tuple(args), kwargs))
            try:
                return _alone(called, front) if args is None else _said(plan, called, front, args, kwargs, whole)
            except _Unread:
                return _alone(called, front)
        written, name, asked, value = found
        if name is None or isinstance(name, tuple):
            begins = f"a pipeline is a plan for a table, and `{table}{'.loc' if name else ''}[...]` asks the plan for rows{' and columns' if name else ''}. "
            step = f"pick({', '.join(map(_spelled_name, name))})" if name else ""
            if asked is None:
                return f"{begins}The step that keeps columns is `pick`: `{table} >> {step}`"
            behind = f" >> {step}`" if step else "`"
            words = "The step that keeps rows is `keep`" + (", and the one that keeps columns is `pick`" if name else "")
            if isinstance(asked, _RowOfEach):
                # `west.loc[west.groupby("shop").price.idxmax()]` (2026-12-28). pandas makes no group of the rows with nothing in the column, and
                # stops at a group with no price at all, which has no row to give.
                gone = [_spelled_name(each) for each in dict.fromkeys([*asked.by, asked.column]) if _is_empty_somewhere(plan, each)]
                front = f"drop_missing({', '.join(gone)}) >> " if gone else ""
                end, turned = ("largest", ", desc = True") if asked.largest else ("smallest", "")
                return (f"{begins}The row with the {end} `{asked.column}` of each group is the first after a `sort`: "
                        f"`{table} >> {front}sort({_spelled_name(asked.column)}{turned}) >> take(1, by = {_by_in_python(asked.by)}){behind}")
            if isinstance(asked, _Questioned):
                # pandas asks it of a missing value too, and the answer is a no.
                gap = f" | is_missing({_spelled_name(asked.column)})" if asked.turned and _is_empty_somewhere(plan, asked.column) else ""
                return f"{begins}{words}: `{table} >> keep({'~' if asked.turned else ''}{asked.text}{gap}){behind}"
            # **The groups were left out** (2026-12-28): `west[west.price > west.groupby("shop").price.transform("mean")]` was held to the
            # average of the whole table.
            asks = _asks("query", asked)
            # A comparison with nothing is a no in pandas, and with a "not" in front a yes.
            without = () if re.search(r"\bnot\b", asks.rest) else whole._without
            behind_it = whole._step(asked)
            if not without and whole._by and (gone := _in_no_group(plan, whole._without)):
                asks = _with_the_rows_in_no_group(plan, asks, gone)
            told = _of(plan, asks._replace(rest=asks.rest + behind_it, without=without), f"{table} >> ")[1]
            if step:
                # The columns go behind the whole line of the rows, which is the first one that begins with the table.
                told, found = re.subn(rf"(`{re.escape(table)} >> [^`]*)`", lambda line: line[1] + behind, told, count=1)
                if not found:
                    raise _Unread
            return f"{begins}{words}{told}"
        value = _where_it_holds(plan, name, asked, value)
        return (f"a pipeline is a plan for a table, and `{written}` changes a table. The step that makes a column is `add`"
                f"{_of(plan, (made := _with_its_answers(plan, _Step('mutate', _made(name, value)), whole))._replace(rest=made.rest + whole._step(value)), f'{table} >> ')[1]}")
    except (_Unread, GodError):
        return None
