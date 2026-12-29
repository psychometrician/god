# habits.jl: what a reader's hands write from Julia and DataFrames.jl, told in god's words.
#
# **A refusal here changes no answer.** Each of these was an error before, from Julia
# itself, that named a method and never said what god calls the same thing.

# -- Julia's functions --------------------------------------------------------------

# **Julia's own function goes into the sentence by its own name, with everything it was given**, and
# the engine answers with god's: `maximum(col.revenue)` is told `largest(col.revenue)`. What several
# languages call each of god's words is written down once, in the engine, and the example has the
# reader's column in it. `mean(skipmissing(col.cost))` goes the same way, one inside the other.
for (home, words) in (
        Base => (:sum, :maximum, :minimum, :count, :unique, :cumsum, :diff, :argmax, :argmin, :extrema, :sign, :log2, :log10,
                 :float, :uppercase, :lowercase, :titlecase, :uppercasefirst, :strip, :lstrip, :rstrip, :split, :length,
                 :isnothing, :isnan, :skipmissing, :only),
        Statistics => (:mean, :std, :var),
        Dates => (:dayofweek, :dayname, :dayabbr, :monthname, :monthabbr, :quarterofyear, :dayofyear, :week, :minute, :second,
                  :yearmonth, :firstdayofmonth, :firstdayofweek, :Day, :Week, :Month, :Quarter, :Year, :Hour, :Minute, :Second)),
    word in words
    @eval $home.$word(column::Piece; how...) = foreign($(String(word)), column; how...)
    @eval $home.$word(rule::Marker; how...) = $word(in_a_value(rule); how...)
end
# `count(ismissing, col.price)` asks first, and then counts.
for (home, words) in (Base => (:sum, :maximum, :minimum, :count, :any, :all), Statistics => (:mean,)), word in words
    @eval $home.$word(ask::Function, column::Piece; how...) = $word(ask(column); how...)
end
Base.any(question::Piece) = foreign("any", question)
Base.all(question::Piece) = foreign("all", question)
Base.any(rule::Marker) = any(in_a_value(rule))
Base.all(rule::Marker) = all(in_a_value(rule))
# `any([col.q1, col.q2] .> 3)` has a question for each of them by now.
for (word, sign) in ((:any, "|"), (:all, "&"))
    @eval Base.$word(questions::AbstractVector{<:Piece}) = throw(GodError($("Julia's `$word` asks for one yes or no, and a column has one on every row. " *
        "`$sign` asks each row: ") * "`$(join(("($(in_julia(each)))" for each in questions), $(" $sign ")))`"))
end
# These two make a text of whatever they are given, and a column has none.
for word in (:lpad, :rpad)
    @eval Base.$word(column::Piece, width::Integer, with::Union{AbstractChar, AbstractString} = ' ') =
        foreign($(String(word)), column, width, string(with))
end
for (home, words) in (Base => (:split, :startswith, :endswith), Statistics => (:quantile,)), word in words
    @eval $home.$word(column::Piece, second; how...) = foreign($(String(word)), column, second; how...)
end
for word in (:max, :min, :rem, :div)
    @eval Base.$word(left::Piece, right::Piece) = foreign($(String(word)), left, right)
    @eval Base.$word(left::Piece, right) = foreign($(String(word)), left, right)
    @eval Base.$word(left, right::Piece) = foreign($(String(word)), left, right)
end
# What Julia answers for `missing` needs a line of its own beside those.
for word in (:max, :min)
    @eval Base.$word(left::Piece, right::Missing) = foreign($(String(word)), left, right)
    @eval Base.$word(left::Missing, right::Piece) = foreign($(String(word)), left, right)
end
Base.occursin(text::Union{AbstractString, AbstractChar}, column::Piece) = foreign("occursin", string(text), column)
# A pattern goes on as the text it is made of, and the engine says which of god's tests asks the same.
Base.occursin(pattern::Regex, column::Piece) = of_a_pattern(column, pattern)
Base.contains(column::Piece, pattern::Regex) = of_a_pattern(column, pattern)
Base.match(pattern::Regex, column::Piece) = of_a_pattern(column, pattern)
Base.startswith(column::Piece, pattern::Regex) = of_a_pattern(column, pattern, each -> "^" * chopprefix(each, "^"))
Base.endswith(column::Piece, pattern::Regex) = of_a_pattern(column, pattern, each -> chopsuffix(each, "\$") * "\$")
function of_a_pattern(column, pattern, held = identity)
    # `r"ab"i` reads capital and small letters alike.
    alike = pattern.compile_options & Base.PCRE.CASELESS != 0
    text = join((held(each) for each in split(alike ? lowercase(pattern.pattern) : pattern.pattern, '|')), '|')
    return foreign("Regex", alike ? lower(column) : column, text)
