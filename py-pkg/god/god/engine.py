"""The engine, asked in this process or started as a program.

**To start a program took longer than most answers do**: 2.4 ms a sentence (2026-12-26), where a
million rows are grouped in 3. So the package carries the engine twice, as a program and as a
library with two functions, and the library is called where it can be. It is the same engine and
gives the same answer, a refusal and its exit code included.
"""

from __future__ import annotations

import os
import subprocess
import sys

NAME = {"win32": "god_engine.dll", "darwin": "libgod_engine.dylib"}.get(sys.platform, "libgod_engine.so")

# The status of a question that the library leaves to the program, such as a very long one.
_ASK_THE_PROGRAM = -1

# Each library that was loaded, by its path: when its file was made, and its two functions.
_LOADED: dict[str, tuple] = {}


def ask(binary: str, args: list[str], pipeline: str) -> tuple[str, str, int]:
    """What the engine writes, what it says and its exit code."""
    return _call(_library(binary), args, pipeline) or _start(binary, args, pipeline)


def _library(binary: str):
    """The library beside the program, or `None` where the program is to be started.

    It is used only as the other half of that program. One made well before the program is from an
    earlier build, and one that changed since this session loaded it would leave two engines in it.
    """
    path = os.path.join(os.path.dirname(binary), NAME)
    try:
        made = os.stat(path).st_mtime
        if made < os.stat(binary).st_mtime - 60:
            return None
    except OSError:
        return None
    if path not in _LOADED:
        _LOADED[path] = made, _load(path)
    held, functions = _LOADED[path]
    return functions if held == made else None


def _load(path: str):
    try:
        import ctypes

        class Answer(ctypes.Structure):
            _fields_ = [("out", ctypes.c_void_p), ("out_len", ctypes.c_size_t), ("err", ctypes.c_void_p),
                        ("err_len", ctypes.c_size_t), ("status", ctypes.c_int32)]

        library = ctypes.CDLL(path)
        answer, release = library.god_engine_answer, library.god_engine_release
        answer.argtypes = [ctypes.c_size_t, ctypes.c_char_p, ctypes.c_size_t, ctypes.POINTER(Answer)]
        release.argtypes = [ctypes.POINTER(Answer)]
        answer.restype = release.restype = None
        return Answer, answer, release
    except (ImportError, OSError, AttributeError):
        # Python can be built without `ctypes`, and a file can be of another machine's kind.
        return None


def _call(library, args: list[str], pipeline: str):
    """What the library says, or `None` for a question that is the program's."""
    if library is None or any("\0" in arg for arg in args):
        return None
    import ctypes

    kind, answer, release = library
    try:
        request = "".join(f"{arg}\0" for arg in args).encode("utf-8") + pipeline.encode("utf-8")
    except UnicodeEncodeError:
        return None
    said = kind()
    answer(len(args), request, len(request), ctypes.byref(said))
    try:
        if said.status == _ASK_THE_PROGRAM:
            return None
        text = lambda at, count: ctypes.string_at(at, count).decode("utf-8") if count else ""
        return text(said.out, said.out_len), text(said.err, said.err_len), said.status
    finally:
        release(ctypes.byref(said))


# Past this many characters of arguments the column lists go in a file instead: macOS allows a
# megabyte of arguments and environment together, and a table of sixty thousand columns passed it,
# failing with "Argument list too long" before the engine saw a byte.
WIDE = 100_000


def _start(binary: str, args: list[str], pipeline: str) -> tuple[str, str, int]:
    """What the program says. `OSError` is one that would not start."""
    listing = None
    if sum(map(len, args)) > WIDE:
        args, listing = _columns_in_a_file(args)
    try:
        done = subprocess.run(
            [binary, *args],
            # As bytes both ways: read as text, a `\r` inside a value came back as a new line.
            input=pipeline.encode("utf-8"),
            capture_output=True,
            # **macOS starts a program in half the time without it** (2026-12-25, 1.4 ms and 2.9),
            # and more with a large table in memory. Nothing is let through: a file that Python
            # opens is closed to a program it starts, since 3.4.
            close_fds=False,
        )
    finally:
        if listing is not None:
            os.unlink(listing)
    return done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace"), done.returncode


def _columns_in_a_file(args: list[str]) -> tuple[list[str], str]:
    """The same arguments, with every column list moved into a file.

    One list per line, which is what ``--columns-from`` reads. A name cannot
    break a line, because ``_column_name`` writes a newline in a name as
    ``%0A``.
    """
    import tempfile

    lists, rest = [], []
    items = iter(args)
    for arg in items:
        if arg == "--columns":
            lists.append(next(items))
        else:
            rest.append(arg)
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".columns",
                                     delete=False) as listing:
        listing.write("".join(f"{line}\n" for line in lists))
    return ["--columns-from", listing.name, *rest], listing.name
