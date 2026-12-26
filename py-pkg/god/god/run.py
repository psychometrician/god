"""The Python launcher.

**This module carries bytes and decides nothing.** Validation, defaults, coercion
and every message belong to the grammar; a rule implemented here is a rule R
would get wrong, and then the two languages disagree about what a sentence means.
What is left is: find the table, describe it, hand the text over, run what comes
back.

It does not read the pipeline either. Picking the table's name out of the text
would be parsing — in a host, and a second time — so the grammar is asked instead
(``--needs``). The temptation to do it here with a regular expression is exactly
how two implementations start to differ, and it would look harmless in review.

Everything here mirrors the R launcher deliberately. Where the two could each
make a reasonable choice, they make the same one, because the point of the
project is that they agree.
"""

from __future__ import annotations

import importlib.util
import inspect
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

__all__ = ["run", "show_as", "show_steps", "god_sql", "GodError"]


# **Re-exported rather than defined here**, so that the binding's own refusals
# can be `GodError`s too. `columns.py` is the lower module and cannot import
# this one; the class moved down and this name keeps working.
from .columns import GodError, _door, _module_name  # noqa: F401  (re-exported for callers)


class _Unsaid:
    __slots__ = ()

    def __repr__(self) -> str:
        return "<required>"


# The pipeline is required, and it has a default so that a misspelled
# `pipelne=` reaches the check below instead of Python's own refusal, which
# names `pipeline` rather than the word that was written.
_NO_PIPELINE = _Unsaid()


def run(pipeline: str = _NO_PIPELINE, **tables):
    """Run a pipeline and return a frame.

    The table named at the head of the pipeline is looked up where you are
    calling from, the way ``duckdb.sql("SELECT * FROM df")`` finds ``df``. Pass
    one by name when it is not in scope.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> run('sales then keep where [region] is "West"', sales=sales)
      region  revenue
    0   West      100
    1   West      150
    """
    if pipeline is _NO_PIPELINE:
        near = [n for n in tables if _near(n, "pipeline")]
        raise GodError(
            "`run` takes the pipeline first, and was given none."
            + (f" `{near[0]}` was taken for a table. Did you mean `pipeline`?" if near else "")
        )
    try:
        sources = _resolve(pipeline, tables, _asked_from(), "run")
        return _query(pipeline, tables, sources[0], reads=sources)
    except GodError as refusal:
        raise _surface(refusal) from None


def _resolve(pipeline: str, tables: dict, caller, called: str, own: tuple = ()) -> list[str]:
    """Find every table a pipeline reads, and say so when one cannot be.

    A pipeline can name more than one table, which is what ``join`` brought. The
    grammar says which, in the order it names them, and the first is the head.

    **Only the head is refused here.** A second table nobody passed is left for
    the grammar, which refuses it with the tables it was given and the nearest
    of their names: `prodcts` is answered "Did you mean `products`?". This used
    to refuse first, in words of its own that never mentioned the table one
    letter away, so the engine's better message could not reach anybody.

    ``own`` names the caller's own arguments, which arrive among the tables when
    misspelled: ``show_as(p, ass="sql")`` passes a table called ``ass``.
    """
    from .connection import _Connected, _in_connection, _name_in_parts, _NotThere, _There

    _check_pipeline(pipeline, called)
    sources = _needs(pipeline)
    _check_tables(tables, own)
    for position, source in enumerate(sources):
        if source in tables:
            continue
        found = _look_up(source, caller)
        if isinstance(found, _Connected):
            raise _name_in_parts(source, found)
        # **The tables decide where a sentence runs**, so a table the connection
        # holds comes back described, as `_in_connection` gives it. A name in
        # parts is the connection's. A bare name in both places could mean
        # either, and is refused rather than chosen.
        held = _in_connection(source)
        if isinstance(held, _There):
            if found is not None and _is_table(found) and "." not in source:
                raise GodError(
                    f"`{source}` is a table here and a table in the connection, so it could mean either.\n"
                    f"  For the one here, pass it by name: {called}(pipeline, {source}={source})\n"
                    f"  For the one in the connection, write its schema in front, as in `schema.{source}`"
                )
            tables[source] = held
            continue
        # **The nearest `sales` is the one read, table or not**, as Python
        # itself resolves a name: a function's argument called `sales` hides
        # the table among the globals. It is refused for what it is. Taken for
        # a table, a list raised Python's own `AttributeError` from five frames.
        if found is not None and not _is_table(found):
            raise GodError(
                f"the pipeline reads a table called `{source}`, and the `{source}` "
                f"nearest it is not a table.\n  Pass the table by name: {called}(pipeline, {source}=your_data)"
            )
        if found is None and held is None:
            found = _in_catalog(source)
        if found is not None:
            tables[source] = found
        elif position == 0:
            # **A table passed under another name is named here**, because it is
            # almost always this one misspelled. The warning about it is said
            # only once every table is found, so without this the reader was
            # told to pass a table they had passed.
            unread = [name for name in tables if name not in sources]
            given = (" It was given " + ", ".join(f"`{n}`" for n in unread)
                     + ", which it does not read.") if unread else ""
            near = "" if unread else _table_near(source, caller)
            near = f" Did you mean `{near}`?" if near else ""
            # What the connection said is shown, because a password that ran out
            # and a table that is not there look the same from here.
            said = f" or in the connection, which said: {held.rstrip('.!')}" if isinstance(held, _NotThere) else ""
            raise GodError(
                f"the pipeline reads a table called `{source}`, and there is no "
                f"such table here{said}.{given}{near}\n  Pass it by name: {called}(pipeline, {source}=your_data)"
            )
    # Said only when every table the pipeline reads was found. When one is
    # missing, the grammar's refusal already lists what was given, with the
    # nearest name, and a warning beside it would say the same thing twice.
    if all(source in tables for source in sources):
        _warn_unread(list(tables), sources)
    return sources


def _check_tables(tables: dict, own: tuple) -> None:
    """Everything passed by name is a table.

    **A name that is not a table is refused, by name.** ``run(p, sales=3)``
    reached the describing code and raised Python's own ``AttributeError``
    through five frames, where R said "`sales` is not a table". And
    ``show_as(p, ass="sql")`` drew the pipeline as dplyr, the default, with
    the misspelled argument taken for a table and never read.
    """
    from .connection import _Connected, _name_in_parts

    for name, frame in tables.items():
        if isinstance(frame, _Connected):
            raise _name_in_parts(name, frame)
        if not _is_table(frame):
            besides = (" Apart from " + ", ".join(f"`{o}`" for o in own)
                       + ", everything named here is a table the pipeline reads.") if own else ""
            raise GodError(f"`{name}` is not a table.{besides}")


def _warn_unread(given: list[str], sources: list[str]) -> None:
    """A table that is passed and never read is said out loud.

    A warning rather than a refusal, so passing a whole dictionary of tables
    keeps working. ``run(p, slaes=sales)`` answered from the ``sales`` in scope
    and said nothing about ``slaes``.
    """
    import warnings

    unread = [name for name in given if name not in sources]
    if unread:
        warnings.warn(
            "god: " + ", ".join(f"`{n}`" for n in unread)
            + (" was" if len(unread) == 1 else " were")
            + " given, and the pipeline never reads "
            + ("it" if len(unread) == 1 else "them")
            + ". It reads: " + ", ".join(sources),
            stacklevel=_outside(),
        )


def _outside() -> int:
    """How far up the stack the reader's own line is, for a warning to point at.

    Counted rather than written down, because three public functions reach the
    check through different depths, and a fixed number points the warning at
    this package's own lines for two of them.
    """
    # This frame is counted on the way out, and `warnings.warn` counts from the
    # one that calls it, so the count starts below one.
    level = 0
    frame = inspect.currentframe()
    try:
        while frame is not None and _module_name(frame).partition(".")[0] == "god":
            frame = frame.f_back
            level += 1
        return level
    finally:
        del frame


def _near(word: str, target: str) -> bool:
    """Within two edits of `target`, the distance R's `adist` measures."""
    if word == target:
        return True
    previous = list(range(len(target) + 1))
    for i, a in enumerate(word, 1):
        current = [i]
        for j, b in enumerate(target, 1):
            current.append(min(previous[j] + 1, current[j - 1] + 1, previous[j - 1] + (a != b)))
        previous = current
    return previous[-1] <= 2


def _check_pipeline(pipeline, called: str) -> None:
    """A pipeline that is not text is refused before anything reads it.

    Given a frame or a number, ``run`` failed inside the binding, in Python's
    words about ``encode`` and a frame's truth value, which named nothing the
    reader wrote. R's failed the same way, in its own.
    """
    if isinstance(pipeline, str):
        return
    from .verbs import Pipeline

    if isinstance(pipeline, Pipeline):
        if called != "run":
            return
        raise GodError("`run` takes the pipeline as text, and a pipeline built from the verbs runs with `collect`.")
    run = called == "run"
    raise GodError(
        f"`{called}` takes the pipeline first, as text{'' if run else ' or built from the verbs'}, "
        f"and what came first is {'a table' if _is_table(pipeline) else 'not text' if run else 'neither'}."
    )


