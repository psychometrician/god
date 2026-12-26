# The verbs, as R.
#
# **Every function here is a syntax builder.** It arranges words into the
# grammar's own text and hands that over; it decides nothing about what the words
# mean. Whether a column exists, whether an aggregation may appear where it was
# written, what an empty group comes out as — none of that is answerable here,
# and answering it here would answer it twice, once per language, with two
# answers that drift.
#
# So the whole of this file is: capture what the caller wrote without evaluating
# it, hand each expression to the translator, and join the results with `then`.
# The result is a sentence in the canonical text, and the canonical text is what
# the grammar reads. A verb that needed to know something about the data would be
# a verb in the wrong place.
#
# **A verb returns a pipeline, not a table**, and that is a safety property as
# much as a laziness one (§4.9). These names shadow other people's — `sort` is
# base R's, `keep` is purrr's, `summarize` is dplyr's — and a shadowed function
# that receives a pipeline has no method for it and stops. A verb that returned a
# data frame would instead hand a plausible object to the wrong function and get
# a plausible answer back.

# What each verb shadows, for the message it owes when it is called on something
# that is not a table.
#
# Only `sort` shadows a base R function among the six. The rest collide with
# packages a reader may or may not have attached, and a message naming a package
# they do not have would be worse than one naming none.
god_shadowed <- c(sort = "base::sort")

#' Keep the rows where a condition holds
#'
#' @param .data A table, or a pipeline.
#' @param condition A condition, written in R: `region == "West"`.
#' @param ... Nothing. An argument of another package's, or a second one of
#'   these, is refused here in god's words.
#' @return A pipeline. Print it, or `collect()` it, to get a table.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |> keep(region == "West")
#' #>   region revenue
#' #> 1   West     100
#' #> 2   West     150
#' @export
keep <- function(.data, condition, ...) {
  god_nothing_else(as.list(substitute(list(...)))[-1L], "keep", substitute(condition))
  pipeline <- god_head(.data, substitute(.data), "keep")
  condition <- substitute(condition)

  # **A condition can name a table, which no other expression does.**
  # `keep(matching(products, by = id))` reads `products` without any verb
  # mentioning it, so the tables it names are collected here and registered
  # exactly as a verb's would be. Missing this is silent until the engine
  # reports a table it was never handed.
  here <- parent.frame()
  called <- character()
  for (name in god_tables_named(condition)) {
    found <- god_look_up(name, here)
    if (is.null(found)) {
      god_stop(sprintf("`matching` names a table called `%s`, and there is no such table here", name), call. = FALSE)
    }
    other <- god_other(name, found)
    pipeline <- god_use_table(pipeline, other$name, other$table)
    called[[name]] <- other$name
  }

  condition <- god_settle(condition, god_asked(pipeline, here, "keep"))
  # The asking scope, for a refusal that has to say whether a name held a
  # table: `is_in(region, stocked)` is told `matching` when it did.
  # And what the sentence calls each table a `matching` names.
  .god$asking <- here
  .god$called <- called
  on.exit({ .god$asking <- NULL; .god$called <- NULL }, add = TRUE)
  god_step(pipeline, sprintf("keep where %s", god_keep_condition(condition)))
}

# A `keep`'s condition, which is the one place a question may be asked of many
# columns at once.
#
# **`where_any` and `where_every` rather than `any` and `every`.** The grammar's
# own words are the short ones, and R could use them here — it never evaluates
# this expression, so `any` would only ever be a symbol. Python cannot: it
# evaluates, and `any` is one of its builtins, which the vocabulary has avoided
# shadowing since `total` was chosen over `sum`. One spelling in both bindings is
# worth more than each matching the text form separately, so both compound the
# two words the way `take_last` and `first_present` already do.
god_keep_condition <- function(e) {
  if (is.call(e)) {
    word <- as.character(e[[1L]])
    if (identical(word, "where_any") || identical(word, "where_every")) {
      parts <- god_match_arguments(word, as.list(e)[-1L])
      if (length(parts) != 2L) {
        god_stop(
          sprintf(
            "`%s` takes a question about a column's name and then the question to ask of each one: %s(starts_with(name, \"q\"), value > 3)",
            word, word
          ),
          call. = FALSE
        )
      }
      return(sprintf(
        "%s %s as %s",
        if (identical(word, "where_every")) "every" else "any",
        god_pick_condition(parts[[1L]]),
        god_expr(god_mark_value(parts[[2L]]))
      ))
    }
  }
  god_expr(e)
}

# What a verb makes: `margin = revenue - cost`, and `where(question, value)` for
# one value from each of many columns.
#
# **The two stand beside each other in any number** (2026-12-22), and the answer
# holds them in the order they were written.
god_made <- function(given, verb) {
  # A leading comma is an empty first place, and reading it into `first`
  # stopped in R's words, `argument "first" is missing` (2026-12-06).
  if (length(given)) god_no_empty_place(given, verb)
  god_no_dplyr_across(given, verb)
  names <- if (is.null(names(given))) rep("", length(given)) else names(given)
  rules <- vapply(seq_along(given), function(i) {
    !nzchar(names[[i]]) && is.call(given[[i]]) && identical(given[[i]][[1L]], as.name("where"))
  }, logical(1))
  if (!any(rules)) return(god_assignments(given, verb))
  parts <- character()
  for (i in seq_along(given)) {
    parts <- c(parts, if (rules[[i]]) god_across(given[[i]], verb) else god_assignments(given[i], verb))
  }
  paste(parts, collapse = ", ")
}

# One `where(question, value)`, and the names its answers take.
god_across <- function(rule, verb) {
  parts <- god_match_arguments("where", as.list(rule)[-1L])
  if (!length(parts) %in% 2:3) {
    god_stop(
      sprintf(
        "`%s(where(...))` has to say what to make of each column: where(starts_with(name, \"q\"), value * 2)",
        verb
      ),
      call. = FALSE
    )
  }
  named <- if (length(parts) == 3L) {
    if (!is.character(parts[[3L]]) || length(parts[[3L]]) != 1L) {
      god_stop("`name` says what to call each answer, in quotes, with `{name}` for the column's own name: name = \"{name}_average\"", call. = FALSE)
    }
    sprintf(" name %s", god_text(parts[[3L]]))
  }
  sprintf("where %s as %s%s", god_pick_condition(parts[[1L]]), god_expr(god_mark_value(parts[[2L]])), if (is.null(named)) "" else named)
}

# **dplyr's `across` is told `where`, with the reader's own columns**
# (2026-12-22). It was told to name the column it makes, which is the answer to
# another question: `across` is one value made from each of many columns, and
# that is what `where(...)` says here.
god_no_dplyr_across <- function(given, verb) {
  found <- Filter(function(x) is.call(x) && identical(x[[1L]], as.name("across")), given)
  if (!length(found)) return(invisible(NULL))
  parts <- as.list(found[[1L]])[-1L]
  columns <- if (length(parts)) parts[[1L]] else NULL
  named <- function(x) sprintf("\"%s\"", as.character(x))
  question <- if (is.symbol(columns)) {
    sprintf("name == %s", named(columns))
  } else if (is.call(columns) && identical(columns[[1L]], as.name("c")) &&
             all(vapply(as.list(columns)[-1L], is.symbol, logical(1)))) {
    sprintf("is_in(name, %s)", paste(vapply(as.list(columns)[-1L], named, ""), collapse = ", "))
  } else if (is.call(columns) && identical(columns, quote(where(is.numeric)))) {
    "kind == \"number\""
  } else if (nzchar(god_name_question(columns))) {
    god_name_question(columns)
  } else {
    "starts_with(name, \"q\")"
  }
  words <- c(mean = "average", sum = "total", median = "median", min = "smallest", max = "largest",
             sd = "standard_deviation", n_distinct = "unique_count", first = "first", last = "last")
  # One function, `mean`, or several in a `list(mean = mean, max = max)`, each
  # of which is a rule of its own here, with a `name` to keep its answers apart.
  asked <- if (length(parts) > 1L) parts[[2L]] else NULL
  several <- is.call(asked) && identical(asked[[1L]], as.name("list")) && length(asked) > 1L
  asked <- if (several) as.list(asked)[-1L] else list(asked)
  labels <- if (is.null(names(asked))) rep("", length(asked)) else names(asked)
  template <- parts[[".names"]]
  template <- if (is.character(template) && length(template) == 1L) gsub("{.col}", "{name}", template, fixed = TRUE)
  rules <- vapply(seq_along(asked), function(i) {
    how <- if (is.symbol(asked[[i]])) unname(words[as.character(asked[[i]])]) else NA_character_
    each <- if (!is.na(how)) {
      sprintf("%s(value)", how)
    } else if (identical(verb, "summarize")) {
      "average(value)"
    } else {
      "value * 2"
    }
    label <- if (nzchar(labels[[i]])) labels[[i]] else if (is.symbol(asked[[i]])) as.character(asked[[i]]) else as.character(i)
    called <- if (!is.null(template)) gsub("{.fn}", label, template, fixed = TRUE) else if (several) paste0("{name}_", label)
    sprintf("where(%s, %s%s)", question, each, if (is.null(called)) "" else sprintf(", name = \"%s\"", called))
  }, "")
  god_stop(sprintf(
    "`across` is dplyr's word for one answer from each of many columns. god asks which columns with `where`, and calls each one's value `value`: %s(%s)",
    verb, paste(rules, collapse = ", ")
  ), call. = FALSE)
}

