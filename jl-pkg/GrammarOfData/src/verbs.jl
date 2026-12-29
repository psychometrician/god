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

"""
Whether this is a table in the connection, as `god_table("shop.orders")` opens it.

**A pipeline with no steps yet**, which is what a table that has not been read is. Every verb,
`collect`, `show_as` and `show_steps` take it as they take any pipeline, and its name in the sentence
is its name in the connection, so the text form of a pipeline built from it runs as it is written.

Two things differ. Showing it gives its columns and runs nothing, because a pipeline shows its answer
and this one's answer is the whole table. And a question that a table answers is told where the rows are.
"""
connected(plan::Pipeline) = isempty(getfield(plan, :steps)) && table_there(plan) isa There
connected(_) = false
table_there(plan::Pipeline) = last(first(getfield(plan, :tables)))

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
        # Another table without a name is `other_table`, as the table a pipeline starts from is `table`.
        if name === nothing
            name = nameless(origins, table)
            step = replace(step, NO_NAME => name; count = 1)
        end
        known = get(origins, name, nothing)
        if known === nothing
            tables, origins = [tables; name => as_built(table)], merge(origins, Dict{String, Any}(name => table))
        elseif !one_table(known, table)
            throw(GodError("this pipeline already reads a different table called `$name`"))
        end
    end
    return Pipeline(source, tables, origins, [getfield(plan, :steps); step])
end

function (verb::Verb)(table)
    table isa Verb && throw(GodError(
        "a pipeline begins with a table, and this one begins with the verb `$(table.name)`: `sales |> $(table.name)(...)`"))
    table isa GroupedDataFrame && throw(GodError(
        "`$(verb.name)` works on a table, and this is a table in groups. The groups go in the step that works on them, " *
        "as `by`: `sales |> summarize(orders = row_count(), by = $(shown_column(groupcols(table))))`"))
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

"""
A second table, with the name it goes by in the sentence, or `nothing` where it has none.

The pipeline that it joins settles what a table without a name is called.
"""
function second_table(other, seat)
    connected(other) && return getfield(other, :source), table_there(other)
    other isa Pipeline && throw(GodError(
        "`$seat` takes a table, and this is a pipeline. `collect(...)` around it runs it and gives its table"))
    if !is_table(other)
        told = "`$seat` needs another table, and this is $(handed(other))"
        throw(GodError(other isa AbstractString && Base.isidentifier(other) ?
            "$told. Write the name of a table with no quotes round it: `$other`" : told))
    end
    return name_at_the_top(other), other
end

const NO_NAME = "other_table"

"""What a sentence calls another table that has no name: `other_table`, or the name it has already."""
function nameless(known, table)
    name, count = NO_NAME, 1
    while haskey(known, name) && !one_table(known[name], table)
        count += 1
        name = "$(NO_NAME)_$count"
    end
    return name
end

# Under `language`, a refusal gives its examples in the words of the host.
const SPOKEN = ["--language", "julia"]

run_plan(plan::Pipeline) = query(sentence_of(plan), held_by(plan)..., SPOKEN)

function held_by(plan::Pipeline)
    tables = getfield(plan, :tables)
    return Dict{String, Union{Held, There}}(name => hold(table) for (name, table) in tables), String[first(each) for each in tables]
end

function asking(plan::Pipeline, tables, called)
    isempty(tables) || throw(GodError("a pipeline built from the verbs carries its own tables, so `$called` takes no other"))
    return [columns_args(held_by(plan)...; asked = sentence_of(plan)); SPOKEN], sentence_of(plan)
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
    connected(plan) && return print(io, its_columns(plan))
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
Base.show(io::IO, plan::Pipeline) = connected(plan) ? print(io, its_columns(plan)) : show(io, collect(plan))
# A notebook shows the same text a prompt does.
Base.showable(::MIME"text/html", plan::Pipeline) = !connected(plan)

"""What a table in the connection shows of itself: its name and its columns, in lines of 79 letters."""
function its_columns(plan::Pipeline)
    lines = ["columns:"]
    for (i, name) in enumerate(table_there(plan).columns)
        word = i < length(table_there(plan).columns) ? "$name," : name
        length(last(lines)) + 1 + length(word) > 79 && push!(lines, " "^8)
        lines[end] *= " " * word
    end
    return "$(getfield(plan, :source)), a table in the connection\n" * join(lines, '\n')
end

function not_yet(plan, asked, repair)
    name = getfield(plan, :source)
    throw(GodError(connected(plan) ?
        "`$name` is a table in the connection, and none of its rows are here. Bring the rows you need with " *
        "`collect`: collect(god_table(\"$name\") |> take(5))" :
        "a pipeline is a plan for a table, and $asked. Nothing has run yet: $(replace(repair, r"\bpipeline\b(?=\)| \|>)" => called(plan)))"))
end
function Base.getproperty(plan::Pipeline, name::Symbol)
    # `west[west.price .> 5, :]` asks for a column, and in a step it is `col.price`.
    held = first(getfield(plan, :tables), 1)
    ours = !isempty(held) && Tables.istable(last(only(held))) && name in Tables.columnnames(Tables.columns(last(only(held))))
    inside = ours ? ". Inside a step the column is `$(spelled(String(name)))`" : ""
    not_yet(plan, "`.$name` asks the plan for what the table has", "`collect(pipeline).$name` asks the table it makes$inside")
end
# `west.` and the Tab key: the plan has no name to offer.
Base.propertynames(::Pipeline, ::Bool = false) = ()
Base.getindex(plan::Pipeline, _...) =
    not_yet(plan, "`[...]` asks the plan for rows or columns", "collect the pipeline first, then take them from the table")
# **What DataFrames puts into a table is a step here.** Julia refused each by itself, with "immutable struct of type Pipeline
# cannot be changed", which names no step.
function no_new_column(plan, name, value, written)
    shown = value isa Piece ? in_julia(value) : value isa Union{Number, AbstractString, Missing} ? repr(value) : "..."
    word = Base.isidentifier(name) ? name : "var\"$name\""
    throw(GodError("a pipeline is a plan for a table, and `$written` changes a table. The step that makes a column is `add`: " *
        "`$(called(plan)) |> add($word = $shown)`"))
