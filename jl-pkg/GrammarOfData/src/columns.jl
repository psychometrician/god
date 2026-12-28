# columns.jl: how Julia names a column, and what an expression made of one is.
#
# An expression is a piece of a sentence in the grammar's own words. Nothing here
# computes and nothing here checks: whether `[revenue]` exists and whether `total` may
# stand where it was written are the grammar's questions, answered once for every
# language.

"""A piece of a sentence, in the grammar's words."""
struct Piece
    text::String
    # The better spelling of its own negation, where it has one: `is not in`.
    negation::Union{Nothing, String}
    # The bare name, where this is nothing but a column. `pick`, `by` and `sort` take
    # names, and this is how they tell one without reading the text back.
    column::Union{Nothing, String}
    # The table that `matching` reads, which `keep` hands over with the pipeline.
    brings::Any
    # The two names, where this is one column `==` another: a key of a join.
    pair::Union{Nothing, Tuple{String, String}}
end

Piece(text; negation = nothing, column = nothing, brings = nothing, pair = nothing) =
    Piece(text, negation, column, brings, pair)

"""What `all_but` and `where` hand a verb: a word about the columns, and not a column."""
abstract type Marker end

struct Where <: Marker
    condition::Piece
    value::Union{Nothing, Piece}
    name::Union{Nothing, String}
end

struct AllBut <: Marker
    names::Vector{String}
    # What it was handed, where a part of it is a list or a question. The verb around it says the rest.
    given::Union{Nothing, Tuple}
end

AllBut(names) = AllBut(names, nothing)

"""
A choice of columns as the engine reads it where a value belongs, `where(kind == "number") * 2`. The engine answers with the
reader's own step put right.
"""
in_a_value(rule::Where) = Piece("(where $(rule.condition.text)$(rule.value === nothing ? "" : " as $(rule.value.text)"))")
function in_a_value(rule::AllBut)
    rule.given === nothing && return Piece("(all_but [$(join(rule.names, ", "))])")
    asked = length(rule.given) == 1 && asks_of_columns(only(rule.given)) ? only(rule.given) : nothing
    asked === nothing && throw(GodError("god writes a value here, and `$(repr(rule))` is a word about the columns"))
    return another_way(!asked)
end
in_a_value(value) = value

"""A question about the columns that was asked in the reader's own way, `r"^q"` or `Not(:id)`, for the engine to say so."""
another_way(asked::Piece) = Piece("another_way($(asked.text))")

# -- naming a column ---------------------------------------------------------------

struct Columns end

"""
    col.name

A column of the table that the pipeline is working on.

A name that is not one Julia word is written `col["unit cost"]`.

# Examples
```julia
using GrammarOfData, DataFrames
sales = DataFrame(region = ["West", "East"], revenue = [100, 120])
sales |> keep(col.revenue > 110)
```
"""
const col = Columns()

column_piece(name::AbstractString) = Piece("[$(bracket(name))]"; column = String(name))

Base.getproperty(::Columns, name::Symbol) = column_piece(String(name))
Base.getproperty(::Columns, name::AbstractString) = column_piece(name)
Base.getindex(::Columns, name::Union{AbstractString, Symbol}) = column_piece(String(name))
# Several names in the brackets are DataFrames.jl's way to choose columns, or to work across them.
function Base.getindex(::Columns, names::Union{AbstractVector{<:Union{AbstractString, Symbol}}, Tuple{Vararg{Union{AbstractString, Symbol}}}})
    each = map(String, collect(names))
    throw(GodError("`col[...]` takes the name of one column, and this is $(length(each)). Name each one, as in " *
        "`pick($(join(map(spelled, each), ", ")))`. An answer across them on each row takes `where`: " *
        "`total(where(is_in(name, $(join(map(repr, each), ", ")))))`"))
end
Base.show(io::IO, ::Columns) = print(io, "col: write col.name for a column")

"""
A name as one piece of a bracket, in quotes where a bare one cannot hold it.

A bare piece is trimmed, ends at `,` or `]`, and is a quoted name when it begins with
`"`. The engine's own printer follows the same rule.
"""
bracket(name::AbstractString) =
    name != strip(name) || any(in(",[]"), name) || startswith(name, '"') ? "\"$name\"" : String(name)

