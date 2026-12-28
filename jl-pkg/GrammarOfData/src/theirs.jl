# theirs.jl: DataFrames.jl's own functions, with a pipeline where its table goes.
#
# `select(west, :region)` has the table in front. A pipeline is no table, and Julia's own answer was "no method matching",
# which names no step. Each function that has a step here has a method for a pipeline now. **It runs nothing.** What was
# written goes behind their verb in the words of the text form, and the engine answers with god's word for it and the whole
# step, checked on the pipeline's own columns.

"""
The groups of `groupby(west, :region)`, waiting for the step that works in them.

Groups are a part of a step here, so `combine(groupby(west, :region), :revenue => sum)` is told in one answer.
"""
struct Grouped
    plan::Pipeline
    by::Vector{String}
    # `groupby(west, :region, skipmissing = true)` has no group for a row without a region.
    skips::Bool
end

const InFront = Union{Pipeline, Grouped}
plan_of(plan::Pipeline) = plan
plan_of(groups::Grouped) = getfield(groups, :plan)
its_groups(::Pipeline) = ""
its_groups(groups::Grouped) = " by $(in_a_bracket(getfield(groups, :by)))"

"""The steps that stand in front of the one that is told, each with its line."""
steps_before(::Pipeline) = Pair[]
steps_before(groups::Grouped) = getfield(groups, :skips) ? Pair[drop_missing => getfield(groups, :by)] : Pair[]

"""
What the engine is asked for the columns after a plan. A table held here can be given a number for each row before the
pipeline, and a refusal about the order says so.
"""
function for_the_names(plan)
    tables, sources = held_by(plan)
    return [columns_args(tables, sources; asked = sentence_of(plan)); "--names"; any(each -> each isa There, values(tables)) ? String[] : ["--places"]; SPOKEN]
end

in_a_bracket(names) = "[$(join(map(bracket, names), ", "))]"

"""
Refuse `word`, with what the engine says of that step. `rest` is what stands behind the verb.

The dots stand for a function of the reader's that the grammar has no words for. `as` is the word that the engine knows
where it knows another, `head` for `first(west, 5)`. `before` is a step that goes in front of it, with its columns.
"""
function told_of(word, from::InFront, rest; brings = nothing, as = chopsuffix(word, "!"), before = steps_before(from))
    plan = plan_of(from)
    # A fault in a step in front of this one is told first, with its place.
    ask(for_the_names(plan), sentence_of(plan))
    front = "$(called(plan)) |> "
    for (step, columns) in before
        plan = step(map(column_piece, columns)...)(plan)
        front *= "$(nameof(step))($(join(map(spelled, columns), ", "))) |> "
    end
    asked = Verb(as, as * rest * its_groups(from), brings)(plan)
    said = try
        ask(for_the_names(asked), sentence_of(asked))
        "illegal: `$as` is not one of the verbs"
    catch refusal
        refusal isa GodError ? refusal.msg : rethrow()
    end
    startswith(said, "illegal: `$as` is not") || throw(GodError(said))
    # No sentence of the reader's holds the place of this one.
    said = replace(chopprefix(first(split(said, '\n')), "illegal: "), "`$as` is not" => "`$word` is not", "\"...\"" => "...")
    # `unique(west)` says no more than its word.
    said = replace(said, r"is `(drop_duplicates|drop_missing)`$" => s"is `\1`: `\1()`")
    throw(GodError(replace(said, A_STEP => "`$front")))
end

# A step of god's in a message, where the reader's pipeline goes in front of it.
const A_STEP = r"`(?:\|> )?(?=(?:keep|pick|add|summarize|sort|take|take_last|join|add_rows|add_combinations|rename|drop_duplicates|drop_missing|fill_missing|lengthen|widen)\()"

const ATable = Union{Pipeline, AbstractDataFrame}

"""A step of god's own, `sort` or `rename`, written with the table in its parentheses. The engine reads the step first."""
function behind_the_pipe(table::ATable, step::Verb, line)
    # Nothing runs, so the table needs no copy.
    asked = step(table isa Pipeline ? table : Pipeline("table", Pair{String, Any}["table" => table], Dict{String, Any}("table" => table), String[]))
    ask(for_the_names(asked), sentence_of(asked))
    throw(GodError("`$(step.name)` is a step, and the table goes in front of it: `$(called(table)) |> $line`"))
end

