# The Julia package's own tests.
#
#     julia --project=jl-pkg/GrammarOfData jl-pkg/GrammarOfData/test/runtests.jl
#
# What a sentence means is tested in the engine, and `parity/julia.py` holds this package
# to Python's answers over the whole corpus. What is here is what only Julia can get wrong:
# how a table is read, how a sentence is written, and what a mistake is told.

using Test
using DataFrames, Dates, LinearAlgebra, Statistics
using GrammarOfData
using Pkg: Artifacts
const G = GrammarOfData

sales = DataFrame(region = ["West", "East", "West", "East"], product = ["Widget", "Gadget", "Widget", "Gizmo"],
                  revenue = [100, 120, 150, 90], cost = [40, missing, 60, 30])
products = DataFrame(product = ["Widget", "Gadget"], maker = ["Acme", "Globex"])

written(plan) = G.sentence_of(plan)
"""What a refusal says, or an error where nothing was refused."""
function told(act)
    try
        act()
    catch refusal
        refusal isa GodError || rethrow()
        return refusal.msg
    end
    error("nothing was refused")
end

const DuckDB, DBInterface = G.DuckDB, G.DBInterface

# A Databricks connection as the package ODBC gives one. It keeps what it was asked and refuses what
# Spark would, and what it says of a failed query it keeps to itself, as that package does of a long message.
module ODBC
using Main: DBInterface
module API
const SAID = Ref("")
getinfostring(_, _) = "Spark"
sqlwcharsize() = UInt16
gettype(_) = 3
getptr(question) = question
function SQLGetDiagRec(_, _, _, _, _, room, _)
    letters = transcode(UInt16, SAID[])
    room[1:length(letters)] = letters
    return 1
end
end
struct Connection <: DBInterface.Connection
    dbc::Nothing
    dsn::String
    cursorstmt::Nothing
