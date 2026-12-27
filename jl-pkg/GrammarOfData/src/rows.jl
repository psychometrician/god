# rows.jl: how a table's rows go to DuckDB, and how an answer's come back.
#
# **The engine says how little of each is needed, and this file does it.** Which columns the query
# reads, which of the reader's own rows the answer is made of and what puts them in order are lines
# above the query (`god-core/src/places.rs`), so no rule about any of it is written here. R's half
# is `rows.R` and Python's is `rows.py`.

"""
What the engine wrote: the query as `sql`, and what it asks of Julia.

`read` is the columns the query reads, for each table, or `nothing` where it reads them all.
`keys` is those of them that are text whose letters it never reads, each with its table, and `text`
the answer's columns that hold one of those. `named` is those of no known kind that it never looks
into. `place` is each table whose rows are to be numbered,
and what the numbers are called. `columns` is the answer's, each with the table and the column of
the reader's own that it is, or `nothing` for one the query holds; there is no list where the query
holds the whole answer. `order` is what puts rows that came in any order into theirs: `"place"` for
Julia, by the numbers, and `"query"` for the query. With no `order` they have to arrive as they stand.
`sorted` is the first table's columns that the first `sort` goes by, each with whether it is
descending, where a query told that the rows stand so is a shorter one.
"""
struct Asked
    sql::String
    read::Union{Nothing, Dict{String, Vector{Symbol}}}
    keys::Set{Tuple{String, Symbol}}
    named::Set{Tuple{String, Symbol}}
    text::Dict{Symbol, Tuple{String, Symbol}}
    place::Vector{Pair{String, Symbol}}
    columns::Union{Nothing, Vector{Pair{Symbol, Union{Nothing, Tuple{String, Symbol}}}}}
    order::Union{Nothing, String}
    sorted::Vector{Pair{Symbol, Bool}}
end

function Asked(said::AbstractString)
    startswith(said, "read\t") || return Asked(said, nothing, Set(), Set(), Dict(), [], nothing, nothing, [])
    head, query = split(said, "\n\n"; limit = 2)
    lines = named_lines(head)
    of(kinds...) = [line[2:end] for line in lines if first(line) in kinds]
    columns = [Symbol(name) => (isempty(own) ? nothing : (own[1], Symbol(own[2]))) for (name, own...) in of("own", "made")]
    order = of("order")
    by = isempty(of("sorted")) ? String[] : only(of("sorted"))[2:end]
    return Asked(query, Dict(table => Symbol.(names) for (table, names...) in of("read")),
                 Set((table, Symbol(column)) for (table, column) in of("key")), Set((table, Symbol(column)) for (table, column) in of("named")),
                 Dict(Symbol(name) => (table, Symbol(column)) for (name, table, column) in of("text")),
                 [table => Symbol(number) for (table, number) in of("place")], isempty(columns) ? nothing : columns, isempty(order) ? nothing : only(only(order)),
                 [Symbol(column) => way == "descending" for (column, way) in Iterators.partition(by, 2)])
end

"""Lines of names with a tab between them, as they were before the engine wrote each on one."""
named_lines(said) = [[foldl(replace, ("%0D" => "\r", "%0A" => "\n", "%09" => "\t", "%25" => "%"); init = String(name))
                      for name in split(line, '\t')] for line in split(said, '\n'; keepempty = false)]

# -- in ------------------------------------------------------------------------------

"""
Refuse a table whose columns are not all as long as it is.

**A named tuple of columns is a table, and nothing makes its columns of one length** (2026-12-26). A
count by a short column was of that column and not of the table, and what follows here reads each
column to the table's last row.
"""
function check_whole(name::AbstractString, held::Held)
    uneven = findfirst(column -> length(column) != held.rows, held.columns)
    uneven === nothing || throw(GodError(
        "the table `$name` cannot be read: it has $(held.rows) rows, and its column `$(held.names[uneven])` has " *
        "$(length(held.columns[uneven])) values. Make the table again with `DataFrame`, so that every column has a value for each row"))
end

