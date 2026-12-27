"""How a table's rows go to DuckDB, and how an answer's come back.

**The engine says how little of each is needed, and this module does it.** Which columns the query
reads, which of the reader's own rows the answer is made of and what a row's place is called are
lines above the query (``god-core/src/places.rs``), so no rule about any of it is written here.
R's half is ``rows.R``.

**What took the time was not the question.** DuckDB groups a million rows in 3 ms, and to hand it
every column a table has took longer than that (2026-12-26).
"""

from __future__ import annotations

# What the engine writes above a query for ``--places``, and the query.


class _Asked:
    """What the engine wrote: the query as ``sql``, and what it asks of Python.

    ``read`` is the columns the query reads, for each table, or ``None`` where it reads them all.
    ``keys`` is those of them that are text whose letters it never reads, for each table: with each,
    whether every row is put in order by it, and the columns that make a group together with it.
    ``text`` is the answer's columns that hold one of those, each with its table and its name there.
    ``place`` is what each table's rows are to be numbered under. ``columns`` is the answer's, each
    with the table and the column of the reader's own that it is, or ``None`` for one the query
    holds; there is no list where the query holds the whole answer. ``placed`` is whether the rows
    of the answer came in any order, for Python to put in that of their places. ``sorted`` is the
    first table's columns that the first ``sort`` goes by, each with whether it is descending, where
    a query told that the rows stand so is a shorter one.
    """

    __slots__ = ("sql", "read", "keys", "text", "place", "columns", "placed", "sorted")

    def __init__(self, said: str):
        head, gap, query = said.partition("\n\n")
        self.sql, self.read, self.keys, self.text, self.place, self.columns, self.placed, self.sorted = said, None, {}, {}, {}, None, False, []
        if not gap or not said.startswith("read\t"):
            return
        lines = [[_as_named(piece) for piece in line.split("\t")] for line in head.split("\n")]
        self.sql = query
        self.read = {name: columns for what, name, *columns in lines if what == "read"}
        for what, name, *rest in lines:
            if what == "key":
                self.keys.setdefault(name, {})[rest[0]] = (rest[1] == "rows", rest[2:])
        self.text = {name: tuple(own) for what, name, *own in lines if what == "text"}
        self.place = {name: number for what, name, *rest in lines if what == "place" for number in rest}
        self.columns = [(name, tuple(came) or None) for what, name, *came in lines if what in ("own", "made")] or None
        self.placed = ["order", "place"] in lines
        for what, _, *rest in lines:
            if what == "sorted":
                self.sorted = [(column, way == "descending") for column, way in zip(rest[::2], rest[1::2])]


def _as_named(said: str) -> str:
    """A name that the engine wrote on a line of its own, as it was."""
    return said.replace("%0D", "\r").replace("%0A", "\n").replace("%09", "\t").replace("%25", "%")


# -- in ------------------------------------------------------------------------

# The kinds of a pandas column that an answer gives back as they went in, whatever rows it
# keeps, so that the answer can take the column from the reader's table (2026-12-25).
_WITH_A_HOLE = frozenset(["float32", "float64", *(f"datetime64[{unit}]" for unit in ("s", "ms", "us", "ns"))])
_OWN = _WITH_A_HOLE | {"bool", *(f"{sign}int{bits}" for sign in ("", "u") for bits in (8, 16, 32, 64))}


def _own(frame, joined: bool = False, objects: bool = True) -> list[bool]:
    """Which columns of a pandas table its answer can take from it, one truth for each.

    **An answer made of rows the reader already holds does not have to be sent back.** A
    column added to a million rows took 20 ms when the engine answered with the whole table
    and 6 when it answered with the new column (2026-12-25). Which columns of an answer those
    are is the engine's to say. This says only which kinds come back as they went in, and a
    column of any other kind is answered by the query.

    **Python objects are how pandas 2 keeps text**, so there a column of them comes back too, once
    `_only_text` has seen what is in it. ``objects`` says not to count on that.

    **A period and an interval are kinds DuckDB cannot read at all**, so one that a sentence leaves
    alone is taken from the table, and never sent (2026-12-27).

    A ``joined`` table's row can be one with no partner, where its columns hold nothing. pandas has
    another kind for a whole number or a truth then, so the query answers with those.

    A polars or Arrow table gives none back, because its answer is a pandas one.
    """
    import pandas

    if not isinstance(frame, pandas.DataFrame) or not all(isinstance(c, str) for c in frame.columns):
        return []
    kinds = _WITH_A_HOLE if joined else _OWN
    if objects and _text_kept() == "objects":
        kinds = kinds | {"object"}
    return [str(kind) in kinds or isinstance(kind, (pandas.CategoricalDtype, pandas.PeriodDtype, pandas.IntervalDtype))
            or isinstance(kind, pandas.StringDtype) and kind.na_value is not pandas.NA for kind in frame.dtypes]


