# Changelog

Every change to god, whether or not someone using it would notice: the engine,
both packages, the book, and the checks that hold them to each other. The
release notes, the changes a reader would notice, are in `r-pkg/god/NEWS.md`.

## Unreleased

### The book says which version it describes

- **The version stands beside the title**, in the sidebar of every page and on the front page. It is read from the R package's `DESCRIPTION`, so a release moves
  it. A render that finds no version stops. The browser's tab and a search engine's result keep the title alone.
- "Installing it", in the preface, says the version too, and how to see your own in each language.

### A release is one script, and Windows has its own file

- **`.github/release` does the mechanical part of a release**: it moves the version in its five places, runs the suites, pushes one tag, makes the engines for Julia,
  sends R to r-universe and registers Julia's package. Each public act is a call of its own.
- **The R package for Windows is built and kept for every tested commit**, so it can be installed by hand before a release. A check installs that same file and uses
  it: text outside ASCII, a sentence of 14,000 characters, dates and times, and a mistyped column.
- **On Windows the engine needs no other library.** It asked for `VCRUNTIME140.dll`, which comes with Microsoft's Visual C++ and not with Windows, R or Julia, so on
  a computer without it god could not start. It is linked into the engine for all three languages, and a check reads what each file asks for.
- **In R without the tidyverse a message has DuckDB's words and not its labels.** Where rlang is not installed, DuckDB puts `rapi_execute:` in front of a message and
  `(error_type: ...)` behind it, and god showed both.
- **A build that the system stopped is tried again with no optimizations too**, and not only with one job at a time. It holds about 180 MB less, so god can be built on a
  machine with 1 GB of memory.
- The README says how to get DuckDB ready-built on Linux, where R builds packages from their source.
- **The front pages on GitHub, R-universe and PyPI and of the Julia package are new and short.** They are one text, which `.github/front-pages.py` writes: one example with its
  answer, the book, what god is good at, and how to install it. GitHub's page has all three languages, and each registry's page has its own.
- `CONTRIBUTING.md` shows the picture of the machine that the book shows, with Julia in it. It had an older copy of its own.
- **The picture of a sentence's path shows `run` in each language.** It stood beside R, Python and Julia as if it were a fourth one.
- **The `run` tabs of the book work in Julia as printed**, wherever the sentence has no text inside: they are in double quotes, and Julia reads no single ones. Where Python
  or Julia needs other quotes, a small line under the code says which.
- GitHub's tests run the Rust suite beside the other suites, and a suite that fails stops none of the others.
- The tests of Julia's package run on Julia 1.10 too, the oldest one it takes.
- The R package's tests run where only the package is installed: `purrr` and `tidyr` are declared, and what a shell script stands in for is left out on Windows.
- The wheels for macOS are built on macOS 15. GitHub has retired the image of macOS 14.

### Julia's package brings its engine

- **`Pkg.add` downloads the engine with the package.** A copy outside a source tree had none, and could answer nothing. `Artifacts.toml` names one archive for each
  kind of computer, and each holds the program and the library that the Python wheels carry. Linux needs glibc 2.28 or later, as for the wheels.
- Where there is no engine for a computer, the message says which computer that is, and how to build one.
- `.github/workflows/julia-artifacts.yml` makes the archives and a release that holds them, and `.github/make-julia-artifacts.jl` writes the file that names them. TagBot tags each version that the registry takes.
- The package has a README, its license and a notice in its own folder, and its tests can be started with `Pkg.test`.
- **The front page is for R, Python and Julia.** It says how to install each, and how they differ.

### The next version is 0.3.0

- **The version is 0.3.0**, in the engine, the three packages and `Cargo.lock`. A sentence that worked in 0.2.3 may need one word changed, which is more than
  a patch number says. 0.2.4 was never released.
- `news(package = "god")` has a section for 0.3.0. It begins with the spellings that changed.

### What a line answers over a gap, and behind a group

- **A question of a whole group answers for a missing value as the reader's own library does.** To dplyr a gap leaves `any` and `all` open, to pandas
  it is a no, and polars passes over it, as R does with `na.rm = TRUE`. The line for `!any(fee > 60)`, `all(kind != "cat")` or `anyNA(fee)` counts the
  rows that make it so, with `first_present(..., FALSE)` where a gap has to answer, and says why. A `!` or a `~` in front of the question is in the line.
- **`all(c("dog", "cat") %in% kind)` and pandas' `{"dog", "cat"} <= set(g.kind)` are told**, as one count for each value. So are Python's own
  `any(g.fee > 40)`, `g.fee.gt(40).any()` and `g.kind.str.startswith("c").any()`.
- **In R the groups stay for every step behind a `group_by()`.** `group_by(vet) |> mutate(n = n()) |> summarise(last = max(id))` was told the `mutate`
  alone, and the next line made one row of the whole table. The line has all the steps, each with its `by`, and `summarise()` takes the last group away as
  dplyr's does.
- **`row_number()` behind a `group_by()` keeps its `by`** where an `ungroup()` or another step stands behind it.
- **In R a column that a step has made wins over a name of the session.** With `count <- 5`, `mutate(share = count / sum(count))` was told to let R answer
  `sum(count)` first.
- **pandas' `groupby("vet").first()`, `.last()`, `.max()`, `.min()` and `.nunique()` have every column**, and `.agg(["min", "max"])` both answers of each.
  The texts and the dates were left out.
- **pandas' `count` is told as the rows that have a value**, in `.agg(["sum", "count"])` and in `pivot_table(aggfunc="count")` too, and
  `nunique(dropna=False)` counts the missing value as one more.
- **pandas' groups by a column that a step made or a join brought are told `drop_missing` first**, where the column can be empty.
- **`assign(big=v.fee > 40)` and `groupby(~(v.fee > 40))` answer for a gap as pandas does.** The line had a missing value there, or a group more.
- **What stands round a length of time stays in the step**: `filter(!(back - taken > hours(2)))` was told that the step then has `hours > 2`, which is the
  opposite. `round(as.numeric(difftime(back, taken, units = "hours")), 1)` is told hours and not days. In Python a row with no end answers as pandas
  answers it, behind a `~` and a `!=` too.
- **A `rank` over a column with gaps is told one line.** The second one, with `take`, kept the rows that have nothing to rank.
- **polars' `~(pl.col("kind") == "cat").any().over("vet")` has a line.** With a `~` in front of it, the message listed every function.
- **A message about a number with a unit names the unit**: "Take the "EUR" out", and not "what stands beside the number".
- **A sentence on a table of very many columns is written in the time that the columns take.** With 20,000 columns R and Python waited 1.6 seconds for the
  query of a `keep`, because four searches went through all the columns once for each of them. It takes 0.04 seconds.
- **In R the line that reads a month's name says that a text written another way becomes `NA`.**

### Every page of the book shows its tables first

- **An example no longer has its sentence again in italics under the tabs.** There were 205 such lines, and the `run` tab holds the same sentence. "Your
  first sentence" says what the `run` tab is for, and `book/check_promises.R` asks for that tab in the first example of a chapter and not for the line.
- **A page shows the first five rows of a table above the first example that reads it**, with the number of rows it has. Each page shows its own, so a
  reader who opens the book in the middle sees the rows too. `book/check_peeks.R` fails on a page that does not.
- **A table of an answer is as wide as what it holds.** One of two columns was stretched over the whole page, with the second column at its far side.
- "Your first sentence" shows the first rows of `sales` and not all fifteen.

### The reasons for god, at the front of the book

- **"Why god exists" comes right after the preface**, before "The six verbs". It was the 60th page, near the end of "How god works". It has no
  chapter number, so "Your first sentence" is still chapter 1.
- **Two of its sections went to pages that ask the same question.** "Why not write SQL?" opens "SQL and god, side by side", and its query now runs
  when the page is built. "Why there is an engine in the middle" is in "What it wrote", before the engine at the command line.
- **The rules of pandas and dplyr that it speaks of are shown**: the three ways to keep rows, what square brackets mean, where a grouped column goes, and
  the two ways to group. Each is asked of pandas and dplyr when the page is built.
- **A new section there, "The order of the steps"**: one question in god and in SQL, with the line on which each step is written.
- **The book says who else has seen the problem with the order of SQL.** That section quotes Google's paper on pipe syntax and shows its question in that form.
  "SQL and god, side by side" gives the argument against a pipe and answers it, and "A whole question" says how to find the columns of a long sentence's answer.
- **The pages around them lead into each other.** The preface names the next page and the way past it, "The six verbs" leaves the history of the
  operations to the page before it, and "How god works" says which reasons it closes with.

### What a line answers, in a group and in a text

- **Every `any` and `all` in a question is counted, with the reader's groups behind each.** `filter(any(sky == "fog") & any(sky == "clear"), .by =
  station)` was told the first of the two alone, and `filter(any(sky == "fog") & sum(rain) > 8)` a second `add` with no `by`. The line is one `add`
  with all of them, then a `keep`. pandas' `groupby(...).filter(lambda g: (g.sky == "fog").any() & (len(g) > 2))` is told the same, where it had no
  line. In R, `group_by(station) |> filter(any(sky == "fog"))` was told `keep(sky == "fog")`.
- **`all` over a gap is a no**, as it is where dplyr's stands in a `filter`. The line counted only the rows that answer no.
- **`keep(any(rain > 5))` with no group is told both of its readings**: the question of each row alone, and the count over all the rows.
- **`$1,200` and `12 kg` are told a line that keeps the minus**, `to_number(replace_text(cost, "$", ""))`, before `digits_of`, which leaves it out.
  The message says so: `digits_of` reads -3 as 3 and 1,5 as 15.
  A line with `to_number` also stops at a number that is written another way, where `digits_of` would read a part of it. `3k`, `2.5M`, `1,00,000`,
  `(45.00)`, a time in two or three parts, `58:13`, and a minus of another kind, `−45`, each have a line. `2.500 EUR` is told both of its readings.
- **`trim`, `to_date` and `to_datetime` take off tabs and line ends too**, as dplyr, pandas and polars do. They took off spaces alone, so a
  date from a file of Windows, with `\r` behind it, was refused. "Tidying text" says so.
- **`first(na.omit(sky))` and pandas' `groupby("station").sky.first()` are told `drop_missing(sky)` first.** They pass over a missing value, and
  `first(sky)` gives it.
- **`club.where(club != "-", "none")` keeps a missing value missing**, as pandas does. The line gave it the other value.
- **In R, `median(rain, na.rm = TRUE)` beside a `mean` or an `sd` is told the whole step in the grammar's words.** The line had the `mean` still
  in it.
- **`rowwise()` in R is told to be left out**, with the line for the step behind it, `rowwise() |> mutate(most = max(jan, feb))`. It was told to
  collect the table.
- **`obs.loc[obs.rain > 2, ["station", "rain"]]` is told `obs >> keep(col.rain > 2) >> pick(col.station, col.rain)`**, and
  `obs[obs.sky.isin(kinds.sky)]` is told `obs >> keep(is_in(col.sky, kinds.sky))`. Both were told to collect the table.
- **pandas' `groupby(obs.rain > 3)` answers no where the rain is missing.** The line had a group more, for the gap.
- **`3 Sept 2026` has a line in R and in Julia**, which read `Sep` alone. In R the line gave a missing date. A time with its zone behind it,
  `03/Dec/2026:14:30:00 +0000`, as a web server writes it, has a line in R and in Python. One date in a column of numbers is told `to_date`.
- **A script that is edited and run again in the same session of Python is told from the text that ran.** The line came from the text before.
- **`to_number`, `to_date` and `to_datetime` are fast on Spark again.** The query had a line for each way that a text may look, up to 20,000 letters for one
  word, and Spark worked through all of it for every row. Three million times took 35 seconds and take 6.5. The query has one message now, and where it stops
  at a text it is asked once more for the line. `show_as(answer, "sql")` is as short. A pipeline on Spark's own data frames gives its answer before Spark has
  run it, so there the message is the general one.
- polars' `cs.string().str.to_uppercase()` is told god's word, and ended in an `AttributeError`.
- Some messages are plainer: "If it means that there is no date, leave it missing", "Add the year", "Only `keep` can ask several columns at once".
- **The minutes and hours between two times are made before the pipeline**: `(finish - start) / pd.Timedelta(minutes=1)` was told `days_between`.
- **pandas' groups that are worked out leave out the rows with none**: `groupby(obs.day.dt.to_period("M"))` is told `drop_missing(day)` first.
- **In R the steps in front of `collect()` or `ungroup()`, or inside `print(...)`, are told**, and no count of the rows.
- **`"fog" %in% sky` in R and `"fog" in g.sky.values` in pandas are told as `any(sky == "fog")` is.** So are `g.price.isna().any()`,
  `g.shape[0] > 2` and a set of the group's values.
- **`filter(duplicated(sky), .by = station)` counts inside each station.** The line had `by = sky` and not the reader's own group.
- **A `lambda` in a step of god's is not run by a refusal**, `add(z=lambda d: save(d))`. That was so for pandas' own words alone.
- `any(sky == "fog", na.rm = TRUE)` is told its count, and no longer "write `==` instead of `=`".

### What a message shows, on a table with gaps

- **A text that is no number and no date is told by its look, and the others are not touched.** One `n/a` in a column of dates was told to say
  "day first". Now it is told `to_date(when(day != "n/a", day))`, and so are an empty cell, `-` and `2026-02-30`. A year alone, `12/2026`,
  `Q4 2026`, `2026.12.03` and the numbers that Excel keeps for days, `46359`, each have a line. `2.500.000 EUR` and `1 200` were told
  `digits_of`, which answers 2.5 and 1. They are told to take the point or the space out first.
- **A date with a month's name is read by a line made for that text**: `Thu, 3 Dec 2026`, `3rd December 2026`, `2026-Dec-03`, `03DEC2026`,
  `Dec-26`, and the same with a time, `3:04 PM` too. In R the line for most of these gave a column with nothing in it.
- **A query with `to_date` or `to_number` inside each other stays short.** The looks of a long value are not written out.
- **`where` keeps its columns.** `summarize(where(is_in(name, "txt", "qty"), average(value)))` over text was told `average(to_number(txt))`,
  one column for all of them. The line says `value` now. `add(mean = mean(c(q1, q2)))` is told a new column `mean`, and no line writes over
  `q1` and `q2`. `keep(any(is_missing(value)))` asks every column, whatever it holds.
- **Two columns added up, and one is missing.** `total(q1, q2)` is told the word that passes over the gap, as `total(c(q1, q2))` is.
- **A "not" over a gap says what becomes of the row.** `!price %in% c(5, 2)`, `~between(...)` and `!=` in a choice leave a missing value
  without an answer, where dplyr and pandas give one. The line keeps the row that they keep.
- **`(price + 1)^(1/2)` is told `power(price + 1, 0.5)`** and no longer a square. `between(wday(day), 2, 6)` is told
  `between(weekday(day), 1, 5)`, because lubridate's week begins on a Sunday. A group by the weekday says how the days are counted.
- **`pick(where(!is.numeric))`, and `rename` with a function**, `rename(toupper)` or `rename(\(n) paste0("x_", n))`, have a line. So has
  `rename(uppercase)` in Julia.
- `recode` with `.default` leaves a missing value missing, `gather(na.rm = TRUE)` leaves the gaps out, and `c(Ulm = 0.3)[shop]` is told `look_up`.
- **"Is this text a number" is asked before the pipeline**, where `to_number` stopped at the row that the question is about.
- A step in dplyr's or pandas' word that has no line of its own is told so, where it was shown `summarize(rows = row_count(), by = shop)`.
  That line stays where the groups stand alone, as in `west |> group_by(shop) |> collect()`.
- Six messages say what they said in plainer words: "`keep` looks at one row at a time", "The month is a name, which no word here reads".
- A date that stands only on the first row of its day is no longer the column to sort by.
- **`summarize(m = mean(price), n = n(), by = month(day))` is told the whole line in the grammar's words**, with `average` and `row_count`. It
  made the month a column first and left `mean` and `n` as they were.
- "Missing values" in the book has a section on a word that stands for no value.

### A pipeline asked as a table of pandas' or polars', in Python

- **`west[west.isna().any(axis=1)]` is told `west >> keep(where_any(name != "", is_missing(value)))`.** So are `notna().all(axis=1)`, some of the
  columns, and `duplicated`. It ended in a `RecursionError`.
- **`west.assign(total=west.price * west.id)` is told `west >> add(total = col.price * col.id)`**, and a value that pandas works out in groups puts
  its groups at the end of the step.
- **`west[west.price > west.groupby("shop").price.transform("mean")]` keeps its groups.** Its line held each price to the average of the whole
  table. `west.groupby(west.day.dt.month).price.sum()`, whose groups are worked out, is told its step too.
- **pandas' `groupby("shop")` is told `drop_missing(col.shop)` first where some rows have no shop.** pandas leaves them out, and here they are a
  group of their own, so the line answered with a row more. The same holds for `pivot_table` and `value_counts`. "Another table" in the book
  shows such a group.
- polars' `null_count()`, `pl.date(2026, 12, 1)` and a group with an `alias` are read. In Julia `eachindex => :n` is told `row_number()`.
- **A refusal runs no function of the reader's.** `west.assign(z=f)` and `groupby(...).agg(f)` called `f` once to read what it does.
- **polars' own words are read as choices of columns.** `select(pl.col("price").sum())` is one row, so it is told `summarize`. `pl.all()`,
  `pl.exclude("price")`, `pl.col("a", "b") * 2`, `cs.numeric()` and `pl.any_horizontal(...)` are told `where`, `all_but` and `where_any`, and
  `.over("shop")` in a filter is told two steps. What only a table of polars' has, `.height`, is asked of `pl.from_pandas(collect(west))`.
- `sales["z"] = col.price * 2` is told `sales >> add(z = col.price * 2)`. `math.exp` of a value is told that the grammar has no word for it.
- `col.price` can be copied and pickled, as it could in 0.2.3.
- **`rename(columns=str.upper)` behind a pipeline is told `west >> rename(upper(name))`**, and so is a `lambda` of the names. A value in
  `assign(most=west.groupby("shop").price.transform("max"))` keeps the name `most`, and `groupby("shop").apply(len)` counts the rows.
- pandas is given the pattern where a time stands behind a month's name, as `03Dec2026:14:30:00`. It guessed, with a warning, and could not read that one.
- The check of the corpus on an attached database no longer stands still in Julia. It frees an old question of DuckDB's only between two others.

### The first task, opening a file

- **The preface has a table of which tasks are god's, and which belong to another package.** Opening a file, connecting to a database, saving an
  answer and drawing it are for other packages. god begins after the first two, and ends with the answer. The README says so too.
- **"A file on your computer" lists the package for each kind of file**, in R, in Python and in Julia. It has two new sections, one on JSON files
  and one on files from SPSS, SAS and Stata, with their labels. It says that lost zeros have to be kept while the file is opened, and that a number
  that arrived as text can wait for the sentence.
- The appendix on the book's tables says first that a file of your own is opened with a package that you know, and that `god_table` is made for the
  tables of the book.

### dplyr beside god, in R

- **The next step in dplyr's word is told god's, with the step put right.** With both packages loaded, `sales |> keep(region == "West") |>
  mutate(profit = revenue - cost)` was answered by R: `no applicable method for 'mutate' applied to an object of class "god_pipeline"`. It says
  now that the word is `add`, and shows `add(profit = revenue - cost)`. So do the other verbs of dplyr and tidyr, data.table's `melt`, and R's
  `head`, `tail`, `subset`, `unique` and `rbind`. The last two gave what is inside the plan, and said nothing. Where god has no word, as for
  `pull` and `nest`, the message has the line that collects first.
- **`group_by()` is told together with the step behind it**, because the groups are part of a step here. `group_by(shop) |>
  summarise(spent = sum(price))` is told `summarize(spent = total(price), by = shop)`, and `group_by(shop) |> filter(n() > 1)` is told
  `add(rows = row_count(), by = shop) |> keep(rows > 1)`. The steps between the two stand in the line: `group_by(shop) |> filter(price > 8) |>
  summarise(n = n())` is told `keep(price > 8) |> summarize(n = row_count(), by = shop)`. So do groups that are worked out,
  `group_by(year = year(day))`, and a pipeline of `%>%` is told the same.
- **Another library's verb in the text form is told the whole step as well.** `filter where [price] > mean([price])` was told `keep`, then
  `average`, and then that a `keep` reads one row at a time, one message after another. One message has all three now, and ends with the steps
  that do it. Every line that it shows has been tried on the table, so a column that is not there is told at once.
- **The word alone was not always the same step.** `inner_join` is told `join` with `unmatched "none"`, because a `join` keeps every row.
  `transmute` is told `add` and then `pick`, and `relocate` is told `pick` with `all_but` for the other columns. `slice_max` keeps ties, so its
  line does too. `count [price] > 3` was told to count the rows of each `price`, and makes the column first now. In dplyr each value of a `mutate`
  reads the ones in front of it, so `mutate(price = price * 2, more = price + 1)` is told two steps. `top_n(-2, price)` is told the two
  smallest, and `slice_max(price, n = n_top)` the number that `n_top` holds.
- `ungroup`, `add_count`, `rename_with`, `fill` and `slice(1:3)` have an answer of the grammar's.
- **tidyr's `pivot_longer` and `pivot_wider` are told as whole steps.** `pivot_longer(c(q1, q2), names_to = "quarter", values_to = "sold")` is
  told `lengthen(q1, q2, name = quarter, value = sold)`. `names_sep`, `names_prefix`, `names_glue`, `values_fn` and several columns in
  `values_from` are in the line as well, and `values_drop_na` and `names_transform` are the steps that stand behind it. The same arguments
  given to god's own `lengthen` and `widen` were told one by one, and are told so too.
- `subset(price > 8, select = c(id, shop))` is told a `keep` and a `pick`. `relocate(price, .before = shop)` is told the `pick` that puts the
  column there, and `relocate(starts_with("q"))` one that keeps the other columns, which its line left out. `inner_join(vip, "customer")`
  and `left_join(vip, c("customer" = "id"))` have their keys in the line.
- `group_by(across(where(is.character)))`, `group_by(shop) |> distinct(customer)`, a second `group_by()` and `arrange(price, .by_group = TRUE)`
  have the reader's own steps in their line, where they had a count of the rows for an example.
- **A column that a text names is told how its name goes in.** `.data[[wanted]]`, `!!sym(wanted)` and `get(wanted)` ask for the column whose
  name `wanted` holds. They were told the name that it holds today, or to let R answer `get(wanted)` first. The message has R's own way
  now, in the reader's step: `eval(bquote(sales |> add(double = .(as.name(wanted)) * 2)))`. `{{ column }}` in a function of the reader's
  has the same, with the name that its caller writes.
- **dplyr's `summarise` and `rename` find a value that belongs to a function.** With dplyr attached after god, `summarize(spent = total(price *
  rate))` inside a function was told that there is no column called `rate`.
- **purrr's `map` over a pipeline is told to collect first.** `west |> map(class)` went through the parts of the plan and answered for each of them. So
  did dplyr's `bind_rows`, which is told `add_rows`, and other functions that look at a table through the vctrs package.
- `arrange(across(c(shop, day)))`, `arrange(across(c(shop, day), desc))` and `by = pick(shop, day)` are told the columns by themselves:
  `sort(shop, day)`.
- `select(-starts_with("d"), distance)` is told a line that keeps `distance`: each part of a list has its say after the one before it, as in
  dplyr.
- `across(all_of(wanted), mean)`, `if_any(all_of(wanted), ...)` and `rowSums(pick(all_of(wanted)))` are told a line with `wanted` in it. They were
  told that `wanted` holds two values where one goes, or to let R answer `all_of(wanted)` first.
- **R says that god does not use the groups which `group_by()` puts on a table.** `orders |> summarize(spent = total(price))` gave one row
  for the whole of such a table, and said nothing. A note says so now, with the step that names them:
  `summarize(spent = total(price), by = customer)`. `add`, `add_combinations`, and a `take` after a `sort` have it too, and a step that
  the groups make no difference to has none. No answer changed. Python and Julia refuse a table in groups, with the same step.

### pandas' and polars' steps behind a pipeline, in Python

- **A step written after a dot is told god's step, whole.** `west.sort_values("price", ascending=False)` was told that god's word is `sort`, with `...` for
  what goes in it. It is told `west >> sort(col.price, desc = True)` now, with the reader's own name for the pipeline. So are `query("price > @limit")`, `assign`,
  `merge`, `melt`, `pivot_table`, `drop_duplicates`, `fillna`, `value_counts` and the rest, and polars' `filter`, `with_columns`, `group_by(...).agg(...)` and
  `unpivot`. `west.groupby("shop")["price"].sum()` is told `west >> summarize(price = total(col.price), by = col.shop)`. `dropna(how="all")` is told the `keep`
  that asks about every column, and `ffill()` the `sort` and the `add` that fill every column down.
- **What is asked in brackets is told its step as well.** `west[west.price > 5]` is a `keep`, `west[["id", "price"]]` a `pick`, and `west[:5]` a `take`.
  `west["double"] = west.price * 2` is told `west >> add(double = col.price * 2)`, and `west.loc[west.price > 20, "size"] = "big"` an `add` with a `when`.
- **A column of polars' inside a step of god's is told the step with god's columns.** `keep(pl.col("price") > 3)` is told `keep(col.price > 3)`, and `pl.when`,
  `pl.coalesce`, `pl.concat_str`, `pl.max_horizontal` and `pl.exclude` have god's words in the line. So are a question in quotes, `keep("price > 5")`, and a
  function, `add(share=lambda d: d.price / d.price.sum())`.
- Each of these lines is held to pandas' own answer in the tests.

### The table inside a step's parentheses, in Python and Julia

- **`keep(west, col.price > 5)` is told `west >> keep(col.price > 5)`**, and in Julia `west |> keep(col.price > 5)`. R takes both ways of writing it. The
  message was about the first value of the step, which is a table there.

### DataFrames.jl's functions with a pipeline in front, in Julia

- **`subset(west, :price => ByRow(>(5)))` is told god's step, whole**: `west |> keep(col.price > 5)`. Julia's own answer was a `MethodError`. So are `select`,
  `transform`, `combine(groupby(west, :shop), :price => sum => :spent)`, `leftjoin`, `stack`, `unstack`, `dropmissing`, `unique`, `first` and the others.

### Files from Julia

- **"A file on your computer" opens CSV, Excel and Parquet files in Julia too**, and says which kinds the columns come in with.
  Every example in the book has a Julia tab now, but for the chapter with gog.
- `book/check_tabs.R` fails on an example with no Julia tab, and `book/check_prose.R` on a sentence that says "in both
  languages".

### A choice of columns, written where it does not go

- **A `where` in the wrong place is told the reader's own step, put right.** `where(question, value)` says which columns, and then what to make of each.
  There are other ways to write it, and people try them first. Each is told the whole step now, in R, Python and Julia. In R's spelling:

  | written | told |
  |---|---|
  | `summarize(average(where(kind == "number")))` | `summarize(where(kind == "number", average(value)))` |
  | `summarize(average(q1, q2))` | `summarize(where(is_in(name, "q1", "q2"), average(value)))` |
  | `add(where(starts_with("q"), value * 2))` | `add(where(starts_with(name, "q"), value * 2))` |
  | `add(mean = average(c(q1, q2)))` | `add(mean = average(where(is_in(name, "q1", "q2"))))` |
  | `rename(where(starts_with(name, "q")), upper(name))` | `rename(where(starts_with(name, "q"), upper(name)))` |
  | `keep(where(kind == "number") > 3)` | `keep(where_any(kind == "number", value > 3))` |

  So are dplyr's `where(is.numeric, mean)`, a function in place of `average(value)`, `np.mean` in Python, and `where(r"^q", ...)` and
  `[:q1, :q2] .=> mean` in Julia. The tests run each of these lines and look at what it answers.
- **In a `summarize`, one name is one number.** `t = total(q1, q2)` is told `total(q1) + total(q2)`, and `t = largest(q1, q2)` the largest value of the two
  columns. `unique_count(shop, customer)` is told the steps that count the pairs.
- **`keep(value > 3)` is told `keep(where_any(kind == "number", value > 3))`**, and that `value` is what a column holds where a `where` chooses it.

### What another library makes of a value

- **A small function is read, and told in god's words, in Python.** `col.pages.apply(lambda p: "long" if p > 300 else "short")` was told three examples of what
  a function might do. It is told `when(col.pages > 300, "long", otherwise = "short")` now. So is a function with a name of its own and several `if`s, `len`,
  `str.upper`, `np.sqrt`, `"{:05d}".format`, and a dictionary asked inside one. A function in `.agg`, `.transform` or `.pipe` is given the whole column, and
  `col.price.transform(lambda s: s - s.mean())` is told `col.price - average(col.price)`. A function with a loop in it cannot be read, and the message has the line
  that lets pandas run it on the table first. The tests run each line and hold it to what the function itself gives.
- **`keep(not col.shop.str.startswith("a"))` is told `~starts_with(col.shop, "a")`**, and a question of several parts with `and` or `or` is told whole, with god's
  words in each part.
- **A function that god has no word for is told the line that makes the column on the table first**: `meters$z <- signif(meters$kwh, 2)` in R,
  `sales["n"] = sales["price"].interpolate()` in Python and `sales.answer = cor.(sales.price, sales.cost)` in Julia. The message was a list of every function.
  Where one of god's words stands inside it, as in the geometric mean `exp(average(log(price)))`, R and Python are told two lines: god makes what is inside, with
  the reader's own `by`, and the language does the rest on the table that comes back.
- **The name of a day or a month is told as a `look_up` of its number.** `format(day, "%A")`, `.dt.day_name()` and `Dates.monthname(col.day)` were told the number
  alone. The message also says that a name sorts by its letters.
- **The number of a week is told as a line that is right on every day of the year.** `isoweek`, `epiweek`, `.dt.isocalendar().week`, `Dates.week`, and `format`
  with `%V`, `%U` or `%W` were checked against DuckDB and lubridate on every day from 2000 to 2030.
- **A dictionary asked by a column is told `look_up`.** In Julia `get(rates, col.shelf, 0)` was 0 on every row and `haskey(rates, col.shelf)` was no, and
  neither said anything. `rates[col.shelf]` in Python, and `c(a = 0.3, b = 0.2)[shelf]` in R, ended in the language's own error.
- **god's columns handed to a plain pandas table are told the step**: `sales[col.price > 5]` is `sales >> keep(col.price > 5)`, and
  `sales.groupby(col.shop).price.sum()` is a `summarize`. `col.kind.map(members.set_index("shop")["kind"])` is told the `join`.
- **In R, `glue("{a}-{b}")` is told `join_text(a, "-", b)`**, and `Sys.Date() - day`, `c(NA, diff(x))`, `members$kind[match(id, members$id)]` and
  `day %within% interval(from, to)` each have a line of their own.
- Hours, minutes and seconds between two times have no word in the grammar, which counts whole days, and the messages say so.

### The line to write instead is the reader's own, put right

- **A message that gives a line gives the whole of what was written.** Some lines left out a part, and then answered with other
  rows or other numbers. The suites of all three languages paste these lines, run them, and hold the rows to the right answer:

  | written | the line left out |
  |---|---|
  | `pick(-day, -cost)`, `lengthen(-id, -shop)` | every column but the first |
  | `sort(price / cost, desc = TRUE)`, `sort(shop, price / cost)` | `desc`, and the other columns |
  | `sort(shop, desc(price), missing = "first")` | `missing` |
  | `summarize(n = row_count(), by = c(shop, year(day)))` | `shop` |
  | `keep(price > average(price), cost > 5, by = shop)` | the `by` |
  | `pick(contains("o"), id)`, `lengthen(c(price, cost), name = "k", value = "v")` | `id`, and the two names |
  | `add(across(price, round, 1))` | the 1 |
  | `.rolling(2, min_periods=1)` in Python | the option |
  | `(col.price > 8).mul(col.cost)` in Python | the parentheses |
  | `col.price.sub(5) * 2` in Python, `IQR(price) / 2` in R, `dayofyear(col.day) * 2` in Julia | the parentheses that its place needs |

- **A conversion stands inside the call that needs it.** `mutate(len = nchar(id))`, where `id` is a number, was told `add(len = to_text(id))` as the whole of
  the step, and the count was gone. It is told `add(len = characters(to_text(id)))`. The same holds for `mean(round(price))` and the others over a column of text.
- **Arithmetic over a column of text is told its line.** `price * 2`, where a file gave `price` as text, said "Convert it first" with nothing to paste. It says
  `to_number(price)`, and so do `round_above`, `round_below`, `remainder` and `running_total`. `largest(price) - smallest(price)` is told
  `largest(to_number(price))`, because the largest of a text goes by its letters, "9" before "10". A number written in quotes, `n + "3"`, is told `3`, and words in quotes,
  `"no " + id`, `join_text("no ", to_text(id))`. `look_up(code, 1, "North")` over a column of text is told with the quotes in it.
- **`west[~west.shop.isin(["Ulm"])]` is told the rows it asks for.** The whole step in the message had the `~` twice, and kept the rows that were to go.
- **`by = c(month = month(day))` in R is told to make the column first**, `add(month = month(day)) |> summarize(..., by = month)`. It was told `rename(month = month(day))`,
  which cannot run.
- **A test closes the SQLite connection it opens.** Python's warning about it could arrive in a later test and fail that one.
- **The preface says what each part does**: R, Python or Julia, god's package for it, the engine and DuckDB, in a table under the drawing.
- **A new chapter, "SQL and god, side by side"**: four everyday questions, each in SQL and in god. The SQL runs when the page is built, and the page stops if the answers differ.
- **"Why god exists" begins with the answer**, and has two new sections: "Why not write SQL?", one question in SQL and in god side by side, and "Why there is an engine in the middle".
- **The book says what a total is where every value is missing**, in "Missing values": missing, where R's `sum(x, na.rm = TRUE)` and pandas' `sum()` give 0.
- **`pick(all_but(c(day, cost)))` is told `pick(all_but(day, cost))`.** The line was `pick(day, cost)`, which keeps the two
  columns that were to go.
- **`summarize(t = total(price), avg = t / row_count(), by = shop)` is told a line that counts the rows.** In the two steps it
  was told, `row_count()` counted the shops.
- **A run of columns in R, `jan:mar`, is written out.** `add(m = rowMeans(across(jan:mar), na.rm = TRUE))` was told
  `average(where(kind == "number"))`, which takes in an `age` that stands beside the months.
- **`duplicated()` is told a line that asks which row comes first.** `add(first = !duplicated(customer))` was told to count the rows of
  each customer, which says no for every row of a customer who comes twice. It is told to `sort`, and then `row_number() == 1` with
  a `by`. `fromLast = TRUE` in R, and `keep="last"` and `keep=False` in Python, have lines of their own. `sum(duplicated(id))`, `any(duplicated(id))` and
  pandas' `.is_unique` are told `row_count() - unique_count(id)` and its like.
- **`as.integer(price)` in R is told `round_below(price)`**, and the message says where the two differ. `replace(price, is.na(price), 0)`
  is told how to fill the holes, and `unique(shop)` how to get the shops. Each had a line with another meaning.
- **In Python, a comparison beside `&` with no parentheses is told where they go.** `keep(is_missing(col.cost) & col.price > 200)`
  is told `is_missing(col.cost) & (col.price > 200)`. The line asked another question.
- **In Python, a question of pandas or polars inside another call is told in Python.** `np.where(col.shop.isin(["a", "c"]), 1, 0)` is
  told `when(is_in(col.shop, "a", "c"), 1, otherwise = 0)`. The line had marks of the engine's own in it.
- **In Python, what the language works out before god can see it is told the reader's own line, put right.** `and`, `or`, `not`,
  `5 < col.price < 20`, `col.shop in shops`, `"big" if col.price > 100 else "small"`, `col.price or 0`, `max(col.price, 10)`, `float(col.n)` and
  `round(col.price / 3, 1)` each show the sentence with god's word in it. They had one general message. What stands behind `.map({...})` or
  `.replace({...})`, such as `.fillna(0)`, is in the line too.
- **`price == "10"` is told `price == 10`**, `price %in% c("1", "2")` is told `is_in(price, 1, 2)`, and `fill_missing(price = "none")` and a `when` with
  answers of two kinds are told the line that makes them one kind.
- **`IQR(price) / 2` is told `(percentile(price, 75) - percentile(price, 25))`.** The line had no parentheses, so where the call stood only the second
  percentile was halved. A line has them now wherever the rest of the sum or of the question needs them, in the reader's language: `(col.price > 5)` beside `&` in
  Python and Julia, and `price > 5` in R. A test puts 73,000 lines where their call stood, once with parentheses around them and once without, and holds the two to
  one query.
- **`complete.cases(price, cost)`, `is.element(shop, wanted)` and `diff(range(price))` in R have lines**, and `keep(complete.cases(.))` is told `drop_missing()`.
- **The line for a column that is filled down never sorts by that column.** `fill(date)`, `col.date.ffill()` and `add(date = latest(date))` were told
  `sort(date)` where `date` was the only date of the table. The rows with no date went last, and each got the last date there is. The message names
  `when`, a column that holds the order, and shows the line that makes one: `k$when <- seq_len(nrow(k))`, or the same in Python or Julia.
- **Where another library's step needs an order, the message has the line that numbers the rows.** `tail(2)`, `fill(price)` and `lag(price)` read the rows as
  the table has them, and here a `sort` says the order. With no column to sort by, `sales$when <- seq_len(nrow(sales))` makes one before the pipeline.
- **A column of text is not the order that a line sorts by.** A `month` of "Jan", "Feb" and "Mar" begins with "Feb" when it is sorted.
- **A day of the week keeps its meaning.** lubridate's `wday(day) %in% c(1, 7)` is Saturday and Sunday, and pandas' `.dt.weekday >= 5` is too. Both lines had
  the reader's numbers in them, where `weekday` counts from Monday, which is 1. The lines have 6 and 7 now.
- **lubridate's week begins on a Sunday, and the line for it does too.** `floor_date(day, "week")` was told the Monday before. SQL's `date_trunc`, `cut(day, "week")`
  and polars' `.dt.truncate("1w")` begin on a Monday, and keep their line. `ceiling_date(day, "month") - 1` is told the last day of the month, and `trunc(day, "month")`
  and pandas' `.dt.is_month_end` have lines too.
- **A `by` that is worked out from a time is told a line that runs.** `by = format(at, "%Y-%m-%d")` was told a key with the time of day in it, so each minute was a
  group. `by = floor_date(at, "month")` was told a line that is refused.
- **`sub(",", ".", price)` and `price.str.replace(",", ".")` are told that every comma changes**, and `.str.split()` with nothing in it is cut at the spaces.
  `.str.split().str.len()` counts the words. It counted the letters of the first one. `gsub("\\s+", " ", title)`, which makes one space of several, is told
  `replace_text(title, "  ", " ")`.
- **A date that is written another way is read before the pipeline.** `as.Date(day, "%d %B %Y")`, `pd.to_datetime(col.day, format="%d.%m.%y")` and
  `DateFormat("d u yyyy")` were told `to_date(day)`, which refuses such a text. The message shows the line for the table itself, `k$day <- as.Date(k$day, "%d %B %Y")`.
- **`cut` with a last class that has no end is told its classes in R**: `cut(price, c(0, 100, Inf))`. The ends can be the name of a value in the session. `labels = FALSE`,
  `findInterval` and `cut(day, "month")` have lines too, and polars' `.cut` has the classes that polars makes.
- `.str.slice(stop=3)`, `str_split_i(code, "-", -1)`, `.str.replace_all(...)`, `.dt.offset_by("30d")`, `word(title, 1)`, `quarters(day)`, `difftime(..., units = "weeks")` and
  `factor(x, levels, labels)` are told lines that answer what they ask. `replace` with whole values in it, `col.paid.replace({True: "yes", False: "no"})`,
  is told `look_up`.
- **A time zone in another package's call is said to be left out.** `as.POSIXct(at, tz = "America/New_York")` was told `to_datetime(at)`, which reads the
  clock as UTC, and nothing more. UTC itself needs no word.
- `nlargest(3, ["price", "cost"])` is told a `sort` by both columns, and SQL's way to write it, `sort(price, desc)`, is told `sort(price, desc = TRUE)`.
  `rename(orders$price)` in R ended in an error of R's own, and is told that a new name goes in front.
- **A call with nothing in its parentheses is told its word.** `add(sd())` said that the table has no column `x`, or stopped the engine.
- **A function without its parentheses is told them.** `summarize(n = row_count)`, `add(u = lower)`, and `col.price.mean` in Python said that there is no
  such column, or showed an object of Python's. Julia answered `row_count` without them, and refuses it now, as R and Python do.
- **A length of time is told in days.** `day + months(1)` is told that the grammar counts days, with the line for 30 of them. `due - day > 5`,
  `pd.Timedelta(days=30)`, `mean(due - day)` and `(end - start) / pd.Timedelta(days=1)` get whole lines. The time of day is left out, and
  the message says so.
- **The operators and the functions of other packages in R are told god's word**: `%like%`, `%between%`, `%chin%`, `%||%`, `%m+%` and others.
  `pick(all_of(wanted))` keeps the name `wanted` in its line, and `by = all_of(wanted)` is told the columns that it holds.
- **`cut` is told the names that R gives the bands, or the names that pandas gives them.** `right = FALSE`, `Inf`, and values in no band are in the line.
- **A mode of a computed value, and a `rank` that numbers ties, are told the steps that make them.**
- **A question that leaves out the rows with a missing value says so.** `!grepl("a", shop)` in R, and `~col.shop.isin(...)` and `~col.shop.str.contains(...)` in
  Python, keep such a row, and the grammar's words do not. So do `col.price.ne(5)` and `~col.price.gt(5)` in pandas and `!isequal(col.price, 5)` in Julia.
  The message gives the line that keeps it. The pages of `keep` and `is_in` say it for `!shop %in% wanted`, which is answered.
- **`max(limit, 15)` in R, where neither is a column, is told to let R answer it first.** The line was `largest(20)`.
- **In Python, `pl.when(col.price > 5).then("big").otherwise("small")` is told `when` with the same question and answers**, and `summarize(m = np.mean)` is told
  `average(...)`. `pd.isna(west)` and `west == 20`, where `west` is a pipeline, answered about the plan. They are told `collect` now.
- In Julia, `col[["jan", "feb"]]`, `Int(...)`, `Day(col.n)`, `floor(col.day, Month)`, `yearmonth` and others have an answer, and `&&` and `? :` show the
  question with `&` or with `when`.
- `drop missing [price]` in the text form is told `drop_missing [price]`.
- `?god` in R, `help(god)` in Python and `?GrammarOfData` in Julia lead to "The verb you know" in the book.
- **A line is given only after the engine has answered it.** One that would be refused is not shown. A test asks 831 names of other
  libraries, two at a time, and the corpus with a word out of place, and holds the engine to an end and to a message of a readable length.

### What god passed over, it says or refuses

- **`to_number` says what stood in the text.** "43,20" was told to use `digits_of`, which reads 4320. A comma where a decimal point goes, a minus sign and a
  number in parentheses each have a line of their own now. The line for the comma takes out the points between the thousands first,
  `to_number(replace_text(replace_text(price, ".", ""), ",", "."))`. The table of repairs in "Converting one kind to another" has a row for "43,20".
- **`to_date` shows the pattern that the reader's own text is written in.** It showed one pattern for every text with a month's name, `"%d-%b-%y"`, and by
  that one R reads "3-Dec-2026" as a day of 2020. "3-Dec-2026", "December 3, 2026", "5.12.26" and "Dec 2026" each have the line that reads them now, as do
  "2026-12" and "20261203". So does `to_datetime`. A pattern given to the grammar's own word, `to_date(day, "%d-%b-%y")`, is told the same line.
- `add(share = price / total(price), group_by = "shop")`, with the column in quotes, has the note on `by` too.
- `sort(price, desc)` is told `sort(price, desc = TRUE)`. It said that the table has no column called `desc`.
- **`NULL` is refused in R.** `add(profit = price - cost, cost = NULL)` kept `cost` and said nothing. The message shows
  `pick(all_but(cost))`. 0.2.3 refused it too, in other words.
- **`group_by = shop` in place of `by = shop` is told the `by`.** In a `summarize` it is refused. In an `add` it makes a column called `group_by`, over the
  whole table, and a note says so.
- **A column that is remade and read again in one `add` gives a note.** In `add(name = trim(name), n = characters(name))`, `n` counts
  the letters of the name as it was. The note shows the two steps that read the new one. The rule is the same as before, and the pages of `add` state it.
- **A time in a time zone of its own gives a note where a sentence reads its clock.** god works in UTC, so the hour of 08:30 in New York
  is 13. The note names the zone and ends with the line that takes it away, for a table in R, in pandas, in polars, in Arrow and in Julia. After
  that line, the hour is 8. No answer changes. The chapter "Dates" and the three chapters on the languages have a section on it.
- **R writes a time that it holds with a `Z`**, `to_datetime("2026-01-15 14:30:00Z")`, because it is a time in UTC.
- A row whose key is missing has no partner in a `join` and in a `matching`. The help pages and the book say so.
- **A value put into a pipeline is refused, and the message shows the step.** After `west <- sales |> keep(region == "West")` in R,
  `west$year <- 2026` said nothing, and `west` had no such column. It is told `add(year = 2026)` now, `west$cost <- NULL` is told `pick(all_but(cost))`,
  and `names(west) <- ...` is told `rename`. Python and Julia refused these in their own words, and show the same steps now.
- **`na.omit(west)` in R gave the pipeline back with the rows it was asked to leave out**, and is told `drop_missing`. `is.na(west)`, `anyNA(west)`, `duplicated(west)`
  and `colnames(west)` answered about the plan and not about its table. Each says that `collect` makes the table.
- **`str(west)` in R says in a line what a pipeline is.** It stopped, and `ls.str()` stopped with it wherever a session held a pipeline. `west$` and the Tab
  key offer nothing, where they stopped too. The chapter on R says that RStudio's `View()` takes the table: `View(collect(west))`.
- **`vcat(west, east)` in Julia made a list of two plans**, and is told `add_rows`.

### Orders that were still not settled

- **`first` and `last` with no `sort` read the first row and the last one, as the table stands.** After a `rank`, or an `add` with a `by`, `add(base = first(price))` gave
  another row's price, even in a table of 60 rows. `summarize(final = last(price))` did the same from about 120,000 rows on, and could change from one run to
  the next. 0.2.3 does both. In a database, where rows stand in no order, write a `sort` in front.
- **`take(5)` in the middle of a sentence takes the first five.** `orders |> keep(matching(vip, by = customer)) |> take(5) |> summarize(spent = total(price))` added up
  five other rows wherever `vip` was the longer table. So did `add(share = price / total(price)) |> take(5) |> summarize(...)` in a long table, on some runs.
- **`sort(paid, missing = "first")` after `add_rows` leaves tied rows where they were**, this table's first and the added ones behind. The added rows came first.
- **A top three of groups that tie is the same on every run.** After a `summarize`, a `sort` with ties and a step that writes over the column of the
  groups, the rows that `take(3)` gave could change from one run to the next.
- **Three more were found and settled**: the order of a `sort` after a `join` where its column goes later, rows that a step moved before an `add_rows`, and
  the order after a second `join` to the same table.
- The engine's tests build sentences by chance, follow each row by hand from step to step, and hold the query to it. Half of them have a second table that is longer than
  the first, where DuckDB turns a join around. 2,400 run with the others, and more than 400,000 have been tried.

### Printed code

- Printed dplyr puts a name with a space between backticks in `drop_na()`. Printed polars leaves the columns where they were after a `take` with a `by`.
- The parity corpus gains three sentences on both.
- The tables of the appendix "The same sentence in six dialects" fit on the page. The last language was cut off.
- The R package names a C compiler in its `SystemRequirements`, beside Rust.
- The tests on GitHub run the Python suite once more on Python 3.11 with pandas 2, the oldest that the package takes. It passes on 3.11 to 3.14, with pandas 2 and with
  pandas 3.1, pyarrow 27 and polars 2.2.

### The line that a refusal gives answers what was asked

- **A message that gives a line to write instead gives one that answers the same question.** Some of them ran and answered another
  one, and nothing said so. The suites of R and Python paste such lines now, run them, and hold the rows to what base R and
  pandas give for what was asked. With a table `orders`:

  | written | the line did | the line does |
  |---|---|---|
  | `take(1, by = customer)` | sort from the last day to the first, so it gave each customer's last order | sort from the first day |
  | `summarize(rise = average(price - previous(price)), by = customer)` | work out the change for all customers together | work it out inside each customer |
  | `keep(n == largest(n))` | make a column called `n` over the one that was there, and keep every row | make one with a name that is free |
  | `fill_missing(price = previous(price), by = customer)` | fill down from any customer | fill inside each customer, and up where that was asked |
  | `keep(!matching(vip, by = customer) & price > 35)` | leave out the `!` | keep it |
  | `keep(customer == "Ana" \| "Ben")` | compare `"Ben"` with the word `"value"` | ask `is_in(customer, "Ana", "Ben")` |
  | `drop_duplicates(customer, .keep_all = TRUE)` | keep each whole row once | keep one row for each customer |

- **A word from another library is answered with everything that was given to it.** `lag(price, 2)` was told `previous(price)`, and
  is told `previous(price, 2)`. So are `substr`, `coalesce`, `pmax` and `paste` in R, and the methods of pandas and polars
  in Python, such as `.diff(2)` and `.rank(ascending=False)`.
- **A step written as in dplyr or pandas is answered with the whole step**: `across`, `if_any`, `if_all`, `na.rm`, `.by`, a condition in
  square brackets, `keep="last"`, and a list of names and functions in `summarize`. Several such words in one step are answered in one message.
- **Some 90 more functions of dplyr, tidyr, stringr, lubridate, purrr, base R, pandas and polars are said in the grammar's words.** They
  were answered with the list of every function. The engine's tests run each line, and hold it to SQL written by hand. For example:

  | written | told |
  |---|---|
  | `str_pad(id, 3, pad = "0")` | `last_characters(join_text("00", to_text(id)), 3)` |
  | `format(day, "%d/%m/%Y")` | `join_text(...)` of the day, the month and the year |
  | `percent_rank(price)` | the sum with `rank` that answers it |
  | `sapply(price, function(x) x * 2)`, `map_dbl(price, ~ .x * 2)` | `price * 2`, since a function here works on the whole column |

- **What stands behind `.str` and `.dt` in Python is answered too**: `.str[0:2]`, `.str.split("-").str[0]`, `.dt.strftime("%Y-%m")`,
  `.groupby("customer").transform("mean")`. A method of a text that no word answers is told the words for a text, and polars' `pl.col("price")` is told
  `col.price`.
- **A computed value where a column's name goes is told both steps.** `by = year(day)` is told `add(key = year(day))`, and then `by = key`. `sort` and `rank` do the same.
- **A `where` in a step that takes columns by name is told the step that asks its question**, in every language:

  | written | told |
  |---|---|
  | `drop_missing(where(kind == "number"))`, and `drop_missing(starts_with("q"))` in R | `keep(where_every(kind == "number", !is_missing(value)))` |
  | `fill_missing(where(kind == "number"), 0)` | `add(where(kind == "number", first_present(value, 0)))` |
  | `drop_duplicates(where(starts_with(name, "q")))` | `pick(where(starts_with(name, "q")))` in front of it |

  In R, `by = where(...)` was told a line that is refused as well. `by` and `sort` say where a `where` goes now.
- **`fill_missing(price, 0)` is told `fill_missing(price = 0)`.** The line gave the 0 to another column. `fill_missing(0)` is told how to fill every column that
  holds numbers too.
- **In Python and Julia, `pick(where(starts_with(name, "q"), value * 2))` is refused, as in R.** It gave the columns as they were, and nothing said that the
  `value * 2` was passed over. This is so in 0.2.3. `where(kind == "number", 0)` takes a written value in both now, as it does in R.
- **In Python, `orders >> keep(...).sort(...)`, where Python reads the dot first, is told `>>`.** It ended in an error about `_Verb`.
- **In the text form, another library's verb is told the grammar's**: `filter` is `keep`, `mutate` is `add`, `group_by` is a `by` at the end of the step. It was
  told the list of all the verbs. `add [double] = [price] * 2` is told `as`, where it was told `is`, the word for a question.
- **In Julia, a message shows a question as the call that asks it**, `where(starts_with(name, "q"))`. It showed the text form's `name starts with "q"`, which
  Julia cannot read. The same holds for `ends_with`, `contains`, `is_missing` and `is_in`.
- In `summarize`, a value with no name whose function takes a step of its own is told that step, `col.price.agg(["min", "max"])` in Python. A name would not have mended it.
- In R, `pick(customer, everything())` is told `pick(customer, all_but(customer))`, `join_by(customer)` is told `by = customer`, and `add_rows(id = 9)` is told
  `add_rows(data.frame(id = 9))`. `.by` and `.groups` beside another word of dplyr's are answered in one message with it.
- **In Python the message shows the line that was written.** `keep(orders.price > 5)` is told `keep(col.price > 5)`, a column of
  another table is told `matching` or `join`, and `keep(col.customer == wanted)` is told `keep(is_in(col.customer, wanted))`.
- `.collect()`, `.to_pandas()`, `.to_polars()` and `.show()` after a pipeline are told `collect(...)` around it, in Python. The line they got could not run.
- `keep(...)` with a `by` is told the two steps that ask it, in every language, over the reader's own columns.
- `rename(net = price, gross = price)` is refused in words, and says to `add` a copy. It showed a crash inside the engine.
- `price[1]` in a sentence is the column's in R, also where the session holds a `price` of its own.
- Twenty sentences in messages and help pages are written in plainer English. `lengthen` makes a table longer, and no longer *taller*.
- The book fills the holes of every column of a kind in one step, in "One value per column", and the recipe on holes leads there.

### Rows stay where they were, through every step

- **`join` with `unmatched = "both"` leaves this table's rows in their order**, and the rows that only the other table has follow in its
  order. Rows that `add_rows` brings, and those that `add_combinations` makes, stand behind this table's too, and no later
  step mixes them. This holds for a table in the session. A table in a database has no order of its own.
- **A `sort` holds when a later step takes its column away.** `sort(day) |> pick(id, customer) |> join(customers, by = customer)`
  lost the order of the days where `customers` was the larger table.
- **What is joined to one row stays in its own order.** `sales |> summarize(day = largest(day)) |> join(sales, by = day)` is all rows of the latest day, and in
  a table of 120,000 rows or more they came back in another order. 0.2.3 has this fault too.
- **`take(1, by = day)` after a `summarize` and a `join` gives one row for each day.** Since the sentences became faster it could give
  several. No release has this fault.
- **Printed code leaves the columns where they were too.** Printed PySpark put the key first after a `join` or an `add_combinations`,
  and printed dplyr put the crossed columns first. The rows were right. A `select` puts the columns back now, where the answer shows them.
- The engine's tests hold the query that a package runs to the query that a database would, for more than 1,200 sentences.
- The parity corpus gains five sentences on where rows stand after a `join`, an `add_rows` and an `add_combinations`. A database promises no
  order after one of these, so there the harnesses compare the rows as a set.
- Six pages of the book say where the rows stand after a `join`, and where added ones go.

### What a new reader meets first

- **In R, the first sentence of a session answers.** DuckDB 2.0.1 asks at the console whether it may make a folder in the home directory, and the
  next line that was pasted became the answer. god keeps nothing there, so it tells DuckDB to use a temporary folder.
- **`god_table("orders")` says when the table is the book's**, once for each table: ``note: there is no `data/orders.csv` here, so this is the
  table `orders` from the book's website``.
- **The other table of a `join`, a `matching` or an `add_rows` can be written as any table in R**, such as `join(god_table("main.products"), by = product)`, as in Python. A
  pipeline there is told to `collect` it first.
- For a table in the connection, the message shows the whole name to write, `god_table("main.visits")`. For a database that DuckDB can attach, it shows the
  `ATTACH` line.
- An install that fails for want of a C compiler says so, and how to get one. The README names the compiler beside Rust.
- `add(today = Sys.Date())` and other calls that read nothing from the table say to let R answer first, without the list of every word.
- **In R, every verb and function has a help page.** `?average` opened nothing, because the verbs alone had pages. It opens "One answer from many
  rows" now, with `total`, `median`, `row_count` and the others of their kind, each with what it does, and with examples that the tests run. `?god` lists the pages.
  In the pages of the verbs, code and links show as code and links, where the marks around them showed.

### Tables that came back wrong, or did not

- **In R, a column that is itself a table keeps its rows.** `jsonlite::fromJSON` makes such a column, and an order came back beside the buyer of another.
- **In R, a column whose name is missing keeps its values.** It came back with those of another column. It is called `NA`, as R prints it.
- **In R, a time that is kept as whole seconds is a time.** `as.POSIXct` of a column of whole numbers makes one, and it came back as numbers.
- **In Python, a table with one of Arrow's dates is sorted at any length.** It stopped past 50,000 rows.
- **In Python, a table with a column of periods or intervals is answered.** `.dt.to_period("M")` makes such a column and so does `pd.cut`, and DuckDB
  cannot read one, so every sentence over the table stopped in DuckDB's words. A sentence that leaves the column alone gives it back as it was. One that uses it is
  told the line that makes it text: `orders["month"] = orders["month"].astype(str)`.
- In R, when a stop with Ctrl-C leaves DuckDB unable to answer, the message says that a new session is needed, and to save first.

### Julia in every chapter, recipe and appendix

- **Every example in the book has a Julia tab**, beside R's and Python's. Each tab runs when the book is built, and a check
  compares what the tabs answer. The sentences around the examples speak of three languages, and the cover says "One
  vocabulary. Three languages." The comparison of five libraries keeps its own shape. "With gog" and "A file on your computer"
  have no Julia yet.
- **"The three languages, side by side"**, which was "The two languages, side by side", shows what each language spells
  differently. Each Julia spelling in its tables is run and held to what it has to mean, and so are those in "Every word
  in the grammar" and in the table of `and`, `or` and `not`.
- **"The verb you know" starts from DataFrames.jl too**, with 38 rows from `subset` to `join`.
- "The table you already have" says which kinds of table Julia can hand to god, and the drawing in "How god works" starts from
  four spellings.
- **`sqrt(col.x)` and `fld(col.x, 3)` are read in Julia**, as `square_root` and as `round_below` of a division. `fld` is what R
  writes as `%/%` and Python as `//`.
