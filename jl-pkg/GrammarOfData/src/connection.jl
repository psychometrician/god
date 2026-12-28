# connection.jl: databases, the connection in use, and the tables it holds.
#
# **A table in a database is described and never fetched.** The columns and their kinds are all
# that the grammar needs to check a sentence, so the connection is asked for those and for no
# rows. The query then runs where the table is, and only the answer comes here. R's half is
# `connection.R` and Python's is `connection.py`, and the refusals are the same words.

"""
    use_engine(connection = nothing; dialect = "sql")

Use a database.

The sentences do not change and neither does the vocabulary. What changes is which engine
answers them. Give god a connection to a database, and a sentence over the tables there runs
there, with nothing copied over.

god runs on two kinds of connection: one to DuckDB, and one to Databricks, which needs
`dialect = "spark"`. A Databricks connection comes from the package ODBC, with the driver that
Databricks makes. Any other database is refused here, because god does not write its SQL.
DuckDB can attach a PostgreSQL, MySQL, SQL Server or SQLite database, and god runs on the
DuckDB connection.

Open a table there with `god_table`, by its name in parts: `orders = god_table("shop.orders")`.

The tables decide where a sentence runs. One over tables you hold runs here while a connection
is in use, so you connect once. One query cannot read a table here and a table there, so a
sentence that names both is refused.

Call it with nothing in it to stop using the connection.

# Examples
```julia
using GrammarOfData, DuckDB
shop = DBInterface.connect(DuckDB.DB)
DBInterface.execute(shop, "CREATE SCHEMA shop")
DBInterface.execute(shop, "CREATE TABLE shop.orders AS SELECT 'West' AS region, 100 AS revenue")
use_engine(shop)
orders = god_table("shop.orders")
orders |> keep(col.region == "West")
use_engine()
```
"""
use_engine(connection = nothing; dialect = "sql") = use_engine(connection, dialect)

function use_engine(connection, dialect)
    dialect isa AbstractString && dialect in ("sql", "spark") || throw(GodError(
        "`use_engine(dialect=)` takes \"sql\" or \"spark\", and this is $(handed(dialect))"))
    connection === nothing && (IN_USE[] = nothing; return)
    connection isa DBInterface.Connection || !isempty(database(connection)) || throw(GodError(
        "`use_engine` takes a database connection, or `nothing` for no connection, and this is $(handed(connection))"))
    check_connection(connection, dialect)
    IN_USE[] = (connection, String(dialect))
    return
end

# The connection in use, with the SQL to write for it.
const IN_USE = Ref{Union{Nothing, Tuple{Any, String}}}(nothing)

# One sentence at a time on a connection that the reader gave. A program's tasks share it, and
# DuckDB refuses a second question while it answers a first.
const TURN = ReentrantLock()

"""A connection god cannot write for is refused as it is given, in the words R and Python use."""
function check_connection(connection, dialect)
    to = database(connection)
    spark = occursin(r"spark|databricks|hive"i, to)
    if dialect == "spark"
        to == "DuckDB" && throw(GodError(
            "this connection is to DuckDB, and `dialect = \"spark\"` is for Spark and Databricks. " *
            "Leave `dialect` out: use_engine(connection)"))
        # A connection that does not say what it is to is taken at the reader's word.
        (spark || isempty(to)) && return
    elseif to == "DuckDB"
        return
    elseif spark
        throw(GodError("this connection is to $to, so say which SQL to write for it: use_engine(connection, dialect = \"spark\")"))
    end
    can = findfirst(name -> occursin(first(name), to), ATTACHED)
    fix = can !== nothing ?
        "DuckDB can attach that database: ATTACH '$(to == "SQLite" ? "shop.db" : "...")' AS store (TYPE $(last(ATTACHED[can])), READ_ONLY)\n" *
        "  Run that on a connection to DuckDB, and give `use_engine` that connection" :
        isempty(to) ? "If it is to Spark or Databricks, say so: use_engine(connection, dialect = \"spark\")" :
        "Read the rows you need into a `DataFrame`, and use god on that"
    throw(GodError("god runs on DuckDB, Spark and Databricks, and this connection is to $(isempty(to) ? "something else" : to).\n  $fix"))
