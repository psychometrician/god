# Translating R's own expressions into the grammar's text.
#
# **This is the one piece of real logic that lives in a host language**, and it is
# worth saying why it is allowed to when nothing else is. The verbs above it are a
# syntax builder: they arrange words and invent no meaning. This file is different
# — it reads R's syntax tree and decides what each node says in the grammar — and
# a second copy of it will be written for Python.
#
# Two copies of a decision can disagree, which is the thing this project exists to
# prevent, so the translator is deliberately kept to a shape where disagreement is
# **visible rather than latent**: it is a table of one-to-one rewrites with no
# defaults and no cleverness. A node this file does not recognize is refused by
# name. It never guesses, because a guess here is a sentence that means one thing
# in R and another in Python, and neither host would report a problem.
#
# What it does not do is check anything. Whether `[revenue]` exists, whether
# `total` may appear where it was written, whether the types line up — all of that
# is the grammar's, and asking it here would be asking it twice, in two languages,
# with two answers.

# R's spelling on the left, the grammar's on the right (§2.4).
#
# These are the words where the hosts genuinely disagree, so each one is a token
# that had to be replaced rather than passed through.
god_comparisons <- c(
  "==" = "is",
  "!=" = "is not",
  "<" = "<",
  "<=" = "<=",
  ">" = ">",
  ">=" = ">="
)

god_arithmetic <- c("+" = "+", "-" = "-", "*" = "*", "/" = "/")

god_logic <- c("&" = "and", "&&" = "and", "|" = "or", "||" = "or")

# R's own functions and signs that are read as a word of the grammar's, since each means the same.
god_read_as_ours <- c(names(god_comparisons), names(god_arithmetic), names(god_logic), "(", "!", "^", "%%", "%/%", "%in%", "c",
                      "abs", "sqrt", "tolower", "toupper", "is.na", "startsWith", "endsWith")

# An R expression, as the grammar would write it.
god_expr <- function(e) {
  if (is.symbol(e)) {
    return(god_column(as.character(e)))
  }

  # **A day R holds is written as the grammar writes one** (2026-12-05).
  # `bquote(date > .(d))` hands the `Date` itself, which was refused as
  # `structure(20468, class = "Date")`. A date with a time of day is one too, in
  # `to_datetime` (2026-12-22).
  # **A missing day or time is `missing`** (2026-12-06), as R's `NA` is: an
  # `NA` time was refused as a date with a time of day, `NA`.
  if (inherits(e, c("Date", "POSIXct", "POSIXlt")) && length(e) == 1L && is.na(e)) {
    return("missing")
  }
  if (inherits(e, "Date")) {
    return(god_date(e))
  }
  if (inherits(e, c("POSIXct", "POSIXlt"))) {
    return(god_datetime(e))
  }

  if (is.character(e)) {
    # **`NA_character_` is the absent value, not the text "NA"** (2026-12-06).
    # It is how dplyr is told a text column's hole (`if_else(..., NA_character_)`),
    # and `sprintf` writes it as the two letters, so a `when` filled rows with
    # "NA", a set kept the row reading "NA" and dropped the hole, and nothing
    # said so. Every other typed `NA` was `missing` already.
    if (length(e) == 1L && is.na(e)) {
      return("missing")
    }
    return(god_text(e))
  }

  if (is.numeric(e)) {
    return(god_number(e))
  }

  if (is.logical(e) && length(e) == 1L) {
    # `NA` is logical in R, which is why the absent value is tested before the
    # truth values rather than after.
    if (is.na(e)) {
      return("missing")
    }
    return(if (e) "yes" else "no")
  }

  if (is.call(e)) {
    return(god_call_expr(e))
  }

  god_refuse_node(e)
}

# `rowSums(across(starts_with("q")))`, `rowMeans(pick(a, b))` and
# `sum(c_across(...))`: dplyr's ways to read across a row, told in god's words
# with the reader's own columns where they can be read.
god_no_row_words <- function(op, args) {
  words <- c(rowSums = "total", rowMeans = "average", sum = "total", mean = "average", max = "largest", min = "smallest")
  if (!op %in% names(words) || !length(args) || !is.call(args[[1L]])) return(invisible(NULL))
  chooser <- god_called(args[[1L]])
  if (!chooser %in% c("across", "c_across", "pick", "cbind")) return(invisible(NULL))
  chosen <- as.list(args[[1L]])[-1L]
  if (length(chosen) == 1L && is.call(chosen[[1L]]) && identical(chosen[[1L]][[1L]], as.name("c"))) chosen <- as.list(chosen[[1L]])[-1L]
  asked <- god_columns_asked(as.call(c(as.name("c"), unname(chosen))))
  # **No line where the columns cannot be read** (2026-12-27): `rowMeans(across(jan:mar))` was told
  # `average(where(kind == "number"))`, which counts an `age` beside the months.
  god_stop(sprintf("`%s(%s(...))` is dplyr's way to read across a row. god's word is `%s`, with `where` choosing the columns%s",
                   op, chooser, words[[op]],
                   if (is.null(asked)) " by their names or by what they hold" else sprintf(": %s(where(%s))", words[[op]], god_shown(asked))),
           call. = FALSE)
}

# The columns that a helper names one by one, in their order, or NULL where it asks a question:
# `q1:q3`, `last_col()`, `num_range("q", 1:3)`, and a column by its place, `2`.
god_columns_run <- function(e) {
  e <- god_unprefixed(god_ungroup(e))
  now <- god_columns_known()
  place <- function(x) {
    x <- god_unprefixed(god_ungroup(x))
    at <- if (is.symbol(x) || (is.character(x) && length(x) == 1L)) match(as.character(x), now)
          else if (is.numeric(x) && length(x) == 1L) as.integer(x)
          else if (is.call(x) && identical(god_called(x), "last_col")) {
            back <- if (length(x) > 1L) x[[2L]] else 0
            if (is.numeric(back)) length(now) - as.integer(back) else NA_integer_
          } else NA_integer_
    if (is.na(at) || at < 1L || at > length(now)) NA_integer_ else at
  }
  if (!length(now)) return(NULL)
  if (is.numeric(e) || (is.call(e) && identical(god_called(e), "last_col"))) {
    at <- place(e)
    return(if (!is.na(at)) now[[at]])
  }
  if (!is.call(e)) return(NULL)
  if (identical(god_called(e), ":") && length(e) == 3L) {
    ends <- c(place(e[[2L]]), place(e[[3L]]))
    return(if (!anyNA(ends)) now[ends[[1L]]:ends[[2L]]])
  }
  if (identical(god_called(e), "num_range") && length(e) == 3L && is.character(e[[2L]])) {
    numbers <- tryCatch(eval(e[[3L]], baseenv()), error = function(error) NULL)
    found <- intersect(paste0(e[[2L]], numbers), now)
    return(if (is.numeric(numbers) && length(found)) found)
  }
  NULL
}

# The columns of the step being written, for a helper that names some by their place.
god_columns_known <- function() if (is.null(.god$now)) character() else god_columns_now(.god$now)

# The question that a pattern of `matches()` asks where it holds no more than letters, with `^` in
# front or `$` behind. NULL for any other.
god_pattern_question <- function(pattern) {
  if (!is.character(pattern) || length(pattern) != 1L || is.na(pattern)) return(NULL)
  text <- sub("[$]$", "", sub("^\\^", "", pattern))
  if (!nzchar(text) || any(strsplit(text, "")[[1L]] %in% god_pattern_marks)) return(NULL)
  from <- startsWith(pattern, "^")
  to <- endsWith(pattern, "$")
  if (from && to) call("==", quote(name), text)
  else call(if (from) "starts_with" else if (to) "ends_with" else "contains", quote(name), text)
}

# The question that chooses the columns which another package's helper chooses, as R writes
# it, and NULL where the grammar has none: `starts_with("q")` asks `starts_with(name, "q")`,
# and `c(a, b)` asks whether the name is one of the two.
god_columns_asked <- function(e) {
  e <- god_unprefixed(god_ungroup(e))
  one_of <- function(names) if (length(names) == 1L) call("==", quote(name), names[[1L]]) else as.call(c(quote(is_in), quote(name), as.list(names)))
  if (is.symbol(e) || (is.character(e) && length(e) == 1L)) return(one_of(as.character(e)))
  # `pick(!!sym(wanted))` and `pick(!!!syms(wanted))` ask for the columns whose names `wanted` holds.
  if (is.symbol(named <- god_column_named_by(e))) return(call("is_in", quote(name), named))
  if (!is.null(several <- god_columns_named_by(e))) return(call("is_in", quote(name), several))
  if (!is.null(run <- god_columns_run(e))) return(one_of(run))
  if (!is.call(e) || !is.symbol(e[[1L]])) return(NULL)
  op <- as.character(e[[1L]])
  args <- unname(as.list(e)[-1L])
  if (identical(op, "matches") && length(args) == 1L) return(god_pattern_question(args[[1L]]))
  # A question of god's own, with no `where` around it.
  if ((op %in% names(god_text_tests) && length(args) == 2L || op %in% c("is_in", "%in%") && length(args) > 1L) && identical(args[[1L]], quote(name))) return(e)
  if (op %in% c("==", "!=") && length(args) == 2L && (identical(args[[1L]], quote(name)) || identical(args[[1L]], quote(kind)))) return(e)
  if (op %in% c("&", "|") && length(args) == 2L) {
    asked <- lapply(args, god_columns_asked)
    return(if (!any(vapply(asked, is.null, NA))) as.call(c(as.name(op), asked)))
  }
  if (op %in% c("starts_with", "ends_with", "contains") && length(args) == 1L) return(call(op, quote(name), args[[1L]]))
  if (op %in% c("all_of", "any_of") && length(args) == 1L) return(call("is_in", quote(name), args[[1L]]))
  if (identical(op, "everything")) return(quote(name != ""))
  if (op %in% c("-", "!") && length(args) == 1L) {
    asked <- god_columns_asked(args[[1L]])
    return(if (!is.null(asked)) call("!", asked))
  }
  if (identical(op, "where") && length(args) == 1L) return(god_kind_asked(args[[1L]]))
  if (!identical(op, "c") || !length(args)) return(NULL)
  if (length(args) == 1L) return(god_columns_asked(args[[1L]]))
  if (all(vapply(args, function(x) is.symbol(x) || is.character(x), logical(1)))) {
    return(as.call(c(quote(is_in), quote(name), lapply(args, as.character))))
  }
  # `c(starts_with("q"), -q3)` takes some away again.
  taken <- vapply(args, function(x) is.call(x) && god_called(x) %in% c("-", "!") && length(x) == 2L, NA)
  asked <- lapply(args, god_columns_asked)
  if (any(vapply(asked, is.null, logical(1)))) return(NULL)
  either <- if (any(!taken)) Reduce(function(a, b) call("|", a, b), asked[!taken])
  Reduce(function(a, b) call("&", a, b), c(if (!is.null(either)) list(if (sum(!taken) > 1L && any(taken)) call("(", either) else either), asked[taken]))
}

# The question for `where(is.numeric)`, and for the same in a function or a formula: `where(!is.numeric)`, `where(~ !is.numeric(.x))` and
# `where(\(x) is.character(x) | is.factor(x))` (2026-12-27). `where(!is.numeric)` was read as the columns that are not called `is.numeric`,
# which is every one. NULL where it asks something else.
god_kind_asked <- function(rule) {
  kinds <- c(is.numeric = "number", is.double = "number", is.integer = "number", is.character = "text", is.factor = "text",
             is.logical = "truth", is.Date = "date")
  plain <- function(e) {
    e <- god_unprefixed(god_ungroup(e))
    if (is.call(e) && identical(god_called(e), "{") && length(e) == 2L) plain(e[[2L]]) else e
  }
  rule <- plain(rule)
  called <- if (is.call(rule)) god_called(rule) else ""
  of <- if (identical(called, "~") && length(rule) == 2L) c(".x", ".") else if (identical(called, "function")) names(rule[[2L]])[1L]
  asks <- function(e) {
    e <- plain(e)
    op <- if (is.call(e)) god_called(e) else ""
    if (op %in% c("!", "Negate") && length(e) == 2L) {
      asked <- asks(e[[2L]])
      if (is.null(asked)) return(NULL)
      turned <- c("==" = "!=", "!=" = "==")[god_called(asked)]
      if (is.na(turned)) return(call("!", call("(", asked)))
      asked[[1L]] <- as.name(turned)
      return(asked)
    }
    if (op %in% c("|", "||", "&", "&&") && length(e) == 3L) {
      asked <- lapply(as.list(e)[-1L], asks)
      if (any(vapply(asked, is.null, NA))) return(NULL)
      return(if (identical(asked[[1L]], asked[[2L]])) asked[[1L]] else as.call(c(as.name(substr(op, 1L, 1L)), asked)))
    }
    if (!is.null(of)) {
      if (!is.call(e) || length(e) != 2L || !is.symbol(e[[2L]]) || !as.character(e[[2L]]) %in% of) return(NULL)
      e <- god_unprefixed(e[[1L]])
    }
    kind <- if (is.symbol(e)) kinds[as.character(e)] else NA
    if (!is.na(kind)) call("==", quote(kind), unname(kind))
  }
  asks(if (is.null(of)) rule else rule[[if (identical(called, "~")) 2L else 3L]])
}

# **A list of columns as another package writes one, for the engine** (2026-12-27).
#
# `pick(-day, -cost)`, `pick(id, starts_with("q"))` and `lengthen(q1:q3, q5)` are refused with a line
# that has every part in it. Each part was refused where it stood, with a line for it alone, so
# `pick(all_but(day))` was told, which keeps the `cost` that was to go.
#
# What the engine reads for each part: `-[day]`, `([q1, q2])` for a `c()`, `run ([q1, q2, q3])` for
# `q1:q3`, a question with no `where` around it, `everything`. NULL where all of them are god's own, or
# one cannot be read. `by_name` for a verb that takes no `where` and no `all_but`.
god_listed <- function(chosen, asked, by_name = FALSE) {
  theirs <- FALSE
  unread <- FALSE
  bracketed <- function(names) sprintf("[%s]", paste(vapply(names, god_piece, ""), collapse = ", "))
  question <- function(q) god_pick_condition(god_settle(call("where", q), asked)[[2L]])
  part <- function(e) {
    e <- god_unprefixed(god_ungroup(e))
    if (is.symbol(e) || (is.character(e) && length(e) == 1L)) return(bracketed(as.character(e)))
    run <- god_columns_run(e)
    if (!is.null(run)) {
      theirs <<- TRUE
      return(sprintf("run (%s)", bracketed(run)))
    }
    op <- if (is.call(e)) god_called(e) else ""
    args <- if (is.call(e)) as.list(e)[-1L] else list()
    given <- !is.null(names(args)) && any(nzchar(names(args)))
    several <- function() {
      said <- lapply(args, part)
      if (given || !length(said) || any(vapply(said, is.null, NA))) NULL else paste(unlist(said), collapse = ", ")
    }
    away <- function(x) {
      inner <- god_unprefixed(god_ungroup(x))
      said <- part(inner)
      if (is.null(said)) return(NULL)
      if (grepl("^([[(-]|run |everything)", said)) paste0("-", said) else sprintf("-(%s)", said)
    }
    if (identical(op, "all_but")) {
      plain <- all(vapply(args, function(x) is.symbol(x) || is.character(x), NA))
      if (plain && !by_name) return(if (length(args)) sprintf("all_but %s", bracketed(vapply(args, as.character, ""))))
      theirs <<- TRUE
      if (plain) return(sprintf("-%s", bracketed(vapply(args, as.character, ""))))
      columns <- all(vapply(args, function(x) is.null(god_columns_asked(x)) || god_names_columns(x), NA))
      said <- if (columns) several() else NULL
      if (!is.null(said)) return(sprintf("all_but (%s)", said))
      # `all_but(starts_with("q"))` takes away the ones that a question chooses.
      said <- lapply(args, away)
      return(if (length(said) && !given && !any(vapply(said, is.null, NA))) paste(unlist(said), collapse = ", "))
    }
    if (is.symbol(god_column_named_by(e)) || !is.null(god_columns_named_by(e))) {
      theirs <<- TRUE
      return(question(god_columns_asked(e)))
    }
    if (op %in% c("-", "!") && length(args) == 1L) {
      theirs <<- TRUE
      return(away(args[[1L]]))
    }
    if (identical(op, "c")) {
      theirs <<- TRUE
      said <- several()
      return(if (!is.null(said)) sprintf("(%s)", said))
    }
    if (identical(op, "everything")) {
      theirs <<- TRUE
      return("everything")
    }
    asks <- if (identical(op, "where") && length(args) == 1L && is.call(args[[1L]]) && !identical(god_called(args[[1L]]), "~")) args[[1L]]
    if (!is.null(asks)) {
      if (by_name) theirs <<- TRUE
      return(sprintf("%s%s", if (by_name) "" else "where ", question(asks)))
    }
    asks <- if (op %in% c("starts_with", "ends_with", "contains", "matches", "all_of", "any_of", "where", "&", "|", "==", "!=", "is_in", "%in%")) god_columns_asked(e)
    if (is.null(asks)) return(NULL)
    theirs <<- TRUE
    question(asks)
  }
  said <- lapply(seq_along(chosen), function(i) if (is.null(chosen[[i]])) NULL else part(chosen[[i]]))
  if (theirs && !any(vapply(said, is.null, NA))) paste(unlist(said), collapse = ", ")
}

# Whether a part of a list names its columns, and asks nothing of them: `q1`, `c(q1, q2)`, `-q1`, `q1:q3`.
god_names_columns <- function(e) {
  e <- god_unprefixed(god_ungroup(e))
  if (is.symbol(e) || is.character(e) || !is.null(god_columns_run(e))) return(TRUE)
  is.call(e) && god_called(e) %in% c("c", "-", "!", "all_but") && length(e) > 1L && all(vapply(as.list(e)[-1L], god_names_columns, NA))
}

# The step with such a list in it, which the engine refuses, or NULL where the list is god's own.
# `after` is what stands behind it.
god_listed_step <- function(chosen, asked, after = "", by_name = FALSE) {
  listed <- god_listed(chosen, asked, by_name)
  if (is.null(listed)) return(NULL)
  step <- god_step(asked$pipeline, sprintf("%s %s%s", asked$verb, listed, after))
  if (length(god_words_asked(chosen, asked$here))) return(god_in_their_words(step, chosen, asked$here))
  god_check(step)
  step
}

# The step, checked here where `all_of(wanted)` stands in it. The engine has the names that `wanted` holds, and the reader's own word
# for them goes back into its line.
#
# **The step is made in here**, because `step` is not worked out before it is asked for, so what is said while it is made has the word
# too: `rowSums(pick(all_of(wanted)))` is told `total(where(is_in(name, wanted)))`.
god_in_their_words <- function(step, written, here) {
  own <- god_words_asked(written, here)
  if (length(own)) tryCatch(god_check(step), god_error = function(refusal) {
    said <- conditionMessage(refusal)
    for (names in names(own)) for (shown in c(names, sub("^is_in[(]name, (.*)[)]$", "is_in(name, c(\\1))", names))) {
      said <- gsub(shown, sprintf("is_in(name, %s)", own[[names]]), said, fixed = TRUE)
    }
    god_stop(said, call. = FALSE)
  })
  step
}

# The word for the names of columns in `all_of(wanted)`, `any_of(wanted)`, `across(all_of(wanted))` and
# `.data[[wanted]]`, with the names it holds. NULL for anything else.
god_word_for_names <- function(e, here) {
  e <- god_unprefixed(god_ungroup(e))
  if (!is.call(e) || is.null(here)) return(NULL)
  op <- god_called(e)
  if (op %in% c("across", "pick") && length(e) == 2L) return(god_word_for_names(e[[2L]], here))
  one <- god_column_named_by(e)
  word <- if (op %in% c("all_of", "any_of") && length(e) == 2L) e[[2L]] else if (is.symbol(one)) one else god_columns_named_by(e)
  held <- if (length(all.vars(word))) tryCatch(eval(word, here), error = function(error) NULL)
  if (is.character(held) && length(held)) list(word = word, names = held)
}

# The same words anywhere in a list of columns, by the question that the engine is asked in their place.
god_words_asked <- function(e, here) {
  if (!is.list(e) && !is.call(e)) return(NULL)
  held <- if (is.call(e)) god_word_for_names(e, here)
  if (is.null(held)) return(unlist(lapply(if (is.call(e)) as.list(e)[-1L] else unname(e), god_words_asked, here = here)))
  stats::setNames(god_shown(held$word), sprintf("is_in(name, %s)", paste(vapply(held$names, god_shown, ""), collapse = ", ")))
}

# Names that a value of the session holds, given to the text form, where each key of a `sort` has brackets of its own.
god_names_in_text <- function(word, where) {
  if (identical(where, "by")) return(sprintf("run(sprintf(\"sales then summarize [n] as row_count() by [%%s]\", toString(%s)))", word))
  sprintf("run(paste(\"sales then sort\", toString(sprintf(\"[%%s]\", %s))))", word)
}

# What is said where the columns that another package's helper chooses cannot be read, with a sentence that is plainly
# an example. It was the reader's own step, asking for columns that start with `q`.
god_columns_unread <- function(word, example, args) {
  god_stop(sprintf("`%s` is dplyr's, and god's word for it is `where`, which asks about a column's name or what it holds: `%s`. It cannot tell which columns %s chooses",
                   word, example, if (length(args)) god_handed(args[[1L]]) else "yours"), call. = FALSE)
}

# What another package asks or makes of each column, with `value` for the column in hand:
# `~ .x > 4`, `function(x) x > 4` or `is.na`. `more` is what it hands each function besides, and
# `columns` what stands in hand where that is not the word `value`.
god_of_each <- function(asked, more = list(), columns = list(quote(value))) {
  asked <- god_ungroup(asked)
  if (is.null(asked)) return(columns[[1L]])
  if (is.symbol(asked)) return(as.call(c(list(asked), columns, more)))
  swapped <- function(e, names) {
    if (is.symbol(e)) {
      at <- match(as.character(e), names)
      return(if (is.na(at)) e else columns[[at]])
    }
    if (is.call(e)) for (i in seq_along(e)[-1L]) if (!identical(e[[i]], quote(expr = ))) e[[i]] <- swapped(e[[i]], names)
    e
  }
  if (is.call(asked) && identical(asked[[1L]], as.name("~")) && length(asked) == 2L) {
    if (length(columns) == 1L) asked[[2L]] <- god_swap_dot(asked[[2L]])
    return(swapped(asked[[2L]], c(".x", ".y")[seq_along(columns)]))
  }
  if (is.call(asked) && identical(asked[[1L]], as.name("function"))) {
    body <- asked[[3L]]
    if (is.call(body) && identical(body[[1L]], as.name("{")) && length(body) == 2L) body <- body[[2L]]
    return(swapped(body, utils::head(names(asked[[2L]]), length(columns))))
  }
  asked
}

# purrr's `.` in a formula, as the `.x` it is.
god_swap_dot <- function(e) {
  if (is.symbol(e)) return(if (identical(as.character(e), ".")) quote(.x) else e)
  if (is.call(e)) for (i in seq_along(e)[-1L]) if (!identical(e[[i]], quote(expr = ))) e[[i]] <- god_swap_dot(e[[i]])
  e
}