- **A table in groups is refused with the line to write instead**, in Python and in Julia. For the `groupby` of pandas,
  polars and DataFrames.jl, the message shows the groups in a `by`, with the reader's own columns in it.
- `join` in Julia, handed a table that is not a `DataFrame`, says to write `DataFrame(other)`. Julia said that a text cannot be
  called.
- In Python, a column in the place of a table is named as it was written, `col.region`. It was called an `Expr`.
- **No table of spellings is cut off at the right.** The card of the verbs in "Every word in the grammar" lost most of its
  Python column in a window of 1,300 pixels. It fits now, and so do the tables that got a column for Julia.
  `book/check_render.R` measures each table of code in the built book, and fails on one that is wider than the page.
- **A table of data that is wider than the page has a scroll bar that stays in sight.** A Mac hid it, so the tables made from
  `survey` seemed to end before their last columns.
- The two lists of words in "Every word in the grammar" show each word as code. They showed the marks around it.
- `book/check_same.py` knows the two of Julia's own functions that R and Python have a sign for.

### Your data from Julia, and a chapter for its readers

- **Each page on a database shows how to reach it from Julia, starting from nothing**: what to install, how to connect, and
  how to keep the password out of the code. The pages are Databricks, PostgreSQL, MySQL, SQL Server, SQLite and DuckDB, and
  "Somewhere else". The lines for the four servers were run as they are printed, in each of the three languages.
- **The book has a chapter "Writing it in Julia".** It says how a column and a value are written, which of Julia's functions
  god reads, what DataFrames.jl writes differently, and which names god shares with other packages. It also has the one step
  that DuckDB's package for Julia needs before it can read a database. Sixteen lines of DataFrames.jl stand beside god's, and
  the build stops where two answers differ.
- The preface names Julia, and its drawing starts from four spellings. The part on languages is "The three languages", and
  its first chapter is "One sentence, four spellings".
- **The files that hold a password have it between single quotes now**, because Julia reads a `$` between double quotes as
  the start of a name. The three languages read the same file, and each page says what a password in it cannot have.
- `book/julia/Project.toml` lists the packages that the book's Julia examples use, and the build on GitHub installs them from
  it. `book/julia.R` starts Julia with them where they are installed.

### A name from another library is answered with god's word

- **What people write by habit in Julia gets an answer in god's words.** `maximum(col.revenue)` is told
  `largest(col.revenue)`, and so are `uppercase`, `split`, `occursin`, `÷` and others. The verbs of DataFrames.jl, such as
  `subset`, `combine` and `groupby`, are told the step that does the same, and `sort(col.revenue, rev = true)` is told
  `desc = true`. Julia's own message said that no method matched.
- **`mod(x, 7)` is told `remainder(x, 7)`, and `mode(x)` the three steps that find the value that comes most often**, in every
  language. Both had the list of every function. Python's `.mod()`, `.mode()` and `.unique()` are told the same.
- **The example in such a message has the rest of what was written.** `replace(product, "Widget", "W")` was told
  `replace_text(x, "old", "new")`, and now it is told `replace_text(product, "Widget", "W")`.
- **`total = 5` in Julia hides god's `total` until the session ends**, and Julia said only that a number cannot be called.
  The message says which word is hidden, and how to bring it back.
- **`run("shop.orders then take 5")` with no connection in use says to give god the connection first**, in all three languages.
  It said that there is no such table, and to pass one called `shop.orders` by name.
- A release checks that the version of the Julia package agrees with the four others.

### A database from Julia

- **`use_engine` is in Julia, and `god_table("shop.orders")` opens a table in the connection.** It takes a connection from
  DuckDB's package for Julia, and with `dialect = "spark"` one to Databricks or Spark through ODBC. A PostgreSQL, a MySQL, a
  SQL Server and a SQLite file are attached to DuckDB first, as in R and in Python. What is refused is refused in the same words.
- **A column that DuckDB's package for Julia cannot read, such as one of lists, comes back as it is** where a sentence only
  carries it through a `keep`, a `sort` or a `join`. The table was refused in Julia, and R and Python took it. The engine says
  which columns a query names and never looks into, on a line that begins with `named`.
- **JSON in a database is text in Python**, as it was in R. `pick(where(kind == "text"))` passed over it.
- `parity/attached.py` asks PostgreSQL, MySQL, SQL Server and SQLite from Julia too, and `parity/warehouse.jl` asks
  Databricks. DuckDB's package for Julia at 2.0.1 cannot download what reads those databases, so `parity/own_duckdb.py`
  starts Julia with DuckDB's own library.
- The tests on GitHub run the Julia suite and hold Julia's corpus to Python's.

### Julia in the book, and refusals in Julia's words

- **The book's first chapter, "Your first sentence", has a Julia tab beside R's and Python's.** Each tab is run when the book
  is built and shows the same table. Julia's examples run in a Julia of their own, one for each page (`book/julia.R`), so
  building the book needs Julia now.
- **A refusal to a reader in Julia shows its examples in Julia**: `==` and `is_in(...)`, and `|> sort(col.when, desc = true)`.
  They were in the text form. `god --language julia` writes them.
- **The first table and the first sentence of a session in Julia take 0.3 seconds together, and took 5.4.** Julia compiles a
  function when it is first called. God's are compiled when the package is installed now, and kept.
- The chapter gives one rule for the quotes of `run` in Python and in Julia: three double quotes in the place of each
  single one, and a space after a sentence that ends with a double quote.
- `parity/same.py` and `parity/spelled.py` compare the three languages, and the book's checks read a Julia tab wherever a
  page has one.

### Several sentences at the same moment

- **In Python, each thread asks DuckDB through a connection of its own.** Two people who open one web page are two threads,
  and they shared one connection. DuckDB refused the second sentence, "connection is busy with another call", and a thread
  could be answered from another's table of the same name. Threads also take turns now on a DuckDB connection given to
  `use_engine`, and it keeps its own time zone.
- **A process made by a fork answers.** `parallel::mclapply` in R and `multiprocessing` on Linux make processes so, and a web
  server may start its workers so. Each holds its parent's DuckDB and none of the threads that answer in it, so a sentence
  asked there never came back. It opens a DuckDB of its own now, and ends by itself.
- **Ctrl-C ends a sentence in Python with `KeyboardInterrupt`**, as it ends other code. It was a `GodError`, which a program
  that catches god's refusals took for one of them.

### `pip` installs pyarrow with god

- **`pip install grammar-of-data` brings pyarrow, beside DuckDB and pandas.** It carries text between a pandas table and
  DuckDB, and DuckDB reads a polars table through it. Without it every answer is the same, and a long table takes about
  twice as long: 64 ms to sort a million rows, and 24 with it. It adds 39 MB to the download. The package asks for pyarrow 15
  or later, and passes its tests on 15.0.0, with pandas 2.0.0 and DuckDB 2.0.0. On macOS 10.15 and 11, which the newest
  pyarrow does not support, `pip` leaves it out, and god installs and answers as before.
- A polars table, an Arrow table, and a Parquet file that pandas opens need nothing more to be installed. The README and the
  book say so, and the page on Databricks installs its connector with a shorter line.

### Every sentence is faster, and rows stay where they were

- **A sentence on a table in your session takes a fraction of the time it took.** For a million rows, in milliseconds:

  | | R | Python | Julia |
  |---|---|---|---|
  | keep some rows | 51 to 7 | 20 to 5 | 45 to 6 |
  | add a column | 79 to 6 | 37 to 4 | 98 to 11 |
  | sort all rows | 148 to 27 | 55 to 24 | 172 to 34 |
  | a join that keeps every row | 102 to 11 | 38 to 9 | 127 to 18 |
  | a running total in each group | 189 to 44 | 145 to 46 | 481 to 70 |
  | a million small groups | 119 to 28 | 63 to 29 | 157 to 43 |
  | keep, then group | 25 to 6 | 16 to 4 | 18 to 8 |
  | the top two of each group | 129 to 11 | 76 to 9 | 270 to 27 |
  | turn rows into columns | 47 to 19 | 33 to 11 | 72 to 28 |
  | a sentence of seven steps | 41 to 11 | 21 to 7 | 31 to 15 |

  Julia's second number is with several threads, `julia -t auto`: DuckDB there uses as many as Julia was started with.
- **An answer made of rows you already hold takes them from your own table.** `keep`, `add`, `sort`, `take`, `join` and
  the other steps that keep each row whole send back where each row came from and what the sentence made.
- **The engine is called inside R, Python and Julia.** Each sentence started a program before, which took 7 ms in R. Each
  package now holds the engine twice, as the program `god-cli` and as a library. Where the library cannot be loaded, the
  program answers as before.
- **The R package has C code.** It hands a long table to DuckDB in several parts, which several cores read at the same
  time, and puts the answer together. An installation from source needs a C compiler beside Rust.
- **A text column whose letters a sentence never reads goes to DuckDB as numbers.** `by [region]` asks which rows have the
  same region, and `sort [region]` which comes first. Numbers say both, and are faster to compare.
- **A long table that is in the order of the first `sort` already is not sorted again.** A running total over a table in
  the order of its dates took 52 ms in Python and takes 44.
- **`sort` and then `take ... by` finds the first rows of each group without putting the others in order**, up to a
  thousand rows a group. An average added `by` a group is worked out once for each group.
- **A row stays where your table has it until a sentence sorts, and rows that tie on a `sort` stay in the order they
  were in.** An average added by group, a `matching` and a `join` could each hand the rows back in the engine's own order,
  which was not always the same in R and in Python, and two rows with one value could change places from one run to the
  next. A `join` keeps the order of the table it adds to, also after a `sort`. A table in a database has no order of its own.
  `take` straight after a `join` is still refused.
- **A `sort` that no later step reads is left out of the query.** `sort` and then `take ... by` sorted the whole table and
  then each group again.
- **A sentence asked again over the same columns is not compiled again** in the same session. A note it makes is still said
  each time.
- A column of a kind that DuckDB does not have no longer stops a sentence that never reads it.
- **A table whose columns are not equally long is refused, in R and in Julia.** Both let one be put together by hand. A total
  over a short column answered with whatever lay in memory behind it. In R, a factor with a number that none of its levels
  has is refused by its name too.
- With pandas 2, a text column that a sentence only carries comes back as it was, its missing values too.
- In R, a total of fractions over more than about 130,000 rows can differ in its last digits from one run to the next, as in
  Python: several cores add the parts in an order of their own.
- An empty column that a sentence only renames keeps its kind, in R and in Python.
- In Julia, a column that says its own order in a property called `levels` keeps it, as a `CategoricalArray` does.
- `god --places` prints what the query asks of the package that holds the tables, above the query.
- The page on speed has a new record of fifteen everyday tasks on a million rows, beside `dplyr`, `data.table`, `pandas` and
  `polars`, and says what makes a sentence fast.
- `parity/check.py` keeps one R running for each of its workers, and takes 4 seconds where it took three minutes.
- The checks on a table in a database accept tied rows in another order, where the same sentence over the table turned
  upside down moves them too.
- The workflow for tests runs the Python suite on pandas 2 as well as on pandas 3, and checks the R package on Windows too.

### A category comes back with its order

- **A column with an order of its own, such as weekdays from Monday to Sunday, comes back with it** where the
  pipeline only carried it: R's factor, pandas' categorical, polars' `Enum` and Julia's
  `CategoricalArray`. It came back as plain text, and a plot drew the days in the order of the rows. A
  column that a step makes or changes is still text, and so is one with rows of two tables whose orders
  differ. Nothing changes in what a sentence means: `sort` and `summarize` still go by the letters.
- `god --carried` prints the columns of the answer that no step made or changed, and where each came from.

### A long answer comes back faster in Python

- **An answer with text in it reaches pandas in a fraction of the time**: a column added to a million rows with
  two columns of text took 115 ms and takes 37, and a sort of them took 141 and takes 55. DuckDB gives the text
  through Arrow, and every other column comes as it did, in the same kinds. It needs pyarrow; without it an
  answer comes the way it came before.

### A pipeline into a plot, in Python

- `sales >> keep(...) >> data() + point + ...` hands the pipeline's table to a plot of gog's, for a gog
  that takes a table from `>>`. Before, god refused the plot as no verb of its own. Anything else after
  `>>` is told what it was told before.
- Each package's tests hold the names that gog reads of god: a column, its name, and a pipeline.

### god in Julia

- **A package for Julia, `GrammarOfData`, with every verb and every function.** It is in
  `jl-pkg/GrammarOfData` and is not in Julia's registry yet. A sentence is `run("...")`, or the verbs
  joined by Julia's own pipe: `sales |> keep(col.region == "West") |> sort(col.revenue, desc = true)`.
  It takes a `DataFrame`, or any table of the Tables.jl interface, and gives back a `DataFrame`.
- `sort`, `join`, `first`, `last`, `log` and the other words Julia has already are Julia's own
  functions with a method for a column, so they go on doing what they did.
- What a hand writes from Julia or DataFrames.jl by habit is told god's word: `:revenue => sum => :total`,
  `sum(col.revenue)`, `&&`, a text with `$(col.revenue)` in it. A question with no column in it, such as
  `keep(:region == "West")`, is refused: Julia makes it `false` first, and the answer would be an empty table.
  Python's `>>` is told `|>`.