"""
Whether an answer can take this column from the reader's table.

**An answer made of rows the reader already holds does not have to be sent back**, and to make every
text of a million rows again took most of the time. Which columns of an answer those are is the
engine's to say. This says only which kinds come back as they went in.

A column that DuckDB's package cannot read does too, so a table with one works wherever the
sentence only carries it.
"""
comes_back(held::Held, name::Symbol) =
    haskey(held.categories, name) || haskey(held.refused, name) || nonmissingtype(eltype(held[name])) in COMES_BACK

const COMES_BACK = (Bool, Int8, Int16, Int32, Int64, UInt8, UInt16, UInt32, UInt64, Float32, Float64, String, Date, DateTime)

"""
The columns of a table that the query reads, and each row's number where it asks for one.

A column that DuckDB's package cannot read is refused here, and is no matter where the sentence
never looks into it.

**Text whose letters the query never reads goes by number**, numbered in the order of its letters,
so that DuckDB finds two alike or puts one first as it would by them. A million small groups took
111 ms by their text and 40 so (2026-12-26). What the numbers of each stand for is left in `texts`,
and those that were made already are in `known`.
"""
function hand_over(held::Held, asked::Asked, name::AbstractString, texts, known = Dict())
    names = asked.read === nothing ? copy(held.names) : copy(asked.read[name])
    refused = [each => held.refused[each] for each in names if haskey(held.refused, each) && !((name, each) in asked.named)]
    isempty(refused) || throw(GodError(not_taken(name, refused)))
    columns = AbstractVector[haskey(held.refused, each) ? fill(false, held.rows) : held[each] for each in names]
    for (i, each) in enumerate(names)
        (name, each) in asked.keys && held.rows > LONG[] || continue
        numbers = get(() -> by_number(columns[i]), known, each)
        numbers === nothing || ((columns[i], texts[(name, each)]) = numbers)
    end
    for (table, number) in asked.place
        table == name && (push!(names, number); push!(columns, Base.OneTo(Int32(held.rows))))
    end
    return Held(names, columns)
end

# Past how many rows a table is read on every core, where its rows may arrive in any order, and its
# text goes by number, and how many different texts are too many to gain by it.
const LONG, DIFFERENT = Ref(50_000), 10_000

"""
Whether every row of a long table stands where a `sort` by these columns would put it.

**A table with days in it mostly stands in the order of its days already** (2026-12-26). A look along
a million of them takes a fifth of a millisecond, and to sort them ten. A missing value says no. The
numbers that a column of text goes by are left in `numbers`, for `hand_over`.
"""
function stands_sorted(held::Held, sorted, numbers)
    held.rows > LONG[] || return false
    of_one_order = Union{Missing, Bool, Base.BitInteger, Base.IEEEFloat, AbstractString, Date, DateTime}
    all(((name, _),) -> !haskey(held.refused, name) && eltype(held[name]) <: of_one_order, sorted) || return false
    stand(columns, rows) = begin
        # Which rows the columns before left level with the one after them.
        level = length(sorted) > 1 ? fill(true, rows) : nothing
        all(((column, (_, down)),) -> stands_along(column, rows, down, level), zip(columns, sorted))
    end
    # A table in another order mostly says so in its first rows.
    columns = AbstractVector[held[name] for (name, _) in sorted]
    stand(columns, min(held.rows - 1, STRETCH)) || return false
    for (i, (name, _)) in enumerate(sorted)
        eltype(columns[i]) <: Union{Missing, AbstractString} || continue
        numbers[name] = by_number(columns[i])
        numbers[name] === nothing || (columns[i] = first(numbers[name]))
    end
    return stand(columns, held.rows - 1)
end

const STRETCH = 4096

function stands_along(column, count, down, level)
    stands = Threads.Atomic{Bool}(true)
    Threads.@threads for rows in collect(Iterators.partition(1:count, STRETCH))
        stands[] && !stretch_stands(column, rows, down, level) && (stands[] = false)
    end
    return stands[]
end

function stretch_stands(column, rows, down, level)
    @inbounds for i in rows
        level === nothing || level[i] || continue
        before, after = column[i], column[i + 1]
        (before === missing || after === missing || !(down ? before >= after : before <= after)) && return false
        level === nothing || (level[i] = before == after)
    end
    return true
end

"""The number of each text in a column, by the order of the letters, and `missing` where it is 0."""
struct Numbers <: AbstractVector{Union{Missing, Int16}}
    held::Vector{Int16}
