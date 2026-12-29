# Contributing to god

The grammar parses, checks and compiles; the command line, both launchers, the
live manual and the parity harness all exist and run. This document is how the
pieces fit together, and the commands below are the proof to run.

---

## Why

Data manipulation has many flavors and one core. Every tool in common use can
filter rows, derive a column, group and total, order and truncate, the same
handful of ideas. What differs is spelling, and the spellings do not agree:

```
dplyr       df |> group_by(g) |> summarise(total = sum(x))
pandas      df.groupby('g')['x'].sum().reset_index()
polars      df.group_by('g').agg(pl.col('x').sum().alias('total'))
data.table  df[, .(total = sum(x)), by = g]
SQL         SELECT g, SUM(x) AS total FROM df GROUP BY g
```

**The hard part of learning this is not the ideas.** It is that each tool's rules
for combining its parts collected exceptions over the years: pandas has three
ways to filter a row and an index that changes what `[]` means; SQL's clause
order is not its execution order; dplyr carries both `group_by()` and `.by`.

god takes its discipline from Hangeul, the Korean alphabet, by way of its sibling
project. The power there was never in having few letters, since English has few
letters and still takes years to write well. **The power is that the letters
combine without exceptions.** So this is a deliberately small kernel where a rule
you learn in one place holds in every other, answerable to stated laws, with one
promise:

> A beginner should be able to read any sentence of god aloud on day one and write
> one themselves on day two.

And its working form: **if you can say it two ways, one of them is a bug.**

## The one rule every spelling follows

**The goal of god is one grammar of data that a person can use in R, in Python and
in Julia without much change.** So the only difference between the languages is
how a column is written, `revenue` in R and `col.revenue` in Python and Julia, apart
from what the languages themselves force: the pipe, `!` and `~`, `TRUE`, `True` and
`true`, `c(a, b)` and `[a, b]`, and the parentheses that Python and Julia need around
a comparison beside `&`.

Before adding a word, write its line in R, in Python and in Julia, one above the other.
If they differ in anything else, change the spelling and not the rule. A word a
person brings from another package may be *read*, the way R reads `%in%` as
`is_in` and `is.na` as `is_missing`. It is not taught, and no message shows it.

Three checks hold this. `parity/same.py` puts every word in every place it can
stand, spells each sentence in R, in Python and in Julia, and fails on any other
difference. `parity/vocabulary.py` compares the arguments: their names, which
ones may go in without a name, and what each is when left out.
`book/check_same.py` compares every R tab in the book with its Python tab and its
Julia tab.

---

### It has to be easy to remember

**god wins people with its interface and not with its features.** Many packages
can do more with a table. What a person cannot keep is their syntax and their
long lists of options. So a change that makes god do more and harder to remember
is a loss, and it is not made.

Ask four questions, in this order, before anything is added:

1. **Can a word that is here already do it?** Teaching `to_date` to read one more
   way of writing a date costs a reader nothing. A new word does.
2. **Does it need an option?** Do the sensible thing without one, and refuse, with
   the line to write, where there is no one sensible thing.
3. **Would somebody guess it?** Say the task aloud. The word should be one of the
   words you said.
4. **Would it still be there after a year away?** If you would have to look it up
   again, look for a plainer one.

### A sentence is built as English builds one

god is a grammar, so a step has parts, as an English sentence has.

| Part | What it is | Examples |
|---|---|---|
| Verb | The task, and always the first word of the step | `keep`, `sort`, `join` |
| Noun | What the task works on: a column, a number of rows, the rows that fit a question, another table, or something calculated | `[revenue]`, `3`, `where [region] is "West"`, `total([revenue])` |
| Detail | How the task is done | `descending`, `by [product]`, `with ties` |

A new task is a verb. A new way to do a task that is here is a detail on its verb, and not a
second verb: there is one `join`, and `unmatched` says which kind. A sentence is complete without
its details, so each one has a default. Then read the line aloud. It should say in English what
it does, as closely as it can. English has many exceptions and god has none, so where the two pull
apart, god stays consistent.

## The `§N` citations

Comments in this repository cite section numbers, like `§7` or `§14`. They point
into the project's design document, which records each decision with the reason
it was made. **The comment always carries its meaning by itself** — the citation
is provenance, not a link you need to follow, and no comment depends on your
being able to read the section it names.

If you want the reasoning behind a decision and the comment does not give enough
of it, that is a defect in the comment. Open an issue and it gets rewritten.

## The vocabulary

Sixteen verbs, fifty-one functions, and the words that hold a sentence together.