- `parity/julia.py` holds Julia to Python over the whole corpus: the query, the table, and the sentence
  each verb builds. The Python suite asks whether Julia has every word and argument, and whether
  `god_table` reads each of the book's tables as Python does.

### Every function, by what you want

- **The appendix "Every word in the grammar" says what each function is for.** It listed the names
  alone, in three long lines. Now each has a row: what you want, how it is written, what other tools
  call it, and the chapter that teaches it. The tables go from many rows to one value, then row by
  row for numbers, text, dates and times, and last the words that read the rows around.
- Every date and time word is in one table, `to_date` and `to_datetime` first. A word that begins
  with `to_` is listed with the kind of value it makes.
- Building the page runs every example in R and in Python, and stops if one is not written the way
  the page shows it, or if a function has no row.

### What happens to your sentence

- The preface has a picture of the path from a sentence to its answer: the text form, god's engine,
  the SQL, and DuckDB. The text under it says what the engine reads and what it never sees, and which
  part of the work a database does.

### One front page, wherever you meet god

- **GitHub, R-universe and PyPI show the same page, word for word.** It says what god is for, shows
  one sentence in R and in Python, the everyday tasks one line each in both, what differs between
  the two, and where a table can be, which is now a database too. The two package pages had one
  example each, and none that sorted, joined or reshaped.
- The longer parts of GitHub's page are in `CONTRIBUTING.md`: why god exists, the vocabulary, how it
  works, how fast it is, and building it from source.
- The two registries' descriptions begin with the same opening. PyPI's page has keywords and
  categories, so its search can find god.
- Two sentences were untrue. A `look_up` whose `otherwise` is `missing` leaves a value empty and drops
  nothing. The other said that a sentence in plain text can be pasted into a database, and it was
  on the two package pages.
- The package suites run every example on the page and compare the answer shown. They fail when the
  three copies differ, or when a link on the page would break outside GitHub.

### Easy to remember comes first

- `CONTRIBUTING.md` has the rule every addition is held to: god wins people with its interface and not with
  its features. Four questions come before a new word or a new option. The front page says it too.
- `CONTRIBUTING.md` also says how a sentence is built: a step is a verb, data is a noun, and a detail of
  a step is an adverb, as in English.
- `check_promises.R` counts a Python sentence written over several lines. It had missed 159 of them.

### Questions that read as English

- **A set is asked about with `is in`**: `[region] is in {"West", "East"}`, and `is not in` for the rest. It
  was `in` alone. R and Python write `is_in`, as before.
- **`starts with` and `ends with`** ask about the two ends of a text: `[product] starts with "W"`. They were
  `starts` and `ends`. In R and Python they are `starts_with` and `ends_with`.
- The short forms are refused, and the message shows the line to write, with your own values in it.
- **A `rename` with its two names the other way round says so.** `rename [revenue] as [earned]` said only
  that there is no column called `earned`. Now it also says that the new name goes first, and shows
  `[earned] as [revenue]`.

### Loading god, and names that two things share

- `from god import *` is taught as Python's match for `library(god)`, on the front page and in the book.
- The preface says what god hides: R's `sort`, which stays there as `base::sort`, and none of Python's
  built-in names. The chapter on Python shows how to get a word back after `total = 5`, and that a dot
  there does the work of R's `::`.
- **In R, load god after the tidyverse**: the front page, the preface and "Writing it in R" say so. dplyr's `summarize` and `pick` and purrr's `keep` answer in place of
  god's when they are loaded after it. Two pages said that the order does not matter for `summarize`,
  `rename` and `collect`, which holds only after another verb of god's.

### Why Python writes `>>`

- The preface says why a sentence in Python uses `>>` and not `|>`, and why it stands in parentheses
  when it takes several lines. Both were explained only in later chapters.
- The preface and "Writing it in Python" say that a backslash at the end of each line works in
  place of the parentheses, and why the book does not use it: a space or a comment after it is an error.

### Which names have `col.` in Python

- The preface and "Writing it in Python" say it plainly: a column that god reads has `col.`, and a name
  that you give to a column does not. polars has the same rule. Only two later chapters said so before.

### `by` on a line of its own

- In the book's text form, a step that makes several columns over several lines now ends with its `by`
  on a separate line. At the end of the last column's line, it read as if it grouped that column only.
  "Summarizing by group" says that `by` belongs to the whole step.

### Conversions, in one place

- "Converting kinds" repairs a whole table in one step: dates, money, `n/a`, and `Y` and `N`. A table lists the
  ten everyday conversions, each with the line to write.
- It gives dates in three words and one rule. `to_date`, `to_datetime` and `to_text` are the words, and god
  reads the year first unless you say otherwise.
- `signups` is a new example table.

### The book's cover and preface

- The book's cover names Claude Opus 5.5 and Claude Opus 5.6 too, beside Claude Opus 5 and Claude Fable 5.
- The preface says "what you want to do to a table", where "want done" made a reader stop.
- It says that the way a sentence is built comes from dplyr and tidyr, and no longer calls that its "shape".
- And it answers the question that follows, why not use dplyr and tidyr themselves.
- It no longer says that a sentence can read a file. R or Python opens the file, and god works on the
  table. It also says that the example tables hold their dates as text.
- `god_table`'s help pages, a chapter and an appendix said that codes such as `01` and `02` arrive as
  numbers unless you name the column. DuckDB 2.0 keeps them as text. Codes such as `1001` are the ones to name.

### Names beside the columns

- **Row names that an answer will not have are said, in R.** `mtcars |> take(5)` answered without the
  names of the cars and said nothing. It answers the same, with a note that shows the line that
  keeps them: `mtcars$name <- rownames(mtcars)`. Nothing is said of the row names R makes itself, of
  names that a column holds already, or in a sentence that summarizes.
- **Labels in a pandas index with no name are said, in Python**, such as the ones that `.T` and
  `.describe()` make. An index with a name is refused, as before.

### Your own data, a new part of the book

- **A part on reaching your own table**, straight after the first words. "A file on your computer"
  is new: a CSV, Excel or Parquet file, a zip code that lost its zeros, a fee that arrived as text,
  a date that arrived as a date, and a file too large to open. "The table you already have" is
  new too, and says what comes back and what to do about row names and an index.
- **Each database has a chapter of its own**: Databricks, PostgreSQL, SQL Server, MySQL, and
  SQLite with DuckDB. Each goes from the installation to the first answer, and ends with what the
  common errors mean. The setup lines came from "Somewhere else", which keeps what happens
  to a sentence once it runs in a database.
- A sentence lists the tables you can reach, `information_schema.tables then keep where
  [table_catalog] is "store"`, and it is the same for every database that DuckDB attaches.
- "Tables in Databricks" asks a question in words a reader has met by then. Its question with `hour`
  and its `join` are in "Somewhere else".
- `book/data/members.csv` is a new small table, and `check_promises.R` takes a page's first
  sentence as its first example, rather than its first line of code.

### Arrow tables

- **An Arrow table is read, in both languages**: pyarrow's `Table` and `RecordBatch`, and the
  `arrow` package's in R. Python refused one and named the conversion, and R said it was not a
  table. The answer is a pandas table or a data frame, as it is for every other kind of table.
- **A table whose rows are not read yet is refused with the call that reads it**: a pyarrow Dataset,
  Scanner or RecordBatchReader, and in R a Dataset, a query or a RecordBatchReader. A polars
  LazyFrame already was.
- A column of 16-bit fractions, or of 256-bit decimals, is read as fractions. DuckDB has neither kind,
  and Python stopped at the whole table for one that the sentence did not use.
- **A column is described by what it holds, and not by the words around it.** Text in Arrow's
  categories, `dictionary<values=string, indices=int32>`, was called a number for the `int` in its
  name, so `[word] is "a"` was refused. So were lists of whole numbers, in Arrow and in polars.
- `parity/tables.py` asks the whole corpus of an Arrow table in each language, and GitHub's tests
  install `arrow` and `data.table` for it.
- The chapters on Python and R say which tables god reads, and what to do with one not read yet.

### SQLite, and the other tables a session holds

- **Run on SQLite files**, from both languages, on the corpus, on text that differs by a capital
  letter, and on sentences built from every function. Nothing in god had to change: DuckDB reads
  the file and does all of the work. `parity/attached.py --sqlite` is the check. It needs no
  server, so the Python suite runs a tenth of it.
- **Asked of polars tables, of pandas tables with Arrow's columns, of data.tables and of tibbles**,
  the whole corpus each. Every answer is the one a pandas table or a data frame gives, and comes
  back as one. `parity/tables.py` is the check, and the Python suite runs a tenth of it.
- "Somewhere else" has a section on SQLite: a truth there is 1 or 0, and a column can hold a value
  of another kind. The preface names the kinds of table god reads, and "Nothing runs until you
  ask" says which kind comes back.

### Whole numbers that do not fit

- **A number too large for the kind its table keeps is answered.** R keeps a whole number in 32
  bits and pandas in 64, so `price * quantity` over 50,000 and 50,000 stopped in R with an
  overflow error and answered in Python. It is 2,500,000,000 in both now. So are a product
  over a small column of a database, `stock - 10` over a column that holds nothing below 0,
  and `1000 * 60 * 60 * 24 * 30`, which had stopped everywhere.
- **On Spark such a number could come back wrong**, because Spark without its ANSI setting does not
  stop: 50,000 times 50,000 was -1,794,967,296. The query for Spark works in 64 bits wherever a
  number could pass 32.
- A query that worked is the query it was. DuckDB stops where a number does not fit, and only
  then is the sentence asked again. A column the sentence does not work with keeps its kind.
- The engine has `--wide`, and a column can be described to it as `narrow-number`. The packages do
  both by themselves.
- `parity/wide.py` asks the whole corpus over tables in four small kinds, from both languages and
  on Spark, and holds each answer to the same numbers in 64 bits.
- "Numbers" has a section on large whole numbers.

### MySQL

- **Run on a real MySQL, version 8.4**, from both languages, on the corpus and on sentences built
  from every function. `parity/attached.py --mysql` is the check. It starts a server of its own
  and removes it, and it skips where MySQL is not installed.
- **Text there is compared exactly**, as on SQL Server. MySQL calls `West` and `west` one value, so
  `unique_count` said 5 for a column of 8, and `by`, `sort` and `join` followed its rule too.
- **Text is text and a truth is a truth.** `add [size] as when(..., "big", ...)` came back as bytes,
  and `add [large] as [revenue] >= 250` came back as 1 and 0. DuckDB makes both itself now.
- A subtraction with an answer below nought stopped with an error when the column was one that
  MySQL calls unsigned, as the year of a date is there. DuckDB works out a subtraction now.
- The engine has `--exact-kinds`, which writes such a query. The packages pass it by themselves.
- "Somewhere else" has a section on MySQL, with the password kept in a file. The rule about capital
  letters, and what travels to your computer, have sections of their own.

### SQL Server

- **Run on a real SQL Server, a database in Azure**, from both languages: the 225 sentences of
  the corpus on both sets of tables, and 1,391 sentences built from every function. Every
  answer about numbers and dates agreed. `parity/attached.py --sql-server` is the check.
- **Text there is compared exactly, as it is everywhere else.** SQL Server calls `West` and
  `west` one value, so `is "west"` kept 71,724 rows of a table where 31,856 hold it, and
  `unique_count` said 3 beside a list of 5. The server still finds the rows for `is` and `in`
  first, and then only the exact ones are kept. Any other question about text brings the
  column here. A sentence that compares no text is asked as it was.
- The engine has `--exact-text`, which writes such a query. The packages pass it by themselves.
- In Python, a column of text in SQL Server was of no known kind, so `kind is "text"` passed
  over it and a total of it was not refused. It is text now, as in R.
- "Somewhere else" has a section on SQL Server, with the password kept in a file.

### god needs DuckDB 2.0

- **DuckDB 2.0 or later, in R and in Python.** An older one is refused, with the line that
  updates it. DuckDB 1.5.5 can answer a `take_last` over a PostgreSQL table with no rows and
  no error, and gives an empty column back as another kind.
- **Python 3.11 and R 4.2 are the new minimums**, because DuckDB 2.0 needs them. They were
  3.10 and 4.1.

### A table in a database, in both languages

- **`god_table("shop.orders")` opens a table in a database**, and every verb starts from it
  as from a table you hold. A name with a dot is the connection's, and a name without one
  is a file, as before. No rows are read: printing the table shows its columns. Its name in
  the text form is its name in the database.
- **Python has `use_engine`**, the same call as in R. It takes a connection to DuckDB, or to
  Databricks with `dialect="spark"`. A Spark table still needs no connection, and with a
  Spark session running `god_table("catalog.schema.table")` opens one.
- **A connection god cannot write for is refused when it is given.** It was taken, and the
  first sentence failed in the database's words. For PostgreSQL, MySQL and SQL Server the
  message says that DuckDB can attach the database.
- A plain name that is also a table in the connection is refused by `god_table`, because
  `god_table("sales")` means a file and the reader could mean either.
- An error from a connection is told in god's words, without the query. A refusal the query
  itself raises is shown as god's own.
- `use_engine` in R gives nothing back. It gave the connection used before, without the
  dialect that went with it.
- A column of lengths of time in a Spark table is no longer read as numbers in Python.
- In R, with a connection in use, a column of nothing but `NA` in a table you hold was read
  as yes or no. It fits beside any kind again.
- "Somewhere else" is written again for both languages, around opening a table in a
  database, and says what to do for each one.
- **Run on a real Databricks SQL warehouse, from Python.** The 225 sentences of the corpus
  went through `use_engine`, on the plain tables and on the ones with holes, and no answer
  differed from DuckDB's. The verbs were compared with SQL written by hand on Databricks'
  own sample tables.
- **And from R**, with the package `brickster`: the same 225 sentences, on both sets of
  tables, and no answer differed. `parity/warehouse.R` is the check.
- **In R, an error from Databricks was cut in the middle of a sentence.** R's packages wrap a
  long error to the console's width, and god keeps the first line. The whole sentence is kept
  now, without the names Java gives the fault and without the advice after it.
- In R, an answer from a connection is a plain data frame, with its counts as ordinary numbers
  and its times in UTC, as an answer from a table you hold is. `brickster` gave a tibble.
- **A new chapter, "Tables in Databricks"**, for somebody who has never connected to it: the
  package, the address of a warehouse, a token, a file that keeps them, and then sentences
  over Databricks' own sample tables. It says what to do for each message a wrong step gives.
- The book connects to Databricks from R with `brickster`, which needs no driver. It
  named `odbc`, which needs Databricks' own, and with which R itself stopped when a query
  failed.
- **The same sentences on an attached PostgreSQL**, from both languages, on both sets of
  tables, and no answer differed. `parity/attached.py` is the check. It starts a PostgreSQL
  of its own and removes it, and the Python suite runs a tenth of it each time.
- **On a DuckDB connection of your own, a time with a zone is read and shown in UTC**, as it is
  over a table you hold. `hour` read it in the computer's own zone, so in R it said 14 beside
  a time shown as 20:30. The connection has its own zone again after each query.
- "Somewhere else" has the lines for PostgreSQL, and says which work it does and which comes
  to your computer.
- `parity/warehouse.py` runs again. It had stopped at its first import since 2026-10-01, and
  nothing started it without a warehouse to ask. The Python suite starts it every time now.
  It covers both sets of tables, compares the data frame `run` gives as well as the rows, and
  shares the work among four connections.

### The tables decide where a sentence runs

- **A wrong answer with no error, in R, is fixed.** With `use_engine(connection)` in use
  and a table of the same name in the database, a verb on a data frame you hold answered
  with the database's rows, and so did `run(..., orders = orders)`. A sentence over tables
  you hold now runs here, so you connect once and never switch back and forth.
- **R finds a table in Spark or Databricks.** It asked for one with DuckDB's quotes, which
  Spark refuses, so every table there was reported as missing.
- A sentence that names a table here and a table in the connection is refused, and the
  message says how to bring either one to the other. A plain name found in both places is
  refused too.
- When no table is found, the message shows what the connection said, because a password
  that ran out looks the same as a table that is not there.

### What DuckDB is, and which databases god can run on

- The preface says what DuckDB is, that it arrives with god, and that the same sentence
  can run in Databricks or Spark. "The machine underneath" says why god uses it.
- **"Somewhere else" said that any `DBI` connection works, and it does not.** god writes
  SQL for DuckDB, and for Spark and Databricks. The page says so, says what to do with a
  table in SQL Server, PostgreSQL or MySQL, and says to call `use_engine()` before going
  back to a table held in R. The README and the help page of `use_engine` agree.

### One word for what a reader writes: a sentence

- **The book says *sentence* for what a reader writes and reads.** It used *pipeline*
  for the same thing on the same pages. The preface and the first chapter now say
  plainly that the two words mean one thing, and *pipeline* is kept for the pages about
  how god holds a sentence, checks it and runs it, and for god's own messages.
- **The preface says that god works on the table you already have**, a data frame, a
  tibble or a pandas table, with no database to set up. `god_table` is only for the
  book's own examples.
- **Five things on the first pages that stopped a new reader.** The preface says how to
  copy its first example into Python, and names the two sections a reader needs before
  the first chapter. "Your first sentence" explains Python's parentheses, and the
  `collect` and `try` in its first refusal. "The six verbs" says which three verbs its
  chapters teach besides the six.
- "Your first pipeline" is now called "Your first sentence", at the same address.
- The promise reads "a sentence of god" in the preface, the README and the other pages
  that repeat it.
- `book/check_prose.R` fails when a page before "How god works" says *pipeline*, apart
  from the two pages that explain the word.

### A preface a new reader can start from

- **The preface is about a third of its old length**, and "Installing it" comes near
  the start. It keeps what a new reader needs: the promise, one sentence written three
  ways, how to install god and read the book's tables, how to read the examples, and
  who the book is for. It ends with a table of questions, each with its page.
- **Nothing was removed.** What a reader can meet later is on other pages: "Why god
  exists" and "What the cover says" close the part "How god works", "One sentence,
  three spellings" opens the part "The two languages", and the appendix "How this book
  is checked" holds the five rules the book keeps. The rest joined the pages on
  refusals, speed, the book's tables, and what the grammar does not do.
- `god_table()` called without a table's name now sends the reader to the appendix that
  lists the tables, in R and in Python.

### A part that teaches sentences, and practice with hidden answers

- **A new part, "From words to sentences", comes after "The six verbs"**, with four
  short chapters: "Choose, then summarize", "Calculate, then summarize",
  "Summarize, then ask again" and "From a question to a sentence". They teach no new
  word. Each one shows how the steps a reader already knows work together: where a
  `keep` goes, when a calculation belongs before a `summarize` and when after it, and
  how to find the steps in a question's own words.
- **"Practice" closes that part**: six questions to answer with a sentence, and three
  sentences to read. Each answer is hidden until the reader clicks on it, and most say
  what a different answer probably means.
- "Reading practice" and "Writing practice" are gone. Both showed every answer under its
  question, so there was nothing to try. Two of their refusals moved: `except`, for
  `all_but`, to "Choosing columns", and a column that a `summarize` took away to
  "Summarizing by group".
- `book/check_prose.R` reads a hidden answer as part of its question, so a page of
  labeled questions is one series.
- In "The verb you know", SQL's `HAVING` leads to "Summarize, then ask again". The
  cookbook's opening page sends a question that is not in its list to "From a
  question to a sentence".

### The first part of the book teaches one small idea at a time

- **The chapters follow the questions you ask of a new table**: what is in it, which
  columns, what are they called, which rows come first, which rows, how much, how
  much for each group, and then a number the table does not have. So `take` comes
  first, then `pick`, `rename`, `sort`, `keep`, `summarize`, `by`, `add` and
  `drop_duplicates`.
- **A chapter's examples use only words you have already met.** "Keeping rows" used
  eleven words from later chapters, and "Sorting and taking" used `by` before it was
  taught.
- **Seven new chapters, each short**: "A first look", "Renaming columns", "Combining
  conditions", "One answer from many rows", "The first of each group" and "Dropping
  repeats" in the first part, and "Each row and its group" in "Looking along the
  rows". "Renaming and repeats" is gone, and its two halves are chapters.
- What needed later words moved to the chapters that teach them: a month to
  "Dates", lowercase text to "Tidying text", a set with a missing value to "Missing
  values", a column inside a set to "Has a partner", a rule for renaming to "The shape
  of a name", and every third row to "Each row a place".
- The example of `take_last` with a `by` could answer with either of two orders of
  200. Its `sort` names the date as well now, so there is one answer.
- **The part on reshaping comes after the part on a second table**, because its
  examples convert, fill and join before they reshape. Three later pages gave up an
  example that needed a later word: a sort with a missing value in it is shown on a
  small table in "Missing values", what `row_number`, `rank` and `running_total` do with
  one is in the chapters that teach them, and choosing `lengthen`'s columns by their
  names is in "The shape of a name".
- "The verb you know" has rows for a grouped `mutate` and `filter`, for `transform`,
  for the first rows of each group, and for SQL's `HAVING`, `PARTITION BY`, `AND`,
  `OR` and `NOT`.

### The `run` tab works in both languages, and the book says how

- **"Your first pipeline" says who the `run` tab is for**, and that the call works
  in R and in Python. A sentence over several lines needs three quotes on each
  side in Python. The preface called the call identical in both languages; the
  sentence is, and the quotes are not. "What it wrote" and "Writing it in Python"
  say so too.
- **In "Keeping rows", a sentence that fits on one line is written on one**, 18 of
  22. Python reads those exactly as they are printed.
- Four `run` tabs loaded their table with R's `<-`, so Python could not run them,
  and the R tab beside each did not show where its table came from. Every tab
  loads its own now.
- `book/check_agreement.R` runs every `run` tab from Python as well as from R, and
  compares the two tables.

### Saving what `show_as` writes

- **`x <- show_as(...)` shows nothing in R, as in Python.** R printed the code
  while saving it. A line that ends in `show_as(...)` still shows the code, and so
  does the name it was saved in. Inside a function or a loop, `print` shows it.
- What `show_as` returns in R is still a text. A database connection, `parse` and
  `writeLines` take it as before.
- **The book writes `|>` and no other R pipe.** One example in "Writing it in R"
  used the older `%>%`. god still accepts it, and its tests take it from dplyr,
  which they already used, so they no longer need magrittr.
- The pages on writing god in R and in Python, "What it wrote" and "The two
  languages, side by side" say the same thing for both languages.

### The last three differences between the R and the Python spelling

- **`by`, `ties` and `unmatched` need their names in R, as they do in Python.**
  R answered `take(2, region)` and `join(products, product)`, and Python refused
  them. Both now refuse, for `take`, `take_last` and `join`, and show the call to
  write: `take(2, by = region)`. `matching(products, product)`, refused in both
  before, is shown its call too.
- **The book asks for an answer the same way in both languages**,
  `collect(sales |> ...)` and `collect(sales >> ...)`, and `show_as` and
  `show_steps` go around the sentence as well. Its R examples ended in
  `|> collect()`, which R still takes.
- **The text form of a pipeline is `show_as(p, "god")` in both.** The book used
  `format(p)` in R and `p.written()` in Python. Both still work.
- **`parity/same.py` compares every word as R and Python spell it**, in every
  place it can stand: 76 words in 11,104 sentences. The Python suite runs it.
- `parity/vocabulary.py` compares each verb's arguments: their names, which ones
  can go in without a name, and what each is when it is left out.
- `book/check_same.py` reads the calls around a sentence too. It found one
  example, in "Tidying text", whose R tab left out `collect`.
- `parity/grid.py` wrote ten of its sentences in a way the grammar refuses, so
  they tested nothing. It writes them correctly now.

### One spelling for a question, in R and in Python

- **The goal is one grammar of data in both languages, so the only difference
  between them is how a column is written, apart from what the languages force.**
  The preface, the laws, the README and the contributing guide now state it.
- **Five questions are functions with the column first, in both**: `starts`,
  `ends`, `contains`, `is_in` and `is_missing`. R writes `contains(product,
  "dge")` and Python `contains(col.product, "dge")`. They were base R's
  `startsWith`, `endsWith`, `grepl`, `%in%` and `is.na` in one, and methods in
  the other.
- R still reads its own five words. The book and every message show the shared
  ones, and the printers for R and Python write them.
- **Python's old methods are refused**, `col.region.is_in([...])` among them, and
  the message shows the function with the reader's own column in it.
- They ask about a column's name the same way: `pick(where(starts(name, "q")))`.
- `is_in` takes its values one after another, or a list that has a name:
  `is_in(region, wanted)`.
- The text form is unchanged: `[product] contains "dge"`.
- **`book/check_same.py` compares the R tab and the Python tab of every example**
  and fails on any difference that is not the column or a language's own syntax.

### The chapter on `keep`, from simple to advanced

- **"Keeping rows" is rewritten.** It starts with one condition and adds one idea
  at a time: comparisons, ranges, sets, `and` and `or`, `not`, missing values,
  parts of a text, calculations, a row against its group, many columns, and a
  second table. It ends with a table of every question `keep` can ask, in all
  three spellings, and the build runs each one.
- `between` is taught there now and not in "Converting kinds".
- **"Every word in the grammar" links each word to the chapter that teaches it.**
  It linked the first page to use a word, so `join` led to a page on reshaping.
- `keep(region = "West")` is shown `keep(region == "West")`. It was told only that
  `keep` has no argument called `region`.
- Text with no quotes, `region == West` or `region %in% c(West, East)`, is shown
  the quotes.
- `starts_with(...)` and `str_starts(...)` are shown god's word, as is
  `contains([product], "dge")` in the text form. They were told that there is no
  such function.
- Python's `col.revenue > 100 & col.cost < 50` is told that each comparison needs
  its own parentheses.

### Links in the book say what they lead to

- **Every link into the book uses the place's title and says whether it is a
  section, a chapter, a recipe, a part or an appendix**: "the Numbers chapter",
  where it said only "Numbers shows how". 163 links in 50 files were repaired.
- `book/check_links.R` keeps it so. It also finds a link to a section that is not
  there, and a title in italics with no link.

### How each tab writes a column

- **"Your first pipeline" explains the marks in its first example right after it**:
  `[region]` in the `run` tab, `region` in R and `col.region` in Python, a new
  column, a text value, and the sign between two steps. One sentence on the
  brackets stood further down, and the difference between R and Python further
  still. "Keeping rows" repeats the part about columns after its first example.
- "Your first pipeline" and the preface no longer say that the R and Python tabs
  differ in two things only. `TRUE` and `True` are a third.

### Largest first is `desc` in R and Python

- **`sort(descending(revenue))` is now `sort(revenue, desc = TRUE)`**, and
  `sort(col.revenue, desc = True)` in Python. `descending(revenue)` read as a
  function that works something out, and it only said which way to go. It is also
  what the sibling package gog writes: `order(revenue, desc = TRUE)`.
- **In a sort by several columns, `desc` names the ones to turn round**:
  `sort(product, revenue, desc = revenue)`, or `desc = c(product, revenue)`, a
  list in Python. `desc = TRUE` is refused there, because it does not say which
  column is meant.
- `rank` takes the same `desc`: `rank(revenue, desc = TRUE)`.
- The text form is as it was, `sort [revenue] descending`. `descending()` in R and
  Python is refused and shown the new spelling, and so are `desc(revenue)`,
  `-revenue`, `decreasing = TRUE`, `ascending=False` and `descending=True`, each
  with the reader's own columns where god can see them.

### Every step after a `sort` reads the rows in one order

- **Rows that tie on a `sort`'s keys stand in one order for every step after
  it.** Each step wrote the order again, and DuckDB could break one tie two ways,
  so from about 3,000 rows a streak could hold both kinds of row, which no order
  of the rows gives. Where the order is read more than once, the query now
  numbers the rows and ends every `ORDER BY` with that number. A sentence that
  reads the order once keeps the query it had.
- **A `sort` is kept by `keep where matching(...)`.** Where the other table was
  the larger one, DuckDB handed the rows back in another order, and a `take 5`
  after it took the wrong five.
- **Sorted groups stay sorted through an `add`.** `summarize ... by [region,
  product]` then `add ... by [region]` came back in the engine's order. So did
  the rows of a `drop_duplicates`, a `lengthen` and a `widen`.
- **An `add` that writes over the column the rows are sorted by leaves the rows
  where they were.** With a total or a rank in the same step they came back in
  the order of the new values, and a `take 1` after it took the wrong row.
- **An order lasts after a step takes its column away.** `sort [date] then pick
  [region, revenue] then add [share] as [revenue] / total([revenue]) by [region]`
  came back in the engine's order, and a `take 5` after it took the wrong five
  rows. An `add` or a `fill_missing` that wrote over the column, and a `rename`,
  did the same, and so did the groups of a `summarize`. The query now keeps the
  column under a name of its own until the last step that needs it. A word that
  reads the order is still refused there, and the message says so more exactly.
- Printed pandas leaves tied rows as they came, as printed dplyr and polars do. A
  `sort` on one column is printed with `kind="stable"`.
- Printed polars no longer repeats a `sort` after a `summarize`. With
  `descending`, the groups came back in the opposite order to the query's.
- "Sorting and taking" shows an order that outlasts its column.
- Printed dplyr, pandas and polars sort less often, because those libraries keep
  rows where they are. Printed dplyr quotes a column name with a space in it in
  `take ... by`.
- **Printed `take ... with ties` reads every key of the `sort`.** Printed polars,
  pandas and dplyr read the first key only, so after `sort [cost], [day]` a `take
  3 with ties` kept every row of the lowest cost. The query was right.
- A drawing of `take 3 with ties` says that rows tied with the last come too. It
  said "at most 3 rows".
- **`parity/ordered.py` is a new check**: every shared sentence on 400 rows and on
  245,760, with the query's row order compared to printed polars'. The comparison
  that ran before asked the query itself whether it had an order, so a query that
  lost one passed.
- A test runs every two and three steps that can follow a `sort`, more than 2,500
  sentences, and checks that each answer keeps the sort's order and holds only
  the reader's columns.
- `parity/check.py` reads several sentences at once, which takes two minutes in
  place of seven, and `parity/steady.py --part 1/3` runs a third of the corpus,
  so that three can run side by side.
- "Has a partner" shows a `sort`, a `matching` and a `take` in one sentence.

### Six things the other packages say, and god could not

- **R: a value from your session stands in a sentence by its name.** With
  `limit <- 100`, `keep(revenue > limit)` compares with 100, and
  `keep(region %in% wanted)` takes a whole vector. So does a piece of one, as
  `cfg$limit` or `wanted[1:2]`. A column of the table always comes first. god
  runs no function of yours: `Sys.Date()` is told to keep its answer in a name.
- **A rule over many columns leaves out the ones in `by`**, so
  `summarize where kind is "number" as average(value) by [year]` no longer
  refuses because `year` is a number too.
- **`total`, `average`, `smallest` and `largest` read across the columns of a
  row** when a `where` stands inside them: `total(where name starts "q")`. A
  missing value is passed over, and a row with nothing in it answers missing.
- **`percentile([x], 90)` is a new word**, in `summarize`, `add` and `rolling`.
  The share counts to 100, so `percentile([x], 0.9)` is answered with a note
  that shows `percentile([x], 90)`.
- **`to_datetime([t])` is a new word**, for text that holds a date with a time of
  day. It and `to_date` read text that is not year first when told so:
  `to_date([d], "month first")`, or `"day first"`.
- **A `pick` may have several parts, and the answer holds them in that order.**
  `pick [date], all_but [date]` puts `date` first.
- **Names can be made by a rule.** `rename as lower(name)` renames every column,
  and `rename where name starts "q" as join_text("old_", name)` some of them. A
  rule in `add` or `summarize` can name what it makes, `name "{name}_average"`,
  and so several rules can stand in one step.
- `where name in {"q1", "q3"}` and `where name is "q1"` choose columns. A name
  the table does not have is refused, with the nearest one offered.
- **A column with nothing in it takes the kind the sentence asks for.** R held one
  as yes-or-no values and pandas as text, so `lengthen`, `+` and `first_present`
  refused it beside a number.
- The book shows each of these as a live example, in the chapters on choosing
  columns, renaming, summarizing, dates, converting, missing values and one
  value per column. It gains a small table, `bookings`, of dates and times as
  text. "What this grammar does not do" now says how much of the four packages'
  own guides god can do: 262 of 323 tasks.

### Two wrong answers in the query, found on the way

- **`median` of numbers with a fixed count of decimals was rounded to that
  count.** DuckDB answered 1.1 for 1.1 and 1.2, which is 1.15.
- **`to_date("1/2/24")` answered a day in the year 1**, and a time ending in `PM`
  was read as the morning. Text whose year has two digits is refused now, with
  what to write, and `1:45 PM` is 13:45.
- Printed `to_text` of a date with a time writes the time as the query does, in
  dplyr, pandas and polars.
- A date compared with text is refused with the text made a date, in the sentence
  that was written, or told to be written year first.

### What a dplyr, tidyr, pandas or polars user writes first

- **R: a join key named inside `c()` is refused.** `by = c("buyer" = "person")`,
  dplyr's spelling, dropped `buyer` and joined `person` to `person`, so every
  row could take the wrong partner and nothing said so. `matching` did the same.
  The message shows `by = buyer == person`.
- **R: `.by`, `.keep`, `.before`, `.after` and `.groups` are refused.** `add` and
  `summarize` had made a column of each, and `.by = region` gave the whole
  table's answer. The message shows `by = region`.
- **`value` can stand inside a `when`** in `add where` and `summarize where`, so
  `total(when(value is missing, 1, otherwise 0))` counts the missing values of
  every column at once. It had been refused.
- **A step written the way another package writes it is told god's words**, with
  the reader's own columns in the example: `pick(-cost)`, `pick(starts_with("q"))`
  and `pick(a:b)`; `widen(names_from = )`, `join(on = , how = )` and
  `sort(ascending=False)`; `rename(columns = )`; `summarize(m = ("v", "mean"))`;
  polars' methods, as pandas' already were; several columns in one `sum` or
  `max`; `var`, `diff`, `quarter`, `na_if`, `cut` and a weighted mean; text
  joined with `+`; and a column's name in quotes inside `total` or `average`.
  Python had answered many of these with its own `TypeError`, which the new
  message still is.
- **The words above are named where another package's are written**: `quantile`
  is told `percentile`; `rowSums(across(...))` and `pmax` are told `total` and
  `largest` with a `where` inside; `dayfirst` is told `"day first"`; `.before`
  is told how a `pick` moves a column; and `rename(toupper)` and
  `rename(columns = str.lower)` are told `rename(upper(name))` and
  `rename(lower(name))`.
- A wrong join key is told in the reader's own language, with every key it had.
- The book counts the missing values in each column, in "One value per column".
  "The verb you know" gains a table for polars. The R and Python chapters show
  what a step in another package's spelling is told, and "What this grammar does
  not do" lists more gaps, each with its way out.

### A division by zero is missing

- **Dividing by 0 answers missing, on every engine**, as a logarithm of 0 does.
  DuckDB had answered infinity, or `NaN` for 0 over 0, and Spark stopped the
  whole query. `remainder(x, 0)` follows the same rule, and so does `power` of
  0 to a negative exponent, which is one over 0.
- The printed code says it in each library's own word: `nullif(x, 0)` in SQL and
  PySpark, `na_if(x, 0)` in dplyr, and `.replace(0, None)` or
  `.replace(0, np.nan)` in polars and pandas. A divisor written as a number that
  is not 0 is left alone, so `[revenue] / 1000` prints as before.
- "Where there is no answer", in the chapter on numbers, shows it, and the
  book's `steps` table gains a 0 to show it with.
