# Changelog

What changed in each version of god, for someone who uses it. One number is for
all the packages: `god` in R, `grammar-of-data` on PyPI, and `GrammarOfData` in
Julia. The commits have every detail.

## 0.3.1 (unreleased)

### Changed

- **The note of `god_table` says first that it worked**: "`sales` is loaded from the
  book's website, because there is no file `data/sales.csv` here". The old words
  began with the missing file and looked like an error.

## 0.3.0 (2026-12-29)

### Changed

Some sentences that worked in 0.2.3 need one word changed. The message shows the
line to write.

- **Largest first is `desc`**, in `sort` and in `rank`: `sort(revenue, desc = TRUE)`.
  `descending(revenue)` is refused in R and Python. The text form keeps
  `sort [revenue] descending`.
- **In Python, a question is a function with the column first**, as in R:
  `is_in(col.region, "East")`, `starts_with`, `ends_with`, `contains` and
  `is_missing`. The old methods, such as `col.region.is_in([...])`, are refused.
- **In the text form**, a set is asked with `is in`, and the two ends of a text
  with `starts with` and `ends with`.
- **The details of `take`, `take_last` and `join` need their names**:
  `join(products, by = product)`.
- **`when` always says what the rest get**, as `look_up` does:
  `when(revenue > 100, "big", otherwise = NA)`. Without `otherwise` it is refused.
- **A `missing` that becomes a column says its kind**: `to_number(NA)`,
  `to_text(NA)` or `to_date(NA)`.
- **A division by 0 is missing**, on every engine.
- **`first` and `last` with a `by` need a `sort` before them**, as `previous` does:
  `sort(day) |> summarize(price = last(price), by = shop)`.
- **Rows stay where they are until a sentence sorts.** With no `by`, `first`, `last`
  and `take` read the rows as the table has them, and give the same answer on every
  run.
- `join_rows` with no `sort` puts its texts in alphabetical order.
- `split_text` is missing where a text has no such piece. It was an empty text. The
  pieces count from 1, so a piece 0 is refused.
- A column that `add` replaces keeps its place in the table.
- `widen` makes its new columns in the order of their values.
- Text that `to_number` or `to_date` cannot read is refused, and the message shows
  the text.
- god needs DuckDB 2.0, R 4.2 and Python 3.11, or later.

### Added

- **god in Julia.** `GrammarOfData` has every verb and every function, and brings
  its engine with it.
- **Tables in a database, in all three languages.** `use_engine(connection)` and
  `god_table("shop.orders")` open a table in Databricks, PostgreSQL, MySQL, SQL
  Server, SQLite or DuckDB, and the sentence stays the same.
- **Arrow tables are read as they are**, in R and in Python, and a category comes back
  with its order.
- **New functions.**
  - Numbers: `round_to`, `absolute`, `square_root`, `power`, `log` and `percentile`.
  - Dates: `days_between`, `days_after` and `to_datetime`.
  - Text: `first_characters`, `last_characters`, `characters_from` and `digits_of`.
- **`total`, `average`, `smallest` and `largest` read across a row**:
  `total(where(starts_with(name, "q")))`.
- `rename` can make names by a rule: `rename(lower(name))`.
- In R, a value from your session stands in a sentence by its name:
  `keep(revenue > limit)`.
- R's `%%` and `%/%`, and Python's `%` and `//`, work in a sentence.
- **Messages show the line to write.** A word of dplyr, tidyr, base R, pandas,
  polars, DataFrames.jl or SQL is answered with god's line, in your own columns.
- Every verb and function has a help page in R.

### Faster

- **A sentence on a table in your session takes a fraction of the time.** For a
  million rows in R, keeping some rows went from 51 to 7 milliseconds, a sort from
  148 to 27, and a join from 102 to 11.

### Fixed

- A number too large for the kind of whole number its column has is answered. It
  stopped the sentence, and could be wrong on Spark.
- `median` of decimal numbers is no longer rounded.
- In R, a verb on a data frame no longer reads a table of the same name in the
  database that is in use.
- In R, a misspelled argument is refused by its name. It was read as one more column.
- In R, `grepl` is no longer read as `contains` where its pattern means something else.
- In R, columns that are tables themselves, `integer64` columns and times kept as
  whole seconds come back right.