end
Base.size(numbers::Numbers) = size(numbers.held)
Base.@propagate_inbounds Base.getindex(numbers::Numbers, i::Int) = (n = numbers.held[i]; n == 0 ? missing : n)

"""
The number of each text in a column, numbered in the order of their letters, and the texts in that
order. `nothing` where it holds none, or too many different ones.
"""
function by_number(column::AbstractVector, most = DIFFERENT)
    isempty(column) && return nothing
    pieces = collect(Iterators.partition(eachindex(column), cld(length(column), Threads.nthreads())))
    numbers, found = Vector{Int16}(undef, length(column)), Vector{Union{Nothing, Vector{String}}}(undef, length(pieces))
    Threads.@threads for p in eachindex(pieces)
        found[p] = number!(numbers, column, pieces[p], most)
    end
    any(isnothing, found) && return nothing
    texts = sort!(unique(Iterators.flatten(found)))
    (isempty(texts) || length(texts) > most) && return nothing
    place = Dict(text => Int16(i) for (i, text) in enumerate(texts))
    Threads.@threads for p in eachindex(pieces)
        becomes = Int16[place[text] for text in found[p]]
        @inbounds for i in pieces[p]
            numbers[i] == 0 || (numbers[i] = becomes[numbers[i]])
        end
    end
    return Missing <: eltype(column) ? Numbers(numbers) : numbers, texts
end

"""The texts in one piece of a column, as it meets them, with each row's number among them. `nothing` past `most`."""
function number!(numbers, column, piece, most)
    slots, texts, hashes = zeros(Int16, 1024), String[], UInt[]
    @inbounds for i in piece
        text = column[i]
        text === missing && (numbers[i] = 0; continue)
        hashed = hash(text)
        at = slot(hashed, slots)
        while (n = slots[at]) != 0 && !(hashes[n] == hashed && texts[n] == text)
            at = slot(at, slots)
        end
        if n == 0
            length(texts) == most && return nothing
            push!(texts, text)
            push!(hashes, hashed)
            n = slots[at] = length(texts)
            # Never more than half full, so that a free place is near.
            2n > length(slots) && (slots = with_room(hashes, 4length(slots)))
        end
        numbers[i] = n
    end
    return texts
end

"""The place of a hash among as many slots as there are, and the one after a place."""
slot(at, slots) = (at & (length(slots) - 1)) + 1

function with_room(hashes, room)
    slots = zeros(Int16, room)
    for (n, hashed) in enumerate(hashes)
        at = slot(hashed, slots)
        while slots[at] != 0
            at = slot(at, slots)
        end
        slots[at] = n
    end
    return slots
end

# -- out -----------------------------------------------------------------------------

"""The columns of a query's answer, by name."""
function fetched(there, sql, asked = DBInterface.execute)
    answer = Tables.columns(asked(there, sql))
    return Dict{Symbol, AbstractVector}(name => Tables.getcolumn(answer, name) for name in Tables.columnnames(answer)), collect(Symbol, Tables.columnnames(answer))
end

"""The answer to a query, as it stands there."""
function fetch_rows(there, sql, asked = DBInterface.execute)
    columns, names = fetched(there, sql, asked)
    return DataFrame([answered(columns[name]) for name in names], names; copycols = false)
end

"""
The answer to a query, from the rows of the reader's tables that it named and what it made. `texts`
is what the numbers of a column stand for, for each that went by number.
"""
function fetch_answer(there, sql, held::Dict{String, Held}, asked::Asked, texts)
    made, names = fetched(there, sql)
    said = Dict(name => texts[own] for (name, own) in asked.text if haskey(texts, own))
    given(name, values) = haskey(said, name) ? rows_at(said[name], values) : answered(values)
    asked.columns === nothing && return DataFrame([given(name, made[name]) for name in names], names; copycols = false)
    places = [table => made[number] for (table, number) in asked.place if haskey(made, number)]
    order = asked.order == "place" ? in_order(last.(places), [held[table].rows for (table, _) in places]) : nothing
    at = Dict(table => (order === nothing ? place : rows_at(place, order)) for (table, place) in places)
    function column(name, own)
        own === nothing && return given(name, order === nothing ? made[name] : rows_at(made[name], order))
        table, own_name = own
        # A category is the reader's own column and picks its own rows, so it keeps its order.
        category = get(held[table].categories, own_name, nothing)
        return category === nothing ? answered(rows_at(held[table][own_name], at[table])) : own_rows_at(category, at[table])
    end
    return DataFrame([column(name, own) for (name, own) in asked.columns], first.(asked.columns); copycols = false)
