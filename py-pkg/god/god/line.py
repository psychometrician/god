"""The reader's own line, read back from the file or the cell that holds it.

**Python hands god what the reader's words made, and not the words.** `keep(orders.price > 5)`
arrives as a column of yes and no that pandas worked out before the pipeline began, and the most a
message could say was that it is one. R hands over the words, so its half shows the reader's line
with the column named, `keep(price > 5)`. Here the same is read from the source, for a refusal and
for nothing else.

**Where Python kept no source**, as in `exec`, in a chunk run from R or at a prompt before Python
3.13, each function here answers None, and the refusal says the same without the line in it.
"""

from __future__ import annotations

import ast
import itertools
import linecache
import operator
import os
import sys
from typing import NamedTuple

from .columns import Expr, GodError, _MISSING, _column_of_data, _host_column, _of_god, _of_host, _readers_own, _spelled_name
from .columns import col, is_frame


class _Unread(Exception):
    """A piece of the line that is not worked out a second time."""


class _Named(NamedTuple):
    """`orders.price` or `orders["price"]` in the line."""

    node: ast.expr
    table_node: ast.expr
    table: object
    name: str


_JOINS = {
    ast.Add: operator.add, ast.Sub: operator.sub, ast.Mult: operator.mul, ast.Div: operator.truediv,
    ast.FloorDiv: operator.floordiv, ast.Mod: operator.mod, ast.Pow: operator.pow,
    ast.BitAnd: operator.and_, ast.BitOr: operator.or_, ast.RShift: operator.rshift,
}
_COMPARES = {
    ast.Eq: operator.eq, ast.NotEq: operator.ne, ast.Lt: operator.lt, ast.LtE: operator.le,
    ast.Gt: operator.gt, ast.GtE: operator.ge,
}
_SIGNS = {ast.Invert: operator.invert, ast.USub: operator.neg, ast.UAdd: operator.pos}


