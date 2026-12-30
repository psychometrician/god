#!/usr/bin/env python3
"""Writes the four front pages: GitHub's, R-universe's, PyPI's and the Julia package's.

    python3 .github/front-pages.py            writes them
    python3 .github/front-pages.py --check    says which one is not what this file makes, and fails

They are one text, and it is here. What differs is the code, how to install, and the package's name. GitHub's page has
all three languages. So edit this file and not a README. The test suites run every example on the pages.

Every link is a whole address, because a registry shows its page without the repository around it.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANUAL = "https://psychometrician.github.io/god-book/"
CODE = "https://github.com/psychometrician/god"
HEX = "https://raw.githubusercontent.com/psychometrician/god/main/book/images/god-hex.png"
PATH = "https://raw.githubusercontent.com/psychometrician/god/main/book/images/how-a-sentence-is-answered.svg"

# One sentence for the lists and the search results of the registries. DESCRIPTION and pyproject.toml carry it.
SHORT = ("Say what you want from a table, in plain words. The same sentence works in R, in Python and in Julia, "
         "on a table in your session or in a database")

FIRST = {
    "R": """```r
library(god)
sales <- god_table("sales")   # an example table; any data frame works

sales |>
  keep(region == "West") |>
  add(margin = revenue - cost) |>
  summarize(total_margin = total(margin), by = product) |>
  sort(total_margin, desc = TRUE)
```""",
    "Python": """```python
from god import *
sales = god_table("sales")   # an example table; any DataFrame works

(sales
  >> keep(col.region == "West")
  >> add(margin = col.revenue - col.cost)
  >> summarize(total_margin = total(col.margin), by = col.product)
  >> sort(col.total_margin, desc = True))
```""",
    "Julia": """```julia
using GrammarOfData
sales = god_table("sales")   # an example table; any DataFrame works

sales |>
  keep(col.region == "West") |>
  add(margin = col.revenue - col.cost) |>
  summarize(total_margin = total(col.margin), by = col.product) |>
  sort(col.total_margin, desc = true)
```""",
}

ANSWER = """```
  product    total_margin
  Widget              165
  Gadget              100
  Doohickey            45
  Sprocket             18
```"""

INSTALL = {
    "R": """On Windows and macOS:

```r
install.packages("god",
  repos = c("https://psychometrician.r-universe.dev",
            "https://packagemanager.posit.co/cran/latest"))
```

Keep both addresses: the first has god, and the second has DBI and duckdb, which god needs.

