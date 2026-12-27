# Both corpora on one folder of tables, for `parity/julia.py`.
#
#     julia --project=jl-pkg/GrammarOfData parity/julia_driver.jl <folder> <out> <words>
#
# One process reads them all, because starting Julia takes longer than a sentence.
# For each sentence of `corpus.god` it writes the query and then the table, or the
# refusal. For each of `corpus.jl` it writes the sentence that the verbs built, and its
# table. Then, for each of the words it is given, the names of its arguments that have one.
# Last, every table of the book's as `god_table` reads it, a line for each column.
# With `-` for the folder, only the words and the book's tables are read.

using GrammarOfData, DataFrames, Dates
const G = GrammarOfData

folder, out, words = ARGS
# At the top level, where a pipeline finds what its tables are called.
const sales, products, regions = folder == "-" ? (nothing, nothing, nothing) :
    (G.read_csv(name, joinpath(folder, name * ".csv")) for name in ("sales", "products", "regions"))
tables = (; sales, products, regions)

# Written as Python writes them, so that only a value can differ and not its spelling.
cell(v) = string(v)
cell(::Missing) = "<missing>"
cell(v::Bool) = v ? "True" : "False"
cell(v::DateTime) = replace(string(v), "T" => " ")

function write_table(io, answer)
    println(io, join(names(answer), ','))
    foreach(row -> println(io, join(map(cell, values(row)), ',')), eachrow(answer))
end

function read_text(io, sentence)
    reads = String.(split(G.ask(["--needs"], sentence), '\n'; keepempty = false))
    given = Dict{String, Any}(name => tables[Symbol(name)] for name in reads)
    held, sources = G.resolve(sentence, given, "run")
    println(io, G.ask(G.columns_args(held, sources), sentence), "\x1e")
    write_table(io, run(sentence; (Symbol(name) => tables[Symbol(name)] for name in reads)...))
end

function build(io, line)
    plan = Core.eval(Main, Meta.parse(line))
    println(io, G.sentence_of(plan), "\x1e")
    write_table(io, collect(plan))
end

open(out, "w") do io
    for (corpus, answer) in (folder == "-" ? () : ("corpus.god" => read_text, "corpus.jl" => build))
        for chunk in split(read(joinpath(@__DIR__, corpus), String), "\n---\n")
            sentence = strip(join(filter(line -> !startswith(lstrip(line), "#"), split(chunk, '\n')), '\n'))
            isempty(sentence) && continue
            try
                answer(io, sentence)
            catch refusal
                refusal isa GodError || (println(stderr, sentence); rethrow())
                println(io, "\x1d", refusal.msg)
            end
            println(io, "\x1f")
        end
        println(io, "\x1c")
    end
    # A word that is Julia's own is looked for where a reader finds it: at the top level.
    for word in split(words, ',')
        found = isdefined(Main, Symbol(word)) ? getglobal(Main, Symbol(word)) : nothing
        ours = found isa Function ? filter(m -> m.module === G, methods(found)) : []
        there = Symbol(word) in names(G) || !isempty(ours)
        println(io, word, '\t', there, '\t', join(unique(filter(!=(Symbol("others...")), reduce(vcat, Base.kwarg_decl.(ours); init = Symbol[]))), ','))
    end
    println(io, "\x1c")
    book = joinpath(@__DIR__, "..", "book")
    for file in sort(readdir(joinpath(book, "data"))), name in (first(splitext(file)),)
        endswith(file, ".csv") || continue
        for (column, values) in pairs(eachcol(cd(() -> god_table(name), book)))
            kind = nonmissingtype(eltype(values)) <: Union{Bool, AbstractString} ? "as it is" : "number"
            print(io, join([name; String(column); kind; map(cell, values)], '\x1f'), '\x1e')
        end
    end
end