end
Base.clamp(column::Piece, low, high) = foreign("clamp", column, low, high)
Base.first(column::Piece, count::Integer) = foreign("first", column, count)
Base.last(column::Piece, count::Integer) = foreign("last", column, count)
Base.SubString(column::Piece, places::Integer...) = foreign("SubString", column, places...)
# The characters to take off, one or several. Julia's own `strip` takes a function in front of a text,
# so a text in the second place needs a line of its own.
Base.strip(column::Piece, off::Union{AbstractChar, AbstractVector{<:AbstractChar}, AbstractSet{<:AbstractChar}}) =
    foreign("strip", column, join(off isa AbstractChar ? (off,) : in_order(off)))
Base.strip(column::Piece, off::AbstractString) = foreign("strip", column, off)
Base.round(column::Piece; digits = 0, how...) = foreign("round", column, digits; how...)
for word in (:floor, :ceil, :trunc)
    @eval Base.$word(column::Piece; how...) = foreign($(String(word)), column; how...)
end
# `floor(col.day, Month)`: the day on which its month begins.
Base.floor(column::Piece, unit::Type{<:Period}) = foreign("floor", column, lowercase(String(nameof(unit))))
# The days from one date to another, `Dates.value(col.sent - col.ordered)`, are a number here already.
Dates.value(column::Piece) = foreign("Dates.value", column)
Dates.days(column::Piece) = foreign("Dates.days", column)
# A number here is one kind, and a text becomes one by a word of its own.
Base.Int64(column::Piece) = foreign("Int", column)
Base.Float64(column::Piece) = foreign("Float64", column)
# `floor(Int, x)`: a number here is one kind, so there is nothing to choose.
for word in (:round, :floor, :ceil, :trunc)
    @eval Base.$word(::Type{<:Real}, column::Piece; how...) = $word(column; how...)
end
# **`replace` has two meanings in Julia**: a part of a text, or a whole value of a column.
function Base.replace(column::Piece, pairs::Pair...; how...)
    texts = !isempty(pairs) && all(pair -> pair.first isa AbstractString && pair.second isa AbstractString, pairs)
    # A name is a text, so only the first can be meant.
    column.text in ("name", "kind") && texts && length(pairs) == 1 && return foreign("replace", column, only(pairs)...; how...)
    shown = shown_value(column)
    of_part = foldl((inside, pair) -> "replace_text($inside, $(shown_value(pair.first)), $(shown_value(pair.second)))", pairs; init = shown)
    of_whole = "look_up($shown, $(join((shown_value(each) for pair in pairs for each in pair), ", ")), otherwise = $shown)"
    any(pair -> pair.first === missing, pairs) && throw(GodError(
        "a hole is filled with `first_present`: `first_present($shown, $(shown_value(last(pairs[findfirst(pair -> pair.first === missing, pairs)]))))`"))
    # Whole values, and the engine knows what becomes of the others: a column of truths that is given texts has nothing to keep.
    texts || isempty(pairs) || return foreign("replace", column, (each for pair in pairs for each in pair)...; how...)
    throw(GodError(texts ? "a part of a text is changed by `$of_part`, and a whole value by `$of_whole`" :
        "a part of a text is changed by `replace_text($shown, \"old\", \"new\")`"))
end
Base.coalesce(column::Piece, others...) = foreign("coalesce", column, others...)
Base.ifelse(question::Piece, yes, no) = foreign("ifelse", question, yes, no)
Base.parse(::Type{<:Real}, column::Piece; how...) = foreign("parse", column)
Base.tryparse(::Type{<:Real}, column::Piece; how...) = foreign("parse", column)
for word in (:Date, :DateTime, :format)
    word === :format || @eval Dates.$word(column::Piece) = foreign($(String(word)), column)
    @eval Dates.$word(column::Piece, pattern::AbstractString; how...) = foreign($(String(word)), column, pattern)
    # A `DateFormat` keeps the text it was made from only in how it is shown.
    @eval Dates.$word(column::Piece, pattern::DateFormat) = foreign($(String(word)), column, split(repr(pattern), '"')[2])
end

# **`col.price[col.customer == "Ana"]` is some of a column's values**, and `col.price[1]` one of its ends.
function Base.getindex(column::Piece, which)
    # `split(col.code, "-")[2]` is one piece of a text, and its place is the last thing that `split_text` takes.
    which isa Integer && startswith(column.text, "split(") && return Piece("$(chop(column.text)), $which)")
    return foreign("some_of", column, which)
end

