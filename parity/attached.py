"""The same corpus on a PostgreSQL database that DuckDB has attached.

god writes no SQL for PostgreSQL. The book tells a reader to attach the database
to DuckDB and to give `use_engine` the DuckDB connection, so this does that, and
asks each sentence twice through `run`: once with the tables in PostgreSQL and
once with them here. The two data frames are compared. `attached.R` and `attached.jl`
do the same from R and from Julia, at the same time.

**The tables are called by their full names, and that is what makes it a check.**
Since DuckDB 2.0 a query over `store.public.sales` may be handed to PostgreSQL
whole, and then PostgreSQL adds, compares and sorts. The same query over a plain
`sales`, reached by `USE`, never is: DuckDB reads the columns and does the work.
The first version of this used plain names, agreed about everything, and had asked
PostgreSQL to calculate nothing (2026-12-23).

**PostgreSQL's own rules are not DuckDB's.** It orders text by a language, so
`"Banana"` comes after `"apple"` in one and before it in the other. So the server
is made in a language whenever this machine has one, and the corpus is not all
that is asked.

**It starts a server of its own and takes it away again.** The server lives in a
temporary folder, listens on no network, and has nothing to do with a PostgreSQL
or a MySQL already running here. It skips where the one asked for is not installed.

    python3 parity/attached.py               # all three languages, under a minute
    python3 parity/attached.py --part 1/10   # a tenth, which the Python suite runs
    python3 parity/attached.py --grid        # the sentences `grid.py` builds, every
                                             # function in every place it can stand.
                                             # Two minutes on eight cores, and twice
                                             # that on MySQL. `--part 1/4` is a quarter
    python3 parity/attached.py --mysql       # all of the above on a MySQL instead, whose
                                             # `mysqld` and `mysql` are on the path
    python3 parity/attached.py --sqlite      # all of the above on SQLite files, which need
                                             # no server and nothing installed
    python3 parity/attached.py --sql-server  # the same corpus on a SQL Server or an
                                             # Azure SQL database, two minutes

**A SQL Server cannot be started here, so one is given.** `GOD_SQL_SERVER` holds
what reaches it, the way the book writes it, and it is read from there so that no
password is in a command:

    Server=...,1433;Database=...;User Id=...;Password=...;Encrypt=yes

The tables are made in schemas called `god_...` and taken away after. SQL Server and
MySQL call `West` and `west` one value, so they are asked more about text than
PostgreSQL.
"""

import contextlib
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import warnings
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from typing import Callable, NamedTuple

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

import own_duckdb  # noqa: E402
from spark import CORPUS, FIXTURES, TABLES, as_rows, only_order, sentences  # noqa: E402

# A column of every kind a reader is likely to meet, and text whose order depends
# on whose rules it is put in. `Banana` and `apple` are the two that tell.
OWN = """
CREATE TABLE own (id int, big bigint, price numeric(10,2), word text, short varchar(9),
                  day date, at timestamp, zoned timestamptz, ok boolean, tags int[]);
INSERT INTO own VALUES
  (1, 9007199254740991, 12.50, 'Banana', 'x', '2026-01-03', '2026-01-03 14:30:15', '2026-01-03 23:30:15-06', true, '{1,2}'),
  (2, 3, 7, 'apple', '', '2026-02-28', '1999-12-31 00:00:00', '2026-07-01 00:00:00+00', false, '{}'),
  (3, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
  (4, -1, 0.10, 'Éclair', 'café', '2024-02-29', '2024-02-29 23:59:59', '2024-02-29 00:00:00+09', true, '{3}'),
  (5, 0, 99999999.99, '_x', '10', '1999-01-01', '2026-01-03 00:00:00', '2025-12-31 18:00:00-06', NULL, NULL);
"""
OWN_SENTENCES = [
    "own",
    *(f'own then keep where [word] {op} "{word}"' for op in ("<", ">", "<=", ">=", "is")
      for word in ("B", "a", "banana", "_", "Éclair", "")),
    'own then keep where [short] < "9"',
    "own then sort [word]",
    "own then sort [word] descending then take 1",
    "own then summarize [n] as row_count() by [word] then sort [word]",
    "own then summarize [first] as smallest([word]), [last] as largest([word])",
    "own then add [h] as hour([zoned]), [d] as day([zoned]), [y] as year([zoned])",
    "own then keep where hour([zoned]) < 6",
    # pandas has no date, so the table held here has a time in `day`.
    "own then add [h] as hour([at]), [later] as days_after(to_date([day]), 1)",
    "own then summarize [t] as total([price]), [m] as average([price]), [n] as row_count() by [ok]",
    "own then add [twice] as [big] * 2, [half] as [price] / 2",
    "own then keep where [ok] then pick [id, ok]",
    "own then pick [id, tags]",
]

