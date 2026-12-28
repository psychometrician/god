# peek.R: the first rows of a table, shown before the first example that reads it.
#
# A sentence names its columns and never its rows. A reader who has not seen the table
# cannot tell what `region` holds, or how many rows an answer came from. So a page shows
# each table once, above the first example that uses it:
#
#   ```{r}
#   #| echo: false
#   peek(sales)
#   ```
#
# The chunk is hidden, because a call of R's beside a sentence in three languages would
# give a reader of Python or Julia a line that is not theirs. Two or more tables that one
# example reads are shown one after another. `_setup.qmd` loads this file.
#
# A table of more than eight columns does not fit the page. It is shown by its first five
# columns, a `…` and its last one, and the caption says how many there are.
peek <- function(x, n = 5) {
  name <- deparse(substitute(x))
  total <- nrow(x)
  caption <- if (total == 1L) sprintf("`%s`: its one row", name)
             else if (n >= total) sprintf("`%s`: all %d rows", name, total)
             else sprintf("`%s`: first %d of %s rows", name, n, format(total, big.mark = ","))
  rows <- utils::head(as.data.frame(x), n)
  wide <- ncol(rows)
  if (wide > 8L) {
    rows <- cbind(rows[1:5], `…` = "…", rows[wide])
    caption <- sprintf("%s, 6 of %d columns", caption, wide)
  }
  knitr::kable(rows, caption = caption, row.names = FALSE)
}
