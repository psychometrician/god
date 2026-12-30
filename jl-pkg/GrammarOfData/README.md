# GrammarOfData.jl: god for Julia

<img src="https://raw.githubusercontent.com/psychometrician/god/main/book/images/god-hex.png" alt="The god hex sticker: a face made of R's pipe, Python's pipe and the word then." align="right" width="150">

**Say it once. Run it anywhere.**

Say what you want from a table, in plain words. The same sentence works in R, in Python and in Julia, on a table in your session or in a database.

*Keep the West. Add a margin. Total it for each product. Largest first.*

You just said it. Now write it:

```julia
using GrammarOfData
sales = god_table("sales")   # an example table; any DataFrame works

sales |>
  keep(col.region == "West") |>
  add(margin = col.revenue - col.cost) |>
  summarize(total_margin = total(col.margin), by = col.product) |>
  sort(col.total_margin, desc = true)
```

```
  product    total_margin
  Widget              165
  Gadget              100
  Doohickey            45
  Sprocket             18
```

**📖 Read the book, free and online: <https://psychometrician.github.io/god-book/>**

Every word is there, with a live example in R, in Python and in Julia. Start with
[Your first sentence](https://psychometrician.github.io/god-book/chapters/first-pipeline.html), or with [Why god exists](https://psychometrician.github.io/god-book/chapters/why-god-exists.html).

## Why god

- **Easy to remember.** A few everyday words, and one meaning for each. You still know them after a year away.
- **One sentence, three languages.** The words and their order are the same in R, Python and Julia. Learn it once.
- **It reads in the order it happens.** One step, then the next. Never a query inside a query.
- **It finds your mistake before anything runs.** Write `reveune`, and god says: "there is no column called `reveune`. Did you mean `revenue`?"
- **It takes your table where it is.** A `DataFrame` or any table of Tables.jl, or a table in Databricks, PostgreSQL, SQL Server, MySQL, SQLite or DuckDB.
- **DuckDB does the heavy work.** It comes with god. You never start it, and you write no SQL.
- **You are never locked in.** `show_as(sentence, "dplyr")` writes the same work as dplyr, and also as pandas, polars, PySpark or SQL.

<img src="https://raw.githubusercontent.com/psychometrician/god/main/book/images/how-a-sentence-is-answered.svg" alt="Three boxes: R, Python and Julia, each with its pipe or run. An arrow leads from them to the text form, then to god's engine, which checks the sentence and writes it as SQL, then to DuckDB, which runs it on your table, and then to the answer." width="100%">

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
until you write one. [Your own data](https://psychometrician.github.io/god-book/parts/your-own-data.html) shows how to connect to each of them.

## Install

```julia
using Pkg
Pkg.add("GrammarOfData")
```

It needs Julia 1.10 or later. The name is what god's three letters stand for: **g**rammar **o**f **d**ata.
`?keep` opens the page of a word, and every word has one.

## More

- [The book](https://psychometrician.github.io/god-book/), and in it [SQL and god, side by side](https://psychometrician.github.io/god-book/chapters/sql-and-god.html).
- [How god works, and how to contribute](https://github.com/psychometrician/god/blob/main/CONTRIBUTING.md).
- [gog](https://github.com/psychometrician/gog), its sibling, is a grammar of graphics.

Much of this package's code was written with AI models, and is reviewed and maintained by its author.

The code is under the [Apache License 2.0](https://github.com/psychometrician/god/blob/main/LICENSE), and the book's prose is under [CC BY-NC-SA 4.0](https://github.com/psychometrician/god/blob/main/book/LICENSE.md).
