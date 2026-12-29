"""The verbs, as Python.

**Every function here is a syntax builder**, exactly as its opposite number in R
is. It arranges words into the grammar's own text and hands that over; it decides
nothing about what the words mean. Whether a column exists, whether an
aggregation may appear where it was written, what an empty group comes out as:
none of that is answerable here, and answering it here would answer it twice,
once per language, with two answers that drift.

This module was written by reading the R one and copying its decisions rather
than by making them again. Six of those decisions are recorded in the design
notes precisely so that the second binding would not re-open them, and the places
where Python genuinely had to differ are marked below with the reason.

**A verb returns a pipeline, not a frame.** Nothing runs until the answer is
wanted, which is what lets the grammar see a whole sentence before any of it
executes and report a bad column at step two rather than failing at step seven.
"""

from __future__ import annotations

import difflib
import inspect
import numbers
import os
import re
import sys

from .columns import Expr, GodError, data_named, handed, is_frame as _is_frame, name_of, piece, _value
from .columns import _argument, _bare, _each, _refuse_polars, _refuse_python_compared, _refuse_python_is
from .columns import _Columns, _Marker, _column_of_data, _in_python, _python_written, _spelled_name, asked_of_col, is_lazy_frame
from .columns import no_parentheses

__all__ = [
    "keep", "pick", "add", "summarize", "sort", "take", "take_last", "join",
    "add_rows", "add_combinations", "drop_duplicates", "rename",
    "drop_missing", "fill_missing",
    "descending", "all_but", "collect",
    "total", "average", "median", "percentile", "smallest", "largest",
    "first", "last", "unique_count", "row_count",
    "rank", "row_number", "first_present", "lower", "upper",
    "where", "where_any", "where_every", "name", "value", "kind",
]


class Pipeline:
    """A plan for a table, not a table.

    Printing one runs it, which is what makes a session feel ordinary. Ask for
    the frame itself with ``collect``.
    """

    __slots__ = ("source", "tables", "steps", "origins")

    def __init__(self, source: str, tables: dict, steps: tuple[str, ...] = (),
                 origins: dict | None = None):
        self.source = source
        # Every table the sentence reads, not one: `join` names a second, and
        # the grammar has to be told about all of them. Each is held as it was
        # when the pipeline was built (`_as_built`).
        self.tables = tables
        self.steps = steps
        # The frames themselves, which is what "the same table" is asked of.
        self.origins = dict(origins) if origins is not None else dict(tables)

    @property
    def table(self):
        """The table at the head, which is the only one most pipelines have."""
        return self.tables[self.source]

    def __rshift__(self, verb):
        # A plot of gog's takes the table that `>>` hands it, and Python asks the left
        # side first, so god steps aside. A gog that takes no table from `>>` is still
        # told below, in better words than Python's own.
        kind = type(verb)
        if kind.__module__.partition(".")[0] == "gog" and hasattr(kind, "__rrshift__"):
            return NotImplemented
        if not isinstance(verb, _Verb):
            raise _NotAVerb(
                "the right side of `>>` has to be a god verb, "
                f"and this is {type(verb).__name__}"
            )
        return verb._apply(self)

    def _then(self, step: str) -> "Pipeline":
        return Pipeline(self.source, dict(self.tables), self.steps + (step,), self.origins)

    def written(self) -> str:
        """The pipeline as the grammar's own text, which is what gets handed over."""
        return "\n".join([self.source, *(f"  then {s}" for s in self.steps)])

    # **A plan answers no question a table answers**, and says so in the
    # grammar's words, as R's methods do. Python stopped the same misuse with
    # `AttributeError: 'Pipeline' object has no attribute 'columns'` or "is not
    # subscriptable", which never mention `collect`. The refusal is an
    # `AttributeError` too, so `hasattr` and a notebook's probing for display
    # hooks still get the answer they expect, and a name beginning `_` is never
    # refused in words at all.
    def __getattr__(self, name):
        if name.startswith("_") or name in Pipeline.__slots__:
            raise AttributeError(name)
        # **polars' `.collect()` and Spark's `.toPandas()` ask for the answer itself** (2026-12-26),
        # and were told `collect(pipeline).collect`, which the answer has not got.
        called = _name_in_caller(self, "pipeline")
        answer = f"collect({called})"
        from .theirs import After, inside_a_step, put_right

        if _step_after_a_dot(name) is not None:
            # What stands in its parentheses is a part of what is said.
            return After(self, name)
        if name in _ASKS_FOR_IT:
            raise _NotYetATable(f"a pipeline is a plan for a table, and nothing has run yet. `{answer}` runs it and gives the table")
        if name == "reset_index":
            raise _NotYetATable("a table that god makes has no index, and its groups are columns, so there is nothing to reset. Leave `.reset_index()` out")
        if name in _ASKS_FOR_POLARS:
            raise _NotYetATable("a pipeline is a plan for a table, and nothing has run yet. "
                                f"`{answer}` runs it and gives a pandas table, and `pl.from_pandas({answer})` a polars one")
        said = put_right(self)
        if said is not None:
            raise _NotYetATable(said)
        if _polars_alone(name):
            # The table is one of pandas', whatever went in (2026-12-27), and it has no `height`.
            raise self._not_yet(f"`.{name}` asks the plan for what a table of polars' has",
                                f"`pl.from_pandas({answer}).{name}` asks the table it makes{inside_a_step(self, name)}")
        raise self._not_yet(
            f"`.{name}` asks the plan for what the table has",
            f"`{answer}.{name}` asks the table it makes{inside_a_step(self, name)}",
        )

    def _not_yet(self, asked: str, repair: str) -> "_NotYetATable":
        return _NotYetATable(
            f"a pipeline is a plan for a table, and {asked}. Nothing has run yet: {repair}"
        )

    def __getitem__(self, key):
        from .theirs import taken_from

        raise _NotYetATable(taken_from(self, key))

    # **What pandas puts into a table is a step here** (2026-12-27). Python refused each of these by itself, with
    # "'Pipeline' object does not support item assignment", which names no step.
    def _not_changed(self, written: str, step: str) -> "_NotYetATable":
        called = _name_in_caller(self, "pipeline")
        written = f"del {called}{written[4:]}" if written.startswith("del ") else called + written
        return _NotYetATable(f"a pipeline is a plan for a table, and `{written}` changes a table. {step}")

    def _no_new_column(self, name: str, value, written: str) -> "_NotYetATable":
        from .habits import _pairs

        return self._not_changed(written, "The step that makes a column is `add`: "
                                 f"`{_name_in_caller(self, 'pipeline')} >> {_pairs({name: value}, 'add')}`")

    def _without(self, name: str, written: str) -> "_NotYetATable":
        return self._not_changed(written, "The step that leaves a column out is `pick`: "
                                 f"`{_name_in_caller(self, 'pipeline')} >> pick(all_but({_spelled_name(name)}))`")

    def __setitem__(self, key, value):
        if isinstance(key, str):
            raise self._no_new_column(key, value, f'["{key}"] =')
        raise self._not_changed("[...] =", "The steps that change its values are `add`, with `when` for some of the rows, "
                                "and `fill_missing` for the missing ones")

    def __delitem__(self, key):
        raise self._without(key if isinstance(key, str) else "cost", f'del ["{key}"]' if isinstance(key, str) else "del [...]")

    def __setattr__(self, name, value):
        if name in Pipeline.__slots__:
            return object.__setattr__(self, name, value)
        if name == "columns":
            raise self._not_changed(".columns =", "The step that gives columns new names is `rename`: "
                                    f"`{_name_in_caller(self, 'pipeline')} >> rename(new_name=col.old_name)`")
        if name == "index":
            raise self._not_yet("a plan has no rows to name", "collect the pipeline first, then change the table it makes")
        raise self._no_new_column(name, value, f".{name} =")

    def __delattr__(self, name):
        raise self._without(name, f"del .{name}")

    def __len__(self):
        raise self._not_yet(
            "a plan has no rows to count",
            "`len(collect(pipeline))` counts the table it makes",
        )

    def __iter__(self):
        raise self._not_yet(
            "a plan has no rows to go through",
            "iterate over `collect(pipeline)`, the table it makes",
        )

    def __bool__(self) -> bool:
        # Defined so that `if pipeline:` does not fall back to `__len__`.
        return True

    # **numpy and pandas read the values of what they are handed** (2026-12-27), and of a plan they made one thing with no
    # value missing: `pd.isna(west)` was False, and `np.shape(west)` was `()`.
    def __array__(self, *_, **__):
        raise self._not_yet(
            "numpy and pandas read the values that a table holds",
            "ask it of `collect(pipeline)`, the table it makes",
        )

    def __eq__(self, other):
        """Whether this is the same plan, and for a value what a table is asked with `==`: `west == 20` was False."""
        if other is self or other is None or isinstance(other, Pipeline):
            return other is self
        raise self._not_yet(
            "`==` asks for the values that a table holds",
            f"a question about each row goes in `keep`, as in `{_name_in_caller(self, 'pipeline')} >> keep(col.price == {_python_written(other)})`",
        )

    __hash__ = object.__hash__

    # Materialize on first use, which is printing or converting. A person at a
    # prompt should never have to think about this.
    #
    # **The query is run here rather than through `collect`**, so that a
    # refusal shown at a prompt carries one of this package's frames and not
    # two: the reader never called `collect`, and its frame read as a fault
    # inside god.
    def __repr__(self) -> str:
        from .run import _query, _surface

        try:
            return repr(_query(self.written(), self.tables, self.source, language="python"))
        except GodError as refusal:
            raise _surface(refusal) from None

    def __str__(self) -> str:
        return str(collect(self))

    def _repr_html_(self) -> str:
        """The table as HTML, for a notebook or a rendered document.

        Jupyter and Quarto both look for this before falling back to ``repr``,
        so a pipeline shown in either renders as a table rather than as a
        picture of a terminal. At an ordinary prompt nothing looks for it and
        ``repr`` still answers, which is right: console output is what the rest
        of a session looks like.

        The row numbers are left off, because they are pandas' bookkeeping
        rather than anything the table says, and R's side of the same example
        does not show them either.
        """
        return _as_html(collect(self))

    def _ipython_display_(self):
        """The table, shown in a notebook from one run.

        **A notebook asks an object for each of its views in turn**, the text
        and the HTML, and each of `__repr__` and `_repr_html_` runs the query
        on its own. So a note was said twice under one table and a refusal
        was shown twice (2026-12-05). IPython asks this first and asks nothing
        else of an object that has it, so the query runs once and both views
        are made from its one answer. Quarto's Python never asks for this and
        still reaches `_repr_html_`.
        """
        from IPython.display import display

        from .run import _query

        try:
            frame = _query(self.written(), self.tables, self.source, language="python")
        except GodError:
            from IPython import get_ipython

            shell = get_ipython()
            if shell is None:
                raise
            # Shown as IPython shows any refusal raised while it displays a
            # value, and then nothing else is asked of this pipeline.
            shell.showtraceback()
            return
        if not hasattr(frame, "to_html"):
            # A Spark table shows itself.
            display(frame)
            return
        display({"text/plain": repr(frame), "text/html": _as_html(frame)}, raw=True)


# **A step written after a dot** (2026-12-27), as pandas and polars write one: their method, and god's
# verb for it. The engine keeps the same words for the text form, and a test holds these to them.
_THEIR_STEPS = {
    "query": "keep", "filter": "keep", "select": "pick", "assign": "add", "with_columns": "add", "sort_values": "sort",
    "agg": "summarize", "aggregate": "summarize", "unique": "drop_duplicates", "head": "take", "limit": "take",
    "tail": "take_last", "merge": "join", "append": "add_rows", "vstack": "add_rows", "melt": "lengthen", "unpivot": "lengthen",
    "pivot": "widen", "pivot_table": "widen", "fillna": "fill_missing", "fill_null": "fill_missing", "dropna": "drop_missing",
    "drop_nulls": "drop_missing",
}


# Where a verb alone is not the same step, what is, and what to say of it.
_GROUPS = ". The groups go in the step that works on them", "summarize(rows = row_count(), by = col.group)"
_LARGEST = ". The largest come first after a `sort`", "sort(..., desc=True) >> take(...)"
_SMALLEST = ". The smallest come first after a `sort`", "sort(...) >> take(...)"
_IN_OTHER_STEPS = {
    "groupby": _GROUPS, "group_by": _GROUPS, "nlargest": _LARGEST, "top_k": _LARGEST, "nsmallest": _SMALLEST, "bottom_k": _SMALLEST,
    "value_counts": (". The rows of each group are counted in a `summarize`", "summarize(rows = row_count(), by = ...)"),
    "drop": (". A `pick` leaves columns out", "pick(all_but(...))"),
    "ffill": (". An empty cell is given the value above it by `latest`, after a `sort`", "sort(col.when) >> add(where(name != \"\", latest(value)))"),
    "bfill": (". `latest` gives an empty cell the value above it, so for the one below the order is turned round",
              "sort(col.when, desc = True) >> add(where(name != \"\", latest(value)))"),
    "merge": ('. god\'s word for `.merge` is `join`, and `unmatched="none"` keeps only the rows with a partner, as pandas does',
              'join(..., unmatched="none")'),
}


def _step_after_a_dot(name: str):
    """What to say of `pipeline.sort_values`, and the step it is: `None` for a word that is no step."""
    if name in _IN_OTHER_STEPS:
        return _IN_OTHER_STEPS[name]
    if name in _VERBS:
        return "", f"{name}(...)"
    if name in _THEIR_STEPS:
        return f". god's word for `.{name}` is `{_THEIR_STEPS[name]}`", f"{_THEIR_STEPS[name]}(...)"
    return None


_VERBS = ("keep", "pick", "add", "summarize", "sort", "take", "take_last", "join", "add_rows", "drop_duplicates", "rename",
          "drop_missing", "fill_missing", "add_combinations", "lengthen", "widen")


# The words other libraries' plans are run with.
_ASKS_FOR_IT = ("collect", "to_pandas", "toPandas", "df", "execute", "compute", "run", "show", "display", "print", "fetch")
_ASKS_FOR_POLARS = ("to_polars", "pl")


def _polars_alone(name: str) -> bool:
    """Whether a table of polars' has this and one of pandas' has not, where the reader has polars."""
    has = lambda library: hasattr(getattr(sys.modules.get(library), "DataFrame", None), name)
    return has("polars") and not has("pandas")


def _as_html(frame) -> str:
    """A pandas table as a notebook shows it, without pandas' row numbers."""
    return frame.to_html(index=False, border=0, classes="table")


class _NotYetATable(GodError, AttributeError):
    """A question only a table can answer, asked of a plan for one."""

    # Shown at a prompt as the one error a reader is told about, rather than as
    # a private name they never wrote. It is a `GodError`, so it says so.
    __module__ = "god"
    __qualname__ = "GodError"



class _NotAVerb(GodError, TypeError):
    """Something other than a verb on the right of a pipeline's `>>`.

    **A `GodError`, and a `TypeError` too** (round 15): it was a `TypeError`
    alone, the one refusal of the binding's not a `GodError`, so an `except
    GodError` missed it and a notebook showed god's own frame. It stays a
    `TypeError`, which is what Python's `>>` raises for an operand it cannot
    take.
    """

    __module__ = "god"
    __qualname__ = "GodError"