"""A column as a reader writes it: `col.region`, or `col["unit cost"]`."""
function spelled(name::AbstractString)
    bare = length(name) >= 2 && startswith(name, '"') && endswith(name, '"') ? name[2:prevind(name, end)] : name
    return Base.isidentifier(bare) ? "col.$bare" : "col[$(repr(String(bare)))]"
end

# A question that has words of its own in the text form and is a call here: `[code] starts with "a"`,
# `[price] is not missing`, `[shop] is in {"a", "b"}`. What stands in quotes is passed over.
const ASKED = Regex(
    raw"""(?(DEFINE)(?<held>\((?:[^()"]|"[^"]*"|(?&held))*\))(?<part>"[^"]*"|\[(?:"[^"]*"|[^\]"]*)\]|[\w.]*(?&held)|[\w.]+))""" *
    raw"""(?:"[^"]*"(*SKIP)(*F)|(?<left>(?&part)) (?:(?<how>starts with|ends with|contains) (?<right>(?&part))|""" *
    raw"""is (?<not>not )?(?:(?<gone>missing)|in \{(?<set>(?:"[^"]*"|[^}"])*)\})))""")

# One call in a pair of parentheses of its own, turned by a `!` or not: `(starts_with(name, "a"))`.
const ONE_CALL = r"\"[^\"]*\"(*SKIP)(*F)|(?<![\w.])\(((?:not |!)?[\w.]+(?<held>\((?:[^()\"]|\"[^\"]*\"|(?&held))*\)))\)"

function as_a_call(question)
    asked = match(ASKED, question)
    asked[:how] === nothing || return "$(replace(asked[:how], ' ' => '_'))($(asked[:left]), $(asked[:right]))"
    said = asked[:gone] === nothing ? "is_in($(asked[:left]), $(asked[:set]))" : "is_missing($(asked[:left]))"
    return asked[:not] === nothing ? said : "!$said"
end

"""An expression as its reader wrote it, near enough to be known again in a message."""
function in_julia(piece::Piece)
    asked = replace(bare(piece.text), ASKED => as_a_call)
    while (once = replace(asked, ONE_CALL => s"\1")) != asked
        asked = once
    end
    said = replace(asked, r"\"[^\"]*\"|\[(?:\"[^\"]*\"|[^\]\"]*)\]| is not | is |\bnot |\band\b|\bor\b" => part ->
        startswith(part, '"') ? part :
        startswith(part, '[') ? spelled(part[2:prevind(part, end)]) :
        part == " is not " ? " != " : part == " is " ? " == " : part == "not " ? "!" : part == "and" ? "&" : "|")
    return replace(said, "== in {" => "is in {")
end

# -- building -----------------------------------------------------------------------

function infix(left, word, right)
    left, right = as_a_length(left), as_a_length(right)
    # `name == ["q1", "q2"]`: one `==` asks about one value.
    word in ("is", "is not") && left isa Piece && in_a_list(right) && !isempty(right) && throw(GodError(
        "one `$(word == "is" ? "==" : "!=")` asks about one value, and this is a list of $(length(right)). Whether a value is one of them is `is_in`: " *
        "`$(word == "is" ? "" : "!")is_in($(shown_value(left)), " *
        "$(join((left.text == "name" && each isa Piece && each.column !== nothing ? repr(each.column) : shown_value(each) for each in in_order(right)), ", ")))`"))
    pair = word == "is" && left isa Piece && right isa Piece && left.column !== nothing && right.column !== nothing ?
        (left.column, right.column) : nothing
    return Piece("($(operand(left)) $word $(operand(right)))"; pair)
end

operand(value) = value isa Piece ? grouped(value.text) : written(value)

"""One argument of a function, without the pair of parentheses its operator put around it."""
argument(value) = value isa Piece ? bare(value.text) : written(value)

"""
A function of Julia's, or another package's, by its own name and with everything that the reader gave it.

The engine tells god's word for it, and only what it is handed can stand in the line it shows:
`round(col.price, digits = 1)` is told `round_to(col.price, 1)`.
"""
foreign(word, given...; named...) =
    Piece("$word($(join([map(carried, given)...; ["$name = $(carried(value))" for (name, value) in named]...], ", ")))")

"""What such a function was given, as the grammar writes it: a list as `c(...)`, and the dots for what no sentence can hold."""
carried(value) = "\"...\""
carried(value::Union{Piece, Real, AbstractString, AbstractChar, Missing, Nothing, Date, DateTime}) = argument(value)
carried(value::Symbol) = written(String(value))
carried(values::Union{AbstractVector, Tuple, AbstractSet}) = "c($(join(map(carried, in_order(values)), ", ")))"