def _check_language(as_) -> None:
    """Only one name in quotes is a language.

    Anything else reached Python's words about ``encode`` from inside the
    package, and a pipeline built from the verbs its own words about the plan.
    """
    if isinstance(as_, str):
        return
    from .verbs import Pipeline

    if not isinstance(as_, Pipeline) and _is_table(as_):
        raise GodError(
            "`show_as` takes the language to write second, and was given a table there. "
            "A table is passed by name, under any name but `as_`, which is the language's own."
        )
    raise GodError(
        "`show_as` takes the language to write second, as one name in quotes such as `\"sql\"`, "
        "and what came second is not one."
    )


def _is_table(frame) -> bool:
    """Whether this is something the grammar can describe and the engine read.

    **A module is not a table, though `god` has a `columns`** (round 13): in a
    script that ran `import god`, `god.run("not then take 3")` was offered
    "Did you mean `god`?", and `god then take 3` was read from the module and
    raised `TypeError`. Asked as `is_frame` asks, a table can be measured or
    describe its own types, which no module does.
    """
    from .columns import is_frame

    return is_frame(frame) and not isinstance(frame, (str, bytes, type(sys)))


def _arrow_as_pandas(tables: dict) -> dict:
    """Each Arrow table as a pandas table over the same columns (2026-12-24).

    Its columns stay Arrow's, so nothing is copied, and a pandas table of Arrow's
    columns is one that god already reads. **What pandas wrote beside the columns
    is left alone**: a table that came from pandas says which column was its
    index, and pandas would take that column away again.
    """
    held = {name: frame for name, frame in tables.items()
            if type(frame).__module__.startswith("pyarrow.") and type(frame).__name__ in ("Table", "RecordBatch")}
    if not held:
        return tables
    import pandas

    return tables | {name: frame.to_pandas(types_mapper=pandas.ArrowDtype, ignore_metadata=True)
                     for name, frame in held.items()}


def _scannable(frame):
    """The frame, in the form the engine scans fastest.

    The engine reads a registered pandas frame through a hook, and how fast
    depends on what the columns hold. **A column of pandas' own text type is
    the slow one**: the hook walks it value by value, and converting the frame
    to Arrow first, which for that type is nearly a copy of pointers, is sixty
    times faster. Every other column the hook reads directly, and converting
    costs more than it saves, by most for text held as Python objects, which
    Arrow has to walk itself. Measured on five million rows, the query and the
    registration together, 2026-10-01:

    | the frame holds              | as Arrow  | as itself |
    |------------------------------|-----------|-----------|
    | pandas' text type (`str`)    |   15 ms   |   898 ms  |
    | text as Python objects       |  150 ms   |   4.5 ms  |
    | numbers only                 |   16 ms   |   2.7 ms  |

    So a frame is converted only when it holds a column of pandas' text type
    or of Arrow's own. This converted every frame until then, which was the
    right call for the first measurement (twenty million taxi rows, whose text
    was pandas' own type, 1.7 seconds of registration became 0.05) and made
    pandas 2's object text columns several times slower. `preserve_index=False`
    because the hook never saw the index either, and a column appearing from
    nowhere would change what a sentence means. A frame Arrow cannot convert,
    a column of mixed junk, keeps the old road, because slower is not wrong.
    """
    frame = _nothing_as_no_kind(_whole_numbers_as_64_bit(_categories_as_values(frame)))
    try:
        import pandas
        import pyarrow

        if isinstance(frame, pandas.DataFrame) and any(
            isinstance(kind, (pandas.StringDtype, pandas.ArrowDtype)) for kind in frame.dtypes
        ):
            return _in_kinds_duckdb_has(pyarrow.Table.from_pandas(frame, preserve_index=False))
    except Exception:
        pass
    return frame


def _in_kinds_duckdb_has(table):
    """An Arrow table, with a fraction of 16 bits and a decimal of 256 made ordinary
    fractions (2026-12-24). DuckDB has no kind for either, and refused the whole table
    for one column that the sentence never read. R's `arrow` makes the same of both.
    """
    import pyarrow

    for place, field in enumerate(table.schema):
        if pyarrow.types.is_float16(field.type) or pyarrow.types.is_decimal256(field.type):
            table = table.set_column(place, field.name, table.column(place).cast(pyarrow.float64()))
    return table


def _is_empty(column) -> bool:
    """Whether a column holds nothing and its kind is only the reader's guess.

    **`object` and `float64` are what pandas files a column under when it found
    nothing in it** (2026-12-22): `read_csv` makes a column of numbers of one,
    and `None` in every row makes a column of objects. Neither is a kind anybody
    chose. polars does the same with text, and has a kind of its own for a
    column of nothing. A kind that was asked for, such as a date's, stands.
    """
    kind = str(getattr(column, "dtype", ""))
    if type(column).__module__.startswith("polars"):
        return kind == "Null" or (kind in ("String", "Utf8") and column.null_count() == len(column))
    if kind == "null[pyarrow]":
        return True
    if kind not in ("object", "float64"):
        return False
    # The first value first, so that a full column is not read to its end.
    return bool(len(column) == 0 or column.iloc[:1].isna().all()) and bool(column.isna().all())


def _nothing_as_no_kind(frame):
    """A `float64` column with nothing in it, handed over as one with no kind.

    DuckDB reads an `object` column of nothing that way already, and a
    `float64` one as numbers, which it would not put beside text. What comes
    back is made `float64` again by `_as_it_came`.
    """
    try:
        import pandas
    except ImportError:
        return frame
    if not isinstance(frame, pandas.DataFrame) or not frame.columns.is_unique:
        return frame
    empty = [c for c in frame.columns if str(frame[c].dtype) == "float64" and _is_empty(frame[c])]
    if not empty:
        return frame
    frame = frame.copy(deep=False)
    for c in empty:
        frame[c] = pandas.Series([None] * len(frame), index=frame.index, dtype=object)
    return frame


def _as_it_came(answer, tables):
    """An empty column a pipeline only carried, back in the kind it had."""
    for frame in tables:
        if not type(frame).__module__.startswith("pandas"):
            continue
        for c in frame.columns:
            if (
                c in answer.columns
                and str(answer[c].dtype) == "object"
                and str(frame[c].dtype) == "float64"
                and _is_empty(answer[c])
                and _is_empty(frame[c])
            ):
                answer[c] = answer[c].astype("float64")
    return answer


def _categories_as_values(frame):
    """A pandas categorical column, handed over as the values it holds.

    **DuckDB reads a pandas categorical as an ENUM, and orders an ENUM by its
    categories** (found 2026-12-08). Converted to Arrow first, the same column
    arrives as plain text. So a categorical was sorted by its categories in a
    frame with no column of pandas' text type, and by its letters in one with
    such a column, as `_scannable` decides: one sentence, one column, and the
    answer turned on a column the sentence never named. The grammar has no
    opinion about a fixed set of values, so the values go over as themselves,
    on both roads and in R too, and come back as plain values. Holes stay
    holes; categories of whole numbers with a hole go as objects, which
    `_whole_numbers_as_64_bit` then makes `Int64`.
    """
    try:
        import pandas
    except ImportError:
        return frame
    if not isinstance(frame, pandas.DataFrame):
        return frame
    places = [j for j, kind in enumerate(frame.dtypes) if isinstance(kind, pandas.CategoricalDtype)]
    if not places:
        return frame
    frame = frame.copy(deep=False)
    for j in places:
        column = frame.iloc[:, j]
        try:
            plain = column.astype(column.dtype.categories.dtype)
        except (TypeError, ValueError):
            plain = column.astype(object)
        frame.isetitem(j, plain)
    return frame


def _whole_numbers_as_64_bit(frame):
    """A column of Python whole numbers, handed over as pandas' own.

    **DuckDB reads an `object` column of ints as a 32-bit integer**, so one with
    a hole came back `Int32` while every other whole number in a table came
    back 64-bit, measured on 2026-10-28. Handed over as
    `Int64`, which is what pandas itself makes of whole numbers with a hole,
    it comes back as it went in. A frame with no such column is not copied.
    """
    try:
        import pandas
        from pandas.api.types import infer_dtype
    except ImportError:
        return frame
    if not isinstance(frame, pandas.DataFrame):
        return frame
    whole = [c for c in frame.columns
             if frame[c].dtype == object and infer_dtype(frame[c], skipna=True) == "integer"]
    if not whole:
        return frame
    frame = frame.copy(deep=False)
    for c in whole:
        frame[c] = frame[c].astype("Int64")
    return frame


# The kinds that come back through Arrow exactly as DuckDB's own `.df()` gives them, a
# hole and an empty answer included. `test_basic.py` compares every one. A UUID, an ENUM
# and a BIT do not, so an answer that holds one takes the old road whole.
_ALIKE = {
    "BOOLEAN", "TINYINT", "SMALLINT", "INTEGER", "BIGINT", "HUGEINT", "UTINYINT", "USMALLINT", "UINTEGER", "UBIGINT",
    "FLOAT", "DOUBLE", "DECIMAL", "VARCHAR", "DATE", "TIME", "TIMESTAMP", "TIMESTAMP_S", "TIMESTAMP_MS", "TIMESTAMP_NS",
    "TIMESTAMP WITH TIME ZONE",
}


