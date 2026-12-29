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
#' A row stays only where the answer is yes. A comparison with a missing value has no answer, so
#' `keep(!is_in(region, "West"))` leaves out a row with no region as well. To keep that row too, ask for it:
#' `keep(!is_in(region, "West") | is_missing(region))`.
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
  given <- as.list(substitute(list(...)))[-1L]
  # **A group is the engine's to speak to** (2026-12-26), which writes the reader's own
  # question into the steps that ask it: `keep(revenue == largest(revenue), by = region)`.
  grouped <- names(given) %in% c("by", ".by")
  by <- if (any(grouped)) god_names(given[[which(grouped)[[1L]]]], "by") else character()
  # A second question beside a `by` goes on with the first (2026-12-27), so that the line has the group in it too.
  rest <- if (any(grouped)) given[!grouped] else given
  joined <- any(grouped) && length(rest) && !any(nzchar(names(rest))) && !missing(condition)
  if (!joined) god_nothing_else(rest, "keep", substitute(condition))
  pipeline <- god_head(.data, substitute(.data), "keep")
  if (missing(condition)) god_stop("`keep` takes a question about each row: keep(region == \"West\")", call. = FALSE)
  condition <- substitute(condition)
  if (joined) condition <- Reduce(function(a, b) call("&", a, b), c(list(condition), unname(rest)))

  # **A condition can name a table, which no other expression does.**
  # `keep(matching(products, by = id))` reads `products` without any verb
  # mentioning it, so the tables it names are collected here and registered
  # exactly as a verb's would be. Missing this is silent until the engine
  # reports a table it was never handed.
  here <- parent.frame()
  # The asking scope, for a refusal that has to say whether a name held a
  # table: `is_in(region, stocked)` is told `matching` when it did.
  # And each table a `matching` names, with what the sentence calls it.
  .god$asking <- here
  .god$called <- list()
  on.exit({ .god$asking <- NULL; .god$called <- NULL }, add = TRUE)
  for (written in god_tables_named(condition)) {
    second <- god_second(pipeline, written, god_table_written(written, here), "matching")
    pipeline <- second$pipeline
    .god$called <- c(.god$called, list(list(written = written, name = second$name)))
  }

  asked <- god_settle(condition, god_asked(pipeline, here, "keep"))
  god_in_their_words(god_step(pipeline, sprintf("keep where %s%s", god_keep_condition(asked), god_grouping(by))), condition, here)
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
      # `where_any(starts_with(name, "q")) > 3`, with nothing said of what is asked of each (2026-12-27).
      if (length(parts) == 1L) {
        only <- god_ungroup(parts[[1L]])
        chosen <- if (is.call(only) && identical(god_called(only), "where")) god_argument(only) else god_bare(god_pick_condition(only))
        return(sprintf("%s(%s)", if (identical(word, "where_every")) "every" else "any", chosen))
      }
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
#
# **A value with no name goes on without one** (2026-12-26), and so does a `where` that says
# nothing to make of its columns: the engine's refusal writes the reader's own step with what
# is missing in it. `summarize(average(price))` was shown `summarize(margin = revenue - cost)`,
# which `summarize` refuses.
god_made <- function(given, verb) {
  if (!length(given)) god_stop(sprintf("`%s` needs at least one column", verb), call. = FALSE)
  # A leading comma is an empty first place, and a trailing one an empty last.
  god_no_empty_place(given, verb)
  names <- if (is.null(names(given))) rep("", length(given)) else names(given)
  parts <- vapply(seq_along(given), function(i) {
    value <- given[[i]]
    if (nzchar(names[[i]])) return(sprintf("[%s] as %s", god_piece(names[[i]]), god_expr(value)))
    if (is.call(value) && identical(god_called(value), "across")) value <- god_unprefixed(value)
    word <- if (is.call(value) && is.symbol(value[[1L]])) as.character(value[[1L]]) else ""
    switch(word, where = god_across(value, verb), across = god_dplyr_across(value), god_expr(value))
  }, "")
  paste(parts, collapse = ", ")
}

# One `where(question, value)`, and the names its answers take.
god_across <- function(rule, verb) {
  parts <- god_match_arguments("where", as.list(rule)[-1L])
  if (length(parts) == 1L) return(sprintf("where %s", god_pick_condition(parts[[1L]])))
  if (!length(parts) %in% 2:3) {
    god_stop(sprintf("`%s(where(...))` takes a question about the columns, what to make of each, and `name` for what to call the answers", verb),
             call. = FALSE)
  }
  named <- if (length(parts) == 3L) {
    if (!is.character(parts[[3L]]) || length(parts[[3L]]) != 1L) {
      god_stop("`name` says what to call each answer, in quotes, with `{name}` for the column's own name: name = \"{name}_average\"", call. = FALSE)
    }
    sprintf(" name %s", god_text(parts[[3L]]))
  }
  sprintf("where %s as %s%s", god_pick_condition(parts[[1L]]), god_expr(god_mark_value(parts[[2L]])), if (is.null(named)) "" else named)
}