class _Verb:
    """A verb waiting for its table."""

    __slots__ = ("_write", "_name", "_brings")

    def __init__(self, name: str, write, brings=None):
        self._name = name
        self._write = write
        # `join` is the one verb that arrives holding a table of its own.
        self._brings = brings

    def _apply(self, pipeline: Pipeline) -> Pipeline:
        step = self._write()
        if self._brings is not None:
            name, frame = self._brings
            if name is None:
                name = _nameless(pipeline.origins, frame)
                step = step.replace("other_table", name, 1)
        out = pipeline._then(step)
        if self._brings is not None:
            from .run import _refuse_index

            _refuse_index(name, frame)
            existing = out.origins.get(name)
            if existing is not None and not _one_table(existing, frame):
                raise GodError(
                    f"this pipeline already reads a different table called `{name}`"
                )
            if existing is None:
                out.origins[name] = frame
                out.tables[name] = _as_built(frame)
        return out

    def __rrshift__(self, other):
        """`frame >> verb`, which is how a pipeline opens.

        Reached because no frame library defines ``__rshift__``: pandas, polars
        and pyspark were all checked, and Python falls through to the right
        operand's ``__rrshift__``. That is why the connector is `>>` and not `|`,
        which pandas and Spark both define and would silently answer with an
        elementwise or.
        """
        return self._apply(_open(other, self._name))

    def __getattr__(self, name):
        """`orders >> keep(...).sort(...)`: Python reads the dot first, so the second step is asked of the first
        one, and was told that a `_Verb` has no attribute `sort` (2026-12-27)."""
        if name.startswith("_"):
            raise AttributeError(name)
        this = f"{self._name}(...)"
        if name in _ASKS_FOR_IT + _ASKS_FOR_POLARS:
            raise _NotYetATable(f"`.{name}` is asked of the step `{this}` alone. The whole pipeline goes inside `collect`: "
                                f"`collect(table >> {this})`")
        step = _step_after_a_dot(name)
        if step is not None:
            raise _NotYetATable(f"a step goes after `>>`, and not after a dot{step[0]}: `>> {this} >> {step[1]}`")
        raise _NotYetATable(f"`{this}` is a step of a pipeline and holds no table, so it has no `.{name}`. The table is what "
                            f"`collect(table >> {this})` gives")

    def __repr__(self) -> str:
        return f"god verb: {self._name}"


def _one_table(this, that) -> bool:
    """Whether two tables under one name are the same one. A table in the
    connection is the same however many times it was opened."""
    from .connection import _There

    return this is that or (isinstance(this, _There) and this.is_the_same_as(that))


def _other(other, verb: str):
    """The second table of a verb, and what the sentence calls it: the reader's
    own name for a frame, and the name in parts for a table in the connection.

    **One without a name is `other_table`** (2026-12-26), as the table a pipeline starts from is
    `table`. Its name is None here, and the pipeline it joins settles it (`_nameless`)."""
    from .connection import _Connected

    if isinstance(other, _Connected):
        return other.source, other.table
    if not _is_frame(other):
        raise GodError(_not_another(other, verb))
    return _name_in_caller(other, None), other


def _nameless(tables: dict, frame) -> str:
    """What a sentence calls another table that has no name: `other_table`, or the name it has already."""
    name, count = "other_table", 1
    while name in tables and not _one_table(tables[name], frame):
        count += 1
        name = f"other_table_{count}"
    return name


def _not_another(other, verb: str) -> str:
    """What stands where a second table goes, and what makes a table of it."""
    if isinstance(other, Pipeline):
        # **A pipeline is a plan, and the other table has to be one.** The word that makes it a
        # table is said, where the message named a class of god's.
        from .line import handed_as

        said = handed_as(other, any_piece=True)
        if said is None or len(said) > 60:
            return f"`{verb}` takes a table, and this is a pipeline. `collect(...)` around it runs it and gives its table"
        return f"`{verb}` takes a table, and `{said}` is a pipeline. `collect({said})` runs it and gives its table"
    told = f"`{verb}` needs another table, and this is {handed(other)}"
    if isinstance(other, str) and other.isidentifier():
        return f"{told}. Write the name of a table with no quotes round it: `{other}`"
    rows = isinstance(other, (list, tuple)) and other and all(isinstance(row, (dict, list, tuple)) for row in other)
    return f"{told}. `pd.DataFrame(...)` makes a table of it" if rows or (isinstance(other, dict) and other) else told


def _open(table, verb: str) -> Pipeline:
    """Start a pipeline from a frame, and work out what the frame is called.

    **This is the one thing Python had to solve differently from R.** R's `|>`
    hands the verbs an unevaluated call, so the table's name is sitting in it.
    `>>` hands over the frame itself and no name at all, and the grammar's
    sentence names its table.

    So the caller's scope is read backwards: which name is bound to this exact
    object? That recovers `sales` from `sales >> keep(...)` and makes Python emit
    the same sentence R does, which is what the parity check compares. A frame
    with no name of its own falls back to `table`, which is the same fallback R
    uses when the head of the pipe is not a plain name.
    """
    if isinstance(table, Pipeline):
        return table

    if not _is_frame(table):
        groups = _in_groups(table)
        if groups is None:
            raise GodError(f"`{verb}` works on a table, and this is {handed(table)}")
        from .line import said_of_groups

        step = said_of_groups(groups) or f"sales >> summarize(orders = row_count(), by = {groups})"
        raise GodError(
            f"`{verb}` works on a table, and this is a table in groups. The groups go in the step that works on "
            f"them, as `by`: `{step}`"
        )

    named = _name_in_caller(table, None)
    # A pandas index holding data is refused here, at the reader's own line,
    # rather than where the engine would never have seen it.
    from .run import _refuse_index

    _refuse_index(named, table)
    name = named or "table"
    return Pipeline(name, {name: _as_built(table)}, origins={name: table})


def _in_groups(table):
    """The columns that pandas or polars grouped a table by, as `by` takes them, and None for anything else.

    Both make the groups first and ask about them afterwards. A sentence names them in the step
    that asks, so the message puts the reader's own columns there.
    """
    if type(table).__name__ not in ("DataFrameGroupBy", "GroupBy", "LazyGroupBy"):
        return None
    # Read from what the object holds: pandas answers `table.by` with a column of that name.
    held = vars(table) if hasattr(table, "__dict__") else {}
    keys = held.get("keys", held.get("by", ()))
    names = [each for key in (keys if isinstance(keys, (list, tuple)) else [keys])
             for each in (key if isinstance(key, (list, tuple)) else [key])]
    if not names or not all(isinstance(name, str) for name in names):
        return "col.region"
    spelled = [_spelled_name(name) for name in names]
    return spelled[0] if len(spelled) == 1 else f"[{', '.join(spelled)}]"


def _as_built(frame):
    """The frame as it stands now, so that a change made to it later is not read.

    **A pipeline answers from the table it was built from**, in both languages.
    Ruled 2026-10-27, on the test round's finding that the two disagreed: R's
    data frames are values, so a pipeline built over `sales` held that value,
    and a change to `sales` before collecting made a new one the pipeline never
    saw. pandas' frames are changed in place, so the same pipeline answered
    from the changed table, and one sentence collected at one moment gave two
    answers.

    Under pandas' copy-on-write, which pandas 3 always has, a shallow copy is
    what keeps the old values: the first change to either side copies the
    part it changes. Without it, as pandas 2 runs by default, only a full copy
    does. polars, Arrow and Spark frames cannot be changed in place, and are
    held as they are.
    """
    try:
        import pandas
    except ImportError:
        return frame
    if not isinstance(frame, pandas.DataFrame):
        return frame
    major = int(pandas.__version__.split(".")[0])
    on_write = major >= 3 or getattr(pandas.options.mode, "copy_on_write", False) is True
    return frame.copy(deep=not on_write)


def _name_in_caller(table, unnamed="table"):
    frame = inspect.currentframe()
    try:
        # Walk out of this module before looking, rather than counting frames.
        # A count is wrong the moment a helper moves, and it was: the first
        # version stopped inside `__rrshift__` and named every table `other`,
        # after the parameter holding it.
        # Out of every file of god's, since the door each verb is called
        # through (`_door`, round 16) is a frame of `columns.py`. By the file
        # and not the module's name: a doctest runs in a copy of the module's
        # globals, and its own frame is the reader's.
        here = os.path.dirname(__file__)
        caller = frame.f_back
        while caller is not None and os.path.dirname(caller.f_code.co_filename) == here:
            caller = caller.f_back
        if caller is None:
            return unnamed

        for scope in (caller.f_locals, caller.f_globals):
            for name, value in scope.items():
                if value is table and isinstance(name, str) and not name.startswith("_"):
                    return name
        return unnamed
    finally:
        del frame


# -- the six verbs -----------------------------------------------------------


def keep(condition):
    """Keep the rows where a condition holds.

    `col.region == "West"`. Comparisons joined by `&` need parentheses, because
    `&` binds more tightly than `==` in Python, and negation is `~`.

    A row stays only where the answer is yes. A comparison with a missing value
    has no answer, so ``keep(~is_in(col.region, "West"))`` leaves out a row with
    no region as well. To keep that row too, ask for it:
    ``keep(~is_in(col.region, "West") | is_missing(col.region))``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> keep(col.region == "West"))
      region  revenue
    0   West      100
    1   West      150
    """
    # **A written truth is a condition, as R's `keep(TRUE)` is** (round 13):
    # `keep where yes` is a sentence, and refused here it answered in R alone.
    # One Python's `is` made of a column is not (round 20's finding 7).
    if isinstance(condition, bool):
        _refuse_python_is(condition, "keep")
        _refuse_python_compared(condition, "keep")
        return _Verb("keep", lambda: f"keep where {_value(condition)}")
    if isinstance(condition, _Where):
        condition = Expr(condition._in_a_value())
    if not isinstance(condition, Expr):
        raise GodError(_not_a_question(condition))
    # Nor one Python's `and` or `or` read past it (round 22's finding 2).
    _refuse_python_is(condition, "keep")
    # A condition can name a table, which no other expression does:
    # `keep(matching(products, by="id"))` reads `products` without any verb
    # mentioning it, so the table travels with the verb the same way `join`'s
    # does.
    return _Verb("keep", lambda: f"keep where {condition}", brings=condition._brings)


def _not_a_question(value) -> str:
    """What `keep` was handed where a question goes.

    **pandas' `orders[orders.price > 5]` is the habit** (2026-12-26): the comparison is worked out
    before the pipeline begins, and arrives as a column of yes and no."""
    _refuse_polars(value)
    if _column_of_data(value):
        from .line import said_of_column

        name = getattr(value, "name", None)
        asks = f"{_spelled_name(name)} ...), with the rest of the question where the dots are" \
            if isinstance(name, str) and name else 'col.region == "West")'
        asks, _, where = asks.partition("),")
        return said_of_column(value) or (
            "`keep` takes a question about a row, and this is a whole column of values. A sentence names the "
            f"column instead: `keep({asks.removesuffix(')')})`{',' + where if where else ''}"
        )
    asked, what = asked_of_col(value, "keep"), "a function"
    if asked is None and isinstance(value, str):
        # pandas' `query("price > 5")`, written in a `keep`.
        from .theirs import asked_in_quotes

        asked, what = asked_in_quotes(value), "one in quotes"
    if asked is not None:
        return f"`keep` takes a question about a row, and this is {what}. " + (
            asked[1] if asked[1] else f"What it asks is written `keep({asked[0]})`")
    alone = no_parentheses(value)
    if alone is not None:
        return alone
    return f'`keep` takes a question about a row, like col.region == "West", and this is {handed(value)}'


def pick(*names):
    """Just these columns, or all but these.

    Wrap them in ``all_but`` to name the ones to drop instead. It is the same
    word in R and in the text form, which it was not until 2026-08-07: the marker
    was `except`, and Python had to spell it `except_` because `except` is a
    keyword here. `all_but` reads as what it means and is legal in both.

    The two go together, and the answer holds them in the order written:
    ``pick(col.revenue, all_but(col.revenue))`` puts `revenue` first. ``where``
    asks about a column's name or what it holds: ``pick(where(starts_with(name, "q")))``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West", "North"],
    ...                       "product": ["Widget", "Gadget", "Doohickey", "Widget"],
    ...                       "revenue": [100, 120, 120, 150],
    ...                       "cost": [40, 80, 75, 60]})
    >>> collect(sales >> pick(col.region, col.revenue))
      region  revenue
    0   West      100
    1   East      120
    2   West      120
    3  North      150
    """
    if not names:
        raise GodError("`pick` needs at least one column")

    whole = _whole_list(names, "pick")
    if whole is not None:
        return _Verb("pick", lambda: f"pick {whole}")
    # Each part in the order it was written, with names side by side as one list:
    # `pick(col.date, all_but(col.date))` puts `date` first (2026-12-22).
    parts, listed = [], []

    def close():
        if listed:
            parts.append(f"[{', '.join(listed)}]")
            listed.clear()

    for n in names:
        if isinstance(n, _Where):
            _only_chooses(n, "pick")
            close()
            parts.append(f"where {n.condition}")
        elif isinstance(n, _AllBut):
            close()
            parts.append(f"all_but [{', '.join(n.names)}]")
        else:
            listed.append(name_of(n, "pick"))
    close()
    written = ", ".join(parts)
    return _Verb("pick", lambda: f"pick {written}")


def add(*across, by=None, **values):
    """Add or replace a column.

    A column made in one step is not there yet for the rest of that same step;
    every value is computed from the table as it arrives. Use two steps. Where a
    column is replaced, the other values of the step read it as it was before.

    One value can be applied to every column whose name matches, which is
    dplyr's `across`::

        survey >> add(where(starts_with(name, "q"), value * 2))

    With a ``name`` it makes new columns and keeps the old, as in
    ``where(starts_with(name, "q"), value * 2, name="{name}_doubled")``. Inside
    ``total``, ``average``, ``smallest`` or ``largest``, ``where`` reads across
    the columns of a row: ``score=total(where(starts_with(name, "q")))``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(doubled=col.revenue * 2))
      region  revenue  doubled
    0   West      100      200
    1   East      120      240
    2   West      150      300
    """
    grouping = _grouping(by)
    written = _made(across, values, "add", by)
    return _Verb("add", lambda: f"add {written}{grouping}")


def summarize(*across, by=None, **values):
    """Collapse to one row per group.

    `by` names the columns that say which rows go together. Without it the whole
    table is one group.

    One aggregation can be applied to every column whose name matches::

        survey >> summarize(where(ends_with(name, "_score"), average(value)), by = col.region)

    The columns in `by` are left out of the rule, and a ``name`` keeps two rules
    apart: ``where(kind == "number", largest(value), name="{name}_largest")``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> summarize(sold=total(col.revenue), by=col.region))
      region   sold
    0   East  120.0
    1   West  250.0
    """
    # **A column kept as it is is the grammar's to tell** (2026-12-06), as it
    # is in R: `summarize(col.revenue, t=total(col.revenue), by=col.region)`
    # was refused here, in words of Python's own, where R writes `[revenue]`
    # into the sentence and the grammar answers with a wrap that fits the
    # column, and with `add ... by` for a reader who wanted every row.
    grouping = _grouping(by)
    written = _made(across, values, "summarize", by)
    return _Verb("summarize", lambda: f"summarize {written}{grouping}")


def _made(across, values: dict, verb: str, by=None) -> str:
    """What a verb makes: each `where(...)`, and then the named values.

    The two stand beside each other in any number (2026-12-22). A call's unnamed
    arguments come first in Python, so the rules come before the names.

    **A value with no name goes on to the engine as it is** (2026-12-26), and so does a `where` that
    says nothing to make: the engine shows the reader's own line with a name in it,
    `summarize(average_price = average(col.price))`, as it does for R.
    """
    parts = []
    for rule in across:
        if isinstance(rule, _Where):
            made = "" if rule.value is None else f" as {rule.value}"
            named = "" if rule.name is None else f' name "{rule.name}"'
            parts.append(f"where {rule.condition}{made}{named}")
        elif isinstance(rule, dict):
            from .habits import aggregated_all

            parts.append(aggregated_all(rule, verb))
        else:
            parts.append(_bare(rule._text) if isinstance(rule, Expr) else _value(rule))
    if values or not parts:
        parts.append(_assignments(values, verb, by))
    return ", ".join(parts)