def _rows(connection, query: str):
    """The answer to a query, as pandas, with its text brought back the short way.

    **`.df()` makes every text value again, one by one**, and that was most of what a
    long answer cost (2026-12-25): a million rows with two columns of text took 86 ms, 16
    this way, and an answer without text 5 either way. pandas 3 keeps text the way Arrow
    does, so a column of it can be handed over as it lies.

    **Only text goes that way, and DuckDB still makes the rest.** Arrow's own conversion
    gives a whole number beside a hole as a fraction, a date in other units and a total as
    a `Decimal`, each a change in what a sentence answers with. So the query runs once,
    and what is not text is read out of its answer by the same `.df()` as ever.
    """
    asked = connection.sql(query)
    kinds = [str(kind).partition("(")[0] for kind in asked.types]
    if "VARCHAR" not in kinds or not _ALIKE.issuperset(kinds) or not _text_as_arrow():
        return asked.df()
    import pandas

    held = asked.to_arrow_table()
    names = held.column_names
    rest = [i for i, kind in enumerate(kinds) if kind != "VARCHAR"]
    others = connection.from_arrow(held.select(rest)).df() if rest else {}

    def column(i):
        if kinds[i] != "VARCHAR":
            return others[names[i]]
        text = held.column(i)
        # DuckDB gives a column with no text in it no kind of its own.
        return pandas.Series([None] * len(text), dtype=object) if text.null_count == len(text) else text.to_pandas()

    return pandas.DataFrame({name: column(i) for i, name in enumerate(names)}, copy=False)


def _text_as_arrow() -> bool:
    """Whether this pandas keeps text the way Arrow does: pandas 3, with pyarrow beside it."""
    try:
        import pandas
        import pyarrow  # noqa: F401
    except ImportError:
        return False
    return getattr(pandas.Series(["a"]).dtype, "storage", None) == "pyarrow"


def _order_of(frame, name: str):
    """The order a column was given by its reader, as pandas writes one, or None.

    pandas' categorical and polars' `Enum` have one. polars' `Categorical` lists its values
    as it met them, which is nobody's order.
    """
    try:
        import pandas

        kind = frame[name].dtype
        if isinstance(kind, pandas.CategoricalDtype):
            return kind
        if type(kind).__module__.startswith("polars") and type(kind).__name__ == "Enum":
            return pandas.CategoricalDtype(kind.categories.to_list(), ordered=True)
    except Exception:
        pass
    return None


def _in_their_order(answer, tables: dict, carried):
    """A category that a pipeline only carried, back with the order it had.

    **The sentence never reads that order** (2026-12-08): a category is text to the grammar
    and sorts by its letters, on every engine and in every language. But the column that
    comes out is the reader's own, and as plain text it drew Friday first in a plot
    (2026-12-25). Which columns are only carried is the engine's to say, and it is asked
    only where a table has a category.

    A column that holds rows of two tables has an order only where both gave it the same.
    """
    orders = {(name, str(c)): order for name, frame in tables.items() for c in getattr(frame, "columns", ())
              if (order := _order_of(frame, c)) is not None}
    if not orders:
        return answer
    import numpy
    import pandas

    plain = lambda said: said.replace("%0D", "\r").replace("%0A", "\n").replace("%09", "\t").replace("%25", "%")
    for line in carried().splitlines():
        name, *came = [plain(piece) for piece in line.split("\t")]
        found = [orders.get(pair) for pair in zip(came[::2], came[1::2])]
        if name not in answer.columns or None in found or len({(tuple(o.categories), o.ordered) for o in found}) != 1:
            continue
        codes, values = pandas.factorize(answer[name])
        places = found[0].categories.get_indexer(pandas.Index(values))
        if (places < 0).any():
            continue
        # Where nothing is there the code is -1, in and out.
        codes = numpy.append(places, -1)[codes]
        answer[name] = pandas.Categorical.from_codes(codes, dtype=found[0])
    return answer


def _wide_where_it_stops(sql: str, ask, wider):
    """The answer to a query, asked again in 64 bits where a number did not fit.

    **A table's own kind decided whether a sentence answered** (2026-12-24). A
    whole number a table keeps in 8, 16 or 32 bits is worked out in as many, so
    ``col.price * col.quantity`` stopped in R, whose whole numbers are 32 bits,
    and answered here. DuckDB stops rather than answer wrongly, so the plain query
    goes first, and every query that worked is the query it always was. ``wider``
    writes the wide one, and it is one more run for the sentences that need it.
    """
    try:
        return ask(sql)
    except Exception as first:
        if "overflow" not in str(first).lower():
            raise
        wide = wider()
        if wide == sql:
            raise
        try:
            return ask(wide)
        except Exception as again:
            # Nothing runs after an error in a transaction of the reader's own.
            raise (first if "transaction is aborted" in str(again) else again) from None


def _query(pipeline: str, tables: dict, source: str, reads=None, language=None):
    """Turn a pipeline into a query, run it, and hand back the rows.

    Shared by ``run`` and by the native verbs, which differ only in where the
    text came from: a string the caller wrote, or a sentence the verbs built. By
    the time either arrives here they are the same thing, and they had better be,
    because a second execution path is a second set of answers.

    ``reads`` names the tables the pipeline reads, where the caller knows them:
    only those are handed to the engine.

    **A sentence the verbs built is answered in Python** (2026-12-08):
    ``language`` is ``"python"`` there, and the engine writes a refusal's
    examples the way Python writes them. A sentence a reader wrote in the text
    form is answered in the text form.
    """
    from .connection import _fetch, _place, _said

    tables = _arrow_as_pandas(tables)
    spoken = [] if language is None else ["--language", language]
    # **The tables say where it runs, and a connection in use does not.** A
    # sentence over tables held here runs here, so a reader connects once and
    # never switches back and forth.
    there = _place({n: t for n, t in tables.items() if reads is None or n in reads}, language)
    if there is not None:
        args = _columns_args(tables, source, reads) + spoken + ["--as", there.dialect]
        sql = _call(args, pipeline)
        try:
            return _wide_where_it_stops(sql, lambda query: _fetch(there, query),
                                        lambda: _call(args + ["--wide"], pipeline))
        except Exception as e:
            raise GodError(
                _refusal_inside(str(e), "The connection", _said(str(e), there.connection))
            ) from None

    session = _spark_session(tables)
    if session is not None:
        return _on_spark(session, pipeline, tables, source, spoken)

    args = _columns_args(tables, source, reads) + spoken
    sql = _call(args, pipeline)
    _note_labels(pipeline, {n: t for n, t in tables.items() if reads is None or n in reads}, language)

    connection = _connection()
    registered = []
    try:
        # **Only the tables the pipeline reads are registered, and each one is
        # unregistered from the moment it is** (round 13). A table DuckDB could
        # not take raised outside the `try`, and the tables before it stayed
        # on the connection until a later call named them; one passed and never
        # read was enough. It is told in god's words, naming the table.
        for name, frame in tables.items():
            if reads is not None and name not in reads:
                continue
            try:
                connection.register(name, _scannable(frame))
            except Exception as e:
                # **A pandas table read backwards is handed over again as a
                # copy** (round 14): `sales.iloc[::-1]` holds its columns with
                # a negative stride, which no DuckDB here takes, and refused it
                # "std::bad_cast"; its copy is the same rows, laid out plainly.
                said = str(e)
                try:
                    if not type(frame).__module__.startswith("pandas"):
                        raise
                    connection.register(name, _scannable(frame.copy()))
                except Exception:
                    raise GodError(_unregistrable(name, frame, said)) from None
            registered.append(name)
        try:
            answer = _wide_where_it_stops(sql, lambda query: _rows(connection, query),
                                          lambda: _call(args + ["--wide"], pipeline))
            answer = _as_it_came(answer, [tables[name] for name in registered])
            return _in_their_order(answer, {n: tables[n] for n in registered}, lambda: _call(args + ["--carried"], pipeline))
        except Exception as e:
            # One refusal fires from inside the query rather than before it —
            # `widen` on a name that appears twice — so it arrives as the
            # driver's error with the grammar's words inside. It leaves here as
            # a `GodError` like every other refusal: a caller gets one
            # exception surface, not a tour of the drivers underneath.
            raise GodError(_refusal_inside(str(e))) from None
    finally:
        # A name in one pipeline must not be findable by the next. A connection
        # that quietly remembers is one where a typo resolves to last week's data.
        for name in registered:
            try:
                connection.unregister(name)
            except Exception:
                pass