# A second table this pipeline reads, checked and recorded.
#
# Shared by every place that reaches for one, so a table named in a condition
# gets the same treatment as a table named by a verb.
god_use_table <- function(pipeline, name, other) {
  other <- god_as_frame(other)
  if (!is.data.frame(other) && !god_is_there(other)) {
    if (!is.null(said <- god_not_read(other, paste0("`", name, "`")))) god_stop(said, call. = FALSE)
    god_stop(sprintf("`%s` is not a table", name), call. = FALSE)
  }
  tables <- .subset2(pipeline, "tables")
  if (!is.null(tables[[name]]) && !identical(tables[[name]], other)) {
    god_stop(
      sprintf("this pipeline already reads a different table called `%s`", name),
      call. = FALSE
    )
  }
  tables[[name]] <- other
  pipeline[["tables"]] <- tables
  pipeline
}

# The names of the columns a pipeline's tables hold, together.
god_held_columns <- function(pipeline) {
  tables <- .subset2(pipeline, "tables")
  unlist(lapply(tables, function(table) names(god_columns(table))), use.names = FALSE)
}

# The second table of a verb, and what the sentence calls it: the reader's own
# name for a data frame, and the name in parts for a table in the connection.
god_other <- function(written, other) {
  if (inherits(other, "god_connected")) {
    return(list(name = .subset2(other, "source"), table = .subset2(other, "tables")[[1L]]))
  }
  name <- god_sentence_name(as.character(written))
  god_remember(name, as.name(as.character(written)))
  list(name = name, table = other)
}

# Every table named by a `matching` anywhere inside an expression.
#
# The walk looks for the call rather than trusting a fixed argument position,
# because `not matching(...)` wraps it and a condition may nest it further.
god_tables_named <- function(e) {
  if (!is.call(e)) {
    return(character())
  }
  found <- character()
  head <- e[[1L]]
  args <- as.list(e)[-1L]

  if (is.symbol(head) && identical(as.character(head), "matching")) {
    named <- names(args)
    if (is.null(named)) named <- rep("", length(args))
    positional <- args[named == ""]
    if (length(positional) == 1L && is.symbol(positional[[1L]])) {
      found <- as.character(positional[[1L]])
    }
  }

  # **An empty argument is skipped, never bound** (round 15): `sales[1:2, ]`
  # holds one, the columns it leaves out, and a loop variable bound to it is a
  # missing argument, so `keep(revenue > mean(sales[sales$region == "West",
  # ]$revenue))` stopped in R's words, `argument "part" is missing`.
  for (i in seq_along(args)) {
    if (identical(args[[i]], quote(expr = ))) next
    found <- c(found, god_tables_named(args[[i]]))
  }
  unique(found)
}

#' Just these columns, or all but these
#'
#' @param .data A table, or a pipeline.
#' @param ... Column names. Wrap them in `all_but()` to name the ones to drop
#'   instead: `pick(all_but(cost))`. The two go together, and the answer holds
#'   them in the order written: `pick(revenue, all_but(revenue))` puts
#'   `revenue` first. `where()` asks about a column's name or what it holds:
#'   `pick(where(starts_with(name, "q")))`.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West", "North"),
#'   product = c("Widget", "Gadget", "Doohickey", "Widget"),
#'   revenue = c(100, 120, 120, 150),
#'   cost    = c(40, 80, 75, 60)
#' )
#' sales |> pick(region, revenue)
#' #>   region revenue
#' #> 1   West     100
#' #> 2   East     120
#' #> 3   West     120
#' #> 4  North     150
#' @export
pick <- function(.data, ...) {
  pipeline <- god_head(.data, substitute(.data), "pick")
  chosen <- as.list(substitute(list(...)))[-1L]
  # **`pick(new = old)` is dplyr's way to rename while choosing** (2026-12-22).
  renamed <- names(chosen)
  if (!is.null(renamed)) {
    # `.before` and `.after` are `relocate`'s, and were told to be a new name.
    placed <- intersect(renamed, c(".before", ".after"))
    if (length(placed)) {
      moved <- if (!nzchar(renamed[[1L]]) && is.symbol(chosen[[1L]])) god_r_name(as.character(chosen[[1L]])) else "revenue"
      god_stop(sprintf(
        "`%s` is dplyr's word for where a column goes. A `pick` holds its columns in the order written: pick(%s, all_but(%s)) puts it first, and pick(all_but(%s), %s) puts it last",
        placed[[1L]], moved, moved, moved, moved
      ), call. = FALSE)
    }
    i <- which(nzchar(renamed) & vapply(chosen, function(x) is.symbol(x) && nzchar(as.character(x)), logical(1)))
    if (length(i)) {
      god_stop(sprintf(
        "`pick` chooses columns by the names they have. A new name is a step of its own: rename(%s = %s)",
        god_r_name(renamed[[i[[1L]]]]), god_r_name(as.character(chosen[[i[[1L]]]]))
      ), call. = FALSE)
    }
  }
  god_columns_only(chosen, "pick")
  chosen <- god_settle_questions(chosen, pipeline, parent.frame(), "pick")

  if (!length(chosen)) {
    god_stop("`pick` needs at least one column", call. = FALSE)
  }

  god_step(pipeline, sprintf("pick %s", god_chosen(chosen)))
}

# What a `pick` chooses, each part in the order it was written: names, an
# `all_but(...)`, a `where(...)`.
#
# **Several parts stand one after another** (2026-12-22), so
# `pick(date, all_but(date))` puts `date` first. Names side by side are one list.
god_chosen <- function(chosen) {
  parts <- character()
  names <- character()
  listed <- function() if (length(names)) sprintf("[%s]", paste(names, collapse = ", "))
  for (part in chosen) {
    word <- if (is.call(part) && is.symbol(part[[1L]])) as.character(part[[1L]]) else ""
    if (!word %in% c("where", "all_but")) {
      names <- c(names, god_name(part, where = "pick"))
      next
    }
    inner <- as.list(part)[-1L]
    if (identical(word, "where") && length(inner) != 1L) {
      god_stop("`where` takes one question about a column's name", call. = FALSE)
    }
    if (!length(inner)) god_stop("`all_but` needs at least one column", call. = FALSE)
    said <- if (identical(word, "where")) {
      sprintf("where %s", god_pick_condition(inner[[1L]]))
    } else {
      sprintf("all_but [%s]", paste(vapply(inner, god_name, character(1), where = "pick"), collapse = ", "))
    }
    parts <- c(parts, listed(), said)
    names <- character()
  }
  paste(c(parts, listed()), collapse = ", ")
}

#' Add or replace a column
#'
#' @param .data A table, or a pipeline.
#' @param ... Named columns: `margin = revenue - cost`. `where()` gives one
#'   value to every column a question chooses, `value` standing for each:
#'   `where(kind == "number", value * 2)`. With `name = "\{name\}_doubled"` it
#'   makes new columns and keeps the old. Inside `total`, `average`,
#'   `smallest` or `largest`, `where()` reads across the columns of a row:
#'   `score = total(where(starts_with(name, "q")))`.
#' @param by Columns to group by. An aggregate is then broadcast back over each
#'   group rather than collapsing it: `add(share = revenue / total(revenue), by = product)`.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |> add(doubled = revenue * 2)
#' #>   region revenue doubled
#' #> 1   West     100     200
#' #> 2   East     120     240
#' #> 3   West     150     300
#' @export
add <- function(.data, ..., by) {
  pipeline <- god_head(.data, substitute(.data), "add")
  grouping <- if (missing(by)) character() else god_names(substitute(by), "by")
  given <- as.list(substitute(list(...)))[-1L]
  god_no_dplyr_arguments(given, "add")
  given <- god_settle_all(given, pipeline, parent.frame(), "add")

  god_step(pipeline, sprintf("add %s%s", god_made(given, "add"), god_grouping(grouping)))
}

#' Collapse to one row per group
#'
#' @param .data A table, or a pipeline.
#' @param ... Named columns, each one an aggregation:
#'   `margin = total(margin)`. `where()` gives one answer for every column a
#'   question chooses, leaving out the ones in `by`:
#'   `where(kind == "number", average(value), name = "\{name\}_average")`.
#' @param by Columns to group by. Without it the whole table is one group.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |> summarize(sold = total(revenue), by = region)
#' #>   region sold
#' #> 1   East  120
#' #> 2   West  250
#' @export
summarize <- function(.data, ..., by) {
  pipeline <- god_head(.data, substitute(.data), "summarize")
  grouping <- if (missing(by)) character() else god_names(substitute(by), "by")
  given <- as.list(substitute(list(...)))[-1L]
  god_no_dplyr_arguments(given, "summarize")
  given <- god_settle_all(given, pipeline, parent.frame(), "summarize")

  god_step(pipeline, sprintf("summarize %s%s", god_made(given, "summarize"), god_grouping(grouping)))
}

