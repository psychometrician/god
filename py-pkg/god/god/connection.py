"""Databases: the connection in use, and the tables it holds.

**A table in a database is described and never fetched.** The columns and their
kinds are all the grammar needs to check a sentence, so the connection is asked
for those and for no rows. The query then runs where the table is, and only the
answer comes here.

Everything here mirrors R's `connection.R`, and the refusals are the same words.
What Python adds is `_fetch`, because R reaches every database through one
interface, `DBI`, and Python's two kinds of connection answer in two ways.
"""

from __future__ import annotations

import contextlib
import datetime
import decimal
import importlib.util
import re

from .columns import GodError, _door, handed
from .rows import _handed, _rows
from .run import _by_hand, _call, _check_duckdb, _connection, _god_type_named, _is_spark, _needs, _state
from .verbs import Pipeline, _NotYetATable

__all__ = ["use_engine"]


def use_engine(connection=None, dialect="sql"):
    """Use a database.

    **The sentences do not change and neither does the vocabulary.** What changes
    is which engine answers them. Give god a connection to a database, and a
    sentence over the tables there runs there, with nothing copied over.

    god runs on two kinds of connection: one to DuckDB, and one to Databricks,
    which needs ``dialect="spark"``. A Databricks connection comes from
    ``databricks.sql.connect``. Any other database is refused here, because god
    does not write its SQL. DuckDB can attach a PostgreSQL, MySQL or SQL Server
    database, and god runs on the DuckDB connection. A Spark table needs no
    connection, because it carries its own session.

    Open a table there with ``god_table``, by its name in parts:
    ``orders = god_table("shop.orders")``.

    **The tables decide where a sentence runs.** One over tables you hold runs
    here while a connection is in use, so you connect once. One query cannot read
    a table here and a table there, so a sentence that names both is refused.

    Call it with no arguments to stop using the connection.

    Args:
        connection: A connection to DuckDB or Databricks, or None to use no
            connection.
        dialect: Which SQL to write. ``"sql"`` for DuckDB, ``"spark"`` for
            Databricks.

    Examples
    --------
    A database with one table in it, standing in for a remote one:

    >>> import duckdb
    >>> from god import *
    >>> con = duckdb.connect()
    >>> _ = con.execute("CREATE SCHEMA shop")
    >>> _ = con.execute("CREATE TABLE shop.orders AS SELECT 'West' AS region, 100 AS revenue")
    >>> use_engine(con)
    >>> orders = god_table("shop.orders")
    >>> orders >> keep(col.region == "West")
      region  revenue
    0   West      100

    And back to no connection:

    >>> use_engine(None)
    """
    if not isinstance(dialect, str) or dialect not in ("sql", "spark"):
        raise GodError(f'`use_engine(dialect=)` takes "sql" or "spark", and this is {handed(dialect)}')
    if connection is None:
        _state.pop("in_use", None)
        return
    if type(connection).__module__.startswith("pyspark.") and hasattr(connection, "table"):
        raise GodError(
            "a Spark session needs no `use_engine`, because a Spark table carries its own. Open one "
            'with god_table("catalog.schema.table")'
        )
    if not callable(getattr(connection, "cursor", None)):
        raise GodError(
            f"`use_engine` takes a database connection, or None for no connection, and this is {handed(connection)}"
        )
    _check_connection(connection, dialect)
    _state["in_use"] = (connection, dialect)


def _check_connection(connection, dialect: str) -> None:
    """A connection god cannot write for is refused as it is given, in the words
    R's twin uses."""
    database = _database(connection)
    if database == "DuckDB":
        import duckdb

        _check_duckdb(duckdb.__version__)
    spark = any(word in database.lower() for word in ("spark", "databricks", "hive"))
    if dialect == "spark":
        if database == "DuckDB":
            raise GodError(
                'this connection is to DuckDB, and `dialect="spark"` is for Spark and Databricks. '
                "Leave `dialect` out: use_engine(connection)"
            )
        # A connection that does not say what it is to is taken at the reader's word.
        if spark or not database:
            return
    elif database == "DuckDB":
        return
    elif spark:
        raise GodError(
            f"this connection is to {database}, so say which SQL to write for it: "
            'use_engine(connection, dialect="spark")'
        )
    kind = next((kind for name, kind in _ATTACHED_AS.items() if name in database), None)
    if kind is not None:
        where = "shop.db" if database == "SQLite" else "..."
        fix = (f"DuckDB can attach that database: ATTACH '{where}' AS store (TYPE {kind}, READ_ONLY)\n"
               "  Run that on a connection to DuckDB, and give `use_engine` that connection")
    elif database:
        fix = "Read the rows you need into a pandas table, and use god on that"
    else:
        fix = 'If it is to Spark or Databricks, say so: use_engine(connection, dialect="spark")'
    raise GodError(
        "god runs on DuckDB, Spark and Databricks, and this connection is to "
        f"{database or 'something else'}.\n  {fix}"
    )