def _unregistrable(name: str, frame, said: str) -> str:
    """Why DuckDB could not take a table, in the words R's twin uses.

    Complex numbers are the column DuckDB has no kind for, and the one a reader
    is likeliest to meet, so they are named; anything else is DuckDB's own first
    line, after the table's name.
    """
    columns = list(getattr(frame, "columns", []))
    complex_ = [c for c in columns if getattr(getattr(frame[c], "dtype", None), "kind", "") == "c"]
    if complex_:
        names = [f"`{c}`" for c in complex_]
        listed = names[0] if len(names) == 1 else ", ".join(names[:-1]) + " and " + names[-1]
        one = len(names) == 1
        return (
            f"DuckDB could not take the table `{name}`: {'its column' if one else 'its columns'} "
            f"{listed} {'holds' if one else 'hold'} complex numbers, which DuckDB has no kind for. "
            f"Leave {'it' if one else 'them'} out of the table, or convert {'it' if one else 'them'} first"
        )
    line = said.strip().splitlines()[0] if said.strip() else said
    return f"DuckDB could not take the table `{name}`, so nothing was run. DuckDB said: {line}"


def _is_spark(frame) -> bool:
    """Whether this is a Spark frame, asked without importing pyspark.

    Importing it to find out would start a JVM for anyone who merely has it
    installed, so the question is asked of the object instead.
    """
    return type(frame).__module__.startswith("pyspark.")


def _spark_session(tables: dict):
    """The session to run on, or `None` for the engine on this machine.

    **The engine follows the data.** A pipeline over Spark frames runs on Spark
    and a pipeline over pandas frames runs here, so nothing has to be configured
    and no word is added to say which. The session comes off the frame itself,
    which is also what keeps a pipeline from spanning two of them.
    """
    sessions = [f.sparkSession for f in tables.values() if _is_spark(f)]
    if not sessions:
        return None
    if len(sessions) < len(tables):
        raise GodError(
            "this pipeline mixes tables from Spark with tables from here, and one "
            "query cannot read both.\n  Bring them to the same place first"
        )
    return sessions[0]


def _on_spark(session, pipeline: str, tables: dict, source: str, spoken=()):
    """Run a pipeline on Spark and hand back a Spark frame.

    **The answer comes back in the same currency as the question.** Give this
    pandas frames and it gives a pandas frame; give it Spark frames and it gives
    a Spark frame, still on the cluster. Materializing the answer of a pipeline
    over a warehouse table would be a way to take a driver down, and `collect` in
    Spark's own vocabulary already means that, so the word is left alone and the
    result is left where it is.
    """
    sql = _call(_columns_args(tables, source) + list(spoken) + ["--as", "spark"], pipeline)

    # A name in parts is already a table the catalog knows, so it is left for
    # Spark to resolve. Only a frame the caller is holding needs a name.
    temporary = [name for name in tables if "." not in name]
    for name in temporary:
        tables[name].createOrReplaceTempView(name)
    try:
        return session.sql(sql)
    finally:
        for name in temporary:
            try:
                session.catalog.dropTempView(name)
            except Exception:
                pass


class _Written(str):
    """A rendering that shows itself the way it will be read.

    An ordinary `str` echoes at a prompt with its quotes and its `\\n` escapes
    showing, which is the wrong picture of a query someone asked to look at. So
    this is a string that reprs as itself. R's `show_as` returns a text that
    prints as itself, so saving either in a name shows nothing.

    It is a `str`, so every string method still works on it.
    """

    __slots__ = ()

    def __repr__(self) -> str:
        return str(self)


def show_as(pipeline: str, as_: str = "dplyr", **tables) -> _Written:
    """The same pipeline, written in a language you already know.

    A small vocabulary covers most of what people do and never all of it, so the
    question is not whether you reach its edge but what happens when you do.

    ``as_`` is ``"sql"``, ``"spark"``, ``"dplyr"``, ``"pandas"``, ``"polars"``,
    ``"pyspark"``, or ``"god"`` itself. An unknown name is refused and the
    message lists the real ones, so this list going stale costs nothing.

    **This returns rather than prints.** A notebook and a prompt both show what
    an expression evaluates to, so printing as well would show it twice.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> show_as(sales >> keep(col.region == "West"), "dplyr")
    sales |>
      filter((region == "West"))
    """
    try:
        _check_language(as_)
        args, sentence = _asking(pipeline, tables, _asked_from(), "show_as", ("as_",))
        return _Written(_call(args + ["--as", as_], sentence))
    except GodError as refusal:
        raise _surface(refusal) from None


class _Steps:
    """What a pipeline does to the table, drawn.

    **Two ways to look at one drawing, and the reader's surroundings pick.** A
    prompt gets the ladder, because that is what the rest of a session looks
    like; a notebook or a rendered page gets the picture, because a page can hold
    one. Neither is an argument anybody has to pass.

    ``.text`` and ``.svg`` reach either one outright, for writing to a file.
    """

    __slots__ = ("_args", "_sentence", "_drawn")

    def __init__(self, args: list[str], sentence: str):
        self._args = args
        self._sentence = sentence
        # Drawn when it is asked for, and once. Somebody who only ever looks at
        # the ladder should not pay for a picture nobody sees.
        self._drawn: dict[str, str] = {}

    def _draw(self, way: str) -> str:
        if way not in self._drawn:
            try:
                self._drawn[way] = _call(self._args + ["--draw", way], self._sentence)
            except GodError as refusal:
                raise _surface(refusal) from None
        return self._drawn[way]

    # Each way in is a door of its own (round 16): printed, a refusal arrived
    # under `__repr__`, `text` and `_draw`, where every other door shows one.
    @property
    @_door
    def text(self) -> str:
        """The ladder, as one string."""
        return self._draw("text")

    @property
    @_door
    def svg(self) -> str:
        """The picture, as one string. It carries its own stylesheet."""
        return self._draw("svg")

    @_door
    def __repr__(self) -> str:
        # The drawing ends in a newline, as a file should. A prompt adds one of
        # its own, so showing it here would leave a blank line under every
        # ladder.
        return self.text.rstrip("\n")

    @_door
    def _repr_html_(self) -> str:
        # Jupyter and Quarto both look for this before falling back to ``repr``.
        # The picture is markup and reaches the page as markup; at an ordinary
        # prompt nothing looks for it and the ladder still answers.
        return self.svg


def show_steps(pipeline, **tables) -> _Steps:
    """What a pipeline does to the table, step by step.

    **Nothing runs.** The grammar checks the whole sentence against the columns
    before anything is executed, so this is a picture of what would happen, drawn
    from the same reading that would refuse a column that is not there.

    Every step shows the table as it stands once that step has run, with the
    columns it makes marked and the ones it takes away marked where they leave. A
    second table gets a row of its own under the step that reads it, so a join
    shows what crossed over and what matched. A sentence the grammar refuses is
    still drawn, as far as it checked, with the refusal under the words that
    stopped it — which is the question an error message on its own cannot answer.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> show_steps(sales >> keep(col.region == "West") >> take(1))
    sales                              region:text  revenue:number
    ├ keep where ([region] is "West")  region  revenue
    └ take 1                           region  revenue
        at most 1 row
    """
    try:
        args, sentence = _asking(pipeline, tables, _asked_from(), "show_steps")
    except GodError as refusal:
        raise _surface(refusal) from None
    return _Steps(args, sentence)


def _asking(pipeline, tables: dict, caller, called: str, own: tuple = ()) -> tuple[list[str], str]:
    """Which tables does this pipeline read, and how are they described?

    **Shared by everything that asks the grammar about a pipeline rather than
    running it.** The callers used to carry a copy each, and a copy of a lookup is
    how one of them ends up resolving a table the other does not.
    """
    # A pipeline built from the native verbs already carries its tables and
    # knows what they are called, so there is nothing to look up.
    from .verbs import Pipeline

    if isinstance(pipeline, Pipeline):
        _check_tables(tables, own)
        _warn_unread(list(tables), list(pipeline.tables))
        return _columns_args(pipeline.tables, pipeline.source) + ["--language", "python"], pipeline.written()

    # The same lookup ``run`` does, and for the same reason: since ``join``, a
    # sentence can name more than one table, so every name the grammar reports
    # is resolved rather than only the head.
    sources = _resolve(pipeline, tables, caller, called, own)
    return _columns_args(tables, sources[0], sources), pipeline


def god_sql(pipeline: str, columns: str) -> str:
    """The query a pipeline becomes.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> print(god_sql("sales then take 1", "region:text,revenue:number"))
    WITH step0 AS (SELECT * FROM "sales"),
         step1 AS (SELECT * FROM step0 LIMIT 1)
    SELECT * FROM step1
    """
    # Both are text the engine is handed as they are (round 14): a list was
    # `AttributeError: 'list' object has no attribute 'encode'`, and a table
    # as the pipeline asked pandas for its truth.
    from .columns import handed

    if not isinstance(pipeline, str):
        raise GodError(f"`god_sql` takes the pipeline as text, and this is {handed(pipeline)}")
    if not isinstance(columns, str):
        raise GodError(
            f'`god_sql` takes the columns as text, as in "region:text,revenue:number", and this is {handed(columns)}'
        )
    try:
        return _call(["--columns", columns], pipeline)
    except GodError as refusal:
        raise _surface(refusal) from None