end

"""
Which row of an answer is to stand first, which second and so on, so that they stand as they did in
the reader's tables. `nothing` where they do already.

`places` is where each row stood in each table, and `rows` how many each table has. **To count is
one pass over the rows**, where to sort a million took longer than most questions (2026-12-26).
"""
function in_order(places, rows)
    leading = first(places)
    all(i -> isless(leading[i], leading[i + 1]), 1:(length(leading) - 1)) && return nothing
    # A row that a join gave two partners stands by the place of the second as well.
    order = Base.OneTo(Int32(length(leading)))
    for (place, count) in Iterators.reverse(zip(places, rows))
        order = counted(order, place, count)
    end
    return order
end

"""The same rows by their place in a table of `rows` rows, those with one place as they stood and those with none last."""
function counted(order, place, rows)
    next = zeros(Int32, rows + 2)
    here(row) = (at = place[row]; at === missing ? rows + 1 : Int(at))
    @inbounds for row in eachindex(place)
        next[here(row) + 1] += 1
    end
    next[1] = 1
    accumulate!(+, next, next)
    out = Vector{Int32}(undef, length(place))
    @inbounds for row in order
        at = here(row)
        out[next[at]] = row
        next[at] += 1
    end
    return out
end

"""The rows of a column at some places, on every core, and `missing` where there is none."""
function rows_at(column::AbstractVector{T}, at::AbstractVector) where {T}
    out = Vector{Missing <: eltype(at) ? Union{Missing, T} : T}(undef, length(at))
    Threads.@threads for i in eachindex(at)
        @inbounds out[i] = (place = at[i]) === missing ? missing : column[place]
    end
    return out
end

"""The same of a column of categories, which picks its own rows."""
function own_rows_at(column, at)
    any(ismissing, at) || return column[convert(Vector{nonmissingtype(eltype(at))}, at)]
    isempty(column) && return Vector{Union{Missing, eltype(column)}}(missing, length(at))
    out = allowmissing(column[coalesce.(at, 1)])
    out[ismissing.(at)] .= missing
    return out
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
    for (name, came...) in named_lines(carried())
        # Taken from the reader's own column, with its order.
        (category(answer[!, name]) === nothing && !hasproperty(answer[!, name], :levels)) || continue
        found = [get(held[table].categories, Symbol(column), nothing) for (table, column) in Iterators.partition(came, 2)]
        any(isnothing, found) && continue
        length(unique(order_of(column) for column in found)) == 1 || continue
        # Each value as the reader's own column holds it, and the answer is picked out of them.
        kinds = length(found) == 1 ? only(found) : reduce(vcat, map(unique, found))
        any(ismissing, answer[!, name]) && !any(ismissing, kinds) && (kinds = push!(allowmissing(kinds), missing))
        place = found_first(kinds, Set{Any}(answer[!, name]))
        place === nothing || (answer[!, name] = kinds[[place[v] for v in answer[!, name]]])
    end
    return answer
end

"""Where each of some values first stands in a column of categories, or `nothing` where one is not in it."""
function found_first(column, values)
    place = Dict{Any, Int}()
    for (i, v) in enumerate(column)
        length(place) == length(values) && break
        value = ismissing(v) ? missing : DataAPI.unwrap(v)
        value in values && get!(place, value, i)
    end
    return length(place) == length(values) ? place : nothing
end

"""The order a column of categories holds: said by the column itself, or by its values."""
order_of(column) = hasproperty(column, :levels) ? column.levels : DataAPI.unwrap.(DataAPI.levels(column))

"""A column that held only `missing`, and that a sentence only carried, as it was."""
function as_it_came!(answer::DataFrame, tables)
    for held in tables, (name, column) in zip(held.names, held.columns)
        kind_of(column) == "empty-truth" && hasproperty(answer, name) && eltype(answer[!, name]) <: Union{Missing, Bool} &&
            all(ismissing, answer[!, name]) && (answer[!, name] = fill(missing, nrow(answer)))
    end
    return answer
end