# **`sapply(price, function(x) x * 2)` and purrr's `map_dbl(price, ~ .x * 2)`** (2026-12-27) go on
# with what the function makes of the column behind the column, `sapply([price], [price] * 2)`, and
# the engine tells `price * 2`. The function was "a list of 1", or its `~` meant nothing.
god_applied <- function(op, e) {
  shape <- if (op %in% c("sapply", "lapply")) function(X, FUN, ...) NULL
           else if (identical(op, "vapply")) function(X, FUN, FUN.VALUE, ...) NULL
           else if (identical(op, "mapply")) function(FUN, ...) NULL
           else if (grepl("^map2(_(dbl|int|chr|lgl|vec))?$", op)) function(.x, .y, .f, ...) NULL
           else if (grepl("^map(_(dbl|int|chr|lgl|vec))?$", op)) function(.x, .f, ...) NULL
           else return(NULL)
  given <- tryCatch(as.list(match.call(shape, e))[-1L], error = function(err) NULL)
  asked <- given[[intersect(names(given), c("FUN", ".f"))[1L]]]
  if (is.null(asked)) return(NULL)
  rest <- given[!names(given) %in% c("X", "FUN", "FUN.VALUE", ".x", ".y", ".f")]
  columns <- unname(if (identical(op, "mapply")) rest[!nzchar(names(rest))] else given[names(given) %in% c("X", ".x", ".y")])
  if (!length(columns)) return(NULL)
  made <- god_of_each(asked, if (!identical(op, "mapply")) rest[!names(rest) %in% c("USE.NAMES", "SIMPLIFY")], columns)
  sprintf("%s(%s)", op, paste(vapply(c(columns, list(made)), god_argument, ""), collapse = ", "))
}

# **`glue("{meter}-{tariff}")` and stringr's `str_glue`** (2026-12-27) go on with their pieces apart, `glue([meter], "-", [tariff])`, and the
# engine tells `join_text`. R was to answer it first, and R has no `meter`. NULL where a piece is no code, or the call says more.
god_glued <- function(op, args) {
  if (!op %in% c("glue", "str_glue") || !length(args) || any(nzchar(names(args))) || !all(vapply(args, is.character, NA))) return(NULL)
  text <- paste(unlist(args), collapse = "")
  parts <- regmatches(text, gregexpr("\\{[^{}]+\\}", text), invert = NA)[[1L]]
  pieces <- lapply(parts[nzchar(parts)], function(part) {
    if (!grepl("^\\{[^{}]+\\}$", part)) return(part)
    tryCatch(str2lang(substring(part, 2L, nchar(part) - 1L)), error = function(error) NULL)
  })
  if (any(vapply(pieces, is.null, NA)) || !any(vapply(pieces, is.language, NA))) return(NULL)
  sprintf("%s(%s)", op, paste(vapply(pieces, god_argument, ""), collapse = ", "))
}

# slider's `slide_dbl(price, mean, .before = 2)` and `~ mean(.x)`: the function goes on by its name, as a text.
god_function_named <- function(args) {
  lapply(args, function(arg) {
    of <- if (is.call(arg) && identical(arg[[1L]], as.name("~")) && length(arg) == 2L) arg[[2L]]
          else if (is.call(arg) && identical(arg[[1L]], as.name("function"))) arg[[3L]]
    if (is.call(of) && identical(of[[1L]], as.name("{")) && length(of) == 2L) of <- of[[2L]]
    name <- if (is.symbol(arg)) as.character(arg) else if (is.call(of) && length(of) >= 2L && is.symbol(of[[2L]])) god_called(of) else ""
    if (name %in% c("mean", "sum", "min", "max", "median", "sd")) name else arg
  })
}

# **`pick(where(starts_with(name, "q"), value * 2))`** (2026-12-27): a `where` only chooses the
# columns there, and the verb that makes something of each is another one.
god_only_chooses <- function(rule, verb) {
  asked <- tryCatch({ god_pick_condition(rule[[2L]]); god_shown(rule[[2L]]) }, error = function(e) "starts_with(name, \"q\")")
  god_stop(sprintf("in `%s` a `where` only chooses the columns, so it takes the question alone: %s(where(%s)). To make something of each of them, the verb is `add`",
                   verb, verb, asked), call. = FALSE)
}

# The `where(question)` or `where(question, value)` a word reading across a row
# is handed, in the text form.
god_read_across <- function(rule, op) {
  parts <- god_match_arguments("where", as.list(rule)[-1L])
  if (!length(parts) %in% 1:2) {
    god_stop(sprintf("`%s(where(...))` takes a question about the columns, and what to read from each where that is not the column itself: %s(where(starts_with(name, \"q\"), value * 2))", op, op), call. = FALSE)
  }
  read <- if (length(parts) == 2L) paste(" as", god_expr(god_mark_value(parts[[2L]]))) else ""
  sprintf("where %s%s", god_pick_condition(parts[[1L]]), read)
}

# `value`, inside an `add(where(...))`, is the column being worked on.
#
# **It is marked before translation rather than special-cased inside it**, for
# the same reason `where()` has its own reader: a bare symbol is a column
# everywhere else in R, and a table with a column called `value` has to stay
# reachable. So the symbol is rewritten to a call this file recognizes, and
# `god_expr` goes on treating every other bare symbol as a column.
god_mark_value <- function(e) god_mark(e, "value", quote(.god_value()))

# `name`, in a `rename`'s rule, is the name of the column being renamed, and is
# marked the same way.
god_mark_name <- function(e) god_mark(e, "name", quote(.god_name()))

god_mark <- function(e, word, mark) {
  if (is.symbol(e) && identical(as.character(e), word)) return(mark)
  # A `where` inside the value has a `value` of its own, `total(where(...))`'s.
  if (is.call(e) && !identical(e[[1L]], as.name("where"))) {
    for (i in seq_along(e)[-1L]) {
      e[[i]] <- god_mark(e[[i]], word, mark)
    }
  }
  e
}

# A condition inside `pick(where(...))`, which asks about a column's *name*.
#
# **It has its own reader rather than going through `god_expr`**, because there
# the bare symbol `name` is a column called `name`, and here it is the word for
# whichever column is being considered. One symbol cannot mean both in one
# function, and a flag threaded through every expression to say which would be
# the context rule this spelling exists to avoid.
#
# The shapes it takes are the ones the grammar allows about a name, and the list
# is short on purpose: the three text tests, `==` and `!=`, and `&`, `|`, `!` to
# join them.
god_pick_condition <- function(e) {
  shape <- "`where` asks about a column's name or what it holds: pick(where(starts_with(name, \"q\"))), or pick(where(kind == \"number\"))"

  if (!is.call(e)) {
    god_stop(shape, call. = FALSE)
  }
  op <- as.character(e[[1L]])
  args <- as.list(e)[-1L]

  if (identical(op, "(")) {
    return(god_pick_condition(args[[1L]]))
  }
  # What `god_chosen_another_way` left.
  if (identical(op, ".god_chosen")) return(args[[1L]])
  if (op %in% names(god_logic) && length(args) == 2L) {
    return(sprintf(
      "(%s %s %s)",
      god_pick_condition(args[[1L]]),
      god_logic[[op]],
      god_pick_condition(args[[2L]])
    ))
  }
  # The subject of every test below is written out: `name` for what a column is
  # called, `kind` for what it holds.
  is_name <- function(x) is.symbol(x) && identical(as.character(x), "name")
  is_kind <- function(x) is.symbol(x) && identical(as.character(x), "kind")

  # `lower(name)` folds the case of the name being tested, which is how a name
  # test asks for either case, and R's own `tolower(name)` is read as it. The
  # subject stays written either way.
  folded <- function(x, word) {
    if (!is.call(x) || length(as.list(x)) != 2L) return(NULL)
    fold <- as.character(x[[1L]])
    if (!fold %in% c("lower", "upper", "tolower", "toupper")) return(NULL)
    inner <- x[[2L]]
    ok <- if (identical(word, "name")) is_name(inner) else is_kind(inner)
    if (!ok) return(NULL)
    sprintf("%s(%s)", sub("^to", "", fold), word)
  }
  subject <- function(x) {
    if (is_name(x)) return("name")
    if (is_kind(x)) return("kind")
    for (w in c("name", "kind")) {
      got <- folded(x, w)
      if (!is.null(got)) return(got)
    }
    NULL
  }

  if (identical(op, "!") && length(args) == 1L) {
    # `!is_in(name, wanted)` is `name is not in`, as it is of a value.
    inner <- god_as_membership(god_ungroup(args[[1L]]))
    if (is.call(inner) && identical(inner[[1L]], as.name("%in%")) && length(inner) == 3L && !is.null(subject(inner[[2L]]))) {
      return(god_membership(inner[[2L]], inner[[3L]], negated = TRUE, subject = subject(inner[[2L]])))
    }
    return(sprintf("(not %s)", god_pick_condition(args[[1L]])))
  }

  if (op %in% names(god_text_tests) && length(args) == 2L) {
    asked <- god_text_asked(op, args)
    if (!is.null(subject(asked[[1L]]))) {
      return(sprintf("(%s %s %s)", subject(asked[[1L]]), god_text_tests[[op]], god_expr(asked[[2L]])))
    }
  }
  if (identical(op, "grepl") && length(args) >= 2L && !is.null(subject(args[[2L]]))) {
    return(god_grepl(e, subject(args[[2L]])))
  }
  if (op %in% c("==", "!=") && length(args) == 2L && !is.null(subject(args[[1L]]))) {
    return(sprintf(
      "(%s %s %s)", subject(args[[1L]]), god_comparisons[[op]], god_expr(args[[2L]])
    ))
  }

  if (op %in% c("is_in", "%in%")) {
    asked <- as.list(god_as_membership(e))[-1L]
    if (length(asked) == 2L && !is.null(subject(asked[[1L]]))) {
      return(god_membership(asked[[1L]], asked[[2L]], negated = FALSE, subject = subject(asked[[1L]])))
    }
  }

  god_stop(shape, call. = FALSE)
}

# **The five questions, with the column first, in R and in Python alike**
# (2026-12-22): `contains(product, "dge")` here and `contains(col.product,
# "dge")` there, as `between` already was. A question had R's own spelling in R
# and a method in Python until then, so `contains` was `grepl("dge", product,
# fixed = TRUE)` in one and `col.product.contains("dge")` in the other. R's own
# `startsWith`, `endsWith`, `grepl`, `%in%` and `is.na` are read as before.
god_text_tests <- c(
  starts_with = "starts with", ends_with = "ends with", contains = "contains",
  startsWith = "starts with", endsWith = "ends with"
)

# The column and the text of one of these, in that order. Base R calls its two
# arguments `x` and `prefix` or `suffix`, and either may be written first.
god_text_asked <- function(op, args) {
  if (!op %in% c("startsWith", "endsWith")) return(god_match_arguments(op, args))
  named <- names(args)
  if (!is.null(named) && (named[[2L]] == "x" || named[[1L]] %in% c("prefix", "suffix"))) args <- rev(args)
  unname(args)
}

# `is_in(region, "West", "East")` as the `%in%` it is, so the two are one reading
# from here on. A list is taken whole, `is_in(region, wanted)`, and any other
# call is handed back as it came.
god_as_membership <- function(e) {
  if (!is.call(e) || !identical(e[[1L]], as.name("is_in"))) return(e)
  args <- as.list(e)[-1L]
  god_no_empty_place(args, "is_in")
  given <- names(args)
  if (!is.null(given)) {
    odd <- setdiff(given[nzchar(given)], "column")
    if (length(odd)) {
      god_stop(sprintf("`is_in` takes no argument called `%s`. It takes the column, and then the values to look for: is_in(region, \"West\", \"East\")",
                       odd[[1L]]), call. = FALSE)
    }
    args <- c(args[given == "column"], args[given != "column"])
  }
  if (length(args) < 2L) {
    god_stop("`is_in` takes the column, and then the values to look for: is_in(region, \"West\", \"East\")", call. = FALSE)
  }
  values <- unname(args[-1L])
  if (length(values) > 1L) {
    # `is_in(region, "West", c("East", "North"))` holds three values.
    values <- unlist(lapply(values, function(v) {
      v <- god_ungroup(v)
      if (is.call(v) && identical(v[[1L]], as.name("c"))) as.list(v)[-1L] else list(v)
    }), recursive = FALSE)
    return(as.call(list(as.name("%in%"), args[[1L]], as.call(c(as.name("c"), values)))))
  }
  # One value written out, or read from the session, is a set of one or more.
  only <- god_ungroup(values[[1L]])
  held <- if (is.symbol(only) || god_is_frame(only) || (is.call(only) && god_is_set(only))) only
          else as.call(list(as.name("c"), only))
  as.call(list(as.name("%in%"), args[[1L]], held))
}

# A call that stands for several values: `c("West", "East")`, or a piece of
# something, `stocked$region`, which `god_membership` has the words for.
god_is_set <- function(e) {
  is.symbol(e[[1L]]) && as.character(e[[1L]]) %in% c("c", "$", "[[", "[", ":")
}

# The characters a regular expression reads as something other than themselves.
god_pattern_marks <- strsplit(".^$*+?()[]{}|\\", "")[[1L]]

# `grepl(pattern, x)`, read as `contains` where that means the same.
#
# **`grepl` reads its pattern as a regular expression unless `fixed = TRUE`**,
# and `contains` reads text as itself. This file read every `grepl` as
# `contains` until 2026-12-05, so `grepl("^W", product)` looked for the two
# characters `^W` and kept no rows, without a word, and `ignore.case = TRUE`
# was dropped. The two agree where the pattern is written text holding no
# character a regular expression reads specially, or `fixed = TRUE` says it is
# text, and case is not ignored. Any other `grepl` goes on to the engine under
# its own name, in R's argument order, and the engine refuses it naming the
# test the pattern means: `^W` is `starts "W"`.
god_grepl <- function(e, subject = NULL) {
  called <- tryCatch(match.call(base::grepl, e), error = function(err) NULL)
  if (is.null(called)) god_stop("`grepl` takes a pattern and then the text to look in: grepl(\"dg\", product, fixed = TRUE)", call. = FALSE)
  pattern <- called$pattern
  x <- if (is.null(subject)) god_expr(called$x) else subject
  flag <- function(v) isTRUE(v) || identical(v, quote(T))
  # `fixed = TRUE` says the pattern is text, whatever computes it.
  written <- is.character(pattern) && length(pattern) == 1L && !is.na(pattern)
  plain <- !flag(called$ignore.case) &&
    (flag(called$fixed) || (written && !any(strsplit(pattern, "")[[1L]] %in% god_pattern_marks)))
  if (plain) {
    asked <- sprintf("(%s contains %s)", x, god_expr(pattern))
    # In a step of dplyr's it says no where there is no text. stringr's `str_detect` says nothing there, and is the same word here.
    return(if (isTRUE(.god$theirs)) sprintf("first_present(%s, no)", asked) else asked)
  }
  word <- function(v) if (flag(v)) "yes" else "no"
  asked <- sprintf("grepl(%s, %s, %s, %s, %s)", god_expr(pattern), x,
                   word(called$ignore.case), word(called$perl), word(called$fixed))
  if (isTRUE(.god$theirs)) sprintf("first_present(%s, no)", asked) else asked
}

# `dplyr::lag(price)`, read as `lag(price)`.
#
# **Another package's function goes on without its package** (2026-12-26), and the engine says
# god's word for it. Each was told only that a plain name can be called here. A name that god has
# too is another function: `stats::median` is missing where one of the values is.
god_without_package <- function(e) {
  bare <- god_unprefixed(e)
  if (!is.symbol(bare[[1L]])) {
    god_stop("god does not know how to read this expression: only a plain function name can be called here", call. = FALSE)
  }
  word <- as.character(bare[[1L]])
  if (word %in% god_words && !identical(e[[1L]][[2L]], as.name("god"))) {
    # `lubridate::month(day, label = TRUE)`: what the grammar's word does not take is told first.
    god_match_arguments(word, as.list(bare)[-1L])
    god_stop(sprintf("`%s` is another function than the `%s` of the grammar, which stands without a package: %s",
                     god_shown(e[[1L]]), word, god_mended(e, bare)), call. = FALSE)
  }
  bare
}