called(plan::Pipeline) = something(name_at_the_top(plan), "pipeline")
called(table::AbstractDataFrame) = something(name_at_the_top(table), "your_data")

"""
The names of the columns that DataFrames.jl would choose with this: `:region`, `[:q1, "q2"]`, `Between(:q1, :q3)`, `r"^q"`, `2:4`.

A name goes on as it is, and the engine says where the table has no such column.
"""
function chosen_names(plan::Pipeline, choice)
    choice isa Piece && choice.column !== nothing && return [choice.column]
    choice isa Union{Symbol, AbstractString} && return [String(choice)]
    choice isa Union{AbstractVector, Tuple} && all(each -> each isa Union{Symbol, AbstractString}, choice) && return map(String, collect(choice))
    choice isa Union{AbstractVector, Tuple} && any(each -> each isa Piece, choice) &&
        return reduce(vcat, [chosen_names(plan, each) for each in choice])
    known = split(chomp(ask(for_the_names(plan), sentence_of(plan))), '\n')
    return names(DataFrame([String(name) => Int[] for name in known]), choice)
end

"""`Not(:cost)` as `all_but [cost]`, a plain question of the names as a `where`, and anything else as the names it chooses."""
function chosen(plan::Pipeline, given)
    parts, listed, named = String[], String[], String[]
    close() = isempty(listed) || (push!(parts, in_a_bracket(listed)); empty!(listed))
    for each in given
        away = taken_away(each)
        asked = each isa Regex ? question_of(each) : nothing
        if away !== nothing || each isa AllBut && each.given === nothing
            close()
            push!(parts, "all_but [$(join(something(away, each isa AllBut ? each.names : nothing), ", "))]")
        elseif asked !== nothing || each isa Where
            close()
            push!(parts, "where $(each isa Where ? each.condition.text : asked.text)")
        elseif each isa Colon && !isempty(named)
            # `select(west, :cost, :)`: that one first, and the others behind it.
            close()
            push!(parts, "all_but $(in_a_bracket(named))")
        else
            # Several at once pass over the ones that were named before. A name by itself is the reader's own, twice.
            found = chosen_names(plan, each)
            each isa Union{Symbol, AbstractString, Piece} || (found = setdiff(found, named))
            append!(listed, found)
            append!(named, found)
        end
    end
    close()
    return join(parts, ", ")
end

"""
What a function of the reader's makes of these columns, as a piece of a sentence, or `nothing` where the grammar cannot say it.

**The function runs once, on the columns' names and not on their values**: `(x, y) -> x - y` of `col.revenue` and `col.cost`
is `col.revenue - col.cost`. A function that asks for a yes or no, or goes through the values, stops there.
"""
function made_of(how, columns...)
    kind = nameof(typeof(how))
    kind === :ByRow && return made_of(how.fun, columns...)
    kind === :PassMissing && return made_of(how.f, columns...)
    how isa ComposedFunction && (how.outer, how.inner) === (length, unique) && return unique_count(columns...)
    made = try
        how(columns...)
    catch problem
        problem isa InterruptException && rethrow()
        # `x > 100 && y == "West"`: Julia asked the first question for a yes or no.
        problem isa TypeError && problem.expected === Bool && problem.got isa Piece && return problem
        nothing
    end
    return made isa Piece ? made : made isa Union{Number, AbstractString, Date, DateTime} && !(made isa AbstractString && MARK in made) ? Piece(written(made)) : nothing
end

"""The columns that a pair of DataFrames.jl's reads, as god's pieces. `AsTable` hands them over by name."""
function read_by(plan::Pipeline, source)
    nameof(typeof(source)) === :AsTable || return Tuple(column_piece(name) for name in chosen_names(plan, source))
    names = chosen_names(plan, source.cols)
    return (NamedTuple{Tuple(map(Symbol, names))}(Tuple(map(column_piece, names))),)
end

