# julia.R: how a Julia example runs in a page that R builds, and how its answer is shown.
#
# Knitr runs R by itself and Python through reticulate. For Julia this gives it an engine: one Julia
# process for a page, which runs its examples in order, as a reader would (`julia.jl`).
#
# **A page never waits for a Julia that it does not use.** Where a page has a Julia example that runs,
# the process starts first, so that it is ready by the time that R and Python are. Where Julia is not
# installed, everything but a Julia example still works.
#
# `GOD_BOOK_JULIA` names a Julia that is not on the PATH.

god_julia <- new.env()

god_julia_program <- function() {
  found <- c(Sys.getenv("GOD_BOOK_JULIA"), Sys.which("julia"), path.expand("~/.juliaup/bin/julia"))
  found <- found[nzchar(found) & file.exists(found)]
  if (length(found)) found[[1]] else NULL
}

# The Julia examples of some pages, as text, but for the ones that a page only shows.
god_julia_examples <- function(files) {
  unlist(lapply(files, function(file) {
    lines <- readLines(file, warn = FALSE)
    fences <- grep("^\\s*```", lines)
    unlist(lapply(grep("^\\s*```\\{julia", lines), function(open) {
      code <- lines[seq(open, fences[fences > open][1])]
      if (!any(grepl("^#\\|\\s*eval:\\s*false", code))) paste(code, collapse = "\n")
    }))
  }))
}

# Julia started for the examples of these pages, if they have any that run.
#
# **DuckDB's package for Julia, at 2.0.1, cannot download a part of DuckDB**, such as the one that reads
# SQLite. DuckDB's own library can, so an example with `INSTALL` in it has that one, as the reader who
# follows the page does. `parity/own_duckdb.py` keeps it, and says where Julia is to look.
god_julia_ready <- function(files) {
  examples <- god_julia_examples(files)
  if (!length(examples) || is.null(god_julia_program())) return(invisible())
  if (any(grepl("INSTALL ", examples, fixed = TRUE))) {
    python <- c(file.path(find_up("book"), ".venv/bin/python"), Sys.which("python3"))
    god_julia$load_path <- system2(python[file.exists(python)][[1]], find_up("parity/own_duckdb.py"), stdout = TRUE)
  }
  god_julia_start()
}

# Started once. What it says about itself goes in a file, for the day that it stops.
god_julia_start <- function() {
  if (!is.null(god_julia$process)) return(invisible(god_julia$process))
  program <- god_julia_program()
  if (is.null(program)) {
    stop("the book's Julia examples need Julia, and there is none on the PATH. ",
         "Install it from https://julialang.org, or point GOD_BOOK_JULIA at one.", call. = FALSE)
  }
  # What `book/julia` lists, once it is installed. Before that the packages that god itself needs,
  # which are all that most pages use.
  project <- find_up("book/julia")
  if (!file.exists(file.path(project, "Manifest.toml"))) project <- find_up("jl-pkg/GrammarOfData")
  god_julia$said <- tempfile("julia-", fileext = ".log")
  # R tells the programs it starts where its own libraries are, and Julia brings its own.
  god_julia$process <- processx::process$new(
    program,
    c("--startup-file=no", "--color=no", paste0("--project=", project), find_up("book/julia.jl")),
    stdin = "|", stdout = "|", stderr = god_julia$said, encoding = "UTF-8",
    env = c("current", LD_LIBRARY_PATH = "", DYLD_FALLBACK_LIBRARY_PATH = "",
            if (length(god_julia$load_path)) c(JULIA_LOAD_PATH = god_julia$load_path))
  )
  invisible(god_julia$process)
}

# What each statement of some code showed, and the error that ended it if one did. It runs in the
# directory that R is in, as Python's does.
god_julia_run <- function(code) {
  code <- enc2utf8(paste(code, collapse = "\n"))
  process <- god_julia_start()
  left <- charToRaw(paste0(nchar(code, "bytes"), " ", enc2utf8(getwd()), "\n", code))
  while (length(left)) left <- process$write_input(left)
  repeat {
    process$poll_io(-1)
    line <- process$read_output_lines(1)
    if (length(line)) break
    if (!process$is_alive()) {
      stop("Julia stopped while it built this page:\n",
           paste(readLines(god_julia$said, warn = FALSE), collapse = "\n"), call. = FALSE)
    }
  }
  jsonlite::fromJSON(line, simplifyVector = FALSE)
}

# The text form that each of some Julia pipelines writes, as the package writes it, before the
# engine has read it. Each one runs too, so a page can hold a table of spellings to it, and a
# spelling that stops working stops the build.
god_julia_writes <- function(pipelines) {
  vapply(pipelines, function(pipeline) {
    answer <- god_julia_run(sprintf('let p = %s; collect(p); print(GrammarOfData.sentence_of(p)) end', pipeline))
    if (!is.null(answer$problem)) {
      stop("the Julia spelling `", pipeline, "` stopped: ", answer$problem$text, call. = FALSE)
    }
    paste(vapply(answer$pieces, function(piece) piece$text, ""), collapse = "")
  }, "", USE.NAMES = FALSE)
}

# A table as R holds one, with the values in the kinds that R has for them.
god_julia_table <- function(piece) {
  columns <- Map(function(kind, values) {
    values <- vapply(values, function(value) if (is.null(value)) NA_character_ else value, character(1))
    switch(kind, number = as.numeric(values), date = as.Date(values), truth = values == "true",
           time = as.POSIXct(values, tz = "UTC", format = "%Y-%m-%dT%H:%M:%OS"), values)
  }, piece$kinds, piece$columns)
  structure(columns, names = unlist(piece$names), class = "data.frame", row.names = .set_row_names(length(columns[[1]])))
}

god_julia_engine <- function(options) {
  source <- structure(list(src = options$code), class = "source")
  if (!isTRUE(options$eval)) return(knitr::engine_output(options, out = list(source)))
  answer <- god_julia_run(options$code)
  # A cell with nothing in it is `missing` in Julia.
  was <- options(knitr.kable.NA = "missing")
  on.exit(options(was))
  out <- lapply(answer$pieces, function(piece) {
    switch(piece$is,
           table = knitr::knit_print(god_julia_words(god_julia_table(piece)), options),
           picture = knitr::asis_output(if (knitr::is_latex_output()) on_paper_picture(piece$text) else piece$text),
           note = if (isTRUE(options$message)) piece$text,
           piece$text)
  })
  out <- if (identical(options$results, "hide")) list() else Filter(Negate(is.null), out)
  if (!is.null(answer$problem)) {
    if (!isTRUE(options$error)) stop("a Julia example stopped: ", answer$problem$text, "\nin\n", paste(options$code, collapse = "\n"), call. = FALSE)
    out <- c(out, list(knitr::asis_output(knitr::knit_hooks$get("error")(answer$problem$text, options))))
  }
  knitr::engine_output(options, out = c(if (!isFALSE(options$echo)) list(source), out))
}

# Yes and no in Julia's own words for them.
god_julia_words <- function(table) {
  truths <- vapply(table, is.logical, logical(1))
  table[truths] <- lapply(table[truths], function(column) ifelse(column, "true", "false"))
  table
}

if (requireNamespace("knitr", quietly = TRUE)) knitr::knit_engines$set(julia = god_julia_engine)

# The page being built, if one is.
if (isTRUE(getOption("knitr.in.progress"))) god_julia_ready(knitr::current_input())
