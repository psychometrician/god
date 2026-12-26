# verbs.jl: the verbs, the pipe, and the functions, each writing its part of a sentence.
#
# A verb adds one step of text to a pipeline. Nothing is worked out here, and what a
# sentence means is the engine's to say.
#
# **Where Julia has the word already, its own function gets a method** for god's pieces,
# so `sort` and `first` go on sorting vectors and taking first items. Another function of
# the same name would leave a reader with two, and Julia would let them use neither.

# -- the pipeline -------------------------------------------------------------------

"""A plan for a table, not a table. Showing one runs it, and `collect` gives its table."""
struct Pipeline
    source::String
    # Every table the sentence reads, as it was when the pipeline was built, in the order
    # they were named.
    tables::Vector{Pair{String, Any}}
    # The tables themselves, which is what "the same table" is asked of.
    origins::Dict{String, Any}
    steps::Vector{String}
    shown::Base.RefValue{WeakRef}
end

Pipeline(source, tables, origins, steps) = Pipeline(source, tables, origins, steps, Ref(WeakRef(nothing)))

sentence_of(plan::Pipeline) = getfield(plan, :source) * join("\n  then " * step for step in getfield(plan, :steps))
is_table(::Pipeline) = false

"""A step of a pipeline, waiting for the table that `|>` hands it."""
struct Verb
    name::String
    step::String
    brings::Any
end

Verb(name, step) = Verb(name, step, nothing)

function (verb::Verb)(plan::Pipeline)
    tables, origins = getfield(plan, :tables), getfield(plan, :origins)
    source, step = getfield(plan, :source), verb.step
    if verb.brings !== nothing
        name, table = verb.brings
        known = get(origins, name, nothing)
        if known === nothing
            tables, origins = [tables; name => as_built(table)], merge(origins, Dict{String, Any}(name => table))
        elseif known !== table
            throw(GodError("this pipeline already reads a different table called `$name`"))
        end
    end
    return Pipeline(source, tables, origins, [getfield(plan, :steps); step])
end

function (verb::Verb)(table)
    table isa Verb && throw(GodError(
        "a pipeline begins with a table, and this one begins with the verb `$(table.name)`: `sales |> $(table.name)(...)`"))
    is_table(table) || throw(GodError("`$(verb.name)` works on a table, and this is $(handed(table))"))
    name = something(name_at_the_top(table), "table")
    return verb(Pipeline(name, Pair{String, Any}[name => as_built(table)], Dict{String, Any}(name => table), String[]))
end

Base.show(io::IO, verb::Verb) = print(io, "god verb: ", verb.name)

"""
The table as it stands now, so that a change made to it later is not read.

**A pipeline answers from the table it was built from**, as it does in R and in Python.
A `DataFrame` is changed in place, so only a copy keeps the values it had.
"""
as_built(table) = DataFrame(table; copycols = true)

"""What this table is called at the top level, or `nothing`. A name is only for messages and printed code."""
function name_at_the_top(table)
    for each in Base.invokelatest(names, Main; all = false)
        said = String(each)
        occursin(r"^[\p{L}][\p{L}\p{N}_]*$", said) && said != "ans" && at_the_top(said) === table && return said
    end
    return nothing
end

"""A second table, with the name it goes by in the sentence."""
function other_table(other, seat)
    other isa Pipeline && throw(GodError(
        "`$seat` needs another table, and this is a pipeline. Run it first: `$seat(collect(...))`"))
    is_table(other) || throw(GodError("`$seat` needs another table, and this is $(handed(other))"))
    return something(name_at_the_top(other), "other"), other
end

# Under `language`, a refusal gives its examples in the words of the host.
const SPOKEN = ["--language", "julia"]

run_plan(plan::Pipeline) = query(sentence_of(plan), held_by(plan)..., SPOKEN)

function held_by(plan::Pipeline)
    tables = getfield(plan, :tables)
    return Dict{String, Held}(name => hold(table) for (name, table) in tables), String[first(each) for each in tables]
end

function asking(plan::Pipeline, tables, called)
    isempty(tables) || throw(GodError("a pipeline built from the verbs carries its own tables, so `$called` takes no other"))
    return [columns_args(held_by(plan)...); SPOKEN], sentence_of(plan)
end

Base.run(::Pipeline) = throw(GodError(
    "`run` takes the pipeline as text, and a pipeline built from the verbs runs with `collect`."))

