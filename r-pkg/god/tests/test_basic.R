# The R launcher, checked against the rows that come back.
#
# Run from the repository root:
#
#     GOD_CLI=target/release/god-cli Rscript r-pkg/god/tests/test_basic.R
#
# **The package is loaded the way a user loads it**, through `NAMESPACE`, rather
# than by sourcing the files. Sourcing skips the namespace entirely, so a
# function can pass every test here while being invisible to `library(god)`.

suppressMessages({
  library(DBI)
  library(duckdb)
})

# **This file runs in two situations and has to tell them apart**, because the
# paths here are relative to the repository root and only one of those
# situations has a repository.
#
#   * From the repo root, as the development suite. The package is loaded from
#     source with `pkgload::load_all()`, which honors the hand-written
#     `NAMESPACE` (`export_all = FALSE`), so a missing `export()` fails right
#     here — the class of defect plain `source()` can never see, because
#     `source()` bypasses `NAMESPACE` entirely.
#
#   * Under `R CMD check`, from `<pkg>.Rcheck/tests/`, where `r-pkg/god` does not
#     exist and the package has *already been installed* into the check library.
#     There, loading the installed copy is not a fallback but the point: it is
#     the thing being checked.
#
# **Testing for pkgload before testing for the repository is what broke this**,
# and it broke it everywhere at once: the farm's first build of god failed on all
# eight targets with pkgload's "does your project have a DESCRIPTION file?",
# which says nothing about god and points at no fix. The package had installed
# cleanly on every one of them.
pkg_src <- "r-pkg/god"
if (dir.exists(pkg_src)) {
  # The files in `R/` are not the package without its `NAMESPACE` and the C in `src/`.
  if (!requireNamespace("pkgload", quietly = TRUE)) stop("this suite loads the package with pkgload: install.packages(\"pkgload\")")
  pkgload::load_all(pkg_src, export_all = FALSE, quiet = TRUE)
} else {
  library(god)
}

passed <- 0
failed <- 0

check <- function(label, actual, expected) {
  if (isTRUE(all.equal(actual, expected))) {
    passed <<- passed + 1
    cat(sprintf("  ok    %s\n", label))
  } else {
    failed <<- failed + 1
    cat(sprintf("  FAIL  %s\n        wanted: %s\n        got:    %s\n",
                label, paste(format(expected), collapse = " "),
                paste(format(actual), collapse = " ")))
  }
}

check_error <- function(label, expr, expected_fragment) {
  message <- tryCatch({ force(expr); NULL }, error = function(e) conditionMessage(e))
  if (is.null(message)) {
    failed <<- failed + 1
    cat(sprintf("  FAIL  %s\n        it was accepted, and should not have been\n", label))
  } else if (grepl(expected_fragment, message, fixed = TRUE)) {
    passed <<- passed + 1
    cat(sprintf("  ok    %s\n", label))
  } else {
    failed <<- failed + 1
    cat(sprintf("  FAIL  %s\n        wanted a message containing: %s\n        got: %s\n",
                label, expected_fragment, message))
  }
}

# The same fixture the Rust suite uses, so the two can be compared by eye.
sales <- data.frame(
  region  = c("West", "West", "West", "West", "East"),
  product = c("Widget", "Widget", "Gadget", "Gadget", "Widget"),
  revenue = c(100, 200, 300, 150, 500),
  cost    = c(40, 50, 100, 50, 100),
  stringsAsFactors = FALSE
)

cat("\nthe pipeline, end to end\n")

answer <- run("
sales
  then keep where [region] is \"West\"
  then add [margin] as [revenue] - [cost]
  then summarize [margin] as total([margin]), [orders] as row_count() by [product]
  then sort [margin] descending
  then take 10
")

check("columns come back in the grammar's order", names(answer), c("product", "margin", "orders"))
check("it is a data frame",                       is.data.frame(answer), TRUE)
check("two products survive the filter",          nrow(answer), 2L)
check("Gadget totals 300 and sorts first",        answer$margin, c(300, 210))
check("each product had two orders",              as.integer(answer$orders), c(2L, 2L))
check("Gadget first, Widget second",              answer$product, c("Gadget", "Widget"))

cat("\nthe table is found where you are standing\n")

local({
  elsewhere <- data.frame(a = c(3, 1, 2))
  check("a table in scope needs no naming", nrow(run("elsewhere then take 2")), 2L)
})
check("a table can be passed by name",
      run("t then take 1", t = data.frame(a = 1))$a, 1)

# **A dot in an R variable is not a catalog path.** To the grammar `shop.orders`
# is the table `orders` in a schema `shop`, so a frame held in `my.data` was
# asked for as `"my"."data"` and every pipeline on it failed with the engine's
# catalog error. Python cannot spell such a name; R spells it all the time.
local({
  my.data <- data.frame(x = 1:3, product = c("a", "b", "c"))
  my.products <- data.frame(product = c("a", "b"), maker = c("M", "N"))
  my.more <- data.frame(x = 9L, product = "z")
  check("a frame in a dotted variable is written with an underscore",
        format(my.data |> take(1)), "my_data\n  then take 1")
  # Counted through `tryCatch`, so a regression reads as a failed check
  # rather than stopping the suite on the engine's catalog error.
  rows <- function(p) tryCatch(nrow(collect(p)), error = function(e) conditionMessage(e))
  check("and the pipeline runs", rows(my.data |> keep(x > 1)), 2L)
  check("a dotted table can be joined, added and matched",
        c(rows(my.data |> join(my.products, by = product)),
          rows(my.data |> add_rows(my.more)),
          rows(my.data |> keep(matching(my.products, by = product)))),
        c(3L, 4L, 2L))
  my_data <- data.frame(x = 5:6, product = c("q", "r"))
  check_error("two tables that would share one name are refused",
              collect(my.data |> add_rows(my_data)),
              "already reads a different table called `my_data`")
})

# **A column's name reaches the engine whole.** The list that describes a table
# is built from `,`, `=` and `:`, and trimmed, so `price (USD, net)` was cut at
# its comma and the table could not be described at all, and ` revenue` was
# described as `revenue`, passed the check, and then failed in the engine.
local({
  odd <- data.frame(` revenue` = c(10, 20), `price (USD, net)` = c(5, 7),
                    `a=b` = c(1, 0), `x:y` = c(3, 4), check.names = FALSE)
  rows <- function(p) tryCatch(nrow(collect(p)), error = function(e) conditionMessage(e))
  check("a table whose names hold , = : and a leading space is described",
        rows(odd |> take(2)), 2L)
  check("and names holding = and : can be named",
        c(rows(odd |> keep(`a=b` == 1)), rows(odd |> keep(`x:y` > 3))), c(1L, 1L))
  check_error("a misspelling near a name that needs quotes suggests the quotes",
              collect(odd |> keep(revenue > 15)), 'Did you mean `` ` revenue` ``?')
  # **And every one of them can be named** (§2.3): a bare bracket trims and
  # splits at `,`, so the sentence writes these in quotes inside it.
  check("a name with a space at its start, or a comma, is written in quotes",
        format(odd |> keep(` revenue` > 15) |> pick(`price (USD, net)`)),
        'odd\n  then keep where ([" revenue"] > 15)\n  then pick ["price (USD, net)"]')
  check("and the pipeline runs on them",
        collect(odd |> keep(` revenue` > 15) |> pick(`price (USD, net)`))[[1L]], 7)
  check("a new column's name is quoted the same way",
        names(collect(odd |> add(`net, after` = `price (USD, net)` * 2) |>
                        rename(`gross, before` = ` revenue`) |>
                        pick(`gross, before`, `net, after`))),
        c("gross, before", "net, after"))
  # **The engine trims Unicode's whitespace, not only ASCII's**, so a name
  # ending in a no-break space is quoted too. It went out bare, and the engine
  # read it as `x` (2026-12-08).
  spaced <- data.frame(x = 1, y = 2)
  names(spaced)[[2L]] <- "x\u00a0"
  picked <- eval(bquote(spaced |> pick(.(as.name("x\u00a0")))))
  check("a name ending in a no-break space is written in quotes, and named",
        list(format(picked), collect(picked)[[1L]]),
        list("spaced\n  then pick [\"x\u00a0\"]", 2))
  dup <- data.frame(x = 1, x = 2, check.names = FALSE)
  check_error("two columns with one name are refused, naming the table", collect(dup |> take(1)),
              "the table `dup` has two columns called `x`")
})

cat("\nR's own types reach the grammar\n")

# Checked through what the grammar *does* with each type rather than by reading
# the string the launcher builds. A type that arrived wrongly would still produce
# a plausible-looking string; only running a sentence that depends on it says the
# mapping is right.
typed <- data.frame(
  when  = as.Date(c("2026-01-01", "2026-06-01")),
  flag  = c(TRUE, FALSE),
  label = c("a", "b"),
  n     = c(1.5, 2.5),
  stringsAsFactors = FALSE
)

check("a logical column compares against yes",
      nrow(run("typed then keep where [flag] is yes")), 1L)
check("a text column compares against text",
      nrow(run("typed then keep where [label] is \"a\"")), 1L)
check("a number column compares against a number",
      nrow(run("typed then keep where [n] > 2")), 1L)
check_error("comparing a number column to text is refused",
            run("typed then keep where [n] is \"a\""),
            "can never match")
check_error("totalling a text column is refused",
            run("typed then summarize [x] as total([label])"),
            "works on numbers")

factored <- data.frame(f = factor(c("x", "y")))
check("a factor is text to the grammar",
      nrow(run("factored then keep where [f] is \"x\"")), 1L)
# **And the engine orders it as text, not by its levels** (2026-12-08). DuckDB
# reads a factor as an ENUM and sorted it by the levels, where the same column
# in Python is sorted by its letters. It goes over as its text.
leveled <- data.frame(f = factor(c("b", "a", "c", "a"), levels = c("c", "b", "a")))
check("a factor sorts by its letters, as text does",
      list(as.character(collect(leveled |> sort(f))$f),
           collect(leveled |> summarize(low = smallest(f)))$low,
           as.character(collect(leveled |> summarize(all = join_rows(f, ""), n = row_count(), by = f))$f)),
      list(c("a", "a", "b", "c"), "a", c("a", "b", "c")))
check("and the table held is left a factor",
      levels(leveled$f), c("c", "b", "a"))

# **What a sentence only carried comes back with the levels it had** (2026-12-25). A plot
# drew Friday first, because `keep` gave plain text. Which columns are carried is the
# engine's to say, and `god-core/tests/carried.rs` holds it to every step.
week <- c("Mon", "Tue", "Fri")
visits <- data.frame(day = factor(c("Fri", NA, "Mon"), levels = week, ordered = TRUE), n = 1:3)
later <- data.frame(day = factor("Tue", levels = week, ordered = TRUE), n = 9L)
plain <- data.frame(day = "Holiday", n = 9L)
turned <- transform(later, day = factor(day, levels = rev(week), ordered = TRUE))
kept <- function(column) identical(levels(column), week) && is.ordered(column)
check("a factor that is only carried keeps its levels",
      c(kept(collect(visits |> keep(n > 1))$day), kept(collect(visits |> rename(weekday = day))$weekday),
        kept(collect(visits |> summarize(n = total(n), by = day))$day), kept(collect(visits |> keep(n > 9))$day),
        kept(collect(visits |> add_rows(later))$day), kept(run("visits then take 2")$day)),
      rep(TRUE, 6))
check("and its values and its holes", as.character(collect(visits |> take(3))$day), c("Fri", NA, "Mon"))
check("a column that a step makes, and rows of two tables whose levels differ, are text",
      list(class(collect(visits |> add(day = upper(day)))$day), class(collect(visits |> add_rows(turned))$day),
           class(collect(visits |> add_rows(plain))$day)),
      list("character", "character", "character"))

# **An answer made of the reader's own rows takes them from the reader's table** (2026-12-25).
# Which columns are is the engine's to say, and `god-core/tests/places.rs` holds that to every
# step. Here the same sentences are answered both ways, and have to be identical.
cat("\nan answer is put together from the reader's own rows\n")
local({
  n <- 300L
  some <- function(x) { x[seq(1L, n, 5L)] <- NA; x }
  kinds <- data.frame(n = seq_len(n), whole = some(seq_len(n)), holes = some(seq_len(n) * 1.5), text = some(paste0("\u00e9", seq_len(n))), yes = some(rep(c(TRUE, FALSE), n / 2L)),
                      day = factor(rep(c("Mon", "Tue", NA), n / 3L), levels = c("Tue", "Mon"), ordered = TRUE), on = as.Date("2026-01-01") + some(seq_len(n)),
                      at = as.POSIXct("2026-01-01", tz = "UTC") + 3600 * seq_len(n), kept = structure(seq_len(n) * 1, label = "a label"))
  names(kinds)[[2L]] <- "k, %\t"
  seen <- data.frame(n = c(3L, 3L, 5L, 900L), by_whom = c("x", NA, "z", "w"))
  state <- asNamespace("god")
  own <- state$god_own
  swap <- function(with) { unlockBinding("god_own", state); assign("god_own", with, envir = state); lockBinding("god_own", state) }
  on.exit(swap(own))
  for (sentence in c("kinds", "kinds then keep where [n] > 100", "kinds then keep where [n] > 999", "kinds then sort [holes] descending, [n]",
                     "kinds then add [n] as [n] * 2, [again] as [day]", "kinds then rename [m] as [n], [when] as [at] then pick all_but [yes]",
                     "kinds then sort [n] descending then take 2 by [day]", "kinds then join seen by [n] then sort [n], [by_whom]",
                     'kinds then join seen by [n] unmatched "none" then sort [n], [by_whom]', 'kinds then join seen by [n] unmatched "both" then sort [n], [by_whom]',
                     "kinds then drop_missing [text] then sort [n] then add [r] as running_total([holes]) by [day]")) {
    from_places <- run(sentence, kinds = kinds, seen = seen)
    swap(function(table) NULL)
    whole <- run(sentence, kinds = kinds, seen = seen)
    swap(own)
    check(paste("the same from places as whole:", sentence), identical(from_places, whole), TRUE)
  }
  answer <- collect(kinds |> add(m = n * 2))
  answer$holes[[2L]] <- -1
  check("and to change the answer changes no table of the reader's", kinds$holes[[2L]], 3)
  if (requireNamespace("data.table", quietly = TRUE)) {
    written <- data.table::data.table(n = 1:3, text = c("a", "b", "c"))
    answer <- collect(written |> add(m = n * 2))
    data.table::set(written, 1L, "n", 99L)
    check("nor does a data.table that is written into change an answer", answer$n, 1:3)
  } else cat("  skip  a data.table written into (not installed)\n")

  # **A row stays where the reader's table has it until a sentence sorts** (2026-12-25).
  n <- 6000L
  rides <- data.frame(id = seq_len(n), zone = as.character((seq_len(n) * 7919) %% 501))
  zones <- data.frame(zone = as.character((1:501 * 13) %% 501), size = 1:501)
  check("rows stay in their places",
        c(identical(collect(rides |> add(usual = average(id), by = zone))$id, seq_len(n)), identical(collect(rides |> join(zones, by = zone))$id, seq_len(n)),
          identical(collect(rides |> keep(matching(zones, by = zone)))$id, seq_len(n))), rep(TRUE, 3))
  # **Rows that a step adds stand behind them** (2026-12-27): the other table's in its order, and new
  # combinations smallest first. A `sort` holds past the step that takes its column away.
  rides$day <- (seq_len(n) * 31L) %% 40L
  far <- rbind(zones, data.frame(zone = paste("far", 1:300), size = 900:601))
  both <- collect(rides |> join(far, by = zone, unmatched = "both"))
  check("a join that keeps both tables puts the other table's rows behind this table's",
        list(both$id, both$size[n + 1:300]), list(c(seq_len(n), rep(NA, 300L)), 900:601))
  late <- data.frame(id = n + 300:1, zone = as.character(1:300), day = 7L)
  check("added rows stand behind the others, and stay there",
        collect(rides |> add_rows(late) |> add(usual = average(id), by = zone))$id, c(seq_len(n), late$id))
  seats <- data.frame(id = 1:6, hall = c(3, 1, 3, 2, 1, 2), row = c(2, 2, 1, 1, 3, 3))
  check("and so do new combinations, smallest first", as.list(collect(seats |> add_combinations(hall, row))),
        list(id = c(1:6, NA, NA, NA), hall = c(3, 1, 3, 2, 1, 2, 1, 2, 3), row = c(2, 2, 1, 1, 3, 3, 1, 2, 3)))
  few <- rides[1:12, ]
  many <- rbind(zones, data.frame(zone = paste("far", 1:50000), size = 1L))
  check("a sort holds when its column goes", collect(few |> sort(day) |> pick(id, zone) |> join(many, by = zone))$id, few$id[base::order(few$day)])
  check("and when one table is joined twice behind it",
        collect(rides |> sort(day) |> join(zones, by = zone) |> rename(first = size) |> join(zones, by = zone))$id, base::order(rides$day))
  # Added rows stand behind the others where a hole goes first too, and tied groups in the groups' own order.
  jan <- data.frame(who = c("Ana", "Ben", "Cem"), paid = c(NA, 20, NA))
  feb <- data.frame(who = c("Dee", "Eva"), paid = c(NA, 5))
  check("holes put first stay in their order", collect(jan |> add_rows(feb) |> sort(paid, missing = "first"))$who, c("Ana", "Cem", "Dee", "Eva", "Ben"))
  check("and the first of them is this table's", collect(jan |> add_rows(feb) |> sort(paid, missing = "first") |> take(1))$who, "Ana")
  shops <- data.frame(shop = rep(c("Ulm", "Bonn", "Kiel", "Jena", "Hof", NA), 2L), paid = 1:12)
  top <- shops |> summarize(n = row_count(), by = shop) |> sort(n, desc = TRUE) |> fill_missing(shop = "none") |> add(share = n / total(n)) |> take(3)
  check("a top three of tied groups is one answer every time", unique(replicate(20L, toString(collect(top)$shop))), "Bonn, Hof, Jena")
  # A row of a group finds one row of another table, and that row's place is not the group's own.
  busiest <- collect(rides |> summarize(trips = row_count(), by = c(zone, day)) |> join(zones, by = zone) |> sort(trips, desc = TRUE) |> take(1, by = day))
  check("a grouped take after a group and a join keeps one row of each", base::sort(busiest$day), 0:39)

  # **A sentence asked again over the same columns is not asked twice** (2026-12-25).
  started <- 0L
  ask <- state$god_ask
  unlockBinding("god_ask", state)
  assign("god_ask", function(...) { started <<- started + 1L; ask(...) }, envir = state)
  on.exit({ assign("god_ask", ask, envir = state); lockBinding("god_ask", state) }, add = TRUE)
  assign("answered", list(), envir = get(".god", envir = state))
  noted <- function() { said <- character(); withCallingHandlers(run("kinds then join seen", kinds = kinds, seen = seen), message = function(m) { said <<- c(said, conditionMessage(m)); invokeRestart("muffleMessage") }); said }
  first <- noted()
  once <- started
  second <- noted()
  check("the engine is asked for a sentence once, and its note is said each time", list(started, first), list(once, second))
  check("and there is a note", length(first) > 0L, TRUE)
})

# **A long table goes to DuckDB as several, each a window onto some of its rows, and the engine
# answers in this process** (2026-12-26). The same sentences are answered with the table whole and
# with it in parts, and the engine is asked both ways.
cat("\na long table is handed over in parts\n")
local({
  state <- asNamespace("god")
  held <- get(".god", envir = state)
  was <- mget(c("part", "long"), envir = held)
  on.exit(list2env(was, envir = held))
  n <- 700L
  some <- function(x, every = 5L) { x[seq(1L, n, every)] <- NA; x }
  latin <- "caf\xe9"; Encoding(latin) <- "latin1"
  kinds <- data.frame(n = seq_len(n), whole = some(rep(1:7, 100L)), holes = some(seq_len(n) * 1.5), text = some(paste0("\u00e9", rep(1:70, 10L))), old = latin,
                      yes = some(rep(c(TRUE, FALSE), n / 2L)), day = factor(rep(c("Mon", "Tue", NA, "Wed", "Mon", "Tue", "Sun"), n / 7L), levels = c("Tue", "Mon", "Wed", "Sun")),
                      gap = addNA(factor(rep(c("x", NA), n / 2L))), on = as.Date("2026-01-01") + some(seq_len(n)), at = as.POSIXct("2026-01-01", tz = "UTC") + 3600 * seq_len(n),
                      long = as.difftime(some(seq_len(n) * 1), units = "mins"), empty = NA)
  seen <- data.frame(n = c(3L, 3L, 5L, 9000L), by_whom = c("x", NA, "z", "w"))
  answered <- function(sentence, rows, long) { held$part <- rows; held$long <- long; suppressWarnings(run(sentence, kinds = kinds, seen = seen)) }
  apart <- refused <- character()
  for (sentence in c("kinds", "kinds then keep where [holes] > 100", "kinds then sort [whole] descending, [day]", "kinds then sort [text] then take 2 by [day]",
                     "kinds then add [later] as [at], [longer] as [long], [word] as [old], [none] as [empty] then keep where [n] > 3", "kinds then pick [whole, day, text] then drop_duplicates",
                     "kinds then summarize [n] as row_count(), [first] as smallest([on]), [most] as largest([at]) by [gap, yes]", "kinds then join seen by [n]",
                     "kinds then join seen by [n] unmatched \"both\" then sort [n], [by_whom]", "kinds then sort [n] then add [so_far] as running_total([holes]) by [day]",
                     "kinds then drop_missing [day] then widen name [day], value total([holes]) by [whole]", "kinds then lengthen [n, whole] as name [what], value [much] then sort [much], [what], [text]",
                     "kinds then summarize [n] as unique_count([text]), [days] as unique_count([day]) by [old]", "kinds then sort [day], [text] descending missing first then add [r] as rank([text]) by [day]")) {
    # Whole, in parts, and in more of them with text by number wherever it can be.
    tries <- Map(function(rows, long) tryCatch(answered(sentence, rows, long), error = conditionMessage), c(1000000L, 300L, 7L), c(Inf, Inf, -1))
    if (is.character(tries[[1L]])) refused <- c(refused, sentence)
    if (!isTRUE(all.equal(tries[[1L]], tries[[2L]], tolerance = 1e-12)) || !isTRUE(all.equal(tries[[2L]], tries[[3L]], tolerance = 1e-12))) apart <- c(apart, sentence)
  }
  check("a sentence has one answer, whole and in parts", list(apart, refused), list(character(), character()))
  held$part <- 7L
  check("and a column keeps what makes it a time or a length of time", lapply(as.list(collect(kinds |> join(seen, by = n, unmatched = "none") |> add(later = at, longer = long)))[c("later", "longer")], function(column) attributes(column)[c("class", "units")]),
        lapply(list(later = kinds$at, longer = kinds$long), function(column) attributes(collect(data.frame(x = column) |> add(y = x))$y)[c("class", "units")]))

  # Past one block of an answer, 2,048 rows, DuckDB gives up a query's own order where it is told
  # it may give up the table's.
  n <- 9000L
  many <- data.frame(id = seq_len(n), key = (seq_len(n) * 7919) %% 6007, zone = as.character(seq_len(n) %% 11))
  held$part <- 1000L
  sorted <- order(-many$key)
  running <- collect(many |> sort(key, desc = TRUE) |> add(so_far = running_total(id), by = zone))
  check("a long answer is in the order the sentence asked for",
        c(identical(collect(many |> sort(key, desc = TRUE))$id, sorted), identical(running$id, sorted),
          isTRUE(all.equal(as.numeric(running$so_far), stats::ave(as.numeric(sorted), many$zone[sorted], FUN = cumsum))),
          identical(collect(many |> summarize(n = row_count(), by = c(key, zone)))[1:2], { x <- unique(many[c("key", "zone")]); x <- x[order(x$key, x$zone), ]; row.names(x) <- NULL; x })),
        rep(TRUE, 4))
  # What a pivot's table and an ordered answer were written down in.
  invisible(collect(many |> widen(name = zone, value = total(id), by = key)))
  holed <- transform(many, zone = ifelse(id == n, NA, zone))
  try(suppressMessages(collect(holed |> widen(name = zone, value = total(id), by = key))), silent = TRUE)
  check("and nothing is left behind it", DBI::dbGetQuery(state$god_connection(), "SELECT table_name FROM information_schema.tables")[[1L]], character())
})

# **A text column whose letters a query never reads goes to DuckDB by number** (2026-12-26), numbered
# in the order of its letters. `god-core/tests/places.rs` holds that every step answers the same.
cat("\ntext goes by number where its letters are not read\n")
local({
  state <- asNamespace("god")
  handed <- function(x, most = 10000L) .Call(state$C_god_text, list(x), as.integer(most), l10n_info()[["UTF-8"]])[[1L]]
  read <- function(numbers) levels(numbers)[numbers]
  words <- c("b", "", "\u00e9", "10", "Z", "9", "a", "\uac00", NA)
  in_order <- base::sort(words, method = "radix")
  # Enough rows for every core to have some.
  text <- rep(words, 10000L)
  check("in the order of its letters, whatever the letters are", list(levels(handed(text)), identical(read(handed(text)), text), class(handed(text))), list(in_order, TRUE, "integer"))
  reversed <- factor(text, levels = rev(in_order), ordered = TRUE)
  check("a factor too, whatever its own order", list(levels(handed(reversed)), identical(read(handed(reversed)), text)), list(in_order, TRUE))
  check("a factor with a missing level is left to R", handed(factor(c("a", NA), exclude = NULL)), NULL)
  unmarked <- "caf\xc3\xa9"; latin <- "caf\xe9"; Encoding(latin) <- "latin1"; bytes <- "\xff"; Encoding(bytes) <- "bytes"
  if (l10n_info()[["UTF-8"]]) check("text is one whether R marked it as UTF-8 or not", as.integer(handed(c(unmarked, "z", "caf\u00e9"))), c(1L, 2L, 1L))
  check("text of another kind is R's to write again", list(handed(c("a", latin)), handed(c("a", bytes)), handed(c("a", "\xe9\x28")), handed(latin, 0)), list(NULL, NULL, NULL, NULL))
  many <- as.character(seq_len(70000L))
  check("a column of many different texts stays text, and so does one with none", list(identical(handed(many), many), handed(c(NA_character_, NA)), handed(c("a", NA), 0)), list(TRUE, c(NA_character_, NA), c("a", NA)))
  check("and where there is room for them all it is numbered", list(length(levels(handed(many, 1e5))), identical(read(handed(many, 1e5)), many)), list(70000L, TRUE))

  held <- get(".god", envir = state)
  was <- held$long
  on.exit(held$long <- was)
  held$long <- -1
  table <- data.frame(zone = c("b", "a", NA), day = factor(c("Mon", "Tue", NA), levels = c("Tue", "Mon")), note = c("x", "y", "x"))
  parts <- state$god_in_parts(list(t = table), list(sql = "", order = "query", read = list(t = c("zone", "day", "note")), keys = list(t = "zone"), place = character()))
  check("what is handed over is numbers for a key, and what they are is kept", list(vapply(parts$frames[[1L]], class, ""), parts$frames[[1L]]$zone[1:3], parts$texts$t$zone), list(c(zone = "integer", day = "factor", note = "character"), c(2L, 1L, NA), c("a", "b")))
  check("a factor that is read is text to the query", c(grepl("CAST(\"day\" AS VARCHAR)", parts$read[["t"]], fixed = TRUE), grepl("CAST(\"zone\"", parts$read[["t"]], fixed = TRUE)), c(TRUE, FALSE))
  check("an answer holds text again", vapply(collect(table |> summarize(n = row_count(), by = c(zone, note))), class, ""), c(zone = "character", note = "character", n = "numeric"))
})

# **A long table that stands in the order it is to be sorted in is not sorted** (2026-12-26). What
# stands so is asked of the values, with no missing one and in the order the engine has them.
cat("\na table that stands in order is not sorted\n")
local({
  state <- asNamespace("god")
  held <- get(".god", envir = state)
  was <- held$long
  on.exit(held$long <- was)
  held$long <- -1
  stands <- function(columns, ...) state$god_stands_sorted(if (is.data.frame(columns)) columns else structure(columns, class = "data.frame", row.names = seq_along(columns[[1L]])), c(...))
  # Enough rows for every core to have some.
  steps <- rep(1:12000, each = 5L); n <- length(steps)
  text <- sprintf("z%05d\u00e9", steps)
  kinds <- list(whole = steps, part = steps / 4, day = as.Date("2026-01-05") + steps, whole_day = structure(steps, class = "Date"), time = as.POSIXct("2026-01-05", tz = "Asia/Seoul") + steps, yes = steps > 6000L, word = text,
                kind = factor(text, levels = rev(unique(text))), ranked = factor(text, levels = unique(text), ordered = TRUE))
  check("a table that stands in order is seen to, of any kind", Filter(function(name) !stands(kinds, stats::setNames(FALSE, name)), names(kinds)), character())
  out <- replace(seq_len(n), 40000L, 3L)
  check("and one row out of its place is seen, or one with nothing in it",
        Filter(function(name) {
          moved <- kinds[[name]][out]; emptied <- replace(kinds[[name]], c(40000L, 40001L), NA)
          stands(list(x = moved), c(x = FALSE)) || stands(list(x = emptied), c(x = FALSE)) || stands(list(x = emptied, n = steps), c(x = FALSE, n = FALSE)) || stands(list(n = steps, x = emptied), c(n = FALSE, x = FALSE))
        }, names(kinds)), character())
  check("the first and the last row are looked at too", c(stands(list(x = c(NA, steps)), c(x = FALSE)), stands(list(x = c(steps, 1L)), c(x = FALSE)), stands(list(x = c(steps, NA)), c(x = FALSE))), c(FALSE, FALSE, FALSE))
  check("the other way round it stands the other way round", c(stands(list(x = rev(steps)), c(x = TRUE)), stands(list(x = rev(steps)), c(x = FALSE)), stands(list(x = steps), c(x = TRUE)), stands(list(x = rev(text)), c(x = TRUE)), stands(list(x = steps * 0), c(x = TRUE))), c(TRUE, FALSE, FALSE, TRUE, TRUE))
  second <- list(n = steps, m = rep(c(3L, 2L, 2L, 1L, 0L), 12000L), x = rep(c(1, 1, 2, NA, 5), 12000L), word = text, last = rep(letters[1:5], 12000L))
  check("a second column is asked about where the first is level",
        c(stands(second, c(n = FALSE, m = TRUE)), stands(second, c(n = FALSE, m = FALSE)), stands(second, c(n = FALSE, m = TRUE, x = FALSE)), stands(second, c(n = FALSE, x = FALSE)), stands(second, c(m = TRUE, n = FALSE)), stands(second, c(word = FALSE, last = FALSE)), stands(second, c(word = FALSE, last = TRUE))),
        c(TRUE, FALSE, TRUE, FALSE, FALSE, TRUE, FALSE))
  # DuckDB has a day whole and a time to the microsecond, so two that R tells apart can be level there.
  parts <- list(day = structure(c(1.2, 1.7), class = "Date"), time = structure(c(1, 1 + 1e-8), class = c("POSIXct", "POSIXt")), then = c(2, 1))
  check("two times that are one to DuckDB are left to it", c(stands(parts, c(day = FALSE)), stands(parts, c(day = FALSE, then = FALSE)), stands(parts, c(time = FALSE, then = FALSE))), c(TRUE, FALSE, FALSE))
  latin <- c("caf\xe9", "z"); Encoding(latin) <- "latin1"
  check("a kind whose order may be another is not in any", c(stands(list(x = latin), c(x = FALSE)), stands(list(x = as.difftime(1:2, units = "mins")), c(x = FALSE)), stands(list(x = list(1, 2)), c(x = FALSE)), stands(list(x = structure(1:2, class = "special")), c(x = FALSE))), rep(FALSE, 4L))
  held$long <- was
  check("and a short table is not asked", stands(list(x = 1:9), c(x = FALSE)), FALSE)

  # Whole answers, each with the look and without it.
  held$long <- -1
  rides <- as.data.frame(lapply(kinds, `[`, 1:200))
  rides$n <- 1:200; rides$x <- replace(rides$n * 31 %% 17, rides$n %% 7L == 3L, NA); rides$shop <- paste0("s", rides$n %% 3L)
  shops <- data.frame(shop = c("s2", "s0", "s2"), town = c("\u00e9", NA, "a"))
  looks <- state$god_stands_sorted
  put <- function(way) { unlockBinding("god_stands_sorted", state); assign("god_stands_sorted", way, envir = state); lockBinding("god_stands_sorted", state) }
  on.exit(put(looks), add = TRUE)
  for (sentence in c("sort [n]", "sort [word], [n] then add [b] as previous([x]), [s] as running_total([x]) by [shop]", "keep where [x] > 3 then sort [day] then take 9", "sort [part] then add [r] as rolling(average([x]), 3) then take 20",
                     "sort [kind] then summarize [a] as first([x]), [z] as last([x]) by [shop]", "sort [time] then take 2 by [shop]", "sort [whole] then take_last 4", "join shops by [shop] then sort [n] then add [k] as row_number()",
                     "sort [whole_day] then join shops by [shop] then pick [n, town]", "sort [yes], [n] then sort [x] then pick [n, x]", "sort [ranked] then summarize [all] as join_rows([shop], \"-\") by [yes]")) {
    said <- NULL
    ask <- function() do.call(run, c(list(paste("rides then", sentence), rides = rides), if (grepl("shops", sentence)) list(shops = shops)))
    put(function(...) said <<- c(said, looks(...)))
    now <- ask()
    put(function(...) FALSE)
    check(paste("a table in order answers the same unsorted:", sentence), list(all.equal(now, ask(), tolerance = 1e-12), said), list(TRUE, TRUE))
  }
})

cat("\nthe engine is called in this process, and started where it cannot be\n")
local({
  state <- asNamespace("god")
  binary <- state$god_binary()
  library <- state$god_library(binary)
  if (is.null(library)) return(cat("  skip  no library beside the engine\n"))
  questions <- list(list(c("--columns", "region:text,revenue:number"), "sales then keep where [region] is \"\u00e9\\t%\" then take 3"), list(c("--columns", "region:text"), "sales then keep where [regoin] is 1"),
                    list("--vocabulary", ""), list("--no-such-option", ""), list(c("--columns", "a\u00e9 b:number+,c:text", "--places"), "sales then add [d] as [a\u00e9 b] * 2"))
  check("both ways it says the same", lapply(questions, function(asked) state$god_ask_library(library, asked[[1L]], asked[[2L]])),
        lapply(questions, function(asked) state$god_ask_program(binary, asked[[1L]], asked[[2L]])))
  long <- paste(c("sales then keep where [n] > 0", rep("then keep where [n] > 0", 9000L)), collapse = " ")
  check("a very long question is left to the program", list(is.null(state$god_ask_library(library, c("--columns", "n:number"), long)), nrow(run("sales then keep where [n] > 0", sales = data.frame(n = 1:3)))), list(TRUE, 3L))
  # An engine in a folder of its own, with no library beside it.
  alone <- tempfile("engine"); dir.create(alone); on.exit(unlink(alone, recursive = TRUE))
  file.copy(binary, alone)
  check("an engine with no library beside it is started", is.null(state$god_library(file.path(alone, basename(binary)))), TRUE)
  file.copy(file.path(dirname(binary), state$god_library_name()), alone)
  Sys.setFileTime(file.path(alone, state$god_library_name()), Sys.time() - 3600)
  check("and so is one whose library is from an earlier build", is.null(state$god_library(file.path(alone, basename(binary)))), TRUE)
})

cat("\na refusal is the R error, with its caret\n")

check_error("an unknown column names the nearest one",
            run("sales then keep where [reveune] > 1"),
            "Did you mean `revenue`?")
check_error("and the caret survives the trip",
            run("sales then keep where [reveune] > 1"),
            "^^^^^^^")
check_error("a host habit is answered with the grammar's word",
            run("sales then keep where [region] is 'West'"),
            "Write `\"West\"`")
check_error("a missing table says how to pass one",
            run("no_such_table then take 1"),
            "Pass it by name")
check_error("a window cannot fill a hole, and the repair is named",
            run("sales then fill_missing [revenue] as previous([revenue])"),
            "latest")

# -- what the test round of 2026-10-27 found ----------------------------------
#
# The bed drove installed copies through every refusal the engine can give, and
# these are the ones that read differently in the two languages or arrived in
# another program's words. Python's suite asks the same of its own spelling.
cat("\na refusal arrives in the grammar's words, whoever raised it\n")

holed <- data.frame(region = c("West", NA), product = c("a", "b"), revenue = c(1, 2),
                    stringsAsFactors = FALSE)
guard <- tryCatch(run("holed then widen name [region], value [revenue] by [product]"),
                  error = function(e) conditionMessage(e))
check("a refusal the query raises begins as every refusal does, on its own line",
      startsWith(guard, "\nillegal: a row has no `region`"), TRUE)
check("and carries none of the driver's words around it",
      grepl("Invalid|Context|rapi|last_trace", guard), FALSE)
check_error("a table with no columns is refused by name, not with the usage",
            run("nocols then take 1", nocols = data.frame(row.names = 1:2)),
            "the table `nocols` has no columns")
check_error("an empty sentence is refused by the parser",
            run("   "),
            "this one is empty")
empty <- tryCatch(run(""), error = function(e) conditionMessage(e))
check("and the engine's usage text is not shown", grepl("Options", empty), FALSE)
check_error("a join to a misspelled table names the table one letter away",
            run("sales then join prodcts by [product]",
                sales = sales, products = data.frame(product = "Widget")),
            "Did you mean `products`?")
# R writes its input with a newline after it and Python does not; the caret of
# a refusal at the end of a sentence put one column further right in R.
caret <- tryCatch(run("sales then pick"), error = function(e) conditionMessage(e))
check("the caret at the end of a sentence stands where Python's does",
      tail(strsplit(caret, "\n", fixed = TRUE)[[1]], 1), paste0("  |", strrep(" ", 15), "^"))
check_error("a summarize over its own name on a table without it is a missing column",
            run("sales then summarize [margin] as total([margin]) by [product]"),
            "there is no column called `margin`")
check_error("a brace inside a piece of a name pattern is refused",
            run('sales then lengthen [revenue] as name "{a_{b}", value [v]'),
            "opens inside another piece")
check_error("a column picked twice is refused",
            run("sales then pick [region, region]"),
            "is named twice in `pick`")
check_error("a quoted table name says quotes are for text",
            run('"sales" then take 1', sales = sales),
            "Quotes are for text: `sales then take 1`")
check_error("and a name that cannot be written plainly is given one that can",
            run('"sales data" then take 1', sales = sales),
            "Pass the table under a name that is, and write that: `sales_data then take 1`")
check_error("a quantifier outside a keep is told to name the columns, not to keep",
            collect(sales |> add(x = when(where_any(name == "revenue", value > 100), 1, otherwise = 0))),
            "To ask it of each row here, write out the column it asks of: `when(revenue > 100, 1, otherwise = 0)`")
check_error("a quantifier under ! is pointed at the other quantifier",
            collect(sales |> keep(!where_any(starts_with(name, "r"), value > 1))),
            "with `where_every` and the test turned: `|> keep(where_every(starts_with(name, \"r\"), !(value > 1)))`")
check_error("a name test's number stays a number, for the engine to refuse",
            collect(sales |> pick(where(starts_with(name, 3)))),
            "no column's name matches `starts_with(name, \"3\")`")

cat("\na misspelled argument is refused by its own name\n")
check_error("sort names the word, not the value it was given",
            sales |> sort(revenue, desending = TRUE),
            "`sort` takes no argument called `desending`")
check_error("and points at desc",
            sales |> sort(revenue, desending = TRUE),
            "sort(revenue, desc = TRUE)")
check_error("a near miss of sort's own argument suggests it",
            sales |> sort(revenue, mising = "first"),
            "Did you mean `missing`?")
# 2026-12-06: a table handed to `add_combinations` is told `add_rows`, as
# Python tells it, where the engine had said there is no such column.
local({
  products <- data.frame(product = c("Widget", "Gadget"))
  check_error("add_combinations given a table is told add_rows",
              sales |> add_combinations(products),
              "the verb is `add_rows`")
  product <- data.frame(x = 1)
  check("a column named like a table stays a column in add_combinations",
        grepl("add_combinations [region, product]", format(sales |> add_combinations(region, product)), fixed = TRUE),
        TRUE)
})

# 2026-12-06, from a review: a column an earlier step made is a column, even
# where a data frame of its name is in reach (`datasets::women`), and the other
# empty places and typed holes are told as the rest are.
local({
  women <- data.frame(x = 1)
  check("a column an earlier step made stays a column in add_combinations",
        grepl("add_combinations [region, women]",
              format(sales |> add(women = region == "W") |> add_combinations(region, women)), fixed = TRUE),
        TRUE)
})
check("NA_character_ is missing, not the text \"NA\"",
      grepl("otherwise missing)", format(sales |> add(s = when(revenue > 150, "big", otherwise = NA_character_))), fixed = TRUE),
      TRUE)
check("NA_character_ in a set is missing, for the engine to refuse",
      grepl("{\"West\", missing}", format(sales |> keep(is_in(region, "West", NA_character_))), fixed = TRUE),
      TRUE)
check_error("a leading comma in add is an empty place",
            sales |> add(, t = 1),
            "`add` holds an empty place, a comma with nothing beside it")
check_error("a leading comma in summarize is an empty place",
            sales |> summarize(, t = total(revenue)),
            "`summarize` holds an empty place, a comma with nothing beside it")
check_error("a trailing comma inside a function is an empty place",
            sales |> add(x = round_to(revenue, 1, )),
            "`round_to` holds an empty place, a comma with nothing beside it")

# 2026-12-06: a trailing comma in `summarize` or `add` is an empty place, as
# in every other verb, and a missing day or time is `missing`.
check_error("a trailing comma in summarize is an empty place",
            sales |> summarize(t = total(revenue), ),
            "holds an empty place")
check_error("a trailing comma in add is an empty place",
            sales |> add(t = 1, ),
            "holds an empty place")
check("a missing time spliced in is missing",
      grepl("is missing", format(do.call(keep, list(sales, bquote(revenue == .(as.POSIXct(NA))))))),
      TRUE)

check_error("add_combinations does not take a misspelled by for a column",
            sales |> add_combinations(region, product, bye = cost),
            "Did you mean `by`?")
check_error("lengthen does not take a misspelled name for a column",
            sales |> lengthen(revenue, cost, nme = measure),
            "Did you mean `name`?")
check("a function's arguments given by name, in another order, are put in order",
      format(sales |> add(x = replace_text(product, put_there = "w", look_for = "W"))),
      "sales\n  then add [x] as replace_text([product], \"W\", \"w\")")
check_error("a function's misspelled argument is refused, with the real one",
            sales |> add(x = join_rows(product, seperator = ", ")),
            "Did you mean `separator`?")
check_error("and so is a where's",
            sales |> add(where(starts_with(name, "r"), valu = value * 2)),
            "`where` takes no argument called `valu`")

cat("\ngod_table lists a table's names as a bracket writes them\n")
local({
  here <- getwd()
  on.exit(setwd(here))
  scratch <- tempfile("god-table-")
  dir.create(file.path(scratch, "data"), recursive = TRUE)
  writeLines(c('id,"amount, net"', "1,2"), file.path(scratch, "data", "invoices.csv"))
  setwd(scratch)
  check_error("a name with a comma is quoted in the list, so it reads as one name",
              god_table("invoices", text = "cdoe"),
              'The table has: id, "amount, net"')
})

cat("\na replaced column keeps its place\n")
check("add over an existing column leaves it where it stood",
      names(run("sales then add [revenue] as [revenue] * 2 then add [n] as 1")),
      c("region", "product", "revenue", "cost", "n"))

# **An Arrow table answers as a data frame does** (2026-12-24), and the Python suite asks
# the same of pyarrow's. `arrow` is a large package, so a stand-in with its class and
# its one method is asked here, and `parity/tables.py` asks the real one the corpus.
cat("\nan Arrow table is a table\n")
local({
  registerS3method("as.data.frame", "ArrowTabular", function(x, ...) x$held, envir = asNamespace("base"))
  arrowed <- structure(list2env(list(held = sales)), class = c("Table", "ArrowTabular", "ArrowObject", "R6"))
  check("it answers, by its own name", format(arrowed |> take(1)), "arrowed\n  then take 1")
  check("with a data frame, the one a data frame gives", collect(arrowed |> take(2)), collect(sales |> take(2)))
  check("in the text form, found or passed",
        list(run("arrowed then take 1"), run("t then take 1", t = arrowed)), list(run("sales then take 1"), run("sales then take 1")))
  check("as the second table of a verb", nrow(collect(sales |> add_rows(arrowed))), 2L * nrow(sales))
  check("and in `matching`", nrow(collect(sales |> keep(matching(arrowed, by = region)))), nrow(sales))
  unread <- structure(list(), class = c("FileSystemDataset", "Dataset", "ArrowObject", "R6"))
  said <- "is an Arrow Dataset, which has not read its rows yet. Hand it over read: `dplyr::collect("
  check_error("a dataset is told to be read", unread |> take(1), paste0("`unread` ", said, "unread)`"))
  check_error("in the text form too", run("t then take 1", t = unread), paste0("`t` ", said, "t)`"))
  check_error("and as a second table", sales |> add_rows(unread), paste0("`unread` ", said, "unread)`"))
})

cat("\nwhat is passed by name is a table, and is read\n")
check_error("a name that is not a table is refused, by name",
            run("sales then take 1", sales = 3),
            "`sales` is not a table. A table is a data frame, or one that `god_table` opens.")
check_error("a misspelled argument to show_as is not taken for a table",
            show_as(sales |> take(1), ass = "sql"),
            "`ass` is not a table. Apart from `as`")
check_error("format on a drawing refuses an argument it does not take",
            format(show_steps(sales |> take(1)), ass = "svg"),
            "takes `as` and nothing else")
unread <- tryCatch({ run("sales then take 1", slaes = sales); "no warning" },
                   warning = function(w) conditionMessage(w))
check("a table passed and never read is warned about, by name",
      unread, "god: `slaes` was given, and the pipeline never reads it. It reads: sales")

check_error("a missing head table names the table that was passed under another name",
            local({ s2 <- sales; run("no_such then take 3", slaes = s2) }),
            "It was given `slaes`, which it does not read.")
check_error("a missing head table suggests a table one letter away in scope",
            local({ ledgr <- sales; run("ledger then take 3") }),
            "there is no such table here. Did you mean `ledgr`?")
# Round 4: only the calling frame was searched, so a function could not see a
# table defined at the prompt, where Python's could.
assign("god_scope_sales", sales, envir = globalenv())
check("a function finds a table defined at the top, as Python's does",
      nrow((function() run("god_scope_sales then take 3"))()), 3L)
check("and matching finds one the same way",
      nrow(collect((function() sales |> keep(matching(god_scope_sales, by = region)))())), nrow(sales))
check_error("and suggests one, from a function inside a function",
            (function() (function() run("god_scope_sale then take 3"))())(),
            "Did you mean `god_scope_sales`?")
rm(god_scope_sales, envir = globalenv())
check_error("but stops at the top, so a function in a package is not a table",
            run("df then take 1"),
            "there is no such table here.")
# Round 5: a function's argument called `sales` hides the table at the top,
# and the vector was called "the table `sales`" with "no columns".
assign("god_scope_sales", sales, envir = globalenv())
check_error("the nearest name is the one read, and a vector there is not a table",
            (function(god_scope_sales) run("god_scope_sales then take 3"))(c(1, 2, 3)),
            "and the `god_scope_sales` nearest it is not a table.")
check("so a name a vector hides is not suggested",
      grepl("Did you mean", tryCatch((function(god_scope_sales) run("god_scope_sale then take 3"))(1),
                                     error = conditionMessage)), FALSE)
rm(god_scope_sales, envir = globalenv())

# Round 5: two names that differ only in case were two columns to the grammar
# and one to DuckDB, so `pick [Revenue]` answered with `revenue`.
check_error("a column named like another but for case is refused",
            run("sales then add [Revenue] as [revenue] * 2 then pick [Revenue]"),
            "`[Revenue]` differs from `[revenue]` only in case.")
check_error("in R's own spelling too",
            sales |> add(Revenue = revenue * 2) |> collect(),
            "`Revenue` differs from `revenue` only in case.")
# 2026-12-08: a refusal's examples are written in the language the sentence
# was written in. The verbs are answered in R; the text form, in the text form.
check_error("a refusal from R's verbs shows its fix in R",
            sales |> sort(revenue) |> pick(region, product) |> summarize(f = first(product)) |> collect(),
            "`|> sort(when) |> summarize(f = first(product))`. The `sort` before it ordered the rows by `revenue`")
check_error("and one from the text form shows it in the text form",
            run("sales then sort [revenue] then pick [region, product] then summarize [f] as first([product])"),
            "`then sort [when] then summarize [f] as first([product])`")
check_error("and a table holding two such names is refused in god's words, not DuckDB's",
            run("cased then take 1", cased = data.frame(X = 1:2, x = 3:4)),
            "the table `cased` has `[X]` and `[x]`, names that differ only in case.")
# Round 6: a value only the data can refuse reached R in DuckDB's words with
# the query and rlang's lines. Text `to_number` cannot read was the example
# until it was refused in god's words (2026-12-09); a number too large to
# round to a whole one is DuckDB's still.
stopped <- tryCatch(run("t then add [r] as round_below([n])", t = data.frame(n = 1e20)),
                    error = conditionMessage)
check("a query DuckDB stops as it runs is shown in DuckDB's words",
      stopped, "\nDuckDB stopped the query as it ran: Conversion Error: Type DOUBLE with value 1e+20 can't be cast because the value is out of range for the destination type INT64")
# Text a conversion cannot read is refused in god's words, naming the call,
# the value and the way round, the same text as Python's.
stopped <- tryCatch(run("t then add [x] as to_number([product])", t = data.frame(product = c("Widget", "Widget"))),
                    error = conditionMessage)
check("text to_number cannot read is refused in god's words", stopped,
      paste0("\nillegal: `to_number([product])` met the text \"Widget\", which is not a number. If it means that there is no number, ",
             "leave it missing: `to_number(when([product] is not \"Widget\", [product], otherwise missing))`"))
check("and the line that it shows answers",
      run("t then add [x] as to_number(when([product] is not \"Widget\", [product], otherwise missing))", t = data.frame(product = c("Widget", "12.5")))$x, c(NA, 12.5))
check_error("and in R's spelling, from R",
            collect(data.frame(day = "soon") |> add(d = to_date(day))),
            "illegal: `to_date(day)` met the text \"soon\", which is not a date. If it means that there is no date, leave it missing: `to_date(when(day != \"soon\", day, otherwise = NA))`")
check("a missing value is not refused, and converts to missing",
      is.na(collect(data.frame(x = c("1", NA)) |> add(n = to_number(x)))$n), c(FALSE, TRUE))
check_error("a line break in the value is shown, and the refusal kept whole",
            collect(data.frame(x = "N/A\r\n") |> add(n = to_number(x))),
            "met the text \"N/A\\r\\n\", which is not a number. `digits_of(x)` reads")
check_error("a misspelled pipeline argument is named",
            run(pipelne = "sales then take 1"),
            "`pipelne` was taken for a table. Did you mean `pipeline`?")
# Round 7: R matches an argument by the start of its name, so a table called
# `p` was bound to `pipeline` and `a` to `show_as`'s `as`. Python answered.
check("a table named by the start of an argument is a table",
      nrow(run("p then take 3", p = sales)), 3L)
check("in show_steps too", inherits(show_steps("pip then take 1", pip = sales), "god_steps"), TRUE)
check("and show_as does not take a table called `a` for `as`",
      any(grepl('FROM "a"', capture.output(show_as("a then take 1", "sql", a = sales)), fixed = TRUE)), TRUE)
check("while `as` named whole still means as",
      any(grepl('FROM "p"', capture.output(show_as("p then take 1", as = "sql", p = sales)), fixed = TRUE)), TRUE)
# Round 8's own amendment, tried before the round: the same through another
# function's `...`, and a table under an argument's whole name, or in place of
# the pipeline, which reached R's words about a character vector.
through <- function(...) run("p then take 3", ...)
check("a table through another function's `...` is a table too",
      nrow((function(...) through(...))(p = sales)), 3L)
check_error("a table under `pipeline` is told it is the argument's name",
            run("pipeline then take 3", pipeline = sales),
            "`pipeline` is the name of `run`'s own argument, so a table passed under it is taken for the pipeline. Name the table something else, in the pipeline and in the call.")
check_error("a table under `as` is told the language goes there",
            show_as("as then take 1", "sql", as = sales),
            "`show_as` takes the language to write second, and was given a table there. A table is passed by name, under any name but `as`, which is the language's own.")
check_error("a table in place of the pipeline is told so",
            run(sales), "`run` takes the pipeline first, as text, and what came first is a table.")
check_error("and a number", run(3), "`run` takes the pipeline first, as text, and what came first is not text.")
check_error("a built pipeline is sent to collect",
            run(sales |> take(1)), "`run` takes the pipeline as text, and a pipeline built from the verbs runs with `collect`.")
check_error("show_steps takes either",
            show_steps(3), "`show_steps` takes the pipeline first, as text or built from the verbs, and what came first is neither.")
# Round 8: anything but one language where `show_as`'s language goes, and a
# missing pipeline. `NA` reached the argument-size guard, and two languages
# were handed to the engine as two arguments, which wrote SQL for `dplyr`.
not_one <- "`show_as` takes the language to write second, as one name in quotes such as `\"sql\"`, and what came second is not one."
check_error("NA where the language goes", show_as("sales then take 1", NA, sales = sales), not_one)
check_error("two languages", show_as("sales then take 1", c("sql", "dplyr"), sales = sales), not_one)
check_error("a factor", show_as("sales then take 1", factor("sql"), sales = sales), not_one)
check_error("a built pipeline", show_as("sales then take 1", sales |> take(1), sales = sales), not_one)
check_error("an NA pipeline is not text", run(NA_character_),
            "`run` takes the pipeline first, as text, and what came first is not text.")

cat("\nthe engine is the one GOD_CLI names, or GOD_CLI is refused\n")
local({
  on.exit(Sys.unsetenv("GOD_CLI"))
  Sys.setenv(GOD_CLI = file.path(tempdir(), "no-engine-here"))
  check_error("a GOD_CLI naming no file is refused, not passed over",
              run("sales then take 1"), "and no file is there")
  Sys.setenv(GOD_CLI = tempdir())
  check_error("a GOD_CLI naming a folder says so",
              run("sales then take 1"), "which is a folder, not the engine")
})
# A shell script stands in for the engine, and Windows runs none.
if (.Platform$OS.type != "unix") cat("  skip  an engine of another version (its stand-in is a shell script)\n") else local({
  # An engine of another version that GOD_CLI names is used, and said once a
  # session. The flag is cleared first, since an earlier check may have named
  # the right engine.
  stand_in <- tempfile("old-god-cli-")
  writeLines(c("#!/bin/sh", '[ "$1" = "--version" ] && { echo "god-cli 0.0.9"; exit 0; }',
               sprintf('exec "%s" "$@"', god:::god_binary())), stand_in)
  Sys.chmod(stand_in, "755")
  state <- god:::.god
  state$named_checked <- NULL
  on.exit({ Sys.unsetenv("GOD_CLI"); state$named_checked <- NULL })
  Sys.setenv(GOD_CLI = stand_in)
  said <- character()
  withCallingHandlers({ run("sales then take 1", sales = sales); run("sales then take 1", sales = sales) },
                      warning = function(w) { said <<- c(said, conditionMessage(w)); invokeRestart("muffleWarning") })
  check("a GOD_CLI engine of another version is used, and said once a session",
        length(grep("which is god-cli 0.0.9, and this package is", said, fixed = TRUE)), 1L)
  other <- tempfile("older-god-cli-")
  writeLines(sub("0.0.9", "0.0.8", readLines(stand_in), fixed = TRUE), other)
  Sys.chmod(other, "755")
  Sys.setenv(GOD_CLI = other)
  withCallingHandlers(run("sales then take 1", sales = sales),
                      warning = function(w) { said <<- c(said, conditionMessage(w)); invokeRestart("muffleWarning") })
  check("and a second engine named partway through is said too",
        length(grep("which is god-cli 0.0.8, and this package is", said, fixed = TRUE)), 1L)
})
# 2026-12-24: `mtcars |> take(5)` answered without the names of the cars and said
# nothing. Row names are not a column, so the note says what is lost and shows the
# line that keeps them. Python says the same of a pandas index of labels.
local({
  noted <- function(answered) {
    said <- character()
    withCallingHandlers({ if (inherits(answered, "god_pipeline")) collect(answered) },
                        message = function(m) { said <<- c(said, conditionMessage(m)); invokeRestart("muffleMessage") })
    grep("^note: ", said, value = TRUE)
  }
  heights <- data.frame(cm = c(165, 170), row.names = c("Ada", "Ben"))
  check("row names the answer will not have are said, with the line that keeps them",
        noted(heights |> take(1)),
        paste0("note: `heights` has row names, such as `Ada`. god reads only a table's columns, so the answer ",
               "does not have them. To keep them, make them a column: heights$name <- rownames(heights)\n"))
  check("a table is called what the reader calls it, and not what the sentence does",
        { my.data <- heights; grepl("my.data$name <- rownames(my.data)", noted(my.data |> take(1)), fixed = TRUE) }, TRUE)
  check("in the text form too, where it was passed under another name", {
    said <- character()
    withCallingHandlers(run("p then take 1", p = heights),
                        message = function(m) { said <<- c(said, conditionMessage(m)); invokeRestart("muffleMessage") })
    any(grepl("heights$name <- rownames(heights)", said, fixed = TRUE))
  }, TRUE)
  check("a table the reader gave no name is called the table",
        grepl("^note: the table has row names.*: your_data\\$name", noted(heights[1:2, , drop = FALSE] |> take(1))), TRUE)
  check("the table a `join` brings is asked too", {
    sizes <- data.frame(cm = 165, size = "M", row.names = "a")
    length(noted(data.frame(cm = 165) |> join(sizes, by = cm)))
  }, 1L)
  by_cyl <- data.frame(mpg = tapply(mtcars$mpg, mtcars$cyl, mean))
  check("numbers that name the groups are said, as `tapply` leaves them", length(noted(by_cyl |> sort(mpg))), 1L)
  taken <- transform(heights, name = c("x", "y"))
  check("the column has a name no other column has",
        grepl("taken$name_1 <- rownames(taken)", noted(taken |> take(1)), fixed = TRUE), TRUE)
  check("a summary has rows of its own, and nothing is said", noted(heights |> summarize(tallest = largest(cm))), character())
  heights$name <- rownames(heights)
  check("nor once the names are a column", noted(heights |> take(1)), character())
  # What R writes itself: the numbers left by a filter, the text it makes of a
  # row taken twice, the NA of a missing answer, and what `rbind` puts after a
  # group's name.
  rows <- data.frame(region = c("West", "East", "West"), revenue = c(100, NA, 150))
  made <- list(rows[rows$region == "West", ], rows[c(1, 1, 2), ], rows[rows$revenue > 100, ],
               do.call(rbind, split(rows, rows$region)))
  check("nor of the row names R makes itself",
        unlist(lapply(made, function(table) noted(table |> take(1)))), character())
})
# 2026-12-27: a time that a table shows as 08:30 in Chicago is 14:30 in UTC, where every engine works, so `hour` answered 14 and
# said nothing. The note gives the line that takes the zone away, and here that line is run.
local({
  noted <- function(answered) {
    said <- character()
    withCallingHandlers({ if (inherits(answered, "god_pipeline")) collect(answered) },
                        message = function(m) { said <<- c(said, conditionMessage(m)); invokeRestart("muffleMessage") })
    grep("kept in the time zone", unlist(strsplit(said, "\n")), value = TRUE)
  }
  shown <- c("2026-01-15 08:30:00", "2026-01-15 19:45:00", "2026-01-16 09:10:00")
  visits <- data.frame(id = 1:3, at = as.POSIXct(shown, tz = "America/Chicago"), end = as.POSIXct(shown, tz = "UTC"))
  told <- noted(visits |> add(h = hour(at), d = to_date(at)))
  check("a time in a zone of its own is said to be read in UTC, with the line that takes the zone away", told,
        paste0("assumption: `at` is kept in the time zone America/Chicago, and god reads a time in UTC, so `hour(at)` and `to_date(at)` are ",
               "worked out in UTC. To read the clock that `at` shows, take its zone away first: ",
               'visits$at <- as.POSIXct(as.POSIXlt(visits$at), tz = "UTC")'))
  check("the answer is in UTC until then", suppressMessages(collect(visits |> add(h = hour(at))))$h, c(14, 1, 15))
  check("nothing is said where only the moment counts, nor of a time in UTC",
        c(noted(visits |> sort(at) |> take(2)), noted(visits |> summarize(n = row_count(), by = at)), noted(visits |> add(h = hour(end)))),
        character())
  noon <- as.POSIXct("2026-01-15 12:00", tz = "America/Chicago")
  check("nor beside a time that R holds, which is a moment too", list(noted(visits |> keep(at < noon)), collect(visits |> keep(at < noon))$id),
        list(character(), 1))
  check("a time written without a zone is one in UTC, and that is said", length(noted(visits |> keep(at < to_datetime("2026-01-15 12:00")))), 1L)
  eval(parse(text = sub(".*take its zone away first: ", "", told)))
  answer <- collect(visits |> add(h = hour(at), t = to_text(at)))
  check("the line gives back the clock that the table shows", list(answer$h, answer$t, noted(visits |> add(h = hour(at)))),
        list(c(8, 19, 9), shown, character()))

  # A time made with no zone has the session's.
  before <- Sys.getenv("TZ", NA)
  on.exit(if (is.na(before)) Sys.unsetenv("TZ") else Sys.setenv(TZ = before))
  Sys.setenv(TZ = "Asia/Seoul")
  made <- data.frame(`came at` = as.POSIXct(shown), check.names = FALSE)
  told <- noted(made |> add(h = hour(`came at`)))
  check("the session's zone is the one of a time made without any", grepl("in the time zone Asia/Seoul", told, fixed = TRUE), TRUE)
  eval(parse(text = sub(".*take its zone away first: ", "", told)))
  check("and its line runs with a name that needs backticks", collect(made |> add(h = hour(`came at`)))$h, c(8, 19, 9))
  check("a table with no name of its own is `your_data`",
        grepl("first: your_data$at <-", noted(data.frame(at = as.POSIXct(shown)) |> add(h = hour(at))), fixed = TRUE), TRUE)
  check("and so is another table that a `join` brings",
        grepl("first: your_data$seen <-", noted(visits |> join(data.frame(id = 1:2, seen = as.POSIXct(shown[1:2])), by = id) |> add(h = hour(seen))),
              fixed = TRUE), TRUE)
})
# 2026-12-27: a table that dplyr's `group_by()` left in groups was read as any other, so `summarize` answered for the whole of it
# and said nothing. The note gives the step with its `by`, and here that step is run.
local({
  noted <- function(answered) {
    said <- character()
    withCallingHandlers({ if (inherits(answered, "god_pipeline")) collect(answered) },
                        message = function(m) { said <<- c(said, conditionMessage(m)); invokeRestart("muffleMessage") })
    grep("is grouped by", unlist(strsplit(said, "\n")), value = TRUE)
  }
  orders <- data.frame(customer = c("Ana", "Ben", "Ana"), `sold in` = c("a", "a", "b"), price = c(5, 7, 9), check.names = FALSE)
  # As dplyr leaves one, which need not be installed to run this.
  grouped <- function(...) {
    groups <- unique(orders[c(...)])
    groups$.rows <- lapply(seq_len(nrow(groups)), function(i) which(do.call(paste, orders[c(...)]) == do.call(paste, groups[i, c(...), drop = FALSE])))
    structure(orders, class = c("grouped_df", "tbl_df", "tbl", "data.frame"), groups = groups)
  }
  by_customer <- grouped("customer")
  told <- noted(by_customer |> summarize(spent = total(price)))
  check("a table in groups is said to be read as a whole, with the step that names them", told,
        paste0("assumption: the table is grouped by `customer`, and god does not use that grouping, so `summarize` works on the whole ",
               "table. Name the groups in the step itself: `summarize(spent = total(price), by = customer)`"))
  check("the answer is for the whole table until then", suppressMessages(collect(by_customer |> summarize(spent = total(price)))),
        collect(orders |> summarize(spent = total(price))))
  named <- eval(parse(text = sprintf("by_customer |> %s |> sort(customer)", sub(".*in the step itself: `(.*)`$", "\\1", told))))
  check("the step in the note answers for each group, and says no more", list(as.list(collect(named)), noted(named)),
        list(list(customer = c("Ana", "Ben"), spent = c(14, 7)), character()))
  check("a table in two groups, one of a name that needs backticks",
        grepl("`` summarize(n = row_count(), by = c(`sold in`, customer)) ``", noted(grouped("sold in", "customer") |> summarize(n = row_count())), fixed = TRUE), TRUE)
  check("nothing is said where the groups make no difference, nor of a table in none",
        c(noted(by_customer |> keep(price > 5) |> sort(price)), noted(by_customer |> take(2)), noted(by_customer |> add(half = price / 2)),
          noted(orders |> summarize(spent = total(price)))), character())
  check("nor of the table that a `join` brings", {
    towns <- structure(data.frame(customer = "Ana", town = "Ulm"), class = c("grouped_df", "tbl_df", "tbl", "data.frame"),
                       groups = data.frame(town = "Ulm", .rows = I(list(1L))))
    noted(orders |> join(towns, by = customer) |> summarize(n = row_count()))
  }, character())
  check("the text form is told in its own words", {
    said <- character()
    withCallingHandlers(run("by_customer then summarize [spent] as total([price])", by_customer = by_customer),
                        message = function(m) { said <<- c(said, conditionMessage(m)); invokeRestart("muffleMessage") })
    any(grepl("`summarize [spent] as total([price]) by [customer]`", said, fixed = TRUE))
  }, TRUE)
  if (requireNamespace("dplyr", quietly = TRUE)) {
    check("dplyr's own `group_by()` is told the same", noted(dplyr::group_by(orders, customer) |> summarize(spent = total(price))), told)
  } else {
    cat("dplyr: not checked here, because it is not installed. A skip is not a pass.\n")
  }
})
if (.Platform$OS.type != "unix") cat("  skip  an engine that does not know --language (its stand-in is a shell script)\n") else local({
  # An engine built before `--language` refuses the flag, and is asked again
  # without it (2026-12-08). The verbs answer, and a refusal still arrives in
  # god's words, in the text form the old engine knows.
  stand_in <- tempfile("unspoken-god-cli-")
  writeLines(c("#!/bin/sh",
               'for a in "$@"; do [ "$a" = "--language" ] && { echo "god: \\`--language\\` is not an option" >&2; exit 2; }; done',
               sprintf('exec "%s" "$@"', god:::god_binary())), stand_in)
  Sys.chmod(stand_in, "755")
  state <- god:::.god
  state$named_checked <- NULL
  on.exit({ Sys.unsetenv("GOD_CLI"); state$named_checked <- NULL })
  Sys.setenv(GOD_CLI = stand_in)
  check("an engine that does not know --language still answers the verbs",
        nrow(collect(sales |> take(2))), 2L)
  check_error("and still refuses in god's words",
              collect(sales |> keep(reveune > 1)), "Did you mean `revenue`?")
})
check_error("add_rows with a table and a `by` is told of the `by` alone",
            sales |> add_rows(sales, by = region), "`add_rows` takes no argument called `by`")
check_error("add_rows to a misspelled table suggests the one it meant",
            run("sales then add_rows salse"), "Did you mean `sales`?")

version <- system2(god:::god_binary(), "--version", stdout = TRUE)
check("the engine says its version, and it is this package's",
      version, paste("god-cli", as.character(packageVersion("god"))))

wide <- as.data.frame(matrix(1, nrow = 1, ncol = 60000))
names(wide) <- sprintf("gene_%06d", seq_len(60000))
check("a table too wide for the command line still answers",
      ncol(run("wide then take 1", wide = wide)), 60000L)
check("a text longer than a million characters is read to its end, on an older R too",
      nchar(god:::god_from(strrep("a", 1500000L), 2L)), 1499999L)

cat("\nthe same pipeline, written as dplyr\n")

check("show_as returns the translation",
      as.character(show_as("sales then keep where [region] is \"West\" then take 10")),
      "sales |>\n  filter((region == \"West\")) |>\n  head(10)\n")

# **The text ends in a newline, as Python's does.** R reads the engine a line
# at a time and joined the lines without it, so the two languages' values
# differed by that byte and the prompt came back on the code's last line.
check("show_as's text ends in a newline, as Python's does",
      endsWith(show_as("sales then take 1", "sql"), "\n"), TRUE)

# **Returned and not printed, as in Python** (2026-12-23). A line that ends in
# it shows the code once, and saving it in a name shows nothing. R printed the
# code on the way to the name until then. Pinned on both sides, so a page cannot
# show the same query twice or show it where nobody asked.
check("a line ending in show_as shows the code once",
      capture.output(show_as("sales then take 1", "sql")),
      c("WITH step0 AS (SELECT * FROM \"sales\"),",
        "     step1 AS (SELECT * FROM step0 LIMIT 1)",
        "SELECT * FROM step1"))
check("saving show_as's code in a name shows nothing",
      capture.output(saved <- show_as("sales then take 1", "sql")), character())
check("and the same with a table called `a`, which is asked for a second time",
      capture.output(saved_a <- show_as("a then take 1", "sql", a = sales)), character())
check("the name shows the code", capture.output(saved),
      capture.output(show_as("sales then take 1", "sql")))
check("and so does print, once", capture.output(print(saved)), capture.output(saved))
check("a code whose last newline was edited away still ends its line",
      capture.output({ print(sub("\n$", "", saved)); cat("next\n") }),
      c(capture.output(saved), "next"))
check("show_as's code is still a text",
      is.character(saved) && identical(paste0(saved, ""), as.character(saved)), TRUE)
# **A database connection takes it as the text it is.** DBI chooses its method by
# the class, and refused this one until the class was registered with S4.
check("a connection runs show_as's query",
      local({
        con <- dbConnect(duckdb())
        on.exit(dbDisconnect(con, shutdown = TRUE))
        dbWriteTable(con, "sales", sales)
        nrow(dbGetQuery(con, saved))
      }), 1L)
check("and run takes show_as's sentence",
      run(show_as("sales then take 1", "god")), run("sales then take 1"))

# **Every table a join names is described**, not only the head. The second is
# found in scope the way the first is, because `show_as` resolves the same
# names `run` does; treating the grammar's answer as one name broke on the
# first sentence that had two.
products <- data.frame(
  product = c("Widget", "Gadget"),
  maker   = c("Acme", "Bolt"),
  stringsAsFactors = FALSE
)
check("show_as describes every table a join names",
      as.character(show_as("sales then join products by [product] then sort [revenue] then take 3")),
      "sales |>\n  left_join(products, by = join_by(product), na_matches = \"never\") |>\n  arrange(revenue) |>\n  head(3)\n")

cat("\nwhat a pipeline does to the table, drawn\n")

# **Nothing here runs the pipeline**, and that is the point of the feature: the
# grammar reads the whole sentence against the columns before anything executes,
# so the drawing is available while the answer is not.

steps <- show_steps("sales then summarize [gross] as total([revenue]) by [region]")

check("a column the step makes is marked",
      grepl("+gross", format(steps, "text"), fixed = TRUE),
      TRUE)
check("and the ones it takes away are marked where they leave",
      grepl("-product", format(steps, "text"), fixed = TRUE),
      TRUE)

# **The drawing resolves the same names `show_as` does**, because both ask the
# one lookup. A join names a second table, and the drawing gives it a row of its
# own under the step that reads it.
check("a table joining in gets a row of its own",
      grepl("└ products", format(show_steps("sales then join products by [product]"), "text"), fixed = TRUE),
      TRUE)

# **A refused sentence is still drawn**, which is the thing an error message on
# its own cannot do: it says how far the pipeline got, and where the column went.
refused <- format(
  show_steps("sales then summarize [g] as total([revenue]) by [region] then keep where [product] is \"x\""),
  "text"
)
check("a refused sentence is drawn as far as it checked",
      grepl("+g", refused, fixed = TRUE),
      TRUE)
check("and carries the refusal under the words that stopped it",
      grepl("^^", refused, fixed = TRUE),
      TRUE)

# **The console gets the ladder and a page gets the picture**, and neither is an
# argument anybody passes: the method that draws is registered for knitr only.
check("the picture is a whole document",
      substr(format(steps, "svg"), 1, 5),
      "<svg ")
check("printing a drawing prints the ladder, not the picture",
      any(grepl("summarize", capture.output(print(steps)), fixed = TRUE)),
      TRUE)
check("a way of drawing that does not exist is refused",
      tryCatch({ format(steps, "picture"); "no refusal" },
               error = function(e) "refused"),
      "refused")

cat("\nthe verbs write the grammar's own sentence\n")

# **Asserted on the text rather than on the rows**, deliberately. A verb's whole
# job is to write a sentence; checking the table it eventually produces would
# pass just as happily on a sentence that meant something else and happened to
# agree on this fixture.

check("keep translates R's equality",
      format(sales |> keep(region == "West")),
      "sales\n  then keep where ([region] is \"West\")")

check("pick names its columns",
      format(sales |> pick(product, revenue)),
      "sales\n  then pick [product, revenue]")

check("all_but inverts the list rather than adding a verb",
      format(sales |> pick(all_but(cost))),
      "sales\n  then pick all_but [cost]")

check("add names the column it makes",
      format(sales |> add(margin = revenue - cost)),
      "sales\n  then add [margin] as ([revenue] - [cost])")

check("summarize carries its grouping",
      format(sales |> summarize(total = total(revenue), by = product)),
      "sales\n  then summarize [total] as total([revenue]) by [product]")

check("several grouping columns are written as a list",
      format(sales |> summarize(n = row_count(), by = c(region, product))),
      "sales\n  then summarize [n] as row_count() by [region, product]")

check("descending is a modifier on a column",
      format(sales |> sort(revenue, cost, desc = revenue)),
      "sales\n  then sort [revenue] descending, [cost]")

check("take counts rows",
      format(sales |> take(3)), "sales\n  then take 3")

check("the steps chain in the order they were written",
      format(sales |> keep(revenue > 100) |> take(2)),
      "sales\n  then keep where ([revenue] > 100)\n  then take 2")

cat("\nR's habits become the grammar's words\n")

# Each of these is a token that means something different in R, Python and SQL,
# so each one had to be replaced rather than passed through (§2.4). They are
# checked one at a time because a translator that got one wrong would still
# produce a sentence that parses.

written <- function(expr) sub("^sales\n  then keep where ", "", format(expr))

check("!= becomes is not",        written(sales |> keep(region != "West")), "([region] is not \"West\")")
check("& becomes and",            written(sales |> keep(revenue > 1 & cost > 1)), "(([revenue] > 1) and ([cost] > 1))")
check("| becomes or",             written(sales |> keep(revenue > 1 | cost > 1)), "(([revenue] > 1) or ([cost] > 1))")
check("! becomes not",            written(sales |> keep(!(region == "West"))), "(not ([region] is \"West\"))")
check("is_in becomes a set",      written(sales |> keep(is_in(region, "West", "East"))), "([region] is in {\"West\", \"East\"})")
check("%in% becomes a set",       written(sales |> keep(region %in% c("West", "East"))), "([region] is in {\"West\", \"East\"})")
check("a negated %in% is not in", written(sales |> keep(!(region %in% c("West")))), "([region] is not in {\"West\"})")
check("is.na becomes is missing", written(sales |> keep(is.na(cost))), "([cost] is missing)")
check("!is.na has its own words", written(sales |> keep(!is.na(cost))), "([cost] is not missing)")
check("TRUE becomes yes",         written(sales |> keep(region == TRUE)), "([region] is yes)")
check("FALSE becomes no",         written(sales |> keep(region == FALSE)), "([region] is no)")
check("NA becomes missing",       written(sales |> keep(region == NA)), "([region] is missing)")

check("a large number is never written in scientific notation",
      written(sales |> keep(revenue > 100000)), "([revenue] > 100000)")
# **And never with fewer digits than it holds.** `format()` kept seven
# significant digits and followed `options(OutDec)`, so the first of these went
# out as `> 123456.8` and returned other rows than the same sentence in Python.
check("a decimal keeps every digit it was written with",
      written(sales |> keep(revenue > 123456.78)), "([revenue] > 123456.78)")
check("a small one is written in digits",
      written(sales |> keep(revenue > 0.000000000001)), "([revenue] > 0.000000000001)")
check("a whole number of sixteen digits is not rounded",
      written(sales |> keep(revenue > 1234567890123456)), "([revenue] > 1234567890123456)")
check("a value that needs seventeen digits gets them",
      god:::god_number(0.1 + 0.2), "0.30000000000000004")
local({
  was <- options(digits = 3, OutDec = ",")
  on.exit(options(was))
  check("and neither options(digits) nor options(OutDec) can reach it",
        written(sales |> keep(revenue > 99.99)), "([revenue] > 99.99)")
})

cat("\nnothing runs until the answer is wanted\n")

check("a verb returns a pipeline, not a table",
      is.data.frame(sales |> take(1)), FALSE)
check("and it says what it is",
      inherits(sales |> take(1), "god_pipeline"), TRUE)
check("collect runs it",
      nrow(collect(sales |> take(2))), 2L)
check("converting runs it too",
      is.data.frame(as.data.frame(sales |> take(2))), TRUE)

# A backticked name may hold a space, and the launcher has to carry it whole:
# `system2` quotes nothing on its own, so the schema used to split at the
# space and the engine answered with its usage text instead of the rows.
spaced <- data.frame(`order date` = c("2026-01-02", "2026-01-05"),
                     total = c(40, 90), check.names = FALSE)
check("a column named with a space survives the launcher",
      collect(spaced |> keep(`order date` > "2026-01-03"))$total, 90)

check("the rows are the ones the text form gives",
      collect(sales |> keep(region == "West") |> sort(revenue, desc = TRUE) |> take(2))$revenue,
      run("sales then keep where [region] is \"West\" then sort [revenue] descending then take 2")$revenue)

cat("\nthe R form and the text form are the same sentence\n")

# The third witness (§13.2), asserted here as well as in the parity harness so
# that the R suite alone can catch a translator that has drifted.
same_query <- function(native, text) {
  columns <- god:::columns_of(sales)
  god_sql(format(native), columns) == god_sql(text, columns)
}

check("a filter agrees",
      same_query(sales |> keep(region == "West"), "sales then keep where [region] is \"West\""), TRUE)
check("a grouped summary agrees",
      same_query(sales |> summarize(total = total(revenue), by = product),
                 "sales then summarize [total] as total([revenue]) by [product]"), TRUE)
check("a sort agrees",
      same_query(sales |> sort(revenue, cost, desc = revenue),
                 "sales then sort [revenue] descending, [cost]"), TRUE)

cat("\none value applied to every column that matches\n")

survey <- data.frame(
  respondent = c(1, 2),
  q1_score   = c(4, 5),
  q2_score   = c(2, 5),
  region     = c("West", "East"),
  stringsAsFactors = FALSE
)

check("add writes the pattern and the value",
      format(survey |> add(where(starts_with(name, "q"), value * 2))),
      "survey\n  then add where (name starts with \"q\") as (value * 2)")
# **And their places**, since 2026-10-27: a remade column stays where it stood,
# as `mutate` and the code god prints for it both leave it. This answered
# `respondent, region, q1_score, q2_score` until then.
check("the matched columns keep their names and their places",
      names(collect(survey |> add(where(starts_with(name, "q"), value * 2)))),
      c("respondent", "q1_score", "q2_score", "region"))
check("and every one of them was doubled",
      collect(survey |> add(where(starts_with(name, "q"), value * 2)))$q1_score,
      c(8, 10))
check("summarize takes the same shape",
      collect(survey |> summarize(where(ends_with(name, "_score"), average(value))))$q2_score,
      3.5)
check("and it groups",
      nrow(collect(survey |> summarize(where(ends_with(name, "_score"), average(value)), by = region))),
      2L)
# **`value` inside a `when`** (2026-12-21): the one kind of value it was not
# put into, so counting each column's missing values was refused.
gappy <- data.frame(a = c(1, NA, 3), b = c(NA, NA, 6), region = c("West", NA, "East"),
                    stringsAsFactors = FALSE)
check("how many values each column is missing is one step",
      collect(gappy |> summarize(where(kind == "number", total(when(is_missing(value), 1, otherwise = 0))))),
      data.frame(a = 1, b = 2))
check("and a when can answer with the value itself",
      collect(gappy |> add(where(kind == "number", when(value > 2, 0, otherwise = value))))$a,
      c(1, NA, 0))

# Same split as `name`: R marks `value` only inside `where(...)`, so everywhere
# else it is an ordinary column reference. That is what keeps the check below
# true, and Python answers this one with the core's refusal instead.
check_error("outside where, a bare value is a column like any other",
            collect(survey |> add(x = value * 2)),
            "there is no column called `value`")
check_error("a pattern matching nothing makes nothing",
            collect(survey |> add(where(starts_with(name, "zzz"), value * 2))),
            "no column's name matches")
check_error("where has to say what to make of each column",
            collect(survey |> add(where(starts_with(name, "q")))),
            "where `value` is the column in hand: `add(where(starts_with(name, \"q\"), value * 2))`")
check("a column really called value is still reachable",
      nrow(collect(data.frame(value = c(1, 9)) |> keep(value > 5))), 1L)

cat("\nchoosing columns by the shape of their name\n")

wide <- data.frame(q1 = 1, q2 = 2, region = "W", revenue = 3, stringsAsFactors = FALSE)

check("pick where writes a question about a name",
      format(wide |> pick(where(starts_with(name, "q")))),
      "wide\n  then pick where (name starts with \"q\")")
check("and the columns that matched come back",
      names(collect(wide |> pick(where(starts_with(name, "q"))))),
      c("q1", "q2"))
check("it joins with or",
      names(collect(wide |> pick(where(starts_with(name, "q") | name == "region")))),
      c("q1", "q2", "region"))
check("and with not",
      names(collect(wide |> pick(where(!starts_with(name, "q"))))),
      c("region", "revenue"))
check("ends and contains work on a name too",
      names(collect(wide |> pick(where(ends_with(name, "1") | contains(name, "ven"))))),
      c("q1", "revenue"))

check("columns can be chosen by what they hold",
      names(collect(wide |> pick(where(kind == "number")))),
      c("q1", "q2", "revenue"))
check("and by what they do not hold",
      names(collect(wide |> pick(where(kind != "number")))),
      "region")
check("kind and name join, which is the point of the where",
      names(collect(wide |> pick(where(kind == "number" & starts_with(name, "q"))))),
      c("q1", "q2"))
check("one aggregation over every number, whatever they are called",
      names(collect(wide |> summarize(where(kind == "number", average(value))))),
      c("q1", "q2", "revenue"))
check_error("a kind the grammar does not have lists the ones it does",
            collect(wide |> pick(where(kind == "numeric"))),
            "`number`")

# The name tests are case-sensitive, and folding the case is how you ask for
# either. That is two words the vocabulary already had rather than a flag.
mixed <- data.frame(Q1 = 1, q2 = 2, Region = "x", stringsAsFactors = FALSE)
check("a name test is case-sensitive on its own",
      names(collect(mixed |> pick(where(starts_with(name, "q"))))), "q2")
check("and folding the case catches both",
      names(collect(mixed |> pick(where(starts_with(lower(name), "q"))))),
      c("Q1", "q2"))
check("the same two words fold a value",
      nrow(collect(mixed |> keep(lower(Region) == "x"))), 1L)
check_error("only text has a case",
            collect(mixed |> keep(lower(q2) == "x")),
            "Only text has a case")

check("the same three words test a value, with the subject written",
      format(wide |> keep(starts_with(region, "W"))),
      "wide\n  then keep where ([region] starts with \"W\")")
check("and they run",
      nrow(collect(wide |> keep(contains(region, "e")))), 0L)
check_error("a word without its `with` is told the whole of it",
            collect(wide |> keep(starts(region, "W"))),
            "`starts_with(region, \"W\")`")
check_error("a rename the other way round is told its order",
            collect(wide |> rename(region = area)),
            "takes the new name first and then the old one: `area = region`")

# **`grepl` reads a regular expression, and `contains` reads text as itself**
# (2026-12-05). Every `grepl` was read as `contains`, so `grepl("^W", region)`
# looked for the two characters `^W` and kept no rows without a word. Only a
# pattern that means the same either way is read now; any other is refused by
# the engine, naming the test it means.
check("a grepl of plain text is read as contains",
      format(wide |> keep(grepl("es", region))),
      "wide\n  then keep where ([region] contains \"es\")")
check_error("a grepl with an anchor is told the test it means",
            collect(wide |> keep(grepl("^W", region))),
            "so the text is read as itself: `starts_with(region, \"W\")`")
check_error("and ignore.case is not dropped",
            collect(wide |> keep(grepl("w", region, ignore.case = TRUE))),
            "`contains(lower(region), \"w\")`")
check_error("a pattern with no test of its own is refused, not matched as text",
            collect(wide |> keep(grepl("W.st", region))),
            "reads a pattern, and the grammar reads none")
check_error("and so it is where columns are chosen",
            collect(wide |> pick(where(grepl("^q", name)))),
            "`starts_with(name, \"q\")`")
# **Which way an order runs is said once, in `desc`** (2026-12-22). It was a
# function around the column until then.
says <- function(p) sub("^[^\n]*\n  then ", "", format(p))
down <- TRUE
up <- FALSE
for (case in list(
  list("one column takes TRUE", wide |> sort(region, desc = TRUE), "sort [region] descending"),
  list("FALSE is what sort does anyway", wide |> sort(region, desc = FALSE), "sort [region]"),
  list("one of several is named", wide |> sort(region, q1, desc = q1), "sort [region], [q1] descending"),
  list("two of three are named in c()", wide |> sort(region, q1, q2, desc = c(region, q2)),
       "sort [region] descending, [q1], [q2] descending"),
  list("missing goes beside it", wide |> sort(region, desc = TRUE, missing = "first"),
       "sort [region] descending missing first"),
  list("a value from the session answers", wide |> sort(region, desc = down), "sort [region] descending"),
  list("and one turned round", wide |> sort(region, desc = !up), "sort [region] descending"),
  list("rank takes the same", wide |> add(r = rank(q1, desc = TRUE)), "add [r] as rank([q1] descending)"),
  list("and the session's value there", wide |> add(r = rank(q1, desc = down)), "add [r] as rank([q1] descending)")
)) check(paste0("desc: ", case[[1L]]), says(case[[2L]]), case[[3L]])
sorter <- function(data, backwards) data |> sort(region, desc = backwards)
check("desc: an argument of the reader's own function",
      c(says(sorter(wide, TRUE)), says(sorter(wide, FALSE))), c("sort [region] descending", "sort [region]"))

for (case in list(
  list("dplyr's desc()", quote(wide |> sort(region, desc(q1))),
       "`desc` is an argument here and not a function. Largest first is `desc`: sort(region, q1, desc = q1)"),
  list("the text form's descending()", quote(wide |> sort(descending(region))),
       "`descending` is the word of the text form. Largest first is `desc`: sort(region, desc = TRUE)"),
  list("a minus sign", quote(wide |> sort(-region)), "sort(region, desc = TRUE)"),
  list("descending() in rank", quote(wide |> add(r = rank(descending(q1)))), "rank(q1, desc = TRUE)"),
  list("descending = TRUE in rank", quote(wide |> add(r = rank(q1, descending = TRUE))), "rank(q1, desc = TRUE)"),
  list("decreasing = TRUE, base R's", quote(wide |> sort(region, decreasing = TRUE)), "Largest first is `desc`"),
  list("TRUE for two columns", quote(wide |> sort(region, q1, desc = TRUE)),
       "does not say which of the 2 columns runs largest first. Name it, as in sort(region, q1, desc = q1)"),
  list("a flag for each column", quote(wide |> sort(region, q1, desc = c(FALSE, TRUE))), "sort(region, q1, desc = q1)"),
  list("a column that is not in the order", quote(wide |> sort(region, desc = q1)),
       "Put it in the order too: sort(region, q1, desc = q1)"),
  list("a misspelled column", quote(wide |> sort(region, q1, desc = regoin)), "Did you mean `region`?"),
  list("desc with no column beside it", quote(wide |> sort(desc = region)), "sort(region, desc = TRUE)"),
  list("a text that is no column", quote(wide |> sort(region, desc = "yes")), "`sort(desc = )` takes TRUE, or the names"),
  list("a number", quote(wide |> add(r = rank(q1, desc = 1))), "`rank(desc = )` takes TRUE, or the names"),
  list("rank told of another column", quote(wide |> add(r = rank(q1, desc = q2))), "rank(q1, desc = TRUE)")
)) check_error(paste0("desc: ", case[[1L]], " is told what to write"), eval(case[[2L]]), case[[3L]])

# **dplyr's spellings that answered with the wrong numbers** (2026-12-21).
# `by = c("buyer" = "person")` lost the name and joined `person` to `person`,
# and `.by` became a column while the whole table was averaged. Neither said a
# word. The table on the left has both names, which is what let it answer.
bought <- data.frame(id = 1:3, buyer = c("a", "b", "c"), person = c("c", "c", "a"))
buyers <- data.frame(person = c("a", "b", "c"), city = c("Rome", "Oslo", "Lima"))
check_error("dplyr's named c() in a join is told ==, not read by its values",
            bought |> join(buyers, by = c("buyer" = "person")),
            "god writes `==` between them, this table's name first: by = buyer == person")
check("and what it is told answers",
      collect(bought |> pick(id, buyer) |> join(buyers, by = buyer == person) |> sort(id))$city,
      c("Rome", "Oslo", "Lima"))
check_error("in a matching too",
            bought |> keep(matching(buyers, by = c("buyer" = "person"))),
            "by = buyer == person")
check_error("a key both tables share stays a name beside it",
            bought |> join(buyers, by = c("id", "buyer" = "person")),
            "by = c(id, buyer == person)")
check_error("one name twice is told the name by itself",
            bought |> join(buyers, by = c("person" = "person")),
            "god writes the name by itself: by = person")
check_error("a name R cannot write bare keeps its backticks",
            bought |> join(buyers, by = c("the buyer" = "person")),
            "by = `the buyer` == person")
check_error("dplyr's join_by() is told the same",
            bought |> join(buyers, by = join_by(buyer == person)),
            "by = buyer == person")
check_error("a key compared with anything but == is told why",
            bought |> join(buyers, by = buyer > person),
            "a join pairs the rows whose keys are equal")
check_error("a name inside the c() of a group is not dropped",
            sales |> summarize(sold = total(revenue), by = c(area = region)),
            "Rename it in a step before this one: rename(area = region)")
check_error("nor inside giving's",
            sales |> widen(name = product, value = revenue, by = region, giving = c(w = Widget)),
            "Rename it in the next step: rename(w = Widget)")
check_error("dplyr's .by is told by, and never makes a column",
            sales |> add(mean = average(revenue), .by = region),
            "god writes it without the dot: add(mean = average(revenue), by = region)")
check_error("in a summarize too, with every column it was given",
            sales |> summarize(sold = total(revenue), .by = c(region, product)),
            "god writes it without the dot: summarize(sold = total(revenue), by = c(region, product))")
check_error("and beside a where",
            sales |> add(where(kind == "number", value * 2), .by = region),
            "god writes it without the dot: add(where(kind == \"number\", value * 2), by = region)")
# A step with another library's word in it too is told the word, and then the argument (2026-12-27).
check_error("a step with a word of dplyr's in it is told both",
            sales |> summarize(sold = sum(revenue), .by = region), "`total(revenue)`. `.by` is `by` here")
check_error("and what to do with .groups",
            sales |> summarize(sold = sum(revenue), .groups = "drop"), "`total(revenue)`. Take `.groups` out too")
# A computed value where a column's name goes: the step before it, and then the name (2026-12-27).
check_error("a computed key is told the step that makes it",
            collect(sales |> summarize(sold = total(revenue), by = lower(region))),
            "`by` takes columns, and `lower(region)` is a computed value. Make it a column first: `|> add(key = lower(region)) |> summarize(sold = total(revenue), by = key)`")
check_error("and has the name that it was given", collect(sales |> summarize(sold = total(revenue), by = c(product, area = lower(region)))),
            "`by` takes columns, and `lower(region)` is a computed value. Make it a column first: `|> add(area = lower(region)) |> summarize(sold = total(revenue), by = c(product, area))`")
check_error("in a sort too", collect(sales |> sort(revenue / cost)), "`|> add(key = revenue / cost) |> sort(key)`")
check_error("and a question", collect(sales |> summarize(n = row_count(), by = region == "West")),
            "`|> add(key = region == \"West\") |> summarize(n = row_count(), by = key)`")
check_error("another package's function goes into the line as god's",
            collect(sales |> summarize(n = row_count(), by = substr(region, 1, 1))), "`|> add(key = characters_from(region, 1, 1)) |> summarize(n = row_count(), by = key)`")
check_error("and one that god has no word for is not shown", collect(sales |> summarize(n = row_count(), by = cor(revenue, cost))),
            "Make it a column first with an `add`, and name that here")
check_error("`mutate(a, .by = b)` with no such column is told the column first",
            sales |> summarize(sold = total(revnue), .by = region), "there is no column called `revnue`")
for (dotted in c(".keep", ".before", ".after", ".groups")) {
  check_error(sprintf("dplyr's %s is told, and never makes a column", dotted),
              do.call(summarize, stats::setNames(list(quote(sales), quote(total(revenue)), "x"),
                                                 c("", "sold", dotted))),
              sprintf("`%s` is dplyr's", dotted))
}
check("a column really called .by can be made in the text form",
      run("sales then add [.by] as 1 then take 1")$.by, 1)

# **What dplyr and tidyr call it, told in god's words** (2026-12-22). Each was R's
# own "unused argument", or a refusal that named nothing to write. What each is
# told is pasted where it is a whole sentence, because an example refused a
# second time is worse than none.
patches <- data.frame(g = c("a", "a", "b"), k = c("x", "y", "x"), v = c(1, 2, 3), w = c(5, NA, 1))
for (case in list(
  list("starts_with()", quote(patches |> pick(starts_with("v"))), "pick(where(starts_with(name, \"v\")))",
       quote(patches |> pick(where(starts_with(name, "v"))))),
  list("contains()", quote(patches |> pick(contains("v"))), "pick(where(contains(name, \"v\")))",
       quote(patches |> pick(where(contains(name, "v"))))),
  list("a minus sign in a pick", quote(patches |> pick(-v)), "pick(all_but(v))", quote(patches |> pick(all_but(v)))),
  list("! and c() in a pick", quote(patches |> pick(!c(v, w))), "pick(all_but(v, w))", NULL),
  list("a minus sign before a question", quote(patches |> pick(-starts_with("v"))),
       "pick(where(!starts_with(name, \"v\")))", quote(patches |> pick(where(!starts_with(name, "v"))))),
  list("a c() of columns", quote(patches |> pick(c(g, v))), "pick(g, v)", quote(patches |> pick(g, v))),
  list("a run of columns", quote(patches |> pick(g:v)), "Write each column", NULL),
  list("a new name in a pick", quote(patches |> pick(price = v)), "rename(price = v)", quote(patches |> rename(price = v))),
  list("a minus sign in lengthen", quote(patches |> pick(g, v, w) |> lengthen(-g)), "lengthen(all_but(g))",
       quote(patches |> pick(g, v, w) |> lengthen(all_but(g)))),
  list("tidyr's three words for lengthen",
       quote(patches |> lengthen(cols = c(v, w), names_to = "m", values_to = "x")),
       "In god's words the step is `lengthen(v, w, name = m, value = x)`",
       quote(patches |> lengthen(v, w, name = m, value = x))),
  list("tidyr's two for widen", quote(patches |> pick(g, k, v) |> widen(names_from = k, values_from = v)),
       "In god's words the step is `widen(name = k, value = v)`",
       quote(patches |> pick(g, k, v) |> widen(name = k, value = v))),
  list("id_cols", quote(patches |> widen(k, v, id_cols = g)), "by = g", NULL),
  list("two questions in a keep", quote(patches |> keep(v > 1, g == "a")), "keep(v > 1 & g == \"a\")",
       quote(patches |> keep(v > 1 & g == "a"))),
  list("an | among them", quote(patches |> keep(v > 1 | w > 1, g == "a")), "keep((v > 1 | w > 1) & g == \"a\")", NULL),
  list("a question beside a quantifier", quote(patches |> keep(where_any(kind == "number", value > 2), g == "a")),
       "keep(where_any(kind == \"number\", value > 2)) |> keep(g == \"a\")", NULL),
  list(".by in a take", quote(patches |> sort(v) |> take(1, .by = g)), "by = g", quote(patches |> sort(v) |> take(1, by = g))),
  list("how = in a join", quote(bought |> join(buyers, by = buyer == person, how = "inner")), "unmatched = \"none\"", NULL),
  list("a misspelled argument", quote(bought |> join(buyers, unmatchd = "none")), "Did you mean `unmatched`?", NULL),
  list("one argument too many", quote(patches |> take(1, g, TRUE, 5)), "is left over", NULL),
  # `by`, `ties` and `unmatched` need their names, as they do in Python.
  list("take's group with no name", quote(patches |> sort(v) |> take(1, g)), "take(1, by = g)",
       quote(patches |> sort(v) |> take(1, by = g))),
  list("two columns and ties with no name", quote(patches |> sort(v) |> take_last(1, "g", k, TRUE)),
       "take_last(1, by = c(g, k), ties = TRUE)", quote(patches |> sort(v) |> take_last(1, by = c(g, k), ties = TRUE))),
  list("join's keys with no name", quote(bought |> join(buyers, buyer == person, "none")),
       "join(buyers, by = buyer == person, unmatched = \"none\")",
       quote(bought |> join(buyers, by = buyer == person, unmatched = "none"))),
  list("matching's keys with no name", quote(bought |> keep(matching(buyers, buyer == person))),
       "matching(buyers, by = buyer == person)", quote(bought |> keep(matching(buyers, by = buyer == person)))),
  list("the start of a name", quote(patches |> take(1, b = g)), "Did you mean `by`?", NULL),
  list("a second table in add_rows", quote(patches |> add_rows(patches, bought)), "|> add_rows(bought)", NULL),
  list("a formula in when", quote(patches |> add(s = when(v > 2 ~ "high", TRUE ~ "low"))),
       "when(v > 2, \"high\", otherwise = \"low\")", quote(patches |> add(s = when(v > 2, "high", otherwise = "low")))),
  list("a formula in when with nothing for the rest", quote(patches |> add(s = when(v > 2 ~ "high"))),
       "when(v > 2, \"high\", otherwise = NA)", quote(patches |> add(s = when(v > 2, "high", otherwise = NA)))),
  list(".default in when", quote(patches |> add(s = when(v > 2, "high", .default = "low"))), "otherwise = \"low\"", NULL),
  list("across", quote(collect(patches |> summarize(across(c(v, w), mean), by = g))),
       "summarize(where(is_in(name, \"v\", \"w\"), average(value)), by = g)",
       quote(patches |> summarize(where(name == "v" | name == "w", average(value)), by = g))),
  list("== beside a c()", quote(patches |> keep(v == c(1, 3))), "is_in(v, 1, 3)", quote(patches |> keep(is_in(v, 1, 3)))),
  list("!= beside a c()", quote(patches |> keep(v != c(1, 3))), "!is_in(v, 1, 3)", NULL),
  list(".data$", quote(patches |> keep(.data$v > 1)), "so write `v`", NULL),
  list(".env$", quote(patches |> keep(v > .env$limit)), "so write `limit`", NULL),
  list("{{ }}", quote(patches |> keep(v > {{ limit }})), "so write `limit`", NULL),
  list("fill's .direction", quote(collect(patches |> fill_missing(w, .direction = "down"))), "sort(when) |> add(w = latest(w))", NULL),
  list("a group given to the function", quote(patches |> summarize(m = average(v, by = g))),
       "beside the answer: `summarize(m = average(v), by = g)`", quote(patches |> summarize(m = average(v), by = g))),
  # Each of these was told a `summarize`, with columns of the manual's (2026-12-28).
  list("a group given to the function in an add", quote(patches |> add(m = average(v, by = g), n = total(w, by = g))),
       "beside the answer: `add(m = average(v), n = total(w), by = g)`", quote(patches |> add(m = average(v), n = total(w), by = g))),
  list("a group given to a rank", quote(patches |> add(m = rank(v, by = g))), "beside the answer: `add(m = rank(v), by = g)`",
       quote(patches |> add(m = rank(v), by = g))),
  # What the function takes stays in the line, and each group is a step of its own.
  list("a group given to a rank with a desc", quote(patches |> add(m = rank(v, desc = TRUE, by = g))), "beside the answer: `add(m = rank(v, desc = TRUE), by = g)`",
       quote(patches |> add(m = rank(v, desc = TRUE), by = g))),
  list("a group given to a rank in a keep", quote(patches |> keep(rank(v, desc = TRUE, by = g) <= 2)), "`add(answer = rank(v, desc = TRUE), by = g)`", NULL),
  list("two groups given to two functions", quote(patches |> add(m = total(v, by = g), n = total(v, by = k))),
       "`add(m = total(v), by = g) |> add(n = total(v), by = k)`", quote(patches |> add(m = total(v), by = g) |> add(n = total(v), by = k))),
  list("a group's total beside the whole table's", quote(patches |> add(m = total(v, by = g), n = total(v))),
       "`add(m = total(v), by = g) |> add(n = total(v))`", quote(patches |> add(m = total(v), by = g) |> add(n = total(v)))),
  # One `by` for both made each part 1.
  list("a group's part of the whole", quote(patches |> add(m = total(v, by = g) / total(v))), "`add(answer = total(v), by = g)` gives it on every row", NULL),
  list("several columns called group", quote(collect(patches |> add(m = largest(v), group = c(g, k)))), "`add(m = largest(v), by = c(g, k))`",
       quote(patches |> add(m = largest(v), by = c(g, k)))),
  list("a group given to a count", quote(patches |> summarize(m = row_count(by = g))), "beside the answer: `summarize(m = row_count(), by = g)`",
       quote(patches |> summarize(m = row_count(), by = g))),
  list("a group given to a function in a keep", quote(patches |> keep(v > average(v, by = g))),
       "`add(answer = average(v), by = g)` gives it on every row, and `summarize(answer = average(v), by = g)` one row for each group", NULL),
  list("pick and drop =", quote(patches |> pick(g, drop = v)), "The columns to leave out go in `all_but`: pick(all_but(v))", quote(patches |> pick(all_but(v)))),
  list("pick and except =", quote(patches |> pick(except = c(v, w))), "pick(all_but(v, w))", quote(patches |> pick(all_but(v, w)))),
  list("drop_duplicates and on =", quote(collect(patches |> drop_duplicates(on = g))), "take(1, by = g)", NULL),
  list("drop_duplicates and subset =", quote(collect(patches |> drop_duplicates(subset = c("g", "k")))), "take(1, by = c(g, k))", NULL),
  list("two columns in total", quote(collect(patches |> add(m = total(v, w)))), "`total(where(is_in(name, \"v\", \"w\")))`. It leaves a missing value out", quote(patches |> add(m = total(where(is_in(name, "v", "w")))))),
  list("two columns in max", quote(collect(patches |> add(m = max(v, w)))),
       "`largest(where(is_in(name, \"v\", \"w\")))`",
       quote(patches |> add(m = largest(where(is_in(name, "v", "w")))))),
  list("text put together with +", quote(collect(patches |> add(s = g + "-" + k))), "`join_text(g, \"-\", k)`",
       quote(patches |> add(s = join_text(g, "-", k)))),
  list("a wrong key", quote(collect(bought |> join(buyers, by = buyer))),
       "`join(buyers, by = buyer == their_name)`", NULL)
)) {
  check_error(paste(case[[1L]], "is told what to write"), eval(case[[2L]]), case[[3L]])
  if (!is.null(case[[4L]])) check("and it runs", ncol(collect(eval(case[[4L]]))) > 0L, TRUE)
}
# **A column with nothing in it fits beside any kind** (2026-12-22). R files it
# under logical, which is what `read.csv` makes of an empty column, and five
# verbs refused it as a yes or no.
hollow <- data.frame(g = c("a", "b"), v = c(1, 2), e = c(NA, NA))
march <- data.frame(g = "c", v = 3, e = "seen")
check("an empty column stacks with numbers", collect(hollow |> pick(g, v, e) |> lengthen(v, e) |> sort(value))$value, c(1, 2, NA, NA))
check("and adds to one", collect(hollow |> add(z = v + e))$z, c(NA_real_, NA_real_))
check("and goes on top of last month's text", collect(hollow |> add_rows(march))$e, c(NA, NA, "seen"))
check("and under it", collect(march |> add_rows(hollow))$e, c("seen", NA, NA))
check("and is still the column it was when only carried", collect(hollow |> keep(v > 1))$e, NA)
check("and `kind` calls it what R does", names(collect(hollow |> pick(where(kind == "truth")))), "e")
check("a column read from a file with nothing in it is one", {
  path <- tempfile(fileext = ".csv")
  writeLines(c("g,v,e", "a,1,", "b,2,"), path)
  read <- read.csv(path)
  collect(read |> add(z = first_present(e, g)))$z
}, c("a", "b"))
check_error("a part of its date is told `to_date`", collect(hollow |> add(y = year(e))), "year(to_date(e))")

# **A name no column has is the value the session holds** (2026-12-22), and the
# sentence is the one Python writes, with the value in it.
cutoff <- 1
held_low <- list(low = 1, high = 3, names = c("a", "z"))
wanted_g <- c("a", "z")
for (case in list(
  list("a number", quote(patches |> keep(v > cutoff)), "keep where ([v] > 1)"),
  list("a piece of a list", quote(patches |> keep(v > held_low$low & v < held_low[["high"]])), "(([v] > 1) and ([v] < 3))"),
  list("a set", quote(patches |> keep(is_in(g, wanted_g))), "[g] is in {\"a\", \"z\"}"),
  list("a set with more beside it", quote(patches |> keep(!is_in(g, "q", wanted_g))), "[g] is not in {\"q\", \"a\", \"z\"}"),
  list("a set from a list", quote(patches |> keep(is_in(g, held_low$names))), "[g] is in {\"a\", \"z\"}"),
  list("a run of numbers", quote(patches |> keep(is_in(v, cutoff:2))), "[v] is in {1, 2}"),
  list("a value in an add", quote(patches |> add(limit = cutoff)), "[limit] as 1"),
  list("one named for the column it makes", quote(patches |> add(cutoff = cutoff)), "[cutoff] as 1"),
  list("one in a rule about names", quote(patches |> add(where(name == held_low$names[1], value + cutoff))), "where (name is \"a\") as (value + 1)"),
  list("one that fills", quote(patches |> fill_missing(w = cutoff)), "fill_missing [w] as 1"),
  list("a function's own argument", quote((function(least) patches |> keep(v > least))(2)), "([v] > 2)"),
  list("pi", quote(patches |> add(x = v * pi)), "3.14159265358979")
)) check(paste("from the session:", case[[1L]]), grepl(case[[3L]], format(eval(case[[2L]])), fixed = TRUE), TRUE)
check("and it answers", nrow(collect(patches |> keep(v > cutoff))), 2L)
check("a column of the same name is the column", {
  w <- 100
  nrow(collect(patches |> keep(w > 2)))
}, 1L)
check("and so is one a step before it made", {
  made <- 100
  nrow(collect(patches |> add(made = v * 2) |> keep(made > 2)))
}, 2L)
check_error("a column a step has dropped is not looked for in the session", {
  v <- 1
  collect(patches |> summarize(n = row_count(), by = g) |> keep(v > 0))
}, "so the name is not read from the session")
check_error("a name nothing holds is a missing column", collect(patches |> keep(v > cutof)), "no column called `cutof`")
check_error("several values where one goes", patches |> keep(v > c(cutoff, 2)[1:2]), "`c(cutoff, 2)[1:2]` holds 2 values")
check_error("and in an add", patches |> add(x = wanted_g), "put it on the table in R before the pipeline")
check_error("no values", { nobody <- character(); patches |> keep(g %in% nobody) }, "`nobody` holds no values")
check_error("a piece that is not there", patches |> keep(v > held_low$lwo), "`held_low$lwo` is nothing at all")
check_error("a class a sentence has no value for", { gap <- as.difftime(3, units = "days"); patches |> keep(v > gap) }, "`difftime`")
check_error("a call that reads nothing from the table is R's to answer first",
            collect(patches |> keep(v > nrow(patches))), "answer <- nrow(patches)")
check_error("the text form never looks at the session", run("patches then keep where [v] > [cutoff]"), "no column called `cutoff`")
check_error("a column's name held in a value", { by_what <- "v"; collect(patches |> sort(by_what)) }, "sort(.(as.name(by_what)))")
check("and what it is told answers", { by_what <- "v"; collect(eval(bquote(patches |> sort(.(as.name(by_what))))))$v }, c(1, 2, 3))

# **What the book's reading left open, each told what it means** (2026-12-05,
# later).
limit <- 2
check_error("rlang's !! is told the bare name, not read as two nots",
            wide |> keep(revenue > !!limit),
            "so write `limit` with no `!!`")
# A double negation in parentheses is R's, not rlang's (2026-12-06): R's tree
# keeps the `(` node between the two `!`, and it was refused as `!!`.
check("!(!x) with its parentheses is two nots",
      format(wide |> keep(!(!(revenue > 1)))),
      "wide\n  then keep where (not (not ([revenue] > 1)))")
check("and it answers",
      collect(wide |> keep(!(!(revenue > 1))))$revenue, 3)
dated <- data.frame(on = as.Date(c("2026-01-10", "2026-01-20")), n = 1:2)
day <- as.Date("2026-01-15")
check("a day R holds is written as to_date",
      format(eval(bquote(dated |> keep(on > .(day))))),
      "dated\n  then keep where ([on] > to_date(\"2026-01-15\"))")
check("and it answers",
      collect(eval(bquote(dated |> keep(on > .(day)))))$n, 2L)
stamp <- as.POSIXct("2026-01-15 10:00:00", tz = "UTC")
check("a date with a time of day is written as to_datetime",
      format(eval(bquote(dated |> keep(on > .(stamp))))),
      "dated\n  then keep where ([on] > to_datetime(\"2026-01-15 10:00:00Z\"))")
check("a function's argument keeps no parentheses of its operator's",
      format(wide |> add(w = round_below(revenue / 7), s = when(revenue > 1, "big", otherwise = "small"))),
      "wide\n  then add [w] as round_below([revenue] / 7), [s] as when([revenue] > 1, \"big\", otherwise \"small\")")
check("but an operator beside another keeps its own",
      format(wide |> add(w = round_below((revenue - q1) / (q2 - q1)))),
      "wide\n  then add [w] as round_below(([revenue] - [q1]) / ([q2] - [q1]))")
# Any outer pair holding the whole argument comes off, as Python's `_bare`
# takes it off (2026-12-06): the text tests and a quantifier kept theirs in R,
# so the two languages wrote two sentences. These are Python's, byte for byte.
check("a text test as a function's argument keeps no parentheses, as in Python",
      format(wide |> add(s = when(starts_with(region, "W"), 1, otherwise = 0),
                         e = to_text(ends_with(region, "W")),
                         c = when(contains(region, "W"), 1, otherwise = 0))),
      paste0("wide\n  then add [s] as when([region] starts with \"W\", 1, otherwise 0), ",
             "[e] as to_text([region] ends with \"W\"), [c] as when([region] contains \"W\", 1, otherwise 0)"))
check("a parenthesis inside a text value is read past",
      format(wide |> add(s = when(starts_with(region, "W)"), 1, otherwise = 0))),
      "wide\n  then add [s] as when([region] starts with \"W)\", 1, otherwise 0)")
check("a quantifier as a function's argument is written as Python writes it",
      format(wide |> add(s = when(where_any(starts_with(name, "q"), value > 1), 1, otherwise = 0))),
      "wide\n  then add [s] as when(any (name starts with \"q\") as (value > 1), 1, otherwise 0)")
check("and the table does not change",
      collect(wide |> add(s = when(starts_with(region, "W"), 1, otherwise = 0)))$s, 1)
check_error("drop_duplicates with columns is the engine's to tell",
            collect(wide |> drop_duplicates(region)),
            "For those values alone, once each: `|> pick(region) |> drop_duplicates()`")
# Its columns are named as `pick` names them (2026-12-06): each was written
# with `deparse`, so a name in quotes kept its quotes inside the brackets.
check("drop_duplicates takes a column's name in quotes, as pick does",
      format(wide |> drop_duplicates("region")),
      "wide\n  then drop_duplicates [region]")
check_error("and it is the engine's to tell, with the reader's column",
            collect(wide |> drop_duplicates("region")),
            "For those values alone, once each: `|> pick(region) |> drop_duplicates()`")
check_error("dplyr's .keep_all is told the steps that keep one whole row of each",
            collect(wide |> drop_duplicates(region, .keep_all = TRUE)),
            "To keep the first whole row for each `region`, by the column that holds the order: `|> sort(when) |> take(1, by = region)`")
check_error("and a vector of columns is told the same, with each of them",
            collect(wide |> drop_duplicates(c(region, q1))),
            "`|> sort(when) |> take(1, by = c(region, q1))`. For those values alone, once each: `|> pick(region, q1) |> drop_duplicates()`")
check_error("a bare column in summarize is told add ... by",
            collect(wide |> summarize(revenue, t = total(revenue), by = region)),
            "the verb is `add`: `add(t = total(revenue), by = region)`")
check_error("otherwise = missing is told NA",
            collect(wide |> add(k = look_up(region, "W", "w", otherwise = missing))),
            "R writes `NA`")
check_error("a grouped first with no sort is told to sort",
            collect(wide |> summarize(f = first(revenue), by = region)),
            "nothing has said what order the rows are in, so \"first\" has no meaning yet")
check_error("a text value holding a double quote is told so, plainly",
            wide |> keep(region == 'a"b'),
            "a text value cannot hold a double quote")
check("a refusal carries the class god_error",
      inherits(tryCatch(collect(wide |> keep(nope > 1)), error = identity), "god_error"), TRUE)
check("and a verb's own refusal too",
      inherits(tryCatch(wide |> keep(revenue > !!limit), error = identity), "god_error"), TRUE)
# **The older pipe, `%>%`, taken from dplyr.** It is the same function magrittr
# has, and dplyr is already a package these tests may use. The book writes `|>`
# alone; these keep somebody's older code working.
#
# **The name on the left is the table only when it holds the table the verb
# was handed** (2026-12-06). Anything else between them was lost: the sentence
# said `sales` for a subset of it, and `add_rows(sales)` was refused as a
# second table of the same name. Otherwise the sentence writes `table`, as `|>`
# does for a call. `sales` rather than `wide`, whose one row a `head` or a
# split hands back whole.
if (!requireNamespace("dplyr", quietly = TRUE)) {
  cat("  note: dplyr is not installed, so `%>%` is untested\n")
} else local({
  `%>%` <- dplyr::`%>%`
  check("magrittr's pipe names the table it was handed",
        format(`%>%`(wide, keep(region == "W"))),
        "wide\n  then keep where ([region] is \"W\")")
  check("magrittr's pipe names the table, through its own operator",
        format(sales %>% keep(revenue > 100)),
        "sales\n  then keep where ([revenue] > 100)")
  check("but not once subset has made another table of it",
        format(sales %>% subset(region == "East") %>% keep(revenue > 100)),
        "table\n  then keep where ([revenue] > 100)")
  check("or head",
        format(sales %>% head(2) %>% keep(revenue > 100)),
        "table\n  then keep where ([revenue] > 100)")
  check("so adding the table's own rows to its head is not refused",
        nrow(collect(sales %>% head(2) %>% add_rows(sales))), 7L)
  # purrr's `~ keep(., ...)` hands a piece the same way.
  pieces <- sales %>% split(.$region) %>% lapply(function(.) keep(., revenue > 100))
  check("a piece of a split is not the table it was split from",
        format(pieces$West), "table\n  then keep where ([revenue] > 100)")
  firsts <- . %>% keep(revenue > 100)
  check("a functional sequence hands a table no pipe names",
        format(firsts(sales)), "table\n  then keep where ([revenue] > 100)")
  check("and piped into one, the table is the one named",
        format(sales %>% firsts()), "sales\n  then keep where ([revenue] > 100)")
})
check_error("arithmetic on a pipeline is refused in god's words",
            (wide |> keep(revenue > 1)) + 1,
            "a pipeline is a sentence, not a column of values")

# The magrittr hook, set twice as a second attach sets it, is there once, and a
# detach takes it out while leaving anybody else's hook on the same event.
local({
  event <- packageEvent("magrittr", "attach")
  saved <- getHook(event)
  on.exit(setHook(event, saved, action = "replace"))
  ours <- function() Filter(function(hook) !is.null(attr(hook, "god_hook")), getHook(event))
  theirs <- function(...) NULL
  setHook(event, theirs)
  god:::god_magrittr_hook(TRUE)
  god:::god_magrittr_hook(TRUE)
  check("god's magrittr hook, set twice, is there once", length(ours()), 1L)
  god:::god_magrittr_hook(FALSE)
  check("and a detach takes it out", length(ours()), 0L)
  check("leaving another package's hook where it was",
        any(vapply(getHook(event), identical, logical(1), theirs)), TRUE)
})

# **R and Python differ here, and both are right.** `where()` has its own reader
# in R, so a bare `name` anywhere else is an ordinary column reference, which is
# what keeps a column actually called `name` reachable. Python has no such
# reader, so `name` there is the keyword object and the core refuses it outside
# a `pick`.
check_error("outside where, a bare name is a column like any other",
            collect(wide |> keep(starts_with(name, "q"))),
            "there is no column called `name`")
check("and a column really called name is reachable",
      names(collect(data.frame(name = "x", n = 1) |> keep(starts_with(name, "x")))),
      c("name", "n"))
check_error("a pattern matching nothing is refused",
            collect(wide |> pick(where(starts_with(name, "zzz")))),
            "no column's name matches")

cat("\npercentiles, and dates in text (2026-12-22)\n")
{
  waits <- data.frame(ward = c("a", "a", "a", "b", "c"), wait = c(1, 2, 4, 9, NA))
  check("a percentile is R's own quantile, for each group",
        collect(waits |> summarize(p = percentile(wait, 90), by = ward) |> sort(ward))$p,
        c(quantile(c(1, 2, 4), 0.9, names = FALSE), 9, NA))
  check_error("quantile is told percentile, with its share in a hundred",
              collect(waits |> summarize(p = quantile(wait, 0.25))), "`percentile(wait, 25)`")
  seen <- data.frame(id = 1:3, us = c("1/2/2026", "01/15/2026 2:30 PM", NA),
                     iso = c("2026-01-02", "2026-01-15 14:30", NA))
  read <- collect(seen |> add(day = to_date(us, "month first"), at = to_datetime(us, "month first"),
                              same = to_datetime(iso)))
  check("a date written month first is read when told so", read$day, as.Date(c("2026-01-02", "2026-01-15", NA)))
  check("and keeps its time of day in to_datetime", format(read$at, "%Y-%m-%d %H:%M", tz = "UTC"),
        c("2026-01-02 00:00", "2026-01-15 14:30", NA))
  check("which answers as the year-first text does", read$at, read$same)
  noon <- as.POSIXct("2026-01-15 12:00:00", tz = "UTC")
  check("a time R holds is compared by its moment", collect(seen |> keep(to_datetime(iso) > noon))$id, 2L)
  noon <- as.POSIXct("2026-01-15 07:00:00.25", tz = "America/New_York")
  check("and on another clock it is the same moment, in UTC", format(seen |> keep(to_datetime(iso) > noon)),
        "seen\n  then keep where (to_datetime([iso]) > to_datetime(\"2026-01-15 12:00:00.25Z\"))")
  check_error("lubridate's mdy is told the order in words", collect(seen |> add(d = mdy(us))),
              "`to_date(us, \"month first\")`")
  check_error("a date beside text shows the text made a date", collect(seen |> add(d = to_date(iso)) |> keep(d > "2026-01-01")),
              "`d > to_date(\"2026-01-01\")`")
  check_error("a date read in the wrong order says what it met", collect(seen |> add(d = to_date(us))),
              "Where the month or the day comes first, say so: `to_date(us, \"month first\")`")
}

# Large enough for DuckDB to read on several threads, where one tie was broken
# two ways by two steps. And 300 rows asked about a larger table, which moved
# the rows of a `keep(matching())`.
cat("\nrows that tie, and an order already settled (2026-12-22)\n")
{
  at <- seq_len(30000L)
  tied <- data.frame(id = at, day = (at * 7919L) %% 60L, big = (at * 10007L) %% 7L > 3L,
                     region = paste0("r", at %% 5L))
  streaks <- collect(tied |> sort(day) |> add(new = when(big == previous(big), 0, otherwise = 1)) |>
                       add(streak = running_total(new)) |> add(n = row_number()))
  check("every step sees rows that tie in one order, so a streak holds one kind of row",
        sum(tapply(streaks$big, streaks$streak, function(b) length(unique(b))) > 1L), 0L)
  check("and the rows come back in the order they were numbered", all(streaks$n == at), TRUE)
  check("no column of god's own comes back with them", names(streaks), c(names(tied), "new", "streak", "n"))
  few <- head(tied, 300L)
  larger <- data.frame(region = rep(paste0("r", 0:3), 25000L))
  check("a keep that asks a larger table keeps the order of the sort before it",
        collect(few |> sort(id, desc = TRUE) |> keep(matching(larger, by = region)) |> take(5))$id,
        c(300L, 298L, 297L, 296L, 295L))
  shares <- collect(tied |> summarize(n = row_count(), by = c(region, day)) |> add(share = n / total(n), by = region))
  check("and an add by group keeps a summarize's groups sorted",
        identical(order(shares$region, shares$day), seq_len(nrow(shares))), TRUE)
  newest <- few |> sort(id, desc = TRUE)
  check("an order outlives the pick that takes its column away",
        collect(newest |> add(at = id * 2) |> pick(at, region) |> add(n = row_count(), by = region) |> take(5))$at,
        c(600, 598, 596, 594, 592))
  check("and the add that writes over it",
        collect(newest |> add(at = id, id = 0) |> add(n = row_count(), by = region) |> take(3))$at, c(300L, 299L, 298L))
  check("and the rename that gives it another name",
        collect(newest |> rename(at = id) |> add(n = row_count(), by = region) |> take(3))$at, c(300L, 299L, 298L))
  twice <- data.frame(zone = c("a", "a", "a", "b"), day = c(1, 1, 2, 1))
  check("two rows are alike in every column, also in one that no other step reads",
        as.numeric(collect(twice |> drop_duplicates() |> summarize(n = row_count(), by = zone))$n), c(2, 1))
}

# **With no `sort`, `first` and `last` are the first row and the last one, as the table stands** (2026-12-27). DuckDB's own
# `first(x)` is any thread's first in a long table, and another row's behind a step that leaves an order of its own.
{
  rows <- data.frame(id = 1:60, v = (1:60 * 37) %% 61, shop = rep(c("c", "b", "a"), 20))
  ends <- function(steps) as.numeric(unlist(collect(steps |> summarize(first = first(v), last = last(v)))))
  check("the first row and the last with no sort, as the table stands", ends(rows |> keep(id > 0)), c(37, 24))
  check("and behind a rank", ends(rows |> add(place = rank(v))), c(37, 24))
  check("and behind an answer for each group", ends(rows |> add(part = v / total(v), by = shop)), c(37, 24))
  sold <- data.frame(month = c(3, 1, 2, 1, 3, 2, 4), price = c(30, 5, 20, 5, 1, 2, 7))
  check("an index against the first month",
        collect(sold |> summarize(rev = total(price), by = month) |> add(base = first(rev), end = last(rev), index = rev / first(rev)))[-1L],
        data.frame(rev = c(10, 22, 31, 7), base = 10, end = 7, index = c(1, 2.2, 3.1, 0.7)))
  long <- data.frame(i = seq_len(300000L))
  check("and in a table of 300,000 rows", as.numeric(unlist(collect(long |> summarize(first = first(i), last = last(i))))), c(1, 300000))
}

cat("\nseveral parts in one pick, and several rules in one step (2026-12-22)\n")
{
  parts <- data.frame(id = 1:3, region = c("West", "East", "West"),
                      q1 = c(1, 2, 3), q2 = c(4, 5, 6), Notes = c("a", "b", "c"))
  check("a column named first goes first, and the rest follow",
        names(collect(parts |> pick(Notes, all_but(Notes)))), c("Notes", "id", "region", "q1", "q2"))
  check("and one named last goes last",
        names(collect(parts |> pick(all_but(id), id))), c("region", "q1", "q2", "Notes", "id"))
  check("a rule stands between names",
        names(collect(parts |> pick(id, where(starts_with(name, "q")), region))), c("id", "q1", "q2", "region"))
  check_error("a name after all_but could mean two things, and both are shown",
              collect(parts |> pick(all_but(id), region)),
              "pick(all_but(id, region), region)")
  check("a rule passes over the columns in `by`",
        collect(parts |> summarize(where(kind == "text", unique_count(value)), by = region) |> sort(region)),
        data.frame(region = c("East", "West"), Notes = c(1, 2)))
  both <- collect(parts |>
    summarize(rows = row_count(),
              where(starts_with(name, "q"), average(value), name = "{name}_average"),
              where(starts_with(name, "q"), largest(value), name = "{name}_largest"), by = region) |>
    sort(region))
  check("two rules and a named value stand in the order written",
        names(both), c("region", "rows", "q1_average", "q2_average", "q1_largest", "q2_largest"))
  check("and each answers its own", both$q2_average, c(5, 5))
  check_error("two rules with one set of names are told `name`",
              collect(parts |> summarize(where(starts_with(name, "q"), average(value)), where(starts_with(name, "q"), largest(value)))),
              "name = \"{name}_largest\"")
  check_error("glue's `{.col}` is told `{name}`",
              collect(parts |> add(where(starts_with(name, "q"), value * 2, name = "{.col}_twice"))),
              "`{.col}` stands for nothing")
  check_error("two functions in one across are two rules, each with a name",
              collect(parts |> summarize(across(c(q1, q2), list(mean = mean, max = max)))),
              "average(value), name = \"{name}_mean\"), where(is_in(name, \"q1\", \"q2\"), largest(value), name = \"{name}_max\"))")
  check_error("and dplyr's own template is written as god's",
              collect(parts |> summarize(across(q1, mean, .names = "{.col}_mean"))),
              "summarize(where(name == \"q1\", average(value), name = \"{name}_mean\"))")
  check_error("everything() after a name is told all_but", parts |> pick(q1, everything()), "pick(q1, all_but(q1))")
  check_error("and in front of one", parts |> pick(everything(), q1), "`pick(all_but(q1), q1)`. It puts `q1` last")
  check_error("and in front of a question", parts |> pick(everything(), starts_with("q")),
              "pick(where(!starts_with(name, \"q\")), where(starts_with(name, \"q\")))")
  check_error("and alone is told that it does nothing", parts |> pick(everything()), "Leave the step out")
  check_error(".before is told how to move the column it makes",
              parts |> add(gap = q2 - q1, .before = q1), "pick(gap, all_but(gap)) puts it first")
  check_error("and .before in a pick is not told to be a new name",
              parts |> pick(q1, .before = q2), "pick(q1, all_but(q1)) puts it first")
  wanted <- c("q1", "q2")
  check_error("all_of is told the question about a name", parts |> pick(all_of(wanted)), "pick(where(is_in(name, wanted)))")
  check_error("beside a name, and turned round", parts |> pick(id, -any_of(wanted)), "pick(id, where(!is_in(name, wanted)))")
  check_error("and so is the list on its own", collect(parts |> pick(wanted)), "pick(where(is_in(name, wanted)))")
  check_error("in the reader's own verb", collect(parts |> lengthen(wanted)), "lengthen(where(is_in(name, wanted)))")
  check_error("and where a step takes names alone, the text form",
              collect(parts |> summarize(n = row_count(), by = wanted)),
              "run(sprintf(\"sales then summarize [n] as row_count() by [%s]\", toString(wanted)))")
  check_error("with the names it holds, where dplyr's word stands", parts |> summarize(n = row_count(), by = all_of(wanted)),
              "`by` takes each column by its name, and `all_of(wanted)` stands for the ones that `wanted` holds: q1, q2. The text form can take them from `wanted`")
  check_error("each in brackets of its own in a sort", collect(parts |> sort(wanted)), "run(paste(\"sales then sort\", toString(sprintf(\"[%s]\", wanted))))")
  check("and the text form does",
        list(names(run(sprintf("parts then summarize [n] as row_count() by [%s]", toString(wanted)))), nrow(run(paste("parts then sort", toString(sprintf("[%s]", wanted)))))),
        list(c("q1", "q2", "n"), nrow(parts)))
  check("which reads it", names(collect(parts |> pick(where(is_in(name, wanted))))), wanted)
  check_error("a function of names is told the rule", collect(parts |> rename(toupper)), "rename(upper(name))")
  check_error("and a column with its table in front, that a new name goes first", parts |> rename(parts$q1), "`rename` takes `new = old` pairs")
  check("a rule renames every column", names(collect(parts |> rename(upper(name)))),
        c("ID", "REGION", "Q1", "Q2", "NOTES"))
  before <- "old_"
  check("and the ones a question chooses, with a value from the session",
        names(collect(parts |> rename(where(starts_with(name, "q"), join_text(before, name))))),
        c("id", "region", "old_q1", "old_q2", "Notes"))
  check_error("two columns cannot take one name",
              collect(parts |> rename(where(starts_with(name, "q"), first_characters(name, 1)))),
              "would both be called `q`")
  marks <- data.frame(id = 1:3, q1 = c(1, NA, NA), q2 = c(4, 5, NA))
  wanted <- c("q1", "q2")
  check("a total across the columns of each row passes over a hole",
        collect(marks |> add(s = total(where(starts_with(name, "q")))))$s, c(5, 5, NA))
  check("columns named in the session are asked for with is_in",
        collect(marks |> add(s = average(where(is_in(name, wanted)))))$s, c(2.5, 5, NA))
  check("each column can be read through a value",
        collect(marks |> add(s = total(where(is_in(name, wanted), when(is_missing(value), 1, otherwise = 0)))))$s, c(0, 1, 2))
  check("pick asks the same question, turned round",
        names(collect(marks |> pick(where(!is_in(name, wanted))))), "id")
  check_error("rowSums over across() is told the word and the question",
              marks |> add(s = rowSums(across(starts_with("q")))), "total(where(starts_with(name, \"q\")))")
  check_error("and over named columns, their names",
              marks |> add(s = rowMeans(pick(q1, q2))), "average(where(is_in(name, \"q1\", \"q2\")))")
  check("a rule that changes nothing hands the table on",
        names(collect(parts |> rename(trim(name)))), names(parts))
}

cat("\nthe first column that has a value\n")

patchy_three <- data.frame(a = c(1, NA, NA), b = c(NA, 2, NA), c = c(9, 9, 9))

check("it reads left to right and takes the first one present",
      collect(patchy_three |> add(best = first_present(a, b, c)))$best,
      c(1, 2, 9))
check("order is priority, so swapping the arguments changes the answer",
      collect(patchy_three |> add(best = first_present(c, a, b)))$best,
      c(9, 9, 9))
check("a zero is present, and only missing is skipped",
      collect(data.frame(a = c(0, NA), b = c(5, 5)) |> add(best = first_present(a, b)))$best,
      c(0, 5))
check("a value can be the last place to look, written as a value",
      trimws(tail(strsplit(format(patchy_three |> add(best = first_present(a, 0))), "\n")[[1]], 1)),
      "then add [best] as first_present([a], 0)")
# A host's missing value is `missing`, in both languages: Python refused
# pandas' `NaN` and `pd.NA` where R wrote its own as `missing`.
last_line <- function(p) trimws(tail(strsplit(format(p), "\n")[[1]], 1))
check("`NA` is written as missing",
      last_line(patchy_three |> keep(a != NA)), "then keep where ([a] is not missing)")
check("`NaN` is written as missing",
      last_line(patchy_three |> keep(a != NaN)), "then keep where ([a] is not missing)")
check_error("infinity is a number with no digits, and is still refused",
            format(patchy_three |> keep(a > Inf)),
            "cannot write `Inf`")
check("and text is text rather than a column's name",
      collect(data.frame(who = c("ann", NA)) |> add(said = first_present(who, "nobody")))$said,
      c("ann", "nobody"))
check("all missing leaves it missing",
      is.na(collect(data.frame(a = NA_real_, b = NA_real_) |> add(best = first_present(a, b)))$best),
      TRUE)

check_error("one column is not a choice",
            collect(patchy_three |> add(best = first_present(a))),
            "`first_present` takes at least 2 values: the values to look in, in order. 1 was written")
check_error("the columns have to hold the same kind of thing",
            collect(data.frame(a = 1, b = "x") |> add(best = first_present(a, b))),
            "same kind of thing")

cat("\na place is worked out over the rows, not for one of them\n")

ranked <- data.frame(
  heat  = c("x", "x", "y", "y"),
  name  = c("a", "b", "c", "d"),
  score = c(20, 20, 5, 50),
  stringsAsFactors = FALSE
)

check("rank writes an ordering key, not a value",
      format(ranked |> add(place = rank(score, desc = TRUE))),
      "ranked\n  then add [place] as rank([score] descending)")
check("ties share a place and the next one skips",
      collect(ranked |> add(place = rank(score)) |> sort(name))$place,
      c(2, 2, 1, 4))
check("a group restarts the numbering",
      collect(ranked |> add(place = rank(score, desc = TRUE), by = heat) |> sort(name))$place,
      c(1, 1, 2, 1))
check("row_number never ties where rank does",
      collect(ranked |> sort(score) |> add(n = row_number()) |> sort(n))$n,
      c(1, 2, 3, 4))

check_error("row_number without a sort says what to write",
            collect(ranked |> add(n = row_number())),
            "nothing has said what that order is")
check_error("a window cannot choose the rows it is computed over",
            collect(ranked |> keep(rank(score) <= 2)),
            "`rank` is worked out after the rows are chosen, so it cannot choose them")
check_error("a window in a summarize is refused in its own words",
            collect(ranked |> summarize(p = rank(score), by = heat)),
            "`rank` gives one value for each row, and `summarize` keeps one row for each group")

cat("\na filtering join reads a second table from inside a condition\n")

# `matching` is the only expression that names a table, so the verb has to
# notice it and hand that table over. Nothing else in a sentence reaches outside
# the table at its head, which is why this is worth its own section.
catalog <- data.frame(
  product = c("Widget", "Gizmo"),
  maker   = c("Acme", "Globex"),
  stringsAsFactors = FALSE
)

check("a semi join keeps only the rows with a partner",
      collect(sales |> keep(matching(catalog, by = product)))$product,
      c("Widget", "Widget", "Widget"))
check("an anti join keeps exactly the others",
      unique(collect(sales |> keep(!matching(catalog, by = product)))$product),
      "Gadget")
check("the table travels with the pipeline",
      "catalog" %in% names(.subset2(sales |> keep(matching(catalog, by = product)), "tables")),
      TRUE)

# **A pipeline refuses a table's questions.** R's own answer for each would
# be NULL or the plan's internals, silently; `sum(p$revenue)` would be 0.
# Python raises a TypeError for the same misuse without being asked, so the
# two languages fail the same slip the same loud way.
check_error("a column cannot be taken from a plan",
            (sales |> take(1))$revenue,
            "collect")
check_error("a plan has no row count",
            nrow(sales |> take(1)),
            "collect")
check_error("a plan does not name its columns",
            names(sales |> take(1)),
            "collect")
check_error("a plan cannot be subset",
            (sales |> take(1))[1, ],
            "collect")
# **What R puts into a table is a step here** (2026-12-27). `west$year <- 2026` went into the list that a pipeline is, so it said
# nothing, and the sentence ran without the column.
put_into <- sales |> keep(region == "West")
check_error("a column put into a plan is told the step that makes one", { put_into$year <- 2026 },
            "`$year <-` changes a table. The step that makes a column is `add`: `pipeline |> add(year = 2026)`")
check_error("and one by its name in brackets", { put_into[["unit cost"]] <- "a" }, "`pipeline |> add(`unit cost` = \"a\")`")
check_error("and in single ones", { put_into["year"] <- 2026 }, "`pipeline |> add(year = 2026)`")
check_error("a column taken out of a plan is told the step", { put_into$cost <- NULL },
            "The step that leaves a column out is `pick`: `pipeline |> pick(all_but(cost))`")
check_error("a plan takes no new names", { names(put_into) <- c("a", "b") }, "`pipeline |> rename(new_name = old_name)`")
check_error("by neither of the two ways", { colnames(put_into) <- c("a", "b") }, "`pipeline |> rename(new_name = old_name)`")
check_error("nor do rows of it change", { put_into[1, 2] <- 0 }, "`add`, with `when` for some of the rows, and `fill_missing` for the missing ones")
check("and the plan is as it was", names(collect(put_into)), names(sales))
# Each of these answered about the three parts of a plan: no missing value, no row twice, and the pipeline itself.
check_error("a plan has no missing values to count", sum(is.na(put_into)), "`collect(pipeline) |> is.na()` asks the table it makes")
check_error("nor to ask for", anyNA(put_into), "`collect(pipeline) |> anyNA()`")
check_error("nor rows alike", duplicated(put_into), "`collect(pipeline) |> duplicated()`")
check_error("nor column names", colnames(put_into), "`names(collect(pipeline))` names the table it makes")
check_error("`na.omit` is told god's word", na.omit(put_into), "The grammar's word for it is `drop_missing`")
# An editor and `ls.str()` ask these of every name a session holds, so a plan answers them.
check("`str` says what a pipeline is", utils::capture.output(utils::str(put_into)),
      " a pipeline from `sales`, with 1 step. `str(collect(...))` looks into the table it makes")
check("and a pipeline does not end the list of a session's names", local({
  first <- 1L
  plan <- put_into
  sub(" .*", "", utils::capture.output(print(utils::ls.str())))
}), c("first", "plan"))
check("a pipeline has no name to offer after `$`", utils::.DollarNames(put_into, pattern = ""), character())
check("the key can be left to the shared names",
      nrow(collect(sales |> keep(matching(catalog)))), 3L)
check("a filtering join adds no columns",
      names(collect(sales |> keep(matching(catalog, by = product)))),
      names(sales))

check_error("matching cannot be half of a bigger question",
            collect(sales |> keep(matching(catalog, by = product) & revenue > 100)),
            "has to be alone in its `keep`")
check_error("matching needs a table rather than a value",
            sales |> keep(matching("catalog")),
            "Write the name of a table with no quotes round it: `catalog`")

cat("\nafter a join, the words that read the rows' order wait for a sort\n")

# **`take 3` after a join gave three different rows in two places**, and `first`
# and `last` traded values, because a database hands a join's rows back in an
# order of its own. So the words that read the order the rows are in wait for a
# sort after a join. The Python suite asks the same sentences.
managers_here <- data.frame(area = c("West", "East"), manager = c("Ada", "Grace"))
refused <- tryCatch(
  collect(sales |> join(managers_here, by = region == area) |> take(2)),
  error = function(e) conditionMessage(e))
check("take after a join waits for a sort",
      grepl("Sort after the join", refused, fixed = TRUE), TRUE)
check("and a sort after the join is enough",
      nrow(collect(sales |> join(managers_here, by = region == area) |>
                     sort(revenue, desc = TRUE) |> take(2))), 2L)

# **Rows that tie on a `sort` stay where the table has them** (2026-12-26), as they do in dplyr,
# and in the groups' order where a group made them. A grouped `take` used to list groups that tied
# in either order, and then in the groups' own.
tied <- data.frame(id = c(3, 1, 2, 1, 3, 2), revenue = c(200, 50, 200, 200, 10, 5))
check("rows that tie on a sort stay where the table has them",
      list(collect(tied |> sort(revenue, desc = TRUE) |> take(1, by = id))$id, collect(tied |> sort(revenue, desc = TRUE))$id,
           collect(tied |> sort(id) |> sort(revenue, desc = TRUE) |> take(3))$id, collect(tied |> summarize(most = largest(revenue), by = id) |> sort(most))$id),
      list(c(3, 2, 1), c(3, 2, 1, 1, 3, 2), c(1, 2, 3), c(1, 2, 3)))

cat("\ndates, and looking along the rows\n")

diary <- data.frame(
  g = c("a", "a", "b"),
  on_ = c("2026-01-02", "2026-01-05", "2026-01-06"),
  x = c(10, 20, 30),
  stringsAsFactors = FALSE
)

dated <- collect(diary |> add(d = to_date(on_)) |> add(y = year(d), m = month(d), wd = weekday(d)))
check("year and month read what they say", c(dated$y[1], dated$m[1]), c(2026, 1))
# Monday is 1, and it is the grammar's numbering rather than the engine's: asked
# plainly, the two engines disagree about this Friday and neither complains.
check("weekday counts Monday as 1", dated$wd, c(5, 1, 2))

check_error("a date part refuses a number, which holds no date",
            collect(diary |> add(y = year(x))), "It holds no date to read")
check_error("and names the conversion of text",
            collect(diary |> add(y = year(on_))), "`to_date(on_)`")

running <- collect(diary |> sort(on_) |> add(so_far = running_total(x)))
check("the running total adds up as it goes", running$so_far, c(10, 30, 60))

grouped <- collect(diary |> sort(on_) |> add(so_far = running_total(x), by = g))
check("by restarts it", grouped$so_far, c(10, 30, 30))
# Computing a window regroups the rows, so the sort has to be said again in the
# query or the same sentence comes back in different orders on different engines.
check("and the order that was asked for survives", grouped$on_,
      c("2026-01-02", "2026-01-05", "2026-01-06"))

steps <- collect(diary |> sort(on_) |> add(before = previous(x), after = following(x)))
check("previous looks one row back", steps$before, c(NA, 10, 20))
check("following looks one row on", steps$after, c(20, 30, NA))

check_error("a window that is not told an order needs a sort",
            collect(diary |> add(v = running_total(x))),
            "nothing has said what that order is")

cat("\nconverting, text, and between\n")

# `n` is written as `7L`, a habit from when R's `c(7, 99)`, a double, gave "7.0"
# where Python gave "7". A whole number is written whole now, however it is
# stored; the check after "a conversion says what it gives" holds to that with
# doubles.
messy <- data.frame(raw = c("  ann marie  ", "  bob  "), n = c(7L, 99L),
                    stringsAsFactors = FALSE)

tidied <- collect(
  messy |>
    add(name = trim(raw)) |>
    add(first = split_text(name, " ", 1), size = characters(name),
        fixed = replace_text(name, "a", "A"))
)
check("trim takes the spaces off both ends", tidied$name, c("ann marie", "bob"))
check("split_text says which piece it wants", tidied$first, c("ann", "bob"))
check("characters counts them", tidied$size, c(9, 3))
check("replace_text looks for text, not a pattern", tidied$fixed, c("Ann mArie", "bob"))

check("between counts both ends",
      collect(messy |> keep(between(n, 7, 99)))$n, c(7, 99))
check("and nothing is between the ends when they exclude everything",
      nrow(collect(messy |> keep(between(n, 8, 98)))), 0L)

check("a conversion says what it gives",
      collect(messy |> add(word = to_text(n)) |> add(len = characters(word)))$len,
      c(1, 2))
# **The same with doubles, which is what R holds a number as.** The grammar has
# one `number` kind, and this answered "7.0" and a count of 3 in R while Python
# answered "7" and 1, because the storage decided.
local({
  as_text <- collect(data.frame(n = c(7, 99)) |> add(word = to_text(n)) |>
                       add(len = characters(word)))
  check("and a whole number is written whole when R holds it as a double",
        paste(as_text$word, as_text$len), c("7 1", "99 2"))
})

check_error("a text function refuses a number and names the conversion",
            collect(messy |> add(x = trim(n))), "`to_text(n)`")
check_error("between needs all three to be the same kind of thing",
            collect(messy |> keep(between(n, 1, "ten"))), "same kind of thing")

cat("\nthe conditional\n")

pupils <- data.frame(name = c("ann", "bob", "cat"), score = c(95, 75, 50),
                     stringsAsFactors = FALSE)

banded <- collect(pupils |> add(band = when(score >= 90, "A", score >= 70, "B", otherwise = "C")))
check("the first question that is true wins", banded$band, c("A", "B", "C"))

# Order is the meaning, and this is the thing people get wrong about a
# conditional, so it is asserted rather than left implied.
check("so the same questions the other way round answer differently",
      collect(pupils |> add(band = when(score >= 70, "B", score >= 90, "A", otherwise = "C")))$band,
      c("B", "B", "C"))

check_error("a when without its otherwise is refused, and shown the line that leaves the rest empty",
            collect(pupils |> add(top = when(score >= 90, "yes"))), "`when(score >= 90, \"yes\", otherwise = NA)`")
check_error("and where only the word is not there, the line with it",
            collect(pupils |> add(top = when(score >= 90, "yes", "no"))), "`when(score >= 90, \"yes\", otherwise = \"no\")`")
check("a row matching nothing is missing where otherwise says so",
      collect(pupils |> add(top = when(score >= 90, "yes", otherwise = NA)))$top,
      c("yes", NA, NA))

check_error("every answer has to be the same kind of thing",
            collect(pupils |> add(band = when(score >= 90, "A", otherwise = 0))),
            "same kind of thing")
check_error("a question with no answer beside it is refused",
            collect(pupils |> add(band = when(score >= 90, "A", score >= 70))),
            "needs the answer that goes with it")
check_error("and a named argument that is not otherwise",
            pupils |> add(band = when(score >= 90, "A", else_ = "C")),
            "does not take")

cat("\nreshaping, in both directions\n")

# A survey in the shape people actually receive one: a row per person, a column
# per question.
answers <- data.frame(
  student = c("ann", "bob"),
  q1 = c(1, 4), q2 = c(2, 5), q3 = c(3, 6),
  stringsAsFactors = FALSE
)

tall <- collect(answers |> lengthen(q1, q2, q3))
check("the two new columns take the grammar's own words",
      names(tall), c("student", "name", "value"))
check("every column becomes a row",       nrow(tall), 6L)
check("each row's answers stay together", tall$name[1:3], c("q1", "q2", "q3"))
check("and carry their values",           tall$value[1:3], c(1, 2, 3))

check("the two verbs are inverses, spelled with nothing at all",
      collect(answers |> lengthen(q1, q2, q3) |> widen()),
      answers[order(answers$student), ])

check("all_but chooses the same columns as listing them",
      collect(answers |> lengthen(all_but(student))), tall)
check("and so does a question about the name",
      collect(answers |> lengthen(where(starts_with(name, "q")))), tall)

# Names that hold two things, which is where `pivot_longer` stops being easy.
terms <- data.frame(id = 1, q1_2020 = 10, q1_2021 = 11, stringsAsFactors = FALSE)
split <- collect(terms |> lengthen(all_but(id), name = "{question}_{year}", value = answer))
check("a pattern splits one name into two columns",
      names(split), c("id", "question", "year", "answer"))
check("and the pieces are the pieces",  split$year, c("2020", "2021"))

wide <- collect(
  answers |>
    lengthen(q1, q2, q3) |>
    widen(name = name, value = value, by = student, giving = c(q1, q2, q3)) |>
    add(gain = q3 - q1)
)
check("a widen that says what it makes can be carried on from",
      names(wide), c("student", "q1", "q2", "q3", "gain"))
check("and the arithmetic after it is real", wide$gain, c(2, 2))

check_error("stacking two kinds of column is refused",
            collect(answers |> lengthen(student, q1)),
            "two kinds of thing in one column")
check_error("a step after a widen that declares nothing is refused",
            collect(answers |> lengthen(q1, q2, q3) |> widen() |> take(1)),
            "giving = c(q1, q2, q3)")
check_error("lengthen needs the columns that become rows",
            answers |> lengthen(),
            "lengthen(q1, q2, q3)")

# A missing name names no column, so widening would lose the row without a
# word; the engine refuses it as it refuses a name `giving` does not list.
unnamed <- data.frame(student = c("ann", "ann", "bob"), question = c("q1", NA, "q1"),
                      mark = c(1, 2, 3), stringsAsFactors = FALSE)
check_error("a row with no name to widen under is refused, not dropped",
            collect(unnamed |> widen(name = question, value = mark, by = student,
                                     giving = c(q1))),
            "a row has no `question`")
check("and filling the hole first names the row",
      collect(unnamed |> fill_missing(question = "none") |>
                widen(name = question, value = mark, by = student,
                      giving = c(q1, none)))$none,
      c(2, NA))

# A cell keeps every argument its aggregate was given. `join_rows` lost its
# separator here, and the query that was left was one R's DuckDB refused.
sold <- data.frame(g = c(1, 1, 1), region = c("West", "West", "East"),
                   product = c("Widget", "Widget", "Widget"), stringsAsFactors = FALSE)
check("a widen's join_rows keeps the reader's separator",
      collect(sold |> widen(name = product, value = join_rows(region, " & "), by = g))$Widget,
      "East & West & West")
check("and its row_count() counts each cell's rows",
      as.numeric(collect(sold |> widen(name = region, value = row_count(), by = g,
                                       giving = c(West, East)))$West),
      2)

# Round 12: pandas' grouped summarize of a computed value had aggregated the
# group column and answered its name, and `by region` was shown `by [product]`.
check("pandas works a computed group answer out over each group's rows",
      any(grepl("apply(lambda d: pd.Series", capture.output(
        show_as(sold |> summarize(n = total(g) / row_count(), by = region), "pandas")), fixed = TRUE)),
      TRUE)
check_error("a bare word after by is shown in brackets, the reader's own",
            run("sold then summarize [n] as row_count() by region", sold = sold),
            "`by [region]`")
check("a written value in upper() is text, as in Python",
      collect(sold |> add(label = upper("x")))$label[1], "X")

# A function round a group's answer answers, as arithmetic round one does: it
# was told it "is already asking about a whole group". A column read from one
# row beside an aggregate is the checker's to refuse, where DuckDB refused it.
priced <- data.frame(region = c("West", "West", "East"), cost = c(40, 51, 100),
                     stringsAsFactors = FALSE)
check("a function round a group's answer answers",
      as.numeric(collect(priced |> summarize(x = round_below(average(cost)), by = region) |>
                           sort(region))$x),
      c(100, 45))
check("and in an add, every row its group's",
      as.numeric(collect(priced |> add(x = round_below(average(cost)), by = region) |>
                           sort(region, cost))$x),
      c(100, 45, 45))
check_error("a column read from one row beside a group's answer is told to be wrapped",
            run("priced then summarize [x] as total([cost]) + [cost] by [region]", priced = priced),
            "`total([cost])`, `average([cost])` or `largest([cost])`")

# A table DuckDB cannot take leaves nothing behind it, and is named in god's
# words: the tables before it stayed registered, and every later run naming
# them was refused "already exists" until R restarted (round 13).
odd <- data.frame(region = c("West", "East"), z = complex(real = 1:2, imaginary = 0))
check_error("a table DuckDB cannot take is named, in god's words",
            run("priced then join odd by [region]", priced = priced, odd = odd),
            "DuckDB could not take the table `odd`: its column `z` holds complex numbers")
check("and the next run naming the tables before it answers",
      nrow(run("priced then take 1", priced = priced)), 1L)
check("a table passed and never read is not handed to DuckDB",
      nrow(suppressWarnings(run("priced then take 1", priced = priced, odd = odd))), 1L)
# **A table put together by hand can say what is not so** (2026-12-26), and memory is read by what
# it says. A total over a short column was a number from beyond its end, and a factor with a
# number past its levels stopped R.
for (n in c(5L, 60000L)) {
  short <- structure(list(id = seq_len(n), price = rep(1, n - 2L), zone = rep("a", n)), row.names = .set_row_names(n), class = "data.frame")
  check_error(paste("a column shorter than its table is refused, in", n, "rows"),
              run("short then summarize [all] as total([price])", short = short),
              sprintf("the table `short` cannot be read: it has %d rows, and its column `price` has %d values", n, n - 2L))
  beyond <- data.frame(id = seq_len(n), kind = factor(rep_len(c("a", "b", "c"), n)))
  attr(beyond$kind, "levels") <- c("a", "b")
  for (sentence in c("beyond then sort [kind], [id] then take 2", "beyond then summarize [n] as row_count() by [kind]", "beyond then keep where [kind] contains \"c\"")) {
    check_error(paste("a factor with a number past its levels too:", sentence), run(sentence, beyond = beyond),
                "the table `beyond` cannot be read: its column `kind` is a factor, and one of its numbers has no level")
  }
  check("and a sentence that does not read it answers", nrow(run("beyond then keep where [id] > 2 then pick [id]", beyond = beyond)), n - 2L)
}
# A matrix, a list of mixed kinds and bit64's whole numbers (2026-12-09):
# the first two were told in DuckDB's words, naming no column, and the third
# was read as the doubles its bits spell, so `1` was 4.9e-324.
matrixed <- priced; matrixed$m <- matrix(1:6, 3)
check("a matrix column the pipeline never reads is no matter",
      nrow(collect(matrixed |> pick(region))), 3L)
check_error("and one it reads is named",
            collect(matrixed |> keep(m > 1)),
            "DuckDB could not read the table `matrixed`: its column `m` is a matrix, and a column of a table holds one value on each row")
check_error("as is one it carries to the answer",
            run("matrixed then take 1", matrixed = matrixed),
            "its column `m` is a matrix")
nested <- priced; nested$inner <- data.frame(a = 1:3)
check("a data frame inside a table is not taken for a matrix",
      nrow(collect(nested |> pick(region))), 3L)
listed <- priced; listed$l <- I(list(1, "a", 2)); listed$same <- I(list(1, 2, 3))
check_error("a list column of mixed kinds is named, and only it",
            collect(listed |> keep(l > 1)),
            "DuckDB could not take the table `listed`: its column `l` holds a list on each row")
check("and one the pipeline never reads is no matter",
      list(nrow(collect(listed |> pick(region))), nrow(run("priced then join odd by [region] then pick [region]", priced = priced, odd = odd))), list(3L, 3L))
check("and the next run answers",
      nrow(run("priced then take 1", priced = priced)), 1L)
if (requireNamespace("bit64", quietly = TRUE)) {
  wide <- priced; wide$id <- bit64::as.integer64(c(1, 2, NA))
  check("bit64's whole numbers are read as the numbers they are",
        as.numeric(collect(wide |> keep(id == 1))$id), 1)
  check("and summed as them", collect(wide |> summarize(s = total(id)))$s, 3)
  check("and come back as doubles where a double holds them",
        class(collect(wide |> pick(id))$id), "numeric")
  # Past 2^53 a double would round them, and an identifier rounded is another.
  wide$id <- bit64::as.integer64(c("1234567890123456789", "1234567890123456790", "3"))
  check("one past 2^53 is read and comes back exactly, as the integer64 it came in as",
        as.character(collect(wide |> keep(id > 5) |> sort(id) |> pick(id))$id),
        c("1234567890123456789", "1234567890123456790"))
  check("and a pipeline that never reads it answers",
        nrow(collect(wide |> summarize(n = row_count(), by = region))) > 0, TRUE)
}
# The one warning god keeps from its reader, DuckDB 2.0's R client miscounting
# the rows of a `widen` with no `giving`: that call's, in R's own words.
miscounted <- function(call) god:::god_rows_miscounted(
  simpleWarning(gettext("NAs introduced by coercion", domain = "R"), call = call))
check("DuckDB 2.0's miscounted rows are the one warning muffled",
      c(miscounted(quote(duckdb_post_execute(res, out))), miscounted(quote(as.numeric(x)))),
      c(TRUE, FALSE))
# A conversion with nothing to convert, and a hole with no kind, are refused
# before any row is read (both ruled 2026-11-10).
check_error("a number holds no date",
            collect(priced |> add(d = to_date(cost))), "which holds no date")
check_error("a missing value alone is told to say its kind",
            collect(priced |> add(a = NA)), "`to_number(NA)`")
check("and said, it answers",
      is.na(collect(priced |> add(a = to_number(NA)))$a), rep(TRUE, 3))
check_error("a list in parentheses after by is the reader's names",
            run("priced then summarize [n] as row_count() by (region, cost)", priced = priced),
            "`by [region, cost]`")

# What the binding is handed is named, in its own words, and never printed
# whole (round 14): a verb handed a column said `subscript out of bounds`, a
# table for `god_sql`'s columns printed the engine's usage, and `do.call`
# deparsed a table into the message.
check_error("a verb handed a column says it works on a table",
            priced$region |> keep(region == "West"), "`keep` works on a table")
check_error("god_sql's columns are one text",
            god_sql("priced then take 1", priced), "`god_sql` takes the columns as one text")
check_error("use_engine takes a connection",
            use_engine(priced), "`use_engine` takes a DBI connection")
check_error("join's unmatched is one text",
            priced |> join(priced, by = region, unmatched = priced), "`join(unmatched = )` takes")
check_error("a function handed a missing value is told to write the hole with its kind",
            collect(priced |> add(y = year(NA))), "Write the hole with its kind: `year(to_date(NA))`")
check_error("an operator handed a missing value is told the hole with its kind",
            collect(priced |> add(y = cost + NA)), "Write the hole with its kind: `cost + to_number(NA)`")
check_error("a hole in a set is told to ask about holes apart",
            collect(priced |> keep(is_in(cost, 40, NA))), "To ask about holes too: `is_in(cost, 40) | is_missing(cost)`")
check_error("a verb handed values through do.call names them, not writes them",
            do.call(keep, list(priced$region, quote(region == "West"))),
            "`keep` works on a table, and a vector of 3 values is not one")
check_error("sort handed values through do.call names them",
            do.call(sort, list(priced$region)), "and a vector of 3 values is not a table")
check_error("take's ties is TRUE or FALSE",
            priced |> take(1, ties = priced), "`take(ties = )` takes TRUE or FALSE, and this is a whole table")
check_error("take_last's ties is TRUE or FALSE",
            priced |> sort(cost) |> take_last(1, ties = 3), "`take_last(ties = )` takes TRUE or FALSE, and this is `3`")
check_error("take's count names what it was handed",
            priced |> take(priced), "`take` needs a whole number of rows: take(10), and this is a whole table")
check_error("sort's missing names what it was handed",
            priced |> sort(cost, missing = priced), "saying where the rows with no value go, and this is a whole table")
check_error("collect names what it was handed",
            collect(priced), "`collect` runs a god pipeline, and this is a whole table")
check("a table that a call gives is a table to join",
      names(collect(priced |> join(unique(priced["region"]), by = region))), names(priced))
check("and to match, one with an empty argument in the call among them",
      nrow(collect(priced |> keep(matching(priced[1:2, ], by = region)))), 2L)
check_error("and a call that gives none is named",
            priced |> join(nrow(priced), by = region), "`join` needs another table, and `nrow(priced)` is not one")
check_error("a by holding an empty place is told so, in god's words",
            priced |> join(priced, by = c(region, )), "`by` holds an empty place, a comma with nothing beside it")
check_error("a condition holding an empty argument reaches god's words",
            collect(priced |> keep(cost > mean(priced[priced$region == "West", ]$cost))),
            "so let R answer `mean(priced[priced$region == \"West\", ]$cost)` first and use the name")
check_error("god_table's text names what it was handed",
            god_table("sales", text = priced), "names the columns to keep as text, one name or several, as in `text = \"id\"`, and this is a whole table")
local({
  # A `GOD_CLI` that will not run is told in god's words through every door,
  # god_table's among them, and not as the shell's or a CSV's (round 15).
  folder <- tempfile("godcli")
  dir.create(file.path(folder, "data"), recursive = TRUE)
  writeLines(c("a,b", "1,2"), file.path(folder, "data", "t.csv"))
  stuck <- file.path(folder, "not-an-engine.txt")
  writeLines("not a program", stuck)
  Sys.chmod(stuck, "0644")
  old <- setwd(folder)
  on.exit({ setwd(old); Sys.unsetenv("GOD_CLI"); unlink(folder, recursive = TRUE) }, add = TRUE)
  Sys.setenv(GOD_CLI = stuck)
  check_error("an engine that will not run is told so, not in the shell's words",
              suppressWarnings(run("t then take 1", t = priced)), if (.Platform$OS.type == "unix") "could not be started: Permission denied. GOD_CLI names it: unset GOD_CLI" else "could not be started")
  Sys.setenv(GOD_CLI = file.path(folder, "nothing-here"))
  message <- tryCatch(god_table("t"), error = conditionMessage)
  check("god_table under a GOD_CLI naming no file says GOD_CLI's words first",
        startsWith(message, "GOD_CLI is set to"), TRUE)
  Sys.unsetenv("GOD_CLI")
})
# An engine that will not start names its fix by where it came from
# (2026-12-09): the package's own is installed again, a source build is built.
local({
  saved <- Sys.getenv("GOD_CLI", NA)
  Sys.unsetenv("GOD_CLI")
  on.exit(if (!is.na(saved)) Sys.setenv(GOD_CLI = saved))
  check("the engine the package carries is told to install god again",
        god:::god_engine_fix(file.path(system.file(package = "god"), "bin", god:::god_exe())),
        ". It is the engine this package carries: installing god again puts a working one back")
  check("a source build is told to build again",
        god:::god_engine_fix(file.path(tempdir(), "target", "release", "god-cli")),
        ". It is a build in a source tree: build it again with `cargo build --release`")
  check("one on the PATH is the reader's own", god:::god_engine_fix("/nowhere/bin/god-cli"), "")
})
check_error("a table handed through do.call is named, not deparsed",
            do.call(keep, list(priced, condition = priced)),
            "god does not know how to read a whole table in a pipeline. A column of it is named bare, as `region`")

# Round 16: an empty place in every `by` and column list, a table built into
# a set, a whole number past the engine's, a set holding a column, the version
# check beside an engine that cannot start, and a long expression named short.
check_error("a stray comma in summarize's by is told in god's words",
            collect(priced |> summarize(t = total(cost), by = c(region, ))), "`by` holds an empty place, a comma with nothing beside it. Take that comma out")
check_error("and in pick's columns",
            collect(priced |> pick(region, )), "`pick` holds an empty place, a comma with nothing beside it")
check_error("a table a function built into a set is named",
            collect(do.call(keep, list(priced, bquote(region %in% .(priced))))), "god cannot read a whole table as a set of values")
# A set taken from another table is that table's word (2026-12-09): dplyr's
# `region %in% other$region` keeps the rows with a partner.
check_error("and is pointed at matching",
            collect(do.call(keep, list(priced, bquote(region %in% .(priced))))),
            "write keep(matching(other, by = region))")
check_error("a column of another table in a set is pointed at matching, by its key",
            collect(priced |> keep(region %in% odd$region)), "write keep(matching(odd, by = region))")
check_error("and a key the two tables name differently",
            collect(priced |> keep(is_in(region, odd$area))), "keep(matching(odd, by = region == area))")
check_error("and the rows with none",
            collect(priced |> keep(!is_in(region, odd[["region"]]))), "rows that have no partner in another table, write keep(!matching(odd, by = region))")
# Only a name holding a table is sent there (found by a review): a list's
# values, or an environment's, are a set, and asking never stops the refusal.
settings <- list(regions = c("West", "East"))
check("a set taken from a list is its values",
      grepl("in {\"West\", \"East\"}", format(priced |> keep(is_in(region, settings$regions))), fixed = TRUE), TRUE)
wanted <- "area"
check_error("a column named by a variable is not named by the variable",
            collect(priced |> keep(is_in(region, odd[[wanted]]))), "write keep(matching(odd, by = region))")
asked <- function(x) priced |> keep(is_in(region, x))
check_error("a missing argument in a set is god's refusal, not R's",
            collect(asked()), "god cannot read `x` as a set of values")
check_error("and so is one whose code fails",
            collect(asked(stop("not this"))), "god cannot read `x` as a set of values")
check("a whole number past 2^63 is written as a decimal, as Python writes it",
      god:::god_number(1e19), "10000000000000000000.0")
check("and the sentence answers", nrow(collect(priced |> keep(cost > 1e19))), 0L)
check("a whole number below it stays whole", god:::god_number(100), "100")
check_error("a set holding a column is refused, each row asked apart",
            collect(priced |> keep(is_in(cost, region, 100))), "a set holds values written out, and `region` is read from the table")
check_error("a long expression where a table goes is named in sixty characters",
            keep(priced$region[priced$cost > 1 & priced$cost < 200 & priced$region != "Gizmo" & !is.na(priced$cost)], region == "West"),
            "`priced$region[priced$cost > 1 & priced$cost < 200 & price...` is not one")
local({
  # The version check says nothing of an engine that cannot be started: the
  # refusal beside it does, with the fix (round 16).
  stuck <- tempfile("not-an-engine")
  writeLines("not a program", stuck)
  Sys.chmod(stuck, "0644")
  on.exit({ Sys.unsetenv("GOD_CLI"); unlink(stuck) }, add = TRUE)
  Sys.setenv(GOD_CLI = stuck)
  warned <- character()
  withCallingHandlers(
    tryCatch(run("t then take 1", t = priced), error = function(e) NULL),
    warning = function(w) { warned <<- c(warned, conditionMessage(w)); invokeRestart("muffleWarning") }
  )
  check("an engine that cannot be started is not called too old to say its version",
        any(grepl("too old to say its version", warned, fixed = TRUE)), FALSE)
  Sys.unsetenv("GOD_CLI")
})

# The everyday arithmetic shelf, dates in whole days, and text by position
# (2026-11-14): R's own spellings where it has them, `abs`, `sqrt`, `^` and
# `log(x, base = )`, and halves away from zero where R's `round` takes them to
# the even.
words <- data.frame(n = c(2.5, -2.5, 1234, 16, -4), t = c("Order 1,204", "$9.50", "AB-12", "none", "v1.2.3"),
                    a = rep("2026-01-01", 5), b = c("2026-01-31", "2026-01-01", "2025-12-25", "2026-03-01", "2026-01-02"),
                    stringsAsFactors = FALSE)
shelf <- collect(words |> add(r = round_to(n, 0), h = round_to(n, -2), ab = abs(n), sq = sqrt(n), p = n^2,
                              l = log(n, base = 10), db = days_between(to_date(a), to_date(b)),
                              f = first_characters(t, 2), la = last_characters(t, 2), m = characters_from(t, 2, 3),
                              dg = digits_of(t)))
check("round_to takes a half away from zero", shelf$r, c(3, -3, 1234, 16, -4))
check("and to hundreds with a negative count", shelf$h, c(0, 0, 1200, 0, 0))
check("abs() is absolute", shelf$ab, c(2.5, 2.5, 1234, 16, 4))
check("a square root of a negative is missing", is.na(shelf$sq), c(FALSE, TRUE, FALSE, FALSE, TRUE))
check("^ is power", shelf$p, c(6.25, 6.25, 1522756, 256, 16))
check("log takes R's own base", shelf$l[4], log10(16))
check("days_between counts end minus start", as.numeric(shelf$db), c(30, 0, -7, 59, 1))
check("first, last and from-a-position characters", c(shelf$f[1], shelf$la[1], shelf$m[1]), c("Or", "04", "rde"))
check("digits_of reads the first number, commas out, no sign", shelf$dg, c(1204, 9.5, 12, NA, 1.2))
check_error("R's round is told round_to, with the reader's own places", collect(words |> add(r = round(n, 1))),
            "there is no function called `round`; the grammar's word for it is `round_to`: `round_to(n, 1)`")
check_error("round_to's places are written out", collect(words |> add(r = round_to(n, n))),
            "the second thing `round_to` takes is how many places to keep after the point")
# R's `%%` and `%/%` (2026-12-04), which were refused as a `%` the grammar did
# not have: god's `remainder` and a division rounded below, with R's own signs.
mods <- data.frame(n = c(7, -7, 6, -6))
moded <- collect(mods |> add(r = n %% 3, w = n %/% 2, z = 10 %% n, v = 10 %/% n))
check("%% is remainder, with the divisor's sign as R's", moded$r, mods$n %% 3)
check("%/% is the whole number below, as R's", moded$w, mods$n %/% 2)
check("and a number before a column", c(moded$z, moded$v), c(10 %% mods$n, 10 %/% mods$n))
check("%% and %/% are written as the grammar's words", god:::god_expr(quote(n %/% 2 + n %% 3)),
      "(round_below([n] / 2) + remainder([n], 3))")

# A division by 0 is missing, however R spells it, where R's own is `Inf`.
nought <- collect(data.frame(n = c(6, 0), z = c(0, 0)) |>
                    add(d = n / z, r = n %% z, w = n %/% z, p = z^-1, s = n / total(z), h = n / 2))
check("a division by 0 is missing in every spelling",
      vapply(nought[c("d", "r", "w", "p", "s")], function(v) all(is.na(v) & !is.nan(v)), logical(1)),
      c(d = TRUE, r = TRUE, w = TRUE, p = TRUE, s = TRUE))
check("and a division of 0 is 0", nought$h, c(3, 0))
check_error("as.POSIXct is told to_datetime", collect(words |> add(d = as.POSIXct(a))),
            "`to_datetime(a)`. Where only the day is wanted, `to_date`")
# A column given to `fill_missing` without its value (2026-12-05) was told the
# words for `add`, with an example that makes a column.
check_error("fill_missing without a value is told its own shape, with the reader's column",
            collect(words |> fill_missing(n)),
            "`fill_missing` takes each column with the value to put in its holes: `fill_missing(n = 0)`")
check_error("and add keeps its own", collect(words |> add(n)), "`add` has to say what `n` is")
# A refusal asking for a sort names a column the table has (2026-12-05).
check_error("a sort is asked for by the table's own time column",
            collect(data.frame(year = c(2001, 2002), life = c(1, 2)) |> add(c = life - previous(life))),
            "Sort before it: `|> sort(year) |> add(c = life - previous(life))`")
# What the eighteenth test round found: R's own spellings reach the grammar's
# word, a named argument and a dotted name included, and a date's `-` is told
# the word for it.
check_error("a named argument of another library's function reaches the word", collect(words |> summarize(m = mean(n, na.rm = TRUE))),
            "there is no function called `mean`; the grammar's word for it is `average`: `average(n)`")
check_error("and R's own names are passed on, not refused", collect(words |> add(r = round(n, digits = 1))),
            "the grammar's word for it is `round_to`: `round_to(n, 1)`")
check_error("a dotted name is told its word", collect(words |> add(d = as.Date(a))),
            "there is no function called `as.Date`; the grammar's word for it is `to_date`: `to_date(a)`")
check_error("mod is told remainder, with the reader's own two", collect(words |> add(m = mod(n, 7))),
            "there is no function called `mod`; the grammar's word for it is `remainder`: `remainder(n, 7)`")
check_error("and the value that comes most often is told its three steps", collect(words |> summarize(m = mode(a))),
            "`|> summarize(rows = row_count(), by = a) |> sort(rows, desc = TRUE) |> take(1)`")
check_error("a call keeps the rest of what it was given", collect(words |> add(k = gsub("a", "b", a))),
            "`replace_text(a, \"a\", \"b\")`")
check_error("ifelse is told when, with the reader's own three", collect(words |> add(k = ifelse(n > 2, "big", "small"))),
            "`when(n > 2, \"big\", otherwise = \"small\")`")
check_error("the grammar's own positional function still refuses a name", collect(words |> add(j = join_text(t, sep = "-"))),
            "`join_text` takes its arguments by position, and was given `sep` by name")
check_error("a date take a date is told days_between", collect(words |> add(da = to_date(a), db = to_date(b)) |> add(g = db - da)),
            "For the days between them: `days_between(da, db)`")
check_error("a start counted from 0 is shown the reader's own call from 1", collect(words |> add(c = characters_from(t, 0, 3))),
            "`characters_from(t, 1, 3)`")
# Round 20's question 17: R counts seconds beside a date and a time, and
# `days_after` counts days, so the message says both and that the time of day
# is dropped.
stamped <- data.frame(at = as.POSIXct(c("2026-01-01 10:00:00", "2026-01-02 23:30:00"), tz = "UTC"))
check_error("a number beside a date and a time says it is days, not R's seconds", collect(stamped |> add(x = at + 3600)),
            "The date so many days on, with the time of day dropped: `days_after(to_date(at), 3600)`. `days_after` counts days, where R counts seconds beside a date and a time")
# What the nineteenth test round found: dplyr's case_when, with its formulas,
# reaches the when shape; a name inside another is told in the grammar's words
# at once; and a date less a sum keeps the sum's parentheses.
check_error("case_when's formulas are told when, with the reader's pairs",
            collect(words |> add(k = case_when(n > 9 ~ "big", n > 2 ~ "mid", TRUE ~ "small"))),
            "`when(n > 9, \"big\", n > 2, \"mid\", otherwise = \"small\")`")
check_error("and its .default is the otherwise", collect(words |> add(k = case_when(n > 9 ~ "big", .default = "small"))),
            "`when(n > 9, \"big\", otherwise = \"small\")`")
check_error("round of mean is told round_to of average, at once",
            collect(words |> summarize(m = round(mean(n, na.rm = TRUE), 2))),
            "`round_to(average(n), 2)`")
check_error("a date less a sum keeps the sum's parentheses",
            collect(words |> add(da = to_date(a)) |> add(e = da - (n + n))),
            "`days_after(da, -(n + n))`")
# Round 20: a date less two columns is told one days_after, and R's own
# deviation says nothing of numpy's.
check_error("a date less two columns is told one days_after",
            collect(words |> add(da = to_date(a)) |> add(e = da - n - n)),
            "`days_after(da, -n - n)`")
check("R's sd inside round is told without numpy's note", {
  m <- tryCatch(collect(words |> summarize(s = round(sd(n), 1))), error = conditionMessage)
  grepl("round_to(standard_deviation(n), 1)", m, fixed = TRUE) && !grepl("numpy", m, fixed = TRUE)
}, TRUE)

cat("\nthe rows at the far end\n")

ends <- data.frame(
  region  = c("West", "East", "West", "East"),
  revenue = c(100, 120, 150, 90),
  stringsAsFactors = FALSE
)
last_two <- collect(ends |> sort(revenue) |> take_last(2))
check("take_last gives the far end, in the order the sort asked for",
      last_two$revenue, c(120, 150))
check("and take still gives the near end", collect(ends |> sort(revenue) |> take(2))$revenue,
      c(90, 100))
check("by takes the last of each group",
      collect(ends |> sort(revenue) |> take_last(1, by = region) |> sort(region))$revenue,
      c(120, 150))
check_error("take_last needs a sort even ungrouped",
            collect(ends |> take_last(2)),
            "nothing has said which end that is")
check_error("and it names take as the verb that does not",
            collect(ends |> take_last(2)),
            "`take` needs no sort")
check_error("take_last wants a whole number",
            ends |> take_last("two"),
            "whole number of rows")

cat("\nthe combinations that are not there\n")

# One region sells one product and the other sells two, so exactly one pair of
# the four is absent, and it can be named rather than counted.
shop <- data.frame(
  region  = c("West", "West", "East"),
  product = c("Widget", "Gadget", "Widget"),
  revenue = c(100, 200, 300),
  stringsAsFactors = FALSE
)

filled <- collect(shop |> add_combinations(region, product))
check("the pair that was absent arrives", nrow(filled), 4L)
check("and the rows that were there are untouched, in order",
      filled$revenue[1:3], c(100, 200, 300))
check("the new row is East and Gadget",
      c(filled$region[4], filled$product[4]), c("East", "Gadget"))
check("and it holds nothing anywhere else", is.na(filled$revenue[4]), TRUE)

check("what a new row holds is a second step",
      collect(shop |> add_combinations(region, product) |> fill_missing(revenue = 0))$revenue,
      c(100, 200, 300, 0))

# `by` holds a column fixed and crosses inside it. ann sat two questions and
# bob one, both at the same school, so bob gains q2 and nobody crosses schools.
sittings <- data.frame(
  school   = c("east", "east", "east", "west"),
  student  = c("ann", "ann", "bob", "cal"),
  question = c("q1", "q2", "q1", "q3"),
  stringsAsFactors = FALSE
)
inside <- collect(sittings |> add_combinations(student, question, by = school))
check("by crosses inside each group only", nrow(inside), 5L)
check("and the new row keeps its group rather than going missing",
      c(inside$school[5], inside$student[5], inside$question[5]),
      c("east", "bob", "q2"))

check_error("one column has no combinations to make",
            collect(shop |> add_combinations(region)),
            "two columns or more")
check_error("and a column cannot be crossed and held fixed at once",
            collect(shop |> add_combinations(region, product, by = region)),
            "crossed and held fixed")
check_error("add_combinations needs the columns whose combinations to make",
            shop |> add_combinations(),
            "add_combinations(region, product)")

# The verb was named twice: "`sort` names a column in sort". `where` is already
# the verb, so saying it once is the whole fix.
check_error("a column position names the verb once, not twice",
            collect(sales |> sort(3.14)),
            "`sort` names a column, and `3.14` is not a column name")

cat("\nthe grammar still owns every refusal\n")

check_error("an unknown column is caught by the grammar, not the verbs",
            collect(sales |> keep(reveune > 1)),
            "Did you mean `revenue`?")
check_error("a summarize that does not aggregate is refused",
            collect(sales |> summarize(x = revenue)),
            "summarize")

cat("\nthe line a refusal gives, pasted and run\n")

# **A line that runs and answers another question is worse than no line** (2026-12-26). Each call
# here is one that base R or dplyr answers. It is refused, the refusal's own line is put where the
# reader's words were, and the rows are held to the rows that base R gives for what was asked.
local({
  orders <- data.frame(id = 1:6, customer = c("Ana", "Ben", "Ana", "Ana", "Ben", "Cem"),
                       day = as.Date("2026-01-30") + c(0, 3, 9, 20, 40, 41), price = c(10, 40, NA, 50, 30, 60),
                       list = c(12, 45, 22, 55, NA, 70), code = c("ab-12", "cd-34", "ab-56", "ef-78", "cd-90", "gh-11"))
  vip <- data.frame(customer = c("Ana", "Zoe"), level = c(2, 9))
  letter <- c(Ana = "A", Ben = "B", Cem = "C")
  named <- c("Ana", "Cem")
  here <- environment()
  rows <- function(answer) {
    answer <- as.data.frame(answer)
    answer <- answer[base::order(answer[[1L]]), , drop = FALSE]
    paste(names(answer), vapply(answer, function(v) paste(if (is.numeric(v)) signif(v, 9) else as.character(v), collapse = " "), ""), collapse = "; ")
  }
  # The code in a refusal's backquotes, or after its last colon, that starts as `starts` does.
  line <- function(message, starts) {
    message <- sub("\n.*", "", trimws(message))
    given <- c(gsub("^`|`$", "", regmatches(message, gregexpr("`[^`]*`", message))[[1L]]), sub(".*(: |write )", "", message))
    given[startsWith(given, starts)][1L]
  }
  pasted <- function(asked, starts, whole, right) {
    said <- tryCatch({ collect(eval(parse(text = asked), here)); "it was accepted" }, error = conditionMessage)
    mended <- sub("{}", line(said, starts), whole, fixed = TRUE)
    check(paste("pasted:", asked), tryCatch(rows(collect(eval(parse(text = mended), here))), error = function(e) paste(said, conditionMessage(e))), rows(right))
  }
  average <- function(x) mean(x, na.rm = TRUE)
  of_each <- function(x, f) ave(x, orders$customer, FUN = f)
  filled <- function(x) ifelse(is.na(x), FALSE, x)
  each <- function(x) data.frame(id = orders$id, x = x)
  one <- "orders |> sort(day) |> add(x = {}) |> pick(id, x)"

  # What base R and its packages make of a column (2026-12-27).
  moved <- "orders |> sort(day) |> add(x = {}) |> pick(id, x)"
  for (case in list(
    list("c(NA, diff(price))", "price - previous(", c(NA, diff(orders$price))),
    list("c(0, diff(id))", "when(row_number()", c(0, diff(orders$id))),
    list("c(NA, head(price, -1))", "previous(", c(NA, head(orders$price, -1))),
    list("c(NA, price[-n()])", "previous(", c(NA, head(orders$price, -1))),
    list("c(price[-1], NA)", "following(", c(orders$price[-1], NA)),
    list("glue(\"{customer}-{code}\")", "join_text(", paste0(orders$customer, "-", orders$code)),
    list("weekdays(day)", "look_up(", c("Friday", "Monday", "Sunday", "Thursday", "Wednesday", "Thursday")),
    list("format(day, \"%b\")", "look_up(", c("Jan", "Feb", "Feb", "Feb", "Mar", "Mar")),
    list("format(day, \"%V\")", "round_below(", as.numeric(format(orders$day, "%V"))),
    list("isoweek(day)", "round_below(", as.numeric(format(orders$day, "%V")))
  )) pasted(sub("{}", case[[1L]], moved, fixed = TRUE), case[[2L]], moved, each(case[[3L]]))
  pasted("orders |> add(x = c(Ana = 1, Ben = 2)[customer]) |> pick(id, x)", "add(", "orders |> {} |> pick(id, x)", each(c(Ana = 1, Ben = 2)[orders$customer]))
  pasted("orders |> add(level = vip$level[match(customer, vip$customer)]) |> pick(id, level)", "join(", "orders |> {} |> pick(id, level)",
         data.frame(id = orders$id, level = vip$level[match(orders$customer, vip$customer)]))
  for (ends in c("interval(\"2026-02-01\", \"2026-02-20\")", "interval(ymd(\"2026-02-01\"), ymd(\"2026-02-20\"))", "(as.Date(\"2026-02-01\") %--% as.Date(\"2026-02-20\"))"))
    pasted(sprintf("orders |> keep(day %%within%% %s) |> pick(id)", ends), "keep(", "orders |> {} |> pick(id)",
           data.frame(id = orders$id[orders$day >= as.Date("2026-02-01") & orders$day <= as.Date("2026-02-20")]))
  check_error("a function that the grammar has no word for is R's, on the table first", collect(orders |> add(z = signif(price, 2))),
              "let R make the column on the table first: `orders$z <- signif(orders$price, 2)`")
  # god makes what stands inside, and R the rest. The line had god's word on the table's own column, `round_to(orders$price, 1)`.
  for (case in list(
    list("orders |> summarize(g = exp(average(log(price))))", data.frame(g = exp(average(log(orders$price))))),
    list("orders |> summarize(g = 100 * (exp(mean(log(id), na.rm = TRUE)) - 1), n = n(), by = customer)",
         data.frame(customer = c("Ana", "Ben", "Cem"), g = 100 * (exp(tapply(log(orders$id), orders$customer, mean)) - 1), n = c(3, 2, 1))),
    list("orders |> keep(id > 2) |> pick(id) |> add(g = exp(round_to(id / 4, 0)))", data.frame(id = 3:6, g = exp(floor(3:6 / 4 + 0.5))))
  )) {
    said <- tryCatch({ collect(eval(parse(text = case[[1L]]), here)); "it was accepted" }, error = conditionMessage)
    lines <- gsub("^`|`$", "", regmatches(said, gregexpr("`made[^`]*`", said))[[1L]])
    check(paste("both lines run:", case[[1L]]), tryCatch({ for (code in lines) eval(parse(text = code), here); rows(here$made) },
                                                       error = function(e) paste(said, conditionMessage(e))), rows(case[[2L]]))
  }
  # A question about many rows.
  # One part of a sum, put where the call stood.
  pasted("orders |> summarize(x = IQR(price, na.rm = TRUE) / 2)", "(percentile(", "orders |> summarize(x = {} / 2)",
         data.frame(x = IQR(orders$price, na.rm = TRUE) / 2))
  pasted("orders |> summarize(x = IQR(price, na.rm = TRUE)^2)", "(percentile(", "orders |> summarize(x = {}^2)",
         data.frame(x = IQR(orders$price, na.rm = TRUE)^2))
  pasted("orders |> summarize(x = IQR(price, na.rm = TRUE) %% 7)", "(percentile(", "orders |> summarize(x = {} %% 7)",
         data.frame(x = IQR(orders$price, na.rm = TRUE) %% 7))
  pasted("orders |> summarize(x = diff(range(price, na.rm = TRUE)) / 2)", "(largest(", "orders |> summarize(x = {} / 2)",
         data.frame(x = diff(range(orders$price, na.rm = TRUE)) / 2))
  pasted("orders |> add(x = yday(day) * 2) |> pick(id, x)", "(days_between(", "orders |> add(x = {} * 2) |> pick(id, x)",
         data.frame(id = orders$id, x = (as.POSIXlt(orders$day)$yday + 1) * 2))
  pasted("orders |> keep(complete.cases(price, list)) |> pick(id)", "!is_missing(", "orders |> keep({}) |> pick(id)",
         data.frame(id = orders$id[complete.cases(orders$price, orders$list)]))
  pasted("orders |> keep(is.element(customer, c(\"Ana\", \"Cem\"))) |> pick(id)", "is_in(", "orders |> keep({}) |> pick(id)",
         data.frame(id = orders$id[is.element(orders$customer, c("Ana", "Cem"))]))
  for (asked in c("orders |> keep(complete.cases(.))", "orders |> keep(complete.cases(orders))"))
    pasted(asked, "|> drop_missing()", "orders {}", orders[complete.cases(orders), ])
  pasted("orders |> keep(price > mean(price, na.rm = TRUE)) |> pick(id)", "|> add", "orders {} |> pick(id)",
         orders[filled(orders$price > average(orders$price)), "id", drop = FALSE])
  pasted("orders |> keep(price > mean(price, na.rm = TRUE), .by = customer) |> pick(id)", "|> add", "orders {} |> pick(id)",
         orders[filled(orders$price > of_each(orders$price, average)), "id", drop = FALSE])
  pasted("orders |> keep(price == largest(price), by = customer) |> pick(id)", "|> add", "orders {} |> pick(id)",
         orders[filled(orders$price == of_each(orders$price, function(x) max(x, na.rm = TRUE))), "id", drop = FALSE])
  pasted("orders |> keep(day > max(day) - 21) |> pick(id)", "|> add", "orders {} |> pick(id)",
         orders[orders$day > max(orders$day) - 21, "id", drop = FALSE])
  # A rule over many columns.
  pasted("orders |> keep(if_any(c(price, list), ~ .x > 50)) |> pick(id)", "where_any(", "orders |> keep({}) |> pick(id)",
         orders[filled(orders$price > 50) | filled(orders$list > 50), "id", drop = FALSE])
  pasted("orders |> keep(if_all(c(price, list), is.na)) |> pick(id)", "where_every(", "orders |> keep({}) |> pick(id)",
         orders[is.na(orders$price) & is.na(orders$list), "id", drop = FALSE])
  pasted("orders |> summarize(across(c(price, list), mean, na.rm = TRUE), by = customer)", "summarize(", "orders |> {}",
         data.frame(customer = c("Ana", "Ben", "Cem"), price = c(30, 35, 60), list = c(89 / 3, 45, 70)))
  pasted("orders |> add(across(c(price, list), ~ round(.x / 7, 1))) |> pick(id, price, list)", "add(", "orders |> {} |> pick(id, price, list)",
         data.frame(id = orders$id, price = round(orders$price / 7, 1), list = round(orders$list / 7, 1)))
  # A list of columns as dplyr and tidyr write one goes into the line whole (2026-12-27).
  for (case in list(
    list("pick(-day, -list)", c("id", "customer", "price", "code")), list("pick(!day, !list)", c("id", "customer", "price", "code")),
    list("pick(-c(day, list))", c("id", "customer", "price", "code")), list("pick(all_but(c(day, list)))", c("id", "customer", "price", "code")),
    list("pick(-day, -c(list, code))", c("id", "customer", "price")), list("pick(id, c(price, list))", c("id", "price", "list")),
    list("pick(c(id, price), list)", c("id", "price", "list")), list("pick(id, starts_with(\"c\"))", c("id", "customer", "code")),
    list("pick(id, starts_with(\"c\"), -code)", c("id", "customer")), list("pick(id, day:list)", c("id", "day", "price", "list")),
    list("pick(-(day:code))", c("id", "customer")), list("pick(id, contains(\"i\"))", c("id", "price", "list")),
    list("pick(id, where(is.numeric))", c("id", "price", "list")), list("pick(id, all_of(c(\"price\", \"list\")))", c("id", "price", "list")),
    list("pick(c(\"id\", \"price\"))", c("id", "price")), list("pick(everything(), -code)", setdiff(names(orders), "code"))
  )) pasted(paste("orders |>", case[[1L]]), "pick(", "orders |> {}", orders[case[[2L]]])
  long <- data.frame(id = rep(orders$id, each = 2L), name = rep(c("list", "price"), 6L), value = c(rbind(orders$list, orders$price)))
  for (step in c("lengthen(-id)", "lengthen(c(price, list))", "lengthen(price:list)", "lengthen(!id)", "lengthen(price, starts_with(\"l\"))", "lengthen(all_but(c(id)))")) {
    pasted(paste("orders |> pick(id, price, list) |>", step), "lengthen(", "orders |> pick(id, price, list) |> {}", long)
  }
  pasted("orders |> pick(id, price, list) |> lengthen(c(price, list), name = \"what\", value = \"much\")", "lengthen(", "orders |> pick(id, price, list) |> {}",
         stats::setNames(long, c("id", "what", "much")))
  for (step in c("drop_missing(c(price, list))", "drop_missing(price, c(list))", "drop_missing(price:list)")) {
    pasted(paste("orders |>", step), "drop_missing(", "orders |> {}", orders[!is.na(orders$price) & !is.na(orders$list), ])
  }
  # And a sort, its keys worked out, in a `c()`, or turned round. Its place says the order of each row.
  placed <- function(...) data.frame(id = orders$id, x = match(seq_len(6L), base::order(...)))
  apart <- orders$price / orders$list
  for (case in list(
    list("sort(price / list)", "|> add", placed(apart)), list("sort(price / list, desc = TRUE)", "|> add", placed(-apart)),
    list("sort(-(price / list))", "|> add", placed(-apart)), list("sort(price / list, missing = \"first\")", "|> add", placed(apart, na.last = FALSE)),
    list("sort(customer, price / list, desc = c(FALSE, TRUE))", "|> add", placed(orders$customer, -apart)),
    list("sort(customer, desc(price / list))", "|> add", placed(orders$customer, -apart)),
    list("sort(c(customer, price))", "sort(", placed(orders$customer, orders$price)),
    list("sort(c(customer, price), desc = c(FALSE, TRUE))", "sort(", placed(orders$customer, -orders$price)),
    list("sort(customer, desc(price), missing = \"first\")", "sort(", placed(orders$customer, -orders$price, na.last = FALSE)),
    list("sort(month(day), price)", "|> add", placed(as.POSIXlt(orders$day)$mon, orders$price))
  )) pasted(paste("orders |>", case[[1L]], "|> add(x = row_number()) |> pick(id, x)"), case[[2L]],
            sprintf("orders %s{} |> add(x = row_number()) |> pick(id, x)", if (startsWith(case[[2L]], "|>")) "" else "|> "), case[[3L]])
  # A group that is worked out, beside one that is not; a second question beside `by`; a value read where it is made.
  months <- data.frame(customer = c("Ana", "Ana", "Ben", "Ben", "Cem"), key = c(1, 2, 2, 3, 3), n = c(1, 2, 1, 1, 1))
  pasted("orders |> summarize(n = row_count(), by = c(customer, month(day)))", "|> add", "orders {}", months)
  pasted("orders |> summarize(n = row_count(), by = c(month(day), customer)) |> pick(customer, key, n)", "|> add", "orders {} |> pick(customer, key, n)", months)
  pasted("orders |> summarize(n = row_count(), by = month(day))", "|> add", "orders {}", data.frame(key = c(1, 2, 3), n = c(1, 3, 2)))
  # The values beside such a group are in the grammar's words too (2026-12-28).
  pasted("orders |> summarize(top = max(id), n = n(), by = month(day))", "|> add", "orders {}",
         data.frame(key = c(1, 2, 3), top = as.numeric(tapply(orders$id, as.POSIXlt(orders$day)$mon + 1, max)), n = c(1, 3, 2)))
  pasted("orders |> keep(price > average(price), list > 50, by = customer) |> pick(id)", "|> add", "orders {} |> pick(id)", data.frame(id = 4L))
  pasted("orders |> keep(matching(vip, by = customer) & price > average(price)) |> pick(id)", "|> add", "orders {} |> pick(id)", data.frame(id = 4L))
  pasted("orders |> take(3, desc(price)) |> pick(id)", "sort(", "orders |> {} |> pick(id)", data.frame(id = c(2L, 4L, 6L)))
  pasted("orders |> summarize(t = total(price), usual = t / row_count(), by = customer)", "|> summarize", "orders {} |> pick(customer, t, usual)",
         data.frame(customer = c("Ana", "Ben", "Cem"), t = c(60, 70, 60), usual = c(20, 35, 60)))
  pasted("orders |> summarize(t = total(price), group_by = customer)", "summarize(", "orders |> {}", data.frame(customer = c("Ana", "Ben", "Cem"), t = c(60, 70, 60)))
  pasted("orders |> add(x = min_rank(desc(price - list))) |> pick(id, x)", "|> add", "orders {} |> pick(id, x)", each(rank(list <- orders$list - orders$price, ties.method = "min", na.last = "keep")))
  pasted("orders |> add(x = replace(price, is.na(price), 0)) |> pick(id, x)", "first_present(", "orders |> add(x = {}) |> pick(id, x)", each(ifelse(is.na(orders$price), 0, orders$price)))
  pasted("orders |> add(x = replace(price, price > 45, 45)) |> pick(id, x)", "when(", "orders |> add(x = {}) |> pick(id, x)", each(pmin(orders$price, 45)))
  pasted("orders |> add(x = rowMeans(across(price:list), na.rm = TRUE)) |> pick(id, x)", "average(", "orders |> add(x = {}) |> pick(id, x)", each(rowMeans(orders[c("price", "list")], na.rm = TRUE)))
  pasted("orders |> summarize(x = weighted.mean(list > 20, id, na.rm = TRUE))", "total(", "orders |> summarize(x = {})", data.frame(x = 15 / 16))
  pasted("orders |> add(x = as.integer(list / 7)) |> pick(id, x)", "round_below(", "orders |> add(x = {}) |> pick(id, x)", each(as.integer(orders$list / 7)))
  pasted("orders |> sort(day) |> add(gap = as.numeric(day - lag(day)), by = customer) |> pick(id, gap)", "|> add", "orders |> sort(day) {} |> pick(id, gap)",
         data.frame(id = orders$id, gap = c(NA, NA, 9, 11, 37, NA)))
  # Which of the rows alike comes first or last, and how many repeat one before them.
  pasted("orders |> keep(!duplicated(customer)) |> pick(id)", "|> sort", "orders {} |> pick(id)", orders[!duplicated(orders$customer), "id", drop = FALSE])
  pasted("orders |> keep(!duplicated(customer, fromLast = TRUE)) |> pick(id)", "|> sort", "orders {} |> pick(id)",
         orders[!duplicated(orders$customer, fromLast = TRUE), "id", drop = FALSE])
  pasted("orders |> keep(!duplicated(customer) & list > 20) |> pick(id)", "|> sort", "orders {} |> pick(id)",
         orders[!duplicated(orders$customer) & filled(orders$list > 20), "id", drop = FALSE])
  pasted("orders |> add(x = duplicated(customer), m = mean(list, na.rm = TRUE)) |> pick(id, x, m)", "|> sort", "orders {} |> pick(id, x, m)",
         data.frame(id = orders$id, x = duplicated(orders$customer), m = average(orders$list)))
  pasted("orders |> summarize(n = sum(duplicated(customer)), again = any(duplicated(customer)))", "|> summarize", "orders {}",
         data.frame(n = sum(duplicated(orders$customer)), again = any(duplicated(orders$customer))))
  check_error("a function with no parentheses is not a column that is missing", collect(orders |> summarize(n = row_count)),
              "there is no column called `row_count`. `row_count` is a function, so it is written with its parentheses: `row_count()`")
  # A name that needs backticks keeps them, in the package's own lines and in the engine's.
  odd <- data.frame(id = 1:2, `Price (EUR)` = c(4, 2), `unit-cost` = c(3, 1), check.names = FALSE)
  for (case in list(c("pick(-`Price (EUR)`, -id)", "pick(all_but(`Price (EUR)`, id))"), c("sort(id, desc(`Price (EUR)`))", "sort(id, `Price (EUR)`, desc = `Price (EUR)`)"),
                    c("lengthen(c(`Price (EUR)`, `unit-cost`))", "lengthen(`Price (EUR)`, `unit-cost`)"), c("add(x = mean(`unit-cost`))", "average(`unit-cost`)"))) {
    check_error(paste("backticks stay in the line for", case[[1L]]), collect(eval(parse(text = paste("odd |>", case[[1L]])))), case[[2L]])
  }
  # Other packages' operators, and magrittr's pipe inside a sentence.
  for (case in list(
    list("customer %like% \"An\"", grepl("An", orders$customer)), list("code %like% \"^ab\"", startsWith(orders$code, "ab")),
    list("customer %ilike% \"AN\"", grepl("an", tolower(orders$customer))), list("list %between% c(20, 60)", filled(orders$list >= 20 & orders$list <= 60)),
    list("customer %chin% c(\"Ana\", \"Cem\")", orders$customer %in% named), list("customer %nin% c(\"Ana\", \"Cem\")", !orders$customer %in% named)
  )) pasted(sprintf("orders |> keep(%s) |> pick(id)", case[[1L]]), "keep(", "orders |> {} |> pick(id)", orders[case[[2L]], "id", drop = FALSE])
  pasted("orders |> add(x = price %||% 0) |> pick(id, x)", "add(", "orders |> {} |> pick(id, x)", each(ifelse(is.na(orders$price), 0, orders$price)))
  check("a pipe inside a sentence is the call it stands for", collect(orders |> add(x = price %>% round_to(0)))$x, orders$price)
  check_error("an operator that nobody has is told the grammar's own", collect(orders |> keep(price %my% 2)), "the grammar has no operator `%my%`. It has `+`, `-`")
  # Two dates, and a date and a length of time.
  trips <- data.frame(id = 1:4, sent = as.Date("2026-01-30") + c(0, 3, 9, NA), due = as.Date("2026-02-04") + c(0, 10, 2, 5),
                      at = as.POSIXct("2026-01-30 22:15:00", tz = "UTC") + c(0, 90000, 400000, NA),
                      end = as.POSIXct("2026-02-02 03:00:00", tz = "UTC") + c(0, 500000, 400000, 0))
  apart <- as.numeric(trips$due - trips$sent)
  nights <- as.numeric(as.Date(trips$end) - as.Date(trips$at))
  for (case in list(
    list("due - sent", "days_between(", apart), list("as.numeric(due - sent)", "days_between(", apart), list("difftime(due, sent, units = \"days\")", "days_between(", apart),
    list("end - at", "days_between(", nights), list("as.numeric(end - at, units = \"days\")", "days_between(", nights), list("(due - sent) / 7", "days_between(", apart / 7),
    list("sent + 30", "days_after(", trips$sent + 30), list("sent + days(30)", "days_after(", trips$sent + 30), list("sent - weeks(2)", "days_after(", trips$sent - 14),
    list("sent + days(id)", "days_after(", trips$sent + trips$id), list("sent + months(1)", "days_after(", trips$sent + 30),
    list("sent %m+% months(1)", "days_after(", trips$sent + 30), list("at + days(30)", "days_after(", as.Date(trips$at) + 30),
    list("ifelse(due - sent > 5, \"late\", \"in time\")", "when(", ifelse(filled(apart > 5), "late", "in time")),
    list("floor_date(at, \"month\")", "days_after(", as.Date(format(trips$at, "%Y-%m-01")))
  )) pasted(sprintf("trips |> add(x = %s) |> pick(id, x)", case[[1L]]), case[[2L]], "trips |> add(x = {}) |> pick(id, x)", data.frame(id = trips$id, x = case[[3L]]))
  for (case in c("due - sent > 5", "due - sent > days(5)", "as.numeric(due - sent) > 5")) {
    pasted(sprintf("trips |> keep(%s) |> pick(id)", case), "days_between(", if (startsWith(case, "as")) "trips |> keep({} > 5) |> pick(id)" else "trips |> keep({}) |> pick(id)",
           trips[filled(apart > 5), "id", drop = FALSE])
  }
  pasted("trips |> add(x = abs(sent - due)) |> pick(id, x)", "days_between(", "trips |> add(x = abs({})) |> pick(id, x)", data.frame(id = trips$id, x = abs(apart)))
  pasted("trips |> summarize(x = mean(due - sent, na.rm = TRUE))", "average(", "trips |> summarize(x = {})", data.frame(x = average(apart)))
  pasted("trips |> summarize(x = max(due) - min(sent, na.rm = TRUE))", "summarize(", "trips |> {}", data.frame(x = as.numeric(max(trips$due) - min(trips$sent, na.rm = TRUE))))
  check_error("a length in hours is said to have no word", collect(trips |> keep(end - at > as.difftime(12, units = "hours"))), "days_between(to_date(at), to_date(end))")
  # Columns as a bank, a spreadsheet or a timing system writes them (2026-12-27). Each of these lines ran and gave another answer:
  # 4320 for "43,20", 45 for "-$45.00", three dots for one, one group for each second, Friday for Saturday.
  bank <- data.frame(id = 1:6, paid = c("43,20", "1.480,00", "-12,5", "7", "0,99", NA), back = c("-$45.00", "$12.50", "-$12", "8", "-$45", NA),
                     owed = c("(45.00)", "3.00", "(1.5)", "8", "0", NA), height = c("1,72", "1.8", "2", "1,5", "0", NA),
                     note = c("the old River", "x-y", "a b-c d", "River", "", NA), written = c("3-Dec-26", "15-Jan-27", "1-Feb-26", "28-Feb-26", "9-Mar-26", NA),
                     flat = c("20261203", "20270115", "20260201", "20260228", "20260309", NA),
                     at = as.POSIXct("2026-12-04 08:15:00", tz = "UTC") + c(0, 3600, 86400, 172800, 5270400, NA), amount = c(3, 150, 100, -4, NA, 0))
  bank$day <- as.Date(bank$at)
  euros <- c(43.2, 1480, -12.5, 7, 0.99, NA)
  nr_of_day <- as.POSIXlt(bank$day)$wday
  for (case in list(
    list("to_number(paid)", "to_number(replace_text(", euros),
    list("as.numeric(sub(\",\", \".\", height))", "to_number(", c(1.72, 1.8, 2, 1.5, 0, NA)),
    list("parse_number(sub(\",\", \".\", height)) * 100", "digits_of(", c(172, 180, 200, 150, 0, NA)),
    list("parse_number(paid, locale = locale(decimal_mark = \",\"))", "digits_of(", abs(euros)),
    list("to_number(back)", "to_number(replace_text(", c(-45, 12.5, -12, 8, -45, NA)),
    list("to_number(owed)", "to_number(replace_text(", c(-45, 3, -1.5, 8, 0, NA)),
    list("gsub(\"-\", \".\", note)", "replace_text(", gsub("-", ".", bank$note, fixed = TRUE)),
    list("gsub(\"-\", \" + \", note)", "replace_text(", gsub("-", " + ", bank$note, fixed = TRUE)),
    list("str_replace_all(paid, \"[.]\", \"\")", "replace_text(", gsub(".", "", bank$paid, fixed = TRUE)),
    list("gsub(\"\\\\.\", \"-\", paid)", "replace_text(", gsub(".", "-", bank$paid, fixed = TRUE)),
    list("gsub(\"\\\\s+\", \" \", note)", "replace_text(", gsub("\\s+", " ", bank$note)),
    list("gsub(\"[[:space:]]\", \"\", note)", "replace_text(", gsub("[[:space:]]", "", bank$note)),
    list("str_split_i(note, \"-\", -1)", "split_text(", sub(".*-", "", bank$note)),
    list("word(note, 1)", "split_text(", sub(" .*", "", bank$note)),
    list("format(at, \"%Y-%m-%d\")", "to_text(", format(bank$day)), list("strftime(at, \"%F\")", "to_text(", format(bank$day)),
    list("format(day, \"%u\")", "weekday(", as.integer(format(bank$day, "%u"))), list("format(day, \"%j\")", "days_between(", as.integer(format(bank$day, "%j"))),
    list("if_else(wday(day) %in% c(1, 7), \"free\", \"work\")", "when(", ifelse(nr_of_day %in% c(0, 6), "free", "work")),
    list("wday(day, week_start = 1)", "weekday(", (nr_of_day + 6) %% 7 + 1),
    list("days_in_month(day)", "32 -", c(31, 31, 31, 31, 28, NA)), list("rollback(day)", "days_after(", as.Date(format(bank$day, "%Y-%m-01")) - 1),
    list("rollforward(day)", "days_after(", as.Date(c(rep("2026-12-31", 4), "2027-02-28", NA))),
    list("as.Date(flat, \"%Y%m%d\")", "to_date(", as.Date(bank$flat, "%Y%m%d")),
    list("cut(amount, c(0, 100, Inf))", "when(", as.character(cut(bank$amount, c(0, 100, Inf)))),
    list("cut(amount, c(-Inf, 0, Inf), right = FALSE)", "when(", as.character(cut(bank$amount, c(-Inf, 0, Inf), right = FALSE))),
    list("cut(amount, c(0, 100, Inf), labels = c(\"low\", \"high\"))", "when(", as.character(cut(bank$amount, c(0, 100, Inf), labels = c("low", "high")))),
    list("cut(amount, c(0, 100, Inf), labels = FALSE)", "when(", cut(bank$amount, c(0, 100, Inf), labels = FALSE)),
    list("findInterval(amount, c(0, 100))", "when(", ifelse(is.na(bank$amount), NA, findInterval(bank$amount, c(0, 100))))
  )) pasted(sprintf("bank |> add(x = %s) |> pick(id, x)", case[[1L]]), case[[2L]],
            if (grepl("* 100", case[[1L]], fixed = TRUE)) "bank |> add(x = {} * 100) |> pick(id, x)" else "bank |> add(x = {}) |> pick(id, x)", data.frame(id = bank$id, x = case[[3L]]))
  for (case in list(
    list("str_detect(note, regex(\"river\", ignore_case = TRUE))", "contains(", grepl("river", bank$note, ignore.case = TRUE)),
    list("wday(day) %in% c(1, 7)", "is_in(", nr_of_day %in% c(0, 6)), list("wday(day, week_start = 1) > 5", "weekday(", filled(nr_of_day %in% c(0, 6))),
    list("leap_year(day)", "day(", rep(FALSE, 6))
  )) pasted(sprintf("bank |> keep(%s) |> pick(id)", case[[1L]]), case[[2L]], "bank |> keep({}) |> pick(id)", bank[case[[3L]], "id", drop = FALSE])
  pasted("bank |> summarize(n = row_count(), by = format(at, \"%Y-%m-%d\"))", "|> add", "bank {}", {
    counted <- table(format(bank$day), useNA = "ifany")
    data.frame(key = names(counted), n = as.integer(counted))
  })
  # What no word here reads is read before the pipeline, by a line of R's own.
  for (asked in c("as.Date(written, \"%d-%b-%y\")", "to_date(written, \"day first\")")) {
    said <- tryCatch(collect(eval(parse(text = sprintf("bank |> add(x = %s)", asked)), here)), error = conditionMessage)
    read <- line(said, "bank$written <-")
    check(paste("a month's name is read before the pipeline:", asked),
          tryCatch(collect(eval(parse(text = paste(read, "; bank |> pick(id, written)")), new.env(parent = here)))$written, error = function(e) paste(said, conditionMessage(e))),
          as.Date(c("2026-12-03", "2027-01-15", "2026-02-01", "2026-02-28", "2026-03-09", NA)))
  }
  # What a reader writes who has used dplyr for years, on a table with gaps in every column (2026-12-27).
  shops <- data.frame(id = 1:4, shop = c("Ulm", NA, "Hof", "Ulm"), q1 = c(1, 2, NA, 4), q2 = c(5, NA, 7, 8), price = c(5, NA, 9, 2),
                      day = as.Date("2026-11-29") + c(0, 1, NA, 6), code = c("12", "a1", NA, "7"))
  row_sum <- c(6, 2, 7, 12)
  for (case in list(
    # The kind of a column asked with a `!`, in a function and in a formula.
    list("pick(where(!is.numeric))", "pick(", "shops |> {}", shops[c("shop", "day", "code")]),
    list("pick(where(~ !is.numeric(.x)))", "pick(", "shops |> {}", shops[c("shop", "day", "code")]),
    list("pick(where(\\(x) is.character(x) | is.factor(x)))", "pick(", "shops |> {}", shops[c("shop", "code")]),
    # A rule for the names as a function.
    list("rename(toupper)", "rename(", "shops |> {}", stats::setNames(shops, toupper(names(shops)))),
    list("rename(\\(n) paste0(\"x_\", n))", "rename(", "shops |> {}", stats::setNames(shops, paste0("x_", names(shops)))),
    list("rename(~ toupper(.x))", "rename(", "shops |> {}", stats::setNames(shops, toupper(names(shops)))),
    # Several columns in one word, where one of them is missing.
    list("add(s = total(q1, q2)) |> pick(id, s)", "total(where(", "shops |> add(s = {}) |> pick(id, s)", data.frame(id = 1:4, s = row_sum)),
    list("add(s = total(c(q1, q2))) |> pick(id, s)", "add(", "shops |> {} |> pick(id, s)", data.frame(id = 1:4, s = row_sum)),
    list("add(s = max(c(q1, q2), na.rm = TRUE)) |> pick(id, s)", "add(", "shops |> {} |> pick(id, s)", data.frame(id = 1:4, s = c(5, 2, 7, 8))),
    list("add(mean = mean(c(q1, q2), na.rm = TRUE)) |> pick(id, mean)", "add(", "shops |> {} |> pick(id, mean)", data.frame(id = 1:4, mean = c(3, 2, 7, 6))),
    list("keep(is_missing(value)) |> pick(id)", "keep(", "shops |> {} |> pick(id)", data.frame(id = 2:3)),
    list("fill_missing(where(is.numeric), 0) |> pick(id, q1, price)", "add(", "shops |> {} |> pick(id, q1, price)", data.frame(id = 1:4, q1 = c(1, 2, 0, 4), price = c(5, 0, 9, 2))),
    # A question that a gap answers with neither yes nor no.
    list("filter(!price %in% c(5, 2)) |> pick(id)", "keep(", "shops |> {} |> pick(id)", data.frame(id = 2:3)),
    # lubridate's week begins on a Sunday, which is 1.
    list("filter(between(wday(day), 2, 6)) |> pick(id)", "keep(", "shops |> {} |> pick(id)", data.frame(id = 2L)),
    list("filter(between(wday(day), 1, 6)) |> pick(id)", "keep(", "shops |> {} |> pick(id)", data.frame(id = 1:2)),
    list("filter(!between(wday(day), 2, 6)) |> pick(id)", "keep(", "shops |> {} |> pick(id)", data.frame(id = c(1L, 4L))),
    # A power that is worked out.
    list("mutate(z = (price + 4)^(1/2)) |> pick(id, z)", "add(", "shops |> {} |> pick(id, z)", data.frame(id = 1:4, z = sqrt(shops$price + 4))),
    # dplyr's `recode` leaves a gap as it is.
    list("mutate(n = recode(shop, Ulm = \"south\", .default = \"other\")) |> pick(id, n)", "add(", "shops |> {} |> pick(id, n)", data.frame(id = 1:4, n = c("south", NA, "other", "south"))),
    list("mutate(n = recode(shop, Ulm = \"south\", .default = \"other\", .missing = \"none\")) |> pick(id, n)", "add(", "shops |> {} |> pick(id, n)", data.frame(id = 1:4, n = c("south", "none", "other", "south"))),
    list("add(r = c(Ulm = 0.3)[shop]) |> pick(id, r)", "add(", "shops |> {} |> pick(id, r)", data.frame(id = 1:4, r = c(0.3, NA, NA, 0.3)))
  )) {
    asked <- sprintf("shops |> keep(id > 0) |> %s", case[[1L]])
    if (requireNamespace("dplyr", quietly = TRUE) || !grepl("filter|mutate", case[[1L]])) {
      pasted(gsub("(filter|mutate)\\(", "dplyr::\\1(", asked), case[[2L]], case[[3L]], case[[4L]])
    }
  }
  # "Is this text a number" is asked of the table first: `to_number` stops at the row that the question is about.
  said <- tryCatch(collect(shops |> keep(!is.na(as.numeric(code)))), error = conditionMessage)
  read <- line(said, "shops$is_number <-")
  check("whether a text is a number is a column of the table", tryCatch(eval(parse(text = paste(read, "; shops$is_number")), new.env(parent = here)), error = function(e) paste(said, conditionMessage(e))),
        c(TRUE, FALSE, FALSE, TRUE))
  # A weekday as a group counts from another day than lubridate's, and the message says so.
  if (requireNamespace("dplyr", quietly = TRUE)) {
    said <- tryCatch(shops |> keep(id > 0) |> dplyr::group_by(w = wday(day)) |> dplyr::summarise(n = n()), error = conditionMessage)
    check("a group by the weekday says how the days are counted", c(grepl("by = w)`", said, fixed = TRUE), grepl("counts from Monday, which is 1", said, fixed = TRUE)), c(TRUE, TRUE))
  }
  check_error("a power that is another in each row has no line", collect(shops |> add(z = 1.05^id)), "`power` takes one power for all the rows")
  # A page where a date stands on the first of its rows alone, and one in the order of months that are written as words.
  page <- data.frame(text = c("rent", "bread", "train", "books"), date = as.Date(c("2026-11-30", NA, "2026-12-01", NA)))
  for (asked in c(if (requireNamespace("tidyr", quietly = TRUE)) "keep(!is_missing(text)) |> tidyr::fill(date)", "add(date = latest(date))", "add(date = zoo::na.locf(date))")) {
    said <- tryCatch(collect(eval(parse(text = paste("page |>", asked)), here)), error = conditionMessage)
    read <- line(said, "page$when <-")
    told <- sub("^[^`]*`page [|]> ", "", line(said, "|> sort("))
    check(paste("a filled column is not the one to sort by:", asked),
          tryCatch(format(collect(eval(parse(text = paste(read, "; page", told)), new.env(parent = here)))$date), error = function(e) paste(said, conditionMessage(e))),
          c("2026-11-30", "2026-11-30", "2026-12-01", "2026-12-01"))
  }
  # A date as people write it: the line that the message shows is run on the table, and reads every one of them. By the pattern that
  # was shown for each, R read "3-Dec-2026" as a day of 2020, and "December 3, 2026" as none.
  days <- as.Date(c("2026-12-03", "2027-01-15", NA, "2026-05-09"))
  times <- as.POSIXct(c("2026-12-03 14:30", "2027-01-15 09:05", NA, "2026-05-09 00:15"), tz = "UTC")
  months <- as.Date(c("2026-12-01", "2027-01-01", NA, "2026-05-01"))
  spoken <- Sys.setlocale("LC_TIME", "C")
  for (case in list(
    list("to_date(day)", format(days, "%d-%b-%y"), days), list("to_date(day)", format(days, "%d-%b-%Y"), days), list("to_date(day)", format(days, "%d %B %Y"), days),
    list("to_date(day, \"day first\")", format(days, "%d.%b.%Y"), days), list("to_date(day)", format(days, "%B %d, %Y"), days), list("to_date(day)", format(days, "%b %d %Y"), days),
    list("to_date(day)", format(days, "%d.%m.%y"), days), list("to_date(day, \"month first\")", format(days, "%m/%d/%y"), days), list("to_date(day)", format(days, "%b %Y"), months),
    list("to_date(day)", format(days, "%d. %B %Y"), days), list("to_date(day)", format(days, "%a, %d %b %Y"), days), list("to_date(day)", format(days, "%A, %B %d, %Y"), days),
    list("to_date(day)", format(days, "%Y-%b-%d"), days), list("to_date(day)", toupper(format(days, "%d%b%Y")), days), list("to_date(day)", format(days, "%b-%y"), months),
    list("to_date(day)", c("3rd December 2026", "15th January 2027", NA, "9th May 2026"), days), list("to_date(day)", c("December 3rd, 2026", "January 15th, 2027", NA, "May 9th, 2026"), days),
    # R reads `Sep` and not `Sept`, and gave a missing date with no error. A web server writes the zone behind the time.
    list("to_date(day)", c("3 Sept 2026", "15 Jan 2027", NA, "9 May 2026"), as.Date(c("2026-09-03", "2027-01-15", NA, "2026-05-09"))),
    list("to_date(day)", c("Sept 3, 2026", "September 4, 2026", NA, "May 9, 2026"), as.Date(c("2026-09-03", "2026-09-04", NA, "2026-05-09"))),
    list("to_datetime(day)", format(times, "%d/%b/%Y:%H:%M:%S +0000"), times),
    list("to_datetime(day)", format(times, "%d %b %Y %I:%M %p"), times), list("to_datetime(day)", toupper(format(times, "%d%b%Y:%H:%M:%S")), times),
    list("to_datetime(day)", format(times, "%d-%b-%y %H:%M"), times), list("to_datetime(day)", format(times, "%B %d, %Y %H:%M:%S"), times), list("to_datetime(day)", format(times, "%d/%m/%y %H:%M"), times),
    list("to_date(day, format = \"%d-%b-%y\")", format(days, "%d-%b-%y"), days), list("to_date(day, \"%d %B %Y\")", format(days, "%d %B %Y"), days),
    list("readr::parse_date(day, \"%d-%b-%y\")", format(days, "%d-%b-%y"), days)
  )) {
    sent <- data.frame(id = 1:4, day = case[[2L]])
    said <- tryCatch(collect(eval(parse(text = sprintf("sent |> add(x = %s)", case[[1L]])))), error = conditionMessage)
    check(sprintf("a date written %s is read before the pipeline: %s", case[[2L]][[1L]], case[[1L]]),
          tryCatch({ eval(parse(text = line(said, "sent$day <-"))); format(as.POSIXct(sent$day, tz = "UTC")) }, error = function(e) paste(said, conditionMessage(e))), format(as.POSIXct(case[[3L]], tz = "UTC")))
  }
  Sys.setlocale("LC_TIME", spoken)
  for (case in list(list("to_date(day)", format(days, "%Y-%m"), months), list("to_date(day)", format(days, "%Y%m%d"), days), list("to_date(day, \"%Y%m%d\")", format(days, "%Y%m%d"), days))) {
    here$sent <- data.frame(id = 1:4, day = case[[2L]])
    pasted(sprintf("sent |> add(x = %s) |> pick(id, x)", case[[1L]]), "to_date(join_text(", "sent |> add(x = {}) |> pick(id, x)", data.frame(id = 1:4, x = case[[3L]]))
  }
  sold <- data.frame(month = c("Jan", "Feb", "Mar", "Apr"), sold = c(10, 20, 30, 40))
  said <- tryCatch(collect(sold |> add(so_far = cumsum(sold))), error = conditionMessage)
  check("a column of text is not the one to sort by", c(grepl("sort(month)", said, fixed = TRUE), grepl("sold$when <- seq_len(nrow(sold))", said, fixed = TRUE)), c(FALSE, TRUE))
  check_error("and what day it is is R's to answer, all of it at once", collect(trips |> keep(sent > Sys.Date() - 30)),
              "so let R answer `Sys.Date() - 30` first and use the name: answer <- Sys.Date() - 30, then `keep(sent > answer)`")
  # Two kinds where one is wanted.
  notes <- data.frame(id = c("1", "4"), note = c("a", "b"))
  pasted("orders |> keep(id == \"4\") |> pick(id)", "id ==", "orders |> keep({}) |> pick(id)", data.frame(id = 4L))
  pasted("orders |> add(x = when(price > 35, price, otherwise = \"low\")) |> pick(id, x)", "when(", "orders |> add(x = {}) |> pick(id, x)",
         each(ifelse(filled(orders$price > 35), as.character(orders$price), "low")))
  pasted("orders |> fill_missing(price = \"none\") |> pick(id, price)", "|> add", "orders {} |> pick(id, price)",
         data.frame(id = orders$id, price = ifelse(is.na(orders$price), "none", as.character(orders$price))))
  pasted("orders |> join(notes, by = id) |> pick(id, note)", "|> add", "orders {} |> pick(id, note)",
         data.frame(id = as.character(orders$id), note = c("a", NA, NA, "b", NA, NA)))
  # A number for each row, by a place in the order of a column.
  pasted("orders |> add(x = rank(price, ties.method = \"first\")) |> pick(id, x)", "|> sort", "orders {} |> pick(id, x)", each(rank(orders$price, ties.method = "first", na.last = TRUE)))
  pasted("orders |> add(x = rank(-price, ties.method = \"min\")) |> pick(id, x)", "add(", "orders |> {} |> pick(id, x)", each(rank(-orders$price, ties.method = "min", na.last = "keep")))
  pasted("orders |> sort(id) |> add(x = 1:length(customer)) |> pick(id, x)", "row_number(", "orders |> sort(id) |> add(x = {}) |> pick(id, x)", each(1:6))
  # What a line has to say beside itself. R's `%in%` has an answer for a missing value, and its `!=` has none.
  gone <- data.frame(shop = c("Ulm", "Bonn", NA, "Kiel", "Ulm"))
  for (case in list(c("sum(!shop %in% c(\"Ulm\", \"Bonn\"))", "total(to_number(", "`first_present` gives `TRUE`, as R does"), c("mean(shop %in% \"Ulm\")", "average(to_number(", "`first_present` gives `FALSE`, as R does"),
                    c("sum(shop != \"Ulm\")", "total(to_number(", "A row where the value is missing has no answer, and is not counted"))) {
    said <- tryCatch(collect(eval(parse(text = sprintf("gone |> summarize(n = %s)", case[[1L]])), here)), error = conditionMessage)
    check(paste("what a row with no value is to", case[[1L]]), c(grepl(case[[2L]], said, fixed = TRUE), grepl(case[[3L]], said, fixed = TRUE)), c(TRUE, TRUE))
    its_line <- regmatches(said, regexpr("(?<=: `)[^`]*(?=`)", said, perl = TRUE))
    if (!grepl("!=", case[[1L]], fixed = TRUE)) check(paste("and the line answers", case[[1L]]), as.numeric(collect(eval(parse(text = sprintf("gone |> summarize(n = %s)", its_line)), here))$n), as.numeric(eval(parse(text = case[[1L]]), gone)))
  }
  # `NULL` is nothing in R, and was passed over.
  check_error("a value that is NULL is refused", collect(orders |> add(x = first_present(price, NULL))), "A value that is missing is `NA`")
  check_error("and a comparison with it is told its question", collect(orders |> keep(price != NULL)), "`is_missing` asks for the rows with no value: `keep(!is_missing(price))`")
  check_error("a second otherwise is refused", collect(orders |> add(x = when(price > 5, "a", otherwise = "b", otherwise = "c"))), "`when` was given `otherwise` twice")
  # One row of each, and a value with no name.
  pasted("orders |> drop_duplicates(customer, .keep_all = TRUE) |> pick(id)", "|> sort", "orders {} |> pick(id)", data.frame(id = c(1L, 2L, 6L)))
  pasted("orders |> sort(day) |> drop_duplicates(customer, fromLast = TRUE) |> pick(id)", "|> take_last", "orders |> sort(day) {} |> pick(id)",
         data.frame(id = c(4L, 5L, 6L)))
  pasted("orders |> summarize(mean(price, na.rm = TRUE), by = customer)", "summarize(", "orders |> {}",
         data.frame(customer = c("Ana", "Ben", "Cem"), average_price = c(30, 35, 60)))
  pasted("orders |> fill_missing(price, .direction = \"up\") |> pick(id, price)", "|> sort", "orders {} |> pick(id, price)",
         data.frame(id = orders$id, price = c(10, 40, 50, 50, 30, 60)))
  pasted("orders |> fill_missing(price = average(price), by = customer) |> pick(id, price)", "|> add", "orders {} |> pick(id, price)",
         data.frame(id = orders$id, price = c(10, 40, 30, 50, 30, 60)))
  # Square brackets, and a value taken by its name.
  pasted("orders |> summarize(top = customer[which.max(price)])", "|> sort", "orders {}", data.frame(top = "Cem"))
  pasted("orders |> summarize(x = mean(price[customer == \"Ana\"], na.rm = TRUE))", "average(", "orders |> summarize(x = {})", data.frame(x = 30))
  pasted("orders |> add(x = letter[customer]) |> pick(id, x)", "add(", "orders |> {} |> pick(id, x)", each(unname(letter[orders$customer])))
  pasted("orders |> add(x = month.abb[month(day)]) |> pick(id, x)", "look_up(", "orders |> add(x = {}) |> pick(id, x)", each(month.abb[as.POSIXlt(orders$day)$mon + 1L]))
  pasted("orders |> add(x = strsplit(code, \"-\")[[1]][2]) |> pick(id, x)", "split_text(", one, each(substr(orders$code, 4, 5)))
  pasted("orders |> add(x = sapply(strsplit(code, \"-\"), \"[\", 1)) |> pick(id, x)", "split_text(", one, each(substr(orders$code, 1, 2)))
  pasted("orders |> add(x = recode(customer, Ana = \"A\", Ben = \"B\")) |> pick(id, x)", "look_up(", one, each(c("A", "B", "A", "A", "B", "Cem")))
  # A function that goes over the values is told what it makes of the column (2026-12-27).
  pasted("orders |> add(x = sapply(price, function(x) x * 2)) |> pick(id, x)", "price", "orders |> add(x = {}) |> pick(id, x)", each(orders$price * 2))
  pasted("orders |> add(x = purrr::map_dbl(price, ~ .x * 2)) |> pick(id, x)", "price", "orders |> add(x = {}) |> pick(id, x)", each(orders$price * 2))
  pasted("orders |> add(x = purrr::map2_dbl(price, list, ~ .x + .y)) |> pick(id, x)", "price", "orders |> add(x = {}) |> pick(id, x)", each(orders$price + orders$list))
  pasted("orders |> add(x = mapply(function(a, b) a + b, price, list)) |> pick(id, x)", "price", "orders |> add(x = {}) |> pick(id, x)", each(orders$price + orders$list))
  pasted("orders |> add(x = vapply(code, nchar, 1L)) |> pick(id, x)", "characters(", "orders |> add(x = {}) |> pick(id, x)", each(nchar(orders$code)))
  pasted("orders |> add(x = sapply(price, sqrt)) |> pick(id, x)", "square_root(", "orders |> add(x = {}) |> pick(id, x)", each(sqrt(orders$price)))
  # dplyr's keys, its word for the other columns, and new rows written as columns.
  pasted("orders |> join(vip, join_by(customer)) |> pick(id, level)", "by =", "orders |> join(vip, {}) |> pick(id, level)", data.frame(id = orders$id, level = c(2, NA, 2, 2, NA, NA)))
  pasted("orders |> pick(code, everything()) |> pick(id, code)", "pick(", "orders |> {} |> pick(id, code)", orders[c("id", "code")])
  pasted("orders |> pick(id, price) |> add_rows(id = 7L, price = 5)", "add_rows(", "orders |> pick(id, price) |> {}", rbind(orders[c("id", "price")], data.frame(id = 7L, price = 5)))
  pasted("orders |> add(x = month(day, label = TRUE)) |> pick(id, x)", "look_up(", "orders |> add(x = {}) |> pick(id, x)", each(c("Jan", "Feb", "Feb", "Feb", "Mar", "Mar")))
  # Words of dplyr's, stringr's, lubridate's and base R's own that the grammar says with the words it has.
  padded <- sprintf("%03d", orders$id)
  pasted("orders |> add(x = stringr::str_pad(id, 3, pad = \"0\")) |> pick(id, x)", "last_characters(", one, each(padded))
  pasted("orders |> add(x = sprintf(\"%s-%03d\", customer, id)) |> pick(id, x)", "join_text(", one, each(paste0(orders$customer, "-", padded)))
  pasted("orders |> add(x = formatC(id, width = 3, flag = \"0\")) |> pick(id, x)", "last_characters(", one, each(padded))
  pasted("orders |> add(x = format(day, \"%d/%m/%Y\")) |> pick(id, x)", "join_text(", one, each(format(orders$day, "%d/%m/%Y")))
  pasted("orders |> add(x = lubridate::yday(day)) |> pick(id, x)", "days_between(", one, each(as.POSIXlt(orders$day)$yday + 1L))
  pasted("orders |> add(x = stringr::str_count(code, \"1\")) |> pick(id, x)", "characters(", one, each(lengths(regmatches(orders$code, gregexpr("1", orders$code)))))
  pasted("orders |> add(x = stringr::str_remove(code, \"^ab-\")) |> pick(id, x)", "when(", one, each(sub("^ab-", "", orders$code)))
  pasted("orders |> add(x = dplyr::percent_rank(price)) |> pick(id, x)", "(rank(", one, each((base::rank(orders$price, na.last = "keep", ties.method = "min") - 1) / 4))
  pasted("orders |> sort(day) |> add(x = dplyr::cumall(price < 45)) |> pick(id, x)", "running_total(", one, each(c(TRUE, TRUE, FALSE, FALSE, FALSE, FALSE)))
  pasted("orders |> add(x = tidyr::replace_na(price, 0)) |> pick(id, x)", "first_present(", one, each(ifelse(is.na(orders$price), 0, orders$price)))
  pasted("orders |> summarize(x = dplyr::nth(price, 2), by = customer)", "|> sort", "orders {} |> pick(customer, price)", data.frame(customer = c("Ana", "Ben"), price = c(NA, 30)))
  # Another package's words, with every argument that was given.
  pasted("orders |> sort(day) |> add(x = dplyr::lag(price, n = 2, default = 0)) |> pick(id, x)", "when(", one, each(c(0, 0, 10, 40, NA, 50)))
  pasted("orders |> add(x = 1:n()) |> pick(id, x)", "|> sort", "orders {} |> pick(id, x)", each(1:6))
  pasted("orders |> summarize(n = length(unique(customer)))", "unique_count(", "orders |> summarize(n = {})", data.frame(n = 3))
  pasted("orders |> summarize(n = sum(is.na(price)), by = customer)", "total(", "orders |> summarize(n = {}, by = customer)",
         data.frame(customer = c("Ana", "Ben", "Cem"), n = c(1, 0, 0)))
  # Another table, and values that the session holds.
  pasted("orders |> keep(customer %in% vip$customer) |> pick(id)", "keep(", "orders |> {} |> pick(id)", data.frame(id = c(1L, 3L, 4L)))
  pasted("orders |> keep(!customer %in% vip$customer) |> pick(id)", "keep(", "orders |> {} |> pick(id)", data.frame(id = c(2L, 5L, 6L)))
  pasted("orders |> add(level = vip$level) |> pick(id, level)", "|> join", "orders {} |> pick(id, level)", data.frame(id = orders$id, level = c(2, NA, 2, 2, NA, NA)))
  pasted("orders |> keep(customer == named) |> pick(id)", "keep(", "orders |> {} |> pick(id)", data.frame(id = c(1L, 3L, 4L, 6L)))
  pasted("orders |> keep(orders$price > 45) |> pick(id)", "keep(", "orders |> {} |> pick(id)", data.frame(id = c(4L, 6L)))
  pasted("orders |> keep(orders$price > mean(orders$price, na.rm = TRUE)) |> pick(id)", "|> add", "orders {} |> pick(id)", data.frame(id = c(2L, 4L, 6L)))
  # Columns that a question chooses, where a step takes them by name (2026-12-27).
  holes <- function(price, list) {
    orders$price[is.na(orders$price)] <- price
    orders$list[is.na(orders$list)] <- list
    orders
  }
  pasted("orders |> drop_missing(where(kind == \"number\"))", "keep(", "orders |> {}", orders[!is.na(orders$price) & !is.na(orders$list), ])
  pasted("orders |> drop_missing(starts_with(\"pr\"))", "keep(", "orders |> {}", orders[!is.na(orders$price), ])
  pasted("orders |> pick(id, price) |> drop_missing(all_but(id))", "drop_missing(", "orders |> pick(id, price) |> {}", orders[!is.na(orders$price), c("id", "price")])
  pasted("orders |> fill_missing(where(kind == \"number\", 5))", "add(", "orders |> {}", holes(5, 5))
  pasted("orders |> fill_missing(where(kind == \"number\"), 5)", "add(", "orders |> {}", holes(5, 5))
  pasted("orders |> fill_missing(starts_with(\"pr\"), 5)", "add(", "orders |> {}", holes(5, NA))
  pasted("orders |> drop_duplicates(where(name == \"customer\"))", "pick(", "orders |> {}", unique(orders["customer"]))
  # A column and what goes in its holes, side by side, and one value for all of a kind.
  pasted("orders |> fill_missing(price, 5)", "fill_missing(", "orders |> {}", holes(5, NA))
  pasted("orders |> fill_missing(\"price\", 5)", "fill_missing(", "orders |> {}", holes(5, NA))
  pasted("orders |> fill_missing(list(price = 5, list = 7))", "fill_missing(", "orders |> {}", holes(5, 7))
  pasted("orders |> fill_missing(5)", "add(", "orders |> {}", holes(5, 5))
  # Where no step does it, the message says where a `where` goes, as the engine says it in the text form.
  for (case in list(list(quote(orders |> sort(where(kind == "text"))), "sort"), list(quote(orders |> sort(starts_with("pr"))), "sort"),
                    list(quote(orders |> summarize(n = row_count(), by = where(kind == "text"))), "by"),
                    list(quote(orders |> summarize(n = row_count(), by = c(code, where(kind == "text")))), "by"),
                    list(quote(orders |> summarize(n = row_count(), by = starts_with("cu"))), "by"),
                    list(quote(orders |> add(r = rank(where(kind == "number")))), "rank"),
                    list(quote(run("orders then summarize [n] as row_count() by where kind is \"text\"", orders = orders)), "by"))) {
    check_error(paste("a where in", paste(deparse(case[[1L]]), collapse = " ")), collect(eval(case[[1L]])),
                sprintf("`%s` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`", case[[2L]]))
  }
  check_error("a pick that asks for more than columns", collect(orders |> pick(where(starts_with(name, "pr"), value * 2))),
              "in `pick` a `where` only chooses the columns, so it takes the question alone: pick(where(starts_with(name, \"pr\"))). To make something of each of them, the verb is `add`")
})

cat("\na choice of columns in a place of the reader's own\n")

local({
  survey <- data.frame(id = 1:4, q1 = c(1, NA, 5, NA), q2 = c(2, NA, NA, 9), note = c("a", NA, NA, "b"))
  wanted <- c("q1", "q2")
  here <- environment()
  # With dplyr behind god or not, these are god's.
  for (word in c("keep", "sort", "collect", "pick", "rename", "summarize", "add", "lengthen")) assign(word, get(word, asNamespace("god")))
  rows <- function(...) survey[c(...), ]
  numbers <- survey[c("id", "q1", "q2")]
  put_right <- function(line, right, ways) {
    ran <- tryCatch(collect(eval(parse(text = paste("survey |>", line)), here)), error = conditionMessage)
    rownames(right) <- NULL
    check(sprintf("the line answers: %s", line), if (is.data.frame(ran)) all.equal(ran, right, check.attributes = FALSE) else ran, TRUE)
    for (way in ways) {
      check_error(sprintf("told whole: %s", way), collect(eval(parse(text = paste("survey |>", way)), here)), sprintf("`%s`", line))
    }
  }
  put_right('summarize(where(kind == "number", average(value)))', data.frame(id = 2.5, q1 = 3, q2 = 5.5), c(
    'summarize(average(where(kind == "number")))', 'summarize(where(kind == "number"), average(value))', 'summarize(where(kind == "number", average))',
    'summarize(where(kind == "number", mean))', 'summarize(where(kind == "number", \\(x) mean(x)))', 'summarize(where(kind == "number", ~ mean(.x, na.rm = TRUE)))',
    'summarize(where(is.numeric, average(value)))', 'summarize(where(is.numeric, mean))'))
  put_right('summarize(where(is_in(name, "q1", "q2"), average(value)))', data.frame(q1 = 3, q2 = 5.5), c(
    "summarize(average(q1, q2))", "summarize(average(c(q1, q2)))", "summarize(where(c(q1, q2), average(value)))", 'summarize(where(c("q1", "q2"), average(value)))',
    "summarize(where(q1:q2, average(value)))", "summarize(where(wanted, average(value)))", 'summarize(where(name == c("q1", "q2"), average(value)))'))
  put_right('summarize(where(starts_with(name, "q"), average(value)))', data.frame(q1 = 3, q2 = 5.5), 'summarize(where(starts_with("q"), average(value)))')
  put_right("summarize(t = total(q1) + total(q2))", data.frame(t = 17), c("summarize(t = total(q1, q2))", "summarize(t = total(c(q1, q2)))"))
  put_right('add(where(kind == "number", value * 2))', data.frame(numbers * 2, note = survey$note), c(
    'add(where(kind == "number") * 2)', 'add(where(kind == "number"), value * 2)', 'add(where(kind == "number", \\(x) x * 2))'))
  put_right('add(mean = average(where(is_in(name, "q1", "q2"))))', data.frame(survey, mean = c(1.5, NA, 5, 9)), "add(mean = average(c(q1, q2)))")
  put_right('add(mean = average(where(starts_with(name, "q"))))', data.frame(survey, mean = c(1.5, NA, 5, 9)), c(
    'add(mean = average(starts_with(name, "q")))', 'add(mean = average(starts_with("q")))'))
  put_right('pick(where(name != "id"))', survey[-1], 'pick(name != "id")')
  put_right('pick(where(kind == "number"))', numbers, 'pick(kind == "number")')
  put_right("pick(q1, q2)", survey[2:3], "pick(where(c(q1, q2)))")
  put_right('rename(where(starts_with(name, "q"), upper(name)))', setNames(survey, c("id", "Q1", "Q2", "note")), c(
    'rename(where(starts_with(name, "q")), upper(name))', 'rename(where(starts_with(name, "q")), toupper)', 'rename(where(starts_with(name, "q"), toupper))',
    'rename(upper(where(starts_with(name, "q"))))', 'rename(where(starts_with("q"), upper(name)))', 'rename(where(starts_with(name, "q"), \\(x) toupper(x)))'))
  long <- data.frame(id = rep(1:4, each = 2), note = rep(survey$note, each = 2), item = c("q1", "q2"), answer = c(1, 2, NA, NA, 5, NA, NA, 9))
  put_right("lengthen(q1, q2, name = item, value = answer)", long, "lengthen(where(c(q1, q2)), name = item, value = answer)")
  put_right('lengthen(where(starts_with(name, "q")), name = item, value = answer)', long, 'lengthen(where(starts_with("q")), name = item, value = answer)')
  put_right('keep(where_any(starts_with(name, "q"), value > 3))', rows(3, 4), c(
    'keep(any(where(starts_with(name, "q"), value > 3)))', 'keep(any(where(starts_with(name, "q"))) > 3)', 'keep(where(starts_with(name, "q"), value > 3))',
    'keep(where(starts_with(name, "q")) > 3)', 'keep(where_any(where(starts_with(name, "q")), value > 3))', 'keep(where_any(starts_with(name, "q")) > 3)',
    'keep(where_any(starts_with("q"), value > 3))', 'keep(where_any(starts_with(name, "q"), \\(x) x > 3))'))
  put_right('keep(where_every(starts_with(name, "q"), value < 3))', rows(1), c(
    'keep(all(where(starts_with(name, "q"), value < 3)))', 'keep(every(where(starts_with(name, "q"), value < 3)))'))
  put_right('keep(where_any(is_in(name, "q1", "q2"), value > 3))', rows(3, 4), c(
    "keep(where_any(c(q1, q2), value > 3))", "keep(c(q1, q2) > 3)", "keep(any(c(q1, q2) > 3))", "keep(any(q1, q2) > 3)"))
  put_right('keep(where_any(is_in(name, "q1", "q2"), is_missing(value)))', rows(2:4), c("keep(is_missing(c(q1, q2)))", "keep(is.na(c(q1, q2)))"))
  put_right('keep(average(where(is_in(name, "q1", "q2"))) > 3)', rows(3, 4), "keep(average(c(q1, q2)) > 3)")
  put_right('keep(where_every(starts_with(name, "q"), !is_missing(value)))', rows(1), c('drop_missing(where(starts_with(name, "q")))', 'drop_missing(starts_with("q"))'))
  put_right('keep(where_any(kind == "number", value > 3))', rows(3, 4), "keep(value > 3)")
  put_right('add(where(name != "note", value * 2))', data.frame(numbers * 2, note = survey$note), c("add(where(all_but(note), value * 2))", "add(where(-note, value * 2))"))
  put_right('add(where(name != "", to_text(value)))', data.frame(id = as.character(1:4), q1 = c("1", NA, "5", NA), q2 = c("2", NA, NA, "9"), note = survey$note),
            c("add(where(everything(), to_text(value)))", "add(where(TRUE, to_text(value)))"))
  # A `where(is.numeric)` inside dplyr's `across` is dplyr's, and is told as before.
  check_error("dplyr's own `where`", collect(survey |> summarize(across(where(is.numeric), mean))), 'summarize(where(kind == "number", average(value)))')
  # Another library's word across a row, whose line is a part of the step.
  check_error("sum across a row", collect(survey |> add(t = sum(where(starts_with(name, "q"))))), '`add(t = total(where(starts_with(name, "q"))))`')
  check_error("a sort by several", collect(survey |> sort(where(starts_with(name, "q")))), "`sort` takes columns by name, one after another")
})

cat("\nanother package's argument is told with the reader's columns\n")

# Each was told with columns of the manual's (2026-12-26): `sort(price, decreasing = TRUE)` was
# told to write `sort(revenue, desc = TRUE)`.
local({
  orders <- data.frame(id = 1:3, customer = c("Ana", "Ben", "Cem"), day = as.Date("2026-01-01") + 0:2, price = c(3, 1, 2), q1 = 1:3, q2 = 4:6)
  vip <- data.frame(customer = "Ana", level = 1)
  for (case in list(
    list(quote(orders |> sort(customer, price, decreasing = TRUE)), "sort(customer, price, desc = c(customer, price))"),
    list(quote(orders |> sort(price, decreasing = FALSE)), "Smallest first is what `sort` does with nothing said: sort(price)"),
    list(quote(orders |> take(2, with_ties = FALSE)), "Rows level with the last one are left out with nothing said"),
    list(quote(orders |> take_last(2, with_ties = TRUE)), "Rows level with the last one are `ties`: ties = TRUE"),
    # `asc = TRUE` was asked whether `desc` was meant, and `ascending = TRUE` was told `desc = TRUE` (2026-12-28).
    list(quote(orders |> sort(price, asc = TRUE)), "takes no argument called `asc`. Smallest first is what `sort` does with nothing said: sort(price)"),
    list(quote(orders |> sort(customer, price, ascending = TRUE)), "Smallest first is what `sort` does with nothing said: sort(customer, price)"),
    list(quote(orders |> sort(price, asc = FALSE)), "Largest first is `desc`: sort(price, desc = TRUE)"),
    list(quote(orders |> sort(customer, price, ascending = c(TRUE, FALSE))), "Largest first is `desc`: sort(customer, price, desc = price)"),
    list(quote(orders |> sort(customer, asc(price))), "there is no `asc`. Smallest first is what `sort` does with nothing said: sort(customer, price)"),
    list(quote(orders |> sort(desc(customer), asc(price))), "Largest first is `desc`: sort(customer, price, desc = customer)"),
    list(quote(orders |> sort(asc(price * 2))), "|> add(key = price * 2) |> sort(key)"),
    list(quote(orders |> add(r = rank(price, ascending = TRUE))), "Smallest first is what `rank` does with nothing said: rank(price)"),
    list(quote(orders |> add(r = rank(price, ascending = FALSE))), "Largest first is `desc`: rank(price, desc = TRUE)"),
    list(quote(orders |> sort(price, .by_group = TRUE)), "Write the group's column first, in front of `price`"),
    list(quote(orders |> sort(price, .by_group = FALSE)), "The rows are sorted by the columns that it names alone with nothing said"),
    list(quote(orders |> take(1, order_by = c(customer, desc(price)))), "The order goes in a step before it: sort(customer, price, desc = price)"),
    list(quote(orders |> take(prop = 0.1)), "It counts rows, and takes no share of them"),
    list(quote(orders |> widen(names_from = customer, values_from = price, values_fn = mean)), "`widen(name = customer, value = average(price))`"),
    list(quote(orders |> widen(names_from = c(customer, day), values_from = price)), "`widen(name = \"{customer}_{day}\", value = price)`"),
    list(quote(orders |> widen(names_from = customer, values_from = price, values_fill = 0)), "missing = 0. It needs `giving` beside it"),
    list(quote(orders |> lengthen(cols = c(q1, q2), values_to = "score", values_drop_na = TRUE)),
         "In god's words the step is `lengthen(q1, q2, value = score) |> drop_missing(score)`"),
    list(quote(orders |> add_combinations(customer, day, fill = list(price = 0))), "Fill the new rows in the next step: fill_missing(price = 0)"),
    list(quote(orders |> join(vip, by.x = "customer", by.y = "level")), "by = customer == level"),
    list(quote(orders |> join(vip, by = customer, how = "inner")), "unmatched = \"none\""),
    list(quote(orders |> join(vip, by = customer, all = TRUE)), "unmatched = \"both\""),
    list(quote(orders |> join(vip, by = customer, how = "left")), "The rows of this table all stay, which is what `join` does with nothing said"),
    list(quote(orders |> join(vip, by = customer, all.y = TRUE)), "the same join, starting from the other table"),
    list(quote(orders |> keep()), "`keep` takes a question about each row"),
    list(quote(orders |> keep(by = customer)), "`keep` takes a question about each row")
  )) check_error(paste(deparse(case[[1L]]), collapse = " "), collect(eval(case[[1L]])), case[[2L]])
})

cat("\nthe other table, and a column that is the table's own\n")

local({
  orders <- data.frame(id = 1:3, customer = c("Ana", "Ben", "Cem"), day = as.Date("2026-01-01") + 0:2, price = c(3, 1, 2))
  vip <- data.frame(customer = c("Ana", "Cem"), level = 1:2)
  held <- list(orders = orders, vip = vip)
  chosen <- vip |> keep(level > 1)
  # A table that a call or a list gives has no name of its own.
  check("a table out of a list is joined", collect(orders |> join(held$vip, by = customer))$level, c(1L, NA, 2L))
  check("and matched", collect(orders |> keep(matching(held[["vip"]], by = customer)))$id, c(1L, 3L))
  check("and added", nrow(collect(orders |> add_rows(held$orders))), 6L)
  check("and starts a pipeline that joins another", collect(held$orders |> join(held$vip, by = customer))$level, c(1L, NA, 2L))
  check("and is `other_table` in the sentence", format(held$orders |> join(held$vip, by = customer)), "table\n  then join other_table by [customer]")
  check_error("a pipeline there is told to be run first", orders |> join(vip |> keep(level > 1), by = customer),
              "`join` takes a table, and `vip |> keep(level > 1)` is a pipeline. `collect(vip |> keep(level > 1))` runs it and gives its table")
  check_error("one with a name by its name", orders |> keep(matching(chosen, by = customer)),
              "`matching` takes a table, and `chosen` is a pipeline. `collect(chosen)` runs it and gives its table")
  # The short form of the message was given what only the other one uses, and R warned of it beside the refusal.
  check("a long one is told with no warning beside it", tryCatch(
    orders |> join(vip |> keep(level > 1) |> add(next_level = level + 1) |> pick(customer, next_level), by = customer),
    warning = conditionMessage, error = function(e) grepl("this is a pipeline. `collect(...)` around it", conditionMessage(e), fixed = TRUE)), TRUE)
  check("and it answers then", collect(orders |> keep(matching(collect(chosen), by = customer)))$id, 3L)
  check_error("a name in quotes is told to go without them", orders |> join("vip", by = customer), "Write the name of a table with no quotes round it: `vip`")
  check_error("a matrix is told what makes a table of it", orders |> join(as.matrix(vip), by = customer), "`as.data.frame(as.matrix(vip))` makes one of it")

  # `orders$price` in a sentence about `orders` is the column.
  check_error("a column written with its table is told to stand alone", collect(orders |> keep(orders$price > 1)),
              "`orders$price` is a whole column of values. A sentence names the column instead: `keep(price > 1)`")
  check_error("in a group too", orders |> summarize(m = average(price), by = orders$customer), "Name the column alone: `customer`")
  check_error("a column held against itself is said to be", collect(orders |> keep(price > orders$price)),
              "so this holds each value against itself. An answer about all of them, such as the average, is a column first: add(average_price = average(price))")
  itself <- tryCatch(collect(orders |> keep(customer == orders$customer)), error = conditionMessage)
  check("with no average of text", grepl("so this holds each value against itself.\\s*$", itself), TRUE)
  check_error("a set of the column's own values is said to hold every row's", collect(orders |> keep(is_in(customer, orders$customer))),
              "is the column `customer` itself, so it holds the value of every row")
  # **`price[1]` is the column's**, whatever the session holds under that name.
  price <- c(100, 200)
  check_error("a piece of a column is not the session's", collect(orders |> keep(price > price[1])), "square brackets take no part of a column here")
  # R answers what is R's own, before the pipeline.
  check_error("a call that reads nothing from the table is R's to answer", collect(orders |> keep(day > Sys.Date())),
              "so let R answer it first and use the name: `answer <- Sys.Date()`, then `keep(day > answer)`")
  check_error("a whole column is not the engine's memory", collect(orders |> keep(price > max(vip$level))), "so let R answer `max(vip$level)` first")
  # `max(limit, 15)` was told `largest(20)`, a word over the rows of a table, with `15` left out (2026-12-27).
  limit <- 20
  check_error("nor is an answer from values alone a word over the rows", collect(orders |> keep(price > max(limit, 15))),
              "so let R answer `max(limit, 15)` first and use the name: answer <- max(limit, 15), then `keep(price > answer)`")
  # A word with the name of its package in front is the word.
  check("a package's name in front of one of god's words", collect(orders |> add(z = god::round_to(price / 7, 1)))$z, c(0.4, 0.1, 0.3))
  check_error("and in front of another's", collect(orders |> summarize(s = stats::sd(price))), "standard_deviation(price)")
  check_error("where the two are not one function, that is said", collect(orders |> summarize(m = stats::median(price))),
              "`stats::median` is another function than the `median` of the grammar, which stands without a package: `summarize(m = median(price))`")
})

cat("\nwhat a table can hold, and what is said before an answer\n")

local({
  # jsonlite reads a nested object as a column that is itself a table, whose rows kept the order of
  # the table read in while every other column moved (2026-12-26): a wrong answer with no word.
  people <- data.frame(id = 1:4, shop = c("b", "a", "b", "a"), paid = c(10, 20, 30, 40))
  people$buyer <- data.frame(name = c("Ann", "Bob", "Cem", "Dee"), town = c("Ulm", "Bonn", "Kiel", "Jena"))
  shops <- data.frame(shop = c("a", "b"), open = c(9, 10))
  kept <- collect(people |> add(t = total(paid), by = shop) |> join(shops, by = shop) |> keep(paid > 20))
  check("a column that is a table goes with its rows", kept$buyer$name, c("Cem", "Dee"))
  check("in a sort too", collect(people |> sort(paid, desc = TRUE) |> take(2))$buyer$town, c("Jena", "Kiel"))
  # A column with no name at all.
  unnamed <- data.frame(1:3, c("a", "b", "a"), c(10, 20, 30))
  names(unnamed) <- c("id", "shop")
  check("a column with no name is carried", names(collect(unnamed |> sort(id, desc = TRUE))), c("id", "shop", "NA"))
  # A time that R keeps in whole seconds came back with the class of a number. `as.POSIXct` takes a
  # number alone since R 4.3.
  whole <- data.frame(id = 1:3, at = .POSIXct(c(1767225600L, 1767229200L, 1767312000L)))
  stopifnot(is.integer(unclass(whole$at)))
  check("a time kept in whole seconds is a time", format(collect(whole |> take(2))$at, "%H:%M", tz = "UTC"), c("00:00", "01:00"))
  check("and its hour is read", as.integer(collect(whole |> add(h = hour(at)))$h), c(0L, 1L, 0L))
  # The line that has to be written, in full.
  ended <- god:::god_ended("INTERNAL Error: Connection already working on another query")
  check("a session whose DuckDB is over says what to do", grepl("start R again", ended, fixed = TRUE), TRUE)
})

cat("\nmasking is paid for with a message\n")

check_error("sort on something that is not a table names base::sort",
            sort(1:10),
            "base::sort(1:10)")
check_error("add names the column it makes",
            collect(sales |> add(revenue - cost)),
            "`add` needs a name for the column it makes: `add(result = revenue - cost)`")
check_error("pick takes columns, not expressions",
            sales |> pick(revenue + cost),
            "is not a column name")
check_error("a name after all_but is told both ways",
            collect(sales |> pick(all_but(cost), region)),
            "pick(all_but(cost, region))")
check_error("take wants a whole number",
            sales |> take(2.5),
            "take(10)")
check_error("a set that nothing holds is told both ways of writing one",
            sales |> keep(is_in(region, nobody_holds_this)),
            "or name a vector your session holds")
# **The five questions are functions with the column first, as Python writes
# them** (2026-12-22). R wrote three shapes of its own and Python five methods,
# so the two differed in more than how a column is named. R's own words are
# still read, and each pair below is one sentence.
wanted_here <- c("West", "East")
for (pair in list(
  list(quote(is_in(region, "West", "East")), quote(region %in% c("West", "East"))),
  list(quote(is_in(region, wanted_here)), quote(region %in% wanted_here)),
  list(quote(!is_in(region, "West")), quote(!(region %in% "West"))),
  list(quote(!is_in(region, wanted_here, "North")), quote(!(region %in% c(wanted_here, "North")))),
  list(quote(is_missing(cost)), quote(is.na(cost))),
  list(quote(!is_missing(cost)), quote(!is.na(cost))),
  list(quote(starts_with(product, "W")), quote(startsWith(product, "W"))),
  list(quote(!ends_with(product, region)), quote(!endsWith(product, region))),
  list(quote(starts_with(product, "W")), quote(startsWith(prefix = "W", x = product))),
  list(quote(ends_with(product, "t")), quote(endsWith(product, suffix = "t"))),
  list(quote(contains(product, "dge")), quote(grepl("dge", product, fixed = TRUE))),
  list(quote(contains(text = "dge", column = product)), quote(contains(product, "dge")))
)) {
  check(paste(deparse(pair[[1L]]), "is", deparse(pair[[2L]])),
        format(eval(bquote(sales |> keep(.(pair[[1L]]))))), format(eval(bquote(sales |> keep(.(pair[[2L]]))))))
}
for (pair in list(
  list(quote(is_in(name, "region", "cost")), quote(name %in% c("region", "cost"))),
  list(quote(!is_in(name, wanted_here)), quote(!(name %in% wanted_here))),
  list(quote(starts_with(lower(name), "r")), quote(startsWith(tolower(name), "r"))),
  list(quote(ends_with(name, "t") | contains(name, "gio")), quote(endsWith(name, "t") | grepl("gio", name, fixed = TRUE)))
)) {
  check(paste("of a name,", deparse(pair[[1L]]), "is", deparse(pair[[2L]])),
        format(eval(bquote(sales |> pick(where(.(pair[[1L]])))))), format(eval(bquote(sales |> pick(where(.(pair[[2L]])))))))
}
check("and the sentences are the ones they should be",
      format(sales |> keep(!is_in(region, wanted_here, "North") & contains(product, "dge") & !is_missing(cost))),
      "sales\n  then keep where ((([region] is not in {\"West\", \"East\", \"North\"}) and ([product] contains \"dge\")) and ([cost] is not missing))")
check_error("is_in with nothing to look for says so", sales |> keep(is_in(region)),
            "`is_in` takes the column, and then the values to look for: is_in(region, \"West\", \"East\")")
check_error("and a table is told matching", sales |> keep(is_in(region, sales)), "keep(matching(sales, by = region))")
check_error("a question's arguments are named as Python names them", sales |> keep(starts_with(product, x = "W")),
            "`starts_with` takes no argument called `x`. It takes `column`, `text`")
check_error("a question with one argument is shown whole", collect(sales |> keep(contains(product))),
            'this question about text is written `contains(product, "...")`')
# 2026-12-22: the two slips most often made with a condition.
check_error("one = where == was meant is shown the ==",
            sales |> keep(region = "West"),
            '`==` asks whether two values are the same: keep(region == "West")')
check_error("beside another condition, and with several values",
            sales |> keep(revenue > 100, region = c("West", "East")),
            'keep(revenue > 100 & is_in(region, "West", "East"))')
check_error("a misspelled `condition` is still told its own name",
            sales |> keep(conditon = region == "West"), "Did you mean `condition`?")
check_error("text with no quotes is shown them",
            collect(sales |> keep(region == West)),
            'If it is text, write it in quotes: `region == "West"`')

cat("\na pipeline printed in a document is a table, not console text\n")

if (requireNamespace("knitr", quietly = TRUE)) {
  # Registered into knitr's own methods table rather than declared in NAMESPACE,
  # because knitr is suggested and not required. `getS3method` does not consult
  # another package's table, so asking it here reports FALSE on a method that is
  # registered and dispatching. Ask the table.
  check("knit_print is registered with knitr for a pipeline",
        exists("knit_print.god_pipeline",
               envir = get(".__S3MethodsTable__.", envir = asNamespace("knitr")),
               inherits = FALSE),
        TRUE)
  # **Delegating is the assertion, not the format.** The document decides how a
  # table is printed, through `df-print`, and a pipeline that chose for itself
  # would be the one table on the page ignoring the setting. So what is checked
  # is that a pipeline prints exactly as its own table would.
  answer <- sales |> keep(region == "West") |> take(2)
  invisible(capture.output(
    same <- identical(knitr::knit_print(answer), knitr::knit_print(collect(answer)))
  ))
  check("and it prints exactly as the table it returns would", same, TRUE)
} else {
  cat("  note: knitr is not installed, so the document printing is untested\n")
}

cat("\nwhich engine answers\n")

# The order is the contract, and it is the same in Python: GOD_CLI, then a
# source tree's own build, then the bundled copy, then the working directory's
# tree, then the PATH. The second check only means something where a source
# tree exists; under `R CMD check` the installed copy's bundled engine is the
# right answer, so the check is skipped there rather than failed.
tmp_engine <- tempfile()
file.create(tmp_engine)
old_god_cli <- Sys.getenv("GOD_CLI", unset = NA)
Sys.setenv(GOD_CLI = tmp_engine)
check("an explicit GOD_CLI outranks everything", god:::god_binary(), tmp_engine)
if (is.na(old_god_cli)) Sys.unsetenv("GOD_CLI") else Sys.setenv(GOD_CLI = old_god_cli)
if (!is.null(god:::god_walk_up(dirname(god:::god_source_dir())))) {
  check("a source tree's build outranks a bundled copy",
        grepl(file.path("target", "release"), god:::god_binary(), fixed = TRUE),
        TRUE)
} else {
  cat("  ok    (no source tree here; the bundled engine is the right answer)\n")
  passed <- passed + 1
}
unlink(tmp_engine)

# **The engine that `configure` downloads** (2026-12-28). `.prepare` lists it in a copy of the repository, the package
# is taken out of that copy, and `configure` runs there with no Rust to be found, as on a reader's Linux. The address is
# a file's, so this needs no network.
if (.Platform$OS.type == "unix" && dir.exists(pkg_src) && file.exists(".github/engine-sources.sh") &&
    file.exists("target/release/god-cli")) local({
  at <- normalizePath(tempfile("fetch"), mustWork = FALSE)
  dir.create(file.path(at, "tree", "r-pkg", "god"), recursive = TRUE)
  on.exit(unlink(at, recursive = TRUE))
  tree <- file.path(at, "tree")
  for (part in c("Cargo.toml", "Cargo.lock", ".github")) file.copy(part, tree, recursive = TRUE)
  for (crate in c("god-core", "god-cli")) {
    dir.create(file.path(tree, crate))
    file.copy(file.path(crate, c("Cargo.toml", "src")), file.path(tree, crate), recursive = TRUE)
  }
  file.copy(file.path(pkg_src, c(".prepare", "configure", "DESCRIPTION", "tools")), file.path(tree, "r-pkg", "god"), recursive = TRUE)

  # The archive, with the engine as a program and as a library, and the listing that names it.
  packed <- file.path(at, "packed")
  dir.create(packed)
  library <- if (Sys.info()[["sysname"]] == "Darwin") "libgod_engine.dylib" else "libgod_engine.so"
  file.copy(file.path("target/release", c("god-cli", library)), packed, copy.date = TRUE)
  archive <- file.path(at, "engine.tar.gz")
  before <- setwd(packed); utils::tar(archive, c("god-cli", library), compression = "gzip", tar = "internal"); setwd(before)
  tools_of <- new.env()
  sys.source(file.path(pkg_src, "tools/engine.R"), tools_of)
  computer <- strsplit(tools_of$this_computer(), " ")[[1L]]
  sources <- system2("sh", ".github/engine-sources.sh", stdout = TRUE)
  install <- function(sha = tools_of$sha256(archive), of = sources, address = paste0("file://", archive), arch = computer[2L],
                      compiler = TRUE) {
    listing <- file.path(at, "Artifacts.toml")
    writeLines(c(paste("# Built from the sources", of), "", "[[god_engine]]", sprintf('arch = "%s"', arch), sprintf('os = "%s"', computer[1L]),
                 "    [[god_engine.download]]", sprintf('    url = "%s"', address), sprintf('    sha256 = "%s"', sha)), listing)
    alone <- file.path(at, "alone")
    unlink(alone, recursive = TRUE)
    said <- system(sprintf("cd %s && sh .prepare %s 2>&1", shQuote(file.path(tree, "r-pkg", "god")), shQuote(listing)), intern = TRUE)
    dir.create(alone)
    file.copy(file.path(tree, "r-pkg", "god"), alone, recursive = TRUE)
    # `/usr/bin` can have a Rust of its own, so a case that is to fail names one that is too old for the build.
    writeLines(c("#!/bin/sh", "echo 'cargo 1.10.0'"), file.path(alone, "cargo"))
    # A Mac without its command line tools has a `clang` that says this and stops.
    if (!compiler) for (cc in c("cc", "clang", "gcc")) {
      writeLines(c("#!/bin/sh", "echo 'xcrun: error: invalid active developer path' >&2", "exit 1"), file.path(alone, cc))
      Sys.chmod(file.path(alone, cc), "755")
    }
    Sys.chmod(file.path(alone, "cargo"), "755")
    said <- c(said, suppressWarnings(system(sprintf(
      "cd %s && env -u GOD_CLI HOME=%s PATH=%s:/usr/bin:/bin:/usr/sbin:/sbin R_HOME=%s sh ./configure 2>&1",
      shQuote(file.path(alone, "god")), shQuote(alone), shQuote(alone), shQuote(R.home())), intern = TRUE)))
    list(said = paste(said, collapse = " "), files = base::sort(list.files(file.path(alone, "god", "inst", "bin"))),
         left = file.exists(file.path(alone, "god", "tools", "fetched")))
  }
  good <- install()
  check("an install with no Rust downloads its engine, as a program and as a library", good$files, base::sort(c("god-cli", library)))
  check("and leaves nothing of the download behind", good$left, FALSE)
  wrong <- install(sha = strrep("0", 64L))
  check("a file that is not the right one is not used", wrong$files, character())
  check("and the reader is told so", grepl("is not the one it should be, so it was not used", wrong$said, fixed = TRUE), TRUE)
  gone <- install(address = paste0("file://", archive, ".gone"))
  check("a file that is not there is told of too", c(length(gone$files), grepl("It could not be downloaded", gone$said, fixed = TRUE)), c(0, 1))
  other <- install(arch = "vax")
  check("and so is a kind of computer that has none", grepl("none ready-made for this kind of computer", other$said, fixed = TRUE), TRUE)
  bare <- install(compiler = FALSE)
  check("a computer with no C compiler is told what to install, before anything is downloaded",
        c(length(bare$files), grepl("R needs a C compiler to install this package", bare$said, fixed = TRUE),
          grepl("xcode-select --install", bare$said, fixed = TRUE), grepl("downloading", bare$said, fixed = TRUE)), c(0, 1, 1, 0))
  older <- install(of = strrep("0", 64L))
  check("an engine of other sources is never offered", c(length(older$files), grepl("no engine of these sources to download", older$said, fixed = TRUE),
                                                          grepl("downloading", older$said, fixed = TRUE)), c(0, 1, 0))
})

# knitr stays optional: `.onLoad` registers `knit_print` only where knitr
# exists, and an `S3method(knit_print, ...)` line in NAMESPACE would make it a
# load-time dependency. A default `roxygenise()` once nearly wrote that line,
# from a stray `@export` tag that is deleted now; this pins the door shut.
check("NAMESPACE never registers knit_print",
      any(grepl("knit_print",
                readLines(system.file("NAMESPACE", package = "god")))), FALSE)

cat("\nthe book is held to the grammar it documents\n")

# Sourced rather than restated, so there is one copy of each rule. Both guards
# `stop()` when they find something, which is right when they are run alone and
# wrong here, so each is caught and counted like any other check.
book_guard <- function(label, file, name) {
  if (!file.exists(file)) {
    cat(sprintf("  skip  %s (not run from the repository root)\n", label))
    return(invisible(NULL))
  }
  # Its own environment, so the guard's helpers cannot collide with anything
  # here. Sourcing from inside a function also leaves `sys.nframe()` above zero,
  # which is what stops each file's standalone runner from firing twice.
  env <- new.env(parent = globalenv())
  source(file, local = env)
  # **`capture.output` wraps the `tryCatch`, not the other way round.** Wrapped
  # the other way an error unwinds through `capture.output`, which discards
  # everything the guard printed on its way down, so a failure arrives as its
  # one-line condition and nothing else. Every guard here names the chunk, the
  # file and the line in that discarded text. Locally it costs nothing, because
  # you rerun the guard on its own; in CI there is no second run, and a red job
  # said only "1 chunk(s) wrong" across a book of 51 files.
  outcome <- NULL
  said <- capture.output(
    outcome <- tryCatch({ get(name, envir = env)("book"); NULL },
                        error = function(e) conditionMessage(e))
  )
  if (is.null(outcome)) {
    passed <<- passed + 1
    cat(sprintf("  ok    %s\n", label))
  } else {
    failed <<- failed + 1
    cat(sprintf("  FAIL  %s\n        %s\n", label, outcome))
    for (line in said) cat("        ", line, "\n", sep = "")
  }
}

book_guard("every pipeline the book shows, the grammar reads",
           "book/check_grammar.R", "check_grammar")
book_guard("the book's voice is consistent",
           "book/check_prose.R", "check_prose")
# **The manual documenting the whole grammar is a test, not a hope.** When the
# book was split into chapters, several words turned out to be demonstrated
# nowhere. Prose can name a verb and still build clean, and a grammar can grow a
# word without any page mentioning it.
book_guard("every word the grammar has, the book demonstrates",
           "book/check_vocabulary.R", "check_vocabulary")
# **A count is a copy of the vocabulary written where nothing reads it.** The
# check above proves every word is demonstrated; it cannot see a sentence that
# says how many there are. "The ten aggregations" sat beside an eleven-word
# vocabulary in two files, and "four conversions that say what they give" outlived
# `to_whole` by weeks, with every guard green throughout.
book_guard("every count the engine can check, the book gets right",
           "book/check_counts.R", "check_counts")
# **`error: true` tolerates an error; it never asserts one.** So a chunk the book
# presents as a refusal can quietly stop refusing, render a table, and the build
# still exits 0. A pipeline is lazy, so this one has to force each chunk or it
# would report every refusal as passing while testing none.
#
# **And it runs with the network unplugged, because it is the guard that once
# needed one.** It evaluated the book's setup from the repository root, where
# `god_table` finds no `data/` and fetches the published copy, so it failed on
# a laptop with no connection and graded the site rather than the tree on one
# with a connection. For the length of the call every proxy variable points at
# a port nobody answers, so a fetch fails at once, here, instead of passing.
without_network <- function(expr) {
  vars <- c("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY",
            "no_proxy", "NO_PROXY")
  was <- Sys.getenv(vars, unset = NA)
  on.exit(for (v in vars) {
    if (is.na(was[[v]])) Sys.unsetenv(v) else do.call(Sys.setenv, as.list(was[v]))
  })
  Sys.unsetenv(c("no_proxy", "NO_PROXY"))
  dead <- "http://127.0.0.1:9"
  Sys.setenv(http_proxy = dead, https_proxy = dead, HTTP_PROXY = dead,
             HTTPS_PROXY = dead)
  expr
}
without_network(
  book_guard("every refusal the book shows, the grammar makes, with no network",
             "book/check_refusals.R", "check_refusals")
)
# **A table that could not be read is not a refusal.** A chunk that loads its
# table inside `error: true` tolerates a missing CSV exactly as it tolerates the
# grammar saying no, and the guard counted both as refusals. So it is handed two
# pages built for it, offline: one whose refusal is the grammar's, which must
# pass, and one whose table exists nowhere, which must not.
# What a page built for a guard needs before it can have a Julia example, or `NULL`
# where there is no Julia to run one.
julia_setup <- if (file.exists("book/julia.R")) local({
  source("book/julia.R", local = TRUE)
  if (!is.null(god_julia_program())) c(
    "```{r}", sprintf("find_up <- function(target) file.path(%s, target)", encodeString(normalizePath("."), quote = '"')),
    'source(find_up("book/julia.R"), local = TRUE)', "```"
  )
})
if (file.exists("book/check_refusals.R")) local({
  guard <- new.env(parent = globalenv())
  source("book/check_refusals.R", local = guard)
  page <- function(lines, julia = NULL) {
    book <- tempfile("refusal-book-")
    dir.create(book)
    writeLines(if (length(julia)) julia_setup else c("```{r}", "invisible(NULL)", "```"),
               file.path(book, "_setup.qmd"))
    writeLines(c("```{r}", "#| error: true", lines, "```",
                 if (length(julia)) c("```{julia}", "#| error: true", julia, "```")),
               file.path(book, "page.qmd"))
    without_network(tryCatch({
      capture.output(get("check_refusals", envir = guard)(book))
      "it passed"
    }, error = function(e) conditionMessage(e)))
  }
  check("the refusal guard passes a page whose refusal is the grammar's",
        page(c("tiny <- data.frame(x = 1)", 'tiny |> keep(x > "a") |> collect()')),
        "it passed")
  check("and fails a page whose table could not be read",
        page(c('gone <- god_table("no-such-table")', "gone |> take(1) |> collect()")),
        "check_refusals: 1 chunk(s) wrong")
  # The same question in Julia: a refusal passes, and an answer or an error of
  # Julia's own does not.
  if (length(julia_setup)) {
    refuses <- c("tiny <- data.frame(x = 1)", 'tiny |> keep(x > "a") |> collect()')
    check("and the same for a Julia tab",
          c(page(refuses, 'DataFrame(x = 1) |> keep(col.x > "a")'),
            page(refuses, c("DataFrame(x = 1) |> keep(col.x > 0)", "nowhere"))),
          c("it passed", "check_refusals: 1 chunk(s) wrong"))
  }
})
book_guard("every tabset holds one sentence in every language",
           "book/check_tabs.R", "check_tabs")
# Handed a page with a Julia tab that is right, and four where it is not: a
# refusal that Julia does not show, a tab in the wrong place, an empty one, and none.
if (file.exists("book/check_tabs.R")) local({
  guard <- new.env(parent = globalenv())
  source("book/check_tabs.R", local = guard)
  tab <- function(label, chunk) c(paste("###", label), "", chunk, "")
  chunk <- function(...) c(sprintf("```{%s}", c(...)[1]), c(...)[-1], "```")
  r <- tab("R", chunk("r", "#| error: true", "1"))
  python <- tab("Python", chunk("python", "try:", "    1", "except GodError as refusal:", "    print(refusal)"))
  page <- function(...) {
    book <- tempfile("tabs-book-")
    dir.create(book)
    writeLines(c("::: {.panel-tabset}", "", ..., ":::"), file.path(book, "page.qmd"))
    tryCatch({
      capture.output(get("check_tabs", envir = guard)(book))
      "it passed"
    }, error = function(e) conditionMessage(e))
  }
  refuses <- tab("Julia", chunk("julia", "#| error: true", "1"))
  check("the tab guard passes a Julia tab that is the third of three",
        page(r, python, refuses), "it passed")
  check("and fails one that answers where the others refuse, one out of place, an empty one, and none",
        c(page(r, python, tab("Julia", chunk("julia", "1"))), page(r, refuses, python),
          page(r, python, tab("Julia", NULL)), page(r, python)),
        rep("check_tabs: 1 tabset defect(s)", 4))
})
# **And every tab of one example answers with one table, in one order.** The
# book promises it; until this guard nothing kept the promise, and the
# published page on joins showed different rows in its R and Python tabs. It
# runs the Python tabs, so it needs the book's virtualenv and skips without one.
book_guard("every tab of an example answers with the same table",
           "book/check_agreement.R", "check_agreement")
# It is handed two pages built for it: one whose tabs agree, which must pass,
# and one whose tabs hold the same rows in a different order, which must not.
#
# **The guard is asked whether it can run, rather than this file asking for
# its Python bridge by name.** `R CMD check` reads every package a test names
# and warns when `DESCRIPTION` does not declare it, and the bridge is the book's
# dependency, never the package's. Named here, it warned on all seven binary
# targets of 0.2.3 on the package farm, from code an installed check never
# reaches.
if (file.exists("book/check_agreement.R")) local({
  guard <- new.env(parent = globalenv())
  source("book/check_agreement.R", local = guard)
  if (!get("agreement_can_run", envir = guard)("book")) return(invisible(NULL))
  page <- function(python_rows, run_tab = NULL, julia_rows = NULL) {
    book <- tempfile("agreement-book-")
    dir.create(book)
    file.symlink(normalizePath("book/.venv"), file.path(book, ".venv"))
    writeLines(c("```{python}",
                 sprintf("import sys; sys.path.insert(0, %s)",
                         shQuote(normalizePath("py-pkg/god"), type = "sh")),
                 "import pandas as pd", "from god import *",
                 "two = pd.DataFrame({'x': [1, 2]})", "```", "",
                 "```{r}", "two <- data.frame(x = c(1, 2))", "```", "",
                 if (length(julia_rows)) julia_setup),
               file.path(book, "_setup.qmd"))
    writeLines(c("::: {.panel-tabset}", "",
                 if (length(run_tab)) c("### run", "", "```{r}", run_tab, "```", ""),
                 "### R", "", "```{r}",
                 "data.frame(x = c(1, 2))", "```", "", "### Python", "",
                 "```{python}", sprintf("pd.DataFrame({'x': %s})", python_rows),
                 "```", "",
                 if (length(julia_rows)) c("### Julia", "", "```{julia}",
                                           sprintf("DataFrame(x = %s)", julia_rows), "```", ""),
                 ":::"),
               file.path(book, "page.qmd"))
    tryCatch({
      capture.output(get("check_agreement", envir = guard)(book))
      "it passed"
    }, error = function(e) conditionMessage(e))
  }
  check("the tab guard passes a page whose tabs agree", page("[1, 2]"), "it passed")
  check("and fails one whose tabs hold the same rows in another order",
        page("[2, 1]"), "check_agreement: 1 disagreement(s), 0 tab(s) that would not run")
  if (length(julia_setup)) {
    check("and the same for a Julia tab",
          c(page("[1, 2]", julia_rows = "[1, 2]"), page("[1, 2]", julia_rows = "[2, 1]")),
          c("it passed", "check_agreement: 1 disagreement(s), 0 tab(s) that would not run"))
  }
  # **A `run` tab is run from Python too** (2026-12-23). The book says the call
  # works in both languages, so one only R can read fails, and so does a table
  # loaded inside it with R's `<-`, which four tabs did.
  check("a run tab on one line is read by Python as printed",
        page("[1, 2]", "run('two then sort [x]')"), "it passed")
  check("one over several lines is read with three quotes",
        page("[1, 2]", c("run('", "  two", "    then sort [x]", "')")), "it passed")
  check("one only R can read fails",
        page("[1, 2]", c("pair <- two", "run('pair then sort [x]')")),
        "check_agreement: 0 disagreement(s), 1 tab(s) that would not run")
})
book_guard("every verb chapter follows the template",
           "book/check_template.R", "check_template")
book_guard("every link into the book says what it leads to",
           "book/check_links.R", "check_links")
book_guard("the book keeps the rules it states",
           "book/check_promises.R", "check_promises")
book_guard("every page shows a table before an example reads it",
           "book/check_peeks.R", "check_peeks")
# **The only guard that reads the render rather than the source.** Every other
# one reads `.qmd`, so the defects pandoc and Quarto introduce on the way out
# were caught by the publishing workflow alone, which is the far side of the
# push that publishes them. It skips, loudly, where there is no render or where
# the render is older than the sources, because grading a stale one is grading a
# book nobody has.
book_guard("the rendered book carries no defect its sources hide",
           "book/check_render.R", "check_render")

# **A guard nobody runs is worse than no guard, because it reads as coverage.**
# `check_vocabulary.R` sat on disk, complete and invoked by nothing, and looked
# exactly like coverage until a survey caught it. So the checkers are
# themselves checked: every `book/check_*` file has to be named by one of the
# two suites, which are the places a guard is actually run from.
if (dir.exists("book")) {
  checkers <- list.files("book", pattern = "^check_.*[.](R|py)$")
  suites <- c(readLines("r-pkg/god/tests/test_basic.R", warn = FALSE),
              readLines("py-pkg/god/tests/test_basic.py", warn = FALSE))
  orphaned <- Filter(function(f) !any(grepl(f, suites, fixed = TRUE)), checkers)
  check("no book guard sits unwired", orphaned, character(0))
} else {
  cat("  skip  no book guard sits unwired (not run from the repository root)\n")
}

# **Every exported name has a help page, and this exists because three did
# not.** `?add_combinations`, `?show_steps` and `?format.god_steps` all failed
# on an installed copy: the roxygen comment was written in the same change as
# the verb, `NAMESPACE` was edited by hand, and `man/` is *generated*, so
# nothing regenerated it and nothing noticed. Every other check in this project
# holds one copy of a fact against another; this is the copy that had none.
#
# The failure is invisible from the source tree. `pkgload::load_all` needs no
# `.Rd` at all, so the whole suite, the whole book and every parity harness run
# green over a verb a user cannot look up.
if (file.exists("r-pkg/god/NAMESPACE")) {
  exported <- sub("^export\\((.*)\\)$", "\\1",
                  grep("^export\\(", readLines("r-pkg/god/NAMESPACE", warn = FALSE),
                       value = TRUE))
  # An S3 method is documented under the generic it belongs to rather than
  # under its own name, so those are asked for by the file roxygen writes.
  methods <- sub("^S3method\\((.*),(.*)\\)$", "\\1.\\2",
                 grep("^S3method\\(", readLines("r-pkg/god/NAMESPACE", warn = FALSE),
                      value = TRUE))
  documented <- sub("[.]Rd$", "", list.files("r-pkg/god/man", pattern = "[.]Rd$"))
  # A page may document several names through `@rdname`, so the alias is what
  # settles it rather than the filename.
  aliases <- unlist(lapply(
    list.files("r-pkg/god/man", pattern = "[.]Rd$", full.names = TRUE),
    function(f) sub("^\\\\alias\\{(.*)\\}$", "\\1",
                    grep("^\\\\alias\\{", readLines(f, warn = FALSE), value = TRUE))))
  undocumented <- setdiff(exported, union(documented, aliases))
  check("every exported name has a help page", undocumented, character(0))
  # **And so has every word that stands inside a sentence** (2026-12-27). `?average` opened nothing, because
  # god reads the word and R has no function of that name to document. The engine says which words
  # there are; the ones that only R's half writes are named here.
  told <- unlist(strsplit(god:::god_call("--vocabulary", ""), "\n", fixed = TRUE))
  inside <- c(sub("^(aggregate|window|scalar)\t", "", grep("^(aggregate|window|scalar)\t", told, value = TRUE)),
              "when", "look_up", "is_missing", "is_in", "matching", "starts_with", "ends_with", "contains", "all_but",
              "where", "where_any", "where_every", "name", "value", "kind", "god")
  check("and every word inside a sentence has one", setdiff(inside, aliases), character(0))

  # **And every page's example is run**, which is the half that decides whether
  # the page is worth having. `R CMD check` runs `\examples{}` and CI does not
  # run `R CMD check`, so without this the examples are read and never executed
  # — the exact shape of defect the book's live chunks exist to refuse.
  #
  # `\dontrun{}` is honored rather than stripped: `use_engine`'s example opens
  # a connection and `god_table`'s reaches the network, and a suite has to pass
  # on a laptop with neither.
  ran <- 0L
  broke <- character()
  for (page in list.files("r-pkg/god/man", pattern = "[.]Rd$", full.names = TRUE)) {
    parsed <- tools::parse_Rd(page)
    code <- character()
    for (piece in parsed) {
      if (identical(attr(piece, "Rd_tag"), "\\examples")) {
        code <- c(code, paste(
          vapply(piece, function(x)
            if (identical(attr(x, "Rd_tag"), "\\dontrun")) "" else paste(unlist(x), collapse = ""),
            character(1)),
          collapse = ""))
      }
    }
    code <- paste(code, collapse = "\n")
    if (!nzchar(trimws(code))) next
    # **The `#>` lines are compared, not decorated.** An example that shows an
    # answer is making a claim about what the engine returns today, and a claim
    # nothing checks is the species of defect every guard here exists for. This
    # is R's half of what doctest does on the Python side, and the two pages
    # show the same table so a drift on either side is visible on both.
    outcome <- tryCatch({
      env <- new.env(parent = globalenv())
      parsed <- parse(text = code, keep.source = TRUE)
      claimed <- sub("^#> ?", "", grep("^#>", strsplit(code, "\n")[[1]], value = TRUE))
      shown <- character()
      for (k in seq_along(parsed)) {
        # `capture.output` wraps the evaluation, not only the printing, so a
        # statement that writes with `cat` is caught too. Without that,
        # `god_sql`'s example printed a query into the middle of this suite's
        # own output and nothing compared it.
        shown <- c(shown, capture.output({
          result <- withVisible(eval(parsed[[k]], env))
          if (result$visible) print(result$value)
        }))
      }
      if (length(claimed) && !identical(trimws(claimed), trimws(shown))) {
        sprintf("the answer it shows is not the answer it gives\n        shows: %s\n        gives: %s",
                paste(claimed, collapse = " | "), paste(shown, collapse = " | "))
      } else "ok"
    }, error = function(e) conditionMessage(e))
    if (identical(outcome, "ok")) ran <- ran + 1L
    else broke <- c(broke, sprintf("%s: %s", basename(page), outcome))
  }
  check("every example on every help page runs", broke, character(0))
  cat(sprintf("        (%d pages' examples run)\n", ran))
  # **The README is the package's front page on R-universe, and all of its R runs**: the
  # example with its answer, the line of plain text, and the message it quotes. GitHub's
  # page has the same R code. Python's suite holds the pages to one text.
  local({
    page <- paste(readLines("r-pkg/god/README.md", encoding = "UTF-8"), collapse = "\n")
    blocks <- regmatches(page, gregexpr("(?s)(?<=```r\n).*?(?=```)", page, perl = TRUE))[[1L]]
    plain <- regmatches(page, regexpr("(?s)(?<=```\n)run\\(.*?(?=```)", page, perl = TRUE))
    home <- setwd("book")
    on.exit(setwd(home))
    env <- new.env(parent = globalenv())
    answer <- as.data.frame(collect(eval(parse(text = blocks[[1L]]), env)))
    rows <- regmatches(page, gregexpr("(?m)^  \\w+ +\\d+$", page, perl = TRUE))[[1L]]
    check("the README's answer is the one it gives", trimws(gsub(" +", " ", rows)), paste(answer$product, answer$total_margin))
    check("and its line of plain text answers", nrow(eval(parse(text = plain), env)), 3L)
    check_error("and the message it quotes is the one god gives", collect(env$sales |> keep(reveune > 100)),
                sub('(?s).*god says: "([^"]+)".*', "\\1", page, perl = TRUE))
  })
  # The other direction: a page for something no longer exported is a help
  # topic pointing at a function an installed copy does not have.
  stale <- setdiff(documented, c(exported, methods, aliases, "figures"))
  check("no help page survives the thing it documented", stale, character(0))
} else {
  cat("  skip  every exported name has a help page (not run from the repository root)\n")
}

cat("\nthe guard can fail\n")
local({
  before <- failed
  check("a deliberately wrong expectation fails", 1 + 1, 3)
  if (failed == before) {
    cat("  FAIL  the checker cannot fail, so nothing above is evidence\n")
    failed <<- failed + 1
  } else {
    # Undo the deliberate failure; it was the point.
    failed <<- before
    passed <<- passed + 1
    cat("  ok    (the failure above was deliberate, and the checker caught it)\n")
  }
})

cat("\nthe package is portable, which R CMD check reads narrowly\n")

# **A second function of one name hides the first**, and R says nothing of it (2026-12-27).
check("DuckDB's own labels, which it writes where rlang is not installed, are not shown",
      c(god:::god_refusal_inside("rapi_execute: Conversion Error: too large (error_type: CONVERSION)"),
        god:::god_refusal_inside("rapi_execute: Invalid Input Error: illegal: `to_number(t)` met \"x\" (error_type: INVALID_INPUT)")),
      c("\nDuckDB stopped the query as it ran: Conversion Error: too large", "\nillegal: `to_number(t)` met \"x\""))
if (file.exists("r-pkg/god/R")) local({
  named <- function(e) if (is.call(e) && identical(e[[1L]], as.name("<-")) && is.symbol(e[[2L]])) as.character(e[[2L]])
  defined <- unlist(lapply(list.files("r-pkg/god/R", "[.]R$", full.names = TRUE), function(file) lapply(as.list(parse(file)), named)))
  check("no name in the package is defined twice", c(length(defined) > 100L, defined[duplicated(defined)]), "TRUE")
})

# **`R CMD check` refuses a non-ASCII character in R code and lets one pass in a
# comment**, and that distinction is the whole of this test. The sources are full
# of em dashes, all of them in comments, and none is a problem. One in a *string*
# is, and on 2026-08-19 there was one: a `god_table` refusal added two days
# earlier said "not a path and not a file name" with an em dash in it, and the
# package farm turned seven of its nine targets amber on the public package page.
#
# **The farm is the only thing that was checking, and it checks after the push.**
# By the time the card says WARNING the code is already published, so this asks
# the question here instead. It is also cheaper than it looks: the answer is a
# grep once the comments are gone.
#
# Comments are stripped by shape rather than parsed, which is approximate in one
# direction only — a `#` inside a string would hide the rest of that line from
# this check. That is the safe direction: it can miss, and it cannot cry wolf,
# and `R CMD check` on the farm remains the authority behind it.
local({
  offenders <- character()
  for (f in list.files(file.path(pkg_src, "R"), pattern = "[.]R$", full.names = TRUE)) {
    if (!file.exists(f)) next
    src <- readLines(f, warn = FALSE)
    bare <- sub("^[[:space:]]*#.*$", "", src)
    bare <- sub("[[:space:]]#[^\"']*$", "", bare)
    hit <- which(grepl("[^\001-\177]", bare))
    for (h in hit) {
      offenders <- c(offenders, sprintf("%s:%d %s", basename(f), h,
                                        substr(trimws(bare[h]), 1, 50)))
    }
  }
  check("no R source has a non-ASCII character outside a comment",
        offenders, character())
})

cat("\nrunning somewhere other than this machine\n")

# **A warehouse table is not a local variable and never will be.** Given a
# connection, god asks it for the table's columns instead of looking in the
# caller's scope, and asks for no rows: the shape is all the grammar needs, and
# fetching the table in order to describe it is the one thing this design avoids.
# Checked with duckdb because it is the connection this suite already has; a
# sparklyr or odbc handle takes the same path.
local({
  con <- DBI::dbConnect(duckdb::duckdb())
  on.exit({ use_engine(); DBI::dbDisconnect(con, shutdown = TRUE) }, add = TRUE)
  DBI::dbExecute(con, "CREATE SCHEMA sch")
  DBI::dbExecute(con, "CREATE TABLE sch.orders (product VARCHAR, revenue DOUBLE)")
  DBI::dbExecute(con, "INSERT INTO sch.orders VALUES ('Widget', 100), ('Gadget', 300)")

  use_engine(con, "sql")
  answer <- run("sch.orders then sort [revenue] descending then take 1")
  check("a table named in parts is found in the engine", answer$product, "Gadget")
  check("and it is described without fetching it",      nrow(answer), 1L)

  # **And the other table in a join can be named in parts too.** The query
  # reached its columns through a star qualified by the name in parts,
  # `"sch"."products".*`, which DuckDB will not parse, so the join a page says
  # is allowed never ran.
  DBI::dbExecute(con, "CREATE TABLE sch.products (product VARCHAR, maker VARCHAR)")
  DBI::dbExecute(con, "INSERT INTO sch.products VALUES ('Widget', 'Acme')")
  joined <- tryCatch(
    run("sch.orders then join sch.products by [product] then sort [product]"),
    error = function(e) conditionMessage(e))
  check("a table named in parts can be joined",
        if (is.data.frame(joined)) joined$maker else joined, c(NA, "Acme"))

  use_engine()
  sales_here <- data.frame(region = "West", revenue = 10)
  check("and the engine here takes over again",
        nrow(run("sales_here then take 1")), 1L)
})

# **The tables decide where a sentence runs, and a connection in use does not.**
# Every sentence went to the connection until 2026-12-23. A local `orders` was
# answered with the rows of the database's own `orders`, and nothing said so.
local({
  con <- DBI::dbConnect(duckdb::duckdb())
  on.exit({ use_engine(); DBI::dbDisconnect(con, shutdown = TRUE) }, add = TRUE)
  DBI::dbExecute(con, "CREATE TABLE orders AS SELECT 'there' AS place, 1 AS id")
  DBI::dbExecute(con, "CREATE TABLE only_there AS SELECT 'there' AS place, 1 AS id, true AS paid")
  orders <- data.frame(place = "here", id = 1)
  people <- data.frame(id = 1, person = "Ada")
  use_engine(con)

  check("a verb on a table here is answered from here, with a connection in use",
        collect(orders |> take(1))$place, "here")
  check("and so is `run` when the table is handed over",
        run("orders then take 1", orders = orders)$place, "here")
  check("a table only here is found, and runs here", run("people then take 1")$person, "Ada")
  check("a table only there is found, and runs there", run("only_there then take 1")$place, "there")
  check("a name in parts is the connection's", run("main.orders then take 1")$place, "there")
  check_error("a bare name in both places is refused",
              run("orders then take 1"), "is a table here and a table in the connection")
  check("a yes or no column there is described as one",
        nrow(run("only_there then keep where [paid]")), 1L)

  check_error("a table here and a table there are never read together",
              run("only_there then join people by [id]"), "Bring them to the same place first")
  check_error("in either order",
              run("people then join only_there by [id]"), "Bring them to the same place first")
  check("writing the mixed sentence out reads no rows, so it is allowed",
        inherits(try(show_as("only_there then join people by [id]", "sql"), silent = TRUE), "try-error"), FALSE)

  brought <- run("only_there then keep where [paid]")
  check("one brought here joins here, with nothing switched",
        collect(brought |> join(people, by = id))$person, "Ada")
  DBI::dbWriteTable(con, "people_there", people)
  check("and one put there joins there",
        run("only_there then join people_there by [id]")$person, "Ada")

  check_error("a table in neither place says what the connection said",
              run("nowhere then take 1"), "no such table here or in the connection, which said: Catalog Error")
})

# **A name is quoted the way its connection quotes one.** Spark reads double
# quotes as text and refuses the query, so R found no table there at all. The
# connection here keeps what it was asked and refuses what Spark would.
local({
  asked <- character()
  setClass("god_test_spark", contains = getClass("DBIConnection", where = asNamespace("DBI")),
           where = environment())
  setMethod(getGeneric("dbGetQuery", package = "DBI"), signature("god_test_spark", "character"),
            function(conn, statement, ...) {
              asked <<- c(asked, statement)
              if (grepl("\"", statement, fixed = TRUE)) stop("[PARSE_SYNTAX_ERROR]")
              data.frame(region = "West", revenue = 10)
            }, where = environment())
  on.exit(use_engine(), add = TRUE)
  use_engine(new(getClass("god_test_spark", where = environment())), dialect = "spark")
  answer <- tryCatch(run("main.sales.orders then take 1"), error = function(e) conditionMessage(e))
  check("a table in Spark is found from R", if (is.data.frame(answer)) answer$region else answer, "West")
  check("by its name in Spark's quotes", asked[1L], "SELECT * FROM `main`.`sales`.`orders` WHERE 1 = 0")
})

# **What a connection says, and what it answers, as god gives them**
# (2026-12-23). These are the words a Databricks warehouse sent through `odbc`
# and through `brickster`, and R's packages wrap them to the console's width
# unless they are asked not to.
local({
  spoken <- god:::god_said
  check("the fault is what follows Java's names for it",
        spoken(paste0("! ODBC failed with error 00000 from [Databricks][Hardy][TABLE_OR_VIEW_NOT_FOUND].\n",
                      "\u2716 (80) Error message from server: org.apache.hive.service.cli.HiveSQLException: Error running query: ",
                      "org.apache.spark.sql.catalyst.ExtendedAnalysisException: The table or view `a`.`b` cannot be found.\n",
                      "\u2022 Search path: [`system`.`builtin`]."), NULL),
        "The table or view `a`.`b` cannot be found.")
  check("and the advice after it is left out",
        spoken("[TABLE_OR_VIEW_NOT_FOUND] The table or view `a`.`b` cannot be found. Search path: [`x`]. SQLSTATE: 42P01; line 1", NULL),
        "[TABLE_OR_VIEW_NOT_FOUND] The table or view `a`.`b` cannot be found.")

  width <- NULL
  setClass("DatabricksConnection", contains = getClass("DBIConnection", where = asNamespace("DBI")),
           where = environment())
  setMethod(getGeneric("dbGetQuery", package = "DBI"), signature("DatabricksConnection", "character"),
            function(conn, statement, ...) {
              width <<- c(width, getOption("cli.condition_width"))
              at <- as.POSIXct("2026-01-03 14:30:15", tz = "Etc/UTC")
              structure(list(at = at), class = c("tbl_df", "tbl", "data.frame"), row.names = 1L)
            }, where = environment())
  on.exit(use_engine(), add = TRUE)
  con <- new(getClass("DatabricksConnection", where = environment()))
  check_error("a connection made by `brickster` is known", use_engine(con), "this connection is to Databricks, so say which SQL")
  use_engine(con, dialect = "spark")
  before <- getOption("cli.condition_width")
  answer <- run("shop.orders then take 1")
  check("an answer is a plain data frame, whatever the connection makes", class(answer), "data.frame")
  check("and its times are in UTC by that name", attr(answer$at, "tzone"), "UTC")
  check("an error is asked for unwrapped, for the table and for the query", width, c(Inf, Inf))
  check("and the reader's own width is put back", getOption("cli.condition_width"), before)
})

# The check against a warehouse, started without one to ask, so that it cannot
# stop working unseen. `parity/warehouse.py` did for twelve weeks.
if (file.exists("parity/warehouse.R")) {
  told <- suppressWarnings(system2(file.path(R.home("bin"), "Rscript"), "parity/warehouse.R",
                                   stdout = TRUE, stderr = TRUE, env = "DATABRICKS_TOKEN="))
  check("the check against a warehouse starts", is.null(attr(told, "status")), TRUE)
}

# **DuckDB before 2.0 is refused** (2026-12-23), in the words Python uses. R asks for the
# version when it installs god, and not when it loads it.
for (version in c("2.0.0", "2.1.0.9000", "10.0.1")) {
  check(paste("DuckDB", version, "is one god runs on"), god:::god_check_duckdb(version), NULL)
}
check_error("DuckDB 1.5.5 is told of, with what to run", god:::god_check_duckdb("1.5.5"),
            "god needs DuckDB 2.0 or later, and this R has 1.5.5. Run `install.packages(\"duckdb\", repos = \"https://packagemanager.posit.co/cran/latest")
check_error("and on Linux from the address that has it ready-built there", god:::god_check_duckdb("1.5.5", "Linux"),
            paste0("cran/latest/bin/linux/manylinux_2_28-", R.version$arch, "/", R.version$major, ".", sub("[.].*", "", R.version$minor), "\")`, and then"))

# **A table in the connection starts a sentence as a data frame does**
# (2026-12-23). The Python suite asks the same of it.
local({
  con <- DBI::dbConnect(duckdb::duckdb())
  on.exit({ use_engine(); DBI::dbDisconnect(con, shutdown = TRUE) }, add = TRUE)
  DBI::dbExecute(con, "ATTACH ':memory:' AS far")
  DBI::dbExecute(con, "CREATE SCHEMA far.shop")
  DBI::dbExecute(con, "CREATE TABLE far.shop.orders AS SELECT * FROM
                         (VALUES ('West', 100, 1), ('West', 250, 2), ('East', 400, 1)) t(region, revenue, customer)")
  DBI::dbExecute(con, "CREATE TABLE far.shop.customers AS SELECT 1 AS id, 'Ada' AS person")
  DBI::dbExecute(con, "CREATE TABLE far.shop.broken AS SELECT 1e300::DOUBLE AS big, 'a' AS word")

  check_error("a table in parts needs a connection",
              god_table("far.shop.orders"), "no connection is in use. Give god the connection first")
  check_error("and so does a sentence that begins with one",
              run("far.shop.orders then take 1"),
              "is the name of a table in a database, and no connection is in use.\n  Give god the connection first: use_engine(connection)")
  use_engine(con)
  orders <- god_table("far.shop.orders")
  customers <- god_table("far.shop.customers")

  check("printing a table there shows its columns and no rows",
        capture.output(print(orders)),
        c("far.shop.orders, a table in the connection", "columns: region, revenue, customer"))
  check("a verb on it runs there",
        collect(orders |> keep(region == "West") |> summarize(total = total(revenue)))$total, 350)
  check("its name in the sentence is its name there",
        format(orders |> take(1)), "far.shop.orders\n  then take 1")

  # **SQL Server and MySQL call `West` and `west` one value** (2026-12-24), so DuckDB
  # is told to compare a text itself. MySQL also gives a text back as bytes and a
  # truth as 1 or 0, so DuckDB is told to make those too. No server is here, so the
  # table is said to be in one: the query changes and the answer does not.
  # `parity/attached.py`, with `--sql-server` and with `--mysql`, asks real ones.
  check("no other attached database needs anything of a query", unclass(orders)$tables[[1L]]$needs, NULL)
  as_if_in <- function(kind) {
    there <- unclass(orders)
    there$tables[[1L]]$needs <- god:::god_needs_of[[kind]]
    structure(there, class = class(orders))
  }
  # A SQLite file is read by DuckDB, which works everything out by the rules of this
  # grammar. `parity/attached.py --sqlite` asks the whole corpus of one.
  file <- tempfile(fileext = ".db")
  if (inherits(try(DBI::dbExecute(con, "INSTALL sqlite"), silent = TRUE), "try-error")) {
    cat("  skip  DuckDB's sqlite extension could not be fetched here\n")
  } else {
    DBI::dbExecute(con, "LOAD sqlite")
    DBI::dbExecute(con, paste0("ATTACH '", file, "' AS kept (TYPE sqlite)"))
    DBI::dbExecute(con, "CREATE TABLE kept.orders AS SELECT * FROM (VALUES ('West', 1), ('west', 2)) t(region, n)")
    check("a table in a SQLite file answers, with a capital letter kept apart",
          collect(god_table("kept.main.orders") |> keep(region == "west"))$n, 2)
    DBI::dbExecute(con, "DETACH kept")
  }
  unlink(file)
  loose <- as_if_in("mssql")
  exact <- loose |> keep(region == "West") |> summarize(total = total(revenue))
  check("text in a loose database is read exactly",
        grepl("[\"region\"][1] AS \"region\") FROM \"far\".\"shop\".\"orders\" WHERE (\"region\" = 'West')",
              show_as(exact, "sql"), fixed = TRUE), TRUE)
  check("with the same answer", collect(exact)$total, 350)
  check("a total there is still asked whole", show_as(loose |> summarize(total = total(revenue)), "sql"),
        show_as(orders |> summarize(total = total(revenue)), "sql"))
  other_kinds <- as_if_in("mysql")
  sized <- other_kinds |> add(large = revenue > 100) |> pick(revenue, large)
  check("a truth from MySQL is made here",
        grepl("SELECT * REPLACE ([\"large\"][1] AS \"large\") FROM", show_as(sized, "sql"), fixed = TRUE), TRUE)
  check("with the same answer there too", collect(sized)$large, collect(orders |> add(large = revenue > 100))$large)

  # **A table's own kind of whole number is no part of the answer** (2026-12-24).
  # DuckDB works one out in the 8, 16 or 32 bits it is kept in and stops where the
  # result does not fit, so the query is asked again in 64. `parity/wide.py` asks
  # the whole corpus.
  DBI::dbExecute(con, "CREATE TABLE far.shop.stock AS SELECT 50000::INTEGER AS price, 5::UBIGINT AS held, 7::BIGINT AS id, 1.5 AS cost")
  stock <- god_table("far.shop.stock")
  check("a whole number of fewer than 64 bits is described as one",
        god:::columns_of(unclass(stock)$tables[[1L]]), "price:narrow-number,held:narrow-number,id:number,cost:number")
  grown <- stock |> add(squared = price * price, short = held - 10, thrice = cost * 3)
  check("a number that does not fit the column is answered there",
        unlist(collect(grown), use.names = FALSE), c(50000, 5, 7, 1.5, 2.5e9, -5, 4.5))
  check("a column the sentence does not use keeps its kind",
        class(collect(stock |> add(short = held - 10))$price), "integer")
  check("and the query shown is the plain one", grepl("CAST", show_as(grown, "sql")), FALSE)
  here <- data.frame(price = 50000L, quantity = 50000L)
  check("and here, where R's own product is missing",
        collect(here |> add(sales = price * quantity))$sales, 2.5e9)
  check("numbers the sentence wrote are answered too",
        collect(here |> add(ms = 1000 * 60 * 60 * 24 * 30))$ms, 2592000000)
  DBI::dbExecute(con, "BEGIN")
  check_error("inside a transaction the first error is the one told", collect(grown), "Overflow in")
  DBI::dbExecute(con, "ROLLBACK")

  check("and the sentence runs as the text form",
        run(format(orders |> sort(revenue) |> take(1)))$revenue, 100L)
  check("`join` takes a second table there",
        collect(orders |> join(customers, by = customer == id) |> sort(revenue))$person, c("Ada", NA, "Ada"))
  check("and `matching`",
        collect(orders |> keep(!matching(customers, by = customer == id)))$revenue, 250L)
  check("and `add_rows`", nrow(collect(orders |> add_rows(orders))), 6L)
  check("two openings of one table are one table",
        { again <- god_table("far.shop.orders"); nrow(collect(orders |> add_rows(again))) }, 6L)
  check("`collect` alone brings the whole table", nrow(collect(orders)), 3L)
  check("`show_as` writes it with no steps",
        as.character(show_as(orders, "god")), "far.shop.orders\n")
  check_error("a question only its rows answer says where they are", orders$region, "none of its rows are here")
  check_error("and so does one about its shape", nrow(orders), "none of its rows are here")
  check_error("a column it lacks is refused by name", collect(orders |> keep(regin == "West")),
              "Did you mean `region`?")

  check_error("a sentence calls it by its name there",
              run("orders then take 1"), "Write `far.shop.orders` in place of `orders`")
  check_error("and so does a table handed over",
              run("o then take 1", o = orders), "Write `far.shop.orders` in place of `o`")

  people <- data.frame(customer = 1, who = "Bo")
  check_error("the verbs refuse a table here beside a table there",
              collect(orders |> join(people, by = customer)),
              "brought <- collect(god_table(\"far.shop.orders\") |> keep(...))")
  second <- DBI::dbConnect(duckdb::duckdb())
  on.exit(DBI::dbDisconnect(second, shutdown = TRUE), add = TRUE)
  DBI::dbExecute(second, "CREATE SCHEMA shop")
  DBI::dbExecute(second, "CREATE TABLE shop.returns AS SELECT 1 AS customer")
  use_engine(second)
  returns <- god_table("shop.returns")
  check_error("and tables in two connections",
              collect(orders |> join(returns, by = customer)), "in one connection and `shop.returns` in another")
  use_engine()
  check("a table keeps the connection it was opened from", nrow(collect(orders)), 3L)
  use_engine(con)

  check_error("a table that is not there says what the connection said",
              god_table("far.shop.nowhere"), "could not read `far.shop.nowhere`. It said: Catalog Error")
  check_error("a part god cannot write is refused",
              god_table("far.shop.order-lines"), "god cannot write one of the parts")
  check_error("a file's name is still not a table's", god_table("sales.csv"), "not a file name")
  # **A time with a zone is read and shown in UTC there as it is here**, and the
  # connection is given back in the zone it was in (2026-12-23).
  # DuckDB's zones are an extension R's driver may have to download, so where it is
  # not on this machine the check is left out.
  zones <- tryCatch(DBI::dbExecute(con, "SET TimeZone = 'America/Chicago'"), error = function(e) NULL)
  if (!is.null(zones)) {
    DBI::dbExecute(con, "CREATE TABLE far.shop.visits AS SELECT TIMESTAMPTZ '2026-01-03 23:30:15-06' AS at")
    visit <- collect(god_table("far.shop.visits") |> add(h = hour(at), d = day(at)))
    check("a time with a zone is shown in UTC, and its hour is the one shown",
          c(format(visit$at, "%Y-%m-%d %H:%M:%S"), visit$h, visit$d), c("2026-01-04 05:30:15", "5", "4"))
    check("and the connection keeps its own zone",
          DBI::dbGetQuery(con, "SELECT current_setting('TimeZone') AS zone")$zone, "America/Chicago")
  }
  DBI::dbExecute(con, "CREATE TABLE sales AS SELECT 'there' AS place")
  check_error("a plain name the connection holds is not read as a file",
              god_table("sales"), "write its schema in front: god_table(\"main.sales\")")
  check_error("and `text` is for a file",
              god_table("far.shop.orders", text = "region"), "Leave `text` out")

  # An error that only the running query can meet, in god's words.
  broken <- god_table("far.shop.broken")
  check_error("a query the connection stops says so",
              collect(broken |> add(n = round_below(big))), "The connection stopped the query as it ran: Conversion Error")
  check_error("and a refusal inside it is god's own",
              collect(broken |> add(n = to_number(word))), "illegal: `to_number(word)` met the text \"a\"")

  # **A connection god cannot write for is refused as it is given**, and the
  # one in use stays.
  check_error("DuckDB is not Spark", use_engine(con, dialect = "spark"), "Leave `dialect` out")
  setClass("PqConnection", contains = getClass("DBIConnection", where = asNamespace("DBI")), where = environment())
  setClass("OdbcConnection", contains = getClass("DBIConnection", where = asNamespace("DBI")), where = environment())
  # An `odbc` connection names the database it is to, and this is the name.
  named <- "Microsoft SQL Server"
  setMethod(getGeneric("dbGetInfo", package = "DBI"), "OdbcConnection",
            function(dbObj, ...) list(dbms.name = named), where = environment())
  made <- function(class) new(getClass(class, where = environment(made)))
  check_error("PostgreSQL is refused, with the way there",
              use_engine(made("PqConnection")), "this connection is to PostgreSQL.\n  DuckDB can attach that database")
  check_error("and SQL Server, whichever dialect is named",
              use_engine(made("OdbcConnection"), dialect = "spark"),
              "this connection is to Microsoft SQL Server.\n  DuckDB can attach")
  named <- "Spark SQL"
  check_error("Databricks needs its dialect named",
              use_engine(made("OdbcConnection")), "use_engine(connection, dialect = \"spark\")")
  check("and is taken with it",
        is.null(use_engine(made("OdbcConnection"), dialect = "spark")), TRUE)
  use_engine(con)
  check_error("a refused connection leaves the one in use",
              { try(use_engine(made("PqConnection")), silent = TRUE); god_table("far.shop.nowhere") }, "Catalog Error")
})

# The parts of a name are quoted one at a time. Quoting the whole of `sch.orders`
# names a table nobody has, so the query parses and then finds nothing.
local({
  orders <- data.frame(product = "Widget", revenue = 10)
  written <- capture.output(show_as("sch.orders then take 1", "spark",
                                    `sch.orders` = orders))
  joined <- paste(written, collapse = "\n")
  check("each part of a name is its own identifier", grepl("`sch`.`orders`", joined, fixed = TRUE), TRUE)
  check("the whole name is not one identifier",      grepl("`sch.orders`", joined, fixed = TRUE), FALSE)
})


# --- god_table(): the book's tables, fetched by name -------------------------
# Binding plumbing rather than a word of the grammar. The offline checks always
# run; the fetch itself is never in the suite, because a suite has to pass on a
# laptop with no network. The sibling package ships `book_table` for its own
# book, and the two names differ on purpose: loaded together, neither masks
# the other's tables.
local({
  refusal <- tryCatch(god_table(42), error = function(e) conditionMessage(e))
  check("god_table refuses a non-name",        is.character(refusal), TRUE)
  check("and the message names the helper",    grepl("god_table", refusal, fixed = TRUE), TRUE)
  check("the tables come from the published book",
        god:::god_book_data_url, "https://psychometrician.github.io/god-book/data/")

  # **A local `data/` wins, and that is the half the network cannot be asked
  # about.** The fetch stays out of the suite; what is checked here is the
  # resolution — that a `data/<name>.csv` above the working directory is found,
  # read, and returned without anything reaching for a connection.
  nest <- file.path(tempfile("god-data-"), "one", "two")
  dir.create(file.path(dirname(dirname(nest)), "data"), recursive = TRUE)
  dir.create(nest, recursive = TRUE)
  writeLines(c("region,revenue", "West,10", "East,20"),
             file.path(dirname(dirname(nest)), "data", "local_only.csv"))
  was <- setwd(nest)
  on.exit(setwd(was), add = TRUE)

  found <- god_table("local_only")
  check("a data/ above the working directory is read",  nrow(found), 2L)
  check("and it is the local file, not a fetch",        found$region[1], "West")

  # A name is a name. Before the walk-up, the worst a bad one could do was make
  # a 404; now it names a file, so `..` has to stop at the check rather than at
  # the filesystem.
  escape <- tryCatch(god_table("../secrets"), error = function(e) conditionMessage(e))
  check("god_table refuses a path",            grepl("not a table name", escape, fixed = TRUE), TRUE)
  check("and says what a name is",             grepl("letters, digits", escape, fixed = TRUE), TRUE)

  # **A column name is whatever the file says it is.** `read.csv` rewrites
  # anything that is not a syntactic name unless it is told not to, so this
  # header arrived as `order.date` in R while Python's copy of `god_table` read
  # the same file and kept `order date`. One file, two column names, in the one
  # helper whose whole job is handing both languages the same table. The
  # grammar allows the name everywhere else, so the reader may not rename it.
  writeLines(c("order date,total", "2026-01-02,40", "2026-01-05,90"),
             file.path(dirname(dirname(nest)), "data", "spaced.csv"))
  spaced <- god_table("spaced")
  check("a column name with a space survives the read", names(spaced)[1], "order date")
  check("and the pipeline can name it",
        nrow(collect(spaced |> keep(`order date` > "2026-01-03"))), 1L)

  # What the help says of a header that cannot be kept as written.
  writeLines(c(",a", "0,1"), file.path(dirname(dirname(nest)), "data", "indexed.csv"))
  writeLines(c("x,y,x", "1,2,3"), file.path(dirname(dirname(nest)), "data", "twice.csv"))
  check("a blank header is named by its place, from zero",
        names(god_table("indexed")), c("column0", "a"))
  check("and a name written twice is given _1 the second time",
        names(god_table("twice")), c("x", "y", "x_1"))
  writeLines(c("Id,ID", "1,2"), file.path(dirname(dirname(nest)), "data", "cased.csv"))
  check("and so is one that differs from an earlier name only in case",
        names(god_table("cased")), c("Id", "ID_1"))
  check_error("and a refusal offers every name it could be, in either case",
              run("cased then pick [ID]", cased = god_table("cased")),
              "Did you mean `Id` or `ID_1`?")
  writeLines(c("x,x,x_1", "1,2,3"), file.path(dirname(dirname(nest)), "data", "taken.csv"))
  check("a name already taken to its left gains another _1, even the file's own",
        names(god_table("taken")), c("x", "x_1", "x_1_1"))
  writeLines(c("x,x,x_1,x_1", "1,2,3,4"), file.path(dirname(dirname(nest)), "data", "again.csv"))
  check("and its second repeat gains _2, not a third _1",
        names(god_table("again")), c("x", "x_1", "x_1_1", "x_1_2"))
  writeLines(c("X,x_1,x", "1,2,3"), file.path(dirname(dirname(nest)), "data", "moved.csv"))
  check_error("where the names cannot say which column a header became, each that fits is offered",
              run("moved then pick [x]", moved = god_table("moved")),
              "Did you mean `X`, `x_1` or `x_1_1`? If the table was read from a file")
  writeLines(c("revenue,revenue ", "1,2"), file.path(dirname(dirname(nest)), "data", "spaced_end.csv"))
  check("and the spaces at a header's ends are dropped first",
        names(god_table("spaced_end")), c("revenue", "revenue_1"))

  # **`text` keeps a column as text, and is held to the file.** A CSV records
  # what a value is and never what kind of thing it is, so `1001` reads as a
  # number unless the column is named. (`01` did too before DuckDB 2.0, and these
  # checks asked about it until 2026-12-24, when naming it changed nothing.) Python's half read a bare string one letter at
  # a time, so `text = "code"` kept nothing there, and a misspelt name warned
  # here and said nothing there. Both refuse one now, in the same words.
  writeLines(c("code,product,area", "1001,Widget,01", "1002,Gadget,02"),
             file.path(dirname(dirname(nest)), "data", "zips.csv"))
  check("a column named in text stays text",
        god_table("zips", text = "code")$code, c("1001", "1002"))
  check("which reads as numbers unless it is named", god_table("zips")$code, c(1001, 1002))
  check("and codes that begin with a zero stay text by themselves",
        god_table("zips")$area, c("01", "02"))
  absent <- tryCatch(god_table("zips", text = "cdoe"),
                     error = function(e) conditionMessage(e))
  check("a text column the file does not have is refused",
        absent, paste("god: `zips` has no column called `cdoe` to keep as text.",
                      "The table has: code, product, area"))

  # The other direction: no `data/` anywhere above, so the published copy is
  # what it would reach for. Checked through the resolver rather than by
  # fetching, because the suite stays offline.
  check("with no local data/, nothing is found and the URL is the fallback",
        is.na(god:::god_walk_up_data(nest, "sales")), TRUE)

  # The book's own table is said to be the book's, once: a reader's `orders.csv` lies elsewhere.
  # The book is a folder here, so the suite stays offline.
  state <- asNamespace("god")
  web <- tempfile("web")
  dir.create(web)
  writeLines(c("id", "1"), file.path(web, "orders.csv"))
  address <- god:::god_book_data_url
  unlockBinding("god_book_data_url", state)
  assign("god_book_data_url", paste0(if (.Platform$OS.type == "windows") "file:///" else "file://", normalizePath(web, winslash = "/"), "/"), envir = state)
  said <- character()
  twice <- withCallingHandlers(c(nrow(god_table("orders")), nrow(god_table("orders"))),
                               message = function(m) { said <<- c(said, conditionMessage(m)); invokeRestart("muffleMessage") })
  assign("god_book_data_url", address, envir = state)
  lockBinding("god_book_data_url", state)
  unlink(web, recursive = TRUE)
  check("a table that came from the book's website is said to be the book's, once", list(twice, said),
        list(c(1L, 1L), "note: `orders` is loaded from the book's website, because there is no file `data/orders.csv` here\n"))

  # **One file is one table in both languages.** R's `read.csv` and pandas'
  # `read_csv` disagreed about this file in nearly every column: a repeated and
  # a blank header, `NA` and an empty field, `None` as text, `T` as truth, an
  # all-blank column, accented text and a leading zero. Both now read it with
  # DuckDB and the engine's options, and the Python suite asks the same of it.
  data <- file.path(dirname(dirname(nest)), "data")
  writeLines(c("x,x,,flag,yn,note,blank,city,when,code",
               "1,2,a,T,true,None,,Zürich,2026-01-02,01",
               "3,NA,b,F,false,,,Köln,2026-01-03,02"),
             file.path(data, "tricky.csv"), useBytes = TRUE)
  tricky <- god_table("tricky", text = "code")
  check("a repeated and a blank header get names, the same in both languages",
        names(tricky),
        c("x", "x_1", "column2", "flag", "yn", "note", "blank", "city", "when", "code"))
  check("NA and an empty field are missing, and None is text",
        list(tricky$x_1, tricky$note), list(c(2, NA), c("None", NA)))
  check("T and true are truth, dates stay text, and a kept code keeps its zero",
        list(tricky$flag, tricky$yn, tricky$when, tricky$code),
        list(c(TRUE, FALSE), c(TRUE, FALSE), c("2026-01-02", "2026-01-03"), c("01", "02")))
  check("accented text arrives as it was written", tricky$city, c("Zürich", "Köln"))

  # A row with a field too many was read as an extra row by R and refused by
  # pandas. Refused in both now, in the grammar's words.
  writeLines(c("name,n", "ann,5", "fay,6,late"), file.path(data, "ragged.csv"))
  ragged <- tryCatch(god_table("ragged"), error = function(e) conditionMessage(e))
  check("a row with the wrong number of fields is refused, not guessed at",
        grepl("could not be read as a table", ragged, fixed = TRUE), TRUE)

  # **The name as written, letter for letter.** A case-blind filesystem let
  # `sales` read `data/Sales.csv` on a Mac while Linux fetched the book's own
  # `sales`. With the network unplugged, the lowercase name finds nothing.
  writeLines(c("region,revenue", "West,10"), file.path(data, "Sales.csv"))
  check("a file is found by its exact name", nrow(god_table("Sales")), 1L)
  lowered <- without_network(tryCatch(god_table("sales"), error = function(e) conditionMessage(e)))
  check("and not by a name that differs only in case",
        lowered,
        paste("god: no `data/sales.csv` was found here or in a folder above, and",
              "the copy published beside the book could not be fetched. Put",
              "`sales.csv` in a `data/` folder to read it without a connection."))
})


# --- the next step in another package's word ---------------------------------
# 2026-12-27: `sales |> keep(region == "West") |> mutate(...)` was R's own `no applicable method for 'mutate' applied to an object of
# class "god_pipeline"`. Each of these generics has a method now. The engine answers with god's word and with the step put right.
cat("\nthe next step in another package's word\n")
local({
  # A page of the book attaches gog, whose `mean`, `max`, `min` and `sum` are no functions, and a word handed over as one, as in
  # dplyr's `across(c(revenue, cost), mean)` and tidyr's `values_fn = max`, finds gog's.
  mean <- base::mean
  max <- base::max
  min <- base::min
  sum <- base::sum
  west <- sales |> keep(region == "West")
  late <- data.frame(region = "West", product = "Gizmo", revenue = 90, cost = 30)
  makers <- data.frame(product = c("Widget", "Gizmo"), maker = c("Acme", "Corp"))
  wanted <- c("revenue", "cost")
  said <- function(asked) tryCatch({ asked; "it answered" }, error = function(e) trimws(conditionMessage(e)))
  line_of <- function(message) {
    message <- sub("^illegal: ", "", message)
    whole <- regmatches(message, regexpr("The whole of it: `[^`]*`", message))
    sub("^[^`]*`([|]> )?([^`]*)`$", "\\2", if (length(whole)) whole else regmatches(message, regexpr(": `[^`]*`", message)))
  }

  check("the word, the step and the place", said(west |> head(2)), paste0(
    "illegal: `head` is not one of the verbs. The grammar's word for it is `take`: `take(2)`\n  |\n3 |   then head 2\n  |        ^^^^"))
  check("`head` alone shows six rows", grepl("`take(6)`", said(west |> head()), fixed = TRUE), TRUE)
  check("`subset`, `unique` and `rbind` are told god's words too", c(
    grepl("is `keep`: `keep(revenue > 100)`", said(west |> subset(revenue > 100)), fixed = TRUE),
    grepl("is `drop_duplicates`\n", said(unique(west)), fixed = TRUE),
    grepl("is `add_rows`", said(rbind(west, west)), fixed = TRUE)
  ), rep(TRUE, 3))
  told <- said(west |> with(revenue))
  check("`with` asks for the table, and is told how to have it", told, paste0(
    "a pipeline is a plan for a table, and `with` asks the plan for what the table has. Nothing has run yet: ",
    "`collect(pipeline) |> with(revenue)` asks the table it makes"))
  pipeline <- west
  check("and that line answers", eval(parse(text = sub(".*yet: `([^`]*)`.*", "\\1", told))), collect(west)$revenue)

  for (package in setdiff(names(god:::god_their_steps), c("base", "utils", "stats"))) {
    if (!requireNamespace(package, quietly = TRUE)) {
      cat(sprintf("  %s: not checked here, because it is not installed. A skip is not a pass.\n", package))
      next
    }
    theirs <- function(verb) get(verb, envir = asNamespace(package))
    # `top_n` is no generic: it calls `filter`. The other three want a column or a place.
    steps <- setdiff(names(god:::god_their_steps[[package]]), c("top_n", "slice_max", "slice_min", "slice"))
    answers <- vapply(steps, function(verb) sub("^illegal: ", "", said(theirs(verb)(west))), "", USE.NAMES = FALSE)
    check(sprintf("every step of %s's is told what to write", package),
          steps[!startsWith(answers, sprintf("`%s` is not one of the verbs. ", steps)) | grepl("The verbs are:", answers, fixed = TRUE)], character())
    questions <- Filter(function(verb) exists(verb, envir = asNamespace(package)), as.character(god:::god_their_questions[[package]]))
    answers <- vapply(questions, function(verb) said(theirs(verb)(west)), "", USE.NAMES = FALSE)
    check(sprintf("and every question of %s's for the table is told to collect first", package),
          questions[!grepl("Nothing has run yet: ", answers, fixed = TRUE)], character())
  }

  # **The line in the answer does what the reader's own step does.** Each is asked of a pipeline, its line is run, and the table is
  # compared with the one that their package makes of the same rows.
  rows <- function(table) base::sort(do.call(paste, c(unname(lapply(as.data.frame(table), format, digits = 9)), sep = "|")))
  # `more` where the line makes a column on the way, which dplyr does not. `of` is another pipeline to ask it of.
  same <- function(asked, names = TRUE, more = FALSE, of = west) {
    asked <- substitute(asked)
    told <- said(eval(asked, list(west = of)))
    ours <- tryCatch(suppressMessages(collect(eval(parse(text = paste("of |>", line_of(told)))))), error = function(e) told)
    theirs <- as.data.frame(eval(asked, list(west = collect(of))))
    if (more && is.data.frame(ours)) ours <- ours[names(theirs)]
    kept <- is.data.frame(ours) && identical(rows(ours), rows(theirs)) && (!names || identical(names(ours), names(theirs)))
    check(sprintf("the line does what theirs does: %s", paste(trimws(deparse(asked, width.cutoff = 500L)), collapse = " ")), if (kept) "the same" else told, "the same")
  }
  if (all(vapply(c("dplyr", "tidyr"), requireNamespace, NA, quietly = TRUE))) {
    same(west |> dplyr::filter(revenue > 100))
    same(west |> dplyr::filter(revenue > mean(revenue)), more = TRUE)
    same(west |> dplyr::filter(revenue == max(revenue), .by = product), more = TRUE)
    same(west |> dplyr::filter(is.na(cost) | revenue > 100))
    same(west |> dplyr::select(product, cost))
    same(west |> dplyr::select(-cost))
    same(west |> dplyr::relocate(cost))
    same(west |> dplyr::mutate(profit = revenue - cost))
    same(west |> dplyr::mutate(usual = mean(revenue), .by = product))
    same(west |> dplyr::transmute(profit = revenue - cost, product = product))
    same(west |> dplyr::arrange(cost))
    same(west |> dplyr::slice_head(n = 3))
    same(west |> dplyr::left_join(makers, by = "product"))
    same(west |> dplyr::inner_join(makers, by = "product"))
    same(west |> dplyr::full_join(makers, by = "product"))
    same(west |> dplyr::semi_join(makers, by = "product"))
    same(west |> dplyr::anti_join(makers, by = "product"))
    same(west |> dplyr::union_all(late))
    same(west |> dplyr::count(product), names = FALSE)
    same(west |> dplyr::add_count(product), names = FALSE)
    same(west |> dplyr::count(product, dear = revenue > 150), names = FALSE)
    same(west |> dplyr::count(revenue > 150), names = FALSE)
    same(west |> dplyr::count(product, wt = revenue - cost, name = "profit", sort = TRUE))
    # **`group_by()` is told with the reader's own next step.** It had a count of the rows for its example, whatever stood behind it.
    n <- dplyr::n
    `%>%` <- dplyr::`%>%`
    same(west |> dplyr::group_by(product) |> dplyr::summarise(usual = mean(revenue), most = max(cost)))
    same(west |> dplyr::group_by(product, dear = revenue > 150) |> dplyr::summarise(found = n(), .groups = "drop"))
    same(west |> dplyr::group_by(dplyr::across(c(product, cost))) |> dplyr::summarise(found = n(), .groups = "drop"))
    same(west |> dplyr::group_by(dplyr::across(dplyr::all_of(wanted))) |> dplyr::summarise(found = n(), .groups = "drop"))
    same(west |> dplyr::group_by(product) |> dplyr::mutate(share = revenue / sum(revenue)))
    same(west |> dplyr::group_by(product) |> dplyr::filter(revenue == max(revenue)), more = TRUE)
    same(west |> dplyr::group_by(product) |> dplyr::filter(n() > 1), more = TRUE)
    # Every part of a question about a group, and its groups behind each (2026-12-28).
    same(west |> dplyr::group_by(product) |> dplyr::filter(any(revenue > 150)), more = TRUE)
    same(west |> dplyr::group_by(product) |> dplyr::filter(any(revenue > 150), n() > 1), more = TRUE)
    same(west |> dplyr::group_by(product) |> dplyr::filter(n() > 1 & any(revenue > 150)), more = TRUE)
    same(west |> dplyr::group_by(product) |> dplyr::filter(all(cost > 10) & n() > 1), more = TRUE)
    same(west |> dplyr::group_by(product) |> dplyr::filter(any(cost > 60, na.rm = TRUE)), more = TRUE)
    same(west |> dplyr::filter(any(revenue > 150) & revenue > mean(revenue), .by = product), more = TRUE)
    same(west |> dplyr::filter(!any(is.na(cost)), .by = product), more = TRUE)
    same(west |> dplyr::group_by(product) |> dplyr::slice_max(cost, n = 1))
    same(west |> dplyr::group_by(product) |> dplyr::tally(), names = FALSE)
    same(west |> dplyr::group_by(product) |> dplyr::filter(revenue > 100) |> dplyr::tally(), names = FALSE)
    same(west |> dplyr::group_by(product) |> dplyr::count(region), names = FALSE)
    same(west |> dplyr::group_by(product) |> dplyr::arrange(cost) |> dplyr::summarise(found = n()))
    same(west %>% dplyr::group_by(product) %>% dplyr::summarise(found = n()))
    # **A step between the two is in the line.** `group_by(product) |> filter(revenue > 100) |> summarise(n = n())` was told the count
    # alone, which counts every row.
    same(west |> dplyr::group_by(product) |> dplyr::filter(revenue > 100) |> dplyr::summarise(found = n()))
    same(west %>% dplyr::group_by(product) %>% dplyr::filter(revenue > 100, cost > 40) %>% dplyr::summarise(spent = sum(revenue)))
    same(west |> dplyr::group_by(product) |> dplyr::select(product, revenue) |> dplyr::summarise(spent = sum(revenue)))
    same(west |> dplyr::group_by(product) |> dplyr::rename(paid = revenue) |> dplyr::summarise(spent = sum(paid)))
    same(west |> dplyr::group_by(product) |> dplyr::rename(thing = product) |> dplyr::summarise(spent = sum(revenue)))
    same(west |> dplyr::group_by(product) |> dplyr::left_join(makers, by = "product") |> dplyr::summarise(found = dplyr::n_distinct(maker, na.rm = TRUE)))
    same(west |> dplyr::group_by(product) |> dplyr::mutate(profit = revenue - cost) |> dplyr::summarise(profit = sum(profit)))
    same(west |> dplyr::group_by(product) |> tidyr::replace_na(list(cost = 0)) |> dplyr::summarise(spent = sum(cost)))
    same(west |> dplyr::group_by(big = revenue > 150) |> dplyr::summarise(found = n()))
    same(west |> dplyr::group_by(product) |> dplyr::arrange(dplyr::desc(cost)) |> dplyr::slice(1))
    # The number of rows is the reader's, where a name holds it, and below zero it is the smallest.
    n_top <- 2
    same(west |> dplyr::slice_max(cost, n = n_top))
    same(west |> dplyr::group_by(product) |> dplyr::slice_min(revenue, n = n_top - 1))
    same(west |> dplyr::top_n(-2, revenue))
    # Each value of a `mutate` reads the ones in front of it.
    same(west |> dplyr::mutate(revenue = revenue * 2, more = revenue + 1))
    same(west |> dplyr::transmute(product, profit = revenue - cost))
    same(west |> dplyr::tally(revenue), names = FALSE)
    same(west |> dplyr::group_by(product) |> dplyr::tally(revenue), names = FALSE)
    same(west |> dplyr::bind_rows(late))
    same(west |> dplyr::slice(1:2))
    same(west |> dplyr::select(-dplyr::starts_with("c"), cost))
    same(west |> dplyr::select(-dplyr::where(is.numeric), cost))
    same(west |> dplyr::slice_max(cost, n = 2))
    same(west |> dplyr::slice_max(cost, n = 1, by = product))
    same(west |> dplyr::slice_min(order_by = revenue, n = 2, with_ties = FALSE))
    same(west |> dplyr::mutate(dplyr::across(dplyr::all_of(wanted), ~ .x * 2)))
    same(west |> dplyr::mutate(dear = ifelse(revenue > 150, "yes", "no"), share = revenue / sum(revenue)))
    same(west |> dplyr::summarise(dplyr::across(c(revenue, cost), mean), .by = product))
    same(west |> dplyr::rename_with(toupper))
    same(west |> dplyr::rename_with(toupper, dplyr::starts_with("re")))
    same(west |> tidyr::gather("what", "amount", revenue, cost))
    same(west |> tidyr::drop_na(cost))
    same(west |> tidyr::complete(region, product))
    # **tidyr's names for the two new columns** were told one by one, and never the step.
    weeks <- data.frame(song = c("a", "b"), wk1 = c(1, 2), wk2 = c(3, NA)) |> keep(song != "z")
    marks <- data.frame(id = 1:2, q1_2025 = 1:2, q2_2025 = 3:4, q1_2026 = 5:6, q2_2026 = 7:8) |> keep(id > 0)
    long <- data.frame(id = c(1, 1, 2), part = c("x", "y", "x"), high = 1:3, low = 4:6) |> keep(id > 0)
    same(west |> tidyr::pivot_longer(c(revenue, cost), names_to = "what", values_to = "amount"))
    same(west |> tidyr::pivot_longer(cols = revenue:cost))
    same(west |> tidyr::pivot_longer(-c(region, product), names_to = "what"))
    same(west |> tidyr::pivot_longer(dplyr::where(is.numeric), names_to = "what", values_to = "amount"))
    same(west |> tidyr::pivot_longer(dplyr::starts_with("wk"), names_to = "week", values_to = "place", values_drop_na = TRUE), of = weeks)
    same(west |> tidyr::pivot_longer(dplyr::starts_with("wk"), names_to = "week", names_prefix = "wk", names_transform = as.integer, values_to = "place"), of = weeks)
    same(west |> tidyr::pivot_longer(-id, names_to = c("quarter", "year"), names_sep = "_", values_to = "mark"), of = marks)
    same(west |> tidyr::pivot_longer(-id, names_to = c(".value", "year"), names_sep = "_"), of = marks)
    same(west |> tidyr::pivot_wider(id_cols = id, names_from = part, values_from = high), of = long)
    same(west |> tidyr::pivot_wider(id_cols = id, names_from = part, values_from = high, names_prefix = "part_"), of = long)
    same(west |> tidyr::pivot_wider(id_cols = id, names_from = part, values_from = high, values_fn = max), of = long)
    same(west |> tidyr::pivot_wider(names_from = part, values_from = c(high, low)), of = long, names = FALSE)
    same(west |> tidyr::pivot_wider(id_cols = id, names_from = part, values_from = high, names_glue = "{.value}_{part}"), of = long)
    same(west |> tidyr::spread(key = part, value = high), of = long |> pick(id, part, high))
    # A key by its place, and dplyr's two ways to pair two names.
    by_thing <- data.frame(thing = c("Widget", "Gizmo"), maker = c("Acme", "Corp"))
    same(west |> dplyr::inner_join(makers, "product"))
    same(west |> dplyr::left_join(by_thing, c("product" = "thing")))
    same(west |> dplyr::inner_join(by_thing, by = dplyr::join_by(product == thing)))
    same(west |> dplyr::anti_join(by_thing, c("product" = "thing")))
    # A place for a column, and the rows and the columns in one call.
    same(west |> dplyr::relocate(cost, .before = product))
    same(west |> dplyr::relocate(region, .after = dplyr::last_col()))
    same(west |> dplyr::relocate(dplyr::where(is.numeric), .before = product))
    same(west |> dplyr::relocate(dplyr::starts_with("c")))
    same(west |> dplyr::relocate(dplyr::where(is.numeric)))
    same(west |> subset(revenue > 100, region:revenue))
    same(west |> subset(revenue > 100, select = -cost))
    same(west |> subset(select = c("cost", "region")))
    # The groups another way.
    same(west |> dplyr::group_by(.data$product) |> dplyr::summarise(found = n()))
    same(west |> dplyr::group_by(!!as.name("product")) |> dplyr::summarise(found = n()))
    same(west |> dplyr::group_by(dplyr::across(dplyr::where(is.character))) |> dplyr::summarise(found = n(), .groups = "drop"))
    same(west |> dplyr::group_by(product) |> dplyr::distinct(region))
    same(west |> dplyr::group_by(product) |> dplyr::distinct(region) |> dplyr::summarise(found = n()))
    same(west |> dplyr::group_by(region) |> dplyr::group_by(product) |> dplyr::summarise(found = n()))
    same(west |> dplyr::group_by(region) |> dplyr::group_by(product, .add = TRUE) |> dplyr::summarise(found = n(), .groups = "drop"))
    same(west |> dplyr::group_by(product) |> dplyr::arrange(cost, .by_group = TRUE))
  }
  # The query has one message in a conversion, and is asked again with a line for each look of a text where it stopped (2026-12-28).
  fees <- data.frame(fee = c("12", "3 EUR"))
  shown <- show_as(fees |> add(paid = to_number(fee)), "sql")
  check("a conversion is short in the query that is shown", c(nchar(shown) < 800, grepl("replace_text", shown, fixed = TRUE), grepl("which is not a number", shown, fixed = TRUE)), c(TRUE, FALSE, TRUE))
  check_error("and the line for the text is told", collect(fees |> add(paid = to_number(fee))), "`to_number(replace_text(fee, \"EUR\", \"\"))`")
  if (requireNamespace("dplyr", quietly = TRUE)) {
    ends <- function(asked, what) check(sprintf("told whole: %s", what), grepl(what, said(asked), fixed = TRUE), TRUE)
    # A function that calls a verb from inside is told as what the reader wrote.
    ends(west |> dplyr::top_n(2, revenue), "`top_n` is not one of the verbs. The largest come first after a `sort`: `sort(revenue, desc = TRUE) |> take(2, ties = TRUE)`")
    ends(west |> dplyr::top_frac(0.5, revenue), "`collect(pipeline) |> top_frac(0.5, revenue)`")
    # What god's own verb says of the arguments comes with the word.
    ends(west |> dplyr::filter(revenue > 100, cost > 60), "is `keep`, which takes one question, and two that both have to hold are joined by `&`: `keep(revenue > 100 & cost > 60)`")
    ends(west |> dplyr::arrange(product, dplyr::desc(cost)), "Largest first is `desc`: sort(product, cost, desc = cost)")
    groups <- "`group_by` is not one of the verbs. The groups go at the end of the step that works on them"
    ends(collect(west |> dplyr::group_by(product)), paste0(groups, ": `summarize(rows = row_count(), by = product)`"))
    # The step in front of a `collect()` or inside a `print()` is what the reader asked (2026-12-28).
    ends(collect(west |> dplyr::group_by(product) |> dplyr::filter(revenue > 100)), "`keep(revenue > 100)`")
    ends(west |> dplyr::group_by(product) |> dplyr::filter(revenue > 100) |> collect(), "`keep(revenue > 100)`")
    ends(print(west |> dplyr::group_by(product) |> dplyr::filter(revenue > 100)), "`keep(revenue > 100)`")
    same(west |> dplyr::group_by(product) |> dplyr::filter(revenue > 100) |> dplyr::ungroup())
    same(west |> dplyr::group_by(product) |> dplyr::arrange(cost) |> dplyr::ungroup())
    # The step behind a `rowwise()` is the reader's question, and `c(revenue, cost)` is of each row there.
    ends(west |> dplyr::rowwise() |> dplyr::mutate(most = max(revenue, cost)), "it is not needed. Leave it out. `mutate` is not one of the verbs. The grammar's word for it is `add`")
    ends(west |> dplyr::rowwise() |> dplyr::mutate(most = max(revenue, cost)), "`largest(where(is_in(name, \"revenue\", \"cost\")))`")
    ends(west |> dplyr::rowwise() |> dplyr::mutate(both = mean(c(revenue, cost), na.rm = TRUE)) |> dplyr::ungroup(), "average(where(is_in(name, \"revenue\", \"cost\")))")
    ends(west |> dplyr::rowwise(), "`rowwise` is not one of the verbs. `add` works on each row by itself, so it is not needed. Leave it out")
    check("a rowwise step with nothing across the columns is told no more", grepl("mutate", said(west |> dplyr::rowwise() |> dplyr::mutate(more = revenue + 1)), fixed = TRUE), FALSE)
    # `median(revenue, na.rm = TRUE)` beside a `mean`: the line had the `mean` still in it.
    same(west |> dplyr::group_by(product) |> dplyr::summarise(middle = median(revenue, na.rm = TRUE), spread = mean(cost, na.rm = TRUE), found = n()))
    ends(west |> dplyr::group_by(product) |> dplyr::summarise(middle = median(revenue, na.rm = TRUE)), "`median` takes no `na.rm`, because it always leaves missing values out")
    ends(west |> dplyr::group_by(product) |> dplyr::filter(!duplicated(region)), "|> take(1, by = c(product, region))`")
    ends(west |> dplyr::group_by(product) |> dplyr::filter(duplicated(region)), "`|> add(times = row_count(), by = c(product, region)) |> keep(times > 1)`")
    same(west |> dplyr::group_by(product) |> dplyr::filter(revenue > 100) |> dplyr::ungroup() |> dplyr::summarise(found = n(), spent = sum(cost)))
    same(west |> dplyr::group_by(product) |> dplyr::filter("West" %in% region), more = TRUE)
    same(west |> dplyr::filter(!("West" %in% region), .by = product), more = TRUE)
    # **The groups stay for every step behind the `group_by`** (2026-12-28), and the line has all of them. The second one had no `by`.
    visits <- data.frame(id = 1:9, vet = c("Ada", "Ada", "Ben", "Ben", "Cem", "Cem", NA, "Dia", "Dia"), kind = c("dog", "cat", NA, "cat", "dog", "dog", "cat", NA, NA),
                         fee = c(45, NA, 20, 60, NA, NA, 12, 45, 45), seen = as.Date("2026-08-31") + c(3, 1, 2, 9, 5, 4, 7, 8, 6)) |> keep(id > 0)
    same(west |> dplyr::group_by(vet) |> dplyr::mutate(z = n()) |> dplyr::summarise(k = max(id)), of = visits)
    same(west |> dplyr::group_by(vet) |> dplyr::filter(n() > 1) |> dplyr::mutate(n = n()), of = visits, more = TRUE)
    same(west |> dplyr::group_by(vet) |> dplyr::filter(n() > 1) |> dplyr::mutate(n = n()) |> dplyr::ungroup() |> dplyr::arrange(id), of = visits, more = TRUE)
    same(west |> dplyr::group_by(vet, kind) |> dplyr::summarise(found = n()) |> dplyr::mutate(share = found / sum(found)), of = visits)
    same(west |> dplyr::group_by(vet) |> dplyr::mutate(least = min(id)) |> dplyr::filter(id > least) |> dplyr::summarise(found = n()), of = visits)
    # An order stands before the `group_by`, or behind it, and an `ungroup()` at the end.
    same(west |> dplyr::group_by(vet) |> dplyr::arrange(seen) |> dplyr::mutate(visit = dplyr::row_number()) |> dplyr::ungroup(), of = visits)
    same(west |> dplyr::group_by(vet) |> dplyr::mutate(visit = dplyr::row_number()) |> dplyr::ungroup(), of = visits |> sort(seen))
    same(west |> dplyr::group_by(vet) |> dplyr::mutate(first_one = dplyr::row_number() == 1) |> dplyr::ungroup(), of = visits |> sort(seen))
    ends(west |> dplyr::group_by(product) |> dplyr::filter(n() > 1) |> dplyr::mutate(z = nest(cost)), "The groups are there for `mutate` behind it too, as `by = product`")
    # A question of a whole group, over gaps, and a `!` in front of it.
    same(west |> dplyr::filter(!("cat" %in% kind), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!(45 %in% fee), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(all(c("dog", "cat") %in% kind), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(any(c("dog", "bird") %in% kind), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!any(c("dog", "bird") %in% kind), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!any(fee > 60), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!any(fee > 60, na.rm = TRUE), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(all(fee > 30, na.rm = TRUE), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!any(na.omit(fee > 60)), .by = vet), of = visits, more = TRUE)
    # A vet with no fee at all: the sum is 0 in R, the largest is below every number, and the mean is none.
    same(west |> dplyr::filter(!(sum(fee, na.rm = TRUE) > 50), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(sum(fee, na.rm = TRUE) < 50, .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(sum(fee, na.rm = TRUE) == 0, .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!(mean(fee, na.rm = TRUE) > 50), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(sum(fee, na.rm = TRUE) < sum(id), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(sum(fee, na.rm = TRUE) / n() < 40, .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(dplyr::between(sum(fee, na.rm = TRUE), 0, 80), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!(sum(fee, na.rm = TRUE) < sum(id)), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!(max(fee, na.rm = TRUE) > 50 & n() > 1), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(length(na.omit(fee)) > 1, .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::group_by(vet) |> dplyr::summarise(paid = length(na.omit(fee))), of = visits)
    same(west |> dplyr::group_by(vet) |> dplyr::summarise(paid = length(fee[!is.na(fee)])), of = visits)
    # A `when` without its `otherwise` in a place that takes none is shown whole, in the step that makes it a column.
    ends(collect(visits |> sort(when(kind == "dog", 1))), "`|> add(key = when(kind == \"dog\", 1, otherwise = NA)) |> sort(key)`")
    ends(collect(visits |> add(size = when(fee > 40, "big", TRUE, "small"))), "what the rows that are left get: `when(fee > 40, \"big\", otherwise = \"small\")`")
    ends(collect(visits |> summarize(n = row_count(), by = when(fee > 40, "big"))), "`|> add(key = when(fee > 40, \"big\", otherwise = NA)) |> summarize(n = row_count(), by = key)`")
    same(west |> dplyr::filter(all(na.omit(fee > 30)), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!all(kind != "cat"), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(anyNA(fee) & !anyNA(kind), .by = vet), of = visits, more = TRUE)
    same(west |> dplyr::filter(!(any(kind == "dog") & any(fee > 40)), .by = vet), of = visits, more = TRUE)
    # **The first of some of a group's rows, and the value of one of them** (2026-12-28). `first(when(...))` is the first row's, which may be none
    # of them, and `score - when(time == "pre", ...)` is missing in every other row.
    trial <- data.frame(id = 1:8, who = c("a", "a", "a", "b", "b", "b", "c", "c"), time = c("pre", "mid", "post", "pre", "mid", "post", "pre", "post"), day = c(1, 2, 3, 1, 2, 3, 1, 3),
                        score = c(10, 45, 30, 20, 25, 60, 35, 70), pet = letters[1:8]) |> keep(id > 0)
    for (asked in c('summarise(x = pet[time != "pre"][1])', 'summarise(x = first(pet[time != "pre"]))', 'summarise(x = last(pet[time != "post"]))', 'summarise(n = n(), x = pet[time != "pre"][1])', 'summarise(n = n(), x = last(pet[time != "post"]))',
                    'summarise(x = toupper(pet[time != "pre"][1]))', 'summarise(x = last(score[time != "mid"]) - first(score[time != "mid"]))', 'summarise(x = pet[score == max(score)][1])', 'summarise(n = n(), x = pet[score == min(score)][1])',
                    'summarise(x = score[time == "post"] - score[time == "pre"])', 'summarise(x = score[time == "post"][1] - score[time == "pre"][1])', 'summarise(x = score[which.max(day)] - score[which.min(day)])', 'summarise(x = pet[score > mean(score)][1])',
                    'summarise(n = n(), x = pet[score > mean(score)][1])', 'mutate(x = score - score[time == "pre"])', 'mutate(x = score / score[time == "pre"][1])', 'mutate(x = score - score[day == min(day)])', 'mutate(base = score[time == "pre"], x = score - base)',
                    'filter(score > score[time == "pre"])', 'filter(score > score[day == min(day)])', 'summarise(x = sum(time[score > 40] == "post"))', 'summarise(x = any(time[score > 40] == "post"))')) {
      eval(parse(text = sprintf("same(west |> dplyr::group_by(who) |> dplyr::%s, of = trial, more = TRUE)", gsub("(first|last)\\(", "dplyr::\\1(", asked))))
      # With `.by` the message has the whole step for a word of its own that takes one, and `dplyr::first` is told that it is another function.
      if (!grepl("which|base =|first|last|sum|any", asked)) eval(parse(text = sprintf("same(west |> dplyr::%s, .by = who), of = trial, more = TRUE)", gsub("(first|last)\\(", "dplyr::\\1(", sub("[)]$", "", asked)))))
    }
    # Two questions have a first row each, and `largest` of the names was the last in the alphabet. No `ends` here: which row came first is said.
    walk <- data.frame(id = 1:8, who = rep(c("a", "b"), each = 4), kind = c("cat", "dog", "dog", "cat", "dog", "dog", "cat", "cat"), pet = c("Tom", "Bello", "Luna", "Bo", "Rex", "Fi", "Zed", "Kim"),
                       fee = c(10, 45, 30, 60, 20, 25, 70, 35), seen = as.Date("2026-08-31") + 1:8)
    # In the second of these the day is empty once, so the order is in a column of its own. In the third a group has no fee at all.
    walks <- list(walk, transform(walk, seen = replace(seen, 3, NA), when = 1:8), transform(walk, fee = replace(fee, c(2, 5:8), NA)))
    for (asked in c('summarise(n = dplyr::n(), x = first(pet[kind == "dog"]), y = first(pet[kind == "cat"]))', 'summarise(x = first(pet[kind == "dog"]), y = last(pet[kind == "cat"]))', 'summarise(x = fee[kind == "dog"][1] - fee[kind == "cat"][1])',
                    'summarise(n = dplyr::n(), x = last(fee[kind == "dog"]) - first(fee[kind == "dog"]))', 'summarise(n = dplyr::n(), x = pet[kind == "dog" & id > 2][1], y = pet[kind == "cat"][1])', 'summarise(x = pet[kind == "dog"][1], n = dplyr::n())',
                    # Beside a plain `last`, the rows stay in the reader's order. `head(x, 1)` and `nth(x, -1)` are the two ends in other words.
                    'summarise(x = first(pet[kind == "dog"]), y = last(pet), n = dplyr::n())', 'summarise(x = last(pet[kind == "dog"]), y = first(pet))', 'summarise(x = pet[which.max(id)], y = first(pet))', 'mutate(x = fee - first(fee[kind == "dog"]), y = dplyr::lag(fee))',
                    # Two values with two orders never share one `sort`.
                    'mutate(x = first(pet[kind == "dog"]), y = dplyr::row_number())', 'summarise(x = first(pet[kind == "dog"]), y = paste(pet, collapse = ", "))', 'summarise(x = pet[which.max(id)], y = paste(pet, collapse = ", "))',
                    'summarise(x = pet[which.max(id)], y = first(pet[kind == "dog"]))', 'summarise(x = fee[id == min(id)], y = last(pet[kind == "dog"]))', 'summarise(x = pet[which.max(id)], y = pet[which.min(id)], z = first(pet[kind == "cat"]))',
                    'summarise(x = head(pet[kind == "dog"], 1))', 'summarise(x = tail(pet[kind == "dog"], 1), n = dplyr::n())', 'summarise(x = dplyr::nth(pet[kind == "dog"], 1))', 'summarise(x = dplyr::nth(pet[kind == "dog"], -1))',
                    'mutate(x = fee - first(fee[kind == "dog"]), y = last(fee[kind == "cat"]))', 'filter(id > first(id[kind == "dog"]))', 'summarise(n = dplyr::n(), x = first(id[id > mean(id)]), y = first(id[id < mean(id)]))'))
      for (each in walks) eval(parse(text = sprintf("same(west |> dplyr::group_by(who) |> dplyr::%s, of = each |> keep(id > 0), more = TRUE)", gsub("(first|last)\\(", "dplyr::\\1(", asked))))
    for (asked in c("summarise(x = pet[which.max(fee)], n = 1)", "summarise(x = pet[which.max(fee)])", "summarise(x = pet[which.min(fee)], y = pet[which.max(fee)])"))
      eval(parse(text = sprintf("same(west |> dplyr::group_by(who) |> dplyr::%s, of = walks[[3]][1:4, ] |> keep(id > 0), more = TRUE)", asked)))
    # **Two rows with one weight are two rows** (2026-12-28): the name of one and the id of the other were given as one animal. In `equals` two rows
    # of each group share the largest fee, the smallest, and the day.
    equals <- transform(walk, fee = c(60, 10, 60, 10, 20, 70, 20, 70), day = c(1, 1, 2, 2, 1, 1, 2, 2))
    for (of in list(equals |> sort(id), equals |> sort(day), equals |> sort(kind)))
      for (asked in c('summarise(i = id[which.max(fee)], x = pet[which.max(fee)], y = last(pet))', 'summarise(i = id[which.min(fee)], x = pet[which.min(fee)], y = paste(pet, collapse = ", "))', 'summarise(n = dplyr::n(), i = last(id[kind == "dog"]), x = last(pet[kind == "dog"]))',
                      'summarise(n = dplyr::n(), i = first(id[kind == "dog"]))', 'summarise(i = first(id[kind == "dog"]), x = first(pet[kind == "dog"]), y = last(pet[kind == "cat"]))', 'mutate(x = pet[which.max(fee)], i = id[which.max(fee)], y = dplyr::row_number())',
                      'summarise(i = id[which.max(fee)], x = pet[which.max(day)], y = first(pet[kind == "cat"]))'))
        eval(parse(text = sprintf("same(west |> dplyr::group_by(who) |> dplyr::%s, of = of, more = TRUE)", gsub("(first|last)\\(", "dplyr::\\1(", asked))))
    for (asked in c("dplyr::summarise(x = pet[which.max(fee)], y = pet[which.min(fee)], .by = who)", "dplyr::summarise(n = dplyr::n(), x = pet[which.max(fee)], y = pet[which.min(fee)], .by = who)"))
      check(paste("and where the later of two equals is taken, it is said:", asked), grepl("Where two rows share the largest `fee`, `last` takes the later one", tryCatch(collect(eval(parse(text = paste("equals |> sort(id) |>", asked)))), error = conditionMessage), fixed = TRUE), TRUE)
    # A `sort` of the reader's by two columns, or by one with a gap, is an order as well: the place of each row in it is a column.
    for (of in list(walk |> sort(kind, id), transform(walk, fee = replace(fee, 2, NA)) |> sort(fee)))
      for (asked in c('summarise(x = first(pet[kind == "dog"]), y = last(pet))', 'summarise(n = dplyr::n(), x = last(pet[kind == "dog"]))', 'mutate(x = first(pet[kind == "cat"]), y = dplyr::lag(pet))'))
        eval(parse(text = sprintf("same(west |> dplyr::group_by(who) |> dplyr::%s, of = of, more = TRUE)", gsub("(first|last)\\(", "dplyr::\\1(", asked))))
    said_of <- function(asked) tryCatch(collect(asked), error = conditionMessage)
    check("what the value's own line says is not said twice", length(strsplit(said_of(transform(walk, note = replace(pet, 2, NA)) |> keep(id > 0) |> dplyr::mutate(z = ifelse(!grepl("o", note), "a", "b"))), "as R does", fixed = TRUE)[[1L]]), 2L)
    check("the line says what the first row goes by", grepl("`first` goes by `seen` here, and not by the order that the rows stand in", said_of(walk |> keep(id > 0) |> dplyr::summarise(x = pet[kind == "dog"][1], .by = who)), fixed = TRUE), TRUE)
    check("and nothing where the reader has put them in order", grepl("goes by", said_of(walk |> sort(id) |> dplyr::summarise(x = pet[kind == "dog"][1], .by = who)), fixed = TRUE), FALSE)
    check("a group with no fee has no row beside the largest", grepl("drop_missing(fee) |> sort(fee, desc = TRUE)", said_of(walks[[3]] |> keep(id > 0) |> dplyr::summarise(x = pet[which.max(fee)], .by = who)), fixed = TRUE), TRUE)
    check("the second of some rows is asked of those rows", grepl('keep(kind == "dog") |> add(place = row_number(), by = who) |> keep(place == 2)', said_of(walk |> keep(id > 0) |> dplyr::group_by(who) |> dplyr::summarise(x = dplyr::nth(pet[kind == "dog"], 2))), fixed = TRUE), TRUE)
    ends(trial |> dplyr::summarise(x = pet[time == "mid"][1], .by = who), "A group with none of those rows is not in the answer. `.by` is `by` here")
    # **Every kind of question in every place that it can stand** (2026-12-28). R's `%in%` and `grepl` say no where there is nothing, and its other
    # questions say nothing, so the line has the answer for those two and for no other. They are built and not listed.
    for (q in c('kind %in% "dog"', 'grepl("o", kind)', 'grepl("^d", kind)', "(fee > 40)", '(kind == "dog")', "between(fee, 20, 50)", "is.na(fee)")) {
      for (place in c("filter(Q)", "filter(!Q)", "filter(id > 2, !Q)", "filter(!(Q | id > 6))", "filter(!(Q & id > 2))", "filter((Q) == (id > 4))", "filter(!Q & id > 2)", "mutate(z = Q)", "mutate(z = !(Q | id > 6))",
                      "mutate(z = (Q) == (id > 4))", "mutate(z = (Q) + (id > 4))", 'mutate(z = case_when(!Q ~ "a", TRUE ~ "b"))', 'mutate(z = case_when((Q) == (id > 4) ~ "a", .default = "b"))',
                      'mutate(z = if_else(!Q, "a", "b", missing = "none"))', "filter(any(Q, na.rm = TRUE) != any(id > 4), .by = vet)", "filter(!all(Q, na.rm = TRUE), .by = vet)",
                      "group_by(vet) |> dplyr::summarise(z = sum(id[!Q], na.rm = TRUE))", "group_by(vet) |> dplyr::summarise(z = sum(id[!(Q | id > 6)], na.rm = TRUE))", "group_by(vet) |> dplyr::summarise(z = sum(id[(Q) == (id > 4)], na.rm = TRUE))", "group_by(vet) |> dplyr::summarise(z = n_distinct(id[!Q], na.rm = TRUE))",
                      "group_by(vet) |> dplyr::mutate(z = sum(id[!Q], na.rm = TRUE))", "group_by(vet) |> dplyr::filter(sum(id[!Q], na.rm = TRUE) > 5)")) {
        eval(parse(text = sprintf("same(west |> dplyr::%s, of = visits, more = TRUE)", gsub("Q", sub("between", "dplyr::between", q), gsub("\\b(case_when|if_else|n_distinct)[(]", "dplyr::\\1(", place), fixed = TRUE))))
      }
      for (place in c("summarise(z = dplyr::first(id[which(!Q)]), n = dplyr::n())", "summarise(z = dplyr::last(id[which(Q)]), n = dplyr::n(), end = dplyr::last(id))"))
        eval(parse(text = sprintf("same(west |> dplyr::group_by(vet) |> dplyr::%s, of = visits |> sort(id), more = TRUE)", gsub("Q", sub("between", "dplyr::between", q), place, fixed = TRUE))))
    }
    for (q in c('kind %in% "dog"', 'grepl("o", kind)')) eval(parse(text = sprintf('same(west |> dplyr::mutate(z = ifelse(!%s, "a", "b")), of = visits)', q)))
    check("and what `first_present` answers there is said", grepl("Where `kind` is missing, `first_present` gives `FALSE`, as R does", said(visits |> dplyr::filter((!grepl("o", kind)) == (id > 4))), fixed = TRUE), TRUE)
    # And nothing is said of a missing one that `ifelse` would give, because there is none.
    check("an `ifelse` over a `%in%` is told nothing of a missing answer", grepl("gives a missing one", said(visits |> dplyr::mutate(z = ifelse(!(kind %in% "dog"), "a", "b"))), fixed = TRUE), FALSE)
    same(west |> dplyr::group_by(vet) |> dplyr::summarise(paid = !all(is.na(fee))), of = visits)
    same(west |> dplyr::group_by(vet) |> dplyr::summarise(both = all(c("dog", "cat") %in% kind)), of = visits)
    same(west |> dplyr::group_by(vet) |> dplyr::summarise(paid = all(na.omit(fee > 30))), of = visits)
    same(west |> dplyr::group_by(vet) |> dplyr::summarise(paid = any(na.omit(fee) > 40)), of = visits)
    same(west |> dplyr::group_by(vet) |> dplyr::summarise(paid = all(fee > 30, na.rm = TRUE)), of = visits)
    # A rank passes over a row with nothing to rank, and `take` would take it.
    same(west |> dplyr::filter(dplyr::min_rank(dplyr::desc(fee)) <= 1, .by = vet), of = visits, more = TRUE)
    check("no `take` is told beside a rank over a gap", grepl("take(1", said(visits |> dplyr::filter(dplyr::min_rank(dplyr::desc(fee)) <= 1, .by = vet)), fixed = TRUE), FALSE)
    # The column that a step made is the table's, whatever the session holds by its name.
    found <- 5
    same(west |> dplyr::mutate(share = found / sum(found)), of = visits |> summarize(found = row_count(), by = vet))
    ends(west |> dplyr::group_by(product) |> dplyr::summarise(kept = dplyr::last(na.omit(cost))), "`|> drop_missing(cost) |> sort(")
    ends(west |> dplyr::group_by(product) |> summarize(n = row_count()), paste0(groups, ": `summarize(n = row_count(), by = product)`"))
    ends(west |> dplyr::group_by(product) |> dplyr::mutate(profit = revenue - cost),
         paste0(groups, ". The grammar's word for `mutate` is `add`: `add(profit = revenue - cost, by = product)`"))
    # The steps between are read, so an order that was said is known.
    ends(west |> dplyr::group_by(product) |> dplyr::arrange(dplyr::desc(cost)) |> dplyr::slice(1),
         paste0(groups, ". The grammar's word for `slice` is `take`. The whole of it: `sort(cost, desc = TRUE) |> take(1, by = product)`"))
    ends(west |> dplyr::group_by(product) |> dplyr::left_join(makers, by = "product") |> dplyr::summarise(makers = dplyr::n_distinct(maker)),
         "The whole of it: `join(makers, by = product) |> summarize(makers = unique_count(maker), by = product)`")
    ends(west |> dplyr::distinct(product, dear = revenue > 150), "For those values alone, once each: `|> add(dear = revenue > 150) |> pick(product, dear) |> drop_duplicates()`")
    ends(west |> dplyr::group_by(product) |> dplyr::slice(1), ") |> take(1, by = product)`")
    # A step that god has no word for shows no other step in its place, and one with more wrong in it is told that.
    ends(nrow(west |> dplyr::group_by(product)), paste0(groups, ": `summarize(rows = row_count(), by = product)`"))
    ends(west |> dplyr::group_by(product) |> dplyr::pull(cost), paste0(groups, ", as `by = product`. `summarize` makes one row of each group, and `add` puts its answer beside every row. god has no word for `pull`"))
    ends(west |> dplyr::group_by(product) |> dplyr::summarise(spent = sum(revnue)), paste0(groups, ", as `by = product`. There is no column called `revnue`."))
    ends(west |> dplyr::group_by(prodct) |> dplyr::summarise(spent = sum(revenue)), "There is no column called `prodct`. Did you mean `product`?")
    if (requireNamespace("tidyr", quietly = TRUE)) {
      ends(west |> sort(revenue) |> dplyr::group_by(product) |> tidyr::fill(cost), ": `add(cost = latest(cost), by = product)`")
      ends(west |> sort(revenue) |> tidyr::fill(cost, .by = product), ": `add(cost = latest(cost), by = product)`")
      ends(west |> tidyr::fill(cost, .direction = "downup"), "To fill the cells that are left, sort the other way round and write it again")
    }
    ends(west |> dplyr::slice(2:3), "`collect(pipeline) |> slice(2:3)`")
    # dplyr's ways to hand several columns to one place.
    ends(west |> dplyr::arrange(dplyr::across(c(product, cost))), "needs no `across`: sort(product, cost)")
    ends(west |> dplyr::arrange(dplyr::across(c(product, cost), desc)), "needs no `across`: sort(product, cost, desc = c(product, cost))")
    ends(west |> dplyr::arrange(dplyr::pick(product, cost)), "needs no `pick`: sort(product, cost)")
    ends(west |> dplyr::arrange(dplyr::across(dplyr::starts_with("c"))), "`sort` takes columns by name, one after another")
    ends(west |> summarize(n = row_count(), by = across(c(product, cost))), "`by` takes its columns by their names, and needs no `across`: by = c(product, cost)")
    ends(west |> dplyr::summarise(n = n(), .by = dplyr::across(dplyr::all_of(wanted))), "`by` takes each column by its name, and")
    ends(west |> dplyr::right_join(makers, by = "product"), "is `join`. Keeping every row of the other table is the same join, starting from the other table")
    ends(west |> dplyr::filter(product %in% makers$product), "write keep(matching(makers, by = product))")
    ends(west |> dplyr::mutate(best = max(dplyr::c_across(dplyr::all_of(wanted)))), "largest(where(is_in(name, wanted)))")
    ends(west |> dplyr::slice_max(revnue), "There is no column called `revnue`. Did you mean `revenue`?")
    ends(west |> dplyr::slice_max(revenue, prop = 0.5), "`take` counts rows, and takes no share of them")
    ends(west |> dplyr::slice_max(revenue - cost, n = 2), "`|> add(key = revenue - cost) |> sort(key, desc = TRUE) |> take(2, ties = TRUE)`")
    ends(west |> subset(revenue > 100, select = c(region, cost)),
         "The grammar's word for the rows is `keep`, and `pick` for the columns: `keep(revenue > 100) |> pick(region, cost)`")
    # `head(2)` is the first two rows, and `head(-2)` all but the last two, which was told to be `take(10)`.
    ends(west |> head(-2), "`collect(pipeline) |> head(-2)`")
    ends(west |> dplyr::relocate(cost, .before = product), "is `pick`, which holds its columns in the order written: `pick(region, cost, all_but(region, cost))`")
    ends(west |> dplyr::pull(revenue), "`collect(pipeline) |> pull(revenue)`")
    check("and a table of R's own is dplyr's still", nrow(dplyr::filter(sales, .data$region == "West")), 4L)
  }
  # **`across(all_of(wanted), mean)`** was told that `wanted` holds two values where one goes.
  told <- said(collect(west |> summarize(across(all_of(wanted), mean), by = product)))
  check("the reader's own word stands in the line", line_of(told), "summarize(where(is_in(name, wanted), average(value)), by = product)")
  check("and the line answers", collect(eval(parse(text = paste("west |>", line_of(told)))))$revenue, c(225, 150))
  check("a question of any of them too", line_of(said(collect(west |> keep(if_any(all_of(wanted), ~ .x > 250))))), "where_any(is_in(name, wanted), value > 250)")
  # **What asks through vctrs** went through the parts of the plan, and answered for each of them.
  if (requireNamespace("purrr", quietly = TRUE)) {
    asks <- function(told, line) paste0("a pipeline is a plan for a table, and `", told, "` asks the plan for what the table has. Nothing has run yet: `collect(pipeline) |> ",
                                        line, "` asks the table it makes")
    check("`map` over a pipeline is told to collect first", said(west |> purrr::map(class)), asks("map", "map(class)"))
    check("and so is a `map` that a function of the reader's calls", local({ of_each <- function(t) purrr::map_int(t, length); said(of_each(west)) }),
          asks("map_int", "map_int(length)"))
    check("a pipeline that comes second is collected in its place", said(purrr::map2(list(1), west, identity)),
          paste0("a pipeline is a plan for a table, and `map2` asks the plan for what the table has. Nothing has run yet: ",
                 "`map2(list(1), collect(west), identity)` asks the table it makes"))
  }
})

# **A column that a text names** (2026-12-27). `get("price")` was told to let R answer first, which has no `price`, and `.data[[wanted]]` was
# told the name that `wanted` holds today. What is told now is the reader's own step, and each line is run.
local({
  priced <- data.frame(id = 1:4, shop = c("Ulm", "Ulm", "Bonn", NA), price = c(3, 150, 0, NA))
  wanted <- "price"
  sym <- as.name
  told <- function(asked) tryCatch({ collect(eval(asked)); "it answered" }, error = function(e) strsplit(trimws(conditionMessage(e)), "\n")[[1L]][[1L]])
  for (case in list(
    list(quote(priced |> add(x = get("price") * 2)), quote(priced |> add(x = price * 2))),
    list(quote(priced |> keep(!!sym("price") > 2)), quote(priced |> keep(price > 2))),
    list(quote(priced |> sort(!!sym("price"))), quote(priced |> sort(price))),
    list(quote(priced |> summarize(n = row_count(), by = .data[["shop"]])), quote(priced |> summarize(n = row_count(), by = shop))),
    list(quote(priced |> add(x = .data[[wanted]] * 2)), quote(priced |> add(x = price * 2))),
    list(quote(priced |> keep(!!sym(wanted) > 2)), quote(priced |> keep(price > 2))),
    list(quote(priced |> sort(.data[[wanted]])), quote(priced |> sort(price))),
    list(quote(priced |> summarize(m = mean(get(wanted), na.rm = TRUE), by = shop)), NULL),
    list(quote(priced |> pick(!!sym(wanted))), quote(priced |> pick(price)))
  )) {
    said <- told(case[[1L]])
    shown <- paste(deparse(case[[1L]], width.cutoff = 500L), collapse = " ")
    line <- sub("^.*: `([^`]*)`$", "\\1", said)
    if (!startsWith(line, "eval(")) line <- paste("priced |>", line)
    answer <- if (is.null(case[[2L]])) said else tryCatch(collect(eval(parse(text = line))), error = function(e) said)
    check(sprintf("the line for a column that a text names: %s", shown), answer,
          if (is.null(case[[2L]])) paste0("`get(wanted)` is the column whose name `wanted` holds. god has no word for that, so put the name into the pipeline as you ",
                                          "build it: `eval(bquote(priced |> summarize(m = mean(.(as.name(wanted)), na.rm = TRUE), by = shop)))`") else collect(eval(case[[2L]])))
  }
  # In a function of the reader's, the caller writes the name.
  in_order <- function(table, column) table |> sort({{ column }})
  check("`{{ column }}` is told how the name goes in", told(quote(in_order(priced, price))), paste0(
    "`{{ column }}` is the column whose name the caller writes there. god has no word for that, so put the name into the pipeline as you build it: ",
    "`eval(bquote(table |> sort(.(substitute(column)))))`"))
  in_order <- function(table, column) eval(bquote(table |> sort(.(substitute(column)))))
  check("and that line answers", collect(in_order(priced, price))$price, c(0, 3, 150, NA))
  # A value is a value still.
  above <- function(table, limit) table |> keep(price > {{ limit }})
  check("a value in the same braces is a name alone", grepl("so write `limit`", told(quote(above(priced, 2))), fixed = TRUE), TRUE)

  # **dplyr's `summarise` and `rename` looked for the caller's own values from inside of god** (2026-12-27).
  if (requireNamespace("dplyr", quietly = TRUE)) {
    spent <- function(table) { rate <- 5; table |> keep(id > 0) |> dplyr::summarise(n = total(price * rate)) }
    check("a value of a function's own is read by dplyr's `summarise`", collect(spent(priced))$n, 765)
    marked <- function(table) { old <- "price"; table |> keep(id > 0) |> dplyr::rename(where(name == old, join_text("a_", name))) }
    check("and by its `rename`", names(collect(marked(priced))), c("id", "shop", "a_price"))
  }
})

# **A class with no end** (2026-12-27): `cut(price, c(0, 100, Inf))` was told that god cannot write `Inf`, and the grammar says it with no
# number there. Each line is run, and its classes are held to R's own.
local({
  priced <- data.frame(id = 1:5, price = c(3, 150, 0, NA, 100))
  above <- c(0, 100, Inf)
  named <- c("low", "high")
  classes <- function(asked) {
    asked <- substitute(asked)
    told <- tryCatch({ collect(eval(call("add", priced, class = asked))); "it answered" }, error = function(e) conditionMessage(e))
    line <- sub("^[^`]*`[a-zA-Z]+`[^`]*`([^`]*)`.*", "\\1", strsplit(trimws(told), "\n")[[1L]][[1L]])
    ours <- tryCatch(collect(eval(call("add", priced, class = str2lang(line))))$class, error = function(e) told)
    check(sprintf("the classes are R's: %s", paste(deparse(asked, width.cutoff = 500L), collapse = " ")), as.character(ours), as.character(eval(asked, priced)))
  }
  classes(cut(price, c(0, 100, Inf), labels = c("low", "high")))
  classes(cut(price, c(-Inf, 100, Inf), labels = c("low", "high")))
  classes(cut(price, c(0, 100, Inf), right = FALSE, labels = c("low", "high")))
  classes(cut(price, above, labels = named))
  classes(cut(price, breaks = above))
  classes(cut(price, c(0, 100, Inf), labels = FALSE))
  classes(findInterval(price, c(0, 100)))
})

# **A time in the form that `strptime` gives it** is the same time, and its clock was read in UTC with nothing said (2026-12-27).
local({
  zone <- Sys.getenv("TZ", NA)
  on.exit(if (is.na(zone)) Sys.unsetenv("TZ") else Sys.setenv(TZ = zone))
  Sys.setenv(TZ = "America/Chicago")
  visits <- data.frame(id = 1:2)
  visits$at <- strptime(c("2026-01-15 08:30", "2026-07-15 18:30"), "%Y-%m-%d %H:%M")
  notes <- character()
  hours <- function() withCallingHandlers(collect(visits |> add(h = hour(at)))$h, message = function(m) { notes <<- c(notes, conditionMessage(m)); invokeRestart("muffleMessage") })
  check("the hour of a `POSIXlt` is worked out in UTC", hours(), c(14, 23))
  line <- sub(".*first: ([^\n]*)\n.*", "\\1", notes)
  check("and the note says so, with the line that takes the zone away", line, 'visits$at <- as.POSIXct(as.POSIXlt(visits$at), tz = "UTC")')
  eval(parse(text = line))
  check("which gives the clock that the table shows", hours(), c(8, 18))
})

# --- dplyr masks god, and the sentence still runs ----------------------------
# The verbs above shadow other people's names and pay for it with a message.
# This is the other direction, and the common one: dplyr attached after god owns
# `collect`, `pick`, `rename` and `summarize`, and a pipeline handed to one of
# them reached a generic with no method for it. Three of the four are generics,
# so god registers a method on each. `pick` is not one, and cannot be reached.
cat("\ndplyr masks god, and the sentence still runs\n")

# **Asked before dplyr is, because asking for it loads it.** Registering from
# `.onLoad` with `requireNamespace` would load dplyr for everyone who has it
# installed, in every session that never mentions it. The hook god leaves
# instead costs a session nothing until dplyr actually arrives.
#
# **And asked in a fresh session**, because the book's guards above run pages
# in this one, and a page that calls `dplyr::summarize` loads dplyr whatever god
# does. The two-languages appendix is one, and the day it gained a tabset the
# agreement guard ran it and this check answered for the page rather than god.
fresh <- system2(
  file.path(R.home("bin"), "Rscript"),
  c("-e", shQuote(sprintf(paste0(
    'suppressMessages(if (dir.exists("%1$s") && requireNamespace("pkgload", quietly = TRUE)) ',
    'pkgload::load_all("%1$s", export_all = FALSE, quiet = TRUE) else library(god)); ',
    'cat(isNamespaceLoaded("dplyr"), isNamespaceLoaded("knitr"))'), pkg_src))),
  stdout = TRUE, stderr = FALSE
)
check("loading god does not load dplyr", strsplit(tail(fresh, 1L), " ")[[1]][[1]], "FALSE")
# **Nor knitr**, since 2026-10-28. It was asked for at load, and that was 55 of
# the 58 ms `library(god)` took wherever knitr was installed.
check("nor knitr", strsplit(tail(fresh, 1L), " ")[[1]][[2]], "FALSE")

if (!requireNamespace("dplyr", quietly = TRUE)) {
  cat("  dplyr is not installed, so the rest of these are skipped\n")
} else local({
  masked <- sales |> keep(region == "West")

  check("dplyr's collect reaches the pipeline", nrow(dplyr::collect(masked)), 4L)

  # The bar is not that each does something reasonable. It is that each writes
  # *the same sentence* the unmasked call writes, because the fix is finished
  # only when the attach order stops being observable.
  check("dplyr's rename writes god's sentence",
        format(dplyr::rename(masked, area = region)),
        format(rename(masked, area = region)))
  check("dplyr's summarize writes god's sentence",
        format(dplyr::summarize(masked, takings = total(revenue))),
        format(summarize(masked, takings = total(revenue))))

  # `by` names columns and the grammar reads it unevaluated, so forwarding it as
  # a value would hand god the symbol `by` instead of the column. This is the
  # check that catches that.
  check("and carries `by`, which cannot be forwarded",
        format(dplyr::summarize(masked, takings = total(revenue), by = product)),
        format(summarize(masked, takings = total(revenue), by = product)))

  # `summarize` is an alias dispatching through `summarise`, so a method
  # registered under the American spelling is one nothing would ever call.
  check("the British spelling is the same generic",
        format(dplyr::summarise(masked, takings = total(revenue))),
        format(summarize(masked, takings = total(revenue))))

  # **Two matching sentences are not two working sentences.** The checks above
  # compare text, and text agreed while both sides said `sum(revenue)`, which the
  # grammar has no word for — the engine refuses it and neither `format` call
  # ever asked. So the masked sentence is run here, and the rows are read back.
  answered <- dplyr::collect(
    dplyr::summarize(masked, takings = total(revenue), by = product) |> sort(product)
  )
  check("and the masked sentence runs, rather than only matching",
        answered$takings, c(450, 300))

  # **A canary rather than a note of defeat.** dplyr's `pick` reads the data mask
  # of the verb around it and is not a generic, which is why no method can be
  # registered for it and `god::pick` is the only repair. Should this ever fail,
  # dplyr has made it one and god should register a method there too.
  check("dplyr's pick is not a generic, so no method can reach it",
        grepl("UseMethod", paste(deparse(body(dplyr::pick)), collapse = " "), fixed = TRUE),
        FALSE)
})

# **A process that `parallel` makes by a fork answers** (2026-12-26). It holds its parent's DuckDB and
# none of the threads that answer in it, so `mclapply` after a first sentence never came back.
if (.Platform$OS.type == "unix") {
  apart <- data.frame(few = 1:3)
  asked <- nrow(collect(apart |> keep(few > 1)))
  job <- parallel::mcparallel(nrow(collect(apart |> keep(few > 1))))
  told <- parallel::mccollect(job, wait = FALSE, timeout = 30)
  if (is.null(told)) tools::pskill(job$pid, tools::SIGKILL)
  invisible(suppressWarnings(parallel::mccollect(job)))
  check("a process made by a fork answers", c(asked, told[[1L]]), c(2, 2))
  check("and the session it was made from still does", nrow(collect(apart |> keep(few > 1))), 2)
}

# **gog draws from a pipeline by these two names**: its class, and `as.data.frame` for the
# table. That the two draw together is tested on gog's side.
gog_reads <- data.frame(revenue = c(100, 120)) |> take(1)
check("a pipeline has the class gog reads", inherits(gog_reads, "god_pipeline"), TRUE)
check("and its table is as.data.frame()", as.data.frame(gog_reads)$revenue, 100)

cat(sprintf("\n%d passed, %d failed\n", passed, failed))
if (failed > 0) quit(status = 1)