#' Order the rows
#'
#' @param .data A table, or a pipeline.
#' @param ... Columns to order by. The first decides, and each one after it
#'   breaks the ties the ones before it leave.
#' @param desc What runs largest first. `TRUE` for a sort by one column. In a
#'   sort by several, the column to turn round, by name, or a few of them in
#'   `c()`: `sort(region, revenue, desc = revenue)`. Every other column runs
#'   smallest first, which is what `sort` does when nothing is said.
#' @param missing Where the rows with no value go: `"last"`, the default, or
#'   `"first"`. It applies to the whole sort rather than to one key, because
#'   one of the targets can only say it that way.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |> sort(revenue, desc = TRUE)
#' #>   region revenue
#' #> 1   West     150
#' #> 2   East     120
#' #> 3   West     100
#' sales |> sort(region, revenue, desc = revenue)
#' #>   region revenue
#' #> 1   East     120
#' #> 2   West     150
#' #> 3   West     100
#' @export
sort <- function(.data, ..., desc = FALSE, missing = "last") {
  pipeline <- god_head(.data, substitute(.data), "sort")
  keys <- as.list(substitute(list(...)))[-1L]
  god_columns_only(keys, "sort", c("desc", "missing"), list(
    descending = "Largest first is `desc`: sort(revenue, desc = TRUE)."
  ))

  desc <- god_ungroup(substitute(desc))
  if (!length(keys)) {
    # `sort(desc = revenue)` names the column once, where it is not yet a key.
    god_stop(sprintf(
      "`sort` needs at least one column to order by%s",
      if (is.symbol(desc)) sprintf(", and `desc` only says which way it runs: %s", god_ordered(god_r_name(as.character(desc)), TRUE)) else ""
    ), call. = FALSE)
  }
  if (!identical(missing, "last") && !identical(missing, "first")) {
    # What it was handed, named (round 15), as Python's twin says it.
    god_stop(
      sprintf("`sort(missing = )` takes \"last\" or \"first\", saying where the rows with no value go, and this is %s", god_handed(missing)),
      call. = FALSE
    )
  }

  god_no_marked_key(keys, "sort")
  columns <- vapply(keys, god_name, character(1), where = "sort")
  # A value the session holds stands in `desc` as it does everywhere: a name
  # the sort goes by is that column, and any other is what R holds.
  desc <- god_settle(desc, god_asked(pipeline, parent.frame(), "sort", vapply(keys, as.character, "")))
  down <- god_turned(desc, keys, "sort")
  written <- sprintf("[%s]%s", columns, ifelse(down, " descending", ""))

  # Only the clause that was asked for is written. `missing = "last"` is what a
  # bare sort already means, so spelling it would put a word into the sentence
  # the caller did not write — and the sentence is what the parity harness
  # compares.
  clause <- if (identical(missing, "first")) " missing first" else ""
  god_step(
    pipeline,
    sprintf("sort %s%s", paste(written, collapse = ", "), clause)
  )
}

#' The first n rows
#'
#' @param .data A table, or a pipeline.
#' @param n How many. An ordinary R value, so a threshold held in a variable
#'   works: `take(wanted)`.
#' @param ties Keep every row level with the last one taken, rather than
#'   exactly `n` rows. Needs a `sort` before it, since level on what is
#'   otherwise unanswerable, and the row count stops being readable off the
#'   sentence. dplyr's `slice_max` defaults the other way.
#' @param by Columns to group by, for the first n rows of each group. It needs a
#'   `sort` before it, because "the first rows" means nothing until something
#'   says first by what.
#' @param ... Nothing. `by` and `ties` are given by name, and an argument of another
#'   package's is refused here in god's words.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |> take(2)
#' #>   region revenue
#' #> 1   West     100
#' #> 2   East     120
#' @export
take <- function(.data, n, ..., by, ties = FALSE) {
  god_nothing_else(as.list(substitute(list(...)))[-1L], "take", substitute(n))
  pipeline <- god_head(.data, substitute(.data), "take")
  count <- n
  if (!is.numeric(count) || length(count) != 1L || is.na(count) || count != trunc(count)) {
    god_stop(sprintf("`take` needs a whole number of rows: take(10), and this is %s", god_handed(count)), call. = FALSE)
  }
  # **`ties` is TRUE or FALSE** (round 15), as Python's is: `isTRUE` read a
  # table, a list or a number as FALSE and took the rows without ties and
  # without a word.
  if (!is.logical(ties) || length(ties) != 1L || is.na(ties)) {
    god_stop(sprintf("`take(ties = )` takes TRUE or FALSE, and this is %s", god_handed(ties)), call. = FALSE)
  }
  grouping <- if (missing(by)) character() else god_names(substitute(by), "by")
  god_step(
    pipeline,
    sprintf(
      "take %s%s%s",
      format(count, scientific = FALSE, trim = TRUE),
      god_grouping(grouping),
      if (isTRUE(ties)) " with ties" else ""
    )
  )
}

#' The last n rows, or the last n of each group
#'
#' The other end of `take`. It always needs a `sort` before it, where a bare
#' `take` does not: "the first rows" of an unsorted table is at least the rows
#' the pipeline reached first, and "the last rows" is a claim about an end that
#' a table does not have until something says which way it runs.
#'
#' @param .data A table, or a pipeline.
#' @param n How many rows.
#' @param ties Keep every row level with the last one taken, rather than
#'   exactly `n` rows. Needs a `sort` before it.
#' @param by Columns to group by, for the last n rows of each group.
#' @param ... Nothing. `by` and `ties` are given by name, and an argument of another
#'   package's is refused here in god's words.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |> sort(revenue) |> take_last(2)
#' @export
take_last <- function(.data, n, ..., by, ties = FALSE) {
  god_nothing_else(as.list(substitute(list(...)))[-1L], "take_last", substitute(n))
  pipeline <- god_head(.data, substitute(.data), "take_last")
  count <- n
  if (!is.numeric(count) || length(count) != 1L || is.na(count) || count != trunc(count)) {
    god_stop(sprintf("`take_last` needs a whole number of rows: take_last(10), and this is %s", god_handed(count)), call. = FALSE)
  }
  # **`ties` is TRUE or FALSE** (round 15), as Python's is: `isTRUE` read a
  # table, a list or a number as FALSE and took the rows without ties and
  # without a word.
  if (!is.logical(ties) || length(ties) != 1L || is.na(ties)) {
    god_stop(sprintf("`take_last(ties = )` takes TRUE or FALSE, and this is %s", god_handed(ties)), call. = FALSE)
  }
  grouping <- if (missing(by)) character() else god_names(substitute(by), "by")
  god_step(
    pipeline,
    sprintf(
      "take_last %s%s%s",
      format(count, scientific = FALSE, trim = TRUE),
      god_grouping(grouping),
      if (isTRUE(ties)) " with ties" else ""
    )
  )
}

#' Add another table's columns
#'
#' @param .data A table, or a pipeline.
#' @param other The other table.
#' @param by The columns that say which rows correspond. Left out, the columns
#'   both tables share are used, and god says which it chose. Where the two
#'   tables name a key differently, write both with `==` between them and this
#'   table's first: `by = customer_id == id`. The answer keeps this table's
#'   name. Several keys go in a `c()`, and the two forms mix:
#'   `by = c(region, customer_id == id)`.
#' @param unmatched Whose unmatched rows survive: `"this"` keeps this table's
#'   and is the default, `"none"` keeps neither, `"both"` keeps both. There is
#'   no `"other"`, because that is this join with the tables the other way
#'   round.
#' @param ... Nothing. `by` and `unmatched` are given by name, and an argument of another
#'   package's is refused here in god's words.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West", "North"),
#'   product = c("Widget", "Gadget", "Doohickey", "Widget"),
#'   revenue = c(100, 120, 120, 150),
#'   cost    = c(40, 80, 75, 60)
#' )
#' products <- data.frame(
#'   product = c("Widget", "Gadget"),
#'   maker   = c("Acme", "Globex")
#' )
#' sales |>
#'   pick(product, revenue) |>
#'   join(products, by = product) |>
#'   sort(product, revenue)
#' #>     product revenue  maker
#' #> 1 Doohickey     120   <NA>
#' #> 2    Gadget     120 Globex
#' #> 3    Widget     100   Acme
#' #> 4    Widget     150   Acme
#' @export
join <- function(.data, other, ..., by, unmatched = "this") {
  god_nothing_else(as.list(substitute(list(...)))[-1L], "join", substitute(other))
  pipeline <- god_head(.data, substitute(.data), "join")

  name <- substitute(other)
  if (!is.symbol(name)) {
    # What it was handed, named (round 15), as Python's twin says it.
    god_stop(
      sprintf("`join` needs the other table by name: join(products, by = id), and this is %s", god_handed(name)),
      call. = FALSE
    )
  }
  second <- god_other(name, other)
  name <- second$name

  pipeline <- god_use_table(pipeline, name, second$table)

  matched <- if (missing(by)) "" else god_join_keys(substitute(by), "by")
  # One text, or a table's first column was written into the sentence
  # (round 14).
  if (!is.character(unmatched) || length(unmatched) != 1L || is.na(unmatched)) {
    god_stop(sprintf(
      "`join(unmatched = )` takes \"this\", \"none\" or \"both\", saying whose unmatched rows survive, and this is %s",
      god_handed(unmatched)
    ), call. = FALSE)
  }
  survivors <- if (identical(unmatched, "this")) {
    ""
  } else {
    sprintf(" unmatched \"%s\"", unmatched)
  }

  god_step(
    pipeline,
    sprintf(
      "join %s%s%s",
      name,
      if (nzchar(matched)) sprintf(" by %s", matched) else "",
      survivors
    )
  )
}