def _only_text(asked: _Asked, tables: dict) -> bool:
    """Whether every column of Python objects that an answer is to take from a table holds text, and
    nothing else. A number or a date in one is given back by the query as the engine reads it."""
    from pandas.api.types import infer_dtype

    own = {came for _, came in asked.columns or () if came is not None}
    return all(tables[table][name].dtype != object or infer_dtype(tables[table][name], skipna=True) == "string" for table, name in own)


def _handed(frame, columns=None, number=None, keys=None, texts=None, known=None):
    """The table in the form DuckDB scans fastest, with the columns the query reads and no other,
    and each row's place in one called ``number`` where the query asks for it.

    **DuckDB reads a pandas table where it lies**, its numbers, its times and its text, and copies
    none of them. So a table goes as it is. Before 2.0 it walked pandas' own text value by value, and
    a table with any went as Arrow's, where a length of time stopped the query and a time in a zone
    lost its zone (2026-12-26). A table with a column of Arrow's own kinds still goes as Arrow's.

    **Text whose letters the query never reads goes by number where that is sooner** (2026-12-26),
    numbered in the order of its letters, so that DuckDB finds two alike or puts one first as it
    would by them. What the numbers of each such column stand for is left in ``texts``, and those that
    were made already are in ``known``.
    """
    try:
        import pandas
    except ImportError:
        pandas = None
    if pandas is None or not isinstance(frame, pandas.DataFrame):
        if type(frame).__module__.startswith("polars"):
            import polars

            if columns is not None:
                frame = frame.select(columns)
            return frame if number is None else frame.with_columns(polars.Series(number, _places(len(frame))))
        return frame

    at = {}
    for i, name in enumerate(frame.columns):
        at.setdefault(str(name), i)
    given = {name: frame.iloc[:, at[name]] for name in (at if columns is None else columns)}
    numbers = _numbered(given, keys, known or {}) if keys and len(frame) > _LONG else {}
    held = {name: numbers[name][0] if name in numbers else _plain(column) for name, column in given.items()}
    if numbers:
        texts.update({name: said for name, (_, said) in numbers.items()})
    if any(isinstance(column.dtype, pandas.ArrowDtype) for column in held.values()):
        try:
            import pyarrow

            made = {name: _as_arrow(column) for name, column in held.items()}
            if number is not None:
                made[number] = pyarrow.array(_places(len(frame)))
            return pyarrow.table(made)
        except Exception:
            pass
    if number is None and len(held) == len(frame.columns) and all(held[name] is given[name] for name in held):
        return frame
    table = pandas.DataFrame(held, index=frame.index, copy=False)
    if number is not None:
        table[number] = _places(len(frame))
    return table


# Past how many rows text is looked at for whether it can go by number, how many of them are, and
# how many different texts are too many to gain by it.
_LONG, _LOOK, _DIFFERENT = 50_000, 2_000, 10_000


def _stand_in_order(frame, keys, numbers: dict) -> bool:
    """Whether every row stands where a ``sort`` by these columns would put it.

    A table with days in it mostly stands in the order of its days already. To see that of a million
    rows takes a tenth of a millisecond for a number and three for a text, and to sort them twenty.
    A few of the rows are looked at first, which is enough to say no of a table in another order. A
    missing value says no. The numbers of a text column are left in ``numbers``, for `_numbered`.
    """
    import numpy

    def stand(taken, numbers) -> bool:
        # Which rows the columns before left level with the one after them.
        level = None
        for name, descending in keys:
            values = _in_numbers(taken(_column(frame, name)), numbers, name)
            if values is None:
                return False
            before, after = (values[1:], values[:-1]) if descending else (values[:-1], values[1:])
            fine = before <= after
            if not (fine if level is None else fine | ~level).all():
                return False
            level = before == after if level is None else level & (before == after)
        return True

    if len(frame) <= _LONG:
        return False
    few = numpy.linspace(0, len(frame) - 9, 7, dtype="int64")
    return all(stand(lambda column: column[at : at + 9], {}) for at in few) and stand(lambda column: column, numbers)