def sort(*keys, desc=False, missing="last"):
    """Order the rows.

    The first column decides, and each one after it breaks the ties the ones
    before it leave.

    ``desc`` says what runs largest first. ``True`` is for a sort by one column.
    In a sort by several it names the column to turn round, or a few of them in a
    list: ``sort(col.region, col.revenue, desc=col.revenue)``. Every other column
    runs smallest first, which is what ``sort`` does when nothing is said.

    ``missing`` says where the rows with no value go — ``"last"``, the default,
    or ``"first"``. It applies to the whole sort rather than to one key, because
    one of the targets can only say it that way.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue, desc=True))
      region  revenue
    0   West      150
    1   East      120
    2   West      100
    >>> collect(sales >> sort(col.region, col.revenue, desc=col.revenue))
      region  revenue
    0   East      120
    1   West      150
    2   West      100
    """
    if not keys:
        # `sort(desc=col.revenue)` names the column once, where it is not yet a key.
        only = ""
        if isinstance(desc, Expr) and desc._column is not None:
            only = f", and `desc` only says which way it runs: {_ordered([_spelled_name(desc._column)], [True])}"
        raise GodError(f"`sort` needs at least one column to order by{only}")
    # Asked as text first: `in` of a table asked pandas for its truth (round 14).
    if not isinstance(missing, str) or missing not in ("last", "first"):
        raise GodError(
            '`sort(missing=)` takes "last" or "first", saying where the rows '
            f"with no value go, and this is {handed(missing)}"
        )

    # A key that is worked out, and keys in a list, are the engine's to put right, with the way each of them runs.
    apart = _keys_apart(keys, desc)
    if apart is not None:
        first = " missing first" if missing == "first" else ""
        return _Verb("sort", lambda: f"sort {apart}{first}")
    _no_minus(keys, "sort", missing)
    names = [name_of(key, "sort") for key in keys]
    line = ", ".join(
        f"[{name}] descending" if down else f"[{name}]" for name, down in zip(names, _turned(desc, names, "sort"))
    )
    # Only the clause that was asked for is written. `missing="last"` is what a
    # bare sort already means, so spelling it would put a word into the sentence
    # the caller did not write — and the sentence is what parity compares.
    clause = " missing first" if missing == "first" else ""
    return _Verb("sort", lambda: f"sort {line}{clause}")


def take(n, *, by=None, ties=False):
    """The first n rows, or the first n of each group.

    `by` needs a `sort` before it, because "the first rows" means nothing until
    something says first by what.

    An ordinary Python value, so a threshold held in a variable works. This is
    the one position where no column could appear, which is why a bare name here
    is a value rather than a column.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> take(2))
      region  revenue
    0   West      100
    1   East      120
    """
    # **numpy's whole numbers count too** (round 19's finding 12): a count a
    # reader works out with pandas, `(sales.revenue > 300).sum()`, is an
    # `np.int64`, which every other place that takes a number takes.
    if isinstance(n, Expr) or isinstance(n, bool) or not isinstance(n, numbers.Integral):
        raise GodError(f"`take` needs a whole number of rows: take(10), and this is {handed(n)}")
    n = int(n)
    if not isinstance(ties, bool):
        raise GodError(f"`take(ties=)` takes True or False, and this is {handed(ties)}")
    grouping = _grouping(by)
    tied = " with ties" if ties else ""
    return _Verb("take", lambda: f"take {n}{grouping}{tied}")


def take_last(n, *, by=None, ties=False):
    """The last n rows, or the last n of each group.

    The other end of ``take``. It always needs a ``sort`` before it, where a bare
    ``take`` does not: "the first rows" of an unsorted table is at least the rows
    the pipeline reached first, and "the last rows" is a claim about an end that a
    table does not have until something says which way it runs.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue) >> take_last(2))
      region  revenue
    0   East      120
    1   West      150
    """
    # **numpy's whole numbers count too** (round 19's finding 12): a count a
    # reader works out with pandas, `(sales.revenue > 300).sum()`, is an
    # `np.int64`, which every other place that takes a number takes.
    if isinstance(n, Expr) or isinstance(n, bool) or not isinstance(n, numbers.Integral):
        raise GodError(f"`take_last` needs a whole number of rows: take_last(10), and this is {handed(n)}")
    n = int(n)
    if not isinstance(ties, bool):
        raise GodError(f"`take_last(ties=)` takes True or False, and this is {handed(ties)}")
    grouping = _grouping(by)
    tied = " with ties" if ties else ""
    return _Verb("take_last", lambda: f"take_last {n}{grouping}{tied}")


def join(other, *, by=None, unmatched="this"):
    """Add another table's columns.

    `by` names the columns that say which rows correspond. Left out, the columns
    both tables share are used and god says which it chose.

    Where the two tables name a key differently, write both with ``==`` between
    them and this table's first: ``by=col.customer_id == col.id``. The answer
    keeps this table's name. Several keys go in a list, and the two forms mix:
    ``by=[col.region, col.customer_id == col.id]``. A row whose key is missing
    has no partner, also where the other table has a missing key.

    `unmatched` says whose unmatched rows survive: ``"this"`` keeps this table's
    and is the default, ``"none"`` keeps neither, ``"both"`` keeps both. There is
    no ``"other"``, because that is this join with the tables the other way
    round.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West", "North"],
    ...                       "product": ["Widget", "Gadget", "Doohickey", "Widget"],
    ...                       "revenue": [100, 120, 120, 150],
    ...                       "cost": [40, 80, 75, 60]})
    >>> products = pd.DataFrame({"product": ["Widget", "Gadget"],
    ...                          "maker": ["Acme", "Globex"]})
    >>> collect(sales >> pick(col.product, col.revenue) >> join(products, by=col.product)
    ...         >> sort(col.product, col.revenue))
         product  revenue   maker
    0  Doohickey      120     NaN
    1     Gadget      120  Globex
    2     Widget      100    Acme
    3     Widget      150    Acme
    """
    name, other = _other(other, "join")
    keys = _join_keys(by)
    # Text, or the engine is handed a table written into the sentence, or
    # pandas is asked for the truth of `==` (round 14).
    if not isinstance(unmatched, str):
        raise GodError(
            f'`join(unmatched=)` takes "this", "none" or "both", saying whose unmatched rows survive, and this is {handed(unmatched)}'
        )

    def write():
        matched = f" by {keys}" if keys else ""
        survivors = "" if unmatched == "this" else f' unmatched "{unmatched}"'
        return f"join {name or 'other_table'}{matched}{survivors}"

    return _Verb("join", write, brings=(name, other))


def _join_keys(by):
    """The columns that say which rows of two tables correspond, as text.

    Four shapes, and the last two are what arrived on 2026-08-16::

        by=col.id                            the same word on both sides
        by=[col.region, col.product]         several, all the same word
        by=col.customer_id == col.id         named differently on each side
        by=[col.region, col.customer_id == col.id]        the two mixed

    `==` is what Python writes where the grammar writes `is`, which is the same
    trade every condition already makes — the vocabulary is identical and only
    the idiom moves.

    A run of shared names collapses into one bracket group, so the sentence that
    goes to the engine is the one the caller would have written by hand.
    """
    if by is None:
        return ""
    given = by if isinstance(by, (list, tuple)) else [by]
    # **A dictionary or a pair of names** (2026-12-22), which is how another
    # library says that the two tables name a key differently.
    pairs = list(by.items()) if isinstance(by, dict) else [
        one for one in given if isinstance(one, tuple) and len(one) == 2
    ]
    if pairs and all(isinstance(name, str) for pair in pairs for name in pair):
        said = ", ".join(f"{_spelled_name(ours)} == {_spelled_name(theirs)}" for ours, theirs in pairs)
        raise GodError(
            "`by` pairs two columns with `==`, this table's name first: "
            f"by={said if len(pairs) == 1 else f'[{said}]'}"
        )

    written = []
    shared = []

    def flush():
        if shared:
            written.append(f"[{', '.join(shared)}]")
            shared.clear()

    for one in given:
        # `col` alone answers any name, `_pair` among them, so it is asked
        # nothing and named for what it is (found by a review).
        pair = None if isinstance(one, _Columns) else getattr(one, "_pair", None)
        if pair is not None:
            flush()
            written.append(f"[{piece(pair[0])}] is [{piece(pair[1])}]")
        else:
            shared.append(name_of(one, "by"))
    flush()
    return ", ".join(written)


def matching(other, *, by=None):
    """Whether a row has a partner in another table.

    A condition rather than a verb, because a semi join and an anti join add no
    columns — they only decide which rows survive::

        sales >> keep(matching(products, by="id"))       # semi join
        sales >> keep(~matching(products, by="id"))      # anti join

    `by` works exactly as it does on `join`, down to the form for a key the two
    tables name differently: ``by=col.product == col.item``. Left out, the
    columns both tables share are used and god says which it chose. A row whose
    key is missing has no partner, so ``~matching(...)`` keeps it.

    It cannot multiply rows, which is the one thing `join` cannot promise: a row
    either has a partner or it does not, however many it has.

    It is the whole question `keep` asks rather than one part of one, so it does
    not combine with `&` or `|`. Ask it in its own step.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"product": ["Widget", "Gadget", "Widget"],
    ...                       "revenue": [100, 120, 150]})
    >>> stocked = pd.DataFrame({"product": ["Widget"]})
    >>> collect(sales >> keep(matching(stocked, by=col.product)))
      product  revenue
    0  Widget      100
    1  Widget      150
    """
    name, other = _other(other, "matching")
    keys = _join_keys(by)
    written = f", by {keys}" if keys else ""
    return Expr(f"matching({name or 'other_table'}{written})", brings=(name, other))


def add_rows(other):
    """Add another table's rows.

    Both tables need the same columns. A column on one side only is refused
    rather than filled in with missing values, because a column that is half
    empty and says nothing is how a mistake survives.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> late = pd.DataFrame({"region": ["North"], "revenue": [80]})
    >>> collect(sales >> add_rows(late))
      region  revenue
    0   West      100
    1   East      120
    2   West      150
    3  North       80
    """
    name, other = _other(other, "add_rows")
    return _Verb("add_rows", lambda: f"add_rows {name or 'other_table'}", brings=(name, other))


def add_combinations(*names, by=None):
    """Make the absent combinations appear: ``add_combinations(col.region, col.product)``.

    Every combination of the values these columns already hold, as rows. The rows
    that were there are handed on untouched; the ones that were not arrive with
    every other column missing, and ``fill_missing`` is what says otherwise.

    The values come from the table and nowhere else, so a month with no row
    anywhere is never invented. A missing value is not a category and makes no
    combinations, and no row is lost by that: nothing already in the table is
    touched at all.

    ``by`` makes the combinations inside each group. Without it the whole table
    is one group. With it, a new row keeps those columns filled in rather than
    going missing, which is the reason to write one.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "product": ["Widget", "Widget", "Gadget"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add_combinations(col.region, col.product) >> fill_missing(revenue=0))
      region product  revenue
    0   West  Widget      100
    1   East  Widget      120
    2   West  Gadget      150
    3   East  Gadget        0
    """
    if not names:
        raise GodError(
            "`add_combinations` needs the columns whose combinations to make: "
            "add_combinations(col.region, col.product)"
        )
    # **A table here is told `add_rows`, as the text form's is** (2026-12-05):
    # a reader handing it one usually meant to stack the two.
    if any(data_named(n) is not None for n in names):
        raise GodError(
            "`add_combinations` works on this table's own values, so it takes columns rather than "
            "a table: add_combinations(col.region, col.product). To put the rows of another table "
            "underneath this one's, the verb is `add_rows`"
        )
    grouping = _grouping(by)
    whole = _whole_list(names, "add_combinations", by_name=True)
    if whole is not None:
        return _Verb("add_combinations", lambda: f"add_combinations {whole}{grouping}")
    listed = ", ".join(name_of(n, "add_combinations") for n in names)
    return _Verb("add_combinations", lambda: f"add_combinations [{listed}]{grouping}")


# An argument not given, where `None` and `False` are each a value a reader
# may give.
_UNGIVEN = object()


def _names_given(subset) -> list:
    """The columns pandas' `subset=` names: one column, or a list of them. Anything else is
    handed on whole, for `name_of` to say what it is."""
    listed = _in_a_list(subset)
    return [subset] if listed is None else listed


def _in_a_list(value):
    """The parts of what holds several columns: a list, a set, or pandas' own list of names, an `Index`.
    None for anything else."""
    if isinstance(value, (set, frozenset)):
        return _each(value)
    if isinstance(value, (list, tuple)):
        return list(value)
    pandas = sys.modules.get("pandas")
    if pandas is not None and isinstance(value, pandas.Index) and not isinstance(value, pandas.MultiIndex):
        return list(value)
    return None


def _taken_away(value):
    """The column in `~col.day` and `-col.day`, which leave it out in polars' selectors and in dplyr."""
    left_out = re.fullmatch(r"-\[([^\[\]]*)\]|\(not \[([^\[\]]*)\]\)", value._text) if isinstance(value, Expr) else None
    return None if left_out is None else left_out.group(1) or left_out.group(2)


def _asks_of_columns(value) -> bool:
    """Whether an expression asks about a column's name or what it holds, `starts_with(name, "q")`."""
    return isinstance(value, _Looked) or isinstance(value, Expr) and value._column is None and value._text not in ("name", "kind", "value") and \
        re.search(r"\b(name|kind)\b", re.sub(r'\[[^\]]*\]|"[^"]*"', "", value._text)) is not None


def _whole_list(parts, verb: str, by_name: bool = False):
    """**A list of columns as pandas and polars write one, for the engine** (2026-12-27), or None where every part is god's own.

    `pick(~col.day, ~col.cost)`, `pick(col.id, [col.price, col.cost])` and `lengthen(col.q1, starts_with(name, "q"))` are
    refused with a line that has every part in it. Each part was refused where it stood, with a line for it alone, so
    `pick(all_but(col.day))` was told, which keeps the `cost` that was to go.

    What the engine reads for each part: `-[day]`, `([price], [cost])` for a list, and a question with no `where` around it.
    `by_name` is for a verb that takes no `where` and no `all_but`."""
    theirs = False

    def part(one):
        nonlocal theirs
        listed = _in_a_list(one)
        if listed:
            theirs = True
            return f"({', '.join(part(each) for each in listed)})"
        away = _taken_away(one)
        if away is not None:
            theirs = True
            return f"-[{away}]"
        if _asks_of_columns(one):
            theirs = True
            asked = one.asked if isinstance(one, _Looked) else one._text
            return asked if asked.startswith("(") else f"({asked})"
        if isinstance(one, _Where):
            _only_chooses(one, verb)
            theirs = theirs or by_name
            return f"({one.condition})" if by_name else f"where {one.condition}"
        if isinstance(one, _AllBut):
            if one.given is None:
                theirs = theirs or by_name
                return f"{'-' if by_name else 'all_but '}[{', '.join(one.names)}]"
            theirs = True
            inside = [part(each) for each in one.given]
            if any(_asks_of_columns(each) or isinstance(each, _Where) for each in one.given):
                # `all_but(starts_with(name, "q"))` takes away the ones that a question chooses.
                return ", ".join(f"-{each}" if each[0] in "[(" else f"-({each.removeprefix('where ')})" for each in inside)
            return f"all_but ({', '.join(inside)})"
        return f"[{name_of(one, verb)}]"

    said = [part(each) for each in parts]
    # Two ways of choosing stand side by side in a `pick` alone.
    mixed = verb == "lengthen" and len(parts) > 1 and any(isinstance(each, (_Where, _AllBut)) for each in parts)
    return ", ".join(said) if theirs or mixed else None


def _worked_out(value) -> bool:
    """Whether a key is a value, `year(col.day)` or `col.price / col.cost`, and no column's name."""
    return isinstance(value, Expr) and value._column is None and value._text not in ("name", "kind", "value") and not _asks_of_columns(value)


def _key(one, where: str) -> str:
    """A key as the engine reads it: `[shop]`, `([shop], [day])` for a list, `year([day])` for a value."""
    listed = _in_a_list(one)
    if listed:
        return f"({', '.join(_key(each, where) for each in listed)})"
    if where == "by":
        # Every column but these, which `by` has no word for.
        but = one.names if isinstance(one, _AllBut) else [_taken_away(one)] if _taken_away(one) else []
        if but:
            return f"all_but [{', '.join(but)}]"
    return _bare(one._text) if _worked_out(one) else f"[{name_of(one, where)}]"