end

is_duckdb(connection) = connection isa Union{DuckDB.DB, DuckDB.Connection}

# The package a connection comes from, and the database it is to.
const DATABASES = Dict(:LibPQ => "PostgreSQL", :MySQL => "MySQL", :SQLite => "SQLite", :Oracle => "Oracle")
# The ones that DuckDB can attach, and what it calls each.
const ATTACHED = ("SQL Server" => "mssql", "PostgreSQL" => "postgres", "MySQL" => "mysql", "MariaDB" => "mysql", "SQLite" => "sqlite")

package_of(value) = parentmodule(typeof(value))

"""
The database a connection is to, in the name people call it, or `""` where the connection does
not say. Nothing is sent: the name is its own.
"""
function database(connection)
    is_duckdb(connection) && return "DuckDB"
    package = package_of(connection)
    nameof(typeof(connection)) in (:Connection, :DBConnection, :DB) || return ""
    nameof(package) === :ODBC || return get(DATABASES, nameof(package), "")
    try
        # What a driver calls its database, which is number 17 of what ODBC can be asked.
        return package.API.getinfostring(connection.dbc, 17)
    catch
        # The package has room for five letters, as in `Spark`. The reader named the driver of any other.
        named = findfirst(name -> occursin(first(name), connection.dsn), ATTACHED)
        return named === nothing ? "" : first(ATTACHED[named])
    end
end

"""
A table a connection holds: what it is called there, its columns and their kinds, and the
connection itself. This is what a pipeline keeps beside the tables it reads.
"""
struct There
    name::String
    columns::Vector{String}
    kinds::Vector{String}
    connection::Any
    dialect::String
    needs::Vector{String}
end

"""What the connection said in place of a table."""
struct NotThere
    said::String
end

hold(there::There) = there
as_built(there::There) = there
# Nobody has looked through a table that is there, so with `gaps` each of its columns may be empty in some rows.
columns_of(there::There, marked = false, gaps = false) =
    join((column_name(name) * ":" * kind * (gaps && !(kind in ("date", "timestamp")) ? "?" : "") for (name, kind) in zip(there.columns, there.kinds)), ",")

"""Whether two tables under one name are the same one. A table there is the same however often it was opened."""
one_table(this, that) = this === that
one_table(this::There, that::There) = this.name == that.name && this.connection === that.connection

"""
A table the connection in use holds, described rather than fetched.

Gives back the described table, what the connection said in place of one, or `nothing` where no
connection is in use.
"""
function in_connection(source::AbstractString)
    IN_USE[] === nothing && return nothing
    connection, dialect = IN_USE[]
    mark = dialect == "spark" ? "`" : "\""
    quoted = join((mark * replace(part, mark => mark^2) * mark for part in split(source, '.')), '.')
    asked = HELD_THERE
    try
        return lock(TURN) do
            needs = query_needs(connection)
            # **MySQL gives some text back as bytes** when DuckDB hands it a whole query, so the
            # kinds are asked for in a query it is not handed: `range` is DuckDB's own, and no
            # row is read.
            asked = "--exact-kinds" in needs ? "SELECT t.* FROM $quoted t, range(0) LIMIT 0" : "SELECT * FROM $quoted WHERE 1 = 0"
            schema = Tables.schema(asked_there(connection, asked))
            There(source, [String(name) for name in schema.names], [kind_there(type) for type in schema.types], connection, dialect, needs)
        end
    catch problem
        problem isa InterruptException && rethrow()
        return NotThere(told_there(said_there(problem, connection, asked), connection))
    end
end

