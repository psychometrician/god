# god: a grammar of data for R, Python and Julia

<img src="https://raw.githubusercontent.com/psychometrician/god/main/book/images/god-hex.png" alt="The god hex sticker: a slate blue hexagon with a face made of R's pipe, Python's pipe and the word then." align="right" width="150">

**Say it once. Run it anywhere.**

One small vocabulary of plain words for working with tables: keep some rows, add a column, group
and summarize, sort, join, reshape. **The same sentence works in R, in Python and in Julia**, on a
table in your session or in a database.

god is made to be easy to remember: a few everyday words, one meaning for each, and the same rules
everywhere. You should still know it after a year away.

In R:

```r
library(god)

sales <- god_table("sales")   # an example table; any data frame works

sales |>
  keep(region == "West") |>
  add(margin = revenue - cost) |>
  summarize(margin = total(margin), by = product) |>
  sort(margin, desc = TRUE)
#>     product margin
#> 1    Widget    165
#> 2    Gadget    100
#> 3 Doohickey     45
#> 4  Sprocket     18
```

In Python, with the same answer:

```python
from god import *

sales = god_table("sales")   # an example table; any DataFrame works

(sales
  >> keep(col.region == "West")
  >> add(margin = col.revenue - col.cost)
  >> summarize(margin = total(col.margin), by = col.product)
  >> sort(col.margin, desc = True))
```

In Julia it is the Python sentence with `|>` for `>>`, and with `true` for `True`.

The manual shows every word in all three languages: **<https://psychometrician.github.io/god-book/>**

The name is short for **g**rammar **o**f **d**ata, and it is always written in lowercase.

## Installing

In R, from R-universe:

```r
install.packages("god",
  repos = c("https://psychometrician.r-universe.dev", "https://cloud.r-project.org"))
```

On Windows, and on macOS with R from CRAN, that is all. An R that builds packages from source, as
Homebrew's and most on Linux do, also needs a C compiler and [Rust](https://rustup.rs/). On Linux,
DuckDB takes long to build as well. Posit's package manager has it ready-built, for glibc 2.28 or
later, so install it from there first:

```r
install.packages(c("DBI", "duckdb"),
  repos = "https://packagemanager.posit.co/cran/__linux__/manylinux_2_28/latest")
```

In Python 3.11 or later, from PyPI, where the name is longer because `god` was taken:

```bash
pip install grammar-of-data
```

In Julia 1.10 or later, where the package has the name that god's three letters stand for:

```julia
using Pkg
Pkg.add("GrammarOfData")
```

Load it with `library(god)` in R, with `from god import *` in Python, and with `using GrammarOfData`
in Julia. In R,
god's `sort` takes the place of R's own, which you can still call as `base::sort`. In Python, god
hides no built-in name. If you also load the tidyverse in R, load god after it, because dplyr and
purrr use some of the same words.

## What differs between the languages

Only how a column is written, and what each language forces:

| | R | Python | Julia |
|---|---|---|---|
| a column | `revenue` | `col.revenue` | `col.revenue` |
| pipe | `\|>` | `>>` | `\|>` |
| not | `!` | `~` | `!` |
| yes, no, missing | `TRUE`, `FALSE`, `NA` | `True`, `False`, `None` | `true`, `false`, `missing` |
| several columns in one argument | `c(region, product)` | `[col.region, col.product]` | `[col.region, col.product]` |

The verbs, the functions, the names of their arguments and the order they come in are the same.

## Everyday tasks

In R:

```r
# Keep rows, choose columns, make a column
sales |> keep(region == "West" & revenue > 100)
sales |> pick(product, revenue)
sales |> add(margin = revenue - cost)

# Group and summarize
sales |> summarize(orders = row_count(), revenue = total(revenue), by = region)

# Each order's share of its region
sales |> add(share = revenue / total(revenue), by = region)

# The two largest orders, and the newest one in each region
sales |> sort(revenue, desc = TRUE) |> take(2)
sales |> sort(date, desc = TRUE) |> take(1, by = region)

# Add the columns of another table
products <- god_table("products")
sales |> join(products, by = product)

# One row for each product, one column for each region
sales |> widen(name = region, value = total(revenue), by = product)

# Fill what is missing
sales |> fill_missing(cost = 0)
```

In Python:

```python
# Keep rows, choose columns, make a column
sales >> keep((col.region == "West") & (col.revenue > 100))
sales >> pick(col.product, col.revenue)
sales >> add(margin = col.revenue - col.cost)

# Group and summarize
sales >> summarize(orders = row_count(), revenue = total(col.revenue), by = col.region)

# Each order's share of its region
sales >> add(share = col.revenue / total(col.revenue), by = col.region)

# The two largest orders, and the newest one in each region
sales >> sort(col.revenue, desc = True) >> take(2)
sales >> sort(col.date, desc = True) >> take(1, by = col.region)

# Add the columns of another table
products = god_table("products")
sales >> join(products, by = col.product)

# One row for each product, one column for each region
sales >> widen(name = col.region, value = total(col.revenue), by = col.product)

# Fill what is missing
sales >> fill_missing(cost = 0)
```

## Where your table can be

**In a file.** Open it with the package you know, and god begins with the table it gives you: readr,
readxl or haven in R, pandas or polars in Python. The manual has the line for each kind of file.

**In your session.** In R, a data frame, a tibble, a data.table or an Arrow table works as it is. In
Python, a pandas or polars DataFrame or an Arrow table does. In Julia, a `DataFrame` or any table of
Tables.jl does. `collect()` gives you the answer as a data frame in R, as a pandas DataFrame in Python
and as a `DataFrame` in Julia.

**In a database.** Connect once, then open a table by its name. The query runs in the database, and
only the answer comes back.

```r
use_engine(connection)
orders <- god_table("shop.orders")
orders |> summarize(revenue = total(revenue), by = region)
```

```python
use_engine(connection)
orders = god_table("shop.orders")
orders >> summarize(revenue = total(col.revenue), by = col.region)
```

This works with Databricks, Spark and DuckDB, and through DuckDB with PostgreSQL, SQL Server, MySQL
and SQLite. In Python, a Spark table needs no connection. The manual shows how to connect to each
database.

## A mistake is found before the sentence runs

god reads the whole sentence first, and its message names the word to fix. If you write `reveune`,
it says: "there is no column called `reveune`. Did you mean `revenue`?"

## The same sentence in a tool you know

`show_as(sentence, "dplyr")` writes your sentence as dplyr code. It also writes `"pandas"`,
`"polars"`, `"pyspark"`, `"sql"` and `"spark"`, so you can take your work out of god at any time.

## Every word answers for itself

`?keep` in R and `help(keep)` in Python open a page with an example you can run, and every verb and
function has one.

## More

- [The manual](https://psychometrician.github.io/god-book/), in all three languages.
- [How god works, its whole vocabulary, and how to contribute](https://github.com/psychometrician/god/blob/main/CONTRIBUTING.md).
- [gog](https://github.com/psychometrician/gog), the sibling project, a grammar of graphics.
- The code is under the [Apache License 2.0](https://github.com/psychometrician/god/blob/main/LICENSE),
  and the manual's prose is under [CC BY-NC-SA 4.0](https://github.com/psychometrician/god/blob/main/book/LICENSE.md).