end
Base.setproperty!(plan::Pipeline, name::Symbol, value) = no_new_column(plan, String(name), value, ".$name =")
function Base.setindex!(plan::Pipeline, value, where...)
    name = isempty(where) ? nothing : last(where)
    name isa Union{Symbol, AbstractString} && length(where) == 2 && first(where) isa Union{Colon, typeof(!)} &&
        no_new_column(plan, String(name), value, "[$(first(where) isa Colon ? ":" : "!"), $(repr(name))] =")
    throw(GodError("a pipeline is a plan for a table, and `[...] =` changes a table. The steps that change its values are `add`, " *
        "with `when` for some of the rows, and `fill_missing` for the missing ones"))
end
# Julia puts two things of any kind in a list, so `vcat(west, east)` was a list of two plans.
its_table(each, nameless = "other") = each isa Pipeline ? "collect($(something(name_at_the_top(each), nameless)))" : something(name_at_the_top(each), NO_NAME)
under_one_another(plan, front, more...) = not_yet(plan, "`vcat` puts tables under one another", "god's step for it is `add_rows`" *
    (any(each -> each isa Pipeline, more) ? ", and the other table is one that `collect` makes" : "") *
    (isempty(more) ? "" : ": `$(called(front)) |> $(join(("add_rows($(its_table(each)))" for each in more), " |> "))`"))
Base.vcat(plan::Pipeline, more::Union{Pipeline, AbstractDataFrame}...) = under_one_another(plan, plan, more...)
Base.vcat(table::AbstractDataFrame, plan::Pipeline, more::Union{Pipeline, AbstractDataFrame}...) = under_one_another(plan, table, plan, more...)
Base.hcat(plan::Pipeline, more::Union{Pipeline, AbstractDataFrame}...) =
    not_yet(plan, "`hcat` puts tables beside one another", "`hcat($(join((its_table(plan, "pipeline"), map(its_table, more)...), ", ")))` works on the tables they make")
Base.length(plan::Pipeline) = not_yet(plan, "a plan has no rows to count", "`nrow(collect(pipeline))` counts the table it makes")
Base.size(plan::Pipeline, _...) = not_yet(plan, "a plan has no size", "`size(collect(pipeline))` asks the table it makes")
Base.names(plan::Pipeline, _...) = not_yet(plan, "a plan has no columns to name", "`names(collect(pipeline))` asks the table it makes")
DataAPI.nrow(plan::Pipeline) = not_yet(plan, "a plan has no rows to count", "`nrow(collect(pipeline))` counts the table it makes")
DataAPI.ncol(plan::Pipeline) = not_yet(plan, "a plan has no columns to count", "`ncol(collect(pipeline))` counts the table it makes")
Base.iterate(plan::Pipeline, _...) =
    not_yet(plan, "a plan has no rows to go through", "go through `eachrow(collect(pipeline))`, the table it makes")

"""A sentence names a table there in parts, and never by the name it is saved in."""
function name_in_parts(name, plan::Pipeline)
    there = getfield(plan, :source)
    return GodError("`$name` is the table `$there` in the connection, and a sentence calls it that. Write `$there` in place of `$name`")
end

# -- the verbs ----------------------------------------------------------------------

# **`others` is every argument that a verb does not have**, so that `sort(col.revenue, rev = true)`
# is told god's word for it, and not that Julia found no such method.
#
# **A `keep` with a `by` goes on to the engine**, which writes the reader's own question into the steps
# that ask it: `keep(col.revenue == largest(col.revenue), by = col.region)`.
function keep(condition::Piece; others...)
    rest = [name => value for (name, value) in others if name !== :by]
    isempty(rest) || misfit("keep", (), rest, (condition,))
    return Verb("keep", "keep where $(condition.text)$(grouping(get(others, :by, nothing)))", condition.brings)
end
# **`:region == "West"` is `false` before god sees it**, and a sentence that kept no row
# would answer with an empty table and not say why. Nobody writes the plain word there.
keep(condition::Bool) = throw(GodError(
    "`keep` takes a question about a row, and Julia answered this one itself, `$condition`, before the pipeline ran. " *
    "Write a column as `col.region` and compare it with `==`: keep(col.region == \"West\"). " *
    "For a cell with nothing in it, write keep(is_missing(col.region))"))
keep(condition) = throw(GodError(something(no_parentheses(condition),
    "`keep` takes a question about a row, like col.region == \"West\"" *
    (is_table(condition) ? ", written in its parentheses after the table and `|>`" : ""))))
# `keep(where(starts_with(name, "q"), value > 3))` goes on, and the engine says `where_any`.
keep(rule::Marker; others...) = keep(in_a_value(rule); others...)
keep(questions::AbstractVector{<:Piece}; others...) = length(questions) > 1 ? keep(questions...; others...) : keep(only(questions); others...)
keep(; others...) = isempty(others) ?
    throw(GodError("`keep` takes a question about a row, like col.region == \"West\"")) : misfit("keep", (), others)
function keep(questions...; others...)
    is_table(first(questions)) && throw(GodError(
        "`keep` is a step, and goes after the table and `|>`: `sales |> keep($(shown_value(questions[2])))`"))
    # Two questions beside a `by` go on as one, and the engine has the steps that ask them.
    collect(keys(others)) == [:by] && all(each -> each isa Piece, questions) && return keep(reduce(&, questions); others...)
    asked = [shown_value(each) for each in questions]
    joined = "..." in asked ? "(col.region == \"West\") & (col.revenue > 100)" : join(("($each)" for each in asked), " & ")
    throw(GodError("`keep` takes one question. Two are joined with `&`, each in its own parentheses: keep($joined)"))
end

function pick(names...; others...)
    isempty(others) || misfit("pick", (), others)
    isempty(names) && throw(GodError("`pick` needs at least one column"))
    whole = whole_list(names, "pick")
    whole === nothing || return Verb("pick", "pick $whole")
    parts, listed = String[], String[]
    close() = isempty(listed) || (push!(parts, "[$(join(listed, ", "))]"); empty!(listed))
    for each in names
        if each isa Where
            only_chooses(each, "pick")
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