With R 4.4 or older, R builds god on your computer, and it needs tools for that. `R.version.string` shows which R you
have. Install the tools first: on Windows, [Rtools](https://cran.r-project.org/bin/windows/Rtools/) for your version of R. On
a Mac, run `xcode-select --install` in a terminal, and wait until it is finished. Then start R again and run the line
above. When R asks whether to install from sources, answer yes.

On Linux:

```r
linux <- paste0("https://packagemanager.posit.co/cran/latest/bin/linux/manylinux_2_28-",
                R.version$arch, "/", getRversion()[1, 1:2])
install.packages("god", repos = c("https://psychometrician.r-universe.dev", linux))
```""",
    "Python": """```bash
pip install grammar-of-data
```""",
    "Julia": """```julia
using Pkg
Pkg.add("GrammarOfData")
```""",
}

NOTES = {
    "R": """It needs R 4.2 or later. This also installs the two packages that god uses: duckdb, which does the heavy work, and
DBI, which R uses to talk to a database. The second address has both of them ready-built for your system and your R.
Without it, a computer with Linux has to build DuckDB, and that takes a long time.

On Linux, R builds god on your computer. That takes a few seconds and needs a C compiler.

Load god after the tidyverse, because dplyr and purrr use some of the same words. `?keep` opens the page of a word,
and every word has one.""",
    "Python": """It needs Python 3.11 or later. The name on PyPI is longer because `god` was taken, and you still write
`from god import *`. `help(keep)` opens the page of a word, and every word has one.""",
    "Julia": """It needs Julia 1.10 or later. The name is what god's three letters stand for: **g**rammar **o**f **d**ata.
`?keep` opens the page of a word, and every word has one.""",
}

FRAMES = {
    "R": "A data frame, a tibble, a data.table or an Arrow table",
    "Python": "A pandas or polars DataFrame or an Arrow table",
    "Julia": "A `DataFrame` or any table of Tables.jl",
    None: "A data frame, a polars or an Arrow table",
}


def page(language):
    """The page of one language, or GitHub's page, which has all three."""
    everywhere = language is None
    title = {None: "# god: a grammar of data", "Julia": "# GrammarOfData.jl: god for Julia"}.get(language, f"# god for {language}")
    if everywhere:
        first = "\n\n".join(["In R:", FIRST["R"], "In Python:", FIRST["Python"], "In Julia:", FIRST["Julia"],
                             "One answer, in all three:", ANSWER])
        install = "\n\n".join(
            ["In R 4.2 or later:", INSTALL["R"],
             "In Python 3.11 or later:", INSTALL["Python"], "In Julia 1.10 or later:", INSTALL["Julia"]])
    else:
        first = "\n\n".join([FIRST[language], ANSWER])
        install = "\n\n".join([INSTALL[language], NOTES[language]])
    written = "" if language != "Julia" else (
        "\nMuch of this package's code was written with AI models, and is reviewed and maintained by its author.\n")
    return f"""{title}

<img src="{HEX}" alt="The god hex sticker: a face made of R's pipe, Python's pipe and the word then." align="right" width="150">

**Say it once. Run it anywhere.**

{SHORT}.

*Keep the West. Add a margin. Total it for each product. Largest first.*

You just said it. Now write it:

{first}

**📖 Read the book, free and online: <{MANUAL}>**

Every word is there, with a live example in R, in Python and in Julia. Start with
[Your first sentence]({MANUAL}chapters/first-pipeline.html), or with [Why god exists]({MANUAL}chapters/why-god-exists.html).

## Why god

- **Easy to remember.** A few everyday words, and one meaning for each. You still know them after a year away.
- **One sentence, three languages.** The words and their order are the same in R, Python and Julia. Learn it once.
- **It reads in the order it happens.** One step, then the next. Never a query inside a query.
- **It finds your mistake before anything runs.** Write `reveune`, and god says: "there is no column called `reveune`. Did you mean `revenue`?"
- **It takes your table where it is.** {FRAMES[language]}, or a table in Databricks, PostgreSQL, SQL Server, MySQL, SQLite or DuckDB.
- **DuckDB does the heavy work.** It comes with god. You never start it, and you write no SQL.
- **You are never locked in.** `show_as(sentence, "dplyr")` writes the same work as dplyr, and also as pandas, polars, PySpark or SQL.

<img src="{PATH}" alt="Three boxes: R, Python and Julia, each with its pipe or run. An arrow leads from them to the text form, then to god's engine, which checks the sentence and writes it as SQL, then to DuckDB, which runs it on your table, and then to the answer." width="100%">

New to code? Write it as plain text. This line is the same in all three languages:

```
run("sales then sort [revenue] descending then take 3")
```

## Your tables in a database

Connect once. Then `god_table` opens a table there by its full name:

| Your table is in | The line that opens it |
|---|---|
| Databricks | `god_table("samples.nyctaxi.trips")` |
| PostgreSQL | `god_table("store.public.sales")` |
| SQL Server or Azure SQL | `god_table("store.dbo.sales")` |
| MySQL | `god_table("store.shop.sales")` |
| SQLite | `god_table("store.main.sales")` |
| DuckDB | `god_table("main.sales")` |

`store` is a name that you choose when you connect. The sentence under the line does not change, and god reads no rows
until you write one. [Your own data]({MANUAL}parts/your-own-data.html) shows how to connect to each of them.

## Install

{install}

## More

- [The book]({MANUAL}), and in it [SQL and god, side by side]({MANUAL}chapters/sql-and-god.html).
- [How god works, and how to contribute]({CODE}/blob/main/CONTRIBUTING.md).
- [gog](https://github.com/psychometrician/gog), its sibling, is a grammar of graphics.
{written}
The code is under the [Apache License 2.0]({CODE}/blob/main/LICENSE), and the book's prose is under [CC BY-NC-SA 4.0]({CODE}/blob/main/book/LICENSE.md).
"""


PAGES = {
    "README.md": None,
    "r-pkg/god/README.md": "R",
    "py-pkg/god/README.md": "Python",
    "jl-pkg/GrammarOfData/README.md": "Julia",
}


def main():
    old = [name for name, language in PAGES.items()
           if not (ROOT / name).exists() or (ROOT / name).read_text(encoding="utf-8") != page(language)]
    if "--check" in sys.argv:
        for name in old:
            print(f"{name} is not what .github/front-pages.py makes. Edit that file, and run it.")
        return 1 if old else 0
    for name in old:
        (ROOT / name).write_text(page(PAGES[name]), encoding="utf-8")
        print("wrote", name)
    return 0


if __name__ == "__main__":
    sys.exit(main())
