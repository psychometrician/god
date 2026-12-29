# The R launcher.
#
# **This file carries bytes and decides nothing.** Validation, defaults, coercion
# and every message belong to the grammar; a rule implemented here is a rule
# Python would get wrong, and then the two languages disagree about what a
# sentence means. What is left is: find the table, describe it, hand the text
# over, run what comes back.
#
# It does not read the pipeline either. Picking the table's name out of the text
# would be parsing — in a host, and a second time — so the grammar is asked
# instead (`--needs`). The temptation to do it here with a regular expression is
# exactly how two implementations start to differ.

#' Run a pipeline
#'
#' @param pipeline The pipeline, as text.
#' @param ... Tables, named. Usually unnecessary: the table named at the head of
#'   the pipeline is looked up where you are calling from, the way
#'   `duckdb.sql("SELECT * FROM df")` finds `df` in Python.
#' @return A data frame.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' run('
#'   sales
#'     then keep where [region] is "West"
#' ', sales = sales)
#' #>   region revenue
#' #> 1   West     100
#' #> 2   West     150
#' @export
run <- function(pipeline, ...) {
  again <- god_whole_names(sys.call(), "pipeline", parent.frame())
  if (!is.null(again)) return(again$value)
  # A misspelled `pipeline` lands among the tables, and R's own refusal names
  # `pipeline` rather than the word that was written.
  if (missing(pipeline)) {
    given <- names(list(...))
    near <- given[nzchar(given) & utils::adist(given, "pipeline")[, 1] <= 2]
    god_stop(
      "`run` takes the pipeline first, and was given none.",
      if (length(near)) sprintf(" `%s` was taken for a table. Did you mean `pipeline`?", near[[1L]]),
      call. = FALSE
    )
  }
  tables <- list(...)
  resolved <- god_resolve(pipeline, tables, parent.frame(), "run")
  wrote <- as.list(substitute(list(...)))[-1L]
  for (name in resolved$sources) god_remember(name, if (name %in% names(wrote)) wrote[[name]] else as.name(name))
  god_query(pipeline, resolved$tables, resolved$sources[[1]], reads = resolved$sources)
}

# **R matches an argument by the start of its name, and Python does not.**
# `run("p then take 3", p = sales)` bound the table to `pipeline`, because `p`
# begins it, and handed the sentence to the tables, so R's own words came back
# from inside the binding; `show_as(…, "sql", a = sales)` took `a` for `as`
# and then told the reader to pass the table they had passed. Python answered
# both. So where a name written in the call begins one of the arguments listed
# and is not the whole of it, the call is made again with each of those
# arguments named in full, the values written without a name filling them in
# order. Every argument is then bound by its whole name, and the short one
# reaches the tables as the table it was in Python. An argument nothing fills
# is passed empty, which keeps its default and stops it being matched again.
#
# **A table reaching `run` through another function's `...` is matched the
# same way.** The call then shows `...` rather than the names inside it, so
# they are read from the frame that wrote it, and each value is written in as
# `..1`, `..2`, which that frame answers with the value it was given. Without
# this, `f <- function(...) run("p then take 3", ...)` bound `f(p = sales)`'s
# table to `pipeline` as before.
god_whole_names <- function(call, before, frame) {
  args <- as.list(call)[-1L]
  dots <- vapply(args, identical, NA, quote(...))
  if (any(dots)) {
    passed <- as.list(eval(quote(substitute(list(...))), frame))[-1L]
    through <- lapply(seq_along(passed), function(i) as.name(paste0("..", i)))
    names(through) <- if (is.null(names(passed))) rep("", length(passed)) else names(passed)
    at <- which(dots)[[1L]]
    args <- c(args[seq_len(at - 1L)], through, args[-seq_len(at)])
  }
  written <- names(args)
  if (is.null(written)) return(NULL)
  open <- before[!before %in% written]
  short <- nzchar(written) & !written %in% before &
    vapply(written, function(w) any(startsWith(open, w)), NA)
  if (!any(short)) return(NULL)
  unnamed <- which(!nzchar(written))
  filled <- seq_len(min(length(open), length(unnamed)))
  written[unnamed[filled]] <- open[filled]
  names(args) <- written
  for (name in setdiff(open, written)) args[name] <- list(quote(expr = ))
  list(value = eval(as.call(c(call[[1L]], args)), frame))
}

# A pipeline that is not text is refused before anything reads it. Given a
# table or a number, `run` failed inside the binding with "'input' must be a
# character vector", which named nothing the reader wrote; Python's failed
# in its own words about `encode` and a frame's truth value.
#
# **A table under `pipeline` itself is R's alone.** Python refuses that call in
# its own words, as two values for one argument. R binds the table to the
# argument and the sentence to the tables, and that is how it is known here.
god_check_pipeline <- function(pipeline, called, tables) {
  if (is.character(pipeline) && length(pipeline) && !anyNA(pipeline)) return(invisible(NULL))
  if (inherits(pipeline, "god_pipeline")) {
    if (called != "run") return(invisible(NULL))
    god_stop("`run` takes the pipeline as text, and a pipeline built from the verbs runs with `collect`.",
         call. = FALSE)
  }
  table <- god_is_frame(pipeline)
  unnamed <- if (is.null(names(tables))) rep(TRUE, length(tables)) else !nzchar(names(tables))
  if (table && any(unnamed & vapply(tables, is.character, NA))) {
    god_stop(sprintf(
      "`pipeline` is the name of `%s`'s own argument, so a table passed under it is taken for the pipeline. Name the table something else, in the pipeline and in the call.",
      called
    ), call. = FALSE)
  }
  run <- called == "run"
  god_stop(sprintf(
    "`%s` takes the pipeline first, as text%s, and what came first is %s.",
    called, if (run) "" else " or built from the verbs",
    if (table) "a table" else if (run) "not text" else "neither"
  ), call. = FALSE)
}

# The scopes a name in the asking code can be found in, nearest first: its own
# frame, the frames it was written inside, and the global environment last.
#
# **The global environment is where it stops**, and that is the line Python
# draws too, with its locals and then its globals. Only the asking frame was
# searched until 2026-10-29, so `f <- function() run("sales then take 3")`
# was refused with `sales` defined at the prompt, where Python's function
# answered. Past the global environment are the attached packages, where
# `stats::df` and `base::t` are functions and `datasets::mtcars` a table
# Python cannot see, so going further would answer in R what Python refuses.
# A package's own code reaches base's namespace on the way, which is skipped
# for the same reason.
god_scopes <- function(here) {
  scopes <- list()
  repeat {
    if (!identical(here, .BaseNamespaceEnv)) scopes <- c(scopes, here)
    if (identical(here, globalenv()) || identical(here, emptyenv())) return(scopes)
    here <- parent.env(here)
  }
}

# `name` in the asking scope, as R's own lookup finds it, or NULL.
god_look_up <- function(name, here) {
  for (scope in god_scopes(here)) {
    if (exists(name, envir = scope, inherits = FALSE)) return(get(name, envir = scope, inherits = FALSE))
  }
  NULL
}

# A table in the asking scope within two edits of `name`, or nothing.
#
# **The head table is looked up here, not by the engine**, so the engine's "Did
# you mean" never reaches it: `salse` was refused with `sales` one letter away
# in the same scope, and the reader was told to pass `salse`. The distance is
# measured before anything is fetched, so a promise is forced only when its
# name is already near.
#
# **Only a name that leads to a table is offered**, and a name leads to what
# its nearest scope holds: a vector `sales` in the function hides the table
# `sales` at the prompt, so suggesting it sent the reader to the vector.
god_table_near <- function(name, here) {
  seen <- character()
  for (scope in god_scopes(here)) {
    held <- setdiff(ls(scope), seen)
    seen <- c(seen, held)
    others <- setdiff(held, name)
    if (!length(others)) next
    others <- others[utils::adist(name, others)[1L, ] <= 2L]
    for (other in others) {
      if (god_is_frame(get(other, envir = scope, inherits = FALSE))) return(other)
    }
  }
  character()
}