**Verbs**, and the list is closed. `keep` · `pick` · `add` · `summarize` ·
`sort` · `take` · `take_last` · `join` · `add_rows` · `add_combinations` ·
`drop_duplicates` · `rename` · `drop_missing` · `fill_missing` ·
`lengthen` · `widen`

**Every verb is an imperative English verb, with no exceptions.** A pipeline is a
sequence of instructions, so a step named with a noun reads against the grain of
what it is. That is why choosing columns is `pick` and not `columns`.

**Functions.** `total` · `average` · `median` · `percentile`, which counts to
100 · `smallest` · `largest` · `standard_deviation` · `first` · `last` ·
`row_count` · `unique_count` · `first_present` · `between` · `remainder`

**Numbers.** `round_to`, where a half goes away from zero · `absolute` ·
`power` · `square_root` · `log`

**Along the rows.** `rank` · `row_number` · `running_total` · `previous` ·
`following` · `latest`, which fills a hole with the last value that was there ·
`rolling`, which asks an aggregate of the last few rows —
`rolling(average([revenue]), 7)` is the seven-row average, sliding

**Dates.** `year` · `month` · `day` · `weekday` · `hour`, where `weekday` counts
Monday as 1 wherever it runs · `days_between` · `days_after`

**Text.** `lower` · `upper` · `trim` · `characters` · `replace_text` ·
`split_text` · `first_characters` · `last_characters` · `characters_from` ·
`digits_of`, which reads the first number written in text

**Converting**, always written out, never on your behalf. Every one begins
`to_`, and nothing else does: `to_number` · `to_text` · `to_date` ·
`to_datetime`, which keeps the time of day. The last two take `"month first"`
or `"day first"` where the text is written that way. Moving a number to a whole
one is not a conversion and does not begin `to_`: `round_below` and
`round_above` say which way they go, and `round_to([x], 0)` goes to the nearest

**The conditional.** `when(question, answer, …, otherwise = )`, where the first
question that is true wins. The `otherwise` is required, as in `look_up`:
`otherwise = NA` leaves the rest empty.

**The lookup table.** `look_up(column, from, to, …, otherwise = )`, written
values becoming written values, pairs side by side. The `otherwise` is
required: name the column to keep unpaired values, `missing` to leave them
empty, or write a default.

**The structure words**, which are how a sentence holds together: `then` joins
steps, `where` asks a question, `as` names what a step makes, `by` groups,
`descending` turns a sort key around (the languages write `desc`), `all_but`
inverts a column list, `unmatched` says whose rows survive a `join`, `with ties`
keeps the rows level with the last one a `take` took, and `giving` declares the
columns a `widen` makes. Choosing columns by rule uses `name`, `value` and `kind`, and `any` or
`every` asks one question of all of them at once; `total(where name starts with "q")`
adds up a row across the columns it chooses, and `name "{name}_total"` names
what a rule makes; text is tested with `starts with`,
`ends with` and `contains`; and `matching` is the join that cannot multiply rows,
asking "has a partner?" without bringing any columns in.

**Words where the hosts disagree**, replaced by one that means the same
everywhere: `is` for equality, `yes` and `no` for truth, `missing` for the absent
value, `is in { … }` for membership, `and` · `or` · `not`.

The engine prints the same list itself, with `god-cli --vocabulary` (the binary
behind the `god` transcripts on this page), and the project's checks compare
this section against it, so the copy above cannot quietly fall out of step.

Every one of these is checked against what the name already means elsewhere. A
word that would read as one thing and do another is renamed, which is why
appending rows is `add_rows` and not `stack`, since `utils::stack` reshapes to
long format and would have been the dangerous kind of collision.

Text is taken apart with `split_text` and put back together with `join_text`,
which is the same word read the other way. `join_rows` is the one that reaches
down a group instead of across a row, running every value in it into one line.

## How it works

<p align="center">
  <img src="book/images/pipeline.svg" width="100%"
       alt="Four spellings of one grammar, R with its pipe, Python with its pipe, Julia with its pipe, and the plain text form, all build the same plan. One checker reads the whole plan before anything runs. From there the plan is either executed, on DuckDB or Spark, or printed as SQL, Spark SQL, the text form, dplyr, pandas, polars or PySpark.">
</p>

**god is not an engine and does not pretend to be one.** It owns the words, the
checking and the error messages; the joining, grouping, sorting and null handling
belong to an engine underneath. `god-core` has **no dependencies at all**. It
turns text into a plan and a plan into text, and neither job needs a library.

