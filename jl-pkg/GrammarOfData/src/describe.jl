# describe.jl: a table, as the grammar is told of it and as DuckDB is handed it.
#
# **This is the one thing the binding knows that the grammar does not**: what Julia
# calls a column's kind. The words are few on purpose, because the grammar draws only
# the distinctions that change whether a sentence is legal.

"""Whether this is something the grammar can describe and DuckDB can read."""
is_table(x) = !(x isa AbstractString) && !(x isa Module) && !(x isa AbstractDict && isempty(x)) && Tables.istable(x)

# A table held as its names and its columns. `Tables.columntable` would make one type
# from all the names together, and Julia compiles that anew for every table it meets.
struct Held
    names::Vector{Symbol}
    columns::Vector{AbstractVector}
    place::Dict{Symbol, Int}
    rows::Int
    categories::Dict{Symbol, AbstractVector}    # as the reader has them, with their order
    refused::Dict{Symbol, String}               # what a column holds that DuckDB's package cannot read
    zones::Dict{Symbol, Pair{String, String}}   # the zone of a column's times where it is not UTC, and how to make them plain ones
end

function Held(names::Vector{Symbol}, columns::Vector{AbstractVector}, categories = Dict{Symbol, AbstractVector}(), refused = Dict{Symbol, String}(),
              zones = Dict{Symbol, Pair{String, String}}())
    Held(names, columns, Dict(name => i for (i, name) in enumerate(names)),
         isempty(columns) ? 0 : length(first(columns)), categories, refused, zones)
end

Base.getindex(held::Held, name::Symbol) = held.columns[held.place[name]]
Tables.istable(::Type{Held}) = true
Tables.columnaccess(::Type{Held}) = true
Tables.columns(held::Held) = held
Tables.columntable(held::Held) = held
Tables.columnnames(held::Held) = held.names
Tables.getcolumn(held::Held, name::Symbol) = held[name]
Tables.getcolumn(held::Held, place::Int) = held.columns[place]
Tables.rowcount(held::Held) = held.rows

"""A reader's table, with every column in a kind that DuckDB has, where there is one."""
function hold(table)
    read = Tables.columns(table)
    names = Symbol[Symbol(n) for n in Tables.columnnames(read)]
    columns = AbstractVector[]
    refused = Dict{Symbol, String}()
    categories = Dict{Symbol, AbstractVector}()
    zones = Dict{Symbol, Pair{String, String}}()
    for each in Tables.columnnames(read)
        given = Tables.getcolumn(read, each)
        zone = zone_of(given)
        zone === nothing || (zones[Symbol(each)] = zone => (Missing <: eltype(given) ? "passmissing(DateTime)" : "DateTime"))
        # A column may say its order itself, over plain text, as gog's own tables do.
        (category(given) === nothing && !hasproperty(given, :levels)) || (categories[Symbol(each)] = given)
        column = plain(given)
        column isa String && (refused[Symbol(each)] = column)
        push!(columns, column isa String ? given : column)
    end
    return Held(names, columns, categories, refused, zones)
end

"""
The name of the first zone in a column of times that is not UTC, or `nothing`.

**god works with a time in UTC, and the hour of 08:30 in Chicago is 14 there** (2026-12-27). The
engine says so where a sentence reads such a clock.
"""
function zone_of(column::AbstractVector)
    kind = nonmissingtype(eltype(column))
    isconcretetype(kind) && nameof(kind) === :ZonedDateTime || return nothing
    before = nothing
    for moment in skipmissing(column)
        zone = parentmodule(kind).timezone(moment)
        zone == before && continue
        string(zone) in ("UTC", "GMT", "Etc/UTC", "Etc/GMT", "UCT", "Zulu") || return string(zone)
        before = zone
    end
    return nothing
end

zones_of(held::Held) = Base.sort!(collect(held.zones); by = first)
zones_of(_) = ()

const TAKEN = Union{Bool, Int8, Int16, Int32, Int64, Int128, UInt8, UInt16, UInt32, UInt64,
                    Float32, Float64, String, Date, DateTime, Time}