"""`:revenue => sum => :sold` as the new column's name and its value: `sold`, and `sum([revenue])`."""
function new_column(word, plan::Pipeline, pair)
    pair isa Function && return String(nameof(pair)), Piece("$(nameof(pair))()")
    source, rest = pair.first, pair.second
    # `nrow => :orders`.
    source isa Function && return plain_name(rest), Piece("$(nameof(source))()")
    how, target = rest isa Pair ? (rest.first, rest.second) : rest isa Union{Symbol, AbstractString} ? (identity, rest) : (rest, nothing)
    named = target isa Union{Symbol, AbstractString} ? String(target) : target === nothing ? named_after(source, how) : "new"
    made = target === nothing || target isa Union{Symbol, AbstractString} ? made_of(how, read_by(plan, source)...) : nothing
    made isa TypeError && throw(GodError(
        "`$word` is not one of the verbs. The grammar's word for it is `$(DATAFRAMES[Symbol(word)])`. $ONE_ANSWER A choice on each row is " *
        "`when`: `when($(in_julia(made.got)), ..., otherwise = ...)`"))
    return named, something(made, Piece("\"...\""))
end

"""What DataFrames.jl calls a column that was given no name, `revenue_sum`."""
function named_after(source, how)
    names = source isa Union{AbstractVector, Tuple} ? map(plain_name, collect(source)) : [plain_name(source)]
    nameof(typeof(how)) === :ByRow && (how = how.fun)
    word = how isa Function && !(how isa ComposedFunction) ? String(nameof(how)) : "function"
    return "$(join(names, '_'))_$(startswith(word, '#') ? "function" : word)"
end

"""The new columns as the text form makes them, `[sold] as sum([revenue]), [orders] as nrow()`, or `nothing` where none is made."""
function made_columns(word, plan::Pipeline, given)
    pairs = [each for part in given for each in (part isa AbstractVector{<:Pair} ? part : (part,))]
    all(each -> each isa Union{Pair, Function}, pairs) && !isempty(pairs) || return nothing
    return join(("[$(bracket(name))] as $(made.text)" for (name, made) in (new_column(word, plan, each) for each in pairs)), ", ")
end

# `isnothing` of a piece is a piece, a word that the engine tells, so what is not there is asked for with `===`.
"""The questions of a `subset` or a `filter`, joined as one."""
function asked_in(word, from::InFront, asked)
    stopped = findfirst(each -> each isa TypeError, asked)
    stopped === nothing || throw(GodError(
        "`$word` is not one of the verbs. The grammar's word for it is `keep`. $ONE_ANSWER `&` and `|` ask each row, with each " *
        "question in its own parentheses: `keep(($(in_julia(asked[stopped].got))) & (...))`"))
    (isempty(asked) || any(each -> each === nothing, asked)) && throw(GodError(
        "`$word` is not one of the verbs. The grammar's word for it is `keep`, and its question names a column with `col`: " *
        "`keep(col.revenue > 100)`"))
    told_of(word, from, " where $(reduce(&, asked).text)")
end
const ONE_ANSWER = "Julia's `&&`, `||`, `if` and `? :` ask for one true or false, and a column has one on every row."

# -- the columns ---------------------------------------------------------------------

# `:` is a function in Julia, and here it is every column.
makes_one(given) = given isa Union{Pair, Function, AbstractVector{<:Pair}} && !(given isa Colon)

for word in (:select, :select!)
    @eval function DataFrames.$word(from::InFront, given...; others...)
        plan, word = plan_of(from), $(String(word))
        any(makes_one, given) || from isa Grouped || return told_of(word, plan, " " * chosen(plan, given))
        # A column that is made on the way is an `add`, and dplyr's `transmute` is the one word for the two together.
        parts = String[]
        for each in given
            push!(parts, makes_one(each) ? made_columns(word, plan, (each,)) :
                join(("[$(bracket(name))] as [$(bracket(name))]" for name in chosen_names(plan, each)), ", "))
        end
        try
            told_of("transmute", from, " " * join(parts, ", "))
        catch refusal
            throw(GodError(replace(refusal.msg, "`transmute` is not one of the verbs. The grammar's word for it is `add`, and a `pick` after it leaves the other columns out" =>
                "`$word` is not one of the verbs. The grammar's words for it are `add`, for a column that it makes, and `pick`, for the ones to keep")))
        end
    end
end
for word in (:transform, :transform!, :combine)
    @eval function DataFrames.$word(from::InFront, given...; others...)
        told_of($(String(word)), from, " " * something(made_columns($(String(word)), plan_of(from), given), "[new] as \"...\""))
    end
end
# `combine(west) do rows ... end` hands the function over first.
for word in (:select, :transform, :combine)
    @eval DataFrames.$word(how::Union{Function, Type}, from::InFront; others...) = told_of($(String(word)), from, " [new] as \"...\"")