**A column can be called anything**, including a word the grammar uses. Each
spelling has an unambiguous answer: R looks names up in your data first, Python and
Julia write `col.sort`, and the text form writes `[sort]`. No backticks, no escape
words, and no list of names you are forbidden to use.

Because the whole pipeline is read before anything runs, a mistake in step two
of seven costs nothing and is reported as step two's, with a caret under the
exact words. This transcript, like every example here, is executed by the
project's checks:

```
$ god --columns 'region:text,product:text,revenue:number,cost:number,ordered_on:date' 'sales then keep where [reveune] > 100'
illegal: there is no column called `reveune`. Did you mean `revenue`? The table has: region, product, revenue, cost, ordered_on
  |
1 | sales then keep where [reveune] > 100
  |                       ^^^^^^^^^
```

### The same sentence as plain text

A Databricks SQL cell, a config file, a sentence you stored or generated. The
same grammar, written as text:

```
sales
  then keep where [region] is "West"
  then add [margin] as [revenue] - [cost]
  then summarize [total_margin] as total([margin]) by [product]
  then sort [total_margin] descending
```

The sentence at the top of the README is exactly this in every language, so a
sentence can move between a script, a notebook and a warehouse without being
rewritten. A sentence in this form is data, so it can be stored and sent, and
`run` executes one in R, in Python and in Julia. Whoever writes a question and whoever runs
it do not have to be the same person.

### It shows you what it wrote

A small vocabulary covers most of what people do and never all of it. So when you
reach the edge, god hands you the same pipeline in a language you already know:

```
$ god --columns 'region:text,revenue:number' --as dplyr 'sales then keep where [region] is "West" then take 10'
sales |>
  filter((region == "West")) |>
  head(10)
```

The single quotes around the pipeline keep the shell away from the
double-quoted text value inside, which is the grammar's one quoting rule, and
the same wrap passes unchanged to `run` in R and in Python. Julia needs three double
quotes on each side.

**Knowing god is meant to make the tools you already use easier, not to replace
them.** The edge of the vocabulary is a doorway rather than a wall.

The same translation is callable from inside each language: `show_as` prints a
pipeline in any of the seven targets, and `god_sql` hands back the query for a
table you describe.

**`show_steps` draws what a pipeline does to the table**, step by step, without
running any of it: the columns each step makes, the ones it takes away, and what
a second table sends across when you join one. A sentence god refuses is drawn
too, as far as it checked, with the refusal under the words that stopped it. So
when a column is missing because an earlier step removed it, the drawing shows
where it went.

### So how fast is it?

That question has two answers, and keeping them apart is the honest way to ask
it.

**What god costs is compiling your sentence and handing the tables over.** Compiling
is reading it, checking it against the columns, and writing the query. It takes the
same time for a hundred rows and for a hundred million. Handing over grows with the
table, so god sends the engine as little as it can. A column the query does not read is
not sent. Text goes as numbers where its letters do not matter. And what the answer
shares with your own table does not come back.

**What everything else costs belongs to the engine you pointed it at.** god hands
DuckDB or Spark a query and steps out of the way. So a benchmark of "god against
polars" is mostly DuckDB against polars, and the book's page on speed keeps the two
apart. It has a dated record of fifteen everyday tasks on a million rows, beside dplyr,
data.table, pandas and polars, and every answer was compared before a time was read.

**A change to how a query is written, or to how a table is handed over, is timed before
and after**, in every language, on a table of a million rows and on one of a hundred.
A gain that changes an answer is not a gain. The order of the rows is part of the answer.

Speed is not the reason to choose god, and it should not be a reason to leave it. The
goal is that you can still write a sentence a year after the last one.

## The shape of the thing

```
              ONE TEXT
                 │
            ONE PARSER  →  ONE PLAN  →  ONE CHECKER
                                             │
                                  ┌──────────┴──────────┐
                               EXECUTE                PRINT
                               an engine              dplyr · pandas · SQL
```