god_call_expr <- function(e) {
  if (!is.symbol(e[[1L]])) e <- god_without_package(e)
  op <- as.character(e[[1L]])
  if (god_from_a_package(op)) return(god_expr(god_other_operator(e, op)))
  args <- as.list(e)[-1L]
  # Inside R's own `sum(!grepl("e", note))` or `pet[!grepl("e", note)]` a `grepl` is R's as well, whatever step it stands in.
  if (op %in% c("sum", "mean", "any", "all", "[", "which") && !isTRUE(.god$theirs)) {
    .god$theirs <- TRUE
    on.exit(.god$theirs <- NULL)
  }

  # Parentheses the caller wrote carry no meaning the grammar does not already
  # get from the shape of the tree, and every operator below emits its own, so
  # the group is dropped rather than doubled.
  if (identical(op, "(")) {
    return(god_expr(args[[1L]]))
  }

  # Left by `god_mark_value`, and reachable no other way: `.god_value` is not a
  # name anybody can type, since a leading dot makes it invalid as a bare symbol
  # in the position this would have to appear in.
  if (identical(op, ".god_value")) {
    return("value")
  }
  if (identical(op, ".god_name")) {
    return("name")
  }
  if (identical(op, ".god_chosen")) return(args[[1L]])
  if (identical(op, ".god_function")) return(sprintf("function(%s)", god_argument(args[[1L]])))
  # Several columns where one value belongs, which the engine has the `where` for (2026-12-27).
  if (identical(op, "c") && length(args) > 1L && all(vapply(args, is.symbol, NA))) {
    return(sprintf("[%s]", paste(vapply(args, function(x) god_piece(as.character(x)), ""), collapse = ", ")))
  }
  if (identical(op, "all_but") && length(args) && all(vapply(args, is.symbol, NA))) {
    return(sprintf("(all_but [%s])", paste(vapply(args, function(x) god_piece(as.character(x)), ""), collapse = ", ")))
  }

  # **A quantifier anywhere but a `keep`'s whole condition is written out
  # anyway**, so the grammar can say where it stands. Read only there, R called
  # `keep(!where_any(…))` a function the grammar has no word for, while the
  # same sentence in Python reached the grammar's own refusal.
  if (op %in% c("where_any", "where_every")) {
    return(sprintf("(%s)", god_keep_condition(e)))
  }

  # **`==` beside a `c()` is told `is_in`** (2026-12-22). R itself recycles the
  # values down the rows, which is a wrong answer in dplyr and was "no function
  # called `c`" here.
  if (op %in% c("==", "!=") && length(args) == 2L) {
    set <- vapply(args, function(x) is.call(x) && identical(x[[1L]], as.name("c")), logical(1))
    if (sum(set) == 1L) {
      column <- paste(deparse(args[[which(!set)]]), collapse = " ")
      values <- paste(deparse(args[[which(set)]]), collapse = " ")
      god_stop(
        sprintf("`%s` compares with one value, and `%s` holds several. Whether a value is one of them is `is_in`: %s",
                op, values,
                sprintf(if (identical(op, "!=")) "!is_in(%s, %s)" else "is_in(%s, %s)", column,
                        paste(vapply(as.list(args[[which(set)]])[-1L], function(v) paste(deparse(v), collapse = " "), ""), collapse = ", "))),
        call. = FALSE
      )
    }
  }

  # **rlang's `.data$v`, `.env$v` and `{{ v }}`** (2026-12-22) reached the engine
  # as `$` and `{`, and were told those mean nothing in the grammar. A bare name
  # is both things here: the table's column, or else the value R holds.
  if (op %in% c("$", "[[") && length(args) == 2L && is.symbol(args[[1L]]) &&
      as.character(args[[1L]]) %in% c(".data", ".env")) {
    held <- if (is.character(args[[2L]])) args[[2L]] else paste(deparse(args[[2L]]), collapse = " ")
    if (identical(as.character(args[[1L]]), ".data")) {
      # `.data[[v]]` is the column whose name `v` holds, not one called `v`.
      if (identical(op, "[[") && !is.character(args[[2L]])) {
        god_stop(sprintf(paste0(
          "`.data[[%s]]` is dplyr's way to say the column whose name `%s` holds. god has no word for that, so put the name into ",
          "the pipeline as you build it: eval(bquote(sales |> keep(.(as.name(%s)) > 100)))"), held, held, held), call. = FALSE)
      }
      god_stop(sprintf("`.data` is dplyr's way to say that a name is a column. A bare name is always a column here, so write `%s`",
                       god_r_name(held)), call. = FALSE)
    }
    god_stop(god_from_session(sprintf("`.env$%s` is dplyr's way", held), held), call. = FALSE)
  }
  if (identical(op, "{") && length(args) == 1L && is.call(args[[1L]]) && identical(args[[1L]][[1L]], as.name("{"))) {
    held <- paste(deparse(args[[1L]][[2L]]), collapse = " ")
    god_stop(god_from_session(sprintf("`{{ %s }}` is dplyr's way", held), held), call. = FALSE)
  }

  # `sapply(strsplit(code, "-"), "[", 2)` is the second piece of each text.
  if (op %in% c("sapply", "vapply", "map_chr") && length(args) > 1L && is.call(args[[1L]]) &&
      god_called(args[[1L]]) %in% c("strsplit", "str_split") && length(args[[1L]]) >= 3L) {
    which <- lapply(args[-1L], function(arg) {
      if (is.call(arg) && identical(arg[[1L]], as.name("function"))) arg <- arg[[3L]]
      if (is.call(arg) && god_called(arg) %in% c("[", "[[") && length(arg) == 3L) arg[[3L]] else arg
    })
    which <- Filter(is.numeric, which)
    if (length(which) == 1L) {
      return(sprintf("strsplit(%s, %s, %s)", god_argument(args[[1L]][[2L]]), god_argument(args[[1L]][[3L]]), god_argument(which[[1L]])))
    }
  }

  if (!is.null(applied <- god_applied(op, e))) return(applied)
  if (!is.null(glued <- god_glued(op, args))) return(glued)
  if (grepl("^(slide|rollapply|frollapply)", op)) args <- god_function_named(args)

  # `scale(price)[, 1]` takes the values out of the matrix that R's `scale` makes of them, and `str_split_fixed(name, ", ", 2)[, 1]` one
  # piece of each text.
  if (identical(op, "[") && length(args) == 3L && identical(args[[2L]], quote(expr = )) && is.numeric(args[[3L]]) && is.call(args[[1L]])) {
    made <- args[[1L]]
    if (identical(god_called(made), "scale") && args[[3L]] == 1) return(god_expr(made))
    if (identical(god_called(made), "str_split_fixed") && length(made) == 4L) return(god_expr(as.call(c(as.list(made), args[[3L]]))))
  }

  # **Square brackets behind a column take some of its values** (2026-12-26), as in
  # `price[customer == "Ana"]` and `customer[which.max(price)]`. The engine has the words for each.
  # With a comma in them they take rows out of a table, which is no value at all.
  if (op %in% c("[", "[[") && length(args) == 2L && !identical(args[[2L]], quote(expr = ))) {
    # `strsplit(code, "-")[[1]][2]` is the second piece of a text.
    cut <- if (is.call(args[[1L]]) && identical(args[[1L]][[1L]], as.name("[[")) && is.numeric(args[[2L]])) args[[1L]][[2L]]
    # `str_split(tags, ";")[[1]]` alone is what a reader writes for the first piece (2026-12-27).
    if (is.null(cut) && identical(op, "[[") && is.numeric(args[[2L]])) cut <- args[[1L]]
    if (is.call(cut) && god_called(cut) %in% c("strsplit", "str_split") && length(cut) >= 3L) {
      return(sprintf("strsplit(%s, %s, %s)", god_argument(cut[[2L]]), god_argument(cut[[3L]]), god_argument(args[[2L]])))
    }
    return(sprintf("some_of(%s, %s)", god_argument(args[[1L]]), god_argument(args[[2L]])))
  }

  if (op %in% names(god_comparisons) && length(args) == 2L) {
    return(god_infix(god_comparisons[[op]], args[[1L]], args[[2L]]))
  }

  if (op %in% names(god_arithmetic)) {
    # `-x` and `x - y` are the same symbol in R and are told apart by how many
    # operands it was given.
    if (length(args) == 1L) {
      return(paste0(op, god_expr(args[[1L]])))
    }
    return(god_infix(god_arithmetic[[op]], args[[1L]], args[[2L]]))
  }

  if (op %in% names(god_logic) && length(args) == 2L) {
    return(god_infix(god_logic[[op]], args[[1L]], args[[2L]]))
  }

  if (identical(op, "!") && length(args) == 1L) {
    return(god_negate(args[[1L]]))
  }

  if (identical(op, "is_in")) {
    e <- god_as_membership(e)
    return(god_membership(e[[2L]], e[[3L]], negated = FALSE))
  }
  if (identical(op, "%in%") && length(args) == 2L) {
    return(god_membership(args[[1L]], args[[2L]], negated = FALSE))
  }

  if (op %in% c("is_missing", "is.na") && length(args) == 1L) {
    if (identical(op, "is_missing")) args <- god_match_arguments(op, args)
    return(sprintf("(%s is missing)", god_expr(args[[1L]])))
  }

  # The three text tests, under the grammar's names and base R's for two of
  # them. `grepl(pattern, x, fixed = TRUE)` is how base R asks the third, with
  # its arguments the other way round, so it has a reading of its own below.
  if (op %in% names(god_text_tests) && length(args) == 2L) {
    god_no_empty_place(args, op)
    asked <- god_text_asked(op, args)
    return(sprintf("(%s %s %s)", god_expr(asked[[1L]]), god_text_tests[[op]], god_expr(asked[[2L]])))
  }
  # R spells these `tolower` and `toupper`; the grammar spells them without the
  # `to`, since it reserves that prefix for converting between kinds of value.
  if (op %in% c("tolower", "toupper") && length(args) == 1L) {
    word <- if (identical(op, "tolower")) "lower" else "upper"
    return(sprintf("%s(%s)", word, god_argument(args[[1L]])))
  }

  # R's own spellings of three of the arithmetic shelf's words (2026-11-14):
  # `abs(x)`, `sqrt(x)` and `x^2`. R's `round` is not one of them: it takes a
  # half to the even neighbour, and `round_to` takes it away from zero.
  if (op %in% c("abs", "sqrt") && length(args) == 1L) {
    word <- if (identical(op, "abs")) "absolute" else "square_root"
    return(sprintf("%s(%s)", word, god_argument(args[[1L]])))
  }
  if (identical(op, "^") && length(args) == 2L) {
    return(sprintf("power(%s, %s)", god_argument(args[[1L]]), god_argument(args[[2L]])))
  }
  # R's `%%` and `%/%` (2026-12-04). R's remainder takes the sign of the
  # divisor and its whole division goes to the whole number below, which is
  # what `remainder` and `round_below` of a division are, so both are read as
  # those words, as `^` is read as `power`. They were written `%%(…)` for the
  # engine, which said `%` means nothing in the grammar.
  if (identical(op, "%%") && length(args) == 2L) {
    return(sprintf("remainder(%s, %s)", god_argument(args[[1L]]), god_argument(args[[2L]])))
  }
  if (identical(op, "%/%") && length(args) == 2L) {
    return(sprintf("round_below(%s / %s)", god_expr(args[[1L]]), god_expr(args[[2L]])))
  }

  if (identical(op, "grepl") && length(args) >= 2L) {
    return(god_grepl(e))
  }

  # `matching` is the one expression whose first argument is a table rather than
  # a value. The general rule below reads every argument as a value, which would
  # turn the table's name into a column reference and fail much further in.
  if (identical(op, "matching")) {
    return(god_matching(args))
  }

  # `when` carries its catch-all as a named argument here and as a word in the
  # text form, because the text form has no `=`. That is the only difference,
  # and it is the same one `by` and `unmatched` already have.
  if (identical(op, "when")) {
    return(god_when(e))
  }

  # **dplyr's `if_any(starts_with("q"), ~ .x > 4)`** (2026-12-26) goes on with its question
  # and its test apart, and the engine tells `where_any` with both of them in it.
  if (op %in% c("if_any", "if_all")) {
    given <- if (is.null(names(args))) rep("", length(args)) else names(args)
    question <- if (length(args)) god_columns_asked(args[[1L]])
    if (is.null(question)) god_columns_unread(op, "where_any(starts_with(name, \"q\"), value > 3)", args)
    test <- god_of_each(if (length(args) > 1L) args[[2L]], args[-(1:2)])
    return(sprintf("%s(%s, %s)", op, god_pick_condition(question), god_expr(god_mark_value(test))))
  }

  # `look_up` reads the same way: pairs, and a named `otherwise`. The pairs'
  # shape is the engine's question — a lopsided list gets the parser's own
  # sentence about the value with nothing beside it.
  if (identical(op, "look_up")) {
    return(god_lookup(e))
  }

  # `rank` takes a column in an ordering position, so it may be turned round with
  # `desc` exactly as a `sort` is. The general rule below reads every argument as
  # a value, and `desc` is not one.
  if (identical(op, "rank")) {
    return(god_rank(args))
  }

  # **dplyr's `case_when` takes R's formulas**, `revenue > 200 ~ "big"`, and the
  # grammar has no `~`, so it was told that `~` means nothing (round 19). Each
  # formula goes on as its two sides, and `.default` as a last pair asked of
  # `TRUE`, so the engine tells `when` with the reader's own questions.
  if (identical(op, "case_when")) {
    given <- names(args)
    if (is.null(given)) given <- rep("", length(args))
    sides <- list()
    for (k in seq_along(args)) {
      a <- args[[k]]
      if (identical(given[[k]], ".default")) {
        sides <- c(sides, list(TRUE, a))
      } else if (is.call(a) && identical(a[[1L]], as.name("~")) && length(a) == 3L) {
        sides <- c(sides, list(a[[2L]], a[[3L]]))
      } else {
        sides <- c(sides, list(a))
      }
    }
    return(sprintf("case_when(%s)", paste(vapply(sides, god_argument, character(1)), collapse = ", ")))
  }

  # **`recode(customer, Ana = "A")` and `case_match(customer, "Ana" ~ "A")`** (2026-12-26) go on as
  # their pairs in a row, each old value and then its new one, and the engine tells `look_up`.
  if (op %in% c("recode", "case_match", "recode_values", "replace_values") && length(args) > 1L) {
    return(god_recoded(op, args))
  }

  # Anything else is a function in the grammar's own vocabulary. Whether it is
  # one is the grammar's question, not this file's: guessing here would mean a
  # list of function names maintained in three places that could drift apart.
  # A trailing comma is an empty place, written as an empty column until
  # 2026-12-06: `round_to(revenue, 1, )` was `round_to([revenue], 1, [])`, and
  # the engine told the reader of a bracket they never wrote. Only a call by
  # name: `priced[priced$region == "West", ]` is R's own subscript, and the
  # engine's word on it is that it means nothing in the grammar.
  if (grepl("^[[:alpha:]._][[:alnum:]._]*$", op)) god_no_empty_place(args, op)
  god_no_row_words(op, args)
  # `total(where(starts_with(name, "q")))` reads across each row (2026-12-22).
  if (length(args) == 1L && is.call(args[[1L]]) && identical(args[[1L]][[1L]], as.name("where"))) {
    return(sprintf("%s(%s)", op, god_read_across(args[[1L]], op)))
  }
  args <- god_match_arguments(op, args)
  written <- vapply(args, god_argument, character(1))
  # An argument of another package's function keeps the name it was given by:
  # `lag(price, default = 0)`. The engine tells god's word with that `0` in it.
  named <- grepl("^[.]?[[:alpha:]_][[:alnum:]_.]*$", if (is.null(names(args))) rep("", length(args)) else names(args))
  written[named] <- sprintf("%s = %s", names(args)[named], written[named])
  sprintf("%s(%s)", op, paste(written, collapse = ", "))
}

# Another package's pairs of old and new values, one after the other.
god_recoded <- function(op, args) {
  given <- if (is.null(names(args))) rep("", length(args)) else names(args)
  written <- god_argument(args[[1L]])
  for (k in seq_along(args)[-1L]) {
    a <- args[[k]]
    written <- c(written, if (is.call(a) && identical(a[[1L]], as.name("~")) && length(a) == 3L) {
      # Several old values with one new one, `c("Ben", "Cem") ~ "B"`, are a pair each.
      old <- god_ungroup(a[[2L]])
      old <- if (is.call(old) && identical(old[[1L]], as.name("c"))) as.list(old)[-1L] else list(old)
      unlist(lapply(old, function(value) c(god_argument(value), god_argument(a[[3L]]))))
    } else if (given[[k]] %in% c("default", ".default", "missing", ".missing")) {
      sprintf(".%s = %s", sub("^[.]", "", given[[k]]), god_argument(a))
    } else if (nzchar(given[[k]])) {
      c(god_text(given[[k]]), god_argument(a))
    } else {
      god_argument(a)
    })
  }
  sprintf("%s(%s)", op, paste(written, collapse = ", "))
}

# The names the grammar's functions take their arguments by, in order.
#
# **R read every argument by position and dropped its name**, so a misspelled
# name answered as if spelled right, and names given in another order swapped
# in silence: `replace_text(product, put_there = "w", look_for = "W")` was
# written `replace_text([product], "w", "W")` and replaced nothing. Python
# declares these as functions and refuses both itself. R reads the call
# unevaluated, so it needs the names written down; `parity/vocabulary.py` holds
# this list to Python's signatures, function by function, so the two cannot
# drift. A function not listed takes no argument by name: `row_count()` takes
# none, and `first_present` and `join_text` take any number.
god_arguments <- c(
  list(
    replace_text = c("column", "look_for", "put_there"),
    split_text   = c("column", "cut_on", "piece"),
    join_rows    = c("column", "separator"),
    between      = c("column", "low", "high"),
    starts_with  = c("column", "text"),
    ends_with    = c("column", "text"),
    contains     = c("column", "text"),
    # and then any number of values, which `god_as_membership` reads
    is_in        = "column",
    previous     = c("column", "how_far"),
    following    = c("column", "how_far"),
    rolling      = c("value", "rows"),
    remainder    = c("column", "divisor"),
    round_to     = c("column", "places"),
    percentile   = c("column", "share"),
    to_date      = c("column", "order"),
    to_datetime  = c("column", "order"),
    power        = c("column", "exponent"),
    log          = c("column", "base"),
    days_between = c("start", "end"),
    days_after   = c("column", "days"),
    first_characters = c("column", "count"),
    last_characters  = c("column", "count"),
    characters_from  = c("column", "start", "count"),
    where        = c("condition", "value", "name"),
    where_any    = c("condition", "test"),
    where_every  = c("condition", "test")
  ),
  # The rest take one column, and call it that.
  stats::setNames(
    rep(list("column"), 29L),
    c("total", "average", "median", "smallest", "largest", "standard_deviation",
      "first", "last", "unique_count", "rank", "lower", "upper", "to_number",
      "to_text", "round_below", "round_above", "trim", "characters",
      "year", "month", "day", "weekday", "hour", "running_total", "latest",
      "absolute", "square_root", "digits_of", "is_missing")
  )
)

# A call's arguments in the order the function takes them, the way R matches
# its own: exact names first, then the unnamed ones into the slots left, in
# order. An unknown name is refused by name, with the nearest real one.
#
# **A function that is not the grammar's goes on as it is written, names and
# all**, so the engine can name the grammar's word for it: `mean(revenue, na.rm =
# TRUE)` was told `mean` "takes its arguments by position", as though the grammar
# had it, and only without `na.rm` was it told `average`. The names went on
# without the values' places until 2026-12-26, so `lag(price, default = 0)` was
# read as `lag(price, 0)`. The grammar's own three that take no names keep the
# refusal, since a name there is a mistake about a word that exists.
god_positional <- c("row_count", "first_present", "join_text")

# Every function the grammar has.
god_words <- c(names(god_arguments), god_positional, "row_number", "when", "look_up", "matching")

# The ones that have an answer on each row.
god_of_each_row <- c("rank", "running_total", "previous", "following", "rolling", "latest", "row_number")

# The answers about many rows that pass over a missing value.
god_past_missing <- c("total", "average", "median", "percentile", "smallest", "largest", "standard_deviation",
                      "unique_count", "join_rows")

# R's and dplyr's words for one value of many, which the engine puts in the grammar's.
god_told_of_many <- c("mean", "sum", "sd", "var", "min", "max", "n", "n_distinct", "quantile", "IQR", "weighted.mean")

god_calls_any <- function(call, words) is.call(call) && any(setdiff(all.names(call), all.vars(call)) %in% words)

# What is said of an argument that R's own functions, or dplyr's, take and god's word does not:
# `median(price, na.rm = TRUE)` and `first(price, order_by = day)`.
god_other_ways <- function(op, name, args) {
  if (name %in% c("na.rm", "na_rm")) {
    written <- as.call(c(list(as.name(op)), args))
    kept <- args[names(args) != name]
    if (all(!nzchar(names(kept)))) names(kept) <- NULL
    if (op %in% god_past_missing) {
      return(sprintf("`%s` takes no `%s`, because it always leaves missing values out: %s", op, name,
                     god_mended(written, as.call(c(list(as.name(op)), kept)))))
    }
    if (op %in% c("first", "last")) {
      return(sprintf("`%s` takes no `%s`. To pass over rows with a missing value, take them out in a step before this one: drop_missing(%s)",
                     op, name, god_shown(args[[1L]])))
    }
  }
  # base R's own `rank` asks what rows that tie are given (2026-12-27).
  if (identical(op, "rank") && name %in% c("ties.method", "na.last")) {
    written <- as.call(c(list(as.name(op)), args))
    by <- god_ungroup(args[[1L]])
    down <- is.call(by) && god_called(by) %in% c("desc", "-") && length(by) == 2L
    key <- if (down) by[[2L]] else by
    if (identical(args[["ties.method"]], "first")) {
      step <- god_swapped(.god$call, written, quote(row_number()))
      line <- paste(c("", god_ordered(god_shown(key), down), if (!identical(step, .god$call)) god_shown(step[-2L])), collapse = " |> ")
      return(sprintf("`rank` takes no `ties.method`. A place of its own for each row is `row_number`, which numbers the rows in the order they are in: %s. A row where `%s` is missing gets a number too, after the others",
                     god_coded(trimws(line)), god_shown(key)))
    }
    return(sprintf("`rank` takes no `%s`. Rows that tie share the first of their places, and a row with no value has none: %s", name,
                   god_mended(written, if (down) call("rank", key, desc = TRUE) else call("rank", key))))
  }
  if (name %in% c("label", "abbr") && op %in% c("month", "weekday")) return(god_named_days(op, args))
  if (name %in% c("order_by", ".order_by") && op %in% c("first", "last", "previous", "following", "running_total", "latest", "rolling")) {
    by <- god_ungroup(args[[name]])
    down <- is.call(by) && god_called(by) %in% c("desc", "-") && length(by) == 2L
    written <- as.call(c(list(as.name(op)), args))
    step <- god_swapped(.god$call, written, as.call(c(list(as.name(op)), unname(args[names(args) != name]))))
    line <- c(god_ordered(god_shown(if (down) by[[2L]] else by), down), if (!identical(step, .god$call) && length(step) > 2L) god_shown(step[-2L]))
    return(sprintf("`%s` takes no `%s`. The order goes in a step before this one: %s", op, name, god_coded(paste(line, collapse = " |> "))))
  }
  NULL
}

# **`month(day, label = TRUE)`, lubridate's way to the name of the month** (2026-12-27): all twelve names, or the number where the name is
# only compared. It was told a `look_up` with the first two.
god_named_days <- function(op, args) {
  written <- as.call(c(list(as.name(op)), args))
  bare <- as.call(list(as.name(op), args[[1L]]))
  whole <- identical(args[["abbr"]], FALSE) || identical(args[["abbr"]], quote(F))
  names <- if (identical(op, "month")) month.name else c("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")
  if (!whole) names <- substr(names, 1L, 3L)
  number <- function(e) {
    if (is.character(e) && length(e) == 1L && e %in% names) return(as.numeric(match(e, names)))
    if (god_called_c(e)) for (i in seq_along(e)[-1L]) e[[i]] <- number(e[[i]])
    e
  }
  compared <- function(e) {
    if (!is.call(e)) return(e)
    if (length(e) == 3L && god_called(e) %in% c("==", "!=", "%in%", "is_in") && (identical(e[[2L]], written) || identical(e[[3L]], written))) {
      for (i in 2:3) e[[i]] <- if (identical(e[[i]], written)) bare else number(e[[i]])
      return(e)
    }
    for (i in seq_along(e)) if (!identical(e[[i]], quote(expr = )) && !is.null(e[[i]])) e[[i]] <- compared(e[[i]])
    e
  }
  says <- sprintf("`%s` takes no `label`, because its answer is a number", op)
  put <- compared(.god$call)
  if (!identical(put, .god$call)) return(sprintf("%s. Ask about the number: %s", says, god_call_shown(put, god_coded(god_shown(bare)))))
  pairs <- unlist(lapply(seq_along(names), function(i) list(as.numeric(i), names[[i]])), recursive = FALSE)
  sprintf("%s. `look_up` gives each number a name: %s. A text sorts by its letters, and the number sorts as the %s do", says,
          god_coded(god_shown(as.call(c(list(as.name("look_up"), bare), pairs, list(otherwise = NA))))), if (identical(op, "month")) "months" else "days")
}

# **The group goes in the verb, and the line is the reader's own step** (2026-12-28). `add(m = average(fee, by = vet))` was told a `summarize` of
# the book's columns, one row of each group for a column on every row. A step that has no groups of its own is told where the answer goes.
god_group_in_the_verb <- function(op, args, name) {
  group <- args[[name]]
  bare <- function(e) {
    if (!is.call(e)) return(e)
    if (god_called(e) %in% god_words && identical(e[[name]], group)) e[[name]] <- NULL
    for (i in seq_along(e)[-1L]) if (!identical(e[[i]], quote(expr = )) && !is.null(e[[i]])) e[[i]] <- bare(e[[i]])
    e
  }
  row <- op %in% god_of_each_row
  says <- "The group goes in the verb, beside the answer: "
  step <- .god$call
  if (is.call(step) && god_called(step) %in% c("add", if (!row) "summarize") && !"by" %in% names(step)) {
    if (nzchar(line <- god_steps_by_group(step))) return(paste0(says, line))
  }
  # `rank` has read its `desc` by now, and the reader's own call still has it.
  own <- NULL
  find <- function(e) {
    if (!is.call(e) || !is.null(own)) return()
    if (god_called(e) == op && identical(e[[name]], group)) own <<- e
    for (part in as.list(e)[-1L]) if (is.null(own) && !identical(part, quote(expr = ))) find(part)
  }
  find(step)
  if (is.null(own)) own <- as.call(c(list(as.name(op)), args))
  own <- sprintf("(answer = %s, by = %s)", god_shown(bare(own)), god_shown(group))
  if (row) return(sprintf("%s`add%s`", says, own))
  sprintf("%s`add%s` gives it on every row, and `summarize%s` one row for each group", says, own, own)
}

# **Each group of a step is a step** (2026-12-28). `add(a = total(fee, by = vet), b = total(fee, by = kind))` was told one `by` for both, and
# `total(fee, by = vet) / total(fee)`, a part of the whole table, an answer that is 1 on every row. Empty where one value has two groups.
god_steps_by_group <- function(step) {
  said <- c("by", ".by", "over")
  of_many <- c(god_past_missing, "first", "last", "row_count", god_of_each_row)
  groups <- list()
  bare <- function(e) {
    if (!is.call(e)) return(e)
    if (god_called(e) %in% of_many) {
      name <- intersect(names(e), said)
      groups[length(groups) + 1L] <<- list(if (length(name)) e[[name[[1L]]]])
      if (length(name)) e[[name[[1L]]]] <- NULL
    }
    for (i in seq_along(e)[-1L]) if (!identical(e[[i]], quote(expr = )) && !is.null(e[[i]])) e[[i]] <- bare(e[[i]])
    e
  }
  values <- as.list(step)[-(1:2)]
  if (!length(values) || is.null(names(values)) || !names(step)[[2L]] %in% c("", ".data")) return("")
  of <- vector("list", length(values))
  for (i in seq_along(values)) {
    groups <- list()
    values[[i]] <- bare(values[[i]])
    of[[i]] <- unique(groups)
  }
  # In a `summarize` the rows are the groups, so a value with none is of the same ones.
  if (god_called(step) == "summarize") of <- lapply(of, function(each) if (length(each) == 1L && is.null(each[[1L]])) list() else each)
  if (any(lengths(of) > 1L)) return("")
  every <- unique(unlist(of, recursive = FALSE))
  if (length(every) > 1L && (god_called(step) == "summarize" || any(names(values) %in% unlist(lapply(values, all.vars))))) return("")
  at <- vapply(of, function(each) if (length(each)) match(each, every) else 1L, 1L)
  steps <- vapply(seq_along(every), function(k) {
    god_shown(as.call(c(list(step[[1L]]), values[at == k], if (!is.null(every[[k]])) list(by = every[[k]]))))
  }, "")
  line <- paste(steps, collapse = " |> ")
  if (nchar(line) <= 160L) god_coded(line) else ""
}

