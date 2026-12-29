# How a table's rows go to DuckDB, and how an answer's come back.
#
# **The engine says how little of each is needed, and this file does it.** Which columns the query
# reads, which of the reader's own rows the answer is made of and what puts them in order are
# lines above the query (`god-core/src/places.rs`), so no rule about any of it is written here.
#
# **What took the time was not the question.** DuckDB groups a million rows in 5 ms, and R handed
# them over on one core, made every text of an answer again and picked rows one by one
# (2026-12-26). So a long table goes as several, and `src/god.c` does the rest on every core.

# The columns of a table that its answer can take from it, or NULL for none.
#
# **An answer made of rows the reader already holds does not have to be sent back**
# (2026-12-25). R makes every text of an answer again, one by one, so a column added to a
# million rows took 69 ms when the engine answered with the whole table and 13 when it
# answered with the new column. Which columns of an answer those are is the engine's to say.
# This says only which kinds come back as they went in: plain numbers, text and yes or no, a
# date, and a factor. A column of any other class is answered by the query.
god_own <- function(table) {
  if (!is.data.frame(table)) return(NULL)
  vapply(table, function(column) {
    held <- attributes(column)
    if (is.null(held)) return(typeof(column) %in% c("logical", "integer", "double", "character"))
    if (is.factor(column)) return(setequal(names(held), c("levels", "class")))
    is.double(column) && identical(held, list(class = "Date"))
  }, logical(1))
}

# A text from one place to its end.
#
# **`substring(text, at)` stops at the millionth character before R 4.6**, and the query for a table of
# sixty thousand columns is longer than that: DuckDB was given a part of it.
god_from <- function(text, at) substr(text, at, .Machine$integer.max)

# What the engine wrote: the query as `sql`, and what it asks of R.
#
# `read` is the columns it reads, for each table, `keys` the text among them whose letters it does
# not, `text` the answer's columns that are one of those, with its table and its name, and `place`
# what each table's rows are to be numbered under. `names` is the answer's columns, where they are
# the reader's own, and `table` and `own` say which each is, `NA` where the query holds it. `order`
# is what puts rows that arrived in any order into theirs: `"place"` for R, by the numbers,
# `"query"` for the query. With no `order` they have to arrive as they stand. `sorted` is the first
# table's columns that the first `sort` goes by, and whether each is descending, where a query told
# that the rows stand so is a shorter one. With nothing above the query it is all there is.
god_placed <- function(said) {
  head <- regexpr("\n\n", said, fixed = TRUE)[[1L]]
  if (!startsWith(said, "read\t") || head < 0L) return(list(sql = said))
  lines <- god_named_lines(substr(said, 1L, head - 1L))
  what <- vapply(lines, `[[`, "", 1L)
  piece <- function(of, at) vapply(lines[what %in% of], `[`, "", at)
  asked <- list(sql = god_from(said, head + 2L), order = if ("order" %in% what) piece("order", 2L),
                read = stats::setNames(lapply(lines[what == "read"], `[`, -(1:2)), piece("read", 2L)),
                keys = split(piece("key", 3L), piece("key", 2L)), text = lines[what == "text"],
                place = stats::setNames(piece("place", 3L), piece("place", 2L)))
  if (any(what %in% c("own", "made"))) {
    asked$names <- piece(c("own", "made"), 2L)
    asked$table <- piece(c("own", "made"), 3L)
    asked$own <- piece(c("own", "made"), 4L)
  }
  if ("sorted" %in% what) {
    by <- matrix(lines[[match("sorted", what)]][-(1:2)], 2L)
    asked$sorted <- stats::setNames(by[2L, ] == "descending", by[1L, ])
  }
  asked
}

# Lines of names with a tab between them, as they were before the engine wrote each on one.
god_named_lines <- function(said) {
  lapply(strsplit(strsplit(said, "\n", fixed = TRUE)[[1L]], "\t", fixed = TRUE), function(names) {
    for (swap in list(c("%0D", "\r"), c("%0A", "\n"), c("%09", "\t"), c("%25", "%"))) names <- gsub(swap[[1L]], swap[[2L]], names, fixed = TRUE)
    names
  })
}

# -- in ------------------------------------------------------------------------

