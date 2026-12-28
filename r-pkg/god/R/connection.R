# Databases: the connection in use, and the tables it holds.
#
# **A table in a database is described and never fetched.** The columns and their
# kinds are all the grammar needs to check a sentence, so the connection is asked
# for those and for no rows. The query then runs where the table is, and only the
# answer comes here.

#' Use a database
#'
#' **The sentences do not change and neither does the vocabulary.** What changes
#' is which engine answers them. Give god a connection to a database, and a
#' sentence over the tables there runs there, with nothing copied over.
#'
#' god runs on two kinds of connection: one to DuckDB, and one to Spark or
#' Databricks, which needs `dialect = "spark"`. A Databricks connection comes from
#' the package `brickster`, or from `odbc`. Any other database is refused here,
#' because god does not write its SQL. DuckDB can attach a PostgreSQL, MySQL or SQL Server database,
#' and god runs on the DuckDB connection.
#'
#' Open a table there with [god_table()], by its name in parts:
#' `orders <- god_table("shop.orders")`.
#'
#' **The tables decide where a sentence runs.** One over data frames you hold runs
#' here while a connection is in use, so you connect once. One query cannot read a
#' table here and a table there, so a sentence that names both is refused.
#'
#' Call it with no arguments to stop using the connection.
#'
#' @param connection A `DBI` connection to DuckDB, Spark or Databricks, or `NULL`
#'   to use no connection.
#' @param dialect Which SQL to write. `"sql"` for DuckDB, `"spark"` for Spark
#'   and Databricks.
#' @return Nothing, invisibly.
#' @examples
#' # A database with one table in it, standing in for a remote one:
#' con <- DBI::dbConnect(duckdb::duckdb())
#' invisible(DBI::dbExecute(con, "CREATE SCHEMA shop"))
#' invisible(DBI::dbExecute(con, "CREATE TABLE shop.orders AS SELECT 'West' AS region, 100 AS revenue"))
#'
#' use_engine(con)
#' orders <- god_table("shop.orders")
#' orders |> keep(region == "West")
#' #>   region revenue
#' #> 1   West     100
#'
#' # And back to no connection:
#' use_engine(NULL)
#' DBI::dbDisconnect(con, shutdown = TRUE)
#' @export
use_engine <- function(connection = NULL, dialect = c("sql", "spark")) {
  # A connection, or nothing (round 14): a table was taken without a word,
  # and the next pipeline failed in DBI's words.
  if (!is.null(connection) && !inherits(connection, "DBIConnection")) {
    god_stop(sprintf("`use_engine` takes a DBI connection, or NULL for no connection, and this is %s",
                 god_handed(connection)), call. = FALSE)
  }
  if (!is.character(dialect) || !length(dialect) || !all(dialect %in% c("sql", "spark"))) {
    god_stop(sprintf("`use_engine(dialect = )` takes \"sql\" or \"spark\", and this is %s", god_handed(dialect)),
         call. = FALSE)
  }
  dialect <- match.arg(dialect)
  if (!is.null(connection)) god_check_connection(connection, dialect)
  .god$given <- connection
  .god$dialect <- if (is.null(connection)) "sql" else dialect
  invisible(NULL)
}

# A connection god cannot write for is refused as it is given.
#
# **It was taken until 2026-12-23**, whatever it was to, and the first sentence
# failed in the database's own words about SQL the reader never wrote. The two
# languages say the same here.
god_check_connection <- function(connection, dialect) {
  database <- god_database(connection)
  if (identical(database, "DuckDB")) god_check_duckdb()
  spark <- grepl("spark|databricks|hive", database, ignore.case = TRUE)
  if (identical(dialect, "spark")) {
    if (identical(database, "DuckDB")) {
      god_stop("this connection is to DuckDB, and `dialect = \"spark\"` is for Spark and Databricks. Leave `dialect` out: use_engine(connection)",
           call. = FALSE)
    }
    # A connection that does not say what it is to is taken at the reader's word.
    if (spark || !nzchar(database)) return(invisible(NULL))
  } else if (identical(database, "DuckDB")) {
    return(invisible(NULL))
  } else if (spark) {
    god_stop(sprintf("this connection is to %s, so say which SQL to write for it: use_engine(connection, dialect = \"spark\")", database),
         call. = FALSE)
  }
  god_stop(sprintf(
    "god runs on DuckDB, Spark and Databricks, and this connection is to %s.%s",
    if (nzchar(database)) database else "something else",
    if (any(can <- vapply(names(god_attached_as), grepl, NA, database))) {
      sprintf("\n  DuckDB can attach that database: ATTACH '%s' AS store (TYPE %s, READ_ONLY)\n  Run that on a connection to DuckDB, and give `use_engine` that connection",
              if (database == "SQLite") "shop.db" else "...", god_attached_as[can][[1L]])
    } else if (nzchar(database)) {
      "\n  Read the rows you need into a data frame, and use god on that"
    } else {
      "\n  If it is to Spark or Databricks, say so: use_engine(connection, dialect = \"spark\")"
    }
  ), call. = FALSE)
}

