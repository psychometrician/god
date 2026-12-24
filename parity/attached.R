# The R half of `attached.py`, which starts the server, or is given one, and says
# how to reach it.
#
#     python3 parity/attached.py

if (!file.exists("parity/corpus.god")) stop("run this from the repository root")
source("parity/compare.R")

asked <- commandArgs(trailingOnly = TRUE)
if (length(asked) != 4L) {
  stop("`attached.py` runs this, with the server's address, a file of sentences, a share and a schema")
}
schema <- asked[[4L]]
share <- as.integer(strsplit(asked[[3L]], "/", fixed = TRUE)[[1L]])
suppressMessages(pkgload::load_all("r-pkg/god", export_all = FALSE, quiet = TRUE))

connection <- DBI::dbConnect(duckdb::duckdb())
tell <- function(...) invisible(DBI::dbExecute(connection, paste0(...)))
if (identical(asked[[1L]], "GOD_SQL_SERVER")) {
  # Its address holds a password, so it is read from here and is in no command.
  tell("INSTALL mssql FROM community")
  tell("LOAD mssql")
  tell("ATTACH '", gsub("'", "''", Sys.getenv("GOD_SQL_SERVER"), fixed = TRUE), "' AS store (TYPE mssql)")
} else {
  tell("INSTALL postgres")
  tell("LOAD postgres")
  tell("ATTACH '", asked[[1L]], "' AS store (TYPE postgres)")
}
tell("SET TimeZone = 'America/Chicago'")
use_engine(connection)

# The whole name of each table there, in the four places a sentence names one. Only a
# query over whole names is handed to PostgreSQL to work out.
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
sentences <- strsplit(paste(readLines(asked[[2L]], encoding = "UTF-8"), collapse = "\n"), "\n---\n", fixed = TRUE)[[1L]]
for (sentence in sentences) {
  outcome <- compare_one(sentence, whole, named = in_full)
  counts[[outcome]] <- counts[[outcome]] + 1L
}
use_engine()
DBI::dbDisconnect(connection, shutdown = TRUE)
cat("counts", counts, "\n")