# **dplyr's `across` is told `where`, with the reader's own columns** (2026-12-22).
#
# It goes on as the question that chooses the columns, what is made of each, and what the
# answers are called, and the engine writes the reader's step with a `where` in it
# (2026-12-26). One function, `mean`, or several in a `list(mean = mean, max = max)`, each of
# which is a rule of its own here, with a `name` that keeps its answers apart. Whatever stood
# in a function of the reader's own, `~ round(.x, 1)`, was shown as `value * 2`.
god_dplyr_across <- function(e) {
  parts <- as.list(e)[-1L]
  given <- if (is.null(names(parts))) rep("", length(parts)) else names(parts)
  first <- function(name, place) {
    if (name %in% given) return(parts[[name]])
    left <- parts[!nzchar(given)]
    if (length(left) >= place) left[[place]]
  }
  columns <- first(".cols", 1L)
  asked <- first(".fns", if (".cols" %in% given) 1L else 2L)
  # `across(a, mean, na.rm = TRUE)` hands `na.rm` to each function, and `across(a, round, 1)` the 1.
  left <- parts[!nzchar(given)]
  more <- c(left[-seq_len(2L - sum(c(".cols", ".fns") %in% given))], parts[nzchar(given) & !given %in% c(".cols", ".fns", ".names")])
  if (is.null(names(more)) || !any(nzchar(names(more)))) names(more) <- NULL
  question <- if (!is.null(columns)) god_columns_asked(columns)
  if (is.null(question)) god_columns_unread("across", "where(starts_with(name, \"q\"), value * 2)", if (!is.null(columns)) list(columns))
  several <- is.call(asked) && identical(asked[[1L]], as.name("list")) && length(asked) > 1L
  asked <- if (several) as.list(asked)[-1L] else list(asked)
  labels <- if (is.null(names(asked))) rep("", length(asked)) else names(asked)
  template <- parts[[".names"]]
  template <- if (is.character(template) && length(template) == 1L) gsub("{.col}", "{name}", template, fixed = TRUE)
  paste(vapply(seq_along(asked), function(i) {
    label <- if (nzchar(labels[[i]])) labels[[i]] else if (is.symbol(asked[[i]])) as.character(asked[[i]]) else as.character(i)
    called <- if (!is.null(template)) gsub("{.fn}", label, template, fixed = TRUE) else if (several) paste0("{name}_", label)
    sprintf("across(%s, %s%s)", god_pick_condition(question), god_expr(god_mark_value(god_of_each(asked[[i]], more))),
            if (is.null(called)) "" else sprintf(", name = %s", god_text(called)))
  }, ""), collapse = ", ")
}

# A second table this pipeline reads, checked and recorded.
#
# Shared by every place that reaches for one, so a table named in a condition
# gets the same treatment as a table named by a verb.
god_use_table <- function(pipeline, name, other) {
  other <- god_as_frame(other)
  if (!is.data.frame(other) && !god_is_there(other)) {
    if (!is.null(said <- god_not_read(other, paste0("`", name, "`")))) god_stop(said, call. = FALSE)
    god_stop(sprintf("`%s` is not a table. A table is a data frame, or one that `god_table` opens", name), call. = FALSE)
  }
  tables <- .subset2(pipeline, "tables")
  if (!is.null(tables[[name]]) && !identical(tables[[name]], other)) {
    god_stop(
      sprintf("this pipeline already reads a different table called `%s`", name),
      call. = FALSE
    )
  }
  tables[[name]] <- other
  pipeline <- god_put(pipeline, "tables", tables)
  pipeline
}

# The names of the columns a pipeline's tables hold, together.
god_held_columns <- function(pipeline) {
  tables <- .subset2(pipeline, "tables")
  unlist(lapply(tables, function(table) names(god_columns(table))), use.names = FALSE)
}

# A verb's second table, given to the pipeline, and what the sentence calls it: the reader's own
# name for a data frame, and the name in parts for a table in the connection.
#
# **Any table can stand there** (2026-12-26). `join(L$products)` and
# `join(god_table("main.products"))` were refused for having no name, and Python answered both. One
# without a name is `other_table`, as the table a pipeline starts from is `table`.
god_second <- function(pipeline, written, other, verb) {
  if (inherits(other, "god_connected")) {
    name <- .subset2(other, "source")
    return(list(name = name, pipeline = god_use_table(pipeline, name, .subset2(other, "tables")[[1L]])))
  }
  if (inherits(other, "god_pipeline")) {
    # **A pipeline is a plan, and the other table has to be one.** The word that makes it a table
    # is said, where the message once spoke of names.
    said <- god_as_piped(written)
    god_stop(
      if (nchar(said) > 60L) sprintf("`%s` takes a table, and this is a pipeline. `collect(...)` around it runs it and gives its table", verb)
      else sprintf("`%s` takes a table, and `%s` is a pipeline. `collect(%s)` runs it and gives its table", verb, said, said),
      call. = FALSE)
  }
  if (!god_is_frame(other)) {
    handed <- god_handed(written)
    if (!is.null(said <- god_not_read(other, handed))) god_stop(said, call. = FALSE)
    god_stop(sprintf(
      if (is.language(written)) "`%s` needs another table, and %s is not one%s" else "`%s` needs another table, and this is %s%s",
      verb, handed, god_made_a_table(other, written)), call. = FALSE)
  }
  if (is.symbol(written)) {
    name <- god_sentence_name(as.character(written))
    god_remember(name, written)
  } else {
    name <- god_nameless(.subset2(pipeline, "tables"), god_as_frame(other))
    god_remember(name, NULL)
  }
  list(name = name, pipeline = god_use_table(pipeline, name, other))
}

# What a sentence calls another table that has no name: `other_table`, or the name it has already.
god_nameless <- function(tables, table) {
  name <- "other_table"
  count <- 1L
  while (!is.null(tables[[name]]) && !identical(tables[[name]], table)) {
    count <- count + 1L
    name <- paste0("other_table_", count)
  }
  name
}

# What makes a table of a value that is not one, where R has a word for it.
god_made_a_table <- function(value, written) {
  if (is.character(value) && length(value) == 1L && !is.language(written)) {
    return(sprintf(". Write the name of a table with no quotes round it: `%s`", god_r_name(value)))
  }
  shaped <- is.matrix(value) || (is.list(value) && length(value) && !is.null(names(value)))
  if (!shaped || !is.language(written)) return("")
  sprintf(". `as.data.frame(%s)` makes one of it", paste(trimws(deparse(written)), collapse = " "))
}

# The table that `matching` was given, found where the condition was written.
god_table_written <- function(written, here) {
  # The expression can be a pipeline of its own, `collect(vip |> take(3))`, whose verbs run now.
  asking <- mget(c("call", "here", "own"), envir = .god, ifnotfound = list(NULL))
  on.exit(for (what in names(asking)) .god[[what]] <- asking[[what]], add = TRUE)
  if (is.symbol(written)) {
    found <- god_look_up(as.character(written), here)
    if (is.null(found)) {
      god_stop(sprintf("`matching` names a table called `%s`, and there is no such table here", as.character(written)), call. = FALSE)
    }
    return(found)
  }
  if (!is.call(written)) return(written)
  tryCatch(eval(written, here), error = function(e) {
    god_stop(sprintf("R could not read `%s`: %s", paste(trimws(deparse(written)), collapse = " "), conditionMessage(e)), call. = FALSE)
  })
}

