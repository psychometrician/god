"""How Python shows a table, a drawing and a plot in the book's PDF. `on-paper.R` runs this.

A web page takes a table as HTML, which god's sentence writes by itself. A PDF has no HTML,
so Python's tables would be a picture of a terminal between R's table and Julia's. Here the
same values are written as a plain table, with no row numbers, as on the web page.
"""
import html
import re
from importlib.util import find_spec

import pandas as pd
from god import collect
from god.run import _Steps
from god.verbs import Pipeline
from pandas.io.formats.format import DataFrameFormatter
from pandas.io.formats.style import Styler


def _on_paper(sentence):
    table = collect(sentence)
    # pandas' own text for each value, by column, with the settings of the book.
    if len(table):
        columns = DataFrameFormatter(table, index=False, max_rows=60, max_cols=len(table.columns)).get_strcols()
    else:
        columns = [[str(name)] for name in table.columns]
    return _written(table, zip(*columns))


def _written(table, rows):
    # A sign that Markdown would read as its own is written so that it is only a sign.
    rows = [[re.sub(r"([!-/:-@\[-`{-~])", r"\\\1", " ".join(cell.split())) for cell in row] for row in rows]
    rows.insert(1, ["---:" if pd.api.types.is_numeric_dtype(kind) else ":---" for kind in table.dtypes])
    return "\n" + "\n".join(f"| {' | '.join(row)} |" for row in rows) + "\n"


def _styled(styler):
    # A table with a style of its own, whose row numbers the page has hidden.
    lines = styler.to_string(delimiter="\t").rstrip("\n").split("\n")
    return _written(styler.data, [html.unescape(line).split("\t") for line in lines])


Pipeline._repr_markdown_ = _on_paper
Styler._repr_markdown_ = _styled
# `r` is R's side of the page, which knitr puts here before the first example runs.
_Steps._repr_markdown_ = lambda steps: r.on_paper_picture(steps.svg)  # noqa: F821
if find_spec("gog"):  # the page that draws with it
    from gog import spec as _gog

    _gog.Plot._repr_markdown_ = lambda plot: r.on_paper_picture(_gog.render_svg(plot))  # noqa: F821