| Path | Owns | |
|---|---|---|
| `god-core/src/parse.rs` | Text to a plan | ✅ |
| `god-core/src/parse/lists.rs` | A list of columns as another library writes it, and the line that says it in the grammar's words | ✅ |
| `god-core/src/parse/chosen.rs` | A `where` that stands in another place, or a list of columns where one value goes, and the reader's own step put right | ✅ |
| `god-core/src/plan.rs` | What a pipeline means, and where each piece was written | ✅ |
| `god-core/src/check.rs` | Validation and diagnostics. The largest file | ✅ |
| `god-core/src/vocabulary.rs` | Every word, in one place. Tests enumerate it | ✅ |
| `god-core/src/backend/` | A plan to text. One module per target | ✅ |
| `god-core/src/spelling.rs` | A plan spelled as R, Python and Julia write it. Not a backend: nothing runs it | ✅ |
| `god-core/src/carried.rs` | Which columns of an answer are a table's own, untouched, so a binding can give a category its order back | ✅ |
| `god-core/src/places.rs` | An answer said as places in the reader's own table, so that only what a sentence made has to come back | ✅ |
| `god-core/src/keys.rs` | Which columns of a table a query only groups, sorts or joins by, so a binding can hand over numbers for them | ✅ |
| `god-core/src/clock.rs` | Where a pipeline reads the clock of a time that its table keeps in a time zone, for the note that says so | ✅ |
| `god-core/src/groups.rs` | Where a pipeline passes over the groups that dplyr's `group_by()` put on its table, for the note that says so | ✅ |
| `god-core/src/respell.rs` | A refusal's examples, in the language the sentence was written in | ✅ |
| `god-core/src/habits.rs` | What another library writes for the same thing, and the line of the grammar that answers it | ✅ |
| `god-core/src/theirs.rs` | A step that begins with another library's verb, tried with the grammar's, so that one refusal has the whole step put right | ✅ |
| `god-cli/src/lib.rs` | Text and options in, backend text out. Both of the next two are made of it | ✅ |
| `god-cli/src/main.rs` | The engine as a program: text on stdin, backend text on stdout | ✅ |
| `god-cli/src/call.rs` | The engine as a library, `libgod_engine`, for a binding to call in its own process | ✅ |
| `r-pkg/god/R/` · `py-pkg/god/god/` | Carrying text in and a table back | ✅ |
| `jl-pkg/GrammarOfData/src/` | The same for Julia | ✅ |
| `book/` | The manual, where every example executes | ✅ |
| `.github/release` | The mechanical part of a release, one public act at a time. Run it alone and it lists them | ✅ |

Inside the R package, which is the one with files a reader has to tell apart:

| File | Owns |
|---|---|
| `R/verbs.R` | The sixteen verbs. Each builds a sentence and decides nothing |
| `R/translate.R` | R's expressions into the grammar's |
| `R/run.R` | The text form, finding the engine, and running the query |
| `R/rows.R` | A long table on its way to DuckDB and back: what is handed over, and an answer put together from the reader's own rows |
| `src/god.c` | The parts of that work that go over every row, and the call to the engine as a library |
| `R/connection.R` | The connection to a database, and a table it holds |
| `R/tables.R` | `god_table`: the book's tables and your own CSV files |
| `R/theirs.R` | The verbs of dplyr, tidyr, data.table and R itself for a pipeline that is given to one: what the same step is in god. `theirs.py` does this for pandas and polars, and `theirs.jl` for DataFrames.jl |
| `R/zzz.R` | How a pipeline prints inside a rendered document |
| `NAMESPACE` | Hand maintained, not roxygen generated |
| `man/` | roxygen's output. Regenerate it; see below |
| `configure` | Finds, downloads or builds the engine for `inst/bin/`, and refuses rather than installing a package that cannot run |
| `tools/engine.R` | The download of the engine at the install, and the check that it is the right file |

**What does not go in either binding: any decision at all.** Validation,
defaults, coercion and every error message live in the grammar. A binding finds
a table in your scope, hands over some text, runs the query it gets back, and
returns a frame. That is the whole job.

**That table used to live in `r-pkg/god/README.md`, and it was the wrong
place.** R-universe renders a package's README as its front page, so what a
stranger deciding whether to install god actually read was a note to
contributors about which file owns what — titled after a directory,
`r-pkg/god`, and never saying what god is.

**The four front pages are one text now, in `.github/front-pages.py`.** GitHub's
page, `README.md`, has all three languages. R-universe, PyPI and the Julia
package each show the same page with one language's code and one way to install.
It is short on purpose: it says what god is good at, and the book has the rest. So
edit the script and not a README, and run it. The links are whole addresses,
because a relative one breaks on a registry. The Python suite fails when a page is
not what the script makes, each suite runs the examples of its own page, and the
two registries' descriptions begin with the page's first sentences.

```bash
python3 .github/front-pages.py
```

**`god-core` has no runtime dependencies, and keeping it that way is a rule.**
Turning text into a plan and a plan into text needs no library. Only the test
suite links an engine, because tests must read rows rather than inspect queries.
If a change wants a dependency, that is a design conversation, not a commit.

