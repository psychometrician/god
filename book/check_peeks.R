# check_peeks.R: does a page show each table before the first example that reads it?
#
# Run from the repository root.
#
# A sentence names its columns and never its rows. A reader who has not seen the table
# cannot tell what `region` holds, or whether an answer is right. So a page shows the first
# rows of a table, with `peek(sales)` in a hidden chunk, above the first example that reads
# it. The sibling book has the same rule and the same check.
#
# **The scope is the page.** A manual is opened at the chapter somebody needs, so a view in
# an earlier chapter does not count, and the same table is shown again. On one page it is
# shown once.
#
# **What counts as shown**: `peek(t)`, `t` alone, `t |> take(5)` alone, and a table that a
# visible chunk makes or opens, because the reader sees where it came from. A refusal
# (`#| error: true`) reads no rows, so it needs no view.
#
# **A table that comes back from far away has a link to its view.** Where an example reads a
# table for the first time in `far` lines, the prose above it links to the section that
# holds the view, because a second view on the page would undo the rule above.

check_peeks <- function(book = "book", far = 300L) {
  tables <- sub("[.]csv$", "", list.files(file.path(book, "data"), pattern = "[.]csv$"))
  pages <- list.files(book, pattern = "[.]qmd$", recursive = TRUE, full.names = TRUE)
  pages <- pages[!grepl("/_|/parts/|/[.]", pages)]
  if (!length(tables) || !length(pages))
    stop("check_peeks found no tables or no pages under ", book, ". Run it from the repository root", call. = FALSE)

  slug <- function(h) {
    given <- regmatches(h, regexec("\\{[^}]*#([^ }]+)[^}]*\\}\\s*$", h))[[1L]]
    if (length(given)) return(given[2L])
    h <- gsub("[^[:alnum:]_ .-]", "", tolower(gsub("`", "", sub("^#+ +", "", h))))
    sub("^[0-9.-]+", "", gsub("\\s+", "-", trimws(h)))
  }
  reads <- function(code, t) grepl(sprintf(paste0(
    "(?m)(^\\s*|\\(|=\\s*|<-\\s*|')%1$s\\s*(\\|>|then\\b)",
    "|\\b(join|matching|add_rows)\\s*\\(?\\s*%1$s\\b|\\b(FROM|JOIN)\\s+%1$s\\b"), t), code, perl = TRUE)
  shows <- function(code, t) grepl(sprintf(paste0(
    "(?m)^\\s*peek\\(%1$s\\b",
    "|\\A\\s*(%1$s|%1$s\\s*\\|>\\s*take\\(\\d+\\)|run\\('\\s*%1$s\\s+then\\s+take\\s+\\d+\\s*'\\))\\s*\\Z"), t),
    code, perl = TRUE)

  makes <- function(code, t) grepl(sprintf("(?m)^%1$s\\s*(<-|=)[^=]", t), code, perl = TRUE)

  late <- unlinked <- character()
  views <- 0L
  for (f in pages) {
    lines <- readLines(f, warn = FALSE)
    where <- sub(paste0("^", book, "/"), "", f)
    fences <- grep("^```", lines)
    if (length(fences) %% 2L) stop("check_peeks: ", where, " has a fence that is not closed", call. = FALSE)
    if (!length(fences)) next
    starts <- fences[c(TRUE, FALSE)]
    ends <- fences[c(FALSE, TRUE)]
    inside <- rep(FALSE, length(lines))
    for (k in seq_along(starts)) inside[starts[k]:ends[k]] <- TRUE
    heads <- which(!inside & grepl("^## ", lines))

    seen <- list()              # table -> the line of its view
    last <- list()              # table -> the line of its last example
    prose_from <- 1L            # where the prose since the example before begins
    for (k in which(grepl("^```\\{(r|sql)\\b", lines[starts]))) {
      body <- if (ends[k] - starts[k] > 1L) lines[(starts[k] + 1L):(ends[k] - 1L)] else character()
      if (any(grepl("^#\\|\\s*(include:\\s*false|error:\\s*true)", body))) next
      code <- paste(body[!grepl("^\\s*#", body)], collapse = "\n")
      # A chunk whose code is hidden can show a table. It is not an example that reads one.
      hidden <- any(grepl("^#\\|\\s*echo:\\s*false", body))
      views <- views + length(gregexpr("(?m)^peek\\(", code, perl = TRUE)[[1L]][gregexpr("(?m)^peek\\(", code, perl = TRUE)[[1L]] > 0L])
      for (t in tables) {
        if (is.null(seen[[t]]) && (shows(code, t) || (!hidden && makes(code, t)))) seen[[t]] <- starts[k]
        if (hidden || !reads(code, t)) next
        if (is.null(seen[[t]])) {
          late <- c(late, sprintf("  %s:%d  %s", where, starts[k], t))
          seen[[t]] <- starts[k]
        }
        gap <- starts[k] - max(last[[t]], seen[[t]])
        last[[t]] <- starts[k]
        if (gap < far) next
        above <- paste(lines[prose_from:starts[k]], collapse = "\n")
        section <- heads[heads < seen[[t]]]
        # A view above the first section has no heading to link to, so the prose says where it is.
        say <- if (length(section)) paste0("](#", slug(lines[max(section)]), ")") else "the top of this chapter"
        if (!grepl(say, gsub("\\s+", " ", above), fixed = TRUE))
          unlinked <- c(unlinked, sprintf("  %s:%d  %s, %d lines after its last example. The prose above it needs `%s`",
                                          where, starts[k], t, gap, say))
      }
      if (!grepl("(?m)^peek\\(", code, perl = TRUE)) prose_from <- ends[k]
    }
  }
  if (length(late))
    cat("FAIL: a page reads a table that it has not shown. Put `peek(<table>)` in a chunk with\n",
        "`#| echo: false`, above the first example that reads it:\n", paste0(late, "\n"), sep = "")
  if (length(unlinked))
    cat("FAIL: a table comes back from far away, with no link to where the page shows it:\n",
        paste0(unlinked, "\n"), sep = "")
  if (length(late) || length(unlinked)) stop("check_peeks failed", call. = FALSE)
  cat("PASS: every page shows a table before it reads it (", views, "views,", length(pages), "pages )\n")
  invisible(TRUE)
}

if (sys.nframe() == 0L) check_peeks()