def _keys_apart(keys, desc):
    """The keys of a `sort`, where some are worked out or stand in a list, with the way each of them runs. None where each is
    a column's name."""
    each = [(one, listed is not None) for key in keys for listed in [_in_a_list(key)] for one in (listed or [key])]
    turned, marked = [], []
    for one, _ in each:
        text = one._text if isinstance(one, Expr) else ""
        down = text.startswith("-[") and _taken_away(one) is not None or text.startswith("-(") and _bare(text[1:]) != text[1:]
        turned.append(Expr(text[1:]) if down and text.startswith("-(") else _taken_away(one) if down else one)
        marked.append(down)
    if not any(listed or _worked_out(one) for one, (_, listed) in zip(turned, each)):
        return None
    texts = [one._text if isinstance(one, Expr) else f"[{piece(one)}]" if isinstance(one, str) else "" for one in turned]
    named = _in_a_list(desc)
    named = [desc] if named is None else named
    asked = [one._text if isinstance(one, Expr) else f"[{piece(one)}]" if isinstance(one, str) else one for one in named]
    if isinstance(desc, bool):
        down = [desc] * len(each)
    elif len(named) == len(each) and all(isinstance(one, bool) for one in named):
        down = list(named)
    elif all(_bare(one) in map(_bare, texts) if isinstance(one, str) else False for one in asked):
        down = [_bare(text) in map(_bare, asked) for text in texts]
    else:
        if not any(_worked_out(one) for one in turned):
            _turned(desc, [name_of(one, "sort") for one in turned], "sort")
        raise GodError(f"`sort(desc=)` takes True, or the names of the columns that run largest first, and this is {handed(desc)}")
    return ", ".join(
        f"{f'({said})' if listed and said.startswith('[') else said}{' descending' if turn or minus else ''}"
        for said, (_, listed), turn, minus in zip([_key(one, "sort") for one in turned], each, down, marked)
    )


def drop_duplicates(*columns, **given):
    """Drop rows that are identical across every column.

    The answer comes back in a settled order, because dropping duplicates says
    nothing about order and an answer that reorders itself is not predictable.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "product": ["Widget", "Gadget", "Widget"]})
    >>> collect(sales >> drop_duplicates())
      region product
    0   East  Gadget
    1   West  Widget
    """
    # **Columns named here are written into the sentence** (2026-12-05), so
    # the grammar refuses them in its own words: naming columns could mean
    # the distinct values of those columns or one whole row for each, and the
    # grammar says which sentence asks for which. `drop_duplicates(col.region)`
    # was Python's own `TypeError` about positional arguments.
    #
    # **A list of columns is written as its columns** (2026-12-06), so the
    # grammar's own refusal speaks for it too. `drop_duplicates([col.region,
    # col.product])`, pandas' `subset` habit, was told to write
    # `drop_duplicates(col.a, col.b)`, which the grammar then refuses.
    #
    # **pandas' `subset=` is the same list** (2026-12-06), so the grammar's
    # refusal speaks for it too; it was Python's own `TypeError` about an
    # unexpected keyword. pandas' other arguments are refused by name, as R
    # refuses `.keep_all`: `keep=` chooses which copy stays, and every copy
    # is the same in every column, and god's tables have no index for
    # `ignore_index=` to number.
    #
    # **Only a list given as `subset=` is read as its columns** (2026-12-06),
    # as pandas writes it, and a list given in a column's place is refused,
    # as `pick` and `sort` refuse one and R refuses `c(region, product)`.
    # pandas' own list of names, `subset=df.columns[:2]`, is a list too.
    #
    # **`keep=` goes on to the engine with the columns** (2026-12-26). `keep="last"` was told the
    # sentence that keeps the first row of each, which runs and gives another table. `keep=False`,
    # which keeps no row that has a copy, was told that nothing here does it, and a count of the
    # rows does.
    #
    # **`by=` and `on=` are read as `subset=` is** (2026-12-28), as R reads its `by`: they were told `drop_duplicates()`.
    subset = given.pop("subset", None)
    for word in ("by", "on"):
        if subset is None and word in given:
            subset = given.pop(word)
    kept = given.pop("keep", _UNGIVEN)
    if kept is not _UNGIVEN and kept is not False and kept not in ("first", "last", "any", "none"):
        raise GodError(f'`drop_duplicates(keep=)` is pandas\' word, which takes "first", "last" or False, and this is {handed(kept)}')
    which = "" if kept is _UNGIVEN or kept == "any" else " keep no" if kept in (False, "none") else f' keep "{kept}"'
    named = bool(columns) or subset is not None
    if given:
        told = f"`drop_duplicates` takes no argument called `{next(iter(given))}`"
        if not named:
            told += (
                ". It keeps one row of each set of rows that are the same in every column: "
                "`drop_duplicates()`"
            )
        raise GodError(told)
    if subset is not None:
        columns = (*columns, *_names_given(subset))
    if not columns:
        return _Verb("drop_duplicates", lambda: f"drop_duplicates{which}")
    whole = _whole_list(columns, "drop_duplicates", by_name=True)
    if whole is not None:
        return _Verb("drop_duplicates", lambda: f"drop_duplicates {whole}{which}")
    listed = ", ".join(name_of(c, "drop_duplicates") for c in columns)
    return _Verb("drop_duplicates", lambda: f"drop_duplicates [{listed}]{which}")


def rename(*rule, **pairs):
    """Rename a column: ``rename(margin = col.profit)``.

    A rule renames many at once, ``name`` standing for each column's old name:
    ``rename(lower(name))`` for every column, or
    ``rename(where(starts_with(name, "q"), join_text("old_", name)))`` for some.

    The new name goes first, the way it does everywhere else in the grammar and
    the way assignment reads. Note that pandas writes the pair the other way
    round, and both spellings are legal here, so this is worth reading twice.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> rename(area=col.region))
       area  revenue
    0  West      100
    1  East      120
    2  West      150
    """
    if rule:
        return _renaming(rule, pairs)
    if not pairs:
        raise GodError(
            "`rename` takes `new = old` pairs: rename(margin = col.profit). A rule for "
            "many columns makes each new name from the old, `name`: rename(lower(name))"
        )
    # pandas' `rename(columns={"old": "new"})` (2026-12-22), told as it is for
    # a dictionary on its own, and its `rename(columns=str.lower)`.
    if isinstance(pairs.get("columns"), dict):
        from .habits import renamed

        raise GodError(renamed(pairs["columns"]))
    if len(pairs) == 1 and callable(pairs.get("columns")) and not isinstance(pairs["columns"], Expr):
        return _renamed_by(pairs["columns"])
    written = ", ".join(
        f"[{piece(new)}] as [{name_of(old, 'rename')}]" for new, old in pairs.items()
    )
    return _Verb("rename", lambda: f"rename {written}")


def _renamed_by(function):
    """`rename(lambda n: "x_" + n)`: what the function makes of a name goes to the engine, which has the grammar's words for it. It was
    told `lower(name)` whatever it did (2026-12-27)."""
    from .each import made_of

    made = made_of(function, Expr("name"))
    if made is None:
        raise GodError(_renaming_function(function))
    return _Verb("rename", lambda: f"rename as function({_bare(made._text)})")


def _renaming_function(function) -> str:
    """`rename(str.lower)`, a function of a name, told the rule that asks it."""
    word = {"lower": "lower", "casefold": "lower", "upper": "upper", "strip": "trim", "trim": "trim"}.get(
        getattr(function, "__name__", ""), "lower")
    return ("`rename` takes a rule written with `name`, each column's old name, rather than a "
            f"function: rename({word}(name))")


def _renaming(rule, pairs):
    """`rename(lower(name))`, or the same of the columns a `where` chooses."""
    one = rule[0]
    # `rename(where(Q), upper(name))`, with the rule beside its `where` (2026-12-27).
    if len(rule) == 2 and not pairs and isinstance(one, _Where) and isinstance(rule[1], Expr):
        return _Verb("rename", lambda: f"rename {_bare(one._in_a_value())}, {rule[1]}")
    if len(rule) > 1 or pairs:
        raise GodError(
            "a `rename` takes one rule and nothing beside it. Rename the rest in a "
            "step of its own: rename(margin = col.profit)"
        )
    if isinstance(one, _Where):
        if one.value is None or one.name is not None:
            raise GodError(
                "`rename(where(...))` has to say what each column is called now, with "
                '`name` for the old name: where(starts_with(name, "q"), join_text("old_", name))'
            )
        return _Verb("rename", lambda: f"rename where {one.condition} as {one.value}")
    if isinstance(one, dict):
        from .habits import renamed

        raise GodError(renamed(one))
    if callable(one) and not isinstance(one, Expr):
        return _renamed_by(one)
    if not isinstance(one, Expr) or one._column is not None:
        raise GodError("`rename` takes `new = old` pairs: rename(margin = col.profit)")
    return _Verb("rename", lambda: f"rename as {one}")


def _asked_among(names):
    """The `where` that `fill_missing` was given (2026-12-27), as the engine reads it. The engine answers with
    the step that asks the question of each column. `None` where each of them is a name."""
    for each in names:
        if isinstance(each, _Where):
            return f"where {each.condition}" + ("" if each.value is None else f" as {each.value}")
    return None


def drop_missing(*names):
    """Drop rows with missing values. With no columns named, every column.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> patchy = pd.DataFrame({"product": ["Widget", "Gadget"],
    ...                        "revenue": [100.0, None]})
    >>> collect(patchy >> drop_missing(col.revenue))
      product  revenue
    0  Widget    100.0
    """
    if not names:
        return _Verb("drop_missing", lambda: "drop_missing")
    whole = _whole_list(names, "drop_missing", by_name=True)
    if whole is not None:
        return _Verb("drop_missing", lambda: f"drop_missing {whole}")
    listed = ", ".join(name_of(n, "drop_missing") for n in names)
    return _Verb("drop_missing", lambda: f"drop_missing [{listed}]")


def fill_missing(*columns, **values):
    """Replace missing values: ``fill_missing(price = 0)``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> patchy = pd.DataFrame({"product": ["Widget", "Gadget"],
    ...                        "revenue": [100.0, None]})
    >>> collect(patchy >> fill_missing(revenue=0))
      product  revenue
    0  Widget    100.0
    1  Gadget      0.0
    """
    # **pandas' `fillna(method="ffill")` and polars' `fill_null(strategy="forward")`** (2026-12-27) carry a
    # value down or up, and go on as the call they stand for, as R's `fill(price, .direction = "down")` does.
    way = values.get("method", values.get("strategy"))
    way = {"pad": "down", "forward": "down", "ffill": "down",
           "backfill": "up", "backward": "up", "bfill": "up"}.get(way if isinstance(way, str) else None)
    if way is not None and len(values) == 1:
        named = [each if isinstance(each, str) else getattr(each, "_column", None) for each in columns]
        if columns and all(named):
            carried = ", ".join(f'[{piece(each)}] as fill([{piece(each)}], direction = "{way}")' for each in named)
            return _Verb("fill_missing", lambda: f"fill_missing {carried}")
        turn = ", desc = True" if way == "up" else ""
        raise GodError(
            "`fill_missing` fills each hole from its own row. To carry a value over the holes, name the column, and `latest` "
            f"does it in `add`, after a `sort`: `>> sort(col.when{turn}) >> add(price = latest(col.price))`"
        )
    # **A column given without its value** (2026-12-05), `fill_missing(col.revenue)`,
    # was Python's own `TypeError`, "takes 0 positional arguments". It is told
    # the shape, with the reader's column, as R's `fill_missing(revenue)` is. The engine says it
    # since 2026-12-27, with the value beside the column where one was given, `fill_missing(col.price, 0)`,
    # and with the `add` that fills every column for pandas' `fillna(0)`.
    if columns:
        given = columns[0]
        # pandas' `fillna({"price": 0})`.
        if isinstance(given, dict) and given:
            from .habits import _pairs

            raise GodError("`fill_missing` takes each column's name in front of the value to put in its holes, and not a "
                           f"dictionary: {_pairs(given, 'fill_missing')}")
        asked = _asked_among(columns)
        if asked is not None:
            beside = f", {_value(columns[1])}" if len(columns) == 2 and columns[0].value is None and not isinstance(columns[1], _Marker) else ""
            return _Verb("fill_missing", lambda: f"fill_missing {asked}{beside}")
        each_one = [one for each in columns for one in (each if isinstance(each, (list, tuple)) else [each])]
        given = ", ".join(_bare(one._text) if isinstance(one, Expr) else _value(one) for one in each_one)
        named = f", {_assignments(values, 'fill_missing')}" if values else ""
        return _Verb("fill_missing", lambda: f"fill_missing {given}{named}")
    written = _assignments(values, "fill_missing")
    return _Verb("fill_missing", lambda: f"fill_missing {written}")


# -- the markers -------------------------------------------------------------


# **The text form marks a column, `sort [region], [revenue] descending`, and
# Python says it once beside them**, `sort(col.region, col.revenue,
# desc=col.revenue)` (2026-12-22). It was a function around the column until
# then, and `descending(col.revenue)` reads as something that works out a value.
# One column needs no name, so there it is `desc=True`.


def _ordered(columns: list, down: list, verb: str = "sort", missing: str = "last") -> str:
    """`sort` or `rank` over these columns, as a reader writes it. `down` says
    which of them run largest first."""
    turned = [c for c, d in zip(columns, down) if d]
    parts = list(columns)
    if turned:
        named = "True" if len(columns) == 1 else turned[0] if len(turned) == 1 else f"[{', '.join(turned)}]"
        parts.append(f"desc={named}")
    if missing == "first":
        parts.append('missing="first"')
    return f"{verb}({', '.join(parts)})"


def _no_minus(keys, verb: str, missing: str = "last") -> None:
    """**A minus sign in front of a column**, pandas' and data.table's way round
    (2026-12-05), was told it is a computed value to make a column first, which
    sorts the right way only for numbers."""
    columns, down = [], []
    for key in keys:
        minus = None
        if isinstance(key, Expr) and key._column is None:
            minus = re.fullmatch(r"-\[([^\[\]]*)\]", key._text)
        named = minus.group(1) if minus else key._column if isinstance(key, Expr) else key if isinstance(key, str) else None
        columns.append("..." if named is None else _spelled_name(named))
        down.append(minus is not None)
    if any(down):
        raise GodError(
            f"`{verb}` names a column, and a minus sign in front of it does not turn the order "
            f"round. Largest first is `desc`: {_ordered(columns, down, verb, missing)}"
        )


def _turned(desc, names: list, verb: str) -> list:
    """Which of the columns run largest first, from what `desc` was given: one
    True or False for each. `names` are the columns as a bracket holds them."""
    shown = [_spelled_name(n) for n in names]
    last = len(names) - 1
    if isinstance(desc, bool):
        if desc and last:
            raise GodError(
                f"`desc=True` does not say which of the {len(names)} columns runs largest first. Name it, "
                f"as in {_ordered(shown, [i == last for i in range(len(names))])}, or name several in a list"
            )
        return [desc] * len(names)

    parts = list(desc) if isinstance(desc, (list, tuple)) else [desc]
    written = _in_python(desc._text) if isinstance(desc, Expr) and desc._column is None else ""
    takes = (f"`{verb}(desc=)` takes True, or the names of the columns that run largest first, "
             f"and this is {f'`{written}`' if written else handed(desc)}")
    if not all(isinstance(p, str) or (isinstance(p, Expr) and p._column is not None) for p in parts):
        # polars' and pandas' list of flags, one for each column.
        flags = len(parts) == len(names) and all(isinstance(p, bool) for p in parts) and any(parts)
        raise GodError(takes + (f": {_ordered(shown, parts, verb)}" if flags else ""))

    turned = [name_of(p, "desc") for p in parts]
    for given, name in zip(parts, turned):
        if name in names:
            continue
        other = _spelled_name(name)
        if verb == "rank":
            raise GodError(f"`rank` goes by `{shown[0]}`, and its `desc` names `{other}`. "
                           f"Write it as {_ordered(shown, [True], verb)}")
        near = difflib.get_close_matches(name, names, n=1, cutoff=0.7)
        # `desc="yes"` is a flag written as text, more likely than a column.
        if isinstance(given, str) and not near:
            raise GodError(takes)
        raise GodError(
            f"`desc` says which of the columns in `sort` runs largest first, and `{other}` is not one of them. "
            + (f"Did you mean `{_spelled_name(near[0])}`?" if near else
               f"Put it in the order too: {_ordered(shown + [other], [False] * len(names) + [True])}")
        )
    return [name in turned for name in names]