#' Add another table's rows
#'
#' Both tables need the same columns. A column on one side only is refused
#' rather than filled in with missing values, because a column that is half
#' empty and says nothing is how a mistake survives.
#'
#' @param .data A table, or a pipeline.
#' @param other The other table.
#' @param ... Nothing. An argument of another package's, or a second one of
#'   these, is refused here in god's words.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' late <- data.frame(region = "North", revenue = 80)
#' sales |> add_rows(late)
#' #>   region revenue
#' #> 1   West     100
#' #> 2   East     120
#' #> 3   West     150
#' #> 4  North      80
#' @export
add_rows <- function(.data, other, ...) {
  god_nothing_else(as.list(substitute(list(...)))[-1L], "add_rows")
  pipeline <- god_head(.data, substitute(.data), "add_rows")
  name <- substitute(other)
  if (!is.symbol(name)) {
    god_stop(sprintf("`add_rows` needs the other table by name: add_rows(more_sales), and this is %s", god_handed(name)), call. = FALSE)
  }
  second <- god_other(name, other)
  name <- second$name
  pipeline <- god_use_table(pipeline, name, second$table)
  god_step(pipeline, sprintf("add_rows %s", name))
}

#' Make the absent combinations appear
#'
#' Every combination of the values these columns already hold, as rows. The rows
#' that were there are handed on untouched; the ones that were not arrive with
#' every other column missing, and `fill_missing` is what says otherwise.
#'
#' The values come from the table and nowhere else, so a month with no row
#' anywhere is never invented. A missing value is not a category and makes no
#' combinations, and no row is lost by that: nothing already in the table is
#' touched at all.
#'
#' @param .data A table, or a pipeline.
#' @param ... The columns whose combinations to make. Two or more: one column on
#'   its own has no combinations to make.
#' @param by Columns to make the combinations inside. Without it the whole table
#'   is one group. With it, a new row keeps these columns filled in rather than
#'   going missing, which is the reason to write one.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   product = c("Widget", "Widget", "Gadget"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |>
#'   add_combinations(region, product) |>
#'   fill_missing(revenue = 0)
#' #>   region product revenue
#' #> 1   West  Widget     100
#' #> 2   East  Widget     120
#' #> 3   West  Gadget     150
#' #> 4   East  Gadget       0
#' @export
add_combinations <- function(.data, ..., by) {
  pipeline <- god_head(.data, substitute(.data), "add_combinations")
  chosen <- as.list(substitute(list(...)))[-1L]
  god_columns_only(chosen, "add_combinations", "by")
  if (!length(chosen)) {
    god_stop(
      "`add_combinations` needs the columns whose combinations to make: add_combinations(region, product)",
      call. = FALSE
    )
  }
  # **A table here is told `add_rows`, as Python's is** (2026-12-06): R wrote
  # `[products]`, and the engine said there is no column called `products`,
  # which is true and points away from what the reader meant, to stack the
  # two. A name that is a column of a table in the pipeline stays a column.
  #
  # **So is a name an earlier step wrote as a column** (2026-12-06): `add`,
  # `rename`, `summarize` and `lengthen` make columns no input table holds,
  # and `add(women = ...) |> add_combinations(region, women)` was refused
  # because `datasets::women` is a data frame on the search path. A name in
  # brackets in a step already written is a column; the check only improves a
  # message, so passing a doubtful name on loses nothing.
  held <- god_held_columns(pipeline)
  written <- .subset2(pipeline, "steps")
  for (n in chosen) {
    if (is.symbol(n) && !(as.character(n) %in% held) &&
        !any(grepl(paste0("[", as.character(n), "]"), written, fixed = TRUE)) &&
        god_is_frame(get0(as.character(n), envir = parent.frame()))) {
      god_stop(paste0(
        "`add_combinations` works on this table's own values, so it takes columns rather than ",
        "a table: add_combinations(region, product). To put the rows of another table ",
        "underneath this one's, the verb is `add_rows`"
      ), call. = FALSE)
    }
  }
  names <- vapply(chosen, god_name, character(1), where = "add_combinations")
  grouping <- if (missing(by)) character() else god_names(substitute(by), "by")
  god_step(
    pipeline,
    sprintf(
      "add_combinations [%s]%s",
      paste(names, collapse = ", "),
      god_grouping(grouping)
    )
  )
}

#' Drop repeated rows
#'
#' Rows that are identical across every column. The answer comes back in a
#' settled order, because dropping duplicates says nothing about order and an
#' answer that reorders itself between runs is not predictable.
#'
#' @param .data A table, or a pipeline.
#' @param ... Nothing. A column named here is refused: `pick` it first.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   product = c("Widget", "Gadget", "Widget")
#' )
#' sales |> drop_duplicates()
#' #>   region product
#' #> 1   East  Gadget
#' #> 2   West  Widget
#' @export
drop_duplicates <- function(.data, ...) {
  pipeline <- god_head(.data, substitute(.data), "drop_duplicates")
  # **Columns here are the engine's to refuse** (2026-12-05): R said "unused
  # argument". Naming some means two things, and the engine's message says
  # both, with the reader's columns.
  #
  # **Named as `pick` names them** (2026-12-06). Each was written with
  # `deparse`, so `drop_duplicates("region")` asked for a column `"region"`
  # in its quotes, `.keep_all = TRUE` for a column called `TRUE`, and
  # `c(region, product)` for one column of that name.
  #
  # **A named argument is told what the verb does without one** (2026-12-06),
  # in Python's words: "its columns go in unnamed" sent a reader from
  # `.keep_all = TRUE` to `drop_duplicates(region)`, which the engine refuses.
  chosen <- as.list(substitute(list(...)))[-1L]
  god_no_empty_place(chosen, "drop_duplicates")
  given <- names(chosen)
  if (!is.null(given) && any(nzchar(given))) {
    god_stop(sprintf(paste0(
      "`drop_duplicates` takes no argument called `%s`. It keeps one row of each set of ",
      "rows that are the same in every column: `drop_duplicates()`"
    ), given[nzchar(given)][[1L]]), call. = FALSE)
  }
  if (length(chosen)) {
    names <- vapply(chosen, god_name, character(1), where = "drop_duplicates")
    return(god_step(pipeline, sprintf("drop_duplicates [%s]", paste(names, collapse = ", "))))
  }
  god_step(pipeline, "drop_duplicates")
}

# `rename(where(starts_with(name, "q"), join_text("old_", name)))`, or a rule for
# every column, `rename(lower(name))`. NULL where the pairs were named instead.
god_renaming <- function(pairs, pipeline, here) {
  if (length(pairs) != 1L || !is.null(names(pairs)) || !is.call(pairs[[1L]])) return(NULL)
  asked <- god_asked(pipeline, here, "rename")
  asked$words <- "name"
  rule <- god_settle(pairs[[1L]], asked)
  if (!identical(rule[[1L]], as.name("where"))) {
    if (!"name" %in% all.names(rule)) return(NULL)
    return(sprintf("rename as %s", god_argument(god_mark_name(rule))))
  }
  parts <- god_match_arguments("where", as.list(rule)[-1L])
  if (length(parts) != 2L) {
    god_stop("`rename(where(...))` has to say what each column is called now, with `name` for the old name: where(starts_with(name, \"q\"), join_text(\"old_\", name))", call. = FALSE)
  }
  sprintf("rename where %s as %s", god_pick_condition(parts[[1L]]), god_argument(god_mark_name(parts[[2L]])))
}

#' Rename a column
#'
#' The new name goes first, the way it does everywhere else in the grammar and
#' the way assignment reads: `rename(margin = profit)`.
#'
#' A rule renames many at once, with `name` standing for each column's old
#' name: `rename(lower(name))` for every column, or
#' `rename(where(starts_with(name, "q"), join_text("old_", name)))` for some.
#'
#' @param .data A table, or a pipeline.
#' @param ... `new = old` pairs, or one rule.
#' @return A pipeline.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |> rename(area = region)
#' #>   area revenue
#' #> 1 West     100
#' #> 2 East     120
#' #> 3 West     150
#' @export
rename <- function(.data, ...) {
  pipeline <- god_head(.data, substitute(.data), "rename")
  pairs <- as.list(substitute(list(...)))[-1L]
  names <- names(pairs)
  rule <- god_renaming(pairs, pipeline, parent.frame())
  if (!is.null(rule)) return(god_step(pipeline, rule))
  if (!length(pairs) || is.null(names) || any(!nzchar(names))) {
    # `rename(toupper)`, a function of a name, is told the rule that asks it.
    word <- if (length(pairs) == 1L && is.symbol(pairs[[1L]])) {
      c(toupper = "upper", str_to_upper = "upper", trimws = "trim", str_trim = "trim")[as.character(pairs[[1L]])]
    } else {
      NA_character_
    }
    god_stop(sprintf(
      "`rename` takes `new = old` pairs: rename(margin = profit). A rule for many columns makes each new name from the old, `name`: rename(%s(name))",
      if (is.na(word)) "lower" else word
    ), call. = FALSE)
  }
  written <- vapply(seq_along(pairs), function(i) {
    sprintf("[%s] as [%s]", god_piece(names[[i]]), god_name(pairs[[i]], "rename"))
  }, character(1))
  god_step(pipeline, sprintf("rename %s", paste(written, collapse = ", ")))
}