- The parity corpus gains three sentences that divide by 0, both package suites
  test it, and `parity/grid.py` puts every function under `/`, `remainder` and
  a negative `power`. A 0 and a -0 left over by `remainder` are read there as
  one number.

### Every function in every place it can stand, and what that found

- **`remainder` beside `*`, `/` or another `remainder` answers rightly.** `2 *
  remainder([n], 7)` came back 2 for 250, where it is 10, on DuckDB and on
  Spark. The query left the remainder without parentheses. A remainder alone,
  compared, added or subtracted was always right.
- **Printed pandas keeps the `by` of a window over an expression.**
  `previous([revenue] - [cost]) by [region]` read the last row of the region
  before, and `following`, `latest` and `running_total` did the same. So did a
  group's answer in the `otherwise` of a `look_up`, which was the whole table's.
- **Printed polars and pandas no longer wrap round below nought.** polars counts
  in 32 bits with no sign and holds a month in eight, so `row_count() - 100`
  was over four billion and `month([d]) * 100` was a number unrelated to the
  month. The printed code widens the number where arithmetic follows, and is
  unchanged where none does. pandas' `rank` of a nullable column had the same
  fault.
- **`(not [ok]) is missing`, and `to_text` of a `not`, print what they say** in
  pandas, polars and PySpark. The method was called before the `~`, so the
  question asked was the opposite one. `not (not [ok])` prints as R's `!(!ok)`,
  because `!!` means something else in R.
- **A `when` or a `look_up` with nothing for some rows keeps its kind in printed
  pandas.** Its numbers can be subtracted a step later, and its dates stay dates.
- **A truth column with a hole can be joined by `and`, `or` and `not` in printed
  pandas.**
- **A column widened by a date is named `2026-01-02` in printed pandas**, where
  it was `2026-01-02 00:00:00`.
- `fill_missing` and `first_present` with a fraction run in printed pandas on a
  nullable column of whole numbers, and so does a comparison with a group's
  `first` or `last` where that value is missing.
- `look_up` of a `not` runs in printed polars.
- `largest` and `smallest` of a text, printed as dplyr, compare byte by byte as
  the query does, whatever the reader's locale.
- **`parity/grid.py` puts every function in every place it can stand**, over
  nine thousand sentences, and holds each printed program to the query. The
  Python suite fails where the engine has a function the grid does not.
- The parity corpus gains eleven everyday sentences: a doubled remainder, a
  window of a margin, a count less a number, a rank less a number, a `not` that
  is stored, a choice with no `otherwise` used a step later, a column widened by
  date, and others like them.

### Printed pandas numbers the rows of each group, and runs on nullable columns

- **Printed pandas of `row_number()` with a `by` starts again in each group.**
  It numbered the whole table and said nothing. The answers god gives were
  right; the code it printed was not.
- **Printed pandas of a `when` or a `look_up` runs on a table with a nullable
  column that has a hole**, such as the `Int64` that `god_table` and `collect`
  hand back for whole numbers. The test is closed with `.fillna(False)`, which
  needs pandas 2.2 or later.
- A rounding, a logarithm or a square root of a group's answer runs where that
  answer is missing and the column is nullable. It had stopped with "must be
  real number, not NAType".
- `row_number()` compared with a value, or asked for in a set, runs in printed
  pandas, and so does a `when` that asks about it.
- `keep where [cost] is missing` prints as `d["cost"].isna()`, without a
  conversion that did nothing.
- `parity/printed.py` runs every printed pandas program a second time, on the
  same tables held in nullable columns, and the corpus gains a `row_number()`
  with a `by`.

### A recipe for streaks, subtotals ruled out, and a printed choice that would not run

- **The cookbook answers "How long did each streak last?"**: rows in a row
  that hold the same value, numbered and collapsed to one row each. The part
  page and the verb index point to it, from `consecutive_id()`,
  `data.table::rleid()` and pandas' `(x != x.shift()).cumsum()`.
- **Subtotals and a grand total as extra rows are refused**, as in `ROLLUP`,
  `CUBE`, `GROUPING SETS` and pandas' `margins`, because the answer would hold
  two kinds of row. What this grammar does not do gives the reason and the two
  ways to say it instead: a column with `add`, or a named row with `add_rows`.
  That page no longer calls every other gap an ordinary absence.
- **Printed pandas of a `when` or a `look_up` runs where its test can be
  missing.** A test that compared a truth made by an earlier step, or a number
  `round_below` or a computed group's answer had made, stopped with "invalid
  entry 0 in condlist: should be boolean ndarray" as soon as one was missing.
  The hole is now read as no, as the query reads it.
- The verb index's three tables were each cut short by a blank line, and their
  lower rows printed as text. They are whole again, and `check_render.R` fails
  on a table broken that way.
- The parity corpus gains the streak sentence, in its three spellings.

### A review of the conversion refusal, the set advice and R's odd columns, and what it fixed

- **R reads bit64's `integer64` exactly, both ways.** A table holding one is
  read on a DuckDB connection that keeps 64-bit whole numbers whole, and an
  answer column comes back as R numbers where they hold it exactly, or as
  `integer64` where a value is past 9007199254740991. The refusal of such a
  value is gone: it refused the whole table even when the pipeline never read
  the column. The R page shows a large identifier coming back exact.
- **An R matrix column is named only when a query reads it.** A table carrying
  one the pipeline never reads answers again. A data frame inside a table is
  no longer taken for a matrix, and a list column of one kind beside a mixed
  one is no longer named with it.
- **R's `matching` advice is given only for a table.** `cfg$regions` of a list
  and `e$x` of an environment are told to write the values out, a column named
  by a variable (`stocked[[wanted]]`) is not named by the variable, and a
  missing argument, a failing promise or an active binding in a set gets
  god's refusal rather than R's error.
- **In Python, a pipeline handed to `is_in` is told to collect it first**,
  since `matching` takes a table, and the key is spelled as `col` spells it,
  so a name Python reserves reads `col['class']`. An expression on the left
  is left as dots in both languages. `col` alone in `join(by=)` and
  `matching(by=)`, and where a table goes, is named as that.
- **A line break inside the value a conversion refusal quotes is shown as
  `\n`**, and a carriage return as `\r`, so the refusal is never cut short.
  Python shows a refusal to its first line break, as R does.
- The book: converting kinds says which engines refuse alike and that the code
  god prints for other libraries does not; has a partner names pandas' `isin`;
  three sentences read more plainly.
- `parity/shuffled.py` counts a `take` after `summarize` or `lengthen` as
  settled, not as a peek, names each sentence it cannot run and why, and fails
  on a tie on file that nothing needs any more.

### An engine that will not start names its fix, and a `by` with nothing after it

- **An engine that could not be started says what to do**, in both
  languages: the one the package carries is fixed by installing the package
  again, and a build in a source tree by `cargo build --release`. Only an
  engine `GOD_CLI` named was told anything before.
- `widen ... by` with no column after it is shown `by [id]`, where it was
  shown `by [student]`, a column from the manual's own table.

### Text a conversion cannot read is refused in god's words, and a check that reads tables in another order

- **`to_number` and `to_date` of text that does not convert are refused in
  god's words, on every engine.** The refusal names the conversion in the
  language you wrote, quotes the value, and says what to write instead:
  `digits_of` for a number, a date written year first. It had stopped in
  DuckDB's words ("Conversion Error: Could not convert string ..."), and
  Spark without ANSI mode answered a missing value instead. A missing value
  still converts to a missing value. Converting kinds shows the refusal and
  `digits_of` beside it; the cookbook and the refusals chapter say so.
- **A whole table handed to a set is pointed at `matching`.** In Python,
  `col.region.is_in(stocked)` read the table as its column names and kept no
  row, without a word; it is refused now. In R, `region %in% stocked` and
  dplyr's `region %in% stocked$region` are told
  `keep(matching(stocked, by = region))`, with the key spelled
  `region == area` where the two names differ, and `!matching` for the rows
  with none. Has a partner shows it.
- **R hands bit64's `integer64` columns over as the numbers they hold.**
  DuckDB had read their bits as doubles, so `1` arrived as 4.9e-324 and
  `keep(id == 1)` kept nothing. A value past 9007199254740991, which a
  double would round, is refused and told to convert the column to text.
  The R page shows both. `bit64` joins the package's suggested packages.
- An R matrix column, and a list column whose values mix kinds, are refused
  naming the column, where DuckDB had said `std::exception` or told the reader
  to reconnect with `array = "matrix"`.
- `col` alone, where a column or a value goes, is named as that in Python,
  rather than as the class of the object.
- `parity/shuffled.py` runs every `run(...)` in the book, and the corpus on
  both fixtures, on tables stored reversed and shuffled, and fails on an
  answer whose values move. A `take` with no `sort` before it is allowed to
  move, and each tie the book shows on purpose is listed with its rows. It
  found the cookbook's top-five recipe cutting through two sales of 150, and
  the recipe now says so.
- The Rust check that Spark's dialect writes no double-quoted name reads past
  text values, and exercises a conversion of text.
- The engine's tests run on DuckDB 2.0.1, the version the packages meet on
  CI, where they had run on 1.5.5.

### A factor sorts as text, and the review's last four items

- **An R factor and a pandas or polars categorical are read as the values
  they hold, in both languages.** DuckDB had sorted an R factor by its
  levels, so `sort`, `smallest`, `rank`, `join_rows` and the order of a
  `summarize`'s groups followed the levels in R and the letters in Python. A
  pandas categorical followed its categories or its letters depending on
  whether another column of the frame was pandas' text type. Now every one is
  sorted as text and comes back as plain values; the table you hold keeps its
  levels. The two language pages show it.
- A pandas categorical of numbers is a number to the grammar, and a polars
  categorical is text, so `* 2` works on the first and `kind is "text"` finds
  the second. They had been text and unknown.
- An engine built before `--language` is asked again without it, so its
  verbs still answer and its refusals arrive in the text form. It had refused
  every verb with an option the reader never wrote.
- Python's printer refuses a table held by one of god's own names, such as
  `total` or `col`, because the printed code would call the table where
  god's word was meant. A test gathers every name the printer writes across
  the corpus and checks each is refused.
- `following([x], 1)`, `-0` and `-0.0` come back in Python's spelling as
  `following([x])`, `0` and `0.0`, the same values; the printer's notes and
  `parity/spelled.py` say so.
- **Rows that tie on every key of a `sort` are left to you, and the book now
  says so wherever its examples meet one.** The `first`/`last` example in
  summarizing by group sorts by `[date]` too, since East has two sales of
  200; the design laws name `first`, `last` and `join_rows` beside `take`;
  and the `take_last` examples, the top-one-per-group recipe and `join_rows`
  after a `sort` each say where a tie falls and how a second key settles it.

### A review of `join_rows`'s order and the respelled refusals, and what it fixed

**Four readers went over the two changes below, and what they found is
fixed here.**

- **`join_rows` no longer reads an order that is gone.** After a step that
  makes rows of its own, such as `add_rows`, `drop_duplicates`, a
  `summarize`, `widen` or `lengthen`, an earlier `sort` no longer decides
  the order of the values; they are joined in their own order. It had gone
  on using the old sort on every target.
- The text chapter shows it: a `sort`, then a `summarize` that makes rows of
  its own, then `join_rows`, whose values come in their own order.
- `join_rows` after a `sort` and two joins is refused as it is after one.
- `join_rows` after a `sort` by its own group's column is refused, because
  that sort orders nothing inside a group.
- In pandas' printed code, a grouped `add` whose `when` holds a summary now
  keeps its group.
- **More of a refusal is in your language.** The refusals `widen` raises as
  the query runs, and the notes and refusals in a drawing, are respelled.
  So are an operator named on its own (`or` is `|`, `is` is `==`, `starts`
  is `startsWith` in R), an example with a gap written `...`, and a question
  about a column's name.
- **What you wrote is quoted back as you wrote it.** A missing column called
  `1-2` is no longer shown as `1 - 2`, and a value with a `by` is no longer
  shown without its group.
- Five messages were reworded so they hold in every language: two that said
  "in brackets", the three about `grepl`, which now quote the pattern as text
  and show each test whole, the one about two names differing only in case,
  and the note for a `widen` with no `by`, which now shows your whole step.
- The R and Python printers refuse four sentences they had written as a
  different one: a comparison with `missing`, which both read back as the
  test `is missing`; a decimal past the 15 significant digits R reads
  exactly; a column called `value` used as a `rank` or `matching` key inside
  R's `where(...)`; and, in Python, a table whose name starts with `_`.
  `parity/spelled.py` holds a sentence for each.
- R's package now quotes a column name that begins or ends with a no-break
  space or other Unicode space, as the engine trims it. It had gone out bare
  and named another column.

### A refusal shows its fix in the language you wrote

**A refusal from R's verbs now shows what to write instead in R, and one from
Python's in Python.** It had shown every example in the text form, so a reader
who wrote `sales |> summarize(f = first(product))` was told `then sort [when]
then summarize [f] as first([product])` and had to translate it back. Now
they are told `|> sort(when) |> summarize(f = first(product))`, and a Python
reader `>> sort(col.when) >> summarize(f = first(col.product))`.

- The engine does the respelling, from a flag each package passes:
  `god-cli --language r` or `--language python`. A sentence handed to `run`
  in the text form is answered in the text form, as before.
- What is respelled is an example that reads whole: steps, a pipeline, a
  value, a value with its name, a column, a question about a column's name,
  and an operator named on its own. A word of the grammar, a fragment, and
  the caret line under the message stay in the text form, because the caret
  points into the sentence the verbs built.
- The engine can now write a sentence as R and as Python write it
  (`god-core/src/spelling.rs`). It is held to the parity corpus line by line,
  and `parity/spelled.py` hands each spelling to its package and checks that
  the package builds the sentence it came from.
- Two messages were reworded so they hold in every language. A name in quotes
  "is written in quotes", where it had said "inside the bracket", which R and
  Python do not use. `grepl` "reads a pattern, and the grammar reads none",
  where it had said there is no function called `grepl`, which R's own
  spelling of the fix then used.
- The book says so on the R and Python pages and in the refusals chapter, and
  three passages that quoted a refusal's example in the text form now describe
  it in words that hold in either tab.

### With no sort, `join_rows` joins the values in their own order

**`join_rows` with no `sort` before it now puts each group's values in the
order `sort` would put them in.** It had joined them in the order the engine
read the rows, which on a large table changed from run to run, so the same
sentence gave a different text each time. After a `sort`, the values follow
the sort, as before.

- Every target agrees: the DuckDB and Spark queries, and the printed dplyr,
  pandas, polars and PySpark. dplyr sorts with `method = "radix"`, which
  compares text the way the engines do rather than by the locale.
- A `join_rows` after a `join` is asked for a `sort` only when a `sort` came
  before the join. With none, the values' own order is one the join cannot
  change, so the sentence is accepted.
- `parity/steady.py` drops its list of sentences allowed to read the rows as
  they come. It held one, and that sentence is now steady.
- The book's text chapter shows both orders, and the phrasebook rows say
  "in the values' own order or a `sort`'s".

### A check that an answer does not move with the order rows are read in

**`parity/steady.py` runs the corpus at a size DuckDB reads in parallel.**
Seven rows sit in one row group and reach every aggregate in the order they
were written, so a query that leans on an order nobody set answers rightly
on the fixtures and wrongly on a real table. The check repeats `sales` past
two row groups, runs each sentence on one thread and then three times on
several, and fails on any sentence whose answer moves. Run on both fixtures:
350 steady, none moved.

- A sentence that moves on a tie in the data, or because the grammar lets it
  read the rows as they come, is listed in the file with its reason.
- A sentence whose answer grows with the square of the table is measured at
  two small sizes first and named rather than run.
- Each query may use two gigabytes and a minute. A query that will not stop
  stops the check, naming the sentence.
- About five minutes, so it is in neither suite. `CONTRIBUTING.md` lists it
  beside the other parity checks.

### A second review of the day's work, and what it found

**An order nobody set is refused wherever it hid.** Each of these answered
whatever order the engine met the rows in:

- a `widen` after a sort by a column its unsaid `by` holds;
- a value made with `where name ...` (`first(value)`, `running_total(value)`,
  `previous(value)`), which the order rules did not read;
- an `add` or `fill_missing` that writes over a sort's column, and an
  `add_combinations`, which puts its new rows in an order of its own: the
  refusal names the step that lost the order;
- an ungrouped `first` or `last`, and `join_rows`, after a sort whose order a
  later step lost. With no sort anywhere they read the rows as they come, as
  before.

**Messages:**

- A sort by a group's own columns is refused under the `sort`, and its example
  keeps the reader's `descending` and `missing first`.
- A misspelled column is told before it.
- A group of one row is no longer refused there.
- `sort -[revenue, cost]`, `sort -[revenue] descending` and
  `sort desc([revenue], missing)` are shown the `sort` that works.
- `sort all_but` and `drop_missing all_but` are refused under the word.
- `summarize where ... as value` is told to wrap `value`, not one column.
- Values named like a `by` column are each given a name new to the step.
- A `widen` whose `giving` names cannot come from a date column is refused,
  where it failed in DuckDB.

**The query and the printed code:**

- `join_rows` after a sort is one ordered aggregate, in both SQL dialects and
  printed PySpark. Worked out as a window, it had grown with the square of a
  group's size: 4M rows took 343 s, and take 0.14 s.
- A column the table already has is never taken for one the query makes for
  itself, `__god_row` and its kind, and a table named like `step1` is never
  taken for a step of the query. Each had answered wrongly without a word.
- One `add` that remakes a column and reads it again reads it as it arrived,
  in pandas, PySpark and dplyr, as the query does.
- Printed PySpark reads a name holding a dot, printed polars no longer sorts
  by a column a `pick` took away, and printed PySpark's `lengthen` with a
  pattern runs on Spark 4.3.
- Printed dplyr names a `widen`'s columns from a 64-bit integer column, and
  every printer names them from a truth column as the query does: `true` and
  `false`.
- `missing` in a `widen` fills a cell whose values are all missing, in dplyr,
  and fills only the new columns, in polars and PySpark.
- A grouped `take` on a table 60,000 columns wide is written in 0.05 s, where
  it took 2 s.

**R:**

- `NA_character_` is `missing`, not the text `"NA"`. It had filled rows with
  "NA" in a `when` or a `fill_missing`, and in a set had kept the row reading
  "NA" and dropped the hole.
- A column an earlier step made stays a column in `add_combinations`, though a
  data frame of its name is in reach (`datasets::women`).
- `drop_duplicates(region, .keep_all = TRUE)` is told what the verb keeps,
  rather than to name its columns.
- A leading comma in `add` or `summarize`, and a trailing one inside a
  function, are told as an empty place.

**Python:**

- An index level named like a column is read only where it holds that
  column's values, and an unnamed level only where it holds row positions.
  Otherwise the index was lost without a word.
- `keep(n > 3)` with `n` a Python value is refused, as `keep(n == 3)` was. It
  had kept every row or none.
- `drop_duplicates(subset=..., keep="first")` reaches the grammar's own
  refusal, which names the route that keeps one row per group. `keep=False` is
  told nothing in the grammar drops every copy. A list of columns given
  positionally is refused, as `pick` refuses one, and `subset=` takes a pandas
  `Index`.
- `logging` and other libraries that format with `%` no longer put invisible
  marks around a column's text. A format spec on `str(col.x)` is kept.
- A `np.datetime64` finer than a nanosecond is read, and a length of time is
  refused by name. Printing `str(col.x)` at exit no longer raises.
- The examples for Python's `if`/`else` on a column, and for an f-string, show
  dots where they cannot name the reader's whole value. They had shown a
  value without its `+ unit`, its `.upper()` or its format.

### A `widen`'s columns come in the order of their values

- **Without `giving`, the new columns come in the order of the values they
  are named from**: a number as a number, `wk1, wk2, wk10`, where the
  query put them in the order of the names as text, `wk1, wk10, wk2`, even
  for a bare number column. A name from two columns follows the first, then
  the second. dplyr already gave this order; pandas, polars and PySpark
  print code that gives it too, and printed dplyr names 100000 `100000`,
  not `1e+05`.
- Printed PySpark fills a count `widen` whose column name holds a dot, such
  as `wk2.5`, where Spark read the dot as a field and refused.
- The chapter on `widen` shows the order on the book's `sales`, and the
  corpus has two `widen`s without `giving`, so parity compares the order in
  every printer.

### The review's logged items, taken

- **A misspelled column is told before the want of a sort in every step**,
  `take ... by`, `with ties`, `take_last` and the windows as well as `first`
  and `last` by a group.
- **A sort by a group's own columns orders nothing inside a group**, so
  `sort [region] then take 1 by [region]`, and the same before `first`,
  `last` or a window by `[region]`, is refused with a sort that does:
  `sort [region], [ordered_on]`. It was accepted, and took whichever row the
  engine met first.
- **A group of one row has a first row without a sort**: `first` and `last`
  after a `summarize` by the same columns, or of a group's own column, are
  read.
- `drop_missing all_but [cost]` and `sort all_but [cost]` are refused with
  the table's other columns as the example, where the parser had shown
  `drop_missing [revenue, cost]` and `sort [cost]`, the column left out.
- `sort -[revenue]` and `sort desc([revenue], [cost])` are told the other
  direction in full, every column of it.
- A `summarize` value named like its `by` column is told so, with a name of
  its own to paste; it was told the two names differ only in case.
- `widen name [year] ... giving [y2002]` on a column of numbers is told to
  write the text in the name, `name "y{year}"`, where it was DuckDB's
  conversion error.
- `widen`'s `missing` is told its own message, not the want of a sort.
- The engine's own text form writes an argument without a pair of its own,
  `round_below([revenue] / 7)`, as both bindings write it.
- **The printed dplyr, pandas, polars and PySpark keep a `widen` name's own
  text**, `wk1` for `name "wk{week}"`, and name a number column's cells `1`
  rather than `1.0`; pandas and polars write names in parts that run. The
  corpus has a prefixed `widen`.
- **Printed PySpark follows a `sort` into `first`, `last` and `join_rows`**,
  as a window carrying the sort's keys, where `orderBy` then `groupBy` gave
  a wrong value in every group on a cluster. It also stops restating a sort
  whose column is gone, which Spark refused.
- **R**: `add_combinations(products)`, given a table, is told `add_rows`, as
  Python is; a trailing comma in `summarize` or `add` is an empty place, as
  in every other verb; a missing date or time spliced in with `bquote` is
  `missing`.
- **Python**: an f-string or `%` text made from a column is refused with a
  `join_text` example in Python, `join_text("Total: ", col.revenue * 2)`,
  where the example mixed in the grammar's brackets and `%` slipped through;
  `drop_duplicates(subset=[...])`, pandas' spelling, reaches the engine's
  message, and `keep=` is refused by name; a pandas `Timestamp` or a numpy
  day at midnight is a date, `to_date("2026-01-15")`, and `NaT` is
  `missing`; a nanosecond numpy date is no longer written as a number;
  `keep(n == 3)`, `while` and `assert` are told what Python did; `all_but`
  and `descending` read as code in a message; a pipeline or a verb handed
  where a column goes is named, where the pipeline was run to print its
  rows into the message; a note under VS Code's REPL names the reader's
  line.
- The Python chapter says how to keep god's notes after
  `warnings.filterwarnings("ignore")`.

### What a review of the reading's fixes found

- **`first`, `last` and `join_rows` after a `sort` follow it on a large
  table.** In a `summarize`, by a group or not, and in a `widen`'s value, they
  read each group in the order the engine happened to meet its rows. DuckDB
  kept the sort only within one row group, 122,880 rows, so `sort [k] then
  summarize [f] as first([revenue]) by [region]` gave a wrong value in every
  group of a 125,000-row table. Such a value is now worked out as a window
  carrying the sort's keys, as `add ... by` always was, and the groups
  collapsed after. Checked on DuckDB and Spark at 200,000 rows, and tested at
  that size.
- **A `sort` whose column a later `pick` or `rename` takes away orders
  nothing after it.** A step that needs the order, such as `take ... by`,
  `row_number()` or `first` by a group, is refused, and the message says
  which step took the column away. A step that does not need it no longer
  asks the engine for the missing column: `sort [date] then pick [region,
  revenue] then add ... by [region]`, and `sort [date] then summarize ...
  then add [s] as [t] / total([t])`, were DuckDB's "column not found".
- **A bare column in `summarize` is offered a wrap that fits its kind**:
  `[product] as largest([product])` for text or a date, where `total` was
  offered and refused when pasted. The `add ... by` it suggests is the
  reader's own other values, not a total of the bare column.
- **A misspelled column is told before the want of a `sort`**, in a
  `summarize` or `add` with `first` by a group.
- **`widen name "wk{week}"` keeps its `wk`** when `giving` does not list the
  columns; they were named `1` and `2`.
- **R**: magrittr's `%>%` names your table only when the verb was handed that
  table: after a `subset` or `head`, the sentence writes `table`, as `|>`
  does, where it named the table the pipe began with and lost the step (and
  `head(2) %>% add_rows(sales)` was refused as reading two tables of one
  name). A function's argument is written without its outer parentheses by
  Python's rule, so `when(startsWith(...))`, `endsWith`, `grepl` and
  `where_any` write what Python writes. `drop_duplicates("region")` writes
  `[region]`, and `.keep_all` is refused as `pick` refuses it. `!(!x)` is two
  `not`s again, not rlang's `!!`.
- **Python**: a frame whose index is also a column, as `set_index("region",
  drop=False)` makes, is read, where it was refused and told a
  `reset_index()` that pandas then refused. Under IPython 8 a note names the
  cell, not the `decorator` package. The ternary's two values are named
  where it ends a script, a notebook statement or a `return`, on Python 3.10
  to 3.14, and left as dots where the two are the same. `drop_duplicates`
  given a list reaches the engine's message, and a bare `col.x` in
  `summarize` is written `[x]`, as R writes it, so the engine's message
  speaks in both languages.
- The R and Python chapters say what the two binding fixes change: a frame
  indexed by a column it keeps, and a `%>%` after a step that is not god's.

### The magrittr notice is said once

- **R**: god's notice that magrittr, attached after it, takes `add` is set
  once however many times god is attached, and a detach takes it away. It
  was added again at every attach, so detaching god and attaching it again
  said the notice twice. Tested in the R suite, beside another package's
  hook on the same event, which is left where it was.

### What the book's reading left open, closed

- **`first` and `last` of each group need a `sort` before them**, as `take
  ... by` does: in a `summarize` or an `add` with a `by`, and in a `widen`,
  each group has no first row until something says what order the rows are
  in, and the engines do not promise one. The refusal names the table's date
  column. Ungrouped, and of a constant such as `first(missing)`, they answer
  as before. A bare column in a `summarize` is offered `largest` and
  `smallest` first, and `first` "after a `sort`".
- **`widen` names a column from a number whole**: a `[year]` made the columns
  `2002.0` in R, which holds a year as a double, and `2002` in Python. Both
  now write `2002`.
- **A column kept as it is in a `summarize`**, `summarize [revenue], [t] as
  total([revenue]) by [region]`, is told which of its values the row keeps
  and that every row with its group's total beside it is `add [t] as
  total([revenue]) by [region]`. A `by` column named there is told it is in
  the answer already.
- **`widen` without `giving` names the column its names come from** in place
  of `giving [q1, q2, q3]` alone, here and for Spark.
- **A value computed along the rows inside a function** is told with the
  reader's own value: "`rolling(average([revenue]), 3)` is computed along the
  rows, so it has to be a column of its own before `round_to(...)` can use
  it".
- **An empty value read as a column**, R's `otherwise = missing`, is told
  that the text form writes it `missing`, R `NA` and Python `None`.
- **A quoted name followed by more text** says that a name needing quotes and
  holding a `"` cannot be written in a bracket, and to rename it; a binding
  writing one met the bare syntax message.
- `drop_duplicates [region]`'s message says what `[when]` stands for, and the
  message for two rows wanting one cell offers `value first(...)` "after a
  `sort`".
- **R**: a refusal is a condition of class `god_error`, which `tryCatch(...,
  god_error = )` catches; a `Date` R holds is written `to_date("2026-01-15")`,
  and a date with a time of day is refused, naming the day; `!!limit` is told
  `bquote` instead of being read as two `not`s; magrittr's `%>%` names the
  table (it was `_`); `drop_duplicates(region)`, `summarize(revenue, ...)` and
  `otherwise = missing` reach the engine's messages instead of R's own;
  a function's argument is written without its operator's parentheses,
  `round_below([revenue] / 7)`; R's arithmetic on a pipeline is refused, and
  magrittr attached after god says that its `add`, which is R's `+`, now
  stands in front of god's; the message for a text value holding a double
  quote no longer says "cannot yet".
- **Python**: a note is a warning of god's own kind, `GodNote`, which
  `warnings.simplefilter("ignore", GodNote)` hides; it was printed, twice in
  a notebook, which asked a pipeline for two views and ran it for each, and
  not at all in a rendered page. A notebook now shows a pipeline, or its
  refusal, once. `"large" if col.revenue > 150 else "small"` is told `when`,
  with the reader's question and both values. A `datetime.date` is written
  `to_date("2026-01-15")`, and a `datetime` is refused, naming the day; `NaT`
  is `missing`. A frame whose index holds data, a named index or several
  levels, is refused, naming `reset_index()` on the reader's own variable; an
  unnamed index is row positions and is left behind as before.
  `drop_duplicates(col.region)` reaches the engine's message instead of a
  `TypeError`. `keep(sales.cost is None)` and `sales["cost"]` are told
  `col.cost.is_missing()` rather than dots. A function's argument is written
  without its operator's parentheses, as in R. The message for a text value
  holding a double quote no longer says "cannot yet".
- The parity corpus's one grouped `first` gained the `sort` it now needs, in
  all three spellings.
- The book's R and Python chapters say what changed: `god_error`, a `Date`
  and `!!` in R; `GodNote`, dates, the ternary and the index in Python; and
  `summarizing-by-group` says `first` by a group needs its sort.

### Three wrong answers that came without a word, now refused

- **R's `grepl` reads a regular expression**, and was read as `contains`,
  which reads text as itself: `grepl("^W", product)` kept no rows, and
  `ignore.case = TRUE` was dropped. A `grepl` is now read as `contains` only
  where the two mean the same, the pattern being plain text or `fixed =
  TRUE`. Any other is refused, and the message names the test the pattern
  means: `^W` is `[product] starts "W"`, `t$` is `ends`, `^W|^G` is two
  `starts` joined by `or`, and `ignore.case` is `lower(...)`. A pattern that
  needs more says the grammar reads no patterns. stringr's `str_detect` is
  told the same way.
- **Python's `str(col.x)`, an f-string with a column, and text joined to one
  with `+`** were the text `"[x]"`, kept as a value. Each is refused, naming
  `to_text(col.x)` for one column, or `join_text(col.region, "-",
  col.product)` with the reader's own pieces.
- **A column of another package compared in a Python `keep`**, such as gog's
  `gog.col.region == "West"`, handed `keep` Python's own `False`, which kept
  no rows (`!=` kept every row). It is refused, naming god's `col`.

### Messages that pointed the wrong way

- `sort [revenue] desc`, `DESC` and `desc([revenue])` were told a `then` is
  missing, or to write `sort [desc]`; each now shows `sort [revenue]
  descending`. `asc` is told what `ascending` is told. In R,
  `sort(desc(revenue))` and `sort(-revenue)` are shown god's spelling, and so is
  Python's `sort(-col.revenue)`.
- `sort all_but [cost]` was told `sort [when]`, and `drop_missing all_but
  [cost]` that a `then` is missing. Each now says what the verb takes.
- `look_up` with a question as a value, `look_up([region], [revenue] > 100,
  ...)`, was shown a `when` the engine refuses; it now shows `when([revenue]
  > 100, ...)`.
- An unsorted `latest`, `previous`, `following`, `running_total` or `rolling`
  no longer ends on a sentence about `rank`, which is `row_number`'s
  neighbour and answers another question.
- R's `if (...) ... else ...` was given the whole word list; it is told
  `when`, with the reader's question and answers. R's `trimws` is told
  `trim`.
- `otherwise missing` was described as dropping values; it leaves them
  empty, and no row is dropped.
- The message for `to_whole` no longer speaks of what the grammar used to
  have.
- "Worked out" is gone from every message, as it is from the book:
  "computed" in its place.
- Python's `.str` refusal names the text tests, `.starts`, `.ends` and
  `.contains`, beside the functions; Python's `add_combinations` handed a
  table names `add_rows`, as the text form's does.
- `god-cli --help` says `--needs` prints every table a pipeline reads, and
  shows how `--columns` describes a second table, with an example of a
  `join`.

### Seven decisions on the book's words

- A refused spelling is no longer said to be "told" the grammar's word: the
  refusal *names* it.
- "Place" is a rank's; rounding says "decimal places" everywhere.
- The chapter "Saying what something is" is now "Converting kinds", which is
  what every link to it already said.
- "Tied" replaces "level" for rows that share a value.
- "The checker" is not used before How it works introduces it.
- The chapter "Every refusal is the grammar's" is now "Where every refusal
  comes from"; the law keeps its name.
- The shape part's "same facts, either shape" is called a fact of the part,
  not a law, and is tied to the law it rests on, *say the subject*.
- The drawing of the machine lists `god` among the targets that print.

### The book, grown by four pieces and read again

- **Two more cookbook pages**: "How do the groups compare?" (several measures
  per group, the groups above a threshold, each row against its group, the
  groups ranked, the change per group between two years) and "How do you
  shape a table for a report?" (one row per thing, a grid of totals, what
  goes in an empty cell, one row per value, rounded numbers, the columns in
  order with plain names). Each ends on a refusal, in both languages, and
  the part page's table links every recipe.
- **A part on the two languages**, with a chapter for R and one for Python:
  the pipe, how a column is named, how values, operators and the language's
  own functions reach the grammar, the names god shares with other packages,
  where a table comes from, refusals, the written sentence, and installing.
  The former appendix "The two languages" is now "The two languages, side by
  side": two tables, the first checked against both packages whenever the
  book is built.
- **An appendix of the book's tables**: each table, its columns with their
  kinds and its number of rows, read from the data files when the page is
  built, with the pages that use each of the smaller tables.
- **A card of the sixteen verbs** in the vocabulary appendix: each verb as
  one step in the text form, R and Python. The build stops if a spelling no
  longer writes its text form, or if a verb is missing from the card.
- **Every page was read for clarity and checked against the engine**, in
  both languages. Among what the reading corrected: two pages saying that
  `summarize` leaves its rows unordered (it orders the groups by their `by`,
  and the chapter teaching it now says so); R's refusals called a
  `GodError`; a `row_number` example
  that left a tie for the engine to settle, on the page that refuses an
  unsorted `row_number` for that reason; a quoted refusal listing columns
  the table does not have; `by` and `color` said to mean the same in god
  and gog; a query for the wrong engine said to run silently; and several
  "One verb away" variations that were refused, or changed nothing, when
  followed.
- **The vocabulary card now runs every row**, so a spelling the engine
  refuses stops the build. The index of names from other tools gained `in`,
  `is missing`, `starts`, `ends`, `contains`, `pick where ... kind`, `any`
  and `every`, and `slice_max()` now points at `take ... with ties`.
- **Plainer words across the book**: "without a word", "the way out", "than
  it looks", "the right way round", "worked out", "famously", "lean on" and
  "runs out" are gone, and the prose check now refuses them and a dozen
  more. "A bar" became "a threshold" in the cookbook, the column `dearest`
  became `costliest`, and a few headings now name what their section does,
  such as "The tests read text literally".

### Two messages that pointed the wrong way

- **A refusal asking for a `sort` names a column the table has.** Every such
  message wrote `sort [when]`, a column no table has. It now names the
  table's first date, or else a column named for a time, such as `year` or
  `date`, so the example can be pasted as it stands. Where no column says it
  holds the time, `[when]` stays and the message says what it stands for.
  This covers `previous`, `following`, `running_total`, `rolling`,
  `row_number`, `take ... by`, `take_last`, `with ties`, the order after a
  join, and filling down with `latest`.
