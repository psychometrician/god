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

@testset "GrammarOfData" begin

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
            mod(col.a, 3) => "remainder([a], 3)", log(10, col.a) => "log([a], 10)", log(col.a, base = 10) => "log([a], 10)",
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
            (() -> keep(:region == "West")) => "no column is in it",
            (() -> when(:score == 90, "A")) => "no column is in it",
            (() -> pick(:region)) => "`col.region` rather than `:region`",
            (() -> sales >> keep(col.revenue > 100)) => "`sales |> keep(...)`",
            (() -> sales |> keep(col.revenue > 100) >> take(1)) => "`sales |> take(...)`",
            (() -> sales |> take(1) |> collect |> (t -> t >> sort(col.revenue))) => "`sales |> sort(...)`",
            (() -> sales |> pick) => "`sales |> pick(col.region)`",
            (() -> pick([col.a, col.b])) => "`pick(col.a, col.b)`",
            (() -> pick(-col.a)) => "`pick(all_but(col.a))`",
            (() -> summarize(:revenue => sum => :sold)) => "summarize(sold = total(col.revenue))",
            (() -> join(products, by = :product => :name)) => "by = col.product == col.name",
            (() -> sort(col.a, col.b, desc = true)) => "sort(col.a, col.b, desc = col.b)",
            (() -> sort(-col.a)) => "sort(col.a, desc = true)",
            (() -> sum(col.revenue)) => "`total(col.revenue)`",
            (() -> col.a % 2) => "remainder(", (() -> 7 ÷ col.a) => "round_below(", (() -> max(col.a, col.b)) => "when(",
            (() -> col.first * " ") => "`join_text`", (() -> col.day + Day(3)) => "`days_after(to_date(col.day), 3)`",
            (() -> add(x = "no. $(col.revenue)")) => "`join_text(\"no. \", col.revenue)`",
            (() -> take(2.5)) => "a whole number of rows",
            (() -> nrow(sales |> take(1))) => "`nrow(collect(pipeline))`",
            (() -> keep(col.a > 1, col.b > 1)) => "joined with `&`",
            (() -> sales |> join(sales |> take(1))) => "`join(collect(...))`",
            (() -> collect(sales |> keep(col.regoin == "West"))) => "region")
        @test occursin(words, told(act))
    end
    chained = try (1 < col.a < 3) catch problem; sprint(showerror, problem) end
    @test occursin("keep((col.revenue > 100) & (col.revenue < 300))", chained)
    # A prompt shows the refusal, and not Julia's words about showing a value.
    @test startswith(sprint(show, MIME"text/plain"(), sales |> pick(col.regoin)), "ERROR: ")
    @test occursin("<pre>ERROR: ", sprint(show, MIME"text/html"(), sales |> pick(col.regoin)))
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
    @test occursin("holds lists", told(() -> DataFrame(a = [[1], [2]]) |> take(1) |> collect))
    @test isempty(DataFrame(a = Int[]) |> keep(col.a > 1) |> collect)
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