# What DuckDB calls the kinds of database that it can attach.
_ATTACHED_AS = {"SQL Server": "mssql", "PostgreSQL": "postgres", "MySQL": "mysql", "MariaDB": "mysql", "SQLite": "sqlite"}

# The package a connection comes from, and the database it is to.
_DATABASES = {
    "duckdb": "DuckDB", "_duckdb": "DuckDB", "databricks": "Databricks",
    "psycopg": "PostgreSQL", "psycopg2": "PostgreSQL", "pg8000": "PostgreSQL",
    "pymysql": "MySQL", "MySQLdb": "MySQL", "mysql": "MySQL", "mariadb": "MariaDB",
    "pymssql": "SQL Server", "mssql_python": "SQL Server", "sqlite3": "SQLite",
    "oracledb": "Oracle", "cx_Oracle": "Oracle", "snowflake": "Snowflake",
}


def _database(connection) -> str:
    """The database a connection is to, in the name people call it, or ``""``
    where the connection does not say. Nothing is sent: the name is its own."""
    if type(connection).__module__.partition(".")[0] == "pyodbc":
        try:
            import pyodbc

            return str(connection.getinfo(pyodbc.SQL_DBMS_NAME))
        except Exception:
            return ""
    for kind in type(connection).__mro__:
        named = _DATABASES.get(kind.__module__.partition(".")[0])
        if named:
            return named
    return ""


class _There:
    """A table a connection holds: what it is called there, its columns, and the
    connection itself. This is what a pipeline keeps beside the frames it reads."""

    __slots__ = ("name", "columns", "kinds", "connection", "dialect", "needs")

    def __init__(self, name, columns, kinds, connection, dialect, needs=()):
        self.name = name
        self.columns = columns
        self.kinds = kinds
        self.connection = connection
        self.dialect = dialect
        self.needs = needs

    def is_the_same_as(self, other) -> bool:
        """Two openings of one table are one table."""
        return (isinstance(other, _There) and other.name == self.name
                and other.connection is self.connection)


class _NotThere(str):
    """What the connection said in place of a table."""


def _in_connection(source: str):
    """A table the connection in use holds, described rather than fetched.

    **A warehouse table is not a local variable and never will be**, so looking
    in the caller's scope for ``catalog.schema.orders`` was always going to
    fail. Where a connection has been given, it is asked instead, and asked for
    no rows.

    Gives back the described table, what the connection said in place of one, or
    None when no connection is in use.
    """
    if "in_use" not in _state:
        return None
    connection, dialect = _state["in_use"]
    mark = "`" if dialect == "spark" else '"'
    quoted = ".".join(mark + part.replace(mark, mark * 2) + mark for part in source.split("."))
    try:
        with _in_turn(connection):
            needs = _query_needs(connection)
            # **MySQL gives some text back as bytes** when DuckDB hands it a whole
            # query, so the kinds are asked for in a query it is not handed: `range`
            # is DuckDB's own, and no row is read.
            empty = f"SELECT t.* FROM {quoted} t, range(0) LIMIT 0" if "--exact-kinds" in needs else f"SELECT * FROM {quoted} WHERE 1 = 0"
            columns, kinds = _described(connection, empty)
    except Exception as e:
        _by_hand(e)
        return _NotThere(_said(str(e), connection))
    return _There(source, columns, kinds, connection, dialect, needs)


def _in_its_schema(name: str) -> str:
    """A plain name that the connection holds, with its schema in front.

    **The line to write said `schema.visits`, and no schema has that name** (2026-12-26). DuckDB
    keeps a table in `main` where nobody says otherwise, and a newcomer has never been told it.
    """
    connection, asks, now = _state["in_use"][0], "SELECT current_schema()", None
    with contextlib.suppress(Exception), _in_turn(connection):
        # A cursor of DuckDB's is a connection of its own, and has a schema of its own.
        if _database(connection) == "DuckDB":
            now = connection.sql(asks).fetchall()[0][0]
        else:
            with contextlib.closing(connection.cursor()) as cursor:
                cursor.execute(asks)
                now = cursor.fetchall()[0][0]
    for schema in dict.fromkeys([now, "main"]):
        if schema and re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", schema) and isinstance(_in_connection(f"{schema}.{name}"), _There):
            return f"{schema}.{name}"
    return f"schema.{name}"


# What the engine is told about a database DuckDB has attached (2026-12-24). SQL
# Server and MySQL may call `West` and `west` one value, and DuckDB lets them.
# MySQL may give text back as bytes, and a truth as 1 or 0.
_NEEDS = {"mssql": ["--exact-text"], "mysql": ["--exact-text", "--exact-kinds"]}


