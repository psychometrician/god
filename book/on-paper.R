# What a web page shows as HTML, written for the book's PDF. `_setup.qmd` reads this file
# for the PDF alone.
#
# `show_steps` and gog draw with SVG, which is markup that a browser reads. LaTeX cannot, and would
# print the words of the drawing one after another. So the drawing is saved as a file and
# the page shows the file, which Quarto makes ready for LaTeX with `rsvg-convert`.
on_paper_count <- 0L
on_paper_picture <- function(svg) {
  svg <- paste(svg, collapse = "\n")
  on_paper_count <<- on_paper_count + 1L
  file <- sub("[^/]*$", sprintf("steps-%d.svg", on_paper_count), knitr::fig_path(".svg"))
  # A page can move its own working folder, and the picture belongs beside the page.
  saved <- file.path(knitr::opts_knit$get("output.dir"), file)
  dir.create(dirname(saved), recursive = TRUE, showWarnings = FALSE)
  writeLines(enc2utf8(svg), saved, useBytes = TRUE)
  # A drawing of 966 is as wide as the text, and a narrower one keeps its letters the same size.
  wide <- as.numeric(gsub('[^0-9.]', "", regmatches(svg, regexpr('width="[0-9.]+"', svg))))
  sprintf("\n\n![](%s){width=%d%%}\n\n", file, min(100L, as.integer(round(100 * wide / 966))))
}

registerS3method("knit_print", "god_steps", function(x, ...) knitr::asis_output(on_paper_picture(format(x, "svg"))),
                 envir = asNamespace("knitr"))

reticulate::py_run_file(find_up("book/on-paper.py"))
