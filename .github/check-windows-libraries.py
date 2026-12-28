"""Whether a program or a library for Windows asks for a library that Windows itself does not have.

    python .github/check-windows-libraries.py FILE...     a .zip or a .whl is looked into

The names stand in the file's import table. `VCRUNTIME140.dll` and its relatives come with Microsoft's Visual C++, which
GitHub's machines have and a reader's may not. So a program that needs one starts here, and not there.
"""
import struct
import sys
import zipfile


def asks_for(data):
    header = struct.unpack_from("<I", data, 0x3C)[0]
    sections, optional = struct.unpack_from("<H", data, header + 6)[0], struct.unpack_from("<H", data, header + 20)[0]
    start = header + 24
    # The table of folders starts later in a 64-bit file, and the imports are its second entry.
    folders = start + (112 if struct.unpack_from("<H", data, start)[0] == 0x20B else 96)
    table = [struct.unpack_from("<8sIIII", data, start + optional + 40 * i) for i in range(sections)]

    def place(address):
        return next(address - s[2] + s[4] for s in table if s[2] <= address < s[2] + max(s[1], s[3]))

    names, entry = [], place(struct.unpack_from("<I", data, folders + 8)[0])
    while name := struct.unpack_from("<5I", data, entry)[3]:
        at = place(name)
        names.append(data[at:data.index(b"\0", at)].decode())
        entry += 20
    return names


files = {}
for path in sys.argv[1:]:
    if path.endswith((".zip", ".whl")):
        with zipfile.ZipFile(path) as packed:
            files |= {f"{path}: {name}": packed.read(name) for name in packed.namelist() if "god" in name.rsplit("/", 1)[-1] and name.endswith((".exe", ".dll"))}
    else:
        with open(path, "rb") as one:
            files[path] = one.read()
bad = 0
for name, data in files.items():
    names = asks_for(data)
    foreign = [n for n in names if n.upper().startswith(("VCRUNTIME", "MSVCP", "VCOMP", "CONCRT", "LIBGCC", "LIBSTDC", "LIBWINPTHREAD"))]
    bad += bool(foreign)
    print(f"{'FAIL' if foreign else 'ok'}  {name} asks for {', '.join(foreign) if foreign else f'{len(names)} libraries, and each is part of Windows or of R'}")
sys.exit(0 if files and not bad else 1)