"""
A plain name that the connection holds, with its schema in front.

**The line to write said `schema.visits`, and no schema has that name.** DuckDB keeps a table in
`main` where nobody says otherwise, and a newcomer has never been told it.
"""
function in_its_schema(name::AbstractString)
    now = try
        lock(() -> only(first(Tables.rows(asked_there(first(IN_USE[]), "SELECT current_schema() AS now")))), TURN)
    catch problem
        problem isa InterruptException && rethrow()
        nothing
    end
    for schema in unique([now, "main"])
        schema isa AbstractString && occursin(r"\A[A-Za-z_][A-Za-z0-9_]*\z", schema) || continue
        in_connection("$schema.$name") isa There && return "$schema.$name"
    end
    return "schema.$name"
end

"""The grammar's word for a column of this type, as it would be if it came here."""
function kind_there(type)
    isconcretetype(nonmissingtype(type)) || return "unknown"
    column = plain(type[])
    return column isa String ? "unknown" : kind_of(column)
end

# What the engine is told about a database DuckDB has attached. SQL Server and MySQL may call
# `West` and `west` one value, and DuckDB lets them. MySQL may give text back as bytes, and a
# truth as 1 or 0.
const NEEDS = Dict("mssql" => ["--exact-text"], "mysql" => ["--exact-text", "--exact-kinds"])
const HELD_THERE = "SELECT DISTINCT type FROM duckdb_databases()"

"""
The engine's flags for a query over this connection.

It is asked of the connection and not of the table, because a view held in DuckDB can read a
table that is there.
"""
function query_needs(connection)
    is_duckdb(connection) || return String[]
    held = Tables.getcolumn(Tables.columns(asked_there(connection, HELD_THERE)), 1)
    return sort!(unique(flag for kind in held for flag in get(NEEDS, kind, String[])))
end

"""
The answer of a connection to a query, as its package gives it.

A driver may keep a short place for each text and refuse a longer one. A row at a time, a text
comes whole however long it is.
"""
function asked_there(connection, sql)
    nameof(package_of(connection)) === :ODBC && return DBInterface.execute(connection, sql; iterate_rows = true)
    # **DuckDB's package ends the whole session where a connection that was closed is asked**, so
    # it is not asked. These are DuckDB's own words for it.
    is_duckdb(connection) && !isopen(connection) && error("Connection Error: Connection has already been closed")
    return DBInterface.execute(connection, sql)
end

"""
The rows a query answers with, from the connection that holds the table.

They arrive in the kinds a table here has, whichever connection sent them.
"""
function fetch_there(there::There, sql)
    rows() = fetch_rows(there.connection, sql, asked_there)
    return lock(() -> is_duckdb(there.connection) ? in_utc(rows, there.connection) : rows(), TURN)
end