# Find every table a pipeline reads, and say so when one cannot be.
#
# A pipeline can name more than one table, which is what `join` brought. The
# grammar says which, in the order it names them, and the first is the head.
#
# **Only the head is refused here.** A second table nobody passed is left for
# the grammar, which refuses it with the tables it was given and the nearest of
# their names: `prodcts` is answered "Did you mean `products`?". This used to
# refuse first, in words of its own that never mentioned the table one letter
# away, so the engine's better message could not reach anybody.
#
# `own` names the caller's own arguments, which arrive among the tables when
# misspelled: `show_as(p, ass = "sql")` passes a table called `ass`.
#
# **A table in the connection comes back described, as `god_in_engine` gives
# it**, because the tables decide where a sentence runs. A table the caller hands over is that table,
# whatever the database holds under the same name: until 2026-12-23 every
# sentence went to a connection in use, so `run("orders then take 1", orders =
# mine)` answered from the database's own `orders` and said nothing. A name in
# parts is the connection's. A bare name in both places could mean either, and
# is refused rather than chosen.
god_resolve <- function(pipeline, tables, here, called, own = character()) {
  god_check_pipeline(pipeline, called, tables)
  sources <- god_needs(pipeline)
  god_check_tables(tables, own)
  tables <- lapply(tables, god_as_frame)
  for (position in seq_along(sources)) {
    source <- sources[[position]]
    if (source %in% names(tables)) next
    found <- god_as_frame(god_look_up(source, here))
    if (inherits(found, "god_connected")) god_name_in_parts(source, found)
    held <- god_in_engine(source)
    if (god_is_there(held)) {
      if (is.data.frame(found) && !grepl(".", source, fixed = TRUE)) {
        god_stop(
          sprintf(
            "`%s` is a table here and a table in the connection, so it could mean either.\n  For the one here, pass it by name: %s(pipeline, %s = %s)\n  For the one in the connection, write its schema in front: `%s`",
            source, called, source, source, god_in_its_schema(source)
          ),
          call. = FALSE
        )
      }
      tables[[source]] <- held
      next
    }
    # **The nearest `sales` is the one read, table or not**, as R itself
    # resolves a name: a function's argument called `sales` hides the table
    # at the prompt. It is refused for what it is. Taken for a table, a vector
    # was called "the table `sales`" with "no columns".
    if (!is.null(found) && !is.data.frame(found)) {
      if (!is.null(said <- god_not_read(found, paste0("`", source, "`")))) god_stop(said, call. = FALSE)
      god_stop(
        sprintf(
          "the pipeline reads a table called `%s`, and the `%s` nearest it is not a table.\n  Pass the table by name: %s(pipeline, %s = your_data)",
          source, source, called, source
        ),
        call. = FALSE
      )
    }
    if (!is.null(found)) {
      tables[[source]] <- found
    } else if (position == 1L) {
      # **A table passed under another name is named here**, because it is
      # almost always this one misspelled. The warning about it is said only
      # once every table is found, so without this the reader was told to pass
      # a table they had passed.
      unread <- setdiff(names(tables), sources)
      near <- if (!length(unread)) god_table_near(source, here)
      # **A name in parts is a table in a database**, so with no connection in
      # use it is the connection that is missing. R's own names can hold a dot,
      # so the way to pass one is still shown.
      if (is.null(held) && grepl(".", source, fixed = TRUE) && !length(c(unread, near))) {
        god_stop(
          sprintf(
            "the pipeline reads `%s`, which is the name of a table in a database, and no connection is in use.\n  Give god the connection first: use_engine(connection)\n  If it is a table of your own, pass it by name: %s(pipeline, %s = your_data)",
            source, called, source
          ),
          call. = FALSE
        )
      }
      god_stop(
        sprintf(
          "the pipeline reads a table called `%s`, and there is no such table here%s.%s%s\n  Pass it by name: %s(pipeline, %s = your_data)",
          source,
          # What the connection said is shown, because a password that ran out
          # and a table that is not there look the same from here.
          if (inherits(held, "god_not_there")) sprintf(" or in the connection, which said: %s",
                                                       sub("[.!]+$", "", held)) else "",
          if (length(unread)) sprintf(" It was given %s, which it does not read.",
                                      paste0("`", unread, "`", collapse = ", ")) else "",
          if (length(near)) sprintf(" Did you mean `%s`?", near) else "",
          called, source
        ),
        call. = FALSE
      )
    }
  }
  # Said only when every table the pipeline reads was found. When one is
  # missing, the grammar's refusal already lists what was given, with the
  # nearest name, and a warning beside it would say the same thing twice.
  if (all(sources %in% names(tables))) god_warn_unread(names(tables), sources)
  list(tables = tables, sources = sources)
}

# Everything passed by name is a table, and a table passed is read.
#
# **A name that is not a table is refused, by name**, so `show_as(p, ass =
# "sql")` is not drawn as dplyr, the default, with the misspelled argument
# taken for a table and never read. **A table that is passed and never read is
# said out loud**, as a warning rather than a refusal: `run(p, slaes = sales)`
# answered from the `sales` in scope and said nothing about `slaes`.
god_check_tables <- function(tables, own = character()) {
  for (name in names(tables)) {
    if (inherits(tables[[name]], "god_connected")) god_name_in_parts(name, tables[[name]])
    if (!god_is_frame(tables[[name]])) {
      if (!is.null(said <- god_not_read(tables[[name]], paste0("`", name, "`")))) god_stop(said, call. = FALSE)
      besides <- if (length(own)) {
        sprintf(" Apart from %s, everything named here is a table the pipeline reads.",
                paste0("`", own, "`", collapse = ", "))
      } else " A table is a data frame, or one that `god_table` opens."
      god_stop(sprintf("`%s` is not a table.%s", name, besides), call. = FALSE)
    }
  }
  invisible(NULL)
}

god_warn_unread <- function(given, sources) {
  unread <- setdiff(given, sources)
  if (length(unread)) {
    warning(
      sprintf(
        "god: %s %s given, and the pipeline never reads %s. It reads: %s",
        paste0("`", unread, "`", collapse = ", "),
        if (length(unread) == 1L) "was" else "were",
        if (length(unread) == 1L) "it" else "them",
        paste(sources, collapse = ", ")
      ),
      call. = FALSE
    )
  }
  invisible(NULL)
}

# Turn a pipeline into a query, run it, and hand back the rows.
#
# Shared by `run()` and by the native verbs, which differ only in where the text
# came from — a string the caller wrote, or a sentence the verbs built. By the
# time either gets here they are the same thing, and they had better be: a second
# execution path is a second set of answers.
#
# **A sentence the verbs built is answered in R** (2026-12-08): `language` is
# "r" there, and the engine writes a refusal's examples the way R writes them.
# A sentence a reader wrote in the text form is answered in the text form.
#
# **The tables say where it runs, and a connection in use does not.** A sentence
# over tables held in R runs here, so a reader connects once and never switches
# back and forth.
god_query <- function(text, tables, source, reads = names(tables), language = NULL) {
  spoken <- if (is.null(language)) character() else c("--language", language)
  # A connection the caller supplied answers in its own dialect, and the tables
  # it already holds are not registered against it: a warehouse table is there
  # under its own name, and copying a frame up to a cluster is not something a
  # pipeline should do behind anyone's back.
  asked <- tables[intersect(names(tables), reads)]
  there <- god_place(asked, language)
  if (!is.null(there)) {
    zoned <- any(vapply(asked, function(table) isTRUE(table$zoned), logical(1)))
    args <- c(columns_args(tables, source, asked = text), spoken, "--as", there$dialect)
    sql <- god_call(args, text)
    return(god_sent(god_in_utc(there$connection, zoned, god_fetch(
      there$connection, sql, function(said) {
        god_refusal_inside(said, "The connection", god_said(said, there$connection))
      }, function(options) god_call(c(args, options), text)
    ))))
  }

  args <- c(columns_args(tables, source, own = TRUE, asked = text), "--places", "--any-order", spoken)
  asked <- god_placed(god_call(args, text))
  read <- tables[intersect(names(tables), reads)]
  god_check_whole(read, asked$read)
  if (length(asked$sorted) && god_stands_sorted(tables[[source]], asked$sorted)) {
    args <- c(args, "--sorted")
    asked <- god_placed(god_call(args, text))
  }

  god_note_row_names(text, read)
  whole <- god_whole_numbers(read)
  parts <- god_in_parts(read, asked)
  # Rows may arrive in any order where R puts them in theirs, by their places. From a table in one
  # part they arrive in order, and then either way does.
  any_order <- if (is.null(parts) || !identical(asked$order, "place")) FALSE else if (parts$several) TRUE
  if (!is.null(parts) && parts$pivot) {
    # Its answer is in the query's own order, whichever its rows arrived in.
    away <- god_stand_parts(god_connection(whole, any_order = TRUE), parts)
    on.exit(away(), add = TRUE)
  }
  con <- god_connection(whole, any_order)
  if (is.null(parts)) {
    # The tables are unregistered again so that a name in one pipeline cannot be
    # found by the next one. A connection that quietly remembers is a connection
    # where a typo resolves to last week's data.
    #
    # **Each is unregistered from the moment it is registered, and only the
    # tables the pipeline reads are registered** (round 13). The unregistering
    # used to be set after the loop, so a table DuckDB could not take left the
    # ones before it on the connection, and every later `run()` naming them was
    # refused "View with name "sales" already exists!" until R restarted. A
    # table passed and never read was enough. It is told in god's words now,
    # naming the table, as Python's twin tells it.
    registered <- character()
    on.exit(
      for (name in registered) god_unregister(con, name),
      add = TRUE
    )
    for (name in names(read)) {
      table <- god_read_only(read[[name]], asked$read[[name]], asked$place[name])
      tryCatch(
        god_register(con, name, god_unfactored(table)),
        error = function(e) {
          god_unregister(con, name)
          god_stop(god_unregistrable(name, table, conditionMessage(e)), call. = FALSE)
        }
      )
      registered <- c(registered, name)
    }
  }
  # One refusal fires from inside the query rather than before it, `widen` on a
  # name it cannot place, so it arrives as the driver's error with the
  # grammar's words inside. It leaves here as the grammar's words alone.
  answer <- god_fetch(con, asked$sql, function(said) {
    matrix <- god_matrix_read(read, said)
    if (is.null(matrix)) god_refusal_inside(said) else matrix
  }, function(options) god_placed(god_call(c(args, options), text))$sql, god_asker(con, parts, isTRUE(parts$several) && identical(asked$order, "query")))
  if (whole) answer <- god_fitting_doubles(answer)
  answer <- god_put_together(god_in_letters(answer, asked, parts$texts), read, asked)
  answer <- god_logical_again(answer, unique(unlist(lapply(read, god_empty_columns))))
  god_in_their_order(answer, read, function() god_call(c(args, "--carried"), text))
}