# -- talking to the grammar -------------------------------------------------


def _needs(pipeline: str) -> list[str]:
    """Which tables does this pipeline read? Asked rather than worked out."""
    return [line.strip() for line in _call(["--needs"], pipeline).splitlines() if line.strip()]


def _columns_args(tables: dict, source: str, reads=None) -> list[str]:
    """How the tables are described to the grammar.

    The head table's columns go in bare, and any other table names itself first.
    One flag with two shapes rather than two flags, because the second shape only
    exists for ``join`` and a pipeline without one should not have to know about
    it.

    **A table god cannot read is refused only where the pipeline reads it**
    (round 16), where the caller knows which those are. A polars table passed
    beside them and never read was refused for want of pyarrow, right after
    the warning that nothing reads it; nothing is handed to DuckDB but what the
    pipeline reads, so a whole dictionary of tables keeps working, as
    ``_warn_unread`` says. Such a table is left out of the description, and
    every other is described, read or not, so a misspelled table is offered
    the one a letter away.
    """
    tables = _arrow_as_pandas(tables)
    args = ["--columns", None]
    for name, frame in tables.items():
        said = _foreign(name, frame)
        if said and (reads is None or name in reads):
            raise GodError(said)
        if reads is None or name in reads:
            _refuse_index(name, frame)
        # A table nothing reads, and god could not read, is left out. The
        # rest are described all the same, so a misspelled table is offered
        # the one a letter away.
        if name != source and not said:
            args += ["--columns", f"{name}={_columns_of(frame)}"]
    args[1] = _columns_of(tables[source])
    from .connection import _There

    # What a database needs of its query, in the engine's own flags.
    return args + sorted({flag for table in tables.values() if isinstance(table, _There) for flag in table.needs})


def _refuse_index(name: str | None, frame) -> None:
    """**A pandas index that holds data is refused** (2026-12-05), where the
    binding first receives the table. The engine reads a table's columns and
    never its index, so `sales.set_index("region")` or a `groupby` answer lost
    the grouping column without a word. An index with a name, or with more
    than one level, holds data; an unnamed index of one level is the row
    positions, a fresh table's or those a pandas filter leaves, and is passed
    over as it always was. ``name`` is the table's name in the sentence, or
    None where it has none; the fix names the reader's own name for the
    frame, which differs where it was passed as ``run(..., s=by_region)``."""
    try:
        import pandas
    except ImportError:
        return
    if not isinstance(frame, pandas.DataFrame):
        return
    index = frame.index
    if index.nlevels == 1 and index.name is None:
        return
    # **A level that is a column too is not data that would be lost**
    # (2026-12-06). `sales.set_index("region", drop=False)` keeps `region` as
    # a column, and pandas 2's `groupby(...).apply(...)` keeps its grouping
    # column the same way; both were refused, with a fix, `reset_index()`,
    # that pandas refuses for a column that is there already. What is left
    # is read as an index always was: nothing, or one level with no name,
    # which is the row positions, is passed over.
    #
    # **A level is a column only where it holds the column's values**
    # (2026-12-06), not wherever the names agree: an index named `region`
    # beside a `region` column of other values was passed over, and its
    # values lost without a word. And a level with no name beside others is
    # the row positions only where it holds them, whole numbers, each once,
    # none below nought: one of text, made by `MultiIndex.from_arrays`, was
    # lost the same way.
    names = list(index.names)
    rest = [k for k in range(index.nlevels) if not _level_is_column(frame, index, k)]
    if not rest:
        return
    if len(rest) == 1 and names[rest[0]] is None and _positions(index.get_level_values(rest[0])):
        return
    held = [f"`{names[k]}`" for k in rest if names[k] is not None]
    unnamed = sum(names[k] is None for k in rest)
    if unnamed:
        held.append("a level with no name" if unnamed == 1 else f"{unnamed} levels with no name")
    listed = held[0] if len(held) == 1 else ", ".join(held[:-1]) + " and " + held[-1]
    lost = "it" if len(rest) == 1 else "they"
    table = f"the table `{name}`" if name else "this table"
    held_as = _held_as(frame)
    # A level whose name a column has already is made a column under a name
    # of its own, since pandas refuses to make a second `region`.
    # pandas reads `names=` by each level's place in the whole index, so the
    # levels kept as they are keep their own names in it.
    free, clashed = _names_free(frame, index, rest)
    renamed = ""
    if free:
        every = list(names)
        for k, n in zip(rest, free):
            every[k] = n
        spelled = [_level_spelled(n, None) for n in every]
        renamed = f"names={spelled[0] if len(spelled) == 1 else '[' + ', '.join(spelled) + ']'}"
    if len(rest) == index.nlevels:
        call, made = f"reset_index({renamed})", "the index " + ("a column" if len(rest) == 1 else "columns")
    else:
        # Only the levels that are not columns already, which is all pandas
        # will make columns of: each by its name, or by its place.
        levels = [_level_spelled(names[k], k, names) for k in rest]
        call = f"reset_index({levels[0] if len(levels) == 1 else '[' + ', '.join(levels) + ']'}"
        call += f", {renamed})" if renamed else ")"
        made = "that level a column" if len(rest) == 1 else "those levels columns"
    if clashed:
        clash = [f"`{n}`" for n in clashed]
        made += (
            f", named apart from the column {clash[0]} the table has already" if len(clash) == 1
            else f", named apart from the columns {', '.join(clash[:-1])} and {clash[-1]} the table has already"
        )
    fix = f"`{held_as}.{call}` makes " if held_as else f"pandas' `{call}` on the table makes "
    raise GodError(
        f"{table} has {listed} in its index, and god reads only a table's columns, so {lost} "
        f"would be lost without a word. {fix}{made}"
    )


def _note_labels(pipeline: str, tables: dict, language: str | None) -> None:
    """Labels the answer will not have, said with the line that keeps them
    (2026-12-24).

    **An index with a name is refused, and one of labels with no name was passed
    over in silence**: `pd.DataFrame({"cm": [165, 170]}, index=["Ada", "Ben"])`
    answered without the people, and so did `.T` and `.describe()`. R's row names
    are the same loss, and R says the same thing. It is a note, because the
    answer is right without them. A sentence that summarizes is not told: its
    rows are new ones, so no label of an old row could stand beside them.
    """
    if re.search(r"\bthen\s+summarize\b", pipeline):
        return
    for name, frame in tables.items():
        lost = _label_lost(frame)
        if lost is None:
            continue
        # A sentence of verbs holds the reader's own name for the table, or
        # `table` where it had none. `run(..., p=heights)` holds `p`.
        called = _held_as(frame) or (name if language and name != "table" else None)
        fixed = called or "your_data"
        free, more = "name", 1
        while free in frame.columns:
            free, more = f"name_{more}", more + 1
        _note(
            f"note: {f'`{called}`' if called else 'the table'} has labels in its index, such as `{lost}`. god "
            "reads only a table's columns, so the answer does not have them. To keep them, make them a "
            f'column: {fixed} = {fixed}.reset_index(names="{free}")'
        )


def _label_lost(frame):
    """The first label of a pandas index with no name, where the labels say
    something no column does, or None. Whole numbers are row positions, a fresh
    table's or those a filter leaves."""
    if not type(frame).__module__.startswith("pandas"):
        return None
    index = frame.index
    if index.nlevels != 1 or index.name is not None or not len(index) or index.inferred_type in ("integer", "empty"):
        return None
    for j in range(len(frame.columns)):
        column = frame.iloc[:, j]
        # One value first, so a long table is not compared for nothing.
        if str(column.iloc[0]) == str(index[0]) and index.astype(object).equals(type(index)(column).astype(object)):
            return None
    return index[0]


def _level_is_column(frame, index, k: int) -> bool:
    """Whether level `k` of the index is a column of the table too: named as
    one, and holding that column's values, row for row."""
    import pandas

    name = index.names[k]
    if name is None:
        return False
    try:
        level = index.get_level_values(k)
        places = [j for j, column in enumerate(frame.columns) if column == name]
        for j in places:
            column = pandas.Index(frame.iloc[:, j])
            # Values alike held two ways, as text pandas 2 keeps as objects
            # in one and as its own text in the other, are alike too.
            if level.equals(column) or level.astype(object).equals(column.astype(object)):
                return True
        return False
    except Exception:
        return False


def _positions(level) -> bool:
    """Whether an index level holds row positions: whole numbers, each once,
    none missing and none below nought."""
    try:
        return (
            level.dtype.kind in "iu"
            and not level.hasnans
            and level.is_unique
            and (len(level) == 0 or level.min() >= 0)
        )
    except Exception:
        return False


