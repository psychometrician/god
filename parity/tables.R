# The R half of `tables.py`: the corpus on a data.table, on a tibble and on an Arrow
# table, each answer compared with a plain data frame's.
#
#     python3 parity/tables.py

if (!file.exists("parity/corpus.god")) stop("run this from the repository root")
source("parity/compare.R")
share <- as.integer(commandArgs(trailingOnly = TRUE))
if (length(share) != 2L) share <- c(1L, 1L)
suppressMessages(pkgload::load_all("r-pkg/god", export_all = FALSE, quiet = TRUE))

makers <- c(data.table = "as.data.table", tibble = "as_tibble", arrow = "as_arrow_table")
kinds <- lapply(Filter(function(package) requireNamespace(package, quietly = TRUE), stats::setNames(nm = names(makers))),
                function(package) getExportedValue(package, makers[[package]]))

ask <- function(sentence, tables) {
  tryCatch(suppressMessages(suppressWarnings(do.call(run, c(list(sentence), tables[god:::god_needs(sentence)])))),
           error = conditionMessage)
}

as_it_is <- function(table) list(class(table), as_text(as.data.frame(table)))

counts <- lapply(kinds, function(kind) c(agreed = 0L, alike = 0L, disagreed = 0L))
sentences <- corpus()
for (folder in c("parity", "parity/holes")) {
  plain <- fixture(folder)
  others <- lapply(kinds, function(make) lapply(plain, make))
  as_given <- lapply(others, function(tables) lapply(tables, as_it_is))
  for (sentence in sentences[seq_along(sentences) %% share[[2L]] == share[[1L]] %% share[[2L]]]) {
    expected <- ask(sentence, plain)
    for (kind in names(kinds)) {
      got <- ask(sentence, others[[kind]])
      outcome <- if (is.character(expected) && is.character(got)) "alike"
                 else if (identical(expected, got)) "agreed" else "disagreed"
      counts[[kind]][[outcome]] <- counts[[kind]][[outcome]] + 1L
      if (outcome == "disagreed") {
        cat("  DIFFER ", kind, ": ", substr(gsub("[[:space:]]+", " ", sentence), 1, 100), "\n        ",
            if (is.character(got)) substr(got, 1, 300) else paste(class(got), collapse = "/"), "\n", sep = "")
      }
    }
  }
  # A data.table can be changed where it stands, and the caller's own is not god's to change.
  now <- lapply(others, function(tables) lapply(tables, as_it_is))
  if (!identical(as_given, now)) stop("a table that was handed over was changed")
}
for (kind in names(counts)) cat("counts", kind, counts[[kind]], "\n")