# A pipeline as the reader wrote it. R has made `keep(products, cost > 1)` of
# `products |> keep(cost > 1)` by the time that a function sees it.
god_as_piped <- function(e) {
  verb <- if (is.call(e) && is.symbol(e[[1L]])) as.character(e[[1L]]) else ""
  said <- function(x) paste(trimws(deparse(x)), collapse = " ")
  if (!verb %in% god_verb_names || length(e) < 2L || any(nzchar(names(e)[2L]))) return(said(e))
  paste(god_as_piped(e[[2L]]), "|>", said(e[-2L]))
}

god_verb_names <- c("keep", "pick", "add", "summarize", "sort", "take", "take_last", "join", "add_rows",
                    "add_combinations", "drop_duplicates", "rename", "drop_missing", "fill_missing",
                    "lengthen", "widen")

# Every table named by a `matching` anywhere inside an expression.
#
# The walk looks for the call rather than trusting a fixed argument position,
# because `not matching(...)` wraps it and a condition may nest it further.
god_tables_named <- function(e) {
  if (!is.call(e)) {
    return(list())
  }
  found <- list()
  head <- e[[1L]]
  args <- as.list(e)[-1L]

  if (is.symbol(head) && identical(as.character(head), "matching")) {
    named <- names(args)
    if (is.null(named)) named <- rep("", length(args))
    positional <- args[named == ""]
    if (length(positional) == 1L && !identical(positional[[1L]], quote(expr = ))) found <- positional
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
    # `pick(pet, drop = fee)` was told to rename `fee` to `drop` (2026-12-28).
    out <- intersect(renamed, c("drop", "except", "exclude", "without", "omit", "remove"))
    if (length(out) && length(left <- god_columns_in(chosen[[match(out[[1L]], renamed)]]))) {
      god_stop(sprintf("`pick` takes no argument called `%s`. The columns to leave out go in `all_but`: pick(all_but(%s))", out[[1L]],
                       paste(vapply(left, god_r_name, ""), collapse = ", ")), call. = FALSE)
    }
    i <- which(nzchar(renamed) & vapply(chosen, function(x) is.symbol(x) && nzchar(as.character(x)), logical(1)))
    if (length(i)) {
      god_stop(sprintf(
        "`pick` chooses columns by the names they have. A new name is a step of its own: rename(%s = %s)",
        god_r_name(renamed[[i[[1L]]]]), god_r_name(as.character(chosen[[i[[1L]]]]))
      ), call. = FALSE)
    }
  }
  # `pick(everything())` chooses nothing.
  if (length(chosen) == 1L && is.call(chosen[[1L]]) && identical(god_unprefixed(chosen[[1L]]), quote(everything()))) {
    god_stop("`everything()` is every column, and a table keeps every column without a `pick`. Leave the step out", call. = FALSE)
  }
  god_columns_only(chosen, "pick")
  if (!is.null(step <- god_listed_step(chosen, god_asked(pipeline, parent.frame(), "pick")))) return(step)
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
      names <- c(names, god_name(part, where = "pick", beside = length(chosen) > 1L))
      next
    }
    inner <- as.list(part)[-1L]
    if (identical(word, "where") && length(inner) != 1L) {
      if (length(inner)) god_only_chooses(part, "pick")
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
#' Every value is worked out from the table as it comes in. So a column made here can be used from the next step on, and
#' where a column is replaced, the other values of the same step read it as it was before.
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
  god_no_dplyr_arguments(given, "add", pipeline, grouping, parent.frame())
  asked <- god_settle_all(given, pipeline, parent.frame(), "add")

  god_in_their_words(god_step(pipeline, sprintf("add %s%s", god_made(asked, "add"), god_grouping(grouping))), given, parent.frame())
}