- **`fill_missing` with a column and no value is told its own shape.** R's
  `fill_missing(revenue)` was given the message for `add`, whose example
  makes a new column, and Python's `fill_missing(col.revenue)` was Python's
  own `TypeError`. Both now say `fill_missing(revenue = 0)`, with the
  reader's column.

### The cookbook, from two pages to five

- **Three recipe pages**, by the question: "How did it change over time?" (a
  total per month, a running total, the change since the period before, a
  moving average, the days between one row and the next), "What does the
  other table know?" (a column from another table, a total per maker, a key
  with another name, the rows with and without a partner, a second batch of
  rows) and "Is the table clean enough to use?" (stray spaces, a number inside
  text, holes, repeated rows, unhelpful names). Each ends on a refusal, in
  both languages.
- **The part page opens with a table from what you want to where to start**,
  every row a link to a recipe or to the chapter that owns it, and the
  existing recipes have anchors so it can link to them. Its prose was
  rewritten in plainer words, and it now names the `run` tab.
- "Never heard of", said of a table, is gone from three chapters, and "read
  the direction twice" from one; both say what they mean now.
- **Four book guards fail when they find no chapters.** `check_prose.R`,
  `check_grammar.R`, `check_counts.R` and `check_vocabulary.R` printed PASS
  over nothing when run from `book/`; they now stop and say to run them from
  the repository root, as `check_tabs.R` already did.

### The host's own spellings for remainder, whole division and pandas' methods

- **R's `%%` and `%/%`, and Python's `%` and `//`, are read** as `remainder`
  and as `round_below` of a division. R refused them as a `%` the grammar did
  not have, and Python raised its own `TypeError`. They answer as R and Python
  do, a negative number included. numpy's `np.mod` and `np.floor_divide` are
  read the same way.
- **pandas' methods written on a column are told the grammar's word.**
  `col.revenue.mean()`, `.round(1)`, `.fillna(0)`, `.shift()`, `.isin([...])`,
  `.astype(str)` and fifteen others were Python's `AttributeError`. Each is
  refused now with the reader's own call written in the grammar's word.
  `.str` and `.dt` are told the words for text and for dates.
- **A conversion that keeps a time of day is told what `to_date` drops.**
  `pd.to_datetime`, `as.POSIXct`, `ymd_hms` and `as_datetime` are told
  `to_date` and that a time for `hour` is converted above the pipeline. R's
  `is.na`, written in the text form, is told `is missing`.
- **PySpark's printed `remainder` takes the divisor's sign.** It printed
  `F.pmod`, which keeps the dividend's sign when the divisor is negative, so
  `remainder(100, -7)` printed 2 where the query answers -5. It now prints the
  floored arithmetic the SQL uses. The corpus gained a sentence that divides
  by a negative number, which is the one that found it.
- The book shows the operators answering, in the chapter on adding a column,
  and a pandas method refused, in the chapter on numbers.

### The book, read again against everything since 0.2.3

- **A chapter on numbers**, in the part on values between converting kinds
  and dates: `round_to` to places and to hundreds, the three roundings side by
  side, `absolute`, `power` and `square_root`, `log`, the rows where a root or
  a logarithm has no answer, and the spellings each language reads or is told.
  The sections on `round_to` and on powers, roots and logarithms moved there
  from the chapter on adding a column.
- **The chapter on missing values asks whether a value is missing**, with
  `is missing`, `is.na` and `.is_missing()`, and shows Python's `is None`
  refused.
- **The index from dplyr, pandas and SQL names every word.** Twenty-four had
  no row, among them `mean`, `sum`, `n()`, `str_trim`, `as.numeric`, `year()`
  and `%%`. `round`, `abs`, `sqrt`, a power and `log` now lead to the new
  chapter, and `if_else` and `ifelse` sit beside `case_when`.
- **Pages the changes had made untrue are corrected.** Python's pipeline
  refuses a table's questions before `collect`, in the chapter that said
  Python needed no guard. The dialects differ in twelve ways, `days_between`
  and `days_after` among them. `add_rows`'s message shows the steps that make
  the tables match. The date vocabulary's summary names the two counts of days,
  the scalar shelf names arithmetic and text by position, and a square has a
  word. Python's `in`, `not in` and `is None` are said to be refused where the
  book lists the operators, R's spellings for numbers are listed, `mean` is
  shown refused and told `average` in the chapter on summarizing, and `ifelse`
  and `case_when` are said to be told `when`. Text that holds a number points
  to `digits_of`, the coverage page writes a variance and a weighted mean, and
  the README says an R that installs from source needs Rust.

### Eleven everyday functions

- **Numbers:** `round_to([x], 2)` rounds to so many places, and a negative
  count to tens, hundreds and on. A half goes away from zero, so 2.5 is 3 and
  -2.5 is -3, the same on every engine and in every printed program, where R's
  and Python's own `round` take a half to the even neighbour. `absolute`,
  `square_root`, `power([x], 2)` and `log([x])` or `log([x], 10)` join it; a
  square root of a negative, and a logarithm of nought or less, are missing.
  R reads its own `abs`, `sqrt`, `^` and `log(x, base = )` as these words, and
  Python its `abs()` and `**`. This reverses the August
  refusals of `round`, a power and a logarithm for ease of use.
- **Dates:** `days_between([start], [end])` counts whole days, end minus
  start, and `days_after([date], 30)` moves a date on, or back with a negative
  count.
- **Text by position:** `first_characters([x], 3)`, `last_characters([x], 3)`
  and `characters_from([x], 2)` or `characters_from([x], 2, 3)`, counting from
  1, and `digits_of([x])`, the first number written in text, commas taken out
  and no sign read: `digits_of("Order 1,204")` is 1204. A regular expression
  stays refused.
- **Another library's function name is told god's word**, with the reader's
  own first argument: `mean([revenue])` is told `average([revenue])`, where it
  was offered nothing but the grammar's list, and `round`, `abs`, `log10`,
  `substr`, `datediff` and some sixty more the same. The reader's own number comes too wherever the
  libraries agree on what it means: `round([revenue], 1)` is told
  `round_to([revenue], 1)`, a bare `round` `round_to([revenue], 0)`, and
  `pow`, `left` and `right` keep their exponent and count. Python's `round` of
  a column is told `round_to` with the reader's column and places,
  `round_to(col.revenue, 1)`.
- **The corpus holds eight more sentences**, 163 to 170. The chapters on adding
  a column, dates and tidying text show the new words, the index from dplyr,
  pandas and SQL names them, and the README lists them. The two-engine check
  compares numbers at twelve significant digits, since DuckDB's and Spark's
  `log2(100)` differ in the seventeenth.

### What the twenty-fourth test round found

- **Python's `is` is read the same at the foot of a long script as at its
  top.** Python writes an extra step before any instruction whose argument
  passes 255, and the binding now reads past it everywhere. On Python 3.10,
  at the foot of a 40-line report, `keep(col.cost is None or col.revenue >
  400)` kept the one row above 400 and dropped the row whose `cost` is
  missing, without a word, and the same `and` was told without its `&`. From
  Python 3.12, after a hundred or so names, `keep(sales.cost is None)` kept
  no rows. Each is now refused as at the top. So is an `is` joined by `or`
  or `and` to a long right side, and god's column far down a long function
  is told by its own spelling, `col.cost.is_missing()`. A setting of the
  reader's own, far down, still answers.

### What the twenty-third test round found

- **Python's `is` is refused only where it asked about a column**: god's
  `col`, a column expression kept in a name, a dict or an attribute, one god's
  own functions made, or a column of the reader's own table, `sales.cost`. A
  setting kept in a dict, read by `.get`, two attributes deep or in a list
  answers again as Python's own truth, and so does anything else the binding
  does not read as a column: `keep(opts["limit"] is None or col.revenue > opts["limit"])` keeps
  the rows above the limit, and `add(capped=opts["limit"] is not None)` is a
  column of `True`, where each was refused as an `is` of a column, with an
  example that, pasted, was Python's `AttributeError`.
- **On Python 3.13 and 3.14, a name a function loads beside another is read
  for what it holds**: `table(sales, strict=sales is not None) >>
  add(always=True)` in a function answers, as at a module's top level.
- **An `and` or `or` handed to another call is not the verb's**:
  `load(path, fresh=cache.get("sales") is None or force) >> keep(…)`
  answers, where the `keep` was refused for the loader's option.
- **The words for `and` and `or` say each side goes in parentheses**, since
  Python's `&` binds before `>`; and `(col.cost is None and …) or …` is read
  on Python 3.10 and 3.11 as on 3.12 to 3.14, where it kept other rows
  without a word.

### What the twenty-second test round found

- **Python's `is None` is read wherever god is handed the truth it made**, not
  only where a verb is handed it whole. `(col.cost is None) & (col.revenue >
  200)` and `|` are told `col.cost.is_missing()` and named by the `&`, and
  `total(to_number(col.cost is None))` by `to_number`, where each was handed
  a plain `no` and kept other rows, or counted 0, without a word.
  `col.cost is None and …` and `… or …` are told `is_missing` and `&` or `|`,
  where `and` and `or` handed on the `no`, or only their other side.
- **`not col.cost is None` is told `~col.cost.is_missing()` on Python 3.14**,
  as on 3.10 to 3.13, where 3.14 was told the example for `is`, which keeps
  the rows the reader meant to leave out. `(col.cost is None) == False` is
  told the example for the `is` alone, where it stands.
- **An `is` of no column answers again**: `add(capped=limit is not None)`,
  with a setting of the reader's own, is one truth for every row, as on
  0.2.3, and an `is` elsewhere in the statement, `table(sales, strict=sales
  is not None) >> add(always=True)`, no longer refuses the truth written out.
- **Two truths in one call name the one the `is` made**, and `col.cost is
  nan`, with numpy's `nan` imported by name, is told `is_missing` as
  `np.nan` is.

### What the twenty-first test round found