"""
`text` without its outer pair of parentheses, where one pair holds the whole of it.

`([a] - [b]) / ([c] - [d])` keeps both of its pairs, and so does a quantifier, because
`any ... as ...` runs on to the end of what holds it. A name or a text value may hold a
parenthesis, so both are read past.
"""
function bare(text::AbstractString)
    (startswith(text, '(') && endswith(text, ')')) || return text
    depth, quoted, inside = 0, false, false
    for (place, letter) in pairs(text)
        if quoted
            quoted = letter != '"'
        elseif letter == '"'
            quoted = true
        elseif inside
            inside = letter != ']'
        elseif letter == '['
            inside = true
        elseif letter == '('
            depth += 1
        elseif letter == ')'
            depth -= 1
            depth == 0 || continue
            inner = text[2:prevind(text, end)]
            return place != lastindex(text) || startswith(inner, r"any |every ") ? text : String(inner)
        end
    end
    return text
end

"""A quantifier in parentheses wherever it is a part: it ends where the sentence ends."""
grouped(text::AbstractString) = startswith(text, r"any |every ") ? "($text)" : text

for (symbol, word) in ((:(==), "is"), (:(!=), "is not"), (:<, "<"), (:<=, "<="), (:>, ">"), (:>=, ">="),
                       (:&, "and"), (:|, "or"), (:+, "+"), (:-, "-"), (:*, "*"), (:/, "/"))
    @eval Base.$symbol(left::Piece, right::Piece) = infix(left, $word, right)
    @eval Base.$symbol(left::Piece, right) = infix(left, $word, right)
    @eval Base.$symbol(left, right::Piece) = infix(left, $word, right)
    # Julia answers these for `missing` and for anything at all, so without a line of
    # their own neither answer would be the one it chose.
    @eval Base.$symbol(left::Piece, right::Missing) = infix(left, $word, right)
    @eval Base.$symbol(left::Missing, right::Piece) = infix(left, $word, right)
end
# `where(kind == "number") * 2`, and `[col.q1, col.q2] > 3`: a choice of columns where one value belongs.
const OneValue = Union{Number, AbstractString, Date, DateTime}
for symbol in (:(==), :(!=), :<, :<=, :>, :>=, :&, :|, :+, :-, :*, :/)
    for (left, right) in ((Marker, Any), (Any, Marker), (Marker, Marker), (Marker, Piece), (Piece, Marker), (Marker, Missing), (Missing, Marker))
        @eval Base.$symbol(left::$left, right::$right) = $symbol(in_a_value(left), in_a_value(right))
    end
    symbol in (:&, :|, :+, :-, :*, :/) && continue
    @eval Base.$symbol(left::AbstractVector{<:Piece}, right::OneValue) = $symbol(Piece(written(left)), right)
    @eval Base.$symbol(left::OneValue, right::AbstractVector{<:Piece}) = $symbol(left, Piece(written(right)))
end
Base.:(==)(left::Marker, right::WeakRef) = in_a_value(left) == right
Base.:(==)(left::WeakRef, right::Marker) = left == in_a_value(right)
Base.broadcastable(rule::Marker) = Ref(rule)

Base.:(==)(left::Piece, right::WeakRef) = infix(left, "is", right)
Base.:(==)(left::WeakRef, right::Piece) = infix(left, "is", right)

Base.:!(piece::Piece) = piece.negation === nothing ?
    Piece("(not $(grouped(piece.text)))"; piece.brings) : Piece(piece.negation; piece.brings)
Base.:-(piece::Piece) = Piece("-$(piece.text)")
Base.:+(piece::Piece) = piece

# Julia's own spellings of a few of the grammar's words, read the way R's and Python's are.
Base.abs(piece::Piece) = Piece("absolute($(argument(piece)))")
Base.sqrt(piece::Piece) = Piece("square_root($(argument(piece)))")
Base.:^(number::Piece, exponent::Piece) = power(number, exponent)
Base.:^(number::Piece, exponent) = power(number, exponent)
Base.:^(number::Piece, exponent::Integer) = power(number, exponent)
Base.:^(number, exponent::Piece) = power(number, exponent)
Base.mod(number::Piece, divisor::Piece) = remainder(number, divisor)
Base.mod(number::Piece, divisor) = remainder(number, divisor)
Base.mod(number, divisor::Piece) = remainder(number, divisor)
# `fld` is the division that goes with `mod`: the whole number below, also under zero.
Base.fld(number::Piece, divisor::Piece) = round_below(number / divisor)
Base.fld(number::Piece, divisor) = round_below(number / divisor)
Base.fld(number, divisor::Piece) = round_below(number / divisor)