#' Drop rows with missing values
#'
#' @param .data A table, or a pipeline.
#' @param ... Columns to look at. With none, every column.
#' @return A pipeline.
#' @examples
#' patchy <- data.frame(
#'   product = c("Widget", "Gadget"),
#'   revenue = c(100, NA),
#'   listed  = c(90, 60)
#' )
#' patchy |> drop_missing(revenue)
#' #>   product revenue listed
#' #> 1  Widget     100     90
#' @export
drop_missing <- function(.data, ...) {
  pipeline <- god_head(.data, substitute(.data), "drop_missing")
  chosen <- as.list(substitute(list(...)))[-1L]
  god_columns_only(chosen, "drop_missing")
  if (!length(chosen)) {
    return(god_step(pipeline, "drop_missing"))
  }
  names <- vapply(chosen, god_name, character(1), where = "drop_missing")
  god_step(pipeline, sprintf("drop_missing [%s]", paste(names, collapse = ", ")))
}

#' Replace missing values in a column
#'
#' @param .data A table, or a pipeline.
#' @param ... `column = value` pairs.
#' @return A pipeline.
#' @examples
#' patchy <- data.frame(
#'   product = c("Widget", "Gadget"),
#'   revenue = c(100, NA),
#'   listed  = c(90, 60)
#' )
#' patchy |> fill_missing(revenue = 0)
#' #>   product revenue listed
#' #> 1  Widget     100     90
#' #> 2  Gadget       0     60
#' @export
fill_missing <- function(.data, ...) {
  pipeline <- god_head(.data, substitute(.data), "fill_missing")
  given <- god_settle_all(as.list(substitute(list(...)))[-1L], pipeline, parent.frame(), "fill_missing")
  god_step(pipeline, sprintf("fill_missing %s", god_assignments(given, "fill_missing")))
}

#' Turn columns into rows
#'
#' The table grows taller, which is what the name says. Direction goes in the
#' name because nobody could ever remember which of `melt` and `cast` did this.
#'
#' @param .data A table, or a pipeline.
#' @param ... The columns that become rows. `all_but(id)` names the ones to
#'   leave where they are, and `where(starts_with(name, "q"))` chooses them by
#'   the shape of their name — the same three ways `pick` chooses columns.
#' @param name What the new column of names is called. A bare name, or the shape
#'   of the old names in quotes when they hold more than one thing:
#'   `name = "\{question\}_\{year\}"`. Writing `\{value\}` for a piece says that
#'   piece picks which value column a row belongs to.
#' @param value What the new column of values is called. Left out, the two are
#'   called `name` and `value`, which are the grammar's own words for them.
#' @return A pipeline.
#' @examples
#' answers <- data.frame(
#'   student = c("ann", "bob"),
#'   q1 = c(1, 4), q2 = c(2, 5)
#' )
#' answers |> lengthen(q1, q2)
#' #>   student name value
#' #> 1     ann   q1     1
#' #> 2     ann   q2     2
#' #> 3     bob   q1     4
#' #> 4     bob   q2     5
#' @export
lengthen <- function(.data, ..., name, value) {
  pipeline <- god_head(.data, substitute(.data), "lengthen")
  chosen <- as.list(substitute(list(...)))[-1L]
  god_columns_only(chosen, "lengthen", c("name", "value"))
  chosen <- god_settle_questions(chosen, pipeline, parent.frame(), "lengthen")

  if (!length(chosen)) {
    god_stop(
      "`lengthen` needs the columns that become rows: lengthen(q1, q2, q3). `all_but(id)` names the ones to leave instead",
      call. = FALSE
    )
  }

  # The three ways of choosing columns are `pick`'s three, read by the same
  # code, so learning one is learning the other.
  first <- chosen[[1L]]
  if (is.call(first) && identical(as.character(first[[1L]]), "where")) {
    if (length(chosen) > 1L) {
      god_stop(
        "`where` chooses the columns on its own, so nothing goes beside it: lengthen(where(starts_with(name, \"q\")))",
        call. = FALSE
      )
    }
    inner <- as.list(first)[-1L]
    if (length(inner) != 1L) {
      god_stop("`where` takes one question about a column's name", call. = FALSE)
    }
    selector <- sprintf("where %s", god_pick_condition(inner[[1L]]))
  } else {
    inverted <- is.call(first) && identical(as.character(first[[1L]]), "all_but")
    if (inverted) {
      if (length(chosen) > 1L) {
        god_stop(
          "write the columns inside `all_but()`, all of them: lengthen(all_but(id, region))",
          call. = FALSE
        )
      }
      chosen <- as.list(first)[-1L]
      if (!length(chosen)) {
        god_stop("`all_but` needs at least one column", call. = FALSE)
      }
    }
    names <- vapply(chosen, god_name, character(1), where = "lengthen")
    selector <- sprintf(
      "%s[%s]",
      if (inverted) "all_but " else "",
      paste(names, collapse = ", ")
    )
  }

  said <- god_naming(
    if (base::missing(name)) NULL else substitute(name),
    if (base::missing(value)) NULL else substitute(value),
    "lengthen",
    value_is_expression = FALSE
  )
  god_step(
    pipeline,
    sprintf("lengthen %s%s", selector, if (nzchar(said)) sprintf(" as %s", said) else "")
  )
}

#' Turn rows into columns
#'
#' The inverse of `lengthen`, reading the same two words the other way: `name`
#' points at the column holding column names in both, and the verb says whether
#' it is being made or read.
#'
#' @param .data A table, or a pipeline.
#' @param name The column the new column names come from, or the shape to build
#'   them in: `name = "\{question\}_\{year\}"`.
#' @param value What fills the cells. A bare column means one row per cell, and
#'   the query stops and names the cell if two rows want one. An aggregation
#'   says what to do about that instead: `value = average(answer)`.
#' @param by The columns that say which rows go together. Left out, it is every
#'   column not named above — which is convenient until one stray column makes
#'   every row unique, so it is worth writing.
#' @param missing What an empty cell holds. Needs `giving`, because saying what
#'   an empty cell holds means knowing which cells there are.
#' @param giving The columns this makes. Without it the columns come from the
#'   data, which nothing can know before the query runs, so nothing may follow.
#' @param ... Nothing. An argument of another package's, or a second one of
#'   these, is refused here in god's words.
#' @return A pipeline.
#' @examples
#' marks <- data.frame(
#'   student  = c("ann", "ann", "bob", "bob"),
#'   question = c("q1", "q2", "q1", "q2"),
#'   mark     = c(1, 2, 4, 5)
#' )
#' marks |> widen(name = question, value = mark, by = student,
#'                giving = c(q1, q2))
#' #>   student q1 q2
#' #> 1     ann  1  2
#' #> 2     bob  4  5
#' @export
widen <- function(.data, name, value, by, missing, giving, ...) {
  god_nothing_else(as.list(substitute(list(...)))[-1L], "widen")
  pipeline <- god_head(.data, substitute(.data), "widen")

  settled <- function(e) god_settle(e, god_asked(pipeline, here, "widen"))
  here <- parent.frame()
  said <- god_naming(
    if (base::missing(name)) NULL else substitute(name),
    if (base::missing(value)) NULL else settled(substitute(value)),
    "widen",
    value_is_expression = TRUE
  )
  out <- sprintf("widen%s", if (nzchar(said)) sprintf(" %s", said) else "")

  if (!base::missing(by)) {
    out <- sprintf("%s by [%s]", out, paste(god_names(substitute(by), "by"), collapse = ", "))
  }
  if (!base::missing(missing)) {
    out <- sprintf("%s missing %s", out, god_expr(settled(substitute(missing))))
  }
  if (!base::missing(giving)) {
    out <- sprintf(
      "%s giving [%s]",
      out,
      paste(god_names(substitute(giving), "giving"), collapse = ", ")
    )
  }
  god_step(pipeline, out)
}

# -- building the pipeline ---------------------------------------------------

