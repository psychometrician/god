# engine.jl: finding the engine, and asking it.
#
# The engine reads a sentence and writes text. It comes twice, as a program and as a library beside
# it with two functions, and either gives the same answer. R and Python ask it the same way, so
# nothing here knows what a sentence means.

const EXE = Sys.iswindows() ? "god-cli.exe" : "god-cli"

# Past this many bytes the lists of columns go in a file, because a system limits
# how long a program's arguments may be. macOS allows a megabyte.
const WIDE = 100_000

"""
The engine this session uses.

The order is the one R and Python follow. `GOD_CLI` wins, because a reader set it.
A source tree's own build comes next, so a checkout never tests an older engine.
Then the one that came with the package. The working directory's tree and the `PATH`
come last, because neither has a reason to match this copy of the package.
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
    built(start) = walk_up(start, joinpath("target", "release", EXE))
    found = @something(built(@__DIR__), fetched(), built(pwd()), Sys.which(EXE), Some(nothing))
    found === nothing || return found
    throw(GodError("this package has no engine for your computer, which is \"$(Base.BinaryPlatforms.triplet(Base.BinaryPlatforms.HostPlatform()))\". " *
                   "Build it from god's source with `cargo build --release`, and point GOD_CLI at `target/release/$EXE`"))
end

"""
The engine that `Pkg.add` downloaded, or `nothing`.

`Artifacts.toml` names one archive for each kind of computer, with the program and the library in it.
A source tree has that file as well, and there it names the engine of the last release.
"""
function fetched(listing = joinpath(pkgdir(@__MODULE__), "Artifacts.toml"))
    isfile(listing) || return nothing
    hash = Artifacts.artifact_hash("god_engine", listing)
    (hash === nothing || !Artifacts.artifact_exists(hash)) && return nothing
    program = joinpath(Artifacts.artifact_path(hash), EXE)
    return isfile(program) ? program : nothing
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
    # The file's own time, so an engine built again in the middle of a session is asked.
    key = sum(sizeof, args; init = 0) > WIDE ? nothing : (program, mtime(program), args, String(text))
    said, assumed = @lock ANSWERS get(ANSWERED, key, (nothing, ""))
    if said === nothing
        said, assumed = start_and_ask(program, args, text)
        key === nothing || @lock ANSWERS begin
            length(ANSWERED) >= 200 && empty!(ANSWERED)
            ANSWERED[(program, mtime(program), copy(args), String(text))] = (said, assumed)
        end
    end
    # What the grammar assumed stops nothing, and is never silent.
    isempty(assumed) || note(assumed)
    return said
end

# What the engine answered for a sentence, by the engine, the tables' columns and the words.
#
# **A sentence asked again over the same columns is not asked twice.** The engine sees no
# table, so its answer can depend on nothing else. A refusal is not kept.
const ANSWERED = Dict{Any, Tuple{String, String}}()
const ANSWERS = ReentrantLock()

function start_and_ask(program, args, text)
    said, complaint, ok = @something(ask_library(library(program), args, text), ask_program(program, args, text))
    if !ok
        isempty(strip(complaint)) && throw(GodError("the engine at $program could not be started$(unset(program))"))
        throw(GodError(String(rstrip(complaint))))
    end
    return String(said), String(rstrip(complaint))
end

"""What the program says."""
function ask_program(program, args, text)
    given, listing = sum(sizeof, args; init = 0) > WIDE ? columns_in_a_file(args) : (args, nothing)
    try
        return start(`$program $given`, text)
    catch problem
        problem isa Base.IOError || rethrow()
        throw(GodError("the engine at $program could not be started: $(Base.struverror(problem.code))$(unset(program))"))
    finally
        listing === nothing || rm(listing; force = true)
    end
end

# What the engine is called as a library: `GodAnswer` in `god-cli/src/call.rs` is one answer.
const LIBRARY = Sys.iswindows() ? "god_engine.dll" : Sys.isapple() ? "libgod_engine.dylib" : "libgod_engine.so"
struct Said
    out::Ptr{UInt8}
    out_len::Csize_t
    err::Ptr{UInt8}
    err_len::Csize_t
    status::Int32
end

# Each library that was loaded, by its path: when its file was made, and its two functions.
const LOADED = Dict{String, Tuple{Float64, Union{Nothing, NTuple{2, Ptr{Cvoid}}}}}()

"""
The engine's two functions, or `nothing` where the program is to be started.

**To start a program takes longer than most answers do**, so the library is called where it can be.
It is used only as the other half of that program. One made well before the program is from an
earlier build, and one that changed since this session loaded it would leave two engines in it.
"""
function library(program)
    path = joinpath(dirname(program), LIBRARY)
    made = mtime(path)
    (isfile(path) && made >= mtime(program) - 60) || return nothing
    held, functions = @lock ANSWERS get!(() -> (made, load(path)), LOADED, path)
    return held == made ? functions : nothing
end

function load(path)
    try
        file = Base.Libc.Libdl.dlopen(path)
        return Base.Libc.Libdl.dlsym(file, :god_engine_answer), Base.Libc.Libdl.dlsym(file, :god_engine_release)
    catch
        # A file can be of another machine's kind.
        return nothing
    end
end

"""What the library says, or `nothing` for a question that is the program's, such as a very long one."""
function ask_library(functions, args, text)
    (functions === nothing || any(arg -> '\0' in arg, args)) && return nothing
    answer, release = functions
    request = codeunits(join((arg * '\0' for arg in args)) * text)
    said = Ref(Said(C_NULL, 0, C_NULL, 0, 0))
    ccall(answer, Cvoid, (Csize_t, Ptr{UInt8}, Csize_t, Ptr{Said}), length(args), request, length(request), said)
    try
        said[].status == -1 && return nothing
        words(at, count) = count == 0 ? "" : unsafe_string(at, count)
        return words(said[].out, said[].out_len), words(said[].err, said[].err_len), said[].status == 0
    finally
        ccall(release, Cvoid, (Ptr{Said},), said)
    end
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
