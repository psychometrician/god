# check_promises.R — does the book keep the rules it states?
#
# The appendix "How this book is checked" says the book is governed by rules a
# reader can hold it to. The
# sibling book made the same claim, a reader held it to them on 2026-07-28, and
# three of its five were false; the only rule that had held was the one with a
# script behind it. A promise a script cannot check is a promise that drifts,
# so god's rules were worded to be checkable on the day they were stated, and
# this file is the check.
#
# What is checked here, and where the rest live:
#
#   * All the tabs are one sentence — check_tabs.R's job.
#   * Questions first — here. The first prose paragraph of every teaching
#     chapter asks something within its opening two sentences. The rule fixes
#     the order, question then answer; the verb may still arrive in the very
#     next sentence.
#   * A small cast — here, as a share rather than a count. The sibling book
#     promised "eight tables" while 33 were in use, which is what a number in
#     prose does. What the rule cares about is that a reader meets few enough
#     tables to stop noticing them, so the share of pipelines that start from
#     a cast table is re-derived on every run and never asserted in prose.
#   * Read it aloud — here. The first example of a teaching chapter has a `run`
#     tab, the sentence in the grammar's own words. Until 2026-12-28 the same
#     sentence stood again in italics under the tabs, which was one copy more
#     than a reader needs, so a page that has such a line fails.
#   * Refusals on stage, in every language — check_refusals.R and
#     check_refusals.py's job.
#
# Scope. The opening rules bind the teaching chapters: everything listed in
# `_quarto.yml` between the six-verbs part page and the how-it-works part
# page, part pages and the two capstones excluded. Reading the span from the file means a new
# chapter is under the rules the day it is added, which is the failure this
# whole file exists for.
#
# Run from the repository root; sourced by the R test suite.

check_promises <- function(book = "book") {
  fail <- function(...) stop(..., call. = FALSE)
  problems <- character()

  yml <- readLines(file.path(book, "_quarto.yml"), warn = FALSE)
  # List entries only: chapters are also named in comments, and a trailing
  # comment may follow a part line.
  entries <- grep("^\\s*-\\s*(part:\\s*)?[A-Za-z0-9_/-]+\\.qmd\\s*(#.*)?$",
                  yml, value = TRUE)
  listed <- sub("\\s*#.*$", "", sub("^\\s*-\\s*(part:\\s*)?", "", trimws(entries)))

  start <- match("parts/six-verbs.qmd", listed)
  stop_ <- match("parts/how-it-works.qmd", listed)
  if (is.na(start) || is.na(stop_))
    fail("FAIL: check_promises cannot find the six-verbs / how-it-works part pages in _quarto.yml")
  teaching <- listed[(start + 1):(stop_ - 1)]
  teaching <- teaching[!grepl("^parts/", teaching)]

  read_chapter <- function(f) readLines(file.path(book, f), warn = FALSE)

  # --- Questions first ------------------------------------------------------
  first_prose <- function(ln) {
    ln <- ln[!grepl("^\\s*(#|:::|\\||\\[\\^|\\{\\{)", ln)]
    inchunk <- FALSE
    keep <- character()
    for (l in ln) {
      if (grepl("^```", l)) { inchunk <- !inchunk; next }
      if (grepl("^---\\s*$", l)) next
      if (grepl("^title:", l)) next
      if (!inchunk) keep <- c(keep, l)
    }
    para <- character()
    for (l in keep) {
      if (!nzchar(trimws(l))) { if (length(para)) break else next }
      para <- c(para, trimws(l))
    }
    paste(para, collapse = " ")
  }
  # The question must be the opening, not merely present: 120 characters is
  # about two short sentences, room for "You have a year of sales. Which
  # product earned the most?" without letting a question four sentences down
  # count as an opening.
  for (f in teaching) {
    p <- first_prose(read_chapter(f))
    if (!grepl("\\?", substr(p, 1, 120)))
      problems <- c(problems, sprintf(
        "%s does not open with a question: %s", f, substr(p, 1, 64)))
  }

  # --- Read it aloud --------------------------------------------------------
  #
  # An example is a tabset that holds a sentence. A refusal is not one, and
  # neither is a tabset that loads tables. The part about your own data is left
  # out, because its examples begin with a line of the host language's own.
  own <- match("parts/your-own-data.qmd", listed)
  if (is.na(own)) fail("FAIL: check_promises cannot find parts/your-own-data.qmd in _quarto.yml")
  next_part <- which(grepl("^parts/", listed) & seq_along(listed) > own)[1L]
  for (f in setdiff(teaching, listed[own:next_part])) {
    ln <- read_chapter(f)
    for (from in grep("^::: \\{\\.panel-tabset\\}", ln)) {
      closes <- grep("^:::\\s*$", ln)
      tabs <- ln[from:closes[closes > from][1L]]
      if (!any(grepl("\\|>|\\brun\\(", tabs)) ||
          any(grepl("error:\\s*true|<- god_table\\(", tabs))) next
      if (!any(grepl("^### run\\s*$", tabs)))
        problems <- c(problems, sprintf("%s:%d the first example has no `run` tab", f, from))
      break
    }
  }
  for (f in listed) {
    again <- grep("^\\*`", read_chapter(f))
    if (length(again))
      problems <- c(problems, sprintf("%s:%d says the sentence of the tabs again, in italics", f, again))
  }

  # --- A small cast ---------------------------------------------------------
  #
  # The share of pipelines that start from a cast table, over every pipeline
  # head in every executable chunk of the whole book. Chapter-local tables are
  # deliberately in the denominator; they are what the share is a share of.
  #
  # Python writes a long sentence as `(sales` with its first `>>` on the next
  # line, and until 2026-12-24 none of those was counted: 159 sentences.
  cast <- grep("^\\s*(#|$)", readLines("book/cast.txt"), value = TRUE, invert = TRUE)
  heads <- character()
  for (f in listed) {
    ln <- read_chapter(f)
    alone <- which(grepl("^\\s*\\(\\s*[A-Za-z_][A-Za-z0-9_]*\\s*$", ln))
    alone <- alone[grepl("^\\s*>>", ln[alone + 1L])]
    ln[alone] <- paste(ln[alone], ">>")
    inchunk <- FALSE
    for (l in ln) {
      if (grepl("^\\s*```\\{(r|python)\\}", l)) { inchunk <- TRUE; next }
      if (grepl("^\\s*```\\s*$", l)) { inchunk <- FALSE; next }
      if (!inchunk) next
      m <- regmatches(l, regexec("^\\s*\\(?(?:collect\\()?\\s*([A-Za-z_][A-Za-z0-9_]*)\\s*(\\|>|>>)", l,
                                 perl = TRUE))[[1]]
      if (length(m) == 3) heads <- c(heads, m[2])
    }
  }
  if (length(heads)) {
    share <- mean(heads %in% cast)
    if (share < 0.75)
      problems <- c(problems, sprintf(
        "the cast carries %.0f%% of pipelines; the book claims three in four",
        share * 100))
  } else {
    share <- NA_real_
  }

  if (length(problems)) {
    for (p in problems) message("  ", p)
    fail(sprintf("FAIL: the book breaks %d rule(s) it states (listed above)",
                 length(problems)))
  }
  message(sprintf(
    "check_promises: OK (%d teaching chapters open with a question; the `run` tab says the first example in the grammar's words; the cast carries %.0f%% of pipelines)",
    length(teaching), share * 100))
  invisible(TRUE)
}

if (sys.nframe() == 0L) check_promises()