# Whether every column says what is so of itself, which a table put together by hand need not.
#
# **A column can be shorter than its table, and a factor can hold a number that none of its levels
# has** (2026-12-26). DuckDB and `src/god.c` read memory by what a table says: a total over a short
# column was a number from beyond its end, and such a factor stopped R. R warns of the one only when
# it prints the table, and says "malformed factor" of the other.
god_check_whole <- function(tables, read) {
  for (name in names(tables)) {
    table <- tables[[name]]
    refuse <- function(...) god_stop(sprintf("the table `%s` cannot be read: ", name), sprintf(...), call. = FALSE)
    rows <- nrow(table)
    # A column of another kind can need its own package loaded to say how long it is.
    held <- vapply(table, function(column) if (is.atomic(column) || is.data.frame(column)) NROW(column) else rows, 1L)
    uneven <- which(held != rows)[1L]
    if (!is.na(uneven)) {
      refuse("it has %d rows, and its column `%s` has %d values. Make the table again with `data.frame`, so that every column has a value for each row",
             rows, names(table)[[uneven]], held[[uneven]])
    }
    columns <- if (is.null(read[[name]])) as.list(table) else as.list(table)[match(read[[name]], enc2utf8(names(table)))]
    broken <- .Call(C_god_factors, unname(columns))
    if (broken) {
      refuse("its column `%s` is a factor, and one of its numbers has no level. Make the column again with `factor`", names(columns)[[broken]])
    }
  }
}

# Whether every row of a long table stands where a `sort` by these columns would put it.
#
# **A table with days in it mostly stands in the order of its days already** (2026-12-26). A look
# along a million of them takes a fifth of a millisecond, and to sort them ten. It is asked of the
# kinds whose order R and DuckDB both have, and a missing value says no.
god_stands_sorted <- function(table, sorted) {
  if (nrow(table) <= .god$long) return(FALSE)
  columns <- as.list(table)[match(names(sorted), enc2utf8(names(table)))]
  known <- vapply(columns, function(column) {
    is.null(dim(column)) && !isS4(column) && (is.null(attr(column, "class")) || inherits(column, c("factor", "Date", "POSIXct")))
  }, NA)
  all(known) && .Call(C_god_sorted, unname(columns), unname(sorted), l10n_info()[["UTF-8"]])
}

