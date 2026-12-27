"""DuckDB's own library, for Julia.

The library that DuckDB's package for Julia brings, at 2.0.1, does not know which version
it is, and DuckDB has no extension for such a one. A PostgreSQL, a MySQL, a SQL Server and
an SQLite file each need an extension. DuckDB's own library is the same code and has its
version, so Julia is started with that for them:

    subprocess.run(["julia", ...], env=own_duckdb.environment())

It is downloaded once, into `target/`. `python3 parity/own_duckdb.py` prints what
`JULIA_LOAD_PATH` has to be, for whatever is not started from Python.
"""

from __future__ import annotations

import hashlib
import io
import os
import platform
import sys
import tarfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERSION = "2.0.1"
FROM = f"https://github.com/duckdb/duckdb/releases/download/v{VERSION}/duckdb-shared-libs-"

# The file for each kind of computer, what it has to add up to, and the library in it.
FILES = {
    ("Darwin", "arm64"): ("osx-arm64", "d71e4800350f1135bc3f80a2e5cbcc01e199ca03759edf5a376db308b514b341", "libduckdb.dylib"),
    ("Darwin", "x86_64"): ("osx-amd64", "e12f174ef01575590ec6e27a5d475308680a9e15292691623d9848c0fc5a9ba8", "libduckdb.dylib"),
    ("Linux", "x86_64"): ("linux-amd64", "e25502612fed533a243b61f23a2a574daad030e7e88906222a5f0ab30d06769e", "libduckdb.so"),
    ("Linux", "aarch64"): ("linux-arm64", "811e8b4d0226f5e531f583aadc798070ffb33b350e3823be563a2ebeb2c68593", "libduckdb.so"),
    ("Windows", "AMD64"): ("windows-amd64", "d51f23831423b82418ee1d5bae324484f9fbe4a2c2424fa5b6be3392453c62ce", "duckdb.dll"),
}


def environment() -> dict[str, str]:
    """What to start Julia with, so that DuckDB's package takes DuckDB's own library."""
    return {**os.environ, "JULIA_LOAD_PATH": load_path()}


def load_path() -> str:
    """The project Julia was started with, then the folder that names the library."""
    return os.pathsep.join(("@", str(folder()), "@stdlib"))


def folder() -> Path:
    """Where the library is, with the one line that tells Julia so. Downloaded if it is not there."""
    file, digest, library = FILES[platform.system(), platform.machine()]
    place = ROOT / "target" / f"duckdb-{VERSION}-{file}"
    if not (place / "Project.toml").exists():
        with urllib.request.urlopen(FROM + file + ".tar.gz", timeout=120) as answer:
            held = answer.read()
        if hashlib.sha256(held).hexdigest() != digest:
            raise SystemExit(f"DuckDB's library for {file} is not the file it was when this was written")
        place.mkdir(parents=True, exist_ok=True)
        with tarfile.open(fileobj=io.BytesIO(held)) as packed:
            packed.extract(library, place, filter="data")
        (place / "Project.toml").write_text(
            '[extras]\nDuckDB_jll = "2cbbab25-fc8b-58cf-88d4-687a02676033"\n\n'
            f"[preferences.DuckDB_jll]\nlibduckdb_path = '{place / library}'\n", encoding="utf-8")
    return place


if __name__ == "__main__":
    print(load_path())
    sys.exit(0)