end
# A place in front, `insertcols(west, 2, :year => 2026)`, says where the column stands.
for word in (:insertcols, :insertcols!)
    @eval function DataFrames.$word(plan::Pipeline, given...; others...)
        pairs = [each for each in given if each isa Pair]
        value(each) = each isa Union{Number, AbstractString, Date, DateTime, Missing} ? written(each) : "\"...\""
        told_of($(String(word)), plan, " " * join(("[$(bracket(plain_name(each.first)))] as $(value(each.second))" for each in pairs), ", "))
    end
end

# -- the rows ------------------------------------------------------------------------

for word in (:subset, :subset!)
    @eval function DataFrames.$word(from::InFront, given...; others...)
        plan = plan_of(from)
        asked = [each isa Pair ? made_of(each.second, read_by(plan, each.first)...) :
                 each isa Piece ? each : each isa Union{Symbol, AbstractString} ? column_piece(String(each)) : nothing for each in given]
        asked_in($(String(word)), from, asked)
    end
end
for word in (:filter, :filter!)
    @eval function Base.$word(how, from::InFront; others...)
        plan = plan_of(from)
        asked = how isa Pair ? made_of(how.second, read_by(plan, how.first)...) : how isa Piece ? how : made_of(how, col)
        asked_in($(String(word)), from, [asked])
    end
end
for word in (:dropmissing, :dropmissing!)
    @eval DataFrames.$word(plan::Pipeline, given...; others...) =
        told_of($(String(word)), plan, isempty(given) ? "" : " " * in_a_bracket([name for each in given for name in chosen_names(plan, each)]))
end
# Julia's own `unique(f, values)` stands beside these, so a list of columns needs a line of its own.
for word in (:unique, :unique!)
    @eval Base.$word(plan::Pipeline; others...) = told_of($(String(word)), plan, "")
    @eval Base.$word(plan::Pipeline, columns; others...) = told_of($(String(word)), plan, " " * in_a_bracket(chosen_names(plan, columns)))
    @eval Base.$word(plan::Pipeline, columns::AbstractVector; others...) = told_of($(String(word)), plan, " " * in_a_bracket(chosen_names(plan, columns)))
end
Base.first(plan::Pipeline, n::Integer = 1) = told_of("first", plan, " $n"; as = "head")
Base.last(plan::Pipeline, n::Integer = 1) = told_of("last", plan, " $n"; as = "tail")
for word in (:sort, :sort!)
    @eval function Base.$word(plan::Pipeline, given...; rev = false, others...)
        # With god's own columns or god's own words beside them the step is god's already.
        rev === false && (any(each -> each isa Union{Piece, Marker}, given) || haskey(others, :desc) || haskey(others, :missing)) &&
            return table_inside(sort, plan, given, others)
        keys, down = String[], Bool[]
        ask_of(each, turned) = if nameof(typeof(each)) === :UserColOrdering
            # `order(:revenue, rev = true)`, one key with a way of its own.
            ask_of(each.col, get(Dict(pairs(each.kwargs)), :rev, turned))
        elseif each isa Union{AbstractVector, Tuple}
            foreach((one, way) -> ask_of(one, way), each, turned isa AbstractVector ? turned : fill(turned, length(each)))
        else
            found = chosen_names(plan, each)
            append!(keys, found)
            append!(down, fill(turned === true, length(found)))
        end
        ask_of(length(given) == 1 ? only(given) : isempty(given) ? chosen_names(plan, :) : given, rev)
        columns = map(column_piece, keys)
        step = sort(columns...; desc = any(down) ? columns[down] : false, others...)
        behind_the_pipe(plan, step, ordered(map(spelled, keys), BitVector(down)))
    end
end

# -- new names, and another shape -----------------------------------------------------

for word in (:rename, :rename!)
    @eval DataFrames.$word(plan::Pipeline, given...; others...) = isempty(given) && !isempty(others) || any(each -> each isa Union{Piece, Where}, given) ?
        table_inside(DataFrames.rename, plan, given, others) : renamed(plan, given)
    @eval DataFrames.$word(how::Function, plan::Pipeline; others...) = renamed(how, plan)
