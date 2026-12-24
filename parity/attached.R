# The R half of `attached.py`, which starts the server and says how to reach it.
#
#     python3 parity/attached.py

if (!file.exists("parity/corpus.god")) stop("run this from the repository root")
source("parity/compare.R")

asked <- commandArgs(trailingOnly = TRUE)
if (length(asked) != 3L) stop("`attached.py` runs this, with the server's address, a file of sentences and a share")
share <- as.integer(strsplit(asked[[3L]], "/", fixed = TRUE)[[1L]])
suppressMessages(pkgload::load_all("r-pkg/god", export_all = FALSE, quiet = TRUE))

connection <- DBI::dbConnect(duckdb::duckdb())
tell <- function(...) invisible(DBI::dbExecute(connection, paste0(...)))
tell("INSTALL postgres")
tell("LOAD postgres")
tell("ATTACH '", asked[[1L]], "' AS store (TYPE postgres)")
tell("SET TimeZone = 'America/Chicago'")
use_engine(connection)

# The whole name of each table there, in the four places a sentence names one. Only a
# query over whole names is handed to PostgreSQL to work out.
in_full <- function(sentence) {
  gsub("(^\\s*|\\bjoin\\s+|\\badd_rows\\s+|\\bmatching\\()(sales|products|regions|own)\\b",
       "\\1store.public.\\2", sentence, perl = TRUE)
}

counts <- compare_corpus(function(tables) {
  for (name in names(tables)) {
    duckdb::duckdb_register(connection, "incoming", tables[[name]])
    tell("DROP TABLE IF EXISTS store.public.", name)
    tell("CREATE TABLE store.public.", name, " AS FROM incoming")
    duckdb::duckdb_unregister(connection, "incoming")
  }
}, share[[1L]], share[[2L]], in_full)

# The kinds of column PostgreSQL has, and text that a language would order otherwise.
whole <- list(own = run("store.public.own"))
sentences <- strsplit(paste(readLines(asked[[2L]], encoding = "UTF-8"), collapse = "\n"), "\n---\n", fixed = TRUE)[[1L]]
for (sentence in sentences) {
  outcome <- compare_one(sentence, whole, named = in_full)
  counts[[outcome]] <- counts[[outcome]] + 1L
}
use_engine()
DBI::dbDisconnect(connection, shutdown = TRUE)
cat("counts", counts, "\n")