# Row names the answer will not have, said with the line that keeps them
# (2026-12-24).
#
# **The engine reads a table's columns, and row names are not one**, so
# `mtcars |> take(5)` answered without the names of the cars and said nothing.
# It is a note and not a refusal, because the answer is right without them.
#
# **A sentence that summarizes is not told.** Its rows are new ones, so no name
# of an old row could stand beside them.
god_note_row_names <- function(text, tables) {
  if (any(grepl("\\bthen\\s+summarize\\b", paste(text, collapse = "\n")))) return(invisible(NULL))
  for (name in names(tables)) {
    table <- tables[[name]]
    lost <- god_row_names_lost(table)
    if (is.null(lost)) next
    called <- .god$own_name[[name]]
    fixed <- god_r_name(if (is.null(called)) "your_data" else called)
    free <- make.unique(c(names(table), "name"), sep = "_")[[length(table) + 1L]]
    message(sprintf(paste0(
      "note: %s has row names, such as `%s`. god reads only a table's columns, so the answer does ",
      "not have them. To keep them, make them a column: %s$%s <- rownames(%s)"
    ), if (is.null(called)) "the table" else paste0("`", called, "`"), lost, fixed, free, fixed))
  }
  invisible(NULL)
}

# The first of a table's row names, where they say something no column does, or
# NULL.
#
# **R makes row names of its own, and those are passed over.** They are whole
# numbers until rows are repeated or bound together, and then text: `1`, `1.1`.
# `split` and `rbind` write `East.2` for a row whose `region` is East already.
# But the names `tapply` gives, `4`, `6` and `8` for the cylinders, are numbers
# too and are the only place the groups are written, so numbers alone are not
# passed over.
god_row_names_lost <- function(table) {
  held <- .row_names_info(table, 0L)
  if (!is.character(held) || !length(held)) return(NULL)
  if (all(grepl("^(NA|[1-9][0-9]*)([.][0-9]+)?$", held))) {
    repeated <- sub("[.]1$", "", held[endsWith(held, ".1")])
    if (any(startsWith(held, "NA")) || any(repeated %in% held) || setequal(held, seq_along(held))) return(NULL)
  }
  for (names in list(held, sub("[.][^.]*$", "", held))) {
    for (column in as.list(table)) {
      # One value first, so a long table is not made text for nothing.
      if (identical(as.character(column[1L]), names[[1L]]) && identical(as.character(column), names)) return(NULL)
    }
  }
  held[[1L]]
}

# What the reader calls a table, kept for the note above. A sentence calls
# `my.data` `my_data`, and `run(..., p = heights)` calls `heights` `p`. NULL is a
# table the reader gave no name.
god_remember <- function(name, written) {
  known <- is.symbol(written) && !grepl("^[.][.]", as.character(written))
  .god$own_name[[name]] <- if (known) as.character(written)
}

# The rows a query answers with. `told` writes the refusal, from what the driver
# said. `written` writes the query again with the options it is given. `parts` is the tables, where they are not
# registered.
god_fetch <- function(con, sql, told, written, ask = god_asker(con, NULL)) {
  # See `god_said`: an error's first line is its own only while it is not wrapped.
  unwrapped <- options(cli.condition_width = Inf)
  on.exit(options(unwrapped), add = TRUE)
  tryCatch(
    withCallingHandlers(
      god_again_where_it_stops(sql, ask, written),
      warning = function(w) if (god_rows_miscounted(w)) invokeRestart("muffleWarning")
    ),
    error = function(e) god_stop(told(conditionMessage(e)), call. = FALSE)
  )
}

# The answer to a query, asked again in 64 bits where a number did not fit, and to say why where a text could not be read.
#
# **A table's own kind decided whether a sentence answered** (2026-12-24). R keeps
# a whole number in 32 bits, so `price * quantity` over 50,000 and 50,000 stopped
# here and answered in Python, whose tables keep one in 64. DuckDB stops rather
# than answer wrongly, so the plain query goes first, and every query that worked
# is the query it always was. The wide one is one more run for the sentences that
# need it.
#
# **So with a text that no conversion reads** (2026-12-28). The query with a line
# for each way a text may look is 15,000 letters for one `to_number`, and Spark
# works through it for every row.
god_again_where_it_stops <- function(sql, ask, written, options = character(), before = NULL) {
  tryCatch(ask(sql), error = function(stopped) {
    said <- conditionMessage(stopped)
    # Nothing runs after an error in a transaction of the reader's own.
    if (!is.null(before) && grepl("transaction is aborted", said, fixed = TRUE)) stop(before)
    option <- if (grepl("met the text", said, fixed = TRUE)) "--why" else if (grepl("overflow", said, ignore.case = TRUE)) "--wide"
    if (is.null(option) || option %in% options) stop(stopped)
    options <- c(options, option)
    query <- written(options)
    if (identical(query, sql)) stop(stopped)
    god_again_where_it_stops(query, ask, written, options, stopped)
  })
}

# **The one warning god keeps from its reader** (ruled 2026-11-10, round 13).
# On DuckDB 2.0, R's client runs a `widen` with no `giving` as several
# statements, then counts the rows it "affected" by turning the answer's first
# column into numbers, here the text of `region`, and warns `NAs introduced by
# coercion` under an answer that is right and holds no `NA` it made. A pivot
# written by hand warns the same way, and Python is never told. This is that
# warning and nothing else: R's own words for it, in the reader's language,
# raised from that one call of the client's.
god_rows_miscounted <- function(w) {
  call <- conditionCall(w)
  is.call(call) && identical(call[[1]], as.name("duckdb_post_execute")) &&
    identical(conditionMessage(w), gettext("NAs introduced by coercion", domain = "R"))
}

# Why DuckDB could not take a table, in the words Python's twin uses.
#
# Complex numbers are the column DuckDB has no kind for, and the one a reader
# is likeliest to meet, so they are named; anything else is DuckDB's own first
# line, after the table's name.
god_unregistrable <- function(name, table, said) {
  if (!is.null(ended <- god_ended(said))) return(ended)
  raw <- names(table)[vapply(table, is.raw, logical(1))]
  if (length(raw)) {
    return(sprintf(
      "DuckDB could not take the table `%s`: %s %s raw bytes, which DuckDB reads from no data frame. Leave %s out of the table, or convert %s first",
      name, if (length(raw) == 1L) sprintf("its column `%s`", raw) else sprintf("its columns %s", paste0("`", raw, "`", collapse = ", ")),
      if (length(raw) == 1L) "holds" else "hold",
      if (length(raw) == 1L) "it" else "them", if (length(raw) == 1L) "it" else "them"
    ))
  }
  complex <- names(table)[vapply(table, is.complex, logical(1))]
  if (length(complex)) {
    one <- length(complex) == 1L
    named <- paste0("`", complex, "`")
    listed <- if (one) named else paste(paste(utils::head(named, -1), collapse = ", "), "and", utils::tail(named, 1))
    return(sprintf(
      "DuckDB could not take the table `%s`: %s %s %s complex numbers, which DuckDB has no kind for. Leave %s out of the table, or convert %s first",
      name, if (one) "its column" else "its columns", listed, if (one) "holds" else "hold",
      if (one) "it" else "them", if (one) "it" else "them"
    ))
  }
  # **A list column is named, as the column DuckDB could not read** (2026-12-09).
  # DuckDB reads a list whose values are of one kind as a list column, and
  # refuses one that mixes them, `list(1, "a")`, in a line that said only
  # `std::exception`.
  #
  # **Only a list that mixes kinds is named** (found by a review): a list column
  # of one kind beside it was named too, and DuckDB reads that one.
  listed <- names(table)[vapply(table, function(column) {
    if (!is.list(column) || is.data.frame(column)) return(FALSE)
    kinds <- unique(vapply(Filter(Negate(is.null), column), function(value) class(value)[[1L]], ""))
    length(kinds) > 1L
  }, logical(1))]
  if (length(listed)) {
    one <- length(listed) == 1L
    named <- paste0("`", listed, "`")
    return(sprintf(
      "DuckDB could not take the table `%s`: %s %s %s a list on each row, and DuckDB reads a list column only when its values are all of one kind. Leave %s out of the table, or convert %s first",
      name, if (one) "its column" else "its columns",
      if (one) named else paste(paste(utils::head(named, -1), collapse = ", "), "and", utils::tail(named, 1)),
      if (one) "holds" else "hold", if (one) "it" else "them", if (one) "it" else "them"
    ))
  }
  line <- strsplit(trimws(said), "\n", fixed = TRUE)[[1]][[1]]
  sprintf("DuckDB could not take the table `%s`, so nothing was run. DuckDB said: %s", name, line)
}