# The same for SQL Server, in its own kinds: a `money`, a `char` that is filled with
# spaces, a `uniqueidentifier`, and one word in every capital it could have.
OWN_THERE = """
CREATE TABLE {schema}.own (id int, big bigint, price decimal(10,2), cash money, word nvarchar(20),
                           short varchar(9), fixed char(6), day date, at datetime2, old datetime,
                           zoned datetimeoffset, ok bit, code uniqueidentifier);
INSERT INTO {schema}.own VALUES
  (1, 9007199254740991, 12.50, 3.10, N'West', 'x', 'ab', '2026-01-03', '2026-01-03 14:30:15', '2026-01-03 14:30:15',
   '2026-01-03 23:30:15 -06:00', 1, '6F9619FF-8B86-D011-B42D-00C04FC964FF'),
  (2, 3, 7, -1, N'west', '', 'AB', '2026-02-28', '1999-12-31', '1999-12-31', '2026-07-01 00:00:00 +00:00', 0, NULL),
  (3, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
  (4, -1, 0.10, 0, N'\u00c9clair', 'cafe', 'a', '2024-02-29', '2024-02-29 23:59:59', '2024-02-29 23:59:59',
   '2024-02-29 00:00:00 +09:00', 1, NULL),
  (5, 0, 99999999.99, 1, N'_x', '10', 'b', '1999-01-01', '2026-01-03', '2026-01-03', '2025-12-31 18:00:00 -06:00', NULL, NULL),
  (6, 5, 1, 1, N'WEST', 'X', 'c', '2026-01-05', '2026-01-05', '2026-01-05', '2026-01-05 00:00:00 +00:00', 1, NULL),
  (7, 6, 1, 1, N'west ', 'a b', 'd', '2026-01-05', '2026-01-05', '2026-01-05', '2026-01-05 00:00:00 +00:00', 0, NULL),
  (8, 7, 1, 1, N'eclair', 'A', 'e', '2026-01-05', '2026-01-05', '2026-01-05', '2026-01-05 00:00:00 +00:00', 0, NULL),
  (9, 8, 1, 1, N'', 'b', 'f', '2026-01-05', '2026-01-05', '2026-01-05', '2026-01-05 00:00:00 +00:00', 0, NULL);
"""
# And for MySQL. `kept` is stored under a rule that tells every letter from every other,
# which DuckDB's extension gives back as bytes when it hands over a whole query.
OWN_MYSQL = """
CREATE TABLE own (id int, big bigint, price decimal(10,2), word varchar(20), short varchar(9), fixed char(6),
                  kept varchar(20) COLLATE utf8mb4_bin, size enum('small', 'Large'), day date, at datetime(6),
                  zoned timestamp NULL, ok boolean);
INSERT INTO own VALUES
  (1, 9007199254740991, 12.50, 'West', 'x', 'ab', 'West', 'small', '2026-01-03', '2026-01-03 14:30:15.25', '2026-01-03 23:30:15', true),
  (2, 3, 7, 'west', '', 'AB', 'west', 'Large', '2026-02-28', '1999-12-31', '2026-07-01', false),
  (3, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
  (4, -1, 0.10, 'Éclair', 'café', 'a', 'Éclair', 'small', '2024-02-29', '2024-02-29 23:59:59', '2024-02-29', true),
  (5, 0, 99999999.99, '_x', '10', 'b', '_x', 'Large', '1999-01-01', '2026-01-03', '2025-12-31 18:00:00', NULL),
  (6, 5, 1, 'WEST', 'X', 'c', 'WEST', 'small', '2026-01-05', '2026-01-05', '2026-01-05', true),
  (7, 6, 1, 'west ', 'a b', 'd', 'west ', 'small', '2026-01-05', '2026-01-05', '2026-01-05', false),
  (8, 7, 1, 'eclair', 'A', 'e', 'eclair', 'small', '2026-01-05', '2026-01-05', '2026-01-05', false),
  (9, 8, 1, '', 'b', 'f', '', 'small', '2026-01-05', '2026-01-05', '2026-01-05', false);
"""
# Each is asked for its rows and then for a number, because a number is what the
# server is handed whole to work out. The first six are the ones it answered wrong.
ABOUT_TEXT = [
    'own then keep where [word] is "west"',
    'own then keep where [word] is not "west"',
    'own then keep where [word] is in {"WEST", "eclair"}',
    'own then keep where [word] < "a"',
    'own then keep where [word] >= "a"',
    'own then add [word] as when([id] > 3, "West", otherwise "west") then keep where [word] is "west"',
    'own then add [word] as look_up([id], 1, "West", otherwise "west") then keep where [word] is "West"',
    'own then keep where [word] is "west" or [word] is "West"',
    'own then keep where [word] is "west" and [id] < 5',
    'own then keep where [word] is "west" or [id] > 6',
    'own then sort [id] then keep where [word] is "west" then pick [id, word] then join own by [id], [word]',
    'own then keep where [fixed] is "ab" or [short] is "x"',
    *(f'own then keep where [word] {op} "{word}"' for op in ("starts with", "ends with", "contains") for word in ("W", "ES", "t")),
    "own then keep where matching(own, by [word] is [short])",
    "own then pick [word] then join own by [word]",
    "own then drop_missing [word]",
    "own then sort [id] then take 1 by [word]",
    "own then drop_duplicates",
]
THERE_SENTENCES = [
    "own",
    *(each + then for each in ABOUT_TEXT for then in ("", " then summarize [n] as row_count()")),
    "own then summarize [n] as unique_count([word]), [a] as smallest([word]), [b] as largest([word])",
    "own then summarize [n] as row_count() by [word]",
    "own then sort [word] then take 3",
    "own then sort [word] descending then take 3",
    'own then pick where kind is "text"',
    *(s for s in OWN_SENTENCES if "tags" not in s),
]