def descending(column=None):
    """The text form's word for largest first, which Python says as `desc`.

    `sales then sort [revenue] descending` is `sales >> sort(col.revenue,
    desc=True)`, and `rank` takes the same `desc`. Calling this says so and does
    nothing else.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue, desc=True) >> take(1))
      region  revenue
    0   West      150
    """
    named = column._column if isinstance(column, Expr) else column if isinstance(column, str) else None
    shown = "col.revenue" if named is None else _spelled_name(named)
    raise GodError(
        "`descending` is the word of the text form. Largest first is `desc` here: "
        f"sort({shown}, desc=True), or rank({shown}, desc=True)"
    )


# **Each of the three is an instance of a class of its own**, so that
# `help(name)` opens a page about `name`. As plain `Expr`s, all three opened the
# page for every piece of a sentence, whose examples showed none of them. The
# classes add nothing else: every operator still builds an ordinary `Expr`.


class _Value(Expr):
    """`value`: the column being worked on, inside `where(...)`.

    `add(where(starts_with(name, "q"), value * 10))` makes each matched column ten
    times what it was. `name` and `value` are the pair the reshaping verbs
    already use for what a column is called and what it holds, so neither is
    new to the vocabulary.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> survey = pd.DataFrame({"who": ["ana", "ben"], "q1": [4, 1], "q2": [1, 2]})
    >>> collect(survey >> add(where(starts_with(name, "q"), value * 10)))
       who  q1  q2
    0  ana  40  10
    1  ben  10  20
    """

    __slots__ = ()


class _Kind(Expr):
    """`kind`: what the column being considered holds, inside `where(...)`.

    One of ``"text"``, ``"number"``, ``"truth"`` or ``"date"``, written as text
    the way `unmatched` is. This is dplyr's `where(is.numeric)` and pandas'
    `select_dtypes`, and it joins with a name test: ``(kind == "number") &
    starts_with(name, "q")``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> survey = pd.DataFrame({"who": ["ana", "ben"], "q1": [4, 1], "q2": [1, 2]})
    >>> collect(survey >> pick(where(kind == "number")))
       q1  q2
    0   4   1
    1   1   2
    """

    __slots__ = ()


class _Name(Expr):
    """`name`: the name of the column being considered, inside `where(...)`.

    The one place a column's own name is a value. Writing it means `starts_with`
    never quietly changes what it is testing: `starts_with(col.region, "W")` asks
    about what is in the column and `starts_with(name, "q")` asks about what the
    column is called.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> survey = pd.DataFrame({"who": ["ana", "ben"], "q1": [4, 1], "q2": [1, 2]})
    >>> collect(survey >> pick(where(starts_with(name, "q"))))
       q1  q2
    0   4   1
    1   1   2
    """

    __slots__ = ()


value = _Value("value")
kind = _Kind("kind")
name = _Name("name")


class _Where(_Marker):
    __slots__ = ("condition", "value", "name")

    def __init__(self, condition, value=None, name=None):
        self.condition = condition
        self.value = value
        self.name = name

    def __repr__(self) -> str:
        given = [self.condition] + ([] if self.value is None else [self.value])
        parts = [_in_python(part._text) or (part._text if part._text.isidentifier() else "...") for part in given]
        if self.name is not None:
            parts.append(f'name="{self.name}"')
        return f"where({', '.join(parts)})"

    def _in_a_value(self) -> str:
        """The choice as the engine reads it where a value belongs, `where(kind == "number") * 2` (2026-12-27). The engine
        answers with the reader's own step put right."""
        return f"(where {self.condition}{'' if self.value is None else f' as {self.value}'})"

    def __iter__(self):
        """What Python's own `any`, `all`, `sum`, `max` and `min` ask of it."""
        from .line import called_by_python

        called = called_by_python()
        ours = {"any": "where_any", "all": "where_every", "sum": "total", "max": "largest", "min": "smallest"}
        python = called[0] if called is not None else None
        if python in ("sum", "max", "min"):
            raise GodError(f"`{python}` is Python's own and goes through values one by one, where `where` chooses columns. "
                           f"The grammar's word reads them across each row: `{ours[python]}({self!r})`")
        asked, test = _in_python(self.condition._text) or 'starts_with(name, "q")', "value > 3"
        if self.value is not None:
            test = _in_python(_bare(self.value._text)) or test
        lead = f"`{python}` is Python's own, and wants one yes or no." if python in ours else "A `where` chooses columns, and has no values to go through."
        raise GodError(f"{lead} A question about several columns of a row is `where_any`, or `where_every` where each of them has "
                       f"to answer yes: `{ours.get(python, 'where_any')}({asked}, {test})`")

    def __invert__(self):
        # polars' `~cs.starts_with("q")` (2026-12-27), which Python answered with its own `TypeError`.
        asked = _in_python((~self.condition)._text) or '~starts_with(name, "q")'
        raise GodError(f"`~` turns a question round, and goes in front of the question: where({asked})")


def _chosen_another_way(condition):
    """What chooses columns in a way of the reader's own, as the engine reads it (2026-12-27): a list of them, `all_but(...)`,
    or one more `where`. Anything else as it is."""
    if isinstance(condition, _Marker):
        return Expr(condition._in_a_value())
    columns = _several_columns(condition)
    return condition if columns is None else Expr(columns)


def _signs_of_a_choice() -> None:
    """`where(...) * 2` and `where(...) > 3`, which Python answered with its own `TypeError` (2026-12-27)."""
    def sign(name):
        def asked(self, other):
            return getattr(Expr(self._in_a_value()), name)(other)

        asked.__name__ = name
        return asked

    for each in ("add", "radd", "sub", "rsub", "mul", "rmul", "truediv", "rtruediv", "floordiv", "mod", "pow",
                 "eq", "ne", "lt", "le", "gt", "ge", "and", "or"):
        setattr(_Marker, f"__{each}__", sign(f"__{each}__"))
    _Marker.__hash__ = object.__hash__


_signs_of_a_choice()


class _Looked(Expr):
    """dplyr's and polars' `starts_with("q")`, which looks in the columns' names (2026-12-27). Where a value belongs it goes on
    to the engine as it was written, and in a list of columns as the question that it is."""

    __slots__ = ("asked",)

    def __init__(self, word: str, text: str):
        super().__init__(f"{word}({_value(text)})")
        self.asked = f"(name {word.replace('_', ' ')} {_value(text)})"


def _several_columns(value) -> "str | None":
    """`[q1, q2]` for a list of columns, or of names in quotes, and None for anything else."""
    listed = _in_a_list(value)
    if not listed or not all(isinstance(each, str) or isinstance(each, Expr) and each._column is not None for each in listed):
        return None
    return f"[{', '.join(name_of(each, 'where') for each in listed)}]"


def _made_of_each(function) -> "Expr | None":
    """What `lambda x: x.mean()` makes of `value`, and None where it makes nothing of god's."""
    try:
        made = function(value)
    except Exception:  # noqa: BLE001 - only an example is lost
        return None
    return made if isinstance(made, Expr) else None


def _only_chooses(rule, verb: str) -> None:
    """Refuse `pick(where(starts_with(name, "q"), value * 2))` (2026-12-27): the columns came out as they
    went in, and nothing said that the `value * 2` was passed over."""
    if rule.value is None and rule.name is None:
        return
    asked = _in_python(rule.condition._text) or 'starts_with(name, "q")'
    raise GodError(f"in `{verb}` a `where` only chooses the columns, so it takes the question alone: {verb}(where({asked})). "
                   "To make something of each of them, the verb is `add`")


def where_any(condition, test):
    """Keep the rows where **any** of the matched columns answers yes.

    dplyr spells this `when_any`, pandas and polars `.any(axis=1)`. The columns
    are chosen the same way `where` chooses them, and ``value`` stands for the
    column being asked about::

        survey >> keep(where_any(starts_with(name, "q"), value > 3))

    **The name is a compound rather than the grammar's own word**, and both
    bindings use the same one. The text form says `any`, which it can, because
    nothing there is evaluated; Python evaluates, and `any` is a builtin the
    vocabulary has avoided shadowing since `total` was chosen over `sum`. One
    spelling in R and Python is worth more than each matching the text form on
    its own.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> survey = pd.DataFrame({"who": ["ana", "ben"],
    ...                        "q1": [4, 1], "q2": [1, 2]})
    >>> collect(survey >> keep(where_any(starts_with(name, "q"), value > 3)))
       who  q1  q2
    0  ana   4   1
    """
    return _quantified(condition, test, "any")


def where_every(condition, test):
    """Keep the rows where **every** matched column answers yes.

    The other half of `where_any`, and the same shape::

        survey >> keep(where_every(starts_with(name, "q"), value > 3))

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> survey = pd.DataFrame({"who": ["ana", "ben"],
    ...                        "q1": [4, 1], "q2": [5, 2]})
    >>> collect(survey >> keep(where_every(starts_with(name, "q"), value > 3)))
       who  q1  q2
    0  ana   4   5
    """
    return _quantified(condition, test, "every")


def _quantified(condition, test, word):
    # A list of columns, or a `where` around the question, goes on to the engine (2026-12-27).
    condition = _chosen_another_way(condition)
    if not isinstance(condition, Expr):
        raise GodError(
            f"`where_{word}` takes a question about a column's name first, "
            'like starts_with(name, "q")'
        )
    if not isinstance(test, Expr):
        raise GodError(
            f"`where_{word}` takes the question to ask of each column second, "
            f'with `value` standing for it: where_{word}(starts_with(name, "q"), value > 3)'
        )
    return Expr(f"{word} {condition} as {test}")


def where(condition, value=None, name=None):
    """Columns chosen by the shape of their name.

    In `pick` it takes the question alone::

        survey >> pick(where(starts_with(name, "q")))

    In `add` and `summarize` it also takes what to make of each one, with
    ``value`` standing for the column being worked on::

        survey >> add(where(starts_with(name, "q"), value * 2))
        survey >> summarize(where(ends_with(name, "_score"), average(value)))

    The matched columns keep their names, because `add` already means make or
    replace. ``name`` gives each answer another, with ``{name}`` for the
    column's own::

        survey >> summarize(where(starts_with(name, "q"), average(value), name="{name}_average"))

    In `rename`, what to make of each one is its new name, made from ``name``::

        survey >> rename(where(starts_with(name, "q"), join_text("old_", name)))

    Joins with `&`, `|` and `~` like any other condition.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> survey = pd.DataFrame({"name": ["ana", "ben"],
    ...                        "q1_score": [4, 5], "q2_score": [2, 5]})
    >>> collect(survey >> pick(where(starts_with(name, "q"))))
       q1_score  q2_score
    0         4         2
    1         5         5

    >>> survey = pd.DataFrame({"name": ["ana", "ben"],
    ...                        "q1_score": [4, 5], "q2_score": [2, 5]})
    >>> collect(survey >> add(where(starts_with(name, "q"), value * 10)))
      name  q1_score  q2_score
    0  ana        40        20
    1  ben        50        50

    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> pick(where(kind == "number")))
       revenue
    0      100
    1      120
    2      150
    """
    condition = _chosen_another_way(condition)
    if not isinstance(condition, Expr):
        raise GodError(
            "`where` takes a question about a column's name, "
            'like starts_with(name, "q")'
        )
    # **A written value goes in as it does everywhere** (2026-12-27): `where(kind == "number", 0)` was
    # refused here and answered in R.
    if value is not None and not isinstance(value, Expr):
        # `where(kind == "number", average)`, the word with nothing behind it, and `np.mean` (2026-12-27).
        word = getattr(value, "__name__", "") if callable(value) and not isinstance(value, type) else ""
        if re.fullmatch(r"[A-Za-z]\w*", word):
            value = Expr(word)
        elif word == "<lambda>" and (made := _made_of_each(value)) is not None:
            value = Expr(f"function({_bare(made._text)})")
        elif callable(value) or isinstance(value, (list, tuple, set, dict, _Marker)):
            raise GodError(
                "`where` takes what to make of each column second, "
                "with `value` standing for it: where(starts_with(name, \"q\"), value * 2)"
            )
        else:
            value = Expr(_value(value))
    if name is not None and (not isinstance(name, str) or '"' in name):
        raise GodError(
            "`name` says what to call each answer, in quotes, with `{name}` for "
            'the column\'s own name: name="{name}_average"'
        )
    return _Where(condition, value, name)


def lower(column):
    """Text with its case folded down: `lower(col.region)`.

    Also folds a column's *name*, which is how a name test asks for either
    case: ``pick(where(starts_with(lower(name), "q")))`` matches `Q1_score` where
    ``starts_with(name, "q")`` does not.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"product": ["Widget", "Gadget", "Widget"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(quiet=lower(col.product)) >> pick(col.product, col.quiet))
      product   quiet
    0  Widget  widget
    1  Gadget  gadget
    2  Widget  widget
    """
    return Expr(f"lower({_column_or_word(column, 'lower')})")


def upper(column):
    """Text with its case folded up: `upper(col.region)`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"product": ["Widget", "Gadget", "Widget"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(shout=upper(col.product)) >> pick(col.product, col.shout))
      product   shout
    0  Widget  WIDGET
    1  Gadget  GADGET
    2  Widget  WIDGET
    """
    return Expr(f"upper({_column_or_word(column, 'upper')})")


def _written(value, where: str) -> str:
    """One argument, whether it is a column or an ordinary value, without the
    pair of parentheses an operator put around it (`_argument`)."""
    return _argument(value)


# -- converting ---------------------------------------------------------------
#
# **Every conversion begins `to_`, and nothing else does.** Conversion is always
# explicit here and never happens on your behalf, because a column that quietly
# changes what it holds is the defect this grammar is most against.


def to_number(column):
    """This, as a number: `to_number(col.age_text)`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> messy = pd.DataFrame({"raw": ["  ann marie  ", "  bob  "], "n": [7, 99]})
    >>> collect(messy >> add(size=to_number(to_text(col.n))) >> pick(col.size))
       size
    0   7.0
    1  99.0
    """
    return Expr(f"to_number({_written(column, 'to_number')})")


def round_below(column):
    """The whole number below: `round_below(col.score)`.

    Always toward the smaller number, so `round_below(-5.5)` is -6 rather than
    -5. A value that is already whole does not move.

    **It is `below` and not `down` on purpose.** Spreadsheets round "down"
    toward zero, which would make -5.5 into -5, so the plainer-looking word
    would have meant two things to two readers with nothing to warn either.

    For the nearest whole number rather than the one below, use
    ``round_to(col.x, 0)``, which takes a half away from zero.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(each=round_below(col.revenue / 7)) >> pick(col.each))
       each
    0    14
    1    17
    2    21
    """
    return Expr(f"round_below({_written(column, 'round_below')})")


def round_above(column):
    """The whole number above: `round_above(col.score)`.

    Always toward the larger number, so `round_above(-5.5)` is -5 and
    `round_above(5.1)` is 6. A value that is already whole does not move.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(pages=round_above(col.revenue / 7)) >> pick(col.pages))
       pages
    0     15
    1     18
    2     22
    """
    return Expr(f"round_above({_written(column, 'round_above')})")


def to_text(column):
    """This, as text: `to_text(col.id)`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(written=to_text(col.revenue)) >> pick(col.written))
      written
    0     100
    1     120
    2     150
    """
    return Expr(f"to_text({_written(column, 'to_text')})")