# The head of a pipeline is the table, and the head of the R call is where it is.
#
# `sales |> keep(…)` becomes `keep(sales, …)`, so the name the caller used is in
# the unevaluated first argument. It is taken from there rather than from the
# frame itself, because a data frame does not know what it is called and the
# grammar's sentence names its table.
# The name a table goes by in a sentence.
#
# **An R variable may hold a dot, and to the grammar a dot joins the parts of a
# catalog name**, `shop.orders`. So a frame held in `my.data` was registered as
# `my.data` and asked for as the table `data` in a schema called `my`, and
# every pipeline on it failed with the engine's catalog error. A variable in
# this session is never a catalog name, so the dot becomes `_`, and so does
# anything else the grammar cannot hold in a name. The sentence shows the name
# it used, so nothing is renamed out of sight, and two different tables that
# would land on one name are refused by `god_use_table`.
god_sentence_name <- function(name) {
  said <- gsub("[^[:alnum:]_]", "_", name)
  if (!grepl("^[[:alpha:]_]", said)) said <- paste0("_", said)
  said
}

# A verb whose `...` holds columns refuses a named argument there, by its name.
#
# **R matches a named argument it does not know into `...`**, and these verbs
# read `...` as columns. So `sort(revenue, desending = TRUE)` was refused as
# "`TRUE` is not a column name", never naming the word that was wrong;
# `sort(revenue, mising = "first")` built `sort [revenue], [first]`; and
# `add_combinations(region, product, bye = cost)` crossed three columns and
# answered. Python refuses each of these itself, naming the word, because its
# functions declare their arguments.
#
# `takes` is the verb's own named arguments; `hints` maps a name a reader
# might be reaching for to how it is written instead.
god_columns_only <- function(chosen, verb, takes = character(), hints = list()) {
  god_no_empty_place(chosen, verb)
  given <- names(chosen)
  if (is.null(given) || !any(nzchar(given))) return(invisible(NULL))
  wrong <- given[nzchar(given)][[1L]]
  near <- c(takes, names(hints))
  suggestion <- ""
  if (length(near)) {
    distance <- utils::adist(wrong, near, ignore.case = TRUE)[1L, ]
    closest <- near[which.min(distance)]
    if (min(distance) <= 2L) {
      suggestion <- if (closest %in% names(hints)) {
        sprintf(" %s", hints[[closest]])
      } else {
        sprintf(" Did you mean `%s`?", closest)
      }
    }
  }
  # **Another package's argument is told what god calls it** (2026-12-22),
  # ahead of a guess at the nearest name.
  told <- god_other_arguments(verb, chosen)
  if (nzchar(told)) god_stop(told, call. = FALSE)
  own <- if (length(takes)) {
    sprintf(" Its columns go in unnamed, and it takes %s by name.",
            paste0("`", takes, "`", collapse = " and "))
  } else {
    " Its columns go in unnamed."
  }
  god_stop(sprintf("`%s` takes no argument called `%s`.%s%s", verb, wrong, own, suggestion),
       call. = FALSE)
}

# A verb whose arguments are all named refuses anything more, in god's words.
#
# **R's own error named the argument and nothing else** (2026-12-22):
# `widen(names_from = k, values_from = v)` and `join(b, how = "left")` stopped
# with "unused argument", which is where a reader from tidyr or pandas starts,
# and the message never said what god calls the same thing.
god_nothing_else <- function(given, verb, condition = NULL) {
  if (!length(given)) return(invisible(NULL))
  god_no_empty_place(given, verb)
  named <- names(given)
  if (is.null(named)) named <- rep("", length(given))
  if (any(nzchar(named))) {
    told <- god_other_arguments(verb, given)
    if (nzchar(told)) god_stop(told, call. = FALSE)
    wrong <- named[nzchar(named)][[1L]]
    takes <- setdiff(names(formals(get(verb, envir = topenv()))), c(".data", "..."))
    near <- takes[utils::adist(wrong, takes, ignore.case = TRUE)[1L, ] <= 2L]
    # The start of a name is nearer than a letter swapped: `b` is `by`, not `n`.
    near <- near[order(!startsWith(near, wrong))]
    # **One `=` where `==` was meant** (2026-12-22), the slip most often made
    # with a condition: `keep(region = "West")` was told that `keep` takes no
    # argument called `region`, and nothing of the second `=`.
    if (identical(verb, "keep") && !length(near) && !startsWith(wrong, ".")) {
      asked <- c(if (!missing(condition) && !identical(condition, quote(expr = ))) list(condition), given)
      called <- names(asked)
      questions <- vapply(seq_along(asked), function(i) {
        said <- paste(deparse(asked[[i]]), collapse = " ")
        several <- is.call(asked[[i]]) && identical(asked[[i]][[1L]], as.name("c"))
        if (nzchar(called[[i]])) {
          if (several) sprintf("is_in(%s, %s)", god_r_name(called[[i]]), sub("^c\\((.*)\\)$", "\\1", said))
          else sprintf("%s == %s", god_r_name(called[[i]]), said)
        } else if (is.call(asked[[i]]) && identical(asked[[i]][[1L]], as.name("|"))) {
          sprintf("(%s)", said)
        } else {
          said
        }
      }, "")
      god_stop(sprintf(
        "`keep` takes no argument called `%s`. One `=` names an argument, and `==` asks whether two values are the same: keep(%s)",
        wrong, paste(questions, collapse = " & ")
      ), call. = FALSE)
    }
    god_stop(sprintf(
      "`%s` takes no argument called `%s`.%s",
      verb, wrong,
      if (length(near)) {
        sprintf(" Did you mean `%s`?", near[[1L]])
      } else {
        sprintf(" It takes %s", paste0("`", takes, "`", collapse = ", "))
      }
    ), call. = FALSE)
  }
  shown <- function(x) paste(deparse(x), collapse = " ")
  if (identical(verb, "keep")) {
    # A quantifier and `matching` are a `keep`'s whole question, so a second
    # question beside one is a step of its own.
    whole <- function(x) is.call(x) && as.character(x[[1L]])[[1L]] %in% c("where_any", "where_every", "matching")
    if (any(vapply(c(list(condition), given), whole, logical(1)))) {
      god_stop(sprintf("`keep` takes one question, and another is a step of its own: %s",
                       paste(sprintf("keep(%s)", vapply(c(list(condition), given), shown, "")), collapse = " |> ")), call. = FALSE)
    }
    all_of_them <- vapply(c(list(condition), given), function(x) {
      if (is.call(x) && identical(x[[1L]], as.name("|"))) sprintf("(%s)", shown(x)) else shown(x)
    }, "")
    god_stop(sprintf("`keep` takes one question. Two that both have to hold are joined by `&`: keep(%s)",
                     paste(all_of_them, collapse = " & ")), call. = FALSE)
  }
  if (identical(verb, "add_rows")) {
    god_stop(sprintf("`add_rows` takes one table. Another is a step of its own: add_rows(...) |> add_rows(%s)",
                     shown(given[[1L]])), call. = FALSE)
  }
  if (verb %in% c("take", "take_last", "join")) {
    told <- god_by_name(verb, given, condition)
    if (nzchar(told)) god_stop(told, call. = FALSE)
  }
  takes <- setdiff(names(formals(get(verb, envir = topenv()))), c(".data", "..."))
  god_stop(sprintf("`%s` was handed more than it takes, and `%s` is left over. It takes %s",
                   verb, shown(given[[1L]]), paste0("`", takes, "`", collapse = ", ")), call. = FALSE)
}

# `take(2, region)`, with the group's name left out, shown with it.
#
# **`by`, `ties` and `unmatched` are given by name, in R as in Python**
# (2026-12-22). R took them by position too, so `take(2, region)` answered here
# and was refused there: a sentence learned in one language that is not one in
# the other. `first` is what the verb takes unnamed, as the caller wrote it.
god_by_name <- function(verb, given, first) {
  kind <- function(x) {
    if (is.logical(x)) return("ties")
    if (identical(verb, "join") && is.character(x) && x %in% c("this", "none", "both")) return("unmatched")
    "by"
  }
  if (any(vapply(given, is.numeric, logical(1)))) return("")
  asked <- vapply(given, kind, "")
  if (sum(asked != "by") > length(unique(asked[asked != "by"]))) return("")
  if (!startsWith(verb, "take") && "ties" %in% asked) return("")
  shown <- function(x) {
    if (is.character(x)) god_r_name(x) else paste(deparse(x), collapse = " ")
  }
  columns <- vapply(given[asked == "by"], shown, "")
  if (length(columns) > 1L) columns <- sprintf("c(%s)", paste(columns, collapse = ", "))
  rest <- vapply(given[asked != "by"], function(x) deparse(x), "")
  sprintf(
    "`%s` takes %s, and anything after it by name: %s(%s, %s)", verb,
    if (startsWith(verb, "take")) "a number of rows" else "the other table", verb,
    paste(deparse(first), collapse = " "),
    paste(c(sprintf("by = %s", columns), sprintf("%s = %s", asked[asked != "by"], rest)), collapse = ", ")
  )
}

# The refusal of another package's arguments, every one of them told at once:
# `widen(names_from = k, values_from = v)` is one habit rather than two
# mistakes. Empty where god has nothing to say about any of them.
god_other_arguments <- function(verb, given) {
  named <- names(given)
  at <- which(nzchar(named))
  told <- vapply(at, function(i) god_other_argument(verb, named[[i]], given[[i]]), "")
  at <- at[nzchar(told)]
  if (!length(at)) return("")
  words <- paste0("`", named[at], "`")
  said <- if (length(words) == 1L) {
    sprintf("no argument called %s", words)
  } else {
    sprintf("no arguments called %s and %s", paste(words[-length(words)], collapse = ", "), words[[length(words)]])
  }
  sprintf("`%s` takes %s. %s", verb, said, paste(unique(told[nzchar(told)]), collapse = ". "))
}