def _names_free(frame, index, rest):
    """The names the levels `rest` would take as columns, where one of them
    is taken already: each level's own, or pandas' `level_0`, with a name
    that is free in place of each that is taken. Answered with the names a
    column has already, and two empty lists where none is taken, and
    `reset_index` needs no names."""
    wanted = [
        index.names[k] if index.names[k] is not None else ("index" if index.nlevels == 1 else f"level_{k}")
        for k in rest
    ]
    clashed = list(dict.fromkeys(n for n in wanted if n in frame.columns))
    if not clashed and len(set(wanted)) == len(wanted):
        return [], []
    columns = {c for c in frame.columns if isinstance(c, str)}
    free = []
    for n in wanted:
        if n in frame.columns or n in free:
            fresh, more = f"{n}_index", 2
            while fresh in columns or fresh in free:
                fresh, more = f"{n}_index{more}", more + 1
            n = fresh
        free.append(n)
    return free, clashed


def _level_spelled(name, place, names=()) -> str:
    """An index level as `reset_index` is handed it: its name, or its place
    where it has none or shares it with another level, since pandas refuses
    a name two levels have."""
    if place is not None and (name is None or list(names).count(name) > 1):
        return str(place)
    if isinstance(name, str) and '"' not in name:
        return f'"{name}"'
    return repr(name)


def _held_as(table) -> str | None:
    """The reader's own name for this very table, at the first line outside
    god, or None where none holds it."""
    frame = inspect.currentframe()
    try:
        while frame is not None and _module_name(frame).partition(".")[0] == "god":
            frame = frame.f_back
        if frame is None:
            return None
        for scope in (frame.f_locals, frame.f_globals):
            for name, value in scope.items():
                if value is table and isinstance(name, str) and not name.startswith("_"):
                    return name
        return None
    finally:
        del frame


def _foreign(name: str, frame) -> str | None:
    """**A table god cannot read, told in god's words, with the fix**
    (2026-11-12).

    The binding reads pandas and Arrow tables, and polars tables where pyarrow is
    installed, which is how DuckDB reads them. A lazy frame was refused in
    polars' "not subscriptable", after polars' warnings; and a polars table
    where pyarrow is absent in DuckDB's "No module named 'pyarrow'". Each names
    the conversion that answers.
    """
    from .columns import not_read

    library = type(frame).__module__.split(".")[0]
    # **A table with no name of its own is shown the method, not a variable**
    # (round 16): the head of a pipe written as an expression is called
    # `table` in the sentence, and `table.to_pandas()` named a variable the
    # reader never had.
    unnamed = name == "table"
    who = "the table" if unnamed else f"`{name}`"
    fix = (lambda method: f"`.{method}()`") if unnamed else (lambda method: f"`{name}.{method}()`")
    if found := not_read(frame):
        _, kind, method = found
        return (
            f"{who} is a {library} {kind}, which has not read its rows yet. "
            f"Hand it over read: {fix(method)}"
        )
    if library == "polars" and importlib.util.find_spec("pyarrow") is None:
        return (
            f"{who} is a polars table, which DuckDB reads through pyarrow, and pyarrow "
            "is not installed here. Install it: `pip install pyarrow`"
        )
    return None



# **A refusal is a message for the reader, not a bug report about god.** An
# uncaught `GodError` used to arrive under three frames of this package's own
# plumbing — `verbs.collect`, `run._query`, `run._call` — and only then the
# words. R shows `Error:` and the refusal, nothing else, so the same sentence
# refused the same way looked like a defect in one language and an answer in the
# other. The book's whole claim is that the two spellings are one grammar, and a
# refusal is part of that surface.
#
# `with_traceback(None)` drops the frames the exception collected on its way up,
# and `from None` stops Python printing the chain underneath. The public
# function's own frame is still added as it re-raises, which is why this is
# written out at each boundary rather than wrapped in a decorator: a decorator's
# frame would read `wrapper`, and `collect` is the more useful word for a reader
# to see beside their own line.
def _surface(refusal: "GodError") -> "GodError":
    """The refusal, with this package's plumbing taken off the traceback."""
    return refusal.with_traceback(None)


def _refusal_inside(said: str, who: str = "DuckDB", kept: str | None = None) -> str:
    """A refusal the query raised as it ran, in the grammar's words only.

    The engine begins every such refusal ``illegal: ``, and the driver puts
    words of its own around it: ``Invalid Input Error:`` here, more of them in
    R, and on Spark a code after it. The reader is shown the refusal from that
    word to the end of its line, which is what R shows too. An error with no
    such word is the driver's own, and is passed on whole.

    ``who`` ran the query, and ``kept`` is as much of the driver's words as is
    shown, its first line where nothing says otherwise.
    """
    at = said.find("illegal: ")
    if at < 0:
        lines = said.strip().splitlines()
        return _stopped(kept if kept is not None else lines[0] if lines else said, who)
    # **To the first line break and no other**, as R reads it (2026-12-09):
    # `splitlines` also breaks at a form feed and at Unicode's separators, so
    # a value holding one cut the refusal here and not in R. The engine shows
    # a line break inside a value as `\n`.
    line = said[at:].split("\n")[0]
    # On a line of its own, as every refusal the engine writes arrives.
    return "\n" + re.sub(r"\s*SQLSTATE: \w+\s*$", "", line).rstrip()


def _stopped(line: str, who: str) -> str:
    """A query stopped as it ran, in the words of what stopped it and nothing else.

    **What stops one is a value the checker could not see**, such as a number
    too large for ``round_below`` to make whole. DuckDB's words come with the query around them,
    which the reader never wrote, and in R with rlang's lines and a kind of
    error of the driver's own in front: ``Invalid Error: Conversion Error: …``.
    Both languages show the first line, from its last kind of error on.
    """
    kind = re.compile(r"[A-Z][A-Za-z]*(?: [A-Z][A-Za-z]*)* Error: ")
    while (m := kind.match(line)) and kind.match(line, m.end()):
        line = line[m.end():]
    return f"\n{who} stopped the query as it ran: {line}"


# Past this many bytes of arguments the column lists go in a file instead:
# macOS allows a megabyte of arguments and environment together, and a table
# of sixty thousand columns passed it, failing in `subprocess` with "Argument
# list too long" before the engine saw a byte.
_WIDE = 100_000


def _call(args: list[str], pipeline: str) -> str:
    """The one place a process is started."""
    binary = _binary()
    given = args
    listing = None
    if sum(len(a.encode("utf-8")) for a in args) > _WIDE:
        args, listing = _columns_in_a_file(args)
    try:
        result = subprocess.run(
            [binary, *args],
            input=pipeline,
            capture_output=True,
            text=True,
        )
    except OSError as e:
        raise GodError(f"the engine at {binary} could not be started: {e.strerror}{_unset(binary)}") from None
    finally:
        if listing is not None:
            os.unlink(listing)
    # **An engine built before `--language` is asked again without it**
    # (2026-12-08). It refused the flag the binding added, so every verb
    # stopped on an option the reader never wrote. Without it, the engine
    # answers and a refusal's examples come in the text form. Only an engine
    # built by hand from an older tree meets this, because the package carries
    # its own.
    if result.returncode != 0 and "--language" in given and "`--language` is not an option" in result.stderr:
        at = given.index("--language")
        return _call(given[:at] + given[at + 2:], pipeline)
    if result.returncode != 0:
        # **An engine that stops with nothing to say is named** (round 15),
        # as R names it: `GOD_CLI=/usr/bin/false` raised a `GodError` whose
        # words were one blank line.
        if not result.stderr.strip():
            raise GodError(f"the engine at {binary} could not be started{_unset(binary)}")
        raise GodError("\n" + result.stderr.rstrip())
    # An assumption is not a failure and never stops anything, but it is never
    # silent either.
    if result.stderr.strip():
        _note(result.stderr.rstrip())
    return result.stdout


class GodNote(UserWarning):
    """What the grammar decided that the sentence did not say.

    **A note is a Python warning of its own kind** (2026-12-05), as a refusal
    is an exception of its own kind. It was printed, so nothing could silence
    it but taking all of standard output away, and a notebook showed it twice,
    once for each view of the table it asked for. A warning is what Python's
    own guidance names for something the caller can change to make it go
    away, and a note goes away when the sentence says what was assumed. R
    says the same thing with `message()`, and `suppressMessages` silences it
    there; here it is ``warnings.simplefilter("ignore", GodNote)``, or the
    same inside ``with warnings.catch_warnings():`` for one pipeline.

    **A blanket ``warnings.filterwarnings("ignore")`` hides notes too**
    (2026-12-06), and many notebooks begin with that line. Python follows
    the filter added last, so
    ``warnings.filterwarnings("always", category=GodNote)`` after it shows
    god's notes again, and every other warning stays hidden.

    Examples
    --------
    >>> import warnings
    >>> import pandas as pd
    >>> from god import *
    >>> from god import GodNote
    >>> marks = pd.DataFrame({"student": ["ann", "ann"], "question": ["q1", "q2"],
    ...                       "mark": [1, 2]})
    >>> with warnings.catch_warnings():
    ...     warnings.simplefilter("ignore", GodNote)
    ...     wide = collect(marks >> widen(name=col.question, value=col.mark))
    >>> wide
      student  q1  q2
    0     ann   1   2
    """

    __module__ = "god"


