# The corpus from Julia, each sentence asked twice through `run` and the answers compared.
#
# `attached.jl` and `warehouse.jl` include this, as `attached.R` and `warehouse.R` source
# `compare.R`. It asks once with the tables in the connection that `use_engine` was given, and
# once with them held here.

using GrammarOfData, DataFrames, Dates, Logging
const G = GrammarOfData

"""The sentences in a text, one after each line of `---`, with no line that only comments."""
function sentences_in(text)
    chunks = split(join(filter(line -> !startswith(lstrip(line), "#"), split(text, '\n')), '\n'), "\n---\n")
    return filter(!isempty, map(chunk -> String(strip(chunk)), chunks))
end

corpus() = sentences_in(read(joinpath(@__DIR__, "corpus.god"), String))
fixture(folder) = Dict(name => G.read_csv(name, joinpath(folder, name * ".csv")) for name in ("sales", "products", "regions"))

# A value as text, so that two answers are compared by what they hold. Twelve digits of a number,
# for the reason `spark.py` gives.
said(v) = string(v)
said(v::Real) = string(round(Float64(v); sigdigits = 12))
said(v::Bool) = string(v)
rows(answer) = [join(map(said, values(row)), '\r') for row in eachrow(answer)]

"""
Whether the rows come back in an order that the engine chooses: `ends_unsorted` in `spark.py` says when
and why.
"""
function ends_unsorted(sentence)
    brought = ("join", "add_rows", "add_combinations")
    steps = [step[1] for step in eachmatch(r"\bthen\s+(\w+)", sentence)]
    last_of = findlast(in((brought..., "sort", "summarize", "widen", "drop_duplicates", "lengthen")), steps)
    return last_of !== nothing && steps[last_of] in brought
end

"""
Whether two answers hold the same rows, in an order that the sentence leaves open: `only_order` in
`spark.py` says what is asked and why.
"""
only_order(sentence, there, here, upside_down) =
    sort(rows(there)) == sort(rows(here)) && (ends_unsorted(sentence) || !isequal(upside_down(), here))

"""
One sentence, there and here: `:agreed`, `:refused`, `:alike` or `:disagreed`. `named` writes it
with the names its tables have there.
"""
function compare_one(sentence, tables; holed = false, named = identity)
    # A sentence that leans on an assumption says so, which is not the subject here.
    ask(sentence; given...) = try
        with_logger(() -> run(sentence; given...), NullLogger())
    catch refusal
        refusal isa GodError ? refusal.msg : rethrow()
    end
    needed = filter(name -> haskey(tables, name), split(G.ask(["--needs"], sentence), '\n'))
    here_with(how) = ask(sentence; (Symbol(name) => how(tables[name]) for name in needed)...)
    there, here = ask(named(sentence)), here_with(identity)
    there isa String && occursin("Spark has to be told which columns", there) && return :refused
    there isa String && here isa String && holed && return :alike
    if there isa DataFrame && here isa DataFrame && names(there) == names(here)
        rows(there) == rows(here) && return :agreed
        if only_order(sentence, there, here, () -> here_with(table -> table[reverse(axes(table, 1)), :]))
            println("  tied   ", first(join(split(sentence), ' '), 90))
            return :agreed
        end
    end
    shown(answer) = answer isa String ? first(answer, 300) : string(names(answer), " ", first(replace.(rows(answer), '\r' => ", "), 3))
    println("  DIFFER ", first(join(split(sentence), ' '), 90), "\n        here : ", shown(here), "\n        there: ", shown(there))
    return :disagreed
end

"""
A share of the corpus on both sets of tables, which `prepare` puts where the sentences will look.
Gives how many of each outcome.
"""
function compare_corpus(prepare, this = 1, of = 1; named = identity)
    counts = Dict(:agreed => 0, :refused => 0, :alike => 0, :disagreed => 0)
    for folder in ("", "holes")
        tables = fixture(joinpath(@__DIR__, folder))
        prepare(tables)
        for (n, sentence) in enumerate(corpus())
            mod(n, of) == mod(this, of) && (counts[compare_one(sentence, tables; holed = folder != "", named)] += 1)
        end
    end
    return counts
end

# The line that the script which started this adds up, in the order R writes it.
tell_counts(counts) = println("counts ", join((counts[outcome] for outcome in (:agreed, :refused, :alike, :disagreed)), ' '))