- **Python's `not in` is told `~` with `is_in`.** `col.region not in ["West",
  "East"]` is shown `~col.region.is_in([...])`, and `"West" not in
  col.region` `~col.region.is_in([...])` or `~col.region.contains(...)`,
  where both were shown the example for `in`, which keeps the rows the reader
  meant to leave out. `is_in`'s help page says so.
- **`Expr`'s line for Python's `round`** says `round_to` takes a half away
  from nought, where Python's takes it to the even neighbour.
- **Python's `is None` of a column is refused, and told `is_missing`**
  (round 20's finding 7). Python answers `is` itself, once for the whole
  column, so `keep(col.cost is None)` was `keep(no)` and kept no rows without
  a word. In `keep`, in `when`, and as a value in `add`, `summarize` and
  `fill_missing`, a truth an `is` or `is not` made is refused with
  `col.cost.is_missing()` or `~col.cost.is_missing()` in the reader's own
  spelling, and `col.flag is True` with `col.flag == True`. A truth written
  out, `keep(True)` or `when(False, …)`, answers as before. The book's two
  pages on Python's `is` and `is_missing`'s help line say so.
- **A count beside a date and a time says it counts days** (round 20's
  question 17). `[at] + 3600` is still shown `days_after(to_date([at]),
  3600)`, and the message now says the time of day is dropped and that
  `days_after` counts days, where R counts seconds beside a date and a time.
  Two dates and times are counted between in calendar days, with the time of
  day dropped, and the message says that too.

### What the twentieth test round found

- **numpy handed a list of columns answers again.** `np.sum([col.revenue,
  col.cost], axis=0)`, `np.mean`, `np.prod`, `np.dot`, `np.add.reduce`,
  `np.stack` and `np.average` of a list with its weights are worked out with
  the columns' own operators, as on 0.2.3, where the hooks for pandas' `isna`
  and for numpy's functions refused them.
- **An example keeps what the reader told numpy by name.**
  `np.average(col.revenue, weights=col.cost)` is shown `total([revenue] *
  [cost]) / total(when([revenue] is not missing, [cost]))`, where it was shown
  the unweighted `average([revenue])`; `np.mean(col.revenue, where=col.cost >
  50)` is shown `average(when([cost] > 50, [revenue]))`.
- **`np.select` of numbers with no default is shown numpy's own 0** as the
  `otherwise`, and answers what numpy does; answers in text still have none.
- **`np.std`'s note, that numpy's deviation is the population's, is said inside
  another name too**, as in `np.round(np.std(col.revenue), 1)`.
- **A date with several counts of days on it is told one `days_after`**:
  `[d] - [revenue] - [cost]` is shown `days_after([d], 0 - [revenue] -
  [cost])`, where the first step alone was shown and the rest refused again.
- **A pandas date moved by `pd.Timedelta` is shown `days_after(to_date(col.d),
  30)`**, which answers on pandas' dates and times as on god's dates, and
  numpy's `np.timedelta64` is told the same, where it was Python's `int()`
  error from inside god.
- **Python's `in` on a list of values is told `is_in`** with the reader's own
  column: `col.region in ["West", "East"]` was told to combine conditions with
  `&` and `|`. `is_in`'s help page says what each spelling of `in` meets, and
  Python's `bool` and `round` have lines of their own on `Expr`'s page.
- **The book's opening and its appendix on two languages** say why Python's
  `in` is not `is_in`: Python makes the answer of `in` one yes or no.

### What the nineteenth test round found

- **numpy's operators in all but name answer again.** `np.square`,
  `np.reciprocal`, `np.negative` and `np.invert` of a column, which numpy
  worked out from the column's own operators on 0.2.3, are read as `*`, `/`,
  `-` and `not`; `np.positive` and `np.logical_not` answer too, and
  `np.logical_and` and `np.logical_or` are read as `and` and `or`. `np.fabs`
  is read as `absolute`.
- **A date less a sum keeps the sum's parentheses.** `[d] - ([revenue] +
  [cost])` was shown `days_after([d], 0 - [revenue] + [cost])`, which answers
  other dates. It is shown `days_after([d], 0 - ([revenue] + [cost]))`.
- **A date and a time's `-` and `+` are told the days.** Two of them are shown
  `days_between(to_date([ordered]), to_date([shipped]))`, and one and a number
  `days_after(to_date([at]), 30)`, where the date's parts were named, which
  answer wrong across a month's end.
- **One library's name inside another's is told in the grammar's words at
  once.** `round(mean(revenue, na.rm = TRUE), 2)` is shown
  `round_to(average([revenue]), 2)`, where it kept the `mean` and was refused
  again when pasted.
- **dplyr's `case_when` and numpy's `select` are told `when`** with the
  reader's own questions and answers: `case_when(revenue > 300 ~ "big",
  .default = "small")` is shown `when([revenue] > 300, "big", otherwise
  "small")`. R's formulas were told that `~` means nothing, and `np.select`
  to write `is_in`.
- **pandas' own functions of a column are told the grammar's word.**
  `pd.isna(col.cost)` answered no on every row, so `keep(pd.isna(col.cost))`
  kept nothing; it is told `col.cost.is_missing()`, and `pd.notna` the other
  way. `pd.to_datetime` and `pd.to_numeric` are told `to_date` and
  `to_number`, where they were told about `len`.
- **More of a Python reader's own spellings are told god's words:** `col.d +
  pd.Timedelta(days=30)` is told `days_after(to_date(col.d), 30)`,
  `int(col.cost)` `round_below`, `col.cost[0]` `take` and `first`, and `2 **
  col.cost` the rule for a power. `np.average`, `np.rint`,
  `np.nancumsum` and `np.isnan` are told `average`, `round_to`,
  `running_total` and `is missing`, and `np.std` says that numpy's deviation is
  the population's.
- **`take` and `take_last` count with numpy's whole numbers**, as every other
  place that takes a number does.
- **Help pages:** `round_to`'s says the half is found in the number times ten
  to the places, as a computer holds it, so 2.675 goes to 2.68 and 1.005 to
  1.00; `is_in`'s says what Python's `in` is told; numpy's and Python's hooks
  on `Expr` have pages of their own. `to_whole`'s refusal points to `round_to`
  for the nearest whole number.
- **The book:** the page on adding a column says numpy's operators in all but
  name are read, and that a refusal names the grammar's word where it has one.

### What the eighteenth test round found

- **Three printed programs run where they stopped in their host's error.**
  PySpark's `log` to a whole base other than 2 or 10 now writes the base as a
  double, `F.log(3.0, …)`, since Spark has no `log` for a whole one. dplyr's
  guard for `log`, `square_root` and a fractional `power` holds a group's
  `total`, `smallest` or `largest` in parentheses, so a group with no value
  answers missing rather than stopping. pandas' and polars' `power` of a
  column of whole numbers to a negative whole power writes the power as a
  double, `** -1.0`, since both refuse an integer's negative power.
- **A written place's example stands under the whole call.** `round_to`'s
  places, `power`'s exponent, `log`'s base and the counts of text by position
  showed a whole call under a caret on the argument, so pasted there it was
  refused again. The caret is now the call, and the example keeps what the
  reader wrote rightly: `characters_from([product], 0, 3)`, from a reader
  counting from 0, is shown `characters_from([product], 1, 3)`.
- **A date's `-` and `+` are told `days_between` and `days_after`.** `[e] -
  [d]` was told a date's parts, and `day([e]) - day([d])`, followed, answers
  wrong across a month's end. It is now shown `days_between([d], [e])`, `[d] +
  30` `days_after([d], 30)` and `[d] - 30` `days_after([d], -30)`, under the
  whole sum.
- **R's own spellings reach the grammar's word.** A function that is not the
  grammar's goes on to the engine with its arguments by position, so
  `mean(revenue, na.rm = TRUE)` is told `average([revenue])` rather than that
  `mean` takes its arguments by position. A dotted name is read whole,
  `as.Date(…)` told `to_date`, where `as` was told to be written `[as]`, and
  `np.sqrt`, `math.log` and `pd.to_datetime` in the text form the same.
- **`ifelse`, `if_else`, `case_when` and numpy's `where` are told `when`**,
  with the reader's question and two answers: `ifelse([revenue] > 200, "big",
  "small")` is shown `when([revenue] > 200, "big", otherwise "small")`.
- **numpy's functions on a column are read or told, as R's are.** `np.sqrt`,
  `np.abs`, `np.log` and `np.power` are read as `square_root`, `absolute`,
  `log` and `power`, as R reads `sqrt()`, `abs()` and `log()`. Every other
  numpy function is told the grammar's word: `np.mean(col.revenue)` in an
  `add`, which answered each row's own revenue, is told `average([revenue])`,
  and `np.sum`, `np.round`, `np.where` and the `nan` forms the same. Python's
  `sum`, `max`, `min`, `len`, `in`, `float` and `math` on a column are refused
  in god's words, where they were Python's `TypeError`.
- **Help pages:** `standard_deviation`'s no longer says the grammar has no
  square root, `round_below`'s points to `round_to` for the nearest whole
  number, `round_to`'s says a number held just below its half goes down, and
  `days_after`'s says a fractional count from a column is taken down to the
  day below. `abs()` and `**` on a column have pages of their own in
  `help(Expr)`.
- **The book** shows the refusal of a date's `-` in the dates chapter.
- **The corpus** gains two sentences, 173 and 174: a logarithm to base 3 and
  a negative power, and the guards around a group's total, smallest and
  largest.

### What the seventeenth test round found

- **A set's example keeps the reader's `and` out of its `or`.** A set holding
  a column, or a hole, is shown the question asked a row at a time, and that
  example was written bare: put where the caret points, `[revenue] in {100}
  or [revenue] is [cost] and [region] is "East"` took the `and` into its
  second half and answered West's row of 100 without a word. The example is
  now written in parentheses, `([revenue] in {100} or [revenue] is [cost])`,
  and stands beside `and` or under `not` as the question the reader asked.
- **One list written as several brackets is told the one bracket.**
  `summarize … by [region], [product]` was told a `then` was missing, and the
  `then` it asked for was refused next. `by`, `drop_missing`,
  `add_combinations` and `lengthen all_but` are now told what `pick` already
  was: `` `by` takes one list of columns in one bracket. Write `by [region,
  product]` ``, under the whole list.
- **A list where one column goes is told one at a time.** `fill_missing
  [cost, revenue] as 0` was told `sort`'s reason, that each key needs its own
  brackets for its own direction, and refused again when that was followed.
  It is now shown `[cost] as 0, [revenue] as 0`, the reader's value carried to
  each column, and `add`, `summarize` and `rename` the same shape.
- **dplyr's printed `when` no longer warns** where its question is one value
  for the table or the group and an answer reads the row, as in
  `when(total([revenue]) > 1000, [revenue], otherwise 0)`. dplyr 1.2.0
  deprecated `case_when()` with a one-value question beside a longer answer;
  the question is now spread to the rows, `rep_len(…, n())`.
- **pandas' printed `fill_missing` from a column no longer warns.** pandas
  3.1 says a future version will refuse `fillna` handed a column of another
  kind, as `d["cost"].fillna(np.floor(d["revenue"]).astype("Int64"))` is for
  a float column. A filler read from the rows now goes through `where`, which
  gives the same answer; a written one keeps `fillna`.
- **`GodError`'s help page shows the caret the engine prints**, over
  `[reveune]` and its brackets. The suite now runs the examples on every page
  headed `module god`, which its doctest loop had passed by.
- **The corpus** gains two sentences, 171 and 172: a group's answer as the
  question beside a column, and a hole filled from a rounded column.

### What the sixteenth test round found

- **A text test whose value is read from a column is the test asked.**
  `[product] starts [p]`, with `p` a column, asked whether the product matched
  `p` as a pattern, the same for `starts`, `ends` and `contains`: `Widget` did
  not start `Wid`, and `W_dget` matched it, wrong without a word in both
  languages and in the release. The value is matched as text, its `%` and `_`
  included, as a value written in the sentence always was.
- **A set holding a column is refused.** `[revenue] in {[cost], 100}` asked
  each row against its own cost, while R's `%in%` reads a column in a set as
  every value it holds, and dplyr answered so without a word.
  The refusal asks each row apart: `([revenue] in {100} or [revenue]
  is [cost])`.
- **An aggregate of a value that reads no row is worked out over the rows in
  every printer**, as the query works it out. `total(2)
  by [region]` was 2 a group in dplyr and polars, where the query adds 2 for
  every row, and `standard_deviation(2)` was missing where it is 0. PySpark
  puts a written value in `F.lit` in a `widen` cell and a window. `summarize
  [a] as 2` is offered `first(2)`, and text `first`, `last` and `largest`,
  where both were offered `total` and `average`.
- **A bare column's caret takes in its brackets in every refusal**, where
  sixteen refusals stood on the name inside, the unknown column's among them.
  A name in a list keeps its own.
- **An example that carries the reader's value into a step of its own
  carries its holes typed.** `rolling(average([revenue] + missing), 3)` is
  shown `then add [v] as [revenue] + to_number(missing) …`, which answers,
  where the `add` it showed was refused; `previous`'s sort the same.
- **The printed code:** pandas, polars and PySpark write `not` of a written
  truth as Python's `not`, where `~True` is `-2`; pandas' text test round a
  group's answer is one row long, where every group but one answered
  missing; pandas' `keep where not` of a truth column drops its holes; pandas
  and polars ask a set holding a value worked out from written ones member by
  member; dplyr's `split_text` and `between` of a written value beside a
  column ask every row; polars splits a text hole by a column; and PySpark's
  `when` takes a written question.
- **Python asks only the tables a pipeline reads whether it can read them**:
  a polars table passed and never read, where pyarrow is missing, was refused
  right after the warning that nothing reads it. A table with no name of its
  own is shown `.to_pandas()`, not a variable called `table`. A verb that
  refuses inside a helper, `god_table` and a printed `show_steps` show one of
  god's frames, as every other door does. `when` takes a written truth as its
  question, as R's does.
- **R tells a stray comma in every `by` and column list in its own words**,
  where `summarize`, `add`, `take`, `widen`, `pick` and `sort` were told "a
  column bracket is empty". A table built into a set names itself; a whole
  number from 2^63 up is written as a decimal, as Python writes it, where the
  engine refused twenty digits the reader never wrote; a long expression where
  a table goes is named in sixty characters; and `god_table` asks the engine
  before it opens DuckDB.
- **The version check says nothing of an engine that cannot be started**, in
  both languages and at install, where it called one too old to say its
  version and said it was used, beside the refusal that it could not be
  started.
- **The corpus holds eleven more sentences**, for the text tests and the
  printed shapes above.
- The chapter on keeping rows shows a column in a set refused; the chapter on
  missing values says the refusal shows what was written with the hole given
  a kind, where it said "in your own words" of a sentence written in R; and
  the README's transcript and the preface show the caret over the brackets.

### What the fifteenth test round found

- **An operator handed a written `missing` is refused, as a function handed
  one is.** `[revenue] + missing` answered missing on every row, and pandas
  could not run sixteen of the seventeen operators. The
  example gives the hole the other side's kind, `[revenue] +
  to_number(missing)`; `and`, `or` and `not` are told to ask a question.
- **A set with a hole in it is refused.** `[revenue] in {1, missing}`
  answered missing, not no, for every row the set did not hold, and dplyr,
  pandas and polars answered no, wrong without a word.
  The refusal asks the two questions apart: `[revenue] in {1} or [revenue] is
  missing`.
- **A function handed a written `missing` is shown its own call with the hole
  given its kind**, `year(to_date(missing))` and `first(to_number(missing))`,
  where it was shown the hole alone, which a `summarize` refused again.
  `join_rows` is shown the hole made a column first.
- **Python names a table it cannot read, and the fix**: an Arrow table is told
  `.to_pandas()`, a polars lazy frame `.collect()`, and a polars table where
  pyarrow is not installed `pip install pyarrow`, where each was refused in
  pyarrow's, polars' or DuckDB's own words.
- **A refusal's example holds the reader's words in four more places.**
  Arithmetic on a date inside one of its parts goes on the part, `year([d]) -
  1`. A table in parentheses with no `then` keeps the reader's `by`.
  `matching(by by [product])` is shown the reader's `by` once. A bare column's
  caret takes in its brackets in `fill_missing`, a join's keys and
  `first_present`.
- **`total` of a column that is not a number says "this column" again**, and
  "this" of a written value, and so do `average`, `median` and
  `standard_deviation`. Four more refusals where a date meets a number name
  its parts: `remainder`, `between`, `split_text`'s piece and `when`, and a set
  of numbers beside a date says no word makes one the other.
- **R names what it was handed, as Python does.** A verb handed values
  through `do.call` names them, where it wrote every value back. `take`'s and
  `take_last`'s `ties` take `TRUE` or `FALSE`, where anything else was read as
  `FALSE` without a word. `sort`'s `missing`, `take`'s count, `collect`,
  `join`, `add_rows` and `matching` say what they were given, and
  `god_table`'s `text` refuses a table. Python's `when` names a table handed
  where its question goes, where it printed it whole, its `collect` names what
  it was given, and `>>` with no verb on its right is a `GodError`.
- **R reads a call holding an empty argument**, as `sales[1:2, ]` holds one,
  where `keep` and `matching` stopped in R's own words, `argument "part" is
  missing`. A `by` with a stray comma, `c(product, )`, is told to take it
  out.
- **An engine that cannot start is told so in both languages.** Python said
  nothing at all for one that stops without a word, and R passed on the
  shell's `Permission denied`. R's `god_table` tells a `GOD_CLI` that names
  no engine in its own words, where it said the CSV was malformed.
- **The printed code:** polars writes a date's hole, where `to_date(missing)`
  would not run; dplyr asks a replacement that reads no row once, where
  `if_else` could not recycle it; pandas asks a text test whose value is a
  column or a hole row by row, where `.str.startswith` takes one value; and
  pandas' `when` is a column, where its array would not run in a cell, a
  `keep` or a `fill_missing`. The query casts `join_text` back to text, which
  R's DuckDB 1.5.5 handed over as a number where a hole was joined.
- **The corpus holds seven more sentences**, for the printed shapes above.
- The chapter on keeping rows shows a hole in a set refused, the chapter on
  missing values an operator handed `missing`, and the coverage appendix
  says which frames a polars reader hands over.
- R's refusal of a number it could not write in digits is gone: no number
  could reach it.

### What the fourteenth test round found

- **A function handed a written `missing` is told to write the hole with its
  kind**, as a lone `missing` is: `year(missing)` passed the checker and
  DuckDB refused it as it ran, and `first(missing)` came back a number in R
  and text in Python. The three conversions and
  `first_present` take it as before.
- **Where a date meets a number, the refusal names the date's parts**, `year`,
  `month` and `day`, where it said "Convert it first" and no conversion runs
  between the two. `round_below([d])`'s example stands under the whole of
  `[d]`.
- **A refusal's example holds the reader's words in three more places:** a
  name in quotes after `name` is offered in brackets, `then` before a table
  in parentheses is shown that table once, and a stray `by` where `matching`'s
  table goes is dropped from the example rather than kept.
- **R's verbs handed something that is not a table say so**, where every verb
  but `sort` said `subscript out of bounds`. Python's `collect` handed
  something that is not a pipeline says so again, where a change after 0.2.3
  had made it raise `UnboundLocalError`.
- **Both bindings name what they were handed rather than print it**: `join`'s
  `unmatched` and `god_sql`'s two arguments in both; in Python, a list where
  one value goes, `col[...]` given something that is not a name, and
  `sort`'s `missing`, `take`'s `ties` and `god_table`'s `text` given what
  they do not take; in R, a table handed through `do.call` and `use_engine`'s
  connection. R names a column of raw bytes DuckDB cannot take, and Python
  hands DuckDB a copy of a table read backwards, which it could not take as
  it was. R's halves of `sort`, `take` and `god_table` came in the fifteenth
  round.
- **The printed code:** pandas' `not` of a group's pick of a truth is a truth,
  where it answered -1 and -2; dplyr's replacement read from a column answers
  missing where the column does; pandas keeps the query's kind for a
  `split_text` past every last piece, a grouped `summarize` worked out per
  group, and a text cell; pandas keeps rows by a value worked out from written
  values alone, and PySpark fills with one; and `split_text`'s piece guards in
  PySpark and polars take a piece worked out from written values, as `1 + 1`.
- **The corpus holds five more sentences**, for the printed shapes the round
  found.
- The chapter on missing values gained a sentence on a `missing` handed to a
  function, which was then told the same as a lone one, and introduces its
  refusal "The sentence has to say which". The chapter on conversions says
  another library counts in "a smaller unit", where it said nanoseconds.

### What the thirteenth test round found

- **A conversion that has nothing to read is refused before any row is
  read.** `to_date` of a number or a truth, and `to_number` of a date, passed
  the checker, and DuckDB refused them only when a row reached the cast, so
  `fill_missing [d] as to_date([revenue])`, a date column filled, answered on
  a table with nothing to fill. A number holds no date and a date no number; the refusal
  names `year`, `month` and `day`, and `year` of a number no longer offers
  `to_date`, which would be refused in turn.
- **A `missing` that nothing gives a kind is told to say which.** `add [a] as
  missing` came back a number in R and text in Python, and another kind in
  each printer. It is shown `to_number(missing)`, `to_text(missing)` or
  `to_date(missing)`, which answer one kind everywhere, and `add_rows` offers
  the other table's kind when it asks for a column to be added. `keep where
  missing`, which kept no row, is shown `[column] is missing`.
- **Python reads `keep(True)` as R reads `keep(TRUE)`**, `keep where yes`,
  where the binding refused it.
- **`split_text` past the last piece answers missing**, where the query
  answered empty text and dplyr and pandas missing. A piece that is there and
  empty, the second of `a--b`, is still empty text.
- **One query answers the same on every DuckDB, in either language.** A piece
  for `split_text` read from a column with a hole is a whole number, where
  Python's DuckDB was handed a fraction and refused it. `to_date` reads text
  by the rule DuckDB 2.0 reads it, so `2026-01-06, 2026-01-07` is refused on
  1.5 too, where 1.5 read it as the sixth. A `widen` with a missing name and
  an unlisted one is told the missing name, whatever order the rows came in.
- **Both bindings register only the tables a pipeline reads, and unregister
  each from the moment it is registered.** A table DuckDB could not take left the
  tables before it on the connection, and every later `run()` naming them was
  refused until R restarted. Both languages now say which table DuckDB could
  not take, naming a column of complex numbers where that is why. R keeps
  DuckDB 2.0's "NAs introduced by coercion" after a `widen` with no `giving`
  from the reader: it is the client miscounting rows, and the answer holds
  no hole it made.
- **Python names a whole table, or a column of one, rather than printing it**,
  in `upper`, `lower` and wherever a value goes: `add(x=sales)` printed the
  table into the message. A column of one is offered its own name,
  `col.region`. The `god` module and `col` are no longer taken for a table.
- **A refusal's example holds the reader's words.** A list in parentheses
  after `by`, `is`, `giving` or `unmatched` is the reader's names: `by
  (region, product)` is shown `by [region, product]`, where it was shown `by
  [product]` under `by (`. `in Central` is shown `in {"Central"}`. `name
  measure` and `value amount` are shown `[measure]` and `[amount]`, where they
  were shown `[question]` and `[answer]`, and two names after them are told
  that one goes there. `matching`'s `by` is shown `by [id]`, where it was shown
  its whole call under a caret on `by 3`, and `then` where a table's name goes
  keeps the reader's other words. `pick where name starts 3` is told no column's name
  matches `name starts "3"`, where it was shown that example and then
  refused it.
- **The printed code writes what its library runs.**
  - dplyr holds its missing-value guard in parentheses where an operator
    stands round it, so `total([revenue]) > 200` is no longer a number where
    a group had nothing. It reads a pattern or a piece from a column row by
    row, where `gsub` used the first row's for every row.
  - `to_text` of a truth is `true` and `false` in dplyr and pandas, and
    pandas' `to_number` of a truth is a number.
  - A written value in `keep` or a cell is a value pandas and PySpark can
    run, a cell with no value keeps its kind in pandas, a `when` of a missing
    truth runs, and `in` against a written date holds the date.
  - polars reads written text in `between` as text, takes a date in
    `to_date` as it is, holds `in`'s set in the left side's kind, counts 0 for
    an empty pair in a computed count cell, and answers missing past the last
    piece.
- **The corpus holds twelve more sentences**, one for each answer or printed
  shape that moved.
- The chapter on tidying text shows the missing piece, the chapter on
  converting shows a date holding no number, and the chapter on missing
  values shows `missing` told to say its kind. A comment in the two-engine
  check that said it named no sentence now says what it names.

### What the twelfth test round found

- **pandas works out a grouped `summarize` that named aggregation cannot
  hold over each group's rows.** `summarize [m] as total([revenue] - [cost])
  by [region]` and `summarize [m] as total([revenue]) / row_count() by
  [region]` were printed
  as aggregates of the group column, and answered `EastEastEast` and `East`
  without a word. They are now a grouped `apply`.
- **A computed `widen` cell is worked out first, then pivoted,** in dplyr,
  pandas and polars: in `widen name [product], value total([revenue] -
  [cost]) by [region]` the cell had been written where each library takes a
  column's name, and none of the three could run it.
- **A written value is put in the library's own wrapper.** `add [g] as 1`
  was printed `1.alias("g")` in polars and `withColumn("g", 1)` in PySpark,
  and `characters("abc")` was `"abc".str.len()` in pandas; each is now
  `pl.lit`, `F.lit` or `pd.Series`.
- **The printers write four more words the way their library takes them.**
  PySpark's `row_count()` is `F.count(F.lit(1))`, which a pivot accepts and
  `F.count("*")` was not. polars' `standard_deviation` cell is
  `pl.element().std()`, where `"std"` is not a name its `pivot` takes. dplyr's
  `smallest` and `largest` of a truth are `all` and `any`, where `min` and
  `max` answered a number. A `widen` with no `giving` sorts its new columns
  in dplyr and polars, as the query does.
- **Python reads a written value in `upper` and `lower` as text, as R
  does.** `upper("x")` was read as a column called `x`, and refused.
- **A marker's example is the reader's own words.** `by region` is shown `by
  [region]`, under `by region`, where it was shown a fixed `by [product]`
  under `region`. The same holds after `is`, `giving` and `unmatched`:
  `unmatched none` is shown `unmatched "none"`, where it was shown `"both"`,
  and `in ("North", "West")` is shown `in {"North", "West"}`. A value in single
  quotes is underlined to its closing quote, and `lengthen … as [a], [b], [c]`
  under all three.
- **A table's place is told what it holds.** `join upper(products) by
  [product]`, `add_rows upper(sales)` and `upper(sales) then take 3` were
  told a `then` was missing; each is now shown its table written as it
  stands. `join products, by [product]` is shown it without the `,`, and
  `matching(not by [product])` is shown `not matching(products, by
  [product])`, where it was shown a table called `not`.
- **`pick` checks a row question as `keep` would before showing `keep`.**
  `pick where [cost] > "revenue"` is told it compares a number with text,
  where it was shown a `keep` that was refused for that.
- **The corpus holds a sentence for each shape the sweep found**, six more,
  so the printed code for each is run in dplyr, pandas and polars.
- **A function round a group's answer answers, wherever arithmetic round one
  does.** `summarize [x] as round_below(average([cost])) by [region]` was
  told `round_below` "is already asking about a whole group", and shown
  `[cost]` in place of `average([cost])`, which in an `add` answers each
  row's own cost. It now answers in
  `add`, `add ... by`, `summarize` and a `widen` cell, and `keep` and
  `fill_missing` are shown the group's answer made a column first. An
  aggregate inside an aggregate is still refused.
- **A column read from one row beside an aggregate is refused by the
  checker.** `summarize [x] as total([revenue]) + [cost] by [region]` passed
  the checker and was stopped by DuckDB as it ran. It is now told that
  `[cost]` is read from one row, under `[cost]`, and offered `total([cost])`,
  `average([cost])` or `first([cost])`, or for text `first`, `last` and
  `largest`. A `widen` cell is told the same.
- **The query works out a `widen` cell round an aggregate per cell, then
  spreads it,** and keeps an aggregate's window inside a function in `add`.
  `value total([revenue]) + 1` had been written as a bare aggregate beside
  every column, which DuckDB refused, and the window inside a function was
  lost the same way once the checker let `add [x] as
  round_below(average([cost]))` through.
- **pandas holds a group's answer as a column where something is asked of
  it**, one row long in a `summarize` or a cell and as long as the table in
  an `add`, so `.fillna`, `.str` and `.map` have a column to work on, as in
  `summarize [y] as first_present(largest([cost]), 0) by [region]`; the
  group's own columns are handed to a grouped `apply` that reads one. A
  pick of text whose whole answer is missing keeps its kind, where it came
  back a number.
- **PySpark works a `widen` cell round an aggregate out per cell, then
  pivots**, as in `widen name [product], value when(total([revenue]) > 300,
  "high", otherwise "low") by [region]`, keeps the window inside
  `first_present` and `join_text`, names a
  `not` in a `summarize` as the reader named it, and fills a count cell's
  empty combinations with 0 when no `giving` names the columns.
- **Spark's query takes a `widen` cell of `join_rows` with `giving`.** Its
  filter was written after `array_join(...)`, which Spark refused as a syntax
  error; it now stands on the aggregates inside, where the dialect puts a
  window.
- **The corpus holds six more sentences**: a function round a group's answer
  in each seat. The two-engine check names the two `widen`s
  Spark refuses by design, since it must be told a pivot's columns, and the
  grouped `add` among the six is sorted so its rows compare in one order.
- The chapter on summarizing shows a function and arithmetic round a group's
  answer, and the appendix on where words stand says a scalar may stand
  around an aggregate as well as inside one.

### What the eleventh test round found

- **A `widen` cell keeps every argument its aggregate was given.** `value
  join_rows([region], " & ")` lost its separator from the query, so R's
  DuckDB refused it and Python's answered with `,`. The printed dplyr,
  pandas, polars and PySpark code now writes `join_rows` and `row_count()`
  in a cell as `summarize` writes them, where each printed code that could
  not run, and pandas reads a hole for `first` and `last` in a cell the way
  the query does. The corpus holds a `widen` for each shape an aggregate
  takes: one column, none, and a second argument.
- **`pick where` given a question about each row is shown `keep`.** `pick
  where [cost] > [revenue]` is shown `then keep where [cost] > [revenue]`,
  where it was shown `[cost] > "revenue"`, then `name > "revenue"`, then
  told text is not put in order. `[region] is "West"`, `[cost] > 1` and
  `[region] starts "W"` are shown the same. Beside a question about names,
  the row's question is named in words, with `keep`.
- **`matching` given a word with a `(` where its table belongs is shown the
  table inside**: `matching(not (products), by [product])` is shown `not
  matching(products, by [product])`, and `matching(upper(products), …)` is
  shown `matching(products, …)`. `matching(products by [product])` is shown
  its `,`. Each was shown a call closed after its first word, with the
  reader's `by` dropped.
- **A quantifier is underlined to the reader's `)`**: `any name is "revenue"
  as (value > 100)` was underlined to just before it, so its example put
  there left a stray `)`.
- **`row_count(` and `row_number(` with no `)` are told to add one**, where
  `row_count(` was told a value belongs there.
- **A `widen` with no `by` names the reader's own columns** in its note,
  `by [region, cost]`, where it named the manual's `[student]` on any table,
  and a `widen` with no column left to group by is shown `by [id]`.
- The chapter on rows into columns shows `join_rows` in a cell, keeping both
  of a student's marks.

### A group's answer is made a column before `keep` or `fill_missing` reads it

- **`keep` given a question about a group is shown `add ... by`, then the
  `keep`.** `keep where [revenue] > average([revenue])` is shown `then add [n]
  as average([revenue]) by [g] then keep where [revenue] > [n]`, which keeps
  every row and asks each one against its group. It was shown `summarize`,
  which keeps one row per group, so followed it was refused for `[revenue]`.
- **Every aggregate in the condition is made a column.** `total([revenue]) >
  2 * total([cost])` is shown `[n1]` and `[n2]`, where the second aggregate
  stayed in the `keep` and was refused again. An aggregate written twice is
  one column.
- **`fill_missing` given a group's answer is shown the same shape**, `then
  add [v] as average([cost]) by [g] then fill_missing [cost] as [v]`, with
  the reader's other fills kept, where it was told to work the value out with
  `summarize`.
- The table of where each kind of value stands says the same for a
  condition, and the chapter on gog says why the two steps keep every row.

### What the tenth test round found

- **A call that has its `)` is never told to add one.** `rank([revenue],
  [cost])` is told `rank` takes one column to rank by and two were written,
  and shown `rank([revenue])`; `rolling(average([cost]), 3, 4)` and
  `matching(products, by [product], 3)` are told the same of what they take,
  keeping the reader's own call. Something else before a function's `)`, as
  in `total([revenue] [cost])`, is named where it stands.
- **A `lengthen` value in parentheses is replaced whole**: `value (3)` was
  shown `value ([answer])`, and that `value ([[answer]])`.
- **A condition or a calculation is underlined to the last thing it reads**,
  parentheses the reader wrote around a part included, so an example put
  under the caret replaces it whole: `name is ([region])`, shown `name is
  "region"`, kept a stray `)` where the caret pointed.
- **A name compared with something that is not text keeps the reader's
  word**: `name is name` is shown `name is "name"`, and `name starts
  [region]` is shown `name starts "region"`, as `name is [region]` already
  was. A value worked out from the rows, and a lone `pick where name`,
  `kind`, `missing` or negative number, is told the rule in words, where it
  was shown `name is "revenue"` or `name starts "q"`, which picked columns
  the reader never named. A lone `pick where [region]` is shown `name is
  "region"`, and a lone `pick where 3` is shown the reader's own `name is
  "3"`.
- **`and`, `or` and `not` given a column are shown that column made a
  question**, `[revenue] > 10` for a number and `[region] is "value"` for
  text, under a caret on its brackets, where they were shown `[column]`
  under a caret inside them.
- **`matching(3)` and `matching(products, 3)` put the caret under the whole
  call**, which is what their example replaces.
- **`widen name [product, region]` is told `widen`'s own job**, making each
  new name from several columns, and shown `name "{product}_{region}"` in
  the reader's step; `lengthen` with two name columns is shown the reader's
  two as the pieces of its pattern.
- **`row_number([revenue], [cost])` is shown the sort that numbers the rows
  in that order**, `then sort [revenue], [cost] then add [x] as
  row_number()`, where it was shown `rank([when])`.
- **`rolling(first([cost]), 1)` is shown `[cost]`**, the row itself, where it
  was shown the manual's window of seven.
- **A name that differs from a column's only in its end spaces or its case is
  offered that column**, with a numbered twin beside it or without one:
  ` x_2` asked of `x `, ` x_1`, `x_2 ` was offered ` x_1`.

### What the ninth test round found

- **An example keeps what the refusal knew.** `look_up` with a value that has
  no answer keeps the reader's other pairs and their `otherwise`, and only the
  missing answer is a placeholder; `when` keeps the reader's `otherwise`. Both
  placeholders take the kind of the reader's own answers, so a `look_up` of
  numbers is not shown text.
- **A fix that makes a column first writes out the reader's step.** `rolling`
  of a computed value, `join_rows` of one, a place inside `total(...)` and a
  place in `widen` are each shown `then add [t] as …` followed by the reader's
  own step reading the new column, where they were shown `[answer]`, `[all]`,
  `...` or "then widen from that". `widen` writes the `by` it would have
  assumed, so the place does not change which rows go together.
- **Examples that were refused when followed now answer.** `rolling([cost] *
  2, 3)` was shown `rolling(average([cost] * 2), 3)`, which is refused for
  the computed value; `join_rows` kept a separator read from a column; an
  unsorted `rolling` of a computed value was shown the sort alone. Each
  example now does both halves.
- **No `...` where the reader's step is known.** `matching` beside `and`, a
  join that would bring back a name twice, and two values in one step that
  read each other are shown the reader's own condition, join and values.
- **Patterns in the manual's columns are gone.** `rank("cost")` is shown
  `rank([cost] descending)`; `rank(3)`, `row_number` and the aside in every
  sort message use `[when]`; `add_combinations` with no columns is shown
  `[a, b]`; `pick where value is "x"`, `pick where 3` and `name starts 3` are
  shown `name is "x"`, `name is "3"` and `name starts "3"`; `keep where` a
  place is shown the reader's own place and count.
- **A step written back in a refusal is bracketed the way a reader writes
  it**: `average(([cost] * 2))` is `average([cost] * 2)`.
- **A host table whose names keep a space at one end is offered every name
  that fits**, as a file's are: `"x "` beside `x_1`, asked `[x]`, was offered
  `"x "` alone.
- **R's `show_as` ends its text in a newline**, as Python's does, so the two
  return the same text and the prompt no longer comes back on the code's last
  line.
- **An example that begins with a verb is the reader's own step, mended**, the
  way a `then` example is, and put in place of that step it answers.
  `sort revenue`, `sort by [revenue]`, `sort [revenue] ascending` and
  `missing middle` keep `[revenue]` where they were shown `[amount]` or
  `[column]`; `join [product]` is shown `join products by [product]`;
  `pick except [cost]` is shown `pick all_but [cost]`; `pick [region],
  [product]` is shown `pick [region, product]` where it was shown `…`; `take
  … with friends`, `any … as` with no `as`, a `widen` with no name and a
  `lengthen` value written as a number or a call keep the rest of the
  reader's step; `drop_duplicates [region]` is shown `sort [when]` where it
  was shown `sort [...]`; a `widen` pattern holding `{value}` keeps the rest
  of the reader's pattern. `value` outside `add where` names `any … as` as a
  third place it works, and shows the reader's step with a column there.
- **A conversion is shown on the reader's own value.** `trim([revenue])` and
  the other text and date functions are shown `to_text([revenue])` or
  `to_date([region])` under the caret on that value, where they were told
  `to_text(...)`; a number written where text belongs is shown quoted,
  `"1"`; `join_rows` of a number makes the converted column first. A
  `look_up` with a computed value or answer is shown the reader's own
  `look_up` written as a `when`, under the whole call, and `add_combinations`
  with one column is shown the reader's step with `[b]` beside it.
- **An example that could only answer on some tables is said in words.** A
  bare `pick` and a bare `lengthen` no longer show `where name starts "q"`,
  and `add_combinations` given a table names `add_rows` rather than showing it
  with that table, since both answer only where the table fits.

### What the eighth test round found

- **`show_as` takes one language, in quotes, and says so for anything else.**
  `NA`, `NULL`, a number, a factor, a list or a pipeline built from the verbs
  where the language goes failed inside the package, in both languages, and
  in R two languages, `c("sql", "dplyr")`, wrote SQL for a table called
  `dplyr`. `run(NA_character_)` in R is told the pipeline is not text.
- **A caret under a whole step reaches its closing `]`**: `take 1 by [region]`
  was underlined to `[region` and no further.
- **Four more examples fit their carets.** `total` of text and `row_number`
  given a column have the caret under the whole call, and `row_number([cost])`
  is shown `rank([cost])`. A count that is a column, in `previous`,
  `following` and `rolling`, is told "such as `12`" with the column's brackets
  under the caret.
- **`rolling` given a value that is not an aggregate is shown the reader's own
  value, averaged, with their count**: `rolling([cost], 3)` is told
  `rolling(average([cost]), 3)`, where it was told revenue's seven-row
  average, which answered on the wrong column put in its place. A `rolling`
  with no count is shown the reader's own aggregate.
- **`pick where not (name is 3)` keeps its `not`**: told
  `not (name is "3")`, the whole condition, where the general example dropped
  the `not` when put over it.
- **An example names the reader's own columns wherever the message knows
  them.** Round 8 counted 24 examples that wrote `[x]`, `[column]`, `[score]`
  or `[id]` where the reader's column was in the sentence. `keep [revenue] > 1` is now told
  `keep where [revenue] > 1`; `take 1 by [region]` with no sort,
  `then sort [when] descending then take 1 by [region]`;
  `keep where total([revenue]) > 100`, `then summarize [n] as total([revenue])
  by [g] then keep where [n] > 100`; and `when`, `look_up`, `matching`, a
  join's paired keys, `rolling`, `to_whole`, `join_rows`, `fill_missing`,
  `lengthen` and `widen` likewise. A step rewritten from `then` keeps the
  reader's own step after the sort it lacks. What the sentence cannot say,
  the column to sort or group on, is still a word no table has, so pasted as
  it is it is refused rather than answering.
- **Three examples fit their carets now that they can answer.** `when` and
  `look_up` missing an answer have the caret under the whole call, a
  `rolling(first(...))` under the whole `rolling`, and an aggregate inside
  another is shown what to put in place of the inner one:
  `total(average([cost]))` is told `[cost]`.
- **A header written in another case is offered every column it could be.**
  `Id, ID_1` arrives from `Id,ID` and from `Id,ID_1`, so `pick [ID]` is
  offered `Id` or `ID_1`, where it was offered `ID_1` alone and told which
  column it repeated, which was wrong for the second file. `x, x_1` asked
  `[X]` was offered `x` alone. The names are matched with case ignored as well
  as the spaces at their ends, so the message always offers two or more and
  says the names cannot tell which is meant.

### What the seventh test round found

- **"Did you mean" offers every name a file's header could have become.**
  The names alone cannot always say which: `X,x,x_1` and `X,x_1,x` both
  arrive as `X`, `x_1` and `x_1_1`, and the reader's `x` is a different column
  in each, so offering the first that fitted sent 23 of 134 asks to the wrong
  column. The message says what happens to a header as an `if`, because the
  table may not have come from a file.
- **`god_table`'s help gives DuckDB's renaming rule whole.** A numbered name
  that is already taken is numbered again the same way, so `x,x,x_1,x_1`
  arrives as `x`, `x_1`, `x_1_1` and `x_1_2`. The sentence it replaces said
  another `_1`, which was wrong for 25 of 278 header orders.
- **R matches argument names whole, as Python does.** `run("p then take 3",
  p = sales)` bound the table to `pipeline`, because `p` begins it, and failed
  inside the package; `show_as(…, "sql", a = sales)` took `a` for `as`. A table
  named by the start of an argument's name is a table now, in `run`,
  `show_steps` and `show_as`, and so is one reaching them through another
  function's `...`.
- **A table where the text goes is told so, in both languages.** `run(sales)`,
  `run(3)` and a table given to `show_as` second failed inside the package, in
  R's words about a character vector and Python's about a frame's truth value.
  Each now says what came first and what goes there, a pipeline built from the
  verbs given to `run` is sent to `collect`, and in R a table passed as
  `pipeline` or `as` is told that is the argument's own name.
- **An example that is a whole call has its caret under the whole call**:
  `rolling` missing its count or given a column, `rank` given no column,
  `join_rows` given a column for its separator, and `lengthen` given two bare
  columns, which are now named in the example. A `summarize` value that does
  not span the group is told `total([revenue])` rather than `total(...)`, with
  its brackets under the caret. Each example, put where its caret points,
  answers.
- **`pick where not (name is [region])` is told `not (name is "region")`**,
  the reader's whole condition with their word quoted, where it was told a
  general `kind is "number"` that dropped the `not` when put over the whole.

### What the sixth test round found

- **A wide table answers in time again.** The check for names that differ
  only in case compared every name with every other, on every table and after
  every step, so 15,000 columns took 4 s where they had taken a hundredth of
  one, and 60,000 did not answer in a minute. It reads each name once now, and
  a test holds a 60,000-column table to a few seconds.
- **`any` or `every` under a `not`, outside a `keep`, is told the whole value
  written out.** `add [x] as not (any … as value > 100)` was given
  `[revenue] > 100 or [cost] > 100`, which leaves the `not` out and, copied,
  answers every row the other way. Where something stands around the
  quantifier, the example is now the reader's whole value, `not ([revenue] >
  100 or [cost] > 100)`, and the caret is under all of it.
- **"Did you mean" offers the name a file's header arrived under.** A file
  with `Id,ID` arrives as `Id` and `ID_1`, and `pick [ID]` was offered `Id`,
  the file's other column. It is offered `ID_1` now, and told which column
  `Id` is.
- **`god_table`'s help says how a header is renamed**: spaces at its ends
  dropped, and a repeat numbered by how often it came before, even where the
  file wrote the numbered name itself, so `x,x,x_1` arrives as `x`, `x_1` and
  `x_1_1`.
- **A query DuckDB stops as it runs is shown in one line, the same in both
  languages.** A value only the data can refuse, such as text `to_number`
  cannot read, reached R in DuckDB's words with the generated query, a kind of
  error of the driver's own and rlang's context lines, and Python with the
  query. Both now say `DuckDB stopped the query as it ran:` and DuckDB's own
  sentence.
- **A table name in parentheses is shown the reader's sentence without
  them**: `(sales) then take 1` is told `sales then take 1`, where it was given
  a fixed `sales then take 10`.

### What the fifth test round found

- **Two column names that differ only in case are refused.** `Revenue` and
  `revenue` were two columns to the grammar and one to DuckDB and Spark, so
  `add [Revenue] as [revenue] * 2 then pick [Revenue]` answered with the
  original `revenue` and said nothing. A step that would make such a pair is
  refused, and so is a table that arrives holding one, in god's words in both
  languages; R's half used to refuse it in DuckDB's. The chapter on `add`
  shows the refusal.
- **A name that is not a table, nearer than the table, is refused for what
  it is.** With an argument called `sales`, `run("sales then take 3")` in a
  function called the argument "the table `sales`" with "no columns" in R,
  and raised Python's own `AttributeError`. Both now say the nearest `sales`
  is not a table, and "Did you mean" offers only a name that leads to one.
- **A refusal's advice fits where it is shown.**
  - `any` or `every` in a `keep` beside `or`, or under a `not` of more than
    itself, is told to write out the columns it asks of, in the reader's
    whole condition. It was told to ask it in a `keep` of its own, which
    asks both questions where the reader asked either.
  - Every quantifier's advice is written over the reader's own columns and
    sentence. The examples used a `[q1]` the table did not have.
  - `add_rows` of a text column into a number says that `to_number` reads
    only text written as numbers, and so for `to_date`. A conversion that
    cannot work, a number into a date, is not offered.
  - `add_rows` of tables with different columns is told the steps that make
    this table match, and that a change to the other table is made before it
    is passed in. It offered a drop only the other table could make.
  - A table name written as a number, `3 then take 1`, is shown the reader's
    own sentence with a name that can be one.
- `god_table`'s help says a header that differs from an earlier one only in
  case arrives with `_1`, and that a name made this way and already taken
  gains another.

### What the fourth test round found

- **A table defined at the prompt is found from inside a function in R**, as
  it always was in Python. R looked only in the frame that called `run`, so
  `f <- function() run("sales then take 3")` was refused with `sales` defined.
  It now looks in that frame, the frames it was written inside, and the global
  environment, and stops there, so a package's `df` is never taken for a
  table. `matching(...)` and "Did you mean" look the same way.
- **A refusal's advice fits where it is shown.**
  - `any` or `every` outside a `keep`, as in an `add`, is told to name the
    columns and join them with `or` or `and`. It was told to ask it in a
    `keep`, which filters the rows a reader meant to mark.
  - `add_rows` of a column of another kind is told the conversion that makes
    this table's column match, before the rows are added. It was told to drop
    the column from both, which a sentence cannot do to the other table.
  - A join whose tables share a column is told both fixes, each before the
    join: rename this table's to keep both, or drop it to keep the other's.
  - A number given to `replace_text` or `split_text` is told to convert it
    with `to_text` first, as `trim` already was. It was shown only the
    arguments' shape, which put the number column back where it was refused.
  - A quoted table name is shown the reader's own sentence with the quotes
    off. A name that cannot be written plainly, such as `"sales data"`, is
    told so and given one that can.
- **Every refusal in Python is shown as `god.GodError`**, a verb's own and
  `god_table`'s included. Three said `god.columns.GodExpressionError` and two
  `god.tables.GodTableError`.
- The caret under `not (…)` reaches its closing parenthesis.
- `god_table`'s help says what happens to a blank or repeated header: a blank
  one is named by its place, as `column0`, and a name written twice arrives
  the second time as `x_1`. It said every name was kept as written.

### What the third test round found

- **A quantifier under `not` is pointed at the other one.** `not (any …)` was
  told to ask it in a `keep` of its own, which cannot say a negation. It is now
  told to turn it round: `every name … as not (…)`, and the other way for
  `every`.
- **A misspelled table is suggested from the reader's own scope.**
  `run("salse then take 3")` with `sales` defined says "Did you mean
  `sales`?", in R and Python alike.
- **A table with a nameless column, or two columns of one name, is named in
  the refusal**, so a reader passing several tables knows which to fix.
- **A quoted table name is told the quotes are the trouble**:
  `"sales" then take 1` says "Quotes are for text: `sales then take 10`".
- **Every refusal in Python is shown as `god.GodError`**, the name a reader
  imports. Most said `god.columns.GodError`.
- **An engine named by `GOD_CLI` is checked once for each path**, so pointing
  it at another engine partway through a session is said too.

### What the second test round found

- **A quantifier beside `&` is refused in Python too.** Written without
  parentheses, Python's `where_any(…) & (col.cost > 1)` took the `and` into its
  own question and answered, where R refused it. Both now write it as a group,
  and the refusal says to ask it in a `keep` of its own.
- **A table passed under another name is named** when the pipeline's table is
  missing: "It was given `slaes`, which it does not read." A misspelled
  `pipeline` argument to `run` is named too.
- **A very wide table is listed in part.** A refusal lists fifty of its columns
  and says how many more, where it listed all sixty thousand and R cut its
  copy short. The engine's check of a wide table no longer slows with the
  square of its width: 0.1 s at sixty thousand columns, where it was 2.7.
- **A refused pipeline shown at a Python prompt carries one of god's frames**,
  not two, and a question only a table can answer is shown as `GodError`.
- **Python whole numbers held as objects come back 64-bit**, as every other
  whole number does. A column of them with a hole came back `Int32`.
- `add_rows` from a misspelled table suggests the nearest, as `join` does.
- `help(name)`, `help(value)` and `help(kind)` each open a page of their own.
- A refusal raised while the query runs starts on its own line, as every
  refusal does, so R's `Error:` stands above it.
- An engine `GOD_CLI` names that is of another version is used, as asked, and
  said once a session. The install's message calls an engine too old to say
  its version just that.
- A date comes back to Python as pandas' `datetime64` at midnight, as before,
  since pandas has no date type; R keeps its `Date`.

### A Python pipeline answers a table's questions as R's does

`.region`, `["region"]`, `.shape`, `len()` and iterating, asked of a pipeline
that has not run, are refused in the grammar's words and point at `collect`,
as R's methods have. Python answered with its own `AttributeError` and
`TypeError`. `hasattr` and a notebook's display still work.

### `library(god)` no longer loads knitr

It asked for knitr at load wherever knitr was installed, which was most of the
time `library(god)` took. It now waits for knitr to arrive, the way it already
waited for dplyr.

### The README pages describe the package that ships

- Both packages' first example reads the manual's own table with
  `god_table("sales")`, makes the `margin` it totals, and shows the table it
  answers. It totalled a `margin` column no shipped table has.
- Both name `god_table` and how it reads a file of your own.
- R's page no longer says the install is always a binary: an R that installs
  from source, as Homebrew's and most Linux builds do, needs Rust.
- R's page no longer says every function has a help page; the verbs do, and
  the manual explains the functions.
- Python's page and the repository's no longer say the spelling differs in two
  places only, and the repository's text-form example is the sentence its R and
  Python examples write.
- PyPI's page links to the repository, the manual and the issue tracker.

### Help pages

- `help(look_up)` shows its required `otherwise` as `<required>`, not as an
  address that changes every session.
- `use_engine`'s example runs; `god_table`'s says why it does not.
- `god_table`'s refusal of an unknown `text =` column quotes a name holding a
  comma in its list of the table's names, so it reads as one name.

### The printed code answers with the query's columns, in the query's order

- After `widen … giving [...]`, printed dplyr, pandas and polars put the
  columns in the order `giving` names them, as the query does. pandas sorted
  them, and dplyr and polars took the order the data happened to hold.
- Printed PySpark puts a table's columns back in their order after `keep
  where matching(...)`, which moved the key to the front.
- Printed dplyr's `total`, `smallest`, `largest` and `join_rows` over no rows
  answer a missing value of the column's own type. They answered R's logical
  `NA`, so a total came back as a column of truths.
- Printed pandas writes `dt.day_of_week`, since `dt.dayofweek` is removed in
  pandas 4.
- The printed-code harness compares the columns in their order. It sorted
  them, which is why it agreed with all of the above.

### A misspelled argument in R is refused by its own name

R gathers an argument it does not know into `...`, and `sort`, `pick`,
`drop_missing`, `add_combinations` and `lengthen` read `...` as columns. So
`sort(revenue, desending = TRUE)` was refused as "`TRUE` is not a column name",
`sort(revenue, mising = "first")` sorted by a column called `first`, and
`add_combinations(region, product, bye = cost)` crossed three columns and
answered. Each is now refused by the misspelled name, with the nearest real
one.

R also read the grammar's functions by position, so a misspelled argument
name was dropped and names given in another order were swapped without a
word: `replace_text(product, put_there = "w", look_for = "W")` replaced
nothing. R now matches them by name, as Python does, and refuses a name a
function does not take. The vocabulary harness holds R's argument names to
Python's, function by function.

### A replaced column keeps its place

`add [revenue] as [revenue] * 2` used to move `revenue` after every other
column. It now stays where it stood, and a new column goes after all of them,
which is what dplyr's `mutate`, pandas' `assign` and polars' `with_columns` do,
and what the code `show_as` prints for each of them always did.

### A pipeline answers from its table as it was built

A Python pipeline built over a pandas frame now holds the frame as it was, so a
change made to it in place before `collect` no longer reaches the answer. R's
pipelines already worked this way, and the two languages gave different
answers to one sentence collected at one moment.

### Times come back in UTC in both languages

Python answered a time with a zone in the machine's own zone, so one sentence
showed a different clock on every machine and another in R. Both answer in UTC
now; the instant was always kept. A Python column of `datetime.date` values is
now a date to the grammar, as an R `Date` is, so `year()` answers it.

### Refusals arrive in the grammar's words

- A refusal raised while the query runs, such as `widen` meeting a missing name,
  begins `illegal:` like every other, and both languages show it without the
  database driver's own labels around it. R added three lines of them, which
  changed with the driver's version.
- A table with no columns is refused by name. In R it printed the engine's
  usage text, about command-line flags and shell quoting.
- An empty sentence is refused by the parser instead of the usage text.
- A join to a misspelled table now gets the engine's message, which names the
  tables that were given and the nearest one: "Did you mean `products`?".
- The caret under a refusal at the very end of a sentence stood one column
  further right in R than in Python.
- `summarize [margin] as total([margin])` on a table with no `margin` said the
  column was made by the same step. It now says there is no such column, and
  lists the ones there are.
- A quantifier anywhere but a `keep`'s whole condition gets the message about
  where it may stand. Python told the reader to close a parenthesis, and R that
  `where_any` was not a word.
- In Python, `previous(col.revenue, col.cost)` is answered about `previous`, and
  a table that is not one is refused by name instead of with `AttributeError`.
  A notebook shows a refusal as its message alone.
- In R, `startsWith(name, 3)` is no longer rewritten as text, so the grammar
  refuses the number itself.
- A comparison's caret starts at the column's `[`, not one character inside it.

### Two sentences that answered are refused

- `pick [region, region]` came back with a second column called `region_1`. A
  column named twice in `pick` is refused, as `add_combinations` already
  refused it.
- A name pattern with a brace inside a piece, `"{question_{year}"`, made a
  column called `question_{year`. It is refused.

### What is passed by name is a table, and is read

A name passed to `run`, `show_as` or `show_steps` that is not a table is
refused by name, so `show_as(p, ass = "sql")` no longer draws the default,
dplyr. A table passed and never read is warned about. `format` on a drawing
refuses an argument it does not take.

### The engine says its version, and the install checks it

`god-cli --version` prints the engine's version. The R package's install uses it:
an engine of another version found on `PATH` or above the source is passed
over out loud, and `GOD_CLI` naming one is refused. A `GOD_CLI` that names no
file, or a folder, is refused at install and at run time in both languages,
where it used to be skipped in silence.

### An install that fails says why

The R package's install names the cause it met: no Rust, a Rust older than the
engine needs (it is now checked before building), or a compiler the system
stopped, which almost always means memory ran out (the build is tried again
with one job first). Each comes with a fix a reader holding the package file
can use. Two of the three fixes it used to name needed the repository.

### A table of any width answers

A table whose column names passed the command line's limit, about sixty
thousand columns on macOS, failed in each language's process plumbing. The
column lists now go to the engine in a file when they are that long, through a
new `--columns-from`.

### The parity harness compares a refusal whole

It compared the first sixty characters, which is why it counted the `widen`
refusals alike while the two languages printed them differently.

### The R reference manual can be built as a PDF

Two help pages, `show_steps` and the `format` that turns its ladder into text,
pasted the ladder into their examples, and its box-drawing characters stopped
the PDF manual from being typeset. The examples now say what they print rather
than pasting it, and the package check in CI builds the manual, so a page that
cannot be typeset fails there.

### The R package is checked the way the package farm checks it

A new CI job builds the R package and checks it from outside the checkout,
with no engine path and the farm's own options, and fails on a warning. What it
would have caught was already on the farm: 0.2.3's tests named `reticulate`,
the book's bridge to Python, which `DESCRIPTION` does not declare, and the
check warned on all seven binary targets. The book's tab guard now says itself
whether it can run, so the tests no longer name the bridge.

### The R package is built from a `release` branch

The package farm builds god from a `release` branch now, rather than from
`main`, so a change can land on `main` and in the book without rebuilding the
released R package under its number. An R release is a push to `release` and
a request to sync.

### A name with a comma in it is written in quotes inside the bracket

A bracket trims the spaces around a name, splits at a comma and ends at `]`, so
a column called `price (USD, net)` or ` revenue` reached the engine whole and
could not be named in any sentence. Such a name is now written in quotes inside
the bracket, `["price (USD, net)"]`, and `[region, "price (USD, net)"]` is a
list of two. R and Python write the quotes themselves, so `` `price (USD,
net)` `` and `col["price (USD, net)"]` work in every verb, and so does a new
column given such a name. A misspelling near one suggests the quoted spelling,
and every message that lists a table's columns quotes them the same way. A name
that would need the quotes and also holds a double quote still cannot be
named, and the message says to rename it. The parity corpus carries a sentence
for it, and the two-languages appendix shows it live.

### Printed dplyr backticks the names in `rename`, `fill_missing` and a join

`show_as(..., "dplyr")` wrote the new name in a `rename`, the column in a
`fill_missing` and the keys of a `join_by` as they were, so a name with a space
or a comma in it broke the printed code. They are in backticks now, as every
other name it prints already was.

## 0.2.3 — 2026-10-26

### `widen` with no `giving` runs on DuckDB 2.0

DuckDB 2.0, released on 2026-10-21, refused every `widen` that works its
columns out from the data, saying a step of the query did not exist. A pivot
with no list of values runs a query of its own first, to find them, and 2.0
runs that query outside the steps before it. The query now writes those steps
inside the pivot, which runs on DuckDB 1.5 and 2.0 alike. A `widen` with
`giving` was never affected.

### The `join` example sorts on both columns it shows

The example on `join`'s help page sorted by `product` alone, so its two Widget
rows came back in one order in R's help and the other in Python's, and DuckDB
2.0 swapped Python's. It sorts by `product` and then `revenue` now, in both.

### The book and test workflows run on Ubuntu 26.04

GitHub's `ubuntu-latest` became Ubuntu 26.04, whose `sudo` ignores `-E`, and
the R setup step lost its environment there and stopped before installing a
package. Both workflows now pin the `r-lib/actions` release that runs on it.

### Printed pandas writes `join_rows` in an `add` with `by`

`show_as` stopped with an internal error for `join_rows` in an `add` with
`by`, because the pandas printer had no spelling for it there. It now writes
the lambda `summarize` uses, and the answer agrees with the query. The check
that runs the printed code had counted the failure as a refusal, so it said
nothing; it now counts only a refusal as one, and a test writes every
aggregate in an `add` with `by` through every printer.

### Two rules for missing values are confirmed

`rank` and `running_total` answering missing on a row whose own value is
missing, and `widen` refusing a row whose name is missing, were both decided on
2026-10-01 and are now confirmed. Both are entries below.

### An R package tarball never carries an engine left over from an install

A local `R CMD build` shipped whatever `god-cli` the last `R CMD INSTALL` had
left in `inst/bin/`, and installing that tarball trusted it, so a check could
run against an engine weeks older than the sources. The tarball now never
carries one. It builds its engine at install from the staged crates, as the
package farm's build always has, or takes the one `GOD_CLI` names, and says so
loudly when it has neither.

### Python hands a frame to the engine in whichever form it reads faster

Every pandas frame was converted to Arrow before a query, which is sixty times
faster for pandas' own text type and several times slower for text held as
Python objects, pandas 2's default, and for plain numbers. A frame is now
converted only when it holds pandas' text type. Measured on five million rows;
the answers are the same either way.

### The preface says once where the book's tables come from

It said that every table a page reads is published beside the book twice,
twenty lines apart, and a claim kept in two places is two places to correct.
The second now points back at the first.

### The book's cast is listed once

The tables every chapter has without loading them were listed in three places,
and the Python half bound names to tables by position, so swapping two names
in one list would have bound the wrong tables in Python alone, with nothing
said. They are listed once, in `book/cast.txt`, which the book's setup reads in
R and in Python and the preface's guard reads to measure how many pipelines
the cast carries. Python binds each table to its own name.

### `What it wrote` counts ten differences between the two SQL dialects

The chapter said the DuckDB and Spark queries differ in nine ways and named
them. A distinct count inside an `add` is now a tenth, written
`size(collect_set(...))` on Spark, and the chapter names it.

### Python writes pandas' missing values as `missing`, as R writes its own

R writes `NA` and `NaN` in a sentence as `missing`, and Python wrote `None`
that way but refused `NaN` and `pd.NA`, which are pandas' own ways of holding
a missing value. So `keep(col.a != np.nan)` could be written in one language
and not the other. All three are `missing` now. Infinity is still refused in
both languages: it is a number the grammar has no digits for, not an absent
one.

### The parity harnesses run a second fixture with a hole in every column

The parity fixture had no missing value anywhere, so every sentence agreed on
every engine and in every printed library for the reason that does not count.
`parity/holes/` holds the same tables with a hole in each column and a missing
key in both partner tables, and `check.py`, `spark.py` and `printed.py` now run
the whole corpus on both. Seventeen sentences join the corpus, one for each
kind of disagreement it found. The printed-code check also compares text as
text, tells R's missing value from its empty text, and compares row order
wherever the query settles it, found by running the query again on the rows
shuffled. Its first run found sixty disagreements, every one fixed in the
entries above.

### A grouped, tied or far-end `take` comes back in one order everywhere

After a grouped `take`, a `take ... with ties` and a `take_last`, the query
orders the rows it kept by the sort's keys, then the groups, then every other
column, so two rows tied on the sort's keys come back the same way round on
every engine. The ungrouped `take_last` had been left out, and two missing
values tied at the far end came back one way on DuckDB and the other on Spark.
The printed pandas, polars, PySpark and dplyr restated the sort's keys alone,
and printed dplyr's `slice_max` handed rows back largest first, so they now say
the whole order. Printed PySpark also ordered a summary, a `drop_duplicates`
and a `lengthen` with Spark's default, which puts a missing value first; it
says last, as the query does.

### An aggregate in `add` reads the sort above it, keeps its order, and runs on Spark

An aggregate in `add ... by` is worked out over each group and handed to every
row in it, which reorders the rows the way a window does, and the order a
`sort` asked for was not said again afterwards, as it is after
`running_total`. So `sort [when] then add [share] as [x] / total([x]) by [g]`
came back grouped in whatever order the engine chose. `first`, `last` and
`join_rows` there also ignored the sort and read the rows in the engine's
order. Both are fixed in the query and in the printed PySpark. On Spark,
`join_rows` in an `add` could not run at all, a distinct count there was
refused, and a `join_rows` of nothing was an empty text where DuckDB answers
missing; all three now run and agree.

### Python's `first_present` takes a value, as R's always has

The last place `first_present` looks is often a value, which is how a hole is
filled inside a sentence: `first_present(col.last, "")`, as `join_text`'s own
help suggests. Python read every argument as a column's name, so `"none"`
became a column called `none`, a `0` was refused, and the same sentence meant
different things in R and in Python. It takes values now, as R does.

### Printed polars reads `first_present`'s text fallback as text

`first_present([product], "none")` printed as `pl.coalesce([..., "none"])`, and
polars reads a bare piece of text in that list as a column name, so the
printed code failed looking for a column called `none`. It is `pl.lit("none")`
now.

### Printed dplyr restates the order the query settles

After a grouped `summarize`, `drop_duplicates`, `lengthen` and a `widen` with a
`by`, the query sorts by the columns that identify a row, so the same sentence
answers in the same order everywhere. The dplyr that `show_as` printed kept
the order rows arrived in instead, so `summarise(.by = region)` handed the
groups back in the order each was first seen, and a `take` after it took
`West` where the query took `East`. It now ends those steps with the
`arrange` the query means, unless a `sort` follows at once.

### `rank` and `running_total` answer missing on a row whose value is missing

A row with no value has no place among the others, and no total so far. The
query used to rank a hole after every value and repeat the total above it on
the hole's row, as if the hole had added 0; R's `cumsum` carried the hole to
every row below it; pandas and polars answered missing on that row and
carried on. The grammar now says what pandas and polars do: missing on the
hole's own row, and no other row changes. The printed PySpark and dplyr say
the same, and `Missing values` shows it. Separately, a printed `take ... with
ties` now counts a row whose key is missing where the sort put it: pandas and
polars left it out of every cut, and dplyr's slices did when the holes were at
the end being taken.

### Printed `to_text` writes a whole number whole

The query writes a whole number without a decimal point, however a language
stored it, and the printed code did not. pandas, polars and PySpark cast a
float column's 100 to `100.0`, and a number column becomes a float column in
pandas as soon as it has a hole. R's `as.character` writes 100000 as `1e+05`.
All four now write whole numbers as their digits. A number with a fractional
part is still written by each library's own rule, and polars and R can give a
digit or two fewer than the query.

### `widen` refuses a row with no name, rather than dropping it

A column is named by a value, and a missing value names none, so a row whose
name is missing has nowhere to go. `widen` dropped it in silence, with or
without `giving`, which is the harm it already refused for a value `giving`
does not list. It now refuses the same way, as the query runs, and says the
two ways out: `drop_missing` the rows, or `fill_missing` the hole and list the
filler in `giving`. `Rows into columns` shows it with the Sprocket sales,
which have no maker after the join. The package suites' expected `show_as`
text now carries the `na_matches = "never"` that printed dplyr joins gained
above.

### Printed dplyr makes no combination out of a missing value

`add_combinations` crosses the values a column holds, and a missing value is
not one of them, so it makes no combinations, and the rows that hold one are
kept as they are. tidyr's `complete` crosses `NA` like any other value, so the
dplyr that `show_as` printed made rows for a missing region or product. It now
names each column's present values.

### A printed aggregate of nothing answers what the query answers

A total of no values is missing, not zero, and the book shows it: a
combination that was never sold reads as missing until `fill_missing` says it
was zero. The printed pandas, polars and dplyr all totalled nothing to 0, and
dplyr's `smallest` and `largest` of nothing were infinities. They now answer
missing, and so does a `join_rows` of nothing in all four printers, where it
was an empty text. polars and dplyr counted a missing value as one more
distinct value in `unique_count`, and pandas' `first` and `last` skipped a hole
where the grammar's words read the row whatever it holds. A `widen` cell gets
the same answers, and a combination the table never had counts 0 distinct
values there, as the query says. polars' `widen` with `unique_count` had been
counting rows rather than distinct values.

### A printed condition keeps no row whose answer is unknown

A comparison with a missing value is neither true nor false, and `keep` keeps
only the rows where its condition is true, so a hole is dropped by `[region] is
"West"` and by `not ([region] is "West")` alike. Printed pandas kept it in the
second: numpy answers True for `!=` over a hole, and `~` turns the False it
gives every other comparison into True. It now pushes `not` in to the
comparisons and says `.notna()` where a hole would otherwise be kept, which is
the filter a careful pandas user writes. A comparison kept as a value, `add
[big] as [revenue] > 200`, is printed as a nullable boolean that is missing
where the query's is. Printed dplyr's `in` and `contains` answered FALSE for a
missing value, so their negations kept it; they now answer NA.

### Printed joins never match a missing key, and a polars full join keeps its key

A missing value equals nothing, itself included, on every engine a sentence
runs on, so a row whose key is missing finds no partner. pandas' `merge` and
`isin` and dplyr's joins pair a missing key with a missing key by default, so
the code `show_as` printed for `join` and `matching` could match rows the query
never would. Printed dplyr now says `na_matches = "never"`; printed pandas
leaves the other table's missing-key rows out of the match and, in a full join,
hands them back unmatched. Separately, a printed polars full join now coalesces
its key: a row only the other table had came back with its key missing.

### Printed pandas keeps a group whose key is missing

pandas' `groupby` drops the rows whose key is missing unless told otherwise,
and the query, dplyr and polars all keep them as a group of their own. So the
pandas that `show_as` printed for a grouped `summarize` answered one group
short, and a grouped `take`, a window or a share in `add ... by` answered
missing for those rows. Every grouping it prints now says `dropna=False`.
`widen`, and `lengthen` into several values, are printed as a `groupby` and an
`unstack` rather than `pivot_table`, which drops the same rows and, told not
to, builds every combination of two keys, including ones the table never had.

### A column's name reaches the engine whole, and two it cannot use are refused

The bindings describe a table to the engine as a list built from `,`, `=` and
`:`, and the engine trimmed the spaces around each name. So a column called
`price (USD, net)` was cut in two at its comma, and one called ` revenue`,
which a header written `id, revenue` produces, lost its space: a sentence
naming `revenue` passed the check and then failed in the engine. Both
languages now send those characters, `%` and every space as `%XX`, and
`--columns` decodes them, so a name arrives as it is. A table with two columns
of one name, or a column with no name, is refused before the pipeline is
checked, because a sentence naming it could not say which. And when the
nearest name to a misspelling is one a `[ ]` cannot hold, because it begins or
ends with a space or holds a comma or a bracket, the message says to rename it
in R or Python first.

### A table in a dotted R variable works, written with an underscore

To the grammar a dot joins the parts of a catalog name, as in `shop.orders`,
so a data frame held in `my.data` was asked for as the table `data` in a schema
called `my`, and every pipeline on it failed with the engine's catalog error.
A variable in an R session is never a catalog name, so R now writes such a
name with an underscore, `my_data`, at the head of a pipeline and in `join`,
`add_rows` and `matching`, and `format` shows the name it used. Two different
tables that would share one name are refused.

### A guard holds every example's tabs to one table, in one order

The first page promises that the tabs of an example answer with the same
table, and nothing checked it: one guard proved the tabs exist, and the parity
harness compares its own sentences rather than the book's. A new guard runs
every page the way the render does, R and Python both, and compares what the
run, R and Python tabs of each example produce, values and row order alike. It
found one more disagreement on its first run, a join shown whole whose rows
came back in a different order in each language, and that example now sorts.
It needs the book's virtualenv, and says so and grades nothing where there is
none.

### `god_table` reads a file the same way in R and in Python

R's `read.csv` and pandas' `read_csv` made one file into two different
tables: an empty text cell was `""` in one and missing in the other, `None` was
text in one and missing in the other, `T` was truth in one and text in the
other, a repeated or blank header broke one of them, and a row with an extra
field became a phantom row in R. Both languages now read the file with DuckDB,
through a query the engine writes, so one file is one table: the same names,
values and missing cells. An empty field and `NA` are missing, a date stays
text until `to_date` reads it, and a row with the wrong number of fields is
refused. `god-cli --read-csv` prints the query.

### The rendered-book check fails a render that stopped partway

Quarto exits 0 when a chapter's code fails and leaves the pages after it
unwritten, and the check that grades the rendered book graded the 44 pages
that were left and called the book clean. It now requires a page for every
chapter, appendix and page source.

### `god_table` says what went wrong, waits a minute at most, and matches a name exactly

A table that could not be found or fetched was reported in the download's own
words, and in Python it was not a `GodError` at all. It is god's message now,
the same in both languages, and it says whether the name is unknown or the
copy could not be fetched. Python waited forever on a connection that never
answered; both languages give up after 60 seconds. And `data/Sales.csv` no
longer answers to `god_table("sales")` on a Mac while Linux fetches the book's
own `sales`: the file's name has to match.

### `to_text` writes a whole number whole, whatever a language stored it as

The grammar has one kind of number, but `to_text` let the storage decide. R
holds 7 as a double and Python as an integer, so `to_text([n])` answered
`"7.0"` in R and `"7"` in Python, and `characters` of it counted 3 against 1.
A whole number is now written whole however it is stored. A fraction keeps its
point, and text that only looks like a number is left exactly as it was.

### Breaking: `take`, `first`, `last` and `join_rows` after a `join` ask for a `sort`

A join hands its rows back in the order the engine matched them, and that
order was different in R and in Python on the same engine. `take 3` after a
join returned three different rows in the two languages, and `first` and
`last` by a group traded values; the manual's own page on joins showed it.
These four words read the rows in the order they are in, so after a join they
are now refused until a `sort` says which rows come first, or until a step that
sets an order of its own, such as `summarize`. The message gives the sort to
write. A grouped `take` and `take_last` were already refused there.

### A grouped `take` lists what it kept in the same order every time

Groups whose kept rows tied on the sort's keys came back in an order that
changed between runs, so `sort [revenue] descending then take 1 by [product]`
listed two products that each kept a 200 either way round. Ties in that order
are now broken by the groups, then by every other column, the rule `summarize`
and `drop_duplicates` already follow. `with ties` does the same.

### A table named in parts can be the other table in a join

`shop.orders then join shop.products by [product]` is a join the book says a
name in parts allows, and it did not run. The query reached the other table's
columns through `"shop"."products".*`, which DuckDB's parser refuses; the
joined table now has a name of its own inside the query. Printed PySpark wrote
the other table bare in `join`, `add_rows` and `matching`, so `shop.products`
was a Python name nothing defined; it is looked up with `spark.table` now, as
the head already was. The chapter on running somewhere else shows the join
live.

### The preface says only what is true about where its tables come from

It said nothing in the book is typed rather than read, while one chapter types
a stand-in warehouse, and it said reading one file settles whether the two
languages agree. Reading one file means the values are written once; the two
languages still read a CSV with their own readers. Both sentences now say what
is true. The preface's examples of a reader's own table used `orders` and
`codes`, names the book already publishes in another shape, so following them
returned the wrong table; they use `invoices` and `zips` now, and so does
`god_table`'s help page in both languages.

### Every table a chapter reasons from is shown on its page

Moving the example tables into files left nine of them read and never
printed. The chapter on missing values said `latest` fills a run of holes, in
a table whose holes appeared nowhere on the page, and four refusal examples
refused tables the reader could not see. `hourly`, `logged`, `restocks`,
`twice`, `late`, `managers`, `overlap`, `codes` and `places` are each shown now,
where the prose first needs them.

The refusal examples no longer load their table inside the refusal, either. A
table that could not be read used to stand where the refusal belonged.

### `god_table(..., text = "code")` keeps the column as text in Python too

Python read a single name given to `text` one letter at a time, so
`text = "code"` kept nothing as text while R kept the column. A column named in
`text` that the file does not have is now refused in both languages, in the
same words, where R warned and Python said nothing. And Python's name check
now refuses a name ending in a newline, as R's already did, instead of letting
it fail inside the download.

### A number in a pipeline keeps every digit it was written with

R wrote a number with seven significant digits, so
`keep(amount >= 123456.78)` filtered on `123456.8` and returned other rows than
the same sentence in Python. `options(digits = 3)` rounded further, and
`options(OutDec = ",")` refused every decimal. Python cut a number at ten
decimal places, so `1e-12` became `0.0`, and it refused a numpy number such as
the result of `sales.revenue.max()`.

Both languages now write a whole number whole, and anything else with the
fifteen significant digits that reproduce it, or the seventeen a computed value
like `0.1 + 0.2` needs. So the two write one sentence, and the parity corpus
carries a sentence for each mistake.

### A refusal example whose table could not be read no longer passes as one

The guards that prove every refusal in the book still refuses counted any error
in a refusal example as the refusal. So an example that loaded its table inside
the refusal, and found no table, passed: the page showed "cannot open URL ...
404" where the refusal belonged, and the build went on. Both guards now fail
it. In Python a refusal is what the example's own `except GodError` catches,
because that is what the page prints; anything else is a traceback.

### The refusal guards read the book's own tables, and pass with no network

The two guards that prove every refusal in the book still refuses ran the
book's setup from the repository root. There `god_table` finds no `data/`
folder, so it fetched the published copy of every table instead. Both test
suites therefore failed without a connection, and with one, the guards checked
the website's tables rather than the tree's. They now run the setup from
`book/`, where it finds `book/data/`. A setup that fails now stops the guard
with a message naming the chunk, where it used to leave the refusals running
against whatever tables happened to be defined.

Both suites now run these guards with the network cut off, so a table fetched
from the website fails the check instead of passing it.

### `god_table` says what it can do, in the preface and on its help page

Both said the cast was eight tables and stopped there. Every table the book
uses is published beside it, the smaller ones a single chapter needs included,
and a reader's own tables work the same way: put `invoices.csv` in a `data/`
folder and `god_table("invoices")` reads it, offline.

The preface now also says the two things a reader finds out the hard way
otherwise. A name is a name rather than a path, so a `/` or a `..` is refused.
And a CSV cannot record what kind of thing a column holds, so a column of `01`,
`02`, `03` arrives as the numbers 1, 2, 3 unless you say
`god_table("zips", text = "zip")`.

### No chapter types a table any more

Every example table in the book is now a CSV beside it, read with `god_table`
and shown. Eleven more were typed into the page that used them: `orders`,
`managers`, `codes`, `overlap`, `restocks`, `scores`, `steps`, `edges`, `late`,
and the two that both went by `readings`. The closing worked example reads its
two, `returns` and `places`, the same way.

Those two were the reason a reader could not trust the name. `readings` meant
one table in the reshaping chapter and two others in the chapter on missing
values, so `god_table("readings")` handed back one of the three with no
warning. They are `hourly`, one sensor reporting over time, and `logged`, two
sensors doing the same. The name now means one table.

What is still written out on a page is the stand-in warehouse one chapter
builds to show god running somewhere else, the table of translations in the
two-languages appendix, and the two tables a page computes about itself.

### `god_table` keeps a column's name in R, where it used to rewrite it

R's CSV reader renames anything that is not a syntactic name unless it is told
not to, so a header of `order date` arrived as `order.date` in R while the
Python half of the same helper read the same file and kept `order date`. One
file, two column names, in the one place a reader is told the two languages
agree.

The grammar allows the name everywhere else, `[order date]` in the text form,
backticks in R and `col["order date"]` in Python, so the reader that fetches it
has no business renaming it. Of the tables published with the book, only
`orders` is affected: its `order date` is the name the two-languages appendix
uses to show one.

### The manual pipes into `collect` and `show_as` instead of wrapping the pipeline in them

Both take the pipeline as their first argument, so `pipeline |> collect()` and
`pipeline |> show_as("sql")` are the same calls written the way the book teaches
everything else: left to right. Thirty-four `collect` calls and ten `show_as`
calls across twenty-five pages were wrapped and are now piped.

Most of the `collect` calls are inside refusal examples, where the wrapping put
a bracket before the table and its partner after the mistake the example is
about. Every refusal message was compared before and after: byte for byte the
same.

Python keeps the wrapped form, because it has to. R's `|>` is syntax that
rewrites the call; `>>` needs an object on its right, and `collect` and
`show_as` are ordinary functions there. It is the same class of difference as
`format(p)` against `p.written()`, which the two-languages appendix already
sets out.

### The manual reads its tables instead of typing them

Every example table the book computes from is now read from `book/data/` with
`god_table`, the same one call the preface shows a reader, rather than being
typed out twice in the setup, once for R and once for Python.

Typing them is how the two languages drifted apart. Written by hand, `revenue`
was a double in R and an integer in Python, so `to_text([revenue])` answered
`"100.0"` on one side and `"100"` on the other. The hazard was known and one
table was written carefully against it; four were not. Reading the CSV removes
the second copy, for every table at once and for every table anybody adds
later.

No page changed. Fifty of the book's fifty-seven rendered pages are
byte-identical, and the rest differ only by a build date, a version number, a
plot's random element id and a timing the page measures about itself.

## 0.2.2 — 2026-08-21

### This changelog now records every change, and `NEWS.md` is where the release notes are

It used to hold only what someone using god could see, which left the work that
makes the grammar trustworthy — guards, harnesses, the reading of the manual —
with no public trace at all. Between two releases a reader could not tell
whether anything had happened.

So it takes everything now. `NEWS.md` is written at each version bump by
selecting the entries a user or a reader would actually notice, which is where
the "would you care?" question is asked from now on.

### The manual read against the engine, all fifty-seven pages

Every page of the book was read against what the engine actually does, a page
at a time, and the corrections applied. It is worth saying what that found,
because none of it was visible to any check: every page rendered, every example
ran, and every guard was green the whole time.

What was wrong was what the prose *claimed*. Pages described their own tables
and drawings incorrectly. Counts had frozen while the thing counted grew: six
dialects that were nine, three tests over four, five libraries that were four.
Sentences stated universals the engine does not honour, like "every aggregation
ignores the absent ones" or "a refusal names the nearest word", both true of
some cases and not others. One page sent readers to a cluster without the one
argument that makes a cluster query correct. A recipe recommended a workaround
that another chapter warns against. And `take_last` had gone missing from the
page a reader arriving from dplyr opens.

Where a claim was checkable it is now checked, and one new guard came out of
it: every count in the prose that names something the engine can count is held
to the engine's own answer.

### Windows say where the missing values go, so the two engines answer alike

Sorting was pinned to *missing last* already. What read that order was not: a
window carried the sort's keys and left its placement behind, so a column with
holes in it framed one way on DuckDB and another on Spark. `rank` over
`10, missing, 30, 20` answered `1, 4, 3, 2` in one place and `2, 1, 4, 3` in the
other, every rank different, and `previous` handed back different values.

It is settled now, in one rule: a window frames the way the sort above it
framed. Say `missing first` and the counting moves with it.

```r
sales |> sort(revenue, missing = "first") |> add(place = row_number())
```

The same was true of the orderings god adds for you, the ones that keep a
`summarize`, a `drop_duplicates`, a `lengthen` or a `widen` handing its rows
back the same way twice. A grouping column with a hole in it put that group at
opposite ends on the two engines, and in printed polars as well. All of them say
it now.

If you grouped by a column with holes, or ranked one, the answer you got from
one engine has changed to agree with the others.


### Sorting says where the missing values go, and now it means the same thing everywhere

`sort` used to leave the answer to whichever tool was underneath, and they do
not agree: DuckDB, dplyr and pandas put the absent rows last, polars puts them
first, and Spark puts them first going up and last coming down. The same
sentence returned different tables depending on where it ran.

It is pinned now. **Missing values sort last, in both directions**, and every
target is told so explicitly. Say `missing first` when you want the other way:

```r
sales |> sort(revenue, missing = "first")
```

```python
sales >> sort(col.revenue, missing="first")
```

It applies to the whole sort rather than to one key, because one of the targets
can only say it that way.

If you sorted a column with holes in it and read the answer off polars or
Spark, that answer has changed.

### `join_rows`, a group run together into one line

`join_text` reaches across the columns of one row. `join_rows` reaches down the
rows of a group and hands back a single piece of text:

```r
sales |> sort(product) |> summarize(sold = join_rows(product, ", "), by = region)
```

```python
sales >> sort(col.product) >> summarize(sold=join_rows(col.product, ", "), by=col.region)
```

A missing value is skipped, the way every other aggregate skips one — which is
the opposite of `join_text`, where a missing part makes the whole answer
missing. The order is the order the rows are in, so a `sort` before it is what
makes the answer the same every time.

Inside `rolling` it is refused, and says why: both SQL engines will join text
over a moving window, and pandas and polars have no such thing, so the sentence
would answer where it runs and be unspellable where it prints.

### The package card carries the current sticker again

The hex on R-universe was the one drawn before the nose became `then`, because
`man/figures/logo.png` is a separate rendering from the book's and had not been
redrawn since August 8. It is rendered from the same SVG the book uses.

The refusal for a bad `god_table` name reads `It is not a path and not a file
name.` where it used to join those with a dash. The wording is the same; the
dash was outside ASCII, which `R CMD check` refuses inside R code, and it had
turned seven of the package farm's nine targets amber.

### `look_up`, the lookup table

Written values become written values, pairs side by side, and the `otherwise`
says where a value with no pair goes:

```r
sales |> add(region = look_up(code, "W", "West", "E", "East", otherwise = code))
```

```python
sales >> add(region=look_up(col.code, "W", "West", "E", "East", otherwise=col.code))
```

The `otherwise` is required. Naming the column keeps unpaired values as they
were, `missing` (`NA` in R, `None` in Python) drops them, and a written value
is a default. Those three endings are the whole difference between the two
functions dplyr gives this idea (`replace_values`, `recode_values`) and the
two polars gives it (`replace`, `replace_strict`), so god writes the ending
rather than naming the word twice — and refuses to guess it, because half the
neighbouring tools assume one way and half the other.

A pair may send a value missing, which is how "this value means absent" is
written: `look_up(x, "", missing, otherwise = x)` turns empty text into a
proper hole. The pairs are written values on both sides; a computed test or a
computed answer is `when`'s job, and the refusals say so. A value looked up
twice is refused, and so is looking up `missing`, with `fill_missing` named
instead.

### `hour` reads a time, and says so when there is none

`hour` used to answer on a column that carries no time. What it answered
depended on where the pipeline ran: **0 when god ran it, and an error when the
same sentence was printed as polars and run there.**

A plain date has no hour in it, so it is now refused, wherever the date came
from — a column your table already had, or one `to_date` made:

```
illegal: `hour` reads the time of day a column carries, and a plain date
carries none, so this would be nought on every row. It wants a column that
arrived carrying one, which `to_date` does not make
```

`hour` still reads any column that arrived carrying a time, which is how it was
always meant to be used:

```r
stamps |> add(h = hour(at))
```

```python
stamps >> add(h = hour(col.at))
```

Where the values are text, the conversion belongs above the pipeline —
`as.POSIXct` in R, `pd.to_datetime` in Python. **`year`, `month`, `day` and
`weekday` are untouched** and still read a date of either sort.

**Nothing else changes.** A date and a date-carrying-a-time compare, sort and
join against each other exactly as before, and `pick where kind is "date"` picks
columns of both, as it always did.

### Printed pandas and polars agree with the engine about `to_date`

Both kept the time where every other target dropped it, so a pipeline printed
to pandas or polars and run there could answer differently from the same
pipeline run by god. They now make a date, as DuckDB, Spark, dplyr and PySpark
always did.

Printed pandas also stopped crashing on a column holding both
`2026-01-02 14:30:00` and `2026-03-15`: `pd.to_datetime` raises on mixed
formats, where the engine parses them without complaint.

### `standard_deviation`, the tenth aggregation

How spread out a column is, in `summarize`, broadcast in `add ... by`, and in
`widen`'s cell. It is the sample deviation, which is what R's `sd`, pandas'
`.std()`, polars' `.std()` and both SQL engines' `stddev` all mean by their
bare word, so the answer does not change with the engine. A group of one row
answers missing, because one value has no spread.

```r
sales |> summarize(spread = standard_deviation(revenue), by = region)
```

```python
sales >> summarize(spread=standard_deviation(col.revenue), by=col.region)
```

It earned its word by having no composition: the variance can be written out,
and the deviation is its square root, which the grammar does not have.
Variance stays a composition, the deviation squared.

### `rolling`, an aggregate of the last few rows

A seven-row average, sliding, is one word wrapping another:

```r
sales |> sort(day) |> add(week = rolling(average(revenue), 7), by = region)
```

```python
sales >> sort(col.day) >> add(week=rolling(average(col.revenue), 7), by=col.region)
```

The aggregate goes inside, one of `total`, `average`, `median`, `smallest`,
`largest` and `standard_deviation`, and the number says how many rows the
window holds, the row itself included. It needs a `sort` before it, like every
window, and `by` restarts it for each group.

A window that is not yet full answers missing, and so does a full window with
a missing value inside it: six values are not the seven-row average. That is
how pandas, polars and data.table answer by default too, so the printed code
and the query agree without a word. `first`, `last`, `row_count` and
`unique_count` are refused inside it, each with the reason and the spelling to
use instead.

### A window inside a function's arguments is refused

`total(rank([x]))` used to check and then die in the engine, and
`round_below(running_total([x]))` quietly lost the order it walked. Both are
now refused up front, with the repair named: make it a column, then use the
column. Windows still compose through arithmetic, comparisons and `when`,
which carry the order down.

### The window-as-filler refusal points at `latest` now

`fill_missing [x] as previous([x])` is still refused, and the message now
names the spelling that fills a whole run of holes, `sort` then
`add [x] as latest([x])`, instead of the one-row workaround it used to
recommend.

### A refusal arrives as words, in Python too

An uncaught refusal used to print three frames of god's own plumbing before the
message, so a sentence refused in Python looked like a defect and the same
sentence refused in R looked like an answer. Now it reads the way R's does, with
your own call at the top:

```
Traceback (most recent call last):
  File "<stdin>", line 1, in <module>
    collect(sales >> keep(col.nope > 1))
god.columns.GodError:
illegal: there is no column called `nope`. The table has: region, revenue
```

### `god_table` reads a local copy before it reaches the network

It now looks for a `data/<name>.csv` in your working directory, or in any
directory above it, and only fetches the published copy if there is none. Keep
a folder of your own and nothing needs a connection; keep none and it works
exactly as before.

```r
sales <- god_table("sales")     # data/sales.csv if you have one
```

```python
sales = god_table("sales")
```

A name is now checked to be a name. `god_table("../somewhere/else")` is refused
with a message saying what a name is, because a name that used to make a bad
web address now also names a file on your disk.

Thirteen more of the book's tables are reachable by name: `contacts`,
`listed`, `mixed`, `notes`, `patchy`, `pupils`, `repeats`, `sensors`,
`sittings`, `sparse`, `stamps`, `stocked` and `twice`. Between them they cover
every chapter fixture the manual computes from, so any example in the book can
now be reproduced with one call.

### One question, asked of many columns at once

`pick`, `add` and `summarize` have always taken a rule instead of a list of
columns. `keep` did not, so asking eight score columns one question meant
writing it eight times joined by `or`. Now it takes the same rule, with `any`
or `every` in front:

```r
survey |> keep(where_any(startsWith(name, "q"), value > 3))
survey |> keep(where_every(startsWith(name, "q"), value > 3))
```

```python
survey >> keep(where_any(name.starts("q"), value > 3))
survey >> keep(where_every(name.starts("q"), value > 3))
```

The text form is `keep where any name starts "q" as value > 3`. A rule that
matches no column is refused rather than answered, because nothing is true of
no columns and everything is, and neither answer is one you could have meant.

### `latest`, for the last value that was there

Fills a hole with the most recent value above it, in the order a `sort` has
declared. `by` restarts it for each group.

```r
readings |> sort(taken_at) |> add(reading = latest(reading))
```

```python
readings >> sort(col.taken_at) >> add(reading = latest(col.reading))
```

**If you were using `first_present(x, previous(x))` for this, it was filling
only one row.** That is what the refusal message and this changelog used to
recommend, and on a run of two holes it left the second one empty without
saying anything. `latest` fills the run. The old advice is corrected
everywhere it appeared.

### `take` can keep the rows level with the cut

`take 3` gives three rows. If the third and fourth are tied on the sort key,
which one survives was the engine's choice. `with ties` keeps both:

```r
scores |> sort(descending(points)) |> take(2, ties = TRUE)
```

```python
scores >> sort(descending(col.points)) >> take(2, ties=True)
```

It needs a `sort` in front of it, and the row count is no longer something you
can read off the sentence, which is why it has to be asked for. Coming from
dplyr, note that `slice_max` keeps ties by default and this does not.

### `remainder`

What is left over after dividing: `remainder(col.n, 3)`. For every third row,
for buckets, for asking whether a number is even.

The answer takes the sign of the divisor, so `remainder(-7, 2)` is 1. That is
R's answer and Python's; SQL engines give -1, and god now gives the same answer
wherever it runs.

### `to_whole` is now `round_below` and `round_above`

`to_whole` is gone, and writing it gets a refusal that names both replacements.

It had two problems and they had the same cause. It gave different answers on
different engines — `to_whole(7.5)` was 8 when the pipeline ran and 7 when the
same pipeline was handed to R or pandas and run there. And nobody could tell
from the name which way it went, because the name did not say.

The cause of both is that it was not a conversion. god has one kind of number,
so `to_whole` turned a number into a number: it was a rounding wearing the
`to_` prefix, and the prefix made it look like a type change nobody needed to
think about.

```r
sales |> add(each = round_below(revenue / 7), pages = round_above(revenue / 7))
```

```python
sales >> add(each = round_below(col.revenue / 7), pages = round_above(col.revenue / 7))
```

`round_below` always goes toward the smaller number and `round_above` toward
the larger, so `round_below(-5.5)` is -6 and `round_above(-5.5)` is -5. A value
that is already whole does not move under either. Both give the same answer on
every engine god runs on or prints to.

They are `below` and `above` rather than down and up because spreadsheets round
"down" toward zero, which would make -5.5 into -5. One word meaning two things
depending on which tool you were last in is the thing this grammar exists to
avoid.

There is no word for the nearest whole number, because you can write it:
`round_below(col.x + 0.5)`.

**This changes answers**, in two ways. A pipeline that used `to_whole` will now
refuse rather than run, and the replacement you pick may return a different
number than `to_whole` did on negatives.

### `join` on a key the two tables name differently

Real tables rarely agree on what the key is called: one holds `id` and the
other holds `customer_id`. Until now `by` took a single name used on both
sides, so the only way through was to rename a column first and rename it
back afterwards. Say both names instead, with `is` between them, and this
table's comes first:

```r
orders |> join(customers, by = customer_id == id)
```

```python
orders >> join(customers, by = col.customer_id == col.id)
```

The answer keeps this table's name for the key, so the rest of the sentence
goes on reading the way it was written. Keys of both kinds mix in one `by`,
separated by commas, and `matching` takes the same form:

```r
sales |> join(managers, by = c(product, region == area))
sales |> keep(matching(listed, by = product == item))
```

The text form is `join managers by [region] is [area]`.

### `previous` and `following` take how far to look

One row back is still what you get by default. A second argument says how
many, which is what a year-over-year comparison on monthly rows needs:

```r
sales |> sort(month) |> add(year_ago = previous(revenue, 12), by = region)
```

```python
sales >> sort(col.month) >> add(year_ago = previous(col.revenue, 12), by = col.region)
```

It has to be a written whole number rather than a column, because a distance
that changed from row to row would be a different question. Nought is refused
as the column itself, and a negative is refused by naming the word that goes
the other way.

### dplyr no longer takes god's verbs away, in R

god and dplyr share four names: `collect`, `pick`, `rename` and
`summarize`. Attaching dplyr after god handed all four to dplyr, and a
pipeline given to one of them stopped with R's own complaint rather than
an answer:

```
no applicable method for 'collect' applied to an object of class "god_pipeline"
```

It also named a spelling nobody typed, answering about `summarise` when
the line said `summarize`.

Three of the four are generics, and god now gives each of them a method,
so `collect`, `rename` and `summarize` write the same sentence and
return the same table whichever package was attached last:

```r
sales |> keep(region == "West") |> dplyr::summarize(takings = total(revenue))
```

`pick` is the exception. dplyr's `pick` is not a generic, so nothing can
be registered for it; write `god::pick` where both packages are
attached.

Attaching god does not load dplyr, and never did.

## 0.2.1

### `take_last`, for the rows at the far end

`take` gives the rows a pipeline reaches first. `take_last` gives the
ones at the other end, in the order the `sort` asked for:

```r
sales |> sort(revenue) |> take_last(3)
```

```python
sales >> sort(col.revenue) >> take_last(3)
```

Sorting the other way and taking the first three returns the same rows
backwards, which is a different table and usually not the one you
wanted. `by` works here as it does on `take`: the last of each group.

**It always needs a `sort` before it**, where a bare `take` does not.
The rows a pipeline reaches first are at least the rows it reached
first; the rows at the far end are a claim about an end, and a table
does not have one until something says which way it runs.

### One exception to catch, in Python

`GodExpressionError` was not a `GodError`, so `except GodError` — the
line every chapter of the manual teaches — did not catch it. A mistake
the binding spots before a sentence is built, like passing a whole table
where a column belongs, escaped the handler and crashed. It is a
`GodError` now. One idea, one exception to catch.

### A column position says what it was handed

Passing a whole table where a column belongs used to print the entire
table into the error message. It now says that it is a table and how to
name a column of it. Passing a list says to write the columns one at a
time; passing a computed value says to make it a column with `add`
first; anything else is named with its kind. In R, the message said the
verb twice — "`sort` names a column in sort" — and now says it once.

### R 4.1 is the stated minimum, and now it is the true one

The R package said it needed R 4.0. It needs 4.1, and always has: a
pipeline is written with `|>`, the native pipe, which arrived in 4.1. On
4.0 the package could not have installed at all. Anyone on 4.1 or later —
which is anyone who could ever have used it — is unaffected.

## 0.2.0

Three new words, and a worked example on every one of them. `pip install
-U grammar-of-data` in Python; R-universe serves the same version as
`god` on its next sync.

### Every word now has a worked example, in both languages

`?keep` in R and `help(god.keep)` in Python each show a small table going
in and the answer coming out. Every verb, every function and every
grammar word has one, and the two languages show the same example: the
same table, the same numbers, in each language's spelling.

```r
?add_combinations
```

```python
help(god.add_combinations)
```

Eight aggregations — `total`, `average`, `median`, `smallest`,
`largest`, `first`, `last` and `unique_count` — had no Python
documentation at all and now answer `help()`. `first` and `last` say
that they want a `sort` before them, which is the part that bites.

Three R help pages did not exist: `?add_combinations`, `?show_steps`
and `?format.god_steps`. They do now.

### `add_combinations`, for the rows that are not there

Group a table by region and product and the combination nobody recorded
is not a zero in the answer. It is not in the answer. `add_combinations`
makes every combination of the values two columns already hold into a
row, so the gap becomes a line you can read:

```r
sales |>
  add_combinations(region, product) |>
  fill_missing(revenue = 0) |>
  summarize(sold = total(revenue), by = c(region, product))
```

A new row is missing in every other column, and `fill_missing` is where
you say otherwise. That is two steps rather than an argument on purpose:
a region that sold none sold zero, and a sensor that was switched off
did not record a zero, and only you know which one you have.

The values come from the table and nowhere else, so a month with no rows
anywhere is never invented. Nothing already in the table is touched: no
row is dropped, reordered or filled in, including one whose value is
missing.

`by` makes the combinations inside each group instead of across the whole
table, which is what keeps students from being crossed against another
school's questions:

```python
sittings >> add_combinations(col.student, col.question, by = col.school)
```

Two columns or more, always. One column crossed with nothing is the
values it already holds, so the sentence is refused rather than handing
the table back unchanged.

### `join_text`, for putting text together

The grammar could take text apart with `split_text` and had no way to join
it back. `join_text` is that word, and a separator is written where it
goes rather than set somewhere else:

```r
sales |> add(label = join_text(region, " ", product))
```

**A missing value anywhere makes the whole answer missing**, which is the
rule addition already follows. Several engines quietly do the opposite,
dropping the absent part and handing back the rest, so a label built from
a name nobody recorded comes back looking finished. To fill the hole
instead of losing the row, say what to fill it with:
`join_text(first, " ", first_present(last, ""))`.

Numbers are refused rather than converted, and the message names
`to_text`, because how a number should look is a decision you make.

### The drawing is a diagram now

`show_steps` drew a ladder of text and colored it. On a page that is a
picture of a terminal. It draws a diagram instead: each step's columns
are a block of chips, so the block is as wide as the table is. A
`summarize` that takes five columns away draws a third of the width of
the one above it, and a join draws more. You see what a step did before
you read what it was.

A wide table wraps rather than running off the page, and the columns
that left wrap the same way, so a table with forty columns is drawn with
forty columns and nothing is counted or hidden.

At a console it is still the ladder, because that is what the rest of a
session looks like.

### See what a pipeline does to the table, before it runs

`show_steps` draws a pipeline step by step: the table as it stands once
each step has run, with the columns that step makes marked and the ones
it takes away marked where they leave. Nothing executes — the grammar
already reads the whole sentence against the columns before anything
runs, and this is that reading, drawn.

A second table gets a row of its own under the step that reads it, so a
join shows what crossed over and what matched, and the three ways a
second table can take part are drawn apart: a join brings columns and
may multiply the rows, a `matching` brings nothing and can only remove
them, `add_rows` brings rows and leaves the columns alone.

**A sentence god refuses is still drawn**, as far as it checked, with
the refusal under the words that stopped it. So when a column is missing
because an earlier step took it away, the drawing shows where it went —
which is the question an error message on its own cannot answer.

At a console it prints as text. Inside a notebook or a rendered document
it draws itself instead, and neither is something you ask for.

```r
sales |> join(products, by = id) |> summarize(gross = total(revenue), by = region) |> show_steps()
```

```python
god.show_steps(sales >> god.join(products, by=col.id))
```

### The book answers the technical reader

A new appendix, the machine underneath, answers the four questions a
technical evaluator asks: where the work happens (an engine, handed the
whole pipeline as one query), when it runs (one surface, always lazy),
who optimizes it (the engine's planner, which is the point of arriving
whole), and what happens when data outgrows the machine (the frame is
the ceiling on one machine; the warehouse and cluster path is the
answer at scale, and the missing file-scan is recorded honestly in the
coverage appendix). The phrasebook also gains a hard case: one
six-step pipeline, a join through a rank, written out in full in all
seven of `show_as`'s targets, so the claim that translation does not
thin with complexity is shown rather than stated.

### Asking a pipeline a table's question now refuses, in R

`nrow(pipeline)`, `names(pipeline)`, `pipeline$column` and both bracket
forms used to answer `NULL`, or worse: `names` handed back the plan's own
internals, and `sum(pipeline$revenue)` was 0, a plausible number computed
from a question that never ran. Each now refuses and names the repair,
which is always the same word: `collect` first, then ask the table.
Python has always stopped the same slip with its own `TypeError`, so the
two languages now fail it the same loud way. The chapter on laziness
shows the refusal and closes with the rule in one sentence: display runs
a pipeline for free; anything else asks with `collect`.

## 0.1.0

On PyPI as [`grammar-of-data`](https://pypi.org/project/grammar-of-data/):
`pip install grammar-of-data`, then `import god`. The same version ships on
R-universe as `god`. Everything below landed between the first release and
this one.

### A window can no longer fill a hole

`fill_missing [x] as previous([x])` used to compile, with no sort demanded,
so what filled the hole depended on an order nothing had declared — the one
place in the grammar where that could happen. It is refused now, and the
refusal names the spelling that says the same thing with the order settled:
`sort`, then `add [x] as first_present([x], previous([x]))`. Filling with a
plain value is unchanged.

### `show_as` on a sentence that names two tables

Asking for the translation of a text pipeline with a `join` in it used to fail
in both languages — R stopped on an error about a condition, Python with a
refusal that described only the head table. `show_as` now finds every table the
sentence names, the way `run` always did: in your scope, passed by name, or,
where an engine has been given, described by the engine that holds it. A
pipeline built from the verbs was never affected.

### The book measures where the speed lives

A new appendix holds the performance question to the framing the preface
states: the grammar's own toll is clocked live while the page is built,
about five milliseconds per pipeline, and beside it sits a dated record
of six operations on twenty million real taxi rows across god, dplyr,
data.table, pandas and both spellings of polars, every answer proven
identical across all seven implementations before any time was read.
The numbers are read from the committed measurement files, never typed,
and the page says plainly that the record ages: the engine is the
story, not the language.

### Python pipelines on large frames run about three times faster

The binding hands a pandas frame to the engine as an Arrow table now,
because the engine re-analyzed a registered frame on every query: on
twenty million rows, registration alone cost 1.7 seconds per pipeline
and now costs a twentieth of that, and grouped queries dropped by up to
eight times. Answers are unchanged, and the parity harness proves it
sentence by sentence. A frame Arrow cannot convert keeps the old road,
because slower is not wrong.

### The book's tables, one call away

`god_table("sales")` fetches any table from the book's cast, in either
language, from the copies published beside the book itself — so the rows in
your session are the rows every page was computed from, and nothing ships
stale inside a package. The helper is deliberately not named the way the
sibling package names its own: the two are meant to be loaded together, and
neither should mask the other's tables.

### The composition rules are one table, and you can ask for it

`god --seats` prints where each kind of function can stand: every seat and
every kind, stands or refused, with the note the cell carries. The engine's
own tests run every cell through the parser and checker, so the table cannot
drift from what the engine does. A new appendix in the book prints the same
grid, and a new law joins the others: well-formed is enough. A sentence the
seats accept is answered however strange it is, and a refusal always stands
on a law and names what to write instead, never on "nobody would want that".

### The whole vocabulary meets you on one early page

Right after the first pipeline, a new chapter lays out every word the
grammar has, asked from the engine while the page builds, so a new reader
sees how small the thing they are learning is before meeting it one word at
a time. The appendix carrying the same list stays as the reference card.

### A refusal now carries its spelling

Filling a `widen` cell with a window function was refused with a direction
in words alone; the message now writes the repair out: make the place a
column with `add`, then widen from that.

### A column named with a space now runs from R

A column called `order date`, written the way R writes any such name, in
backticks, used to stop with the engine's usage text: the R launcher handed
the column list to the shell unquoted, so the name split at the space. It is
quoted now, and a test in each language holds the trip open. Python was
already correct, and spells such a name `col["order date"]`.

## 0.0.1

The first release. On R-universe since 2026-08-08 as `god`, installable as a
binary with no toolchain. The Python wheels are built and tested in CI; the
PyPI release, as `grammar-of-data`, is next.

### The book grew from a reference into a book

Every teaching chapter now opens with a question about data and follows its
first example with the same sentence in the grammar's own words, which the
build parses. The verb chapters share one declared shape, ending with what
travels with the verb and what it refuses, live in both languages. Part I
gained a reading-practice and a writing-practice chapter, the book gained a
cookbook part organized by question, a chapter collecting the nine design
laws, an afterword with the only exercise the book assigns, an appendix
mapping the verb you know in dplyr, pandas or SQL to god's words, and an
honest appendix of what this grammar does not do, each gap with its exit.
The examples run on a bigger cast: fifteen orders across a year, a wide
survey, and Gapminder's 1,704 rows where scale is the lesson. The grammar's
lineage is now cited on the page, Codd 1970 onward.

### A share of the whole works, in every spelling

`add [share] as [revenue] / total([revenue])`, with no `by`, used to render a
bare aggregate: the SQL engines demanded a grouping nobody wrote, PySpark
raised, and with a `by` PySpark and pandas quietly ignored the grouping,
pandas totaling the whole table where the group was asked. All fixed: the two
SQL dialects write the window (`OVER ()` for the whole table), PySpark writes
`.over(Window.partitionBy(...))`, and pandas reaches the group through
`groupby(...).transform(...)`. One shape pandas genuinely cannot spell, a
grouped aggregate of an expression, is now refused with the one-step repair
named, rather than answered wrongly. Two corpus sentences pin all of it, on
both engines and all three printed targets.

### `add_rows` can name the table at the head

`sales then add_rows sales` used to be refused as "no other table was
described", which told you to do the thing you had just done. Doubling a table
is a legitimate thing to say, and the head table now counts as described.

### The engine is found the same way in both languages

The order, everywhere: `GOD_CLI`, then the source tree's own build, then the
engine bundled with an installed package, then the working directory's tree,
then the `PATH`. Before this, a bundled copy outranked `GOD_CLI` in both
languages, R never looked at the `PATH`, and Python looked at it before the
source tree — so the two languages could quietly run different engines.

### Every refusal in Python is a `GodError`, including the late one

One refusal fires while the query runs rather than before it: `widen` on a
name that appears twice. It used to arrive as the database driver's own error
type, so `except GodError` missed it. It arrives as a `GodError` now, with
the engine's words intact, and one `except` covers every refusal there is.

### A condition asked for a yes or no refuses, in Python

`col.region == "West"` is a column expression, and Python's `and`, `or`, `in`
and `if` used to read it as plain truth — an object is truthy by default, so
every one of them quietly answered yes. Asking now refuses, naming `&`, `|`
and `~` as the spellings that mean it. Notebook probes against `col` no longer
get an expression back either, so a frame's tab-completion stays honest.

### The command line refuses a flag it would have dropped

A second `--as`, a second schema for the head table, or two `--columns` for
one table is now an error naming the repeat, where the last one used to win in
silence.

### The polars translation of `to_date` keeps the time

`show_as(..., "polars")` wrote a cast to a date, so a text timestamp lost its
clock and `hour` on it could not run. It writes `str.to_datetime` now, which
is what the executing engines already meant.

### Help pages, so `?keep` answers

Every export of the R package now has a help page. `?keep`, `?summarize`,
`?lengthen` and the rest used to say there was no documentation, though the
explanations had been written all along — they were in the source and nothing
turned them into pages.

Two of them were also wrong in a way only the rendered page showed: `lengthen`
and `widen` describe a name built from pieces, `name = "{question}_{year}"`, and
the braces were being eaten. The page taught a shape that would not have worked.

### The R package installs on a machine that has never seen this repository

Installing used to need a copy of the engine already built beside the package, so
it worked where god had been developed and nowhere else. The source tarball now
carries the engine's sources and compiles them during installation, which takes a
few seconds and needs [Rust](https://rustup.rs/) on the machine.

```r
install.packages("god_0.0.1.tar.gz", repos = NULL, type = "source")
```

If you already have an engine, point at it and skip the compile:

```r
Sys.setenv(GOD_CLI = "/path/to/god-cli")
```

An install that can find no engine and no way to build one now **refuses**,
naming every place it looked and every way to fix it, rather than succeeding into
a package that cannot answer a pipeline.

### Windows

Both packages now find their engine on Windows, which neither did before: the
file is called `god-cli.exe` there, and both were asking for `god-cli`.

### `god.__version__` reports the version you installed

It said `0.0.0.dev0` regardless.

### `show_as` in Python returns the query instead of printing it

`show_as` prints in R and returns invisibly. In Python it printed *and* returned
a visible string, so a notebook showed the query twice, or showed it once and
then again as a quoted string with the newlines spelled out. It now returns, and
the value it returns shows itself as the query rather than as a quoted string, so
the Python line is the same as the R one:

```python
show_as(sales >> keep(col.region == "West") >> take(10), "dplyr")
```

It is still a string, so `.strip()`, `.splitlines()` and the rest still work. If
you were relying on the printing, wrap the call in `print`.

### The manual is a book now

Parts, chapters and appendices, in a teaching order. The six verbs come first,
so a reader who stops after them can answer real questions about a table;
reshaping is next; and everything after that adds one idea at a time.

Among the appendices: the two languages, which was a chapter. Every word in
the grammar on one page, generated from the engine's own vocabulary. And the
same sentence written out in every dialect `show_as` prints, for anyone
arriving from one of them.

A closing chapter shows god and gog together: one question from a badly shaped
table to a drawn plot.

The book also has a dark theme now, and a toggle for it.

### Two fixes found while writing those chapters

`add(share = revenue / total(revenue), by = product)` produced a query no engine
would run. The share of a group total works now.

In Python, `upper(trim(col.raw))` was refused as "not a column name". Any value
can go inside `lower` and `upper`, the way R and the text form already allowed.


### A table in a warehouse, named and run where it lives

```
shop.orders then summarize [total] as total([revenue]) by [region]
```

A table's name may have parts now, the way a catalog names one. Dots join them
at the head of a pipeline and in `join`, `add_rows` and `matching`. Everywhere
else a dot still means nothing, so a column is unaffected.

Each part is quoted as its own name in the query, which is what makes it find
the table rather than look for one whose name contains dots.

**Running it somewhere else.** In R, `use_engine(connection)` points god at any
`DBI` connection, which includes `sparklyr` and `odbc` against a warehouse.
Tables it already holds are found by name, described without being fetched, and
never copied up to it. Call `use_engine()` to come back.

In Python there is nothing to say. A Spark frame carries its session, so a
pipeline over Spark tables runs on Spark and one over pandas tables runs where
you are. The answer arrives in the same form you asked with: pandas in, pandas
out; Spark in, Spark out, still on the cluster. A pipeline mixing the two is
refused rather than quietly moving one of them.

### Your pipeline in pandas, polars or PySpark

```r
show_as(sales |> keep(region == "West") |> take(10), "polars")
```

`show_as` had four answers and now has seven: `sql`, `spark`, `dplyr`, `pandas`,
`polars`, `pyspark`, and `god` itself. Ask any pipeline what it would be in the
dataframe library you already use, and get something you can paste.

This is the way out at the edge of the vocabulary. A small grammar covers most of
what people do and never all of it, so the question is what happens when you
reach the end, and the answer is that you are handed the same sentence in a tool
you already know.

Every one of them is now checked by running it rather than by reading it. The
printed code is executed against the same tables as the pipeline it came from,
and the two must return the same rows.

### Dates, and looking along the rows

```r
diary |> sort(on) |> add(so_far = running_total(x), before = previous(x))
```

**Dates.** `year`, `month`, `day`, `weekday` and `hour`. `weekday` counts Monday
as 1 wherever you run it, which is the grammar's numbering rather than the
engine's: asked plainly, one engine calls a Friday 5 and another calls it 4.

**Along the rows.** `running_total` adds up as it goes, `previous` and
`following` look one row back and one row on. All three need a `sort` in front of
them, because a total *so far* means nothing until something has said in what
order, and all three say so if they do not get one. `by` restarts them for each
group.

Adding a column with any of these now keeps the row order the `sort` asked for.
It did not before: computing a window regroups the rows and nothing put them
back, so the same pipeline could hand back its groups in a different order.

With these, everything the grammar set out to be able to say, it can say.

### Tidying text, converting values, and `between`

Nine more words.

```r
messy |>
  add(name = trim(raw)) |>
  add(first = split_text(name, " ", 1), size = characters(name))
```

**Text.** `trim` takes the spaces off both ends. `characters` counts them.
`replace_text(x, "a", "b")` looks for the text itself rather than a pattern.
`split_text(x, " ", 1)` gives one piece, counting from 1, and empty text where
there is no such piece.

**Converting.** `to_number`, `to_whole`, `to_text` and `to_date`. Every
conversion begins `to_`, and nothing converts a column on your behalf. Ask a text
function for a number and you are told which conversion you wanted.

**`between(x, low, high)`** counts both ends, the way SQL and dplyr both do.

### `when`, for answering one way or another

```r
pupils |> add(band = when(score >= 90, "A", score >= 70, "B", otherwise = "C"))
```

The arguments come in pairs, a question and then what it gives, and the first
question that is true wins. Leave out `otherwise` and a row that matched nothing
is missing. Every answer has to be the same kind of thing, because they all end
up in one column.

It is `when` rather than Python's own `if`, in Python too. Writing
`"A" if col.score >= 90 else "B"` would decide the answer once, while the
pipeline was being built, and throw the question away without reporting anything.

### The same pipeline runs on Spark

`show_as(pipeline, "spark")` writes the pipeline as Spark SQL, and `--as spark`
does the same from the command line. The sentence does not change; what executes
it does.

```r
show_as(sales |> summarize(revenue = total(revenue), by = product), "spark")
```

The two dialects differ in five places and none of them is yours to remember: how
a column is quoted, how a backslash inside a text value is written, `EXCEPT`
rather than `EXCLUDE`, `raise_error` rather than `error`, and how rows from a
second table are appended.

Where Spark cannot say what a sentence means, you get a refusal rather than a
query that says something close. Its pivot has to be told which columns to make,
so a `widen` without `giving` is refused for Spark and named as such.

Every pipeline in the test corpus now runs on both engines and is checked to
return the same table.

### A pipeline renders as a table in notebooks and documents

Printing a pipeline inside Quarto, R Markdown or Jupyter now gives a table
rather than console text. In R it prints exactly as the table it returns would,
so the document's own `df-print` setting decides the format. In Python a
pipeline offers HTML to anything that asks for it, which is what Jupyter and
Quarto look for.

At an ordinary prompt nothing changes. A console is not a document, and console
output is what the rest of a session looks like.

### Reshaping: `lengthen` and `widen`

Two new verbs. `lengthen` turns columns into rows and the table grows taller;
`widen` turns rows into columns and it grows wider. Direction is in the name so
there is nothing to look up.

```r
answers |> lengthen(q1, q2, q3)
answers |> lengthen(q1, q2, q3, name = question, value = mark)
```

Both verbs use the same two words, and the verb says which way they flow: `name`
always points at the column holding column names, `value` at the column holding
values. Left unsaid, the two columns are called `name` and `value`, so
`answers |> lengthen(q1, q2, q3) |> widen()` returns the table it started from.

`lengthen` chooses its columns the three ways `pick` does: by listing them, with
`all_but(id)`, or with `where(startsWith(name, "q"))`.

**Column names that hold two things** are written as the shape of the name:

```r
terms |> lengthen(all_but(id), name = "{question}_{year}", value = mark)
```

Braces mark a piece, and the text between them is what separates the pieces.
Writing `{value}` for a piece says that piece picks which value column the row
belongs to, so `"{medium}_{value}"` turns `air_mean, air_max, sea_mean, sea_max`
into a `medium` column beside a `mean` and a `max`.

For `widen`, `by` says which columns identify a row, `missing` says what an empty
cell holds, and `giving` says which columns it makes:

```r
marks |> widen(name = question, value = mark, by = student,
               missing = 0, giving = c(q1, q2))
```

Two rows wanting the same cell is refused rather than silently resolved. Saying
what should happen is a value rather than a new argument: write
`value = average(mark)`.

Without `giving`, the column names come from the data, so nothing can know them
before the query runs and no step may follow the `widen`. With `giving`, the rest
of the pipeline is checked as usual, a value the data holds that you did not list
is refused instead of dropped, and empty cells can be filled.

### The verbs, as Python

A pipeline can now be written as ordinary Python, with `>>` and `col.name`.

```python
from god import *

(sales
  >> keep(col.region == "West")
  >> add(margin = col.revenue - col.cost)
  >> summarize(margin = total(col.margin), orders = row_count(), by = col.product)
  >> sort(descending(col.margin))
  >> take(10))
```

It is the same sentence as the R one below, and differs in two things: the pipe
is `>>` rather than `|>`, and a column is `col.name` rather than a bare name.

Two rules come from Python rather than from the grammar. Comparisons joined by
`&` need parentheses, because `&` binds more tightly than `==`. Negation is `~`,
because `not` cannot be overloaded.

Membership and the missing test are methods, since Python's `in` cannot be
reached: `col.region.is_in(["West", "East"])` and `col.cost.is_missing()`, with
`~` for either one's negation. `all_but` inverts a `pick`, in both languages.

Passing a `set` to `is_in` works and sorts the values first, because Python's
hashing changes between runs and the same pipeline has to read the same way every
time. A list keeps the order you wrote.

### The verbs, as R

A pipeline can now be written as ordinary R, with the native pipe and bare
column names.

```r
sales |>
  keep(region == "West") |>
  add(margin = revenue - cost) |>
  summarize(margin = total(margin), orders = row_count(), by = product) |>
  sort(descending(margin)) |>
  take(10)
```

The six verbs are `keep`, `pick`, `add`, `summarize`, `sort` and `take`.
`descending` marks a sort key, and `all_but` inverts a `pick`. Aggregations are
written as they always were: `total`, `average`, `median`, `smallest`,
`largest`, `first`, `last`, `unique_count` and `row_count`.

Writing the pipeline as text still works and still runs the same query. It is
the form for places with no language to bind into, such as a database cell or a
configuration file.

### Nothing runs until you ask

A verb returns a pipeline rather than a table. Printing one runs it; `collect()`
returns the table when you want it directly.

This is also what protects you when a name collides. god's `sort` replaces base
R's for the session, and a pipeline handed to some other package's `sort` has no
meaning there, so it stops rather than returning a plausible answer.

### R's own spellings are translated

You write R, and the verbs write the grammar. `==` becomes `is`, `!=` becomes
`is not`, `&` and `|` and `!` become `and` and `or` and `not`, `%in%` becomes a
set, `is.na(x)` becomes `x is missing`, `TRUE` becomes `yes`, and `NA` becomes
`missing`.

A set of values has to be written out, as `c("West", "East")`. Naming a variable
that holds them is refused rather than guessed at.

### `rows()` is now `row_count()`

The expression that counts rows was called `rows()`, which named the things being
counted rather than the value it returns. Every other function names its value:
`total(x)` gives you the total, `average(x)` the average. `rows()` could be read
as the rows themselves, or as their order, and was.

```r
summarize(orders = row_count(), by = product)
```

It pairs with `unique_count(x)`, which counts distinct values of a column.

### `take` can take the first rows of each group

```r
orders |> sort(id, descending(seen)) |> take(1, by = id)
```

The latest row per id, keeping every column, in one clause. `take(3, by = id)`
gives the top three of each group.

It needs a `sort` before it, and is refused without one, because "the first rows
of each group" means nothing until something has said first by what. That is the
difference between this and pandas' `drop_duplicates(subset=)`, which answers the
question either way and only sometimes answers it the way you meant.

### Refusals say what to write instead

Sixteen messages that named a problem now also name the fix. Naming a subset on
`drop_duplicates` offers both spellings that work; comparing text to a number
says to convert one; filling a number column with text says what to fill it with.

### The rest of the vocabulary

`add_rows`, `drop_duplicates`, `rename`, `drop_missing` and `fill_missing`.

```r
sales |> rename(earned = revenue)
sales |> drop_missing(revenue) |> fill_missing(cost = 0)
sales |> drop_duplicates() |> add_rows(more_sales)
```

```python
sales >> rename(earned = col.revenue)
sales >> drop_missing(col.revenue) >> fill_missing(cost = 0)
sales >> drop_duplicates() >> add_rows(more_sales)
```

**`rename` puts the new name first**, the way assignment reads and the way every
other verb that makes a column already works. If you are arriving from pandas,
read the pair twice: `rename(columns={"old": "new"})` is the other way round, and
both spellings are legal here.

**`drop_duplicates` takes no columns.** Naming a subset means different things in
pandas and in dplyr, and pandas' meaning is unspecified about which row survives.
Write `pick` first and the sentence says exactly what you meant.

Rows come back in a settled order, because dropping repeats says nothing about
the order of what is left and an answer that reorders itself between runs is not
predictable.

**`add_rows` needs both tables to have the same columns.** A column on one side
only is refused rather than filled in with missing values: that is either a
mistake or a decision, and you are the one who knows which.

**`fill_missing` will not change what a column holds.** Filling a number column
with text is refused.

### `join`

Another table's columns, matched on the columns that say which rows correspond.

```r
sales |> join(products, by = product)
```

```python
sales >> join(products, by = col.product)
```

Leave `by` out and god matches on the names both tables share, then tells you
which it chose. It is never silent about a choice you did not make.

`unmatched` says whose unmatched rows survive, because that is the only thing
that varies between the four joins you may know by name:

| `unmatched =` | Which unmatched rows survive | Called elsewhere |
|---|---|---|
| `"this"` (the default) | this table's | left join |
| `"none"` | neither table's | inner join |
| `"both"` | both tables' | full join |

There is no `"other"`. A right join is this join with the tables the other way
round, so it adds no meaning and gets no word.

Three things are refused rather than guessed: a key that is a different kind of
thing in each table, a key one table does not have, and a non-key column that
exists in both, which would otherwise come back twice under a name you did not
choose.

One thing god cannot tell you: if the other table has more than one row per key,
your rows multiply. That is a fact about your data rather than about your
pipeline, and the checker never sees a row.

### `lower` and `upper`, and case in a name test

```r
mixed |> pick(where(startsWith(tolower(name), "q")))
mixed |> keep(tolower(region) == "west")
```

```python
mixed >> pick(where(lower(name).starts("q")))
mixed >> keep(lower(col.Region) == "west")
```

The name tests match exactly, so `name starts "q"` does not find `Q1_score`.
There is no flag for that, because a name is text and text has a case: fold it
and ask the question. The same two words work on a value.

Folding every name automatically would be wrong, since two columns can differ
only by case.

### Choosing columns by what they hold

```r
survey |> pick(where(kind == "number"))
survey |> summarize(where(kind == "number", average(value)))
```

```python
survey >> pick(where(kind == "number"))
survey >> summarize(where(kind == "number", average(value)))
```

`kind` is one of `"number"`, `"text"`, `"truth"` or `"date"`. It sits in the same
`where` as a name test, so the two join:
`where(kind == "number" & startsWith(name, "q"))`.

The `summarize` above names no column at all, so it keeps working when the table
gains one. This is dplyr's `where(is.numeric)` and pandas' `select_dtypes`.

### One value, applied to every column that matches

```r
survey |> add(where(startsWith(name, "q"), value * 10))
survey |> summarize(where(endsWith(name, "_score"), average(value)), by = region)
```

```python
survey >> add(where(name.starts("q"), value * 10))
survey >> summarize(where(name.ends("_score"), average(value)), by = col.region)
```

`value` stands for the column being worked on. The matched columns keep their
names, because `add` already means make or replace.

This is dplyr's `across`. It needed no new verb: the pattern is the same one
`pick` takes, and `value` is the other half of the pair `name` belongs to.

Everything that applies to a value you wrote out applies here too. Asking
`summarize` for something that does not collapse a group is refused, and the
message names the column rather than the pattern. `show_as(..., "god")` shows
what it expanded to.

### Choosing columns by the shape of their name

When a table has thirty columns and you want the eight beginning with `q`:

```r
survey |> pick(where(startsWith(name, "q")))
```

```python
survey >> pick(where(name.starts("q")))
```

`name` is the word for whichever column is being considered. Three tests apply to
it, `starts`, `ends` and `contains`, and they join with `and`, `or` and `not`.

```r
survey |> pick(where(endsWith(name, "_score") | name == "respondent"))
```

A pattern that matches no column is refused rather than handing back a table with
no columns.

### `starts`, `ends` and `contains`

The same three tests ask what is **inside** a column.

```r
sales |> keep(startsWith(region, "W"))
sales |> keep(grepl("adge", product, fixed = TRUE))
```

```python
sales >> keep(col.region.starts("W"))
sales >> keep(col.product.contains("adge"))
```

R spells them with base R's own `startsWith`, `endsWith` and `grepl`, which the
verbs translate. Python spells them as methods, for the same reason `is_in` and
`is_missing` are methods.

The subject is always written, which is why `pick(where(...))` says `name`. It
means `starts` never quietly changes what it is testing.

The value is matched literally, so searching for `"100%"` finds a percent sign
rather than matching everything.

### `first_present`, for when the value is in one of several columns

```r
contacts |> add(reach = first_present(mobile, landline, email))
```

```python
contacts >> add(reach = first_present(col.mobile, col.landline, col.email))
```

The mobile where there is one, otherwise the landline, otherwise the email. SQL
and dplyr both call this `coalesce`.

Two things about it, and both are places people are usually surprised.

The columns are a **priority order**, not a set. It reads left to right and stops
at the first one that has a value, so writing them in a different order gives a
different answer.

The only thing it skips is a **missing** value. A zero, an empty text and a `no`
are all values, and they come back. If you want zero treated as missing too, say
so in a step of its own.

Every column has to hold the same kind of thing, since one of them is going to be
the answer. If all of them are missing for a row, the answer for that row is
missing.

### `rank` and `row_number`

Every row can be given its place.

```r
races |> add(place = rank(descending(score)), by = heat)
```

```python
races >> add(place = rank(descending(col.score)), by = col.heat)
```

**Ties share a place and the next value skips it**, the way a race is scored:
1, 2, 2, 4. That is what people mean by rank, so it gets the word. dplyr calls
this one `min_rank`.

`descending` marks the column exactly as it does in `sort`, and `by` restarts the
numbering inside each group.

`row_number()` numbers the rows 1, 2, 3, 4 and never ties. It takes no argument,
so it can only mean the order the rows are already in, and it is refused without
a `sort` before it rather than answering differently on different runs. `rank`
says what it goes by, so it never needs one.

A place can only be made with `add`. Asking for one inside `keep` is refused,
because a place is worked out over the rows that are left and so cannot be what
chooses them. Make the column and then filter on it, or use `sort` then
`take 3 by group`, which the message names.

dplyr's other four, `dense_rank`, `percent_rank`, `cume_dist` and `ntile`, are
not here. They are real but specialist, and four more words that everyone has to
tell apart is a poor trade for them.

### `except` is now `all_but`, in both languages

The marker that inverts a `pick` is `all_but`, spelled the same in R, in Python
and in the text form.

```r
sales |> pick(all_but(cost, region))
```

```python
sales >> pick(all_but(col.cost, col.region))
```

It was `except`, which Python had to write `except_`, because `except` is a
Python keyword. That was the one word in the vocabulary spelled differently in
the two languages, and there is no longer any such word.

`all_but` also reads as what it does. "pick all but cost and region" is the
sentence; "pick except cost and region" was not quite English. And `except` was
borrowing SQL's name for a different job: SQL's `EXCEPT` removes rows, while this
removes columns.

Writing `except` now names the word that works, and so do `exclude`, `drop`,
`omit` and `without`.

### `matching`, for when you want the rows and not the columns

Sometimes you do not want another table's columns. You want to know which of your
rows appear in it. That is a question about a row, so it is written as one.

```r
sales |> keep(matching(products, by = product))     # the rows with a partner
sales |> keep(!matching(products, by = product))    # the rows without one
```

```python
sales >> keep(matching(products, by = col.product))
sales >> keep(~matching(products, by = col.product))
```

Nothing is added. You get the columns you started with and fewer rows, which is
why it is not spelled `join`. `by` works as it does on `join`, and leaving it out
means the same thing: god matches on the names both tables share and says which
it chose.

**It cannot multiply your rows, and a join can.** If the other table has three
rows for a product, joining gives you three rows back for each of yours. Asking
whether a partner exists does not: a row either has one or it does not, and how
many it has never reaches the answer. Where you want "the rows that appear over
there", this is both the shorter sentence and the safe one.

`matching` is the whole question `keep` asks rather than one part of one, so it
does not combine with `&`. Ask it in its own step, and the refusal says so.

```r
sales |> keep(matching(products, by = product)) |> keep(revenue > 100)
```

### A step sees the table as it arrives

Every value in one step is worked out from the incoming table, so a column made
in a step is not available to the other values in that same step. Use two steps;
the second sees the first.

```r
sales |> add(margin = revenue - cost, doubled = margin * 2)   # refused
sales |> add(margin = revenue - cost) |> add(doubled = margin * 2)
```

Replacing a column is a different case and works, because the old value is on
the table when the step begins: `add(revenue = revenue * 2)`.

This differs from dplyr's `mutate` and pandas' `assign`, which both let a later
column read an earlier one in the same call. The refusal now says so and names
the spelling that works, instead of reporting a missing column you can see
yourself writing.

### Better messages

Calling a verb on something that is not a table now names the function god
replaced and how to reach it:

```
god's `sort` orders the rows of a table, and `c(3, 1, 2)` is not a table.
  For R's own, write `base::sort(c(3, 1, 2))`.
```

### The engine is found where you built it

Both packages now look for the engine at `target/release/god-cli` when running
from a source tree. Before this, the message telling you to run
`cargo build --release` named a fix that did not work: you ran it, nothing
changed, and setting `GOD_CLI` by hand was the only way through.

### The manual

Every example is written twice, in an R tab and a Python tab, above one
explanation. Click the language you write and the other is one click away rather
than one chapter away.

Both tabs are executed when the book is built, so a tab showing a table is a tab
whose code ran, and the two tables come back from the same engine. The chapter
before the verbs is the exception: it is about the two places the languages
differ, and there they are not the same sentence.

Every table on every page is computed by running the code above it. Nothing is
pasted.
