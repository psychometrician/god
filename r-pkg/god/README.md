# god — a grammar of data, for R

One small vocabulary for manipulating tables, spelled the same way in R, in
Python, and as plain text. A pipeline is checked whole before any of it runs, so
a bad column is reported at the step that names it rather than failing partway
through — or worse, not failing.

```r
library(god)

sales <- god_table("sales")

sales |>
  keep(region == "West") |>
  add(margin = revenue - cost) |>
  summarize(margin = total(margin), by = product)
#>     product margin
#> 1 Doohickey     45
#> 2    Gadget    100
#> 3  Sprocket     18
#> 4    Widget    165
```

`god_table("sales")` reads the manual's example table. Put your own
`invoices.csv` in a `data/` folder and `god_table("invoices")` reads it, the
same way in R and in Python, so one file is one table in either.

The same sentence runs as plain text, byte-for-byte what you would paste into
Python or into a database:

```r
run(r"(
sales
  then keep where [region] is "West"
  then add [margin] as [revenue] - [cost]
  then summarize [margin] as total([margin]) by [product]
)")
```

R 4.0's raw strings are why that needs no escaping: the text is the text.

And when you reach the edge of the vocabulary, it shows you the same pipeline in
a tool you already know — `show_as(pipeline, "dplyr")`, or `"pandas"`,
`"polars"`, `"pyspark"`, `"sql"`, `"spark"`.

## Installing

```r
install.packages("god",
  repos = c("https://psychometrician.r-universe.dev", "https://cloud.r-project.org"))
```

On Windows, and on macOS with CRAN's own build of R, that is a binary, with no
toolchain to set up. An R that installs packages from source, as Homebrew's and
most Linux builds do, compiles the engine during installation instead, which
needs [Rust](https://rustup.rs/). An install that cannot build one refuses and
says why, rather than succeeding into a package that cannot answer a pipeline.

## Every word answers for itself

`?keep`, `?summarize`, `?take_last` — every verb has a page with a worked
example, a small table going in and the answer coming out. The functions inside
a verb, such as `total` and `rank`, are read out of the expression rather than
exported, so the manual explains them, and `?rank` opens base R's own page.

## One name this package masks

`sort`. The grammar's `sort` takes the word's everyday meaning, `base::sort`
stays one `base::` away, and loading the package says so once. The other exports
are the grammar's own words and shadow nothing in base R.

The manual, live in both languages, is at
<https://psychometrician.github.io/god-book/>.