# The tables as data frames DuckDB finds by their names, and how a query reads each from them, or
# NULL where they have to be registered.
#
# **A long table goes as several**, because DuckDB reads one data frame on one core until it is
# past a million rows. Each is a window onto some of the rows, so none is copied, and only the
# columns the query reads are in it. `several` is whether any table was long enough.
#
# **Text whose letters the query never reads goes by number** (2026-12-26), numbered in the order of
# its letters, so that DuckDB finds two alike or puts one first as it would by them. A million small
# groups took 76 ms by their text, and 32 that way. `texts` is what the numbers of each stand for.
#
# `src/god.c` has a window for plain columns alone. Two names that differ by a capital are one to
# DuckDB, and it tells them apart by where they stand.
god_in_parts <- function(tables, asked) {
  if (is.null(asked$read)) return(NULL)
  parts <- list(frames = list(), read = character(), texts = list(), several = FALSE, pivot = grepl("(PIVOT ", asked$sql, fixed = TRUE))
  utf8 <- l10n_info()[["UTF-8"]]
  for (name in names(asked$read)) {
    table <- tables[[name]]
    held <- enc2utf8(names(table))
    columns <- god_known_times(as.list(table)[match(asked$read[[name]], held)])
    plain <- vapply(columns, function(column) typeof(column) %in% c("logical", "integer", "double", "character") && is.null(dim(column)), NA)
    if (!all(plain) || anyDuplicated(tolower(held))) return(NULL)

    rows <- nrow(table)
    lettered <- which(vapply(columns, function(column) is.character(column) || is.factor(column), NA))
    keys <- asked$read[[name]] %in% asked$keys[[name]]
    said <- vector("list", length(columns))
    if (rows > .god$long && length(lettered)) {
      # What a pivot makes columns of is written down before it is read, and sooner as a factor.
      most <- ifelse(keys, .god$different, if (parts$pivot) 500L else 0L)
      said[lettered] <- .Call(C_god_text, unname(columns[lettered]), most[lettered], utf8)
    }
    # DuckDB takes text as UTF-8. It reads a factor faster than R makes one text, and has no
    # missing level.
    for (j in lettered) {
      if (is.integer(said[[j]]) && !keys[[j]]) columns[[j]] <- structure(said[[j]], class = "factor")
      else if (!is.null(said[[j]])) columns[[j]] <- said[[j]]
      # `is.integer()` is false for a factor, whose numbers are integers.
      else if (is.factor(columns[[j]]) && (typeof(columns[[j]]) != "integer" || anyNA(levels(columns[[j]])))) columns[[j]] <- enc2utf8(as.character(columns[[j]]))
      else if (is.character(columns[[j]])) columns[[j]] <- enc2utf8(columns[[j]])
    }
    parts$texts[[name]] <- stats::setNames(lapply(columns, function(column) if (is.integer(column)) levels(column)), asked$read[[name]])
    # Rows that have to arrive in order arrive from one.
    count <- if (is.null(asked$order)) 1L else as.integer(min(8, max(1, ceiling(rows / .god$part))))
    place <- if (name %in% names(asked$place)) asked$place[[name]]
    frames <- .Call(C_god_parts, unname(columns), c(asked$read[[name]], place), rows, count, !is.null(place))
    names(frames) <- sprintf("part %d of table %d", seq_len(count), length(parts$read) + 1L)

    read <- paste("SELECT * FROM", god_quoted(names(frames)), collapse = " UNION ALL ")
    quoted <- god_quoted(asked$read[[name]])
    made <- c(paste("NULL AS", quoted)[vapply(columns, god_is_empty, NA)],
              paste("CAST(", quoted, " AS VARCHAR) AS ", quoted, sep = "")[vapply(columns, is.factor, NA)])
    if (length(made)) read <- paste0("SELECT * REPLACE (", paste(made, collapse = ", "), ") FROM (", read, ")")
    parts$read[[name]] <- read
    parts$frames <- c(parts$frames, frames)
    parts$several <- parts$several || count > 1L
  }
  # A short table that a pivot reads is registered whole.
  if (parts$pivot && !parts$several) NULL else parts
}

god_quoted <- function(name) paste0("\"", gsub("\"", "\"\"", name, fixed = TRUE), "\"")

# **A time that R keeps as whole seconds goes as any other time** (2026-12-26). `as.POSIXct(epoch)`
# makes one of a column of whole numbers, and DuckDB read the numbers: `hour` of it was refused, and
# the column came back as numbers.
god_known_times <- function(columns) {
  for (j in which(vapply(columns, function(column) is.integer(column) && inherits(column, "POSIXct"), NA))) {
    storage.mode(columns[[j]]) <- "double"
  }
  columns
}

# What puts a query to DuckDB, once the tables are where it finds them.
#
# DuckDB looks for a data frame where the question is asked from, so that is a place the parts
# stand in, and the query calls them by the table's name. A pivot finds none there. It is two
# statements to DuckDB, and each finds a table only by a name the connection knows.
#
# **An answer the query puts in order is written down before R takes it** (2026-12-26). The driver
# takes an ordered answer on one core, the last of the sorting with it, so a million rows took 21 ms
# to sort and 14 this way. Whatever stops that is asked again as it was, so that a refusal is
# about the reader's sentence.
god_asker <- function(con, parts, ordered = FALSE) {
  force(con)
  plain <- function(query) DBI::dbGetQuery(con, query)
  if (is.null(parts) || parts$pivot) return(plain)
  named <- paste0(god_quoted(names(parts$read)), " AS NOT MATERIALIZED (", parts$read, ")", collapse = ",\n     ")
  ask <- function(query) {
    query <- if (startsWith(query, "WITH ")) paste0("WITH ", named, ",\n     ", god_from(query, 6L)) else paste0("WITH ", named, "\n", query)
    if (!ordered) return(DBI::dbGetQuery(con, query))
    on.exit(DBI::dbExecute(con, "DROP TABLE IF EXISTS \"the answer\""))
    tryCatch(
      DBI::dbGetQuery(con, paste0("CREATE OR REPLACE TEMP TABLE \"the answer\" AS ", query, ";\nSELECT * FROM \"the answer\"")),
      error = function(e) DBI::dbGetQuery(con, query)
    )
  }
  environment(ask) <- list2env(parts$frames, parent = environment())
  ask
}