god_match_arguments <- function(op, args) {
  # `format` is base R's name for how a date is written, and what it holds is told of as the `order` that it stands for.
  pattern <- names(args) %in% c("format", "tryFormats", "orders")
  if (op %in% c("to_date", "to_datetime") && any(pattern) && !"order" %in% names(args)) names(args)[pattern] <- "order"
  given <- names(args)
  if (is.null(given) || !any(nzchar(given))) return(args)
  takes <- god_arguments[[op]]
  if (is.null(takes)) {
    if (!op %in% god_positional && !(op == "row_number" && any(given %in% c("by", ".by", "over")))) return(args)
    if (length(group <- intersect(given, c("by", ".by", "over")))) god_stop(sprintf("`%s` takes no argument called `%s`. %s", op, group[[1L]], god_group_in_the_verb(op, args, group[[1L]])), call. = FALSE)
    god_stop(sprintf("`%s` takes its arguments by position, and was given `%s` by name",
                 op, given[nzchar(given)][[1L]]), call. = FALSE)
  }
  # Beside a `mean(rain, na.rm = TRUE)` the engine puts the whole step in the grammar's words, and this one with it (2026-12-28). The
  # line for this word alone had the `mean` still in it.
  if (op %in% god_past_missing && any(given %in% c("na.rm", "na_rm")) && god_calls_any(.god$call, god_told_of_many)) {
    args <- args[!given %in% c("na.rm", "na_rm")]
    given <- names(args)
    if (!any(nzchar(given))) return(unname(args))
  }
  # `rank` reads its `desc` before this, so it is a name to show and no slot here.
  known <- if (identical(op, "rank")) c(takes, "desc") else takes
  for (name in given[nzchar(given)]) {
    if (!name %in% takes) {
      if (!is.null(said <- god_other_ways(op, name, args))) god_stop(said, call. = FALSE)
      distance <- utils::adist(name, known, ignore.case = TRUE)[1L, ]
      near <- if (name %in% c("by", ".by", "over")) {
        # **A group given to the function and not the verb** (2026-12-22).
        paste0(" ", god_group_in_the_verb(op, args, name))
      } else if (min(distance) <= 2L) {
        sprintf(" Did you mean `%s`?", known[which.min(distance)])
      } else {
        ""
      }
      god_stop(sprintf("`%s` takes no argument called `%s`. It takes %s.%s",
                   op, name, paste0("`", known, "`", collapse = ", "), near), call. = FALSE)
    }
    if (sum(given == name) > 1L) {
      god_stop(sprintf("`%s` was given `%s` twice", op, name), call. = FALSE)
    }
  }
  slots <- vector("list", length(takes))
  filled <- rep(FALSE, length(takes))
  for (k in which(nzchar(given))) {
    at <- match(given[[k]], takes)
    slots[at] <- list(args[[k]])
    filled[at] <- TRUE
  }
  extra <- list()
  for (k in which(!nzchar(given))) {
    open <- which(!filled)
    if (length(open)) {
      slots[open[[1L]]] <- list(args[[k]])
      filled[open[[1L]]] <- TRUE
    } else {
      extra <- c(extra, list(args[[k]]))
    }
  }
  last <- max(c(0L, which(filled)))
  gap <- which(!filled[seq_len(last)])
  if (length(gap)) {
    god_stop(sprintf("`%s` needs `%s`, which comes before `%s`",
                 op, takes[[gap[[1L]]]], takes[[last]]), call. = FALSE)
  }
  # More than the function takes is the grammar's to refuse, so it is passed on.
  c(slots[seq_len(last)], extra)
}

god_lookup <- function(e) {
  parts <- as.list(e)[-1L]
  named <- names(parts)
  if (is.null(named)) named <- rep("", length(parts))

  extra <- setdiff(named[nzchar(named)], "otherwise")
  if (length(extra)) {
    god_stop(
      sprintf(
        "`look_up` takes the column, pairs of written values, and `otherwise` for the rest. It does not take `%s`",
        extra[[1L]]
      ),
      call. = FALSE
    )
  }

  fallback <- parts[named == "otherwise"]
  god_one_otherwise("look_up", fallback)
  positional <- parts[named != "otherwise"]
  if (!length(positional)) {
    god_stop(
      "`look_up` needs the value being looked up: look_up(code, \"W\", \"West\", otherwise = code)",
      call. = FALSE
    )
  }

  # `look_up(customer, c("Ana", "Ben"), "A")`: each value has a pair of its own.
  several <- vapply(positional, function(x) is.call(x) && identical(x[[1L]], as.name("c")), NA)
  if (any(several[-1L]) && length(positional) %% 2L == 1L) {
    pairs <- positional[-1L]
    each <- lapply(seq(1L, length(pairs), 2L), function(i) {
      old <- if (is.call(pairs[[i]]) && identical(pairs[[i]][[1L]], as.name("c"))) as.list(pairs[[i]])[-1L] else pairs[i]
      lapply(old, function(value) list(value, pairs[[i + 1L]]))
    })
    put <- as.call(c(list(as.name("look_up")), positional[1L], unlist(unlist(each, recursive = FALSE), recursive = FALSE), fallback))
    god_stop(sprintf("`look_up` takes one value and then its answer, so each value has a pair of its own: %s", god_mended(e, put)), call. = FALSE)
  }

  written <- vapply(positional, god_argument, character(1))
  if (length(fallback)) {
    written <- c(written, sprintf("otherwise %s", god_argument(fallback[[1L]])))
  }
  sprintf("look_up(%s)", paste(written, collapse = ", "))
}

# A second `otherwise` was dropped without a word (2026-12-27).
god_one_otherwise <- function(op, given) {
  if (length(given) > 1L) {
    god_stop(sprintf("`%s` was given `otherwise` %s. It is the answer for every row that is left, so there is one", op,
                     if (length(given) == 2L) "twice" else sprintf("%d times", length(given))), call. = FALSE)
  }
}

god_infix <- function(word, left, right) {
  sprintf("(%s %s %s)", god_expr(left), word, god_expr(right))
}

# Another way of bringing in a value from outside the table, told the one here.
god_from_session <- function(mark, name) {
  sprintf(
    paste0(
      "%s to bring in a value R holds. A bare name does that here, so write `%s`. A name the ",
      "table has is always its column, so a value to be used needs a name no column has"
    ),
    mark, name
  )
}

# -- a value the session holds ------------------------------------------------
#
# **`keep(revenue > limit)` reads `limit` from the session** (2026-12-22), as it
# reads in R and as Python's half always has, where Python looks a name up
# before god sees it. It was refused until then, because a bare name here is a
# column and nobody had said which one wins. The rule is one sentence: **a name
# the table has is its column, and any other is the value R holds.**
#
# The value is written into the sentence at the verb, so the sentence says
# `> 100`, prints as it runs, and is the one Python writes. Which names the table
# has at that step is the engine's to say, because a step before it may have
# made or dropped one, and it is asked only when the session holds a value by
# the name.
#
# **A column of the table that a step has since dropped is not looked for in the
# session.** `summarize(n = row_count()) |> keep(revenue > 5)` is a mistake about
# the table, and a `revenue` left over in the session would answer it without a
# word.

# What a settling needs to know, and what it has already been told.
god_asked <- function(pipeline, here, verb, made = character()) {
  asked <- new.env(parent = emptyenv())
  asked$pipeline <- pipeline
  asked$here <- here
  asked$verb <- verb
  asked$made <- made
  asked$words <- character()
  asked$set <- FALSE
  # Whether this stands inside dplyr's `across`, `pick` or `if_any`, or in a step of theirs.
  asked$theirs <- isTRUE(.god$theirs)
  # Whether one value is wanted here, which is so of a function's argument only where it is god's.
  asked$one <- TRUE
  # The other side of the comparison a value stands in, and the function of R's around it.
  asked$beside <- NULL
  asked$outer <- NULL
  asked
}

# **`all(c("dog", "cat") %in% kind)` asks the column for each of several values** (2026-12-28), and was told that `kind` is no set of values.
# It is one question of all the rows for each value, and `any(...)` of them is one question about a set.
god_asked_for_each <- function(e, op, asked) {
  inner <- if (length(e) == 2L) god_ungroup(e[[2L]])
  if (!is.call(inner) || length(inner) != 3L || !identical(god_called(inner), "%in%")) return(e)
  column <- god_ungroup(inner[[3L]])
  if (!is.symbol(column) || !as.character(column) %in% god_columns_now(asked)) return(e)
  of <- god_ungroup(inner[[2L]])
  values <- if (is.call(of) && identical(god_called(of), "c")) as.list(of)[-1L]
            else if (is.symbol(of) && !as.character(of) %in% god_columns_now(asked)) as.list(god_held(as.character(of), asked$here))
            else if (is.atomic(of) && length(of) > 1L) as.list(of)
  if (!length(values) || !all(vapply(values, function(x) is.atomic(x) && length(x) == 1L && !is.na(x), NA))) return(e)
  values <- unname(values)
  if (identical(op, "any")) return(as.call(list(e[[1L]], call("%in%", column, as.call(c(list(as.name("c")), values))))))
  asks <- lapply(values, function(value) call("%in%", value, column))
  if (length(asks) == 1L) asks[[1L]] else call("(", Reduce(function(a, b) call("&", a, b), asks))
}

# An expression with each name the session holds replaced by its value.
god_settle <- function(e, asked) {
  if (is.symbol(e)) return(god_settle_name(e, asked))
  if (!is.call(e)) return(e)
  op <- god_called(e)

  # `!!sym("price") > 5` has the two marks round the whole of it.
  marked <- identical(op, "!") && is.call(e[[2L]]) && identical(e[[2L]][[1L]], as.name("!"))
  if (op %in% c("any", "all")) {
    each <- god_asked_for_each(e, op, asked)
    if (!identical(each, e)) return(god_settle(each, asked))
  }
  first <- if (marked) god_unmarked(e) else e
  while (marked && is.call(first) && length(first) == 3L && is.null(god_column_named_by(first))) first <- first[[2L]]
  if ((marked || !identical(op, "!")) && !is.null(god_column_it_names(first, asked))) god_stop(god_told_how_named(e, asked), call. = FALSE)

  # `matching` names a table and its keys, a function's arguments are its own,
  # and `{{ }}` is refused where the call is read.
  if (op %in% c("matching", "function", "{")) return(e)
  if (god_from_a_package(op)) return(god_settle(god_other_operator(e, op), asked))
  if (!asked$set && god_numbers_rows(e, op, asked)) return(quote(seq_len(n())))
  # `filter(complete.cases(.))` asks about every column, and the engine tells the step that does.
  if (identical(op, "complete.cases") && length(e) == 2L && is.symbol(e[[2L]]) &&
      as.character(e[[2L]]) %in% c(".", .subset2(asked$pipeline, "source"))) return(e[1L])
  if (op %in% c("$", "[[", "[") || (op %in% c(":", "c") && !asked$set && asked$one) || (identical(op, ":") && asked$set)) {
    settled <- god_settle_piece(e, asked)
    # `price[customer == who]` takes some of a column, and what is in the brackets is read on.
    if (!op %in% c("[", "[[") || asked$set || !identical(settled, e)) return(settled)
    god_looked_up(e, asked)
    god_matched(e, asked)
    if (god_reads_a_table(e[[2L]], asked)) return(e)
  }
  god_holes_of_each_row(e, asked)
  if (op %in% c("unname", "as.vector") && length(e) == 2L && is.call(e[[2L]])) god_looked_up(e[[2L]], asked, e)
  # Each value of `vip$customer` once is told as the whole column is.
  if (identical(op, "unique") && length(e) == 2L && is.null(asked$outer) && !is.null(god_column_of(e[[2L]], asked$here)) &&
      is.null(god_own_column(e[[2L]], asked))) return(god_settle(e[[2L]], asked))
  # `!!limit` is refused where it is read, and the refusal says the name.
  if (marked) return(e)
  god_note_call(e, op, asked)
  # **`Sys.Date()` alone was taken out of `day > Sys.Date() - 30`** (2026-12-27), and what was left, a date less a number, was
  # refused next. R answers the whole of what reads nothing from the table.
  if (op %in% c("+", "-") && god_asks_the_clock(e) && god_is_rs(e, asked)) god_answered_first(e)

  # **`across(all_of(wanted), mean)`** (2026-12-27) was told that `wanted` holds two values where one goes, or to let R answer
  # `all_of(wanted)` first, which R refuses. It asks whether a column's name is one of them.
  if (op %in% c("across", "c_across", "pick", "if_any", "if_all")) e <- god_names_asked_for(e)
  # A `where(is.numeric)` inside dplyr's `across` is dplyr's own, and is read with the `across`.
  if (op %in% c("where", "where_any", "where_every") && !isTRUE(asked$theirs)) e <- god_chosen_another_way(e, asked)

  words <- asked$words
  set <- asked$set
  one <- asked$one
  beside <- asked$beside
  outer <- asked$outer
  theirs <- asked$theirs
  on.exit({ asked$words <- words; asked$set <- set; asked$one <- one; asked$beside <- beside; asked$outer <- outer; asked$theirs <- theirs }, add = TRUE)
  if (is.null(outer) && god_is_rs_own(e, op, asked)) {
    asked$outer <- e
    # `nrow(orders)`, `unique(limits)` in a set: no value of the table's is in it. `max(limit, 15)` was told `largest(20)`,
    # which is a word over the rows of a table (2026-12-27).
    if (set || god_reads_a_table(e, asked) || (op %in% god_over_many && !god_reads_its_own(e, asked))) god_answered_first(e)
  }
  written <- e
  if (op %in% c("cut", "findInterval")) e <- god_ends_written(e, asked)
  compared <- op %in% c("==", "!=", "<", "<=", ">", ">=") && length(e) == 3L
  # Inside a `where`, these three are the grammar's words for the column in hand.
  if (op %in% c("where", "where_any", "where_every", "across", "c_across", "pick", "if_any", "if_all")) asked$words <- c("name", "kind", "value")
  if (op %in% c("across", "c_across", "pick", "if_any", "if_all")) asked$theirs <- TRUE
  for (i in seq_along(e)[-1L]) {
    if (identical(e[[i]], quote(expr = ))) next
    # **R's `NULL` is no value at all** (2026-12-27), so `total(price, NULL)` lost its second argument here and answered.
    if (is.null(e[[i]])) {
      if (op %in% c("==", "!=") && length(e) == 3L) {
        asks <- call("is_missing", e[[if (i == 2L) 3L else 2L]])
        god_stop(sprintf("`NULL` is nothing at all in R, and no value is equal to it. `is_missing` asks for the rows with no value: %s",
                         god_mended(written, if (identical(op, "!=")) call("!", asks) else asks)), call. = FALSE)
      }
      put <- written
      put[[i]] <- NA
      god_stop(sprintf("`NULL` is nothing at all in R, so it is no value for a sentence. A value that is missing is `NA`: %s", god_mended(written, put)),
               call. = FALSE)
    }
    asked$set <- (op %in% c("%in%", "is_in") && i >= 3L) || (set && op %in% c("c", "("))
    asked$one <- (one && op %in% c(names(god_arithmetic), names(god_comparisons), names(god_logic), "(", "!", "%%", "%/%", "^")) ||
      op %in% setdiff(god_words, c("look_up", "is_in", "matching"))
    asked$beside <- if (compared) list(written = written, op = op, other = written[[5L - i]]) else if (identical(op, "(")) beside
    e[[i]] <- god_settle(e[[i]], asked)
  }
  e
}

# **dplyr's ways to choose columns, inside god's own `where`** (2026-12-27): `where(starts_with("q"), average(value))`,
# `where(c(q1, q2), ...)`, `where(is.numeric, ...)` and `where_any(-id, ...)`, with `\\(x) mean(x)` or `~ mean(.x)` for what is
# made of each. Every one was told `pick(where(starts_with(name, "q")))`, or that god cannot read a list of 1. Each goes on as
# what it chooses and what it makes, and the engine writes the reader's own step.
god_chosen_another_way <- function(e, asked) {
  parts <- as.list(e)[-1L]
  given <- if (is.null(names(parts))) rep("", length(parts)) else names(parts)
  at <- c(which(given == "condition"), which(!nzchar(given)))[1L]
  if (is.na(at) || identical(parts[[at]], quote(expr = ))) return(e)
  said <- god_way_of_choosing(god_unprefixed(god_ungroup(parts[[at]])), asked)
  if (!is.null(said)) e[[at + 1L]] <- call(".god_chosen", said)
  made <- c(which(given %in% c("value", "test")), setdiff(which(!nzchar(given)), at))[1L]
  if (is.na(made) || identical(parts[[made]], quote(expr = ))) return(e)
  rule <- god_ungroup(parts[[made]])
  if (is.call(rule) && (identical(rule[[1L]], as.name("function")) || (identical(rule[[1L]], as.name("~")) && length(rule) == 2L))) {
    of <- if (identical(asked$verb, "rename")) quote(name) else quote(value)
    e[[made + 1L]] <- call(".god_function", god_of_each(rule, columns = list(of)))
  }
  e
}

# What chooses the columns in another package's way, as the engine reads it, or NULL where it is a question of god's.
god_way_of_choosing <- function(e, asked) {
  own <- function(x) {
    x <- god_unprefixed(god_ungroup(x))
    if (!is.call(x)) return(FALSE)
    op <- god_called(x)
    if (op %in% c("&", "|", "!")) return(all(vapply(as.list(x)[-1L], own, NA)))
    if (op %in% c("==", "!=", "is_in", "%in%", "grepl", names(god_text_tests))) return(any(c("name", "kind") %in% all.names(x)))
    FALSE
  }
  if (own(e)) return(NULL)
  bracketed <- function(names) sprintf("[%s]", paste(vapply(names, god_piece, ""), collapse = ", "))
  plain <- function(parts) length(parts) && all(vapply(parts, function(x) is.symbol(x) || is.character(x), NA))
  another <- function(question) if (!is.null(question)) sprintf("another_way(%s)", god_pick_condition(god_settle(call("where", question), asked)[[2L]]))
  if (is.symbol(e)) {
    name <- as.character(e)
    if (name %in% god_columns_now(asked)) return(bracketed(name))
    if (is.character(god_held(name, asked$here))) return(another(call("is_in", quote(name), e)))
    return(another(god_columns_asked(call("where", e))))
  }
  if (isTRUE(e)) return(another(quote(name != "")))
  if (is.character(e) && length(e) == 1L) return(bracketed(e))
  if (!is.call(e)) return(NULL)
  op <- god_called(e)
  args <- unname(as.list(e)[-1L])
  if (op %in% c("starts_with", "ends_with", "contains") && length(args) == 1L && is.character(args[[1L]])) return(sprintf("%s(%s)", op, god_text(args[[1L]])))
  if (identical(op, "c") && length(args) > 1L && plain(args)) return(bracketed(vapply(args, as.character, "")))
  if (identical(op, "all_but") && plain(args)) return(sprintf("(all_but %s)", bracketed(vapply(args, as.character, ""))))
  # One more `where` around the question.
  if (identical(op, "where") && length(args) == 1L && own(args[[1L]])) return(sprintf("(where %s)", god_pick_condition(god_settle(e, asked)[[2L]])))
  # `where(!is.numeric, average(value))`, in a `where` of god's own.
  asks <- if (op %in% c("!", "function", "~", "Negate", "|", "&")) god_kind_asked(e)
  another(if (is.null(asks)) god_columns_asked(e) else asks)
}

# `across(all_of(wanted), mean)` with the question that chooses its columns, `is_in(name, wanted)`.
god_names_asked_for <- function(e) {
  for (i in seq_along(e)[-1L]) {
    part <- if (!identical(e[[i]], quote(expr = ))) god_unprefixed(god_ungroup(e[[i]]))
    if (is.call(part) && god_called(part) %in% c("all_of", "any_of") && length(part) == 2L) e[[i]] <- god_columns_asked(part)
  }
  e
}

# The name of the function that a call is of, without its package, or `""`.
god_called <- function(e) {
  head <- god_unprefixed(e)[[1L]]
  if (is.symbol(head)) as.character(head) else ""
}

# `1:n()`, `seq_len(n())` and `1:nrow(orders)`, each of which numbers the rows.
god_numbers_rows <- function(e, op, asked) {
  args <- unname(as.list(e)[-1L])
  last <- if (length(args) == 1L && op %in% c("seq_len", "seq")) args[[1L]]
          else if (length(args) == 2L && op %in% c(":", "seq") && (identical(args[[1L]], 1) || identical(args[[1L]], 1L))) args[[2L]]
  if (is.call(last) && god_called(last) %in% c("n", "row_count") && length(last) == 1L) return(TRUE)
  # `1:length(shop)`: a column is as long as its table, whatever steps came before (2026-12-27).
  if (is.call(last) && identical(god_called(last), "length") && length(last) == 2L && is.symbol(last[[2L]]) &&
      as.character(last[[2L]]) %in% god_columns_now(asked)) return(TRUE)
  # The table as the reader holds it has other rows after a step.
  if (is.null(last) || length(.subset2(asked$pipeline, "steps"))) return(FALSE)
  if (is.call(last)) {
    return(god_called(last) %in% c("nrow", "NROW") && length(last) == 2L && is.symbol(last[[2L]]) && god_is_own(as.character(last[[2L]]), asked))
  }
  rows <- nrow(.subset2(asked$pipeline, "tables")[[1L]])
  is.numeric(last) && is.numeric(rows) && rows > 1 && last == rows && identical(op, ":") && is.null(asked$beside)
}

# Whether an operator is another package's, `%like%` and `%>%`, and not one of R's own three.
god_from_a_package <- function(op) startsWith(op, "%") && nchar(op) > 2L && !op %in% c("%/%", "%in%")

# Another package's operator as the call that it stands for, `price %>% round(1)` as `round(price, 1)`,
# or refused with the reader's own line in the grammar's words.
#
# **data.table's `price %between% c(10, 20)` was told that `%` means nothing in the grammar** (2026-12-27).
god_other_operator <- function(e, op) {
  left <- e[[2L]]
  right <- god_ungroup(e[[3L]])
  if (op %in% c("%m+%", "%m-%")) return(call(if (identical(op, "%m+%")) "+" else "-", left, right))
  if (identical(op, "%>%")) {
    if (is.symbol(right)) return(as.call(list(right, left)))
    if (is.call(right) && nzchar(god_called(right)) && !god_called(right) %in% c("{", "function")) {
      given <- as.list(right)[-1L]
      here <- vapply(given, identical, NA, quote(.))
      given[here] <- list(left)
      return(as.call(c(right[[1L]], if (!any(here)) list(left), given)))
    }
  }
  several <- if (god_called_c(right)) unname(as.list(right)[-1L]) else list(right)
  one_of <- as.call(c(quote(is_in), list(left), several))
  asks <- function(question, of) if (!is.null(question)) { question[[2L]] <- of; question }
  ours <- switch(op,
    "%like%" = asks(god_pattern_question(right), left),
    "%ilike%" = if (is.character(right)) asks(god_pattern_question(tolower(right)), call("lower", left)),
    "%flike%" = call("contains", left, right),
    "%between%" = , "%inrange%" = if (is.call(right) && god_called(right) %in% c("c", "list", ".") && length(right) == 3L)
      as.call(c(quote(between), list(left), unname(as.list(right)[-1L]))),
    # lubridate's `day %within% interval(start, end)`.
    "%within%" = if (is.call(right) && god_called(right) %in% c("interval", "%--%") && length(right) == 3L) {
      end <- function(of) {
        if (is.call(of) && god_called(of) %in% c("ymd", "as.Date", "as_date") && length(of) == 2L && is.character(of[[2L]])) of <- of[[2L]]
        if (is.character(of)) call(if (grepl(":", of, fixed = TRUE)) "to_datetime" else "to_date", of) else of
      }
      call("&", call(">=", left, end(right[[2L]])), call("<=", left, end(right[[3L]])))
    },
    "%chin%" = one_of,
    "%nin%" = , "%notin%" = , "%!in%" = , "%ni%" = call("!", one_of),
    "%||%" = call("first_present", left, right))
  if (is.null(ours)) {
    god_stop(sprintf(paste0("the grammar has no operator `%s`. It has `+`, `-`, `*`, `/`, `%%%%` and `%%/%%`, the comparisons `==`, `!=`, ",
                            "`<`, `<=`, `>` and `>=`, and `%%in%%`, `&`, `|` and `!`"), op), call. = FALSE)
  }
  how <- if (identical(op, "%within%")) "asks about the two ends" else "says it with a word"
  god_stop(sprintf("the grammar has no operator `%s`, and %s: %s", op, how, god_mended(e, ours)), call. = FALSE)
}