MYSQL_SENTENCES = [
    *THERE_SENTENCES,
    "own then pick [id, kept]",
    'own then keep where [kept] is "west"',
    "own then keep where [id] > 6 then pick [kept, size]",
    "own then summarize [n] as row_count() by [kept]",
    "own then summarize [n] as unique_count([kept]), [a] as smallest([kept]), [b] as largest([size])",
    "own then sort [id] descending then take 2",
    'own then keep where [size] is "large"',
    "own then sort [size], [id] then take 3",
]

# And for SQLite, which has five kinds and takes the rest at their word: it calls a
# decimal a fraction and a truth a number. `loose` is a column it compares by a rule of
# its own. The file is read by DuckDB, which has the rules of this grammar.
OWN_SQLITE = """
CREATE TABLE own (id INTEGER PRIMARY KEY, big BIGINT, price DECIMAL(10,2), amount REAL, word TEXT,
                  short VARCHAR(9), fixed CHAR(6), loose TEXT COLLATE NOCASE, day DATE, at DATETIME,
                  zoned TIMESTAMP, ok BOOLEAN, small SMALLINT);
INSERT INTO own VALUES
  (1, 9007199254740991, 12.50, 1.5, 'West', 'x', 'ab', 'West', '2026-01-03', '2026-01-03 14:30:15.25', '2026-01-03 23:30:15', 1, 5),
  (2, 3, 7, 2, 'west', '', 'AB', 'west', '2026-02-28', '1999-12-31 00:00:00', '2026-07-01 00:00:00', 0, 6),
  (3, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
  (4, -1, 0.10, 0.1, 'Éclair', 'café', 'a', 'Éclair', '2024-02-29', '2024-02-29 23:59:59', '2024-02-29 00:00:00', 1, -7),
  (5, 0, 99999999.99, 1e300, '_x', '10', 'b', '_x', '1999-01-01', '2026-01-03', '2025-12-31 18:00:00', NULL, 30000),
  (6, 5, 1, 1, 'WEST', 'X', 'c', 'WEST', '2026-01-05', '2026-01-05', '2026-01-05', 1, 1),
  (7, 6, 1, 1, 'west ', 'a b', 'd', 'west ', '2026-01-05', '2026-01-05', '2026-01-05', 0, 1),
  (8, 7, 1, 1, 'eclair', 'A', 'e', 'eclair', '2026-01-05', '2026-01-05', '2026-01-05', 0, 1),
  (9, 8, 1, 1, '', 'b', 'f', '', '2026-01-05', '2026-01-05', '2026-01-05', 0, 1);
"""
SQLITE_SENTENCES = [
    # A truth is a number there, so a question asked of one is refused.
    *(s for s in THERE_SENTENCES if "keep where [ok] then" not in s),
    "own then keep where [ok] is 1 then pick [id, ok]",
    'own then keep where [loose] is "west"',
    "own then summarize [n] as row_count() by [loose]",
    "own then summarize [n] as unique_count([loose]), [a] as smallest([loose]), [b] as largest([loose])",
    "own then pick [loose] then join own by [loose]",
    "own then sort [loose] then take 3",
    "own then add [x] as [small] * [small] * [small]",
    "own then add [x] as [amount] * 2, [y] as [price] - 0.1",
]

