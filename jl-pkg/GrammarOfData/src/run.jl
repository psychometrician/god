# run.jl: the text form. Find the tables a sentence names, ask the engine for the
# query, and have DuckDB run it.
#
# **It does not read the sentence.** Which tables a sentence reads is asked of the
# engine (`--needs`), because a second reader of the text would be a second grammar.

"""
    run(sentence; tables...)

Run a sentence and give back a `DataFrame`.

The table named at the head of the sentence is looked up among the names you made at
the top level: in the REPL, in a notebook, or in a script. Inside a function, pass it
by name, because a function in Julia cannot see the names of the one that called it.

Any table works that follows the Tables.jl interface: a `DataFrame`, a `CSV.File`, an
`Arrow.Table`, or a named tuple of vectors. Your own table is not changed.

`run` is Julia's own word for starting a program, and ``run(`ls`)`` still does that.

# Examples
```julia
using GrammarOfData, DataFrames
sales = DataFrame(region = ["West", "East", "West"], revenue = [100, 120, 150])
run("sales then keep where [region] is \\"West\\"")

function west(orders)
    run("orders then keep where [region] is \\"West\\""; orders)
end
```
"""
function Base.run(sentence::AbstractString; tables...)
    held, sources = resolve(sentence, given(tables), "run")
    return query(sentence, held, sources)
end

"""
    show_as(sentence, language = "dplyr"; tables...)

The same sentence, written in a language you may already know.

`language` is `"sql"`, `"spark"`, `"dplyr"`, `"pandas"`, `"polars"`, `"pyspark"`, or
`"god"` itself. The answer is a text that shows itself as code. Nothing runs.

# Examples
```julia
using GrammarOfData, DataFrames
sales = DataFrame(region = ["West", "East"], revenue = [100, 120])
show_as("sales then keep where [region] is \\"West\\"", "sql")
```
"""
function show_as(sentence, language = "dplyr"; tables...)
    language isa AbstractString || throw(GodError(
        "`show_as` takes the language to write second, " *
        (is_table(language) ? "and was given a table there. A table is passed by name." :
         "as one name in quotes such as `\"sql\"`, and what came second is not one.")))
    args, text = asking(sentence, given(tables), "show_as")
    return Written(ask([args; "--as"; String(language)], text))
end

"""
    show_steps(sentence; tables...)

What a sentence does to the table, step by step. Nothing runs.

A prompt shows it as a ladder of text and a notebook as a picture. `.text` and `.svg`
give either one as a text, for writing to a file.

# Examples
```julia
using GrammarOfData, DataFrames
sales = DataFrame(region = ["West", "East"], revenue = [100, 120])
show_steps("sales then keep where [region] is \\"West\\" then take 1")
```
"""
show_steps(sentence; tables...) = Steps(asking(sentence, given(tables), "show_steps")..., Dict{String, String}())

"""
    god_sql(sentence, columns)

The query a sentence becomes, for a table that is only described.

`columns` names each column and its kind, as in `"region:text,revenue:number"`.

# Examples
```julia
using GrammarOfData
print(god_sql("sales then take 1", "region:text,revenue:number"))
```
"""
god_sql(sentence::AbstractString, columns::AbstractString) =
    Written(ask(["--columns", String(columns)], sentence))

# -- what `show_as` and `show_steps` give back -------------------------------------

"""A text that shows itself the way it will be read, with no quotes and no `\\n`."""
struct Written <: AbstractString
    text::String
end

Base.ncodeunits(written::Written) = ncodeunits(written.text)
Base.codeunit(written::Written) = codeunit(written.text)
Base.codeunit(written::Written, place::Integer) = codeunit(written.text, place)
Base.isvalid(written::Written, place::Integer) = isvalid(written.text, place)
Base.iterate(written::Written, place::Integer = 1) = iterate(written.text, place)
Base.String(written::Written) = written.text
Base.show(io::IO, ::MIME"text/plain", written::Written) = print(io, rstrip(written.text, '\n'))

struct Steps
    args::Vector{String}
    sentence::String
    drawn::Dict{String, String}
end

Base.propertynames(::Steps) = (:text, :svg)
function Base.getproperty(steps::Steps, name::Symbol)
    name in (:text, :svg) || return getfield(steps, name)
    # Drawn when it is asked for, and once.
    return get!(getfield(steps, :drawn), String(name)) do
        ask([getfield(steps, :args); "--draw"; String(name)], getfield(steps, :sentence))
    end
end
Base.show(io::IO, steps::Steps) = print(io, rstrip(steps.text, '\n'))
Base.show(io::IO, ::MIME"text/html", steps::Steps) = print(io, steps.svg)

