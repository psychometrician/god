# book/check_prose.R
# The book has one voice, and this is the half of it a machine can hold.
#
# It exists from the first chapter rather than being added after one. Every
# convention in a book of this kind drifts, and always the same way: not by
# anyone deciding, but *by chapter*, because a writer holds one file in their
# head for an afternoon and spells things consistently inside it. Nobody reading
# a single file ever sees the split. The sibling project found 386 violations in
# one sweep, all of them written by people who knew the rules, which is the
# argument for having the guard before the prose rather than after it.
#
# What is checked here is only what is **true or false about a line**: a bold run
# is longer than eight words or it is not, an em dash is present or it is not.
# Sentence length is deliberately absent, and belongs to `book/readability.py`,
# which is a report and must stay one. A threshold on words per sentence gets
# satisfied by splitting sentences in half rather than by rewriting them, which
# is the metric improving while the prose gets worse.
#
# Scope is the book's prose and any English the book *shows* a reader: chunk
# comments, table captions and chunk options all reach the page. It is not the
# two packages. A diagnostic string in `r-pkg/god/R/` is the package's voice and
# follows the package's conventions.
#
# Run from the repository root; sourced by the R test suite.

check_prose <- function(dirs = "book") {
  qmds <- unlist(lapply(dirs, function(d)
    list.files(d, pattern = "[.]qmd$", recursive = TRUE, full.names = TRUE)))

  # One rule for every build directory rather than a list of them: `_book/` and
  # `_freeze/` are output, and a `_`-prefixed file is one
  # deliberately withheld. This is the same test `readability.py` applies.
  qmds <- qmds[!grepl("/_", qmds, fixed = TRUE)]
  # **Nothing found is a broken scan, not a clean book** (2026-12-04). Run
  # from `book/`, where there is no `book/` below, this listed no chapters and
  # printed PASS over nothing, which three readers found the same day.
  # `check_tabs.R` has failed this way since it was written.
  if (!length(qmds)) {
    stop("check_prose found no chapters under ", paste(dirs, collapse = ", "),
         ", so the scan is broken rather than the book. Run it from the repository root", call. = FALSE)
  }

  # Idiom. The list is a probe rather than a boundary: a phrase meaning something
  # other than the sum of its words is an idiom whether or not it is named here.
  # The translation test is what makes this a rule instead of a preference. An
  # idiom does not survive into another language; it becomes nonsense, or every
  # translator invents a different replacement.
  #
  # Matching is `fixed = TRUE`, so each inflection has to be written out. There
  # is no stem that catches them all, and a gerund walks straight past the
  # present tense: "earning its keep" passed a guard that already listed "earns
  # its keep".
  idioms <- c(
    "earns its keep", "earn their keep", "earning its keep", "earning their keep",
    "earn its keep", "earned its keep", "earns its place", "earn its place",
    "earning its place", "earns a place", "earn a place",
    "pays off", "the giveaway", "under the hood", "out of the box",
    "rule of thumb", "at the end of the day", "boils down", "in a nutshell",
    "hand in hand", "bread and butter", "low-hanging", "heavy lifting",
    "moving parts", "sweet spot", "silver bullet", "best of both worlds",
    "from scratch", "bells and whistles", "apples to apples", "cuts both ways",
    "no free lunch", "elephant in the room", "tip of the iceberg",
    "second nature", "load-bearing", "the expert's convenience",
    "worth reaching for", "reach for it", "reach for this", "reach for that",
    "ships with", "ship with", "consolation prize",
    "needing an apology", "needs an apology", "catches people out", "caught out",
    "takes doing", "getting away with", "on the roadmap",
    "the exception that proves", "part company", "parts company",
    "falls behind", "fall behind", "held back", "the good news", "the bad news",
    "on the fly", "down the line", "across the board", "go a long way",
    "goes a long way", "comes down to", "a far cry", "by and large",
    "hit the ground", "off the shelf", "battle-tested", "no small feat",
    "can of worms", "sharp edges", "rough edges", "win-win", "game-changer",
    "game-changing", "move the needle", "first-class citizen", "nuts and bolts",
    "tells a different story", "tell a different story", "fell back",
    "falls back", "leaves the other alone",
    "tells apart", "tell apart", "told apart", "telling apart",
    "tells them apart", "tell them apart",
    "catches it out", "catch it out", "catching out",
    "trips people up", "trip people up", "trips you up", "trip you up",
    "tripped up",
    "without a word", "the way out", "than it looks", "way round",
    "ways out", "work out", "works out", "worked out", "working out",
    "famously", "forced honesty", "declines to pretend", "the way it always was",
    "flows onward", "handoff", "lean on", "runs out", "catches the half",
    "work them out", "work it out",
    # Not an idiom but a fixed shape, and worth making mechanical: it is always
    # ambiguous (does "three times shorter" mean a third, or three times as
    # long?) and translators split on it. The literal form is "less than a third
    # as long".
    "times shorter", "times smaller", "times lower", "times fewer", "times less"
  )

  # `—` is also a *glyph* in a table legend, where it sits beside other symbols
  # and means "this does not apply". A symbol is not punctuation, so those uses
  # stay, and they are recognized by shape rather than by filename: the whole
  # content of a string in code, or a table cell that is only the glyph.
  # Anything else on the line is still checked.
  ungl <- function(s) {
    s <- gsub("\"—\"", "\"\"", s)                             # "—", the glyph as a value
    s <- gsub("\\*\\*—", "**", s)                               # **— none**, a legend label
    s <- gsub("^\\s*#\\s+—\\s", "# ", s)                      # a comment defining the symbol
    s <- gsub("\\|\\s*—\\s*(?=\\|)", "| ", s, perl = TRUE)    # a cell that is the glyph
    s
  }

  # The laws carry official names, set in the design document. `## Law 5: Derive,
  # don't enumerate` is that name rather than Title Case drift, and rewriting it
  # here would desync the chapter from the law.
  law_heading <- "^#+\\s*Law\\s+[0-9]"

  # Title Case is found by capitalization, so proper nouns have to be named or
  # every one of them is a false positive. Keep this list short and concrete: it
  # is cheaper to add a name here than to weaken the rule into uselessness.
  # `god` is deliberately absent. This list whitelists *capitalized* words, and
  # the package name is lowercase everywhere, so an entry for it could never
  # match the `^[A-Z]` test below.
  #
  # `I` is here and is not a proper noun. English capitalizes the pronoun
  # everywhere it appears, so it can never be evidence of Title Case, and left
  # out it reports any heading containing it. One section of "Why god
  # exists" is written in the first person on purpose.
  proper <- c("I",
              "R", "Python", "Julia", "Rust", "SQL", "CSV", "JSON", "Parquet", "Arrow", "DataFrames",
              "Quarto", "Quarto's", "Posit", "CRAN", "PyPI", "ISO", "UTF",
              "Jupyter", "RStudio", "Windows", "macOS", "Linux", "Databricks", "Spark", "Excel", "DuckDB", "SQLite", "UTC",
              "SPSS", "SAS", "Stata",
              # Half of a name: SQL Server is the product.
              "Server",
              "Anthropic", "Wilkinson", "Codd", "Wickham",
              "Korean", "English", "American", "Law", "Part", "Nine", "Laws",
              "R's", "Python's", "Julia's", "god's",
              # Month names are proper nouns in English, and a cast whose
              # dates span a year puts them in headings legitimately.
              "January", "February", "March", "April", "May", "June", "July",
              "August", "September", "October", "November", "December")

  MAX_HEADING <- 8
  MAX_BOLD <- 8

  # Strip inline code before counting anything. A code span is one name however
  # many spaces are inside it. Lowercase on purpose: an uppercase placeholder
  # reads as a capitalized word to the Title Case rule below, and every heading
  # naming a verb becomes a hit.
  strip_code <- function(s) gsub("`[^`]*`", "code", s)

  nwords <- function(s) {
    s <- strip_code(s)
    s <- gsub("[*_]", "", s)
    s <- trimws(gsub("\\s+", " ", s))
    if (!nzchar(s)) return(0L)
    length(strsplit(s, " ", fixed = TRUE)[[1]])
  }

  bad_bold <- character(0); bad_dash <- character(0); bad_head <- character(0)
  bad_case <- character(0); bad_call <- character(0); bad_idiom <- character(0)
  bad_number <- character(0); bad_hbold <- character(0)
  bad_dense <- character(0)

  # A chapter or part named by number is a claim that rots the day a chapter is
  # inserted ahead of it, and this book plans to keep inserting them. The
  # cookbook's arrival renumbered a whole part and left a season's worth of
  # "Part VII" pointing at the wrong one. Appendix letters stay allowed: they
  # are pinned by the files' own names, so nothing can shift them.
  #
  # `chapter` matches in either case, because "a verb from chapter 4" rots
  # exactly as fast as "Chapter 4" and the lowercase form walked past the
  # first version of this rule. `Part` stays capital only: lowercase "parts"
  # beside a roman numeral is usually the pronoun ("the parts I read").
  numbered <- "\\b[Cc]hapters?\\s+[0-9]|\\bParts?\\s+[IVX]+\\b"

  # **One thing, one word, until the reader needs the second.** A sentence and a
  # pipeline are the same thing. The parts that teach the grammar say *sentence*,
  # and "How god works" and what follows it may say *pipeline*. The preface and the
  # first chapter say that the two are one, so they are the two pages let through.
  bad_word <- character(0)
  yml <- file.path(dirs[1], "_quarto.yml")
  order <- if (file.exists(yml)) readLines(yml, warn = FALSE) else character(0)
  order <- sub("^\\s*-\\s*(part:\\s*)?", "", grep("^\\s*-\\s.*[.]qmd\\s*$", order, value = TRUE))
  turn <- match("parts/how-it-works.qmd", order)
  if (is.na(turn)) {
    stop("check_prose: ", yml, " does not list parts/how-it-works.qmd, so the pages ",
         "that may not say `pipeline` are unknown", call. = FALSE)
  }
  early <- setdiff(order[seq_len(turn - 1L)],
                   c("index.qmd", "chapters/first-pipeline.qmd"))

  # **The grammar is in three languages, and "in both languages" was true of two.** Such
  # a sentence reads well and renders clean, so nothing else sees that it is old. Three pages
  # do speak of two: one tells what there was before god, one shows R and Python alone, and
  # one has times measured from those two.
  bad_two <- character(0)
  of_two <- c("chapters/why-god-exists.qmd", "chapters/with-gog.qmd", "appendices/g-where-the-speed-lives.qmd")

  for (f in qmds) {
    lines <- readLines(f, warn = FALSE)
    short <- sub("^.*book/", "", f)
    in_chunk <- FALSE
    in_yaml <- FALSE
    where <- function(i) sprintf("  %s:%d  %s", short, i, trimws(lines[i]))

    # A bold run is tracked across lines, because prose here is hard-wrapped at
    # about 80 characters and a bolded sentence is usually longer than that. A
    # check that reads one line at a time silently misses every wrapped one,
    # which is the same blind spot that hides a quarter of the hits in any
    # line-based grep over this book.
    b_open <- FALSE; b_start <- NA_integer_; b_text <- ""; b_item <- FALSE
    # A run-in label may also open a *paragraph*, not only a list item, so the
    # check has to know where a paragraph begins. A blank line sets this; the
    # first line of the body counts as one too.
    b_para <- FALSE; at_para <- TRUE

    for (i in seq_along(lines)) {
      line <- lines[i]

      # YAML front matter carries the chapter title, which is prose a reader sees.
      if (i == 1L && grepl("^---\\s*$", line)) { in_yaml <- TRUE; next }
      if (in_yaml) {
        if (grepl("^---\\s*$", line)) in_yaml <- FALSE
        else if (grepl("—", line)) bad_dash <- c(bad_dash, where(i))
        next
      }

      if (grepl("^\\s*```", line)) { in_chunk <- !in_chunk; next }

      # Inside a chunk, an em dash still reaches the reader: in a comment they
      # read, or in a `#| tbl-cap` rendered as a caption.
      if (in_chunk) {
        if (grepl("—", ungl(line))) bad_dash <- c(bad_dash, where(i))
        next
      }

      if (grepl("^\\s*:::\\s*\\{?\\.callout", line)) {
        bad_call <- c(bad_call, where(i)); next
      }

      # --- A second word for a sentence -------------------------------------
      if (short %in% early &&
          grepl("\\bpipelines?\\b", gsub("\\([^() ]*[.]qmd[^() ]*\\)", "", line), ignore.case = TRUE))
        bad_word <- c(bad_word, where(i))

      # --- Two languages, where there are three -----------------------------
      # With the next line, because prose is wrapped and the phrase may be cut in two. The
      # match has to begin on this line, so one that stands on the next is not said twice.
      ahead <- paste(line, trimws(if (i < length(lines)) lines[i + 1L] else ""))
      if (!short %in% of_two &&
          any(regexpr("\\b(([Bb]oth|[Ee]ither)( of the)?|[Tt]wo) (languages?|bindings?)\\b", ahead) %in% seq_len(nchar(line))))
        bad_two <- c(bad_two, where(i))

      # --- Headings ---------------------------------------------------------
      if (grepl("^#+\\s+\\S", line)) {
        h <- sub("^#+\\s+", "", line)
        h <- gsub("\\{#[^}]*\\}", "", h)   # explicit anchors are not words
        n <- nwords(h)
        # A heading is prose a reader sees, so it is checked for the em dash too.
        if (grepl("—", ungl(strip_code(h)))) bad_dash <- c(bad_dash, where(i))
        if (grepl(numbered, strip_code(h))) bad_number <- c(bad_number, where(i))
        # A heading is already prominent, so bold inside one emphasizes
        # nothing; italic keeps its contrastive job there and stays legal.
        if (grepl("\\*\\*", strip_code(h))) bad_hbold <- c(bad_hbold, where(i))
        # Two sentences in a heading is the same defect as an over-long one: the
        # argument has climbed out of the paragraph and into the label. A capital
        # after the stop is what marks a second sentence; requiring it keeps
        # "Table-level vs. step-level data" out of the report.
        if (n > MAX_HEADING || grepl("[.!?]\\s+[A-Z]", h))
          bad_head <- c(bad_head, sprintf("  %s:%d  [%dw] %s", short, i, n, trimws(h)))
        if (!grepl(law_heading, line)) {
          # A word opening a second sentence is capitalized by grammar rather
          # than by Title Case, so it is neutralized before the count.
          h2 <- gsub("([.!?])\\s+[A-Z]", "\\1 x", strip_code(h))
          words <- strsplit(trimws(gsub("[^A-Za-z' ]", " ", h2)), "\\s+")[[1]]
          words <- words[nzchar(words)]
          if (length(words) > 1L) {
            capd <- words[-1][grepl("^[A-Z]", words[-1]) & !(words[-1] %in% proper)]
            if (length(capd))
              bad_case <- c(bad_case, sprintf("  %s:%d  %s   (%s)", short, i,
                                              trimws(h), paste(capd, collapse = ", ")))
          }
        }
        next
      }

      prose <- strip_code(line)

      # --- Em dash ----------------------------------------------------------
      if (grepl("—", ungl(prose))) bad_dash <- c(bad_dash, where(i))

      # --- Chapters and parts named by number -------------------------------
      if (grepl(numbered, prose)) bad_number <- c(bad_number, where(i))

      # --- Idiom ------------------------------------------------------------
      # **Matched across the line break, not within it.** Book prose is
      # hard-wrapped, so a phrase can start on one line and finish on the next,
      # and a check that reads one line at a time cannot see it. This one
      # missed `falls behind` in the vocabulary appendix for exactly that
      # reason, while catching every instance that happened to sit on one line.
      #
      # The window is this line plus the next, whitespace collapsed, which is
      # enough for any phrase in the list: the longest is five words and no
      # wrap splits a five-word phrase across three lines. The report still
      # names the line the phrase *starts* on.
      window <- if (i < length(lines)) paste(line, lines[i + 1L]) else line
      low <- tolower(gsub("[[:space:]]+", " ", window))
      for (p in idioms) {
        # Only report a hit that begins on this line, or a wrapped phrase is
        # reported twice, once from each end of the break.
        if (grepl(p, low, fixed = TRUE) &&
            !grepl(p, tolower(gsub("[[:space:]]+", " ",
                                   if (i < length(lines)) lines[i + 1L] else "")),
                   fixed = TRUE))
          bad_idiom <- c(bad_idiom, sprintf("  %s:%d  \"%s\"", short, i, p))
      }

      # --- Bolded sentences -------------------------------------------------
      # A short bold run-in label may open a *list item* or a *paragraph*, with
      # the terminal period inside the bold. Those are the two carve-outs, and
      # they are one device in two places. Anything longer than MAX_BOLD, or a
      # bold run starting anywhere other than the front, is a sentence wearing
      # bold, and a bolded sentence reads as a box.
      #
      # The paragraph spelling was blessed on 2026-08-11, after it turned out to
      # be a house pattern about fifteen times over. This check allowed it only
      # by accident before then: a label of three words or fewer never tripped
      # the terminal-period test, so the short ones passed and the rest failed.
      if (!nzchar(trimws(line))) {           # a blank line ends a paragraph, so
        b_open <- FALSE; b_text <- ""        # an unmatched `**` cannot run away
        at_para <- TRUE
      } else {
        starts_para <- at_para
        at_para <- FALSE
        # `strsplit` drops trailing empty fields, so a line *ending* in `**`
        # comes back one segment short and the closing delimiter is never seen.
        # The run then stays open and swallows the next line. Count the
        # delimiters and pad instead of trusting the split.
        ndelim <- if (grepl("**", line, fixed = TRUE))
          length(gregexpr("**", line, fixed = TRUE)[[1]]) else 0L
        segs <- strsplit(line, "**", fixed = TRUE)[[1]]
        if (length(segs) < ndelim + 1L)
          segs <- c(segs, rep("", ndelim + 1L - length(segs)))
        nseg <- length(segs)
        for (j in seq_len(nseg)) {
          if (b_open) b_text <- paste0(b_text, segs[j])
          if (j < nseg) {                    # a `**` delimiter follows
            if (b_open) {
              n <- nwords(b_text)
              punct <- grepl("[.!?]\\s+[A-Z]", b_text) ||
                (grepl("[.!?]$", trimws(b_text)) && n > 3L)
              if ((n > MAX_BOLD || punct) && !((b_item || b_para) && n <= MAX_BOLD))
                bad_bold <- c(bad_bold, sprintf("  %s:%d  [%dw] **%s**",
                                                short, b_start, n, trimws(b_text)))
              b_open <- FALSE; b_text <- ""
            } else {
              b_open <- TRUE; b_start <- i; b_text <- ""
              # A run-in label is the first bold on a list-item line, or the
              # first bold on the opening line of a paragraph, where nothing at
              # all precedes the `**`.
              b_item <- (j == 1L) && grepl("^\\s*([-*+]|[0-9]+\\.)\\s+$", segs[1])
              b_para <- (j == 1L) && starts_para && !nzchar(segs[1])
            }
          }
        }
        if (b_open) b_text <- paste0(b_text, " ")   # the run crosses a line break
      }
    }
  }

  # --- How often a run-in label opens a paragraph -------------------------
  #
  # **The label is blessed, so this is what stops it spreading.** One per
  # section: a section with a label on every paragraph has no emphasis in it,
  # only weight, and the eye learns to skip the bold rather than stop at it.
  # This is the private documents' native voice one directory away, which is
  # exactly why the book needs a number on it rather than a preference.
  #
  # The carve-out is a **parallel series**, where the labels name the items of
  # one list and nothing unlabeled sits between them: the vocabulary chapter
  # labels the five kinds of word, and the preface labels two decisions. A
  # code chunk between two labels does not break a series — the vocabulary
  # chapter prints each shelf after naming it — so only an unlabeled
  # *paragraph* does. Nor does a **hidden answer**, a `<details>` block: the
  # practice chapter labels its questions, and a reader who has not opened an
  # answer sees one question after another.
  #
  # Measured 2026-08-12 before the rule was written: 20 labels, 9 files, two
  # sections holding more than one, and both of those are series.
  for (f in qmds) {
    lines <- readLines(f, warn = FALSE)
    short <- sub("^.*book/", "", f)
    fence <- FALSE
    section <- "(top)"; section_at <- 0L
    labeled <- integer(0); plain <- integer(0)
    hidden <- FALSE

    flush <- function() {
      if (length(labeled) < 2L) return(invisible(NULL))
      between <- plain[plain > min(labeled) & plain < max(labeled)]
      if (length(between))
        bad_dense <<- c(bad_dense, sprintf(
          "  %s:%d  %d run-in labels under `%s`, and %d unlabeled paragraph(s) between them",
          short, section_at, length(labeled), section, length(between)))
      invisible(NULL)
    }

    at_para <- TRUE
    for (i in seq_along(lines)) {
      line <- lines[[i]]
      if (grepl("^\\s*```", line)) { fence <- !fence; at_para <- TRUE; next }
      if (fence) next
      if (grepl("^<details", line)) { hidden <- TRUE; next }
      if (grepl("^</details>", line)) { hidden <- FALSE; at_para <- TRUE; next }
      if (hidden) next
      if (!nzchar(trimws(line))) { at_para <- TRUE; next }
      if (grepl("^## ", line)) {
        flush()
        labeled <- integer(0); plain <- integer(0)
        section <- trimws(sub("^##\\s*", "", line)); section_at <- i
        at_para <- TRUE
        next
      }
      if (at_para) {
        at_para <- FALSE
        # Prose paragraphs only. A list item, a table row, a block quote, a
        # div fence and a heading are all shapes this rule has no opinion on.
        #
        # **A bullet needs the space after it, and that is not fussiness.** The
        # first version wrote the marks as one class, `[-*+>|:#<]`, which
        # matches the first `*` of `**A label**` — so every label this rule
        # exists to count was skipped as a list item and the check could not
        # fail. Found by breaking it on purpose; it had reported PASS over a
        # deliberate violation.
        if (!grepl("^\\s*(([-*+]|[0-9]+\\.)\\s|[>|:#<])", line)) {
          if (grepl("^\\*\\*", line)) labeled <- c(labeled, i) else plain <- c(plain, i)
        }
      }
    }
    flush()
  }

  total <- length(bad_bold) + length(bad_dash) + length(bad_head) +
    length(bad_case) + length(bad_call) + length(bad_idiom) +
    length(bad_number) + length(bad_hbold) + length(bad_dense) + length(bad_word) +
    length(bad_two)

  report <- function(items, headline, advice) {
    if (!length(items)) return(invisible(NULL))
    cat(headline, "\n", sep = "")
    cat(paste(items, collapse = "\n"), "\n", sep = "")
    cat("  ", advice, "\n", sep = "")
  }

  if (total) {
    report(bad_bold, "FAIL: a whole sentence is set in bold",
           "Bold introduces a term; it does not emphasize a sentence. Set it plain.")
    report(bad_dash, "FAIL: em dash in text a reader sees",
           "Use a comma, a colon, a semicolon, parentheses, or two sentences.")
    report(bad_head, "FAIL: heading is a sentence, not a label",
           "A short noun phrase, eight words at most. The argument goes in the paragraph.")
    report(bad_case, "FAIL: heading is in Title Case",
           "Sentence case: 'Window expressions', not 'Window Expressions'.")
    report(bad_call, "FAIL: callout box",
           "Weave the point into the prose, or let the output show it.")
    report(bad_idiom, "FAIL: idiom does not translate",
           "Say the literal thing.")
    report(bad_number, "FAIL: a chapter or part named by number",
           "Link it by title. Numbers shift when a chapter is inserted.")
    report(bad_hbold, "FAIL: bold inside a heading",
           "A heading is already prominent. Italic for contrastive stress; otherwise plain.")
    report(bad_word, "FAIL: `pipeline` before the part that needs the word",
           "Say *sentence*. The two are one thing, and the teaching parts use one word for it.")
    report(bad_two, "FAIL: a sentence speaks of two languages, and there are three",
           "Say *every language* or *all three*, or name the ones that you mean.")
    report(bad_dense, "FAIL: more than one run-in label in a section",
           "One per section. Label the paragraph whose claim is the surprising one, or make them a series with nothing unlabeled between.")
    stop("check_prose: ", total, " prose inconsistency(ies)")
  }

  cat("PASS: prose is consistent (", length(qmds), "files )\n")
  invisible(TRUE)
}

# Run standalone as well as sourced, so the guard is usable before there is a
# test suite to source it from.
if (sys.nframe() == 0L) check_prose()