Base.collect(plan::Pipeline) = run_plan(plan)

# `DataFrame(sales |> keep(...))` and every other sink of the Tables.jl interface.
Tables.istable(::Type{Pipeline}) = true
Tables.columnaccess(::Type{Pipeline}) = true
Tables.columns(plan::Pipeline) = Tables.columns(collect(plan))
Tables.rowaccess(::Type{Pipeline}) = false

# **A refusal is what a prompt shows for a sentence that has a mistake in it.** Thrown
# from here it would arrive as an "Error showing value of type", which is about Julia.
function shown(io::IO, kind::MIME, plan::Pipeline)
    kept = getfield(plan, :shown)[].value
    answer = try
        kept === nothing ? collect(plan) : kept
    catch refusal
        refusal isa GodError || rethrow()
        return refused(io, kind, refusal)
    end
    getfield(plan, :shown)[] = WeakRef(answer)
    return show(io, kind, answer)
end
refused(io, ::MIME"text/plain", refusal) = (printstyled(io, "ERROR: "; bold = true, color = Base.error_color()); showerror(io, refusal))
refused(io, ::MIME"text/html", refusal) = print(io, "<pre>ERROR: ", replace(sprint(showerror, refusal), "&" => "&amp;", "<" => "&lt;", ">" => "&gt;"), "</pre>")
Base.show(io::IO, kind::MIME"text/plain", plan::Pipeline) = shown(io, kind, plan)
Base.show(io::IO, kind::MIME"text/html", plan::Pipeline) = shown(io, kind, plan)
Base.show(io::IO, plan::Pipeline) = show(io, collect(plan))

not_yet(asked, repair) = throw(GodError("a pipeline is a plan for a table, and $asked. Nothing has run yet: $repair"))
Base.getproperty(::Pipeline, name::Symbol) =
    not_yet("`.$name` asks the plan for what the table has", "`collect(pipeline).$name` asks the table it makes")
Base.getindex(::Pipeline, _...) =
    not_yet("`[...]` asks the plan for rows or columns", "collect the pipeline first, then take them from the table")
Base.length(::Pipeline) = not_yet("a plan has no rows to count", "`nrow(collect(pipeline))` counts the table it makes")
Base.size(::Pipeline, _...) = not_yet("a plan has no size", "`size(collect(pipeline))` asks the table it makes")
Base.names(::Pipeline, _...) = not_yet("a plan has no columns to name", "`names(collect(pipeline))` asks the table it makes")
DataAPI.nrow(::Pipeline) = not_yet("a plan has no rows to count", "`nrow(collect(pipeline))` counts the table it makes")
DataAPI.ncol(::Pipeline) = not_yet("a plan has no columns to count", "`ncol(collect(pipeline))` counts the table it makes")
Base.iterate(::Pipeline, _...) =
    not_yet("a plan has no rows to go through", "go through `eachrow(collect(pipeline))`, the table it makes")

# -- the verbs ----------------------------------------------------------------------

keep(condition::Piece) = Verb("keep", "keep where $(condition.text)", condition.brings)
# **`:region == "West"` is `false` before god sees it**, and a sentence that kept no row
# would answer with an empty table and not say why. Nobody writes the plain word there.
keep(condition::Bool) = throw(GodError(
    "`keep` takes a question about a row, and this one was `$condition` before the pipeline ran, because no " *
    "column is in it. A column is written `col.region`: keep(col.region == \"West\")"))
keep(condition) = throw(GodError("`keep` takes a question about a row, like col.region == \"West\"" *
                                 (is_table(condition) ? ", written in its parentheses after the table and `|>`" : "")))
keep() = throw(GodError("`keep` takes a question about a row, like col.region == \"West\""))
keep(_, _, _...) = throw(GodError(
    "`keep` takes one question. Two are joined with `&`, each in its own parentheses: " *
    "keep((col.region == \"West\") & (col.revenue > 100))"))

function pick(names...)
    isempty(names) && throw(GodError("`pick` needs at least one column"))
    parts, listed = String[], String[]
    close() = isempty(listed) || (push!(parts, "[$(join(listed, ", "))]"); empty!(listed))
    for each in names
        if each isa Where
            close()
            push!(parts, "where $(each.condition.text)")
        elseif each isa AllBut
            close()
            push!(parts, "all_but [$(join(each.names, ", "))]")
        else
            push!(listed, name_of(each, "pick"))
        end
    end
    close()
    return Verb("pick", "pick " * join(parts, ", "))