"""
**A list of columns as DataFrames.jl, pandas and dplyr write one, for the engine**, or `nothing` where every part is god's own.

`pick(!col.day, !col.cost)`, `pick(col.id, [col.price, col.cost])` and `lengthen(col.q1, starts_with(name, "q"))` are refused
with a line that has every part in it, where a line for one part alone would run and answer another question.

What the engine reads for each part: `-[day]`, `([price], [cost])` for a list, and a question with no `where` around it.
`by_name` is for a verb that takes no `where` and no `all_but`.
"""
function whole_list(parts, verb; by_name = false)
    parts = map(as_a_question, parts)
    theirs = false
    function part(one; listed = false)
        if in_a_list(one) && !isempty(one)
            theirs = true
            return "($(join((part(each; listed = true) for each in in_order(one)), ", ")))"
        end
        # A name in a list is as often `:region`, and the line has it as god writes it.
        listed && one isa Symbol && return "[$(bracket(String(one)))]"
        away = taken_away(one)
        if away !== nothing
            theirs = true
            return length(away) == 1 ? "-[$(only(away))]" : "-($(join(("[$each]" for each in away), ", ")))"
        end
        asked = one isa Regex ? question_of(one) : asks_of_columns(one) ? one : nothing
        if asked !== nothing
            theirs = true
            return startswith(asked.text, '(') ? asked.text : "($(asked.text))"
        end
        if one isa Where
            only_chooses(one, verb)
            theirs |= by_name
            return by_name ? "($(one.condition.text))" : "where $(one.condition.text)"
        elseif one isa AllBut
            if one.given === nothing
                theirs |= by_name
                return "$(by_name ? "-" : "all_but ")[$(join(one.names, ", "))]"
            end
            theirs = true
            inside = [part(each; listed = true) for each in one.given]
            # `all_but(starts_with(name, "q"))` takes away the ones that a question chooses.
            any(each -> asks_of_columns(each) || each isa Union{Where, Regex}, one.given) && return join(
                (startswith(each, r"[\[(]") ? "-$each" : "-($(chopprefix(each, "where ")))" for each in inside), ", ")
            return "all_but ($(join(inside, ", ")))"
        end
        return "[$(name_of(one, verb))]"
    end
    said = [part(each) for each in parts]
    # Two ways of choosing stand side by side in a `pick` alone.
    mixed = verb == "lengthen" && length(parts) > 1 && any(each -> each isa Marker, parts)
    return theirs || mixed ? join(said, ", ") : nothing
end

in_a_list(value) = value isa Union{AbstractVector, Tuple, AbstractSet} && data_named(value) === nothing

"""
dplyr's `starts_with("q")` and Julia's `startswith("q")`, which look in the columns' names, as the question that each of them
is. Anything else as it is.
"""
function as_a_question(value)
    if value isa Base.Fix2 && value.x isa AbstractString
        word = get(Dict(:startswith => "starts with", :endswith => "ends with", :contains => "contains"), nameof(value.f), nothing)
        return word === nothing ? value : Piece("(name $word $(written(value.x)))")
    end
    found = value isa Piece ? match(r"^(starts_with|ends_with|contains)\((\"[^\"]*\")\)$", value.text) : nothing
    return found === nothing ? value : Piece("(name $(replace(found[1], '_' => ' ')) $(found[2]))")
end

"""
What `where` was given to choose the columns with, as the engine reads it, and `nothing` for what is no way to choose.

A list of columns or of their names, `all_but(col.id)`, one more `where`, `starts_with("q")`, and what DataFrames.jl
chooses with: `r"^q"`, `startswith("q")`, `Not(:id)`, `All()`, `:`, `Cols(...)` and a type, `Number`.
"""
function way_of_choosing(given)
    given isa Piece && return given
    given isa Marker && return in_a_value(given)
    asked = given isa Regex ? question_of(given) : as_a_question(given)
    asked isa Piece && return another_way(asked)
    # A text is never empty, so this is every column.
    (given isa Colon || given === true || nameof(typeof(given)) === :All) && return another_way(name != "")
    given isa Union{Symbol, AbstractString} && return Piece("[$(bracket(String(given)))]")
    if nameof(typeof(given)) === :Cols && length(given.cols) == 1
        return way_of_choosing(only(given.cols))
    elseif nameof(typeof(given)) === :InvertedIndex
        away = taken_away(given)
        away === nothing || return another_way(length(away) == 1 ? name != only(away) : !is_in(name, away))
        asked = as_a_question(given.skip isa Regex ? question_of(given.skip) : given.skip)
        return asked isa Piece ? another_way(!asked) : nothing
    elseif given isa Type
        word = given <: Bool ? "truth" : given <: Number ? "number" : given <: AbstractString ? "text" : given <: Date ? "date" : nothing
        return word === nothing ? nothing : another_way(kind == word)
    elseif in_a_list(given) && !isempty(given) && all(each -> each isa Union{Symbol, AbstractString} || each isa Piece && each.column !== nothing, given)
        return Piece("[$(join((bracket(each isa Piece ? each.column : String(each)) for each in in_order(given)), ", "))]")
    end
    return nothing
end

"""
What a function makes of each column, `where(kind == "number", mean)`, for the engine to say it with `value`, and `nothing`
where it makes nothing of god's.
"""
function made_of_each(how, each = value)
    nameof(typeof(how)) === :ByRow && (how = how.fun)
    how isa ComposedFunction && how.inner === skipmissing && (how = how.outer)
    how isa Function || return nothing
    # A function by its own name, and not `x -> ...` or `>(3)`.
    isdefined(typeof(how), :instance) && Base.isidentifier(nameof(how)) && return Piece(String(nameof(how)))
    made = try
        how(each)
    catch
        nothing
    end
    return made isa Piece ? Piece("function($(bare(made.text)))") : nothing
end

