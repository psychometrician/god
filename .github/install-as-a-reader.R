# Installs god as the front page of the R package says to, line for line. Only R-universe's address is another
# one: a folder on the web that holds the package as a release will have it, with its engine to download.
#
#     Rscript .github/install-as-a-reader.R <address> <library>
#
# `r-install.yml` runs it on the oldest R that god takes, on the newest and between them. **R itself has to ask for
# the packages here.** A server that chooses by what R says of itself gives plain R on Linux the source of DuckDB, and
# RStudio's R, or curl with R's name on it, the ready-built one.

asked <- commandArgs(trailingOnly = TRUE)
page <- paste(readLines("r-pkg/god/README.md", encoding = "UTF-8"), collapse = "\n")
blocks <- regmatches(page, gregexpr("(?s)```r\n.*?\n```", page, perl = TRUE))[[1L]]
blocks <- gsub("^```r\n|\n```$", "", grep("install.packages(\"god\"", blocks, fixed = TRUE, value = TRUE))
stopifnot("the front page has a line for Windows and macOS, and one for Linux" = length(blocks) == 2L,
          "the second is Linux's" = grepl("linux", blocks[2L]) && !grepl("linux", blocks[1L]))
line <- blocks[if (Sys.info()[["sysname"]] == "Linux") 2L else 1L]
line <- sub("https://psychometrician.r-universe.dev", asked[1L], line, fixed = TRUE)
cat(R.version.string, "\n", line, "\n", sep = "")

# Where a package has to be put together, R asks somebody who sits there, and does nothing in a script.
options(install.packages.compile.from.source = "always")
dir.create(asked[2L], recursive = TRUE, showWarnings = FALSE)
.libPaths(asked[2L])
began <- Sys.time()
eval(parse(text = line))
cat(sprintf("installed in %.0f seconds\n", as.numeric(difftime(Sys.time(), began, units = "secs"))))
stopifnot("god was installed" = nzchar(system.file(package = "god", lib.loc = asked[2L])))