## The three rules most likely to be broken by accident

**1. No decision in a host.** Validation, defaults, coercion and every
diagnostic live in `god-core`. A host carries text in and a table back, and
decides nothing. There is one parser and one checker, so there is nothing for two
implementations to disagree about — which is a property to protect rather than
one to assume.

**2. One door.** The core exposes `compile(text, schema, backend)`. Nothing
reaches past it. Two paths drift, and the drift is invisible until someone
compares results on an edge case a year later.

**3. The gate runs before anything else.** Every refusal lives in `check.rs`,
upstream of every backend, and walks the whole plan before a query exists. A
check that runs after the point of no return can only warn, and a warning
followed by a wrong answer is worse than no check.

## A word is not added until every backend can write it

A function that the grammar has and a backend cannot spell is a hole, and the
test that catches it runs each function through each backend for real rather than
comparing two lists.

**Done** means all of:

- the word, in `vocabulary.rs`,
- the parser and the checker,
- a spelling in **every** backend,
- a test that reads the rows, not the query,
- a refusal test, if the word can be misused,
- the book, with a live example.

### Guards are broken on purpose

**A guard whose failure has never been observed is one nobody should trust.**
Before relying on a new check, break the thing it guards, watch it fail, put it
back, and say in the commit that you did.

This is not ceremony. Four guards were broken this way on the day the grammar was
written and one of them did not fire: the round-trip test compared a printed
pipeline against itself printed twice, so a printer that dropped a clause on
every pass dropped it on both and the strings agreed perfectly. It now compares
plans. The useful question is never *did it pass* — it is **could this have
failed?**

## Adding a verb or an expression

Answer three questions in writing before writing code:

1. **Does it derive?** Can the vocabulary already say this with another verb plus
   an argument? If yes, it is a shorthand, and a shorthand needs a stated reason
   rather than a preference.
2. **Is it closed?** A verb takes a table and returns a table. An expression
   takes columns and returns a column. Anything that is neither is not either,
   and it probably belongs to the host language.
3. **Does the name hold up?** Everyday American English, two words maximum joined
   by `_`, no acronyms. If it changes the table's shape, the direction has to be
   in the name. This is why reshaping is `lengthen` and `widen`: the direction
   is the word, where nobody could remember which of `melt` and `cast` made
   data taller.

### R's help page is generated, and nothing in a source checkout needs it

**`r-pkg/god/man/` is roxygen2's output, so writing the comment is not writing
the page.** `NAMESPACE` is hand-maintained here, which means adding a verb takes
an edit there and a *regeneration* of `man/`, and the second step is the one
that gets skipped:

```bash
Rscript -e 'roxygen2::roxygenise("r-pkg/god", roclets = "rd")'
```

`roclets = "rd"` is not optional. Without it roxygen2 also wants to write
`NAMESPACE`, which this package keeps by hand and which says so at the top.

**Nothing in a source tree can miss the omission**, which is why it happened
three times before anything caught it. `pkgload::load_all` needs no `.Rd` at
all, so the suites, the book and every parity harness run green over a verb
`?name` cannot find on an installed copy. The R suite now checks every exported
name against `man/`, in both directions.

## Diagnostics

Three kinds, and the difference matters to a caller:

| Kind | Means | Behavior |
|---|---|---|
| **Illegal** | The sentence cannot mean anything | Fatal. Nothing runs |
| **Unsupported** | Legal, and not built yet | Fatal, and says so |
| **Assumption** | god chose something you did not say | Warning naming the choice |

**Never accept an argument and silently drop it.** This is the single most common
way a data tool loses a person's trust: the pipeline ran, the number came out,
and one clause did nothing.

**A message says what to do**, not only what went wrong. Not
`unknown column 'reveune'` but `unknown column 'reveune'. Did you mean
'revenue'? The table has: revenue, cost, region, product.`

## The book

`book/` is the manual, written in Quarto, and **every table in it is live**,
computed by the engine as the page builds. Nothing is pasted; if a page shows a
result, the engine produced it. Refusals are live too, in every language, so an
error message is something you have already read before one finds you.

```bash
cd book && quarto preview
```

It opens with one pipeline read aloud, then teaches one small idea at a time, in
the order somebody asks about a new table. Then come text, numbers and dates, a
second table, reshaping, and a cookbook organized by the question you are asking
rather than by the verb that answers it.

Anything that changes what a pipeline returns goes in `book/` as a **live**
chunk. A fenced block that does not execute shows syntax without proving it
works, and it is how a manual ends up documenting verbs the engine does not have.

