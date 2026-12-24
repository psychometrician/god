# The R half of `attached.py`, which starts the server, or is given one, and says
# how to reach it.
#
#     python3 parity/attached.py

if (!file.exists("parity/corpus.god")) stop("run this from the repository root")
source("parity/compare.R")

asked <- commandArgs(trailingOnly = TRUE)
if (length(asked) != 5L) {
  stop("`attached.py` runs this, with a kind of server, its address, a file of sentences, a share and a schema")
}
kind <- asked[[1L]]
schema <- asked[[5L]]
share <- as.integer(strsplit(asked[[4L]], "/", fixed = TRUE)[[1L]])
suppressMessages(pkgload::load_all("r-pkg/god", export_all = FALSE, quiet = TRUE))

connection <- DBI::dbConnect(duckdb::duckdb())
tell <- function(...) invisible(DBI::dbExecute(connection, paste0(...)))
# SQL Server's address holds a password, so it is read from here and is in no command.
reached <- if (kind == "mssql") gsub("'", "''", Sys.getenv("GOD_SQL_SERVER"), fixed = TRUE) else asked[[2L]]
tell("INSTALL ", kind, if (kind == "mssql") " FROM community")
tell("LOAD ", kind)
tell("ATTACH '", reached, "' AS store (TYPE ", kind, ")")
tell("SET TimeZone = 'America/Chicago'")
use_engine(connection)

# The whole name of each table there, in the four places a sentence names one. Only a
# query over whole names is handed to the server to work out.
in_full <- function(sentence) {
  gsub("(^\\s*|\\bjoin\\s+|\\badd_rows\\s+|\\bmatching\\()(sales|products|regions|own)\\b",
       paste0("\\1store.", schema, ".\\2"), sentence, perl = TRUE)
}

counts <- compare_corpus(function(tables) {
  for (name in names(tables)) {
    duckdb::duckdb_register(connection, "incoming", tables[[name]])
    tell("DROP TABLE IF EXISTS store.", schema, ".", name)
    tell("CREATE TABLE store.", schema, ".", name, " AS FROM incoming")
    duckdb::duckdb_unregister(connection, "incoming")
  }
}, share[[1L]], share[[2L]], in_full)

# The kinds of column the database has, and text that it would order or match otherwise.
whole <- list(own = run(paste0("store.", schema, ".own")))
sentences <- strsplit(paste(readLines(asked[[3L]], encoding = "UTF-8"), collapse = "\n"), "\n---\n", fixed = TRUE)[[1L]]
for (sentence in sentences) {
  outcome <- compare_one(sentence, whole, named = in_full)
  counts[[outcome]] <- counts[[outcome]] + 1L
}
use_engine()
DBI::dbDisconnect(connection, shutdown = TRUE)
cat("counts", counts, "\n")
