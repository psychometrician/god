"""
One grammar of data manipulation, spoken here in Julia.

A sentence is a table and then one verb for each step. The same sentence works in R and
in Python.

```julia
using GrammarOfData, DataFrames
sales = DataFrame(region = ["West", "East", "West"], revenue = [100, 120, 150])
sales |> summarize(total = total(col.revenue), by = col.region)
run("sales then summarize [total] as total([revenue]) by [region]")
```

If you know a word of DataFrames.jl, pandas, polars, dplyr or SQL, the page
[The verb you know](https://psychometrician.github.io/god-book/appendices/d-the-verb-you-know.html)
says what god calls it.
"""
module GrammarOfData

import Artifacts, DataAPI, DataFrames, DBInterface, Downloads, DuckDB, LinearAlgebra, PrecompileTools, Printf, Statistics, Tables
using DataFrames: AbstractDataFrame, DataFrame, GroupedDataFrame, allowmissing, groupcols, nrow
using Dates
using UUIDs: UUID

include("errors.jl")
include("engine.jl")
include("describe.jl")
include("rows.jl")
include("connection.jl")
include("run.jl")
include("tables.jl")
include("columns.jl")
include("verbs.jl")
include("habits.jl")
include("theirs.jl")
include("docs.jl")

function __init__()
    Base.Experimental.register_error_hint(hint_and, TypeError)
    Base.Experimental.register_error_hint(hint_method, MethodError)
    Base.Experimental.register_error_hint(hint_undefined, UndefVarError)
end

export GodError, show_as, show_steps, god_sql, god_table, use_engine

# The verbs.
export keep, pick, add, summarize, take, take_last, add_rows, add_combinations, drop_duplicates,
    drop_missing, fill_missing, lengthen
# How Julia names a column, and the words about the columns.
export col, all_but, where, where_any, where_every, name, value, kind, matching, descending
# The functions.
export total, average, percentile, smallest, largest, standard_deviation, unique_count, row_count,
    row_number, first_present, lower, upper, to_number, to_text, to_date, to_datetime, round_below,
    round_above, trim, characters, replace_text, split_text, join_rows, join_text, between, starts_with,
    ends_with, is_in, is_missing, when, look_up, weekday, remainder, round_to, absolute, square_root,
    power, days_between, days_after, first_characters, last_characters, characters_from, digits_of,
    latest, running_total, previous, following, rolling

# **These are Julia's own words, given a method for god's pieces.** `sort`, `join`, `widen`,
# `first`, `last`, `log`, `contains`, `collect` and `run` need no export, because every
# session has them. The rest are exported as the same functions that DataFrames, Dates,
# Statistics and LinearAlgebra export, so loading any of those beside god makes no clash.
using DataFrames: rename
using Dates: year, month, day, hour
using LinearAlgebra: rank
using Statistics: median
export rename, year, month, day, hour, rank, median

include("first.jl")

end