"""The columns that `!col.day`, `-col.day` and DataFrames.jl's `Not(:day)` leave out, or `nothing`."""
function taken_away(value)
    if nameof(typeof(value)) === :InvertedIndex
        left = value.skip isa Union{AbstractVector, Tuple} ? value.skip : (value.skip,)
        return !isempty(left) && all(each -> each isa Union{Symbol, AbstractString}, left) ? [bracket(String(each)) for each in left] : nothing
    end
    out = value isa Piece ? match(r"^-\[([^\[\]]*)\]$|^\(not \[([^\[\]]*)\]\)$", value.text) : nothing
    return out === nothing ? nothing : [String(something(out[1], out[2]))]
end

"""Whether an expression asks about a column's name or what it holds, `starts_with(name, "q")`."""
asks_of_columns(value) = value isa Piece && value.column === nothing && !(value.text in ("name", "kind", "value")) &&
    occursin(r"\b(name|kind)\b", replace(value.text, r"\[[^\]]*\]|\"[^\"]*\"" => ""))

"""Whether a key is a value, `year(col.day)` or `col.price / col.cost`, and no column's name."""
worked_out(value) = value isa Piece && value.column === nothing && !(value.text in ("name", "kind", "value")) && !asks_of_columns(value)

"""A key as the engine reads it: `[shop]`, `([shop], [day])` for a list, `year([day])` for a value."""
function key_of(one, seat)
    in_a_list(one) && !isempty(one) && return "($(join((key_of(each, seat) for each in in_order(one)), ", ")))"
    if seat == "by"
        # Every column but these, which `by` has no word for.
        but = one isa AllBut ? one.names : something(taken_away(one), String[])
        isempty(but) || return "all_but [$(join(but, ", "))]"
    end
    return worked_out(one) ? bare(one.text) : "[$(name_of(one, seat))]"
end

"""
The keys of a `sort`, where some are worked out or stand in a list, with the way each of them runs.
`nothing` where each is a column's name.
"""
function keys_apart(keys, desc)
    each = [(one, in_a_list(key) && !isempty(key)) for key in keys for one in (in_a_list(key) && !isempty(key) ? in_order(key) : (key,))]
    turned_round = map(each) do (one, _)
        text = one isa Piece ? one.text : ""
        startswith(text, "-[") && taken_away(one) !== nothing && return (column_piece(only(taken_away(one))), true)
        startswith(text, "-(") && bare(text[2:end]) != text[2:end] && return (Piece(text[2:end]), true)
        return (one, false)
    end
    keyed, marked = first.(turned_round), last.(turned_round)
    any(last, each) || any(worked_out, keyed) || return nothing
    say(one) = one isa Piece ? bare(one.text) : one isa Union{AbstractString, Symbol} ? "[$(bracket(String(one)))]" : ""
    texts, named = map(say, keyed), in_a_list(desc) ? in_order(desc) : Any[desc]
    down = if desc isa Bool
        fill(desc, length(each))
    elseif length(named) == length(each) && all(one -> one isa Bool, named)
        named
    elseif all(one -> say(one) in texts, named)
        asked = map(say, named)
        [text in asked for text in texts]
    else
        any(worked_out, keyed) || turned(desc, [name_of(one, "sort") for one in keyed], "sort")
        throw(GodError("`sort(desc=)` takes true, or the names of the columns that run largest first, and this is $(handed(desc))"))
    end
    return join((let said = key_of(one, "sort")
                    (listed && startswith(said, '[') ? "($said)" : said) * (run || minus ? " descending" : "")
                end for (one, (_, listed), run, minus) in zip(keyed, each, down, marked)), ", ")
end

"""Refuse `pick(where(starts_with(name, "q"), value * 2))`, whose `value * 2` would be passed over without a word."""
function only_chooses(rule::Where, verb)
    rule.value === nothing && rule.name === nothing && return
    throw(GodError("in `$verb` a `where` only chooses the columns, so it takes the question alone: " *
                   "$verb(where($(in_julia(rule.condition)))). To make something of each of them, the verb is `add`"))
end

add(across...; by = nothing, values...) = Verb("add", "add $(made(across, values, "add", by))$(grouping(by))")
summarize(across...; by = nothing, values...) = Verb("summarize", "summarize $(made(across, values, "summarize", by))$(grouping(by))")

"""
What a step makes, one after another.

**A value with no name goes on to the engine as it is**, and so does a `where` that says nothing to
make: the engine shows the reader's own line with what is missing in it,
`summarize(average_price = average(col.price))`.
"""
function made(across, values, verb, by)
    # `[:q1, :q2] .=> mean` is a list of pairs by now.
    across = [one for rule in across for one in (rule isa AbstractVector{<:Pair} ? rule : (rule,))]
    # `where(kind == "number") => mean`, and `r"^q" => mean`, choose the columns and say what to make of each.
    across = map(across) do rule
        chosen = rule isa Pair && !(rule.first isa Union{Symbol, AbstractString, Piece, Function, AbstractVector}) ? way_of_choosing(rule.first) : nothing
        made = chosen === nothing ? nothing : made_of_each(rule.second)
        made === nothing ? rule : Where(rule.first isa Where ? rule.first.condition : chosen, made, nothing)
    end
    pairs = [rule for rule in across if rule isa Pair]
    isempty(pairs) || throw(GodError(from_dataframes(pairs, verb, by)))
    parts = String[]
    for rule in across
        is_table(rule) && throw(GodError(
            "`$verb` is written with its parentheses, after the table and `|>`: `sales |> $verb(margin = col.revenue - col.cost)`"))
        # `combine(orders, nrow)` is how DataFrames.jl counts rows.
        push!(parts, rule isa Where ? "where $(rule.condition.text)" * (rule.value === nothing ? "" : " as $(rule.value.text)") *
                                      (rule.name === nothing ? "" : " name \"$(rule.name)\"") :
                     argument(rule))
    end
    (isempty(values) && !isempty(parts)) || push!(parts, assignments(values, verb))
    return join(parts, ", ")
end

function assignments(values, verb)
    isempty(values) && throw(GodError("`$verb` needs at least one column"))
    return join(("[$(bracket(String(name)))] as $(length(values) > 1 ? value_of(name, value) : written(value))" for (name, value) in pairs(values)), ", ")
end

