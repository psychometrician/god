# The engine that was built for this computer, downloaded and checked. `configure` runs this at the install:
#
#     Rscript --vanilla tools/engine.R <list> <folder>
#
# Each release has the engine ready-made for five kinds of computer. `.prepare` puts their addresses into
# the package, and the SHA-256 of each file beside its address. So a file that is not the one the package
# was made with is never used, wherever it came from.
#
# It is R that downloads, checks and unpacks, because a computer that installs an R package has R, and may
# have none of curl, wget and tar. Nothing here stops an install: it says in one line what went wrong, and
# `configure` builds the engine from its source instead.

# "macos aarch64", in the words of the list. R's own processor is asked and not the computer's: an R for
# Intel runs on a Mac with Apple's processor, and calls an engine of its own kind.
this_computer <- function() {
  system <- Sys.info()[["sysname"]]
  known <- c(Darwin = "macos", Linux = "linux", Windows = "windows")
  paste(if (system %in% names(known)) known[[system]] else tolower(system), R.version$arch)
}

# `tools::sha256sum` came with R 4.5. Before it, each system has a program that works it out.
sha256 <- function(file) {
  if ("sha256sum" %in% getNamespaceExports("tools")) return(unname(getExportedValue("tools", "sha256sum")(file)))
  for (command in list("sha256sum", c("shasum", "-a", "256"), c("openssl", "dgst", "-sha256"))) {
    if (!nzchar(Sys.which(command[1L]))) next
    said <- tryCatch(suppressWarnings(system2(command[1L], c(command[-1L], shQuote(file)), stdout = TRUE, stderr = FALSE)),
                     error = function(e) character())
    found <- regmatches(said, regexpr("[0-9a-f]{64}", said))
    if (length(found)) return(found[1L])
  }
  ""
}

# The file at an address, or what R said when it could not be had. A server that was busy is asked once more.
download <- function(address, file) {
  said <- "nothing came"
  for (try in 1:2) {
    began <- Sys.time()
    told <- character()
    ended <- tryCatch(
      withCallingHandlers(utils::download.file(address, file, mode = "wb", quiet = TRUE), warning = function(w) {
        told <<- c(told, conditionMessage(w))
        invokeRestart("muffleWarning")
      }),
      error = function(e) {
        if (!length(told)) told <<- conditionMessage(e)
        1L
      }
    )
    if (identical(as.integer(ended), 0L) && file.exists(file)) return("")
    if (length(told)) said <- told[length(told)]
    if (difftime(Sys.time(), began, units = "secs") > 10) break
    Sys.sleep(1)
  }
  gsub("[[:space:]]+", " ", said)
}

# "" where the engine is in `into`, and otherwise why it is not.
fetch_engine <- function(list, into, computer = this_computer()) {
  engines <- utils::read.table(list, col.names = c("system", "processor", "sha256", "address"), colClasses = "character")
  mine <- engines[paste(engines$system, engines$processor) == computer, ]
  if (nrow(mine) != 1L) return(paste0("There is none ready-made for this kind of computer (", computer, ")."))
  dir.create(into, showWarnings = FALSE, recursive = TRUE)
  file <- file.path(into, "engine.tar.gz")
  on.exit(unlink(file))
  said <- download(mine$address, file)
  if (nzchar(said)) return(paste0("It could not be downloaded: ", said))
  hash <- sha256(file)
  if (!nzchar(hash)) return("Nothing on this computer can check the file that came, so it was not used.")
  if (hash != mine$sha256) return(paste0("The file that came from ", mine$address, " is not the one it should be, so it was not used."))
  utils::untar(file, exdir = into, tar = "internal")
  Sys.chmod(list.files(into, pattern = "^god-cli", full.names = TRUE), "755")
  ""
}

if (sys.nframe() == 0L) {
  options(timeout = 120)
  asked <- commandArgs(trailingOnly = TRUE)
  said <- tryCatch(fetch_engine(asked[1L], asked[2L]), error = function(e) gsub("[[:space:]]+", " ", conditionMessage(e)))
  cat(said)
  quit(status = if (nzchar(said)) 1L else 0L)
}