class Line:
    """The line Python was working out when god refused: the call or the operator it had reached
    (`here`), the verb around that (`whole`), and the pipeline that the verb ends (`pipe`)."""

    __slots__ = ("frame", "source", "starts", "here", "whole", "pipe")

    def __init__(self, frame, source: str, here, whole, pipe):
        self.frame, self.here, self.whole, self.pipe = frame, here, whole, pipe
        # Python counts a column of the source in bytes.
        self.source = source.encode()
        self.starts = [0, *itertools.accumulate(len(row) for row in self.source.splitlines(keepends=True))]

    def held(self, node):
        """What a name of the reader's holds, or a name inside what it holds, read where each is
        kept, so that nothing of the reader's runs."""
        if isinstance(node, ast.Name):
            for names in (self.frame.f_locals, self.frame.f_globals, self.frame.f_builtins):
                if node.id in names:
                    return names[node.id]
        elif isinstance(node, ast.Attribute):
            try:
                return vars(self.held(node.value)).get(node.attr, _MISSING)
            except TypeError:
                return _MISSING
        elif isinstance(node, ast.Subscript) and isinstance(node.slice, ast.Constant):
            of, key = self.held(node.value), node.slice.value
            if isinstance(of, dict):
                return dict.get(of, key, _MISSING)
            if isinstance(of, (list, tuple)) and type(key) is int and -len(of) <= key < len(of):
                return of[key]
        return _MISSING

    def head(self):
        """The table that the pipeline starts from, or None where the line does not say."""
        from .verbs import Pipeline

        node = self.pipe
        while isinstance(node, ast.BinOp) and isinstance(node.op, ast.RShift):
            node = node.left
        table = _MISSING if node is None else self.held(node)
        if isinstance(table, Pipeline):
            table = table.origins[table.source]
        return table if table is not _MISSING and is_frame(table) else None

    def named(self, within) -> list[_Named]:
        """Each column of a table that this piece of the line names through the table."""
        found = []
        for node in ast.walk(within):
            if isinstance(node, ast.Attribute):
                name, of = node.attr, node.value
            elif isinstance(node, ast.Subscript) and isinstance(node.slice, ast.Constant):
                name, of = node.slice.value, node.value
            else:
                continue
            table = self.held(of)
            # `orders.size` is pandas' own, in a table with a column of that name too.
            if table is _MISSING or not isinstance(name, str) or not _host_column(table, name) or (
                    isinstance(node, ast.Attribute) and hasattr(type(table), name)):
                continue
            found.append(_Named(node, of, table, name))
        return found

    def place(self, node) -> tuple[int, int]:
        return self.starts[node.lineno - 1] + node.col_offset, self.starts[node.end_lineno - 1] + node.end_col_offset

    def text(self, node, swaps: dict | None = None) -> str | None:
        """A piece of the line as the reader wrote it, with each piece of `swaps` written as what it
        is swapped for. None where it is too long for an example, or holds a comment."""
        start, end = self.place(node)
        told, last = [], start
        for (a, b), put in sorted((self.place(piece), put) for piece, put in (swaps or {}).items()):
            if last <= a and b <= end:
                told += [self.source[last:a].decode(), put]
                last = b
        rows = ("".join(told) + self.source[last:end].decode()).splitlines()
        out = rows[0]
        for row in map(str.strip, rows[1:]):
            if row.startswith((")", "]", "}")):
                out = out.rstrip().removesuffix(",") + row
            else:
                out = out.rstrip() + ("" if out.endswith(("(", "[", "{")) else " ") + row
        return None if len(out) > 120 or (len(rows) > 1 and "#" in out) else out

    def worked_out(self, node, swaps: dict):
        """A piece of the line worked out again, with a column of god's where each of `swaps` stands.

        The reader's line has just run, so its names, its operators and its columns' methods can be
        asked again. A function of the reader's own is never called a second time."""
        def of(piece):
            return self.worked_out(piece, swaps)

        if node in swaps:
            return swaps[node]
        if isinstance(node, ast.Constant):
            return node.value
        if isinstance(node, ast.Name):
            value = self.held(node)
            if value is _MISSING:
                raise _Unread
            return value
        if isinstance(node, ast.Attribute):
            return getattr(of(node.value), node.attr)
        if isinstance(node, ast.Subscript) and not isinstance(node.slice, (ast.Slice, ast.Tuple)):
            return of(node.value)[of(node.slice)]
        if isinstance(node, (ast.List, ast.Tuple, ast.Set)) and not any(isinstance(each, ast.Starred) for each in node.elts):
            kind = {ast.List: list, ast.Tuple: tuple, ast.Set: set}[type(node)]
            return kind(of(each) for each in node.elts)
        if isinstance(node, ast.BinOp) and type(node.op) in _JOINS:
            return _JOINS[type(node.op)](of(node.left), of(node.right))
        if isinstance(node, ast.UnaryOp) and type(node.op) in _SIGNS:
            return _SIGNS[type(node.op)](of(node.operand))
        if isinstance(node, ast.Compare) and len(node.ops) == 1 and type(node.ops[0]) in _COMPARES:
            return _COMPARES[type(node.ops[0])](of(node.left), of(node.comparators[0]))
        if isinstance(node, ast.Call) and not any(isinstance(each, ast.Starred) for each in node.args) \
                and all(word.arg for word in node.keywords):
            function = of(node.func)
            if not _asks_again(function):
                raise _Unread
            return function(*map(of, node.args), **{word.arg: of(word.value) for word in node.keywords})
        raise _Unread

    def columns_now(self, swaps: dict) -> list[str]:
        """The columns the table has where the verb stands."""
        table = self.head()
        try:
            before = self.worked_out(self.pipe.left, swaps) if self.pipe is not None else table
            return _names_of(before)
        except (_Unread, GodError):
            return _names_of(table) if table is not None else []