# Another library's word for the groups, which the engine tells `by`. The columns may be `col.shop`, `:shop` or `"shop"`.
function value_of(name, value)
    name in (:group_by, :groupby, :partition_by, :over, :group, :groups) && in_a_list(value) && !isempty(value) || return written(value)
    names = [each isa Union{Symbol, AbstractString} ? String(each) : each isa Piece ? each.column : nothing for each in in_order(value)]
    all(!isnothing, names) && return "[$(join(map(bracket, names), ", "))]"
    return name in (:group, :groups) ? written(value) : "c($(join((key_of(each, "by") for each in in_order(value)), ", ")))"
end

function grouping(by)
    by === nothing && return ""
    columns = by isa Union{AbstractVector, Tuple} ? by : (by,)
    isempty(columns) && return ""
    # A key that is worked out, `year(col.day)`, is the engine's to make a column of, with every other key beside it.
    any(each -> worked_out(each) || each isa AllBut || in_a_list(each) || taken_away(each) !== nothing, columns) &&
        return " by $(join((key_of(each, "by") for each in columns), ", "))"
    return " by [$(join((name_of(each, "by") for each in columns), ", "))]"
end

function Base.sort(key::Union{Piece, Marker}, more...; desc = false, missing = "last", others...)
    isempty(others) || misfit("sort", (:desc, :missing), others, (key, more...))
    missing isa AbstractString && missing in ("last", "first") || throw(GodError(
        "`sort(missing=)` takes \"last\" or \"first\", saying where the rows with no value go, and this is $(handed(missing))"))
    keys = map(as_a_question, (key, more...))
    # A key that is worked out, and keys in a list, are the engine's to put right, with the way each of them runs.
    apart = keys_apart(keys, desc)
    apart === nothing || return Verb("sort", "sort $apart$(missing == "first" ? " missing first" : "")")
    no_minus(keys, "sort", missing)
    names = [name_of(each, "sort") for each in keys]
    line = join((down ? "[$name] descending" : "[$name]" for (name, down) in zip(names, turned(desc, names, "sort"))), ", ")
    return Verb("sort", "sort $line$(missing == "first" ? " missing first" : "")")
end

# `sort([col.shop, col.price])`, which Julia's own `sort` would put in order as a list of two.
Base.sort(keys::AbstractVector{<:Union{Piece, Marker}}; desc = false, missing = "last", others...) = begin
    isempty(others) || misfit("sort", (:desc, :missing), others, Tuple(keys))
    Verb("sort", "sort $(keys_apart((keys,), desc))$(missing == "first" ? " missing first" : "")")
end

"""A call in the reader's own spelling, for the messages about an order."""
function ordered(columns, down, verb = "sort", missing = "last")
    largest, first_ones = columns[down], missing == "first" ? ", missing = \"first\"" : ""
    isempty(largest) && return "$verb($(join(columns, ", "))$first_ones)"
    named = length(columns) == 1 ? "true" : length(largest) == 1 ? only(largest) : "[$(join(largest, ", "))]"
    return "$verb($(join(columns, ", ")), desc = $named$first_ones)"
end

function no_minus(keys, verb, missing = "last")
    minus = [each isa Piece ? match(r"^-\[([^\[\]]*)\]$", each.text) : nothing for each in keys]
    all(isnothing, minus) && return
    shown = [m !== nothing ? spelled(m[1]) : each isa Piece && each.column !== nothing ? spelled(each.column) : "..."
             for (m, each) in zip(minus, keys)]
    throw(GodError("`$verb` names a column, and a minus sign in front of it does not turn the order round. " *
                   "Largest first is `desc`: $(ordered(shown, minus .!== nothing, verb, missing))"))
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
    @eval function $(Symbol(verb))(n = nothing, more...; by = nothing, ties = false, others...)
        # `take(n = 3)` runs in R and in Python too.
        n === nothing && haskey(others, :n) &&
            return $(Symbol(verb))(others[:n], more...; by, ties, (each for each in pairs(others) if first(each) !== :n)...)
        isempty(more) || by_name($verb, n, more)
        isempty(others) || misfit($verb, (:by, :ties), others)
        n isa Integer && !(n isa Bool) || throw(GodError(
            "`" * $verb * "` needs a whole number of rows: " * $verb * "(10), and this is " * handed(n)))
        ties isa Bool || throw(GodError("`" * $verb * "(ties=)` takes true or false, and this is " * handed(ties)))
        return Verb($verb, $verb * " $n$(grouping(by))$(ties ? " with ties" : "")")
    end
end

# The one method here on a function and a type that are both somebody else's. Julia's
# `join` goes through the items of what it is given, and a `DataFrame` refuses to be gone
# through, so no call that works today reaches this one.
function Base.join(other::Union{AbstractDataFrame, Pipeline}, more...; by = nothing, unmatched = "this", others...)
    isempty(more) || by_name("join", other, more)
    isempty(others) || misfit("join", (:by, :unmatched), others)
    name, table = second_table(other, "join")
    keys = join_keys(by)
    unmatched isa AbstractString || throw(GodError(
        "`join(unmatched=)` takes \"this\", \"none\" or \"both\", saying whose unmatched rows survive, and this is $(handed(unmatched))"))
    return Verb("join", "join $(something(name, NO_NAME))$(isempty(keys) ? "" : " by $keys")$(unmatched == "this" ? "" : " unmatched \"$unmatched\"")",
                (name, table))
end

# `join(col.product, ", ")` is how Julia makes one text from many, and god has a word for it.
Base.join(column::Piece, more...; others...) = throw(GodError(
    "`join` needs another table, and this is `$(in_julia(column))`. The word that makes one text from the values " *
    "of a column is `join_rows`: `join_rows($(in_julia(column)), \", \")`"))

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

function matching(other, more...; by = nothing, others...)
    isempty(more) || by_name("matching", other, more)
    isempty(others) || misfit("matching", (:by,), others)
    name, table = second_table(other, "matching")
    keys = join_keys(by)
    return Piece("matching($(something(name, NO_NAME))$(isempty(keys) ? "" : ", by $keys"))"; brings = (name, table))
end