#' Collapse to one row per group
#'
#' @param .data A table, or a pipeline.
#' @param ... Named columns, each one an aggregation:
#'   `total_margin = total(margin)`. `where()` gives one answer for every column a
#'   question chooses, leaving out the ones in `by`:
#'   `where(kind == "number", average(value), name = "\{name\}_average")`.
#' @param by Columns to group by. Without it the whole table is one group, and so is
#'   a table that dplyr's `group_by()` has grouped.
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
  god_no_dplyr_arguments(given, "summarize", pipeline, grouping, parent.frame())
  asked <- god_settle_all(given, pipeline, parent.frame(), "summarize")

  god_in_their_words(god_step(pipeline, sprintf("summarize %s%s", god_made(asked, "summarize"), god_grouping(grouping))), given, parent.frame())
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
  smallest <- "Smallest first is what `sort` does with nothing said: sort(revenue)."
  god_columns_only(keys, "sort", c("desc", "missing"), list(
    descending = "Largest first is `desc`: sort(revenue, desc = TRUE).", ascending = smallest, asc = smallest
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

  clause <- if (identical(missing, "first")) " missing first" else ""
  god_no_chooser(keys, "sort", desc, missing)
  # A key that is worked out, and keys in a `c()`, are the engine's to put right, with the way each of them runs.
  given <- god_asked(pipeline, parent.frame(), "sort", unlist(lapply(keys, all.vars)))
  given$set <- TRUE
  apart <- god_keys_apart(keys, god_settle(desc, given))
  if (!is.null(apart)) {
    step <- god_step(pipeline, sprintf("sort %s%s", paste0(apart$text, ifelse(apart$down, " descending", ""), collapse = ", "), clause))
    god_check(step)
    return(step)
  }
  god_no_marked_key(keys, "sort", missing)
  columns <- vapply(keys, god_name, character(1), where = "sort")
  # A value the session holds stands in `desc` as it does everywhere: a name
  # the sort goes by is that column, and any other is what R holds.
  asked <- god_asked(pipeline, parent.frame(), "sort", vapply(keys, as.character, ""))
  # `desc = c(region, revenue)` names several, and `c(TRUE, FALSE)` is told by name.
  asked$set <- TRUE
  desc <- god_settle(desc, asked)
  down <- god_turned(desc, keys, "sort")
  written <- sprintf("[%s]%s", columns, ifelse(down, " descending", ""))

  # Only the clause that was asked for is written. `missing = "last"` is what a
  # bare sort already means, so spelling it would put a word into the sentence
  # the caller did not write — and the sentence is what the parity harness
  # compares.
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
#'   `by = c(region, customer_id == id)`. A row whose key is missing has no
#'   partner, also where the other table has a missing key.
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

  second <- god_second(pipeline, substitute(other), other, "join")
  name <- second$name
  pipeline <- second$pipeline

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
  god_nothing_else(as.list(substitute(list(...)))[-1L], "add_rows", substitute(other))
  pipeline <- god_head(.data, substitute(.data), "add_rows")
  second <- god_second(pipeline, substitute(other), other, "add_rows")
  god_step(second$pipeline, sprintf("add_rows %s", second$name))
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
  grouping <- if (missing(by)) character() else god_names(substitute(by), "by")
  step <- god_listed_step(chosen, god_asked(pipeline, parent.frame(), "add_combinations"), god_grouping(grouping), by_name = TRUE)
  if (!is.null(step)) return(step)
  names <- vapply(chosen, god_name, character(1), where = "add_combinations", beside = length(chosen) > 1L)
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
#' @param ... Nothing. A column named here is refused, with the steps that keep one row of
#'   each of its values.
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
  # **Which row of each set stays goes on too** (2026-12-26): dplyr's `.keep_all`,
  # pandas' `keep`, and the `by` and `fromLast` of R's own `unique`. Each was told only
  # that there is no such argument.
  chosen <- as.list(substitute(list(...)))[-1L]
  god_no_empty_place(chosen, "drop_duplicates")
  given <- if (is.null(names(chosen))) rep("", length(chosen)) else names(chosen)
  # `on` is what a join calls it, and `subset` is pandas' word.
  if (!"by" %in% given && any(given %in% c("on", "subset"))) names(chosen) <- given <- replace(given, match(TRUE, given %in% c("on", "subset")), "by")
  other <- setdiff(given[nzchar(given)], c("by", ".keep_all", "keep", "fromLast"))
  if (length(other)) {
    god_stop(sprintf(paste0(
      "`drop_duplicates` takes no argument called `%s`. It keeps one row of each set of ",
      "rows that are the same in every column: `drop_duplicates()`"
    ), other[[1L]]), call. = FALSE)
  }
  yes <- function(name) isTRUE(chosen[[name]]) || identical(chosen[[name]], quote(T))
  bare <- chosen[!nzchar(given)]
  kept <- if ("keep" %in% given) sprintf(" keep %s", god_argument(chosen[["keep"]]))
          else if (yes("fromLast")) " keep \"last\""
          else if (yes(".keep_all") || "by" %in% given) " keep_all yes"
          else ""
  step <- god_listed_step(bare, god_asked(pipeline, parent.frame(), "drop_duplicates"), kept, by_name = TRUE)
  if (!is.null(step)) return(step)
  names <- c(vapply(bare, god_name, character(1), where = "drop_duplicates", beside = length(bare) > 1L),
             if ("by" %in% given) god_names(chosen[["by"]], "by"))
  god_step(pipeline, paste0("drop_duplicates", if (length(names)) sprintf(" [%s]", paste(names, collapse = ", ")), kept))
}

# `rename(where(starts_with(name, "q"), join_text("old_", name)))`, or a rule for
# every column, `rename(lower(name))`. NULL where the pairs were named instead.
god_renaming <- function(pairs, pipeline, here) {
  # `rename(where(Q), upper(name))` and `rename(where(Q), toupper)`, with the rule beside its `where` (2026-12-27).
  if (length(pairs) == 2L && is.null(names(pairs)) && is.call(pairs[[1L]]) && identical(god_called(pairs[[1L]]), "where") && length(pairs[[1L]]) == 2L) {
    whole <- god_renaming(list(as.call(c(as.list(pairs[[1L]]), pairs[[2L]]))), pipeline, here)
    return(sub(" as ", ", ", whole, fixed = TRUE))
  }
  if (length(pairs) != 1L || !is.null(names(pairs))) return(NULL)
  asked <- god_asked(pipeline, here, "rename")
  # **`rename(toupper)`, `rename(\(n) paste0("x_", n))` and `rename(~ toupper(.x))`** go on with what the function makes of a name, and the
  # engine tells the rule (2026-12-27). The two in the middle were told that god cannot read them.
  rule <- god_ungroup(pairs[[1L]])
  if (is.symbol(rule) && !as.character(rule) %in% god_columns_now(asked) && is.function(get0(as.character(rule), here)) ||
      is.call(rule) && (identical(rule[[1L]], as.name("function")) || identical(rule[[1L]], as.name("~")) && length(rule) == 2L)) {
    pairs[[1L]] <- call(".god_function", god_of_each(rule, columns = list(quote(name))))
  }
  if (!is.call(pairs[[1L]])) return(NULL)
  asked$words <- "name"
  rule <- god_settle(pairs[[1L]], asked)
  # `rename(orders$price)` names a column, and no rule for one.
  if (!is.call(rule)) return(NULL)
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
  # **`rename(c(margin = "profit"))`, the pairs in a vector** (2026-12-27).
  held <- if (length(pairs) == 1L && god_called_c(pairs[[1L]])) as.list(pairs[[1L]])[-1L]
  if (length(held) && !is.null(names(held)) && all(nzchar(names(held))) && all(vapply(held, function(x) is.symbol(x) || is.character(x), NA))) {
    line <- as.call(c(list(as.name("rename")), lapply(held, function(x) as.name(as.character(x)))))
    god_stop(sprintf("`rename` takes the pairs themselves, and no `c` around them: %s", god_coded(god_shown(line))), call. = FALSE)
  }
  if (!length(pairs) || is.null(names) || any(!nzchar(names))) {
    god_stop("`rename` takes `new = old` pairs: rename(margin = profit). A rule for many columns makes each new name from the old, `name`: rename(lower(name))", call. = FALSE)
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
  step <- god_listed_step(chosen, god_asked(pipeline, parent.frame(), "drop_missing"), by_name = TRUE)
  if (!is.null(step)) return(step)
  names <- vapply(chosen, god_name, character(1), where = "drop_missing", beside = length(chosen) > 1L)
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
  given <- as.list(substitute(list(...)))[-1L]
  # **Every column that a question chooses is `add`'s to fill** (2026-12-27), and tidyr's
  # `replace_na(list(q1 = 0))` holds in a list what stands here without one.
  bare <- if (is.null(names(given))) given else given[!nzchar(names(given))]
  asked <- god_asked_among(bare, pipeline, parent.frame(), "fill_missing")
  if (!is.null(asked)) {
    beside <- if (length(given) == 2L && length(bare) == 2L && !grepl(" as ", asked, fixed = TRUE)) sprintf(", %s", god_expr(given[[2L]])) else ""
    return(god_step(pipeline, sprintf("fill_missing %s%s", asked, beside)))
  }
  held <- if (length(given) == 1L && length(bare) == 1L && is.call(bare[[1L]])) as.list(bare[[1L]])
  if (length(held) > 1L && as.character(held[[1L]])[[1L]] %in% c("list", "c") && !is.null(names(held)) && all(nzchar(names(held)[-1L]))) {
    god_stop(sprintf("`fill_missing` takes each column's name in front of the value to put in its holes, and not a list: fill_missing(%s)",
                     paste(sprintf("%s = %s", vapply(names(held)[-1L], god_r_name, ""), vapply(held[-1L], god_shown, "")), collapse = ", ")),
             call. = FALSE)
  }
  # `fill_missing(c(price, cost), 0)`: one value for each of them.
  each <- if (length(given) == 2L && length(bare) == 2L && is.call(given[[1L]]) && identical(god_called(given[[1L]]), "c") && is.null(names(given[[1L]]))) as.list(given[[1L]])[-1L]
  if (length(each) && all(vapply(each, function(x) is.symbol(x) || is.character(x), NA)) && !is.null(given[[2L]])) {
    line <- sprintf("fill_missing(%s)", paste(sprintf("%s = %s", vapply(each, function(x) god_r_name(as.character(x)), ""), god_shown(given[[2L]])), collapse = ", "))
    god_stop(sprintf("`fill_missing` takes each column with the value to put in its holes: %s", god_coded(line)), call. = FALSE)
  }
  given <- god_settle_all(given, pipeline, parent.frame(), "fill_missing")
  god_step(pipeline, sprintf("fill_missing %s", god_filled(given)))
}

# The columns `fill_missing` is given, each with what goes in its holes.
#
# **tidyr's `fill(w, .direction = "up")` goes on as the call it stands for** (2026-12-26), and a
# column with no value as itself, so that the engine's refusal holds the reader's own columns,
# their group, their sort and the way they fill. Every direction was told to carry the last
# value down.
god_filled <- function(given) {
  if (!length(given)) god_stop("`fill_missing` needs at least one column", call. = FALSE)
  god_no_empty_place(given, "fill_missing")
  names <- if (is.null(names(given))) rep("", length(given)) else names(given)
  way <- given[names == ".direction"]
  paste(vapply(which(names != ".direction"), function(i) {
    value <- god_expr(given[[i]])
    if (nzchar(names[[i]])) return(sprintf("[%s] as %s", god_piece(names[[i]]), value))
    if (length(way)) sprintf("%s as fill(%s, direction = %s)", value, value, god_argument(way[[1L]])) else value
  }, ""), collapse = ", ")
}

#' Turn columns into rows
#'
#' The table gets longer: each row becomes several, one for each of the columns
#' you name. The name says which way it goes, because nobody could ever remember
#' which of `melt` and `cast` did this.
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
  god_in_our_words("lengthen")
  chosen <- as.list(substitute(list(...)))[-1L]
  god_columns_only(chosen, "lengthen", c("name", "value"))
  chosen <- god_settle_questions(chosen, pipeline, parent.frame(), "lengthen")

  if (!length(chosen)) {
    god_stop(
      "`lengthen` needs the columns that become rows: lengthen(q1, q2, q3). `all_but(id)` names the ones to leave instead",
      call. = FALSE
    )
  }

  said <- god_naming(
    if (base::missing(name)) NULL else substitute(name),
    if (base::missing(value)) NULL else substitute(value),
    "lengthen",
    value_is_expression = FALSE
  )
  after <- if (nzchar(said)) sprintf(" as %s", said) else ""
  step <- god_listed_step(chosen, god_asked(pipeline, parent.frame(), "lengthen"), after)
  if (!is.null(step)) return(step)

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
      if (length(inner)) god_only_chooses(first, "lengthen")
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
    names <- vapply(chosen, god_name, character(1), where = "lengthen", beside = length(chosen) > 1L)
    selector <- sprintf(
      "%s[%s]",
      if (inverted) "all_but " else "",
      paste(names, collapse = ", ")
    )
  }

  god_step(pipeline, sprintf("lengthen %s%s", selector, after))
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
  pipeline <- god_head(.data, substitute(.data), "widen")
  god_in_our_words("widen")
  god_nothing_else(as.list(substitute(list(...)))[-1L], "widen")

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
    out <- paste0(out, god_grouping(god_names(substitute(by), "by")))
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
    # `add_rows(id = 9, customer = "Zoe")`, as tibble's `add_row` takes a new row. With a table
    # beside it, as in `add_rows(more, by = id)`, the name is the one thing too much.
    if (identical(verb, "add_rows") && all(nzchar(named)) && identical(condition, quote(expr = ))) {
      god_stop(sprintf("`add_rows` takes the new rows as a table: add_rows(%s)",
                       god_shown(as.call(c(list(as.name("data.frame")), given)))), call. = FALSE)
    }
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
  # `join(vip, join_by(customer))` is told the key as god writes it.
  if (identical(verb, "join")) for (part in given) god_no_dplyr_keys(part, if (is.call(part)) as.list(part)[-1L])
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
  # `take(3, desc(price))`, as dplyr's `slice_max` and `top_n` are given what they go by.
  down <- vapply(given, function(x) is.call(x) && god_called(x) %in% c("desc", "-") && length(x) == 2L, NA)
  if (startsWith(verb, "take") && any(down)) {
    keys <- lapply(given, function(x) if (is.call(x) && god_called(x) %in% c("desc", "-") && length(x) == 2L) x[[2L]] else x)
    line <- sprintf("%s |> %s(%s)", god_ordered(vapply(keys, god_shown, ""), down), verb, paste(deparse(first), collapse = " "))
    return(sprintf("`%s` takes a number of rows, and the order goes in a step before it: %s", verb, god_coded(line)))
  }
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
  told <- vapply(at, function(i) god_other_argument(verb, named[[i]], given[[i]], given), "")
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

# The columns in what another package's argument was handed, as god writes each: `c("id", "day")`,
# `list(id, day)` and `id` all hold columns.
god_columns_in <- function(value) {
  if (is.character(value)) return(vapply(value, god_r_name, "", USE.NAMES = FALSE))
  if (is.call(value) && god_called(value) %in% c("c", "list", ".", "vars", "cols", "join_by")) {
    return(unlist(lapply(as.list(value)[-1L], god_columns_in)))
  }
  if (is.symbol(value)) return(god_r_name(as.character(value)))
  paste(deparse(value), collapse = " ")
}

# `lengthen(cols = -id)` and `lengthen(cols = starts_with("q"))`: the columns with no name in front, and as god chooses them.
god_columns_unnamed <- function(verb, value) {
  value <- god_unprefixed(god_ungroup(value))
  helper <- is.call(value) && !god_called(value) %in% c("list", ".", "vars", "cols") && !identical(god_called(value), "where")
  plain <- function(x) is.symbol(x) || is.character(x)
  inside <- if (is.call(value) && god_called(value) %in% c("-", "!") && length(value) == 2L) god_ungroup(value[[2L]])
  listed <- if (is.call(inside) && identical(god_called(inside), "c")) as.list(inside)[-1L] else if (!is.null(inside)) list(inside)
  run <- god_columns_run(value)
  said <- if (!is.null(run)) paste(vapply(run, god_r_name, ""), collapse = ", ")
          else if (length(listed) && all(vapply(listed, plain, NA))) sprintf("all_but(%s)", paste(vapply(listed, function(x) god_r_name(as.character(x)), ""), collapse = ", "))
          else if (!helper || (identical(god_called(value), "c") && all(vapply(as.list(value)[-1L], plain, NA)))) paste(god_columns_in(value), collapse = ", ")
          else if (!is.null(asked <- god_columns_asked(value))) sprintf("where(%s)", god_shown(asked))
  sprintf("Its columns go in unnamed%s", if (is.null(said)) "" else sprintf(": %s(%s)", verb, said))
}

# Whose rows a join keeps, by the names other packages have for it.
god_survivors <- c(
  this = "The rows of this table all stay, which is what `join` does with nothing said",
  none = "Keeping only the rows with a partner is unmatched = \"none\"",
  both = "Keeping every row of both tables is unmatched = \"both\"",
  other = "Keeping every row of the other table is the same join, starting from the other table",
  semi = "Keeping the rows with a partner, and no column of the other table, is keep(matching(other, by = ...))",
  anti = "Keeping the rows with no partner is keep(!matching(other, by = ...))",
  "Whose unmatched rows stay is `unmatched`: \"this\", \"none\" or \"both\""
)

# What god calls an argument another package's verb takes, or nothing where
# there is nothing to say. `value` is what the reader handed it, unevaluated, and `given` is
# everything beside it, so that an example has the reader's own columns in it (2026-12-26).
god_other_argument <- function(verb, wrong, value, given) {
  shown <- paste(deparse(value), collapse = " ")
  of <- function(...) for (name in c(...)) if (!is.null(given[[name]])) return(given[[name]])
  yes <- !identical(value, FALSE)
  own <- unlist(lapply(given[!nzchar(names(given))], god_columns_in))
  # A column by the name another argument gives it, or `value`, which tidyr calls its new one.
  column <- function(...) {
    named <- of(...)
    if (is.null(named)) "value" else god_columns_in(named)[[1L]]
  }
  # A column named in quotes, as tidyr names a new one, is bare here.
  bare <- if (is.character(value) && length(value) == 1L) god_r_name(value) else shown
  is_word <- is.symbol(value) || (is.character(value) && length(value) == 1L)
  shape <- {
    # `names_from = c(q, year), names_sep = "."` is one text with each column's name in braces.
    parts <- of("names_to", "names_from")
    parts <- if (is.call(parts)) god_columns_in(parts)
    between <- of("names_sep")
    named <- length(parts) > 1L && all(grepl("^[[:alpha:]_][[:alnum:]_]*$", parts))
    sprintf("The shape of the names goes in `name`, in quotes: name = \"%s\"",
            paste0("{", if (named) parts else c("question", "year"), "}", collapse = if (is.character(between)) between else "_"))
  }
  told <- switch(
    paste(verb, wrong),
    "pick columns" = , "sort columns" = , "drop_missing cols" = , "lengthen cols" =
      god_columns_unnamed(verb, value),
    # `subset(orders, price > 4, select = c(id, price))`.
    "keep select" = if (!is.character(value) && !is.numeric(value)) {
      sprintf("`pick` chooses the columns in the next step%s", if (length(chosen <- god_columns_in(value)) && !any(c("-", ":", "!") %in% all.names(value)))
        sprintf(": pick(%s)", paste(chosen, collapse = ", ")) else "")
    },
    # **`sort(revenue, asc = TRUE)` was asked whether `desc` was meant**, and `ascending = TRUE` was told `desc = TRUE` (2026-12-28).
    "sort asc" = , "sort ascending" = , "sort increasing" = , "sort decreasing" = , "sort descending" = , "sort reverse" = , "sort rev" = {
      up <- wrong %in% c("asc", "ascending", "increasing")
      down <- tryCatch(as.logical(eval(value, baseenv())), error = function(e) !up)
      if (up) down <- !down
      if (!any(down %in% TRUE)) sprintf("Smallest first is what `sort` does with nothing said%s", if (length(own)) paste0(": ", god_ordered(own, rep(FALSE, length(own)))) else "")
      else if (!length(own)) "Largest first is `desc = TRUE`, beside the column"
      else sprintf("Largest first is `desc`: %s", god_ordered(own, rep_len(down %in% TRUE, length(own))))
    },
    # `.by_group = FALSE` was told what `TRUE` means (2026-12-28).
    "sort .by_group" = if (!yes) "The rows are sorted by the columns that it names alone with nothing said" else if (length(own)) sprintf("Write the group's column first, in front of `%s`", own[[1L]]) else "Write the group's column first",
    "sort na.last" = if (yes) "The rows with no value go last with nothing said" else "Where the rows with no value go is missing = \"first\"",
    "lengthen names_to" = if (is_word) sprintf("`names_to` is `name` here: name = %s", bare) else shape,
    "lengthen values_to" = sprintf("`values_to` is `value` here: value = %s", bare),
    "lengthen names_sep" = , "lengthen names_pattern" = , "lengthen names_prefix" = ,
    "widen names_sep" = , "widen names_prefix" = , "widen names_glue" = shape,
    "lengthen values_drop_na" = sprintf("Drop those rows in the next step: drop_missing(%s)", column("values_to", "value")),
    "widen names_from" = if (is_word) sprintf("`names_from` is `name` here: name = %s", bare) else shape,
    "widen values_from" = if (is_word) {
      sprintf("`values_from` is `value` here: value = %s", bare)
    } else {
      "`values_from` is `value` here, and it takes one column"
    },
    "widen id_cols" = sprintf("`id_cols` is `by` here: by = %s", bare),
    "widen values_fill" = sprintf("What an empty cell holds is missing = %s. It needs `giving` beside it, with the names of the columns that `widen` makes",
                                  if (is.call(value) && length(value) == 2L) paste(deparse(value[[2L]]), collapse = " ") else shown),
    "widen values_fn" = {
      words <- c(mean = "average", sum = "total", max = "largest", min = "smallest", median = "median", sd = "standard_deviation",
                 first = "first", last = "last", n_distinct = "unique_count")
      word <- intersect(all.names(value), names(words))
      sprintf("What to do with several values in one cell goes in `value`: value = %s",
              if (any(all.names(value) %in% c("length", "n"))) "row_count()"
              else sprintf("%s(%s)", if (length(word)) words[[word[[1L]]]] else "average", column("values_from", "value")))
    },
    "take .by" = , "take_last .by" = , "take group_by" = , "add_combinations .by" = sprintf("The group is `by` here: by = %s", bare),
    "take with_ties" = , "take_last with_ties" = paste("Rows level with the last one are", if (identical(value, FALSE) || identical(value, quote(F))) "left out with nothing said" else sprintf("`ties`: ties = %s", shown)),
    "take order_by" = , "take_last order_by" = {
      keys <- if (is.call(value) && god_called(value) %in% c("c", "list", "tibble", "data.frame", "pick")) as.list(value)[-1L] else list(value)
      down <- vapply(keys, function(key) is.call(key) && god_called(key) %in% c("desc", "-") && length(key) == 2L, NA)
      keys[down] <- lapply(keys[down], `[[`, 2L)
      sprintf("The order goes in a step before it: %s", god_ordered(vapply(keys, god_shown, ""), down))
    },
    "take prop" = , "take_last prop" = "It counts rows, and takes no share of them",
    "join on" = , "join by.x" = , "join by.y" = , "join left_on" = , "join right_on" = {
      ours <- of("on", "by.x", "left_on")
      theirs <- of("on", "by.y", "right_on")
      if (is.null(ours) || is.null(theirs)) {
        "The keys go in `by`, with this table's name first: by = customer_id == id"
      } else {
        ours <- god_columns_in(ours)
        theirs <- rep_len(god_columns_in(theirs), length(ours))
        keys <- ifelse(ours == theirs, ours, sprintf("%s == %s", ours, theirs))
        sprintf("The keys go in `by`: by = %s", if (length(keys) == 1L) keys else sprintf("c(%s)", paste(keys, collapse = ", ")))
      }
    },
    "join how" = , "join type" = , "join all" = , "join all.x" = , "join all.y" = {
      whose <- c(left = "this", inner = "none", full = "both", outer = "both", right = "other", semi = "semi", anti = "anti",
                 all = "both", all.x = "this", all.y = "other")
      asked <- if (is.character(value)) value else if (yes) wrong else "inner"
      god_survivors[[if (asked %in% names(whose)) whose[[asked]] else length(god_survivors)]]
    },
    "join suffix" = , "join suffixes" = "Two columns of one name never arrive here, so rename one before the join: rename(new_name = old_name)",
    "add_combinations fill" = if (is.call(value) && length(names(value)) > 1L) {
      sprintf("Fill the new rows in the next step: fill_missing(%s)", sub("^[^(]*\\((.*)\\)$", "\\1", shown))
    } else {
      "Fill the new rows in the next step, with `fill_missing`"
    },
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
#
# **The rest of the step is told with it** (2026-12-27). `summarize(n = n(), m = mean(price),
# .by = customer)` was told of `.by` alone, and of the two functions when it was asked again.
# The step is asked of the engine without the dots, and what the engine says of it comes first.
god_no_dplyr_arguments <- function(given, verb, pipeline, by, here) {
  dotted <- intersect(names(given), c(".by", ".groups", ".keep", ".before", ".after"))
  if (!length(dotted)) return(invisible(NULL))
  wrong <- dotted[[1L]]
  made <- setdiff(names(given), c("", dotted))
  made <- if (length(made)) made[[1L]] else "margin"
  rest <- given[!names(given) %in% dotted]
  said <- tryCatch({
    group <- if (".by" %in% dotted) god_names(given[[".by"]], "by") else by
    settled <- god_settle_all(rest, pipeline, here, verb)
    god_check(god_in_their_words(god_step(pipeline, sprintf("%s %s%s", verb, god_made(settled, verb), god_grouping(group))), rest, here))
    ""
  }, god_error = conditionMessage)
  if (startsWith(said, "\nillegal: ")) {
    also <- switch(
      wrong,
      .by = "`.by` is `by` here",
      .groups = sprintf("Take `.groups` out too, because god's `%s` leaves no groups behind", verb),
      .keep = "Take `.keep` out too, because `pick` chooses the columns that stay, in the next step",
      sprintf("Take `%s` out too, because `pick` moves a column, in the next step", wrong)
    )
    at <- regexpr("\n  |", said, fixed = TRUE)
    if (at < 0L) at <- nchar(said) + 1L
    god_stop(paste0(substr(said, 1L, at - 1L), ". ", also, substring(said, at)), call. = FALSE)
  }
  # What R's side has against the group is said first, because the line below was not answered.
  if (nzchar(said) && identical(wrong, ".by")) god_stop(paste0(trimws(said), ". `.by` is `by` here"), call. = FALSE)
  god_stop(
    switch(
      wrong,
      .by = sprintf("`.by` is dplyr's word for the group, and god writes it without the dot: %s",
                    god_shown(as.call(c(list(as.name(verb)), rest, list(by = given[[wrong]]))))),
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
  # The reader's own call and where it was written, for a refusal that shows it put right.
  .god$call <- sys.call(-1L)
  # A verb called by its value, as `do.call(add, ...)` does, is shown by its name.
  if (is.function(.god$call[[1L]])) .god$call[[1L]] <- as.name(verb)
  .god$here <- parent.frame(2L)
  .god$own <- NULL
  god_note_held(as.list(.god$call)[-(1:2)], .god$here)
  if (inherits(data, "god_pipeline")) {
    # A table in the connection is a table until its first step.
    class(data) <- "god_pipeline"
    .god$now <- god_asked(data, .god$here, verb)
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
  pipeline <- structure(
    # `tables` rather than one table, because `join` names a second one and the
    # grammar has to be told about every table a sentence reads.
    list(source = name, tables = tables, steps = character()),
    class = "god_pipeline"
  )
  # The columns of this step, for a helper that names some of them by their place, `q1:q3`.
  .god$now <- god_asked(pipeline, .god$here, verb)
  pipeline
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
  # The text is worked out here, and what it holds may ask for the columns of this step.
  force(text)
  .god$now <- NULL
  pipeline <- god_put(pipeline, "steps", c(.subset2(pipeline, "steps"), text))
  if (length(own <- .god$own)) {
    .god$own <- NULL
    god_named_alone(pipeline, own)
  }
  pipeline
}

# A pipeline given to the engine to be checked, which stops with what the engine says of it.
god_check <- function(pipeline) {
  asked <- god_written(pipeline)
  god_call(c(columns_args(.subset2(pipeline, "tables"), .subset2(pipeline, "source"), asked = asked), "--names", "--language", "r"), asked)
}

# `orders |> keep(orders$price > 5)`, told to name the column alone.
#
# **The engine is asked about the step first**, read with the name alone, because what it says can be
# of more than the name: `keep(orders$price > mean(orders$price))` is told both at once.
god_named_alone <- function(pipeline, own) {
  god_check(pipeline)
  call <- .god$call
  for (part in own) call <- god_swapped(call, part$written, as.name(part$column))
  # `keep(price > orders$price)` holds a column against itself.
  itself <- function(e) {
    is.call(e) && ((length(e) == 3L && identical(e[[2L]], e[[3L]]) && god_called(e) %in% c(names(god_comparisons), names(god_arithmetic))) ||
                     any(vapply(seq_along(e)[-1L], function(i) !identical(e[[i]], quote(expr = )) && itself(e[[i]]), NA)))
  }
  if (itself(call)) {
    name <- own[[1L]]$column
    held <- .subset2(god_columns(.subset2(pipeline, "tables")[[1L]]), name)
    word <- if (is.numeric(held)) "average" else if (inherits(held, c("Date", "POSIXct"))) "largest"
    first <- if (!is.null(word) && identical(make.names(name), name)) {
      sprintf(" An answer about all of them, such as the %s, is a column first: add(%s_%s = %s(%s))", word, word, name, word, name)
    } else ""
    god_stop(sprintf("`%s` is the column `%s` itself, so this holds each value against itself.%s", god_shown(own[[1L]]$written), name, first),
             call. = FALSE)
  }
  god_stop(sprintf("`%s` is a whole column of values. A sentence names the column instead: %s", god_shown(own[[1L]]$written),
                   god_call_shown(call, sprintf("`%s`", god_r_name(own[[1L]]$column)))), call. = FALSE)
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

god_grouping <- function(names) {
  if (!length(names)) {
    return("")
  }
  if (inherits(names, "god_keys")) return(sprintf(" by %s", paste(names, collapse = ", ")))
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
#
# `god_put` is the same door for putting a part in.
god_put <- function(pipeline, part, value) {
  class <- class(pipeline)
  pipeline <- unclass(pipeline)
  pipeline[[part]] <- value
  structure(pipeline, class = class)
}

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
    "a plan has no rows or columns yet",
    "`collect(pipeline)` makes the table, for a plot or for `nrow`"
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

#' @export
dimnames.god_pipeline <- function(x) {
  # `colnames(west) <- c("shop", "price")` asks this first. A call of `dimnames` stands in between in some versions of R.
  for (call in rev(sys.calls())[2:3]) if (is.call(call) && identical(call[[1L]], as.name("colnames<-"))) names(x) <- NULL
  names(x)
}

# **What R puts into a table is a step here** (2026-12-27). `west$year <- 2026` and `west$cost <- NULL` said nothing and changed nothing,
# because R put the value into the list that a pipeline is. `names(west) <- ...` broke the pipeline.
god_not_changed <- function(written, step) {
  god_stop(sprintf("a pipeline is a plan for a table, and `%s` changes a table. %s", written, step), call. = FALSE)
}

god_no_new_column <- function(name, value, written) {
  if (is.null(value)) {
    god_not_changed(written, sprintf("The step that leaves a column out is `pick`: `pipeline |> pick(all_but(%s))`", god_r_name(name)))
  }
  shown <- if (is.atomic(value) && length(value) == 1L) god_shown(value) else "..."
  god_not_changed(written, sprintf("The step that makes a column is `add`: `pipeline |> add(%s = %s)`", god_r_name(name), shown))
}

#' @export
`$<-.god_pipeline` <- function(x, name, value) god_no_new_column(name, value, sprintf("$%s <-", name))

#' @export
`[[<-.god_pipeline` <- function(x, i, ..., value) {
  if (is.character(i) && length(i) == 1L) god_no_new_column(i, value, sprintf("[[\"%s\"]] <-", i))
  god_not_changed("[[...]] <-", "The step that makes a column is `add`: `pipeline |> add(new_name = ...)`")
}

#' @export
`[<-.god_pipeline` <- function(x, i, j, ..., value) {
  asked <- if (!missing(i)) substitute(i)
  if (is.character(asked) && length(asked) == 1L && missing(j)) god_no_new_column(asked, value, sprintf("[\"%s\"] <-", asked))
  god_not_changed("[...] <-", "The steps that change its values are `add`, with `when` for some of the rows, and `fill_missing` for the missing ones")
}

#' @export
`names<-.god_pipeline` <- function(x, value) {
  god_not_changed("names() <-", "The step that gives columns new names is `rename`: `pipeline |> rename(new_name = old_name)`")
}