# The tables that a pivot reads, each written down from its parts under its own name, and what takes
# them away again.
#
# To register the parts and give each table a view over them took 13 ms on a million rows, most of it
# in R's driver, which writes every text again. This takes 7 (2026-12-26).
god_stand_parts <- function(con, parts) {
  force(con)
  away <- function() {
    for (name in names(parts$read)) try(DBI::dbExecute(con, paste("DROP TABLE IF EXISTS", god_quoted(name))), silent = TRUE)
  }
  write <- function(name) DBI::dbExecute(con, paste("CREATE OR REPLACE TEMP TABLE", god_quoted(name), "AS", parts$read[[name]]))
  environment(write) <- list2env(parts$frames, parent = environment())
  tryCatch(for (name in names(parts$read)) write(name), error = function(e) {
    away()
    stop(e)
  })
  away
}

# A table with only the columns the query reads, and each row's number where it asks for one.
god_read_only <- function(table, columns, place) {
  if (is.null(columns)) return(table)
  rows <- nrow(table)
  held <- as.list(table)[match(columns, enc2utf8(names(table)))]
  if (!is.na(place)) held[[place]] <- seq_len(rows)
  structure(held, class = "data.frame", row.names = .set_row_names(rows))
}

# **A column with nothing in it goes to the engine as one with no kind**
# (2026-12-22). R files a column of nothing but `NA` under logical, which is
# what `read.csv` makes of a column it found empty, and DuckDB would not add a
# yes or no to a number, or put one under last month's text. DuckDB has a kind
# for a value nobody has given one, and it fits wherever any kind does. R has no
# such vector to register, so the table is registered under a name of its own
# and read through a view that says it.
god_register <- function(con, name, table) {
  empty <- god_empty_columns(table)
  if (!length(empty)) return(duckdb::duckdb_register(con, name, table))
  duckdb::duckdb_register(con, god_behind(name), table)
  DBI::dbExecute(con, sprintf(
    "CREATE OR REPLACE TEMP VIEW %s AS SELECT * REPLACE (%s) FROM %s",
    god_quoted(name), paste("NULL AS", god_quoted(empty), collapse = ", "), god_quoted(god_behind(name))
  ))
}

god_unregister <- function(con, name) {
  try(duckdb::duckdb_unregister(con, name), silent = TRUE)
  try(duckdb::duckdb_unregister(con, god_behind(name)), silent = TRUE)
}

# The name a table stands under behind its view. The space keeps it clear of
# any name a pipeline can write.
god_behind <- function(name) paste("behind", name)

# The columns R calls logical only because there is nothing in them.
god_empty_columns <- function(table) {
  if (!is.data.frame(table)) return(character())
  names(table)[vapply(table, god_is_empty, logical(1))]
}

# One missing value first, so that a full column is not read to its end.
god_is_empty <- function(column) {
  is.logical(column) && is.null(dim(column)) &&
    (length(column) == 0L || is.na(column[[1L]])) && all(is.na(column))
}

# **A factor goes to the engine as the text it holds** (2026-12-08). DuckDB
# reads an R factor as an ENUM and orders an ENUM by its levels, so `sort`,
# `smallest`, `rank`, `join_rows` and the order of a `summarize`'s rows all
# followed the levels, while the same column in Python, where pandas and polars
# categoricals reach DuckDB as text, followed the letters. One sentence over
# one table gave two answers. The grammar reads a factor as text, and text is
# ordered by its letters on every engine, so the levels are left behind here.
# `god_in_their_order` puts them back on a column that comes out as it went in.
god_unfactored <- function(table) {
  if (!is.data.frame(table)) return(table)
  for (j in which(vapply(table, is.factor, logical(1)))) {
    table[[j]] <- as.character(table[[j]])
  }
  god_known_times(table)
}

# -- out -----------------------------------------------------------------------