function add_rows(other, more...; others...)
    isempty(more) || throw(GodError("`add_rows` takes one table. Another is a step of its own: add_rows(first) |> add_rows(second)"))
    isempty(others) || misfit("add_rows", (), others)
    name, table = second_table(other, "add_rows")
    return Verb("add_rows", "add_rows $(something(name, NO_NAME))", (name, table))
end

function add_combinations(names...; by = nothing, others...)
    isempty(others) || misfit("add_combinations", (:by,), others)
    isempty(names) && throw(GodError(
        "`add_combinations` needs the columns whose combinations to make: add_combinations(col.region, col.product)"))
    any(is_table, names) && throw(GodError(
        "`add_combinations` works on this table's own values, so it takes columns rather than a table: " *
        "add_combinations(col.region, col.product). To put the rows of another table underneath this one's, the verb is `add_rows`"))
    whole = whole_list(names, "add_combinations"; by_name = true)
    whole === nothing || return Verb("add_combinations", "add_combinations $whole$(grouping(by))")
    return Verb("add_combinations", "add_combinations [$(listed(names, "add_combinations"))]$(grouping(by))")
end

listed(names, verb) = join((name_of(each, verb) for each in names), ", ")

"""
The `where` that `fill_missing` was given, as the engine reads it, and `nothing` where each of them is a name. The engine
answers with the step that asks the question of each column. A regular expression is the question it asks of a name.
"""
function asked_among(names)
    for each in names
        asked = each isa Regex ? question_of(each) : as_a_question(each)
        asked isa Piece && asked !== each && return "where $(asked.text)"
        each isa Where && return "where $(each.condition.text)" * (each.value === nothing ? "" : " as $(each.value.text)")
    end
    return nothing
end

function drop_missing(columns...; others...)
    isempty(others) || misfit("drop_missing", (), others)
    whole = whole_list(columns, "drop_missing"; by_name = true)
    whole === nothing || return Verb("drop_missing", "drop_missing $whole")
    return Verb("drop_missing", isempty(columns) ? "drop_missing" : "drop_missing [$(listed(columns, "drop_missing"))]")
end

# **Which row of each set stays goes on to the engine**: DataFrames.jl's `keep = :last` asks for the last of each.
function drop_duplicates(columns...; others...)
    # `by`, `on` and `subset` say which columns are to be compared, and the engine tells what that can mean.
    for (name, value) in others
        name in (:by, :on, :subset) && (columns = (columns..., (value isa Union{AbstractVector, Tuple} ? value : (value,))...))
    end
    rest = [name => value for (name, value) in others if name ∉ (:keep, :by, :on, :subset)]
    isempty(rest) || misfit("drop_duplicates", (), rest)
    kept = get(others, :keep, nothing)
    said = kept isa Union{Symbol, AbstractString} ? String(kept) : ""
    kept === nothing || said in ("first", "last", "nonduplicates") || throw(GodError(
        "`drop_duplicates(keep=)` is DataFrames.jl's word, which takes :first, :last or :nonduplicates, and this is $(handed(kept))"))
    which = isempty(said) ? "" : said == "nonduplicates" ? " keep no" : " keep \"$said\""
    whole = whole_list(columns, "drop_duplicates"; by_name = true)
    whole === nothing || return Verb("drop_duplicates", "drop_duplicates $whole$which")
    return Verb("drop_duplicates", "drop_duplicates$(isempty(columns) ? "" : " [$(listed(columns, "drop_duplicates"))]")$which")
end

function fill_missing(columns...; values...)
    # The engine tells the line, with the value beside the column where one was given, `fill_missing(col.price, 0)`.
    if !isempty(columns)
        asked = asked_among(columns)
        if asked !== nothing
            beside = length(columns) == 2 && !(columns[2] isa Marker) && !occursin(" as ", asked) ? ", $(written(columns[2]))" : ""
            return Verb("fill_missing", "fill_missing $asked$beside")
        end
        each_one = [one for each in columns for one in (each isa Union{AbstractVector, Tuple} ? each : (each,))]
        given = join((argument(one) for one in each_one), ", ")
        return Verb("fill_missing", "fill_missing $given" * (isempty(values) ? "" : ", " * assignments(values, "fill_missing")))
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