# The notebook machinery between a reader's line and god's own, which a note
# skips past to point at the line that showed the table.
#
# **`decorator` is part of it under IPython 8** (2026-12-06): its formatter
# calls through that package, so a note on a displayed pipeline pointed into
# `decorator/__init__.py` rather than at the cell, for every reader on
# Python 3.10, which IPython 9 does not support. IPython 9 calls directly.
_DISPLAY = ("IPython", "ipykernel", "decorator")

# **VS Code's terminal REPL puts a display hook of its own in front of
# Python's** (2026-12-06), from its startup file `pythonrc.py`, and a note on
# a displayed pipeline pointed at that file's line 88. A startup file runs as
# `__main__`, the reader's own module, so it is known by its file.
_DISPLAY_FILES = ("pythonrc.py",)


def _note(said: str) -> None:
    """One note, said as a `GodNote` warning at the reader's own line.

    **Said the way `warnings.warn` says one**, with the registry of the module
    the reader's line is in, so every filter a reader sets applies, and a line
    that says the same note again is treated as Python treats any warning. The
    frame is found rather than counted: a notebook shows a table from inside
    its own display code, and the first line outside god is then a line of
    IPython's, which is not where the pipeline was written.
    """
    import warnings

    frame = inspect.currentframe()
    first = None
    try:
        while frame is not None:
            top = _module_name(frame).partition(".")[0]
            if top != "god":
                first = first or frame
                if top not in _DISPLAY and os.path.basename(frame.f_code.co_filename) not in _DISPLAY_FILES:
                    break
            frame = frame.f_back
        frame = frame or first
        if frame is None:
            warnings.warn(said, GodNote)
            return
        reader = frame.f_globals
        module = reader.get("__name__", "<string>")
        warnings.warn_explicit(
            said,
            GodNote,
            frame.f_code.co_filename,
            frame.f_lineno,
            module=module if isinstance(module, str) else "<string>",
            registry=reader.setdefault("__warningregistry__", {}),
        )
    finally:
        del frame, first


def _unset(binary: str) -> str:
    """What to do about an engine that could not be started, by where it came
    from, as R says it.

    **Where `GOD_CLI` chose the engine, the fix is to unset it** (round 15):
    the warning before said it was used, as asked, and nothing after said it
    never answered. **Where the package carries it, the fix is to install the
    package again** (2026-12-09, owed since round 17): the refusal named the
    file and nothing to do about it. A build in a source tree is built again.
    One found on the PATH is the reader's own, and nothing is guessed about it.
    """
    if os.environ.get("GOD_CLI", "") == binary:
        return ". GOD_CLI names it: unset GOD_CLI to use the engine this package carries"
    here = Path(binary).resolve().parent
    if here == (Path(__file__).parent / "bin").resolve():
        return ". It is the engine this package carries: installing grammar-of-data again puts a working one back"
    if here.name == "release" and here.parent.name == "target":
        return ". It is a build in a source tree: build it again with `cargo build --release`"
    return ""


def _columns_in_a_file(args: list[str]) -> tuple[list[str], str]:
    """The same arguments, with every column list moved into a file.

    One list per line, which is what ``--columns-from`` reads. A name cannot
    break a line, because ``_column_name`` writes a newline in a name as
    ``%0A``.
    """
    import tempfile

    lists, rest = [], []
    items = iter(args)
    for arg in items:
        if arg == "--columns":
            lists.append(next(items))
        else:
            rest.append(arg)
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".columns",
                                     delete=False) as listing:
        listing.write("".join(f"{line}\n" for line in lists))
    return ["--columns-from", listing.name, *rest], listing.name


# What the engine is called on this machine.
#
# Windows is the only platform that spells it differently, and it spells it
# differently in three places at once: the copy ``setup.py`` packs into the
# wheel, the file a walk-up finds in ``target/release/``, and anything already on
# the PATH. So the name is decided once here rather than written out at each
# site. A per-site copy is how a Windows wheel installs perfectly and then cannot
# find the engine it just installed.
_EXE = "god-cli.exe" if os.name == "nt" else "god-cli"


def _binary() -> str:
    # The order is the contract, and R resolves in the same order. An explicit
    # ``GOD_CLI`` always wins. A source tree's own build outranks the bundled
    # copy, because the copy ``setup.py`` packs during a wheel build lingers
    # beside the source afterward, exactly as old as the last wheel — bundled
    # first is how a harness spends a day testing last week's engine. The
    # bundled engine is the installed package's answer; the working directory's
    # tree and the PATH come last, because neither has a reason to match this
    # copy of the binding. The walk-ups exist **because the message below names
    # `cargo build --release`**, and a message that names a fix the code then
    # ignores is worse than no message.
    named = os.environ.get("GOD_CLI", "")
    if named:
        # **A `GOD_CLI` that names no engine is refused, never passed over.** It
        # was skipped in silence until 0.2.4, so a reader who mistyped it got
        # the bundled engine and was never told the variable did nothing; and a
        # folder, which exists, was started and failed in Python's own words.
        if Path(named).is_dir():
            raise GodError(
                f"GOD_CLI is set to `{named}`, which is a folder, not the engine. "
                "Point it at the god-cli file inside, or unset it to use the engine "
                "this package carries"
            )
        if not Path(named).exists():
            raise GodError(
                f"GOD_CLI is set to `{named}`, and no file is there. Point it at a "
                "god-cli, or unset it to use the engine this package carries"
            )
        _say_named_version(named)
        return named

    beside_source = _walk_up(Path(__file__).resolve().parent)
    if beside_source:
        return beside_source

    bundled = Path(__file__).parent / "bin" / _EXE
    if bundled.exists():
        return str(bundled)

    beside_cwd = _walk_up(Path.cwd())
    if beside_cwd:
        return beside_cwd

    found = shutil.which(_EXE)
    if found:
        return found

    raise GodError(
        "the god engine was not found. Build it with `cargo build --release`, "
        "or point GOD_CLI at it"
    )


def _say_named_version(named: str) -> None:
    """An engine `GOD_CLI` names is used, and said once if it is another version.

    The install refuses one; at run time it is the reader's own choice, so it
    is honored, and a reader who set it a release ago is told once a session,
    not once a pipeline. Ruled 2026-10-28. **Once for each engine named**, not
    once for the session: a reader who points it somewhere else partway through
    is asked about the new one too.
    """
    import warnings

    from . import __version__

    checked = _state.setdefault("named_checked", set())
    if named in checked:
        return
    checked.add(named)
    # **An engine that cannot be started, or stops with nothing to say, is not
    # called too old** (round 16). The check read both as an engine too old to
    # say its version, and warned it was used, as asked, beside the refusal of
    # the call itself, which says it could not be started and how to stop
    # GOD_CLI naming it. That call speaks for them, as `_call` reads them.
    try:
        done = subprocess.run([named, "--version"], capture_output=True, text=True)
    except OSError:
        return
    if done.returncode != 0 and not done.stdout.strip() and not done.stderr.strip():
        return
    said = done.stdout
    version = said.strip().removeprefix("god-cli").strip() if said.startswith("god-cli") else ""
    if version == __version__:
        return
    which = f"god-cli {version}" if version else "an engine too old to say its version"
    warnings.warn(
        f"god: GOD_CLI is set to `{named}`, which is {which}, and this package is "
        f"{__version__}. It is used, as asked; an engine of another version answers "
        "with another grammar",
        stacklevel=_outside(),
    )


def _walk_up(start: Path) -> str | None:
    """``target/release/god-cli``, in this directory or any above it."""
    for directory in (start, *start.parents):
        candidate = directory / "target" / "release" / _EXE
        if candidate.exists():
            return str(candidate)
    return None


# -- finding the table ------------------------------------------------------


def _look_up(name: str, caller):
    """Find a frame in the scope that asked for it.

    **The frame is handed in rather than counted back to**, and that is not
    fussiness. This used to walk a fixed two frames — past itself and past the
    ``run`` that called it — which is correct exactly as long as nobody puts a
    function in between. Factoring the table lookup out so two callers could
    share it did put one in between, and every name went unfound. Passing the
    frame is how R's side has always done it, and it cannot come apart the same
    way.

    Locals first and then globals, which is the order Python itself resolves a
    name.
    """
    if caller is None:
        return None
    return caller.f_locals.get(name, caller.f_globals.get(name))


def _table_near(name: str, caller) -> str:
    """A table in the asking scope within two edits of `name`, or nothing.

    **The head table is looked up here, not by the engine**, so the engine's
    "Did you mean" never reaches it: `salse` was refused with `sales` one
    letter away in the same scope, and the reader was told to pass `salse`.
    """
    if caller is None:
        return ""
    # **Only a name that leads to a table is offered**, and a global a local
    # of the same name hides leads to the local: suggesting it sent the reader
    # to a list.
    hidden = caller.f_locals
    for scope in (hidden, caller.f_globals):
        for other, value in list(scope.items()):
            if scope is not hidden and other in hidden:
                continue
            if (isinstance(other, str) and other != name and not other.startswith("_")
                    and _near(other, name) and _is_table(value)):
                return other
    return ""