def _column(frame, name: str):
    """A column by its name in the sentence, whatever kind of name the table has for it."""
    at = [str(column) for column in frame.columns].index(name)
    return frame.iloc[:, at] if hasattr(frame, "iloc") else frame[name]


def _in_numbers(column, numbers: dict, name: str):
    """A column's values as numbers in the order the engine has them in, or ``None`` where one is
    missing or they are of another kind. Those of a text column are kept in ``numbers``.

    A length of time is of another kind: the engine rounds it, and two that differ can be level there.
    """
    kinds = "iufMb"
    if type(column).__module__.startswith("polars"):
        values = None if column.null_count() else column.to_numpy()
    elif column.dtype.kind == "M" and _in_zone(column.dtype):
        values = column.dt.tz_convert(None).to_numpy()
    elif column.dtype.kind in kinds:
        # A kind that may hold nothing gives Python's own numbers before pandas 2.2, unless told.
        held = getattr(column.dtype, "numpy_dtype", None)
        values = column.to_numpy() if held is None else None if column.isna().any() else column.to_numpy(dtype=held)
    else:
        numbers[name] = _by_number(column)
        values = numbers[name] and numbers[name][0].to_numpy()
    # Where one is missing, pandas' own numbers come as Python's.
    return values if values is not None and values.dtype.kind in kinds else None


def _in_zone(kind) -> bool:
    """Whether a kind of time has a zone. It is asked of the kind and not of the column: Arrow's
    kind of a day has none, and pandas stops where a column of it is asked."""
    return getattr(getattr(kind, "pyarrow_dtype", kind), "tz", None) is not None


def _numbered(given: dict, keys: dict, known: dict) -> dict:
    """The columns that go by number, each with what its numbers stand for: ``known`` holds those
    that were numbered already.

    **To find a text's number takes time too**, about 3 ms for a million rows, and a few groups are
    made in as much. It is worth it where every row is put in order, or every one of many groups:
    588,000 of them took 55 ms by their text and 23 so (2026-12-26). Whether there are many is a
    look at some of the rows. A text alone never makes many, and a category has its numbers already.
    """
    import pandas

    found, looks = {name: known[name] for name in keys if known.get(name)}, {}
    for name, (every_row, beside) in keys.items():
        if name in known:
            continue
        column = given[name]
        many = every_row or isinstance(column.dtype, pandas.CategoricalDtype) or beside and _differ([given[c] for c in (name, *beside)], looks) > 0.95
        if many:
            numbers = _by_number(column, looks)
            if numbers is not None:
                found[name] = numbers
    return found


def _differ(columns, looks: dict) -> float:
    """How many of the rows looked at are different in these columns, as a part of them all.

    Nineteen of twenty are where there are 20,000 groups of one size. ``looks`` keeps what was seen
    of each column.
    """
    import numpy

    seen = 0
    for column in columns:
        if id(column) not in looks:
            looks[id(column)] = _look(column)
        _, seen = numpy.unique(seen * (looks[id(column)].max() + 1) + looks[id(column)], return_inverse=True)
    return (seen.max() + 1) / len(seen)


def _look(column):
    """Which of the rows looked at are alike in this column, as one number for each different value.

    The rows are spread over all of them and never the same distance apart: of a table with a row
    for each hour, every 24th would all be of one.
    """
    import numpy
    import pandas

    some = column.iloc[(numpy.arange(_LOOK) * 0.6180339887498949 % 1 * len(column)).astype("int64")]
    try:
        return pandas.factorize(some)[0].astype("int64") + 1
    # A value that is a list is one that pandas cannot tell from another. Arrow's own lists, its
    # structs and some of its dictionaries raise the other two.
    except (TypeError, ValueError, NotImplementedError):
        return numpy.zeros(_LOOK, dtype="int64")