# `col.region in ["West", "East"]`, and `∉` through `!`.
for kind in (AbstractArray, Tuple, Set, AbstractRange, AbstractRange{<:Real}, AbstractUnitRange{<:Integer})
    @eval Base.in(piece::Piece, values::$kind) = is_in(piece, values)
end

# **`ismissing(col.cost)` would be `false`**, a plain answer about the piece and not
# about the column, and the pipeline would keep no row without a word.
Base.ismissing(piece::Piece) = is_missing(piece)
Base.ismissing(columns::Union{Marker, AbstractVector{<:Piece}}) = is_missing(columns)

# A dot in front of an operator is a habit from working on whole columns: `col.a .> 1`.
# One piece is one value to it, so the dotted line writes the same sentence.
Base.broadcastable(piece::Piece) = Ref(piece)

# Two pieces are the same one where they say the same. `==` builds a sentence, so what
# Julia keeps a dictionary by has to be said here.
Base.isequal(left::Piece, right::Piece) = left.text == right.text
Base.hash(piece::Piece, seed::UInt) = hash(piece.text, hash(:god_piece, seed))

Base.show(io::IO, piece::Piece) = print(io, "god expression: ", piece.text)
Base.show(io::IO, rule::Where) = print(io, "where(", in_julia(rule.condition),
    rule.value === nothing ? "" : ", " * in_julia(rule.value), rule.name === nothing ? "" : ", name = \"$(rule.name)\"", ")")
Base.show(io::IO, rule::AllBut) = print(io, "all_but(", isempty(rule.names) ? "..." : join(map(spelled, rule.names), ", "), ")")

# DataFrames.jl turns its own choice of columns round with `Not`, and polars with `~`.
Base.:!(rule::Where) = throw(GodError(
    "`!` turns a question round, and goes in front of the question: where($(in_julia(!rule.condition)))"))
Base.:!(rule::AllBut) = throw(GodError(isempty(rule.names) ?
    "`all_but` is every column but the ones in it, so what is left without it is their names" :
    "every column but these, turned round, is these: `$(join(map(spelled, rule.names), ", "))`"))

# -- text Julia made of a column ---------------------------------------------------

# **`"total: $(col.revenue)"` is made by Julia, once, before anything runs**, so it holds
# the column's name and none of its values. The name goes in between two marks nobody
# sees, and `written` refuses a text that has them. Printing to a screen has no marks.
const MARK = '\u2063'

Base.print(io::IO, piece::Piece) = print(io, piece.text)
Base.print(io::Base.GenericIOBuffer, piece::Piece) = print(io, MARK, piece.text, MARK)

function refuse_made_text(text::AbstractString)
    MARK in text || return
    pieces, columns = String[], 0
    for (place, part) in enumerate(split(text, MARK))
        if iseven(place)
            columns += 1
            named = match(r"^\[(\"[^\"]*\"|[^\[\]\"]*)\]$", part)
            push!(pieces, named === nothing ? "..." : spelled(named[1]))
        elseif !isempty(part)
            push!(pieces, '"' in part ? "..." : repr(String(part)))
        end
    end
    held = columns == 1 ? "a column in it is only its name in brackets, not its values" :
        "the columns in it are only their names in brackets, not their values"
    word = length(pieces) == 1 ? "to_text" : "join_text"
    dots = "..." in pieces ? ", with your own words where the dots are" : ""
    throw(GodError("Julia made this text itself, once, before the pipeline ran, so $held. " *
                   "The grammar's word for text made from each row is `$word`: `$word($(join(pieces, ", ")))`$dots"))
end

# -- a value, as the grammar writes it ---------------------------------------------

written(value::Piece) = value.text
written(rule::Marker) = in_a_value(rule).text
written(value::Bool) = value ? "yes" : "no"
written(::Union{Missing, Nothing}) = "missing"
written(value::Integer) = string(BigInt(value))
written(value::Date) = "to_date(\"$value\")"
written(value::Union{AbstractChar, Base.Enum}) = written(string(value))

