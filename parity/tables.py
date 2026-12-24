"""The same corpus on the other tables a session holds: polars, Arrow, data.table
and tibble.

A reader hands god the table they have, and the corpus elsewhere is asked of pandas
and of a data frame. Here each sentence is asked of a polars table, of an Arrow table
and of a pandas table whose columns are Arrow's, and `tables.R` asks it of a
data.table, of a tibble and of R's Arrow table. Every answer is compared with the one
the plain table gives, and has to come back as the same kind of table, which is pandas
in Python and a data frame in R.

    python3 parity/tables.py               # both languages, under a minute
    python3 parity/tables.py --part 1/10   # a tenth, which the Python suite runs

A kind whose package is not installed is skipped and named. A table whose rows are not
read yet, as a polars lazy frame, is not here: god refuses it and says what to write.
"""

import shutil
import subprocess
import sys
import warnings
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from importlib.util import find_spec
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "py-pkg" / "god"))

from spark import CORPUS, FIXTURES, TABLES, as_rows, sentences  # noqa: E402

OUTCOMES = ("agreed", "refused alike", "disagreed")
# Each kind of table, and what has to be installed for it to be asked.
KINDS = {"pandas-with-Arrow-columns": "pyarrow", "pyarrow": "pyarrow", "polars": "polars or pyarrow",
         "data.table": "data.table or R", "tibble": "tibble or R", "arrow": "arrow or R"}


def main() -> int:
    part, of = 1, 1
    if "--part" in sys.argv:
        part, of = map(int, sys.argv[sys.argv.index("--part") + 1].split("/"))
    # A tenth is quick, and the whole is shared out: two shares from each language.
    shares = [(part, of)] if of > 1 else [(1, 2), (2, 2)]
    from_r = [
        subprocess.Popen(["Rscript", str(ROOT / "parity" / "tables.R"), str(this), str(among)],
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, cwd=ROOT)
        for this, among in shares if shutil.which("Rscript")
    ]
    total: dict[str, Counter] = {}
    with ProcessPoolExecutor(len(shares)) as pool:
        for counts in pool.map(in_python, shares):
            for kind, count in counts.items():
                total.setdefault(kind, Counter()).update(count)
    stopped = False
    for r in from_r:
        said, complaint = r.communicate()
        for line in said.splitlines():
            if line.startswith("counts "):
                _, kind, *numbers = line.split()
                total.setdefault(kind, Counter()).update(dict(zip(OUTCOMES, map(int, numbers))))
            else:
                print(line)
        if r.returncode:
            stopped = True
            print("R stopped before the end:", complaint[-1500:], sep="\n")
    for kind, count in total.items():
        print(f"{kind}: " + ", ".join(f"{count[outcome]} {outcome}" for outcome in OUTCOMES))
    for kind, package in KINDS.items():
        if kind not in total:
            print(f"{kind}: not checked here, because {package} is not installed. A skip is not a pass.")
    return 1 if stopped or any(count["disagreed"] for count in total.values()) else 0


def in_python(share: tuple[int, int]) -> dict[str, Counter]:
    import pandas as pd

    part, of = share
    kinds = {}
    if find_spec("pyarrow"):
        import pyarrow

        kinds["pyarrow"] = lambda file: pyarrow.Table.from_pandas(pd.read_csv(file), preserve_index=False)
        kinds["pandas-with-Arrow-columns"] = lambda file: pd.read_csv(file, dtype_backend="pyarrow")
        if find_spec("polars"):
            import polars as pl

            kinds["polars"] = pl.read_csv
    warnings.simplefilter("ignore")
    counts = {kind: Counter() for kind in kinds}
    for folder in FIXTURES:
        plain = {name: pd.read_csv(folder / f"{name}.csv") for name in TABLES}
        others = {kind: {name: read(folder / f"{name}.csv") for name in TABLES} for kind, read in kinds.items()}
        for sentence in sentences(CORPUS)[part - 1::of]:
            expected = answer(sentence, plain)
            for kind, tables in others.items():
                got = answer(sentence, tables)
                refused = isinstance(got, str) and isinstance(expected, str)
                outcome = "refused alike" if refused else "agreed" if got == expected else "disagreed"
                counts[kind][outcome] += 1
                if outcome == "disagreed":
                    print(f"  DIFFER {kind}: {' '.join(sentence.split())[:100]}\n"
                          f"        pandas: {str(expected)[:300]}\n        here  : {str(got)[:300]}")
    return counts


def answer(sentence: str, tables: dict):
    """The columns and rows of an answer, or what was said in place of one."""
    import pandas as pd
    from god import run

    try:
        table = run(sentence, **tables)
    except Exception as refusal:  # noqa: BLE001 (whatever it says is compared)
        return f"{type(refusal).__name__}: {refusal}"
    if type(table) is not pd.DataFrame:
        return [f"came back as {type(table)}"]
    return list(table.columns), as_rows(table.astype(object).where(table.notna(), None).itertuples(index=False))


if __name__ == "__main__":
    raise SystemExit(main())
