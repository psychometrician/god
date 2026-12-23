# god — a grammar of data, for Python

One small vocabulary for manipulating tables, spelled the same way in Python, in
R, and as plain text. A pipeline is checked whole before any of it runs, so a
bad column is reported at the step that names it rather than failing partway
through — or worse, not failing.

```python
from god import *

sales = god_table("sales")

sales >> keep(col.region == "West") \
      >> add(margin = col.revenue - col.cost) \
      >> summarize(margin = total(col.margin), by = col.product)
```

```
     product  margin
0  Doohickey    45.0
1     Gadget   100.0
2   Sprocket    18.0
3     Widget   165.0
```

`god_table("sales")` reads the manual's example table. Put your own
`invoices.csv` in a `data/` folder and `god_table("invoices")` reads it, the
same way in Python and in R, so one file is one table in either.

The same sentence runs as plain text, byte-for-byte what you would paste into R
or into a database:

```python
run("""
sales
  then keep where [region] is "West"
  then add [margin] as [revenue] - [cost]
  then summarize [margin] as total([margin]) by [product]
""")
```

And when you reach the edge of the vocabulary, it shows you the same pipeline in
a tool you already know — `show_as(pipeline, "pandas")`, or `"polars"`,
`"pyspark"`, `"dplyr"`, `"sql"`, `"spark"`.

## Installing

```bash
pip install grammar-of-data
```

Then `import god`. The wheel carries its own engine, so there is nothing else to
install.

## Every word answers for itself

`help(god.keep)`, `help(god.summarize)`, `help(god.add_combinations)` — every
verb, function and grammar word has a page with a worked example, a small table
going in and the answer coming out.

## The two names to know

A column is `col.name`, because Python cannot look one up in your data the way R
does. The pipe is `>>`. Those are the two names to know, and `col.` is the only
difference from R that god chooses. The rest is what Python itself forces: `~`
where R writes `!`, `True` where R writes `TRUE`, and a list in brackets where R
writes `c(...)`. The words and the order of their arguments are the same, as in
`is_in(col.region, "West", "East")`, which R writes
`is_in(region, "West", "East")`.

The manual, live in both languages, is at
<https://psychometrician.github.io/god-book/>.