# A refusal the query raised as it ran, in the grammar's words only.
#
# The engine begins every such refusal `illegal: `, and the driver puts words
# of its own around it: `Invalid Error: Invalid Input Error:` above it, and a
# context line, an error type and a pointer to `rlang::last_trace()` below it,
# each changing with the driver's version. Python's driver wraps it more
# lightly. The reader is shown the refusal from that word to the end of its
# line in both. An error with no such word is the driver's own, passed on whole.
#
# `who` ran the query, and `kept` is as much of the driver's words as is shown.
god_refusal_inside <- function(said, who = "DuckDB", kept = god_first_line(said)) {
  at <- regexpr("illegal: ", said, fixed = TRUE)
  if (at < 0) return(god_stopped(kept, who))
  line <- strsplit(substring(said, at), "\n", fixed = TRUE)[[1]][[1]]
  # On a line of its own, as every refusal the engine writes arrives, so R's
  # `Error:` stands above it rather than in front of it.
  paste0("\n", god_without_labels(sub("[[:space:]]*SQLSTATE: [[:alnum:]]+[[:space:]]*$", "", line)))
}

# A query stopped as it ran, in the words of what stopped it and nothing else.
#
# **What stops one is a value the checker could not see**, such as a number
# too large for `round_below` to make whole. DuckDB's words came with the query around them,
# which the reader never wrote, and here with rlang's `ℹ` lines and a kind of
# error of the driver's own in front: `Invalid Error: Conversion Error: …`.
# Both languages show the first line, from its last kind of error on.
god_stopped <- function(line, who) {
  if (!is.null(ended <- god_ended(line))) return(ended)
  kind <- "^[A-Z][A-Za-z]*( [A-Z][A-Za-z]*)* Error: "
  while (grepl(kind, line) && grepl(kind, sub(kind, "", line))) line <- sub(kind, "", line)
  paste0("\n", who, " stopped the query as it ran: ", line)
}

# What is said once DuckDB answers nothing more in this session, or NULL.
#
# **A query stopped with Ctrl-C can leave DuckDB so, seldom** (2026-12-26). Its R package takes
# every later query for one more on a connection that is still at work, on a new connection too, and
# only a new session answers.
god_ended <- function(said) {
  if (!grepl("already working on another query", said, fixed = TRUE)) return(NULL)
  paste0("\nDuckDB answers nothing more in this R session, because a query was stopped while it ran. ",
         "Save what you need, for example with `saveRDS`, and start R again")
}

# One connection, reused.
#
# Opening one per pipeline is a fresh process's worth of work for a query that
# takes a millisecond, and it announces itself on every open. The engine holds no
# state between pipelines — the tables are registered and unregistered around
# each one — so there is nothing for a shared connection to leak.
.god <- new.env(parent = emptyenv())
.god$own_name <- list()
# How many rows go to DuckDB in one data frame. A table of a million goes as eight. With fewer rows
# than this, more cores do not make up for the work of sharing the rows out.
.god$part <- 131072L
# And past how many rows its text is gone through for what can go by number, and how many different
# texts are too many to gain by it.
.god$long <- 50000L
.god$different <- 10000L

# DuckDB before 2.0 is refused, in the words Python's twin uses.
#
# **R asks for the version when it installs god and not when it loads it**: a
# package reached with `::` is never checked again. DuckDB 1.5.5 answered a
# `take_last` over a PostgreSQL table with no rows and no error (2026-12-23), so an
# old one is told of and not run on.
#
# The line in the message brings DuckDB ready-built. CRAN has none for Linux, where R would build it for a long time,
# and for an R older than about two years it has only a DuckDB that is refused here again.
god_check_duckdb <- function(version = getNamespaceVersion("duckdb")[[1L]], system = Sys.info()[["sysname"]]) {
  if (numeric_version(version) < "2.0.0") {
    god_stop(sprintf(paste0(
      "god needs DuckDB 2.0 or later, and this R has %s. Run ",
      "`install.packages(\"duckdb\", repos = \"https://packagemanager.posit.co/cran/latest%s\")`, and then start R again"),
      version, if (system == "Linux") paste0("/bin/linux/manylinux_2_28-", R.version$arch, "/", getRversion()[1L, 1:2]) else ""),
      call. = FALSE)
  }
}

#
# **A table holding bit64's whole numbers is read on a second connection**
# (2026-12-09), one that hands DuckDB's 64-bit whole numbers back as
# `integer64`, so each arrives and leaves exactly. See `god_whole_numbers`.
#
# **DuckDB hands an answer over from several cores at once only where it may come in any order**
# (2026-12-26), and then a query's own `ORDER BY` is lost as well: R's driver sends every query as a
# prepared one, and for those DuckDB 2.0.1 does not see that it sorts. `any_order` says which it is,
# and `NULL` that it does not matter this time.
#
# **A process made by a fork opens its own** (2026-12-26), as `parallel::mclapply` makes them. It
# holds its parent's connection and none of the threads that answer on it, so its first query never
# came back. The parent's is kept, because to close it waits for those threads too.
god_connection <- function(whole = FALSE, any_order = FALSE) {
  if (!identical(.god$process, Sys.getpid())) {
    .god$left <- c(.god$left, .god$con, .god$whole)
    .god$con <- .god$whole <- NULL
    .god$process <- Sys.getpid()
  }
  slot <- if (whole) "whole" else "con"
  if (is.null(.god[[slot]]) || !DBI::dbIsValid(.god[[slot]])) {
    # Times come back in UTC here, as the driver hands every POSIXct back,
    # and Python's connection is set to answer the same way. Setting the zone
    # here too would need DuckDB's time-zone extension, which R's driver does
    # not carry: the `SET` tried to download it, and failed without a network.
    #
    # **It keeps nothing for later, so it is told to use a temporary folder** (2026-12-26). DuckDB
    # asks at the console whether it may make `~/.duckdb`, and the first sentence somebody pasted
    # stopped at that question, with the next line taken for the answer.
    god_check_duckdb()
    apart <- if ("shared_home" %in% names(formals(duckdb::duckdb))) list(shared_home = FALSE)
    database <- do.call(duckdb::duckdb, c(list(environment_scan = TRUE), apart))
    .god[[slot]] <- if (whole) DBI::dbConnect(database, bigint = "integer64") else DBI::dbConnect(database)
    .god$any_order[[slot]] <- FALSE
  }
  if (!is.null(any_order) && !identical(.god$any_order[[slot]], any_order)) {
    tryCatch(
      DBI::dbExecute(.god[[slot]], paste("SET preserve_insertion_order =", if (any_order) "false" else "true")),
      error = function(e) god_stop(god_refusal_inside(conditionMessage(e)), call. = FALSE)
    )
    .god$any_order[[slot]] <- any_order
  }
  .god[[slot]]
}

#' The same pipeline, written in a language you already know
#'
#' A small vocabulary covers most of what people do and never all of it, so the
#' question is not whether you reach its edge but what happens when you do.
#'
#' @param pipeline The pipeline, as text.
#' @param as Which language. `"sql"`, `"spark"`, `"dplyr"`, `"pandas"`,
#'   `"polars"`, `"pyspark"`, or `"god"` itself. An unknown name is refused, and
#'   the message lists the real ones, so trust the message if this list is out of
#'   date.
#' @param ... Tables, named, if the one at the head is not in scope.
#' @return The code, as one text. It is shown as code when a line ends in it,
#'   and saving it in a name shows nothing. `print` shows it inside a function
#'   or a loop.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' show_as(sales |> keep(region == "West"), "dplyr")
#' #> sales |>
#' #>   filter((region == "West"))
#' show_as(sales |> keep(region == "West"), "sql")
#' #> WITH step0 AS (SELECT * FROM "sales"),
#' #>      step1 AS (SELECT * FROM step0 WHERE ("region" = 'West'))
#' #> SELECT * FROM step1
#' sentence <- show_as(sales |> take(1), "god")
#' sentence
#' #> sales
#' #>   then take 1
#' @export
show_as <- function(pipeline, as = "dplyr", ...) {
  again <- god_whole_names(sys.call(), c("pipeline", "as"), parent.frame())
  if (!is.null(again)) return(again$value)
  # **Only one name in quotes is a language.** Anything else reached R's own
  # words from inside the package, `NA` among them, and two names were handed
  # to the engine as two arguments, so it wrote the second as a pipeline.
  if (!(is.character(as) && length(as) == 1L && !is.na(as))) {
    god_stop(if (god_is_frame(as)) {
      "`show_as` takes the language to write second, and was given a table there. A table is passed by name, under any name but `as`, which is the language's own."
    } else {
      "`show_as` takes the language to write second, as one name in quotes such as `\"sql\"`, and what came second is not one."
    }, call. = FALSE)
  }
  asked <- god_asking(pipeline, list(...), parent.frame(), "show_as", "as")
  text <- god_call(c(asked$args, "--as", as), asked$sentence)
  # R reads the engine a line at a time and joins the lines, which drops the
  # last newline Python's text keeps. Put back, the two languages return the
  # same text, and the prompt no longer comes back on the code's last line.
  if (!endsWith(text, "\n")) text <- paste0(text, "\n")
  structure(text, class = c("god_written", "character"))
}

