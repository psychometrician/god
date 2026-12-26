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

# A few sentences run while the package is compiled, and a session starts with none of what
# they held: a connection and a library of another process.
@testset "nothing is held before the first sentence" begin
    @test G.CONNECTION[] === nothing && !G.ANY_ORDER[]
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
    # The engine writes its examples the way Julia does, and in the text form for a sentence in it.
    @test occursin("`==`, `>`, `<`, or `is_in(...)`", told(() -> collect(sales |> keep(col.revenue))))
    @test occursin("`is`, `>`, `<`, or `is in {...}`", told(() -> run("sales then keep where [revenue]")))
    @test occursin("`|> sort(col.when, desc = true) |> take(2, by = col.region)`",
                   told(() -> collect(sales |> take(2, by = col.region))))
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
    # A column that DuckDB has no kind for is no matter where the sentence never reads it.
    @test (DataFrame(a = [[1], [2]], n = [1, 2]) |> keep(col.n > 1) |> pick(col.n) |> collect).n == [2]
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