# What god calls an argument another package's verb takes, or nothing where
# there is nothing to say. `value` is what the reader handed it, unevaluated.
god_other_argument <- function(verb, wrong, value) {
  shown <- paste(deparse(value), collapse = " ")
  # A column named in quotes, as tidyr names a new one, is bare here.
  bare <- if (is.character(value) && length(value) == 1L) god_r_name(value) else shown
  is_word <- is.symbol(value) || (is.character(value) && length(value) == 1L)
  shape <- "The shape of the names goes in `name`, in quotes, as name = \"{question}_{year}\""
  told <- switch(
    paste(verb, wrong),
    "pick columns" = , "sort columns" = , "drop_missing cols" = , "lengthen cols" =
      "Its columns go in unnamed",
    "sort decreasing" = , "sort descending" = "Largest first is `desc`: sort(revenue, desc = TRUE)",
    "sort .by_group" = "Write the group's column first: sort(region, revenue)",
    "sort na.last" = "Where the rows with no value go is `missing`, \"last\" or \"first\"",
    "lengthen names_to" = if (is_word) sprintf("`names_to` is `name` here: name = %s", bare) else shape,
    "lengthen values_to" = sprintf("`values_to` is `value` here: value = %s", bare),
    "lengthen names_sep" = , "lengthen names_pattern" = , "lengthen names_prefix" = ,
    "widen names_sep" = , "widen names_prefix" = , "widen names_glue" = shape,
    "lengthen values_drop_na" = "Drop those rows in the next step: drop_missing(value)",
    "widen names_from" = if (is_word) sprintf("`names_from` is `name` here: name = %s", bare) else shape,
    "widen values_from" = if (is_word) {
      sprintf("`values_from` is `value` here: value = %s", bare)
    } else {
      "`values_from` is `value` here, and it takes one column"
    },
    "widen id_cols" = sprintf("`id_cols` is `by` here: by = %s", bare),
    "widen values_fill" = sprintf("`values_fill` is `missing` here, and `giving` names the columns it makes: missing = %s, giving = c(q1, q2)", shown),
    "widen values_fn" = "What to do with several values in one cell goes in `value`: value = average(mark)",
    "take .by" = , "take_last .by" = , "take group_by" = , "add_combinations .by" = sprintf("The group is `by` here: by = %s", bare),
    "take with_ties" = , "take_last with_ties" = sprintf("Level rows are `ties` here: ties = %s", shown),
    "take order_by" = , "take_last order_by" = "Say the order in a step before it: sort(revenue)",
    "take prop" = , "take_last prop" = "It counts rows, and takes no share of them",
    "keep .by" = , "keep by" = "A question about a group needs the group's answer as a column first: add(most = largest(revenue), by = region), then keep(revenue == most)",
    "join on" = , "join by.x" = , "join by.y" = , "join left_on" = , "join right_on" =
      "The keys go in `by`: by = id, or by = customer_id == id where the two tables name it differently",
    "join how" = , "join type" = , "join all" = , "join all.x" = , "join all.y" =
      "Whose unmatched rows stay is `unmatched`: \"this\" for a left join, which is what `join` does, \"none\" for an inner join, \"both\" for a full join",
    "join suffix" = , "join suffixes" = "Two columns of one name never arrive here, so rename one before the join: rename(new_name = old_name)",
    "add_combinations fill" = "Fill the new rows in the next step: fill_missing(revenue = 0)",
    NULL
  )
  if (is.null(told)) "" else told
}

# **dplyr's dotted arguments are told, never made into columns** (2026-12-21).
#
# `add` and `summarize` make a column of every name they are given, and R puts
# an argument they do not know among those names. So `add(m = average(v), .by =
# g)`, which is how dplyr itself writes a group, averaged the whole table and
# added a column called `.by`: a wrong number on every row, and no message.
# `.keep`, `.before` and `.after` became columns the same way.
#
# A column really called `.by` can still be made in the text form, which has no
# arguments for the name to be mistaken for.
god_no_dplyr_arguments <- function(given, verb) {
  dotted <- intersect(names(given), c(".by", ".groups", ".keep", ".before", ".after"))
  if (!length(dotted)) return(invisible(NULL))
  wrong <- dotted[[1L]]
  made <- setdiff(names(given), c("", dotted))
  made <- if (length(made)) made[[1L]] else "margin"
  god_stop(
    switch(
      wrong,
      .by = sprintf("`.by` is dplyr's word for the group, and god writes it without the dot: by = %s",
                    paste(deparse(given[[wrong]]), collapse = " ")),
      .groups = sprintf("`.groups` is dplyr's, for the groups its `summarise` leaves behind. god's `%s` leaves none, so there is nothing to say: take `.groups` out", verb),
      .keep = sprintf("`.keep` is dplyr's word for the columns that stay. god's `%s` has no such argument, and `pick` chooses the columns in the next step", verb),
      sprintf(
        "`%s` is dplyr's word for where a new column goes. god's `%s` puts it last, and `pick` moves it in the next step: pick(%s, all_but(%s)) puts it first",
        wrong, verb, made, made
      )
    ),
    call. = FALSE
  )
}

# The name on the left of the magrittr pipe that handed a verb `data`, or NULL.
#
# **The name is the table's only when it holds the very table the verb was
# handed** (2026-12-06). This took the leftmost name of the innermost pipe on
# the stack whatever happened between, so `sales %>% subset(region == "W") %>%
# keep(revenue > 100)` wrote `sales then keep ...`: `format`, `run(format(p))`
# and `show_as` lost the subset, and `sales %>% head(2) %>% add_rows(sales)`
# was refused as reading two tables called `sales`. The name is looked up where
# the pipe was called, and anything but the table itself is written `table`,
# as `|>` writes a call. So is a pipe that is not on the stack at all, which
# is how a functional sequence, `. %>% keep(...)`, hands a table.
god_piped_name <- function(data) {
  pipes <- c("%>%", "%T>%", "%<>%", "%!>%")
  piped <- function(head) {
    if (is.call(head) && identical(head[[1L]], as.name("::"))) head <- head[[3L]]
    is.symbol(head) && as.character(head) %in% pipes
  }
  calls <- sys.calls()
  parents <- sys.parents()
  for (i in rev(seq_along(calls))) {
    call <- calls[[i]]
    if (is.call(call) && piped(call[[1L]])) {
      left <- call[[2L]]
      while (is.call(left) && piped(left[[1L]])) left <- left[[2L]]
      if (!is.symbol(left)) return(NULL)
      caller <- sys.frame(parents[[i]])
      held <- tryCatch(get0(as.character(left), envir = caller, inherits = TRUE),
                       error = function(e) NULL)
      return(if (identical(held, data)) left else NULL)
    }
  }
  NULL
}

god_head <- function(data, expr, verb) {
  force(data)
  god_note_held(as.list(sys.call(-1L))[-(1:2)], parent.frame(2L))
  if (inherits(data, "god_pipeline")) {
    # A table in the connection is a table until its first step.
    class(data) <- "god_pipeline"
    return(data)
  }

  if (!god_is_frame(data)) {
    god_not_a_table(data, expr, verb)
  }

  # **magrittr's `%>%` hands the table as `.`** (2026-12-05), which named
  # the sentence's table `_`. The name the reader wrote is on the left of the
  # pipe, the innermost one of a chain, when it still holds this table.
  if (identical(expr, quote(.))) expr <- god_piped_name(data)
  name <- if (is.symbol(expr)) god_sentence_name(as.character(expr)) else "table"
  god_remember(name, expr)
  tables <- list(god_as_frame(data))
  names(tables) <- name
  structure(
    # `tables` rather than one table, because `join` names a second one and the
    # grammar has to be told about every table a sentence reads.
    list(source = name, tables = tables, steps = character()),
    class = "god_pipeline"
  )
}

# The message a masked name owes when it is called on something that is not a
# table.
#
# **This is the cost of masking, paid back.** god takes `sort` from base R
# deliberately, because a prefix on every sentence is uglier than a good message
# on the few calls that go wrong. The message is only worth the trade if it names
# the function that was shadowed and how to reach it.
god_not_a_table <- function(data, expr, verb) {
  # **What the reader wrote, where they wrote it; a value, named** (round 15).
  # Through a pipe `expr` is the reader's own words, `sales$region`. Through
  # `do.call` it is the value itself, and its thousand values were written
  # back in quotes, twice for `sort`. A value is named as every other refusal
  # of the binding's names one.
  # The reader's words through `god_handed` too (round 16), held to sixty
  # characters as every other refusal holds them: a long expression was
  # written whole, with `deparse`'s indents inside it.
  language <- is.language(expr)
  written <- god_handed(expr)
  if (!is.null(said <- god_not_read(data, written))) god_stop(said, call. = FALSE)
  # **Asked of the names first** (round 14): `[[` of a verb the list lacks
  # stops with R's `subscript out of bounds`, so every verb but `sort` told a
  # reader that, and the words below were never reached.
  shadowed <- if (verb %in% names(god_shadowed)) god_shadowed[[verb]] else NULL

  if (!is.null(shadowed) && !is.na(shadowed)) {
    own <- if (language) {
      sprintf("write `%s(%s)`", shadowed, paste(trimws(deparse(expr)), collapse = " "))
    } else {
      sprintf("call `%s()` with it", shadowed)
    }
    god_stop(
      sprintf(
        "god's `%s` orders the rows of a table, and %s is not a table.\n  For R's own, %s.",
        verb, written, own
      ),
      call. = FALSE
    )
  }

  god_stop(
    sprintf("`%s` works on a table, and %s is not one", verb, written),
    call. = FALSE
  )
}

