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

# An R expression, as the grammar would write it.
god_expr <- function(e) {
  if (is.symbol(e)) {
    return(god_column(as.character(e)))
  }

  # **A day R holds is written as the grammar writes one** (2026-12-05).
  # `bquote(date > .(d))` hands the `Date` itself, which was refused as
  # `structure(20468, class = "Date")`. A date with a time of day has no value
  # in the grammar, and `to_date` would drop the time without a word.
  # **A missing day or time is `missing`** (2026-12-06), as R's `NA` is: an
  # `NA` time was refused as a date with a time of day, `NA`.
  if (inherits(e, c("Date", "POSIXct", "POSIXlt")) && length(e) == 1L && is.na(e)) {
    return("missing")
  }
  if (inherits(e, "Date")) {
    return(god_date(e))
  }
  if (inherits(e, c("POSIXct", "POSIXlt"))) {
    god_refuse_time(e)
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

# `value`, inside an `add(where(...))`, is the column being worked on.
#
# **It is marked before translation rather than special-cased inside it**, for
# the same reason `where()` has its own reader: a bare symbol is a column
# everywhere else in R, and a table with a column called `value` has to stay
# reachable. So the symbol is rewritten to a call this file recognizes, and
# `god_expr` goes on treating every other bare symbol as a column.
god_mark_value <- function(e) {
  if (is.symbol(e) && identical(as.character(e), "value")) {
    return(quote(.god_value()))
  }
  if (is.call(e)) {
    for (i in seq_along(e)[-1L]) {
      e[[i]] <- god_mark_value(e[[i]])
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
  shape <- "`where` asks about a column's name or what it holds: pick(where(startsWith(name, \"q\"))), or pick(where(kind == \"number\"))"

  if (!is.call(e)) {
    god_stop(shape, call. = FALSE)
  }
  op <- as.character(e[[1L]])
  args <- as.list(e)[-1L]

  if (identical(op, "(")) {
    return(god_pick_condition(args[[1L]]))
  }
  if (op %in% names(god_logic) && length(args) == 2L) {
    return(sprintf(
      "(%s %s %s)",
      god_pick_condition(args[[1L]]),
      god_logic[[op]],
      god_pick_condition(args[[2L]])
    ))
  }
  if (identical(op, "!") && length(args) == 1L) {
    return(sprintf("(not %s)", god_pick_condition(args[[1L]])))
  }

  # The subject of every test below is written out: `name` for what a column is
  # called, `kind` for what it holds.
  is_name <- function(x) is.symbol(x) && identical(as.character(x), "name")
  is_kind <- function(x) is.symbol(x) && identical(as.character(x), "kind")

  # `tolower(name)` folds the case of the name being tested, which is how a name
  # test asks for either case. The subject stays written either way.
  folded <- function(x, word) {
    if (!is.call(x) || length(as.list(x)) != 2L) return(NULL)
    fold <- as.character(x[[1L]])
    if (!fold %in% c("tolower", "toupper")) return(NULL)
    inner <- x[[2L]]
    ok <- if (identical(word, "name")) is_name(inner) else is_kind(inner)
    if (!ok) return(NULL)
    sprintf("%s(%s)", if (identical(fold, "tolower")) "lower" else "upper", word)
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

  if (op %in% c("startsWith", "endsWith") && length(args) == 2L &&
      !is.null(subject(args[[1L]]))) {
    word <- if (identical(op, "startsWith")) "starts" else "ends"
    return(sprintf("(%s %s %s)", subject(args[[1L]]), word, god_expr(args[[2L]])))
  }
  if (identical(op, "grepl") && length(args) >= 2L && !is.null(subject(args[[2L]]))) {
    return(god_grepl(e, subject(args[[2L]])))
  }
  if (op %in% c("==", "!=") && length(args) == 2L && !is.null(subject(args[[1L]]))) {
    return(sprintf(
      "(%s %s %s)", subject(args[[1L]]), god_comparisons[[op]], god_expr(args[[2L]])
    ))
  }

  god_stop(shape, call. = FALSE)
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
  if (plain) return(sprintf("(%s contains %s)", x, god_expr(pattern)))
  word <- function(v) if (flag(v)) "yes" else "no"
  sprintf("grepl(%s, %s, %s, %s, %s)", god_expr(pattern), x,
          word(called$ignore.case), word(called$perl), word(called$fixed))
}

god_call_expr <- function(e) {
  head <- e[[1L]]
  if (!is.symbol(head)) {
    god_stop(
      "god does not know how to read this expression: only a plain function name can be called here",
      call. = FALSE
    )
  }
  op <- as.character(head)
  args <- as.list(e)[-1L]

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

  # **A quantifier anywhere but a `keep`'s whole condition is written out
  # anyway**, so the grammar can say where it stands. Read only there, R called
  # `keep(!where_any(…))` a function the grammar has no word for, while the
  # same sentence in Python reached the grammar's own refusal.
  if (op %in% c("where_any", "where_every")) {
    return(sprintf("(%s)", god_keep_condition(e)))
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

  if (identical(op, "%in%") && length(args) == 2L) {
    return(god_membership(args[[1L]], args[[2L]], negated = FALSE))
  }

  if (identical(op, "is.na") && length(args) == 1L) {
    return(sprintf("(%s is missing)", god_expr(args[[1L]])))
  }

  # R's own spellings for the three text tests. `startsWith` and `endsWith` are
  # base R; `grepl(pattern, x, fixed = TRUE)` is how base R asks the third, and
  # its arguments are the other way round, which is why it is not in the table
  # of two-argument translations.
  if (op %in% c("startsWith", "endsWith") && length(args) == 2L) {
    word <- if (identical(op, "startsWith")) "starts" else "ends"
    return(sprintf("(%s %s %s)", god_expr(args[[1L]]), word, god_expr(args[[2L]])))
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

  # `look_up` reads the same way: pairs, and a named `otherwise`. The pairs'
  # shape is the engine's question — a lopsided list gets the parser's own
  # sentence about the value with nothing beside it.
  if (identical(op, "look_up")) {
    return(god_lookup(e))
  }

  # `rank` takes a column in an ordering position, so it may carry `descending`
  # exactly as a `sort` key does. The general rule below reads every argument as
  # a value, which would turn `descending(revenue)` into a function call the
  # grammar does not have.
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

  # Anything else is a function in the grammar's own vocabulary. Whether it is
  # one is the grammar's question, not this file's: guessing here would mean a
  # list of function names maintained in three places that could drift apart.
  # A trailing comma is an empty place, written as an empty column until
  # 2026-12-06: `round_to(revenue, 1, )` was `round_to([revenue], 1, [])`, and
  # the engine told the reader of a bracket they never wrote. Only a call by
  # name: `priced[priced$region == "West", ]` is R's own subscript, and the
  # engine's word on it is that it means nothing in the grammar.
  if (grepl("^[[:alpha:]._][[:alnum:]._]*$", op)) god_no_empty_place(args, op)
  args <- god_match_arguments(op, args)
  sprintf("%s(%s)", op, paste(vapply(args, god_argument, character(1)), collapse = ", "))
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
    previous     = c("column", "how_far"),
    following    = c("column", "how_far"),
    rolling      = c("value", "rows"),
    remainder    = c("column", "divisor"),
    round_to     = c("column", "places"),
    power        = c("column", "exponent"),
    log          = c("column", "base"),
    days_between = c("start", "end"),
    days_after   = c("column", "days"),
    first_characters = c("column", "count"),
    last_characters  = c("column", "count"),
    characters_from  = c("column", "start", "count"),
    where        = c("condition", "value"),
    where_any    = c("condition", "test"),
    where_every  = c("condition", "test")
  ),
  # The rest take one column, and call it that.
  stats::setNames(
    rep(list("column"), 29L),
    c("total", "average", "median", "smallest", "largest", "standard_deviation",
      "first", "last", "unique_count", "rank", "lower", "upper", "to_number",
      "to_text", "to_date", "round_below", "round_above", "trim", "characters",
      "year", "month", "day", "weekday", "hour", "running_total", "latest",
      "absolute", "square_root", "digits_of")
  )
)

# A call's arguments in the order the function takes them, the way R matches
# its own: exact names first, then the unnamed ones into the slots left, in
# order. An unknown name is refused by name, with the nearest real one.
#
# **A function that is not the grammar's goes on by position** (round 18), so
# the engine can name the grammar's word for it: `mean(revenue, na.rm = TRUE)`
# was told `mean` "takes its arguments by position", as though the grammar had
# it, and only without `na.rm` was it told `average`. The grammar's own three
# that take no names keep the refusal, since a name there is a mistake about a
# word that exists.
god_positional <- c("row_count", "first_present", "join_text")

god_match_arguments <- function(op, args) {
  given <- names(args)
  if (is.null(given) || !any(nzchar(given))) return(args)
  takes <- god_arguments[[op]]
  if (is.null(takes)) {
    if (!op %in% god_positional) return(unname(args))
    god_stop(sprintf("`%s` takes its arguments by position, and was given `%s` by name",
                 op, given[nzchar(given)][[1L]]), call. = FALSE)
  }
  for (name in given[nzchar(given)]) {
    if (!name %in% takes) {
      distance <- utils::adist(name, takes, ignore.case = TRUE)[1L, ]
      near <- if (min(distance) <= 2L) sprintf(" Did you mean `%s`?", takes[which.min(distance)]) else ""
      god_stop(sprintf("`%s` takes no argument called `%s`. It takes %s.%s",
                   op, name, paste0("`", takes, "`", collapse = ", "), near), call. = FALSE)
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
  positional <- parts[named != "otherwise"]
  if (!length(positional)) {
    god_stop(
      "`look_up` needs the value being looked up: look_up(code, \"W\", \"West\", otherwise = code)",
      call. = FALSE
    )
  }

  written <- vapply(positional, god_argument, character(1))
  if (length(fallback)) {
    written <- c(written, sprintf("otherwise %s", god_argument(fallback[[1L]])))
  }
  sprintf("look_up(%s)", paste(written, collapse = ", "))
}

god_infix <- function(word, left, right) {
  sprintf("(%s %s %s)", god_expr(left), word, god_expr(right))
}

# `!` is the one operator where the grammar has a better word than a wrapper.
#
# `!is.na(x)` and `!(x %in% y)` have their own spellings — `is not missing` and
# `not in` — and reaching them here rather than emitting `not (… is missing)`
# matters because it is what a person would have written by hand.
god_negate <- function(inner) {
  # **`!!` is rlang's, and was read as two `not`s** (2026-12-05), so
  # `revenue > !!limit` asked for a column called `limit`. A bare name in a
  # pipeline is a column; a value R holds goes in by `bquote`.
  #
  # **Asked before the parentheses are looked through** (2026-12-06). It was
  # asked after, so `!(!flag)`, a double negation R's tree keeps a `(` node in,
  # was refused as `!!flag`. Only two `!` with nothing between them are rlang's.
  if (is.call(inner) && identical(inner[[1L]], as.name("!")) && length(inner) == 2L) {
    held <- god_ungroup(inner[[2L]])
    while (is.call(held) && identical(as.character(held[[1L]]), "!")) held <- god_ungroup(held[[2L]])
    name <- paste(deparse(held), collapse = " ")
    god_stop(
      sprintf(
        paste0(
          "`!!%s` is rlang's way to put a value into an expression, and god reads `!` as `not`, ",
          "so this reads as `not not %s`. A bare name in a pipeline is a column. To put the value ",
          "R holds in `%s` into the sentence, write `.(%s)` in its place and build the pipeline with ",
          "`bquote`, as in eval(bquote(sales |> keep(revenue > .(%s))))"
        ),
        name, name, name, name, name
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

    if (identical(op, "is.na") && length(args) == 1L) {
      return(sprintf("(%s is not missing)", god_expr(args[[1L]])))
    }
    if (identical(op, "%in%") && length(args) == 2L) {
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
#
# **Asking never stops the refusal it is asked for** (2026-12-09, found by a
# review). A missing argument, a promise whose code fails and an active binding
# whose function fails each raised R's own error in place of god's refusal,
# and an active binding ran its function. A binding of that kind is not asked,
# and anything else that fails to answer is not a table.
god_holds_table <- function(name) {
  here <- .god$asking
  if (is.null(here)) return(FALSE)
  name <- as.character(name)
  for (scope in god_scopes(here)) {
    if (!exists(name, envir = scope, inherits = FALSE)) next
    if (bindingIsActive(name, scope)) return(FALSE)
    held <- tryCatch(get(name, envir = scope, inherits = FALSE), error = function(e) NULL)
    return(is.data.frame(held))
  }
  FALSE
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
  } else if (!is.data.frame(right)) {
    return(". Write them out: c(\"West\", \"East\")")
  }
  sprintf(". To keep the rows that have %s partner in another table, write keep(%smatching(%s, by = %s))%s",
          if (negated) "no" else "a", if (negated) "!" else "", other, key,
          if (is.symbol(left)) "" else ", with the key column where the dots are")
}

god_membership <- function(left, right, negated) {
  right <- god_ungroup(right)

  set <- if (is.call(right) && identical(as.character(right[[1L]]), "c")) {
    as.list(right)[-1L]
  } else if (is.call(right) || is.symbol(right)) {
    # **A name here is neither a column nor a value the grammar can see.** A set
    # holds values written out, and the grammar has no variables yet, so reading
    # `region %in% wanted` would mean running the caller's code to find out what
    # their pipeline says. Refusing names the one spelling that works; guessing
    # would put a column reference inside a set and let it fail further in.
    god_stop(
      sprintf(
        "god cannot read `%s` as a set of values%s",
        paste(deparse(right), collapse = " "), god_set_advice(left, right, negated)
      ),
      call. = FALSE
    )
  } else if (is.data.frame(right)) {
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

  sprintf(
    "(%s %sin {%s})",
    god_expr(left),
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
# kept a pair Python's half drops: `when(startsWith(product, "W"), 1, ...)`
# wrote `when(([product] starts "W"), ...)` in R and `when([product] starts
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

god_refuse_time <- function(value) {
  if (length(value) != 1L) {
    god_stop("god expected one date here, not several", call. = FALSE)
  }
  god_stop(
    sprintf(
      paste0(
        "a date with a time of day, %s, cannot be written into a sentence: the grammar writes a day, ",
        "as to_date(\"%s\"), and has no value for a time of day. A question about the time is asked ",
        "in R, as a column of yes and no, before the pipeline"
      ),
      format(value, "%Y-%m-%d %H:%M:%S"), format(value, "%Y-%m-%d")
    ),
    call. = FALSE
  )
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
  if (is.data.frame(e)) return("a whole table")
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
  if (!is.data.frame(e) || !length(names(e))) return("")
  sprintf(". A column of it is named bare, as `%s`", names(e)[[1L]])
}

# A bare name, where the grammar wants a column rather than an expression.
#
# `pick`, `by =` and `sort` take names and not values, so a caller writing
# `pick(revenue + cost)` is told what those positions accept rather than handed
# an error from further in.
god_name <- function(e, where) {
  if (is.symbol(e)) {
    return(god_piece(as.character(e)))
  }
  if (is.character(e) && length(e) == 1L) {
    return(god_piece(e))
  }
  # **The verb was named twice**: `sort` names a column in sort. `where` is
  # already the verb, so saying it once is the whole fix.
  god_stop(
    sprintf("`%s` names a column, and %s is not a column name", where, god_handed(e)),
    call. = FALSE
  )
}

# `rank(revenue)` and `rank(descending(revenue))`.
#
# One column, and `descending` marks it the same way it marks a sort key,
# because a column in an ordering position is one idea however it is reached.
god_rank <- function(args) {
  args <- god_match_arguments("rank", args)
  shape <- "`rank` ranks by one column: rank(revenue), or rank(descending(revenue))"
  if (length(args) != 1L) {
    god_stop(shape, call. = FALSE)
  }

  key <- args[[1L]]
  if (is.call(key) && identical(as.character(key[[1L]]), "descending")) {
    inner <- as.list(key)[-1L]
    if (length(inner) != 1L) {
      god_stop("`descending` takes one column: rank(descending(revenue))", call. = FALSE)
    }
    return(sprintf("rank([%s] descending)", god_name(inner[[1L]], "rank")))
  }
  sprintf("rank([%s])", god_name(key, "rank"))
}

# `matching(products, by = id)`, which becomes `matching(products, by [id])`.
#
# `by` is spelled the same here as on `join`, because working out which columns
# say that two rows correspond is one idea whichever verb asks it.
god_matching <- function(args) {
  shape <- "`matching` needs the other table by name: matching(products, by = id)"

  named <- names(args)
  if (is.null(named)) named <- rep("", length(args))

  positional <- args[named == ""]
  # **What it was handed, named** (round 15), as Python's twin says it.
  if (length(positional) == 1L && !is.symbol(positional[[1L]])) {
    god_stop(sprintf("%s, and this is %s", shape, god_handed(positional[[1L]])), call. = FALSE)
  }
  if (length(positional) != 1L) {
    god_stop(shape, call. = FALSE)
  }

  extra <- setdiff(named[named != ""], "by")
  if (length(extra)) {
    god_stop(
      sprintf(
        "`matching` takes the table and `by`, and does not take `%s`",
        extra[[1L]]
      ),
      call. = FALSE
    )
  }

  # The name the table goes by in the sentence, the one `keep` registered it
  # under: a dot in an R variable is not a catalog path.
  other <- god_sentence_name(as.character(positional[[1L]]))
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
    } else {
      shared <- c(shared, god_name(part, where))
    }
  }
  flush()
  paste(written, collapse = ", ")
}

# The columns in a `by =`, which is one name or several written as a list.
god_names <- function(e, where) {
  if (is.call(e) && identical(as.character(e[[1L]]), "c")) {
    parts <- as.list(e)[-1L]
    god_no_empty_place(parts, where)
    return(vapply(parts, god_name, character(1), where = where))
  }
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
    god_stop(
      sprintf(
        "`when` takes its questions and answers in pairs, and `otherwise` for the rest. It does not take `%s`",
        extra[[1L]]
      ),
      call. = FALSE
    )
  }

  fallback <- parts[named == "otherwise"]
  pairs <- parts[named != "otherwise"]

  if (!length(pairs)) {
    god_stop(
      "`when` needs at least one question and the answer that goes with it: when(score >= 90, \"A\", otherwise = \"C\")",
      call. = FALSE
    )
  }
  if (length(pairs) %% 2L != 0L) {
    god_stop(
      "each question `when` asks needs the answer that goes with it, right after it: when(score >= 90, \"A\", otherwise = \"C\")",
      call. = FALSE
    )
  }

  written <- vapply(pairs, god_argument, character(1))
  if (length(fallback)) {
    written <- c(written, sprintf("otherwise %s", god_argument(fallback[[1L]])))
  }
  sprintf("when(%s)", paste(written, collapse = ", "))
}
