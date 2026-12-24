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

sessions <- 6L

corpus <- function() {
  lines <- readLines("parity/corpus.god", warn = FALSE)
  lines <- lines[!startsWith(trimws(lines, "left"), "#")]
  sentences <- trimws(strsplit(paste(lines, collapse = "\n"), "\n---\n", fixed = TRUE)[[1L]])
  sentences[nzchar(sentences)]
}

fixture <- function(folder) {
  read <- function(name) {
    utils::read.csv(file.path(folder, paste0(name, ".csv")), stringsAsFactors = FALSE, na.strings = c("", "NA"))
  }
  list(sales = read("sales"), products = read("products"), regions = read("regions"))
}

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

# A data frame as text, so that two are compared by their values. Twelve digits,
# for the reason `spark.py` gives.
as_text <- function(answer) {
  lapply(answer, function(column) {
    said <- if (is.numeric(column)) vapply(as.double(column), function(v) format(signif(v, 12), digits = 15), "")
            else if (inherits(column, "POSIXct")) format(column, "%Y-%m-%d %H:%M:%S", tz = "UTC")
            else as.character(column)
    ifelse(is.na(column), "missing", said)
  })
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

  agreed <- refused <- alike <- disagreed <- 0L
  sentences <- corpus()
  for (folder in c("parity", "parity/holes")) {
    tables <- fixture(folder)
    for (n in seq_along(sentences)[seq_along(sentences) %% of == this %% of]) {
      sentence <- sentences[[n]]
      said <- function(what) cat(sprintf("  %s %d. %s\n", what, n, substr(gsub("[[:space:]]+", " ", sentence), 1, 58)))
      # A sentence that leans on an assumption says so, which is not the subject here.
      ask <- function(...) tryCatch(suppressMessages(suppressWarnings(run(sentence, ...))), error = conditionMessage)
      there <- ask()
      ours <- do.call(ask, tables[god:::god_needs(sentence)])
      if (is.character(there) && grepl("Spark has to be told which columns", there, fixed = TRUE)) {
        refused <- refused + 1L
      } else if (is.character(there) && is.character(ours) && folder != "parity") {
        alike <- alike + 1L
      } else if (is.data.frame(there) && is.data.frame(ours) &&
                 identical(names(there), names(ours)) && identical(as_text(there), as_text(ours))) {
        agreed <- agreed + 1L
      } else {
        disagreed <- disagreed + 1L
        said(paste("DIFFER on", folder))
        shown <- function(answer) if (is.character(answer)) substr(answer, 1, 300) else {
          paste(names(answer), vapply(as_text(answer), function(v) paste(utils::head(v, 4), collapse = " "), ""), sep = ": ", collapse = " | ")
        }
        cat("        here :", shown(ours), "\n        there:", shown(there), "\n")
      }
    }
  }
  cat("counts", agreed, refused, alike, disagreed, "\n")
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

if (!file.exists("parity/corpus.god")) stop("run this from the repository root")
quit(status = main())