- Several threads can ask god at the same time in Python, and Ctrl-C stops a sentence.
- The code that `show_as` prints for dplyr, pandas, polars and PySpark gives the
  query's answer in many more cases.

### Installing

- On Windows, god needs no other library. 0.2.3 needed one from Microsoft's Visual C++.
- The page of the R package says how to get DuckDB ready-built on Windows, macOS and Linux, for R 4.2 and later.
- On Linux, and with an older R, the R package downloads its engine. You no longer need Rust.
- On a Mac with an Intel processor, R gets an engine that runs there. 0.2.3 from R-universe did not.
- When the R package cannot install, it says why, and how to mend it.
- `pip` installs pyarrow with god.

### The book

- Examples are in R, Python, Julia and plain text.
- The first part teaches one small idea at a time, and there are questions to
  practice with.
- New chapters: why god exists, the parts of a sentence, SQL and god side by side,
  your own data, each database, numbers, and writing god in R, in Python and in
  Julia.
- The cookbook has seven pages of recipes, and the appendices list every word and
  every example table.

## 0.2.3 (2026-10-26)

### Changed

- **After a `join`, `take`, `first`, `last` and `join_rows` ask for a `sort`.** A join
  has no order of its own, and R and Python could give different rows.
- `rank` and `running_total` are missing on a row whose own value is missing.
- `widen` refuses a row whose name is missing. It left the row out before.

### Added

- `god_table` reads a CSV file the same way in R and in Python, keeps its column
  names, and says what went wrong.
- In Python, `first_present` takes a value as its last choice, and `NaN` and `pd.NA`
  are read as `missing`.
- A table with a name in parts, such as `shop.products`, can be the other table in
  a `join`.

### Fixed

- `widen` without `giving` runs on DuckDB 2.0.
- A number in a sentence keeps every digit it was written with.
- `to_text` writes a whole number with no decimal point.
- A column name with a comma in it works, and so does an R table with a dot in its name.
- `take` with a `by`, `take` with ties and `take_last` give their rows in the same
  order every time.
- The code that `show_as` prints agrees with the query on tables with missing values.
- A pandas table with plain numbers, or with text kept as Python objects, is read
  several times faster.

## 0.2.2 (2026-08-21)

### Changed

- **`to_whole` is now `round_below` and `round_above`.**
- **Missing values sort last, in both directions, on every engine.** Write
  `missing first` for the other way.
- `hour` refuses a date that has no time.

### Added

- `look_up`, `standard_deviation`, `rolling`, `latest`, `remainder` and `join_rows`.
- `keep` can ask many columns one question:
  `keep(where_any(startsWith(name, "q"), value > 3))`.
- `join` and `matching` take a key that the two tables name differently.
- `take` can keep the rows that tie with the last one.
- `previous` and `following` can look several rows away.
- `god_table` reads a file on your computer before it asks the network.

### Fixed

- In R, god's verbs still work when dplyr is attached after god.
- In Python, every refusal is one short message.
- Printed pandas and polars agree with the engine about `to_date`.

## 0.2.1 (2026-08-14)

- **Added:** `take_last`, for the rows at the end of a `sort`.
- **Changed:** the R package says that it needs R 4.1, which was true before too.
- **Fixed:** in Python, `except GodError` catches every refusal.
- **Fixed:** a table in the place of a column is refused with a short message, and is
  no longer printed whole.

## 0.2.0 (2026-08-12)

- **Added:** `add_combinations`, for the rows that are not there.
- **Added:** `join_text`, for putting text together.
- **Added:** `show_steps`, which draws what each step does to the table.
- **Added:** a worked example on the help page of every word.
- **Changed:** in R, `nrow()`, `names()` and `$` on a sentence that has not run are
  refused.

## 0.1.0 (2026-08-10)

- **Added:** the Python package on PyPI: `pip install grammar-of-data`.
- **Added:** `god_table("sales")` gives any example table of the book.
- **Changed:** a refusal shows the line to write.
- **Changed:** `fill_missing` refuses a value that depends on the order of the rows.
- **Fixed:** in R, a column name with a space in it works.
- **Faster:** a sentence on a large pandas table takes about a third of the time.

## 0.0.1 (2026-08-08)

The first version: the verbs in R and in Python, the text form, `show_as` for SQL,
dplyr, pandas, polars and PySpark, and the first book.
