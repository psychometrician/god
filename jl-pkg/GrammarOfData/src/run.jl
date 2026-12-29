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
god_sql(sentence::AbstractString; columns::AbstractString) = god_sql(sentence, columns)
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
    return columns_args(held, sources; asked = sentence), String(sentence)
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
        connected(table) && throw(name_in_parts(name, table))
        is_table(table) || throw(GodError("`$name` is not a table. A table is a data frame, or one that `god_table` opens."))
    end
    passed = sort!(collect(keys(tables)))
    for (place, source) in enumerate(sources)
        haskey(tables, source) && continue
        found = at_the_top(source)
        connected(found) && throw(name_in_parts(source, found))
        # **The tables decide where a sentence runs**, so a table the connection holds comes back
        # described. A name in parts is the connection's. A bare name in both places could mean
        # either, and is refused rather than chosen.
        there = in_connection(source)
        if there isa There
            found !== nothing && is_table(found) && !('.' in source) && throw(GodError(
                "`$source` is a table here and a table in the connection, so it could mean either.\n" *
                "  For the one here, pass it by name: $called(pipeline; $source = $source)\n" *
                "  For the one in the connection, write its schema in front: `$(in_its_schema(source))`"))
            tables[source] = there
        elseif found !== nothing && !is_table(found)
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
            # **A name in parts is a table in a database**, so with no connection in use it is the
            # connection that is missing.
            there === nothing && '.' in source && isempty(unread) && near === nothing && throw(GodError(
                "the pipeline reads `$source`, which is the name of a table in a database, and no connection is in use." *
                "\n  Give god the connection first: use_engine(connection)"))
            near === nothing || (said = " Did you mean `$near`?")
            # What the connection said is shown, because a password that ran out and a table that
            # is not there look the same from here.
            nor = there isa NotThere ? " or in the connection, which said: $(rstrip(there.said, ['.', '!']))" : ""
            throw(GodError(
                "the pipeline reads a table called `$source`, and there is no such table here$nor.$said" *
                "\n  Pass it by name: $called(pipeline; $source = your_data)"))
        end
    end
    all(source -> haskey(tables, source), sources) && warn_unread(passed, sources)
    # Every table is described, read or not, so a misspelled one is offered the nearest.
    return Dict{String, Union{Held, There}}(name => hold(table) for (name, table) in tables), sources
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

# One sentence at a time, whichever of a program's tasks asks.
#
# **It also keeps Julia from tidying up while DuckDB asks about a table** (2026-12-26). DuckDB's package
# closes an old question as Julia frees it, and that waits for a lock which the question being asked
# holds: a program stopped there for good (DuckDB.jl 2.0.1). Julia frees nothing of the kind on a
# thread that holds a `ReentrantLock`.
const LOCK = ReentrantLock()
const CONNECTION = Ref{Union{Nothing, DuckDB.DB}}(nothing)

"""
One connection to DuckDB, inside this session, used for every sentence.

A time comes back in UTC whatever the computer is set to, as it does in R and Python. `any_order` is
whether rows may arrive in any, which lets DuckDB read a long table on every core. `nothing` leaves
that as it is.
"""
function connection(any_order::Union{Nothing, Bool} = false)
    if CONNECTION[] === nothing
        made = DBInterface.connect(DuckDB.DB, ":memory:")
        try
            DBInterface.execute(made, "SET TimeZone = 'UTC'")
        catch
        end
        CONNECTION[] = made
        ANY_ORDER[] = false
    end
    if any_order !== nothing && any_order != ANY_ORDER[]
        DBInterface.execute(CONNECTION[], "SET preserve_insertion_order = $(!any_order)")
        ANY_ORDER[] = any_order
    end
    return CONNECTION[]
end

const ANY_ORDER = Ref(false)

"""
Turn a sentence into a query, run it, and give back the rows.

**The tables say where it runs, and a connection in use does not.** A sentence over tables held here
runs here, so a reader connects once and never switches back and forth.
"""
function query(sentence, known::Dict{String, Union{Held, There}}, sources::Vector{String}, spoken = String[])
    there = place_of(known, sources, !isempty(spoken))
    there === nothing || return query_there(there, sentence, known, sources, spoken)
    held = Dict{String, Held}(name => table for (name, table) in known if table isa Held)
    args = [columns_args(held, sources; comes_back = true, asked = sentence); "--places"; "--any-order"; spoken]
    asked = Asked(ask(args, sentence))
    foreach(name -> haskey(held, name) && check_whole(name, held[name]), sources)
    numbers = Dict{Symbol, Any}()
    if !isempty(asked.sorted) && stands_sorted(held[first(sources)], asked.sorted, numbers)
        push!(args, "--sorted")
        asked = Asked(ask(args, sentence))
    end
    texts = Dict{Tuple{String, Symbol}, Vector{String}}()
    read = Dict(name => hand_over(held[name], asked, name, texts, name == first(sources) ? numbers : Dict()) for name in sources if haskey(held, name))
    any_order = asked.order != "place" ? false : any(table -> table.rows > LONG[], values(read)) ? true : nothing
    return lock(LOCK) do
        there = connection(any_order)
        taken = String[]
        try
            for (name, table) in read
                DuckDB.register_table(there, table, name)
                push!(taken, name)
            end
            answer = again_where_it_stops(asked.sql, text -> fetch_answer(there, text, held, asked, texts), options -> Asked(ask([args; options], sentence)).sql)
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

"""
The answer to a query, asked again in 64 bits where a number did not fit, and to say why where a text could not be read.

A whole number that a table keeps in 8, 16 or 32 bits is worked out in as many, and
DuckDB stops where the result needs more. The query with a line for each way a text may
look is 15,000 letters for one `to_number`. The plain query goes first, so a sentence
that works is asked once. `written` writes one with the options that it is given, and
`why` says why one stopped, from the error and the query.

Ctrl-C ends a sentence as it ends any other code.
"""
function again_where_it_stops(sql, fetched, written, why = stopped, options = String[], before = nothing)
    try
        return fetched(sql)
    catch problem
        problem isa InterruptException && rethrow()
        said = why(problem, sql)
        # Nothing runs after an error in a transaction of the reader's own.
        before === nothing || !occursin("transaction is aborted", said) || throw(GodError(before))
        option = occursin("met the text", said) ? "--why" : occursin("overflow", lowercase(said)) ? "--wide" : nothing
        (option === nothing || option in options) && throw(GodError(said))
        options = [options; option]
        query = written(options)
        query == sql && throw(GodError(said))
        return again_where_it_stops(query, fetched, written, why, options, said)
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
    return "DuckDB stopped the query as it ran: $(from_last_kind(first(split(strip(said), '\n'))))"
end

"""A line of DuckDB's from its last kind of error on: `Invalid Error: Conversion Error: ...` names two."""
function from_last_kind(line)
    kind = r"^[A-Z][A-Za-z]*(?: [A-Z][A-Za-z]*)* Error: "
    while (found = match(kind, line)) !== nothing && occursin(kind, chopprefix(line, found.match))
        line = chopprefix(line, found.match)
    end
    return line
end