def _asks_again(function) -> bool:
    """Whether a function may be called again for a message: god's that write a sentence, a method of
    a column, and the ones that make a date or a number of what they are handed."""
    if _of_god(function):
        return getattr(function, "__name__", "") != "collect" and \
            (getattr(function, "__module__", "") or "").startswith(("god.verbs", "god.columns"))
    module = (getattr(function, "__module__", None) or type(function).__module__ or "").partition(".")[0]
    if module in ("datetime", "numpy", "math"):
        return True
    held = getattr(function, "__self__", None)
    if held is not None and _of_host(held) and _column_of_data(held):
        return True
    return module == "pandas" and getattr(function, "__name__", "") in ("Timestamp", "to_datetime", "Timedelta")


def _names_of(table) -> list[str]:
    """The columns of a table, or of the table a pipeline makes, asked of the engine."""
    from .run import _call, _columns_args, _names
    from .verbs import Pipeline

    if not isinstance(table, Pipeline):
        return _names(table)
    said = _call(_columns_args(table.tables, table.source) + ["--names", "--language", "python"], table.written())
    return [name.replace("%0D", "\r").replace("%0A", "\n").replace("%25", "%") for name in said.splitlines()]


def _read() -> Line | None:
    """The line the reader's program is at, or None where it cannot be read."""
    here = os.path.dirname(__file__)
    frame = sys._getframe(1)
    while frame is not None and (os.path.dirname(frame.f_code.co_filename) == here or not _readers_own(frame)):
        frame = frame.f_back
    if frame is None:
        return None
    try:
        place = next(itertools.islice(frame.f_code.co_positions(), frame.f_lasti // 2, None), None)
        if place is None or None in place:
            return None
        source = "".join(linecache.getlines(frame.f_code.co_filename, frame.f_globals))
        tree = ast.parse(source)
    except (SyntaxError, ValueError):
        return None
    above = {below: node for node in ast.walk(tree) for below in ast.iter_child_nodes(node)}
    at = next((node for node in above if isinstance(node, (ast.Call, ast.Compare, ast.BinOp, ast.UnaryOp))
               and (node.lineno, node.end_lineno, node.col_offset, node.end_col_offset) == place), None)
    if at is None:
        return None
    line = Line(frame, source, at, at, None)
    node, verb = at, None
    while isinstance(node, (ast.expr, ast.keyword)):
        if isinstance(node, ast.Call) and _of_god(line.held(node.func)):
            verb = node
        elif verb is None and isinstance(node, ast.expr):
            line.whole = node
        up = above.get(node)
        if isinstance(up, ast.BinOp) and isinstance(up.op, ast.RShift) and up.right is node:
            line.pipe = up
            break
        node = up
    line.whole = verb or line.whole
    return line


# **One line is asked about at a time.** Working it out again reaches the same refusals, and each of
# those says its own words without reading a line.
_asking = False


def _asked(line: Line, swaps: dict) -> None:
    """The line with god's columns in it, given to the engine. What the engine says of it is the
    refusal the reader is shown, since it can be of more than the name."""
    from .verbs import Pipeline

    global _asking
    _asking = True
    try:
        made = line.worked_out(line.pipe or line.whole, swaps)
        if isinstance(made, Pipeline):
            _names_of(made)
    except GodError:
        raise
    except Exception:  # noqa: BLE001 - the line is only an example, and stays as the reader wrote it
        pass
    finally:
        _asking = False


def _spelled(line: Line, name: str) -> str:
    """The column as god writes it, `god.col.price` in a program that writes `god.keep`."""
    function = line.whole.func if isinstance(line.whole, ast.Call) else None
    of = f"{line.text(function.value)}." if isinstance(function, ast.Attribute) and _of_god(line.held(function)) else ""
    return of + _spelled_name(name)


def said_of_column(value, seat: str | None = None) -> str | None:
    """What is said of a whole column of values where a sentence names the column, or None where the
    line does not say which column it is.

    The engine is asked about the line first, with each column named: `keep(orders.price >
    orders.price.mean())` is told the average and where it goes, and not that a name is missing."""
    line = None if _asking else _read()
    if line is None:
        return None
    head = line.head()
    named = line.named(line.whole)
    own = [each for each in named if head is None or each.table is head]
    others = [each for each in line.named(line.here) if each not in own]
    written = {each.node: _spelled(line, each.name) for each in own}
    columns = {each.node: col[each.name] for each in own}
    if others:
        return _of_another(line, others[0], written, columns)
    if not own:
        return None
    first = own[0]
    shown = line.text(first.node)
    itself = _against_itself(line, written, own)
    if itself is not None:
        return itself
    if len(own) == len(named):
        _asked(line, columns)
    if seat is not None:
        return f"`{seat}` names a column, and `{shown}` is a whole column of values. Name the column alone: `{written[first.node]}`"
    mended = line.text(line.whole, written) or written[first.node]
    return f"`{shown}` is a whole column of values. A sentence names the column instead: `{mended}`"


def _against_itself(line: Line, written: dict, own: list) -> str | None:
    """`keep(col.price > orders.price)`, which holds each value against itself."""
    for node in ast.walk(line.whole):
        if isinstance(node, ast.Compare) and len(node.ops) == 1:
            sides = node.left, node.comparators[0]
        elif isinstance(node, ast.BinOp):
            sides = node.left, node.right
        else:
            continue
        if line.text(sides[0], written) != line.text(sides[1], written) or not (named := [n for n in own if n.node in sides]):
            continue
        name = named[0].name
        kind = str(getattr(named[0].table[name], "dtype", "")).lower()
        word = "average" if kind.startswith(("int", "uint", "float", "double", "decimal")) else \
            "largest" if kind.startswith(("date", "timestamp")) else None
        first = f" An answer about all of them, such as the {word}, is a column first: " \
                f"add({word}_{name} = {word}({written[named[0].node]}))" if word and name.isidentifier() else ""
        return f"`{line.text(named[0].node)}` is the column `{name}` itself, so this holds each value against itself.{first}"
    return None


def _of_another(line: Line, other: _Named, written: dict, columns: dict) -> str:
    """A column of another table, which a condition asks through `matching` and a value reads through `join`."""
    table = line.text(other.table_node) or "other"
    lead = f"`{line.text(other.node)}` is a whole column of another table, and this place takes one value"
    theirs = _spelled(line, other.name)
    here = line.here
    if isinstance(here, ast.Compare) and len(here.ops) == 1 and isinstance(here.ops[0], (ast.Eq, ast.NotEq)):
        beside = here.comparators[0] if here.left is other.node else here.left
        ours = line.text(beside, written)
        by = ours if ours == theirs else f"{ours} == {theirs}"
        no, invert = ("no", "~") if isinstance(here.ops[0], ast.NotEq) else ("a", "")
        return f"{lead}. To keep the rows that have {no} partner in another table, write keep({invert}matching({table}, by = {by}))"
    now = line.columns_now(columns)
    both = [_spelled(line, name) for name in now if name in _names_of(other.table) and name != other.name]
    by = "..." if not both else both[0] if len(both) == 1 else "[" + ", ".join(both) + "]"
    join = f"join({table}, by = {by})"
    after = ""
    if both and other.name not in now:
        step = line.whole
        # `add(level = vip.level)` is done by the `join` alone.
        alone = isinstance(step, ast.Call) and not step.args and len(step.keywords) == 1 and \
            step.keywords[0].value is other.node and step.keywords[0].arg == other.name
        mended = None if alone else line.text(step, {**written, other.node: theirs})
        after = f" >> {mended}" if mended else ""
    where = "" if both else ", by the column that both have"
    return f"{lead}. To read it beside each row, join that table first{where}: `>> {join}{after}`"


def said_of_several(value) -> str | None:
    """What is said of several values where a sentence takes one, `keep(col.customer == wanted)`."""
    line = None if _asking else _read()
    if line is None or not isinstance(line.here, (ast.Compare, ast.BinOp, ast.Call)):
        return None
    here = line.here
    if isinstance(here, ast.Compare):
        sides = [here.left, *here.comparators]
    elif isinstance(here, ast.BinOp):
        sides = [here.left, here.right]
    else:
        sides = [*here.args, *(word.value for word in here.keywords)]
    given = next((node for node in sides if line.held(node) is value), None)
    listed = next((node for node in sides if isinstance(node, (ast.List, ast.Tuple, ast.Set))), None)
    node = given or listed
    shown = None if node is None else line.text(node)
    if shown is None:
        return None
    lead = f"`{shown}` {'holds' if given is not None else 'is'} {len(value)} values, and this place takes one. "
    if isinstance(here, ast.Compare) and len(here.ops) == 1 and isinstance(here.ops[0], (ast.Eq, ast.NotEq)):
        beside = line.text(here.comparators[0] if here.left is node else here.left)
        invert = "~" if isinstance(here.ops[0], ast.NotEq) else ""
        asks = f"{invert}is_in({beside}, {shown[1:-1] if given is None else shown})"
        return f"{lead}Whether a value is one of them is `is_in`: `{line.text(line.whole, {here: asks}) or asks}`"
    called = here.func if isinstance(here, ast.Call) and here is line.whole else None
    if getattr(called, "id", getattr(called, "attr", None)) in ("add", "fill_missing"):
        return f"{lead}To add a column of them, put it on the table in Python before the pipeline"
    if given is None:
        return f"{lead}Write one of them"
    return f"{lead}Take one of them, as `{shown}[0]` does" if isinstance(value, (list, tuple)) else None


def said_of_groups(by: str) -> str | None:
    """The reader's own step with the groups of `orders.groupby("customer")` in it, as `by`. None where
    the line cannot be read, or its step takes no groups."""
    line = None if _asking else _read()
    here = None if line is None else line.here
    if not isinstance(here, ast.BinOp) or not isinstance(here.op, ast.RShift) or not isinstance(here.right, ast.Call):
        return None
    step, table = here.right, here.left
    called = getattr(step.func, "id", getattr(step.func, "attr", None))
    if called not in ("add", "summarize", "take", "take_last") or not (step.args or step.keywords) \
            or any(word.arg == "by" for word in step.keywords):
        return None
    while isinstance(table, (ast.Call, ast.Attribute)):
        table = table.func if isinstance(table, ast.Call) else table.value
    started, said = line.text(table), line.text(step)
    if started is None or said is None or not said.endswith(")"):
        return None
    return f"{started} >> {said[:-1].rstrip().removesuffix(',')}, by = {by})"


def handed_as(value, any_piece: bool = False) -> str | None:
    """The reader's own words for the first thing a function was handed, `wanted` in `.isin(wanted)`:
    a name, or whatever they wrote there where `any_piece` says so."""
    line = None if _asking else _read()
    if line is not None and isinstance(line.here, ast.Call) and line.here.args and \
            (any_piece or isinstance(line.here.args[0], (ast.Name, ast.Attribute, ast.Subscript))):
        return line.text(line.here.args[0])
    from .verbs import _name_in_caller

    return _name_in_caller(value, None)


def ask_again() -> None:
    """The line of a `summarize` that was handed a number, given to the engine with each column named.

    `summarize(m=orders.price.mean(), by=col.customer)` hands over the average of the whole table,
    which would be every group's answer, and the engine's word for the group's own is `average`."""
    line = None if _asking else _read()
    if line is None:
        return
    head = line.head()
    named = line.named(line.whole)
    if head is not None and named and all(each.table is head for each in named):
        _asked(line, {each.node: col[each.name] for each in named})
