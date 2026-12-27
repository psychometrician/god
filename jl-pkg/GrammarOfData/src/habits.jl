# habits.jl: what a reader's hands write from Julia and DataFrames.jl, told in god's words.
#
# **A refusal here changes no answer.** Each of these was an error before, from Julia
# itself, that named a method and never said what god calls the same thing.

# -- Julia's functions --------------------------------------------------------------

# **Julia's own function goes into the sentence by its own name**, and the engine answers with
# god's: `maximum(col.revenue)` is told `largest(col.revenue)`. What several languages call each
# of god's words is written down once, in the engine, and the example has the reader's column in it.
for (home, words) in (
        Base => (:sum, :maximum, :minimum, :count, :unique, :cumsum, :log2, :log10, :uppercase, :lowercase,
                 :strip, :length, :isnothing),
        Statistics => (:mean, :std, :var), Dates => (:dayofweek, :quarterofyear)), word in words
    @eval $home.$word(column::Piece; how...) = called($(String(word)), column)
end
for (home, words) in (Base => (:split, :startswith, :endswith), Statistics => (:quantile,)), word in words
    @eval $home.$word(column::Piece, second; how...) = called($(String(word)), column, second)
end
for word in (:max, :min, :rem, :div)
    @eval Base.$word(left::Piece, right::Piece) = called($(String(word)), left, right)
    @eval Base.$word(left::Piece, right) = called($(String(word)), left, right)
    @eval Base.$word(left, right::Piece) = called($(String(word)), left, right)
end
# What Julia answers for `missing` needs a line of its own beside those.
for word in (:max, :min)
    @eval Base.$word(left::Piece, right::Missing) = called($(String(word)), left, right)
    @eval Base.$word(left::Missing, right::Piece) = called($(String(word)), left, right)
end
Base.occursin(text::Union{AbstractString, AbstractChar}, column::Piece) = called("occursin", string(text), column)
Base.round(column::Piece; digits = 0, how...) = called("round", column, digits)
for word in (:floor, :ceil, :trunc)
    @eval Base.$word(column::Piece; how...) = called($(String(word)), column)
end
# `floor(Int, x)`: a number here is one kind, so there is nothing to choose.
for word in (:round, :floor, :ceil, :trunc)
    @eval Base.$word(::Type{<:Real}, column::Piece; how...) = $word(column; how...)
end
Base.replace(column::Piece, pairs::Pair...; how...) =
    length(pairs) == 1 && all(each -> each isa AbstractString, only(pairs)) ?
        called("replace", column, only(pairs)...) : called("replace", column)
Base.coalesce(column::Piece, others...) = called("coalesce", column, others...)
Base.ifelse(question::Piece, yes, no) = called("ifelse", question, yes, no)
Base.parse(::Type{<:Real}, column::Piece; how...) = called("parse", column)
Base.tryparse(::Type{<:Real}, column::Piece; how...) = called("parse", column)
for word in (:Date, :DateTime)
    @eval Dates.$word(column::Piece) = called($(String(word)), column)
    @eval Dates.$word(column::Piece, pattern::AbstractString; how...) = called($(String(word)), column, pattern)
    # A `DateFormat` keeps the text it was made from only in how it is shown.
    @eval Dates.$word(column::Piece, pattern::DateFormat) = called($(String(word)), column, split(repr(pattern), '"')[2])
end

