# julia.jl: a page's Julia examples, run one after another in one session.
#
# `julia.R` starts this and sends it the code of each chunk: a line with how many bytes there are and
# the directory to run in, and then the code. It answers on one line, with what each statement of the
# chunk showed, in JSON.
#
# **A statement shows what it would in the R tab beside it.** A table comes back as its columns, and
# the page draws it. An answer kept in a name shows nothing. A refusal ends the chunk.

# What a reader writes at the top of a script, and all that an example finds beside its tables.
using GrammarOfData, DataFrames

"""What runs the examples, apart from them: `kind` is one of god's words, and `answer` a good name for a table."""
module Page

using GrammarOfData, DataFrames
using Dates: Date, DateTime
using Logging: ConsoleLogger, with_logger

const ANSWERS = stdout

quoted(text) = string('"', replace(text, '\\' => "\\\\", '"' => "\\\"", '\n' => "\\n", '\t' => "\\t",
                                   r"[\x00-\x08\x0b-\x1f]" => c -> "\\u" * string(UInt32(only(c)); base = 16, pad = 4)), '"')
json(::Union{Nothing, Missing}) = "null"
json(value::Union{Bool, Integer}) = quoted(string(value))
json(values::AbstractVector) = string('[', join(map(json, values), ','), ']')
json(pairs::NamedTuple) = string('{', join((string(quoted(string(name)), ':', json(value)) for (name, value) in Base.pairs(pairs)), ','), '}')
json(value) = quoted(string(value))

holds(column) = (T = nonmissingtype(eltype(column)); T === Union{} ? "text" : T <: Bool ? "truth" : T <: Number ? "number" :
    T <: Date ? "date" : T <: DateTime ? "time" : "text")

"""What a value looks like on the page, or `nothing` for one that shows as nothing."""
shown(::Nothing) = nothing
# A pipeline shows its answer, and a table in a database shows its columns alone.
shown(plan::GrammarOfData.Pipeline) =
    GrammarOfData.connected(plan) ? (; is = "text", text = sprint(show, MIME("text/plain"), plan)) : shown(collect(plan))
shown(table::AbstractDataFrame) =
    (; is = "table", names = names(table), kinds = map(holds, eachcol(table)), columns = [collect(Any, column) for column in eachcol(table)])
shown(steps::GrammarOfData.Steps) = (; is = "picture", text = steps.svg)
shown(value) = (; is = "text", text = sprint(show, MIME("text/plain"), value; context = (:limit => true, :displaysize => (40, 76))))

"""Whether a statement only names or loads something, as an R assignment does."""
quiet(line) = line isa Expr && line.head in (:(=), :const, :function, :macro, :struct, :using, :import, :toplevel)

function answer(code)
    said, noted = tempname(), IOBuffer()
    pieces = Any[]
    spoken() = (text = read(said, String); isempty(text) || push!(pieces, (; is = "text", text)); write(said, ""))
    problem = nothing
    write(said, "")
    for line in Meta.parseall(code; filename = "the page").args
        line isa LineNumberNode && continue
        try
            piece = open(said, "a") do io
                redirect_stdio(; stdout = io) do
                    with_logger(ConsoleLogger(noted)) do
                        value = Core.eval(Main, line)
                        quiet(line) ? nothing : Base.invokelatest(shown, value)
                    end
                end
            end
            spoken()
            piece === nothing || push!(pieces, piece)
        catch caught
            spoken()
            problem = (; refused = caught isa GodError, text = "ERROR: " * sprint(showerror, caught))
            break
        end
    end
    rm(said; force = true)
    note = String(take!(noted))
    isempty(note) || pushfirst!(pieces, (; is = "note", text = note))
    return (; pieces, problem)
end

"""The tables that every page has without loading them, each under its own name, from the book's own files."""
function cast()
    cd(@__DIR__) do
        for name in strip.(filter(line -> !occursin(r"^\s*(#|$)", line), readlines("cast.txt")))
            Core.eval(Main, :($(Symbol(name)) = god_table($(String(name)))))
        end
    end
end

function serve()
    while !eof(stdin)
        count, directory = split(readline(stdin), ' '; limit = 2)
        code = String(read(stdin, parse(Int, count)))
        println(ANSWERS, json(cd(() -> answer(code), directory)))
        flush(ANSWERS)
    end
end

end

Page.cast()
Page.serve()