# **Returned and not printed, as in Python**, where the text is a string that
# shows itself as code. `x <- show_as(...)` printed the code while saving it
# until 2026-12-23, and Python's assignment printed nothing.
#
# **S4 has to be told that this class is a text**, or `DBI::dbGetQuery(con,
# show_as(p, "sql"))` finds no method for it. `methods` is imported for this
# one line.
setOldClass(c("god_written", "character"))

#' @export
print.god_written <- function(x, ...) {
  cat(x)
  # A text somebody edited can have lost its last newline.
  if (!all(endsWith(x, "\n"))) cat("\n")
  invisible(x)
}

#' What a pipeline does to the table, step by step
#'
#' **Nothing runs.** The grammar checks the whole sentence against the columns
#' before anything is executed, so this is a picture of what would happen, drawn
#' from the same reading that would refuse a column that is not there.
#'
#' Every step shows the table as it stands once that step has run, with the
#' columns it makes marked and the ones it takes away marked where they leave. A
#' second table gets a row of its own under the step that reads it, so a join
#' shows what crossed over and what matched. A sentence the grammar refuses is
#' still drawn, as far as it checked, with the refusal under the words that
#' stopped it — which is the question an error message on its own cannot answer.
#'
#' @param pipeline The pipeline, as text or as one built from the verbs.
#' @param ... Tables, named, if the one at the head is not in scope.
#' @return An object that prints as a ladder at the console and draws itself
#'   inside a rendered document. `format(x, "svg")` gives the picture as text,
#'   for writing to a file.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' show_steps(sales |> keep(region == "West") |> take(1))
#' # The table's columns, then one rung for each step with the columns it leaves.
#' @export
show_steps <- function(pipeline, ...) {
  # **Neither example on these two pages pastes the ladder it prints.** Its
  # rungs are box-drawing characters, and pdflatex cannot set them, so a pasted
  # ladder stopped `R CMD check` at the PDF manual. A comment says what it
  # prints instead; the suite compares `#>` lines, and a comment claims nothing.
  again <- god_whole_names(sys.call(), "pipeline", parent.frame())
  if (!is.null(again)) return(again$value)
  structure(
    god_asking(pipeline, list(...), parent.frame(), "show_steps"),
    class = "god_steps"
  )
}

#' @export
print.god_steps <- function(x, ...) {
  drawn <- format(x, "text")
  # R reads the engine's output a line at a time and joins it, which drops the
  # last newline. Without this the prompt comes back on the bottom rung of the
  # ladder.
  cat(drawn)
  if (!endsWith(drawn, "\n")) cat("\n")
  invisible(x)
}

#' The drawing as text
#'
#' @param x A drawing, from [show_steps()].
#' @param as `"text"` for the ladder, `"svg"` for the picture.
#' @param ... Unused.
#' @return The drawing, as one string.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' format(show_steps(sales |> take(1)))
#' # The same ladder as one string, its lines joined by newlines.
#' @export
format.god_steps <- function(x, as = "text", ...) {
  # `...` is the generic's, and nothing arrives in it on purpose: a misspelled
  # `as` landed here and the text ladder was drawn as though it were not there.
  extra <- list(...)
  if (length(extra)) {
    named <- names(extra)
    named[!nzchar(named)] <- "(unnamed)"
    god_stop(sprintf("`format` on a drawing takes `as` and nothing else, and was also given %s",
                 paste0("`", named, "`", collapse = ", ")), call. = FALSE)
  }
  # The engine says which ways of drawing there are, and refuses the rest. A
  # list here would be a second copy of one, and the second copy is the one that
  # goes stale.
  god_call(c(.subset2(x, "args"), "--draw", as), .subset2(x, "sentence"))
}

# Which tables does this pipeline read, and how are they described to the
# grammar?
#
# **Shared by everything that asks the grammar about a pipeline rather than
# running it.** The two callers used to carry a copy each, and a copy of a lookup
# is how one of them ends up resolving a table the other does not.
god_asking <- function(pipeline, tables, here, called, own = character()) {
  # A pipeline built from the native verbs already carries its tables and knows
  # what they are called, so there is nothing to look up.
  if (inherits(pipeline, "god_pipeline")) {
    god_check_tables(tables, own)
    god_warn_unread(names(tables), names(.subset2(pipeline, "tables")))
    return(list(
      args = c(columns_args(.subset2(pipeline, "tables"), .subset2(pipeline, "source"), asked = god_written(pipeline)),
               "--language", "r"),
      sentence = god_written(pipeline)
    ))
  }

  # The same lookup `run` does, and for the same reason: since `join`, a
  # sentence can name more than one table, so every name the grammar reports
  # is resolved rather than only the head.
  resolved <- god_resolve(pipeline, tables, here, called, own)
  list(args = columns_args(resolved$tables, resolved$sources[[1]], asked = pipeline), sentence = pipeline)
}

#' The query a pipeline becomes
#'
#' @param pipeline The pipeline, as text.
#' @param columns The table's columns, as `name:type` separated by commas.
#' @return The query, as text.
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' cat(god_sql("sales then take 1", "region:text,revenue:number"))
#' #> WITH step0 AS (SELECT * FROM "sales"),
#' #>      step1 AS (SELECT * FROM step0 LIMIT 1)
#' #> SELECT * FROM step1
#' @export
god_sql <- function(pipeline, columns) {
  # Each is one text the engine is handed as it is (round 14): a table for the
  # columns was handed as one argument per value, and the engine read the
  # second as a pipeline and printed its whole usage.
  if (!is.character(pipeline) || length(pipeline) != 1L) {
    god_stop(sprintf("`god_sql` takes the pipeline as one text, and this is %s", god_handed(pipeline)),
         call. = FALSE)
  }
  if (!is.character(columns) || length(columns) != 1L) {
    god_stop(sprintf("`god_sql` takes the columns as one text, as in \"region:text,revenue:number\", and this is %s",
                 god_handed(columns)), call. = FALSE)
  }
  god_call(c("--columns", columns), pipeline)
}

# -- talking to the grammar -------------------------------------------------

# Which table does this pipeline read? Asked rather than worked out.
god_needs <- function(pipeline) {
  out <- god_call("--needs", pipeline)
  names <- trimws(strsplit(out, "\n", fixed = TRUE)[[1]])
  names[nzchar(names)]
}

# How the tables are described to the grammar.
#
# The head table's columns go in bare, and any other table names itself first.
# One flag with two shapes rather than two flags, because the second shape only
# exists for `join` and a pipeline without one should not have to know about it.
#
# `own` marks the columns R can give back itself: see `god_own`. `asked` is the sentence, where another library's word may stand in it.
columns_args <- function(tables, source, own = FALSE, asked = "") {
  many <- grepl(god_asks_of_many, asked, perl = TRUE)
  args <- c("--columns", columns_of(tables[[source]], own, many))
  for (name in names(tables)) {
    if (!identical(name, source)) {
      args <- c(args, "--columns", sprintf("%s=%s", name, columns_of(tables[[name]], own, many)))
    }
  }
  # What a database needs of its query, in the engine's own flags.
  needs <- lapply(tables, function(table) if (god_is_there(table)) table$needs)
  c(args, unique(unlist(needs, use.names = FALSE)), god_clocks(tables), god_groups(tables[[source]]))
}

# What R asks of many rows at once, whose line in god's words depends on whether a column has gaps (2026-12-28). No sentence of god's own
# has one of them, so the columns are looked through only on the way to a refusal.
# So has a question in a step of dplyr's, for `%in%` and `grepl` say no where there is nothing.
god_asks_of_many <- '(?:^|\\bthen )(?:filter|subset|mutate|transform|transmute) |(?<![\\w".])(?:any|all|every|sum|mean|median|sd|max|min|duplicated|anyDuplicated|min_rank|dense_rank|which\\.max|which\\.min|some_of)\\('

# The columns that a table is grouped by, as `--groups` takes them. dplyr keeps them beside the table, in a table of their own with
# the rows of each group in `.rows`.
#
# **The answer is for the whole table where a step names no `by`** (2026-12-27), whatever `group_by()` was asked before, and nothing
# said so. The engine says it at the first step that could have worked in the groups. Python and Julia hand over a table in groups as
# something else than a table, and are refused with the same step.
god_groups <- function(table) {
  if (!inherits(table, "grouped_df")) return(NULL)
  groups <- setdiff(names(attr(table, "groups")), ".rows")
  if (length(groups)) c("--groups", paste(god_column_name(groups), collapse = ","))
}