"""
A DuckDB connection working in UTC for one query, and then as it was.

**A time with a zone is read and shown in UTC**, as it is over a table held here. A connection
the reader made works in the machine's zone, so `hour` said 14 beside a time shown as 20:30. One
sentence has one answer, on every machine and in every language.

A query that fails inside a transaction of the reader's own leaves the connection in UTC,
because DuckDB takes no setting until it is rolled back.
"""
function in_utc(act, connection)
    zone = try
        only(Tables.getcolumn(Tables.columns(asked_there(connection, "SELECT current_setting('TimeZone')")), 1))
    catch
        "UTC"  # Nothing to change, or the query is about to say why not.
    end
    zone == "UTC" && return act()
    DBInterface.execute(connection, "SET TimeZone = 'UTC'")
    try
        return act()
    finally
        try
            DBInterface.execute(connection, "SET TimeZone = '$(replace(zone, "'" => "''"))'")
        catch
        end
    end
end

"""
What went wrong on a connection as it was asked `sql`, in its own words.

DuckDB's package puts the whole query in front of them, which the reader never wrote.

**The package ODBC drops a message of more than 1,024 letters**, and those of Databricks are
longer, with a list of its own steps under each. The driver still holds the message, so it is
asked for here.
"""
function said_there(problem, connection, sql)
    said = chopprefix(sprint(showerror, problem), "Execute of query \"$sql\" failed: ")
    isempty(said) || return String(said)
    try
        driver, question = package_of(connection).API, connection.cursorstmt
        letters = driver.sqlwcharsize()
        text = zeros(letters, 8192)
        driver.SQLGetDiagRec(driver.gettype(question), driver.getptr(question), 1, zeros(letters, 6), Ref{Int32}(0), text, Ref{Int16}(0))
        return transcode(String, text[1:(something(findfirst(iszero, text), 8193) - 1)])
    catch
        return ""
    end
end

"""
What a connection said, with no more of it than a reader can use.

DuckDB's first line names the fault, and so does Spark's, which begins with the fault's name in
brackets. The lines under it show the query the reader never wrote, or advice for whoever wrote
it. A driver puts Java's names for the fault in front of it, so the fault is what follows the
last of them. Another connection's first two lines are kept, because the first can name only a
driver.
"""
function told_there(said, connection)
    lines = filter(!isempty, strip.(split(said, '\n')))
    isempty(lines) && return "nothing"
    is_duckdb(connection) && return String(first(lines))
    named = findfirst(line -> occursin("Exception: ", line), lines)
    fault = named === nothing ? first(lines) : last(split(lines[named], "Exception: "))
    (named !== nothing || startswith(fault, "[")) && return replace(fault, r"\s+(Search path|SQLSTATE): .*$" => "")
    line = join(split(join(first(lines, 2), " ")), " ")
    return length(line) <= 400 ? line : first(line, 397) * "..."
end

"""
Where the tables a sentence reads are: `nothing` for here, or the one that the connection to run
on is taken from.

**A table here and a table in a connection are never read together**: whoever asks brings one to
the other first. It is asked as the query runs, because writing a sentence out reads no rows.
"""
function place_of(held, sources, from_verbs)
    read = [name => held[name] for name in sources if haskey(held, name)]
    there = findfirst(each -> last(each) isa There, read)
    there === nothing && return nothing
    name, one = read[there]
    here = findfirst(each -> !(last(each) isa There), read)
    if here !== nothing
        mine = first(read[here])
        # What to write to bring a table here, in the form the sentence came in.
        bring = from_verbs ? "brought = collect(god_table(\"$name\") |> keep(...))" : "brought = run(\"$name then ...\")"
        put = is_duckdb(one.connection) ? ": DuckDB.load!(connection, $mine, \"$mine\")" : ", make a table of it there"
        throw(GodError(
            "the pipeline reads `$mine` here and `$name` in the connection, and one query cannot read both.\n" *
            "  Bring them to the same place first.\n" *
            "  To bring `$name` here, keep the rows you need and save them: $bring\n" *
            "  To put `$mine` in the connection$put"))
    end
    other = findfirst(each -> last(each).connection !== one.connection, read)
    other === nothing || throw(GodError(
        "the pipeline reads `$name` in one connection and `$(first(read[other]))` in another, and one query cannot read both.\n" *
        "  Bring them to the same place first: keep the rows you need from each, and save each with `collect`"))
    return one
end

"""Ask a query where the tables are, and give back its rows."""
function query_there(there::There, sentence, held, sources, spoken)
    args = [columns_args(held, sources; asked = sentence); spoken; "--as"; there.dialect]
    sql = ask(args, sentence)
    return again_where_it_stops(sql, text -> fetch_there(there, text), options -> ask([args; options], sentence),
                                (problem, text) -> stopped_there(problem, there.connection, text))
end

"""Why a query stopped as it ran on a connection, in the grammar's words where it wrote them."""
function stopped_there(problem, connection, sql)
    said = said_there(problem, connection, sql)
    at = findfirst("illegal: ", said)
    at === nothing && return "The connection stopped the query as it ran: $(from_last_kind(told_there(said, connection)))"
    return String(rstrip(replace(first(split(said[first(at):end], '\n')), r"\s*SQLSTATE: \w+\s*$" => "")))
end