end
function renamed(plan::Pipeline, given)
    pairs = Pair[]
    for each in given
        each isa Pair ? push!(pairs, each) : each isa Union{AbstractDict, AbstractVector{<:Pair}} ? append!(pairs, collect(each)) :
        # A new name for every column, in their order.
        each isa AbstractVector ? append!(pairs, [old => new for (old, new) in zip(chosen_names(plan, :), each) if old != String(new)]) : nothing
    end
    isempty(pairs) && throw(GodError("`rename` takes `new = old` pairs: rename(margin = col.profit)"))
    named = [String(plain_name(each.second)) => String(plain_name(each.first)) for each in pairs]
    word(name) = Base.isidentifier(name) ? name : "var\"$name\""
    step = DataFrames.rename(; (Symbol(new) => column_piece(old) for (new, old) in named)...)
    behind_the_pipe(plan, step, "rename($(join(("$(word(new)) = $(spelled(old))" for (new, old) in named), ", ")))")
end
function renamed(how::Function, plan::Pipeline)
    made = made_of(how, name)
    made isa Piece || throw(GodError("`rename` makes each new name from the old one, `name`: rename(lower(name))"))
    # dplyr's word for it, because the engine shows the whole step for a word that is not its own: `uppercase` is `upper` in it.
    said = try told_of("rename_with", plan, " as $(made.text)") catch refusal; refusal isa GodError ? refusal.msg : rethrow() end
    whole = collect(eachmatch(r"`[^`]*\|> (rename\([^`]*\))`", said))
    isempty(whole) && throw(GodError(said))
    throw(GodError("`rename` is a step, and the table goes in front of it: `$(called(plan)) |> $(last(whole)[1])`"))
end

function Base.stack(plan::Pipeline, given...; variable_name = "variable", value_name = "value", others...)
    columns = isempty(given) ? "where kind is \"number\"" : chosen(plan, (first(given),))
    # With the columns that stay beside them, every other one is left out: `stack(west, [:q1, :q2], :id)`.
    kept = length(given) < 2 ? String[] : unique([chosen_names(plan, given[2]); chosen_names(plan, first(given))])
    told_of("stack", plan, " $columns as name [$(bracket(String(variable_name)))], value [$(bracket(String(value_name)))]";
            before = isempty(kept) || issetequal(kept, chosen_names(plan, :)) ? Pair[] : Pair[pick => kept])
end
function DataFrames.unstack(plan::Pipeline, given...; combine = nothing, fill = nothing, others...)
    # The columns that make a row stand in front, where they are given.
    from = isempty(given) ? (:variable, :value) : given
    length(from) in (2, 3) || throw(GodError("`unstack` is not one of the verbs. The grammar's word for it is `widen`"))
    names, values = only(chosen_names(plan, from[end - 1])), only(chosen_names(plan, from[end]))
    cell = combine === nothing ? nothing : made_of(combine, column_piece(values))
    told_of("unstack", plan, " name [$(bracket(names))], value $(cell isa Piece ? cell.text : "[$(bracket(values))]")" *
        (length(from) == 3 ? " by $(in_a_bracket(chosen_names(plan, from[1])))" : "") *
        (fill === nothing ? "" : " missing $(written(fill))"))
end

# -- two tables ----------------------------------------------------------------------

"""The keys that DataFrames.jl takes in `on`, as the text form has them: `:id`, `[:id, :day]` and `:origin => :code`."""
function keys_on(on)
    each = on isa Union{AbstractVector, Tuple} ? on : (on,)
    return join_keys([one isa Pair ? column_piece(plain_name(one.first)) == column_piece(plain_name(one.second)) :
                      column_piece(plain_name(one)) for one in each])
end

for word in (:leftjoin, :innerjoin, :outerjoin, :rightjoin, :semijoin, :antijoin, :leftjoin!)
    @eval function DataFrames.$word(plan::Pipeline, other::Union{Pipeline, AbstractDataFrame}, more...; on = nothing, others...)
        name, table = second_table(other, $(String(word)))
        keys = on === nothing ? "" : " by $(keys_on(on))"
        told_of($(String(word)), plan, " $(something(name, NO_NAME))$keys"; brings = (name, table))
    end
    @eval DataFrames.$word(::AbstractDataFrame, plan::Pipeline, more...; others...) =
        not_yet(plan, "`" * $(String(word)) * "` reads the rows of two tables", "`collect($(called(plan)))` makes this one")
end
function Base.append!(plan::Pipeline, other::Union{Pipeline, AbstractDataFrame}; others...)
    name, table = second_table(other, "append!")
    told_of("append!", plan, " $(something(name, NO_NAME))"; brings = (name, table))
