# errors.jl: the one error god throws, and the one place a refusal is shown.

"""
    GodError(msg)

The error god throws when it refuses a sentence.

The message says what is wrong and what to write in its place, in the same words
that R and Python show. It is kept in the field `msg`.

# Examples
```julia
using GrammarOfData, DataFrames
sales = DataFrame(region = ["West", "East"], revenue = [100, 120])
try
    run("sales then keep where [regoin] is \\"West\\""; sales)
catch refusal
    refusal isa GodError && println(refusal.msg)
end
```
"""
struct GodError <: Exception
    msg::String
end

# A refusal with more than one line points at a word of the sentence with a caret,
# so it starts on a line of its own. After `ERROR: ` its first line would be
# pushed to the right and the lines under it would not.
function Base.showerror(io::IO, refusal::GodError)
    '\n' in refusal.msg && println(io)
    print(io, refusal.msg)
end

# **A refusal is a message for the reader and not a report about god**, so the
# frames of this package and of Julia's own plumbing are left out. What is left is
# the line the reader wrote, where there is a file to name.
function Base.showerror(io::IO, refusal::GodError, trace; backtrace = true)
    showerror(io, refusal)
    backtrace || return
    at = try
        readers_line(trace)
    catch
        nothing
    end
    at === nothing || print(io, "\n  at ", at.file, ":", at.line)
end

function readers_line(trace)
    here = dirname(@__DIR__)
    frames = eltype(trace) <: Union{Ptr, Base.InterpreterIP} ? stacktrace(trace) : trace
    for each in frames
        frame = each isa Tuple ? first(each) : each
        file = String(frame.file)
        (frame.from_c || startswith(file, here) || !isfile(file)) && continue
        return frame
    end
    return nothing
end