# `labels[customer]`, which takes each row's value from a vector by its name, told `look_up`
# with the pairs written out. `month.abb[month(day)]` is the same by number.
#
# **It is how base R replaces one value with another** (2026-12-26), and it was told that there is
# no column called `labels`.
god_looked_up <- function(e, asked, whole = e) {
  # `c(day = 0.3, night = 0.2)[tariff]`, with the vector written in its place (2026-12-27).
  written <- god_called_c(e[[2L]]) && !is.null(names(e[[2L]])) && all(vapply(as.list(e[[2L]])[-1L], is.atomic, NA))
  if (!god_called(e) %in% c("[", "[[") || length(e) != 3L || !(is.symbol(e[[2L]]) || written) || !is.language(e[[3L]]) ||
      identical(e[[3L]], quote(expr = ))) return(invisible(NULL))
  key <- god_ungroup(e[[3L]])
  name <- if (written) "" else as.character(e[[2L]])
  held <- if (written) eval(e[[2L]], baseenv()) else god_held(name, asked$here)
  if (is.null(held) && name %in% c("letters", "LETTERS", "month.abb", "month.name")) held <- get(name, envir = baseenv())
  # A vector of one name is a table to look in where the name is written beside it, `c(day = 0.3)[tariff]`.
  if (!is.atomic(held) || is.object(held) || length(held) < (if (written) 1L else 2L) || name %in% god_columns_now(asked) ||
      !any(god_names_read(key) %in% god_columns_now(asked)) ||
      (is.call(key) && god_called(key) %in% c(names(god_comparisons), names(god_logic), "!", "which"))) return(invisible(NULL))
  keys <- if (is.null(names(held))) as.numeric(seq_along(held)) else names(held)
  if (is.call(key) && identical(god_called(key), "as.character") && length(key) == 2L) {
    key <- key[[2L]]
    numbers <- suppressWarnings(as.numeric(keys))
    if (!anyNA(numbers)) keys <- numbers
  }
  said <- sprintf(if (written) "`%s` takes each row's value from a vector by its name" else "`%s` takes each row's value from a vector your session holds", god_shown(e))
  if (length(held) > 12L) {
    column <- if (is.symbol(key)) as.character(key) else "key"
    god_stop(sprintf("%s. Make a table of the two and join it: pairs <- data.frame(%s = %s, value = unname(%s)), then `join(pairs, by = %s)`",
                     said, column, if (is.null(names(held))) sprintf("seq_along(%s)", name) else sprintf("names(%s)", name), name, column), call. = FALSE)
  }
  pairs <- unlist(lapply(seq_along(held), function(i) list(keys[[i]], unname(held[[i]]))), recursive = FALSE)
  # A name that the vector does not hold gives `NA` in R, and `look_up` asks what it is to give.
  god_stop(sprintf("%s, and the grammar's word for that is `look_up`: %s", said,
                   god_mended(whole, as.call(c(list(as.name("look_up"), key), pairs, list(otherwise = NA))))), call. = FALSE)
}

# **`members$kind[match(member, members$member)]` brings a column over from another table** (2026-12-27), as base R does it, and was told
# that `$` means nothing. A `join` is the step, by the two columns that `match` reads.
god_matched <- function(e, asked) {
  if (length(e) != 3L || !is.call(e[[3L]])) return(invisible(NULL))
  found <- god_ungroup(e[[3L]])
  if (!god_called(e) %in% c("[", "[[") || !is.call(found) || !identical(god_called(found), "match") || length(found) < 3L) return(invisible(NULL))
  brought <- god_column_of(e[[2L]], asked$here)
  key <- god_column_of(god_ungroup(found[[3L]]), asked$here)
  own <- god_ungroup(found[[2L]])
  if (!is.null(mine <- god_own_column(own, asked))) own <- as.name(mine)
  if (is.null(brought) || is.null(key) || !identical(brought$table, key$table) || !is.symbol(own)) return(invisible(NULL))
  by <- if (identical(as.character(own), key$column)) god_r_name(key$column) else sprintf("%s == %s", god_r_name(as.character(own)), god_r_name(key$column))
  god_stop(sprintf("`%s` brings a column over from another table, and god's word for that is `join`: %s. Every column of `%s` comes with it, so `%s` is there for the next step",
                   god_shown(e), god_coded(sprintf("join(%s, by = %s)", god_r_name(brought$table), by)), brought$table, brought$column), call. = FALSE)
}

# **`rowSums(is.na(sales)) == 0`, base R's way to the rows with nothing missing** (2026-12-27): R was to answer it first, which gives a value
# for each row of the table. As a condition it is a step of the grammar's, and as a number a `total` across each row.
god_holes_of_each_row <- function(e, asked) {
  counts <- function(x) {
    if (!is.call(x) || !identical(god_called(x), "rowSums") || length(x) != 2L) return(FALSE)
    of <- god_ungroup(x[[2L]])
    is.call(of) && identical(god_called(of), "is.na") && length(of) == 2L && is.symbol(of[[2L]]) && god_is_own(as.character(of[[2L]]), asked)
  }
  asks <- length(e) == 3L && god_called(e) %in% c("==", ">", "!=") && counts(god_ungroup(e[[2L]])) && identical(e[[3L]], 0)
  if (!asks && !counts(e)) return(invisible(NULL))
  says <- sprintf("`%s` counts the missing values in each row", god_shown(if (asks) god_ungroup(e[[2L]]) else e))
  alone <- asks && identical(asked$verb, "keep") && length(.god$call) == 3L && identical(god_ungroup(.god$call[[3L]]), e)
  if (alone && identical(god_called(e), "==")) god_stop(sprintf("%s. The step that keeps the rows with none is `drop_missing()`", says), call. = FALSE)
  each <- if (asks) quote(where_any(name != "", is_missing(value))) else quote(total(where(name != "", to_number(is_missing(value)))))
  if (asks && identical(god_called(e), "==")) each <- quote(where_every(name != "", !is_missing(value)))
  # A `where_any` is the whole condition of a `keep`.
  if (asks && !alone) return(invisible(NULL))
  god_stop(sprintf("%s, and the grammar asks each column with a `where`: %s", says, god_mended(e, each)), call. = FALSE)
}

# `cut(price, breaks = seq(0, 100, 20))` with the numbers written out, for the example it is told.
#
# **A class with no end goes on as `Inf`** (2026-12-27), which no number of the grammar's is: `cut(price, c(0, 100, Inf))` was told that god
# cannot write it, and the example it is told has no need of it. Ends or labels that a name holds are written out as well.
god_ends_written <- function(e, asked) {
  written <- function(x) is.numeric(x) || (is.call(x) && god_called(x) %in% c("-", "seq", ":", "c") && all(vapply(as.list(x)[-1L], written, NA)))
  end <- function(n) if (is.na(n) || is.finite(n)) n else if (n > 0) as.name("Inf") else call("-", as.name("Inf"))
  for (i in seq_along(e)[-(1:2)]) {
    if (is.symbol(e[[i]]) && !as.character(e[[i]]) %in% c("", god_held_columns(asked$pipeline))) {
      held <- god_held(as.character(e[[i]]), asked$here)
      if ((is.character(held) || is.numeric(held)) && length(held) %in% 2:12) e[[i]] <- as.call(c(list(as.name("c")), as.list(unname(held))))
    }
    if (is.call(e[[i]]) && god_called(e[[i]]) %in% c("seq", ":", "c") && written(e[[i]])) {
      ends <- tryCatch(as.numeric(eval(e[[i]], baseenv())), error = function(error) NULL)
      if (length(ends) %in% 2:12 && (!identical(god_called(e[[i]]), "c") || any(is.infinite(ends)))) e[[i]] <- as.call(c(list(as.name("c")), lapply(ends, end)))
    }
  }
  e
}

# Each named value a verb was given. **A name being made is not the session's**:
# `add(a = v * 2, b = a + 1)` means the column, and the engine says that it is
# not on the table yet and what to write.
god_settle_all <- function(given, pipeline, here, verb) {
  god_no_null(given, verb)
  for (i in seq_along(given)) {
    if (identical(given[[i]], quote(expr = ))) next
    made <- if (is.null(names(given))) character() else names(given)[-i]
    given[[i]] <- god_settle(given[[i]], god_asked(pipeline, here, verb, made))
  }
  given
}

# **`add(cost = NULL)` is dplyr's way to take a column out** (2026-12-27). It was dropped where it
# stood, so `add(profit = price - cost, cost = NULL)` answered with `cost` still there.
god_no_null <- function(given, verb) {
  nothing <- vapply(seq_along(given), function(i) !identical(given[[i]], quote(expr = )) && is.null(given[[i]]), NA)
  if (!any(nothing)) return(invisible(NULL))
  named <- if (is.null(names(given))) rep("", length(given)) else names(given)
  gone <- vapply(named[nothing & nzchar(named)], god_r_name, "", USE.NAMES = FALSE)
  rest <- if (!all(nothing)) god_shown(as.call(c(list(as.name(verb)), given[!nothing])))
  first <- god_coded(if (length(gone)) sprintf("%s = NULL", gone[[1L]]) else "NULL")
  god_stop(if (identical(verb, "add") && length(gone)) {
    sprintf("%s is dplyr's way to take a column out, and god's is a step of its own, `pick`: %s", first,
            god_coded(paste(c(rest, sprintf("pick(all_but(%s))", paste(gone, collapse = ", "))), collapse = " |> ")))
  } else if (identical(verb, "fill_missing") && length(gone)) {
    sprintf("%s puts nothing in the holes. What goes in them is a value: %s", first, god_coded(sprintf("fill_missing(%s = 0)", gone[[1L]])))
  } else {
    sprintf("%s makes no column, because R's `NULL` is nothing at all. %s", first,
            if (is.null(rest)) "A value that is missing is `NA`" else sprintf("Take it out: %s", god_coded(rest)))
  }, call. = FALSE)
}

# The questions among the columns a verb chooses, `where(is_in(name, wanted))`. The
# rest are names, and a name is always the table's.
# **What was given to a step that takes columns by name, where it is a question or `all_but`**
# (2026-12-27), as the engine reads it: `where(kind == "number")`, tidyselect's
# `starts_with("q")`, `all_but(person)`. The engine answers with the reader's columns, or with the
# step that asks the question. `NULL` where each of them is a name.
god_asked_among <- function(chosen, pipeline, here, verb) {
  for (part in chosen) {
    part <- god_unprefixed(part)
    if (!is.call(part)) next
    if (identical(part[[1L]], as.name("all_but")) && identical(verb, "drop_missing")) {
      return(sprintf("all_but [%s]", paste(vapply(as.list(part)[-1L], god_name, "", where = "all_but"), collapse = ", ")))
    }
    asked <- god_name_question(part)
    if (nzchar(asked)) part <- call("where", str2lang(asked))
    if (!identical(part[[1L]], as.name("where")) || length(part) < 2L) next
    part <- god_settle_questions(list(part), pipeline, here, verb)[[1L]]
    said <- god_match_arguments("where", as.list(part)[-1L])
    return(sprintf("where %s%s", god_pick_condition(said[[1L]]),
                   if (length(said) > 1L) sprintf(" as %s", god_expr(god_mark_value(said[[2L]]))) else ""))
  }
  NULL
}

god_settle_questions <- function(chosen, pipeline, here, verb) {
  lapply(chosen, function(part) {
    if (!is.call(part) || !identical(part[[1L]], as.name("where"))) return(part)
    god_settle(part, god_asked(pipeline, here, verb))
  })
}

god_settle_name <- function(e, asked) {
  name <- as.character(e)
  if (!nzchar(name) || name %in% c(asked$words, asked$made)) return(e)
  held <- god_held(name, asked$here)
  if (!is.atomic(held) || is.null(held)) return(e)
  if (name %in% god_held_columns(asked$pipeline)) {
    god_note(name, "was")
    return(e)
  }
  if (name %in% god_columns_now(asked)) return(e)
  god_held_value(held, e, asked)
}

# `limits$low`, `limits[["low"]]`, `wanted[1:2]`: a piece of something the
# session holds. Only the taking of a piece is run, never a function the reader
# wrote, whose answer goes into a name first.
#
# **`price[1]` is the column's, in a table that has a `price`**, whatever the session holds under the
# same name (2026-12-26). It was read from the session. Only a list has a `$`, and only a list or a
# vector with names has a `[["low"]]`, so there the name is the session's.
god_settle_piece <- function(e, asked) {
  reads <- function(x, column = TRUE) {
    if (is.symbol(x)) {
      name <- as.character(x)
      return(!is.null(god_held(name, asked$here)) && !(column && name %in% c(god_held_columns(asked$pipeline), god_columns_now(asked))))
    }
    if (!is.call(x)) return(is.atomic(x))
    if (!is.symbol(x[[1L]]) || !as.character(x[[1L]]) %in% c("$", "[[", "[", ":", "-", "(", "c")) return(FALSE)
    if (any(vapply(as.list(x), identical, logical(1), quote(expr = )))) return(FALSE)
    if (identical(x[[1L]], as.name("$"))) return(reads(x[[2L]], FALSE))
    if (as.character(x[[1L]]) %in% c("[", "[[") && is.character(x[[3L]])) return(reads(x[[2L]], FALSE))
    all(vapply(as.list(x)[-1L], reads, logical(1)))
  }
  if (asked$set && !is.null(own <- god_own_column(e, asked))) {
    god_stop(sprintf("`%s` is the column `%s` itself, so it holds the value of every row", god_shown(e), own), call. = FALSE)
  }
  if (!asked$set && !is.null(own <- god_own_column(e, asked))) {
    # After a step the table has other rows than the reader's own, so R answers for the whole of it.
    if (!is.null(asked$outer) && length(.subset2(asked$pipeline, "steps"))) god_answered_first(asked$outer)
    .god$own <- c(.god$own, list(list(written = e, column = own)))
    return(as.name(own))
  }
  # A set taken from another table is that table's word, `matching`.
  if (asked$set && is.symbol(e[[2L]]) && god_is_a_table(god_held(as.character(e[[2L]]), asked$here)) && !identical(e[[1L]], as.name("["))) return(e)
  if (!reads(e)) {
    if (identical(e[[1L]], as.name("c"))) {
      columns <- vapply(as.list(e)[-1L], function(x) is.symbol(x) && as.character(x) %in% god_columns_now(asked), NA)
      if (length(columns) > 1L && all(columns)) return(e)
      # `c(NA, diff(price))` and `c(price[-1], NA)` set each row beside the one before it or after it (2026-12-27).
      if (length(e) == 3L && any(vapply(as.list(e)[-1L], function(x) is.call(x) && god_called(x) %in% c("diff", "head", "tail", "["), NA)) &&
          any(vapply(as.list(e)[-1L], is.atomic, NA))) return(e)
      god_stop(sprintf("`%s` is several values, and this place takes one. Each of them can be a column of its own", god_shown(e)), call. = FALSE)
    }
    # `vip$customer[vip$level > 1]` reads nothing from the table.
    if (is.null(asked$outer) && is.call(e) && god_reads_a_table(e, asked) && god_is_rs(e, asked)) god_answered_first(e)
    return(e)
  }
  written <- god_shown(e)
  held <- tryCatch(eval(e, asked$here), error = function(error) {
    god_stop(sprintf("R could not read `%s`: %s", written, conditionMessage(error)), call. = FALSE)
  })
  if (!is.atomic(held) || is.null(held)) {
    god_stop(sprintf("`%s` is %s in your session, and a sentence takes a number, a text value, a day, or yes or no",
                     written, if (is.null(held)) "nothing at all" else god_handed(held)), call. = FALSE)
  }
  god_held_value(held, e, asked)
}

# The column of the pipeline's own table that `orders$price` or `.$price` names, in
# `orders |> keep(orders$price > 5)`, or NULL.
#
# **It is how base R writes a column** (2026-12-26). Taken for a value of the session, it was told
# that it "holds 6 values", and to write `is_in(region, orders$price)`.
god_own_column <- function(e, asked) {
  part <- god_column_of(e, asked$here)
  if (!is.null(part) && god_is_own(part$table, asked)) part$column
}

# Whether a name is that of the table the pipeline starts from.
god_is_own <- function(name, asked) {
  first <- .god$call
  while (is.call(first) && length(first) > 1L) first <- first[[2L]]
  own <- c(".", .subset2(asked$pipeline, "source"), if (is.symbol(first)) as.character(first))
  name %in% own || god_sentence_name(name) %in% own
}

# Whether an expression reads a whole table of the session's, or a column of one that is not the
# pipeline's own: `nrow(orders)`, `max(vip$level)`.
god_reads_a_table <- function(e, asked) {
  if (is.symbol(e)) return(nzchar(as.character(e)) && god_is_a_table(god_held(as.character(e), asked$here)))
  if (!is.call(e) || !is.null(god_own_column(e, asked))) return(FALSE)
  if (god_called(e) %in% c("$", "@")) return(god_reads_a_table(e[[2L]], asked))
  any(vapply(seq_along(e)[-1L], function(i) !identical(e[[i]], quote(expr = )) && god_reads_a_table(e[[i]], asked), NA))
}

# Whether a column of the pipeline's own table is in an expression: `orders$price`, in a sentence that starts from `orders`.
god_reads_its_own <- function(e, asked) {
  if (!is.call(e)) return(FALSE)
  if (!is.null(god_own_column(e, asked))) return(TRUE)
  any(vapply(seq_along(e)[-1L], function(i) !identical(e[[i]], quote(expr = )) && god_reads_its_own(e[[i]], asked), NA))
}

# A column taken out of a table by its name, `vip$level` or `vip[["level"]]`, or NULL.
god_column_of <- function(e, here) {
  if (!is.call(e) || length(e) != 3L || !is.symbol(e[[1L]]) || !is.symbol(e[[2L]])) return(NULL)
  op <- as.character(e[[1L]])
  if (!op %in% c("$", "[[")) return(NULL)
  column <- if (is.character(e[[3L]]) && length(e[[3L]]) == 1L) e[[3L]]
            else if (identical(op, "$") && is.symbol(e[[3L]])) as.character(e[[3L]])
  table <- as.character(e[[2L]])
  held <- god_held(table, here)
  if (is.null(column) || !(god_is_a_table(held) || inherits(held, "god_pipeline"))) return(NULL)
  list(table = table, column = column)
}

# The names an expression reads. `vip$level` reads `vip`, and `level` is a part of it.
god_names_read <- function(e) {
  if (is.symbol(e)) return(if (nzchar(as.character(e))) as.character(e))
  if (!is.call(e)) return(NULL)
  if (is.symbol(e[[1L]]) && as.character(e[[1L]]) %in% c("$", "@")) return(god_names_read(e[[2L]]))
  unlist(lapply(seq_along(e)[-1L], function(i) if (!identical(e[[i]], quote(expr = ))) god_names_read(e[[i]])))
}

# Whether a call reads nothing from the table, so that R can answer it before the pipeline.
god_is_rs <- function(e, asked) {
  read <- god_names_read(e)
  # **A column that a step has made is the table's too** (2026-12-28). `count` in `mutate(share = count / sum(count))` was the reader's own
  # `count <- 5` where the session held one, for only the columns that the table began with were known.
  all(vapply(read, function(name) !is.null(god_held(name, asked$here)), logical(1))) &&
    !any(read %in% c(god_held_columns(asked$pipeline), asked$made)) && !any(read %in% god_columns_now(asked))
}

# R's functions that give one answer from many values. The grammar's words for them read the rows of the table.
god_over_many <- c("max", "min", "pmax", "pmin", "sum", "prod", "mean", "median", "quantile", "sd", "var", "length")

# Whether it is one of a function of R's own, `max(limits)`, and not of a word that the grammar has.
god_is_rs_own <- function(e, op, asked) {
  # `max(c_across(all_of(wanted)))` reads the columns that `wanted` names.
  grepl("^[[:alpha:].]", op) && length(e) > 1L && !any(c("across", "c_across", "pick") %in% setdiff(all.names(e), all.vars(e))) &&
    !op %in% c(getNamespaceExports("god"), "c", "abs", "sqrt", "tolower", "toupper", "is.na", "startsWith", "endsWith", "grepl") &&
    (is.call(e[[1L]]) || exists(op, envir = asked$here, mode = "function")) && god_is_rs(e, asked) && !god_names_one_inside(e, asked)
}

# **A call that reads nothing from the table is R's to answer first**, as
# `Sys.Date()` and `nrow(orders)` are. god runs no function the reader wrote, so
# the engine refuses one as a word it does not have, and the note lets that
# refusal say where the answer goes.
god_note_call <- function(e, op, asked) {
  if (!grepl("^[[:alpha:].]", op)) return(invisible(NULL))
  said <- if (god_is_rs(e, asked)) god_first_by_r(e) else god_on_the_table(e, op, asked)
  .god$calls <- c(.god$calls[setdiff(names(.god$calls), op)], if (!is.null(said)) stats::setNames(said, op))
  invisible(NULL)
}

# A step as the reader wrote it, with the table and the steps before it in front: `meters |> keep(kwh > 1) |> add(...)`. NULL where the
# table has no name of its own, as behind magrittr's pipe.
god_piped <- function(call) {
  if (is.symbol(call)) return(if (!identical(call, quote(.))) god_shown(call))
  if (!is.call(call) || length(call) < 2L || identical(call[[2L]], quote(expr = )) || !god_called(call) %in% getNamespaceExports("god") ||
      !(is.null(names(call)) || names(call)[[2L]] %in% c("", ".data"))) return(NULL)
  before <- god_piped(call[[2L]])
  if (!is.null(before)) paste(before, "|>", god_shown(call[-2L]))
}