Write the chapter while the feature is still fresh. It is the cheapest time, and
it is the point where the prose and the results check each other: the chunk
proves the code, and writing the explanation is what finds the case nobody
considered. A chapter written months later is written by someone who no longer
remembers why.

Then check what the change made *wrong*. A new verb quietly invalidates the
chapter that lists the vocabulary, the chapter that counts it, and the refusals
table. The damage lands in the siblings' chapters, not in the new verb's own
section.

Some things cannot be live chunks: the text form has no chunk engine yet, and a
shell transcript is not code the page can run. Those are checked instead by
`book/check_grammar.R`, which hands every pipeline the book shows to the engine
and every command line to `--help`. It is what the preface needed and did not
have; it had been showing `is 'West'`, which the grammar refuses, and a
`god show` subcommand that never existed.

## Building

This needs a Rust toolchain, and the language you want to drive the engine from.

```bash
cargo build --release                     # explicitly; never inferred from a test
cargo test --release                      # the suite. It links a real engine

Rscript r-pkg/god/tests/test_basic.R      # the R package, and it runs the book guards
python3 py-pkg/god/tests/test_basic.py    # the Python package, and it runs the harnesses below

python3 parity/check.py                   # R and Python against each other
python3 parity/vocabulary.py              # both bindings against the engine's own word list,
                                          # and every verb's arguments in one against the other
python3 parity/julia.py                   # Julia against Python: the query, the table, and the
                                          # sentence each verb builds. `--words` is the
                                          # vocabulary and the book's tables, which the
                                          # Python suite runs
julia --project=jl-pkg/GrammarOfData jl-pkg/GrammarOfData/test/runtests.jl   # the Julia package
python3 parity/same.py                    # every word in every place, spelled in R, in Python
                                          # and in Julia: one text, but for the column and
                                          # what a language forces. Two seconds
python3 parity/spark.py                   # the corpus on DuckDB and Spark, tables compared
python3 parity/warehouse.py               # the corpus on DuckDB and a SQL warehouse, tables compared
Rscript parity/warehouse.R                # the same from R, through `brickster`
julia parity/warehouse.jl                 # the same from Julia, through ODBC and Databricks' driver,
                                          # in a project that holds ODBC and GrammarOfData
python3 parity/attached.py                # the corpus on a PostgreSQL attached to DuckDB, from R,
                                          # Python and Julia, on a server it starts and removes.
                                          # About a minute; `--part 1/10` runs a tenth, which
                                          # the Python suite does. `--mysql` starts a MySQL,
                                          # where `mysqld` and `mysql` are on the path.
                                          # `--sql-server` asks a SQL Server, which
                                          # `GOD_SQL_SERVER` reaches, and `--sqlite` asks
                                          # SQLite files, which need nothing installed
python3 parity/tables.py                  # the corpus on polars tables, Arrow tables, pandas
                                          # tables with Arrow's columns, data.tables, tibbles
                                          # and R's Arrow tables, each
                                          # answer held to the plain table's. About a
                                          # minute; the Python suite runs a tenth
python3 parity/wide.py                    # the corpus over tables whose whole numbers are in
                                          # 8, 16 or 32 bits, each answer held to the same
                                          # numbers in 64, from R and Python. About a
                                          # minute. `--grid` is every function in every
                                          # seat, and `--spark` is Spark, where a number
                                          # that does not fit comes back wrong: run both
                                          # after a change to how arithmetic is written
python3 parity/printed.py                 # the printed code executed, tables compared,
                                          # in order wherever the query settles it
python3 parity/spelled.py                 # every sentence spelled in R, in Python and in
                                          # Julia, run through each binding, and the sentence
                                          # it builds compared with the one it came from
python3 parity/steady.py                  # the corpus again and again at a size DuckDB
                                          # reads in parallel, every answer compared to
                                          # the first. About five minutes, so it is not
                                          # in either suite: run it after a change to
                                          # how the grammar tracks or keeps an order.
                                          # `--part 1/3` runs a third of it, so three
                                          # can run side by side
python3 parity/ordered.py                 # the corpus on 400 rows and on two of DuckDB's
                                          # row groups, the query's row order compared
                                          # to printed polars'. About a minute, and in
                                          # neither suite: run it after a change to how
                                          # the grammar keeps an order, or adding a verb
python3 parity/shuffled.py                # every sentence the book runs, and the corpus,
                                          # on tables stored reversed and shuffled, every
                                          # answer compared to the first. About a minute;
                                          # run it after changing a book example or the
                                          # book's tables
python3 parity/grid.py                    # every function in every place it can stand,
                                          # built rather than written, through every
                                          # printer. About a minute, and ten more with
                                          # `--spark`: run it after changing how a word
                                          # is printed, or adding one

Rscript book/check_grammar.R              # every pipeline and transcript the book shows, run
Rscript book/check_prose.R                # the book's voice, the half a machine can hold
Rscript book/check_vocabulary.R           # every word demonstrated by a chunk, and named above
Rscript book/check_counts.R               # every prose count of a thing the engine can count
Rscript book/check_refusals.R             # every refusal chunk actually refuses, in R and in Julia
python3 book/check_refusals.py            # the same promise, kept by the Python half
Rscript book/check_tabs.R                 # every tabset holds R, Python and Julia
python3 book/check_same.py                # and its tabs are one sentence, but for the
                                          # column and what a language forces
Rscript book/check_agreement.R            # and every tab of an example answers with
                                          # one table, in one order, the `run` tab from
                                          # every language (needs book/.venv and Julia)
Rscript book/check_template.R             # the verb-chapter shape, every page ends on prose,
                                          # and no code is wider than the page
Rscript book/check_links.R                # every link into the book says what it leads to
Rscript book/check_promises.R             # the five rules the book states
Rscript book/check_peeks.R                # every page shows a table before an example reads it
Rscript book/check_render.R               # the rendered book, for the defects only output has
python3 book/readability.py               # a report, not a gate

cd book && quarto render --to html         # the site
cd book && quarto render                   # the site and the book as one PDF, in book/_book
```

