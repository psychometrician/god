# The corpus from R on a Databricks SQL warehouse, compared with the same call here.
#
# `warehouse.py` does this from Python, which leaves out everything R does around
# a query: finding the table through a `DBI` connection, telling its errors, and
# making the answer the data frame a table here would have given. So each sentence
# goes through `run` twice, once with the tables in the warehouse and once with
# them in R, and the two data frames are compared.
#
# **It connects with `brickster`**, Databricks' own package, which the book
# teaches: it needs no driver to be installed.
#
# **Nothing is made in the workspace.** `brickster` sends each query on its own, so
# a temporary view would be gone by the next one. The rows are written into each
# query instead, in front of it.
#
# The corpus is shared among six R sessions, because one asking for every sentence
# in turn takes five minutes. `--part 1/6` runs one of the six alone. It skips
# without `brickster` or without credentials, as `warehouse.py` does:
#
#     export DATABRICKS_HOST=...
#     export DATABRICKS_HTTP_PATH=/sql/1.0/warehouses/...
#     export DATABRICKS_TOKEN=...
#     Rscript parity/warehouse.R

if (!file.exists("parity/corpus.god")) stop("run this from the repository root")
source("parity/compare.R")

sessions <- 6L

# A table as a query that gives its rows, with every column's kind said.
written <- function(table) {
  kind <- function(column) if (is.integer(column)) "BIGINT" else if (is.numeric(column)) "DOUBLE" else "STRING"
  cell <- function(column) {
    said <- if (is.character(column)) {
      paste0("'", gsub("'", "\\'", gsub("\\", "\\\\", column, fixed = TRUE), fixed = TRUE), "'")
    } else as.character(column)
    ifelse(is.na(column), "NULL", said)
  }
  rows <- do.call(paste, c(lapply(table, cell), sep = ", "))
  sprintf(
    "(SELECT %s FROM VALUES %s AS t(%s))",
    paste0("CAST(`", names(table), "` AS ", vapply(table, kind, ""), ") AS `", names(table), "`", collapse = ", "),
    paste0("(", rows, ")", collapse = ", "),
    paste0("`", names(table), "`", collapse = ", ")
  )
}

one_part <- function(this, of) {
  suppressMessages(pkgload::load_all("r-pkg/god", export_all = FALSE, quiet = TRUE))
  # The first DuckDB connection of a session says where it keeps its files.
  suppressMessages(DBI::dbDisconnect(DBI::dbConnect(duckdb::duckdb()), shutdown = TRUE))
  tables <- list()
  # A connection that puts the rows in front of a query and hands it on.
  here <- environment()
  methods::setClass("god_rows_sent", contains = methods::getClass("DBIConnection", where = asNamespace("DBI")),
                    where = here)
  methods::setMethod(methods::getGeneric("dbGetQuery", package = "DBI"), methods::signature("god_rows_sent", "character"),
    function(conn, statement, ...) {
      rows <- paste0("`", names(tables), "` AS ", vapply(tables, written, ""), collapse = ", ")
      rest <- if (startsWith(statement, "WITH ")) sub("^WITH ", ", ", statement) else paste0(" ", statement)
      DBI::dbGetQuery(warehouse, paste0("WITH ", rows, rest))
    }, where = here)
  warehouse <- DBI::dbConnect(brickster::DatabricksSQL(), http_path = Sys.getenv("DATABRICKS_HTTP_PATH"),
                              show_progress = FALSE)
  use_engine(methods::new(methods::getClass("god_rows_sent", where = here)), dialect = "spark")

  counts <- compare_corpus(function(held) tables <<- held, this, of)
  cat("counts", counts, "\n")
}

main <- function() {
  asked <- commandArgs(trailingOnly = TRUE)
  if (!requireNamespace("brickster", quietly = TRUE)) {
    cat("brickster is not installed, so the warehouse is unchecked from R.\n")
    return(0L)
  }
  if (!all(nzchar(Sys.getenv(c("DATABRICKS_HOST", "DATABRICKS_HTTP_PATH", "DATABRICKS_TOKEN"))))) {
    cat("no warehouse credentials in the environment, so nothing was checked from R.\n")
    return(0L)
  }
  if (length(asked) == 2L && asked[[1L]] == "--part") {
    part <- as.integer(strsplit(asked[[2L]], "/", fixed = TRUE)[[1L]])
    one_part(part[[1L]], part[[2L]])
    return(0L)
  }
  logs <- replicate(sessions, tempfile(fileext = ".log"))
  runs <- parallel::mclapply(seq_len(sessions), function(this) {
    system2(file.path(R.home("bin"), "Rscript"), c("parity/warehouse.R", "--part", paste0(this, "/", sessions)),
            stdout = logs[[this]], stderr = logs[[this]])
  }, mc.cores = sessions)
  totals <- c(0L, 0L, 0L, 0L)
  stopped <- FALSE
  for (log in logs) {
    lines <- readLines(log, warn = FALSE)
    counted <- startsWith(lines, "counts ")
    writeLines(lines[!counted])
    # A session that stopped early says no counts, and its sentences went unasked.
    if (sum(counted) != 1L) stopped <- TRUE
    else totals <- totals + as.integer(strsplit(trimws(lines[counted]), " ", fixed = TRUE)[[1L]][-1L])
  }
  cat(sprintf("\n%d agreed, %d refused as designed, %d refused alike on the data with holes, %d disagreed\n",
              totals[[1L]], totals[[2L]], totals[[3L]], totals[[4L]]))
  if (stopped) cat("A session stopped before its share was done, so this is not the whole corpus.\n")
  if (stopped || totals[[4L]] > 0L) 1L else 0L
}

quit(status = main())