# What DuckDB calls the kinds of database that it can attach.
god_attached_as <- c("SQL Server" = "mssql", PostgreSQL = "postgres", MySQL = "mysql", MariaDB = "mysql", SQLite = "sqlite")

# A plain name that the connection holds, with its schema in front.
#
# **The line to write said `schema.visits`, and no schema has that name** (2026-12-26). DuckDB
# keeps a table in `main` where nobody says otherwise, and a newcomer has never been told it.
god_in_its_schema <- function(name) {
  now <- tryCatch(DBI::dbGetQuery(.god$given, "SELECT current_schema() AS now")[[1L]], error = function(e) NULL)
  for (schema in unique(c(now, "main"))) {
    full <- paste0(schema, ".", name)
    if (grepl("^[A-Za-z_][A-Za-z0-9_]*$", schema) && god_is_there(god_in_engine(full))) return(full)
  }
  paste0("schema.", name)
}

# The database a connection is to, in the name people call it, or "" where the
# connection does not say. Nothing is sent: the name is the connection's own.
god_database <- function(connection) {
  if (inherits(connection, "duckdb_connection")) return("DuckDB")
  if (inherits(connection, "spark_connection")) return("Spark")
  if (inherits(connection, "OdbcConnection")) {
    said <- tryCatch(DBI::dbGetInfo(connection)$dbms.name, error = function(e) NULL)
    return(if (is.character(said) && length(said) == 1L && !is.na(said)) said else "")
  }
  named <- c(PqConnection = "PostgreSQL", RedshiftConnection = "Redshift", PostgreSQLConnection = "PostgreSQL",
             MariaDBConnection = "MySQL", MySQLConnection = "MySQL", SQLiteConnection = "SQLite",
             OraConnection = "Oracle", BigQueryConnection = "BigQuery", DatabricksConnection = "Databricks")
  its <- named[vapply(names(named), function(class) inherits(connection, class), logical(1))]
  if (length(its)) its[[1L]] else ""
}

# A table a connection holds: what it is called there, its columns as a data
# frame of no rows, and the connection itself. This is what a pipeline keeps
# beside the data frames it reads.
god_is_there <- function(table) inherits(table, "god_there")

# A name that holds a table, here or in a connection.
god_is_a_table <- function(held) god_is_frame(held) || inherits(held, "god_connected")

# A table held here: a data frame, or the `arrow` package's table of values.
god_is_frame <- function(held) is.data.frame(held) || inherits(held, "ArrowTabular")

# **An Arrow table is read as the data frame it holds** (2026-12-24), by `arrow`'s
# own conversion, and Python reads one as a pandas table. It is made where a
# pipeline first takes a table in, so nothing after that has a second kind of
# table to know about.
#
# **A column whose name is missing is called `NA`, as R prints it** (2026-12-26). Two names given
# to three columns leave one so, and it came back with the values of another column.
god_as_frame <- function(held) {
  if (inherits(held, "ArrowTabular")) held <- as.data.frame(held)
  if (is.data.frame(held) && anyNA(names(held))) names(held)[is.na(names(held))] <- "NA"
  held
}