# R takes longer to ask, so it is shared out. Each share has a database of its own.
R_AT_ONCE = 3


class Place(NamedTuple):
    """An attached database: which kind it is, what reaches it, where its tables go,
    and what to ask of the table of every kind it has."""

    kind: str
    address: str
    schema: str
    sentences: list[str]

    def attached_to(self, connection) -> None:
        """`attached.R` and `attached.jl` say the same three lines."""
        connection.execute(f"INSTALL {self.kind}{' FROM community' * (self.kind == 'mssql')}")
        connection.execute(f"LOAD {self.kind}")
        connection.execute(f"ATTACH '{self.address}' AS store (TYPE {self.kind})")


class Server(NamedTuple):
    """A server this started: the words that reach it, how to make a database holding
    the table of every kind, and how to stop it."""

    name: str
    database: Callable[[str], Place]
    stop: Callable[[], object]


def sql_server(name: str) -> Place:
    """A schema of its own on the server `GOD_SQL_SERVER` reaches."""
    return Place("mssql", os.environ["GOD_SQL_SERVER"].replace("'", "''"), f"god_{name}", THERE_SENTENCES)


def main() -> int:
    if "--sql-server" in sys.argv:
        return on_sql_server()
    name, programs, start = (
        ("MySQL", ("mysqld", "mysql"), start_mysql) if "--mysql" in sys.argv
        else ("SQLite", (), start_sqlite) if "--sqlite" in sys.argv
        else ("PostgreSQL", ("initdb", "pg_ctl"), start_postgres)
    )
    if not all(map(tool, programs)):
        print(f"{name} is not installed, so an attached database is unchecked here.")
        return 0
    part, of = 1, 1
    if "--part" in sys.argv:
        part, of = map(int, sys.argv[sys.argv.index("--part") + 1].split("/"))
    # A socket's path has to be short, and macOS's own temporary folder is not.
    place = Path(tempfile.mkdtemp(prefix="god-db-", dir="/tmp"))
    others: dict[str, list[subprocess.Popen]] = {}
    server = None
    try:
        server = start(place)
        if "--grid" in sys.argv:
            return ask_grid(server, part, of)
        if shutil.which("Rscript"):
            others["R"] = [elsewhere("r", place, server, part + of * n, of * R_AT_ONCE) for n in range(R_AT_ONCE)]
        if shutil.which("julia"):
            others["Julia"] = [elsewhere("julia", place, server, part, of)]
        stopped = ask(server.database("python"), part, of)
        disagreed = sum(heard(language, asking) for language, asking in others.items())
        if name == "SQLite":
            return 1 if stopped or disagreed else 0  # It works nothing out, so there is no log to read.
        # A sentence's first step is `step0` in the SQL god writes, so a query that
        # holds one is god's own, and the server did all of its work.
        whole = len(re.findall(r'(?:COPY \(|Execute\t)WITH ["`]step0', (place / "log").read_text(encoding="utf-8", errors="replace")))
        print(f"{name} worked out {whole} of the queries itself" if whole else
              f"DuckDB handed over no whole query, so {name}'s own rules were not asked. A skip is not a pass.")
        return 1 if stopped or disagreed else 0
    finally:
        for asking in sum(others.values(), []):
            asking.kill()
        if server:
            server.stop()
        shutil.rmtree(place, ignore_errors=True)