god_step <- function(pipeline, text) {
  pipeline[["steps"]] <- c(.subset2(pipeline, "steps"), text)
  pipeline
}

# `name ...` and `value ...`, the pair both reshaping verbs take.
#
# One writer, because the two verbs take the same two words and differ only in
# which way they flow. `widen`'s value is a whole expression, since an
# aggregation there is what answers "two rows want the same cell".
god_naming <- function(name, value, verb, value_is_expression) {
  said <- character()
  if (!is.null(name)) {
    said <- c(said, sprintf("name %s", god_pattern(name)))
  }
  if (!is.null(value)) {
    written <- if (value_is_expression) {
      god_expr(value)
    } else {
      sprintf("[%s]", god_name(value, "value"))
    }
    said <- c(said, sprintf("value %s", written))
  }
  paste(said, collapse = ", ")
}

# Either a bare column or the shape of the names in quotes. The bare form is the
# one-part case of the quoted one rather than a second shape, so there is one
# idea here and a shorthand for the common use of it.
god_pattern <- function(e) {
  if (is.character(e) && length(e) == 1L) {
    return(sprintf("\"%s\"", e))
  }
  sprintf("[%s]", god_name(e, "name"))
}

god_assignments <- function(values, verb) {
  if (!length(values)) {
    god_stop(sprintf("`%s` needs at least one column", verb), call. = FALSE)
  }
  # A trailing comma is the empty symbol, which reads as a bare column: in a
  # `summarize` it was written `[]` (2026-12-06).
  god_no_empty_place(values, verb)

  names <- names(values)
  if (is.null(names) || any(!nzchar(names))) {
    # **`fill_missing` fills a column that is there already** (2026-12-05):
    # told the words for `add`, `fill_missing(revenue)` was shown an example
    # that makes a column, `margin = revenue - cost`. Its own example carries
    # the reader's column, with a value for its holes.
    if (identical(verb, "fill_missing") && ".direction" %in% names) {
      # **tidyr's `fill(w, .direction = "down")`** (2026-12-22) was told to
      # write a value for the holes, and the value it wants is the one above.
      filled <- values[!nzchar(names)][[1L]]
      column <- if (is.symbol(filled)) god_r_name(as.character(filled)) else "revenue"
      god_stop(sprintf(
        "`.direction` is tidyr's. Carrying the last value down is `latest`, after a `sort` that says which row comes before which: sort(day) |> add(%s = latest(%s))",
        column, column
      ), call. = FALSE)
    }
    if (identical(verb, "fill_missing")) {
      unnamed <- values[if (is.null(names)) seq_along(values) else !nzchar(names)][[1L]]
      column <- if (is.symbol(unnamed)) {
        as.character(unnamed)
      } else if (is.character(unnamed) && length(unnamed) == 1L) {
        unnamed
      } else {
        "column"
      }
      column <- god_r_name(column)
      god_stop(
        sprintf(
          "`fill_missing` takes each column with the value to put in its holes: `fill_missing(%s = 0)`",
          column
        ),
        call. = FALSE
      )
    }
    # **A column kept as it is in a `summarize` is the engine's to tell**
    # (2026-12-05): `summarize(revenue, t = total(revenue), by = region)` is
    # most often a reader who wants every row with its group's total, and the
    # engine's message names `add ... by` with the reader's columns.
    bare <- if (is.null(names)) rep(TRUE, length(values)) else !nzchar(names)
    if (identical(verb, "summarize") && all(vapply(values[bare], is.symbol, logical(1)))) {
      return(paste(
        vapply(
          seq_along(values),
          function(i) {
            if (bare[[i]]) god_column(as.character(values[[i]]))
            else sprintf("[%s] as %s", god_piece(names[[i]]), god_expr(values[[i]]))
          },
          character(1)
        ),
        collapse = ", "
      ))
    }
    god_stop(
      sprintf(
        "`%s` names the column it makes: %s(margin = revenue - cost)",
        verb, verb
      ),
      call. = FALSE
    )
  }

  paste(
    vapply(
      seq_along(values),
      function(i) sprintf("[%s] as %s", god_piece(names[[i]]), god_expr(values[[i]])),
      character(1)
    ),
    collapse = ", "
  )
}

god_grouping <- function(names) {
  if (!length(names)) {
    return("")
  }
  sprintf(" by [%s]", paste(names, collapse = ", "))
}

# The pipeline as the grammar's own text, which is what gets handed over.
#
# Fields are read with `.subset2` here and everywhere inside the package,
# because `$` and `[[` on a pipeline refuse: they are the reader's mistake
# surface, and the package must not depend on the door it locked.
god_written <- function(pipeline) {
  steps <- .subset2(pipeline, "steps")
  paste(c(.subset2(pipeline, "source"), if (length(steps)) paste0("  then ", steps)), collapse = "\n")
}

# -- materializing -----------------------------------------------------------

#' Run a pipeline and get the table
#'
#' Nothing runs until the answer is wanted. Printing a pipeline runs it, and so
#' does converting one; this is the explicit form, for when you want the table
#' rather than the look of it.
#'
#' @param pipeline A pipeline.
#' @return A data frame.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' answer <- collect(sales |> keep(region == "West"))
#' nrow(answer)
#' #> [1] 2
#' @export
collect <- function(pipeline) {
  if (!inherits(pipeline, "god_pipeline")) {
    # **What it was handed, named** (round 15): a whole table is the usual
    # one, meant as the pipeline that starts from it.
    god_stop(sprintf("`collect` runs a god pipeline, and this is %s", god_handed(pipeline)), call. = FALSE)
  }
  god_query(god_written(pipeline),
            .subset2(pipeline, "tables"), .subset2(pipeline, "source"), language = "r")
}

#' @export
print.god_pipeline <- function(x, ...) {
  print(collect(x), ...)
  invisible(x)
}

#' @export
as.data.frame.god_pipeline <- function(x, ...) {
  collect(x)
}

#' The pipeline as the grammar's own text
#'
#' @param x A pipeline.
#' @param ... Unused.
#' @return The text.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' format(sales |> keep(region == "West"))
#' #> [1] "sales\n  then keep where ([region] is \"West\")"
#' @export
format.god_pipeline <- function(x, ...) {
  god_written(x)
}

# A pipeline is a plan, and a plan answers no question a table answers. Left
# alone, R would answer anyway: `$` and `[[` on the underlying list return
# NULL, `names` returns the plan's own internals as if they were columns,
# `dim` returns NULL so `nrow` does too, and NULL propagates —
# `sum(p$revenue)` is 0, a plausible number computed from a question that
# never ran. Python stops the same misuse with a TypeError of its own
# accord; in R only the object can say so, and these methods are it saying
# so. The package reads its own fields with `.subset2`, which does not
# dispatch here, so the door is locked from the outside only.
god_not_yet_a_table <- function(x, asked, repair) {
  if (inherits(x, "god_connected")) {
    name <- .subset2(x, "source")
    god_stop(sprintf(
      "`%s` is a table in the connection, and none of its rows are here. Bring the rows you need with `collect`: collect(god_table(\"%s\") |> take(5))",
      name, name
    ), call. = FALSE)
  }
  god_stop(
    sprintf(
      "a pipeline is a plan for a table, and %s. Nothing has run yet: %s",
      asked, repair
    ),
    call. = FALSE
  )
}

#' @export
`$.god_pipeline` <- function(x, name) {
  god_not_yet_a_table(
    x,
    sprintf("`$%s` asks the plan for a column", name),
    sprintf("`collect(pipeline)$%s` asks the table it makes", name)
  )
}

#' @export
`[[.god_pipeline` <- function(x, ...) {
  god_not_yet_a_table(
    x,
    "`[[` asks the plan for a column",
    "collect the pipeline first, then take the column from the table"
  )
}

#' @export
`[.god_pipeline` <- function(x, ...) {
  god_not_yet_a_table(
    x,
    "`[` asks the plan for rows or columns",
    "collect the pipeline first, then subset the table"
  )
}

#' @export
dim.god_pipeline <- function(x) {
  god_not_yet_a_table(
    x,
    "a plan has no rows or columns to count",
    "`nrow(collect(pipeline))` counts the table it makes"
  )
}

#' @export
names.god_pipeline <- function(x) {
  god_not_yet_a_table(
    x,
    "a plan does not hold its answer's column names",
    "`names(collect(pipeline))` names the table it makes"
  )
}