# An Arrow object whose rows are not read yet, told in god's words with the fix, or
# NULL for anything else. `who` is what the reader calls it, as a message shows it.
god_not_read <- function(held, who) {
  kinds <- c(Dataset = "Dataset", arrow_dplyr_query = "query", RecordBatchReader = "RecordBatchReader")
  kind <- kinds[names(kinds) %in% class(held)]
  if (!length(kind)) return(NULL)
  named <- grepl("^`.*`$", who) && !endsWith(who, "...`")
  sprintf("%s is an Arrow %s, which has not read its rows yet. Hand it over read: `dplyr::collect(%s)`",
          who, kind[[1L]], if (named) substr(who, 2L, nchar(who) - 1L) else "...")
}

# The columns of either, as a data frame.
god_columns <- function(table) if (god_is_there(table)) table$columns else table

# A table the connection in use holds, described rather than fetched.
#
# **A warehouse table is not a local variable and never will be**, so looking in
# the caller's scope for `catalog.schema.orders` was always going to fail. Where
# a connection has been given, it is asked instead, and asked for no rows.
#
# **The name is quoted the way the connection's dialect quotes one.** It was
# double quotes for both until 2026-12-23, which Spark reads as text and refuses,
# so no table in Spark or Databricks was ever found from R.
#
# Gives back the described table, what the connection said in place of one, or
# nothing when no connection is in use.
god_in_engine <- function(source) {
  if (is.null(.god$given)) {
    return(NULL)
  }
  mark <- if (identical(.god$dialect, "spark")) "`" else "\""
  parts <- strsplit(source, ".", fixed = TRUE)[[1]]
  quoted <- paste0(mark, gsub(mark, paste0(mark, mark), parts, fixed = TRUE), mark, collapse = ".")
  unwrapped <- options(cli.condition_width = Inf)
  on.exit(options(unwrapped), add = TRUE)
  tryCatch({
    needs <- god_query_needs(.god$given)
    # **MySQL gives some text back as bytes** when DuckDB hands it a whole query, so
    # the kinds are asked for in a query it is not handed: `range` is DuckDB's own,
    # and no row is read.
    columns <- DBI::dbGetQuery(.god$given, if ("--exact-kinds" %in% needs) {
      paste0("SELECT t.* FROM ", quoted, " t, range(0) LIMIT 0")
    } else {
      paste0("SELECT * FROM ", quoted, " WHERE 1 = 0")
    })
    kinds <- god_kinds_there(.god$given, quoted)
    structure(
      list(name = source, columns = columns, connection = .god$given, dialect = .god$dialect,
           zoned = "TIMESTAMP WITH TIME ZONE" %in% kinds, needs = needs,
           narrow = names(columns)[kinds %in% god_narrow_kinds]),
      class = "god_there"
    )},
    error = function(e) structure(god_said(conditionMessage(e), .god$given), class = "god_not_there")
  )
}

# What a connection said, with no more of it than a reader can use.
#
# DuckDB's first line names the fault, and so does Spark's, which begins with the
# fault's name in brackets. The lines under it show the query the reader never
# wrote, or advice for whoever wrote it. Databricks' `odbc` driver puts Java's
# names for the fault in front of it, on a line of their own under the driver's
# (2026-12-23), so the fault is what follows the last of them. Another
# connection's first two lines are kept, because the first can name only a driver.
#
# **The lines are the sender's only while nobody wraps them.** R's packages wrap
# an error to the console's width, and its first line then ended in the middle of
# the sentence. Whoever asks a connection sets `cli.condition_width` first.
god_said <- function(said, connection) {
  first <- god_first_line(said)
  if (inherits(connection, "duckdb_connection")) return(first)
  lines <- strsplit(trimws(said), "\n", fixed = TRUE)[[1L]]
  named <- grep("Exception: ", lines, fixed = TRUE)
  if (length(named)) first <- sub("^.*Exception: ", "", lines[[named[[1L]]]])
  if (length(named) || startsWith(first, "[")) {
    return(sub("[[:space:]]+(Search path|SQLSTATE): .*$", "", first))
  }
  line <- gsub("[[:space:]]+", " ", paste(utils::head(lines[nzchar(trimws(lines))], 2L), collapse = " "))
  if (nchar(line) > 400L) paste0(substr(line, 1L, 397L), "...") else line
}

