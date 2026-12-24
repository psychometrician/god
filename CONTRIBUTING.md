# Contributing to god

The grammar parses, checks and compiles; the command line, both launchers, the
live manual and the parity harness all exist and run. This document is how the
pieces fit together, and the commands below are the proof to run.

---

## The one rule every spelling follows

**The goal of god is one grammar of data that a person can use in both R and
Python without much change.** So the only difference between the two languages is
how a column is written, `revenue` in R and `col.revenue` in Python, apart from
what the languages themselves force: the pipe, `!` and `~`, `TRUE` and `True`,
`c(a, b)` and `[a, b]`, and the parentheses Python needs around a comparison
beside `&`.

Before adding a word, write its R line and its Python line one above the other.
If they differ in anything else, change the spelling and not the rule. A word a
person brings from another package may be *read*, the way R reads `%in%` as
`is_in` and `is.na` as `is_missing`. It is not taught, and no message shows it.

Three checks hold this. `parity/same.py` puts every word in every place it can
stand, spells each sentence in R and in Python, and fails on any other
difference. `parity/vocabulary.py` compares the arguments: their names, which
ones may go in without a name, and what each is when left out.
`book/check_same.py` compares every R tab in the book with its Python tab.

---

## The `§N` citations

Comments in this repository cite section numbers, like `§7` or `§14`. They point
into the project's design document, which records each decision with the reason
it was made. **The comment always carries its meaning by itself** — the citation
is provenance, not a link you need to follow, and no comment depends on your
being able to read the section it names.

If you want the reasoning behind a decision and the comment does not give enough
of it, that is a defect in the comment. Open an issue and it gets rewritten.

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
| `god-core/src/plan.rs` | What a pipeline means, and where each piece was written | ✅ |
| `god-core/src/check.rs` | Validation and diagnostics. The largest file | ✅ |
| `god-core/src/vocabulary.rs` | Every word, in one place. Tests enumerate it | ✅ |
| `god-core/src/backend/` | A plan to text. One module per target | ✅ |
| `god-core/src/spelling.rs` | A plan spelled as R and as Python write it. Not a backend: nothing runs it | ✅ |
| `god-core/src/respell.rs` | A refusal's examples, in the language the sentence was written in | ✅ |
| `god-cli/src/main.rs` | Text on stdin, backend text on stdout | ✅ |
| `r-pkg/god/R/` · `py-pkg/god/god/` | Carrying text in and a table back | ✅ |
| `book/` | The manual, where every example executes | ✅ |

Inside the R package, which is the one with files a reader has to tell apart:

| File | Owns |
|---|---|
| `R/verbs.R` | The sixteen verbs. Each builds a sentence and decides nothing |
| `R/translate.R` | R's expressions into the grammar's |
| `R/run.R` | The text form, finding the engine, and running the query |
| `R/connection.R` | The connection to a database, and a table it holds |
| `R/tables.R` | `god_table`: the book's tables and your own CSV files |
| `R/zzz.R` | How a pipeline prints inside a rendered document |
| `NAMESPACE` | Hand maintained, not roxygen generated |
| `man/` | roxygen's output. Regenerate it; see below |
| `configure` | Builds or bundles the engine into `inst/bin/`, and refuses rather than installing a package that cannot run |

**What does not go in either binding: any decision at all.** Validation,
defaults, coercion and every error message live in the grammar. A binding finds
a table in your scope, hands over some text, runs the query it gets back, and
returns a frame. That is the whole job.

**That table used to live in `r-pkg/god/README.md`, and it was the wrong
place.** R-universe renders a package's README as its front page, so what a
stranger deciding whether to install god actually read was a note to
contributors about which file owns what — titled after a directory,
`r-pkg/god`, and never saying what god is. Both package READMEs are written for
a user now and follow one shape.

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

```bash
cargo build --release                     # explicitly; never inferred from a test
cargo test --release                      # the suite. It links a real engine

Rscript r-pkg/god/tests/test_basic.R      # the R package, and it runs the book guards
python3 py-pkg/god/tests/test_basic.py    # the Python package, and it runs the harnesses below

python3 parity/check.py                   # the two languages against each other
python3 parity/vocabulary.py              # both bindings against the engine's own word list,
                                          # and every verb's arguments in one against the other
python3 parity/same.py                    # every word in every place, spelled in R and in
                                          # Python: one text, but for the column and what a
                                          # language forces. Two seconds
python3 parity/spark.py                   # the corpus on DuckDB and Spark, tables compared
python3 parity/warehouse.py               # the corpus on DuckDB and a SQL warehouse, tables compared
Rscript parity/warehouse.R                # the same from R, through `brickster`
python3 parity/attached.py                # the corpus on a PostgreSQL attached to DuckDB, from
                                          # both languages, on a server it starts and removes.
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
                                          # numbers in 64, from both languages. About a
                                          # minute. `--grid` is every function in every
                                          # seat, and `--spark` is Spark, where a number
                                          # that does not fit comes back wrong: run both
                                          # after a change to how arithmetic is written
python3 parity/printed.py                 # the printed code executed, tables compared,
                                          # in order wherever the query settles it
python3 parity/spelled.py                 # every sentence spelled in R and in Python, run
                                          # through each binding, and the sentence it
                                          # builds compared with the one it came from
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
Rscript book/check_vocabulary.R           # every word demonstrated by a chunk, and named in the README
Rscript book/check_counts.R               # every prose count of a thing the engine can count
Rscript book/check_refusals.R             # every refusal chunk actually refuses (the R half)
python3 book/check_refusals.py            # the same promise, kept by the Python half
Rscript book/check_tabs.R                 # every tabset holds both languages
python3 book/check_same.py                # and its R and Python tabs are one sentence,
                                          # but for the column and what a language forces
Rscript book/check_agreement.R            # and every tab of an example answers with
                                          # one table, in one order, the `run` tab from
                                          # both languages (needs book/.venv)
Rscript book/check_template.R             # the verb-chapter shape, and every page ends on prose
Rscript book/check_links.R                # every link into the book says what it leads to
Rscript book/check_promises.R             # the five rules the book states
Rscript book/check_render.R               # the rendered book, for the defects only output has
python3 book/readability.py               # a report, not a gate

cd book && quarto render --to html
```

The book has chapters in both languages, reached through reticulate — no
Jupyter kernel is involved, so neither `jupyter` nor `QUARTO_PYTHON` is needed.
One venv, once:

```bash
python3 -m venv book/.venv
book/.venv/bin/pip install pandas duckdb gog jinja2
```

It is gitignored and never shipped. `gog` is for the closing chapter, which
draws its plots; `jinja2` is what pandas' `.style` needs in two chunks, and
without it the render dies at chapter 1.

All of these run from the repository root, and none of them needs the engine's
location given to it: both packages find `target/release/god-cli` by walking
up, so `cargo build --release` really is the only setup step. `GOD_CLI`
outranks every other way the engine is found, in both languages.

`parity/check.py` is the one that matters. It reads one corpus written three
ways — as text, as R, as Python — and checks four things for each sentence:
the two languages produce the same query, they produce the same table, and
each native spelling builds the very sentence the text form parses. A binding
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

`cargo test` passing does not mean `target/release/god-cli` was rebuilt. They are
separate artifacts. Run `cargo build --release` explicitly, and re-render the
**whole** book after a change to the grammar: every table in it is computed by
that binary, so one change invalidates every page at once, while Quarto tracks
`.qmd` dependencies and will happily leave the others stale.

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
the license this project ships under.
