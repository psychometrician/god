# Writes jl-pkg/GrammarOfData/Artifacts.toml and the archives it names, from the Python wheels.
#
#     julia .github/make-julia-artifacts.jl <tag> <folder of wheels> [<address the archives are at>]
#
# A Julia package brings a program with it as an artifact: `Pkg.add` reads Artifacts.toml, downloads the
# archive for the reader's computer and unpacks it. Each wheel already holds the engine for one kind of
# computer, as a program and as a library, built and tried by `python-wheels.yml`. So Julia's readers get
# those same files, and there is one build of the engine and not two. The R package downloads them too, from
# the addresses in this file, where the sources that it names are the package's own.
#
# `git-tree-sha1` is a hash of the unpacked folder and not of the archive, so Julia works it out here.
#
# An entry that names no libc is for glibc alone, and Julia does not take it on a system with musl. The
# wheels are for glibc too, so such a system builds the engine from its source.

using Pkg.Artifacts
import p7zip_jll

const NAME = "god_engine"
# The end of a wheel's name, and the computer it is for.
const KINDS = ["macosx_11_0_arm64" => ("aarch64", "macos"), "macosx_10_12_x86_64" => ("x86_64", "macos"),
               "manylinux_2_28_x86_64" => ("x86_64", "linux"), "manylinux_2_28_aarch64" => ("aarch64", "linux"),
               "win_amd64" => ("x86_64", "windows")]

function main(tag, wheels, address = "https://github.com/psychometrician/god/releases/download/$tag"; needs = length(KINDS))
    entries = String[]
    for (ending, (arch, os)) in KINDS
        found = filter(name -> endswith(name, "$ending.whl"), readdir(wheels))
        isempty(found) && continue
        length(found) == 1 || error("more than one wheel for $ending: $(join(found, ", "))")
        program = os == "windows" ? "god-cli.exe" : "god-cli"
        library = os == "windows" ? "god_engine.dll" : os == "macos" ? "libgod_engine.dylib" : "libgod_engine.so"
        hash = create_artifact() do folder
            mktempdir() do unpacked
                run(pipeline(`$(p7zip_jll.p7zip()) x $(joinpath(wheels, only(found))) -o$unpacked`; stdout = devnull))
                for name in (program, library)
                    from = joinpath(unpacked, "god", "bin", name)
                    isfile(from) || error("$(only(found)) holds no $name")
                    cp(from, joinpath(folder, name))
                end
                chmod(joinpath(folder, program), 0o755)
                chmod(joinpath(folder, library), 0o644)
            end
        end
        archive = "$NAME-$arch-$os.tar.gz"
        sha = archive_artifact(hash, joinpath(wheels, archive))
        println("$archive  $(filesize(joinpath(wheels, archive))) bytes  sha256 $(first(sha, 16))")
        push!(entries, """
            [[$NAME]]
            arch = "$arch"
            os = "$os"
            $(os == "linux" ? "libc = \"glibc\"\n" : "")git-tree-sha1 = "$(bytes2hex(hash.bytes))"
            lazy = false

                [[$NAME.download]]
                url = "$address/$archive"
                sha256 = "$sha"
            """)
    end
    length(entries) == needs || error("$(length(entries)) wheels in $wheels, and $needs are needed")
    out = joinpath("jl-pkg", "GrammarOfData", "Artifacts.toml")
    sources = readchomp(`sh $(joinpath(@__DIR__, "engine-sources.sh"))`)
    write(out, "# Written by .github/make-julia-artifacts.jl. The engine, one entry for each kind of computer.\n" *
               "# Built from the sources $sources, as .github/engine-sources.sh counts them.\n\n" * join(entries, "\n"))
    println("$out names $(length(entries)) archives")
end

abspath(PROGRAM_FILE) == @__FILE__() && main(ARGS...)
