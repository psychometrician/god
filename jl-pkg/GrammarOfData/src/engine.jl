# engine.jl: finding the engine, and asking it.
#
# The engine is a program that reads a sentence and writes text. R and Python ask
# it the same way, so nothing here knows what a sentence means.

const EXE = Sys.iswindows() ? "god-cli.exe" : "god-cli"

# Past this many bytes the lists of columns go in a file, because a system limits
# how long a program's arguments may be. macOS allows a megabyte.
const WIDE = 100_000

"""
The engine this session uses.

The order is the one R and Python follow. `GOD_CLI` wins, because a reader set it.
A source tree's own build comes next, so a checkout never tests an older engine.
The working directory's tree and the `PATH` come last, because neither has a reason
to match this copy of the package.
"""
function engine()
    named = get(ENV, "GOD_CLI", "")
    if !isempty(named)
        isdir(named) && throw(GodError(
            "GOD_CLI is set to `$named`, which is a folder, not the engine. Point it at the god-cli " *
            "file inside, or unset it to use the engine this package carries"))
        ispath(named) || throw(GodError(
            "GOD_CLI is set to `$named`, and no file is there. Point it at a god-cli, or unset it " *
            "to use the engine this package carries"))
        say_named_version(named)
        return named
    end
    for start in (@__DIR__, pwd())
        found = walk_up(start, joinpath("target", "release", EXE))
        found === nothing || return found
    end
    found = Sys.which(EXE)
    found === nothing || return found
    throw(GodError("the god engine was not found. Build it with `cargo build --release`, or point GOD_CLI at it"))
end

"""`below`, in this directory or in any above it, or `nothing`."""
function walk_up(start::AbstractString, below::AbstractString)
    folder = abspath(start)
    while true
        candidate = joinpath(folder, below)
        isfile(candidate) && return candidate
        above = dirname(folder)
        above == folder && return nothing
        folder = above
    end
end

const CHECKED = Set{String}()

"""An engine that `GOD_CLI` names is used, and said once if it is another version."""
function say_named_version(named::AbstractString)
    named in CHECKED && return
    push!(CHECKED, named)
    said, complaint, ok = try
        start(`$named --version`, "")
    catch
        return
    end
    (ok || !isempty(strip(said * complaint))) || return
    version = startswith(said, "god-cli") ? strip(chopprefix(strip(said), "god-cli")) : ""
    ours = string(pkgversion(@__MODULE__))
    version == ours && return
    which = isempty(version) ? "an engine too old to say its version" : "god-cli $version"
    warn("god: GOD_CLI is set to `$named`, which is $which, and this package is $ours. It is used, " *
         "as asked; an engine of another version answers with another grammar")
    return
end

"""
Start a program with a text to read: what it wrote, what it complained of, and whether it ended well.

A program may end without reading the text, as the engine does when it is asked about a
file. Writing to it then fails, and that is no failure of the program.
"""
function start(command::Cmd, text::AbstractString)
    into, out, err = Pipe(), Pipe(), Pipe()
    process = run(pipeline(ignorestatus(command); stdin = into, stdout = out, stderr = err); wait = false)
    foreach(close, (into.out, out.in, err.in))
    said, complaint = @async(read(out, String)), @async(read(err, String))
    try
        write(into, String(text))
    catch problem
        problem isa Base.IOError || rethrow()
    finally
        close(into)
    end
    wait(process)
    return fetch(said), fetch(complaint), success(process)
end

"""Ask the engine, and give back what it wrote. A refusal is thrown in its own words."""
function ask(args::Vector{String}, text::AbstractString)
    program = engine()
    given, listing = sum(sizeof, args; init = 0) > WIDE ? columns_in_a_file(args) : (args, nothing)
    said, complaint, ok = try
        start(`$program $given`, text)
    catch problem
        problem isa Base.IOError || rethrow()
        throw(GodError("the engine at $program could not be started: $(Base.struverror(problem.code))$(unset(program))"))
    finally
        listing === nothing || rm(listing; force = true)
    end
    if !ok
        isempty(strip(complaint)) && throw(GodError("the engine at $program could not be started$(unset(program))"))
        throw(GodError(String(rstrip(complaint))))
    end
    # What the grammar assumed stops nothing, and is never silent.
    isempty(strip(complaint)) || note(String(rstrip(complaint)))
    return said
end

"""What to do about an engine that could not be started, by where it came from."""
function unset(program::AbstractString)
    get(ENV, "GOD_CLI", "") == program &&
        return ". GOD_CLI names it: unset GOD_CLI to use the engine this package carries"
    endswith(dirname(program), joinpath("target", "release")) &&
        return ". It is a build in a source tree: build it again with `cargo build --release`"
    return ""
end

"""The same arguments, with every list of columns moved into a file, one to a line."""
function columns_in_a_file(args::Vector{String})
    lists, rest = String[], String[]
    place = 1
    while place <= length(args)
        if args[place] == "--columns"
            push!(lists, args[place + 1])
            place += 2
        else
            push!(rest, args[place])
            place += 1
        end
    end
    path, io = mktemp()
    foreach(line -> println(io, line), lists)
    close(io)
    return ["--columns-from"; path; rest], path
end

# **A note is what the grammar decided that the sentence did not say**, and a warning
# is about the call. Both go through Julia's logging, so a reader quiets them the way
# they quiet any other package. No file or line is given, because it would be god's.
note(said::AbstractString) = @info said _module = nothing _file = nothing _line = nothing
warn(said::AbstractString) = @warn said _module = nothing _file = nothing _line = nothing