end

add(across...; by = nothing, values...) = Verb("add", "add $(made(across, values, "add"))$(grouping(by))")

function summarize(across...; by = nothing, values...)
    if !isempty(across) && all(each -> each isa Piece && each.column !== nothing, across)
        kept = ["[$(name_of(each, "summarize"))]" for each in across]
        isempty(values) || push!(kept, assignments(values, "summarize"))
        return Verb("summarize", "summarize $(join(kept, ", "))$(grouping(by))")
    end
    return Verb("summarize", "summarize $(made(across, values, "summarize"))$(grouping(by))")
end

function made(across, values, verb)
    parts = String[]
    for rule in across
        rule isa Pair && throw(GodError(from_dataframes(rule, verb)))
        is_table(rule) && throw(GodError(
            "`$verb` is written with its parentheses, after the table and `|>`: `sales |> $verb(margin = col.revenue - col.cost)`"))
        rule isa Where || throw(GodError(
            "`$verb` takes named columns, and `where(...)` for a pattern and what to make of each column that matches"))
        rule.value === nothing && throw(GodError(
            "`$verb where ...` has to say what to make of each column: where(starts_with(name, \"q\"), value * 2)"))
        push!(parts, "where $(rule.condition.text) as $(rule.value.text)" *
                     (rule.name === nothing ? "" : " name \"$(rule.name)\""))
    end
    (isempty(values) && !isempty(parts)) || push!(parts, assignments(values, verb))
    return join(parts, ", ")
end

function assignments(values, verb)
    isempty(values) && throw(GodError("`$verb` needs at least one column"))
    return join(("[$(bracket(String(name)))] as $(written(value))" for (name, value) in pairs(values)), ", ")
end

function grouping(by)
    by === nothing && return ""
    columns = by isa Union{AbstractVector, Tuple} ? by : (by,)
    return isempty(columns) ? "" : " by [$(join((name_of(each, "by") for each in columns), ", "))]"
end

function Base.sort(key::Union{Piece, Marker}, more...; desc = false, missing = "last")
    missing isa AbstractString && missing in ("last", "first") || throw(GodError(
        "`sort(missing=)` takes \"last\" or \"first\", saying where the rows with no value go, and this is $(handed(missing))"))
    keys = (key, more...)
    no_minus(keys, "sort")
    names = [name_of(each, "sort") for each in keys]
    line = join((down ? "[$name] descending" : "[$name]" for (name, down) in zip(names, turned(desc, names, "sort"))), ", ")
    return Verb("sort", "sort $line$(missing == "first" ? " missing first" : "")")
end

"""A call in the reader's own spelling, for the messages about an order."""
function ordered(columns, down, verb = "sort")
    largest = columns[down]
    isempty(largest) && return "$verb($(join(columns, ", ")))"
    named = length(columns) == 1 ? "true" : length(largest) == 1 ? only(largest) : "[$(join(largest, ", "))]"
    return "$verb($(join(columns, ", ")), desc = $named)"
end

function no_minus(keys, verb)
    minus = [each isa Piece ? match(r"^-\[([^\[\]]*)\]$", each.text) : nothing for each in keys]
    all(isnothing, minus) && return
    shown = [m !== nothing ? spelled(m[1]) : each isa Piece && each.column !== nothing ? spelled(each.column) : "..."
             for (m, each) in zip(minus, keys)]
    throw(GodError("`$verb` names a column, and a minus sign in front of it does not turn the order round. " *
                   "Largest first is `desc`: $(ordered(shown, minus .!== nothing, verb))"))
end