def _query_needs(connection) -> list[str]:
    """The engine's flags for a query over this connection.

    It is asked of the connection and not of the table, because a view held in
    DuckDB can read a table that is there.
    """
    if _database(connection) != "DuckDB":
        return []
    held = connection.sql("SELECT DISTINCT type FROM duckdb_databases()").fetchall()
    return sorted({flag for (kind,) in held for flag in _NEEDS.get(kind, [])})


def _described(connection, query: str) -> tuple[list[str], list[str]]:
    """The columns a query answers with, and the kind of each."""
    if _database(connection) == "DuckDB":
        answer = connection.sql(query)
        return list(answer.columns), [_god_type_named(str(kind)) for kind in answer.types]
    cursor = connection.cursor()
    try:
        cursor.execute(query)
        described = list(cursor.description)
    finally:
        cursor.close()
    return [str(d[0]) for d in described], [_kind_of(d[1]) for d in described]


# A driver names a column's kind in a word, or as the Python type of its values.
_TYPES = (
    (bool, "truth"), (str, "text"), ((int, float, decimal.Decimal), "number"),
    (datetime.datetime, "timestamp"), (datetime.date, "date"),
)


def _kind_of(code) -> str:
    if isinstance(code, type):
        return next((kind for held, kind in _TYPES if issubclass(code, held)), "unknown")
    return _god_type_named(str(code))


def _in_turn(connection):
    """One sentence at a time on a DuckDB connection.

    **The threads of a program share the one that the reader gave** (2026-12-26), as two
    people on a web page do, and DuckDB refuses a second question while it answers a first.
    A Databricks connection answers several at once.
    """
    return _state["turn"] if _database(connection) == "DuckDB" else contextlib.nullcontext()


@contextlib.contextmanager
def _in_utc(connection):
    """A DuckDB connection working in UTC for one query, and then as it was.

    **A time with a zone is read and shown in UTC**, as it is over a table held
    here. A connection the reader made works in the machine's zone, and a
    PostgreSQL ``timestamptz`` is where it showed (2026-12-23): on a machine in
    Chicago `hour` said 14 for a time R showed as 20:30, and Python showed as
    14:30. One sentence has one answer, on every machine and in both languages.

    A query that fails inside a transaction of the reader's own leaves the
    connection in UTC, because DuckDB takes no setting until it is rolled back.

    Everything goes through ``sql`` and nothing through ``execute``, which would
    throw away a result the reader has asked for and not fetched yet. ``sql``
    says there is one.
    """
    import duckdb

    try:
        zone = connection.sql("SELECT current_setting('TimeZone')").fetchall()[0][0]
    except duckdb.Error:
        zone = "UTC"  # Nothing to change, or the query is about to say why not.
    if zone == "UTC":
        yield
        return
    connection.sql("SET TimeZone = 'UTC'")
    try:
        yield
    finally:
        with contextlib.suppress(duckdb.Error):
            connection.sql("SET TimeZone = '" + zone.replace("'", "''") + "'")


def _fetch(there: _There, query: str):
    """The rows a query answers with, as a pandas frame.

    **They arrive in the kinds a table here has**, whichever connection sent
    them. DuckDB makes its own pandas frame. A Databricks cursor gives Arrow, or
    a list of rows where pyarrow is absent, so what it gives is read through the
    engine here, which makes the same frame of them.
    """
    if _database(there.connection) == "DuckDB":
        with _in_turn(there.connection), _in_utc(there.connection):
            return _rows(there.connection, query)
    cursor = there.connection.cursor()
    try:
        cursor.execute(query)
        if hasattr(cursor, "fetchall_arrow") and importlib.util.find_spec("pyarrow"):
            answer = cursor.fetchall_arrow()
        else:
            import pandas

            # As objects, or pandas makes decimals of whole numbers with a hole.
            answer = _handed(pandas.DataFrame(
                [tuple(row) for row in cursor.fetchall()],
                columns=[str(d[0]) for d in cursor.description], dtype=object))
    finally:
        cursor.close()
    here = _connection()
    here.register("answer", answer)
    try:
        return _rows(here, 'SELECT * FROM "answer"')
    finally:
        here.unregister("answer")


def _said(said: str, connection) -> str:
    """What a connection said, with no more of it than a reader can use.

    DuckDB's first line names the fault, and so does Spark's, which begins with
    the fault's name in brackets. The lines under it show the query the reader
    never wrote, or advice for whoever wrote it. An ODBC driver's first line can
    name only the driver, with the fault under it, so another connection's first
    two are kept.
    """
    lines = [line for line in said.strip().split("\n") if line.strip()] or [""]
    if _database(connection) == "DuckDB" or lines[0].startswith("["):
        return lines[0]
    line = " ".join(" ".join(lines[:2]).split())
    return line if len(line) <= 400 else line[:397] + "..."