# -- finding the tables ------------------------------------------------------------

given(tables) = Dict{String, Any}(String(name) => table for (name, table) in pairs(tables))

"""Which tables a sentence reads, and how they are described, for what asks and does not run."""
function asking(sentence, tables, called)
    held, sources = resolve(sentence, tables, called)
    return columns_args(held, sources), String(sentence)
end

"""
Every table a sentence reads, held ready, and their names in the order the sentence has them.

**Only the first is refused here.** One that comes later is left for the grammar, which
refuses it with the tables it was given and the nearest of their names.
"""
function resolve(sentence, tables::Dict{String, Any}, called)
    sentence isa AbstractString || throw(GodError(
        "`$called` takes the pipeline first, as text, and what came first is " *
        "$(is_table(sentence) ? "a table" : "not text")."))
    sources = String.(split(ask(["--needs"], sentence), '\n'; keepempty = false))
    for (name, table) in tables
        is_table(table) || throw(GodError("`$name` is not a table."))
    end
    passed = sort!(collect(keys(tables)))
    for (place, source) in enumerate(sources)
        haskey(tables, source) && continue
        found = at_the_top(source)
        if found !== nothing && !is_table(found)
            throw(GodError(
                "the pipeline reads a table called `$source`, and the `$source` nearest it is not a table." *
                "\n  Pass the table by name: $called(pipeline; $source = your_data)"))
        elseif found !== nothing
            tables[source] = found
        elseif place == 1
            unread = filter(name -> !(name in sources), passed)
            said = isempty(unread) ? "" :
                " It was given $(join(("`$name`" for name in unread), ", ")), which it does not read."
            near = isempty(unread) ? table_near(source) : nothing
            near === nothing || (said = " Did you mean `$near`?")
            throw(GodError(
                "the pipeline reads a table called `$source`, and there is no such table here.$said" *
                "\n  Pass it by name: $called(pipeline; $source = your_data)"))
        end
    end
    all(source -> haskey(tables, source), sources) && warn_unread(passed, sources)
    # Every table is described, read or not, so a misspelled one is offered the nearest.
    return Dict{String, Held}(name => hold(name, table) for (name, table) in tables), sources
end

"""
A name made at the top level, or `nothing`.

`invokelatest` is what sees a name made after this code was compiled. A name that is
Julia's own, such as `sum`, is no table and nobody meant it for one.
"""
function at_the_top(name::AbstractString)
    symbol = Symbol(name)
    Base.invokelatest(isdefined, Main, symbol) || return nothing
    value = Base.invokelatest(getglobal, Main, symbol)
    (value isa Function || value isa Type || value isa Module) && return nothing
    return value
end

"""A table at the top level whose name is within two edits of this one, or `nothing`."""
function table_near(name::AbstractString)
    for other in Base.invokelatest(names, Main; all = false)
        said = String(other)
        said != name && edits(said, name) <= 2 && is_table(at_the_top(said)) && return said
    end
    return nothing
end

"""How many letters have to change to make one word the other."""
function edits(a::AbstractString, b::AbstractString)
    from, to = collect(a), collect(b)
    row = collect(0:length(to))
    for (i, letter) in enumerate(from)
        above, row[1] = row[1], i
        for (j, other) in enumerate(to)
            above, row[j + 1] = row[j + 1], min(row[j + 1] + 1, row[j] + 1, above + (letter != other))
        end
    end
    return last(row)
end

function warn_unread(passed, sources)
    unread = filter(name -> !(name in sources), passed)
    isempty(unread) && return
    one = length(unread) == 1
    warn("god: $(join(("`$name`" for name in unread), ", ")) $(one ? "was" : "were") given, and the pipeline " *
         "never reads $(one ? "it" : "them"). It reads: $(join(sources, ", "))")
    return
end

# -- running it --------------------------------------------------------------------

const LOCK = ReentrantLock()
const CONNECTION = Ref{Union{Nothing, DuckDB.DB}}(nothing)

"""
One connection to DuckDB, inside this session, used for every sentence.

A time comes back in UTC whatever the computer is set to, as it does in R and Python.
"""
function connection()
    if CONNECTION[] === nothing
        made = DBInterface.connect(DuckDB.DB, ":memory:")
        try
            DBInterface.execute(made, "SET TimeZone = 'UTC'")
        catch
        end
        CONNECTION[] = made
    end
    return CONNECTION[]
end