def heard(language: str, shares: list[subprocess.Popen]) -> int:
    """What a language's shares counted, said as one line. How many disagreed, or stopped."""
    agreed = alike = disagreed = 0
    for share in shares:
        said, wrong = share.communicate()
        *lines, last = said.rstrip().splitlines() or [""]
        print("".join(line + "\n" for line in lines), end="")
        if not last.startswith("counts "):
            print(f"{language} stopped before the end:", last, wrong[-1500:], sep="\n")
            return 1
        one = [int(n) for n in last.split()[1:]]
        agreed, alike, disagreed = agreed + one[0], alike + one[2], disagreed + one[1] + one[3]
    print(f"from {language:6}: {agreed} agreed, {alike} refused alike, {disagreed} disagreed")
    return disagreed


def on_sql_server() -> int:
    """The corpus and more about text, in three shares from each language."""
    import duckdb

    if not os.environ.get("GOD_SQL_SERVER"):
        print("GOD_SQL_SERVER is not set, so SQL Server is unchecked here. A skip is not a pass.")
        return 0
    shares = [f"{n + 1}/{R_AT_ONCE}" for n in range(R_AT_ONCE)]
    names = [f"{who}{n + 1}" for who in ("python", "r", "julia") for n in range(R_AT_ONCE)]
    folder = Path(tempfile.mkdtemp(prefix="god-there-"))
    others: dict[str, list[subprocess.Popen]] = {}
    keeper = duckdb.connect()
    sql_server("").attached_to(keeper)

    def tell(words: str) -> None:
        keeper.execute("SELECT mssql_exec('store', ?)", [words]).fetchall()

    def clear() -> None:
        for name in names:
            for table in [*TABLES, "own"]:
                tell(f"DROP TABLE IF EXISTS god_{name}.{table}")
            tell(f"DROP SCHEMA IF EXISTS god_{name}")

    try:
        clear()
        for name in names:
            tell(f"CREATE SCHEMA god_{name}")
            tell(OWN_THERE.format(schema=f"god_{name}"))
        for language, program in (("r", "Rscript"), ("julia", "julia")):
            for n, share in enumerate(shares if shutil.which(program) else []):
                asked = folder / f"{language}{n}.god"
                asked.write_text("\n---\n".join(THERE_SENTENCES[n::R_AT_ONCE]), encoding="utf-8")
                # Its address holds a password, so each language reads it for itself.
                there = sql_server(f"{language}{n + 1}")._replace(address="GOD_SQL_SERVER")
                others.setdefault(language.capitalize(), []).append(asks(language, there, asked, share))
        with ProcessPoolExecutor(R_AT_ONCE) as pool:
            stopped = sum(pool.map(ask_there, range(1, R_AT_ONCE + 1)))
        return 1 if sum(heard(language, asking) for language, asking in others.items()) or stopped else 0
    finally:
        for asking in sum(others.values(), []):
            asking.kill()
        clear()
        keeper.close()
        shutil.rmtree(folder, ignore_errors=True)


def ask_there(part: int) -> int:
    return ask(sql_server(f"python{part}"), part, R_AT_ONCE)