The PDF needs LaTeX, which `quarto install tinytex` brings, and `rsvg-convert` for the
drawings (`brew install librsvg` on a Mac). It runs every example a second time. The published
site is built with `--to html`, so neither is needed to change a page.

The book's examples run in R, in Python and in Julia. R reaches Python through
reticulate, and no Jupyter kernel is involved, so neither `jupyter` nor
`QUARTO_PYTHON` is needed. One venv, once:

```bash
python3 -m venv book/.venv
book/.venv/bin/pip install pandas duckdb pyarrow polars gog jinja2
```

A Julia example runs in a Julia of its own, one for each page, which
`book/julia.R` starts. It needs `julia` on the path, and the packages that
`book/julia/Project.toml` lists, once:

```bash
julia --project=book/julia -e 'using Pkg; Pkg.instantiate()'
```

An example with `INSTALL` in it asks DuckDB for the part that reads one kind of
database. Julia is started with DuckDB's own library for such a page, because the
one that DuckDB's package brings to Julia, at 2.0.1, cannot download those parts.
`parity/own_duckdb.py` keeps that library in `target/`.

The venv is gitignored and never shipped. The first three are what the Python package
requires. `polars` is for the pages that show a polars table; `gog` is for the
closing chapter, which draws its plots; `jinja2` is what pandas' `.style` needs
in two chunks, and without it the render dies at chapter 1.

All of these run from the repository root, and none of them needs the engine's
location given to it: every package finds `target/release/god-cli` by walking
up, so `cargo build --release` really is the only setup step. `GOD_CLI`
outranks every other way the engine is found, in every language.

The packages find the engine on their own, in the same order: the `GOD_CLI`
environment variable if set, the source tree's own `target/release/god-cli`, a
copy bundled inside an installed package, the working directory's tree, and
finally the `PATH`. So after a source build nothing needs configuring, and on
Windows, where the file is `god-cli.exe`, they know that without being told.

`parity/check.py` is the one that matters. It reads one corpus written three
ways — as text, as R, as Python — and checks four things for each sentence:
R and Python produce the same query, they produce the same table, and
each native spelling builds the very sentence the text form parses.
`parity/julia.py` asks the same corpus of Julia, and holds its answers to Python's. A binding
that has drifted shows up as a disagreement rather than as a small debt.

**The corpus runs on two fixtures**: the plain tables in `parity/`, and the same
tables in `parity/holes/` with a hole in every column and a missing key in
both partner tables. A missing value is where the hosts, the engines and the
printing libraries part ways most, and the plain tables have none, so every
harness above that reads a fixture reads both. A sentence the query refuses on
the holed tables, a `widen` with a missing name, is reported and not compared.
`parity/printed.py` runs printed pandas once more on each, with every column of
one of pandas' nullable kinds, because `god_table` and `collect` hand those back
and `read_csv` does not.