# **`exp(mean(log(kwh)))`, where a word of god's or one answer of many rows stands inside a function of R's** (2026-12-27): god makes what is
# inside, and R the rest, `made <- collect(meters |> summarize(g = mean(log(kwh))))` and then `made$g <- exp(made$g)`. NULL where the step has
# no such column by itself.
god_first_then_r <- function(e, asked, ours) {
  given <- as.list(.god$call)[-(1:2)]
  reads <- function(part) !identical(part, quote(expr = )) &&
    (any(god_names_read(part) %in% god_columns_now(asked)) || any(setdiff(all.names(part), all.vars(part)) %in% c("row_count", "row_number", "n")))
  inner <- Filter(reads, as.list(e)[-1L])
  if (isTRUE(.god$inside) || !asked$verb %in% c("add", "summarize") || length(inner) != 1L || is.null(names(given))) return(NULL)
  whole <- which(nzchar(names(given)) & !names(given) %in% c("by", ".by") & vapply(given, function(each) !identical(god_swapped(each, e, quote(made)), each), NA))
  if (length(whole) != 1L || reads(god_swapped(given[[whole]], e, quote(made)))) return(NULL)
  of_many <- c(god_over_many, "average", "percentile", "smallest", "largest", "total", "standard_deviation", "first", "last", "unique_count", "row_count",
               "join_rows", "n", "n_distinct")
  if (!any(setdiff(all.names(inner[[1L]]), all.vars(inner[[1L]])) %in% of_many) && (identical(asked$verb, "summarize") || !ours)) return(NULL)
  name <- names(given)[[whole]]
  made <- call("$", quote(made), as.name(name))
  rest <- god_swapped(given[[whole]], e, god_swapped(e, inner[[1L]], made))
  before <- if (length(.god$call) > 1L) god_piped(.god$call[[2L]])
  if (is.null(before)) return(NULL)
  # The step without the call, put in god's words and tried on the table: `summarize(g = average(log(kwh)), n = row_count())`.
  given[[whole]] <- inner[[1L]]
  was <- mget(c("call", "calls", "here", "own", "now", "theirs"), envir = .god, ifnotfound = list(NULL))
  on.exit({ list2env(was, envir = .god); .god$inside <- FALSE })
  .god$inside <- TRUE
  step <- tryCatch(god_put_right(asked$verb, asked$pipeline, god_given(given), asked$here), error = function(e) NULL)
  if (is.null(step) || nchar(before) + nchar(step$line) > 160L) return(NULL)
  sprintf(". Let god make what stands inside it, and R the rest: %s, then %s", god_coded(sprintf("made <- collect(%s |> %s)", before, step$line)),
          god_coded(sprintf("%s <- %s", god_shown(made), god_shown(rest))))
}

# **What is said of a function of R's that reads the table's columns, and that the grammar has no word for** (2026-12-27): R works it out on
# the table itself, before the pipeline. Its reader was told the grammar's fifty words. NULL where R has no such function either, so the words
# are all there is to say.
god_on_the_table <- function(e, op, asked) {
  if (!is.symbol(e[[1L]]) || op %in% getNamespaceExports("god") || !exists(op, envir = asked$here, mode = "function")) return(NULL)
  read <- unique(god_names_read(e))
  none <- "god runs no function of R's in a pipeline"
  # A word that R itself does not know, as `round_to`, cannot stand in a line for the table.
  ours <- any(vapply(setdiff(all.names(e), all.vars(e)), function(word) {
    held <- get0(word, envir = asked$here, mode = "function")
    is.null(held) || identical(environment(held), asNamespace("god"))
  }, NA))
  grouped <- any(c("by", ".by") %in% names(.god$call))
  if (ours || grouped || identical(asked$verb, "summarize")) {
    told <- god_first_then_r(e, asked, ours)
    return(paste0(none, if (is.null(told)) ". `collect` makes the table, and R's own functions take it from there" else told))
  }
  if (!asked$verb %in% c("add", "keep") || any(c("by", ".by") %in% names(.god$call)) || !any(read %in% god_columns_now(asked)) ||
      !all(read %in% c(god_columns_now(asked), asked$made) | vapply(read, function(name) !is.null(god_held(name, asked$here)), NA))) {
    return(sprintf("%s. `collect` makes the table, and R's own functions take it from there", none))
  }
  steps <- length(.subset2(asked$pipeline, "steps"))
  source <- .subset2(asked$pipeline, "source")
  table <- if (steps) "made" else if (god_is_a_table(god_held(source, asked$here))) source else "your_data"
  # The part of the call that no other function stands around, and the name of the column it makes.
  given <- as.list(.god$call)[-(1:2)]
  whole <- vapply(given, identical, NA, e)
  name <- if (identical(asked$verb, "add") && any(whole) && !is.null(names(given)) && nzchar(names(given)[whole][[1L]])) names(given)[whole][[1L]] else "answer"
  put <- e
  for (column in intersect(read, god_columns_now(asked))) put <- god_swapped(put, as.name(column), call("$", as.name(table), as.name(column)))
  line <- god_coded(sprintf("%s <- %s", god_shown(call("$", as.name(table), as.name(name))), god_shown(put)))
  after <- if (identical(name, "answer")) sprintf(", then %s", god_mended(e, quote(answer), "`answer` in its place")) else ""
  if (steps) {
    sprintf("%s. Let `collect` make the table of the steps before this one, `made`, and R the column: %s%s", none, line, after)
  } else {
    sprintf("%s, so let R make the column on the table first: %s%s", none, line, after)
  }
}

# Whether what day or time it is stands anywhere in an expression.
god_asks_the_clock <- function(e) {
  if (!is.call(e)) return(FALSE)
  if (length(e) == 1L && god_called(e) %in% c("Sys.Date", "Sys.time", "today", "now")) return(TRUE)
  any(vapply(as.list(e)[-1L], god_asks_the_clock, logical(1)))
}

# What is said of a call that R is to answer before the pipeline.
god_first_by_r <- function(e) {
  shown <- god_shown(e)
  sprintf("god runs no function of R's in a pipeline, so let R answer `%s` first and use the name: answer <- %s, then %s",
          shown, shown, god_mended(e, quote(answer), "`answer` in its place"))
}

god_answered_first <- function(e) god_stop(god_first_by_r(e), call. = FALSE)

# An expression as its reader wrote it, on one line. R writes `a/b` for a division and puts a space
# round every other sign.
god_shown <- function(e) {
  text <- paste(trimws(deparse(e, width.cutoff = 500L)), collapse = " ")
  if (!grepl("/", text, fixed = TRUE) || nchar(text) != nchar(text, "bytes")) return(text)
  parts <- tryCatch(utils::getParseData(parse(text = text, keep.source = TRUE)), error = function(error) NULL)
  for (at in base::sort(parts$col1[parts$token == "'/'"], decreasing = TRUE)) {
    text <- paste0(substr(text, 1L, at - 1L), " / ", substring(text, at + 1L))
  }
  text
}

# The reader's own call with a part of it put right, for the example in a refusal: `keep(price >
# answer)`. `otherwise` where the part is not in it, or the call is too long to be read.
god_mended <- function(part, put, otherwise = god_coded(god_shown(put))) {
  call <- god_swapped(.god$call, part, put)
  if (identical(call, .god$call)) otherwise else god_call_shown(call, otherwise)
}

# An expression with every `part` of it replaced.
god_swapped <- function(e, part, put) {
  if (identical(e, part)) return(put)
  if (!is.call(e)) return(e)
  for (i in seq_along(e)) {
    if (identical(e[[i]], quote(expr = )) || is.null(e[[i]])) next
    e[[i]] <- god_swapped(e[[i]], part, put)
  }
  e
}

# A verb's call without its table, which the pipe gives.
god_call_shown <- function(call, otherwise) {
  if (!is.call(call) || length(call) < 3L || !(is.null(names(call)) || names(call)[[2L]] %in% c("", ".data"))) return(otherwise)
  shown <- god_shown(call[-2L])
  if (nchar(shown) <= 120L) god_coded(shown) else otherwise
}

# A piece of code in a message. One with a backtick of its own, `` pick(`Price (EUR)`) ``, stands between two.
god_coded <- function(code) if (grepl("`", code, fixed = TRUE)) sprintf("`` %s ``", code) else sprintf("`%s`", code)

# What a name holds where the pipeline was written, or NULL where it holds
# nothing to read. `T`, `F` and `pi` are the three values base R names.
#
# **Asking never stops the refusal it is asked for** (2026-12-09): a missing
# argument, a promise whose code fails and an active binding whose function
# fails each raised R's own error in place of god's, and an active binding ran
# its function. A binding of that kind is not asked.
god_held <- function(name, here) {
  for (scope in god_scopes(here)) {
    if (!exists(name, envir = scope, inherits = FALSE)) next
    if (bindingIsActive(name, scope)) return(NULL)
    return(tryCatch(get(name, envir = scope, inherits = FALSE), error = function(e) NULL))
  }
  if (name %in% c("T", "F", "pi")) get(name, envir = baseenv()) else NULL
}

# A held value as the sentence can take it, or what to do about one it cannot. `e` is the name or
# the piece that holds it.
god_held_value <- function(held, e, asked) {
  name <- god_shown(e)
  if (is.factor(held)) held <- as.character(held)
  if (!length(held)) {
    god_stop(sprintf("`%s` holds no values in your session, so there is nothing to put into the sentence", name), call. = FALSE)
  }
  if (inherits(held, "integer64")) {
    if (!requireNamespace("bit64", quietly = TRUE)) {
      god_stop(sprintf("`%s` holds bit64's whole numbers, and bit64 is not installed to read them", name), call. = FALSE)
    }
    whole <- as.double(bit64::as.character.integer64(held))
    if (any(bit64::as.integer64(whole) != held, na.rm = TRUE)) {
      god_stop(sprintf("`%s` holds a whole number too large for a sentence to hold exactly. Compare it as text, or put it on the table in R first", name), call. = FALSE)
    }
    held <- whole
  }
  if (is.object(held) && !inherits(held, c("Date", "POSIXct"))) {
    god_stop(sprintf(
      "`%s` holds a value of R's class `%s`, and a sentence takes a number, a text value, a date, or yes or no. Convert it in R first",
      name, class(held)[[1L]]), call. = FALSE)
  }
  if (length(held) > 1L && !asked$set) god_several_values(e, length(held), asked)
  if (inherits(held, c("Date", "POSIXct"))) unname(held) else as.vector(unname(held))
}

# What to do about several values where a sentence takes one, with the reader's own column in it.
#
# **Each way of meaning it has its own line** (2026-12-26). Every one of them was told
# `keep(is_in(region, limits))`, whatever stood beside it, in a table with no `region`.
god_several_values <- function(e, many, asked) {
  if (!is.null(asked$outer)) god_answered_first(asked$outer)
  shown <- god_shown(e)
  beside <- asked$beside
  equal <- !is.null(beside) && beside$op %in% c("==", "!=")
  theirs <- god_column_of(e, asked$here)
  if (!is.null(theirs)) {
    god_stop(sprintf(
      "`%s` is a whole column of another table, and this place takes one value%s", shown,
      if (equal) god_set_advice(god_ungroup(beside$other), e, identical(beside$op, "!=")) else god_read_beside(e, theirs, asked)
    ), call. = FALSE)
  }
  # `1:3` and `c(3, 5)` are written here and not held.
  written <- is.call(e) && god_called(e) %in% c(":", "c")
  god_stop(sprintf(
    if (written) "`%s` is %d values, and this place takes one. %s" else "`%s` holds %d values in your session, and this place takes one. %s",
    shown, many,
    if (equal) {
      asks <- as.call(c(list(as.name("is_in"), god_ungroup(beside$other)), if (god_called_c(e)) as.list(e)[-1L] else list(e)))
      sprintf("Whether a value is one of them is `is_in`: %s",
              god_mended(beside$written, if (identical(beside$op, "!=")) call("!", asks) else asks))
    } else if (asked$verb %in% c("add", "fill_missing") && is.null(beside)) {
      "To add a column of them, put it on the table in R before the pipeline"
    } else if (written) {
      "Write one of them"
    } else {
      sprintf("Take one of them, as `%s` does", god_shown(call("[", e, 1)))
    }), call. = FALSE)
}

god_called_c <- function(e) is.call(e) && identical(god_called(e), "c")

# How a column of another table is read beside each row: the `join`, by the columns that both have,
# and the reader's own step after it.
god_read_beside <- function(e, theirs, asked) {
  now <- god_columns_now(asked)
  names <- names(god_columns(god_held(theirs$table, asked$here)))
  by <- vapply(setdiff(intersect(now, names), theirs$column), god_r_name, "")
  join <- sprintf("join(%s, by = %s)", god_r_name(theirs$table),
                  if (!length(by)) "..." else if (length(by) == 1L) by else sprintf("c(%s)", paste(by, collapse = ", ")))
  after <- if (length(by) && !theirs$column %in% now) god_mended(e, as.name(theirs$column), "")
  # `add(level = vip$level)` is done by the `join` alone.
  after <- if (length(after) && nzchar(after) && !grepl(sprintf("^`[a-z_]+\\(%s = %s\\)`$", theirs$column, theirs$column), after)) after else ""
  sprintf(". To read it beside each row, join that table first%s: `|> %s%s", if (length(by)) "" else ", by the column that both have",
          join, if (nzchar(after)) paste0(" |> ", substring(after, 2L)) else "`")
}

# The columns the table has at the step being written, asked of the engine once
# a verb and only where there is a step to have changed them.
god_columns_now <- function(asked) {
  if (is.null(asked$columns)) {
    pipeline <- asked$pipeline
    tables <- .subset2(pipeline, "tables")
    source <- .subset2(pipeline, "source")
    asked$columns <- if (!length(.subset2(pipeline, "steps"))) {
      names(tables[[source]])
    } else {
      # A pipeline that does not check stops at `collect`, with the engine's
      # own words about the step that is wrong.
      out <- tryCatch(god_call(c(columns_args(tables, source), "--names"), god_written(pipeline)),
                      error = function(e) "")
      names <- strsplit(out, "\n", fixed = TRUE)[[1L]]
      gsub("%25", "%", gsub("%0A", "\n", gsub("%0D", "\r", names, fixed = TRUE), fixed = TRUE), fixed = TRUE)
    }
  }
  asked$columns
}

# `!` is the one operator where the grammar has a better word than a wrapper.
#
# -- a column that a text names ------------------------------------------------
#
# `.data[[wanted]]`, `!!sym(wanted)`, `get(wanted)` and `{{ wanted }}` are how a function is written round another package's verbs, because a
# bare name in one is a column. It is a column here too, and no word of the grammar takes its name from a value. R's own `bquote` puts the
# name into the pipeline as it is built, and the line that is told has it in the reader's own step (2026-12-27).

# A call without rlang's `!!` in front of it.
god_unmarked <- function(e) {
  e <- god_ungroup(e)
  while (is.call(e) && identical(god_called(e), "!") && length(e) == 2L) e <- god_ungroup(e[[2L]])
  e
}

# What a call names one column by: the text in `sym("price")` and `.data[["price"]]`, or the name that holds one, in `get(wanted)`. NULL for
# any other call.
god_column_named_by <- function(e) {
  e <- god_unprefixed(god_unmarked(e))
  if (!is.call(e)) return(NULL)
  op <- god_called(e)
  by <- if (op %in% c("sym", "ensym", "as.name", "as.symbol", "get") && length(e) == 2L) e[[2L]]
        else if (identical(op, "[[") && length(e) == 3L && identical(e[[2L]], quote(.data))) e[[3L]]
  if (is.symbol(by) || (is.character(by) && length(by) == 1L)) by
}

# What rlang's `!!!syms(wanted)` names several columns by, or NULL.
god_columns_named_by <- function(e) {
  e <- god_unprefixed(god_unmarked(e))
  if (is.call(e) && identical(god_called(e), "syms") && length(e) == 2L) e[[2L]]
}

# The argument in `{{ column }}`, or NULL.
god_embraced <- function(e) {
  if (!is.call(e) || !identical(god_called(e), "{") || length(e) != 2L || !is.call(e[[2L]]) || !identical(god_called(e[[2L]]), "{")) return(NULL)
  if (length(e[[2L]]) == 2L && is.symbol(e[[2L]][[2L]])) e[[2L]][[2L]]
}

# The column that a call names today: what the text says, what the name holds, or what the caller of the reader's function wrote, in
# `f <- function(table, column) table |> sort({{ column }})` and `f(sales, price)`. NULL where it is no column of the table at this step.
god_column_it_names <- function(e, asked) {
  if (!is.call(e) || is.null(asked)) return(NULL)
  handed <- god_embraced(e)
  by <- if (is.null(handed)) god_column_named_by(e)
  named <- if (!is.null(handed)) {
    given <- tryCatch(eval(call("substitute", handed), asked$here), error = function(error) NULL)
    if (is.symbol(given) && !identical(given, handed)) as.character(given)
  } else if (is.symbol(by)) {
    god_held(as.character(by), asked$here)
  } else {
    by
  }
  if (is.character(named) && length(named) == 1L && named %in% god_columns_now(asked)) named
}

# Whether such a call stands anywhere in an expression.
god_names_one_inside <- function(e, asked) {
  if (!is.call(e)) return(FALSE)
  if (!is.null(god_column_it_names(e, asked))) return(TRUE)
  any(vapply(seq_along(e)[-1L], function(i) !identical(e[[i]], quote(expr = )) && god_names_one_inside(e[[i]], asked), NA))
}

# What is said of one. `part` is what goes when the name takes its place: the call, with rlang's two marks and with what they stand before
# in R's reading, `!!sym("price") > 5`.
god_told_how_named <- function(part, asked) {
  handed <- god_embraced(part)
  inside <- if (is.null(handed)) god_unmarked(part) else part
  named <- inside
  while (is.null(handed) && is.call(named) && length(named) == 3L && is.null(god_column_named_by(named))) named <- named[[2L]]
  shown <- if (is.null(handed)) paste0(if (!identical(inside, god_ungroup(part))) "!!", god_shown(named)) else sprintf("{{ %s }}", as.character(handed))
  line <- function(column, otherwise) god_mended(part, god_swapped(inside, named, column), otherwise)
  text <- if (is.null(handed)) god_column_named_by(named)
  if (is.character(text)) {
    return(sprintf("`%s` names a column by a text. A bare name is always a column here: %s", shown, line(as.name(text), god_coded(god_r_name(text)))))
  }
  built <- call(".", if (is.null(handed)) call("as.name", text) else call("substitute", handed))
  step <- gsub("^`+ ?| ?`+$", "", line(built, sprintf("sort(%s)", god_shown(built))))
  before <- paste0(.subset2(asked$pipeline, "source"), if (length(.subset2(asked$pipeline, "steps"))) " |> ...")
  sprintf("`%s` is the column whose name %s. god has no word for that, so put the name into the pipeline as you build it: %s", shown,
          if (is.null(handed)) sprintf("`%s` holds", as.character(text)) else "the caller writes there", god_coded(sprintf("eval(bquote(%s |> %s))", before, step)))
}

# `!is_missing(x)` and `!is_in(x, y)` have their own spellings — `is not missing`
# and `is not in` — and reaching them here rather than emitting `not (… is missing)`
# matters because it is what a person would have written by hand.
god_negate <- function(inner) {
  # **`!!` is rlang's, and was read as two `not`s** (2026-12-05), so
  # `revenue > !!limit` asked for a column called `limit`. A bare name does
  # what `!!` is for, so that is what it is told.
  #
  # **Asked before the parentheses are looked through** (2026-12-06). It was
  # asked after, so `!(!flag)`, a double negation R's tree keeps a `(` node in,
  # was refused as `!!flag`. Only two `!` with nothing between them are rlang's.
  if (is.call(inner) && identical(inner[[1L]], as.name("!")) && length(inner) == 2L) {
    held <- god_ungroup(inner[[2L]])
    while (is.call(held) && identical(as.character(held[[1L]]), "!")) held <- god_ungroup(held[[2L]])
    written <- paste(deparse(held), collapse = " ")
    # `!!limit > revenue` is one `!!` over the whole comparison in R's tree, and
    # the name it was written before is the first in it.
    while (is.call(held) && length(held) == 3L) held <- held[[2L]]
    name <- paste(deparse(held), collapse = " ")
    god_stop(
      sprintf(
        paste0(
          "`!!%s` is rlang's way to put a value into an expression, and god reads `!` as `not`, ",
          "so this reads as `not not %s`. A bare name does it here, so write `%s` with no `!!`"
        ),
        written, written, name
      ),
      call. = FALSE
    )
  }

  # `!(x %in% y)` is how anyone would write it, and the parentheses are a node in
  # R's tree rather than punctuation. Looking through them is what lets the
  # spelling below be reached by the sentence people actually type.
  inner <- god_ungroup(inner)

  if (is.call(inner)) {
    op <- as.character(inner[[1L]])
    args <- as.list(inner)[-1L]

    if (op %in% c("is_missing", "is.na") && length(args) == 1L) {
      if (identical(op, "is_missing")) args <- god_match_arguments(op, args)
      return(sprintf("(%s is not missing)", god_expr(args[[1L]])))
    }
    if (identical(op, "is_in")) args <- as.list(god_as_membership(inner))[-1L]
    if (op %in% c("is_in", "%in%") && length(args) == 2L) {
      return(god_membership(args[[1L]], args[[2L]], negated = TRUE))
    }
  }
  sprintf("(not %s)", god_expr(inner))
}

# **A set taken from another table is that table's word, `matching`**
# (2026-12-09). `region %in% other$region` is how dplyr keeps the rows with a
# partner, and a whole table handed here is the same wish. Both were told to
# write the values out, which is the wrong way round for a column of another
# table, so the hint takes the place of that advice. It names the table when
# it was written by name, and the key when the column is. A bare name is looked up only from inside `keep`, which
# is the one verb that holds the scope it was asked from.
# Whether a name holds a table, in `keep`'s asking scope.
god_holds_table <- function(name) {
  !is.null(.god$asking) && god_is_a_table(god_held(as.character(name), .god$asking))
}

god_set_advice <- function(left, right, negated = FALSE) {
  # An expression on the left is no key `matching` can take, so the key is
  # left as dots, as Python leaves it, rather than a word that reads as a column.
  key <- if (is.symbol(left)) as.character(left) else "..."
  other <- "other"
  # **Only a name that holds a table is told `matching`** (2026-12-09, found
  # by a review): `cfg$regions` of a list, or `input$choices` of an
  # environment, is a set of values, and was sent to a verb that takes tables.
  if (is.call(right) && length(right) == 3L &&
      (identical(right[[1L]], as.name("$")) || identical(right[[1L]], as.name("[["))) &&
      is.symbol(right[[2L]]) && god_holds_table(right[[2L]])) {
    other <- as.character(right[[2L]])
    # A column named by a variable, `stocked[[wanted]]`, is not named here:
    # the variable's own name is not the column's.
    theirs <- right[[3L]]
    theirs <- if (identical(right[[1L]], as.name("$")) && is.symbol(theirs)) as.character(theirs)
              else if (is.character(theirs) && length(theirs) == 1L) theirs else NULL
    if (!is.null(theirs) && !identical(theirs, key) && is.symbol(left)) key <- paste(key, "==", theirs)
  } else if (is.symbol(right) && god_holds_table(right)) {
    # A name is read in `keep`'s asking scope only to say this, never to write
    # its values into the sentence.
    other <- as.character(right)
  } else if (!god_is_frame(right)) {
    return(sprintf(". Write them out, is_in(%s, \"West\", \"East\"), or name a vector your session holds",
                   if (is.symbol(left)) god_r_name(as.character(left)) else "region"))
  }
  sprintf(". To keep the rows that have %s partner in another table, write keep(%smatching(%s, by = %s))%s",
          if (negated) "no" else "a", if (negated) "!" else "", other, key,
          if (is.symbol(left)) "" else ", with the key column where the dots are")
}