# Each column of times that a table keeps in a zone other than UTC, as `--clock` takes it: the table, the column, its zone, and
# the line that takes the zone away.
#
# **A time made with no zone has the session's** (2026-12-27). `as.POSIXct("2026-01-15 08:30")` is 14:30 in UTC to a reader in
# Chicago, so `hour` said 14 of it, and nothing said why. The engine says so where a sentence reads such a clock. `strptime` gives a
# `POSIXlt`, which is the same time in another form.
god_clocks <- function(tables) {
  args <- character()
  for (name in names(tables)) {
    table <- tables[[name]]
    if (god_is_there(table)) next
    for (j in which(vapply(table, inherits, logical(1), "POSIXt"))) {
      zone <- attr(table[[j]], "tzone")[1L]
      # `TZ` first, as R itself reads it: `Sys.timezone()` goes on saying the first zone that it found.
      if (is.null(zone) || is.na(zone) || !nzchar(zone)) zone <- Sys.getenv("TZ")
      if (!nzchar(zone)) zone <- Sys.timezone()
      if (is.na(zone) || zone %in% c("UTC", "GMT", "Etc/UTC", "Etc/GMT", "UCT", "Zulu")) next
      called <- .god$own_name[[name]]
      whose <- paste0(god_r_name(if (is.null(called)) "your_data" else called), "$", god_r_name(names(table)[[j]]))
      said <- c(god_column_name(c(name, names(table)[[j]], zone)), sprintf('%s <- as.POSIXct(as.POSIXlt(%s), tz = "UTC")', whose, whose))
      args <- c(args, "--clock", paste(said, collapse = ","))
    }
  }
  args
}

# The one place a process is started.
#
# A refusal arrives on stderr already rendered, with its caret, and becomes the R
# error verbatim. Wrapping it in "god-cli failed (exit 2)" would replace a
# message written for a person with one written for a program.
#
# **A sentence asked again over the same columns is not asked twice** (2026-12-25). The
# engine sees no table, so its answer can depend on nothing else, and to start it was most
# of what a pipeline over a small table cost. Its notes are said again with the answer. A
# refusal is not kept.
god_call <- function(args, pipeline) {
  binary <- god_binary()
  if (sum(nchar(args, type = "bytes")) > 100000L) return(god_ask(binary, args, pipeline)$said)
  # The file's own time, so an engine built again in the middle of a session is asked.
  key <- paste(c(binary, as.numeric(file.mtime(binary)), args, pipeline), collapse = "\r")
  answer <- .god$answered[[key]]
  if (is.null(answer)) {
    answer <- god_ask(binary, args, pipeline)
    if (length(.god$answered) >= 200L) .god$answered <- list()
    .god$answered[[key]] <- answer
  } else if (length(answer$messages)) {
    message(paste(answer$messages, collapse = "\n"))
  }
  answer$said
}

god_ask <- function(binary, args, pipeline) {
  said <- god_ask_library(god_library(binary), args, pipeline)
  if (is.null(said)) said <- god_ask_program(binary, args, pipeline)
  status <- said$status
  messages <- said$messages
  # **An engine built before `--language` is asked again without it**
  # (2026-12-08). It refused the flag the binding added, so every verb stopped
  # on an option the reader never wrote. Without it, the engine answers and a
  # refusal's examples come in the text form. Only an engine built by hand
  # from an older tree meets this, because the package carries its own.
  spoken <- match("--language", args)
  if (status != 0 && !is.na(spoken) &&
      any(grepl("`--language` is not an option", messages, fixed = TRUE))) {
    return(god_ask(binary, args[-c(spoken, spoken + 1L)], pipeline))
  }
  # One from before `--clock` or `--groups` has no such note.
  for (note in c("--clock", "--groups")) {
    if (status != 0 && any(grepl(sprintf("`%s` is not an option", note), messages, fixed = TRUE))) {
      at <- which(args == note)
      return(god_ask(binary, args[-c(at, at + 1L)], pipeline))
    }
  }
  # One from before `--why` has the lines in every query, or none of them.
  if (status != 0 && any(grepl("`--why` is not an option", messages, fixed = TRUE))) return(god_ask(binary, args[args != "--why"], pipeline))
  # And one from before `--places` answers with the whole table.
  if (status != 0 && any(grepl("`--places` is not an option", messages, fixed = TRUE))) {
    columns <- which(args == "--columns") + 1L
    args[columns] <- gsub("(:[a-z-]+)[?]?[+]?(,|$)", "\\1\\2", args[columns])
    return(god_ask(binary, args[!args %in% c("--places", "--any-order")], pipeline))
  }
  if (status != 0) {
    unset <- god_engine_fix(binary)
    if (!length(messages)) {
      god_stop(sprintf("the engine at %s could not be started%s", binary, unset), call. = FALSE)
    }
    # **The shell's words are not the engine's** (round 15): a file that will
    # not run was passed on as `sh: <path>: Permission denied`. The shell
    # exits 126 for a file it cannot run and 127 for one it cannot find, and
    # the engine itself exits 1 or 2, so the reason is told as Python tells
    # it.
    if (status %in% c(126L, 127L)) {
      reason <- sub(".*: ", "", messages[[length(messages)]])
      god_stop(sprintf("the engine at %s could not be started: %s%s", binary, reason, unset), call. = FALSE)
    }
    god_stop("\n", paste(if (!is.na(spoken)) god_held_advice(messages) else messages, collapse = "\n"), call. = FALSE)
  }
  # An assumption is not a failure and never stops anything, but it is never
  # silent either.
  if (length(messages)) message(paste(messages, collapse = "\n"))

  list(said = said$out, messages = messages)
}

# The engine as a library beside the program, or NULL where the program is to be started.
#
# **To start it took longer than most answers do**: 7 ms a sentence (2026-12-26), where a million
# rows are grouped in 5. The library is the same engine, called in this process.
#
# It is used only as the other half of that program. One made well before the program is from an
# earlier build, and one that changed since this session loaded it would leave two engines in it.
god_library <- function(binary) {
  path <- file.path(dirname(binary), god_library_name())
  made <- as.numeric(file.mtime(c(path, binary)))
  if (anyNA(made) || made[[1L]] < made[[2L]] - 60) return(NULL)
  library <- .god$libraries[[path]]
  if (is.null(library)) {
    library <- tryCatch({
      loaded <- dyn.load(path)
      address <- function(name) getNativeSymbolInfo(name, loaded)$address
      list(made = made[[1L]], ask = address("god_engine_answer"), release = address("god_engine_release"))
    }, error = function(e) list(made = NA))
    .god$libraries[[path]] <- library
  }
  if (identical(library$made, made[[1L]])) library
}

god_library_name <- function() {
  if (identical(.Platform$OS.type, "windows")) return("god_engine.dll")
  if (startsWith(R.version$os, "darwin")) "libgod_engine.dylib" else "libgod_engine.so"
}

# What the engine writes, what it says and its exit code, or NULL for a question it leaves to the
# program, such as a very long one.
god_ask_library <- function(library, args, pipeline) {
  if (is.null(library)) return(NULL)
  said <- .Call(C_god_engine, library$ask, library$release, enc2utf8(c(args, paste(pipeline, collapse = "\n"))))
  if (!is.null(said)) list(out = god_unended(said[[1L]]), messages = strsplit(said[[2L]], "\n", fixed = TRUE)[[1L]], status = said[[3L]])
}

god_ask_program <- function(binary, args, pipeline) {
  out <- tempfile()
  err <- tempfile()
  on.exit(unlink(c(out, err)), add = TRUE)

  # **A table too wide for the command line sends its column lists in a
  # file.** macOS allows a megabyte of arguments and environment together, and
  # a table of sixty thousand columns passed it: the engine never started, and
  # the reader was shown R's own error about a temporary file. One list per
  # line, which is what `--columns-from` reads; a newline in a name is written
  # `%0A`, so a name cannot break a line.
  if (sum(nchar(args, type = "bytes")) > 100000L) {
    at <- which(args == "--columns")
    listing <- tempfile(fileext = ".columns")
    on.exit(unlink(listing), add = TRUE)
    writeLines(enc2utf8(args[at + 1L]), listing, useBytes = TRUE)
    args <- c("--columns-from", listing, args[-c(at, at + 1L)])
  }

  # `system2` pastes its arguments into a command line without quoting, so a
  # column called `order date` used to split the schema at the space and the
  # engine answered with its usage text. Quoted, a name may hold anything a
  # data frame allows.
  status <- system2(
    binary, shQuote(args),
    stdout = out, stderr = err,
    input = pipeline
  )
  # The status first: an engine that never started wrote no stderr, and
  # reading it first answered with R's error about a missing temporary file.
  text <- if (file.exists(out)) rawToChar(readBin(out, "raw", file.size(out))) else ""
  Encoding(text) <- "UTF-8"
  messages <- if (file.exists(err)) readLines(err, warn = FALSE, encoding = "UTF-8") else character()
  list(out = god_unended(text), messages = messages, status = status)
}

# A text without the newline it ends with.
god_unended <- function(text) if (endsWith(text, "\n")) substr(text, 1L, nchar(text) - 1L) else text

# The names in a verb's call that hold a plain value in the session, noted for
# the refusal that may want them.
#
# **Whether a name is a column is the engine's question**, asked when the
# pipeline runs, and by then the scope it was written in is gone. So the verb
# notes which bare names held a value, and why the value was not used: `"names"`
# where a column's name goes, `"many"` where it held several texts, which are
# asked for with `where`, and `"was"` for a column the table once had.
god_note_held <- function(expressions, here) {
  names <- unique(unlist(lapply(expressions, all.names, functions = FALSE)))
  for (name in names[nzchar(names)]) {
    held <- if (name %in% c(".", "T", "F", "pi")) NULL else god_held(name, here)
    god_note(name, if (is.character(held) && length(held) > 1L) "many" else if (is.atomic(held) && length(held) > 0L) "names")
  }
  invisible(NULL)
}