"""
A column in a kind that DuckDB takes, or the words for what it holds where there is none.

**A column that holds nothing but `missing` is handed over as true and false with every
value missing.** DuckDB's package has no kind for it and waits forever where it meets
one. It is what R makes of the same column.
"""
function plain(column::AbstractVector)
    kind = nonmissingtype(eltype(column))
    isconcretetype(kind) && kind <: TAKEN && return column
    isconcretetype(kind) || return looked_at(column)
    kind <: AbstractString && return each_as(String, String, column)
    kind <: Union{Symbol, AbstractChar, Base.Enum, UUID} && return each_as(String, string, column)
    kind <: Real && return numbers(column, kind)
    # A category is handed over as the value it stands for.
    value = category(column)
    value === nothing || return plain(each_as(value, DataAPI.unwrap, column))
    # A time with a zone is the same moment in UTC, as R and Python give it.
    nameof(kind) === :ZonedDateTime &&
        return each_as(DateTime, moment -> DateTime(moment, parentmodule(kind).UTC), column)
    kind <: Union{Period, Dates.CompoundPeriod} && return "lengths of time"
    kind <: Union{AbstractArray, Tuple, AbstractSet} && return "lists"
    kind <: Complex && return "complex numbers"
    return "values of the type `$kind`"
end

"""The kind of the values behind a column of categories, or `nothing` for any other column."""
function category(column::AbstractVector)
    kind = nonmissingtype(eltype(column))
    isconcretetype(kind) || return nothing
    value = Base.promote_op(DataAPI.unwrap, kind)
    return value === kind || value === Any || value === Union{} ? nothing : value
end

"""
A column that says only that it may hold anything, by what it does hold.

`nothing` is a missing value here, as `None` is in Python: it is how a table read from
JSON writes one.
"""
function looked_at(column)
    hole(v) = ismissing(v) || v === nothing
    kinds = Set{Type}(typeof(v) for v in column if !hole(v))
    isempty(kinds) && return Vector{Union{Missing, Bool}}(missing, length(column))
    filled(::Type{T}) where {T} = any(hole, column) ?
        Union{Missing, T}[hole(v) ? missing : v for v in column] : T[v for v in column]
    length(kinds) == 1 && return plain(filled(only(kinds)))
    all(kind -> kind <: AbstractString, kinds) && return each_as(String, String, filled(AbstractString))
    all(kind -> kind <: Real && !(kind <: Bool), kinds) &&
        return numbers(filled(Real), all(kind -> kind <: Integer, kinds) ? Integer : Real)
    return "values of more than one kind"
end

each_as(::Type{T}, how, column) where {T} =
    Missing <: eltype(column) ?
    Union{Missing, T}[ismissing(v) ? missing : how(v) for v in column] : T[how(v) for v in column]

"""Numbers DuckDB has no kind for: whole ones in 64 bits where they fit, and any other as a fraction."""
function numbers(column, kind)
    present = skipmissing(column)
    kind <: Integer && all(v -> typemin(Int64) <= v <= typemax(Int64), present) && return each_as(Int64, Int64, column)
    return each_as(Float64, Float64, column)
end

function not_taken(name, refused)
    names = ["`$(first(each))`" for each in refused]
    listed = length(names) == 1 ? only(names) : join(names, ", ", " and ")
    one = length(names) == 1
    held = unique(last.(refused))
    them = one ? "it" : "them"
    # DuckDB has lists and lengths of time, and its package for Julia reads neither from a table.
    why = held == ["complex numbers"] ? "DuckDB has no kind for" : "DuckDB's package for Julia cannot read"
    return "DuckDB could not take the table `$name`: $(one ? "its column" : "its columns") $listed " *
           "$(one ? "holds" : "hold") $(join(held, " and ")), which $why. " *
           "Leave $them out of the table, or convert $them first"
end