"""Which of the columns run largest first, by what `desc` was given."""
function turned(desc, names, verb)
    shown = spelled.(names)
    count = length(names)
    if desc isa Bool
        desc && count > 1 && throw(GodError(
            "`desc = true` does not say which of the $count columns runs largest first. Name it, as in " *
            "$(ordered(shown, (1:count) .== count)), or name several in a list"))
        return fill(desc, count)
    end
    parts = desc isa Union{AbstractVector, Tuple} ? collect(Any, desc) : Any[desc]
    takes = "`$verb(desc=)` takes true, or the names of the columns that run largest first, and this is $(handed(desc))"
    if !all(part -> part isa AbstractString || (part isa Piece && part.column !== nothing), parts)
        flags = length(parts) == count && all(part -> part isa Bool, parts) && any(parts)
        throw(GodError(takes * (flags ? ": $(ordered(shown, BitVector(parts), verb))" : "")))
    end
    largest = [name_of(part, "desc") for part in parts]
    for (part, name) in zip(parts, largest)
        name in names && continue
        other = spelled(name)
        verb == "rank" && throw(GodError(
            "`rank` goes by `$(shown[1])`, and its `desc` names `$other`. Write it as $(ordered(shown, [true], verb))"))
        near = findfirst(known -> edits(known, name) <= max(1, length(name) ÷ 4), names)
        part isa AbstractString && near === nothing && throw(GodError(takes))
        throw(GodError("`desc` says which of the columns in `sort` runs largest first, and `$other` is not one of them. " *
                       (near === nothing ? "Put it in the order too: $(ordered([shown; other], [falses(count); true]))" :
                        "Did you mean `$(shown[near])`?")))
    end
    return [name in largest for name in names]
end

for verb in ("take", "take_last")
    @eval function $(Symbol(verb))(n = nothing; by = nothing, ties = false)
        n isa Integer && !(n isa Bool) || throw(GodError(
            "`" * $verb * "` needs a whole number of rows: " * $verb * "(10), and this is " * handed(n)))
        ties isa Bool || throw(GodError("`" * $verb * "(ties=)` takes true or false, and this is " * handed(ties)))
        return Verb($verb, $verb * " $n$(grouping(by))$(ties ? " with ties" : "")")
    end
end

# The one method here on a function and a type that are both somebody else's. Julia's
# `join` goes through the items of what it is given, and a `DataFrame` refuses to be gone
# through, so no call that works today reaches this one.
function Base.join(other::AbstractDataFrame; by = nothing, unmatched = "this")
    name, table = other_table(other, "join")
    keys = join_keys(by)
    unmatched isa AbstractString || throw(GodError(
        "`join(unmatched=)` takes \"this\", \"none\" or \"both\", saying whose unmatched rows survive, and this is $(handed(unmatched))"))
    return Verb("join", "join $name$(isempty(keys) ? "" : " by $keys")$(unmatched == "this" ? "" : " unmatched \"$unmatched\"")",
                (name, table))
end
Base.join(other::Pipeline; how...) = other_table(other, "join")

function join_keys(by)
    by === nothing && return ""
    parts, shared = String[], String[]
    flush() = isempty(shared) || (push!(parts, "[$(join(shared, ", "))]"); empty!(shared))
    for each in (by isa Union{AbstractVector, Tuple} ? by : (by,))
        # `by = :product => :name` is how DataFrames.jl pairs two columns.
        each isa Pair && throw(GodError(
            "`by` pairs two columns with `==`, this table's name first: " *
            "by = $(spelled(string(plain_name(each.first)))) == $(spelled(string(plain_name(each.second))))"))
        if each isa Piece && each.pair !== nothing
            flush()
            push!(parts, "[$(bracket(each.pair[1]))] is [$(bracket(each.pair[2]))]")
        else
            push!(shared, name_of(each, "by"))
        end
    end
    flush()
    return join(parts, ", ")
end

function matching(other; by = nothing)
    name, table = other_table(other, "matching")
    keys = join_keys(by)
    return Piece("matching($name$(isempty(keys) ? "" : ", by $keys"))"; brings = (name, table))
end

function add_rows(other)
    name, table = other_table(other, "add_rows")
    return Verb("add_rows", "add_rows $name", (name, table))
end

function add_combinations(names...; by = nothing)
    isempty(names) && throw(GodError(
        "`add_combinations` needs the columns whose combinations to make: add_combinations(col.region, col.product)"))
    any(is_table, names) && throw(GodError(
        "`add_combinations` works on this table's own values, so it takes columns rather than a table: " *
        "add_combinations(col.region, col.product). To put the rows of another table underneath this one's, the verb is `add_rows`"))
    return Verb("add_combinations", "add_combinations [$(listed(names, "add_combinations"))]$(grouping(by))")
end

listed(names, verb) = join((name_of(each, verb) for each in names), ", ")

drop_duplicates(columns...) =
    Verb("drop_duplicates", isempty(columns) ? "drop_duplicates" : "drop_duplicates [$(listed(columns, "drop_duplicates"))]")

