# The corpus from R, each sentence asked twice through `run` and the answers compared.
#
# `warehouse.R` and `attached.R` source this. It asks once with the tables in the
# connection `use_engine` was given, and once with them held in R.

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

# Whether two answers hold the same rows, and only list rows that tie in another order: `only_ties` in
# `spark.py` says what is asked and why.
only_ties <- function(there, here, upside_down) {
  rows <- function(answer) if (is.data.frame(answer)) do.call(paste, c(unname(as_text(answer)), sep = "\r"))
  identical(base::sort(rows(there)), base::sort(rows(here))) && !identical(rows(upside_down()), rows(here))
}

# One sentence, there and here: "agreed", "refused", "alike" or "disagreed".
# `named` writes it with the names its tables have there.
compare_one <- function(sentence, tables, holed = FALSE, named = identity) {
  # A sentence that leans on an assumption says so, which is not the subject here.
  ask <- function(...) tryCatch(suppressMessages(suppressWarnings(run(...))), error = conditionMessage)
  there <- ask(named(sentence))
  here <- do.call(ask, c(list(sentence), tables[god:::god_needs(sentence)]))
  if (is.character(there) && grepl("Spark has to be told which columns", there, fixed = TRUE)) return("refused")
  if (is.character(there) && is.character(here) && holed) return("alike")
  if (is.data.frame(there) && is.data.frame(here) &&
      identical(names(there), names(here)) && identical(as_text(there), as_text(here))) return("agreed")
  turned <- function() do.call(ask, c(list(sentence), lapply(tables[god:::god_needs(sentence)], function(table) table[rev(seq_len(nrow(table))), , drop = FALSE])))
  if (is.data.frame(there) && is.data.frame(here) && identical(names(there), names(here)) && only_ties(there, here, turned)) {
    cat("  tied  ", substr(gsub("[[:space:]]+", " ", sentence), 1, 90), "\n")
    return("agreed")
  }
  shown <- function(answer) if (is.character(answer)) substr(answer, 1, 300) else {
    paste(names(answer), vapply(as_text(answer), function(v) paste(utils::head(v, 4), collapse = " "), ""),
          sep = ": ", collapse = " | ")
  }
  cat("  DIFFER", substr(gsub("[[:space:]]+", " ", sentence), 1, 90), "\n        here :", shown(here),
      "\n        there:", shown(there), "\n")
  "disagreed"
}

# A share of the corpus on both sets of tables, which `prepare` puts where the
# sentences will look. Gives agreed, refused, alike and disagreed, in that order.
compare_corpus <- function(prepare, this = 1L, of = 1L, named = identity) {
  outcomes <- c("agreed", "refused", "alike", "disagreed")
  counts <- stats::setNames(integer(4L), outcomes)
  sentences <- corpus()
  for (folder in c("parity", "parity/holes")) {
    tables <- fixture(folder)
    prepare(tables)
    for (sentence in sentences[seq_along(sentences) %% of == this %% of]) {
      outcome <- compare_one(sentence, tables, folder != "parity", named)
      counts[[outcome]] <- counts[[outcome]] + 1L
    }
  }
  counts
}