# **`rename(uppercase)` and `rename(n -> "x_" * n)`** go on with what the function makes of a name, and the engine tells the rule (2026-12-27).
function DataFrames.rename(rule::Function; pairs...)
    made = isempty(pairs) ? made_of_each(rule, name) : nothing
    made === nothing && throw(GodError("`rename` makes each new name from the old one, `name`: rename(lower(name))"))
    return Verb("rename", "rename as $(startswith(made.text, "function(") ? made.text : "function($(made.text)(name))")")
end

# `rename(where(starts_with(name, "q")), upper(name))`, with the rule beside the `where` that it goes in.
function DataFrames.rename(chosen::Where, rule)
    made = rule isa Piece ? rule : made_of_each(rule)
    made === nothing && throw(GodError("`rename` makes each new name from the old one, `name`, inside the `where` that chooses the columns: " *
        "rename(where($(in_julia(chosen.condition)), upper(name)))"))
    return Verb("rename", "rename where $(chosen.condition.text), $(made.text)")
end

function DataFrames.rename(rule::Where)
    (rule.value === nothing || rule.name !== nothing) && throw(GodError(
        "`rename(where(...))` has to say what each column is called now, with `name` for the old name: " *
        "where(starts_with(name, \"q\"), join_text(\"old_\", name))"))
    return Verb("rename", "rename where $(rule.condition.text) as $(rule.value.text)")
end

function lengthen(names...; name = nothing, value = nothing, others...)
    isempty(others) || misfit("lengthen", (:name, :value), others)
    isempty(names) && throw(GodError(
        "`lengthen` needs the columns that become rows: lengthen(col.q1, col.q2, col.q3). " *
        "all_but(col.id) names the ones to leave instead"))
    chosen = first(names)
    selector = whole_list(names, "lengthen")
    if selector === nothing
        selector = chosen isa Where ? "where $(chosen.condition.text)" :
            chosen isa AllBut ? "all_but [$(join(chosen.names, ", "))]" : "[$(listed(names, "lengthen"))]"
    end
    said = String[]
    name === nothing || push!(said, "name $(naming(name))")
    value === nothing || push!(said, "value [$(name_of(value, "value"))]")
    return Verb("lengthen", "lengthen $selector$(isempty(said) ? "" : " as ")$(join(said, ", "))")
end

naming(name) = name isa AbstractString ? "\"$name\"" : "[$(name_of(name, "name"))]"

# Julia's `widen` makes a number's type wider, and always has something to widen.
Base.widen(; name = nothing, value = nothing, by = nothing, missing = nothing, giving = nothing, others...) =
    widened(name, value, by, missing, giving, others)
Base.widen(name::Piece, value = nothing; by = nothing, missing = nothing, giving = nothing, others...) =
    widened(name, value, by, missing, giving, others)

# A list of one where `name` takes a column.
Base.widen(names::AbstractVector{<:Piece}, more...; others...) = name_of(names, "name")

function widened(name, value, by, missing, giving, others)
    isempty(others) || misfit("widen", (:name, :value, :by, :missing, :giving), others, (name, value))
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
    condition = way_of_choosing(condition)
    condition === nothing && throw(GodError("`where` takes a question about a column's name, like starts_with(name, \"q\")"))
    value = something(made_of_each(value), Some(value))
    # A written value goes in as it does everywhere: `where(kind == "number", 0)`.
    value isa Union{Function, AbstractArray, Tuple, AbstractDict, Marker} && throw(GodError(
        "`where` takes what to make of each column second, with `value` standing for it: where(starts_with(name, \"q\"), value * 2)"))
    value === nothing || value isa Piece || (value = Piece(written(value)))
    name === nothing || (name isa AbstractString && !('"' in name)) || throw(GodError(
        "`name` says what to call each answer, in quotes, with `{name}` for the column's own name: name = \"{name}_average\""))
    return Where(condition, value, name)
end

where_any(condition, test) = quantified(condition, test, "any")
where_every(condition, test) = quantified(condition, test, "every")
# With nothing said of what is asked of each, `where_any(starts_with(name, "q")) > 3`, the engine has the whole question.
where_any(condition; test = nothing) = test === nothing ? quantified(condition, "any") : where_any(condition, test)
where_every(condition; test = nothing) = test === nothing ? quantified(condition, "every") : where_every(condition, test)

function quantified(condition, word)
    chosen = way_of_choosing(condition)
    chosen === nothing && throw(GodError("`where_$word` takes a question about a column's name first, like starts_with(name, \"q\")"))
    return Piece("$word($(condition isa Where ? bare(chosen.text) : chosen.text))")
end

function quantified(condition, test, word)
    condition = something(way_of_choosing(condition), Some(condition))
    test = something(made_of_each(test), Some(test))
    condition isa Piece || throw(GodError(
        "`where_$word` takes a question about a column's name first, like starts_with(name, \"q\")"))
    test isa Piece || throw(GodError(
        "`where_$word` takes the question to ask of each column second, with `value` standing for it: " *
        "where_$word(starts_with(name, \"q\"), value > 3)"))
    return Piece("$word $(condition.text) as $(test.text)")
end

function all_but(columns...)
    isempty(columns) && throw(GodError("`all_but` needs at least one column"))
    columns = map(as_a_question, columns)
    any(each -> in_a_list(each) || each isa Union{Where, Regex} || asks_of_columns(each) || taken_away(each) !== nothing, columns) &&
        return AllBut(String[], columns)
    return AllBut([name_of(each, "all_but") for each in columns])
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

"""
Names that a function was handed and does not take. **A group is the verb's** (2026-12-28), and the reader's own is in the line for it, which
Julia's own error does not have.
"""
function unnamed(word, others, given...; ours = ())
    isempty(others) && return
    called, said = nameof(word), haskey(others, :by) ? :by : first(keys(others))
    throw(GodError("`$called` takes no argument called `$said`. " * (said === :by ? group_in_the_verb(String(called), given, others[:by], ours) :
        "It is written `$(SIGNATURES[called])`")))
end

for word in (:total, :average, :smallest, :largest, :standard_deviation, :unique_count)
    @eval $word(column; others...) = (unnamed($word, others, column); aggregate($(String(word)), column))
    # Several columns at once, which the engine has the `where` for.
    @eval $word(column, more...) = called($(String(word)), column, more...)
end
Base.first(column::Union{Piece, Where}; others...) = (unnamed(first, others, column); aggregate("first", column))
Base.last(column::Union{Piece, Where}; others...) = (unnamed(last, others, column); aggregate("last", column))
Statistics.median(column::Union{Piece, Where}; others...) = (unnamed(Statistics.median, others, column); aggregate("median", column))

for word in (:lower, :upper, :to_number, :to_text, :trim, :characters, :digits_of, :round_below, :round_above,
             :weekday, :absolute, :square_root)
    @eval $word(column) = called($(String(word)), column)
end
for word in (:latest, :running_total)
    @eval $word(column; others...) = (unnamed($word, others, column); called($(String(word)), column))
end
for word in (:year, :month, :day, :hour)
    @eval Dates.$word(column::Piece) = called($(String(word)), column)
end
for word in (:remainder, :round_to, :power, :days_between, :days_after, :first_characters, :last_characters)
    @eval $word(column, second) = called($(String(word)), column, second)
end
for word in (:percentile, :rolling)
    @eval $word(column, second; others...) = (unnamed($word, others, column, second); called($(String(word)), column, second))
end
for word in (:between, :replace_text, :split_text)
    @eval $word(column, second, third) = called($(String(word)), column, second, third)
end
# **An argument goes in by its place or by its name, as in R and Python** (2026-12-28). `percentile(col.fee, share = 0.9)` was Julia's own error.
# The second date of `days_between` is called `end`, which is no name in Julia.
const BY_NAME = (percentile = (:share,), rolling = (:rows,), remainder = (:divisor,), round_to = (:places,), power = (:exponent,), days_after = (:days,),
    first_characters = (:count,), last_characters = (:count,), join_rows = (:separator,), between = (:low, :high),
    replace_text = (:look_for, :put_there), split_text = (:cut_on, :piece))
for (word, takes) in pairs(BY_NAME), n in 0:length(takes)-1
    # Neither is the name of a function here: Julia 1.10 warns of that as it installs the package.
    at_place, at_name = takes[1:n], takes[n+1:end]
    @eval $word(column, $(at_place...); $((Expr(:kw, name, nothing) for name in at_name)...), others...) =
        by_its_name($word, (column, $(at_place...)), (; $(at_name...)), others)
end
characters_from(column; start = nothing, count = nothing, others...) =
    by_its_name(characters_from, (column,), count === nothing ? (; start) : (; start, count), others)

function by_its_name(word, given, left, others)
    named = [name => value for (name, value) in pairs(left) if value !== nothing]
    isempty(others) || unnamed(word, others, given...; ours = (; named...))
    length(named) == length(left) && return word(given..., values(left)...)
    # What is left out altogether is the engine's to tell, as it is for R and Python.
    isempty(named) && return called(String(nameof(word)), given...)
    throw(GodError("`$(nameof(word))` is written `$(SIGNATURES[nameof(word)])`"))
end

characters_from(column, start, count) = called("characters_from", column, start, count)
characters_from(column, start; count = nothing) =
    count === nothing ? called("characters_from", column, start) : characters_from(column, start, count)
row_count(; others...) = (unnamed(row_count, others); Piece("row_count()"))
row_number(; others...) = (unnamed(row_number, others); Piece("row_number()"))

# An argument that may be left out goes in by its place or by its name, as in R and Python.
for word in (:to_date, :to_datetime)
    @eval $word(column, order) = called($(String(word)), column, order)
    # `format` is what other packages call the way a date is written. The engine reads it, and tells how such a text is read.
    @eval function $word(column; order = nothing, format = order, others...)
        isempty(others) || misfit($(String(word)), (:order,), others, (column,))
        return format === nothing ? called($(String(word)), column) : $word(column, format)
    end
end
for word in (:previous, :following)
    @eval $word(column, how_far; others...) =
        (unnamed($word, others, column, how_far); how_far === 1 ? called($(String(word)), column) : called($(String(word)), column, how_far))
    @eval $word(column; how_far = 1, others...) =
        (unnamed($word, others, column; ours = how_far === 1 ? () : (; how_far)); $word(column, how_far))
end

Base.log(column::Piece, base) = called("log", column, base)
Base.log(column::Piece; base = nothing) = base === nothing ? called("log", column) : log(column, base)
# Julia's own order puts the base first: `log(10, x)`.
Base.log(base::Number, column::Piece) = called("log", column, base)

function LinearAlgebra.rank(column::Piece; desc = false, others...)
    haskey(others, :by) && unnamed(rank, others, column; ours = desc === false ? () : (; desc))
    isempty(others) || misfit("rank", (:desc,), others, (column,))
    no_minus((column,), "rank")
    # The engine makes a column of it first, and the way it runs goes with it.
    worked_out(column) && return Piece("rank($(bare(column.text))$(desc === true || desc isa Piece && isequal(desc, column) ? " descending" : ""))")
    name = name_of(column, "rank")
    return Piece("rank([$name]$(only(turned(desc, [name], "rank")) ? " descending" : ""))")
end

LinearAlgebra.rank(columns::AbstractVector{<:Piece}; desc = false, others...) = throw(GodError("`rank` goes by one column" *
    (length(columns) == 1 && only(columns).column !== nothing ?
        ", with no list around it: $(ordered([spelled(only(columns).column)], [desc !== false], "rank"))" : ", and this is a list of $(length(columns))")))

function join_rows(column, separator; others...)
    unnamed(join_rows, others, column, separator)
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
# dplyr's, which looks in the columns' names. The engine says what it looks in.
starts_with(text::AbstractString) = Piece("starts_with($(written(text)))")
ends_with(text::AbstractString) = Piece("ends_with($(written(text)))")
Base.contains(column::Piece, text) = Piece("($(column.text) contains $(written(text)))")
Base.contains(column::AbstractString, text::Piece) = Piece("($(written(column)) contains $(text.text))")
is_missing(column) = Piece("($(written(column)) is missing)"; negation = "($(written(column)) is not missing)")

function is_in(column, values...)
    held = String[]
    for each in values
        if is_table(each) || each isa Pipeline
            key = column isa Piece && column.column !== nothing ? spelled(column.column) : "..."
            what, other = each isa Pipeline && !connected(each) ? ("a pipeline", "collect(other)") : ("a whole table", "other")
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

struct Unsaid end

function when(pairs...; otherwise = Unsaid())
    isempty(pairs) && throw(GodError(
        "`when` needs at least one question and the answer that goes with it: when(col.score >= 90, \"A\", otherwise = \"C\")"))
    parts = String[]
    for place in 1:2:length(pairs) - 1
        test, answer = pairs[place], pairs[place + 1]
        test isa Bool && throw(GodError(
            "`when` asks a question first, and Julia answered this one itself, `$test`, before the pipeline ran. " *
            "Write a column as `col.score`, and compare it with `==`, `<` or `>`: when(col.score >= 90, \"A\", otherwise = \"C\")"))
        test isa Piece || throw(GodError(
            "`when` asks a question first and gives an answer second, and $(handed(test)) is not a question. " *
            "Compare something: when(col.score >= 90, \"A\", otherwise = \"C\")"))
        push!(parts, argument(test), argument(answer))
    end
    # A question with no answer behind it, and a `when` with no `otherwise`, are told by the engine, in the reader's own words.
    isodd(length(pairs)) && push!(parts, argument(last(pairs)))
    otherwise isa Unsaid || push!(parts, "otherwise $(argument(otherwise))")
    return Piece("when($(join(parts, ", ")))")
end

function look_up(subject, pairs...; otherwise = Unsaid())
    parts = String[argument(subject); [argument(each) for each in pairs]]
    otherwise isa Unsaid || push!(parts, "otherwise $(argument(otherwise))")
    return Piece("look_up($(join(parts, ", ")))")
end