# The columns of an answer that hold the numbers of text, as the text they stand for.
god_in_letters <- function(answer, asked, texts) {
  for (said in asked$text) {
    stands_for <- texts[[said[[3L]]]][[said[[4L]]]]
    if (!is.null(stands_for)) answer[[said[[2L]]]] <- .Call(C_god_pick, list(stands_for), answer[[said[[2L]]]])[[1L]]
  }
  answer
}

# The answer, from the rows of the reader's tables that the query named and what it made.
god_put_together <- function(answer, tables, asked) {
  if (is.null(asked$names)) return(answer)
  numbered <- asked$place[asked$place %in% names(answer)]
  from <- tables[names(numbered)]
  at <- .Call(C_god_places, lapply(unname(numbered), function(name) as.integer(answer[[name]])),
              vapply(from, nrow, 1L), identical(asked$order, "place"))
  columns <- vector("list", length(asked$names))
  made <- which(is.na(asked$own))
  held <- as.list(answer)[asked$names[made]]
  columns[made] <- if (is.null(at[[1L]])) held else god_at(held, at[[1L]])
  for (i in seq_along(from)) {
    own <- which(asked$table == names(from)[[i]])
    held <- as.list(from[[i]])[match(asked$own[own], enc2utf8(names(from[[i]])))]
    # Every row where it was: R shares such a column until one of the two is changed. Not with a
    # data.table, which writes into a column where it lies.
    columns[own] <- if (at[[3L]][[i]] && !inherits(from[[i]], "data.table")) held else god_at(held, at[[2L]][[i]])
  }
  structure(columns, names = asked$names, class = "data.frame", row.names = .set_row_names(nrow(answer)))
}

# Columns at some places, `NA` where there is none.
god_at <- function(columns, at) {
  picked <- .Call(C_god_pick, unname(columns), at)
  for (j in which(vapply(picked, is.null, NA))) picked[[j]] <- god_rows_of(columns[[j]], at)
  picked
}

# Those rows of a column of any other kind.
#
# **A column can be a table itself** (2026-12-26), as `jsonlite` makes one of an object inside each
# record, and `[at]` takes columns from it and not rows: an order came back beside the buyer of
# another.
god_rows_of <- function(column, at) {
  if (length(dim(column)) != 2L) return(column[at])
  rows <- column[at, , drop = FALSE]
  if (is.data.frame(rows)) attr(rows, "row.names") <- .set_row_names(length(at)) else rownames(rows) <- NULL
  rows
}

# An empty column a pipeline only carried comes back logical, as it went in.
god_logical_again <- function(answer, empty) {
  for (name in intersect(names(answer), empty)) {
    if (is.integer(answer[[name]]) && all(is.na(answer[[name]]))) answer[[name]] <- as.logical(answer[[name]])
  }
  answer
}

# A factor that a pipeline only carried, back with the levels it had.
#
# **The sentence never reads the levels**: a factor is text to the grammar and sorts by
# its letters, on every engine and in every language. But the column that comes out is the
# reader's own, and as plain text it drew Friday first in a plot (2026-12-25). Which
# columns are only carried is the engine's to say, and it is asked only where a table has a
# factor. A column that holds rows of two tables has levels only where both gave it the same.
god_in_their_order <- function(answer, tables, carried) {
  tables <- Filter(function(table) is.data.frame(table) && any(vapply(table, is.factor, logical(1))), tables)
  # One taken from the reader's table has its levels already.
  if (!length(tables) || all(vapply(answer, Negate(is.character), NA))) return(answer)
  for (said in god_named_lines(carried())) {
    name <- said[[1L]]
    if (!is.character(answer[[name]])) next
    came <- matrix(said[-1L], nrow = 2L)
    held <- lapply(seq_len(ncol(came)), function(i) tables[[came[[1L, i]]]][[came[[2L, i]]]])
    if (!all(vapply(held, is.factor, logical(1)))) next
    order <- lapply(held, function(column) list(levels(column), class(column)))
    if (length(unique(order)) != 1L) next
    places <- match(answer[[name]], order[[1L]][[1L]])
    if (any(is.na(places) & !is.na(answer[[name]]))) next
    answer[[name]] <- structure(places, levels = order[[1L]][[1L]], class = order[[1L]][[2L]])
  }
  answer
}