def tool(name: str) -> str | None:
    """One of a server's programs. Debian keeps PostgreSQL's off the path."""
    kept = sorted(Path("/usr/lib/postgresql").glob(f"*/bin/{name}"))
    return shutil.which(name) or (str(kept[-1]) if kept else None)


def start_postgres(place: Path) -> Server:
    spoken = subprocess.run(["locale", "-a"], capture_output=True, text=True).stdout.split()
    language = next((l for l in ("en_US.UTF-8", "en_US.utf8") if l in spoken), "C")
    made = subprocess.run(
        [tool("initdb"), "-D", str(place / "data"), "-U", "god", "-E", "UTF8", f"--locale={language}"],
        capture_output=True, text=True,
    )
    begun = subprocess.run(
        [tool("pg_ctl"), "-D", str(place / "data"), "-l", str(place / "log"), "-w",
         "-o", f"-k {place} -c listen_addresses= -c log_statement=all", "start"],
        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, env={**os.environ, "LC_ALL": language},
    )

    def stop():
        subprocess.run([tool("pg_ctl"), "-D", str(place / "data"), "-m", "immediate", "stop"], capture_output=True)

    if made.returncode or begun.returncode:
        stop()
        raise SystemExit("PostgreSQL did not start:\n" + (made.stderr + begun.stderr)[-800:])
    print(f"PostgreSQL started, ordering text as {language} does")

    def database(name: str) -> Place:
        reached = f"host={place} user=god dbname={name}"
        subprocess.run([tool("createdb"), "-h", str(place), "-U", "god", name], check=True)
        subprocess.run([tool("psql"), "-q", "-v", "ON_ERROR_STOP=1", reached],
                       input=OWN, text=True, encoding="utf-8", check=True)
        return Place("postgres", reached, "public", OWN_SENTENCES)

    return Server("PostgreSQL", database, stop)


def start_mysql(place: Path) -> Server:
    """A MySQL with the rules it comes with, in a time zone far from this one."""
    mysqld, socket = [tool("mysqld"), "--no-defaults", f"--datadir={place / 'data'}"], place / "s"
    made = subprocess.run([*mysqld, "--initialize-insecure"], capture_output=True, text=True)
    with open(place / "said", "w", encoding="utf-8") as said:
        running = subprocess.Popen(
            [*mysqld, f"--socket={socket}", f"--pid-file={place / 'pid'}", "--skip-networking", "--mysqlx=OFF",
             "--default-time-zone=+09:00", "--general-log=1", f"--general-log-file={place / 'log'}"],
            stdout=said, stderr=said,
        )
    asking = [tool("mysql"), "--no-defaults", "--user=root", f"--socket={socket}", "--default-character-set=utf8mb4"]
    until = time.monotonic() + 60
    while subprocess.run([*asking, "-e", "SELECT 1"], capture_output=True).returncode:
        if running.poll() is not None or time.monotonic() > until:
            running.kill()
            raise SystemExit("MySQL did not start:\n" + made.stderr[-400:] + (place / "said").read_text()[-800:])
        time.sleep(0.2)
    print("MySQL started")

    def database(name: str) -> Place:
        # `python` and the like are plain words, but this is no place to find out.
        name = f"god_{name}"
        subprocess.run([*asking, "-e", f"CREATE DATABASE {name}"], check=True)
        subprocess.run([*asking, name], input=OWN_MYSQL, text=True, encoding="utf-8", check=True)
        return Place("mysql", f"host=localhost user=root socket={socket} database={name}", name, MYSQL_SENTENCES)

    def stop():
        running.kill()
        running.wait()

    return Server("MySQL", database, stop)


def start_sqlite(place: Path) -> Server:
    """No server: each database is a file, which SQLite itself writes."""
    def database(name: str) -> Place:
        file = place / f"{name}.db"
        with contextlib.closing(sqlite3.connect(file)) as made:
            made.executescript(OWN_SQLITE)
        return Place("sqlite", str(file), "main", SQLITE_SENTENCES)

    return Server("SQLite", database, lambda: None)