god_membership <- function(left, right, negated, subject = god_expr(left)) {
  right <- god_ungroup(right)

  set <- if (is.call(right) && identical(as.character(right[[1L]]), "c")) {
    as.list(right)[-1L]
  } else if (is.call(right) || is.symbol(right)) {
    # A name that is still a name here is a column, or nothing at all: one the
    # session holds has been replaced by its values.
    # `"fog" %in% sky` asks whether any row has it (2026-12-28), and the engine has the words for that.
    if (is.symbol(right) && is.atomic(left) && length(left) == 1L && !is.na(left)) {
      # `%in%` answers for a missing value too, and the answer is a no.
      return(sprintf("(%sany(%s is %s, na.rm = yes))", if (negated) "not " else "", god_expr(right), god_expr(left)))
    }
    god_stop(
      sprintf(
        "god cannot read `%s` as a set of values%s",
        paste(deparse(right), collapse = " "), god_set_advice(left, right, negated)
      ),
      call. = FALSE
    )
  } else if (god_is_frame(right)) {
    # **A table built into the condition is named, as its name is** (round
    # 16): `bquote(region %in% .(sales))` hands the table itself, whose
    # columns were read as the set, and the first was told "god expected one
    # text value here, not several", naming nothing.
    god_stop(
      sprintf("god cannot read %s as a set of values%s",
              god_handed(right), god_set_advice(left, right, negated)),
      call. = FALSE
    )
  } else {
    # A literal vector, which is what `c("West", "East")` becomes if R evaluated
    # it before this saw it.
    as.list(right)
  }
  # `c("West", more)` holds one value and then however many `more` holds.
  set <- unlist(lapply(set, function(x) if (is.atomic(x)) as.list(x) else list(x)), recursive = FALSE)

  sprintf(
    "(%s is %sin {%s})",
    subject,
    if (negated) "not " else "",
    paste(vapply(set, god_expr, character(1)), collapse = ", ")
  )
}

# A function's argument, without the parentheses its operator put round it.
#
# **`round_below(revenue / 7)` was written `round_below(([revenue] / 7))`**
# (2026-12-05): an operator writes itself in parentheses, so it reads right
# beside another, and a function's own parentheses already hold it. A pair is
# taken off only where it is the whole of what was written.
#
# **Any outer pair that holds the whole of it, as Python's `_bare` takes off**
# (2026-12-06). Only a listed set of operators lost theirs, so the text tests
# kept a pair Python's half drops: `when(starts_with(product, "W"), 1, ...)`
# wrote `when(([product] starts with "W"), ...)` in R and `when([product] starts
# "W", ...)` in Python, and so did `endsWith`, `grepl(fixed = TRUE)` and a
# quantifier.
god_argument <- function(e) {
  written <- god_expr(e)
  # Asked before anything holds `e`: an empty argument, `x[i, ]`'s, cannot be
  # held in a variable without R refusing to read it back.
  if (!is.call(e)) return(written)
  # A quantifier is written in its pair where R builds it, and where Python
  # uses it (`_grouped`), so in a function's argument Python's text has none.
  inner <- god_ungroup(e)
  if (is.call(inner) && is.symbol(inner[[1L]]) &&
      as.character(inner[[1L]]) %in% c("where_any", "where_every")) {
    written <- substr(written, 2L, nchar(written) - 1L)
  }
  god_bare(written)
}

# `text` without its outer pair of parentheses, where one pair encloses the
# whole of it: `([a] - [b]) / ([c] - [d])` keeps both of its pairs. A
# quantifier keeps its pair, since `any ... as ...` runs on to the end of what
# holds it. Brackets and text values are read past, as a name or a text value
# may hold a parenthesis. Python's `_bare`, step for step, so the two write one
# sentence.
god_bare <- function(text) {
  if (!(startsWith(text, "(") && endsWith(text, ")"))) return(text)
  chars <- strsplit(text, "", fixed = TRUE)[[1L]]
  depth <- 0L
  quoted <- FALSE
  bracket <- FALSE
  for (k in seq_along(chars)) {
    ch <- chars[[k]]
    if (quoted) {
      quoted <- ch != "\""
    } else if (ch == "\"") {
      quoted <- TRUE
    } else if (bracket) {
      bracket <- ch != "]"
    } else if (ch == "[") {
      bracket <- TRUE
    } else if (ch == "(") {
      depth <- depth + 1L
    } else if (ch == ")") {
      depth <- depth - 1L
      if (depth == 0L) {
        inner <- substr(text, 2L, nchar(text) - 1L)
        if (k != length(chars) || startsWith(inner, "any ") || startsWith(inner, "every ")) {
          return(text)
        }
        return(inner)
      }
    }
  }
  text
}

# Look through the parentheses a caller wrote.
#
# They are a node in R's syntax tree, not punctuation, so a rule that matches on
# the shape of an expression has to see past them or it silently stops applying
# the moment someone adds a pair.
god_ungroup <- function(e) {
  while (is.call(e) && identical(as.character(e[[1L]]), "(")) {
    e <- e[[2L]]
  }
  e
}

# Inside brackets it is a column, always (§2.3).
god_column <- function(name) sprintf("[%s]", god_piece(name))

# A name as one piece of a bracket. A bare piece is trimmed, ends at `,` or
# `]`, and is a quoted name when it begins with `"`, so a name that meets any
# of those is written in quotes: `["price (USD, net)"]` (§2.3). The engine's
# own printer follows the same rule, so the two write one sentence.
#
# **Trimmed of what the engine trims**, which is Unicode's whitespace and not
# only ASCII's: `trimws` reads `\s` as ASCII alone, so a name ending in a
# no-break space went out bare, and the engine trimmed it to another column
# (2026-12-08, found by a review).
god_piece <- function(name) {
  needs <- god_spaced_at_an_end(name) |
    grepl("[],[]", name) | startsWith(name, "\"")
  ifelse(needs, sprintf("\"%s\"", name), name)
}

# Whether a name begins or ends with a character the engine trims. Read as
# code points rather than by a pattern: PCRE refuses a code point past 255 in a
# string R has not marked as UTF-8, and most names are not marked.
god_spaced_at_an_end <- function(name) {
  vapply(enc2utf8(name), function(one) {
    codes <- utf8ToInt(one)
    n <- length(codes)
    n > 0L && !anyNA(codes) && (codes[[1L]] %in% god_whitespace || codes[[n]] %in% god_whitespace)
  }, logical(1), USE.NAMES = FALSE)
}

# The characters Rust's `char::is_whitespace` answers yes to, which is what the
# engine trims a bracket's piece of.
god_whitespace <- c(9:13, 32L, 0x85L, 0xA0L, 0x1680L, 0x2000:0x200A, 0x2028L, 0x2029L,
                    0x202FL, 0x205FL, 0x3000L)

god_text <- function(value) {
  if (length(value) != 1L) {
    god_stop("god expected one text value here, not several", call. = FALSE)
  }
  # The grammar closes a text value at the first `"` and has no escape, so a
  # value containing one cannot be written at all. Refusing here names the
  # problem; passing it through would produce a sentence that ends somewhere
  # the caller did not intend.
  if (grepl('"', value, fixed = TRUE)) {
    god_stop(
      "a text value cannot hold a double quote, because the grammar ends a text value at the first one and has no escape. Replace the double quote in R before the pipeline",
      call. = FALSE
    )
  }
  sprintf('"%s"', value)
}

god_date <- function(value) {
  if (length(value) != 1L) {
    god_stop("god expected one date here, not several", call. = FALSE)
  }
  if (is.na(value)) {
    return("missing")
  }
  sprintf('to_date("%s")', format(value, "%Y-%m-%d"))
}

# **A date and a time is written in UTC** (2026-12-22), because that is where
# DuckDB's driver puts every `POSIXct` column it is handed. The same moment
# written on another clock would be compared as a different one. Its `Z` says so, to
# the engine and to whoever reads the sentence.
god_datetime <- function(value) {
  if (length(value) != 1L) {
    god_stop("god expected one date here, not several", call. = FALSE)
  }
  value <- as.POSIXct(value)
  # To the millionth of a second, which is as far as the engine keeps, and
  # rounded, since R holds a time as a fraction and `%OS6` cuts it short.
  whole <- floor(as.numeric(value))
  part <- round((as.numeric(value) - whole) * 1e6)
  if (part >= 1e6) {
    whole <- whole + 1
    part <- 0
  }
  written <- format(as.POSIXct(whole, origin = "1970-01-01", tz = "UTC"), "%Y-%m-%d %H:%M:%S", tz = "UTC")
  if (part > 0) {
    written <- paste0(written, sub("0+$", "", sprintf(".%06d", as.integer(part))))
  }
  sprintf('to_datetime("%sZ")', written)
}

god_number <- function(value) {
  if (length(value) != 1L) {
    god_stop("god expected one number here, not several", call. = FALSE)
  }
  if (is.na(value)) {
    return("missing")
  }
  if (!is.finite(value)) {
    god_stop(sprintf("god cannot write `%s` as a number", value), call. = FALSE)
  }
  # **Plain digits, and never fewer than the number holds.** The grammar reads
  # digits and at most one point, so `1e+05` is not a number to it. This used
  # `format()`, which keeps seven significant digits unless told otherwise and
  # follows `options(OutDec)`: `amount >= 123456.78` went out as
  # `>= 123456.8` and returned other rows than the same sentence in Python.
  #
  # A whole number is written whole, so a sixteen-digit identifier is not
  # rounded. Anything else gets fifteen significant digits when R reads them
  # back as the same number, which every decimal a person types does, and
  # otherwise the seventeen that reproduce any double: `0.1 + 0.2` goes out as
  # `0.30000000000000004`. Python's twin applies the same rule, so the two
  # languages write one sentence.
  #
  # **No check after it, because none can fail** (round 15): `%.0f` writes a
  # finite whole number in digits, and `god_decimal` builds every other one
  # from digits and a point, so a refusal of what they wrote was one no
  # reader could reach. Infinity and `NA` are told above.
  #
  # **A whole number past the engine's whole numbers is written as a decimal**
  # (round 16). The engine reads digits with no point as a whole number, and
  # one from 2^63 up is too large to read, so `revenue > 1e19` was refused in
  # twenty digits the reader never wrote, while Python writes its float `1e19`
  # with `.0` and answered. Below that R's digits stay bare: R's `100` is the
  # reader's `100`, which Python writes bare too.
  if (value == 0) {
    "0"
  } else if (value == trunc(value)) {
    if (abs(value) >= 2^63) sprintf("%.0f.0", value) else sprintf("%.0f", value)
  } else {
    short <- god_decimal(value, 15L)
    if (as.numeric(short) == value) short else god_decimal(value, 17L)
  }
}

# A double in plain digits with `digits` significant figures. Built from C's
# correctly rounded `%e` rather than from `format()`, so neither
# `options(digits)` nor `options(OutDec)` can reach it, and with the same steps
# as Python's twin, so the two write the same digits.
god_decimal <- function(value, digits) {
  scientific <- sprintf("%.*e", digits - 1L, value)
  parts <- regmatches(scientific,
                      regexec("^(-?)([0-9])[.]([0-9]*)e([-+][0-9]+)$", scientific))[[1L]]
  figures <- paste0(parts[3L], parts[4L])
  point <- as.integer(parts[5L]) + 1L
  if (point < 1L) {
    figures <- paste0(strrep("0", 1L - point), figures)
    point <- 1L
  } else if (point > nchar(figures)) {
    figures <- paste0(figures, strrep("0", point - nchar(figures)))
  }
  fraction <- sub("0+$", "", substr(figures, point + 1L, nchar(figures)))
  paste0(parts[2L], substr(figures, 1L, point),
         if (nzchar(fraction)) paste0(".", fraction))
}

god_refuse_node <- function(e) {
  god_stop(
    sprintf("god does not know how to read %s in a pipeline%s", god_handed(e), god_handed_fix(e)),
    call. = FALSE
  )
}

# What the binding was handed, in a few words and never printed whole.
#
# **Round 14 found a table deparsed into a message**, 480 characters of
# `structure(list(...))` for seven rows, where `do.call` hands a verb the
# values themselves. A table is named as one, with a column of its own as the
# fix; a vector by its length; anything else as written, cut at 60.
god_handed <- function(e) {
  if (god_is_frame(e)) return("a whole table")
  if (is.atomic(e) && length(e) > 1L) return(sprintf("a vector of %d values", length(e)))
  if (is.list(e) && !is.call(e)) return(sprintf("a list of %d", length(e)))
  # Each of `deparse`'s lines trimmed, so a long expression it broke is the
  # reader's words with single spaces, not `!=      "Gizmo"` (round 16).
  written <- paste(trimws(deparse(e)), collapse = " ")
  if (nchar(written) > 60) written <- paste0(substr(written, 1, 57), "...")
  sprintf("`%s`", written)
}

# The fix for a whole table where a value goes: one of its columns, named bare.
god_handed_fix <- function(e) {
  if (!god_is_frame(e) || !length(names(e))) return("")
  sprintf(". A column of it is named bare, as `%s`", names(e)[[1L]])
}

# A bare name, where the grammar wants a column rather than an expression.
#
# `pick`, `by =` and `sort` take names and not values, so a caller writing
# `pick(revenue + cost)` is told what those positions accept rather than handed
# an error from further in.
god_name <- function(e, where, beside = FALSE) {
  if (is.symbol(e)) {
    return(god_piece(as.character(e)))
  }
  # **No step does it for a `where` here** (2026-12-27): `by = where(kind == "text")` was told to
  # make a column of the `where` first, which is refused too. tidyselect's `starts_with("q")` asks
  # the same, and `pick` has a line for it (`god_choosing`).
  if (is.call(e) && (identical(god_unprefixed(e)[[1L]], as.name("where")) ||
      (where %in% c("sort", "by", "rank") && nzchar(god_name_question(god_unprefixed(e)))))) {
    god_stop(sprintf("`%s` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`",
                     where), call. = FALSE)
  }
  if (is.character(e) && length(e) == 1L) {
    return(god_piece(e))
  }
  # `sort(orders$price)` is base R's way to name a column (2026-12-26).
  part <- if (!is.null(.god$here)) god_column_of(e, .god$here)
  if (!is.null(part)) {
    god_stop(sprintf("`%s` names a column, and %s is a whole column of values. Name the column alone: `%s`",
                     where, god_handed(e), god_r_name(part$column)), call. = FALSE)
  }
  if (!is.null(god_column_it_names(e, .god$now))) god_stop(god_told_how_named(e, .god$now), call. = FALSE)
  if (where %in% c("sort", "by") && !is.null(held <- god_word_for_names(e, .god$here))) {
    word <- god_shown(held$word)
    god_stop(sprintf("`%s` takes each column by its name, and %s stands for the ones that `%s` holds: %s. The text form can take them from `%s`: %s",
                     where, god_handed(e), word, paste(vapply(held$names, god_r_name, ""), collapse = ", "), word, god_names_in_text(word, where)), call. = FALSE)
  }
  # `by = year(day)`, as dplyr's `group_by(year(day))` reads one (2026-12-27).
  worked <- god_unprefixed(e)
  if (where %in% c("sort", "by", "rank") && is.call(worked) && !nzchar(god_choosing(e, where)) &&
      (god_called(worked) %in% c(names(god_arithmetic), names(god_comparisons)) || grepl("^[[:alpha:].]", god_called(worked)))) {
    # Another package's function is told its word where it stands, so no line with one is shown.
    called <- setdiff(all.names(worked), all.vars(worked))
    # A `when` without its `otherwise` is not a line to show.
    ours <- all(called %in% c(god_words, god_read_as_ours)) && !("when" %in% called && !grepl("otherwise", god_shown(worked), fixed = TRUE))
    god_stop(sprintf("`%s` names a column, and %s is a computed value. %s", where, god_handed(e), if (ours) {
      sprintf("Make it a column in a step before this one: add(key = %s), and then %s",
              god_shown(worked), if (identical(where, "by")) "by = key" else sprintf("%s(key)", where))
    } else {
      "Make it a column first with `add`, then name it here"
    }), call. = FALSE)
  }
  # **The verb was named twice**: `sort` names a column in sort. `where` is
  # already the verb, so saying it once is the whole fix.
  # A line for this part alone would leave out what stands beside it.
  way <- god_choosing(e, where)
  if (beside) way <- sub(": [a-z_]+[(].*$", "", way)
  god_stop(sprintf("`%s` names a column, and %s is not a column name%s", where, god_handed(e), way), call. = FALSE)
}

# Whether a key is worked out, `year(day)` or `price / cost`, and not named: the engine makes a column of it first.
god_is_computed <- function(e, where = "by") {
  e <- god_unprefixed(god_ungroup(e))
  # `-shop` takes a column away, and is no value.
  if (is.call(e) && god_called(e) %in% c("-", "!") && length(e) == 2L && !identical(where, "rank")) return(FALSE)
  is.call(e) && !identical(e[[1L]], as.name("where")) && !nzchar(god_name_question(e)) && !nzchar(god_choosing(e, where)) &&
    !identical(god_called(e), "all_but") && (is.null(.god$here) || is.null(god_column_of(e, .god$here)) && is.null(god_word_for_names(e, .god$here))) &&
    (god_called(e) %in% c(names(god_arithmetic), names(god_comparisons)) || grepl("^[[:alpha:].]", god_called(e)))
}

# A key as the engine reads it where one of them is worked out: `[shop]`, or `year([day])`.
god_key <- function(e, where) {
  if (god_is_computed(e, where)) return(god_argument(god_ungroup(e)))
  but <- god_every_one_but(e)
  if (length(but)) return(sprintf("all_but [%s]", paste(vapply(but, god_name, "", where = where), collapse = ", ")))
  sprintf("[%s]", god_name(e, where))
}

# The columns in `-shop`, `!shop` and `all_but(shop)`, which is every column but those where columns are chosen, and `by` chooses
# none. NULL for anything else.
god_every_one_but <- function(e) {
  e <- god_unprefixed(god_ungroup(e))
  if (!is.call(e) || !(god_called(e) %in% c("-", "!") && length(e) == 2L || identical(god_called(e), "all_but") && length(e) > 1L)) return(NULL)
  named <- as.list(e)[-1L]
  if (all(vapply(named, function(x) is.symbol(x) || is.character(x), NA))) named
}

# **How the grammar says what dplyr's column helpers say** (2026-12-22), for the
# verbs that take a list of columns.
#
# `pick(starts_with("q"))`, `pick(-cost)`, `lengthen(-id)`, `pick(c(a, b))` and
# `pick(a:b)` are how a dplyr reader chooses columns, and each was told only
# that it is not a column name. Empty where nothing is known to say.
god_choosing <- function(e, where) {
  e <- god_unprefixed(e)
  if (!is.call(e) || !is.symbol(e[[1L]])) return("")
  op <- as.character(e[[1L]])
  args <- as.list(e)[-1L]
  bare <- function(x) is.symbol(x) && nzchar(as.character(x))
  shown <- function(x) paste(deparse(x), collapse = " ")
  verb <- if (where %in% c("pick", "lengthen")) where else NULL

  if (op %in% c("desc", "descending") && length(args) == 1L) {
    return(sprintf(". Largest first is said where the rows are put in order: %s", god_ordered(shown(args[[1L]]), TRUE)))
  }
  # `c(a, b)`, and the same list behind a minus sign or a `!`.
  listed <- function(x) {
    if (bare(x)) return(shown(x))
    if (is.call(x) && identical(x[[1L]], as.name("c")) && length(x) > 1L &&
        all(vapply(as.list(x)[-1L], bare, logical(1)))) {
      return(paste(vapply(as.list(x)[-1L], shown, ""), collapse = ", "))
    }
    NULL
  }
  if (identical(op, "c") && !is.null(listed(e))) {
    return(sprintf(". The columns go in one after another, with no `c()`: %s(%s)", where, listed(e)))
  }
  if (op %in% c("-", "!") && length(args) == 1L) {
    if (is.null(verb)) return("")
    held <- god_ungroup(args[[1L]])
    if (!is.null(listed(held))) {
      return(sprintf(". god's word for every column but these is `all_but`: %s(all_but(%s))", verb, listed(held)))
    }
    asked <- god_name_question(held)
    if (nzchar(asked)) return(sprintf(". Ask it of the column's name: %s(where(!%s))", verb, asked))
    return("")
  }
  if (identical(op, ":") && length(args) == 2L) {
    return(". The grammar has no way to say \"from this column to that one\". Write each column")
  }
  if (is.null(verb)) return("")
  asked <- god_name_question(e)
  if (nzchar(asked)) return(sprintf(". Ask it of the column's name: %s(where(%s))", verb, asked))
  if (identical(op, "everything")) {
    return(if (identical(verb, "lengthen")) {
      ". Name the columns that become rows, or the ones that stay: lengthen(all_but(id))"
    } else {
      ". god's word for all the others is `all_but`: pick(region, all_but(region)) puts `region` first"
    })
  }
  if (identical(op, "matches")) {
    return(sprintf(". The grammar reads no patterns. A column's name is asked how it starts, how it ends or what it contains: %s(where(starts_with(name, \"q\")))", verb))
  }
  if (op %in% c("all_of", "any_of") && length(args) == 1L) {
    # `all_of(vars)` holds the names in a value of the reader's, and `where`
    # reads one there. A set written out is asked for the same way.
    return(sprintf(". Ask whether the column's name is one of them: %s(where(is_in(name, %s)))", verb, shown(args[[1L]])))
  }
  ""
}

# `dplyr::join_by(x)` as `join_by(x)`: a helper is the same one however its
# package is named.
god_unprefixed <- function(e) {
  if (is.call(e) && is.call(e[[1L]]) && as.character(e[[1L]][[1L]])[[1L]] %in% c("::", ":::")) e[[1L]] <- e[[1L]][[3L]]
  e
}

# The question about a column's name that dplyr's helper asks, as the grammar's
# word for it, or nothing where it is not one of the three.
god_name_question <- function(e) {
  if (!is.call(e) || !is.symbol(e[[1L]]) || length(e) != 2L || !is.character(e[[2L]]) || length(e[[2L]]) != 1L) {
    return("")
  }
  text <- paste(deparse(e[[2L]]), collapse = " ")
  switch(
    as.character(e[[1L]]),
    starts_with = sprintf("starts_with(name, %s)", text),
    ends_with = sprintf("ends_with(name, %s)", text),
    contains = sprintf("contains(name, %s)", text),
    ""
  )
}

# `rank(revenue)` and `rank(revenue, desc = TRUE)`.
#
# One column, and `desc` turns it round the way it turns a sort's, because a
# column in an ordering position is one idea however it is reached.
god_rank <- function(args) {
  # `desc` is given by name and never by place, as it is in `sort`.
  given <- names(args) %in% "desc"
  if (sum(given) > 1L) {
    god_stop("`rank` was given `desc` twice", call. = FALSE)
  }
  desc <- if (any(given)) args[[which(given)]] else FALSE
  theirs <- intersect(names(args), c("asc", "ascending", "increasing", "descending", "decreasing"))
  if (length(theirs)) {
    # `ascending = FALSE` is the largest first.
    down <- !identical(args[[theirs[[1L]]]], FALSE)
    if (theirs[[1L]] %in% c("asc", "ascending", "increasing")) down <- !down
    ranked <- args[!names(args) %in% theirs]
    ranked <- if (length(ranked) && is.symbol(ranked[[1L]])) god_r_name(as.character(ranked[[1L]])) else "revenue"
    god_stop(sprintf("`rank` takes no argument called `%s`. %s: %s", theirs[[1L]],
                     if (down) "Largest first is `desc`" else "Smallest first is what `rank` does with nothing said", god_ordered(ranked, down, "rank")), call. = FALSE)
  }
  keys <- god_match_arguments("rank", if (any(given)) args[!given] else args)
  if (length(keys) != 1L) {
    god_stop("`rank` ranks by one column: rank(revenue), or rank(revenue, desc = TRUE)", call. = FALSE)
  }
  god_no_marked_key(keys, "rank")
  if (god_is_computed(keys[[1L]], "rank")) {
    down <- isTRUE(desc) || identical(desc, quote(T)) || identical(god_ungroup(desc), god_ungroup(keys[[1L]]))
    return(sprintf("rank(%s%s)", god_argument(keys[[1L]]), if (down) " descending" else ""))
  }
  column <- god_name(keys[[1L]], "rank")
  sprintf("rank([%s]%s)", column, if (god_turned(desc, keys, "rank")) " descending" else "")
}