god_note <- function(name, why) {
  .god$held <- c(.god$held[setdiff(names(.god$held), name)], if (!is.null(why)) stats::setNames(why, name))
}

# What the engine said, with what is to be done about a name or a call that it could not know: a
# value the session holds where a column's name goes, or a function of R's.
god_held_advice <- function(messages) {
  advice <- function(...) c(messages, sub("^\n", "", sprintf(...)))
  # **A call of R's own is told where its answer goes**, and not the whole vocabulary (2026-12-26).
  # `Sys.Date()` was told fifty words, and this after them.
  known <- "there is no function called `([^`]+)`\\.( Did you mean `[^`]+`\\?)? The grammar has"
  called <- regmatches(messages, regexec(known, messages))
  called <- intersect(unlist(lapply(called, function(m) if (length(m)) m[[2L]])), names(.god$calls))
  if (length(called)) {
    line <- grep(known, messages)[[1L]]
    said <- .god$calls[[called[[1L]]]]
    messages[[line]] <- paste0(sub("\\.( Did you mean `[^`]+`\\?)? The grammar has: .*$", "", messages[[line]]), ". ", said)
    return(messages)
  }
  asked <- regmatches(messages, regexec("there is no column called `([^`]+)`", messages))
  name <- unlist(lapply(asked, function(m) if (length(m) == 2L) m[[2L]]))
  name <- intersect(name, names(.god$held))
  if (!length(name)) return(messages)
  name <- name[[1L]]
  if (identical(.god$held[[name]], "was")) {
    return(advice(paste0(
      "\nYour session holds a `%s` too. The table began with a column of that name, so the name is not ",
      "read from the session. Give the value a name no column has"
    ), name))
  }
  # A step that takes its columns by name alone has no question to ask.
  if (identical(.god$held[[name]], "many") && any(grepl("^ *[0-9]+ \\|.* (by|sort) \\[", messages))) {
    return(advice(
      "\n`%s` is a value your session holds, with several names in it, and this place takes the names themselves. The text form can take them from `%s`: %s",
      name, name, god_names_in_text(name, if (any(grepl("^ *[0-9]+ \\|.* by \\[", messages))) "by" else "sort")
    ))
  }
  if (identical(.god$held[[name]], "many")) {
    step <- unlist(regmatches(messages, regexec("^ *[0-9]+ \\|\\s+then ([a-z_]+)", messages)))
    line <- if ("drop_missing" %in% step) "keep(where_every(is_in(name, %s), !is_missing(value)))"
            else if ("lengthen" %in% step) "lengthen(where(is_in(name, %s)))" else "pick(where(is_in(name, %s)))"
    return(advice(paste0(
      "\n`%s` is a value your session holds, with several names in it. To choose the columns they name, ",
      "ask whether each column's name is one of them: ", line
    ), name, name))
  }
  advice(paste0(
    "\n`%s` is a value your session holds, and this place takes the name of a column. To use the column ",
    "whose name `%s` holds, put it in as you build the pipeline: eval(bquote(sales |> sort(.(as.name(%s)))))"
  ), name, name, name)
}

# What to do about an engine that could not be started, by where it came from.
#
# **Where `GOD_CLI` chose the engine, the fix is to unset it** (round 15): the
# warning before said it was used, as asked, and nothing after said it never
# answered. **Where the package carries it, the fix is to install the package
# again** (2026-12-09, owed since round 17): the refusal named the file and
# nothing to do about it. A build in a source tree is built again. One found
# on the PATH is the reader's own, and nothing is guessed about it.
god_engine_fix <- function(binary) {
  if (identical(Sys.getenv("GOD_CLI", ""), binary)) {
    return(". GOD_CLI names it: unset GOD_CLI to use the engine this package carries")
  }
  here <- normalizePath(dirname(binary), mustWork = FALSE)
  if (identical(here, normalizePath(file.path(system.file(package = "god"), "bin"), mustWork = FALSE))) {
    return(". It is the engine this package carries: installing god again puts a working one back")
  }
  if (identical(basename(here), "release") && identical(basename(dirname(here)), "target")) {
    return(". It is a build in a source tree: build it again with `cargo build --release`")
  }
  ""
}

# What the engine is called on this machine.
#
# Windows is the only platform that spells it differently, and it spells it
# differently in three places at once: the copy `configure.win` bundles, the file
# a walk-up finds in `target/release/`, and anything already on the PATH. So the
# name is decided once here rather than written out at each site. A per-site copy
# is how a Windows package installs perfectly and then cannot find the engine it
# just installed — the install and the lookup would each be right about a
# different name.
god_exe <- function() {
  if (identical(.Platform$OS.type, "windows")) "god-cli.exe" else "god-cli"
}

god_binary <- function() {
  # The order is the contract, and Python resolves in the same order. An
  # explicit `GOD_CLI` always wins. A source tree's own build outranks the
  # bundled copy, because an engine staged into `inst/bin` lingers beside the
  # source after an in-place install, exactly as old as it — bundled first is
  # how a harness spends a day testing last week's engine. The bundled engine
  # is the installed package's answer; the working directory's tree and the
  # PATH come last, because neither has a reason to match this copy of the
  # binding. The walk-ups exist **because the message below names
  # `cargo build --release`**, and a message that names a fix the code then
  # ignores is worse than no message.
  named <- Sys.getenv("GOD_CLI", "")
  if (nzchar(named)) {
    # **A `GOD_CLI` that names no engine is refused, never passed over.** It
    # was skipped in silence until 0.3.0, so a reader who mistyped it got the
    # bundled engine and was never told the variable did nothing; and a folder,
    # which exists, was started and failed in the shell's words.
    if (dir.exists(named)) {
      god_stop(sprintf(
        "GOD_CLI is set to `%s`, which is a folder, not the engine. Point it at the god-cli file inside, or unset it to use the engine this package carries",
        named
      ), call. = FALSE)
    }
    if (!file.exists(named)) {
      god_stop(sprintf(
        "GOD_CLI is set to `%s`, and no file is there. Point it at a god-cli, or unset it to use the engine this package carries",
        named
      ), call. = FALSE)
    }
    god_say_named_version(named)
    return(named)
  }

  beside_source <- god_walk_up(dirname(god_source_dir()))
  if (!is.null(beside_source)) return(beside_source)

  bundled <- system.file("bin", god_exe(), package = "god")
  if (nzchar(bundled) && file.exists(bundled)) return(bundled)

  beside_cwd <- god_walk_up(getwd())
  if (!is.null(beside_cwd)) return(beside_cwd)

  on_path <- unname(Sys.which(god_exe()))
  if (nzchar(on_path)) return(on_path)

  god_stop(
    "the god engine was not found. Build it with `cargo build --release`, or point GOD_CLI at it",
    call. = FALSE
  )
}

# **An engine `GOD_CLI` names is used, and said once if it is another
# version.** The install refuses one; at run time it is the reader's own
# choice, so it is honored, and a reader who set it a release ago is told once
# a session, not once a pipeline. Ruled 2026-10-28. **Once for each engine
# named**, not once for the session: a reader who points it somewhere else
# partway through is asked about the new one too.
god_say_named_version <- function(named) {
  if (named %in% .god$named_checked) return(invisible(NULL))
  .god$named_checked <- c(.god$named_checked, named)
  said <- tryCatch(suppressWarnings(system2(named, "--version", stdout = TRUE, stderr = TRUE)),
                   error = function(e) NULL)
  # **An engine that cannot be started, or stops with nothing to say, is not
  # called too old** (round 16). The version check read both as an engine too
  # old to say its version, and said it was used, as asked, beside the
  # refusal of the call itself, which says it could not be started and how
  # to stop GOD_CLI naming it. That call speaks for them, as `god_call` reads
  # them: status 126 or 127, or a failure with nothing said.
  status <- attr(said, "status")
  if (is.null(said) || (!is.null(status) && (status %in% c(126L, 127L) || !any(nzchar(trimws(said)))))) {
    return(invisible(NULL))
  }
  version <- if (length(said) && startsWith(said[[1L]], "god-cli")) {
    trimws(sub("^god-cli", "", said[[1L]]))
  } else ""
  if (identical(version, as.character(utils::packageVersion("god")))) return(invisible(NULL))
  which <- if (nzchar(version)) paste("god-cli", version) else "an engine too old to say its version"
  warning(sprintf(
    "god: GOD_CLI is set to `%s`, which is %s, and this package is %s. It is used, as asked; an engine of another version answers with another grammar",
    named, which, as.character(utils::packageVersion("god"))
  ), call. = FALSE)
  invisible(NULL)
}

# `target/release/god-cli`, in this directory or any above it.
god_walk_up <- function(start) {
  directory <- normalizePath(start, mustWork = FALSE)
  repeat {
    candidate <- file.path(directory, "target", "release", god_exe())
    if (file.exists(candidate)) return(candidate)
    parent <- dirname(directory)
    if (identical(parent, directory)) break
    directory <- parent
  }
  NULL
}

