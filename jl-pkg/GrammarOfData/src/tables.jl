# tables.jl: a table by its name, the book's or your own.
#
# Not a word of the grammar. Every example in the manual begins with a table, and a
# reader who wants to run one should not have to type fifteen rows first. The file is
# read by DuckDB with a query the engine writes, so one file is one table in R, in
# Python and here.

const BOOK_DATA_URL = "https://psychometrician.github.io/god-book/data/"

# How long a fetch may wait, in seconds, as in R and Python.
const TIMEOUT = 60

"""
    god_table(name; text = ())

Open a table by its name.

A `data/<name>.csv` in the working folder, or in any folder above it, is read first.
Failing that, the copy published beside the book is fetched. So your own tables work
the same way: put `invoices.csv` in a `data/` folder, and `god_table("invoices")`
reads it. The file's name has to match letter for letter.

`text` names columns that must stay text, one name or several. A column of `01`, `02`
stays text by itself. A column of `1001`, `1002` comes back as numbers unless it is
named here.

An empty field and `NA` are missing. A date stays the text it was written as until
`to_date` reads it.

# Examples
```julia
using GrammarOfData
sales = god_table("sales")
survey = god_table("survey"; text = "respondent")
```
"""
function god_table(name; text = ())
    name isa AbstractString || throw(GodError(
        "god: `god_table()` takes one table name, as in `god_table(\"sales\")`. The book's appendix " *
        "\"The book's tables\" lists every one."))
    occursin(r"\A[A-Za-z0-9_-]+\z", name) || throw(GodError(
        "god: `$name` is not a table name. A name is letters, digits, `_` and `-`, as in " *
        "`god_table(\"sales\")`. It is not a path and not a file name."))
    kept = text isa AbstractString ? (text,) : text
    (kept isa Union{Tuple, AbstractVector} && all(column -> column isa AbstractString, kept)) || throw(GodError(
        "`god_table(text=)` names the columns to keep as text, one name or a list of them."))
    # Said with its type, because `collect(())` is a list of nothing at all.
    kept = String[column for column in kept]
    path = beside(name)
    path === nothing || return read_csv(name, path, kept)
    fetched = fetch_table(name)
    try
        return read_csv(name, fetched, kept)
    finally
        rm(fetched; force = true)
    end
end

"""
`data/<name>.csv`, in this folder or in any above it.

The folder's own list is what is compared, because a Mac and Windows would open
`Sales.csv` when asked for `sales.csv`, and Linux would not.
"""
function beside(name::AbstractString)
    folder = pwd()
    while true
        data = joinpath(folder, "data")
        isdir(data) && "$name.csv" in readdir(data) && return joinpath(data, "$name.csv")
        above = dirname(folder)
        above == folder && return nothing
        folder = above
    end
end

function fetch_table(name::AbstractString)
    try
        return Downloads.download(BOOK_DATA_URL * name * ".csv"; timeout = TIMEOUT)
    catch problem
        unpublished = problem isa Downloads.RequestError && problem.response.status == 404
        throw(GodError(unpublished ?
            "god: there is no table called `$name`. No `data/$name.csv` was found here or in a folder above, " *
            "and the book publishes no table by that name. Check the name, or put your own `$name.csv` in a " *
            "`data/` folder." :
            "god: no `data/$name.csv` was found here or in a folder above, and the copy published beside the " *
            "book could not be fetched. Put `$name.csv` in a `data/` folder to read it without a connection."))
    end
end

"""The file, read by DuckDB with the engine's own query."""
function read_csv(name, path, kept::Vector{String} = String[])
    written(columns) = ask(foldl((args, column) -> [args; "--text"; column], columns; init = ["--read-csv", String(path)]), "")
    function rows(sql)
        try
            return lock(() -> fetch_rows(connection(), sql), LOCK)
        catch problem
            problem isa GodError && rethrow()
            said = chopprefix(sprint(showerror, problem), "Execute of query \"$sql\" failed: ")
            throw(GodError(
                "god: `$name` could not be read as a table. Every row of a CSV needs as many fields as its " *
                "header, and a value holding a comma needs quotes around it. DuckDB said: " *
                strip(first(split(strip(said), '\n')))))
        end
    end
    if !isempty(kept)
        have = names(rows("SELECT * FROM ($(written(String[]))) LIMIT 0"))
        absent = filter(column -> !(column in have), kept)
        isempty(absent) || throw(GodError(
            "god: `$name` has no column called `$(first(absent))` to keep as text. The table has: $(join(have, ", "))"))
    end
    return rows(written(kept))
end