drop_missing(columns...) =
    Verb("drop_missing", isempty(columns) ? "drop_missing" : "drop_missing [$(listed(columns, "drop_missing"))]")

function fill_missing(columns...; values...)
    if !isempty(columns)
        given = first(columns)
        name = given isa Piece ? something(given.column, "column") : given isa AbstractString ? String(given) : "column"
        example = Base.isidentifier(name) ? name : "var$(repr(name))"
        throw(GodError("`fill_missing` takes each column with the value to put in its holes: `fill_missing($example = 0)`"))
    end
    return Verb("fill_missing", "fill_missing $(assignments(values, "fill_missing"))")
end

function DataFrames.rename(; pairs...)
    isempty(pairs) && throw(GodError(
        "`rename` takes `new = old` pairs: rename(margin = col.profit). A rule for many columns makes each " *
        "new name from the old, `name`: rename(lower(name))"))
    return Verb("rename", "rename " * join(("[$(bracket(String(new)))] as [$(name_of(old, "rename"))]" for (new, old) in Base.pairs(pairs)), ", "))
end

function DataFrames.rename(rule::Piece, more...; pairs...)
    isempty(more) && isempty(pairs) || throw(GodError(
        "a `rename` takes one rule and nothing beside it. Rename the rest in a step of its own: rename(margin = col.profit)"))
    rule.column === nothing || throw(GodError("`rename` takes `new = old` pairs: rename(margin = col.profit)"))
    return Verb("rename", "rename as $(rule.text)")
end

function DataFrames.rename(rule::Where)
    (rule.value === nothing || rule.name !== nothing) && throw(GodError(
        "`rename(where(...))` has to say what each column is called now, with `name` for the old name: " *
        "where(starts_with(name, \"q\"), join_text(\"old_\", name))"))
    return Verb("rename", "rename where $(rule.condition.text) as $(rule.value.text)")
end

function lengthen(names...; name = nothing, value = nothing)
    isempty(names) && throw(GodError(
        "`lengthen` needs the columns that become rows: lengthen(col.q1, col.q2, col.q3). " *
        "all_but(col.id) names the ones to leave instead"))
    chosen = first(names)
    if length(names) > 1 && any(each -> each isa Where, names)
        throw(GodError("`where` chooses the columns on its own, so nothing goes beside it: lengthen(where(starts_with(name, \"q\")))"))
    elseif length(names) > 1 && any(each -> each isa AllBut, names)
        throw(GodError("write the columns inside `all_but()`, all of them: lengthen(all_but(col.id, col.region))"))
    elseif chosen isa Where
        chosen.value === nothing || throw(GodError(
            "`where` here only chooses the columns, so it takes the question alone: lengthen(where(starts_with(name, \"q\")))"))
        selector = "where $(chosen.condition.text)"
    else
        selector = chosen isa AllBut ? "all_but [$(join(chosen.names, ", "))]" : "[$(listed(names, "lengthen"))]"
    end
    said = String[]
    name === nothing || push!(said, "name $(naming(name))")
    value === nothing || push!(said, "value [$(name_of(value, "value"))]")
    return Verb("lengthen", "lengthen $selector$(isempty(said) ? "" : " as ")$(join(said, ", "))")
end

naming(name) = name isa AbstractString ? "\"$name\"" : "[$(name_of(name, "name"))]"

# Julia's `widen` makes a number's type wider, and always has something to widen.
Base.widen(; name = nothing, value = nothing, by = nothing, missing = nothing, giving = nothing) =
    widened(name, value, by, missing, giving)
Base.widen(name::Piece, value = nothing; by = nothing, missing = nothing, giving = nothing) =
    widened(name, value, by, missing, giving)

function widened(name, value, by, missing, giving)
    said = String[]
    name === nothing || push!(said, "name $(naming(name))")
    value === nothing || push!(said, "value $(written(value))")
    step = "widen$(isempty(said) ? "" : " ")$(join(said, ", "))$(grouping(by))"
    missing === nothing || (step *= " missing $(written(missing))")
    if giving !== nothing
        columns = giving isa Union{AbstractVector, Tuple} ? giving : (giving,)
        isempty(columns) && throw(GodError("`giving` needs the columns this makes: giving = [col.q1, col.q2]"))
        step *= " giving [$(listed(columns, "giving"))]"
    end
    return Verb("widen", step)