def _by_number(column, looks=None):
    """The number of each text in a column, numbered in the order of their letters, and the texts in
    that order. ``None`` where it holds none, or too many different ones to gain by it.
    """
    import numpy
    import pandas

    if isinstance(column.dtype, pandas.CategoricalDtype):
        texts = list(column.dtype.categories)
        if len(texts) > _DIFFERENT or not all(isinstance(text, str) for text in texts):
            return None
        pieces = [column.cat.codes.to_numpy()]
    elif isinstance(column.dtype, pandas.StringDtype) and column.dtype.storage == "pyarrow" and len(column):
        import pyarrow
        from pyarrow import compute

        # As many as this differ where there are 10,000 texts.
        if len(column) > _LOOK and _differ([column], {} if looks is None else looks) > 0.91:
            return None
        coded = pyarrow.chunked_array(_on_cores(compute.dictionary_encode, _in_pieces(column.array.__arrow_array__(), 2 * _PIECE)))
        coded = coded.unify_dictionaries()
        texts = coded.chunk(0).dictionary.to_pylist()
        if len(texts) > _DIFFERENT:
            return None
        pieces = [piece.indices.fill_null(-1).to_numpy() for piece in coded.chunks]
    else:
        return None
    if not texts:
        return None
    order = sorted(range(len(texts)), key=texts.__getitem__)
    # What is missing is -1, in and out, and is found at the end.
    becomes = numpy.empty(len(texts) + 1, dtype="int16")
    becomes[order] = numpy.arange(len(texts), dtype="int16")
    becomes[-1] = -1
    numbers = numpy.concatenate(_on_cores(becomes.take, pieces))
    missing = numbers < 0
    if missing.any():
        numbers = pandas.arrays.IntegerArray(numbers, missing)
    return pandas.Series(numbers, index=column.index, copy=False), [texts[i] for i in order]


def _in_letters(numbers, texts):
    """A column of an answer that holds the numbers of text, as the text they stand for."""
    import pyarrow
    from pyarrow import compute

    texts = pyarrow.array(texts, type=pyarrow.large_string())
    return pyarrow.chunked_array(_on_cores(lambda piece: compute.take(texts, piece), _in_pieces(numbers, _PIECE)), type=texts.type)


def _in_pieces(column, rows: int) -> list:
    """An Arrow column in pieces of ``rows`` rows or fewer, for a core each."""
    return [chunk.slice(start, rows) for chunk in getattr(column, "chunks", [column]) for start in range(0, len(chunk), rows)]


def _on_cores(one, many) -> list:
    """What ``one`` makes of each of ``many``, on as many cores as there are up to eight."""
    if len(many) < 2:
        return [one(it) for it in many]
    import os
    from concurrent.futures import ThreadPoolExecutor

    with ThreadPoolExecutor(min(8, os.cpu_count() or 1)) as cores:
        return list(cores.map(one, many))


def _places(rows: int):
    """Each row's place in its table. Half as wide, they are sorted in half the time."""
    import numpy

    return numpy.arange(rows, dtype="int32" if rows < 1 << 31 else "int64")


def _as_arrow(column):
    """A pandas column as Arrow keeps one.

    A fraction of 16 bits and a decimal of 256 are made ordinary fractions (2026-12-24). DuckDB has
    no kind for either, and R's ``arrow`` makes the same of both.
    """
    import pyarrow

    made = pyarrow.array(column, from_pandas=True)
    if pyarrow.types.is_float16(made.type) or pyarrow.types.is_decimal256(made.type):
        made = made.cast(pyarrow.float64())
    return made


