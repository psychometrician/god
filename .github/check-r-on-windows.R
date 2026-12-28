# The installed R package where it meets the operating system: finding its engine, calling it in R's own
# process and as a program, and text that crosses to DuckDB and back. CI runs it on Windows from a folder
# with no checkout above it, on the same file that a reader installs. It runs on any system.

library(god)
same <- function(what, got, wanted) {
  if (!isTRUE(all.equal(as.data.frame(got), wanted, check.attributes = FALSE))) {
    print(got)
    stop("FAIL: ", what, call. = FALSE)
  }
  cat("PASS:", what, "\n")
}
cat("god", format(packageVersion("god")), "|", R.version.string, "|", .Platform$OS.type, "\n")

sales <- data.frame(product = c("pen", "cup", "pen", NA), revenue = c(3, 4, 5, 6))
same("a pipeline answers",
     sales |> summarize(total = total(revenue), by = product) |> sort(product),
     data.frame(product = c("cup", "pen", NA), total = c(4, 8, 6)))
same("the text form answers", run("sales then keep where [revenue] > 4 then take 1"),
     data.frame(product = "pen", revenue = 5))

# Text outside ASCII, in a value, in a column's name and in the sentence itself.
cities <- data.frame(city = c("Z\u00fcrich", "\uc11c\uc6b8", "Oslo"), n = 1:3)
names(cities)[2] <- "gr\u00f6\u00dfe"
same("text outside ASCII comes back whole", run("cities then keep where [city] is \"\uc11c\uc6b8\""),
     setNames(data.frame("\uc11c\uc6b8", 2L), c("city", "gr\u00f6\u00dfe")))

# One line far longer than the 8,191 characters that a command on Windows may have.
many <- paste(sprintf("[revenue] is %d", 1:900), collapse = " or ")
same("a sentence of 14,000 characters answers", run(paste("sales then keep where", many))[, "revenue", drop = FALSE],
     data.frame(revenue = c(3, 4, 5, 6)))

# A table with dates, times and gaps, there and back.
when <- data.frame(day = as.Date("2026-12-28") + 0:1, at = as.POSIXct("2026-12-28 09:30:00", tz = "UTC") + c(0, NA))
same("dates and times come back as they were", when |> take(2), when)

message <- tryCatch({ sales |> keep(revenu > 4) |> print(); "" }, error = conditionMessage)
if (!grepl("revenue", message)) stop("FAIL: a mistyped column names the right one: ", message)
cat("PASS: a mistyped column names the right one\n")