# The first line of what a driver said, which is the part that names the fault.
god_first_line <- function(said) god_without_labels(strsplit(trimws(said), "\n", fixed = TRUE)[[1L]][[1L]])

# **Where rlang is not installed, DuckDB's package puts the name of its own function in front of a message and a kind of error behind it**:
# `rapi_execute: Conversion Error: ... (error_type: CONVERSION)`. A reader who has installed god alone has no rlang, and wrote neither.
god_without_labels <- function(line) sub(" \\(error_type: [A-Za-z_ ]+\\)[[:space:]]*$", "", sub("^rapi_[a-z_]+: ", "", line))

# Where the tables a sentence reads are: nothing for here, or the one the
# connection to run on is taken from.
#
# **A table here and a table in a connection are never read together**
# (2026-12-23): whoever asks brings one to the other first. It is
# asked as the query runs, because writing a sentence out reads no rows.
god_place <- function(tables, language) {
  there <- vapply(tables, god_is_there, logical(1))
  if (!any(there)) return(NULL)
  # What to write to bring a table here, in the form the sentence came in.
  bring <- function(name) {
    if (is.null(language)) sprintf("brought <- run(\"%s then ...\")", name)
    else sprintf("brought <- collect(god_table(\"%s\") |> keep(...))", name)
  }
  first <- names(tables)[there][[1L]]
  if (!all(there)) {
    mine <- names(tables)[!there][[1L]]
    # The call can fail through Databricks' ODBC driver, as `odbc`'s own page
    # says, so it is shown only where it is known to work.
    put <- if (inherits(tables[[first]]$connection, "duckdb_connection")) {
      sprintf(": DBI::dbWriteTable(connection, \"%s\", %s)", mine, mine)
    } else ", make a table of it there"
    god_stop(sprintf(
      "the pipeline reads `%s` here and `%s` in the connection, and one query cannot read both.\n  Bring them to the same place first.\n  To bring `%s` here, keep the rows you need and save them: %s\n  To put `%s` in the connection%s",
      mine, first, first, bring(first), mine, put
    ), call. = FALSE)
  }
  same <- vapply(tables, function(t) identical(t$connection, tables[[1L]]$connection), logical(1))
  if (!all(same)) {
    god_stop(sprintf(
      "the pipeline reads `%s` in one connection and `%s` in another, and one query cannot read both.\n  Bring them to the same place first: keep the rows you need from each, and save each with `collect`",
      first, names(tables)[!same][[1L]]
    ), call. = FALSE)
  }
  tables[[1L]]
}

# -- a table there, as the verbs take it --------------------------------------

# **A pipeline with no steps yet**, which is what a table that has not been read
# is. Every verb, `collect`, `show_as` and `show_steps` take it as they take any
# pipeline, and its name in the sentence is its name in the connection, so the
# text form of a pipeline built from it runs as it is written.
#
# Two things differ. Printing it shows its columns and runs nothing, because a
# pipeline prints its answer and this one's answer is the whole table. And a
# question a data frame answers is told where the rows are.
god_connected <- function(there) {
  tables <- list(there)
  names(tables) <- there$name
  structure(list(source = there$name, tables = tables, steps = character()),
            class = c("god_connected", "god_pipeline"))
}

# `god_table("shop.orders")`: the table of that name in the connection in use.
god_open_table <- function(name) {
  # The engine says what a name can be, so no second copy of the rule is here.
  writes <- tryCatch(identical(god_needs(name), name), error = function(e) FALSE)
  if (!writes) {
    god_stop("god: `", name, "` names a table in parts, and god cannot write one of the parts. ",
         "A part is letters, digits and `_`, begins with no digit, and is not a word of the ",
         "grammar such as `by`. In the database, make a view of the table under such a name, and open that.",
         call. = FALSE)
  }
  held <- god_in_engine(name)
  if (is.null(held)) {
    god_stop("god: `", name, "` is the name of a table in a database, and no connection is in use. ",
         "Give god the connection first: use_engine(connection)", call. = FALSE)
  }
  if (inherits(held, "god_not_there")) {
    god_stop("god: the connection could not read `", name, "`. It said: ", held, call. = FALSE)
  }
  god_connected(held)
}