def elsewhere(language: str, place: Path, server: Server, part: int, of: int) -> subprocess.Popen:
    """A share of the same from R or from Julia, begun and left to run."""
    there = server.database(f"{language}{part}")
    asked = place / f"{language}{part}.god"
    asked.write_text("\n---\n".join(there.sentences[part % of::of]), encoding="utf-8")
    return asks(language, there, asked, f"{part}/{of}")


def asks(language: str, there: Place, asked: Path, share: str) -> subprocess.Popen:
    parity = ROOT / "parity"
    command = ["Rscript", str(parity / "attached.R")] if language == "r" else [
        "julia", "--startup-file=no", f"--project={ROOT / 'jl-pkg' / 'GrammarOfData'}", str(parity / "attached.jl")]
    return subprocess.Popen([*command, there.kind, there.address, str(asked), share, there.schema],
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, cwd=ROOT,
                            env=own_duckdb.environment() if language == "julia" else None)


def in_full(sentence: str, schema: str) -> str:
    """The sentence with each table called by its whole name in the attached
    database. `attached.R` and `attached.jl` write the same four places."""
    tables = "|".join([*TABLES, "own"])
    return re.sub(rf"(^\s*|\bjoin\s+|\badd_rows\s+|\bmatching\()({tables})\b", rf"\1store.{schema}.\2", sentence)


def ask(there: Place, part: int, of: int) -> int:
    import duckdb
    import pandas as pd

    from god import run, use_engine

    # Every sentence is handed all three tables, and most read one. That, and what
    # a sentence assumed, are not the subject here.
    warnings.simplefilter("ignore")
    connection = duckdb.connect()
    there.attached_to(connection)
    # The clock of a reader far from UTC, which is where an hour goes wrong.
    connection.execute("SET TimeZone = 'America/Chicago'")
    use_engine(connection)

    def rows(frame) -> list[list[str]]:
        return as_rows(frame.astype(object).where(frame.notna(), None).itertuples(index=False))

    def asked(sentence: str, **tables):
        try:
            return run(sentence, **tables)
        except Exception as refusal:  # noqa: BLE001
            return str(refusal)

    counts = {"agreed": 0, "refused alike": 0, "disagreed": 0}

    def compare(sentence: str, tables: dict, holed: bool) -> None:
        got, here = asked(in_full(sentence, there.schema)), asked(sentence, **tables)
        if isinstance(got, str) and isinstance(here, str) and holed:
            counts["refused alike"] += 1
        elif not isinstance(got, str) and not isinstance(here, str) and (
            list(got.columns) == list(here.columns) and rows(got) == rows(here)
        ):
            counts["agreed"] += 1
        elif not isinstance(got, str) and not isinstance(here, str) and list(got.columns) == list(here.columns) and only_order(
            sentence, rows(got), rows(here), lambda: rows(asked(sentence, **{name: held.iloc[::-1] for name, held in tables.items()}))
        ):
            counts["agreed"] += 1
            print(f"  tied   {' '.join(sentence.split())[:90]}")
        else:
            counts["disagreed"] += 1
            print(f"  DIFFER {' '.join(sentence.split())[:90]}")
            for where, said in (("here ", here), ("there", got)):
                print(f"        {where}: {said[:200] if isinstance(said, str) else rows(said)[:3]}")

    # Counted from one, as R counts them, so the two halves of a part are one part.
    share = [s for n, s in enumerate(sentences(CORPUS), 1) if n % of == part % of]
    for fixture in FIXTURES:
        tables = {name: pd.read_csv(fixture / f"{name}.csv") for name in TABLES}
        for name, frame in tables.items():
            connection.register("incoming", frame)
            connection.execute(f"DROP TABLE IF EXISTS store.{there.schema}.{name}")
            connection.execute(f"CREATE TABLE store.{there.schema}.{name} AS FROM incoming")
            connection.unregister("incoming")
        for sentence in share:
            compare(sentence, tables, fixture != FIXTURES[0])

    whole = {"own": run(f"store.{there.schema}.own")}
    for sentence in there.sentences[part % of::of]:
        compare(sentence, whole, False)

    use_engine()
    connection.close()
    print("\nfrom Python: " + ", ".join(f"{n} {what}" for what, n in counts.items()))
    return 1 if counts["disagreed"] else 0