# -- which way an order runs --------------------------------------------------
#
# **The text form marks a column, `sort [region], [revenue] descending`, and R
# says it once beside them**, `sort(region, revenue, desc = revenue)`
# (2026-12-22). It was a function around the column until then, and
# `descending(revenue)` reads as something that works out a value. One column
# needs no name, so there it is `desc = TRUE`.

# `sort` or `rank` over these columns, as R writes it. `down` says which of them
# run largest first.
god_ordered <- function(columns, down, verb = "sort", missing = "last") {
  turned <- columns[down]
  desc <- if (!length(turned)) {
    character()
  } else if (length(columns) == 1L) {
    "desc = TRUE"
  } else if (length(turned) == 1L) {
    sprintf("desc = %s", turned)
  } else {
    sprintf("desc = c(%s)", paste(turned, collapse = ", "))
  }
  sprintf("%s(%s)", verb, paste(c(columns, desc, if (!identical(missing, "last")) "missing = \"first\""), collapse = ", "))
}

# A direction written on the column itself, as `desc(revenue)`,
# `descending(revenue)` or `-revenue`, is told the whole call to write.
god_no_marked_key <- function(keys, verb, missing = "last") {
  marks <- vapply(keys, function(key) {
    key <- god_unprefixed(key)
    if (!is.call(key) || length(key) != 2L || !is.symbol(key[[1L]])) return("")
    if (!is.symbol(key[[2L]]) && !is.character(key[[2L]])) return("")
    mark <- as.character(key[[1L]])
    if (mark %in% c("desc", "descending", "-", "asc", "ascending")) mark else ""
  }, "")
  if (!any(nzchar(marks))) return(invisible(NULL))
  said <- switch(
    marks[nzchar(marks)][[1L]],
    desc = "`desc` is an argument here and not a function",
    descending = "`descending` is the word of the text form",
    "a minus sign in front of a column does not turn the order round"
  )
  columns <- vapply(seq_along(keys), function(i) {
    key <- if (nzchar(marks[[i]])) god_unprefixed(keys[[i]])[[2L]] else keys[[i]]
    if (is.symbol(key) || is.character(key)) god_r_name(as.character(key)) else "..."
  }, "")
  # `asc(revenue)` is the way that nothing is said for.
  down <- nzchar(marks) & !marks %in% c("asc", "ascending")
  if (!any(down)) said <- sprintf("there is no `%s`", marks[nzchar(marks)][[1L]])
  god_stop(sprintf("`%s` names a column, and %s. %s: %s", verb, said,
                   if (any(down)) "Largest first is `desc`" else sprintf("Smallest first is what `%s` does with nothing said", verb), god_ordered(columns, down, verb, missing)), call. = FALSE)
}

# `arrange(across(c(shop, day)))` and `by = pick(shop, day)`, dplyr's ways to hand over several columns, told the columns alone.
#
# **`sort(across(c(shop, day)))` was told to make a column of the `across` first** (2026-12-27), and no column is made of one.
god_no_chooser <- function(keys, where, desc = FALSE, missing = "last") {
  # The columns of one key, and whether they run largest first: `across(c(shop, day), desc)`.
  read <- function(key) {
    key <- god_unprefixed(god_ungroup(key))
    if (is.symbol(key) || (is.character(key) && length(key) == 1L)) return(list(columns = as.character(key), down = FALSE))
    if (!is.call(key) || !god_called(key) %in% c("across", "pick")) return(NULL)
    inside <- unname(as.list(key)[-1L])
    down <- length(inside) == 2L && identical(god_called(key), "across") && identical(inside[[2L]], as.name("desc"))
    if (down) inside <- inside[1L]
    columns <- unlist(lapply(inside, function(x) if (is.call(x <- god_ungroup(x)) && identical(god_called(x), "c")) as.list(x)[-1L] else list(x)))
    if (length(columns) && all(vapply(columns, function(x) is.symbol(x) || is.character(x), NA))) list(columns = vapply(columns, as.character, ""), down = down)
  }
  called <- vapply(keys, function(key) if (is.call(key <- god_unprefixed(god_ungroup(key)))) god_called(key) else "", "")
  word <- called[called %in% c("across", "pick")]
  each <- lapply(unname(keys), read)
  # `across(starts_with("q"))`: no step does it for a question here.
  asks <- vapply(keys, function(key) {
    key <- god_unprefixed(god_ungroup(key))
    is.call(key) && god_called(key) %in% c("across", "pick") && length(key) > 1L && is.call(key[[2L]]) && !god_called(key[[2L]]) %in% c("c", "(", "all_of", "any_of")
  }, NA)
  if (any(asks)) {
    god_stop(sprintf("`%s` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`",
                     where), call. = FALSE)
  }
  if (!length(word) || any(vapply(each, is.null, NA)) || !identical(desc, FALSE)) return(invisible(NULL))
  columns <- vapply(unlist(lapply(each, `[[`, "columns")), god_r_name, "", USE.NAMES = FALSE)
  down <- unlist(lapply(each, function(k) rep(k$down, length(k$columns))))
  god_stop(if (identical(where, "by")) {
    sprintf("`by` takes its columns by their names, and needs no `%s`: by = %s", word[[1L]],
            if (length(columns) == 1L) columns else sprintf("c(%s)", paste(columns, collapse = ", ")))
  } else {
    sprintf("`%s` takes its columns by their names, one after another, and needs no `%s`: %s", where, word[[1L]], god_ordered(columns, down, where, missing))
  }, call. = FALSE)
}

# The keys of a `sort` one by one, where some are worked out, stand in a `c()` or have `desc()` around a value, and which of
# them run largest first. NULL where each is a column's name, or `desc` says something else.
god_keys_apart <- function(keys, desc) {
  desc <- god_ungroup(desc)
  each <- list()
  for (key in keys) {
    key <- god_unprefixed(god_ungroup(key))
    inside <- if (is.call(key) && identical(god_called(key), "c") && is.null(names(key))) as.list(key)[-1L]
    each <- c(each, if (length(inside)) lapply(inside, function(e) list(key = e, listed = TRUE)) else list(list(key = key, listed = FALSE)))
  }
  mark <- vapply(each, function(k) if (is.call(k$key) && length(k$key) == 2L) god_called(god_unprefixed(k$key)) else "", "")
  marked <- mark %in% c("desc", "-", "asc")
  each[marked] <- lapply(each[marked], function(k) list(key = god_ungroup(god_unprefixed(k$key)[[2L]]), listed = k$listed))
  worked <- vapply(each, function(k) god_is_computed(k$key, "sort"), NA)
  listed <- vapply(each, `[[`, NA, "listed")
  if (!any(worked | listed)) return(NULL)
  named <- if (is.call(desc) && identical(desc[[1L]], as.name("c"))) as.list(desc)[-1L] else list(desc)
  flags <- vapply(named, function(x) is.logical(x) && length(x) == 1L && !is.na(x), NA)
  down <- if (all(flags)) {
    if (length(named) == 1L && (!isTRUE(named[[1L]]) || length(each) == 1L)) rep(isTRUE(named[[1L]]), length(each))
    else if (length(named) == length(each)) unlist(named)
  } else if (!any(flags)) {
    same <- function(a, b) identical(god_ungroup(a), god_ungroup(b)) || (is.character(b) && is.symbol(a) && identical(as.character(a), b))
    at <- lapply(each, function(k) vapply(named, function(n) same(k$key, n), NA))
    if (all(Reduce(`|`, at))) vapply(at, any, NA)
  }
  if (is.null(down)) return(NULL)
  list(text = vapply(each, function(k) {
    said <- god_key(k$key, "sort")
    if (k$listed && startsWith(said, "[")) sprintf("(%s)", said) else said
  }, ""), down = down | mark %in% c("desc", "-"))
}

# Which of the columns run largest first, from what `desc` was given: one
# TRUE or FALSE for each.
god_turned <- function(desc, keys, verb) {
  desc <- god_ungroup(desc)
  listed <- is.call(desc) && identical(desc[[1L]], as.name("c"))
  # `!up` with the session's value already in it is a TRUE or a FALSE.
  if (is.call(desc) && !listed && !length(all.vars(desc))) {
    desc <- tryCatch(eval(desc, baseenv()), error = function(error) desc)
  }
  columns <- vapply(keys, as.character, "")
  shown <- vapply(columns, god_r_name, "", USE.NAMES = FALSE)
  last <- length(keys)

  if (is.logical(desc) && length(desc) == 1L && !is.na(desc)) {
    if (desc && last > 1L) {
      god_stop(sprintf(paste0(
        "`desc = TRUE` does not say which of the %d columns runs largest first. Name it, as in %s, ",
        "or name several in `c()`"), last, god_ordered(shown, seq_len(last) == last)), call. = FALSE)
    }
    return(rep(desc, last))
  }

  takes <- sprintf("`%s(desc = )` takes TRUE, or the names of the columns that run largest first", verb)
  parts <- if (listed) as.list(desc)[-1L] else list(desc)
  is_name <- vapply(parts, function(x) is.symbol(x) || (is.character(x) && length(x) == 1L && !is.na(x)), NA)
  if (!all(is_name)) {
    # polars' and pandas' list of flags, one for each column.
    flags <- length(parts) == last && all(vapply(parts, function(x) is.logical(x) && length(x) == 1L && !is.na(x), NA))
    god_stop(sprintf(
      "%s, and this is %s%s", takes, god_handed(desc),
      if (flags && any(unlist(parts))) sprintf(": %s", god_ordered(shown, unlist(parts), verb)) else ""
    ), call. = FALSE)
  }

  god_names(desc, "desc")
  named <- vapply(parts, as.character, "")
  other <- setdiff(named, columns)
  # `desc = "yes"` is a flag written as text, more likely than a column.
  if (length(other) && is.character(desc) && min(utils::adist(desc, columns, ignore.case = TRUE)) > 2L) {
    god_stop(sprintf("%s, and this is %s", takes, god_handed(desc)), call. = FALSE)
  }
  if (length(other)) {
    other <- other[[1L]]
    if (identical(verb, "rank")) {
      god_stop(sprintf("`rank` goes by `%s`, and its `desc` names `%s`. Write it as %s",
                       columns, other, god_ordered(shown, TRUE, verb)), call. = FALSE)
    }
    distance <- utils::adist(other, columns, ignore.case = TRUE)[1L, ]
    god_stop(sprintf(
      "`desc` says which of the columns in `sort` runs largest first, and `%s` is not one of them. %s",
      other,
      if (min(distance) <= 2L) {
        sprintf("Did you mean `%s`?", columns[[which.min(distance)]])
      } else {
        sprintf("Put it in the order too: %s", god_ordered(c(shown, god_r_name(other)), seq_len(last + 1L) > last))
      }
    ), call. = FALSE)
  }
  columns %in% named
}

# `matching(products, by = id)`, which becomes `matching(products, by [id])`.
#
# `by` is spelled the same here as on `join`, because working out which columns
# say that two rows correspond is one idea whichever verb asks it.
god_matching <- function(args) {
  shape <- "`matching` needs another table: matching(products, by = id)"

  named <- names(args)
  if (is.null(named)) named <- rep("", length(args))

  positional <- args[named == ""]
  if (length(positional) != 1L) {
    told <- if (length(positional) && !"by" %in% named) god_by_name("matching", positional[-1L], positional[[1L]]) else ""
    god_stop(if (nzchar(told)) told else shape, call. = FALSE)
  }

  extra <- setdiff(named[named != ""], "by")
  if (length(extra)) {
    god_stop(
      sprintf(
        "`matching` takes the table and `by`, and does not take `%s`%s",
        extra[[1L]],
        if (extra[[1L]] %in% c("on", "by.x", "by.y")) ". The keys go in `by`: by = id, or by = customer_id == id where the two tables name it differently" else ""
      ),
      call. = FALSE
    )
  }

  # What the sentence calls the table, which `keep` has read. A `matching` in any other verb is
  # the engine's to refuse, and is written as it stands.
  written <- positional[[1L]]
  known <- Filter(function(each) identical(each$written, written), .god$called)
  other <- if (length(known)) known[[1L]]$name else if (is.symbol(written)) god_sentence_name(as.character(written)) else "other_table"
  by <- args[named == "by"]
  if (!length(by)) {
    return(sprintf("matching(%s)", other))
  }
  sprintf("matching(%s, by %s)", other, god_join_keys(by[[1L]], "by"))
}

# The columns that say which rows of two tables correspond, as the text form
# writes them.
#
# **R cannot spell the grammar's `is`**, which has no infix form here, so the
# binding writes `==` and this turns it back. That is the same trade §2.4
# records everywhere else: the vocabulary is identical and only the idiom moves,
# and `==` is already what the translator turns into `is` inside a condition.
#
#   by = id                        one key, the same word on both sides
#   by = c(region, product)        several, all the same word
#   by = customer_id == id         one key, named differently on each side
#   by = c(region, customer_id == id)     and the two mixed
#
# The pair is emitted as its own bracket group; a run of shared names collapses
# into one, which is what the caller wrote and what the engine hands back.
god_join_keys <- function(e, where) {
  parts <- if (is.call(e) && identical(as.character(e[[1L]]), "c")) {
    as.list(e)[-1L]
  } else {
    list(e)
  }
  god_no_dplyr_keys(e, parts)

  written <- character()
  shared <- character()
  flush <- function() {
    if (length(shared)) {
      written <<- c(written, sprintf("[%s]", paste(shared, collapse = ", ")))
      shared <<- character()
    }
  }

  god_no_empty_place(parts, where)
  for (i in seq_along(parts)) {
    part <- parts[[i]]
    if (is.call(part) && identical(as.character(part[[1L]]), "==")) {
      flush()
      written <- c(written, sprintf(
        "[%s] is [%s]",
        god_name(part[[2L]], where),
        god_name(part[[3L]], where)
      ))
    } else if (is.call(part) && as.character(part[[1L]])[[1L]] %in% c(">", ">=", "<", "<=", "!=")) {
      god_unequal_keys()
    } else {
      shared <- c(shared, god_name(part, where))
    }
  }
  flush()
  paste(written, collapse = ", ")
}

# **dplyr's ways to pair two key names are told god's** (2026-12-21).
#
# `by = c("buyer" = "person")` was read by its values alone. The name was
# dropped, so `person` was joined to `person`, and where both tables have a
# `person` the join answered: the wrong rows side by side, and no message.
# `join_by(buyer == person)` was told only that it is not a column name.
god_no_dplyr_keys <- function(e, parts) {
  e <- god_unprefixed(e)
  by_function <- is.call(e) && identical(as.character(e[[1L]]), "join_by")
  if (by_function) parts <- as.list(e)[-1L]
  god_no_empty_place(parts, "by")
  given <- names(parts)
  if (!by_function && (is.null(given) || !any(nzchar(given)))) return(invisible(NULL))
  if (!length(parts)) return(invisible(NULL))

  keys <- vapply(seq_along(parts), function(i) {
    theirs <- parts[[i]]
    # One of dplyr's inequalities, or a helper such as `closest()`, is not a
    # key god can pair, and no spelling of it would be.
    if (is.call(theirs) && !identical(as.character(theirs[[1L]]), "==")) return(NA_character_)
    if (is.call(theirs) && length(theirs) == 3L && identical(theirs[[2L]], theirs[[3L]])) theirs <- theirs[[2L]]
    if (is.call(theirs)) return(paste(deparse(theirs), collapse = " "))
    theirs <- as.character(theirs)
    ours <- if (is.null(given)) "" else given[[i]]
    if (!nzchar(ours) || identical(ours, theirs)) god_r_name(theirs) else sprintf("%s == %s", god_r_name(ours), god_r_name(theirs))
  }, character(1))
  if (anyNA(keys)) god_unequal_keys()

  god_stop(sprintf(
    "`by` names a column, and %s is dplyr's way to %s. god writes %s: by = %s",
    god_handed(e),
    if (by_function) "name the keys" else "pair two key names",
    if (any(grepl(" == ", keys, fixed = TRUE))) "`==` between them, this table's name first" else "the name by itself",
    if (length(keys) == 1L) keys else sprintf("c(%s)", paste(keys, collapse = ", "))
  ), call. = FALSE)
}

# A key compared with anything but `==`, which no join here pairs.
god_unequal_keys <- function() {
  god_stop("a join pairs the rows whose keys are equal, so `by` takes names, and `==` between two that differ: by = customer_id == id", call. = FALSE)
}

# A column's name as R writes it bare, in backticks where R needs them.
god_r_name <- function(name) {
  if (identical(make.names(name), name)) name else sprintf("`%s`", name)
}

# The columns in a `by =`, which is one name or several written as a list.
god_names <- function(e, where) {
  if (identical(where, "by")) god_no_chooser(list(e), "by")
  if (is.call(e) && identical(as.character(e[[1L]]), "c")) {
    parts <- as.list(e)[-1L]
    god_no_empty_place(parts, where)
    # **A name inside the `c()` would be lost** (2026-12-21): `by = c(area =
    # region)` grouped by `region` and called the column `region`, saying
    # nothing about the name that was asked for.
    given <- names(parts)
    # `by = c(month = month(day))` makes the column first, and it has the name that was given.
    named <- if (is.null(given)) integer(0) else which(nzchar(given))
    if (identical(where, "by")) named <- named[!vapply(parts[named], god_is_computed, NA)]
    if (length(named)) {
      i <- named[[1L]]
      theirs <- if (is.symbol(parts[[i]]) || is.character(parts[[i]])) {
        god_r_name(as.character(parts[[i]])[[1L]])
      } else {
        paste(deparse(parts[[i]]), collapse = " ")
      }
      pair <- sprintf("%s = %s", god_r_name(given[[i]]), theirs)
      god_stop(
        if (identical(where, "giving")) {
          sprintf("`giving` lists the names the new columns take from the values, and `%s` would give one another name. Rename it in the next step: rename(%s)", pair, pair)
        } else {
          sprintf("`%s` takes columns by the names they have, and `%s` would give one another name. Rename it in a step before this one: rename(%s)", where, pair, pair)
        },
        call. = FALSE
      )
    }
    if (identical(where, "by") && any(vapply(parts, function(p) god_is_computed(p) || length(god_every_one_but(p)), NA))) {
      keys <- vapply(parts, god_key, "", where = where)
      called <- if (is.null(given)) character(length(parts)) else given
      return(structure(unname(ifelse(nzchar(called), sprintf("[%s] as %s", called, keys), keys)), class = "god_keys"))
    }
    return(vapply(parts, god_name, character(1), where = where))
  }
  if (identical(where, "by") && (god_is_computed(e) || length(god_every_one_but(e)))) return(structure(god_key(e, where), class = "god_keys"))
  god_name(e, where)
}

# **An empty place is told, never bound or written** (rounds 15 and 16).
# `by = c(product, )` bound a loop's variable to the missing argument, and R
# stopped in its own words, `argument "part" is missing`; in `summarize`,
# `add`, `take` and `widen` the empty place was written as nothing, and the
# engine was handed `[region, ]` and said "a column bracket is empty", of
# brackets the reader never wrote. Checked by place, because a variable bound
# to the missing argument is itself an error.
god_no_empty_place <- function(parts, where) {
  for (i in seq_along(parts)) {
    if (identical(parts[[i]], quote(expr = ))) {
      god_stop(sprintf("`%s` holds an empty place, a comma with nothing beside it. Take that comma out", where), call. = FALSE)
    }
  }
  invisible(NULL)
}

# `when(score >= 90, "A", score >= 70, "B", otherwise = "C")`.
#
# The pairs are positional and the catch-all is named, which is how both hosts
# write it. The text form spells the catch-all as a word instead, because it has
# no `=`, and that is the only thing that moves.
god_when <- function(e) {
  parts <- as.list(e)[-1L]
  named <- names(parts)
  if (is.null(named)) named <- rep("", length(parts))

  extra <- setdiff(named[nzchar(named)], "otherwise")
  if (length(extra)) {
    # **`.default` is told its word with its value** (2026-12-22): it is what
    # dplyr's `case_when` calls the rest, and `otherwise` is what god does.
    god_stop(
      paste0(
        sprintf(
          "`when` takes its questions and answers in pairs, and `otherwise` for the rest. It does not take `%s`",
          extra[[1L]]
        ),
        if (extra[[1L]] %in% c(".default", "default")) {
          sprintf(", which is written otherwise = %s", paste(deparse(parts[[which(named == extra[[1L]])[[1L]]]]), collapse = " "))
        }
      ),
      call. = FALSE
    )
  }

  # **dplyr's `question ~ answer`, inside `when`** (2026-12-22), was handed on
  # and told that `~` means nothing in the grammar. The pair is the reader's
  # own two sides with a comma between them.
  formula <- vapply(parts, function(x) is.call(x) && identical(x[[1L]], as.name("~")) && length(x) == 3L, logical(1))
  if (any(formula)) {
    said <- vapply(parts, function(x) paste(deparse(x), collapse = " "), "")
    said[formula] <- vapply(parts[formula], function(x) {
      paste(paste(deparse(x[[2L]]), collapse = " "), paste(deparse(x[[3L]]), collapse = " "), sep = ", ")
    }, "")
    # dplyr's `TRUE ~` is the rest.
    last <- parts[[length(parts)]]
    if (formula[[length(parts)]] && isTRUE(last[[2L]])) {
      said[[length(said)]] <- sprintf("otherwise = %s", paste(deparse(last[[3L]]), collapse = " "))
    } else if (nzchar(named[[length(parts)]])) {
      said[[length(said)]] <- sprintf("%s = %s", named[[length(parts)]], said[[length(said)]])
    }
    # dplyr leaves the rest missing where nothing says what they get.
    if (!any(startsWith(said, "otherwise = "))) said <- c(said, "otherwise = NA")
    god_stop(
      sprintf("`~` is how dplyr joins a question to its answer. `when` takes the two with a comma between them: when(%s)",
              paste(said, collapse = ", ")),
      call. = FALSE
    )
  }

  fallback <- parts[named == "otherwise"]
  god_one_otherwise("when", fallback)
  pairs <- parts[named != "otherwise"]

  if (!length(pairs)) {
    god_stop(
      "`when` needs at least one question and the answer that goes with it: when(score >= 90, \"A\", otherwise = \"C\")",
      call. = FALSE
    )
  }
  # A question with no answer behind it, and a `when` with no `otherwise`, are told by the engine, in the reader's own words.
  written <- vapply(pairs, god_argument, character(1))
  if (length(fallback)) {
    written <- c(written, sprintf("otherwise %s", god_argument(fallback[[1L]])))
  }
  sprintf("when(%s)", paste(written, collapse = ", "))
}