def to_date(column, order=None):
    """This, as a date: `to_date(col.ordered_on)`.

    A date written in text is read year first, ``2026-01-15``. Where the month
    or the day comes first, ``order`` says so: ``"month first"`` reads
    ``01/15/2026``, and ``"day first"`` reads ``15/01/2026``. The year has four
    digits, and ``/``, ``-`` or ``.`` stands between the parts. A time of day
    after the date is dropped, and ``to_datetime`` keeps it.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> diary = pd.DataFrame({"on_": ["2026-01-02", "2026-01-05"],
    ...                       "x": [10, 20]})
    >>> collect(diary >> add(day=to_date(col.on_)) >> pick(col.day))
             day
    0 2026-01-02
    1 2026-01-05

    >>> visits = pd.DataFrame({"seen": ["1/2/2026", "1/15/2026"]})
    >>> collect(visits >> add(day=to_date(col.seen, "month first")))
            seen        day
    0   1/2/2026 2026-01-02
    1  1/15/2026 2026-01-15
    """
    return Expr(f"to_date({_written(column, 'to_date')}{_order_said(order)})")


def to_datetime(column, order=None):
    """This, as a date and a time: `to_datetime(col.seen_at)`.

    It reads what ``to_date`` reads and keeps the time of day:
    ``2026-01-15 14:30``, with seconds or without, or ``2:30 PM``. A text with
    no time is read as midnight. ``order`` is ``"month first"`` or ``"day
    first"`` where the text is not year first.

    A ``Z`` or ``UTC`` after the time is read, and any other time zone is
    refused, since the answer carries none.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> visits = pd.DataFrame({"seen": ["1/2/2026 9:05", "1/15/2026 2:30 PM"]})
    >>> collect(visits >> add(at=to_datetime(col.seen, "month first")) >> add(h=hour(col.at)))
                    seen                  at   h
    0      1/2/2026 9:05 2026-01-02 09:05:00   9
    1  1/15/2026 2:30 PM 2026-01-15 14:30:00  14
    """
    return Expr(f"to_datetime({_written(column, 'to_datetime')}{_order_said(order)})")


def _order_said(order) -> str:
    return "" if order is None else f", {_argument(order)}"


# -- text ---------------------------------------------------------------------


def trim(column):
    """Text with the spaces, tabs and line ends taken off both ends: `trim(col.name)`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> messy = pd.DataFrame({"raw": ["  ann marie  ", "  bob  "], "n": [7, 99]})
    >>> collect(messy >> add(name=trim(col.raw)) >> pick(col.name))
            name
    0  ann marie
    1        bob
    """
    return Expr(f"trim({_written(column, 'trim')})")


def characters(column):
    """How many characters the text has: `characters(col.name)`.

    Not `length`, because R's `length` counts the elements of a vector, and a
    word that reads as one thing and does another is the one case masking cannot
    be made honest.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> messy = pd.DataFrame({"raw": ["  ann marie  ", "  bob  "], "n": [7, 99]})
    >>> collect(messy >> add(width=characters(trim(col.raw))) >> pick(col.width))
       width
    0      9
    1      3
    """
    return Expr(f"characters({_written(column, 'characters')})")


def replace_text(column, look_for, put_there):
    """Text with one thing swapped for another.

    ``replace_text(col.name, "-", " ")`` looks for the text itself rather than
    for a pattern, so nothing in it is special.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"product": ["Widget", "Gadget", "Widget"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(kind=replace_text(col.product, "Widget", "Sprocket")) >> pick(col.kind))
           kind
    0  Sprocket
    1    Gadget
    2  Sprocket
    """
    return Expr(
        "replace_text({}, {}, {})".format(
            _written(column, "replace_text"),
            _written(look_for, "replace_text"),
            _written(put_there, "replace_text"),
        )
    )


def split_text(column, cut_on, piece):
    """One piece of text cut apart: ``split_text(col.name, " ", 1)``.

    The pieces are counted from 1, and it says which one because every value in
    the grammar is one value. There is no list here to hand back.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> messy = pd.DataFrame({"raw": ["  ann marie  ", "  bob  "], "n": [7, 99]})
    >>> collect(messy >> add(first=split_text(trim(col.raw), " ", 1)) >> pick(col.first))
      first
    0   ann
    1   bob
    """
    return Expr(
        "split_text({}, {}, {})".format(
            _written(column, "split_text"),
            _written(cut_on, "split_text"),
            _written(piece, "split_text"),
        )
    )


def join_rows(column, separator):
    """A group's values run together into one text: ``join_rows(col.product, ", ")``.

    This is the aggregate beside ``join_text``'s scalar, and the names say which
    way each one goes: ``join_text`` reaches across the columns of one row, and
    this reaches down the rows of a group. It belongs in ``summarize``.

    **A missing value is skipped**, which is the opposite of ``join_text``'s
    rule and is what every other aggregate does — ``total`` does not answer
    missing because one row is empty.

    With no ``sort``, the values come in their own order, the order ``sort``
    would put them in, so the answer is the same every time. After a ``sort``,
    they come in the order the sort gave the rows.

    The separator is written out rather than read from a column: the rows are
    being collapsed into one answer, so a separator that varied by row would
    have no row left to come from.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "product": ["Widget", "Gadget", "Gizmo"]})
    >>> collect(sales >> summarize(all=join_rows(col.product, ", "), by=col.region))
      region             all
    0   East          Gadget
    1   West  Gizmo, Widget
    """
    if not isinstance(separator, str):
        raise GodError(
            "`join_rows` puts the same text between every pair, so its "
            'separator is written out: join_rows(col.product, ", ")'
        )
    return Expr(
        "join_rows({}, {})".format(
            _written(column, "join_rows"), _written(separator, "join_rows")
        )
    )


def join_text(*parts):
    """Text values joined into one: ``join_text(col.first, " ", col.last)``.

    This is ``split_text`` read the other way. A separator is written where it
    goes, as a value, rather than being a setting somewhere else, so the call
    says aloud what comes out.

    **Missing anywhere makes the answer missing**, which is the rule arithmetic
    already follows. To fill a hole instead of losing the row, say what to fill
    it with: ``join_text(col.first, " ", first_present(col.last, ""))``.

    Numbers are refused rather than converted, because how a number should look
    is a decision: use ``to_text`` and make it.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(label=join_text(col.region, " ", to_text(col.revenue))) >> pick(col.label))
          label
    0  West 100
    1  East 120
    2  West 150
    """
    if len(parts) < 2:
        raise GodError(
            "`join_text` joins at least two things: join_text(col.first, col.last)"
        )
    written = ", ".join(_written(p, "join_text") for p in parts)
    return Expr(f"join_text({written})")


def between(column, low, high):
    """Whether this sits between two ends, counting both: ``between(col.n, 1, 10)``.

    Inclusive at each end, the way SQL's `BETWEEN` and dplyr's `between` both
    are, so nobody arriving from either has to check.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> keep(between(col.revenue, 110, 140)))
      region  revenue
    0   East      120
    """
    return Expr(
        "between({}, {}, {})".format(
            _written(column, "between"),
            _written(low, "between"),
            _written(high, "between"),
        )
    )


# -- the five questions ------------------------------------------------------
#
# **Written as `between` is, with the column first, in Python and in R alike**
# (2026-12-22): `contains(col.product, "dge")` here and `contains(product,
# "dge")` there. They were methods until then, `col.product.contains("dge")`,
# beside R's own `grepl("dge", product, fixed = TRUE)`, so one question had a
# shape for each language. The text form puts the word between the two things
# it compares, `[product] contains "dge"`, which neither host can.


def _subject(column) -> str:
    """What a question asks about, as the grammar writes it: a value, or one of
    `name` and `kind`, whose text is the bare word already."""
    return column._text if isinstance(column, Expr) else _value(column)


def starts_with(column, text):
    """Whether a text begins with another: ``starts_with(col.product, "W")``.

    Inside ``where(...)`` it asks about a column's name: ``starts_with(name, "q")``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"product": ["Widget", "Gadget"], "revenue": [100, 120]})
    >>> collect(sales >> keep(starts_with(col.product, "W")))
      product  revenue
    0  Widget      100
    """
    return Expr(f"({_subject(column)} starts with {_value(text)})")


def ends_with(column, text):
    """Whether a text finishes with another: ``ends_with(col.file, ".csv")``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> files = pd.DataFrame({"file": ["sales.csv", "notes.txt"]})
    >>> collect(files >> keep(ends_with(col.file, ".csv")))
            file
    0  sales.csv
    """
    return Expr(f"({_subject(column)} ends with {_value(text)})")


def contains(column, text):
    """Whether a text holds another anywhere in it: ``contains(col.note, "urgent")``.

    The text is read as itself, never as a pattern.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"product": ["Widget", "Gizmo"], "revenue": [100, 120]})
    >>> collect(sales >> keep(contains(col.product, "dge")))
      product  revenue
    0  Widget      100
    """
    return Expr(f"({_subject(column)} contains {_value(text)})")


def is_in(column, *values):
    """Whether a value is one of several: ``is_in(col.region, "West", "East")``.

    A list, a tuple or a set held in a variable works too: ``is_in(col.region,
    wanted)``. ``~is_in(...)`` keeps the rest, but for the rows with a missing
    value, which is neither in the set nor out of it. To keep those too:
    ``keep(~is_in(col.region, "West") | is_missing(col.region))``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "North"], "revenue": [100, 120, 150]})
    >>> collect(sales >> keep(is_in(col.region, "West", "East")))
      region  revenue
    0   West      100
    1   East      120
    """
    subject = _subject(column)
    listed = []
    for value in values:
        # **A whole table is that table's word, `matching`** (2026-12-09).
        # Python reads a table as the names of its columns, so asking whether
        # a region is in `stocked` asked whether it was the word "region", kept
        # no row, and said nothing. `isin` against a table is pandas' semi
        # join, and the grammar's is `matching`.
        #
        # **The key is spelled as `col` spells it, and a pipeline is collected
        # first** (found by a review): `col.class` is not Python, and
        # `matching` takes a table, which a pipeline is not until it runs.
        if _is_frame(value) or is_lazy_frame(value) or isinstance(value, Pipeline):
            # A key that is worked out has to be a column first, in both tables.
            named = isinstance(column, Expr) and column._column is not None
            key, dots = column._spelled("the key column") if named else ("...", ", with the key column where the dots are")
            from .connection import _Connected

            other, what = (("collect(other)", "a pipeline")
                           if isinstance(value, Pipeline) and not isinstance(value, _Connected)
                           else ("other", "a whole table"))
            raise GodError(
                f"god cannot read {what} as a set of values. To keep the rows that have a "
                "partner in another table, write "
                f"`keep(matching({other}, by={key}))`, and `keep(~matching(...))` for the rows that have none{dots}"
            )
        # **A set is sorted before it is written, and it has to be** (`_each`).
        # Python randomizes string hashing per process, so the same set gives a
        # different order on every run, and one pipeline would write different
        # text each time. A list keeps its order, which a person chose.
        listed.extend(_each(value))
    if not listed:
        raise GodError('`is_in` needs at least one value to look for: is_in(col.region, "West", "East")')
    held = ", ".join(_value(v) for v in listed)
    return Expr(f"({subject} is in {{{held}}})", negation=f"({subject} is not in {{{held}}})")


def is_missing(column):
    """Whether a value is missing: ``is_missing(col.cost)``, and
    ``~is_missing(col.cost)`` for the rows that have one.

    ``col.cost is None`` is refused with this word, since Python answers ``is``
    itself, once for the whole column.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"product": ["Widget", "Gadget"], "cost": [60, None]})
    >>> collect(sales >> keep(is_missing(col.cost)))
      product  cost
    0  Gadget   NaN
    """
    subject = _subject(column)
    return Expr(f"({subject} is missing)", negation=f"({subject} is not missing)")


def _column_or_word(column, verb: str) -> str:
    """A value, or a grammar word left bare.

    `name` and `kind` are the two things that are not columns and can still have
    their case folded, which is what lets a name test ask for either case.

    **Anything else is an ordinary value, including a nested call.**
    `upper(trim(col.raw))` is a sentence the grammar reads and R writes, and this
    refused it: it demanded a bare column and reported `trim([raw])` as not being
    a column name. Two spellings of one grammar disagreeing is the one thing the
    bindings may not do.
    """
    if isinstance(column, Expr) and str(column) in ("name", "kind"):
        return str(column)
    if isinstance(column, Expr) and column._column is None:
        return _bare(column._text)
    if isinstance(column, Expr):
        return f"[{name_of(column, verb)}]"
    # **Data and lists are told what the function takes**, as they were before
    # plain values became values: sent on as values, a whole table was printed
    # into the message and the fix was named nowhere (round 13).
    if data_named(column) is not None:
        return f"[{name_of(column, verb)}]"
    if isinstance(column, (list, tuple, set)):
        columns = _several_columns(column) if len(column) > 1 else None
        if columns is not None:
            return columns
        raise GodError(f"`{verb}` takes one value, and this is a list. A column is written `col.name`")
    # **A plain value is a value, as it is in R and in every other function
    # here**: `upper("x")` was read as a column called `x` in Python and as the
    # text "x" in R, so the one sentence was refused in one language and
    # answered `X` in the other.
    return _value(column)


def first_present(*columns):
    """The first of these that has a value, reading left to right.

    `add(contact = first_present(col.mobile, col.landline, col.email))` takes the
    mobile where there is one, otherwise the landline, otherwise the email. The
    last may be a value rather than a column, which is how a hole is filled
    inside a sentence: `first_present(col.mobile, "none")`.

    The order matters: these are places to look, in priority order, not a set.
    And the only thing it skips is a missing value, so a `0`, an empty text and a
    `no` are all present and come back. If every column is missing for a row, the
    answer is missing for that row.

    SQL and dplyr both call this `coalesce`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> patchy = pd.DataFrame({"product": ["Widget", "Gadget"],
    ...                        "revenue": [100.0, None],
    ...                        "listed": [90.0, 60.0]})
    >>> collect(patchy >> add(price=first_present(col.revenue, col.listed)))
      product  revenue  listed  price
    0  Widget    100.0    90.0  100.0
    1  Gadget      NaN    60.0   60.0
    """
    if len(columns) < 2:
        raise GodError(
            "`first_present` looks in at least two columns: "
            "first_present(col.mobile, col.landline)"
        )
    # **Each is a value, not only a column**, which is what the grammar's word
    # takes and what R's half has always built: the last place to look is often
    # what a hole is filled with, `first_present(col.last, "")`. Reading every
    # argument as a column name made that `[]`, and `"none"` the column `[none]`.
    written = ", ".join(_written(c, "first_present") for c in columns)
    return Expr(f"first_present({written})")


# `otherwise` must be tellable apart from `otherwise=None`, because None is how
# Python writes `missing` and `otherwise=None` is a real sentence. Left out
# entirely, the clause is left out of the text and the engine says what is owed.
#
# **It shows as what it means.** A bare `object()` printed in `help(look_up)` as
# `otherwise=<object object at 0x1008a8bd0>`, an address that tells a reader
# nothing and changes every session.
class _Unsaid:
    __slots__ = ()

    def __repr__(self) -> str:
        return "<required>"


_UNSAID = _Unsaid()