Base.:(//)(left::Piece, right::Union{Piece, Number}) = a_fraction(left, right)
Base.:(//)(left::Number, right::Piece) = a_fraction(left, right)
a_fraction(left, right) = throw(GodError(
    "`//` makes a fraction in Julia, and god has one kind of number, which `/` divides: $(shown_value(left)) / $(shown_value(right))"))

Base.skipmissing(column::Piece) = throw(GodError(
    "god's answers pass over the missing values without being told, so the column goes in alone: average($(shown_value(column)))"))

Base.iterate(::Piece, _...) = throw(GodError(
    "a column of a pipeline has no values to go through: it is a part of a sentence, and the values are in the table. " *
    "One answer from all of them is `total(col.revenue)`, `average(col.revenue)` or another of god's words"))

# `sales |> unique(col.region)` and `sales |> filter(col.revenue > 100)` hand the rows to an
# expression, and Julia would say that it is not callable.
(piece::Piece)(_...) = throw(GodError(
    "`$(in_julia(piece))` is a part of a step and not a step. A step is a verb with its parts inside, as in " *
    "`sales |> keep(col.revenue > 100)` or `sales |> drop_duplicates(col.region)`"))

# Python's pipe. The method is on the right side alone: with one on the left too, a step of
# god's before a plot of gog's would be ambiguous between the two packages, and neither
# would be heard.
Base.:>>(::Any, verb::Verb) = throw(GodError(
    "in Julia the pipe is `|>`, and `>>` is Python's: `sales |> $(verb.name)(...)`"))

"""Julia's `&&`, `||`, `? :`, `if` and `1 < x < 3` ask for a plain true or false, and are Julia's to refuse."""
function hint_and(io::IO, problem)
    problem isa TypeError && problem.expected === Bool && problem.got isa Piece || return
    print(io, "\n\ngod joins two questions with `&` and `|`, each question in its own parentheses: ",
          "keep((col.revenue > 100) & (col.revenue < 300)). ",
          "An answer that depends on a question is `when(col.revenue > 100, \"large\", otherwise = \"small\")`.")
end

# -- DataFrames.jl's `source => function => target` ------------------------------------

const GODS_WORD = Dict(
    "sum" => "total", "mean" => "average", "median" => "median", "maximum" => "largest", "minimum" => "smallest",
    "std" => "standard_deviation", "length" => "row_count", "nrow" => "row_count", "first" => "first", "last" => "last")

plain_name(value) = value isa Piece ? something(value.column, "column") : value isa Union{Symbol, AbstractString} ? String(value) : "column"

"""`:revenue => sum => :total`, the way DataFrames.jl writes a step, in god's words."""
function from_dataframes(pair::Pair, verb)
    verb in ("add", "summarize", "rename") || return "`$verb` names a column, and in god a column is written `col.revenue`"
    column, rest = plain_name(pair.first), pair.second
    how, target = rest isa Pair ? (rest.first, rest.second) : (rest, nothing)
    if verb == "rename" || !(how isa Function)
        how isa Union{Symbol, AbstractString} &&
            return "`$verb` takes `new = old` pairs: rename($(plain_name(how)) = $(spelled(column)))"
        return "`$verb` takes named columns: $verb(total = total(col.revenue))"
    end
    said = String(nameof(how))
    word = get(GODS_WORD, said, nothing)
    named = target isa Union{Symbol, AbstractString} ? String(target) : "$(column)_$(something(word, "new"))"
    answer = word == "row_count" ? "row_count()" : "$(something(word, "..."))($(spelled(column)))"
    return "`$verb` takes each new column by its name, with `=`: $verb($named = $answer)"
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
    "right" => "Keeping every row of the other table is this join with the two tables the other way round",
    "semi" => "Keeping the rows with a partner, and no column of the other table, is `keep(matching(other, by = ...))`",
    "anti" => "Keeping the rows with no partner is `keep(!matching(other, by = ...))`")

"""What god calls an argument that another library has by the name `said`, or `nothing`."""
function gods_argument(verb, said::Symbol, value, columns)
    named = [shown_column(each) for each in columns if each isa Union{Piece, Symbol, AbstractString}]
    if verb in ("sort", "rank")
        isempty(named) && (named = ["col.revenue"])
        if said in (:rev, :reverse, :descending, :decreasing, :ascending)
            down = value isa Union{AbstractVector{Bool}, Tuple{Vararg{Bool}}} && length(value) == length(named) ?
                BitVector(value) : fill(value !== false, length(named))
            said === :ascending && (down = .!down)
            any(down) || return "Smallest first is what `$verb` does with nothing said"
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
        said === :fill && return "What an empty cell holds is `missing`, and `giving` names the columns it makes: " *
            "missing = $(shown_value(value)), giving = [col.q1, col.q2]"
        said === :combine && return "What to do with several values in one cell goes in `value`: value = average(col.mark)"
        said in (:names_from, :names) && return "The column that the new names come from is `name`: name = $(shown_column(value))"
        said in (:values_from, :values) && return "What fills the cells is `value`: value = $(shown_column(value))"
    elseif verb in ("take", "take_last")
        said in (:with_ties, :keep) && return "Rows level with the last one are `ties`: ties = true"
    elseif verb == "pick" && value isa Piece && value.column !== nothing
        return "It chooses columns by the names they have, and a new name is a step of its own: rename($said = $(shown_value(value)))"
    elseif verb == "keep"
        asked = value isa Union{AbstractVector, Tuple, AbstractSet} ?
            "is_in($(spelled(String(said))), $(shown_value(collect(value))))" : "$(spelled(String(said))) == $(shown_value(value))"
        return "One `=` names an argument, and `==` asks whether two values are the same: keep($asked)"
    end
    return nothing
end

"""An argument that a verb does not take: what god calls it, or what the verb does take."""
function misfit(verb, takes, given, columns = ())
    said, value = first(pairs(given))
    told = gods_argument(verb, said, value, columns)
    if told === nothing
        near = findfirst(each -> edits(String(each), String(said)) <= 2, takes)
        told = near !== nothing ? "Did you mean `$(takes[near])`?" :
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
    what, shown = is_table(given) ? ("the other table", "other") : ("a number of rows", shown_value(given))
    throw(GodError("`$verb` takes $what, and anything after it by name: $verb($shown, $(join(named, ", ")))"))
end

# -- a function that god does not have -------------------------------------------------------

# The verbs of DataFrames.jl, and how god says each.
const DATAFRAMES = Dict(
    :select => "pick", :select! => "pick", :subset => "keep", :subset! => "keep", :filter => "keep", :transform => "add",
    :transform! => "add", :combine => "summarize", :dropmissing => "drop_missing", :dropmissing! => "drop_missing",
    :unique! => "drop_duplicates", :sort! => "sort", :stack => "lengthen", :unstack => "widen", :leftjoin => "join",
    :innerjoin => "join", :outerjoin => "join", :rightjoin => "join", :append! => "add_rows")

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
    f isa AbstractString && return hint_text(io, given)
    f isa Union{Function, Type} || return hint_covered(io, f)
    f === Base.join && !isempty(intersect((:by, :unmatched), map(first, collect(named)))) && return hint_join(io, given)
    word = nameof(f)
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
        print(io, "`$word` works on a DataFrame, and god's step for it is `$verb`: `sales |> $verb(",
              verb in ("pick", "keep", "sort", "drop_missing", "drop_duplicates") ? join(columns, ", ") : "...", ")`")
    elseif haskey(SIGNATURES, word) && all(each -> each isa Symbol, given)
        print(io, "In god a column is written `$(columns[1])` rather than `:$(given[1])`: `sales |> $word($(join(columns, ", ")))`")
    elseif haskey(SIGNATURES, word) && :by in map(first, collect(named))
        print(io, "The groups go in the step, beside the answer: ",
              "`summarize(answer = $word($(join(columns, ", "))), by = col.region)`")
    elseif haskey(SIGNATURES, word)
        print(io, "god's `$word` is written `$(SIGNATURES[word])`")
    else
        print(io, "`$word` works on values, and a column of a pipeline has none until the pipeline runs. ",
              "Use one of god's functions, or `collect` the pipeline first and use `$word` on the table it makes")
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

"""`total = 5`, and then `total(col.revenue)`: a value has the name of one of god's words."""
function hint_covered(io::IO, value)
    names = filter(word -> isdefined(Main, word) && Base.invokelatest(getglobal, Main, word) === value, collect(keys(SIGNATURES)))
    length(names) == 1 || return
    word = only(names)
    print(io, "\n\n`$word` is a value of your own here, so it no longer means god's word. ",
          "Give yours another name, and bring god's word back with `$word = GrammarOfData.$word`")
end