def _place(tables: dict, language: str | None):
    """Where the tables a sentence reads are: None for here, or the one the
    connection to run on is taken from.

    **A table here and a table in a connection are never read together**
    (2026-12-23): whoever asks brings one to the other first. It
    is asked as the query runs, because writing a sentence out reads no rows.
    """
    there = {name: table for name, table in tables.items() if isinstance(table, _There)}
    if not there:
        return None
    first, one = next(iter(there.items()))
    # What to write to bring a table here, in the form the sentence came in.
    bring = (f'brought = run("{first} then ...")' if language is None
             else f'brought = collect(god_table("{first}") >> keep(...))')
    if len(there) < len(tables):
        mine = next(name for name in tables if name not in there)
        put = f"To put `{mine}` in the connection"
        if _database(one.connection) == "DuckDB" and not _is_spark(tables[mine]):
            put += f': connection.execute("CREATE TABLE {mine} AS FROM {mine}")'
        else:
            put += ", make a table of it there"
        raise GodError(
            f"the pipeline reads `{mine}` here and `{first}` in the connection, and one query cannot read both.\n"
            "  Bring them to the same place first.\n"
            f"  To bring `{first}` here, keep the rows you need and save them: {bring}\n"
            f"  {put}"
        )
    other = next((name for name, t in there.items() if t.connection is not one.connection), None)
    if other is not None:
        raise GodError(
            f"the pipeline reads `{first}` in one connection and `{other}` in another, and one query cannot read both.\n"
            "  Bring them to the same place first: keep the rows you need from each, and save each with `collect`"
        )
    return one


# -- a table there, as the verbs take it --------------------------------------


class _Connected(Pipeline):
    """A table in the connection.

    **A pipeline with no steps yet**, which is what a table that has not been
    read is. Every verb, ``collect``, ``show_as`` and ``show_steps`` take it as
    they take any pipeline, and its name in the sentence is its name in the
    connection, so the text form of a pipeline built from it runs as it is
    written.

    Two things differ. Printing it shows its columns and runs nothing, because a
    pipeline prints its answer and this one's answer is the whole table. And a
    question a frame answers is told where the rows are.
    """

    __slots__ = ()

    def __init__(self, there: _There):
        super().__init__(there.name, {there.name: there})

    def _not_yet(self, asked: str, repair: str):
        return _NotYetATable(
            f"`{self.source}` is a table in the connection, and none of its rows are here. Bring the rows "
            f'you need with `collect`: collect(god_table("{self.source}") >> take(5))'
        )

    def __repr__(self) -> str:
        import textwrap

        columns = textwrap.wrap("columns: " + ", ".join(self.table.columns), 79, subsequent_indent=" " * 9)
        return "\n".join([f"{self.source}, a table in the connection", *columns])

    __str__ = __repr__

    # A notebook and a rendered page show the same text a prompt does.
    @property
    def _repr_html_(self):
        raise AttributeError("_repr_html_")

    @property
    def _ipython_display_(self):
        raise AttributeError("_ipython_display_")


def _open_table(name: str):
    """``god_table("shop.orders")``: the table of that name in the connection in
    use, or in the Spark session where there is one and no connection."""
    # The engine says what a name can be, so no second copy of the rule is here.
    try:
        writes = _needs(name) == [name]
    except GodError:
        writes = False
    if not writes:
        raise GodError(
            f"god: `{name}` names a table in parts, and god cannot write one of the parts. A part is "
            "letters, digits and `_`, begins with no digit, and is not a word of the grammar such as "
            "`by`. In the database, make a view of the table under such a name, and open that."
        )
    held = _in_connection(name)
    if held is None:
        from .run import _spark_running

        session = _spark_running()
        if session is None:
            raise GodError(
                f"god: `{name}` is the name of a table in a database, and no connection is in use. "
                "Give god the connection first: use_engine(connection)"
            )
        try:
            return session.table(name)
        except Exception as e:
            held = _NotThere(_said(str(e), session))
    if isinstance(held, _NotThere):
        raise GodError(f"god: the connection could not read `{name}`. It said: {held}")
    return _Connected(held)


def _name_in_parts(name: str, table: _Connected) -> GodError:
    """A sentence names a table there in parts, and never by the name it is saved in."""
    return GodError(
        f"`{name}` is the table `{table.source}` in the connection, and a sentence calls it that. "
        f"Write `{table.source}` in place of `{name}`"
    )


use_engine = _door(use_engine)