end

# -- words about the columns ---------------------------------------------------------

const name = Piece("name")
const value = Piece("value")
const kind = Piece("kind")

where(condition; value = nothing, name = nothing) = where(condition, value; name)

function where(condition, value; name = nothing)
    condition isa Piece || throw(GodError("`where` takes a question about a column's name, like starts_with(name, \"q\")"))
    value === nothing || value isa Piece || throw(GodError(
        "`where` takes what to make of each column second, with `value` standing for it: where(starts_with(name, \"q\"), value * 2)"))
    name === nothing || (name isa AbstractString && !('"' in name)) || throw(GodError(
        "`name` says what to call each answer, in quotes, with `{name}` for the column's own name: name = \"{name}_average\""))
    return Where(condition, value, name)
end

where_any(condition, test) = quantified(condition, test, "any")
where_every(condition, test) = quantified(condition, test, "every")

function quantified(condition, test, word)
    condition isa Piece || throw(GodError(
        "`where_$word` takes a question about a column's name first, like starts_with(name, \"q\")"))
    test isa Piece || throw(GodError(
        "`where_$word` takes the question to ask of each column second, with `value` standing for it: " *
        "where_$word(starts_with(name, \"q\"), value > 3)"))
    return Piece("$word $(condition.text) as $(test.text)")
end

function all_but(columns...)
    isempty(columns) && throw(GodError("`all_but` needs at least one column"))
    return AllBut([name_of(each, "pick") for each in columns])
end

function descending(column = nothing)
    shown = column isa Piece && column.column !== nothing ? spelled(column.column) : "col.revenue"
    throw(GodError("`descending` is the word of the text form. Largest first is `desc` here: " *
                   "sort($shown, desc = true), or rank($shown, desc = true)"))
end

# -- the functions --------------------------------------------------------------------

"""A function of the grammar, with what it was given."""
called(word, args...) = Piece("$word($(join(map(argument, args), ", ")))")

"""An aggregate, which takes a column, or the columns that `where` chooses from each row."""
aggregate(word, given) = called(word, given)
function aggregate(word, rule::Where)
    rule.name === nothing || throw(GodError(
        "`$word(where(...))` makes one answer for each row, so there is nothing for `name` to call. " *
        "The answer is named where it is made: add(score = $word(where(starts_with(name, \"q\"))))"))
    return Piece("$word(where $(rule.condition.text)$(rule.value === nothing ? "" : " as " * rule.value.text))")
end

for word in (:total, :average, :smallest, :largest, :standard_deviation, :unique_count)
    @eval $word(column) = aggregate($(String(word)), column)
end
Base.first(column::Union{Piece, Where}) = aggregate("first", column)
Base.last(column::Union{Piece, Where}) = aggregate("last", column)
Statistics.median(column::Union{Piece, Where}) = aggregate("median", column)

for word in (:lower, :upper, :to_number, :to_text, :trim, :characters, :digits_of, :round_below, :round_above,
             :weekday, :absolute, :square_root, :latest, :running_total)
    @eval $word(column) = called($(String(word)), column)
end
for word in (:year, :month, :day, :hour)
    @eval Dates.$word(column::Piece) = called($(String(word)), column)
end
for word in (:percentile, :remainder, :round_to, :power, :days_between, :days_after, :first_characters,
             :last_characters, :rolling)
    @eval $word(column, second) = called($(String(word)), column, second)
end
for word in (:between, :replace_text, :split_text)
    @eval $word(column, second, third) = called($(String(word)), column, second, third)
end
characters_from(column, start, count) = called("characters_from", column, start, count)
characters_from(column, start; count = nothing) =
    count === nothing ? called("characters_from", column, start) : characters_from(column, start, count)
row_count() = Piece("row_count()")
row_number() = Piece("row_number()")

# An argument that may be left out goes in by its place or by its name, as in R and Python.
for word in (:to_date, :to_datetime)
    @eval $word(column, order) = called($(String(word)), column, order)
    @eval $word(column; order = nothing) = order === nothing ? called($(String(word)), column) : $word(column, order)
end
for word in (:previous, :following)
    @eval $word(column, how_far) = how_far === 1 ? called($(String(word)), column) : called($(String(word)), column, how_far)
    @eval $word(column; how_far = 1) = $word(column, how_far)