end

# -- god's own steps, with the table inside ------------------------------------------

# R's reader writes `keep(west, revenue > 100)` as often as `west |> keep(revenue > 100)`, and R takes both. A function of
# DataFrames.jl's has its table first as well. In Julia a verb makes a step, so the table goes in front of `|>`.

"""What a verb was handed, as the reader's line has it."""
in_a_line(given) = given isa ATable ? something(name_at_the_top(given), NO_NAME) :
    given isa Marker ? sprint(show, given) :
    given isa Symbol ? spelled(String(given)) :
    given isa Dates.TimeType ? repr(given) :
    given isa Union{AbstractVector, Tuple} ? "[$(join(map(in_a_line, given), ", "))]" : shown_value(given)

"""Refuse the table inside `verb(west, ...)`, with the step that was written behind it."""
function table_inside(verb, table::ATable, given, named)
    step = verb(given...; named...)
    word(name) = Base.isidentifier(String(name)) ? String(name) : "var\"$name\""
    parts = String[map(in_a_line, collect(Any, given)); ["$(word(name)) = $(in_a_line(value))" for (name, value) in pairs(named)]]
    behind_the_pipe(table, step, "$(step.name)($(join(parts, ", ")))")
end

# The table alone is also what `sales |> pick` hands over, and that is told of the parentheses where the verb needs more in them.
for word in (:keep, :pick, :add, :summarize, :take, :take_last, :lengthen, :add_combinations)
    @eval $word(table::ATable, first, more...; named...) = table_inside($word, table, (first, more...), named)
end
for word in (:add, :summarize, :lengthen)
    @eval $word(table::ATable; named...) = isempty(named) ? invoke($word, Tuple{Vararg{Any}}, table) : table_inside($word, table, (), named)
end
fill_missing(table::ATable, given...; named...) = isempty(given) && isempty(named) ?
    invoke(fill_missing, Tuple{Vararg{Any}}, table) : table_inside(fill_missing, table, given, named)
for word in (:drop_missing, :drop_duplicates)
    @eval $word(table::ATable, given...; named...) = table_inside($word, table, given, named)
end
Base.join(table::ATable, other::ATable, more...; named...) = table_inside(join, table, (other, more...), named)
add_rows(table::ATable, other::ATable; named...) = table_inside(add_rows, table, (other,), named)
Base.widen(plan::Pipeline, given...; named...) = table_inside(widen, plan, given, named)
Base.widen(table::AbstractDataFrame, first::Piece, more...; named...) = table_inside(widen, table, (first, more...), named)
# A function of Julia's or of DataFrames.jl's with a `DataFrame` in front is theirs, so a column of god's has to stand beside it.
Base.sort(table::AbstractDataFrame, first::Union{Piece, Marker}, more...; named...) = table_inside(sort, table, (first, more...), named)
DataFrames.rename(table::AbstractDataFrame, rule::Union{Piece, Where}; named...) = table_inside(DataFrames.rename, table, (rule,), named)

# -- the groups ----------------------------------------------------------------------

DataFrames.groupby(plan::Pipeline, by; skipmissing = false, others...) = Grouped(plan, chosen_names(plan, by), skipmissing === true)
# `filter(g -> nrow(g) > 3, groupby(west, :region))`: the function is handed `col` in place of a group.
DataFrames.nrow(::Columns) = Piece("nrow()")

function (verb::Verb)(groups::Grouped)
    by = map(column_piece, getfield(groups, :by))
    throw(GodError("`$(verb.name)` works on a table, and this is a pipeline in groups. The groups go in the step that works on them, " *
                   "as `by`: `$(called(plan_of(groups))) |> summarize(orders = row_count(), by = $(shown_column(by)))`"))
end

alone(groups::Grouped) = told_of("groupby", plan_of(groups), " " * in_a_bracket(getfield(groups, :by)); before = steps_before(groups))
for word in (:length, :iterate, :keys, :getindex, :eachindex)
    @eval Base.$word(groups::Grouped, _...) = alone(groups)
end
Base.show(io::IO, ::MIME"text/plain", groups::Grouped) = show(io, groups)
Base.show(io::IO, groups::Grouped) = print(io, try
    alone(groups)
catch refusal
    refusal isa GodError ? replace(first(split(refusal.msg, '\n')), "illegal: " => "") : rethrow()
end)