def _plain(column):
    """A pandas column that DuckDB would read as another kind than it holds, as what it holds.

    **DuckDB reads a pandas categorical as an ENUM, and orders an ENUM by its categories** (found
    2026-12-08), where the grammar has no opinion about a fixed set of values and sorts them by their
    letters. So the values go over as themselves, in R too. Holes stay holes.

    **It reads an ``object`` column of ints as a 32-bit integer**, so one with a hole came back
    ``Int32`` while every other whole number in a table came back 64-bit, measured on 2026-10-28.
    Handed over as ``Int64``, which is what pandas itself makes of whole numbers with a hole, it
    comes back as it went in.

    **And a ``float64`` column with nothing in it as numbers**, which it would not put beside text. An
    ``object`` one it reads as a column of no kind. What comes back is made ``float64`` again by
    `_as_it_came`.
    """
    import pandas

    kind = column.dtype
    if isinstance(kind, pandas.CategoricalDtype):
        try:
            column = column.astype(kind.categories.dtype)
        except (TypeError, ValueError):
            column = column.astype(object)
        kind = column.dtype
    if kind == object:
        from pandas.api.types import infer_dtype

        # One value first, so that a column of text is not read to its end. What is missing is a
        # fraction that is not a number, or one of pandas' own words for it, and none of them a list.
        first = next((value for value in column.array if value is not None and value is not pandas.NA
                      and value is not pandas.NaT and not (isinstance(value, float) and value != value)), None)
        if hasattr(first, "__index__") and infer_dtype(column, skipna=True) == "integer":
            return column.astype("Int64")
    elif kind == "float64" and _is_empty(column):
        return pandas.Series([None] * len(column), index=column.index, dtype=object)
    return column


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
    if kind == "float64" and len(column) and (first := column.array[0]) == first:
        return False
    return bool(len(column) == 0 or column.iloc[:1].isna().all()) and bool(column.isna().all())


# -- out -----------------------------------------------------------------------

# The kinds that come back through Arrow exactly as DuckDB's own `.df()` gives them, a
# hole and an empty answer included. `test_basic.py` compares every one. A UUID, an ENUM
# and a BIT do not, so an answer that holds one takes the old road whole.
#
# With each, the numpy kind that a column of it is read into without DuckDB. `None` is one
# that DuckDB makes: a total of whole numbers or a decimal as a fraction, a time of day as an
# object, a time in a zone. `VARCHAR` is text, which has a road of its own.
_ALIKE = {
    "BOOLEAN": "bool", "TINYINT": "int8", "SMALLINT": "int16", "INTEGER": "int32", "BIGINT": "int64", "HUGEINT": None,
    "UTINYINT": "uint8", "USMALLINT": "uint16", "UINTEGER": "uint32", "UBIGINT": "uint64",
    "FLOAT": "float32", "DOUBLE": "float64", "DECIMAL": None, "VARCHAR": None, "DATE": "datetime64[us]", "TIME": None,
    "TIMESTAMP": "datetime64[us]", "TIMESTAMP_S": "datetime64[s]", "TIMESTAMP_MS": "datetime64[ms]", "TIMESTAMP_NS": "datetime64[ns]",
    "TIMESTAMP WITH TIME ZONE": None,
}


def _rows(connection, query: str):
    """The answer to a query, as pandas."""
    import pandas

    return pandas.DataFrame(_columns(connection, query)[0], copy=False)


