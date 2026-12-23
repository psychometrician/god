# check_links.R — does every link into the book say what it leads to?
#
# Run from the repository root; sourced by the R test suite.
#
# A reader who meets "Numbers shows how" cannot tell whether that is a chapter,
# a section of this page or a word of the grammar until they click. So a link
# that sends a reader to a place in the book uses the place's own title as its
# text, and says what kind of place it is:
#
#   the [Numbers](numbers.qmd) chapter        the word after a chapter's or an
#   the [Every word ...](...) appendix        appendix's title, or before it:
#   the chapter [The laws](design-laws.qmd)   needed where the title begins
#                                             with The, A or An, or holds a
#                                             comma, a colon or a question mark
#   the section [Installing it](#...)         always before a section's, a
#   the recipe [The top few](...)             recipe's or a part's
#   the part [How god works](...)
#
# Three kinds of link are left alone: one in a table, which its column heading
# explains; one whose text is a word of code; and one whose own text says the
# kind, as "the next chapter" and "Appendix B" do.
#
# It also finds a link to a section that is not there, which a render only
# warns about, and a title in italics with no link, `*Tidying text*`, which
# names a place and gives no way to reach it.

check_links <- function(book = "book") {
  kind <- "(?:sections?|chapters?|parts?|appendix|appendices|preface|recipes?|cookbook)"
  link <- "(?<!!)\\[((?:[^\\]\\[]|\\[[^\\]]*\\])+)\\]\\(([^)\\s]+)\\)"
  squash <- function(x) trimws(gsub("\\s+", " ", x))

  # A page's prose, line for line: code, front matter and tables are blank.
  prose <- function(lines) {
    blank <- cumsum(grepl("^\\s*```", lines)) %% 2L == 1L | grepl("^\\s*```", lines) |
      grepl("^\\s*\\|", lines)
    if (length(lines) && lines[[1L]] == "---") {
      close <- which(lines == "---")[2L]
      if (!is.na(close)) blank[seq_len(close)] <- TRUE
    }
    lines[blank] <- ""
    lines
  }
  slug <- function(h) {
    h <- gsub("[^[:alnum:]_ .-]", "", tolower(gsub("`", "", h)))
    sub("^[0-9.-]+", "", gsub("\\s+", "-", trimws(h)))
  }
  pages <- new.env()
  page <- function(path) {
    key <- normalizePath(path, mustWork = FALSE)
    if (!is.null(pages[[key]])) return(pages[[key]])
    lines <- readLines(path, warn = FALSE)
    heads <- grep("^#+ ", prose(lines), value = TRUE)
    said <- sub("\\s*\\{[^}]*\\}\\s*$", "", sub("^#+ +", "", heads))
    id <- ifelse(grepl("\\{[^}]*#[A-Za-z]", heads),
                 sub(".*\\{[^}]*#([A-Za-z0-9_-]+).*", "\\1", heads), slug(said))
    title <- grep("^title:", lines, value = TRUE)
    title <- if (length(title)) gsub("^title:\\s*\"?|\"?\\s*$", "", title[[1L]]) else said[1L]
    pages[[key]] <- list(title = title, heads = stats::setNames(said, id))
    pages[[key]]
  }

  qmds <- list.files(book, pattern = "[.]qmd$", recursive = TRUE)
  qmds <- qmds[!grepl("(^|/)[_.]", qmds)]
  titles <- unlist(lapply(file.path(book, qmds), function(f) page(f)$title))
  bad <- character()
  for (rel in qmds) {
    file <- file.path(book, rel)
    lines <- prose(readLines(file, warn = FALSE))
    text <- paste(lines, collapse = "\n")
    at <- function(pos) sum(utf8ToInt(substr(text, 1L, pos)) == 10L) + 1L
    say <- function(pos, what) bad <<- c(bad, sprintf("  %s:%d  %s", rel, at(pos), what))

    slanted <- gregexpr("(?<![*\\w`])\\*([^*`\\n][^*]{2,80}?)\\*(?![*\\w])", text, perl = TRUE)[[1L]]
    if (slanted[[1L]] > 0L) for (i in seq_along(slanted)) {
      said <- squash(gsub("*", "", substr(text, slanted[[i]], slanted[[i]] + attr(slanted, "match.length")[[i]] - 1L), fixed = TRUE))
      if (said %in% titles) say(slanted[[i]], sprintf("*%s* names a page and does not link it", said))
    }

    hits <- gregexpr(link, text, perl = TRUE)[[1L]]
    if (hits[[1L]] < 0L) next
    starts <- attr(hits, "capture.start"); lens <- attr(hits, "capture.length")
    ends <- hits + attr(hits, "match.length")
    for (k in seq_along(hits)) {
      label <- squash(substr(text, starts[k, 1L], starts[k, 1L] + lens[k, 1L] - 1L))
      href <- substr(text, starts[k, 2L], starts[k, 2L] + lens[k, 2L] - 1L)
      if (grepl("^[a-z]+:", href)) next
      to <- sub("#.*$", "", href)
      anchor <- if (grepl("#", href, fixed = TRUE)) sub("^[^#]*#", "", href) else ""
      dest <- if (nzchar(to)) file.path(dirname(file), to) else file
      if (!grepl("[.]qmd$", dest)) next
      shown <- sprintf("[%s](%s)", label, href)
      if (!file.exists(dest)) { say(hits[[k]], paste(shown, "leads to a page that is not there")); next }
      want <- if (nzchar(anchor)) unname(page(dest)$heads[anchor]) else page(dest)$title
      if (is.na(want)) { say(hits[[k]], paste(shown, "leads to a section that is not there")); next }
      if (grepl("^`[^`]+`$", label) || grepl(paste0("\\b", kind, "\\b"), label, ignore.case = TRUE, perl = TRUE)) next

      if (label != squash(want)) say(hits[[k]], sprintf("%s is not the title, which is \"%s\"", shown, want))
      # Its neighbors in a list stand as `L`, so "the chapters L, L and L" is
      # read once for all three. A word of code after one, as in "Numbers
      # (`round_to`)", is passed over.
      flat <- function(x) squash(gsub("\\(`[^`]*`\\)", "", gsub(link, "L", x, perl = TRUE)))
      before <- flat(substr(text, max(1L, hits[[k]] - 500L), hits[[k]] - 1L))
      after <- flat(substr(text, ends[[k]], ends[[k]] + 500L))
      before <- sub("(?:\\bL\\s*(?:, and|, or|,|and|or)\\s*)+$", "", before, perl = TRUE)
      after <- sub("^(?:(?:, and|, or|,|and|or)\\s*L\\b\\s*)+", "", after, perl = TRUE)
      ahead <- grepl(paste0("\\b", kind, ",?\\s*$"), before, ignore.case = TRUE, perl = TRUE) ||
        grepl("\\b(?:owning chapters? (?:are|is)|chapter that owns the arguments is|a chapter of its own,)\\s*$", before, perl = TRUE)
      behind <- grepl(paste0("^", kind, "\\b"), after, ignore.case = TRUE, perl = TRUE)
      if (!ahead && !behind) {
        say(hits[[k]], paste(shown, "does not say what it leads to"))
      } else if (!ahead && (nzchar(anchor) || grepl("^(?:The|A|An)\\b|[,:?]", want, perl = TRUE))) {
        say(hits[[k]], paste(shown, "takes the word before its title"))
      }
    }
  }
  if (length(bad)) {
    cat("FAIL: a link does not say what it leads to\n", paste(bad, collapse = "\n"), "\n", sep = "")
    cat("  Write the title and its kind: \"the [Numbers](numbers.qmd) chapter\", \"the section",
        "[Installing it](#installing-it)\", \"the chapter [The laws](design-laws.qmd)\".\n")
    stop("check_links: ", length(bad), " link(s) to repair", call. = FALSE)
  }
  cat("PASS: every link into the book says what it leads to (", length(qmds), "files )\n")
  invisible(TRUE)
}

if (sys.nframe() == 0L) check_links()