function written(value::Real)
    number = Float64(value)
    isnan(number) && return "missing"
    isinf(number) && throw(GodError("god cannot write `$value` as a number"))
    isinteger(number) && return "$(BigInt(number)).0"
    short = plain_digits(number, 15)
    return parse(Float64, short) == number ? short : plain_digits(number, 17)
end

function written(value::DateTime)
    part = rstrip(lpad(millisecond(value), 3, '0'), '0')
    return "to_datetime(\"$(Dates.format(value, dateformat"yyyy-mm-dd HH:MM:SS"))$(isempty(part) ? "" : "." * part)\")"
end

function written(value::AbstractString)
    refuse_made_text(value)
    '"' in value && throw(GodError(
        "a text value cannot hold a double quote, because the grammar ends a text value at " *
        "the first one and has no escape. Replace the double quote in Julia before the pipeline"))
    return "\"$value\""
end

written(value::Symbol) = throw(GodError(
    "`:$value` is a name in Julia, and god writes a value here. A column is written `$(spelled(String(value)))`, " *
    "and a text goes in quotes: `\"$value\"`"))
written(value::Union{Period, Dates.CompoundPeriod}) = throw(GodError(
    "a length of time, $value, cannot be written into a sentence: the grammar has no value " *
    "for one. A date moved by whole days is `days_after`, and the days between two dates are `days_between`"))
written(::Columns) = throw(GodError("god writes a value here, and this is $BARE_COL"))

"""
What `summarize(n = row_count)` is told, a word of god's own that was handed over without its parentheses, or nothing
for anything else. It was answered here, and refused in R and in Python (2026-12-27).
"""
function no_parentheses(value)
    (value isa Function && parentmodule(value) === @__MODULE__) || return nothing
    word = String(nameof(value))
    return hasmethod(value, Tuple{}) ? "`$word` is a function, so it is written with its parentheses: `$word()`" :
           "`$word` is a function, and what it works on goes in its parentheses: `$word(...)`"
end

function written(value)
    alone = no_parentheses(value)
    alone === nothing || throw(GodError(alone))
    # `summarize(orders = nrow)` hands the function over, and the engine says god's word for it.
    value isa Function && Base.isidentifier(String(nameof(value))) && return "$(nameof(value))()"
    data = data_named(value)
    data === nothing || throw(GodError("god writes a value here, and this is $data"))
    # Several columns where one value belongs, which the engine has the `where` for.
    value isa Union{AbstractVector, Tuple} && length(value) > 1 && all(each -> each isa Piece && each.column !== nothing, value) &&
        return "[$(join((bracket(each.column) for each in value), ", "))]"
    value isa Union{AbstractArray, Tuple, AbstractSet} && throw(GodError(
        "god writes one value here, and this is a list of $(length(value)). " *
        "To ask whether a column holds one of several values, write `is_in(col.name, ...)`"))
    nameof(typeof(value)) === :ZonedDateTime && throw(GodError(
        "a date and a time in a time zone, $value, cannot be written into a sentence: the grammar's " *
        "times have no zone. god reads a column that has a zone in UTC, so beside one write the value in UTC: " *
        "`DateTime(value, UTC)`. Beside a column that has none, write it on that column's clock"))
    throw(GodError("god does not know how to write `$(shortened(repr(value)))` in a pipeline"))
end

"""
`number` in plain digits, with so many of them that count.

Julia writes large and small numbers as `1.0e-5`, and the grammar reads digits and at
most one point. R and Python take the same steps, so all three write one sentence.
"""
function plain_digits(number::Float64, count::Int)
    sign, digits, more, power = match(r"^(-?)(\d)\.?(\d*)e([+-]\d+)$",
                                      Printf.format(Printf.Format("%.$(count - 1)e"), number))
    said, point = digits * more, 1 + parse(Int, power)
    whole = point <= 0 ? "0" : rpad(first(said, point), point, '0')
    rest = rstrip(point <= 0 ? "0"^-point * said : chop(said; head = min(point, length(said)), tail = 0), '0')
    return isempty(rest) ? "$sign$whole" : "$sign$whole.$rest"
end

"""`col.day + Day(30)` goes on as the call that it is, and the engine says what the grammar has for it."""
as_a_length(value) = value
as_a_length(value::Period) = Piece("$(nameof(typeof(value)))($(Dates.value(value)))")