end

Base.log(column::Piece, base) = called("log", column, base)
Base.log(column::Piece; base = nothing) = base === nothing ? called("log", column) : log(column, base)
# Julia's own order puts the base first: `log(10, x)`.
Base.log(base::Number, column::Piece) = called("log", column, base)

function LinearAlgebra.rank(column::Piece; desc = false)
    no_minus((column,), "rank")
    name = name_of(column, "rank")
    return Piece("rank([$name]$(only(turned(desc, [name], "rank")) ? " descending" : ""))")
end

function join_rows(column, separator)
    separator isa AbstractString || throw(GodError(
        "`join_rows` puts the same text between every pair, so its separator is written out: join_rows(col.product, \", \")"))
    return called("join_rows", column, separator)
end

function join_text(parts...)
    length(parts) < 2 && throw(GodError("`join_text` joins at least two things: join_text(col.first, col.last)"))
    return called("join_text", parts...)
end

function first_present(columns...)
    length(columns) < 2 && throw(GodError("`first_present` looks in at least two columns: first_present(col.mobile, col.landline)"))
    return called("first_present", columns...)
end

starts_with(column, text) = Piece("($(written(column)) starts with $(written(text)))")
ends_with(column, text) = Piece("($(written(column)) ends with $(written(text)))")
Base.contains(column::Piece, text) = Piece("($(column.text) contains $(written(text)))")
Base.contains(column::AbstractString, text::Piece) = Piece("($(written(column)) contains $(text.text))")
is_missing(column) = Piece("($(written(column)) is missing)"; negation = "($(written(column)) is not missing)")

function is_in(column, values...)
    held = String[]
    for each in values
        if is_table(each) || each isa Pipeline
            key = column isa Piece && column.column !== nothing ? spelled(column.column) : "..."
            what, other = each isa Pipeline ? ("a pipeline", "collect(other)") : ("a whole table", "other")
            throw(GodError(
                "god cannot read $what as a set of values. To keep the rows that have a partner in another table, " *
                "write `keep(matching($other, by = $key))`, and `keep(!matching(...))` for the rows that have none"))
        end
        append!(held, map(written, in_order(each)))
    end
    isempty(held) && throw(GodError("`is_in` needs at least one value to look for: is_in(col.region, \"West\", \"East\")"))
    subject, among = written(column), "{$(join(held, ", "))}"
    return Piece("($subject is in $among)"; negation = "($subject is not in $among)")
end

"""The values in a list, in an order that is the same every time: a `Set` keeps none, so it is sorted."""
in_order(value) = Any[value]
in_order(values::Union{AbstractArray, Tuple}) = collect(Any, values)
function in_order(values::AbstractSet)
    try
        return sort!(collect(values))
    catch
        throw(GodError("god cannot put these values in a settled order, and the same pipeline has to read " *
                       "the same way every time. Write them as a list: [\"West\", \"East\"]"))
    end
end

function when(pairs...; otherwise = nothing)
    isempty(pairs) && throw(GodError(
        "`when` needs at least one question and the answer that goes with it: when(col.score >= 90, \"A\", otherwise = \"C\")"))
    iseven(length(pairs)) || throw(GodError(
        "each question `when` asks needs the answer that goes with it, right after it: when(col.score >= 90, \"A\", otherwise = \"C\")"))
    parts = String[]
    for place in 1:2:length(pairs)
        test, answer = pairs[place], pairs[place + 1]
        test isa Bool && throw(GodError(
            "`when` asks a question first, and this one was `$test` before the pipeline ran, because no column is in it. " *
            "A column is written `col.score`: when(col.score >= 90, \"A\")"))
        test isa Piece || throw(GodError(
            "`when` asks a question first and gives an answer second, and $(handed(test)) is not a question. " *
            "Compare something: when(col.score >= 90, \"A\")"))
        push!(parts, argument(test), argument(answer))
    end
    otherwise === nothing || push!(parts, "otherwise $(argument(otherwise))")
    return Piece("when($(join(parts, ", ")))")
end

struct Unsaid end

function look_up(subject, pairs...; otherwise = Unsaid())
    parts = String[argument(subject); [argument(each) for each in pairs]]
    otherwise isa Unsaid || push!(parts, "otherwise $(argument(otherwise))")
    return Piece("look_up($(join(parts, ", ")))")
end