# Where this file is, when there is a source tree to have one.
god_source_dir <- function() {
  own <- getNamespaceInfo("god", "path")
  if (is.character(own) && nzchar(own)) own else getwd()
}

# -- describing a table -----------------------------------------------------

# A table's columns, in the grammar's words.
#
# **This is the one thing the launcher knows that the grammar does not**: what R
# calls a column's type. The mapping is deliberately coarse, because the grammar
# draws only the distinctions that change whether a sentence is legal, and a type
# it has no opinion about passes every test rather than failing them.
#
# A `?` stands on a date that is empty in some rows, and with `gaps` on every other column that is, or that is not here to be asked.
columns_of <- function(table, own = FALSE, gaps = FALSE) {
  held <- god_columns(table)
  kinds <- vapply(held, god_type, character(1))
  # A table asked of a connection arrives with no rows, and its kinds are the
  # database's own.
  if (god_is_there(table)) {
    kinds[names(held) %in% table$narrow] <- "narrow-number"
    if (gaps) kinds <- paste0(kinds, ifelse(kinds %in% c("date", "timestamp"), "", "?"))
  } else {
    kinds[vapply(held, god_is_empty, logical(1))] <- "empty-truth"
    # A date that is empty in some rows does not say which row came first, and an example does not sort by it.
    looked <- which(gaps | kinds %in% c("date", "timestamp"))
    empty <- looked[vapply(held[looked], anyNA, logical(1))]
    kinds[empty] <- paste0(kinds[empty], "?")
    if (own) kinds <- paste0(kinds, c("", "+")[1L + god_own(table)])
  }
  paste(sprintf("%s:%s", god_column_name(names(held)), kinds), collapse = ",")
}

# A column's name as `--columns` carries it, whole. The list is built from `,`,
# `=` and `:`, and the engine trims the spaces a person types around them, so
# those characters, `%` itself and every space are written as `%XX`, which the
# engine decodes after trimming. Without it `price (USD, net)` was cut at its
# comma, and a column called ` revenue` lost its space and was checked as one
# called `revenue`. Python's half writes the same.
god_column_name <- function(name) {
  for (swap in list(c("%", "%25"), c(",", "%2C"), c("=", "%3D"), c(":", "%3A"),
                    c(" ", "%20"), c("\t", "%09"), c("\n", "%0A"), c("\r", "%0D"))) {
    name <- gsub(swap[[1L]], swap[[2L]], name, fixed = TRUE)
  }
  name
}

god_type <- function(column) {
  # **A POSIXct carries a time and a Date does not, and the grammar now knows
  # the difference.** One word depends on it, `hour`, and telling them apart
  # here is what lets the checker refuse an hour a plain date cannot answer.
  # Everything else treats the two as one kind, and `kind` reports both as
  # "date", so a sentence selecting date columns is unaffected.
  if (inherits(column, c("POSIXct", "POSIXt"))) return("timestamp")
  if (inherits(column, "Date")) return("date")
  if (is.logical(column)) return("truth")  # nothing but `NA` is `columns_of`'s
  # R keeps a whole number in 32 bits, and one that is not whole in 64. The engine
  # works with both alike, and needs to know which it is for the query it writes
  # when a number does not fit: see `god_again_where_it_stops`.
  if (is.numeric(column)) return(if (is.integer(column)) "narrow-number" else "number")
  if (is.character(column)) return("text")
  # A factor is text with a fixed set of values, and the grammar has no opinion
  # about the fixed set. `god_unfactored` hands it to the engine as that text.
  if (is.factor(column)) return("text")
  "unknown"
}

# **A matrix is not a column, though R lets a table hold one** (2026-12-09).
# DuckDB takes it as an array, and a query reading it came back as its R
# client's advice to reconnect with `array = "matrix"`, or as a comparison of
# `INTEGER[2]`, naming neither the table nor the column. A column holds one
# value on each row, and a matrix holds several. It is named only when a query
# that reads it fails: a table carrying one the pipeline never reads answers,
# as it always did (found by a review). A data frame inside a table also has
# two dimensions, and DuckDB reads it whole, so it is not a matrix here.
god_matrix_read <- function(tables, said) {
  if (!grepl("array|\\[[0-9]*\\]", said, ignore.case = TRUE)) return(NULL)
  for (name in names(tables)) {
    table <- tables[[name]]
    if (!is.data.frame(table)) next
    wide <- names(table)[vapply(table, function(column)
      length(dim(column)) >= 2L && !is.data.frame(column), logical(1))]
    if (!length(wide)) next
    one <- length(wide) == 1L
    named <- paste0("`", wide, "`")
    listed <- if (one) named else paste(paste(utils::head(named, -1), collapse = ", "), "and", utils::tail(named, 1))
    return(sprintf(
      "DuckDB could not read the table `%s`: %s %s %s, and a column of a table holds one value on each row. Split %s into columns first, or leave %s out of the table",
      name, if (one) "its column" else "its columns", listed, if (one) "is a matrix" else "are matrices",
      if (one) "it" else "them", if (one) "it" else "them"
    ))
  }
  NULL
}

# **bit64's whole numbers are read exactly, both ways** (2026-12-09).
# `integer64` keeps each value's bits inside a double. DuckDB's R client before
# 2.0 read those bits as the double they spell, so `1` arrived as 4.9e-324 and
# `keep(id == 1)` kept no row, without a word; 2.0 reads them as whole numbers
# but hands each back as a double, which rounds any past 2^53, and an
# identifier rounded is another identifier. `data.table::fread` makes such a
# column for whole numbers past 2^31. So a table holding one is read on a
# connection asking for `integer64` back, exact both ways, and
# `god_fitting_doubles` turns each answer column a double holds exactly back
# into the doubles R reads every other whole number as.
#
# Whether any table holds one. Refused only when bit64 is not there to read it.
god_whole_numbers <- function(tables) {
  for (name in names(tables)) {
    table <- tables[[name]]
    if (!is.data.frame(table)) next
    wide <- which(vapply(table, inherits, logical(1), "integer64"))
    if (!length(wide)) next
    if (!requireNamespace("bit64", quietly = TRUE)) {
      god_stop(sprintf(
        "DuckDB could not take the table `%s`: its column `%s` holds bit64's whole numbers, and bit64 is not installed to read them. Install it, or convert the column first",
        name, names(table)[[wide[[1L]]]]
      ), call. = FALSE)
    }
    return(TRUE)
  }
  FALSE
}

# Each `integer64` column of an answer that a double holds exactly, as doubles.
# One with a whole number past 2^53 stays `integer64`, the kind it came in as.
god_fitting_doubles <- function(answer) {
  for (j in which(vapply(answer, inherits, logical(1), "integer64"))) {
    values <- suppressWarnings(as.double(answer[[j]]))
    exact <- bit64::as.integer64(values) == answer[[j]]
    if (all(exact | is.na(answer[[j]]))) answer[[j]] <- values
  }
  answer
}

# **Every refusal is a condition of class `god_error`** (2026-12-05), as
# Python's is a `GodError`. It was a plain `simpleError`, so a handler could
# not tell a refusal from any other error by its class:
# `tryCatch(collect(p), god_error = function(refusal) ...)` now can. Errors R
# raises itself, such as a misspelled argument, keep R's own class.
god_stop <- function(..., call. = FALSE, domain = NULL) {
  given <- list(...)
  if (length(given) == 1L && inherits(given[[1L]], "condition")) {
    condition <- given[[1L]]
    class(condition) <- unique(c(setdiff(class(condition), c("error", "condition")), "god_error", "error", "condition"))
    stop(condition)
  }
  stop(structure(
    class = c("god_error", "error", "condition"),
    list(message = .makeMessage(..., domain = domain), call = NULL)
  ))
}

# A pipeline is a sentence, so R's arithmetic has nothing to work on in one.
#
# **magrittr's `add` is R's `+`** (2026-12-05), and magrittr attached after
# god puts it in front of god's `add`: `sales |> keep(revenue > 1) |>
# add(n = 1)` is R's `+` on a pipeline, and was told "non-numeric argument to
# binary operator". Where the masking is what happened, the refusal says so.
#
# **Only arithmetic on a pipeline reaches this** (2026-12-06). This comment
# cited `sales |> add(n = 1)`, which never does: `sales` is a data frame, so
# R's `+` goes to the data frame's own method and this is not asked. The
# startup notice said when magrittr is attached after god is what covers a
# data frame.
#' @export
Ops.god_pipeline <- function(e1, e2) {
  masked <- identical(.Generic, "+") && "package:magrittr" %in% search() &&
    match("package:magrittr", search()) < match("package:god", search(), nomatch = length(search()) + 1L)
  if (masked) {
    god_stop(
      "`add` here is magrittr's, which is R's `+`: magrittr was attached after god, so its `add` stands in front of god's. Write god::add(...), or attach god after magrittr"
    )
  }
  god_stop(sprintf(
    "a pipeline is a sentence, not a column of values, so `%s` has nothing to work on. Inside a verb, `%s` works on the columns: add(margin = revenue - cost)",
    .Generic, .Generic
  ))
}