"""Turn a sentence into a query, run it, and give back the rows."""
function query(sentence, held::Dict{String, Held}, sources::Vector{String}, spoken = String[])
    args = [columns_args(held, sources); spoken]
    sql = ask(args, sentence)
    return lock(LOCK) do
        there = connection()
        taken = String[]
        try
            for name in sources
                haskey(held, name) || continue
                DuckDB.register_table(there, held[name], name)
                push!(taken, name)
            end
            answer = wide_where_it_stops(sql, text -> fetch_rows(there, text), () -> ask([args; "--wide"], sentence))
            as_it_came!(answer, (held[name] for name in taken))
            return in_their_order!(answer, held, () -> ask([args; "--carried"], sentence))
        finally
            # A name in one sentence must not be found by the next.
            for name in taken
                try
                    DuckDB.unregister_table(there, name)
                catch
                end
            end
        end
    end
end

function fetch_rows(there, sql)
    answer = Tables.columns(DBInterface.execute(there, sql))
    return DataFrame([answered(Tables.getcolumn(answer, name)) for name in Tables.columnnames(answer)],
                     collect(Symbol, Tables.columnnames(answer)); copycols = false)
end

"""
The answer to a query, asked again in 64 bits where a number did not fit.

A whole number that a table keeps in 8, 16 or 32 bits is worked out in as many, and
DuckDB stops where the result needs more. The plain query goes first, so a sentence
that works is asked once.
"""
function wide_where_it_stops(sql, fetched, wider)
    try
        return fetched(sql)
    catch first
        occursin("overflow", lowercase(sprint(showerror, first))) || throw(GodError(stopped(first, sql)))
        wide = wider()
        wide == sql && throw(GodError(stopped(first, sql)))
        try
            return fetched(wide)
        catch again
            throw(GodError(stopped(again, wide)))
        end
    end
end

"""
Why a query stopped as it ran, in the grammar's words where it wrote them.

The engine begins each of its own refusals `illegal: `, and DuckDB's package puts the
whole query in front of it, which the reader never wrote. Any other stop is DuckDB's
own, and its first line is shown from its last kind of error on.
"""
function stopped(problem, sql)
    said = chopprefix(sprint(showerror, problem), "Execute of query \"$sql\" failed: ")
    at = findfirst("illegal: ", said)
    at === nothing || return String(rstrip(first(split(said[first(at):end], '\n'))))
    line = String(first(split(strip(said), '\n')))
    kind = r"^[A-Z][A-Za-z]*(?: [A-Z][A-Za-z]*)* Error: "
    while (found = match(kind, line)) !== nothing && occursin(kind, chopprefix(line, found.match))
        line = chopprefix(line, found.match)
    end
    return "DuckDB stopped the query as it ran: $line"
end

"""
A column of categories that a sentence only carried, back with the order it had.

**The sentence never reads that order**: a category is text to the grammar and sorts by its
letters, on every engine and in every language. But the column that comes out is the
reader's own, and as plain text it draws Friday first in a plot. Which columns are only
carried is the engine's to say, and it is asked only where a table has a category. A column
that holds rows of two tables has an order only where both gave it the same.
"""
function in_their_order!(answer::DataFrame, held, carried)
    all(table -> isempty(table.categories), values(held)) && return answer
    plain_text(said) = foldl(replace, ("%0D" => "\r", "%0A" => "\n", "%09" => "\t", "%25" => "%"); init = said)
    for line in split(carried(), '\n'; keepempty = false)
        name, came... = map(plain_text, split(line, '\t'))
        found = [get(held[table].categories, Symbol(column), nothing) for (table, column) in Iterators.partition(came, 2)]
        any(isnothing, found) && continue
        length(unique(DataAPI.unwrap.(DataAPI.levels(column)) for column in found)) == 1 || continue
        # One of each value, as the reader's own column holds it, and the answer is picked out of them.
        kinds = reduce(vcat, map(unique, found))
        any(ismissing, answer[!, name]) && !any(ismissing, kinds) && (kinds = push!(allowmissing(kinds), missing))
        place = Dict{Any, Int}(ismissing(v) ? missing => i : DataAPI.unwrap(v) => i for (i, v) in enumerate(kinds))
        rows = [get(place, v, 0) for v in answer[!, name]]
        any(iszero, rows) || (answer[!, name] = kinds[rows])
    end
    return answer
end

"""A column that held only `missing`, and that a sentence only carried, as it was."""
function as_it_came!(answer::DataFrame, tables)
    for held in tables, (name, column) in zip(held.names, held.columns)
        kind_of(column) == "empty-truth" && hasproperty(answer, name) && eltype(answer[!, name]) <: Union{Missing, Bool} &&
            all(ismissing, answer[!, name]) && (answer[!, name] = fill(missing, nrow(answer)))
    end
    return answer
end