def when(*pairs, otherwise=_UNSAID):
    """The first question that is true, and the answer beside it.

    ``add(band = when(col.score >= 90, "A", col.score >= 70, "B", otherwise = "C"))``

    The arguments come in pairs, a question and then what it gives, and the
    order is the meaning: the first one that is true wins. That is the same
    reading `first_present` asks for, a list in priority order rather than a set.

    The `otherwise` says what a row gets that matched nothing, and it is required,
    as it is in `look_up`. ``otherwise = None`` leaves those rows missing.

    **It is not spelled with Python's own conditional.** ``"A" if col.score >= 90 else "B"``
    asks the question once, for one yes or no, and a column has an answer on every row. god
    refuses it and shows the same choice with ``when``.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(size=when(col.revenue > 120, "big", otherwise="small")))
      region  revenue   size
    0   West      100  small
    1   East      120  small
    2   West      150    big
    """
    if not pairs:
        raise GodError(
            "`when` needs at least one question and the answer that goes with "
            'it: when(col.score >= 90, "A", otherwise = "C")'
        )
    written = []
    # A truth Python's `is` made of a column, as a question or an answer, is
    # refused (round 20's finding 7), and so is what its `and` or `or` handed
    # on (round 22's finding 2); one written out is a sentence.
    for truth in (*pairs, *(() if otherwise is _UNSAID else (otherwise,))):
        _refuse_python_is(truth, "when")
    for i in range(0, len(pairs) - 1, 2):
        test, value = pairs[i], pairs[i + 1]
        # **A truth written out is a question too** (round 16), `yes` or `no`,
        # as the grammar and R's `when(FALSE, ...)` read it: refused here, the
        # one sentence answered in R and the text form and not in Python.
        if isinstance(test, bool):
            test = Expr(_value(test))
        if not isinstance(test, Expr):
            # **What it was handed, named, not printed** (round 15): a table
            # here was written back whole, its rows before the fix.
            raise GodError(
                f"`when` asks a question first and gives an answer second, and "
                f"{handed(test)} is not a question. Compare something: "
                "when(col.score >= 90, \"A\", otherwise = \"C\")"
            )
        written.append(_bare(test._text))
        written.append(_argument(value))
    # A question with no answer behind it, and a `when` with no `otherwise`, are told by the engine, in the reader's own words.
    if len(pairs) % 2 != 0:
        written.append(_argument(pairs[-1]))
    if otherwise is not _UNSAID:
        written.append(f"otherwise {_argument(otherwise)}")
    return Expr("when({})".format(", ".join(written)))


def look_up(subject, *pairs, otherwise=_UNSAID):
    """A lookup table: written values become written values, pairs side by side.

    ``look_up(col.code, "W", "West", "E", "East", otherwise=col.code)``

    The `otherwise` says where a value with no pair goes, and it is required:
    the column itself keeps them, ``None`` drops them to missing, and a written
    value is a default. The neighbours split into two functions over exactly
    this — dplyr's ``replace_values`` and ``recode_values``, polars' ``replace``
    and ``replace_strict`` — and god writes the difference instead of naming it
    twice.

    A pair may send a value missing, which is how "this value means absent" is
    written: ``look_up(col.x, "", None, otherwise=col.x)``.

    For a computed test or a computed answer, `when` is the word.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> codes = pd.DataFrame({"code": ["W", "E", "X"]})
    >>> collect(codes >> add(region=look_up(col.code, "W", "West", "E", "East",
    ...                                     otherwise=col.code)))
      code region
    0    W   West
    1    E   East
    2    X      X
    """
    written = [_written(subject, "look_up")]
    for part in pairs:
        written.append(_argument(part))
    if otherwise is not _UNSAID:
        written.append(f"otherwise {_argument(otherwise)}")
    return Expr("look_up({})".format(", ".join(written)))


# -- the parts of a date ------------------------------------------------------


def year(column):
    """The year of a date: `year(col.ordered_on)`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> diary = pd.DataFrame({"on_": ["2026-01-02", "2026-01-05"],
    ...                       "x": [10, 20]})
    >>> collect(diary >> add(y=year(to_date(col.on_))) >> pick(col.y))
          y
    0  2026
    1  2026
    """
    return Expr(f"year({_written(column, 'year')})")


def month(column):
    """The month of a date, 1 to 12.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> diary = pd.DataFrame({"on_": ["2026-01-02", "2026-01-05"],
    ...                       "x": [10, 20]})
    >>> collect(diary >> add(m=month(to_date(col.on_))) >> pick(col.m))
       m
    0  1
    1  1
    """
    return Expr(f"month({_written(column, 'month')})")


def day(column):
    """The day of the month, 1 to 31.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> diary = pd.DataFrame({"on_": ["2026-01-02", "2026-01-05"],
    ...                       "x": [10, 20]})
    >>> collect(diary >> add(d=day(to_date(col.on_))) >> pick(col.d))
       d
    0  2
    1  5
    """
    return Expr(f"day({_written(column, 'day')})")


def weekday(column):
    """Which day of the week, **counting Monday as 1**.

    The numbering is the grammar's rather than the engine's, and it has to be:
    asked plainly, DuckDB calls a Friday 5 and Spark calls it 4, and neither
    complains. Here it is 5 wherever you run it.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> diary = pd.DataFrame({"on_": ["2026-01-02", "2026-01-05"],
    ...                       "x": [10, 20]})
    >>> collect(diary >> add(w=weekday(to_date(col.on_))) >> pick(col.w))
       w
    0  5
    1  1
    """
    return Expr(f"weekday({_written(column, 'weekday')})")


def hour(column):
    """The hour of a time, 0 to 23.

    **It needs a column that carries a time.** The other four date words read
    parts of the calendar, which every date has, and an hour is not one of
    them. A plain date column is refused rather than answered with a column of
    noughts.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> stamps = pd.DataFrame({"at": pd.to_datetime(
    ...     ["2026-01-02 14:30:00", "2026-03-15 09:05:00"])})
    >>> collect(stamps >> add(h=hour(col.at)) >> pick(col.h))
        h
    0  14
    1   9

    Where the values are text, ``to_datetime`` reads the time out of it:

    >>> text = pd.DataFrame({"at": ["2026-01-02 14:30:00"]})
    >>> collect(text >> add(h=hour(to_datetime(col.at))) >> pick(col.h))
        h
    0  14
    """
    return Expr(f"hour({_written(column, 'hour')})")


# -- looking along the rows ---------------------------------------------------
#
# **All three have to be told the order**, the way `row_number` does: a total
# *so far* means nothing until a `sort` has said so far in what.


def remainder(column, divisor):
    """What is left over after dividing: `remainder(col.n, 3)`.

    The one arithmetic operator with no composition in the grammar. Integer
    division has one once this exists — ``(col.n - remainder(col.n, 3)) / 3`` —
    and a square is ``col.x * col.x``, so neither gets a word of its own.

    **The sign is the grammar's, not the engine's.** R, Python, pandas and
    polars all answer 1 for ``-7 % 2``; DuckDB and Spark both answer -1, and
    neither raises. god names the first — the answer takes the divisor's sign,
    which is what makes bucketing work — and gives each engine the spelling
    that produces it.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"n": [1, 2, 3, 4]})
    >>> collect(rows >> keep(remainder(col.n, 2) == 0))
       n
    0  2
    1  4
    """
    return Expr(f"remainder({_written(column, 'remainder')}, {_argument(divisor)})")


# -- the everyday arithmetic shelf (2026-11-14) --------------------------------


def round_to(column, places):
    """A number rounded to so many places: `round_to(col.price, 2)`.

    **A half goes away from zero**, so ``round_to(2.5, 0)`` is 3 and
    ``round_to(-2.5, 0)`` is -3. Python's own ``round`` takes a half to the
    even neighbour, and gives 2 there. A negative count of places rounds to
    tens, hundreds and on: ``round_to(col.n, -2)``.

    The half is found in the number times ten to the places, as a computer
    holds it. So 2.675 goes to 2.68 and 2.005 to 2.01, as they are written,
    where Python's own ``round`` gives 2.67 and 2.0. A few, such as 1.005,
    land a little below their half there and go down, to 1.00.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"n": [2.5, 14.285, 1234.0]})
    >>> collect(rows >> add(r=round_to(col.n, 0), h=round_to(col.n, -2)))
              n       r       h
    0     2.500     3.0     0.0
    1    14.285    14.0     0.0
    2  1234.000  1234.0  1200.0
    """
    return Expr(f"round_to({_written(column, 'round_to')}, {_argument(places)})")


def absolute(column):
    """A number without its sign: `absolute(col.change)`. ``abs(col.change)``
    writes the same.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"n": [-3, 4]})
    >>> collect(rows >> add(a=absolute(col.n)))
       n  a
    0 -3  3
    1  4  4
    """
    return Expr(f"absolute({_written(column, 'absolute')})")


def square_root(column):
    """The square root: `square_root(col.area)`. A negative number has none,
    and answers missing.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"n": [16.0, -4.0]})
    >>> collect(rows >> add(s=square_root(col.n)))
          n    s
    0  16.0  4.0
    1  -4.0  NaN
    """
    return Expr(f"square_root({_written(column, 'square_root')})")


def power(column, exponent):
    """A number to a power: `power(col.n, 2)`. ``col.n ** 2`` writes the same.

    A negative number to a power that is not whole has no answer among the
    numbers, and answers missing.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"n": [3.0, 4.0]})
    >>> collect(rows >> add(p=power(col.n, 2), r=power(col.n, 0.5)))
         n     p         r
    0  3.0   9.0  1.732051
    1  4.0  16.0  2.000000
    """
    return Expr(f"power({_written(column, 'power')}, {_argument(exponent)})")


def log(column, base=None):
    """The logarithm: `log(col.n)` is the natural one, `log(col.n, 10)` to a
    written base. Nought and a negative number have none, and answer missing.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"n": [100.0, 1000.0]})
    >>> collect(rows >> add(l=log(col.n, 10)))
            n    l
    0   100.0  2.0
    1  1000.0  3.0
    """
    if base is None:
        return Expr(f"log({_written(column, 'log')})")
    return Expr(f"log({_written(column, 'log')}, {_argument(base)})")


# -- dates, in whole days (2026-11-14) ------------------------------------------


def days_between(start, end):
    """Whole days from one date to another, end minus start:
    `days_between(col.ordered, col.shipped)`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"a": ["2026-01-01"], "b": ["2026-01-31"]})
    >>> collect(rows >> add(d=days_between(to_date(col.a), to_date(col.b))))
                a           b   d
    0  2026-01-01  2026-01-31  30
    """
    return Expr(f"days_between({_written(start, 'days_between')}, {_written(end, 'days_between')})")


def days_after(column, days):
    """The date so many whole days on: `days_after(col.ordered, 30)`. A
    negative count goes back.

    A written count is whole. A count read from a column is taken down to the
    whole day below, as R's and pandas' own date arithmetic do: 1.5 days on is
    one day on, and -1.5 is two days back.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"a": ["2026-01-01"]})
    >>> collect(rows >> add(d=days_after(to_date(col.a), 30)))
                a          d
    0  2026-01-01 2026-01-31
    """
    return Expr(f"days_after({_written(column, 'days_after')}, {_written(days, 'days_after')})")


# -- text by position (2026-11-14) ----------------------------------------------


def first_characters(column, count):
    """The first so many characters of text: `first_characters(col.code, 3)`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"code": ["AB-120"]})
    >>> collect(rows >> add(f=first_characters(col.code, 2)))
         code   f
    0  AB-120  AB
    """
    return Expr(f"first_characters({_written(column, 'first_characters')}, {_argument(count)})")


def last_characters(column, count):
    """The last so many characters of text: `last_characters(col.code, 3)`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"code": ["AB-120"]})
    >>> collect(rows >> add(l=last_characters(col.code, 3)))
         code    l
    0  AB-120  120
    """
    return Expr(f"last_characters({_written(column, 'last_characters')}, {_argument(count)})")


def characters_from(column, start, count=None):
    """Text from a position, counting from 1: `characters_from(col.code, 4)` to
    the end, or `characters_from(col.code, 4, 2)` for two characters.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"code": ["AB-120"]})
    >>> collect(rows >> add(m=characters_from(col.code, 4, 2)))
         code   m
    0  AB-120  12
    """
    if count is None:
        return Expr(f"characters_from({_written(column, 'characters_from')}, {_argument(start)})")
    return Expr(f"characters_from({_written(column, 'characters_from')}, {_argument(start)}, {_argument(count)})")


def digits_of(column):
    """The first number written in text: `digits_of(col.label)`. Commas are
    taken out first, as thousands separators, and a sign is not read, since
    the dash in a code such as ``AB-12`` is no minus. No digits answer missing.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> rows = pd.DataFrame({"label": ["Order 1,204", "$9.50", "none"]})
    >>> collect(rows >> add(n=digits_of(col.label)))
             label       n
    0  Order 1,204  1204.0
    1        $9.50     9.5
    2         none     NaN
    """
    return Expr(f"digits_of({_written(column, 'digits_of')})")


def latest(column):
    """The last value that was there, reading down: `latest(col.reading)`.

    Fills a hole with the most recent value above it, which tidyr spells
    ``fill``, pandas ``ffill`` and polars ``forward_fill``. Needs a `sort`
    before it, like every window, and `by` restarts it for each group.

    A row with nothing above it and nothing of its own stays missing. To put a
    value there instead, `fill_missing` after it.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> readings = pd.DataFrame({"at": [1, 2, 3, 4],
    ...                          "reading": [10.0, None, None, 40.0]})
    >>> collect(readings >> sort(col.at) >> add(reading=latest(col.reading)))
       at  reading
    0   1     10.0
    1   2     10.0
    2   3     10.0
    3   4     40.0
    """
    return Expr(f"latest({_written(column, 'latest')})")


def running_total(column):
    """The total so far, down the rows: `running_total(col.amount)`.

    Needs a `sort` before it, and `by` restarts it for each group.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue) >> add(so_far=running_total(col.revenue)))
      region  revenue  so_far
    0   West      100   100.0
    1   East      120   220.0
    2   West      150   370.0
    """
    return Expr(f"running_total({_written(column, 'running_total')})")


def previous(column, how_far=1):
    """This column's value in the row before: `previous(col.price)`.

    The first row of each group has nothing before it, so it is missing.
    Everywhere else this is called `lag`, which nobody can read aloud.

    `how_far` says how many rows back, and one is the default. A year-over-year
    comparison on monthly rows is `previous(col.revenue, 12)`. It is a plain
    whole number and cannot be computed per row.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue) >> add(before=previous(col.revenue)))
      region  revenue  before
    0   West      100    <NA>
    1   East      120     100
    2   West      150     120
    """
    return Expr(f"previous({_written(column, 'previous')}{_how_far(how_far)})")


def following(column, how_far=1):
    """This column's value in the row after: `following(col.price)`.

    The last row of each group has nothing after it, so it is missing.

    `how_far` says how many rows on, and one is the default. It is a plain whole
    number and cannot be computed per row.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue) >> add(after=following(col.revenue)))
      region  revenue  after
    0   West      100    120
    1   East      120    150
    2   West      150   <NA>
    """
    return Expr(f"following({_written(column, 'following')}{_how_far(how_far)})")


def rolling(value, rows):
    """An aggregate asked of the last few rows, answered for every row:
    `rolling(average(col.revenue), 7)` is the seven-row average, sliding.

    The aggregate goes inside — ``total``, ``average``, ``median``,
    ``smallest``, ``largest`` or ``standard_deviation`` — and ``rows`` says how
    many rows the window holds, the row itself included. Needs a ``sort``
    before it, like every window, and ``by`` restarts it for each group.

    **A window that is not yet full answers missing**, and so does a full
    window with a missing value inside it: six values are not the seven-row
    average. That is how pandas, polars and data.table answer it too, so the
    printed code and the query agree without a word.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> walk = pd.DataFrame({"d": [1, 2, 3], "x": [1, 2, 4]})
    >>> collect(walk >> sort(col.d) >> add(t=rolling(total(col.x), 2)))
       d  x    t
    0  1  1  NaN
    1  2  2  3.0
    2  3  4  6.0
    """
    return Expr(f"rolling({_written(value, 'rolling')}, {_argument(rows)})")


def _how_far(how_far):
    """How far `previous` or `following` looks, written only when it was asked for.

    **The default renders as nothing**, so the common sentence stays the short
    one it always was and the round trip hands back what the caller wrote.

    Everything about what a legal offset *is* — a whole number, at least one,
    never a column — is the engine's question and is answered there, once, for
    both languages (Law 7). This passes the value along and does not judge it.
    """
    # **Asked as a type first, and only then compared.** `how_far == 1` on a
    # column is a column expression, and asking whether that is true raised
    # the message about combining conditions with `&`, which says nothing
    # about `previous`. A column goes on to the engine, which says what this
    # argument has to be.
    if isinstance(how_far, int) and not isinstance(how_far, bool) and how_far == 1:
        return ""
    return f", {_argument(how_far)}"