#' @export
print.god_connected <- function(x, ...) {
  name <- .subset2(x, "source")
  cat(name, ", a table in the connection\n", sep = "")
  cat(strwrap(paste0("columns: ", paste(names(.subset2(x, "tables")[[1L]]$columns), collapse = ", ")),
              exdent = 9L), sep = "\n")
  invisible(x)
}

# A sentence names a table there in parts, and never by the name it is saved in.
god_name_in_parts <- function(name, table) {
  god_stop(sprintf(
    "`%s` is the table `%s` in the connection, and a sentence calls it that. Write `%s` in place of `%s`",
    name, .subset2(table, "source"), .subset2(table, "source"), name
  ), call. = FALSE)
}

# An answer from a connection, in the kinds a table here has.
#
# **Each package has its own idea of a data frame** (2026-12-23). DuckDB's gives
# a plain one. `brickster` gives a tibble, `odbc` gives counts as bit64's whole
# numbers, and each writes UTC its own way, so one sentence had a different
# answer by the way it was reached.
god_sent <- function(answer) {
  answer <- god_fitting_doubles(as.data.frame(answer))
  for (j in which(vapply(answer, inherits, logical(1), "POSIXct"))) attr(answer[[j]], "tzone") <- "UTC"
  answer
}

# A query asked of a DuckDB connection working in UTC, which is then put back.
#
# **A time with a zone is read and shown in UTC**, as it is over a table held
# here. A connection the reader made works in the machine's zone, and its driver
# hands every time back in UTC, so a PostgreSQL `timestamptz` had `hour` say 14
# beside a time shown as 20:30, on a machine in Chicago (2026-12-23).
#
# **Only for a table that has such a time.** DuckDB's zones are an extension that R's
# driver loads, or downloads, when something first needs it. A query over such a
# time needs it anyway, and no other should.
#
# A query that fails inside a transaction of the reader's own leaves the
# connection in UTC, because DuckDB takes no setting until it is rolled back.
god_in_utc <- function(connection, zoned, answer) {
  if (!zoned) return(answer)
  zone <- tryCatch(DBI::dbGetQuery(connection, "SELECT current_setting('TimeZone') AS zone")$zone,
                   error = function(e) NULL)
  if (is.null(zone) || identical(zone, "UTC")) return(answer)
  DBI::dbExecute(connection, "SET TimeZone = 'UTC'")
  on.exit(
    try(DBI::dbExecute(connection, sprintf("SET TimeZone = '%s'", gsub("'", "''", zone, fixed = TRUE))), silent = TRUE),
    add = TRUE
  )
  # Asked for here and not before: R works an argument out when it is first read.
  answer
}

# What the engine is told about a database DuckDB has attached (2026-12-24). SQL
# Server and MySQL may call `West` and `west` one value, and DuckDB lets them.
# MySQL may give text back as bytes, and a truth as 1 or 0.
god_needs_of <- list(mssql = "--exact-text", mysql = c("--exact-text", "--exact-kinds"))

# The engine's flags for a query over this connection.
#
# It is asked of the connection and not of the table, because a view held in
# DuckDB can read a table that is there.
god_query_needs <- function(connection) {
  if (!inherits(connection, "duckdb_connection")) {
    return(NULL)
  }
  held <- DBI::dbGetQuery(connection, "SELECT DISTINCT type FROM duckdb_databases()")$type
  unique(unlist(god_needs_of[held], use.names = FALSE))
}

# What DuckDB calls the kind of each column of a table it holds, and nothing for
# another connection's. R holds a time with a zone and one without as the same
# `POSIXct`, and a number with nothing below 0 as a double, so DuckDB is asked.
god_kinds_there <- function(connection, quoted) {
  if (!inherits(connection, "duckdb_connection")) return(character())
  DBI::dbGetQuery(connection, paste("DESCRIBE SELECT * FROM", quoted))$column_type
}

# A whole number held in fewer than 64 bits, and one of 64 that has nothing below 0.
god_narrow_kinds <- c("TINYINT", "SMALLINT", "INTEGER", "UTINYINT", "USMALLINT", "UINTEGER", "UBIGINT")