def _asked_from():
    """The frame that called the function calling this."""
    frame = inspect.currentframe()
    try:
        return frame.f_back.f_back
    finally:
        del frame


def _in_catalog(name: str):
    """A table the Spark session knows about, where one is running.

    **A name in parts is a table in a catalog and never a local variable**, so
    looking in the caller's scope for `main.sales.orders` was always going to
    fail. Where a session is up, it is asked. Where none is, this returns
    nothing and the caller reports the missing table as it always did.
    """
    session = _spark_running() if "." in name else None
    if session is None:
        return None
    try:
        return session.table(name)
    except Exception:
        return None


def _spark_running():
    """The Spark session that is up, or None.

    Nothing is imported to find out. `getActiveSession` on a pyspark that was
    never started would build one, and the cost of that is a JVM.
    """
    pyspark = sys.modules.get("pyspark.sql")
    if pyspark is None:
        return None
    try:
        return pyspark.SparkSession.getActiveSession()
    except Exception:
        return None


# -- describing a table -----------------------------------------------------


def _columns_of(frame) -> str:
    """A frame's columns, in the grammar's words.

    **This is the one thing the launcher knows that the grammar does not**: what
    the host calls a column's type. The mapping is deliberately coarse, because
    the grammar draws only the distinctions that change whether a sentence is
    legal, and a type it has no opinion about passes every test rather than
    failing them.
    """
    pairs = []
    for name, kind in zip(_names(frame), _kinds(frame)):
        pairs.append(f"{_column_name(name)}:{kind}")
    # A table with no columns is described as one, and the grammar refuses it
    # by name. This refused it in words of its own, and R sent it on and got
    # the engine's usage text, so the two languages disagreed about one table.
    return ",".join(pairs)


# Written as `%XX` in a column's name: the characters the list is built from,
# `%` itself, and every space, which the engine would otherwise trim. R's half
# writes the same.
_ENCODED = (("%", "%25"), (",", "%2C"), ("=", "%3D"), (":", "%3A"),
            (" ", "%20"), ("\t", "%09"), ("\n", "%0A"), ("\r", "%0D"))


def _column_name(name: str) -> str:
    """A column's name as ``--columns`` carries it, whole.

    Without it ``price (USD, net)`` was cut at its comma, and a column called
    `` revenue``, from a header written ``id, revenue``, lost its space and was
    checked as ``revenue``: the sentence passed the check and failed in the
    engine.
    """
    for char, code in _ENCODED:
        name = name.replace(char, code)
    return name


def _names(frame) -> list[str]:
    return [str(c) for c in frame.columns]


def _kinds(frame) -> list[str]:
    # Spark says what a column holds as a word rather than as a dtype object,
    # and asking it the pandas way gives a Column with no `dtype` at all. That
    # would answer `unknown` for every column, which agrees with every rule and
    # so turns off the type checking rather than failing.
    if _is_spark(frame):
        return [_god_type_named(kind) for _, kind in frame.dtypes]
    from .connection import _There

    # The database's own kinds, asked as the table was opened.
    if isinstance(frame, _There):
        return frame.kinds
    kinds = []
    for column in frame.columns:
        kind = _god_type(frame[column])
        if _is_empty(frame[column]):
            kind = "empty-number" if kind.endswith("number") else "empty-text"
        kinds.append(kind)
    return kinds


# A whole number held in fewer than 64 bits, and one of 64 that has nothing below
# 0, in the words pandas, polars, DuckDB and Spark have for them. The engine works
# with one as with any number, and needs to know which they are for the query it
# writes when a number does not fit (`_wide_where_it_stops`).
_NARROW = re.compile(
    r"(u?int(8|16|32)|uint64|byte|short|int|integer|tinyint|smallint"
    r"|utinyint|usmallint|uinteger|ubigint)\b", re.IGNORECASE)


def _number(kind: str) -> str:
    return "narrow-number" if _NARROW.match(kind) else "number"


def _god_type_named(kind: str) -> str:
    """A type the host names in a word, in the grammar's words."""
    kind = kind.lower()
    # A list of numbers is not a number, and neither is a length of time.
    if kind.endswith("]") or kind.startswith("interval"):
        return "unknown"
    # A timestamp carries a time and a date does not; `hour` is the one word
    # that depends on the difference. Both still answer to `kind is "date"`.
    if kind.startswith("timestamp") or kind.startswith("datetime"):
        return "timestamp"
    if kind.startswith("date"):
        return "date"
    if kind.startswith("bool"):
        return "truth"
    if any(kind.startswith(k) for k in ("int", "long", "short", "byte", "float",
                                        "double", "decimal", "bigint", "smallint",
                                        "tinyint", "real", "numeric", "hugeint", "uint",
                                        "uhugeint", "ubigint", "usmallint", "utinyint")):
        return _number(kind)
    # A table in SQL Server has its own names for text: `MSSQL_NVARCHAR(20)`.
    kind = kind.removeprefix("mssql_")
    if kind.startswith(("string", "varchar", "char", "text", "enum", "uuid", "nvarchar", "nchar")):
        return "text"
    return "unknown"


def _god_type(column) -> str:
    kind = str(getattr(column, "dtype", "")).lower()
    if kind == "object":
        return _held(column)
    # **A categorical is described by the values it holds** (2026-12-08), as
    # `_categories_as_values` hands it to the engine. A pandas one of numbers
    # was called text, so `* 2` was refused and `upper` reached DuckDB; a
    # polars one was called unknown, so `kind is "text"` passed over it.
    if kind == "category":
        return _god_type(column.dtype.categories)
    if kind.startswith(("categorical", "enum")):
        return "text"
    # **Arrow names what is inside a column too** (2026-12-24), as polars does. Its
    # categories are `dictionary<values=string, indices=int32>`, and a list is
    # `list<item: int64>`: both were called numbers, for the `int` in them.
    if kind.startswith("dictionary<values="):
        return _god_type_named(kind.removeprefix("dictionary<values=").partition(", indices=")[0])
    if kind.startswith(("list", "large_list", "fixed_size_list", "array", "struct", "map", "month_day",
                        "run_end")):
        return "unknown"
    # pandas spells a timestamp column `datetime64[...]`.
    if "datetime" in kind or "timestamp" in kind:
        return "timestamp"
    if "date" in kind:
        return "date"
    if "bool" in kind:
        return "truth"
    if any(k in kind for k in ("int", "float", "decimal", "double")):
        return _number(kind)
    if any(k in kind for k in ("str", "object", "category", "utf8")):
        return "text"
    return "unknown"


def _held(column) -> str:
    """What a column of Python objects holds, read from its values.

    **pandas has no date type, and a column of `datetime.date` is how a pandas
    reader holds plain dates.** It arrives as `object`, which this described as
    text, while DuckDB read the same values as dates: so `year()` was refused
    on a column the query would have answered, and `kind is "date"` matched
    nothing, where R's `Date` answered both. pandas' own inference reads the
    values the way DuckDB does, kind for kind, measured 2026-10-27, so the
    grammar is told what the engine will see.
    """
    from pandas.api.types import infer_dtype

    held = infer_dtype(column, skipna=True)
    if held == "date":
        return "date"
    if held in ("datetime", "datetime64"):
        return "timestamp"
    if held == "boolean":
        return "truth"
    if held in ("integer", "floating", "mixed-integer-float", "decimal"):
        return "number"
    return "text"


# -- one connection, reused -------------------------------------------------

_state: dict = {}


def _check_duckdb(version: str) -> None:
    """DuckDB before 2.0 is refused, in the words R's twin uses.

    **An installer holds a new install to it, and nothing holds an old one.**
    DuckDB 1.5.5 answered a `take_last` over a PostgreSQL table with no rows and
    no error (2026-12-23), so an old one is told of and not run on.
    """
    if int(version.partition(".")[0]) < 2:
        raise GodError(
            f"god needs DuckDB 2.0 or later, and this Python has {version}. Run "
            "`pip install --upgrade duckdb` in a terminal, and then start Python again"
        )


def _connection():
    """One connection, reused.

    Opening one per pipeline is real work for a query that takes a millisecond.
    The engine holds no state between pipelines — the tables are registered and
    unregistered around each one — so there is nothing for a shared connection to
    leak.
    """
    import duckdb

    if "connection" not in _state:
        _check_duckdb(duckdb.__version__)
        connection = duckdb.connect()
        # **A time comes back in UTC, whatever the machine is set to**, as it
        # does in R. The driver answers a zoned timestamp in the connection's
        # zone, which defaults to the machine's, so one sentence over one
        # table printed a different wall clock on every machine and a
        # different one again in R. Ruled 2026-10-27. The setting needs the
        # driver's time-zone extension, which Python's driver carries and R's
        # does not; R's answers in UTC without it.
        try:
            connection.execute("SET TimeZone = 'UTC'")
        except Exception:
            pass
        _state["connection"] = connection
    return _state["connection"]
