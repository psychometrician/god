# habits.jl: what a reader's hands write from Julia and DataFrames.jl, told in god's words.
#
# **A refusal here changes no answer.** Each of these was an error before, from Julia
# itself, that named a method and never said what god calls the same thing.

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
            return "`$verb` takes `new = old` pairs: $(verb == "rename" ? "rename" : "rename")($(plain_name(how)) = $(spelled(column)))"
        return "`$verb` takes named columns: $verb(total = total(col.revenue))"
    end
    said = String(nameof(how))
    word = get(GODS_WORD, said, nothing)
    named = target isa Union{Symbol, AbstractString} ? String(target) : "$(column)_$(something(word, "new"))"
    answer = word == "row_count" ? "row_count()" : "$(something(word, "..."))($(spelled(column)))"
    return "`$verb` takes each new column by its name, with `=`: $verb($named = $answer)"
end

# Julia's functions that god has another word for. Each would fail by going through a
# column's values, which are not here, or by having no way to work on a piece.
julias_own(word, example) = throw(GodError(
    "`$word` is Julia's own, and works on values rather than on a column of a pipeline. god's is `$example`"))

for (home, word, example) in (
        (Base, :sum, "total(col.revenue)"),
        (Base, :maximum, "largest(col.revenue)"),
        (Base, :minimum, "smallest(col.revenue)"),
        (Statistics, :mean, "average(col.revenue)"),
        (Statistics, :std, "standard_deviation(col.revenue)"),
        (Base, :count, "row_count()"),
        (Base, :unique, "unique_count(col.region)"),
        (Base, :cumsum, "running_total(col.revenue)"),
        (Base, :round, "round_to(col.revenue, 2)"),
        (Base, :floor, "round_below(col.revenue)"),
        (Base, :ceil, "round_above(col.revenue)"),
        (Base, :trunc, "round_below(col.revenue)"),
        (Base, :sqrt, "square_root(col.revenue)"),
        (Base, :log10, "log(col.revenue, 10)"),
        (Base, :log2, "log(col.revenue, 2)"),
        (Base, :uppercase, "upper(col.region)"),
        (Base, :lowercase, "lower(col.region)"),
        (Base, :strip, "trim(col.region)"),
        (Base, :length, "characters(col.region)"),
        (Base, :isnothing, "is_missing(col.cost)"),
        (Dates, :dayofweek, "weekday(col.ordered_on)"),
    )
    @eval $home.$word(::Piece; how...) = julias_own($(String(word)), $example)
end
for (home, word, example) in (
        (Statistics, :quantile, "percentile(col.revenue, 90)"),
        (Base, :split, "split_text(col.region, \"-\", 1)"),
        (Base, :startswith, "starts_with(col.region, \"W\")"),
        (Base, :endswith, "ends_with(col.region, \"t\")"),
        (Base, :max, "when(col.revenue > col.cost, col.revenue, otherwise = col.cost)"),
        (Base, :min, "when(col.revenue < col.cost, col.revenue, otherwise = col.cost)"),
        (Base, :rem, "remainder(col.revenue, 7)"),
        (Base, :div, "round_below(col.revenue / 7)"),
        (Base, :(//), "col.revenue / 7"),
    )
    @eval $home.$word(::Piece, second; how...) = julias_own($(String(word)), $example)
end
for (home, word, example) in (
        (Base, :occursin, "contains(col.region, \"es\")"),
        (Base, :max, "when(col.revenue > col.cost, col.revenue, otherwise = col.cost)"),
        (Base, :min, "when(col.revenue < col.cost, col.revenue, otherwise = col.cost)"),
        (Base, :rem, "remainder(col.revenue, 7)"),
        (Base, :div, "round_below(col.revenue / 7)"),
        (Base, :(//), "col.revenue / 7"),
    )
    @eval $home.$word(first, ::Piece) = julias_own($(String(word)), $example)
    @eval $home.$word(::Piece, ::Piece) = julias_own($(String(word)), $example)
end
# What Julia answers for `missing` and for a pair needs a line of its own beside those.
for (word, sign) in ((:max, ">"), (:min, "<"))
    example = "when(col.revenue $sign col.cost, col.revenue, otherwise = col.cost)"
    @eval Base.$word(::Piece, ::Missing) = julias_own($(String(word)), $example)
    @eval Base.$word(::Missing, ::Piece) = julias_own($(String(word)), $example)
end
Base.replace(::Piece, ::Pair...; how...) = julias_own("replace", "replace_text(col.region, \"West\", \"W\")")
Base.coalesce(::Piece, others...) = julias_own("coalesce", "first_present(col.cost, 0)")
Base.ifelse(::Piece, _, _) = julias_own("ifelse", "when(col.revenue > 100, \"large\", otherwise = \"small\")")

Base.iterate(::Piece, _...) = throw(GodError(
    "a column of a pipeline has no values to go through: it is a part of a sentence, and the values are in the table. " *
    "One answer from all of them is `total(col.revenue)`, `average(col.revenue)` or another of god's words"))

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