# Written as `%XX` in a column's name: the characters the list is built from, `%` itself,
# and every space, which the engine would otherwise trim. R and Python write the same.
const ENCODED = ("%" => "%25", "," => "%2C", "=" => "%3D", ":" => "%3A",
                 " " => "%20", "\t" => "%09", "\n" => "%0A", "\r" => "%0D")

column_name(name) = foldl((said, pair) -> replace(said, pair), ENCODED; init = String(name))

"""A table's columns, in the grammar's words, each with a `+` where an answer can take it from the table."""
columns_of(held::Held, marked = false, gaps = false) =
    join((column_name(name) * ":" * kind_of(column) * gap_in(column, gaps) * (marked && comes_back(held, name) ? "+" : "")
          for (name, column) in zip(held.names, held.columns)), ",")

function kind_of(column::AbstractVector)
    kind = nonmissingtype(eltype(column))
    if kind <: Bool
        return Missing <: eltype(column) && !isempty(column) && all(ismissing, column) ? "empty-truth" : "truth"
    end
    # A whole number in fewer than 64 bits, and one that has nothing below 0, are named,
    # because the engine writes another query where one of them does not fit.
    kind <: Union{Int8, Int16, Int32, UInt8, UInt16, UInt32, UInt64} && return "narrow-number"
    kind <: Real && return "number"
    kind <: AbstractString && return "text"
    kind <: DateTime && return "timestamp"
    kind <: Date && return "date"
    return "unknown"
end

"""
`?` on a column that is empty in some rows. A date does not say which row came first then, and an example does not sort by it. Any other
column is looked through where the sentence asks something of many rows at once, with `gaps`.
"""
function gap_in(column::AbstractVector, gaps)
    dates = nonmissingtype(eltype(column)) <: Union{Date, DateTime}
    return (gaps || dates) && Missing <: eltype(column) && any(ismissing, column) ? "?" : ""
end

# What Julia asks of many rows at once, whose line in god's words depends on whether a column has gaps (2026-12-28). No sentence of god's
# own has one of them, so the columns are looked through only on the way to a refusal.
const ASKS_OF_MANY = r"(?<![\w\".])(?:any|all|every|sum|mean|median|std|maximum|minimum|allunique|competerank|denserank|isequal|argmax|argmin|some_of)\("

"""How the tables are described to the grammar: the first one's columns bare, and any other's after its name."""
function columns_args(tables::Dict{String}, sources::Vector{String}; comes_back = false, asked = "")
    gaps = occursin(ASKS_OF_MANY, asked)
    args = ["--columns", columns_of(tables[first(sources)], comes_back, gaps)]
    for name in sort!(collect(keys(tables)))
        name == first(sources) || append!(args, ["--columns", name * "=" * columns_of(tables[name], comes_back, gaps)])
    end
    # What a database needs of its query, in the engine's own flags.
    append!(args, sort!(unique(flag for table in values(tables) if table isa There for flag in table.needs)))
    for table in sort!(collect(keys(tables))), (column, (zone, plainly)) in zones_of(tables[table])
        name = Base.isidentifier(column) ? String(column) : "var$(repr(String(column)))"
        whose = "$(table == "table" || startswith(table, NO_NAME) ? "your_data" : table).$name"
        append!(args, ["--clock", join([column_name(table), column_name(column), column_name(zone), "$whose = $plainly.($whose)"], ",")])
    end
    return args
end

"""
An answer's column, as a Julia reader expects it.

DuckDB adds whole numbers up in 128 bits and gives some fractions as decimals. They
come back as `Int64`, where every value fits, and as `Float64`. A column with no
missing value says so, as `dropmissing` gives it.
"""
function answered(column::AbstractVector)
    kind = nonmissingtype(eltype(column))
    kind <: Union{Int128, UInt128} && (column = numbers(column, kind))
    kind <: Real && !(kind <: TAKEN) && (column = each_as(Float64, Float64, column))
    Missing <: eltype(column) && !any(ismissing, column) && return convert(Vector{nonmissingtype(eltype(column))}, column)
    return column
end