def rank(column, *, desc=False):
    """A place, with ties sharing one and the next value skipping it.

    `add(place = rank(col.revenue, desc=True), by = col.region)` gives each row
    its place within its region, largest first. Ties share a place and the next
    value skips: 1, 2, 2, 4, the way a race is scored.

    `desc` turns the column round exactly as it does in `sort`, because a column
    in an ordering position is the same idea in both places.

    dplyr calls this `min_rank`, which names the implementation. This is the one
    a person means when they say rank.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> add(place=rank(col.revenue, desc=True)))
      region  revenue  place
    0   West      100      3
    1   East      120      2
    2   West      150      1
    """
    listed = _in_a_list(column)
    if listed is not None:
        one = ""
        if len(listed) == 1:
            named = _spelled_name(name_of(listed[0], "rank"))
            one = f", with no list around it: {_ordered([named], [desc is not False], 'rank')}"
        raise GodError(f"`rank` goes by one column{one or f', and this is a list of {len(listed)}'}")
    _no_minus([column], "rank")
    if _worked_out(column):
        # The engine makes a column of it first, and the way it runs goes with it.
        turned = desc is True or isinstance(desc, Expr) and desc._text == column._text
        return Expr(f"rank({_bare(column._text)}{' descending' if turned else ''})")
    name = name_of(column, "rank")
    down = " descending" if _turned(desc, [name], "rank")[0] else ""
    return Expr(f"rank([{name}]{down})")


def row_number():
    """Which row this is, in the order the rows are already in: 1, 2, 3, 4.

    It never ties, which is the difference from `rank`. It takes nothing, so it
    needs a `sort` before it to say what the order is, and is refused without
    one. To number by a column without sorting the table, `rank` says what it
    goes by.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue) >> add(n=row_number()))
      region  revenue  n
    0   West      100  1
    1   East      120  2
    2   West      150  3
    """
    return Expr("row_number()")


class _AllBut(_Marker):
    __slots__ = ("names", "given")

    def __init__(self, names, given=None):
        self.names = names
        # What it was handed, where a part of it is a list or a question. The verb around it says the rest.
        self.given = given

    def __repr__(self) -> str:
        return f"all_but({', '.join(_spelled_name(n) for n in self.names) or '...'})"

    def _in_a_value(self) -> str:
        return f"(all_but [{', '.join(self.names)}])" if self.names else super()._in_a_value()

    def __invert__(self):
        named = ", ".join(_spelled_name(n) for n in self.names)
        raise GodError(f"every column but these, turned round, is these: `{named}`" if named else
                       "`all_but` is every column but the ones in it, so what is left without it is their names")


def all_but(*columns):
    """Invert a `pick`: `pick(all_but(col.cost))`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> patchy = pd.DataFrame({"product": ["Widget", "Gadget"],
    ...                        "revenue": [100.0, None],
    ...                        "listed": [90.0, 60.0]})
    >>> collect(patchy >> pick(all_but(col.listed)))
      product  revenue
    0  Widget    100.0
    1  Gadget      NaN
    """
    if not columns:
        raise GodError("`all_but` needs at least one column")
    if any(_in_a_list(c) or isinstance(c, _Where) or _asks_of_columns(c) or _taken_away(c) is not None for c in columns):
        return _AllBut([], columns)
    return _AllBut([name_of(c, "all_but") for c in columns])


# -- the functions -----------------------------------------------------------
#
# **These are real functions in Python and are not in R**, and the difference is
# mechanism rather than disagreement. R captures an expression without evaluating
# it, so `total` there is a name in a syntax tree and no such function exists.
# Python evaluates as it goes, so the word has to be something that can be
# called. The vocabulary is identical; only what the host does with it differs.


def _function(name: str, *args) -> Expr:
    # `total(where(starts_with(name, "q")))` reads across each row (2026-12-22).
    if len(args) == 1 and isinstance(args[0], _Where):
        rule = args[0]
        if rule.name is not None:
            raise GodError(
                f"`{name}(where(...))` makes one answer for each row, so there is "
                "nothing for `name` to call. The answer is named where it is made: "
                f'add(score={name}(where(starts_with(name, "q"))))'
            )
        read = "" if rule.value is None else f" as {rule.value}"
        return Expr(f"{name}(where {rule.condition}{read})")
    written = ", ".join(_argument(a) for a in args)
    return Expr(f"{name}({written})")


def total(column):
    """Add up a column, over a group or the whole table.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> summarize(sold=total(col.revenue), by=col.region))
      region   sold
    0   East  120.0
    1   West  250.0
    """
    return _function("total", column)


def average(column):
    """The mean of a column.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> summarize(typical=average(col.revenue)))
          typical
    0  123.333333
    """
    return _function("average", column)


def median(column):
    """The middle value of a column.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> summarize(middle=median(col.revenue)))
       middle
    0   120.0
    """
    return _function("median", column)


def percentile(column, share):
    """The value that so many in a hundred fall at or below.

    ``percentile(col.wait, 90)`` is the wait nine in ten were at or under.
    ``share`` is a number from 0, the smallest value, to 100, the largest, and
    ``median`` is the fiftieth. Between two values it takes the point between
    them, as ``median`` does.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> visits = pd.DataFrame({"wait": [5, 10, 15, 20, 60]})
    >>> collect(visits >> summarize(typical=median(col.wait), slow=percentile(col.wait, 90)))
       typical  slow
    0     15.0  44.0
    """
    return Expr(f"percentile({_written(column, 'percentile')}, {_argument(share)})")


def smallest(column):
    """The lowest value in a column.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> summarize(low=smallest(col.revenue), by=col.region))
      region  low
    0   East  120
    1   West  100
    """
    return _function("smallest", column)


def largest(column):
    """The highest value in a column.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> summarize(high=largest(col.revenue), by=col.region))
      region  high
    0   East   120
    1   West   150
    """
    return _function("largest", column)


def standard_deviation(column):
    """How spread out the values are: `standard_deviation(col.revenue)`.

    The sample deviation, which is what the bare word means on every engine
    god writes — R's ``sd``, pandas' ``.std()``, polars' ``.std()``, DuckDB's
    and Spark's ``stddev`` all answer 1 for the values 1, 2, 3. numpy's
    ``.std()`` alone answers 0.816, the population deviation, and that quiet
    disagreement is the reason this is a word rather than a formula, though
    the formula can be written with ``square_root`` and ``power`` as well.

    One value has no spread to measure, so a group of one row answers missing.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> nums = pd.DataFrame({"g": ["a", "a", "a", "b", "b"],
    ...                      "x": [1.0, 2.0, 3.0, 5.0, 7.0]})
    >>> collect(nums >> summarize(spread=standard_deviation(col.x), by=col.g))
       g    spread
    0  a  1.000000
    1  b  1.414214
    """
    return _function("standard_deviation", column)


def first(column):
    """The value in the first row of a group.

    A group's rows have no order of their own, so this means the first row
    as the pipeline reached it. Put a ``sort`` before it to say which.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue) >> summarize(cheapest=first(col.revenue), by=col.region))
      region  cheapest
    0   East       120
    1   West       100
    """
    return _function("first", column)


def last(column):
    """The value in the last row of a group.

    Wants a ``sort`` before it for the same reason ``first`` does.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> sort(col.revenue) >> summarize(dearest=last(col.revenue), by=col.region))
      region  dearest
    0   East      120
    1   West      150
    """
    return _function("last", column)


def unique_count(column):
    """How many different values a column holds.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"product": ["Widget", "Gadget", "Widget"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> summarize(kinds=unique_count(col.product)))
       kinds
    0      2
    """
    return _function("unique_count", column)


def row_count():
    """How many rows. It asks about rows rather than about a column, so it takes
    no argument, and it is named for the value it returns.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> summarize(orders=row_count(), by=col.region))
      region  orders
    0   East       1
    1   West       2
    """
    return _function("row_count")


# -- building the sentence ---------------------------------------------------


def _assignments(values: dict, verb: str, by=None) -> str:
    if not values:
        raise GodError(f"`{verb}` needs at least one column")
    parts = []
    for name, value in values.items():
        _refuse_python_is(value, verb)
        if verb == "summarize" and not isinstance(value, Expr):
            # pandas' `agg(sold=("revenue", "sum"))` (2026-12-22), which was
            # told of a list of two.
            from .habits import _aggregate_of, aggregated, aggregated_all
            from .line import ask_again

            told = aggregated(values, by)
            if told is not None:
                raise GodError(told)
            # And `{"price": ["mean", "max"]}` with its name in front, `price=["mean", "max"]`.
            if isinstance(value, list) and value and all(isinstance(each, str) and _aggregate_of(each, "") for each in value):
                parts.append(aggregated_all({name: value}, verb))
                continue
            # `m=orders.price.mean()` hands over one number for the whole table.
            if isinstance(value, numbers.Number):
                ask_again()
        groups = _in_a_list(value) if name in ("group_by", "groupby", "partition_by", "over", "group", "groups") else None
        if groups and len(values) > 1:
            # `group=["vet", "kind"]` was told `is_in`, which asks another question (2026-12-28).
            names = [each if isinstance(each, str) else each._column if isinstance(each, Expr) else None for each in groups]
            if all(names):
                parts.append(f"[{piece(name)}] as [{', '.join(map(piece, names))}]")
                continue
        if groups and name not in ("group", "groups"):
            # pandas' and polars' word for the groups, which the engine tells `by`.
            parts.append(f"[{piece(name)}] as c({', '.join(_key(each, 'by') for each in groups)})")
            continue
        written = value._text if isinstance(value, Expr) else _value(value)
        parts.append(f"[{piece(name)}] as {written}")
    return ", ".join(parts)


def lengthen(*names, name=None, value=None):
    """Turn columns into rows. The table grows longer, which is what the name says.

    The columns are chosen the three ways `pick` chooses them::

        answers >> lengthen(col.q1, col.q2, col.q3)
        answers >> lengthen(all_but(col.id))
        answers >> lengthen(where(starts_with(name, "q")))

    Left unnamed, the two new columns are called `name` and `value`, which are
    the grammar's own words for them — so `lengthen(...) >> widen()` is the round
    trip written with nothing at all.

    Where the old names hold more than one thing, say what they look like::

        answers >> lengthen(all_but(col.id), name = "{question}_{year}", value = col.answer)

    and `{value}` for a piece says that piece picks which value column a row
    belongs to, which is what tidyr spells `.value`.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> answers = pd.DataFrame({"student": ["ann", "bob"],
    ...                         "q1": [1, 4], "q2": [2, 5]})
    >>> collect(answers >> lengthen(col.q1, col.q2))
      student name  value
    0     ann   q1      1
    1     ann   q2      2
    2     bob   q1      4
    3     bob   q2      5
    """
    if not names:
        raise GodError(
            "`lengthen` needs the columns that become rows: "
            "lengthen(col.q1, col.q2, col.q3). all_but(col.id) names the ones to "
            "leave instead"
        )

    selector = _whole_list(names, "lengthen")
    if selector is None and isinstance(names[0], _Where):
        selector = f"where {names[0].condition}"
    elif selector is None:
        inverted = isinstance(names[0], _AllBut)
        chosen = names[0].names if inverted else [name_of(n, "lengthen") for n in names]
        selector = f"{'all_but ' if inverted else ''}[{', '.join(chosen)}]"

    said = _naming(name, value, value_is_expression=False)
    written = f"lengthen {selector}" + (f" as {said}" if said else "")
    return _Verb("lengthen", lambda: written)


def widen(name=None, value=None, by=None, missing=None, giving=None):
    """Turn rows into columns. The inverse of `lengthen`, read the other way.

    `name` points at the column holding column names in both verbs; here it is
    being read rather than made, and the verb is what says so::

        answers >> widen(name = col.question, value = col.answer)

    A bare column in `value` means one row per cell, and the query stops and
    names the cell if two rows want one. An aggregation says what to do about
    that instead, which is what tidyr spends `values_fn` on::

        answers >> widen(name = col.question, value = average(col.answer))

    `giving` says which columns this makes. Without it the column names come
    from the data, which nothing can know before the query runs, so nothing may
    follow.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> marks = pd.DataFrame({"student": ["ann", "ann", "bob", "bob"],
    ...                       "question": ["q1", "q2", "q1", "q2"],
    ...                       "mark": [1, 2, 4, 5]})
    >>> collect(marks >> widen(name=col.question, value=col.mark, by=col.student, giving=[col.q1, col.q2]))
      student  q1  q2
    0     ann   1   2
    1     bob   4   5
    """
    said = _naming(name, value, value_is_expression=True)
    written = "widen" + (f" {said}" if said else "")
    written += _grouping(by)
    if missing is not None:
        filler = missing._text if isinstance(missing, Expr) else _value(missing)
        written += f" missing {filler}"
    if giving is not None:
        columns = giving if isinstance(giving, (list, tuple)) else [giving]
        if not columns:
            raise GodError(
                "`giving` needs the columns this makes: giving = [col.q1, col.q2]"
            )
        listed = ", ".join(name_of(c, "giving") for c in columns)
        written += f" giving [{listed}]"
    return _Verb("widen", lambda: written)


def _naming(name, value, *, value_is_expression: bool) -> str:
    """`name ...` and `value ...`, the pair both reshaping verbs take.

    One writer, because the two verbs take the same two words and differ only in
    which way they flow. A quoted string in `name` is the shape of the names
    rather than a column called that, which is the rule the text form has too:
    brackets are a column and quotes are a pattern.
    """
    said = []
    if name is not None:
        written = f'"{name}"' if isinstance(name, str) else f"[{name_of(name, 'name')}]"
        said.append(f"name {written}")
    if value is not None:
        if value_is_expression:
            written = value._text if isinstance(value, Expr) else _value(value)
        else:
            written = f"[{name_of(value, 'value')}]"
        said.append(f"value {written}")
    return ", ".join(said)


def _grouping(by) -> str:
    if by is None:
        return ""
    columns = by if isinstance(by, (list, tuple)) else [by]
    if not columns:
        return ""
    # A key that is worked out, `year(col.day)`, is the engine's to make a column of, with every other key beside it.
    if any(_worked_out(c) or _in_a_list(c) or isinstance(c, _AllBut) for c in columns):
        return f" by {', '.join(_key(c, 'by') for c in columns)}"
    names = ", ".join(name_of(c, "by") for c in columns)
    return f" by [{names}]"


# -- materializing -----------------------------------------------------------


def collect(pipeline: Pipeline):
    """Run a pipeline and return the frame.

    Nothing runs until the answer is wanted. Printing a pipeline runs it; this is
    the explicit form, for when you want the frame rather than the look of it.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> keep(col.region == "West"))
      region  revenue
    0   West      100
    1   West      150
    """
    if not isinstance(pipeline, Pipeline):
        # What it was handed, named (round 15), as R's twin says it.
        raise GodError(f"`collect` runs a god pipeline, and this is {handed(pipeline)}")
    # **`GodError` is the module's, not imported here** (round 14): imported
    # on this line too, it was a name local to `collect`, unbound when the
    # `raise` above met it, and the reader was shown `UnboundLocalError`.
    from .run import _query, _surface

    try:
        return _query(pipeline.written(), pipeline.tables, pipeline.source, language="python")
    except GodError as refusal:
        raise _surface(refusal) from None


# **Every verb refuses at its own door** (round 16), as `_door` says: a
# script shows the one frame of the verb the reader called, where seven
# showed the helpers they refused inside. Applied last, to each public
# function this module defines, so a verb added later needs no line of its
# own.
import types as _types

from .columns import _door

for _verb_name, _verb in list(globals().items()):
    if isinstance(_verb, _types.FunctionType) and _verb.__module__ == __name__ and not _verb_name.startswith("_"):
        globals()[_verb_name] = _door(_verb)
del _verb_name, _verb
