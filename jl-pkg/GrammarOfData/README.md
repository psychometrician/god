# GrammarOfData.jl

One small vocabulary of plain words for working with tables: keep some rows, add a column, group and
summarize, sort, join, reshape. It is god's package for Julia. The same sentence works in R and in
Python, where the package is called `god`, on a table in your session or in a database.

```julia
using GrammarOfData

sales = god_table("sales")   # an example table; any DataFrame works

sales |>
  keep(col.region == "West") |>
  add(margin = col.revenue - col.cost) |>
  summarize(margin = total(col.margin), by = col.product) |>
  sort(col.margin, desc = true)
```

The answer is a `DataFrame` when you ask for it with `collect(...)`.

## Installing

```julia
using Pkg
Pkg.add("GrammarOfData")
```

It needs Julia 1.10 or later. The engine that reads a sentence comes with the package, for macOS,
Windows, and Linux with glibc 2.28 or later, so you need no Rust. DuckDB answers the queries.

## What it does

- **A mistake is found before the sentence runs.** If you write `col.reveune`, the message says:
  "there is no column called `reveune`. Did you mean `revenue`?"
- **Words of DataFrames.jl are answered with god's.** `:revenue => sum => :total` is told
  `total = total(col.revenue)`.
- **It takes a table in a database.** `use_engine(connection)` says where, and `god_table("shop.orders")`
  opens one. That is DuckDB, Databricks, and through DuckDB also PostgreSQL, MySQL, SQL Server and SQLite.
- **It writes your sentence as other code.** `show_as(sentence, "dplyr")` writes dplyr, and it writes
  `"pandas"`, `"polars"`, `"pyspark"` and `"sql"` too.

`sort`, `join`, `first`, `last`, `log` and the other words that Julia has already are Julia's own
functions, and go on doing what they did.

## More

- [The manual](https://psychometrician.github.io/god-book/), with every example in Julia, and
  [a chapter for Julia's readers](https://psychometrician.github.io/god-book/languages/julia.html).
- [The source](https://github.com/psychometrician/god), with the engine and the packages for R and Python.

## How it was written

Much of this package's code was written with AI models, and is reviewed and maintained by its author.

The license is the Apache License 2.0.
