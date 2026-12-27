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

    __slots__ = ("frame", "source", "starts", "here", "whole", "pipe", "above")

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
    kinds = ast.Call, ast.Compare, ast.BinOp, ast.UnaryOp, ast.BoolOp, ast.Attribute, ast.Subscript, ast.Name
    at = next((node for node in above if isinstance(node, kinds)
               and (node.lineno, node.end_lineno, node.col_offset, node.end_col_offset) == place), None)
    if at is None:
        return None
    line = Line(frame, source, at, at, None)
    line.above = above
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


# How tightly Python holds what an operator joins, so that a piece of a line has parentheses where it needs them.
_ANY_LOOSER, _COMPARED, _EITHER, _BOTH, _SUM, _PRODUCT, _SIGN, _WHOLE = range(8)
_SIGNED = {
    ast.Eq: "==", ast.NotEq: "!=", ast.Lt: "<", ast.LtE: "<=", ast.Gt: ">", ast.GtE: ">=", ast.And: "&", ast.Or: "|",
    ast.BitAnd: "&", ast.BitOr: "|",
}


class _EveryRow:
    """The reader's line with each thing that Python asks of one value put in the words that ask it of every row.

    `keep(col.price > 100 and col.shop in shops)` is `(col.price > 100) & is_in(col.shop, shops)`. Only what
    reads a column is changed: `limit or 10` is the reader's own, and stays."""

    def __init__(self, line: Line):
        self.line = line
        named = next((node for node in ast.walk(line.whole) if isinstance(node, ast.Attribute) and line.held(node) is col), None)
        # `god.col.price` in a program that writes `god.keep`.
        self.of = "" if named is None else f"{line.text(named.value)}."

    def reads(self, node) -> bool:
        """Whether a piece of the line reads a column of the pipeline."""
        return any(isinstance(node, (ast.Name, ast.Attribute)) and (self.line.held(node) is col or isinstance(self.line.held(node), Expr))
                   for node in ast.walk(node))

    def text(self, node) -> tuple[str, int]:
        """A piece of the line, put right, with how tightly it holds together."""
        put = self.put(node)
        if put is not None:
            return put
        swaps = {}

        def gather(above):
            for each in ast.iter_child_nodes(above):
                inner = self.put(each) if isinstance(each, ast.expr) else None
                if inner is None:
                    gather(each)
                else:
                    swaps[each] = inner[0]

        gather(node)
        text = self.line.text(node, swaps)
        if text is None:
            raise _Unread
        if isinstance(node, ast.BinOp):
            holds = {ast.BitAnd: _BOTH, ast.BitOr: _EITHER, ast.Add: _SUM, ast.Sub: _SUM}.get(type(node.op), _PRODUCT)
        else:
            holds = {ast.Compare: _COMPARED, ast.UnaryOp: _SIGN, ast.IfExp: _ANY_LOOSER, ast.Lambda: _ANY_LOOSER}.get(type(node), _WHOLE)
        return text, holds

    def held(self, node, tight: int = _SIGN) -> str:
        text, holds = self.text(node)
        return text if holds >= tight else f"({text})"

    def joined(self, sign: str, parts) -> tuple[str, int]:
        holds, told = _BOTH if sign == "&" else _EITHER, []
        for text, inner in map(self.text, parts):
            told.append(text if inner >= _SIGN or inner == holds else f"({text})")
        return f" {sign} ".join(told), holds

    def put(self, node) -> tuple[str, int] | None:
        """What stands in the grammar for a piece that asks one value, or None where it stays as it is."""
        if not isinstance(node, (ast.BoolOp, ast.UnaryOp, ast.Compare, ast.IfExp, ast.Call)) or not self.reads(node):
            return None
        if isinstance(node, ast.BoolOp):
            return self.either(node) or self.joined(_SIGNED[type(node.op)], node.values)
        if isinstance(node, ast.UnaryOp):
            return (f"~{self.held(node.operand)}", _SIGN) if isinstance(node.op, ast.Not) else None
        if isinstance(node, ast.IfExp):
            return self.chosen(node) if self.reads(node.test) else None
        if isinstance(node, ast.Call):
            return self.asked_of_one(node)
        return self.compared(node)

    def asked_of_one(self, node) -> tuple[str, int] | None:
        """`any([...])`, `all([...])`, `bool(...)` and `operator.not_(...)`, each of which asks for one yes or no."""
        asks = self.line.held(node.func)
        if not any(asks is each for each in (any, all, bool, operator.truth, operator.not_)):
            return None
        given = node.args[0] if len(node.args) == 1 else None
        if asks is bool or asks is operator.truth:
            return None if given is None else self.text(given)
        if asks is operator.not_:
            return None if given is None else (f"~{self.held(given)}", _SIGN)
        listed = given.elts if isinstance(given, (ast.List, ast.Tuple)) else []
        if not listed:
            # `any(c > 1 for c in ...)` has no words of its own here, and asked again it is refused again.
            raise _Unread
        return self.joined("|" if asks is any else "&", listed) if len(listed) > 1 else self.text(listed[0])

    def plain(self, node) -> bool:
        """Whether a piece of the line is a text or a number, written out or held by a name of the reader's."""
        value = node.value if isinstance(node, ast.Constant) else self.line.held(node)
        return isinstance(value, (str, int, float)) and not isinstance(value, bool)

    def either(self, node) -> tuple[str, int] | None:
        """`col.shop == "Ulm" or "Bonn"`, a question about a set of values, and `col.price or 0`, the first value there is."""
        first, *rest = node.values
        if not isinstance(node.op, ast.Or) or not all(map(self.plain, rest)):
            return None
        values = ", ".join(self.text(each)[0] for each in rest)
        if isinstance(first, ast.Compare) and len(first.ops) == 1 and isinstance(first.ops[0], (ast.Eq, ast.NotEq)) and self.plain(first.comparators[0]):
            asks = f"{self.of}is_in({self.text(first.left)[0]}, {self.text(first.comparators[0])[0]}, {values})"
            return (asks, _WHOLE) if isinstance(first.ops[0], ast.Eq) else (f"~{asks}", _SIGN)
        if isinstance(first, (ast.Compare, ast.BoolOp, ast.UnaryOp)):
            return None
        return f"{self.of}first_present({self.text(first)[0]}, {values})", _WHOLE

    def stated(self, node) -> str:
        """An `if` statement as the choice it makes: each branch gives one name its value, or returns it, or the
        values stand as dots."""
        def value(block):
            step = block[0] if len(block) == 1 else None
            if isinstance(step, ast.Assign) and len(step.targets) == 1:
                return ast.dump(step.targets[0]), step.value
            return ("return", step.value) if isinstance(step, ast.Return) and step.value is not None else None

        pairs, given, left = [], [], node
        while True:
            pairs.append(left.test)
            given.append(value(left.body))
            if len(left.orelse) != 1 or not isinstance(left.orelse[0], ast.If):
                break
            left = left.orelse[0]
        given.append(value(left.orelse))
        if None in given or len({where for where, _ in given}) != 1:
            return f'{self.of}when({self.text(node.test)[0]}, "...", otherwise="...")`, with the value for yes and the value for no where the dots are'
        values = [self.text(each)[0] for _, each in given]
        asked = [f"{self.text(test)[0]}, {put}" for test, put in zip(pairs, values)]
        return f"{self.of}when({', '.join(asked)}, otherwise={values[-1]})`"

    def chosen(self, node) -> tuple[str, int]:
        pairs, left = [], node
        while isinstance(left, ast.IfExp) and self.reads(left.test):
            pairs += [self.text(left.test)[0], self.text(left.body)[0]]
            left = left.orelse
        return f"{self.of}when({', '.join(pairs)}, otherwise={self.text(left)[0]})", _WHOLE

    def compared(self, node) -> tuple[str, int] | None:
        left, asked, right = node.left, node.ops[0], node.comparators[0]
        if len(node.ops) == 1:
            none = isinstance(right, ast.Constant) and right.value is None
            if isinstance(asked, (ast.Is, ast.IsNot)) and none:
                asks = f"{self.of}is_missing({self.text(left)[0]})"
            elif isinstance(asked, (ast.In, ast.NotIn)):
                asks = self.one_of(left, right)
            else:
                return self.pieces(node) if self.unheld(left) or self.unheld(right) else None
            return (f"~{asks}", _SIGN) if isinstance(asked, (ast.IsNot, ast.NotIn)) else (asks, _WHOLE)
        ends = [type(op) for op in node.ops]
        # `col.price > 100 == True`: the answer of the question alone.
        last = node.comparators[-1]
        if len(ends) == 2 and ends[1] in (ast.Eq, ast.Is, ast.NotEq, ast.IsNot) and isinstance(last, ast.Constant) and isinstance(last.value, bool) \
                and ends[0] in _SIGNED and not self.unheld(left) and not self.unheld(right):
            asks = f"{self.held(left, _EITHER)} {_SIGNED[ends[0]]} {self.held(right, _EITHER)}"
            return (asks, _COMPARED) if last.value == (ends[1] in (ast.Eq, ast.Is)) else (f"~({asks})", _SIGN)
        if len(ends) == 2 and self.reads(right) and ends[0] is ends[1] and ends[0] in (ast.LtE, ast.GtE) and not self.unheld(right):
            low, high = (left, node.comparators[1]) if ends[0] is ast.LtE else (node.comparators[1], left)
            return f"{self.of}between({self.text(right)[0]}, {self.text(low)[0]}, {self.text(high)[0]})", _WHOLE
        return self.pieces(node)

    def one_of(self, asked, among) -> str:
        """`col.shop in ["Ulm", "Hof"]`, `col.shop in shops`, and `"Ulm" in col.shop`, which looks for a piece of text."""
        if self.reads(among):
            return f"{self.of}contains({self.text(among)[0]}, {self.text(asked)[0]})"
        if isinstance(among, (ast.List, ast.Tuple, ast.Set)):
            values = ", ".join(self.text(each)[0] for each in among.elts)
        else:
            values = self.text(among)[0]
        return f"{self.of}is_in({self.text(asked)[0]}, {values})"

    def unheld(self, node) -> bool:
        """Whether `100 & col.cost` stands between two comparisons with no parentheses of its own, where Python reads it first."""
        if not isinstance(node, ast.BinOp) or not isinstance(node.op, (ast.BitAnd, ast.BitOr)):
            return False
        start, end = self.line.place(node)
        return not (self.line.source[:start].rstrip().endswith(b"(") and self.line.source[end:].lstrip().startswith(b")"))

    def pieces(self, node) -> tuple[str, int]:
        """`col.price > 100 & col.cost < 200` and `5 < col.price < 200` as the questions that each is, joined."""
        def apart(side):
            if not self.unheld(side):
                return [side], []
            pieces, signs = apart(side.left)
            return [*pieces, side.right], [*signs, _SIGNED[type(side.op)]]

        asks, signs, last = [], [], len(node.ops)
        for place, operand in enumerate([node.left, *node.comparators]):
            pieces, between = apart(operand)
            if place:
                if type(node.ops[place - 1]) not in _SIGNED:
                    raise _Unread
                asks.append(f"({self.held(start, _EITHER)} {_SIGNED[type(node.ops[place - 1])]} {self.held(pieces[0], _EITHER)})")
            rest = pieces[1:] if place else pieces
            if place < last:
                start = rest[-1] if rest else pieces[0]
                rest = rest[:-1]
            asks += [self.held(each) for each in rest]
            # The one in the middle of `5 < col.price < 200` ends a question and starts the next.
            signs += between or (["&"] if 0 < place < last else [])
        out = asks[0] + "".join(f" {sign} {ask}" for sign, ask in zip(signs, asks[1:]))
        return out, _EITHER if "|" in signs else _BOTH