# -- what was given, for a message --------------------------------------------------

const BARE_COL = "`col` alone, with no column named after it. A column is written `col.revenue`"

shortened(text) = length(text) > 60 ? first(text, 57) * "..." : text

"""What a value is, said without printing it, where it is data that god never writes."""
function data_named(value)
    value isa Pipeline && return "a pipeline, which makes a whole table. A column is written `col.region`"
    is_table(value) && return "a whole table. A column of it is written `col.name`"
    value isa AbstractVector && !(eltype(value) <: Union{Piece, Marker}) && length(value) > 20 &&
        return "a column of a table, as its values. Name the column instead: `col.name`"
    return nothing
end

"""What a value is, in a few words, for a refusal that says what goes there."""
function handed(value)
    data = data_named(value)
    data === nothing || return first(split(data, '.'))
    value isa Columns && return "`col` alone"
    value isa Piece && return "`$(in_julia(value))`"
    value isa Bool && return value ? "yes" : "no"
    value isa Verb && return "the verb `$(value.name)`, a step of a pipeline"
    value isa AbstractMatrix && return "a matrix"
    value isa Union{AbstractArray, Tuple, AbstractSet} && return "a list of $(length(value))"
    value isa AbstractString && return "the text \"$(length(value) > 40 ? first(value, 37) * "..." : value)\""
    value isa Real && return "the number $value"
    value isa Symbol && return "the name `:$value`"
    value === nothing && return "nothing, `nothing`"
    value isa Function && return "the function `$(nameof(value))`"
    return string(typeof(value))
end

"""The column a place that takes names was given, written for a bracket."""
function name_of(value, seat::AbstractString)
    value isa Piece && value.column !== nothing && return bracket(value.column)
    value isa AbstractString && (refuse_made_text(value); return bracket(value))
    value isa Columns && throw(GodError("`$seat` names a column, and this is $BARE_COL"))
    value isa Symbol && throw(GodError(
        "`$seat` names a column, and in god a column is written `$(spelled(String(value)))` rather than `:$value`"))
    value isa Pair && throw(GodError(from_dataframes([value], seat)))
    # `sales |> pick` with no parentheses hands the verb the whole table.
    is_table(value) && throw(GodError(
        "`$seat` names a column, and this is a whole table. A verb is written with its parentheses, after the table " *
        "and `|>`: `sales |> $seat(col.region)`"))
    data = data_named(value)
    data === nothing || throw(GodError("`$seat` names a column, and this is $data"))
    if value isa Union{AbstractArray, Tuple, AbstractSet}
        # Every list of columns has gone to the engine by now, and one column goes in here.
        isempty(value) && throw(GodError("`$seat` needs the name of a column, and this is a list with nothing in it"))
        shown = [each isa Piece ? in_julia(each) : each isa AbstractString ? spelled(each) : "" for each in value]
        one = length(shown) == 1 && !isempty(only(shown)) ? ", with no list around it: `$(seat in ("name", "value") ? "$seat = " : "")$(only(shown))`" : ""
        throw(GodError("`$seat` takes one column$(isempty(one) ? ", and this is a list of $(length(value))" : one)"))
    end
    if value isa Piece
        value.text in ("name", "kind", "value") && throw(GodError(
            "`$seat` names a column, and `$(value.text)` alone is a word that goes inside `where`. " *
            "A column that is called $(value.text) is written `col.$(value.text)`"))
        throw(GodError("`$seat` names a column, and `$(in_julia(value))` is a computed value. " *
                       "Make it a column first with `add`, then name it here"))
    end
    value isa Verb && throw(GodError(
        "`$seat` names a column, and this is the verb `$(value.name)`, a step of a pipeline. " *
        "A step goes after `|>`, and a column is written `col.region`"))
    # No step does it for a `where` here, and the message says where one goes.
    value isa Where && throw(GodError(
        "`$seat` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, " *
        "`keep`, `rename` and `lengthen`"))
    value isa Marker && throw(GodError("`$seat` names a column, and `$(shortened(repr(value)))` is not a column name"))
    chosen = told_of_a_choice(value, seat)
    chosen === nothing || throw(GodError("`$seat` names a column, and `$(first(chosen))` is not a column name. $(last(chosen))"))
    throw(GodError("`$seat` names a column, and `$(shortened(repr(value)))` is $(typeof(value)), not a column name"))
end