def _columns(connection, query: str, places=(), rows=None, texts=None) -> tuple[dict, dict]:
    """The columns of a query's answer, by name, and those of them that are places.

    **`.df()` makes every text value again, one by one**, and that was most of what a
    long answer cost (2026-12-25): a million rows with two columns of text took 86 ms, 16
    this way. pandas 3 keeps text the way Arrow does, so a column of it can be handed over
    as it lies, and for pandas 2 Arrow makes each different text once. **And a column of numbers is written once, where it is to stay** (2026-12-26).
    Arrow's own conversion gives a whole number beside a hole as a fraction and a date in
    other units, each a change in what a sentence answers with, so a hole is noted beside
    the numbers, as DuckDB does. What is in neither way is read out of the answer by `.df()`.

    ``places`` names the columns that say where a row stood in the reader's tables, and has -1 for
    a row that is in none. Where the first table has ``rows`` rows, the answer's came in any
    order, and are put in that of the places here. ``texts`` is what the numbers of a column stand
    for, for each that holds the numbers of text.
    """
    import numpy
    import pandas

    asked = connection.sql(query)
    kinds = [str(kind).partition("(")[0] for kind in asked.types]
    names = asked.columns
    places = [name for name in places if name in names]
    texts = texts or {}
    if not _ALIKE.keys() >= set(kinds) or _text_kept() is None:
        answer = (asked if rows is None else asked.order(_by(places))).df()
        for name, said in texts.items():
            text = numpy.append(numpy.array(said, dtype=object), None)[_whole(answer[name])]
            answer[name] = pandas.Series(text, dtype=object if (text == None).all() else pandas.Series(["a"]).dtype)  # noqa: E711
        return {name: answer[name] for name in names if name not in places}, {name: _whole(answer[name]) for name in places}
    held = asked.to_arrow_table()
    to = None
    if rows is not None:
        to = _where_each_goes(_numbers(held.column(places[0]), "int32"), rows)
        if to is _SHARED:
            held, to = connection.from_arrow(held).order(_by(places)).to_arrow_table(), None
    at = {name: _numbers(held.column(name), "int32", to, none=-1) for name in places if to is None or len(to) < rows or name != places[0]}
    if len(at) < len(places):
        # Each row of the table stands in its place now.
        at[places[0]] = numpy.arange(rows, dtype="int32")
    rest = [i for i, kind in enumerate(kinds) if _ALIKE[kind] is None and kind != "VARCHAR"]
    others = connection.from_arrow(held.select(rest)).df() if rest else {}
    back = None

    def column(i):
        nonlocal back
        text = names[i] in texts or kinds[i] == "VARCHAR"
        if _ALIKE[kinds[i]] is not None and not text:
            return _numbers(held.column(i), _ALIKE[kinds[i]], to)
        if text:
            made = held.column(i)
            # DuckDB gives a column with no text in it no kind of its own.
            if made.null_count == len(made):
                return pandas.Series([None] * len(made), dtype=object)
            made = (_in_letters(made, texts[names[i]]) if names[i] in texts else made).to_pandas()
        else:
            made = others[names[i]]
        if to is None:
            return made
        if back is None:
            back = numpy.empty(len(to), dtype="int32")
            back[to] = numpy.arange(len(to), dtype="int32")
        return _picked([(made, back)])[0]

    return {name: column(i) for i, name in enumerate(names) if name not in at}, at


def _by(places) -> str:
    """The order of the places, as DuckDB says one: a row with none last."""
    return ", ".join('"{}" NULLS LAST'.format(name.replace('"', '""')) for name in places)


def _whole(column):
    """A column of places as numpy's whole numbers, -1 where there is none."""
    return column.fillna(-1).to_numpy(dtype="int32")


# What `_where_each_goes` says where the first table's places do not settle it.
_SHARED = object()


def _where_each_goes(at, rows: int):
    """Where each row of an answer goes so that they stand as they did in a table of ``rows`` rows,
    or ``None`` where they do already.

    **To write each row where it goes is one pass over the answer**, where to sort a million took
    DuckDB 4 ms more than the question (2026-12-26). It needs every row to have a place of its own:
    one that a join gave two partners is `_SHARED`, and the answer is sorted.
    """
    import numpy

    if (at[1:] > at[:-1]).all():
        return None
    # numpy writes by numbers of 64 bits, and would make these ones again for each column.
    at = at.astype("intp")
    if len(at) < rows // 64:
        order = at.argsort()
        if (numpy.diff(at[order]) == 0).any():
            return _SHARED
        to = numpy.empty(len(at), dtype="intp")
        to[order] = numpy.arange(len(at))
        return to
    taken = numpy.zeros(rows, dtype=bool)
    taken[at] = True
    held = numpy.count_nonzero(taken)
    if held != len(at):
        return _SHARED
    return at if held == rows else (numpy.cumsum(taken, dtype="intp") - 1)[at]


def _numbers(column, kind: str, to=None, none=None):
    """An Arrow column of numbers, truths or times in numpy's own ``kind``, each value at the place
    ``to`` says, and ``none`` where there is none.

    Written into memory of its own. Arrow's is not to be written to, and pandas would refuse to
    change a value of the answer.
    """
    import numpy

    out = numpy.empty(len(column), dtype=kind)
    holes = numpy.empty(len(column), dtype=bool) if column.null_count and none is None and out.dtype.kind in "biu" else None
    end = 0
    for piece in column.chunks:
        here = slice(end, end + len(piece))
        end = here.stop
        if to is not None:
            here = to[here]
        if holes is not None:
            holes[here] = piece.is_null().to_numpy(zero_copy_only=False)
            piece = piece.fill_null(False if out.dtype == bool else 0)
        elif none is not None and piece.null_count:
            piece = piece.fill_null(none)
        out[here] = piece.to_numpy(zero_copy_only=False)
    if holes is None:
        return out
    import pandas

    return (pandas.arrays.BooleanArray if out.dtype == bool else pandas.arrays.IntegerArray)(out, holes)


