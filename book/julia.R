# julia.R: how a Julia example runs in a page that R builds, and how its answer is shown.
#
# Knitr runs R by itself and Python through reticulate. For Julia this gives it an engine: one Julia
# process for a page, which runs its examples in order, as a reader would (`julia.jl`).
#
# **A page never waits for a Julia that it does not use.** Where a page has a Julia example the
# process starts first, so that it is ready by the time that R and Python are. Where Julia is not
# installed, everything but a Julia example still works.
#
# `GOD_BOOK_JULIA` names a Julia that is not on the PATH.

god_julia <- new.env()

god_julia_program <- function() {
  found <- c(Sys.getenv("GOD_BOOK_JULIA"), Sys.which("julia"), path.expand("~/.juliaup/bin/julia"))
  found <- found[nzchar(found) & file.exists(found)]
  if (length(found)) found[[1]] else NULL
}

# Started once. What it says about itself goes in a file, for the day that it stops.
god_julia_start <- function() {
  if (!is.null(god_julia$process)) return(invisible(god_julia$process))
  program <- god_julia_program()
  if (is.null(program)) {
    stop("the book's Julia examples need Julia, and there is none on the PATH. ",
         "Install it from https://julialang.org, or point GOD_BOOK_JULIA at one.", call. = FALSE)
  }
  god_julia$said <- tempfile("julia-", fileext = ".log")
  # R tells the programs it starts where its own libraries are, and Julia brings its own.
  god_julia$process <- processx::process$new(
    program,
    c("--startup-file=no", "--color=no", paste0("--project=", find_up("jl-pkg/GrammarOfData")), find_up("book/julia.jl")),
    stdin = "|", stdout = "|", stderr = god_julia$said, encoding = "UTF-8",
    env = c("current", LD_LIBRARY_PATH = "", DYLD_FALLBACK_LIBRARY_PATH = "")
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
           picture = knitr::asis_output(piece$text),
           note = if (isTRUE(options$message)) piece$text,
           piece$text)
  })
  out <- if (identical(options$results, "hide")) list() else Filter(Negate(is.null), out)
  if (!is.null(answer$problem)) {
    if (!isTRUE(options$error)) stop("a Julia example stopped:\n", paste(options$code, collapse = "\n"), "\n", answer$problem$text, call. = FALSE)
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

# The page being built, if one is and it has a Julia example.
if (isTRUE(getOption("knitr.in.progress")) && !is.null(god_julia_program()) &&
    any(grepl("^\\s*```\\{julia", readLines(knitr::current_input(), warn = FALSE)))) {
  god_julia_start()
}
