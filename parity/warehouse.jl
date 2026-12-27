# The corpus from Julia on a Databricks SQL warehouse, compared with the same call here.
#
# `warehouse.py` does this from Python and `warehouse.R` from R, each through the package that
# the book teaches. In Julia that is ODBC, with the driver that Databricks makes: finding a table,
# telling an error and making the answer a `DataFrame` all go through it.
#
# **Nothing is made in the workspace.** The tables are temporary views, and they go when the
# connection does.
#
# The corpus is shared among four sessions, and `--part 1/4` runs one of the four alone. ODBC is
# no part of god, so it needs a project that has both:
#
#     export DATABRICKS_HOST=...
#     export DATABRICKS_HTTP_PATH=/sql/1.0/warehouses/...
#     export DATABRICKS_TOKEN=...
#     export DATABRICKS_ODBC_DRIVER=/Library/databricks/databricksodbc/lib/libdatabricksodbc.dylib
#     julia --project=<a project with ODBC, DataFrames and GrammarOfData> parity/warehouse.jl

const SESSIONS = 4
const NEEDED = ("DATABRICKS_HOST", "DATABRICKS_HTTP_PATH", "DATABRICKS_TOKEN", "DATABRICKS_ODBC_DRIVER")

if !all(name -> !isempty(get(ENV, name, "")), NEEDED)
    println("no warehouse credentials or no driver in the environment, so nothing was checked from Julia.")
    exit(0)
end

if isempty(ARGS)
    # A session that stopped early says no counts, and its sentences went unasked.
    logs = [tempname() for _ in 1:SESSIONS]
    foreach(wait, [run(pipeline(ignorestatus(`$(Base.julia_cmd()) --startup-file=no --project=$(Base.active_project()) $(@__FILE__) --part $n/$SESSIONS`);
                                stdout = log, stderr = log, append = true); wait = false) for (n, log) in enumerate(logs)])
    totals, stopped = zeros(Int, 4), false
    for log in logs
        lines = readlines(log)
        counted = filter(startswith("counts "), lines)
        foreach(println, setdiff(lines, counted))
        length(counted) == 1 ? (global totals += parse.(Int, split(only(counted))[2:end])) : (global stopped = true)
    end
    println("\n$(totals[1]) agreed, $(totals[2]) refused as designed, $(totals[3]) refused alike on the data with holes, $(totals[4]) disagreed")
    stopped && println("A session stopped before its share was done, so this is not the whole corpus.")
    exit(stopped || totals[4] > 0)
end

include("compare.jl")
using ODBC

"""A table as a query that gives its rows, with every column's kind said."""
function written(table)
    kind(column) = (K = nonmissingtype(eltype(column)); K <: Integer ? "BIGINT" : K <: Real ? "DOUBLE" : "STRING")
    cell(::Missing) = "NULL"
    cell(v) = string(v)
    cell(v::AbstractString) = "'" * replace(v, "\\" => "\\\\", "'" => "\\'") * "'"
    named = ["`$name`" for name in names(table)]
    "SELECT " * join(("CAST($name AS $(kind(column))) AS $name" for (name, column) in zip(named, eachcol(table))), ", ") *
        " FROM VALUES " * join(("(" * join(map(cell, values(row)), ", ") * ")" for row in eachrow(table)), ", ") *
        " AS t(" * join(named, ", ") * ")"
end

this, of = parse.(Int, split(ARGS[2], '/'))
warehouse = ODBC.Connection(
    "Driver=$(ENV["DATABRICKS_ODBC_DRIVER"]);Host=$(ENV["DATABRICKS_HOST"]);Port=443;" *
    "HTTPPath=$(ENV["DATABRICKS_HTTP_PATH"]);SSL=1;ThriftTransport=2;AuthMech=3";
    user = "token", password = ENV["DATABRICKS_TOKEN"])
# A workspace can choose another zone for its sessions, and a time would come back as another hour.
DBInterface.execute(warehouse, "SET TIME ZONE 'UTC'")
use_engine(warehouse, dialect = "spark")
counts = compare_corpus(this, of) do tables
    for (name, table) in tables
        DBInterface.execute(warehouse, "CREATE OR REPLACE TEMPORARY VIEW `$name` AS $(written(table))")
    end
end
use_engine()
DBInterface.close!(warehouse)
tell_counts(counts)