def _text_kept() -> str | None:
    """How this pandas keeps text, where Arrow writes it the same: ``"arrow"`` is pandas 3, as Arrow
    does, and ``"objects"`` pandas 2, as Python's own. ``None`` is any other way, or no pyarrow."""
    global _TEXT_KEPT
    if _TEXT_KEPT is _NOT_ASKED:
        try:
            import pandas
            import pyarrow  # noqa: F401

            kind = pandas.Series(["a"]).dtype
            _TEXT_KEPT = "objects" if kind == object else "arrow" if getattr(kind, "storage", None) == "pyarrow" else None
        except ImportError:
            _TEXT_KEPT = None
    return _TEXT_KEPT


_NOT_ASKED = object()
_TEXT_KEPT = _NOT_ASKED


def _answer(connection, query: str, asked: _Asked, tables: dict, source: str, texts=None):
    """The answer to a query over tables that Python holds: what the query made, and the columns
    that are the reader's own, from the rows it named. ``texts`` is what the numbers of each table's
    text stand for, where it went by number."""
    import numpy
    import pandas

    said = {name: texts[table][column] for name, (table, column) in asked.text.items() if column in texts.get(table, {})} if texts else {}
    if asked.columns is None:
        return pandas.DataFrame(_columns(connection, query, texts=said)[0], copy=False)
    own = [came for _, came in asked.columns if came is not None]
    made, at = _columns(connection, query, asked.place.values(), len(tables[source]) if asked.placed else None, said)

    frame, first = tables[source], at[asked.place[source]]
    # Every row in its place: pandas 3 shares such a column until one of the two is changed.
    shared = [came for came in own if came[0] == source]
    if pandas.__version__ < "3" or len(first) != len(frame) or not numpy.array_equal(first, numpy.arange(len(first))):
        shared = []
    wanted = [came for came in dict.fromkeys(own) if came not in shared]
    held = dict(zip(wanted, _picked([(tables[table][name], at[asked.place[table]]) for table, name in wanted])))
    if shared:
        plain = isinstance(frame.index, pandas.RangeIndex) and frame.index.start == 0 and frame.index.step == 1
        held |= {came: frame[came[1]] if plain else frame[came[1]].reset_index(drop=True) for came in shared}

    def column(name, came):
        if came is None:
            return made[name]
        column = held[came]
        # A column with no text in it is one of no kind, as DuckDB gives it.
        if isinstance(column.dtype, pandas.StringDtype) and pandas.isna(column[:1]).all() and column.isna().all():
            return pandas.Series([None] * len(column), dtype=object)
        return column

    return pandas.DataFrame({name: column(name, came) for name, came in asked.columns}, copy=False)


# How many rows one core picks at a time.
_PIECE = 1 << 16