end
Connection(dsn = "Driver=Databricks") = Connection(nothing, dsn, nothing)
const ASKED = String[]
function DBInterface.execute(::Connection, sql::AbstractString; iterate_rows = false)
    push!(ASKED, sql)
    refused(name, said) = (API.SAID[] = "[Databricks][Hardy] (80) Error running query: [$name] org.apache.spark.AnyException: [$name] $said SQLSTATE: 42P01\n\tat org.apache.spark.Step"; error(""))
    occursin("nowhere", sql) && refused("TABLE_OR_VIEW_NOT_FOUND", "It cannot be found.")
    occursin("raise", sql) && (API.SAID[] = "[Databricks][Hardy] (35) Error from server: java.lang.RuntimeException: illegal: `to_number(col.region)` met the text \"West\" SQLSTATE: P0001\n\tat org.apache.spark.Step"; error(""))
    occursin('"', sql) && refused("PARSE_SYNTAX_ERROR", "Syntax error at or near '\"'.")
    return (region = ["West", "East"], units = [1, missing], price = [3 // 2, missing], paid = [true, missing])
end
end

# A time with a zone as the package TimeZones writes one, small enough to be here.
module Zones
using Dates
struct Zone
    name::String
    behind::Hour
end
Base.print(io::IO, zone::Zone) = print(io, zone.name)
const CHICAGO, UTC = Zone("America/Chicago", Hour(6)), Zone("UTC", Hour(0))
struct ZonedDateTime
    shown::DateTime
    zone::Zone
end
timezone(moment::ZonedDateTime) = moment.zone
Dates.DateTime(moment::ZonedDateTime) = moment.shown
Dates.DateTime(moment::ZonedDateTime, ::Zone) = moment.shown + moment.zone.behind
end

@testset "GrammarOfData" begin

# A few sentences run while the package is compiled, and a session starts with none of what
# they held: a connection and a library of another process.
@testset "nothing is held before the first sentence" begin
    @test G.CONNECTION[] === nothing && !G.ANY_ORDER[] && G.IN_USE[] === nothing
    @test all(isempty, (G.ANSWERED, G.LOADED, G.CHECKED))
end

@testset "a sentence as text" begin
    @test run("sales then keep where [revenue] > 100 then pick [region]") == DataFrame(region = ["East", "West"])
    inside(orders) = run("orders then take 1"; orders)
    @test nrow(inside(sales)) == 1
    @test occursin("Did you mean `sales`?", told(() -> run("slaes then take 1")))
    @test occursin("--echo", read(`echo --echo`, String))
    @test success(run(`true`))
    @test occursin("filter", show_as("sales then keep where [revenue] > 100"))
    @test startswith(show_steps("sales then take 1").svg, "<svg")
end

@testset "a sentence from the verbs" begin
    plan = sales |> keep(col.region == "West") |> add(margin = col.revenue - col.cost) |> sort(col.margin, desc = true)
    @test written(plan) == """
        sales
          then keep where ([region] is "West")
          then add [margin] as ([revenue] - [cost])
          then sort [margin] descending"""
    @test collect(plan).margin == [90, 60]
    @test DataFrame(plan) == collect(plan)
    @test show_as(plan, "god") isa AbstractString
    # A table with no name at the top level still answers.
    unnamed(t) = t |> take(1) |> collect
    @test nrow(unnamed(copy(sales))) == 1
    twice(a, b) = a |> join(b, by = col.product) |> collect
    @test names(twice(copy(sales), copy(products))) == ["region", "product", "revenue", "cost", "maker"]
end

@testset "a pipeline answers from the table it was built from" begin
    orders = DataFrame(n = [1, 2, 3])
    plan = orders |> summarize(t = total(col.n))
    orders.n[1] = 100
    orders.extra = [1, 1, 1]
    @test collect(plan).t == [6]
end

@testset "several tasks each get the answer from their own table" begin
    their_own(number) = let sales = DataFrame(revenue = 1000number .+ (1:50))
        all(collect(sales |> summarize(t = total(col.revenue))).t == [sum(sales.revenue)] for _ in 1:20)
    end
    @test all(fetch.([Threads.@spawn their_own($number) for number in 1:8]))
end

@testset "columns and expressions" begin
    @test written(sales |> pick(col["unit cost"], col."a, b")) == "sales\n  then pick [unit cost, \"a, b\"]"
    @test written(sales |> add(var"unit cost" = col.cost)) == "sales\n  then add [unit cost] as [cost]"
    for (piece, text) in (
            col.a == missing => "([a] is missing)", missing != col.a => "(missing is not [a])",
            !is_missing(col.a) => "([a] is not missing)", ismissing(col.a) => "([a] is missing)",
            (col.a .> 1) .& (col.b .< 2) => "(([a] > 1) and ([b] < 2))",
            2col.a + 1 => "((2 * [a]) + 1)", -col.a => "-[a]", col.a^2 => "power([a], 2)",
            (col.a in ["x", "y"]) => "([a] is in {\"x\", \"y\"})", (col.a ∉ (1, 2)) => "([a] is not in {1, 2})",
            (col.a in 1:3) => "([a] is in {1, 2, 3})", is_in(col.a, Set(["b", "a"])) => "([a] is in {\"a\", \"b\"})",
            sqrt(col.a) => "square_root([a])", mod(col.a, 3) => "remainder([a], 3)", fld(col.a, 3) => "round_below([a] / 3)", fld(col.a, col.b - 1) => "round_below([a] / ([b] - 1))", log(10, col.a) => "log([a], 10)", log(col.a, base = 10) => "log([a], 10)",
            round_below(col.a / 7) => "round_below([a] / 7)", previous(col.a, how_far = 2) => "previous([a], 2)",
            to_date(col.a, order = "day first") => "to_date([a], \"day first\")",
            where_any(kind == "number", value > 3) & (col.b > 1) => "((any (kind is \"number\") as (value > 3)) and ([b] > 1))")
        @test piece.text == text
    end
    for (value, text) in (0.1 => "0.1", 0.1 + 0.2 => "0.30000000000000004", 1e-12 => "0.000000000001", 1.0 => "1.0",
                          1e20 => "100000000000000000000.0", 123456.789 => "123456.789", -2.5 => "-2.5", 1 // 4 => "0.25",
                          NaN => "missing", nothing => "missing", true => "yes", 0xff => "255",
                          Date(2026, 1, 15) => "to_date(\"2026-01-15\")",
                          DateTime(2026, 1, 15, 14, 30, 0, 250) => "to_datetime(\"2026-01-15 14:30:00.25\")")
        @test G.written(value) == text
    end
end

# gog draws from a pipeline and reads a column by these names. A name that moved here would
# break a plot there and nothing in this suite. That the two draw together is tested there.
@testset "what gog reads of god, by name" begin
    @test nameof(G) === :GrammarOfData && col isa G.Columns
    @test col.gdp isa G.Piece && col["unit cost"].column == "unit cost"
    @test (col.a + 1).column === nothing
    plan = sales |> take(1)
    @test plan isa G.Pipeline && collect(plan) isa DataFrame
    @test G.median === median && median(col.a) isa G.Piece
end

@testset "Julia's own words still do Julia's work" begin
    @test sort([3, 1, 2]) == [1, 2, 3]
    @test first([3, 1]) == 3 && last("abc") == 'c' && join(["a", "b"], "-") == "a-b"
    @test widen(Int32) == Int64 && log(1) == 0 && contains("abc", "b") && collect(1:3) == [1, 2, 3]
    @test year(Date(2026)) == 2026 && median([1, 2, 3]) == 2 && rank([1 0; 0 1]) == 2
    @test names(rename(sales, :region => :area))[1] == "area"
    # Another pair of methods with no better one between them would be an error for the reader.
    ours = filter(pair -> any(m -> m.module === G, pair), detect_ambiguities(G))
    @test all(pair -> any(m -> m.name === :in, pair), ours)
end

@testset "what a mistake is told" begin
    for (act, words) in (
            (() -> keep(:region == "West")) => "Julia answered this one itself, `false`",
            (() -> keep(col.region === missing)) => "is_missing(col.region)",
            (() -> when(:score == 90, "A")) => "Julia answered this one itself, `false`",
            (() -> collect(sales |> add(k = when(col.revenue > 100, "big")))) => "To leave the rows that match nothing empty: `when(col.revenue > 100, \"big\", otherwise = missing)`",
            (() -> collect(sales |> add(k = when(col.revenue > 100, "big", "small")))) => "`otherwise` says so: `when(col.revenue > 100, \"big\", otherwise = \"small\")`",
            (() -> collect(sales |> add(k = when(col.revenue > 100)))) => "each question `when` asks needs the answer that goes with it",
            (() -> pick(:region)) => "`col.region` rather than `:region`",
            (() -> sales >> keep(col.revenue > 100)) => "`sales |> keep(...)`",
            (() -> sales |> keep(col.revenue > 100) >> take(1)) => "`sales |> take(...)`",
            (() -> sales |> take(1) |> collect |> (t -> t >> sort(col.revenue))) => "`sales |> sort(...)`",
            (() -> sales |> pick) => "`sales |> pick(col.region)`",
            (() -> collect(sales |> pick([col.region, col.cost]))) => "`pick(col.region, col.cost)`",
            (() -> collect(sales |> pick(-col.cost))) => "`pick(all_but(col.cost))`",
            (() -> summarize(:revenue => sum => :sold)) => "summarize(sold = total(col.revenue))",
            (() -> summarize(:revenue => sum => :sold, :cost => mean, nrow => :n, by = :region)) =>
                "summarize(sold = total(col.revenue), average_cost = average(col.cost), n = row_count(), by = col.region)",
            (() -> summarize(:revenue => mean ∘ skipmissing => :usual, :region => (length ∘ unique) => :places)) =>
                "summarize(usual = average(col.revenue), places = unique_count(col.region))",
            (() -> pick(:region => :area)) => "a column is written `col.region`",
            (() -> collect(sales |> pick(Not(:region)))) => "god's word for every column but these is `all_but`: `pick(all_but(col.region))`",
            (() -> collect(sales |> pick(Not([:region, :cost])))) => "`pick(all_but(col.region, col.cost))`",
            (() -> pick(Between(:region, :cost))) => "no way to say \"from this column to that one\"", (() -> pick(col.region, :)) => "puts `region` first",
            (() -> collect(sales |> pick(r"^re"))) => "`pick(where(starts_with(name, \"re\")))`", (() -> summarize(n = row_count(), by = r"^re")) => "`by` takes columns by name, one after another",
            (() -> collect(sales |> keep(isequal(col.region, "West")))) => "`col.region == \"West\"`",
            (() -> collect(sales |> keep(!isequal(col.region, "West")))) => "`!(col.region == \"West\")`",
            (() -> collect(sales |> keep(isequal(col.region, missing)))) => "`is_missing(col.region)`",
            (() -> collect(sales |> summarize(orders = nrow))) => "`row_count()`",
            (() -> summarize(orders = row_count)) => "`row_count` is a function, so it is written with its parentheses: `row_count()`",
            (() -> add(x = lower)) => "`lower` is a function, and what it works on goes in its parentheses: `lower(...)`",
            (() -> keep(is_missing)) => "`is_missing` is a function, and what it works on goes in its parentheses: `is_missing(...)`",
            (() -> join(products, by = :product => :name)) => "by = col.product == col.name",
            (() -> sort(col.a, col.b, desc = true)) => "sort(col.a, col.b, desc = col.b)",
            (() -> sort(-col.a)) => "sort(col.a, desc = true)",
            (() -> col.a // 7) => "col.a / 7", (() -> [each for each in col.cost]) => "`total(col.cost)`",
            (() -> sales |> unique(col.region)) => "`unique(col.region)` is a part of a step",
            (() -> add(x = "no. $(col.revenue)")) => "`join_text(\"no. \", col.revenue)`",
            (() -> take(2.5)) => "a whole number of rows",
            (() -> nrow(sales |> take(1))) => "`nrow(collect(pipeline))`",
            (() -> vcat(sales |> take(1), sales |> take(2))) => "god's step for it is `add_rows`, and the other table is one that `collect` makes: `pipeline |> add_rows(collect(other))`",
            (() -> vcat(sales, sales |> take(1))) => "`sales |> add_rows(collect(other))`",
            (() -> [sales |> take(1); sales]) => "god's step for it is `add_rows`: `pipeline |> add_rows(sales)`",
            (() -> hcat(sales |> take(1), sales)) => "`hcat(collect(pipeline), sales)` works on the tables they make",
            (() -> (sales |> take(1)).year = 2026) => "`.year =` changes a table. The step that makes a column is `add`: `pipeline |> add(year = 2026)`",
            (() -> (sales |> take(1))[!, "unit cost"] = col.cost / col.revenue) => "`pipeline |> add(var\"unit cost\" = col.cost / col.revenue)`",
            (() -> (sales |> take(1))[:, :shop] = ["a"]) => "`[:, :shop] =` changes a table. The step that makes a column is `add`: `pipeline |> add(shop = ...)`",
            (() -> (sales |> take(1))[1, :cost] = 0) => "`add`, with `when` for some of the rows, and `fill_missing` for the missing ones",
            (() -> keep(col.a > 1, col.b > 1)) => "keep((col.a > 1) & (col.b > 1))",
            (() -> keep(sales, col.revenue > 100)) => "`keep` is a step, and the table goes in front of it: `sales |> keep(col.revenue > 100)`",
            (() -> take(sales, 2)) => "`sales |> take(2)`", (() -> keep(sales, col.a > 1)) => "there is no column called `a`",
            (() -> take(2, col.region)) => "take(2, by = col.region)",
            (() -> join(products, [col.product, col.region], "none")) => "join(products, by = [col.product, col.region], unmatched = \"none\")",
            (() -> join(copy(products), col.product)) => "join(other, by = col.product)",
            (() -> sales |> join(sales |> take(1))) => "`join` takes a table, and this is a pipeline. `collect(...)` around it runs it and gives its table",
            (() -> sales |> keep(matching(sales |> take(1), by = col.product))) => "`matching` takes a table, and this is a pipeline",
            (() -> sales |> add_rows("products")) => "Write the name of a table with no quotes round it: `products`",
            (() -> run("sales then take 1"; sales = [1, 2])) => "`sales` is not a table. A table is a data frame, or one that `god_table` opens.",
            (() -> drop_duplicates(col.region, keep = :best)) => "takes :first, :last or :nonduplicates, and this is the name `:best`",
            (() -> collect(sales |> keep(col.regoin == "West"))) => "region")
        @test occursin(words, told(act))
    end
    @test propertynames(sales |> take(1)) == ()
    # A function of Julia's own is told god's word, with the reader's own column in it.
    for (piece, words) in (
            sum(col.revenue) => "`total(col.revenue)`", mean(col.revenue) => "`average(col.revenue)`",
            maximum(col.revenue) => "`largest(col.revenue)`", minimum.(col.revenue) => "`smallest(col.revenue)`",
            std(col.revenue) => "`standard_deviation(col.revenue)`", count(col.revenue) => "`row_count()`",
            quantile(col.revenue, 0.9) => "`percentile(col.revenue, 90)`", unique(col.region) => "`unique_count(col.region)`",
            uppercase(col.region) => "`upper(col.region)`", lowercase(col.region) => "`lower(col.region)`",
            strip(col.region) => "`trim(col.region)`", split(col.region, ".") => "`split_text(col.region, \".\", 1)`",
            startswith(col.region, "W") => "`starts_with(col.region, \"W\")`", occursin("es", col.region) => "`contains(col.region, \"es\")`",
            coalesce(col.cost, col.revenue, 0) => "`first_present(col.cost, col.revenue, 0)`",
            ifelse(col.revenue > 1, "a", "b") => "`when(col.revenue > 1, \"a\", otherwise = \"b\")`",
            isnothing(col.cost) => "`is_missing(col.cost)`", round(col.revenue / 7, digits = 1) => "`round_to(col.revenue / 7, 1)`",
            floor(Int, col.revenue / 7) => "`round_below(col.revenue / 7)`", ceil(col.revenue / 7) => "`round_above(col.revenue / 7)`",
            col.revenue % 7 => "`remainder(col.revenue, 7)`", 7 ÷ col.revenue => "`round_below(7 / col.revenue)`",
            max(col.revenue, 0) => "`when(col.revenue < 0, 0, otherwise = col.revenue)`", parse(Int, col.region) => "`to_number(col.region)`",
            Date(col.region, dateformat"d/m/y") => "`to_date(col.region, \"day first\")`",
            dayofweek(col.region) => "the grammar's word for it is `weekday`. `weekday` reads part of a date, and this is text. Convert it first: `to_date(col.region)`")
        @test occursin(words, told(() -> collect(sales |> add(x = piece))))
    end
    # **A dictionary asked by a column looked for the column itself** (2026-12-27): `get(rates, col.region, 0)` was 0 on every row.
    rates = Dict("West" => 0.3, "East" => 0.2)
    for (act, words) in (
            (() -> rates[col.region]) => "`look_up(col.region, \"East\", 0.2, \"West\", 0.3, otherwise = missing)`",
            (() -> get(rates, col.region, 0)) => "`look_up(col.region, \"East\", 0.2, \"West\", 0.3, otherwise = 0)`",
            (() -> get.(Ref(rates), col.region, 0)) => "`look_up(col.region, \"East\", 0.2, \"West\", 0.3, otherwise = 0)`",
            (() -> get(() -> 0, rates, col.region)) => "otherwise = 0)`", (() -> haskey(rates, col.region)) => "`is_in(col.region, \"East\", \"West\")`",
            (() -> col.region in keys(rates)) => "`is_in(col.region, \"East\", \"West\")`",
            (() -> isodd(col.revenue)) => "`remainder(col.revenue, 2) == 1`", (() -> iseven(col.revenue)) => "`remainder(col.revenue, 2) == 0`")
        @test occursin(words, told(act))
    end
    # A function that god has no word for is Julia's to work out, on the table first.
    @test occursin("let Julia make the column on the table first: `sales.answer = cor.(sales.revenue, sales.cost)`",
                   try cor(col.revenue, col.cost) catch problem; sprint(showerror, problem) end)
    @test rates["West"] == 0.3 && get(rates, "North", 1) == 1 && haskey(rates, "East") && "East" in keys(rates)
    # And with everything that the reader gave it, since the line that it is told runs as it stands.
    texts = DataFrame(id = 1:3, code = ["ab-12", "cd-34", "ab-56"], price = [10.26, missing, 30.5], day = Date(2026, 1, 5):Day(1):Date(2026, 1, 7))
    for (piece, words) in (
            mean(skipmissing(col.price)) => "`average(col.price)`", maximum(skipmissing(col.price)) => "`largest(col.price)`",
            first(col.code, 2) => "`first_characters(col.code, 2)`", last(col.code, 2) => "`last_characters(col.code, 2)`",
            first(col.price, 2) => "For the first 2 rows, a step of its own: `|> take(2)`", SubString(col.code, 4, 5) => "`characters_from(col.code, 4, 2)`",
            strip(col.code, 'a') => "`replace_text(col.code, \"a\", \"\")`", strip(col.code, ['a', 'b']) => "`replace_text(replace_text(col.code, \"a\", \"\"), \"b\", \"\")`",
            lstrip(col.code) => "`trim(col.code)`. It takes the spaces off both ends", split(col.code, "-")[2] => "`split_text(col.code, \"-\", 2)`",
            col.code * "/" * col.code => "`join_text(col.code, \"/\", col.code)`", col.code * '/' => "`join_text(col.code, \"/\")`",
            clamp(col.price, 12, 20) => "`when(col.price < 12, 12, col.price > 20, 20, otherwise = col.price)`", clamp(col.price, 12, missing) => "`when(col.price < 12, 12, otherwise = col.price)`",
            mean(col.price[col.code == "ab-12"]) => "`average(when(col.code == \"ab-12\", col.price, otherwise = missing))`", col.price[1] => "`first(col.price)`",
            floor(col.price, digits = 1) => "The example leaves out `digits`", std(col.price, corrected = false) => "The example leaves out `corrected`",
            quantile(col.price, [0.1, 0.9]) => "`percentile(col.price, 10)`. Each share is a column of its own",
            Dates.format(col.day, "yyyy-mm") => "`first_characters(to_text(col.day), 7)`", Dates.format(col.day, dateformat"yyyy-mm-dd") => "`to_text(col.day)`",
            count(col.price > 20) => "`total(to_number(col.price > 20))`", count(ismissing, col.price) => "`total(to_number(is_missing(col.price)))`",
            any(col.price > 20) => "`total(to_number(col.price > 20)) > 0`", all(ismissing, col.price) => "`total(to_number(!is_missing(col.price))) == 0`",
            contains(col.code, r"^ab") => "`starts_with(col.code, \"ab\")`", occursin(r"-12$", col.code) => "`ends_with(col.code, \"-12\")`",
            startswith(col.code, r"a|c") => "`starts_with(col.code, \"a\") | starts_with(col.code, \"c\")`",
            occursin(r"^AB"i, col.code) => "`starts_with(lower(col.code), \"ab\")`", match(r"[0-9]+", col.code) => "A test that needs a pattern is made in R, Python or Julia",
            Dates.monthname(col.day) => "1, \"January\", 2, \"February\"", Dates.dayname(col.day) => "`look_up(weekday(col.day), 1, \"Monday\", 2, \"Tuesday\"", dayofweek(col.day) => "`weekday(col.day)`",
            quarterofyear(col.day) => "`round_above(month(col.day) / 3)`", isnan(col.price) => "`is_missing(col.price)`", argmax(col.price) => "`|> sort(col.price, desc = true) |> take(1)`",
            # Said with the words the grammar has, since 2026-12-27.
            titlecase(col.code) => "`join_text(upper(first_characters(col.code, 1)), lower(characters_from(col.code, 2)))`",
            uppercasefirst(col.code) => "`join_text(upper(first_characters(col.code, 1)), characters_from(col.code, 2))`",
            lpad(col.id, 3, '0') => "`last_characters(join_text(\"00\", to_text(col.id)), 3)`", rpad(col.code, 7) => "`first_characters(join_text(col.code, \"      \"), 7)`",
            Dates.week(col.day) => "For the Monday of the week, which is a date: `days_after(col.day, 1 - weekday(col.day))`",
            # A length of time, and what stands beside one.
            col.day + Day(3) => "`days_after(col.day, 3)`", Week(2) + col.day => "`days_after(col.day, 14)`", col.day - Day(1) => "`days_after(col.day, -1)`",
            col.day + Day(col.id) => "`days_after(col.day, col.id)`", col.day + col.id * Day(1) => "`days_after(col.day, col.id)`",
            col.day + Month(1) => "The grammar counts time in days, and a month has 28 to 31 of them. The date 30 days on: `days_after(col.day, 30)`",
            Dates.value(col.day - Date(2026, 1, 1)) => "`days_between(to_date(\"2026-01-01\"), col.day)`", col.day - Date(2026, 1, 1) > Day(5) => "`days_between(to_date(\"2026-01-01\"), col.day) > 5`",
            floor(col.day, Month) => "`days_after(col.day, 1 - day(col.day))`", Dates.firstdayofmonth(col.day) => "`days_after(col.day, 1 - day(col.day))`",
            floor(col.day, Dates.Week) => "`days_after(col.day, 1 - weekday(col.day))`", Dates.firstdayofweek(col.day) => "`days_after(col.day, 1 - weekday(col.day))`",
            Dates.yearmonth(col.day) => "`days_after(col.day, 1 - day(col.day))`. It is the first day of that month", Int(col.price) => "`round_below(col.price)`", Float64(col.code) => "`to_number(col.code)`",
            Dates.dayofyear(col.day) => "`days_between(to_date(join_text(to_text(year(col.day)), \"-01-01\")), col.day) + 1`",
            Dates.format(col.day, "dd/mm/yyyy") => "`join_text(characters_from(to_text(col.day), 9, 2), \"/\", characters_from(to_text(col.day), 6, 2), \"/\", first_characters(to_text(col.day), 4))`")
        @test occursin(words, told(() -> collect(texts |> add(x = piece))))
    end
    @test occursin("`col.price - previous(col.price)`", told(() -> collect(texts |> sort(col.id) |> add(x = diff(col.price)))))
    for (act, words) in (
            (() -> replace(col.code, "-" => "/")) => "a part of a text is changed by `replace_text(col.code, \"-\", \"/\")`, and a whole value by `look_up(col.code, \"-\", \"/\", otherwise = col.code)`",
            (() -> replace(col.code, "ab" => "x", "cd" => "y")) => "`replace_text(replace_text(col.code, \"ab\", \"x\"), \"cd\", \"y\")`",
            (() -> collect(texts |> add(x = replace(col.price, 1 => 2)))) => "`look_up(col.price, 1, 2, otherwise = col.price)`",
            # Another kind of value has nothing to keep where no pair names the one that is there.
            (() -> collect(texts |> add(x = replace(col.price, 1 => "one", 2 => "two")))) =>
                "`look_up(col.price, 1, \"one\", 2, \"two\", otherwise = to_text(col.price))`. A column holds one kind of value, so the rest become text too",
            (() -> replace(col.price, missing => 0)) => "a hole is filled with `first_present`: `first_present(col.price, 0)`",
            (() -> collect(texts |> rename(replace(name, "code" => "word")))) => "`replace_text(name, \"code\", \"word\")`",
            # What stands in a step without a name, or without all that it needs, is the engine's to mend.
            (() -> collect(texts |> summarize(average(col.price), by = col.code))) => "`summarize(average_price = average(col.price), by = col.code)`",
            (() -> collect(texts |> summarize(nrow, by = col.code))) => "`summarize(rows = row_count(), by = col.code)`",
            (() -> collect(texts |> summarize(where(kind == "number")))) => "`summarize(where(kind == \"number\", average(value)))`",
            (() -> collect(texts |> keep(col.price == largest(col.price), by = col.code))) => "add(largest_price = largest(col.price), by = col.code) |> keep(col.price == col.largest_price)",
            (() -> collect(texts |> fill_missing(price = average(col.price)))) => "add(average_price = average(col.price)) |> fill_missing(price = col.average_price)",
            (() -> collect(texts |> drop_duplicates(col.code, keep = :last))) => "`|> sort(col.day) |> take_last(1, by = col.code)`",
            (() -> collect(texts |> drop_duplicates(by = col.code))) => "take(1, by = col.code)",
            (() -> collect(texts |> drop_duplicates(subset = [col.code, col.day]))) => "take(1, by = [col.code, col.day])",
            (() -> collect(texts |> drop_duplicates(col.code, keep = :nonduplicates))) => "`|> add(rows = row_count(), by = col.code) |> keep(col.rows == 1)`",
            (() -> collect(texts |> take(1, by = col.code))) => "sort(col.day)",
            # A computed value where a column's name goes: the step before it, and then the name.
            (() -> collect(texts |> summarize(n = row_count(), by = characters(col.code)))) =>
                "`by` takes columns, and `characters(col.code)` is a computed value. Make it a column first: `|> add(key = characters(col.code)) |> summarize(n = row_count(), by = col.key)`",
            (() -> collect(texts |> sort(col.price * 2))) => "`|> add(key = col.price * 2) |> sort(col.key)`",
            (() -> collect(texts |> sort(lowercase(col.code)))) => "`|> add(key = lower(col.code)) |> sort(col.key)`",
            # A question is shown as the call that asks it.
            (() -> collect(texts |> summarize(n = row_count(), by = starts_with(col.code, "ab")))) => "`|> add(key = starts_with(col.code, \"ab\")) |> summarize(n = row_count(), by = col.key)`",
            (() -> collect(texts |> sort(!is_missing(col.price)))) => "`|> add(key = !is_missing(col.price)) |> sort(col.key)`",
            (() -> collect(texts |> sort(is_in(lower(col.code), "a (b(c))", "c is missing")))) => "`|> add(key = is_in(lower(col.code), \"a (b(c))\", \"c is missing\")) |> sort(col.key)`",
            (() -> collect(texts |> summarize(n = row_count(), by = (col.code == "x") & !contains(col.code, "y is z")))) =>
                "`|> add(key = (col.code == \"x\") & !contains(col.code, \"y is z\")) |> summarize(n = row_count(), by = col.key)`",
            # Columns that a question chooses, where a step takes them by name.
            (() -> collect(texts |> drop_missing(where(kind == "number")))) => "`keep(where_every(kind == \"number\", !is_missing(value)))`",
            (() -> collect(texts |> drop_missing(r"^pr"))) => "`keep(where_every(starts_with(name, \"pr\"), !is_missing(value)))`",
            (() -> collect(texts |> drop_missing(Not(:id)))) => "`drop_missing(col.code, col.price, col.day)`",
            (() -> collect(texts |> fill_missing(where(kind == "number", 5)))) => "`add(where(kind == \"number\", first_present(value, 5)))`",
            (() -> collect(texts |> fill_missing(where(kind == "number"), 5))) => "`add(where(kind == \"number\", first_present(value, 5)))`",
            (() -> collect(texts |> drop_duplicates(where(name == "code")))) => "`pick(where(name == \"code\")) |> drop_duplicates()`",
            # A column and what goes in its holes, side by side, and one value for all of a kind.
            (() -> collect(texts |> fill_missing(col.price, 5))) => "`fill_missing(price = 5)`",
            (() -> collect(texts |> fill_missing(5))) => "`fill_missing(id = 5)`. To fill every column that holds numbers: `add(where(kind == \"number\", first_present(value, 5)))`",
            (() -> texts |> sort(where(kind == "text"))) =>
                "`sort` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`",
            (() -> texts |> summarize(n = row_count(), by = [col.code, where(kind == "text")])) => "`by` takes columns by name, one after another",
            (() -> texts |> pick(where(starts_with(name, "pr"), value * 2))) =>
                "in `pick` a `where` only chooses the columns, so it takes the question alone: pick(where(starts_with(name, \"pr\"))). To make something of each of them, the verb is `add`")
        @test occursin(words, told(act))
    end
    # **The line of a refusal, pasted and run.** Each of these is what a reader of DataFrames.jl, pandas or dplyr writes. The line
    # that it is told goes where it was, and its answer is held to what was asked.
    orders = DataFrame(id = 1:6, customer = ["Ana", "Ben", "Ana", "Ana", "Ben", "Cem"], price = [10, 40, missing, 50, 30, 60],
                       day = Date(2026, 1, 30) .+ Day.([0, 3, 9, 20, 40, 41]))
    here = Module(:Here)
    Core.eval(here, :(using GrammarOfData, DataFrames, Dates, Statistics))
    Core.eval(here, :(orders = $orders))
    ask(line) = collect(Core.eval(here, Meta.parse(line)))
    function pasted(asked, starts, whole, right)
        said = first(split(told(() -> ask(asked)), "\n  |"))
        given = [[each[1] for each in eachmatch(r"`([^`]*)`", said)]; last(split(said, ": "))]
        chosen = findfirst(each -> startswith(each, starts), given)
        @test chosen !== nothing || error("$asked was told: $said")
        chosen === nothing && return
        answer = ask(replace(whole, "{}" => given[chosen]))
        @test names(answer) == names(right) && isequal(Matrix{Any}(answer), Matrix{Any}(right)) || error("$asked was told: $said\n$answer")
    end
    for (step, kept) in (
            "pick(!col.day, !col.price)" => ["id", "customer"], "pick(-col.day, -col.price)" => ["id", "customer"],
            "pick(Not([:day, :price]))" => ["id", "customer"], "pick(Not(:day), Not(:price))" => ["id", "customer"],
            "pick(all_but([col.day, col.price]))" => ["id", "customer"], "pick(all_but([:day, :price]))" => ["id", "customer"],
            "pick(col.id, [col.price, col.day])" => ["id", "price", "day"], "pick([\"id\", \"price\"])" => ["id", "price"],
            "pick([:id, :price])" => ["id", "price"], "pick(names(orders)[1:2])" => ["id", "customer"],
            "pick(col.id, starts_with(name, \"p\"))" => ["id", "price"], "pick(col.id, r\"^p\")" => ["id", "price"],
            "pick(r\"^c\", col.id)" => ["customer", "id"], "pick(all_but(r\"^c\"))" => ["id", "price", "day"],
            "pick(!starts_with(name, \"c\"))" => ["id", "price", "day"])
        pasted("orders |> $step", "pick(", "orders |> {}", orders[:, kept])
    end
    long = DataFrame(id = orders.id, name = "price", value = orders.price)
    for step in ("lengthen([col.price])", "lengthen(!col.id)", "lengthen(Not(:id))", "lengthen(all_but([col.id]))", "lengthen(r\"^p\")", "lengthen(starts_with(name, \"p\"), !col.id)")
        pasted("orders |> pick(col.id, col.price) |> $step", "lengthen(", "orders |> pick(col.id, col.price) |> {}", long)
    end
    pasted("orders |> pick(col.id, col.price) |> lengthen([col.price], name = \"k\", value = \"v\")", "lengthen(", "orders |> pick(col.id, col.price) |> {}", rename(long, :name => :k, :value => :v))
    by_price(more...) = sort(orders, [more...])
    apart = transform(orders, [:price, :id] => ByRow(/) => :key)
    for (step, starts, whole, right) in (
            ("sort([col.customer, col.price], desc = [false, true])", "sort(", "orders |> {}", sort(orders, [:customer, order(:price, by = each -> ismissing(each) ? each : -each)])),
            ("sort([col.customer, col.price], desc = col.price)", "sort(", "orders |> {}", sort(orders, [:customer, order(:price, by = each -> ismissing(each) ? each : -each)])),
            ("sort([col.customer, col.price])", "sort(", "orders |> {}", by_price(:customer, :price)),
            ("sort(col.price / col.id)", "|> add", "orders {}", sort(apart, :key)),
            ("sort(col.customer, col.price / col.id)", "|> add", "orders {}", sort(apart, [:customer, :key])),
            ("add(x = rank(col.price / col.id)) |> pick(col.id, col.x)", "|> add", "orders {} |> pick(col.id, col.x)", DataFrame(id = 1:6, x = [2, 5, missing, 4, 1, 2])),
            ("summarize(n = row_count(), by = [col.customer, month(col.day)])", "|> add", "orders {}",
             DataFrame(customer = ["Ana", "Ana", "Ben", "Ben", "Cem"], key = [1, 2, 2, 3, 3], n = [1, 2, 1, 1, 1])),
            ("keep(col.price > average(col.price), col.id > 4, by = col.customer) |> pick(col.id)", "|> add", "orders {} |> pick(col.id)", DataFrame(id = Int[])),
            ("keep(col.price > average(col.price), col.id > 3, by = col.customer) |> pick(col.id)", "|> add", "orders {} |> pick(col.id)", DataFrame(id = [4])),
            ("summarize(t = total(col.price), usual = col.t / row_count(), by = col.customer)", "|> summarize", "orders {} |> pick(col.customer, col.usual)",
             DataFrame(customer = ["Ana", "Ben", "Cem"], usual = [20, 35, 60])),
            ("summarize(t = total(col.price), group_by = [col.customer])", "summarize(", "orders |> {}", DataFrame(customer = ["Ana", "Ben", "Cem"], t = [60, 70, 60])),
            ("drop_missing([:id, :price])", "drop_missing(", "orders |> {}", dropmissing(orders, [:id, :price])),
            # Dates and lengths of time.
            ("add(x = col.day + Day(30))", "days_after(", "orders |> add(x = {}) |> pick(col.id, col.x)", DataFrame(id = 1:6, x = orders.day .+ Day(30))),
            ("add(x = col.day + col.id * Day(7))", "days_after(", "orders |> add(x = {}) |> pick(col.id, col.x)", DataFrame(id = 1:6, x = orders.day .+ Day.(7 .* orders.id))),
            ("keep(col.day - Date(2026, 2, 1) > Day(5))", "days_between(", "orders |> keep({})", orders[orders.day .- Date(2026, 2, 1) .> Day(5), :]),
            ("keep(col.day > maximum(col.day) - Day(10))", "|> add", "orders {} |> pick(col.id)", DataFrame(id = [5, 6])),
            ("add(x = floor(col.day, Month))", "days_after(", "orders |> add(x = {}) |> pick(col.id, col.x)", DataFrame(id = 1:6, x = floor.(orders.day, Month))),
            # One part of a sum or of a question, put where the call stood.
            ("add(x = dayofyear(col.day) * 2)", "(days_between(", "orders |> add(x = {} * 2) |> pick(col.id, col.x)", DataFrame(id = 1:6, x = 2 .* dayofyear.(orders.day))),
            ("add(x = 1000 - dayofyear(col.day))", "(days_between(", "orders |> add(x = 1000 - {}) |> pick(col.id, col.x)", DataFrame(id = 1:6, x = 1000 .- dayofyear.(orders.day))),
            ("keep((col.id > 2) & isequal(col.customer, \"Ben\"))", "(col.customer", "orders |> keep((col.id > 2) & {})", orders[5:5, :]),
            # A column of another kind, and a question beside `==` and a number.
            ("keep(col.id == \"3\")", "col.id == 3", "orders |> keep({})", orders[3:3, :]),
            ("add(x = coalesce(col.price, \"none\")) |> pick(col.id, col.x)", "first_present(", "orders |> add(x = {}) |> pick(col.id, col.x)",
             DataFrame(id = 1:6, x = ["10", "40", "none", "50", "30", "60"])),
            ("sort(col.id) |> add(x = ifelse(col.id > 2, \"late\", 0))", "when(", "orders |> add(x = {}) |> pick(col.id, col.x)", DataFrame(id = 1:6, x = ["0", "0", "late", "late", "late", "late"])),
            ("summarize(x = count(col.price > 20), by = col.customer)", "total(", "orders |> summarize(x = {}, by = col.customer)", DataFrame(customer = ["Ana", "Ben", "Cem"], x = [1, 2, 1])),
            ("summarize(x = count(!in(col.customer, [\"Ana\", \"Cem\"])))", "total(", "orders |> summarize(x = {})", DataFrame(x = [2])))
        pasted("orders |> $step", starts, whole, right)
    end
    # **A function of DataFrames.jl's with a pipeline in front**, `select(kept, :id)`, is told the whole step, and so is a verb of
    # god's with the table in its parentheses. Each line is held to the answer of DataFrames.jl.
    gold = DataFrame(customer = ["Ana"], tier = ["gold"])
    Core.eval(Main, :(kept = $(orders |> keep(col.id > 0)); gold = $gold))
    Core.eval(here, :(import Main: kept, gold))
    known = dropmissing(orders, :price; disallowmissing = false)
    for (asked, starts, right) in (
            ("select(kept, :id, :price)", "kept |> pick(", select(orders, :id, :price)),
            ("select(kept, Not(:price))", "kept |> pick(", select(orders, Not(:price))),
            ("select(kept, r\"^c\")", "kept |> pick(", select(orders, r"^c")),
            ("select(kept, Between(:customer, :day))", "kept |> pick(", select(orders, Between(:customer, :day))),
            ("select(kept, :id, :price => ByRow(p -> p * 2) => :double)", "kept |> add(", select(orders, :id, :price => ByRow(p -> p * 2) => :double)),
            ("select(kept, :customer => :who)", "kept |> add(", select(orders, :customer => :who)),
            ("subset(kept, :price => ByRow(>(20)), skipmissing = true)", "kept |> keep(", subset(orders, :price => ByRow(>(20)), skipmissing = true)),
            ("subset(kept, :id => ByRow(>(1)), :customer => ByRow(in([\"Ana\", \"Cem\"])))", "kept |> keep(", subset(orders, :id => ByRow(>(1)), :customer => ByRow(in(["Ana", "Cem"])))),
            ("subset(kept, :id => x -> x .> mean(x))", "kept |> add(", transform(orders[4:6, :], :id => (x -> 3.5) => :average_id)),
            ("filter(:id => >(3), kept)", "kept |> keep(", filter(:id => >(3), orders)),
            ("filter(row -> (row.id > 3) & (row.customer == \"Ben\"), kept)", "kept |> keep(", orders[5:5, :]),
            ("transform(kept, [:price, :id] => ByRow(+) => :both)", "kept |> add(", transform(orders, [:price, :id] => ByRow(+) => :both)),
            ("transform(kept, :id => (x -> x ./ sum(x)) => :share)", "kept |> add(", transform(orders, :id => (x -> x ./ sum(x)) => :share)),
            ("transform(kept, :customer => ByRow(uppercase) => :loud)", "kept |> add(", transform(orders, :customer => ByRow(uppercase) => :loud)),
            ("transform(groupby(kept, :customer), eachindex => :n)", "kept |> sort(", transform(groupby(sort(orders, :day), :customer), eachindex => :n)),
            ("transform(groupby(kept, :customer), :id => maximum => :last)", "kept |> add(", transform(groupby(orders, :customer), :id => maximum => :last)),
            ("combine(kept, :price => sum ∘ skipmissing => :spent, nrow => :orders)", "kept |> summarize(", combine(orders, :price => sum ∘ skipmissing => :spent, nrow => :orders)),
            ("combine(groupby(kept, :customer), :price => (p -> maximum(skipmissing(p)) - minimum(skipmissing(p))) => :range)", "kept |> summarize(",
             combine(groupby(orders, :customer), :price => (p -> maximum(skipmissing(p)) - minimum(skipmissing(p))) => :range)),
            ("combine(groupby(kept, [:customer, :id]), nrow => :rows)", "kept |> summarize(", sort(combine(groupby(orders, [:customer, :id]), nrow => :rows), [:customer, :id])),
            ("sort(kept, :id, rev = true)", "kept |> sort(", sort(orders, :id, rev = true)),
            ("sort(kept, [:customer, order(:id, rev = true)])", "kept |> sort(", sort(orders, [:customer, order(:id, rev = true)])),
            ("rename(kept, :price => :cost)", "kept |> rename(", rename(orders, :price => :cost)),
            ("rename(kept, Dict(:price => \"unit price\"))", "kept |> rename(", rename(orders, :price => "unit price")),
            ("rename(uppercase, kept)", "kept |> rename(", rename(uppercase, orders)),
            ("dropmissing(kept)", "kept |> drop_missing(", known), ("dropmissing(kept, :price)", "kept |> drop_missing(", known),
            ("unique(kept)", "kept |> drop_duplicates(", orders), ("unique(kept, :customer)", "kept |> sort(", orders[[1, 2, 6], :]),
            ("first(kept, 2)", "kept |> take(", orders[1:2, :]), ("insertcols(kept, :year => 2026)", "kept |> add(", insertcols(orders, :year => 2026)),
            ("leftjoin(kept, gold, on = :customer)", "kept |> join(", transform(orders, :customer => ByRow(c -> c == "Ana" ? "gold" : missing) => :tier)),
            ("innerjoin(kept, gold, on = :customer)", "kept |> join(", insertcols(orders[orders.customer .== "Ana", :], :tier => "gold")),
            ("semijoin(kept, gold, on = :customer)", "kept |> keep(", orders[orders.customer .== "Ana", :]),
            ("antijoin(kept, gold, on = :customer)", "kept |> keep(", orders[orders.customer .!= "Ana", :]),
            ("stack(kept, [:price], :id)", "kept |> pick(col.id, col.price) |> lengthen(", stack(orders, [:price], :id)),
            ("stack(kept, [:price], variable_name = :what)", "kept |> lengthen(", insertcols(select(orders, Not(:price)), :what => "price", :value => orders.price)),
            ("unstack(kept, :day, :customer, :price)", "kept |> widen(", unstack(orders, :day, :customer, :price)),
            ("append!(kept, orders[:, :])", "kept |> add_rows(", nothing),
            # A verb of god's, with the table where R has it too.
            ("keep(kept, col.price > 20)", "kept |> keep(", subset(orders, :price => ByRow(>(20)), skipmissing = true)),
            ("pick(kept, col.id, col.day)", "kept |> pick(", select(orders, :id, :day)), ("add(kept, year = 2026)", "kept |> add(", insertcols(orders, :year => 2026)),
            ("summarize(kept, spent = total(col.price), by = col.customer)", "kept |> summarize(", DataFrame(customer = ["Ana", "Ben", "Cem"], spent = [60, 70, 60])),
            ("sort(kept, col.id, desc = true)", "kept |> sort(", sort(orders, :id, rev = true)), ("take(kept, 2)", "kept |> take(", orders[1:2, :]),
            ("rename(kept, cost = col.price)", "kept |> rename(", rename(orders, :price => :cost)), ("drop_missing(kept, col.price)", "kept |> drop_missing(", known),
            ("fill_missing(kept, price = 0)", "kept |> fill_missing(", transform(orders, :price => ByRow(p -> coalesce(p, 0)) => :price)),
            ("join(kept, gold, by = col.customer, unmatched = \"none\")", "kept |> join(", insertcols(orders[orders.customer .== "Ana", :], :tier => "gold")),
            ("widen(kept, name = col.customer, value = col.price, by = col.day)", "kept |> widen(", unstack(orders, :day, :customer, :price)),
            ("lengthen(kept, col.price)", "kept |> lengthen(", insertcols(select(orders, Not(:price)), :name => "price", :value => orders.price)))
        right === nothing || pasted(asked, starts, "{}", right)
        occursin(starts, told(() -> ask(asked))) || error("$asked: $(told(() -> ask(asked)))")
    end
    for (act, words) in (
            (() -> select(Main.kept, :custmer)) => "`select` is not one of the verbs. The grammar's word for it is `pick`. There is no column called `custmer`. Did you mean `customer`?",
            (() -> filter(row -> row.id > 3 && row.customer == "Ben", Main.kept)) => "`&` and `|` ask each row, with each question in its own parentheses: `keep((col.id > 3) & (...))`",
            (() -> transform(Main.kept, :customer => ByRow(c -> string(c, "!")) => :loud)) => "`kept |> add(loud = ...)`",
            (() -> select(Main.kept, :price, :)) => "`kept |> pick(col.price, all_but(col.price))`", (() -> nrow(Main.kept)) => "`nrow(collect(kept))` counts the table it makes",
            (() -> (Main.kept.year = 2026)) => "The step that makes a column is `add`: `kept |> add(year = 2026)`",
            (() -> length(groupby(Main.kept, :customer))) => "The groups go at the end of the step that works on them: `kept |> summarize(rows = row_count(), by = col.customer)`",
            (() -> leftjoin(orders, Main.kept, on = :id)) => "`leftjoin` reads the rows of two tables. Nothing has run yet: `collect(kept)` makes this one",
            (() -> leftjoin(Main.kept, orders |> take(1), on = :id)) => "`leftjoin` takes a table, and this is a pipeline",
            (() -> select(orders |> keep(col.prise > 1), :id)) => "there is no column called `prise`. Did you mean `price`?")
        @test occursin(words, told(act))
    end
    # `rename(orders, paid = col.price)`: DataFrames.jl's own function stops first, and god says where the table goes.
    @test occursin("`rename` is a step, and the table goes in front of it: `your_data |> rename(paid = ...)`",
        try rename(orders, paid = col.price) catch problem; sprint(showerror, problem) end)
    # **A date as people write it**: the line is run on the table, where one row holds none, and reads every other.
    days, months = [Date(2026, 12, 3), missing, Date(2026, 5, 9)], [Date(2026, 12, 1), missing, Date(2026, 5, 1)]
    times = [DateTime(2026, 12, 3, 14, 30), missing, DateTime(2026, 5, 9, 0, 15)]
    for (asked, way, right) in (("to_date(col.day)", "dd-u-yy", days), ("to_date(col.day)", "d-u-yyyy", days), ("to_date(col.day)", "d U yyyy", days), ("to_date(col.day)", "U d, yyyy", days),
            ("to_date(col.day)", "dd.mm.yy", days), ("to_date(col.day, \"month first\")", "mm/dd/yy", days), ("to_date(col.day)", "u yyyy", months), ("to_date(col.day)", "yyyy-mm", months),
            ("to_date(col.day)", "yyyymmdd", days), ("to_datetime(col.day)", "dd-u-yy HH:MM", times), ("to_datetime(col.day)", "U d, yyyy HH:MM:SS", times),
            ("to_date(col.day; format = \"%d-%b-%y\")", "dd-u-yy", days), ("Date(col.day, dateformat\"dd-u-yyyy\")", "dd-u-yyyy", days))
        Core.eval(Main, :(sent = $(DataFrame(id = 1:3, day = [ismissing(each) ? missing : Dates.format(each, way) for each in (right === times ? times : days)]))))
        said = first(split(told(() -> collect(Core.eval(Main, Meta.parse("sent |> add(x = $asked)")))), "\n  |"))
        line = [each[1] for each in eachmatch(r"`([^`]*)`", said) if startswith(each[1], "sent.day = ") || startswith(each[1], "to_date(join_text(")]
        @test !isempty(line) || error("$way was told: $said")
        read = startswith(last(line), "sent.day") ? Core.eval(Main, Meta.parse("$(last(line)); sent.day")) : collect(Core.eval(Main, Meta.parse("sent |> add(x = $(last(line)))"))).x
        @test isequal(collect(read), right) || error("$way was told: $said\n$read")
    end
    # The query has one message in a conversion, and is asked again with a line for each look of a text where it stopped.
    shown = String(show_as(DataFrame(fee = ["12"]) |> add(paid = to_number(col.fee)), "sql"))
    @test length(shown) < 800 && occursin("which is not a number", shown) && !occursin("replace_text", shown)
    # Julia's `u` reads `Sep` and not `Sept`.
    Core.eval(Main, :(sent = $(DataFrame(id = 1:3, day = ["3 Sept 2026", missing, "9 May 2026"]))))
    said = first(split(told(() -> collect(Core.eval(Main, Meta.parse("sent |> add(x = to_date(col.day))")))), "\n  |"))
    line = only(each[1] for each in eachmatch(r"`([^`]*)`", said) if startswith(each[1], "sent.day = "))
    @test isequal(Core.eval(Main, Meta.parse("$line; sent.day")), [Date(2026, 9, 3), missing, Date(2026, 5, 9)])
    # **The line of a refusal is run on a table with gaps**, and answers what was asked.
    shops = DataFrame(id = 1:4, shop = ["Ulm", missing, "Bonn", "Ulm"], q1 = [1, 2, missing, 4], q2 = [5, missing, 7, 8], paid = ["12", "n/a", "2.500.000 EUR", missing])
    code_in(said) = last(collect(each[1] for each in eachmatch(r"`([^`]*)`", said)))
    for (step, whole, right) in (
            ((x...) -> shops |> add(s = total(col.q1, col.q2)), "add(s = {})", insertcols(copy(shops), :s => [6, 2, 7, 12])),
            ((x...) -> shops |> keep(any(is_missing(value))), "{}", shops[[2, 3, 4], :]),
            ((x...) -> shops |> fill_missing(where(kind == "number"), 0), "{}", transform(shops, [:q1, :q2] .=> (c -> coalesce.(c, 0)) .=> [:q1, :q2])),
            ((x...) -> shops |> summarize(where(starts_with(name, "q"), total(is_missing(value)))), "summarize(where(starts_with(name, \"q\"), {}))", DataFrame(q1 = [1], q2 = [1])))
        said = first(split(told(() -> collect(step())), "\n  |"))
        line = replace(whole, "{}" => replace(code_in(said), r"^the .*" => ""))
        answer = try collect(shops |> Core.eval(@__MODULE__, Meta.parse(line))) catch problem; sprint(showerror, problem) end
        @test isequal(answer, right) || error("$said\nran: $line\n$answer")
    end
    # A question of a whole group, over gaps (2026-12-28). Julia leaves the answer open at a missing value, and a `keep` takes the groups that say `true`.
    visits = DataFrame(id = 1:9, vet = ["Ada", "Ada", "Ben", "Ben", "Cem", "Cem", missing, "Dia", "Dia"], fee = [45, missing, 20, 60, missing, missing, 12, 45, 45])
    for (step, of_all) in (
            ((() -> visits |> keep(any(col.fee > 45), by = col.vet)), fees -> any(fees .> 45)),
            ((() -> visits |> keep(!any(col.fee > 45), by = col.vet)), fees -> !any(fees .> 45)),
            ((() -> visits |> keep(all(col.fee > 30), by = col.vet)), fees -> all(fees .> 30)),
            ((() -> visits |> keep(!all(col.fee > 30), by = col.vet)), fees -> !all(fees .> 30)))
        said = first(split(told(() -> collect(step())), "\n  |"))
        line = only(each[1] for each in eachmatch(r"`([^`]*)`", said) if startswith(each[1], "|> add("))
        answer = try collect(Core.eval(@__MODULE__, :(let visits = $visits; $(Meta.parse("visits " * line)) end))).id catch problem; sprint(showerror, problem) end
        right = [visit.id for visit in eachrow(visits) if isequal(of_all(visits.fee[isequal.(visits.vet, visit.vet)]), true)]
        @test isequal(answer, right) || error("$said\nanswered: $answer\nright: $right")
    end
    # `skipmissing` says that a missing value is passed over, and was taken off without that.
    Core.eval(Main, :(open_visits = $(visits |> keep(col.id > 0)); visits = $visits))
    told_line(asked) = (said = told(() -> Core.eval(Main, Meta.parse(asked))); last([String(each[1]) for each in eachmatch(r"`([^`]*)`", said) if startswith(each[1], r"open_\w+ \|> ")]))
    for asked in ("!any(skipmissing(g.fee .> 45))", "any(skipmissing(g.fee .> 45))", "all(skipmissing(g.fee .> 30))", "!all(skipmissing(g.fee .> 30))", "nrow(g) > 1", "!(maximum(skipmissing(g.id)) > 5)",
                  "!(sum(skipmissing(g.fee)) > 50)", "sum(skipmissing(g.fee)) < 70", "!(mean(skipmissing(g.fee)) > 50)", "sum(skipmissing(g.fee)) > 50",
                  "!(maximum(skipmissing(g.fee), init = 0) > 50)", "maximum(skipmissing(g.fee), init = 0) == 0", "minimum(skipmissing(g.fee); init = 99) > 30", "sum(skipmissing(g.fee), init = 0) < 50",
                  "sum(skipmissing(g.fee)) < sum(g.id)", "sum(skipmissing(g.fee)) / nrow(g) < 40", "count(!ismissing, g.fee) > 1")
        asked = "filter(g -> $asked, groupby(open_visits, :vet))"
        line, right = told_line(asked), Core.eval(Main, Meta.parse("DataFrames.DataFrame($(replace(asked, "open_visits" => "visits"))).id"))
        answer = try collect(Core.eval(Main, Meta.parse(line))).id catch problem; sprint(showerror, problem) end
        @test sort(answer) == sort(right) || error("$asked was told $line\n$answer for $right")
    end
    for (asked, starts) in (("combine(groupby(open_visits, :vet), :fee => (f -> maximum(skipmissing(f), init = 0)) => :most)", "open_visits |> summarize("),
                            ("combine(groupby(open_visits, :vet), :fee => (f -> all(skipmissing(f .> 30))) => :ok)", "open_visits |> summarize("),
                            ("combine(groupby(open_visits, :vet), :fee => (f -> any(skipmissing(f .> 30))) => :ok)", "open_visits |> summarize("),
                            ("combine(groupby(open_visits, :vet, skipmissing = true), :id => sum => :ids)", "open_visits |> drop_missing(col.vet) |> summarize("))
        line, right = told_line(asked), Core.eval(Main, Meta.parse(replace(asked, "open_visits" => "visits")))
        answer = try collect(Core.eval(Main, Meta.parse(line))) catch problem; sprint(showerror, problem) end
        @test startswith(line, starts) && isequal(sort(answer, :vet), sort(right, :vet)) || error("$asked was told $line\n$answer")
    end
    # The first of some of a group's rows, and the value of one of them (2026-12-28). `first(when(...))` is the first row's, which may be none of them.
    Core.eval(Main, :(trial = DataFrames.DataFrame(id = 1:8, who = ["a", "a", "a", "b", "b", "b", "c", "c"], time = ["pre", "mid", "post", "pre", "mid", "post", "pre", "post"], day = [1, 2, 3, 1, 2, 3, 1, 3],
                                                   score = [10, 45, 30, 20, 25, 60, 35, 70]); open_trial = trial |> keep(col.id > 0)))
    for asked in ("combine(groupby(V, :who), [:time, :score] => ((t, s) -> first(s[t .!= \"pre\"])) => :x)", "combine(groupby(V, :who), [:time, :score] => ((t, s) -> s[t .!= \"pre\"][1]) => :x)",
                  "combine(groupby(V, :who), nrow => :n, [:time, :score] => ((t, s) -> last(s[t .!= \"post\"])) => :x)", "combine(groupby(V, :who), [:time, :score] => ((t, s) -> only(s[t .== \"post\"]) - only(s[t .== \"pre\"])) => :x)",
                  "combine(groupby(V, :who), [:day, :score] => ((d, s) -> s[argmax(d)] - s[argmin(d)]) => :x)", "transform(groupby(V, :who), [:time, :score] => ((t, s) -> s .- s[t .== \"pre\"]) => :x)",
                  "combine(groupby(V, :who), nrow => :n, [:score, :id] => ((s, i) -> first(i[s .> 20])) => :x)", "combine(groupby(V, :who), nrow => :n, [:time, :score] => ((t, s) -> last(s[t .!= \"mid\"]) - first(s[t .!= \"post\"])) => :x)",
                  # Beside a plain `last`, the rows stay in the order that they had.
                  "combine(groupby(V, :who), [:time, :score] => ((t, s) -> last(s[t .!= \"post\"])) => :x, :score => first => :y, nrow => :n)", "combine(groupby(V, :who), [:score, :id] => ((s, i) -> i[argmax(s)]) => :x, :id => last => :y)",
                  # Two values with two orders never share one `sort`.
                  "combine(groupby(V, :who), [:score, :id] => ((s, i) -> i[argmax(s)]) => :x, [:time, :score] => ((t, s) -> first(s[t .!= \"pre\"])) => :y)",
                  "transform(groupby(V, :who), [:day, :score] => ((d, s) -> s .- s[d .== minimum(d)]) => :x)", "combine(groupby(V, :who), [:time, :score] => ((t, s) -> sum(t[s .> 40] .== \"post\")) => :x)")
        line, right = told_line(replace(asked, r"\bV\b" => "open_trial")), Core.eval(Main, Meta.parse(replace(asked, r"\bV\b" => "trial")))
        answer = try collect(Core.eval(Main, Meta.parse(line))) catch problem; sprint(showerror, problem) end
        by = "id" in names(right) ? :id : :who
        @test isequal(sort(answer, by)[:, names(right)], sort(right, by)) || error("$asked was told $line\n$answer\nfor $right")
    end
    # Two rows with one score are two rows, and one value of each was given as one (2026-12-28).
    Core.eval(Main, :(equals = DataFrames.DataFrame(id = 1:8, who = repeat(["a", "b"], inner = 4), pet = ["Tom", "Bello", "Luna", "Bo", "Rex", "Fi", "Zed", "Kim"], score = [60, 10, 60, 10, 20, 70, 20, 70]); open_equals = equals |> keep(col.id > 0) |> sort(col.id)))
    for asked in ("combine(groupby(V, :who), [:score, :id] => ((s, i) -> i[argmax(s)]) => :i, [:score, :pet] => ((s, p) -> p[argmax(s)]) => :x, :pet => last => :y)",
                  "combine(groupby(V, :who), [:score, :pet] => ((s, p) -> p[argmin(s)]) => :x, [:score, :id] => ((s, i) -> i[argmin(s)]) => :i, :pet => first => :y)")
        line, right = told_line(replace(asked, r"\bV\b" => "open_equals")), Core.eval(Main, Meta.parse(replace(asked, r"\bV\b" => "equals")))
        answer = try collect(Core.eval(Main, Meta.parse(line))) catch problem; sprint(showerror, problem) end
        @test isequal(sort(answer, :who)[:, names(right)], right) || error("$asked was told $line\n$answer\nfor $right")
    end
    # Julia's `isequal` says no where there is nothing, and `==` says nothing (2026-12-28), so the line has the answer in every place but a bare one.
    for q in ("isequal(r.fee, 45)", "isequal(r.vet, \"Ada\")", "coalesce(r.fee > 45, false)", "ismissing(r.fee)"),
            place in ("filter(r -> Q, V)", "filter(r -> !Q, V)", "filter(r -> !Q & (r.id > 2), V)", "filter(r -> !(Q | (r.id > 7)), V)", "filter(r -> Q == (r.id > 4), V)", "filter(r -> !(Q != (r.id > 4)), V)",
                      "transform(V, AsTable(:) => ByRow(r -> ifelse(!Q, \"a\", \"b\")) => :z)", "transform(V, AsTable(:) => ByRow(r -> Q) => :z)")
        asked = replace(place, "Q" => q)
        line, right = told_line(replace(asked, r"\bV\b" => "open_visits")), Core.eval(Main, Meta.parse(replace(asked, r"\bV\b" => "visits")))
        answer = try collect(Core.eval(Main, Meta.parse(line))) catch problem; sprint(showerror, problem) end
        @test isequal(answer, right) || error("$asked was told $line\n$answer\nfor $right")
    end
    # A column that is asked of the pipeline, `open_visits[open_visits.fee .> 45, :]`.
    @test occursin("Inside a step the column is `col.fee`", told(() -> Core.eval(Main, Meta.parse("open_visits[open_visits.fee .> 45, :]"))))
    @test !occursin("Inside a step", told(() -> Core.eval(Main, Meta.parse("open_visits.no_such_name"))))
    # A column without its `col`, where a table at the top has one of that name.
    for (asked, words) in (("visits |> keep(fee > 45)", "has a column called `fee`. In a step of god's it is written `col.fee`"), ("visits |> keep(:fee > 45)", "it is written `col.fee`"),
                           ("visits |> add(twice = :fee * 2)", "it is written `col.fee`"))
        @test occursin(words, try Core.eval(Main, Meta.parse(asked)); "nothing" catch problem; sprint(showerror, problem) end)
    end
    @test !occursin("god", try Core.eval(Main, Meta.parse("sqrt(no_such_name)")) catch problem; sprint(showerror, problem) end)
    paid = told(() -> collect(shops |> add(n = to_number(col.paid))))
    @test occursin("`to_number(when(col.paid != \"n/a\", col.paid, otherwise = missing))`", paid) || error(paid)
    paid = told(() -> collect(shops |> add(n = to_number(when(col.paid != "n/a", col.paid, otherwise = missing)))))
    @test occursin("`replace_text`", paid) || occursin("replace_text(", paid) || error(paid)
    @test sprint(show, groupby(Main.kept, :customer)) == "`groupby` is not one of the verbs. The groups go at the end of the step that works on them: `kept |> summarize(rows = row_count(), by = col.customer)`"
    unread = try describe(Main.kept) catch problem; sprint(showerror, problem) end
    @test occursin("`kept` is a pipeline, which is a plan for a table and not the table. `collect(kept)` makes the table", unread)
    for (act, words) in (
            (() -> collect(orders |> pick(all_but(["day", "price"])))) => "goes in as `pick(all_but(names...))`",
            (() -> orders |> pick(name)) => "A column that is called name is written `col.name`",
            (() -> orders |> pick(!where(starts_with(name, "p")))) => "where(!starts_with(name, \"p\"))",
            (() -> orders |> pick([])) => "this is a list with nothing in it",
            (() -> collect(orders |> summarize(n = row_count(), by = Not(:id)))) => "has no word for every column but `col.id`",
            (() -> orders |> widen([col.customer], col.price)) => "`name` takes one column, with no list around it: `name = col.customer`",
            (() -> orders |> add(x = rank([col.price], desc = true))) => "with no list around it: rank(col.price, desc = true)")
        @test occursin(words, told(act))
    end
    named = try orders |> sort(["price", "id"]) catch problem; sprint(showerror, problem) end
    @test occursin("This step is a list of names, which Julia's own `sort` puts in order", named)
    # A written value in a `where` goes in as it does everywhere.
    @test collect(texts |> add(where(name == "price", 0))).price == [0, 0, 0]
    # Another table with no name is `other_table`, and each one keeps a name of its own.
    many = Dict(:a => DataFrame(id = [1, 2], a = ["x", "y"]), :b => DataFrame(id = [2, 3], b = ["p", "q"]))
    joined = texts |> join(many[:a], by = col.id) |> join(many[:b], by = col.id) |> keep(!matching(many[:a], by = col.id))
    @test written(joined) == "texts\n  then join other_table by [id]\n  then join other_table_2 by [id]\n  then keep where (not matching(other_table, by [id]))" ||
        written(joined) == "table\n  then join other_table by [id]\n  then join other_table_2 by [id]\n  then keep where (not matching(other_table, by [id]))"
    @test isequal(collect(joined |> pick(col.id, col.a, col.b)), DataFrame(id = [3], a = [missing], b = ["q"]))
    # An argument that DataFrames.jl has by another name.
    for (act, words) in (
            (() -> sort(col.a, rev = true)) => "sort(col.a, desc = true)",
            (() -> sort(col.a, col.b, rev = [false, true])) => "sort(col.a, col.b, desc = col.b)",
            (() -> sort(col.a, rev = false)) => "Smallest first is what `sort` does",
            (() -> sort(col.a, by = abs)) => "make that column first with `add`",
            (() -> rank(col.a, rev = true)) => "rank(col.a, desc = true)",
            (() -> join(products, on = :product => :name)) => "by = col.product == col.name",
            (() -> matching(products, on = [:product, :region])) => "by = [col.product, col.region]",
            (() -> join(products, by = col.product, makeunique = true)) => "rename(new_name = col.old_name)",
            (() -> lengthen(col.a, variable_name = :what)) => "name = col.what",
            (() -> widen(col.a, col.b, fill = 0)) => "What an empty cell holds is missing = 0. It needs `giving` beside it",
            (() -> widen(col.a, col.b, combine = maximum)) => "value = largest(col.b)", (() -> widen(col.a, col.b, combine = nrow)) => "value = row_count()",
            (() -> join(products, by = col.product, how = :right)) => "is the same join, starting from the other table",
            (() -> keep(region = "West")) => "keep(col.region == \"West\")",
            (() -> keep(col.price > 5, region = "West")) => "keep((col.price > 5) & (col.region == \"West\"))",
            (() -> add_rows(texts, by = col.id)) => "`add_rows` takes no argument called `by`. It takes the other table and nothing more",
            # A group given to the function was told a `summarize` with a column of the manual's, in an `add` too.
            (() -> average(col.price, by = col.region)) => "`add(answer = average(col.price), by = col.region)` gives it on every row, and `summarize(answer = average(col.price), by = col.region)` one row for each group",
            (() -> rank(col.price, by = [col.a, col.b])) => "beside the answer: `add(answer = rank(col.price), by = [col.a, col.b])`",
            # What the function takes stays in the line: without its `desc` the largest was the last.
            (() -> rank(col.price, desc = true, by = col.a)) => "beside the answer: `add(answer = rank(col.price, desc = true), by = col.a)`",
            (() -> previous(col.price, how_far = 2, by = col.a)) => "`add(answer = previous(col.price, how_far = 2), by = col.a)`",
            (() -> previous(col.price, 2, by = col.a)) => "`add(answer = previous(col.price, 2), by = col.a)`",
            (() -> rolling(col.price, rows = 3, by = col.a)) => "`add(answer = rolling(col.price, rows = 3), by = col.a)`",
            (() -> between(col.price, high = 3)) => "`between` is written `between(column, low, high)`",
            (() -> percentile(col.price, shar = 90)) => "`percentile` takes no argument called `shar`. It is written `percentile(column, share)`",
            (() -> collect(texts |> add(m = largest(col.day), group = ["code", "day"]))) => "`add(m = largest(col.day), by = [col.code, col.day])`",
            (() -> join_rows(col.a, "-", by = col.b)) => "`summarize(answer = join_rows(col.a, \"-\"), by = col.b)`",
            (() -> row_count(by = col.b)) => "`summarize(answer = row_count(), by = col.b)`",
            (() -> average(col.price, digits = 2)) => "`average` takes no argument called `digits`. It is written `average(column)`",
            (() -> pick(col.a, drop = col.b)) => "The columns to leave out go in `all_but`: pick(all_but(col.b))",
            # `with_ties = false` was told `ties = true`, the other way round.
            (() -> take(2, with_ties = false)) => "`take` takes no argument called `with_ties`. Rows level with the last one are left out with nothing said",
            (() -> take_last(2, with_ties = true)) => "Rows level with the last one are `ties`: ties = true",
            # `asc = true` was asked whether `desc` was meant (2026-12-28).
            (() -> sort(col.id, asc = true)) => "`sort` takes no argument called `asc`. Smallest first is what `sort` does with nothing said: sort(col.id)",
            (() -> sort(col.id, ascending = false)) => "Largest first is `desc`: sort(col.id, desc = true)",
            (() -> pick(area = col.region)) => "rename(area = col.region)",
            (() -> take(2, tie = true)) => "Did you mean `ties`?", (() -> take(2, silly = 1)) => "It takes `by`, `ties`")
        @test occursin(words, told(act))
    end
    # R and Python take the number of rows by its name, and Julia asked whether `by` was meant.
    @test isequal(collect(sales |> take(n = 2)), collect(sales |> take(2)))
    # And every argument behind the first, which was Julia's own error.
    for (named, placed) in [
            percentile(col.a, share = 90) => percentile(col.a, 90),
            rolling(average(col.a), rows = 3) => rolling(average(col.a), 3),
            between(col.a, low = 1, high = 3) => between(col.a, 1, 3),
            between(col.a, 1, high = 3) => between(col.a, 1, 3),
            replace_text(col.a, look_for = "x", put_there = "y") => replace_text(col.a, "x", "y"),
            split_text(col.a, cut_on = "-", piece = 2) => split_text(col.a, "-", 2),
            characters_from(col.a, start = 2) => characters_from(col.a, 2),
            characters_from(col.a, start = 2, count = 1) => characters_from(col.a, 2, 1),
            join_rows(col.a, separator = ", ") => join_rows(col.a, ", "),
            round_to(col.a, places = 1) => round_to(col.a, 1)]
        @test named.text == placed.text
    end
    # And what Julia itself refuses has god's step, or god's way of writing it, under Julia's words.
    for (act, words) in (
            (() -> sales |> select(:region)) => "`sales |> pick(col.region)`",
            (() -> sales |> subset(col.revenue > 100)) => "`sales |> keep(col.revenue > 100)`",
            (() -> sales |> groupby(:region)) => "summarize(orders = row_count(), by = col.region)",
            (() -> sales |> subset(:revenue => ByRow(>(100)))) => "`sales |> keep(col.revenue > 100)`",
            (() -> sales |> subset(:cost => ByRow(!ismissing), :region => ByRow(in(["West", "East"])))) =>
                "`sales |> keep((!is_missing(col.cost)) & (is_in(col.region, [\"West\", \"East\"])))`",
            (() -> sales |> leftjoin(copy(products), on = :product)) => "`sales |> join(other, by = col.id)`",
            (() -> sales |> antijoin(copy(products), on = :product)) => "`sales |> keep(!matching(other, by = col.id))`",
            (() -> sales |> first(3)) => "The first 3 rows of a table are `sales |> take(3)`",
            (() -> collect(sales |> rename(uppercase))) => "`rename(upper(name))`", (() -> collect(sales |> rename(n -> "x_" * n))) => "`join_text(\"x_\", name)`",
            (() -> sales |> summarize(n = nrow())) => "`row_count()`",
            (() -> sales |> combine(:revenue => sum => :sold)) => "`sales |> summarize(sold = total(col.revenue))`",
            (() -> sales |> rename(:revenue => :sold, :cost => :paid)) => "`rename` takes `new = old` pairs: rename(sold = col.revenue, paid = col.cost)",
            (() -> sort(:revenue, rev = true)) => "`sales |> sort(col.revenue)`. Largest first is `desc = true` in it",
            (() -> sort(:revenue)) => "rather than `:revenue`: `sales |> sort(col.revenue)`",
            (() -> total(col.revenue, by = col.region)) => "summarize(answer = total(col.revenue), by = col.region)",
            (() -> round_to(col.revenue, digits = 2)) => "`round_to(column, places)`",
            (() -> exp(col.revenue)) => "`exp` works on values", (() -> collect(sales |> add(x = week(col.revenue)))) => "reads part of a date",
            (() -> lastdayofmonth(col.revenue)) => "`lastdayofmonth` works on values")
        @test occursin(words, try act(); "nothing" catch problem; sprint(showerror, problem) end)
    end
    # The engine writes its examples the way Julia does, and in the text form for a sentence in it.
    @test occursin("`==`, `>`, `<`, or `is_in(...)`", told(() -> collect(sales |> keep(col.revenue))))
    @test occursin("`is`, `>`, `<`, or `is in {...}`", told(() -> run("sales then keep where [revenue]")))
    @test occursin("`|> sort(col.when) |> take(2, by = col.region)`. That starts from the earliest, and `sort(col.when, desc = true)` from the latest",
                   told(() -> collect(sales |> take(2, by = col.region))))
    chained = try (1 < col.a < 3) catch problem; sprint(showerror, problem) end
    @test occursin("each question in its own parentheses: keep((1 < col.a) & (...))", chained)
    # `&` stands before `>` in Julia, and the reader's own two sides are shown.
    for (act, words) in (
            (() -> col.price > 1 && col.n < 3) => "keep((col.price > 1) & (...))", (() -> col.price > 1 ? "big" : "small") => "`when(col.price > 1, \"large\", otherwise = \"small\")`",
            (() -> col.price > 1 & col.n < 3) => "`&` is read before `>`, so each question needs its own parentheses: keep((col.price > 1) & (col.n ...))",
            (() -> col.code == "a" | col.code == "b") => "`|` is read before `==`, so each question needs its own parentheses: keep((col.code == \"a\") | (col.code ...))",
            (() -> col[["jan", "feb"]]) => "Name each one, as in `pick(col.jan, col.feb)`", (() -> col[[:jan, :feb]]) => "`total(where(is_in(name, \"jan\", \"feb\")))`")
        @test occursin(words, try act(); "nothing" catch problem; sprint(showerror, problem) end)
    end
    # A variable that took the name of one of god's words. Nothing else here uses this word.
    Core.eval(Main, :(square_root = 5))
    covered = try Core.eval(Main, :(square_root(col.a))) catch problem; sprint(showerror, problem) end
    @test occursin("not callable", covered) && occursin("bring god's word back with `square_root = GrammarOfData.square_root`", covered)
    six = 6
    @test !occursin("god", try six(3) catch problem; sprint(showerror, problem) end)
    # `join` is Julia's too, so a table that is no `DataFrame` reaches Julia's own.
    visits = (region = ["West", "East"], people = [100, 120])
    for (act, words) in (
            (() -> sales |> join(visits, by = col.region)) => "takes the other table as a `DataFrame`",
            (() -> sales |> join(visits)) => "hand it the other table as one: `sales |> join(DataFrame(other), by = col.region)`",
            (() -> sales |> join("products", by = col.product)) => "`join` needs another table, and this is the text \"products\"",
            (() -> sales |> join(col.product, by = col.product)) => "`join` needs another table, and this is `col.product`",
            (() -> sales |> summarize(all = join(col.product, ", "))) => "`join_rows(col.product, \", \")`",
            (() -> DataFrames.groupby(sales, [:region, :product]) |> summarize(n = row_count())) =>
                "this is a table in groups. The groups go in the step that works on them, as `by`: " *
                "`sales |> summarize(orders = row_count(), by = [col.region, col.product])`",
            (() -> [1 2; 3 4] |> take(1)) => "`take` works on a table, and this is a matrix")
        @test occursin(words, try act(); "nothing" catch problem; sprint(showerror, problem) end)
    end
    @test nrow(collect(sales |> join(DataFrame(visits), by = col.region))) == nrow(sales)
    @test join(["a", "b"], ", ") == "a, b" && !occursin("god", try "a"(1) catch problem; sprint(showerror, problem) end)
    # A prompt shows the refusal, and not Julia's words about showing a value.
    @test startswith(sprint(show, MIME"text/plain"(), sales |> pick(col.regoin)), "ERROR: ")
    @test occursin("<pre>ERROR: ", sprint(show, MIME"text/html"(), sales |> pick(col.regoin)))
end

# **A choice of columns in a place of the reader's own**: each way of writing it, the line it is told, and what that line answers.
@testset "a choice of columns in a place of the reader's own" begin
    survey = DataFrame(id = [1, 2, 3, 4], q1 = [1, missing, 5, missing], q2 = [2, missing, missing, 9], note = ["a", missing, missing, "b"])
    wanted = ["q1", "q2"]
    here = Module(:here)
    Core.eval(here, :(using GrammarOfData, DataFrames, Statistics))
    Core.eval(here, :(survey = $survey; wanted = $wanted))
    ask(line) = collect(Core.eval(here, Meta.parse("survey |> $line")))
    means = DataFrame(q1 = [3.0], q2 = [5.5])
    doubled = DataFrame(id = survey.id .* 2, q1 = survey.q1 .* 2, q2 = survey.q2 .* 2, note = survey.note)
    long = DataFrame(id = repeat(1:4, inner = 2), note = repeat(survey.note, inner = 2), item = repeat(["q1", "q2"], 4), answer = [1, 2, missing, missing, 5, missing, missing, 9])
    for (line, right, ways) in (
            ("summarize(where(kind == \"number\", average(value)))", DataFrame(id = [2.5], q1 = [3.0], q2 = [5.5]), (
                "summarize(average(where(kind == \"number\")))", "summarize(where(kind == \"number\"), average(value))", "summarize(where(kind == \"number\", average))",
                "summarize(where(kind == \"number\", mean))", "summarize(where(kind == \"number\", x -> mean(skipmissing(x))))", "summarize(where(kind == \"number\") => mean)",
                "summarize(where(Number, average(value)))")),
            ("summarize(where(is_in(name, \"q1\", \"q2\"), average(value)))", means, (
                "summarize(average(col.q1, col.q2))", "summarize(average([col.q1, col.q2]))", "summarize(where([col.q1, col.q2], average(value)))",
                "summarize(where([:q1, :q2], average(value)))", "summarize(where(wanted, average(value)))")),
            ("summarize(where(starts_with(name, \"q\"), average(value)))", means, (
                "summarize(where(starts_with(\"q\"), average(value)))", "summarize(where(startswith(\"q\"), average(value)))", "summarize(where(r\"^q\", average(value)))",
                "summarize(where(Cols(startswith(\"q\")), average(value)))", "summarize(r\"^q\" => mean)")),
            ("summarize(where(name != \"id\", unique_count(value)))", DataFrame(q1 = [2], q2 = [2], note = [2]), ("summarize(where(Not(:id), unique_count(value)))",)),
            ("summarize(t = total(col.q1) + total(col.q2))", DataFrame(t = [17]), ("summarize(t = total(col.q1, col.q2))",)),
            ("add(where(kind == \"number\", value * 2))", doubled, (
                "add(where(kind == \"number\") * 2)", "add(where(kind == \"number\") .* 2)", "add(where(kind == \"number\"), value * 2)", "add(where(kind == \"number\", x -> x * 2))")),
            ("add(mean = average(where(is_in(name, \"q1\", \"q2\"))))", insertcols(survey, :mean => [1.5, missing, 5, 9]), ("add(mean = average([col.q1, col.q2]))",)),
            ("pick(col.id, where(starts_with(name, \"q\")))", survey[:, 1:3], ("pick(col.id, starts_with(\"q\"))", "pick(col.id, startswith(\"q\"))")),
            ("pick(col.q1, col.q2)", survey[:, 2:3], ("pick(where([col.q1, col.q2]))",)),
            ("rename(where(starts_with(name, \"q\"), upper(name)))", rename(survey, :q1 => :Q1, :q2 => :Q2), (
                "rename(where(starts_with(name, \"q\")), upper(name))", "rename(where(starts_with(name, \"q\")), uppercase)", "rename(where(starts_with(name, \"q\"), uppercase))",
                "rename(upper(where(starts_with(name, \"q\"))))", "rename(where(starts_with(\"q\"), upper(name)))")),
            ("lengthen(col.q1, col.q2, name = col.item, value = col.answer)", long, ("lengthen(where([col.q1, col.q2]), name = col.item, value = col.answer)",)),
            ("keep(where_any(starts_with(name, \"q\"), value > 3))", survey[3:4, :], (
                "keep(any(where(starts_with(name, \"q\"), value > 3)))", "keep(any(where(starts_with(name, \"q\"))) > 3)", "keep(where(starts_with(name, \"q\"), value > 3))",
                "keep(where(starts_with(name, \"q\")) > 3)", "keep(where_any(where(starts_with(name, \"q\")), value > 3))", "keep(where_any(starts_with(name, \"q\")) > 3)",
                "keep(where_any(starts_with(\"q\"), value > 3))", "keep(where_any(starts_with(name, \"q\"), >(3)))", "keep(where_any(starts_with(name, \"q\"), x -> x > 3))")),
            ("keep(where_every(starts_with(name, \"q\"), value < 3))", survey[1:1, :], ("keep(all(where(starts_with(name, \"q\"), value < 3)))",)),
            ("keep(where_any(is_in(name, \"q1\", \"q2\"), value > 3))", survey[3:4, :], ("keep(where_any([col.q1, col.q2], value > 3))", "keep([col.q1, col.q2] > 3)")),
            ("keep(where_any(is_in(name, \"q1\", \"q2\"), is_missing(value)))", survey[2:4, :], ("keep(is_missing([col.q1, col.q2]))", "keep(ismissing([col.q1, col.q2]))")),
            ("keep(average(where(is_in(name, \"q1\", \"q2\"))) > 3)", survey[3:4, :], ("keep(average([col.q1, col.q2]) > 3)",)),
            ("keep(where_every(starts_with(name, \"q\"), !is_missing(value)))", survey[1:1, :], ("drop_missing(where(starts_with(name, \"q\")))", "drop_missing(starts_with(\"q\"))")),
            ("keep(where_any(kind == \"number\", value > 3))", survey[3:4, :], ("keep(value > 3)",)),
            ("add(where(name != \"note\", value * 2))", doubled, ("add(where(all_but(col.note), value * 2))",)),
            ("summarize(average_q1 = average(col.q1), average_q2 = average(col.q2))", DataFrame(average_q1 = [3.0], average_q2 = [5.5]), ("summarize([:q1, :q2] .=> mean)",)))
        answer = ask(line)
        @test names(answer) == names(right) && isequal(Matrix{Any}(answer), Matrix{Any}(right)) || error("$line\n$answer")
        for way in ways
            said = told(() -> ask(way))
            @test occursin(line, said) || error("$way was told: $said")
        end
    end
    @test occursin("`add(t = total(where(starts_with(name, \"q\"))))`", told(() -> ask("add(t = sum(where(starts_with(name, \"q\"))))")))
    @test occursin("`is_in(name, \"q1\", \"q2\")`", told(() -> ask("summarize(where(name == [\"q1\", \"q2\"], average(value)))")))
    @test occursin("`(col.q1 > 3) | (col.q2 > 3)`", told(() -> ask("keep(any([col.q1, col.q2] .> 3))")))
    joined = try ask("pick(where(kind == \"number\") && where(kind == \"text\"))") catch problem; sprint(showerror, problem) end
    @test occursin("A `where` holds the whole question", joined)
end

@testset "the kinds a column may hold" begin
    kinds = DataFrame(small = Int8[1, 2], big = big.([1, 2]), third = [1 // 3, 1 // 4], half = Float16[1.5, 2.5],
                      word = [:a, :b], letter = ['x', 'y'], none = [missing, missing], any = Any[1, missing],
                      day = [Date(2026, 1, 2), missing], at = [DateTime(2026, 1, 2, 3), missing], yes = [true, missing])
    answer = kinds |> take(2) |> collect
    @test names(answer) == names(kinds) && nrow(answer) == 2
    @test answer.word == ["a", "b"] && answer.big == [1, 2] && all(ismissing, answer.none)
    @test isequal(answer.day, kinds.day) && isequal(answer.at, kinds.at) && isequal(answer.yes, kinds.yes)
    # A sum of numbers kept in 8 bits does not fit in 8 bits.
    @test (DataFrame(n = Int8[100, 100]) |> summarize(t = total(col.n)) |> collect).t == [200]
    # A column that DuckDB's package cannot read comes along as it is, and is refused where a
    # sentence looks into it.
    for (values, holds) in ([[1], [2], Int[]] => "lists", [Day(1), Day(2), Day(3)] => "lengths of time",
                            [1im, 2im, 3im] => "complex numbers", Any[1, "a", true] => "values of more than one kind")
        odd = DataFrame(n = [1, 2, 3], zone = ["b", "a", "b"], odd = values)
        @test (odd |> keep(col.n > 1) |> sort(col.n, desc = true) |> collect).odd == values[[3, 2]]
        @test (odd |> pick(col.n, col.odd) |> take(1) |> collect).odd == values[1:1]
        @test (odd |> rename(kept = col.odd) |> add(twice = col.n * 2) |> collect).kept == values
        @test isequal((DataFrame(n = [3, 4]) |> join(odd, by = col.n) |> collect).odd, [values[3], missing])
        for refusal in (() -> odd |> drop_duplicates() |> collect, () -> odd |> keep(!is_missing(col.odd)) |> collect, () -> odd |> add_rows(odd) |> collect)
            @test occursin("its column `odd` holds $holds, which", told(refusal))
        end
    end
    @test occursin("unknown", G.columns_of(G.hold(DataFrame(a = [[1], [2]]))))
    @test isempty(DataFrame(a = Int[]) |> keep(col.a > 1) |> collect)
    # A named tuple is a table whose columns need not be of one length, and each is read to the
    # table's last row. A count by the short one was 3, of a table of 5.
    for n in (5, 60_000)
        short = (id = collect(1:n), zone = fill("a", n - 2))
        for sentence in ("short then summarize [n] as row_count() by [zone]", "short then sort [zone], [id] then take 2", "short then keep where [id] > 2")
            @test occursin("the table `short` cannot be read: it has $n rows, and its column `zone` has $(n - 2) values", told(() -> run(sentence; short)))
        end
    end
end

@testset "a time in a zone of its own is read in UTC, and that is said" begin
    shown = DateTime.(["2026-01-15T08:30:00", "2026-01-15T19:45:00", "2026-01-16T09:10:00"])
    visits = DataFrame(id = 1:3, at = Zones.ZonedDateTime.(shown, Ref(Zones.CHICAGO)), kept = Zones.ZonedDateTime.(shown, Ref(Zones.UTC)))
    visits[!, "left at"] = [missing; visits.at[2:3]]
    @eval Main visits = $visits
    """The first line of each note on a zone, and the answer."""
    noted(plan) = noted(() -> collect(plan))
    function noted(act::Function)
        logger = Test.TestLogger()
        answer = Base.CoreLogging.with_logger(act, logger)
        said = [String(first(split(record.message, '\n'))) for record in logger.logs]
        return filter(contains("kept in the time zone"), said), answer
    end
    said, answer = noted(visits |> add(h = hour(col.at), d = to_date(col.at)))
    @test answer.h == [14, 1, 15]
    @test said == ["assumption: `col.at` is kept in the time zone America/Chicago, and god reads a time in UTC, so `hour(col.at)` and " *
                   "`to_date(col.at)` are worked out in UTC. To read the clock that `col.at` shows, take its zone away first: visits.at = DateTime.(visits.at)"]
    # Where only the moment counts nothing is said, nor of a time in UTC.
    for quiet in (visits |> sort(col.at) |> take(2), visits |> summarize(n = row_count(), by = col.at), visits |> add(h = hour(col.kept)))
        @test isempty(first(noted(quiet)))
    end
    # A value without a zone is one in UTC, and one with a zone says how it is written there.
    @test length(first(noted(visits |> keep(col.at < DateTime(2026, 1, 15, 12))))) == 1
    @test occursin("beside one write the value in UTC: `DateTime(value, UTC)`", told(() -> visits |> keep(col.at < visits.at[1])))
    # A table with no name of its own.
    @test occursin("first: your_data.at = ", only(first(noted(visits[1:2, [:id, :at]] |> add(h = hour(col.at))))))
    seen = visits |> join(DataFrame(id = 1:2, seen = visits.kept[1:2]), by = col.id) |> add(h = hour(col.seen))
    @test isempty(first(noted(seen)))
    seen = visits |> join(DataFrame(id = 1:2, seen = Zones.ZonedDateTime.(shown[1:2], Ref(Zones.CHICAGO))), by = col.id) |> add(h = hour(col.seen))
    @test occursin("first: your_data.seen = ", only(first(noted(seen))))
    # The lines, run: each gives back the clock that the table shows.
    for (column, hours) in ("at" => [8, 19, 9], "left at" => [missing, 19, 9])
        asked() = noted(() -> run("visits then add [h] as hour([$column])"; visits = Main.visits))
        line = last(split(only(first(asked())), "take its zone away first: "))
        Core.eval(Main, Meta.parse(line))
        said, answer = Base.invokelatest(asked)
        @test isempty(said) && isequal(answer.h, hours)
    end
end

"""Do something in a folder whose `data/` holds these files."""
in_folder(act; files...) = mktempdir() do folder
    mkdir(joinpath(folder, "data"))
    foreach(((name, text),) -> write(joinpath(folder, "data", "$name.csv"), text), pairs(files))
    cd(act, folder)
end
SURVEY = "respondent,answer\n1001,often\n1002,NA\n"

# A category as CategoricalArrays writes one, small enough to be here: a value that knows
# all the values there are, in an order that is not the letters'.
struct Category
    value::String
    order::Vector{String}
end
G.DataAPI.unwrap(c::Category) = c.value
struct Categories <: AbstractVector{Category}
    values::Vector{String}
    order::Vector{String}
end
Base.size(c::Categories) = size(c.values)
Base.getindex(c::Categories, i::Int) = Category(c.values[i], c.order)
Base.copy(c::Categories) = Categories(copy(c.values), c.order)
G.DataAPI.levels(c::Categories) = c.order

@testset "a category that is only carried keeps its order" begin
    week, other = ["Mon", "Tue", "Fri"], ["Fri", "Tue", "Mon"]
    visits = DataFrame(day = Categories(["Fri", "Mon", "Tue"], week), n = [1, 2, 3])
    more(order) = DataFrame(day = Categories(["Fri"], order), n = [9])
    days(plan, name = :day) = collect(plan)[!, name]
    kept(column) = eltype(column) <: Category && all(c -> c.order == week, column)
    @test kept(days(visits |> keep(col.n > 1)))
    @test kept(days(visits |> rename(weekday = col.day), :weekday))
    @test kept(days(visits |> summarize(n = total(col.n), by = col.day)))
    @test kept(days(visits |> add_rows(more(week))))
    @test isempty(days(visits |> keep(col.n > 9)))
    # What a sentence means is as it was: a category is text, and sorts by its letters.
    @test G.DataAPI.unwrap.(days(visits |> sort(col.day))) == ["Fri", "Mon", "Tue"]
    @test days(visits |> add(day = upper(col.day))) == ["FRI", "MON", "TUE"]
    @test days(visits |> add_rows(more(other))) == ["Fri", "Mon", "Tue", "Fri"]
    @test days(visits |> add_rows(DataFrame(day = ["Holiday"], n = [9]))) == ["Fri", "Mon", "Tue", "Holiday"]
end

"""Plain text that says its own order, as a table of gog's does."""
struct Ordered <: AbstractVector{String}
    values::Vector{String}
    levels::Vector{String}
end
Base.size(column::Ordered) = size(column.values)
Base.getindex(column::Ordered, i::Int) = column.values[i]
Base.setindex!(column::Ordered, value, i::Int) = (column.values[i] = value; column)
Base.similar(column::Ordered, ::Type{String}, dims::Dims{1}) = Ordered(Vector{String}(undef, dims), column.levels)

@testset "and so does a column that says its order itself" begin
    week, other = ["Mon", "Tue", "Fri"], ["Fri", "Tue", "Mon"]
    visits = DataFrame(day = Ordered(["Fri", "Mon", "Tue"], week), n = [1, 2, 3])
    kept(plan) = (day = collect(plan).day; day isa Ordered && day.levels == week)
    @test kept(visits |> keep(col.n > 1))
    @test kept(visits |> sort(col.n, desc = true))
    @test kept(visits |> summarize(n = total(col.n), by = col.day))
    @test collect(visits |> sort(col.n, desc = true)).day == ["Tue", "Mon", "Fri"]
    @test !kept(visits |> add_rows(DataFrame(day = Ordered(["Fri"], other), n = [9])))
end

# Which columns of an answer are the reader's own is the engine's to say, and
# `god-core/tests/places.rs` holds that to every step. Here the same sentences are answered
# both ways, and have to agree in every value and every kind of column.
@testset "an answer is put together from the reader's own rows" begin
    n = 300
    some(values) = [i % 5 == 0 ? missing : value for (i, value) in enumerate(values)]
    kinds = DataFrame(n = 1:n, small = Int8.(mod.(1:n, 100)), part = some(Float32.(1:n)), text = some(string.("é", 1:n)), yes = BitVector(isodd.(1:n)), none = fill(missing, n),
                      on = some(Date(2026) .+ Day.(1:n)), at = DateTime(2026) .+ Hour.(1:n), id = Symbol.("s", 1:n), big = big.(1:n))
    rename!(kinds, :small => "k, %\t")
    seen = DataFrame(n = [3, 3, 5, 900], by_whom = ["x", missing, "z", "w"])
    function answered_whole(sentence)
        held = Dict("kinds" => G.hold(kinds), "seen" => G.hold(seen))
        sources = String.(split(G.ask(["--needs"], sentence), '\n'; keepempty = false))
        sql = G.ask([G.columns_args(held, sources);], sentence)
        lock(G.LOCK) do
            there = G.connection()
            foreach(name -> G.DuckDB.register_table(there, held[name], name), sources)
            answer = try
                G.fetch_rows(there, sql)
            finally
                foreach(name -> G.DuckDB.unregister_table(there, name), sources)
            end
            G.as_it_came!(answer, (held[name] for name in sources))
            answer
        end
    end
    for sentence in ("kinds", "kinds then keep where [n] > 100", "kinds then keep where [n] > 999", "kinds then sort [part] descending, [n]",
                     "kinds then add [n] as [n] * 2, [again] as [yes]", "kinds then rename [m] as [n], [when] as [at] then pick all_but [yes]",
                     "kinds then sort [n] descending then take 2 by [yes]", "kinds then join seen by [n] then sort [n], [by_whom]",
                     "kinds then join seen by [n] unmatched \"none\" then sort [n], [by_whom]", "kinds then join seen by [n] unmatched \"both\" then sort [n], [by_whom]",
                     "kinds then drop_missing [text] then sort [n] then add [r] as running_total([part]) by [yes]")
        from_places, whole = run(sentence; kinds, seen), answered_whole(sentence)
        @test names(from_places) == names(whole) && eltype.(eachcol(from_places)) == eltype.(eachcol(whole))
        @test isequal(from_places, whole)
    end
    answer = collect(kinds |> add(m = col.n * 2))
    answer.at[1] = DateTime(1999)
    @test kinds.at[1] == DateTime(2026, 1, 1, 1)
    # A row stays where the reader's table has it until a sentence sorts.
    n = 6000
    rides = DataFrame(id = 1:n, zone = string.(mod.((1:n) .* 7919, 501)))
    zones = DataFrame(zone = string.(mod.((1:501) .* 13, 501)), size = 1:501)
    for plan in (rides |> add(usual = average(col.id), by = col.zone), rides |> join(zones, by = col.zone), rides |> keep(matching(zones, by = col.zone)))
        @test collect(plan).id == 1:n
    end
    # Rows that a step adds stand behind them: the other table's in its order, and new combinations
    # smallest first. A `sort` holds past the step that takes its column away.
    rides.day = mod.((1:n) .* 31, 40)
    far(some, size) = vcat(zones, DataFrame(zone = string.("far ", 1:some), size = size))
    both = collect(rides |> join(far(300, 900:-1:601), by = col.zone, unmatched = "both"))
    @test isequal(both.id, [1:n; fill(missing, 300)]) && both.size[n + 1:end] == 900:-1:601
    late = DataFrame(id = n + 300:-1:n + 1, zone = string.(1:300), day = 7)
    @test collect(rides |> add_rows(late) |> add(usual = average(col.id), by = col.zone)).id == [1:n; late.id]
    seats = collect(DataFrame(id = 1:6, hall = [3, 1, 3, 2, 1, 2], row = [2, 2, 1, 1, 3, 3]) |> add_combinations(col.hall, col.row))
    @test isequal(seats.id, [1:6; fill(missing, 3)]) && seats.hall == [3, 1, 3, 2, 1, 2, 1, 2, 3] && seats.row == [2, 2, 1, 1, 3, 3, 1, 2, 3]
    few = rides[1:12, :]
    @test collect(few |> sort(col.day) |> pick(col.id, col.zone) |> join(far(50_000, 1), by = col.zone)).id == few.id[sortperm(few.day)]
    # And so it does where one table is joined twice behind it.
    @test collect(rides |> sort(col.day) |> join(zones, by = col.zone) |> rename(first = col.size) |> join(zones, by = col.zone)).id == rides.id[sortperm(rides.day)]
    # Added rows stand behind the others where a hole goes first too, and tied groups in the groups' own order.
    jan, feb = DataFrame(who = ["Ana", "Ben", "Cem"], paid = [missing, 20, missing]), DataFrame(who = ["Dee", "Eva"], paid = [missing, 5])
    @test collect(jan |> add_rows(feb) |> sort(col.paid, missing = "first")).who == ["Ana", "Cem", "Dee", "Eva", "Ben"]
    @test collect(jan |> add_rows(feb) |> sort(col.paid, missing = "first") |> take(1)).who == ["Ana"]
    shops = DataFrame(shop = repeat(["Ulm", "Bonn", "Kiel", "Jena", "Hof", missing], 2), paid = 1:12)
    top = shops |> summarize(n = row_count(), by = col.shop) |> sort(col.n, desc = true) |> fill_missing(shop = "none") |> add(share = col.n / total(col.n)) |> take(3)
    @test unique([collect(top).shop for _ in 1:20]) == [["Bonn", "Hof", "Jena"]]
    # A row of a group finds one row of another table, and that row's place is not the group's own.
    busiest = collect(rides |> summarize(trips = row_count(), by = [col.zone, col.day]) |> join(zones, by = col.zone) |> sort(col.trips, desc = true) |> take(1, by = col.day))
    @test Base.sort(busiest.day) == 0:39
    # A long table is read on every core, and its rows stand as they did, those that tie too.
    n = 400_000
    rides = DataFrame(id = mod.((1:n) .* 7919, n), zone = string.("z", mod.((1:n) .* 31, 501)), fare = mod.(1:n, 97) ./ 4)
    kept = collect(rides |> keep(col.fare > 10) |> add(twice = col.fare * 2))
    @test kept.id == rides.id[rides.fare .> 10] && kept.twice == 2 .* kept.fare
    @test collect(rides |> sort(col.fare)).id == rides.id[sortperm(rides.fare)]
    halls = DataFrame(zone = ["z3", "z1", "z3"], hall = ["a", missing, "c"])
    joined, several = collect(rides |> join(halls, by = col.zone)), Dict("z1" => [missing], "z3" => ["a", "c"])
    @test joined.id == [id for (id, zone) in zip(rides.id, rides.zone) for _ in get(several, zone, [missing])]
    @test isequal(joined.hall, [hall for zone in rides.zone for hall in get(several, zone, [missing])])
    # Two rows are alike in every column, also in one that no other step reads.
    twice = DataFrame(zone = ["a", "a", "a", "b"], day = [1, 1, 2, 1])
    @test collect(twice |> drop_duplicates() |> summarize(n = row_count(), by = col.zone)).n == [2, 1]
    # A sentence asked again over the same columns is not asked twice, and its note is said again.
    empty!(G.ANSWERED)
    noted() = collect(kinds |> join(seen))
    @test_logs (:info,) match_mode = :any noted()
    held = length(G.ANSWERED)
    @test_logs (:info,) match_mode = :any noted()
    @test held > 0 && length(G.ANSWERED) == held
end

@testset "rows are put in order by their places, and picked by them" begin
    # Whole numbers with some missing, a place for each of several rows, and none at all.
    n = 5000
    some(values, every) = [mod(i, every) == 0 ? missing : value for (i, value) in enumerate(values)]
    first_one, second = some(mod.((1:n) .* 7919, 300) .+ 1, 11), some(mod.((1:n) .* 104_729, 40) .+ 1, 7)
    @test G.in_order([first_one, second], [300, 40]) == sortperm(collect(zip(coalesce.(first_one, 301), coalesce.(second, 41))))
    @test G.in_order([second], [40]) == sortperm(coalesce.(second, 41))
    @test G.in_order([[2, 5, missing], [9, 1, 3]], [9, 9]) === nothing && G.in_order([Int[]], [0]) === nothing
    @test isequal(G.rows_at(["a", "b"], [2, missing, 1]), ["b", missing, "a"]) && eltype(G.rows_at(["a", "b"], [2, 1])) == String
    @test isequal(G.rows_at(String[], [missing, missing]), [missing, missing]) && isempty(G.rows_at([1, 2], Int[]))
    week = ["Mon", "Tue", "Fri"]
    days = Categories(["Fri", "Mon"], week)
    picked = G.own_rows_at(days, [2, missing, 1])
    @test isequal([ismissing(day) ? missing : G.DataAPI.unwrap(day) for day in picked], ["Mon", missing, "Fri"]) && nonmissingtype(eltype(picked)) <: Category && picked[1].order == week
    @test isequal(G.own_rows_at(Categories(String[], week), [missing]), [missing])
end

@testset "the engine is called in this process, and started where it cannot be" begin
    program = G.engine()
    functions = G.library(program)
    if functions === nothing
        @info "no library beside the engine, so it is not compared. A skip is not a pass"
    else
        for (args, text) in ((["--columns", "region:text,revenue:number"], "sales then keep where [region] is \"é\\t%\" then take 3"), (["--columns", "region:text"], "sales then keep where [regoin] is 1"),
                             (["--vocabulary"], ""), (["--no-such-option"], ""), (["--columns", "aé b:number+,c:text", "--places"], "sales then add [d] as [aé b] * 2"))
            @test G.ask_library(functions, args, text) == G.ask_program(program, args, text)
        end
        long = "sales then keep where [n] > 0" * " then keep where [n] > 0"^9000
        @test G.ask_library(functions, ["--columns", "n:number"], long) === nothing
        @test G.ask_library(functions, ["--columns", "a\0b:number"], "sales") === nothing
    end
    # An engine in a folder of its own, with no library beside it, with one, and with an older one.
    mktempdir() do folder
        alone = cp(program, joinpath(folder, basename(program)))
        @test G.library(alone) === nothing
        beside = joinpath(folder, G.LIBRARY)
        write(beside, "not a library")
        @test G.library(alone) === nothing
        if functions !== nothing
            cp(joinpath(dirname(program), G.LIBRARY), joinpath(mkdir(joinpath(folder, "built")), G.LIBRARY))
            again = cp(program, joinpath(folder, "built", basename(program)))
            @test G.library(again) !== nothing
            old = Base.Filesystem.open(joinpath(folder, "built", G.LIBRARY), Base.Filesystem.JL_O_RDWR)
            Base.Filesystem.futime(old, time() - 3600, time() - 3600)
            close(old)
            @test G.library(again) === nothing
        end
    end
end

# `Pkg.add` unpacks the engine into a folder of Julia's, which `Artifacts.toml` names by its hash.
@testset "the engine that came with the package is found" begin
    program = G.engine()
    mktempdir() do folder
        Artifacts.with_artifacts_directory(joinpath(folder, "artifacts")) do
            listing = joinpath(folder, "Artifacts.toml")
            @test G.fetched(listing) === nothing
            hash = Artifacts.create_artifact(into -> foreach(name -> isfile(joinpath(dirname(program), name)) && cp(joinpath(dirname(program), name), joinpath(into, name)), (G.EXE, G.LIBRARY)))
            Artifacts.bind_artifact!(listing, "god_engine", hash; platform = Base.BinaryPlatforms.HostPlatform())
            found = G.fetched(listing)
            @test found == joinpath(folder, "artifacts", bytes2hex(hash.bytes), G.EXE)
            @test G.ask_program(found, ["--version"], "")[1] == G.ask_program(program, ["--version"], "")[1]
            @test (G.library(found) === nothing) == (G.library(program) === nothing)
            # A list for another computer, and one whose archive was not downloaded.
            other = joinpath(folder, "other.toml")
            Artifacts.bind_artifact!(other, "god_engine", hash; platform = Base.BinaryPlatforms.Platform("powerpc64le", "linux"))
            @test G.fetched(other) === nothing
            Artifacts.remove_artifact(hash)
            @test G.fetched(listing) === nothing
        end
    end
end

@testset "with no sort, first and last are the first row and the last one" begin
    rows = DataFrame(v = [i * 37 % 61 for i in 1:60], shop = repeat(["c", "b", "a"], 20))
    ends(steps) = (answer = collect(steps |> summarize(first = first(col.v), last = last(col.v))); [answer.first; answer.last])
    @test ends(rows |> add(place = rank(col.v))) == [37, 24] && ends(rows |> add(part = col.v / total(col.v), by = col.shop)) == [37, 24]
    sold = DataFrame(month = [3, 1, 2, 1, 3, 2, 4], price = [30, 5, 20, 5, 1, 2, 7])
    index = collect(sold |> summarize(rev = total(col.price), by = col.month) |> add(base = first(col.rev), last = last(col.rev)))
    @test index.rev == [10, 22, 31, 7] && all(==(10), index.base) && all(==(7), index.last)
    @test Matrix(collect(DataFrame(i = 1:300_000) |> summarize(first = first(col.i), last = last(col.i)))) == [1 300_000]
end

# `god-core/tests/places.rs` holds that every step answers the same.
@testset "text goes by number where its letters are not read" begin
    words = ["b", "", "é", "10", "Z", "9", "a", "가", missing]
    in_order = ["", "10", "9", "Z", "a", "b", "é", "가"]
    text = repeat(words, 10_000)
    numbers, texts = G.by_number(text)
    @test texts == in_order && isequal([ismissing(n) ? missing : texts[n] for n in numbers], text)
    @test G.by_number(["b", "a"]) == ([2, 1], ["a", "b"])
    many = string.(1:20_000)
    @test G.by_number(many) === nothing && G.by_number(Union{Missing, String}[missing]) === nothing && G.by_number(String[]) === nothing
    numbers, texts = G.by_number(many, 30_000)
    @test texts == sort(many) && texts[numbers] == many
    # A whole answer, from a table handed over as it is and as a long one is.
    n = 900
    rides = DataFrame(word = [words[mod(i * 7, 9) + 1] for i in 1:n], day = mod.(1:n, 5), fare = mod.((1:n) .* 31, 209) ./ 8)
    kinds = DataFrame(word = ["b", "가", missing], hall = ["x", missing, "é"])
    function read_as_long(rows, act)
        was = G.LONG[]
        G.LONG[] = rows
        try
            return act()
        finally
            G.LONG[] = was
        end
    end
    for plan in (rides |> sort(col.word), rides |> sort(col.word, col.fare, desc = col.word) |> add(m = col.fare * 2), rides |> summarize(n = row_count(), d = unique_count(col.word), by = col.day),
                 rides |> summarize(n = row_count(), f = total(col.fare), by = [col.word, col.day]), rides |> pick(col.day, col.word) |> drop_duplicates(),
                 rides |> sort(col.fare) |> add(p = previous(col.fare), by = col.word), rides |> sort(col.fare) |> take(2, by = col.word) |> rename(said = col.word),
                 rides |> join(kinds, by = col.word) |> sort(col.hall, col.fare), rides |> join(kinds, by = col.word, unmatched = "this") |> pick(col.word, col.hall),
                 rides |> widen(name = col.day, value = total(col.fare), by = col.word), rides |> add(usual = average(col.fare), by = col.word))
        by_number, as_text = read_as_long(-1, () -> collect(plan)), read_as_long(typemax(Int), () -> collect(plan))
        @test isequal(by_number, as_text) && eltype.(eachcol(by_number)) == eltype.(eachcol(as_text)) && nrow(by_number) > 0
    end
end

# **A long table that stands in the order it is to be sorted in is not sorted** (2026-12-26). What
# stands so is asked of the values, with no missing one and in the order the engine has them.
@testset "a table that stands in order is not sorted" begin
    was, G.LONG[] = G.LONG[], -1
    try
        stands(table, keys...) = G.stands_sorted(G.hold(table), [Symbol(key[1]) => key[2] for key in keys], Dict{Symbol, Any}())
        steps = repeat(1:2000; inner = 5)
        kinds = DataFrame(whole = steps, small = Int8.(steps .÷ 20), part = steps ./ 4, maybe = Vector{Union{Missing, Int}}(steps), day = Date(2026, 1, 5) .+ Day.(steps), time = DateTime(2026, 1, 5) .+ Second.(steps),
                          yes = steps .> 1000, word = [string("z", lpad(n, 4, '0'), "é") for n in steps])
        @test filter(name -> !stands(kinds, (name, false)), names(kinds)) == []
        out = replace(1:nrow(kinds), 7000 => 3)
        emptied(column) = [i == 7000 ? missing : v for (i, v) in enumerate(column)]
        @test filter(name -> stands(DataFrame(x = kinds[out, name]), (:x, false)) || stands(DataFrame(x = emptied(kinds[!, name])), (:x, false)), names(kinds)) == []
        @test [stands(DataFrame(x = [steps; 1]), (:x, false)), stands(DataFrame(x = [2; steps]), (:x, false)), stands(DataFrame(x = [NaN; steps]), (:x, false))] == [false, false, false]
        @test [stands(DataFrame(x = reverse(steps)), (:x, true)), stands(DataFrame(x = reverse(steps)), (:x, false)), stands(kinds, (:whole, true)), stands(DataFrame(x = reverse(kinds.word)), (:x, true)), stands(DataFrame(x = 0 .* steps), (:x, true))] == [true, false, false, true, true]
        # A second column is asked about where the first is level.
        second = DataFrame(n = steps, m = repeat([3, 2, 2, 1, 0]; outer = 2000), x = repeat([1.0, 1.0, 2.0, missing, 5.0]; outer = 2000))
        @test [stands(second, (:n, false), (:m, true)), stands(second, (:n, false), (:m, false)), stands(second, (:n, false), (:m, true), (:x, false)), stands(second, (:n, false), (:x, false)), stands(second, (:m, true), (:n, false))] == [true, false, true, false, false]
        @test !stands(DataFrame(x = [[1], [2]]), (:x, false)) && !stands(DataFrame(x = [Time(1), Time(2)]), (:x, false))

        rides = kinds[1:200, :]
        rides.n = 1:200
        rides.x = [mod(n, 7) == 3 ? missing : mod(n * 31, 17) for n in 1:200]
        rides.shop = string.("s", mod.(1:200, 3))
        shops = DataFrame(shop = ["s2", "s0", "s2"], town = ["é", missing, "a"])
        for sentence in ("sort [n]", "sort [word], [n] then add [b] as previous([x]), [s] as running_total([x]) by [shop]", "keep where [x] > 3 then sort [day] then take 9", "sort [part] then add [r] as rolling(average([x]), 3) then take 20",
                         "sort [time] then summarize [a] as first([x]), [z] as last([x]) by [shop]", "sort [maybe] then take 2 by [shop]", "sort [whole] then take_last 4", "join shops by [shop] then sort [n] then add [k] as row_number()",
                         "sort [small], [n] then join shops by [shop] then pick [n, town]", "sort [yes], [n] then sort [x] then pick [n, x]")
            asked = G.Asked(G.ask([G.columns_args(Dict("rides" => G.hold(rides), "shops" => G.hold(shops)), occursin("shops", sentence) ? ["rides", "shops"] : ["rides"]; comes_back = true); "--places"; "--any-order"], "rides then $sentence"))
            @test G.stands_sorted(G.hold(rides), asked.sorted, Dict{Symbol, Any}())
            now = run("rides then $sentence"; rides, (occursin("shops", sentence) ? (; shops) : (;))...)
            G.LONG[] = typemax(Int)
            sorted = run("rides then $sentence"; rides, (occursin("shops", sentence) ? (; shops) : (;))...)
            G.LONG[] = -1
            @test names(now) == names(sorted) && all(isequal(a, b) || isapprox(collect(skipmissing(a)), collect(skipmissing(b))) for (a, b) in zip(eachcol(now), eachcol(sorted)))
        end
    finally
        G.LONG[] = was
    end
    @test !G.stands_sorted(G.hold(DataFrame(x = 1:9)), [:x => false], Dict{Symbol, Any}())
end

# From a file, so that nothing here needs a connection. `parity/julia.py` holds every one
# of the book's tables to what Python reads.
@testset "a table by its name" begin
    in_folder(survey = SURVEY) do
        @test god_table("survey").respondent == [1001, 1002]
        @test isequal(god_table("survey").answer, ["often", missing])
        @test god_table("survey"; text = ()).respondent == [1001, 1002]
        for kept in ("respondent", ["respondent"], ("respondent",), [SubString("respondent")])
            @test god_table("survey"; text = kept).respondent == ["1001", "1002"]
        end
        @test nrow(god_table("survey") |> keep(col.answer == "often") |> collect) == 1
        @test occursin("no column called `reply`", told(() -> god_table("survey"; text = "reply")))
        @test occursin("names the columns to keep as text", told(() -> god_table("survey"; text = 1)))
        @test occursin("is not a table name", told(() -> god_table("data/survey.csv")))
        @test occursin("takes one table name", told(() -> god_table(:survey)))
    end
    # The book's own table is said to be the book's, once: a reader's `orders.csv` lies elsewhere.
    empty!(G.SAID_FETCHED)
    @test_logs (:info, "note: `orders` is loaded from the book's website, because there is no file `data/orders.csv` here") G.note_fetched("orders")
    @test_logs G.note_fetched("orders")
end

# **A table in the connection starts a sentence as a `DataFrame` does.** The suites of R and Python
# ask the same of it, line for line. `parity/attached.py` and `parity/warehouse.py` ask real servers.
@testset "a table in a database" begin
    there, second = DBInterface.connect(DuckDB.DB), DBInterface.connect(DuckDB.DB)
    foreach(sql -> DBInterface.execute(there, sql), (
        "ATTACH ':memory:' AS far", "CREATE SCHEMA far.shop",
        "CREATE TABLE far.shop.orders AS SELECT * FROM (VALUES ('West', 100, 1), ('West', 250, 2), ('East', 400, 1)) t(region, revenue, customer)",
        "CREATE TABLE far.shop.customers AS SELECT 1 AS id, 'Ada' AS person", "CREATE TABLE far.shop.broken AS SELECT 1e300::DOUBLE AS big, 'a' AS word",
        "CREATE TABLE far.shop.stock AS SELECT 50000::INTEGER AS price, 5::UTINYINT AS held, 7::BIGINT AS id, 1.5 AS cost",
        "CREATE TABLE clients AS SELECT 'there' AS place, 1 AS customer", "CREATE TABLE only_there AS SELECT 'there' AS place, 1 AS customer, true AS paid"))
    @test occursin("no connection is in use. Give god the connection first", told(() -> god_table("far.shop.orders")))
    @test occursin("is the name of a table in a database, and no connection is in use.\n  Give god the connection first: use_engine(connection)",
                   told(() -> run("far.shop.orders then take 1")))
    use_engine(there)
    orders, customers = god_table("far.shop.orders"), god_table("far.shop.customers")

    # Showing one gives its columns and no rows, at a prompt and in a notebook.
    @test sprint(show, MIME"text/plain"(), orders) == sprint(print, orders) == "far.shop.orders, a table in the connection\ncolumns: region, revenue, customer"
    @test !showable(MIME"text/html"(), orders) && showable(MIME"text/html"(), orders |> take(1))
    many = god_table("far.shop.orders")
    append!(G.table_there(many).columns, string.("column_", 1:9))
    @test sprint(print, many) == "far.shop.orders, a table in the connection\ncolumns: region, revenue, customer, column_1, column_2, column_3, column_4,\n         column_5, column_6, column_7, column_8, column_9"

    @test collect(orders |> keep(col.region == "West") |> summarize(total = total(col.revenue))).total == [350]
    @test written(orders |> take(1)) == "far.shop.orders\n  then take 1"
    @test run(written(orders |> sort(col.revenue) |> take(1))).revenue == [100]
    @test isequal(collect(orders |> join(customers, by = col.customer == col.id) |> sort(col.revenue)).person, ["Ada", missing, "Ada"])
    @test collect(orders |> keep(!matching(customers, by = col.customer == col.id))).revenue == [250]
    # Two openings of one table are one table.
    @test nrow(collect(orders |> add_rows(orders))) == nrow(collect(orders |> add_rows(god_table("far.shop.orders")))) == 6
    @test nrow(collect(orders)) == 3 && nrow(DataFrame(orders)) == 3 && show_as(orders, "god") == "far.shop.orders\n"
    for ask in (() -> orders.region, () -> length(orders), () -> nrow(orders), () -> names(orders), () -> orders[1, 1], () -> size(orders), () -> first(row for row in orders))
        @test occursin("none of its rows are here. Bring the rows you need with `collect`: collect(god_table(\"far.shop.orders\") |> take(5))", told(ask))
    end
    @test occursin("Did you mean `region`?", told(() -> collect(orders |> keep(col.regin == "West"))))
    @test occursin("read a whole table as a set of values", told(() -> is_in(col.region, orders)))

    # A table here and a table there.
    global orders_there, people, clients = orders, DataFrame(customer = [1], who = ["Bo"]), DataFrame(place = ["here"], customer = [1])
    @test occursin("Write `far.shop.orders` in place of `orders_there`", told(() -> run("orders_there then take 1")))
    @test occursin("Write `far.shop.orders` in place of `o`", told(() -> run("o then take 1"; o = orders)))
    @test collect(clients |> take(1)).place == run("clients then take 1"; clients).place == ["here"]
    @test run("people then take 1").who == ["Bo"] && run("only_there then keep where [paid]").place == ["there"]
    @test occursin("For the one in the connection, write its schema in front: `main.clients`", told(() -> run("clients then take 1")))
    @test occursin("no such table here or in the connection, which said: Catalog Error: Table with name nowhere does not exist.\n", told(() -> run("nowhere then take 1")))
    mixed = "only_there then join people by [customer]"
    @test occursin("brought = run(\"only_there then ...\")\n  To put `people` in the connection: DuckDB.load!(connection, people, \"people\")", told(() -> run(mixed)))
    @test occursin("only_there", show_as(mixed, "sql"))
    @test occursin("brought = collect(god_table(\"far.shop.orders\") |> keep(...))", told(() -> collect(orders |> join(people, by = col.customer))))
    DuckDB.load!(there, people, "people")
    @test collect(god_table("main.only_there") |> join(god_table("main.people"), by = col.customer)).who == ["Bo"]
    DBInterface.execute(second, "CREATE TABLE returns AS SELECT 1 AS customer")
    use_engine(second)
    returns = god_table("main.returns")
    @test occursin("in one connection and `main.returns` in another", told(() -> collect(orders |> join(returns, by = col.customer))))
    # A table keeps the connection it was opened from.
    use_engine()
    @test nrow(collect(orders)) == 3
    use_engine(DBInterface.connect(there))
    @test nrow(collect(god_table("far.shop.orders"))) == 3
    use_engine(there)

    # A name that opens nothing.
    @test occursin("could not read `far.shop.nowhere`. It said: Catalog Error: Table with name nowhere does not exist!", told(() -> god_table("far.shop.nowhere")))
    @test occursin("god cannot write one of the parts", told(() -> god_table("far.shop.order-lines")))
    @test occursin("not a file name", told(() -> god_table("sales.csv"))) && occursin("It is not a path", told(() -> god_table("../sales")))
    @test occursin("write its schema in front: god_table(\"main.clients\")", told(() -> god_table("clients")))
    @test occursin("Leave `text` out", told(() -> god_table("far.shop.orders"; text = "region")))

    # What SQL Server and MySQL need of a query. No server is here, so a connection is said to hold one.
    needing(flags) = G.There(getfield(G.table_there(orders), :name), ["region", "revenue"], ["text", "narrow-number"], there, "sql", flags)
    opened(held) = G.Pipeline(held.name, Pair{String, Any}[held.name => held], Dict{String, Any}(held.name => held), String[])
    @test isempty(G.table_there(orders).needs)
    exact = opened(needing(G.NEEDS["mssql"])) |> keep(col.region == "West") |> summarize(total = total(col.revenue))
    @test occursin("[\"region\"][1] AS \"region\"", show_as(exact, "sql")) && collect(exact).total == [350]
    sized = opened(needing(G.NEEDS["mysql"])) |> add(large = col.revenue > 100) |> pick(col.revenue, col.large)
    @test occursin("[\"large\"][1] AS \"large\"", show_as(sized, "sql")) && collect(sized).large == [false, true, true]

    # A whole number of fewer than 64 bits is described as one, and an answer that needs more is asked again.
    stock = god_table("far.shop.stock")
    @test G.table_there(stock).kinds == ["narrow-number", "narrow-number", "number", "number"]
    grown = stock |> add(squared = col.price * col.price, short = col.held - 10, thrice = col.cost * 3)
    @test collect(collect(grown)[1, :]) == [50000, 5, 7, 1.5, 2_500_000_000, -5, 4.5] && !occursin("CAST", show_as(grown, "sql"))
    DBInterface.execute(there, "BEGIN")
    @test occursin("Overflow in multiplication", told(() -> collect(grown)))
    DBInterface.execute(there, "ROLLBACK")
    every = "a BOOLEAN, b UINTEGER, c HUGEINT, d DECIMAL(9, 2), e FLOAT, f VARCHAR, g ENUM ('x'), h UUID, i JSON, j DATE, k TIMESTAMP, l TIMESTAMPTZ, m INTERVAL, n BLOB, o INTEGER[], p STRUCT(q INTEGER)"
    DBInterface.execute(there, "CREATE TABLE far.shop.kinds ($every)")
    @test G.table_there(god_table("far.shop.kinds")).kinds == split("truth narrow-number number number number text text text text date timestamp timestamp unknown unknown unknown unknown")

    # A time with a zone is read and shown in UTC, and the connection is given back in its own zone.
    DBInterface.execute(there, "SET TimeZone = 'America/Chicago'")
    DBInterface.execute(there, "CREATE TABLE far.shop.visits AS SELECT TIMESTAMPTZ '2026-01-03 23:30:15-06' AS at")
    visit = collect(god_table("far.shop.visits") |> add(h = hour(col.at), d = day(col.at)))
    @test (only(visit.at), only(visit.h), only(visit.d)) == (DateTime(2026, 1, 4, 5, 30, 15), 5, 4)
    @test only(DataFrame(DBInterface.execute(there, "SELECT current_setting('TimeZone') AS zone")).zone) == "America/Chicago"

    # An error that only the running query can meet, in god's words.
    broken = god_table("far.shop.broken")
    @test startswith(told(() -> collect(broken |> add(n = round_below(col.big)))), "The connection stopped the query as it ran: Conversion Error: ")
    @test startswith(told(() -> collect(broken |> add(n = to_number(col.word)))), "illegal: `to_number(col.word)` met the text \"a\"")

    # A connection god cannot write for is refused as it is given, and the one in use stays.
    @test occursin("Leave `dialect` out", told(() -> use_engine(there, dialect = "spark")))
    @test occursin("takes a database connection, or `nothing` for no connection, and this is a whole table", told(() -> use_engine(people)))
    @test all(act -> occursin("takes \"sql\" or \"spark\"", told(act)), (() -> use_engine(there, dialect = "mssql"), () -> use_engine(there, 3)))
    @test nrow(collect(god_table("far.shop.orders"))) == 3
    # Tasks take turns on it.
    @test all(fetch.([Threads.@spawn nrow(collect(god_table("far.shop.orders") |> take($n))) == $n for n in repeat([1, 2, 3], 4)]))

    # Databricks answers through ODBC, and quotes a name in its own way.
    bricks = ODBC.Connection()
    @test occursin("this connection is to Spark, so say which SQL to write for it: use_engine(connection, dialect = \"spark\")", told(() -> use_engine(bricks)))
    use_engine(bricks, "spark")
    sold = god_table("main.sales.orders")
    @test last(ODBC.ASKED) == "SELECT * FROM `main`.`sales`.`orders` WHERE 1 = 0" && G.table_there(sold).kinds == ["text", "number", "number", "truth"]
    @test isequal(collect(sold |> take(2)), DataFrame(region = ["West", "East"], units = [1, missing], price = [1.5, missing], paid = [true, missing]))
    @test endswith(told(() -> god_table("main.sales.nowhere")), "It said: [TABLE_OR_VIEW_NOT_FOUND] It cannot be found.")
    @test told(() -> collect(sold |> add(n = to_number(col.region)))) == "illegal: `to_number(col.region)` met the text \"West\""
    @test occursin("To put `people` in the connection, make a table of it there", told(() -> collect(sold |> join(people, by = col.region == col.who))))
    use_engine()
    # And another database is refused, with the way there.
    ODBC.API.getinfostring(::Nothing, _) = throw(BoundsError())
    @test occursin("this connection is to SQL Server.\n  DuckDB can attach that database: ATTACH '...' AS store (TYPE mssql, READ_ONLY)\n  Run that on a connection to DuckDB", told(() -> use_engine(ODBC.Connection("Driver={ODBC Driver 18 for SQL Server}"))))
    @test occursin("something else.\n  If it is to Spark or Databricks, say so", told(() -> use_engine(ODBC.Connection("Driver=Mine"))))

    # **DuckDB's package ends the session where a closed connection is asked**, so it is not asked.
    DBInterface.close!(there)
    @test told(() -> collect(orders)) == "The connection stopped the query as it ran: Connection Error: Connection has already been closed"
    use_engine(there)
    @test occursin("It said: Connection Error: Connection has already been closed", told(() -> god_table("far.shop.orders")))
    use_engine()
end

# The page that a reader of the package sees first. An installed copy has it too, and `sales` is the book's table, or a small one of that name where the book is not beside the package.
@testset "the README's example runs, and so does its line of plain text" begin
    page = read(joinpath(pkgdir(G), "README.md"), String)
    first_example = match(r"```julia\n(using GrammarOfData.*?)```"s, page)[1]
    plain = match(r"```\n(run\(.*?)```"s, page)[1]
    book = joinpath(pkgdir(G), "..", "..", "book")
    if isdir(joinpath(book, "data"))
        # In the session itself, where `run` looks for a table. What these tests call `sales` is put back.
        ours = Main.sales
        cd(book) do
            answer = collect(include_string(Main, String(first_example)))
            shown = [(m[1], parse(Int, m[2])) for m in eachmatch(r"^  (\w+) +(\d+)$"m, page)]
            @test collect(zip(answer.product, answer.total_margin)) == shown
            @test nrow(include_string(Main, String(plain))) == 3
            quoted = match(r"god says: \"([^\"]+)\"", page)[1]
            @test occursin(quoted, told(() -> collect(Core.eval(Main, :(sales |> keep(col.reveune > 100))))))
        end
        Core.eval(Main, :(sales = $ours))
    end
end

@testset "every word has a page, and its example runs" begin
    pages = read(joinpath(pkgdir(G), "src", "docs.jl"), String)
    @test !isempty(pages)
    for word in [names(G); :sort; :join; :widen; :first; :last; :log; :contains; :collect]
        word === :GrammarOfData && continue
        found = [text for (binding, multi) in Base.Docs.meta(G) if binding.var === word
                 for text in (join(each.text) for each in values(multi.docs))]
        @test !isempty(found)
        for text in found, example in eachmatch(r"```julia\n(.*?)```"s, text)
            place = Module()
            Core.eval(place, :(include_string(m, s) = Base.include_string(m, s)))
            answer = in_folder(survey = SURVEY, sales = "region,revenue\nWest,100\n") do
                redirect_stdout(() -> include_string(place, String(example[1])), devnull)
            end
            answer isa G.Pipeline && @test collect(answer) isa DataFrame
        end
    end
end

end