**And a corpus holds the sentences somebody thought of.** `row_number()` with a
`by` was printed wrong for four months because no sentence had both.
`parity/grid.py` builds its sentences instead: each function in an `add`, a
`keep`, a `when`, a `look_up`, a `fill_missing` and a `widen`, with a `by` and
without, inside every aggregate and round one, on either side of an operator,
and in a column a later step reads. A new function goes in the tables at the top
of that file, and the Python suite fails until it does. The differences it
knows of are listed there, each with its reason.

**Seven rows never test an order.** They sit in one of DuckDB's row groups and
reach every aggregate in the order they were written, so a query leaning on an
order nobody set answers rightly on the fixture and wrongly on a real table.
`parity/steady.py` repeats `sales` past two row groups and runs each sentence
on one thread and then on several; an answer that moves is a sentence the
grammar accepted without the order it needed. A sentence that moves on a tie
in the data is listed in the file with its reason.

**Nor can a query say that it lost its order.** `printed.py` compares row order
where the query settles it, and asks the query, so one that loses a `sort` looks
like one that never had it. `parity/ordered.py` asks printed polars, which keeps rows
where they are: a column that comes back in one sequence however the tables are
shuffled is one the sentence orders, and the query has to match it.

**Nor does a table stored in one order.** Every check reads each table in the
order its file holds, so a sentence whose answer depends on which of two tied
rows the file holds first passes them all. `parity/shuffled.py` runs every
`run(...)` in the book, and the corpus, on the same tables stored reversed and
shuffled, and compares the values. A `take` with no `sort`, `summarize` or
`lengthen` before it is a peek and allowed to move; a tie the book shows on
purpose is listed in the file with the rows that tie, and an entry nothing
needs any more fails the check. Each sentence it cannot run is named with why.

**The R package downloads its engine where R installs it from source.** That is so on
Linux, and with an R that is older than the ones R-universe builds for. The files are the ones that Julia's package
downloads, and `Artifacts.toml` names them, with the SHA-256 of each and one of the
sources they were built from. `.prepare` puts the list into the package only where those
sources are its own, so a change to the engine is never hidden by an older download. Then,
and where the download does not work, the package builds its engine with Rust.
`r-install.yml` installs it on GitHub as a reader does, on R 4.2 and later.

**The engine builds with Rust 1.75**, which `Cargo.toml` names. Where the R package builds
it, the Rust is the one that the machine has, and Ubuntu 22.04 and 24.04 install that
version. So newer parts of Rust's own library are out of reach: write `map_or(true, …)`
for `Option::is_none_or`, and a `match` for `Option::inspect`. A job on GitHub builds with
that version. To do it here, run `rustup toolchain install 1.75 --profile minimal` once,
and then `cargo +1.75 build --release --locked`, with `CARGO_TARGET_DIR` set to another
folder so that your own build stays.

`cargo test` passing does not mean `target/release/god-cli` was rebuilt. They are
separate artifacts. Run `cargo build --release` explicitly, and re-render the
**whole** book after a change to the grammar: every table in it is computed by
that binary, so one change invalidates every page at once, while Quarto tracks
`.qmd` dependencies and will happily leave the others stale.

**Nor is the library beside it.** `cargo build --release` makes the engine twice, as
`god-cli` and as `libgod_engine`, and a package calls the library where it is no more
than a minute older than the program. `cargo test` makes the program again and not the
library. From then on the packages start the program, which answers the same and a few
milliseconds later. So build once more after a test, and before measuring anything.

R's package holds C, in `r-pkg/god/src/`. `pkgload::load_all` compiles it when it has
changed, and without optimizing it. To measure a time, compile it first with
`pkgbuild::compile_dll("r-pkg/god", debug = FALSE)`.

`quarto render` exits 0 even with broken links, and it emits `WARN:` rather than
`warning:`. Grep the output for `-inE "warn|error|unable|cannot|fail|not found"`.
A clean exit code proves nothing.

## Commits

- Say what changed and why, not which files.
- Stage explicit paths. Never `git add -A` or `git add .`, and never `git stash`.
  A sweep is how half-finished work gets committed by someone who never saw it.
- Run `git diff <file>` before staging it. One file can hold two people's work.
- No `Co-Authored-By:` trailer.
- Line endings are LF, enforced by `.gitattributes`.

## License

By contributing you agree that your contribution is licensed under Apache 2.0,
the license this project ships under. Each binding keeps its own copy of
[LICENSE](LICENSE) and [NOTICE](NOTICE), because a wheel and an R package are each
built from a directory below this one. The book's prose is **CC BY-NC-SA 4.0**, see
[book/LICENSE.md](book/LICENSE.md).