def _picked(wanted: list) -> list:
    """The rows of some pandas columns, each at the places it comes with, and nothing where one is -1.

    **In pieces, on as many cores as there are up to eight** (2026-12-25). To pick a
    million rows of eight columns in another order took pandas 31 ms on one core, because
    every value is fetched from another part of memory, and it was more than half of a
    `sort`. numpy and Arrow each let go of Python while they fetch.
    """
    import numpy
    import pandas

    piece = _PIECE
    count = len(wanted[0][1]) if wanted else 0
    none = {id(at): bool(len(at)) and at.min() < 0 for _, at in wanted}

    def plainly(column, at):
        if none[id(at)] or not isinstance(column.dtype, numpy.dtype):
            return column.array.take(at, allow_fill=none[id(at)], fill_value=None)
        return column.to_numpy().take(at)

    if count <= piece:
        return [plainly(column, at) for column, at in wanted]
    import os
    from concurrent.futures import ThreadPoolExecutor

    starts = range(0, count, piece)
    with ThreadPoolExecutor(min(8, os.cpu_count() or 1)) as cores:

        def numbers(values, at):
            out = numpy.empty(count, dtype=values.dtype)

            def one(s):
                here = at[s:s + piece]
                values.take(here, None, out[s:s + piece], "clip")
                if none[id(at)]:
                    out[s:s + piece][here < 0] = None if out.dtype == object else numpy.array("NaT" if out.dtype.kind == "M" else "nan", dtype=out.dtype)

            asked = [cores.submit(one, s) for s in starts]
            return lambda: ([each.result() for each in asked], out)[1]

        def text(values, at):
            import pyarrow
            from pyarrow import compute

            # Of a column in several chunks, each piece would put them together again.
            if isinstance(values, pyarrow.ChunkedArray):
                values = values.chunk(0) if values.num_chunks == 1 else values.combine_chunks()

            def one(s):
                here = at[s:s + piece]
                return compute.take(values, pyarrow.array(here, mask=here < 0 if none[id(at)] else None))

            asked = [cores.submit(one, s) for s in starts]

            def whole():
                done = [each.result() for each in asked]
                return pyarrow.chunked_array([c for each in done for c in getattr(each, "chunks", [each])]).to_pandas().array

            return whole

        def asked_for(column, at):
            if not len(column):
                return lambda: plainly(column, at)
            if isinstance(column.dtype, numpy.dtype):
                return numbers(column.to_numpy(), at)
            if isinstance(column.dtype, pandas.StringDtype) and column.dtype.storage == "pyarrow" and _text_kept() == "arrow":
                return text(column.array.__arrow_array__(), at)
            return lambda: plainly(column, at)

        return [one() for one in [asked_for(column, at) for column, at in wanted]]


def _as_it_came(answer, tables):
    """An empty column a pipeline only carried, back in the kind it had."""
    bare = [name for name, kind in zip(answer.columns, answer.dtypes) if kind == object]
    for frame in tables if bare else ():
        if not type(frame).__module__.startswith("pandas"):
            continue
        for c in bare:
            if c in frame.columns and str(frame[c].dtype) == "float64" and _is_empty(answer[c]) and _is_empty(frame[c]):
                answer[c] = answer[c].astype("float64")
    return answer


def _orders_of(frame) -> dict:
    """The order each column that has one was given by its reader, as pandas writes one.

    pandas' categorical and polars' `Enum` have one. polars' `Categorical` lists its values
    as it met them, which is nobody's order.
    """
    try:
        import pandas

        found = {}
        for name, kind in zip(frame.columns, frame.dtypes):
            if isinstance(kind, pandas.CategoricalDtype):
                found[str(name)] = kind
            elif type(kind).__module__.startswith("polars") and type(kind).__name__ == "Enum":
                found[str(name)] = pandas.CategoricalDtype(kind.categories.to_list(), ordered=True)
        return found
    except Exception:
        return {}


def _in_their_order(answer, tables: dict, carried):
    """A category that a pipeline only carried, back with the order it had.

    **The sentence never reads that order** (2026-12-08): a category is text to the grammar
    and sorts by its letters, on every engine and in every language. But the column that
    comes out is the reader's own, and as plain text it drew Friday first in a plot
    (2026-12-25). Which columns are only carried is the engine's to say, and it is asked
    only where a table has a category.

    A column that holds rows of two tables has an order only where both gave it the same.
    """
    orders = {(name, column): order for name, frame in tables.items() for column, order in _orders_of(frame).items()}
    if not orders:
        return answer
    import numpy
    import pandas

    for line in carried().splitlines():
        name, *came = [_as_named(piece) for piece in line.split("\t")]
        found = [orders.get(pair) for pair in zip(came[::2], came[1::2])]
        if name not in answer.columns or None in found or len({(tuple(o.categories), o.ordered) for o in found}) != 1:
            continue
        # Taken from the reader's table, it is a category already.
        if isinstance(answer[name].dtype, pandas.CategoricalDtype):
            continue
        codes, values = pandas.factorize(answer[name])
        places = found[0].categories.get_indexer(pandas.Index(values))
        if (places < 0).any():
            continue
        # Where nothing is there the code is -1, in and out.
        codes = numpy.append(places, -1)[codes]
        answer[name] = pandas.Categorical.from_codes(codes, dtype=found[0])
    return answer