_CHOICE = "this is a column expression, and Python asked it for one yes or no, where a column has a yes or no on every row. " \
          "The grammar's word for a choice on each row is `when`"


def holes_asked() -> str | None:
    """The reader's own condition with `is_missing(col.cost)` where it has `col.cost is None`, which Python answers itself."""
    line = None if _asking else _read()
    if line is None:
        return None
    here = line.here
    inside = [*here.args, *(word.value for word in here.keywords)] if isinstance(here, ast.Call) else [here]
    asks = next((each for each in inside if any(
        isinstance(node, ast.Compare) and isinstance(node.ops[0], (ast.Is, ast.IsNot)) for node in ast.walk(each))), None)
    try:
        text = None if asks is None else _EveryRow(line).text(asks)[0]
    except _Unread:
        return None
    return text if text and "is_missing(" in text and len(text) <= 240 else None


def said_of_every_row() -> str | None:
    """What is said where Python asked a column for one yes or no, with the reader's own line put right, or None where
    the line does not show what asked."""
    line = None if _asking else _read()
    if line is None:
        return None
    here, whole, lead = line.here, line.whole, None
    if isinstance(whole, ast.Call) and _of_god(line.held(whole.func)):
        inside = [*whole.args, *(word.value for word in whole.keywords)]
        whole = next((each for each in inside if here in ast.walk(each)), None)
    up, below = here, None
    while lead is None and isinstance(up, ast.expr):
        if isinstance(up, ast.IfExp) and up.test is below:
            lead = _CHOICE
        elif up is whole:
            break
        up, below = line.above.get(up), up
    if lead is None and isinstance(up, ast.expr):
        up, below = line.above.get(up), up
    if lead is None and isinstance(up, ast.If) and up.test is below:
        try:
            return f"{_CHOICE}: `{_EveryRow(line).stated(up)}"
        except _Unread:
            return None
    if lead is None and isinstance(here, ast.BoolOp):
        word, sign = ("and", "&") if isinstance(here.op, ast.And) else ("or", "|")
        lead = f"Python's `{word}` asks for one yes or no, and a column has one on every row. `{sign}` asks each row, with each question in parentheses"
        put = _EveryRow(line).either(here)
        if put is not None:
            lead = "Python's `or` asks for one yes or no, and a column has one on every row. " + \
                   ("The grammar's word for the first value that is there is `first_present`" if "first_present(" in put[0] else
                    "Whether a value is one of several is asked with `is_in`")
    elif lead is None and isinstance(here, ast.UnaryOp) and isinstance(here.op, ast.Not):
        lead = "Python's `not` asks for one yes or no, and a column has one on every row. `~` asks each row"
    elif lead is None and isinstance(here, ast.Compare) and isinstance(here.ops[0], (ast.In, ast.NotIn)):
        word = "in" if isinstance(here.ops[0], ast.In) else "not in"
        lead = f"Python's `{word}` asks for one yes or no, and a column has one on every row. The grammar's word asks each row"
    elif lead is None and isinstance(here, ast.Compare) and len(here.ops) > 1:
        row = _EveryRow(line)
        sign = next((_SIGNED[type(each.op)] for each in [here.left, *here.comparators] if row.unheld(each)), None)
        lead = f"Python reads `{sign}` before `{_SIGNED.get(type(here.ops[0]), '==')}`, so each question needs parentheses of its own" if sign else \
               "Python joins two comparisons with `and`, which asks for one yes or no, and a column has one on every row. To ask each row"
    elif lead is None and isinstance(here, ast.Call) and isinstance(here.func, ast.Name) and line.held(here.func) in (any, all):
        sign = "|" if line.held(here.func) is any else "&"
        lead = f"Python's `{here.func.id}` asks for one yes or no, and a column has one on every row. `{sign}` asks each row"
    elif lead is None and isinstance(here, ast.Call) and line.held(here.func) is bool:
        lead = "Python's `bool` asks for one yes or no, and a column has one on every row. A question about each row stands by itself"
    if lead is None or whole is None:
        return None
    try:
        text = _EveryRow(line).text(whole)[0]
    except _Unread:
        return None
    return f"{lead}: `{text}`" if len(text) <= 240 and text != line.text(whole) else None


def asked_behind() -> str | None:
    """The method that the reader asks of what `col[...]` answers: `sum` in `col[["jan", "feb"]].sum(axis=1)`."""
    line = None if _asking else _read()
    if line is None or not isinstance(line.here, ast.Subscript):
        return None
    up = line.above.get(line.here)
    return up.attr if isinstance(up, ast.Attribute) else None


def called_by_python() -> tuple[str, list] | None:
    """The function of Python's own that a column was handed to, and what it was handed: `max` in `max(col.price, 10)`
    and `sqrt` in `math.sqrt(col.price)`. None where the line does not show it."""
    line = None if _asking else _read()
    if line is None or not isinstance(line.here, ast.Call) or line.here.keywords:
        return None
    function = line.held(line.here.func)
    if getattr(function, "__module__", None) not in ("builtins", "math") or not isinstance(getattr(function, "__name__", None), str):
        return None
    try:
        return function.__name__, [line.worked_out(each, {}) for each in line.here.args]
    except (_Unread, GodError):
        return None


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