def ask_grid(server: Server, part: int, of: int) -> int:
    """Every sentence `grid.py` builds, its query asked of DuckDB and of the server."""
    import grid

    cores = max(1, (os.cpu_count() or 4) - 2)
    bodies = [body for _, body in grid.sentences()]
    if server.name == "MySQL":
        # It is handed a whole query only for an answer of numbers alone.
        bodies += [f'{body} then pick where kind is "number"' for body in bodies]
    bodies = bodies[part % of::of]
    work = [(server.database(f"grid{n}"), bodies[n::cores]) for n in range(cores)]
    count, found = 0, []
    with ProcessPoolExecutor(cores) as pool:
        for asked, wrong in pool.map(ask_built, work):
            count, found = count + asked, found + wrong
    for line in found[:40]:
        print("  DIFFER", line)
    print(f"{count} built queries, {len(found)} disagreed")
    return 1 if found else 0


def ask_built(work: tuple[Place, list[str]]) -> tuple[int, list[str]]:
    import duckdb

    import grid
    import printed

    place, bodies = work
    warnings.simplefilter("ignore")
    # What the bindings say of a query over a MySQL.
    exactly = ["--exact-text", "--exact-kinds"] * (place.kind == "mysql")
    # A truth in a SQLite file is a number, so it is one in the table here too.
    columns = grid.COLUMNS.replace(":truth", ":number") if place.kind == "sqlite" else grid.COLUMNS
    queries = {body: (printed.render(body, "sql", [columns]), printed.render(body, "sql", [columns], exactly))
               for body in bodies}
    count, found = 0, []
    for holed in (False, True):
        connection = duckdb.connect()
        frame = grid.table(holed)
        if place.kind == "sqlite":
            in_sqlite(place.address, frame)
            frame["ok"] = frame["ok"].astype("boolean").astype("Int64")
        place.attached_to(connection)
        connection.execute("SET threads = 1; SET TimeZone = 'UTC'")
        connection.register("incoming", frame)
        connection.execute("CREATE TABLE sales AS FROM incoming")
        if place.kind != "sqlite":
            connection.execute(f"DROP TABLE IF EXISTS store.{place.schema}.sales")
            connection.execute(f"CREATE TABLE store.{place.schema}.sales AS FROM incoming")
        for body, (query, there) in queries.items():
            if not query:
                continue  # The grammar refuses it, so there is nothing to ask.
            count += 1
            there = there.replace('FROM "sales"', f'FROM "store"."{place.schema}"."sales"')
            here, got = (grid.attempt(lambda q=q: connection.sql(q).df()) for q in (query, there))
            if isinstance(here, Exception) and isinstance(got, Exception):
                continue
            how = ("stops here and not there", str(here)[:110]) if isinstance(here, Exception) else grid.differs(here, got)
            if how:
                found.append(f"{body[:150]}\n        {'with holes' if holed else 'whole'}: {': '.join(how)}")
        connection.close()
    return count, found


def in_sqlite(file: str, frame) -> None:
    """The table as a program writes it there, each column declared as what it holds.
    One that DuckDB makes in a SQLite file has its times in a column of text."""
    kinds = {"int64": "BIGINT", "float64": "DOUBLE", "bool": "BOOLEAN"}
    held = {c: "TIMESTAMP" if c == "at" else "BOOLEAN" if c == "ok" else kinds.get(str(frame[c].dtype), "TEXT") for c in frame}
    rows = frame.assign(at=frame["at"].dt.strftime("%Y-%m-%d %H:%M:%S")).astype(object)
    with contextlib.closing(sqlite3.connect(file)) as made:
        made.execute("DROP TABLE IF EXISTS sales")
        made.execute(f"CREATE TABLE sales ({', '.join(f'{c} {kind}' for c, kind in held.items())})")
        made.executemany(f"INSERT INTO sales VALUES ({', '.join('?' * len(held))})",
                         rows.where(frame.notna(), None).itertuples(index=False, name=None))
        made.commit()


if __name__ == "__main__":
    raise SystemExit(main())