Base.:(//)(left::Piece, right::Union{Piece, Number}) = a_fraction(left, right)
Base.:(//)(left::Number, right::Piece) = a_fraction(left, right)
a_fraction(left, right) = throw(GodError(
    "`//` makes a fraction in Julia, and god has one kind of number, which `/` divides: $(shown_value(left)) / $(shown_value(right))"))

# **A dictionary asked by a column looks for the column itself**, which is none of its keys, so `get(rates, col.shelf, 0)` was 0 on
# every row without a word, and `haskey(rates, col.shelf)` was no (2026-12-27).
Base.getindex(held::Dict{K, V}, column::Piece) where {K <: OneValue, V} = asked_a_dictionary(held, column, missing)
Base.get(held::Dict{K, V}, column::Piece, otherwise) where {K <: OneValue, V} = asked_a_dictionary(held, column, otherwise)
Base.get(otherwise::Base.Callable, held::Dict{K, V}, column::Piece) where {K <: OneValue, V} = asked_a_dictionary(held, column, otherwise())
Base.haskey(held::Dict{K, V}, column::Piece) where {K <: OneValue, V} = asked_its_keys(held, column)
Base.in(column::Piece, held::Base.KeySet{K, <:Dict}) where {K <: OneValue} = asked_its_keys(held.dict, column)

"""The keys of a dictionary, in an order that is the same each time, and at most ten of them."""
sorted_keys(held) = first(sort!(collect(keys(held)); by = each -> (each isa Number ? each : 0, string(each))), 10)

function asked_a_dictionary(held, column, otherwise)
    pairs = join(("$(shown_value(each)), $(shown_value(held[each]))" for each in sorted_keys(held)), ", ")
    throw(GodError("a dictionary is asked by one value, and a column has one on every row. The grammar's word is `look_up`: " *
        "`look_up($(shown_value(column)), $pairs$(length(held) > 10 ? ", ..." : ""), otherwise = $(shown_value(otherwise)))`"))
end

asked_its_keys(held, column) = throw(GodError("a dictionary is asked for one key, and a column has a value on every row. The grammar's word is `is_in`: " *
    "`is_in($(shown_value(column)), $(join(map(shown_value, sorted_keys(held)), ", "))$(length(held) > 10 ? ", ..." : ""))`"))

for (word, rest) in ((:isodd, 1), (:iseven, 0))
    @eval Base.$word(column::Piece) = throw(GodError("the grammar has no function called `" * $(String(word)) *
        "`. It asks what is left after a division by 2: `remainder(" * shown_value(column) * ", 2) == " * $(string(rest)) * "`"))
end

# How many there are is not known here either, so a list made from them asks for the first one.
Base.IteratorSize(::Type{Piece}) = Base.SizeUnknown()
function Base.iterate(column::Piece, _...)
    shown = column.column === nothing ? "col.revenue" : shown_value(column)
    throw(GodError(
        "a column of a pipeline has no values to go through: it is a part of a sentence, and the values are in the table. " *
        "`$shown + 1` works on every row, and one answer from all of them is `total($shown)`, `average($shown)` or another of god's words"))
end

# `isequal(col.region, "West")` is Julia's question for a value that may be missing.
Base.isequal(column::Piece, value::Union{AbstractString, Number, Date, DateTime}) = foreign("isequal", column, value)
Base.isequal(column::Piece, value::Missing) = foreign("isequal", column, value)

# `sales |> unique(col.region)` and `sales |> filter(col.revenue > 100)` hand the rows to an
# expression, and Julia would say that it is not callable.
(piece::Piece)(_...) = throw(GodError(
    "`$(in_julia(piece))` is a part of a step and not a step. A step is a verb with its parts inside, as in " *
    "`sales |> keep(col.revenue > 100)` or `sales |> pick(col.region)`"))

# Python's pipe. The method is on the right side alone: with one on the left too, a step of
# god's before a plot of gog's would be ambiguous between the two packages, and neither
# would be heard.
Base.:>>(::Any, verb::Verb) = throw(GodError(
    "in Julia the pipe is `|>`, and `>>` is Python's: `sales |> $(verb.name)(...)`"))

"""
Julia's `&&`, `||`, `? :`, `if` and `1 < x < 3` ask for a plain true or false, and are Julia's to refuse.

Julia hands over the first question alone, so the lines have that one and dots for the rest.
"""
function hint_and(io::IO, problem)
    problem isa TypeError && problem.expected === Bool && problem.got isa Union{Piece, Marker} || return
    asked = problem.got
    asked isa Where && return print(io, "\n\nA `where` holds the whole question, with `&` and `|` inside it and each part in its own parentheses: ",
                                    "where(($(in_julia(asked.condition))) & (...))")
    asked = in_a_value(asked)
    # `col.price > 100 & col.cost < 200` arrives as `col.price > (100 & col.cost)`.
    apart = match(r"^\((\[[^\]]*\]|[\w.]+) (<=?|>=?|is not|is) \((\[[^\]]*\]|[\w.]+|\"[^\"]*\") (and|or) (.*)\)\)$", asked.text)
    if apart !== nothing
        joins = apart[4] == "and" ? "&" : "|"
        first = in_julia(Piece("$(apart[1]) $(apart[2]) $(apart[3])"))
        return print(io, "\n\n`$joins` is read before `$(in_julia(Piece(" $(apart[2]) ")) |> strip)`, so each question needs its own parentheses: ",
                     "keep(($first) $joins ($(in_julia(Piece(apart[5]))) ...))")
    end
    said = in_julia(asked)
    print(io, "\n\ngod joins two questions with `&` and `|`, each question in its own parentheses: keep(($said) & (...)). ",
          "An answer that depends on a question is `when($said, \"large\", otherwise = \"small\")`.")
end

# -- DataFrames.jl's `source => function => target` ------------------------------------

const GODS_WORD = Dict(
    "sum" => "total", "mean" => "average", "median" => "median", "maximum" => "largest", "minimum" => "smallest",
    "std" => "standard_deviation", "length" => "row_count", "nrow" => "row_count", "first" => "first", "last" => "last")

"""God's word for a function that DataFrames.jl was given, or `nothing`. `mean ∘ skipmissing` is `average` alone."""
function gods_word(how)
    how isa ComposedFunction && how.inner === skipmissing && return gods_word(how.outer)
    how isa ComposedFunction && (how.outer, how.inner) === (length, unique) && return "unique_count"
    return how isa Function ? get(GODS_WORD, String(nameof(how)), nothing) : nothing
end

plain_name(value) = value isa Piece ? something(value.column, "column") : value isa Union{Symbol, AbstractString} ? String(value) : "column"

"""What DataFrames.jl chooses columns with, `Not(:cost)`, `Between(:q1, :q3)`, `r"^q"` or `:`, and god's way to say it."""
function told_of_a_choice(value, seat)
    kind = nameof(typeof(value))
    if kind === :InvertedIndex
        left = value.skip
        named = left isa Union{AbstractVector, Tuple} ? collect(Any, left) : Any[left]
        plain = !isempty(named) && all(each -> each isa Union{Symbol, AbstractString}, named)
        shown = plain ? join((spelled(String(each)) for each in named), ", ") : "col.a, col.b"
        return "Not($(join(map(repr, named), ", ")))", "god's word for every column but these is `all_but`: $seat(all_but($shown))"
    elseif kind === :Between
        return "Between($(repr(value.first)), $(repr(value.last)))",
            "The grammar has no way to say \"from this column to that one\". Write each column"
    elseif kind in (:Colon, :All, :Cols)
        return kind === :Colon ? ":" : "$kind(...)", "god's word for all the others is `all_but`: pick(col.region, all_but(col.region)) puts `region` first"
    elseif value isa Regex
        seat in ("pick", "lengthen") || return repr(value), "The grammar reads no patterns, and `$seat` takes columns by name, one " *
            "after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`"
        question = question_of(value)
        asked = question === nothing ? "starts_with(name, \"...\")" : in_julia(question)
        return repr(value), "The grammar reads no patterns. A column's name is asked how it starts, how it ends or what it contains: " *
            "$seat(where($asked))"
    end
    return nothing
end

"""The question that a plain regular expression asks of a column's name, `r"^q"`, and `nothing` where there is more in it."""
function question_of(pattern::Regex)
    parts = match(r"\A(\^?)([\w ]+)(\$?)\z", pattern.pattern)
    parts === nothing && return nothing
    begins, said, ends = !isempty(parts[1]), String(parts[2]), !isempty(parts[3])
    return begins && ends ? name == said : begins ? starts_with(name, said) : ends ? ends_with(name, said) : contains(name, said)
end

"""`:price => ByRow(>(20))`, a question of DataFrames.jl's, in god's words."""
function asked_of_a_pair(pair::Pair)
    column, how = spelled(plain_name(pair.first)), pair.second
    nameof(typeof(how)) === :ByRow && (how = how.fun)
    how === ismissing && return "is_missing($column)"
    how isa ComposedFunction && how.outer === (!) && how.inner === ismissing && return "!is_missing($column)"
    sign = how isa Base.Fix2 ? get(Dict(:isequal => "=="), nameof(how.f), String(nameof(how.f))) : ""
    sign == "in" && return "is_in($column, $(shown_value(how.x)))"
    return sign in (">", "<", ">=", "<=", "==", "!=") ? "$column $sign $(shown_value(how.x))" : "$column == ..."
end

"""`:revenue => sum => :total`, and every other pair beside it, the way DataFrames.jl writes a step, in god's words."""
function from_dataframes(pairs, verb, by = nothing)
    verb in ("add", "summarize", "rename") ||
        return "`$verb` names a column, and in god a column is written `$(shown_column(plain_name(first(pairs).first)))`"
    renames = verb == "rename" || all(pair -> pair.second isa Union{Symbol, AbstractString}, pairs)
    parts = [renames ? "$(plain_name(pair.second)) = $(spelled(plain_name(pair.first)))" : from_a_pair(pair) for pair in pairs]
    renames && return "`$verb` takes `new = old` pairs: rename($(join(parts, ", ")))"
    by === nothing || push!(parts, "by = $(shown_column(by))")
    return "`$verb` takes each new column by its name, with `=`: $verb($(join(parts, ", ")))"
end

"""One pair as god writes it, `total = total(col.revenue)`, with the dots for a function that god has no word for."""
function from_a_pair(pair::Pair)
    # `nrow => :n` counts the rows, and names no column.
    pair.first isa Function && return "$(plain_name(pair.second)) = $(gods_word(pair.first) == "row_count" ? "row_count()" : "...")"
    column, rest = plain_name(pair.first), pair.second
    how, target = rest isa Pair ? (rest.first, rest.second) : (rest, nothing)
    how isa Union{Symbol, AbstractString} && return "$(plain_name(how)) = $(spelled(column))"
    word = gods_word(how)
    named = target isa Union{Symbol, AbstractString} ? String(target) : word == "row_count" ? "rows" : "$(something(word, "new"))_$column"
    return "$named = $(word == "row_count" ? "row_count()" : word === nothing ? "..." : "$word($(spelled(column)))")"
end

# -- an argument by another library's name ------------------------------------------------

"""A value as its reader would write it in an example, or the dots."""
shown_value(value) = value isa Piece ? (value.column === nothing ? in_julia(value) : spelled(value.column)) :
    value isa Union{AbstractString, Number, Missing} ? repr(value) :
    value isa Union{AbstractVector, Tuple} ? "[$(join(map(shown_value, value), ", "))]" : "..."

"""A column named the way DataFrames.jl takes one, `:region` or `"region"`, or a list of them, spelled as god's."""
shown_column(value) = value isa Union{Symbol, AbstractString} ? spelled(String(value)) :
    value isa Pair ? "$(shown_column(value.first)) == $(shown_column(value.second))" :
    value isa Union{AbstractVector, Tuple} ?
        (length(value) == 1 ? shown_column(only(value)) : "[$(join(map(shown_column, value), ", "))]") : shown_value(value)
"""The same columns, one after another."""
one_by_one(value) = strip(shown_column(value), ['[', ']'])

const SURVIVORS = Dict(
    "left" => "The rows of this table all stay, which is what `join` does with nothing said",
    "inner" => "Keeping only the rows with a partner is unmatched = \"none\"",
    "outer" => "Keeping every row of both tables is unmatched = \"both\"",
    "right" => "Keeping every row of the other table is the same join, starting from the other table",
    "semi" => "Keeping the rows with a partner, and no column of the other table, is `keep(matching(other, by = ...))`",
    "anti" => "Keeping the rows with no partner is `keep(!matching(other, by = ...))`")

"""
Where the group goes that a function was given, `average(col.fee, by = col.vet)`. The verb is the reader's to choose, and a function does not
know which one it stands in: a `summarize` makes one row of each group, and takes no answer that each row has.
"""
function group_in_the_verb(word, given, group, named = ())
    shown(each) = each isa Union{Piece, Symbol} ? shown_column(each) : shown_value(each)
    # What the function takes stays in the line: without its `desc` the largest was the last (2026-12-28).
    kept = [[shown(each) for each in given]; ["$name = $(shown(each))" for (name, each) in pairs(named)]]
    own = "(answer = $word($(join(kept, ", "))), by = $(shown_column(group)))"
    says = "The group goes in the verb, beside the answer: `add$own`"
    word in ("rank", "running_total", "previous", "following", "rolling", "latest", "row_number") && return says
    return "$says gives it on every row, and `summarize$own` one row for each group"
end

"""What god calls an argument that another library has by the name `said`, or `nothing`."""
function gods_argument(verb, said::Symbol, value, columns)
    named = [shown_column(each) for each in columns if each isa Union{Piece, Symbol, AbstractString}]
    verb == "pick" && said in (:drop, :except, :exclude, :without, :omit, :remove) &&
        return "The columns to leave out go in `all_but`: pick(all_but($(one_by_one(value))))"
    if verb in ("sort", "rank")
        isempty(named) && (named = ["col.revenue"])
        up = said in (:asc, :ascending, :increasing)
        if up || said in (:rev, :reverse, :descending, :decreasing)
            down = value isa Union{AbstractVector{Bool}, Tuple{Vararg{Bool}}} && length(value) == length(named) ?
                BitVector(value) : fill(value !== false, length(named))
            up && (down = .!down)
            any(down) || return "Smallest first is what `$verb` does with nothing said: $(ordered(named, down, verb))"
            return "Largest first is `desc`: $(ordered(named, down, verb))"
        elseif said === :by && verb == "sort"
            value isa Function && return "It puts the rows in order by a column, so make that column first with `add`, and name it here"
            return "Its columns go in unnamed: sort($(one_by_one(value)))"
        end
    elseif verb in ("join", "matching")
        said === :on && return "The keys go in `by`: by = $(shown_column(value))"
        said in (:how, :kind) && return get(SURVIVORS, String(value), "Whose unmatched rows stay is `unmatched`: \"this\", \"none\" or \"both\"")
        said in (:makeunique, :renamecols, :suffix, :suffixes) &&
            return "Two columns of one name never arrive here, so rename one before the join: rename(new_name = col.old_name)"
    elseif verb == "lengthen"
        said === :variable_name && return "The column of names is `name`: name = $(shown_column(value))"
        said === :value_name && return "The column of values is `value`: value = $(shown_column(value))"
        said in (:id_vars, :id) && return "The columns that stay go in `all_but`: lengthen(all_but($(one_by_one(value))))"
    elseif verb == "widen"
        said === :fill && return "What an empty cell holds is missing = $(shown_value(value)). It needs `giving` beside it, " *
            "with the names of the columns that `widen` makes"
        # The cells are the second column, `widen(col.subject, col.mark, combine = maximum)`.
        said === :combine && return "What to do with several values in one cell goes in `value`: value = " *
            (gods_word(value) == "row_count" ? "row_count()" :
             "$(something(gods_word(value), "average"))($(length(named) > 1 ? named[2] : "col.value"))")
        said in (:names_from, :names) && return "The column that the new names come from is `name`: name = $(shown_column(value))"
        said in (:values_from, :values) && return "What fills the cells is `value`: value = $(shown_column(value))"
    elseif verb in ("take", "take_last")
        # `with_ties = false` was told `ties = true`, which puts in the rows that the reader wants out (2026-12-28).
        said in (:with_ties, :keep) && return "Rows level with the last one are " * (value in (true, "all") ? "`ties`: ties = true" : "left out with nothing said")
    elseif verb == "pick" && value isa Piece && value.column !== nothing
        return "It chooses columns by the names they have, and a new name is a step of its own: rename($said = $(shown_value(value)))"
    elseif verb == "keep"
        asked = value isa Union{AbstractVector, Tuple, AbstractSet} ?
            "is_in($(spelled(String(said))), $(shown_value(collect(value))))" : "$(spelled(String(said))) == $(shown_value(value))"
        # With a question before it, both go into one.
        both = isempty(columns) ? asked : "($(in_julia(first(columns)))) & ($asked)"
        return "One `=` names an argument, and `==` asks whether two values are the same: keep($both)"
    end
    return nothing
end

"""An argument that a verb does not take: what god calls it, or what the verb does take."""
function misfit(verb, takes, given, columns = ())
    said, value = first(given isa AbstractVector ? given : pairs(given))
    told = gods_argument(verb, said, value, columns)
    if told === nothing
        near = findfirst(each -> edits(String(each), String(said)) <= 2, takes)
        told = near !== nothing ? "Did you mean `$(takes[near])`?" :
            verb == "add_rows" ? "It takes the other table and nothing more" :
            isempty(takes) ? "It takes its columns one after another" : "It takes $(join(("`$each`" for each in takes), ", "))"
    end
    throw(GodError("`$verb` takes no argument called `$said`. $told"))
end

"""Anything after the first goes in by its name: `take(2, by = col.region)`."""
function by_name(verb, given, more)
    is_table(given) && verb in ("take", "take_last") && throw(GodError(
        "`$verb` is a step, and goes after the table and `|>`: `sales |> $verb($(shown_value(first(more))))`"))
    any(is_table, more) && throw(GodError(
        "`$verb` takes the other table alone, and goes after the first one and `|>`: `sales |> $verb(other, by = col.id)`"))
    says_whose(each) = verb == "join" && each isa AbstractString && each in ("this", "none", "both")
    keys = [each for each in more if !(each isa Bool || says_whose(each))]
    named = isempty(keys) ? String[] : ["by = $(shown_column(keys))"]
    append!(named, (each isa Bool ? "ties = $each" : "unmatched = $(repr(each))" for each in more if each isa Bool || says_whose(each)))
    what, shown = is_table(given) ? ("the other table", something(name_at_the_top(given), "other")) : ("a number of rows", shown_value(given))
    throw(GodError("`$verb` takes $what, and anything after it by name: $verb($shown, $(join(named, ", ")))"))
end

# -- a function that god does not have -------------------------------------------------------

# The verbs of DataFrames.jl, and how god says each.
const DATAFRAMES = Dict(
    :select => "pick", :select! => "pick", :subset => "keep", :subset! => "keep", :filter => "keep", :transform => "add",
    :transform! => "add", :combine => "summarize", :dropmissing => "drop_missing", :dropmissing! => "drop_missing",
    :unique! => "drop_duplicates", :sort! => "sort", :stack => "lengthen", :unstack => "widen", :leftjoin => "join",
    :innerjoin => "join", :outerjoin => "join", :rightjoin => "join", :append! => "add_rows")

# Its joins, which take two tables at once.
const JOINS = Dict(
    :leftjoin => "sales |> join(other, by = col.id)", :innerjoin => "sales |> join(other, by = col.id, unmatched = \"none\")",
    :outerjoin => "sales |> join(other, by = col.id, unmatched = \"both\")", :rightjoin => "other |> join(sales, by = col.id)",
    :semijoin => "sales |> keep(matching(other, by = col.id))", :antijoin => "sales |> keep(!matching(other, by = col.id))")

"""
What follows Julia's own "no method matching" where a function was handed a column of god's.

A word of god's was handed what it does not take, or a verb of DataFrames.jl was written as a
step, or a function that works on values was given a column, which has none until the pipeline
runs. `sort(:revenue)` and `select(:region)` have no column of god's in them, and are a step
all the same, because no table is there.
"""
function hint_method(io::IO, problem, _, named)
    f, given = problem.f, problem.args
    given isa Tuple || return
    plan = findfirst(each -> each isa Pipeline, given)
    # `eachrow(west)`: what has a step here is told it by a method of its own, in theirs.jl.
    plan === nothing || return print(io, "\n\n`$(called(given[plan]))` is a pipeline, which is a plan for a table and not the table. ",
        "`collect($(called(given[plan])))` makes the table")
    f isa AbstractString && return hint_text(io, given)
    # `keep(:pages > 200)`
    if f in (isless, +, -, *, /) && count(each -> each isa Symbol, given) == 1
        return hint_column(io, String(given[findfirst(each -> each isa Symbol, given)]))
    end
    # `sales |> first(3)`: Julia's own `first(3)` is 3, so a number is the step.
    f isa Integer && length(given) == 1 && is_table(only(given)) && return print(io, "\n\nThis step is the number $f. ",
        "The first $f rows of a table are `sales |> take($f)`, and the last ones `sales |> take_last($f)` after a `sort`")
    # The names stand in Julia's order by now, so no line is made of them.
    f isa AbstractVector{<:Union{AbstractString, Symbol}} && length(given) == 1 && is_table(only(given)) && return print(io,
        "\n\nThis step is a list of names, which Julia's own `sort` puts in order. A column is written with `col`, and the first ",
        "one decides first: `sales |> sort(col.region, col.revenue)`")
    f isa Union{Function, Type} || return hint_covered(io, f)
    # `rename(sales, sold = col.revenue)`. Julia says here what kind each argument is, and not what was given.
    given_names = map(first, collect(named))
    if !isempty(given) && first(given) isa AbstractDataFrame && !isempty(given_names) && all(is_table, given) &&
            (f === DataFrames.rename || f === Base.widen || f === Base.join && length(given) == 2 && issubset(given_names, (:by, :unmatched)))
        parts = [map(called, collect(given)[2:end]); ["$each = ..." for each in given_names]]
        return print(io, "\n\n`$(nameof(f))` is a step, and the table goes in front of it: `$(called(first(given))) |> $(nameof(f))($(join(parts, ", ")))`")
    end
    f === Base.join && !isempty(intersect((:by, :unmatched), given_names)) && return hint_join(io, given)
    word = nameof(f)
    f === DataFrames.nrow && isempty(given) && return print(io, "\n\nHow many rows there are is `row_count()`: `sales |> summarize(orders = row_count())`")
    if haskey(JOINS, word) && length(given) == 1 && is_table(only(given))
        return print(io, "\n\n`$word` works on two DataFrames, and god's step for it is `$(replace(JOINS[word], "other" => something(name_at_the_top(only(given)), "other")))`")
    end
    ours = haskey(DATAFRAMES, word) || haskey(SIGNATURES, word) || word === :groupby
    any(each -> each isa Union{Piece, Marker}, given) ||
        ours && !isempty(given) && all(each -> each isa Union{Symbol, Pair}, given) || return
    columns = [shown_column(each) for each in given if !is_table(each)]
    "..." in columns && (columns = ["..."])
    print(io, "\n\n")
    if word === :groupby
        print(io, "god has no step that makes groups. The groups go in the step that works on them, as `by`: ",
              "`sales |> summarize(orders = row_count(), by = $(shown_column([each for each in given if !is_table(each)])))`")
    elseif haskey(DATAFRAMES, word)
        verb = DATAFRAMES[word]
        # `combine(:revenue => sum => :total)` has all that the step needs.
        made = [verb == "keep" ? asked_of_a_pair(each) : from_a_pair(each) for each in given if each isa Pair]
        verb == "keep" && !isempty(made) && length(made) == length(given) && (columns = [length(made) == 1 ? only(made) : join(("($each)" for each in made), " & ")])
        print(io, "`$word` works on a DataFrame, and god's step for it is `$verb`: `sales |> $verb(",
              verb in ("pick", "keep", "sort", "drop_missing", "drop_duplicates") ? join(columns, ", ") :
              verb in ("add", "summarize") && !isempty(made) && length(made) == length(given) ? join(made, ", ") : "...", ")`")
    elseif haskey(SIGNATURES, word) && all(each -> each isa Symbol, given)
        # Julia says that `rev` was given, and not which way.
        down = word === :sort && :rev in map(first, collect(named)) ? ". Largest first is `desc = true` in it" : ""
        print(io, "In god a column is written `$(columns[1])` rather than `:$(given[1])`: `sales |> $word($(join(columns, ", ")))`$down")
    elseif word === :rename && !isempty(given) && all(each -> each isa Pair, given)
        print(io, from_dataframes(given, "rename"))
    elseif haskey(SIGNATURES, word)
        print(io, "god's `$word` is written `$(SIGNATURES[word])`")
    else
        plain = [match(r"^col\.(\w+)$", each) for each in columns]
        print(io, "`$word` works on values, and a column of a pipeline has none until the pipeline runs. ",
              isempty(plain) || nothing in plain ?
                  "Use one of god's functions, or `collect` the pipeline first and use `$word` on the table it makes" :
                  # `cumprod(col.pages)` and `band(col.pages)`, a function of the reader's own (2026-12-27).
                  "Where none of god's functions does it, let Julia make the column on the table first: `sales.answer = $word.($(join(("sales.$(each[1])" for each in plain), ", ")))`. " *
                  "With the dot `$word` is given one value after another, and without it the whole column")
    end
end

"""
`join(visits, by = col.region)`, where `visits` is a table and no `DataFrame`.

Julia's `join` makes one text from many, and it takes anything that can be gone through, so
only a `DataFrame` and a pipeline can be given to god's.
"""
function hint_join(io::IO, given)
    other = isempty(given) ? nothing : first(given)
    print(io, "\n\n", is_table(other) ?
        "god's `join` takes the other table as a `DataFrame`: `sales |> join(DataFrame(other), by = col.region)`" :
        "`join` needs another table, and this is $(handed(other))")
end

"""`sales |> join(visits)`, where Julia's own `join` has made a text of `visits`, and the text is the step."""
function hint_text(io::IO, given)
    length(given) == 1 && (is_table(only(given)) || only(given) isa Pipeline) || return
    print(io, "\n\nThis step is a text and not one of god's. Julia's own `join` makes a text of anything but a ",
          "`DataFrame` or a pipeline, so hand it the other table as one: `sales |> join(DataFrame(other), by = col.region)`")
end

"""`keep(revenue > 100)`, as R has it. Julia looks for a value called `revenue`."""
hint_undefined(io::IO, problem) = hint_column(io, String(problem.var))

"""Say how a column is written, where a table at the top has one of this name. For any other name there is nothing of god's to say."""
function hint_column(io::IO, column)
    for each in Base.invokelatest(names, Main; all = false)
        table = at_the_top(String(each))
        table isa AbstractDataFrame && column in names(table) || continue
        return print(io, "\n\n`$each` has a column called `$column`. In a step of god's it is written `$(spelled(column))`")
    end
end

"""`total = 5`, and then `total(col.revenue)`: a value has the name of one of god's words."""
function hint_covered(io::IO, value)
    names = filter(word -> isdefined(Main, word) && Base.invokelatest(getglobal, Main, word) === value, collect(keys(SIGNATURES)))
    length(names) == 1 || return
    word = only(names)
    print(io, "\n\n`$word` is a value of your own here, so it no longer means god's word. ",
          "Give yours another name, and bring god's word back with `$word = GrammarOfData.$word`")
end
