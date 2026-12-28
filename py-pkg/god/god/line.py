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
import datetime
import functools
import itertools
import linecache
import operator
import os
import re
import sys
import warnings
from typing import NamedTuple

from .columns import Expr, GodError, _MISSING, _column_of_data, _host_column, _in_python, _of_god, _of_host, _python_written, _readers_own
from .columns import _all_ours, _Behind, _in_our_words, _PandasMethod, _spelled_name, col, is_frame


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
            return _part_of(of(node.value), node.attr)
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


def _part_of(value, name: str):
    """What stands behind a dot. pandas' `.str` and `.dt` of a column wait for the word behind them, as in the reader's own line."""
    try:
        return getattr(value, name)
    except _PandasMethod as alone:
        return _Behind(value, name, alone)


def _asks_again(function) -> bool:
    """Whether a function may be called again for a message: god's that write a sentence, a method of
    a column, and the ones that make a date or a number of what they are handed."""
    if _of_god(function):
        return getattr(function, "__name__", "") != "collect" and \
            (getattr(function, "__module__", "") or "").startswith(("god.verbs", "god.columns", "god.theirs", "god.line"))
    module = (getattr(function, "__module__", None) or type(function).__module__ or "").partition(".")[0]
    if module in ("datetime", "numpy", "math"):
        return True
    held = getattr(function, "__self__", None)
    # `pd.Timestamp("2026-12-01").date()`. `pd.Timestamp.now` is asked of the class, and a line with today's day in it is wrong tomorrow.
    if isinstance(held, datetime.date):
        return True
    if held is not None and _of_host(held) and _column_of_data(held):
        return True
    return module == "pandas" and getattr(function, "__name__", "") in ("Timestamp", "to_datetime", "Timedelta")


def _names_of(table) -> list[str]:
    """The columns of a table, or of the table a pipeline makes, asked of the engine."""
    from .connection import _There
    from .run import _call, _columns_args, _is_spark, _names
    from .verbs import Pipeline

    if not isinstance(table, Pipeline):
        return _names(table)
    # A table held here can be given a number for each row before the pipeline, and a refusal about the order says so.
    here = [] if any(isinstance(each, _There) or _is_spark(each) for each in table.tables.values()) else ["--places"]
    said = _call(_columns_args(table.tables, table.source, asked=table.written()) + ["--names", *here, "--language", "python"], table.written())
    return [name.replace("%0D", "\r").replace("%0A", "\n").replace("%25", "%") for name in said.splitlines()]


def readers_frame():
    """Where the reader's program is, or None where it is not in Python code of theirs."""
    here = os.path.dirname(__file__)
    frame = sys._getframe(1)
    while frame is not None and (os.path.dirname(frame.f_code.co_filename) == here or not _readers_own(frame)):
        frame = frame.f_back
    return frame


def _holds(source: str, code) -> bool:
    """Whether this text, compiled, has the code that runs."""
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            rest = [compile(source, code.co_filename, "exec", dont_inherit=True)]
    except (SyntaxError, ValueError):
        return False
    for each in rest:
        if each == code:
            return True
        rest.extend(part for part in each.co_consts if isinstance(part, type(code)))
    return False


def _text_of(frame) -> str:
    """The text that the frame's code was made from.

    **A script is edited and run again in the same session** (2026-12-28), with IPython's `%run`, `importlib.reload` or an editor's own button. Python
    keeps the first text of a file, so `obs[obs.rain > 2]` was still told where the 2 had become a 4. A module that was edited and not run again has
    it the other way round. Where the text on the disk is another one, the text whose code this is counts, and the new one where that cannot be told."""
    name = frame.f_code.co_filename
    kept, held = "".join(linecache.getlines(name, frame.f_globals)), linecache.cache.get(name)
    linecache.checkcache(name)
    now = "".join(linecache.getlines(name, frame.f_globals))
    if now == kept or (now and (_holds(now, frame.f_code) or not _holds(kept, frame.f_code))):
        return now
    # The next refusal of the same code asks for the same text.
    if held is not None:
        linecache.cache[name] = held
    return kept


def _read() -> Line | None:
    """The line the reader's program is at, or None where it cannot be read."""
    frame = readers_frame()
    if frame is None:
        return None
    try:
        place = next(itertools.islice(frame.f_code.co_positions(), frame.f_lasti // 2, None), None)
        if place is None or None in place:
            return None
        source = _text_of(frame)
        tree = ast.parse(source)
    except (SyntaxError, ValueError):
        return None
    above = {below: node for node in ast.walk(tree) for below in ast.iter_child_nodes(node)}
    kinds = ast.Call, ast.Compare, ast.BinOp, ast.UnaryOp, ast.BoolOp, ast.Attribute, ast.Subscript, ast.Name, ast.Set, ast.Dict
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
    # `not col.price.isna()` put right as `~col.price.isna()` was refused in its turn (2026-12-27).
    try:
        made = line.worked_out(ast.parse(text, mode="eval").body, {})
        text = made is not None and isinstance(made, Expr) and not _all_ours(made._text) and _in_our_words(made) or text
    except (_Unread, GodError, SyntaxError, TypeError, AttributeError):
        pass
    return f"{lead}: `{text}`" if len(text) <= 240 and text != line.text(whole) else None


# -- polars' own columns, and what is asked of a pipeline as of a table -------------


class Named:
    """polars' `(pl.col("price") * 2).alias("double")`: a new column, with its name in front."""

    __slots__ = ("name", "value")

    def __init__(self, name: str, value):
        self.name, self.value = name, value


class Several:
    """polars' `pl.all()`, `pl.col("price", "id") * 2` or `cs.numeric().mean()` (2026-12-27): the columns that are chosen, and what is made
    of each, which is `value` where nothing is made. `names` are the columns where they are told by name and nothing else is asked."""

    def __init__(self, asked: Expr, names: tuple = (), made: Expr | None = None, but: tuple = ()):
        self._asked, self._names, self._made, self._but = asked, names, made, but

    def _alone(self) -> list:
        """What `pick` is given for them."""
        from . import verbs

        if self._made is not None:
            raise _Unread
        return [col[each] for each in self._names] or [verbs.all_but(*(col[each] for each in self._but)) if self._but else verbs.where(self._asked)]

    def _each(self):
        """What `add` and `summarize` are given for them."""
        from . import verbs

        if self._made is None:
            raise _Unread
        return verbs.where(self._asked, self._made)

    def exclude(self, *names):
        from . import verbs

        names = [one for each in names for one in (each if isinstance(each, (list, tuple)) else [each])]
        if self._made is not None or not all(isinstance(each, str) for each in names):
            raise _Unread
        if self._names:
            return _by_name(*(each for each in self._names if each not in names))
        every = self._asked._text == _of_all()._text
        out = ~verbs.is_in(verbs.name, *names)
        return Several(out if every else self._asked & out, but=tuple(names) if every else ())

    def __invert__(self):
        return Several(~self._asked) if self._made is None else Several(self._asked, made=~self._made)

    def __getattr__(self, name):
        from . import verbs

        from .habits import _aggregate_of

        if name.startswith("_"):
            raise AttributeError(name)
        value = verbs.value if self._made is None else self._made
        if name == "fill_null":
            return self._filled
        gap = verbs.is_missing(value)
        if name in ("is_null", "is_not_null", "null_count"):
            return lambda: Several(self._asked, made=gap if name == "is_null" else ~gap if name == "is_not_null" else verbs.total(verbs.to_number(gap)))
        if name == "sum" and value._text.endswith((" is missing)", " is not missing)")):
            return lambda: Several(self._asked, made=verbs.total(verbs.to_number(value)))
        ours = _aggregate_of({"n_unique": "nunique"}.get(name, name), value._text)
        if ours is not None and ours != "row_count()":
            return lambda: Several(self._asked, made=Expr(ours))
        if name in ("str", "dt"):
            # polars' `cs.string().str.to_uppercase()`, whose word stands behind another.
            return _WordsOfSeveral(self._asked, _part_of(value, name))
        held = getattr(value, name)
        return (lambda *args, **more: Several(self._asked, made=held(*args, **more))) if callable(held) else held

    def _filled(self, value):
        """polars fills the columns that hold what the value is, and leaves the others as they are."""
        from . import verbs

        what = "text" if isinstance(value, str) else "number" if isinstance(value, (int, float)) and not isinstance(value, bool) else None
        if what is None or self._made is not None:
            raise _Unread
        of_it = verbs.kind == what
        every = self._asked._text == _of_all()._text
        return Several(of_it if every else self._asked if self._names or self._asked._text == of_it._text else self._asked & of_it,
                       made=verbs.first_present(verbs.value, value))


class _WordsOfSeveral:
    """`cs.string().str`, waiting for the word behind it."""

    def __init__(self, asked: Expr, held):
        self._asked, self._held = asked, held

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        word = getattr(self._held, name)
        return lambda *args, **more: Several(self._asked, made=word(*args, **more))


def _signs_of_several() -> None:
    def sign(name):
        def asked(self, other):
            if isinstance(other, Several):
                # `cs.numeric() - cs.by_name("id")`, two choices in one.
                if self._made is not None or other._made is not None or name not in ("__and__", "__or__", "__sub__"):
                    raise _Unread
                if name == "__sub__" and other._names:
                    return self.exclude(*other._names)
                return Several(self._asked & ~other._asked if name == "__sub__" else getattr(self._asked, name)(other._asked))
            from . import verbs

            return Several(self._asked, made=getattr(verbs.value if self._made is None else self._made, name)(other))

        asked.__name__ = name
        return asked

    for name in ("add", "sub", "mul", "truediv", "floordiv", "mod", "pow", "and", "or"):
        for one in (f"__{name}__", f"__r{name}__"):
            setattr(Several, one, sign(one))
    for name in ("__eq__", "__ne__", "__lt__", "__le__", "__gt__", "__ge__"):
        setattr(Several, name, sign(name))


_signs_of_several()


def _of_all() -> Expr:
    from . import verbs

    return verbs.name != ""


def _by_name(*names) -> Several:
    from . import verbs

    if not names or not all(isinstance(each, str) for each in names):
        raise _Unread
    return Several(verbs.is_in(verbs.name, *names), names)


def _by_a_pattern(pattern: str) -> Several:
    """`pl.col("^price.*$")`: the columns by the start, the end or a part of their names."""
    from . import verbs

    found = re.fullmatch(r"\^(\.\*)?([\w ]+)(\.\*)?\$", pattern)
    if found is None:
        raise _Unread
    before, words, after = found.groups()
    if not before and not after:
        return _by_name(words)
    return Several((verbs.contains if before and after else verbs.ends_with if before else verbs.starts_with)(verbs.name, words))


def _by_a_selector(word: str, given: list) -> Several:
    """`cs.numeric()` and the others of polars' selectors that ask about a column's name, or about what it holds."""
    from . import verbs

    kinds = {"numeric": "number", "string": "text", "boolean": "true_false", "date": "date", "datetime": "datetime"}
    if word in kinds and not given:
        return Several(verbs.kind == kinds[word])
    if word == "temporal" and not given:
        return Several(verbs.is_in(verbs.kind, "date", "datetime"))
    if word == "all" and not given:
        return Several(_of_all())
    given = [one for each in given for one in (each if isinstance(each, (list, tuple)) else [each])]
    if word == "by_name":
        return _by_name(*given)
    if word not in ("starts_with", "ends_with", "contains") or not given or not all(isinstance(each, str) for each in given):
        raise _Unread
    return Several(functools.reduce(operator.or_, (getattr(verbs, word)(verbs.name, each) for each in given)))


def _of_polars(value) -> bool:
    """Whether it is an expression of polars', or a list with one in it."""
    if isinstance(value, (list, tuple)):
        return any(map(_of_polars, value))
    return type(value).__module__.partition(".")[0] == "polars" and type(value).__name__ in ("Expr", "Then", "ChainedThen", "Selector")


def _for_polars(line: Line, within) -> dict:
    """What stands here for each of polars' words in a piece of the line: `col.price` for `pl.col("price")`, and the text alone for
    `pl.lit("big")`."""
    from . import verbs

    polars, swaps = sys.modules["polars"], {}

    across = {"sum_horizontal": verbs.total, "mean_horizontal": verbs.average, "max_horizontal": verbs.largest, "min_horizontal": verbs.smallest}
    several = {"coalesce": verbs.first_present, **across,
               "concat_str": lambda *pieces: verbs.join_text(*(verbs.to_text(each) if no_text(each) else each for each in pieces))}

    def no_text(piece) -> bool:
        """Whether it is a column of the table in front that holds something other than text."""
        from .run import _kinds, _names

        table = line.head()
        if table is None or not isinstance(piece, Expr) or piece._column is None:
            return False
        return dict(zip(_names(table), _kinds(table))).get(piece._column, "text") != "text"

    def whose(function) -> str:
        return next((word for word in ("col", "lit", "len", "count", "when", "sum", "mean", "median", "min", "max", "n_unique", "first", "last", *several)
                     if getattr(polars, word, None) is function), "")

    def columns_of(nodes) -> list:
        """What `pl.coalesce("price", pl.lit(0))` is given, in a list or not: a text alone is a column, and in `pl.lit` it is the text."""
        found = []
        for each in nodes:
            if isinstance(each, (ast.List, ast.Tuple)):
                found += columns_of(each.elts)
                continue
            value = line.worked_out(each, swaps)
            held = value if isinstance(value, (list, tuple)) else [value]
            found += [col[one] if isinstance(one, str) and each not in swaps else one for one in held]
        return found

    # The ones inside come first, and the ones around them read what stands for those.
    for node in reversed(list(ast.walk(within))):
        if isinstance(node, ast.Attribute) and line.held(node.value) is polars.col:
            swaps[node] = col[node.attr]
        if not isinstance(node, ast.Call):
            continue
        function = line.held(node.func)
        word, method = whose(function), _word_of(node)
        if getattr(function, "__module__", None) == "polars.selectors":
            swaps[node] = _by_a_selector(function.__name__, [line.worked_out(each, swaps) for each in node.args])
            continue
        if function in (polars.any_horizontal, polars.all_horizontal) and node.args and not node.keywords:
            # A question about several columns of a row, or several questions about the row.
            asked, every = [line.worked_out(each, swaps) for each in node.args], function is polars.all_horizontal
            if len(asked) == 1 and isinstance(asked[0], Several) and asked[0]._made is not None:
                swaps[node] = (verbs.where_every if every else verbs.where_any)(asked[0]._asked, asked[0]._made)
            elif all(isinstance(each, Expr) and each._column is None for each in asked):
                swaps[node] = functools.reduce(operator.and_ if every else operator.or_, asked)
            else:
                raise _Unread
            continue
        if function in (polars.date, polars.datetime):
            # `pl.date(2026, 12, 1)` is a day, as `datetime.date(2026, 12, 1)` is.
            given = [line.worked_out(each, swaps) for each in node.args]
            if node.keywords or not all(isinstance(each, int) for each in given):
                raise _Unread
            swaps[node] = (datetime.date if function is polars.date else datetime.datetime)(*given)
            continue
        if function is polars.all and not node.args:
            swaps[node] = Several(_of_all())
            continue
        if function is polars.exclude:
            swaps[node] = Several(_of_all()).exclude(*(line.worked_out(each, swaps) for each in node.args))
            continue
        if not word and method not in ("alias", "then", "otherwise"):
            continue
        if word in several:
            given, named = columns_of(node.args), {each.arg: line.worked_out(each.value, swaps) for each in node.keywords}
            if word == "concat_str" and (between := named.pop("separator", "")):
                given = [piece for each in given for piece in (between, each)][1:]
            if named or not given or word in across and not all(isinstance(each, Expr) and each._column is not None for each in given):
                raise _Unread
            swaps[node] = several[word](verbs.where(verbs.is_in(verbs.name, *(each._column for each in given)))) if word in across else several[word](*given)
            continue
        given = [line.worked_out(each, swaps) for each in node.args]
        if word == "col" and (len(given) > 1 or given and isinstance(given[0], (list, tuple))):
            swaps[node] = _by_name(*(one for each in given for one in (each if isinstance(each, (list, tuple)) else [each])))
            continue
        if word == "col" and len(given) == 1 and isinstance(given[0], str) and re.fullmatch(r"\^.*\$", given[0]):
            swaps[node] = _by_a_pattern(given[0])
            continue
        if word in ("len", "count") and not given:
            swaps[node] = verbs.row_count()
        elif word and word != "when" and len(given) == 1 and not node.keywords and (word == "lit" or isinstance(given[0], str)):
            swaps[node] = given[0] if word == "lit" else col[given[0]] if word == "col" else getattr(col[given[0]], word)()
        elif method == "alias" and len(given) == 1:
            swaps[node] = Named(given[0], line.worked_out(node.func.value, swaps))
        elif method in ("then", "otherwise"):
            # `pl.when(asked).then(value).otherwise(the rest)`, from its end to its first word.
            asked, rest, call = [], {"otherwise": None}, node
            while isinstance(call, ast.Call):
                if len(call.args) != 1 or call.keywords:
                    raise _Unread
                value = line.worked_out(call.args[0], swaps)
                if _word_of(call) == "otherwise":
                    rest = {"otherwise": value}
                else:
                    asked.insert(0, value)
                call = None if whose(line.held(call.func)) == "when" else getattr(call.func, "value", None)
            swaps[node] = verbs.when(*asked, **rest)
    return swaps


def _word_of(call) -> str:
    """`then` in `pl.when(...).then(...)`."""
    return getattr(call.func, "attr", "")


def in_gods_columns(args: tuple, kwargs: dict) -> tuple[tuple, dict]:
    """What a step of polars' was given, with god's columns where the reader's line has polars'. Anything else as it is."""
    if not _of_polars([*args, *kwargs.values()]):
        return args, kwargs
    line = None if _asking else _read()
    if line is None or not isinstance(line.here, ast.Call) or not all(word.arg for word in line.here.keywords):
        raise _Unread
    swaps = _for_polars(line, line.here)
    return (tuple(line.worked_out(each, swaps) for each in line.here.args),
            {word.arg: line.worked_out(word.value, swaps) for word in line.here.keywords})


def in_gods_words() -> tuple | None:
    """The reader's own step with god's columns in place of polars', `keep(col.price > 5)`, and the pipeline that it ends. None where
    the line does not show it."""
    global _asking
    line = None if _asking else _read()
    if line is None or not isinstance(line.whole, ast.Call):
        return None
    _asking = True
    try:
        swaps = _for_polars(line, line.whole)
        # `cs.numeric() * 2` is one `where` with what is made in it, so it is written as a whole.
        whole_ones = {each: value for each in (line.here.args if isinstance(line.here, ast.Call) else ())
                      if any(isinstance(swaps.get(node), Several) for node in ast.walk(each)) and isinstance(value := line.worked_out(each, swaps), Several)}
        swaps.update(whole_ones)
        put = {node: _written(value) for node, value in swaps.items() if not any(up in swaps for up in _around(line, node))}
        step = line.text(line.whole, put)
        whole = step if line.pipe is None else line.text(line.pipe, put)
        if not put or step is None or whole is None:
            return None
        made = ast.parse(whole, mode="eval").body
        # Something of polars' that has no words here, `pl.struct("id")`. The table may be polars' own.
        if any(isinstance(node, ast.Name) and _is_polars(held := line.held(node)) and not is_frame(held) for node in ast.walk(made)):
            return None
        return step, line.worked_out(made, {})
    except (_Unread, SyntaxError, TypeError):
        return None
    finally:
        _asking = False


def _is_polars(held) -> bool:
    return str(getattr(held, "__name__", None) or type(held).__module__).partition(".")[0] == "polars" or \
        str(getattr(held, "__module__", None)).partition(".")[0] == "polars"


def _around(line: Line, node):
    while (node := line.above.get(node)) is not None:
        yield node


def _written(value) -> str:
    from .verbs import _AllBut, _Where

    if isinstance(value, Several):
        return ", ".join(repr(each) if isinstance(each, _Where) else _written(each) for each in value._alone()) if value._made is None else repr(value._each())
    if isinstance(value, Named):
        return f"{value.name} = {_written(value.value)}" if value.name.isidentifier() else f"**{{{value.name!r}: {_written(value.value)}}}"
    text = _in_python(value._text) if isinstance(value, Expr) else repr(value) if isinstance(value, _AllBut) else _python_written(value)
    if not text or isinstance(value, _AllBut) and not value.names:
        raise _Unread
    return text


def name_it_gets() -> str | None:
    """`avg` in `west["avg"] = west.groupby("shop")["price"].transform("mean")`, where the call is the whole of what is assigned, and in
    `west.assign(avg = ...)`."""
    line = None if _asking else _read()
    up = None if line is None else line.above.get(line.here)
    if isinstance(up, ast.keyword):
        call = line.above.get(up)
        return up.arg if isinstance(call, ast.Call) and _word_of(call) in ("assign", "with_columns") and len(call.keywords) == 1 and not call.args else None
    target = up.targets[0] if isinstance(up, ast.Assign) else None
    held = target.slice if isinstance(target, ast.Subscript) else None
    name = getattr(target, "attr", getattr(target, "id", None)) if held is None else getattr(held, "value", None)
    return name if isinstance(name, str) else None


class _Questioned(NamedTuple):
    """`obs.sky.isin(kinds.sky)` in god's words, the column it is asked of, and whether a `~` stands in front of it."""

    text: str
    column: str
    turned: bool


class _RowOfEach(NamedTuple):
    """`west.groupby("shop").price.idxmax()`, where the row with the largest price of each shop is."""

    by: list
    column: str
    largest: bool


def asked_of_the_plan(plan, columns: list, whole) -> tuple | None:
    """What `west[west.price > 5]` and `west["double"] = west.price * 2` ask of a pipeline: the words that change it, the column that
    they make, the question and the value. None where the line shows neither. `whole` stands for the pipeline where all its columns are
    asked at once, `west[west.isna().any(axis=1)]`.

    `west.assign(total = west.price * west.id)` is the word and what was given to it, as a list and a dictionary (2026-12-27), or None in
    place of both where they cannot be read."""
    global _asking
    line = None if _asking else _read()
    if line is None:
        return None
    # **`west.isna()` asked the pipeline again for what this is about**, and so did every answer, until Python stopped it (2026-12-27).
    _asking = True
    try:
        return _asked_of_it(line, plan, columns, whole)
    finally:
        _asking = False


def _asked_of_it(line: Line, plan, columns: list, whole) -> tuple | None:
    def named(node) -> str | None:
        """The column in `west.price` and `west["price"]`."""
        if isinstance(node, (ast.Attribute, ast.Subscript)) and line.held(node.value) is plan:
            name = node.attr if isinstance(node, ast.Attribute) else node.slice.value if isinstance(node.slice, ast.Constant) else None
            return name if isinstance(name, str) else None
        return None

    def of(piece):
        swaps = {node: col[name] for node in ast.walk(piece) if (name := named(node)) in columns}
        swaps |= {node: whole for node in ast.walk(piece) if isinstance(node, (ast.Name, ast.Attribute)) and line.held(node) is plan}
        return line.worked_out(piece, swaps)

    def rows(inside):
        """The question that keeps rows. The values of another table are named in it and not written out, `is_in(col.sky, kinds.sky)`."""
        try:
            return of(inside)
        except GodError as refusal:
            turned = isinstance(inside, ast.UnaryOp) and isinstance(inside.op, ast.Invert)
            call = inside.operand if turned else inside
            if not str(refusal).strip().startswith("this question about a set of values") or not isinstance(call, ast.Call) or _word_of(call) != "isin" \
                    or (name := named(call.func.value)) is None or len(call.args) != 1 or (held := line.text(call.args[0])) is None:
                raise
            return _Questioned(f"is_in({_spelled_name(name)}, {held})", name, turned)

    for up in (line.here, *_around(line, line.here)):
        if isinstance(up, ast.Call) and isinstance(up.func, ast.Attribute) and up.func is not line.here and line.held(up.func.value) is plan:
            try:
                return up.func.attr, [of(each) for each in up.args], {word.arg: of(word.value) for word in up.keywords}
            except (_Unread, GodError, TypeError, AttributeError):
                return up.func.attr, None, None
        inside = up.slice if isinstance(up, ast.Subscript) else None
        if isinstance(up, (ast.Assign, ast.AugAssign)):
            target = up.targets[0] if isinstance(up, ast.Assign) else up.target
            asked, name = None, named(target)
            if isinstance(target, ast.Subscript) and isinstance(target.slice, ast.Tuple) and len(target.slice.elts) == 2 \
                    and named(target.value) == "loc" and isinstance(target.slice.elts[1], ast.Constant):
                # `west.loc[west.price > 5, "size"] = "big"` gives some of the rows a value, and `west.loc[:, "size"] = "big"` all of them.
                rows = target.slice.elts[0]
                every = isinstance(rows, ast.Slice) and rows.lower is rows.upper is rows.step is None
                asked, name = None if every else of(rows), target.slice.elts[1].value
            if not isinstance(name, str):
                return None
            value = of(up.value)
            if isinstance(up, ast.AugAssign):
                value = _JOINS[type(up.op)](col[name], value)
            sign = line.source[line.place(target)[1]:line.place(up.value)[0]].decode().split("=")[0].strip()
            return f"{line.text(target)} {sign}=", name, asked, value
        if isinstance(inside, ast.Tuple) and len(inside.elts) == 2 and named(up.value) == "loc" and isinstance(up.ctx, ast.Load):
            # `west.loc[west.price > 5, ["shop", "price"]]` keeps some of the rows and some of the columns.
            keeps, picks = inside.elts
            every = isinstance(keeps, ast.Slice) and keeps.lower is keeps.upper is keeps.step is None
            chosen = [each.value if isinstance(each, ast.Constant) else None for each in (picks.elts if isinstance(picks, (ast.List, ast.Tuple)) else [picks])]
            asked = None if every else rows(keeps)
            if not chosen or not all(each in columns for each in chosen) or not (every or isinstance(asked, (_Questioned, _RowOfEach)) or _asks_for_rows(plan, asked)):
                return None
            return None, tuple(chosen), asked, None
        if inside is not None and (line.held(up.value) is plan or named(up.value) == "loc") and not isinstance(inside, (ast.Constant, ast.Slice, ast.Tuple)):
            asked = rows(inside)
            if isinstance(asked, (_Questioned, _RowOfEach)):
                return None, None, asked, None
            if up is line.here and not isinstance(asked, Expr):
                # `west[["shop", "price"]]` stands in a question of its own, `west[west[["shop", "price"]].isna().any(axis=1)]`.
                continue
            return (None, None, asked, None) if _asks_for_rows(plan, asked) else None
    return None


def _asks_for_rows(plan, asked) -> bool:
    """Whether it is a question: `west.price > 5`, or a column of yes and no by itself, `west[west.member]` (2026-12-28)."""
    from .theirs import may_be_a_question

    return isinstance(asked, Expr) and (asked._column is None or may_be_a_question(plan, asked._column))


def asked_behind() -> str | None:
    """The method that the reader asks of what `col[...]` answers: `sum` in `col[["jan", "feb"]].sum(axis=1)`. `a sign` where it
    stands beside one, `col[["jan", "feb"]] * 2`."""
    line = None if _asking else _read()
    if line is None or not isinstance(line.here, ast.Subscript):
        return None
    up = line.above.get(line.here)
    if isinstance(up, ast.BinOp) and not isinstance(up.op, (ast.RShift, ast.LShift)) or isinstance(up, ast.Compare):
        return "a sign"
    return up.attr if isinstance(up, ast.Attribute) else None


def chosen_as_polars() -> str | None:
    """The reader's own `pl.when(...).then(...).otherwise(...)` as god's `when` (2026-12-27). None where the line does not show it."""
    line = None if _asking else _read()
    if line is None or not isinstance(line.here, ast.Call):
        return None
    # The chain grows outwards from the call that Python had reached.
    calls = [line.here]
    while isinstance(line.above.get(calls[-1]), ast.Attribute) and isinstance(line.above.get(line.above[calls[-1]]), ast.Call):
        calls.append(line.above[line.above[calls[-1]]])
    said = []
    for call in calls:
        name = getattr(call.func, "attr", getattr(call.func, "id", ""))
        if name not in ("when", "then", "otherwise") or len(call.args) != 1 or call.keywords:
            return None
        given = call.args[0]
        # `pl.lit("big")` is the value, and `pl.col("price")` the column.
        whose = getattr(given.func, "attr", "") if isinstance(given, ast.Call) and len(given.args) == 1 else ""
        if whose in ("lit", "col") and isinstance(given.args[0], ast.Constant):
            held = given.args[0].value
            text = _spelled_name(held) if whose == "col" and isinstance(held, str) else line.text(given.args[0])
        else:
            text = line.text(given)
        if text is None:
            return None
        said.append(f"otherwise = {text}" if name == "otherwise" else text)
    # polars leaves the rows that no question picked missing, where the reader wrote no `.otherwise(...)`.
    if len(said) > 1 and len(said) % 2 == 0 and not said[-1].startswith("otherwise = "):
        said.append("otherwise = None")
    return f"when({', '.join(said)})" if len(said) > 1 else None


def with_the_table_in_front(steps) -> str | None:
    """The reader's own `take(keep(orders, col.price > 5), 3)` as `orders >> keep(col.price > 5) >> take(3)`. None where the line does not
    show it. `steps` are the names of the verbs."""
    line = None if _asking else _read()
    call = None if line is None else line.here
    if not isinstance(call, ast.Call) or not call.args:
        return None
    said = [line.text(call.args[0])]
    while True:
        parts = [line.text(call.func), *map(line.text, (*call.args[1:], *call.keywords))]
        said.append(None if None in parts else f"{parts[0]}({', '.join(parts[1:])})")
        around = line.above.get(call)
        if not isinstance(around, ast.Call) or not around.args or around.args[0] is not call or not _of_god(function := line.held(around.func)) \
                or getattr(function, "__name__", "") not in steps:
            break
        call = around
    return None if None in said else " >> ".join(said)


def table_in_front() -> str | None:
    """The name of the table that the reader's pipeline starts from, `sales` in `sales >> add(...)`. None where the line does not show one."""
    line = None if _asking else _read()
    node = None if line is None else line.pipe
    while isinstance(node, ast.BinOp) and isinstance(node.op, ast.RShift):
        node = node.left
    return node.id if isinstance(node, ast.Name) and is_frame(line.held(node)) else None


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


def _in_a_step(line: Line):
    """The verb's call around the place in the line, and the name of that verb. None where the place is in no step of god's."""
    step = line.whole
    verb = getattr(line.held(step.func), "__name__", "") if isinstance(step, ast.Call) and _of_god(line.held(step.func)) else None
    return (step, verb) if verb else None


# What makes one answer of many rows, in god's words and in the other libraries'.
_ONE_ANSWER = frozenset({
    "total", "average", "median", "percentile", "smallest", "largest", "standard_deviation", "first", "last", "unique_count", "row_count",
    "join_rows", "mean", "sum", "min", "max", "std", "var", "count", "nunique", "quantile",
})


def _god_first(line: Line, step, verb: str, part, library: str) -> str | None:
    """`np.exp(average(log(col.price)))`, where one of god's words stands inside a function of another library's: god makes what is inside,
    and the library the rest, `made = collect(sales >> summarize(g = average(log(col.price))))` and then `made["g"] = np.exp(made["g"])`.
    None where the step has no such column by itself."""
    keyword, head = line.above.get(part), line.head()
    if verb not in ("add", "summarize") or line.pipe is None or not isinstance(keyword, ast.keyword) or line.above.get(keyword) is not step \
            or library == "polars" or head is not None and type(head).__module__.partition(".")[0] != "pandas":
        return None
    asked = line.here if isinstance(line.here, ast.Call) else line.above.get(line.here)
    if not isinstance(asked, ast.Call):
        return None

    def reads(node, but=None) -> bool:
        if node is but:
            return False
        if isinstance(node, (ast.Attribute, ast.Subscript)) and line.held(node.value) is col or isinstance(node, ast.Call) and _of_god(line.held(node.func)):
            return True
        return any(reads(each, but) for each in ast.iter_child_nodes(node))

    given = [asked.func.value] if isinstance(asked.func, ast.Attribute) else []
    inner = [each for each in [*given, *asked.args, *(word.value for word in asked.keywords)] if reads(each)]
    if len(inner) != 1 or reads(part, inner[0]):
        return None
    calls = [each for each in ast.walk(inner[0]) if isinstance(each, ast.Call)]
    one = any(getattr(each.func, "id", getattr(each.func, "attr", None)) in _ONE_ANSWER for each in calls)
    if not one and (verb == "summarize" or not any(_of_god(line.held(each.func)) for each in calls)):
        return None
    made, inside = f'made["{keyword.arg}"]', line.text(inner[0])
    try:
        # `np.log(col.price).mean()` is `average(log(col.price))` here.
        found = line.worked_out(inner[0], {})
        inside = isinstance(found, Expr) and not _all_ours(found._text) and _in_our_words(found) or inside
    except (_Unread, GodError, TypeError, AttributeError):
        pass
    table, rest = line.text(line.pipe, {part: inside or ""}), line.text(part, {inner[0]: made})
    if table is None or rest is None or inside is None:
        return None
    return f". Let god make what stands inside it, and {library} the rest: `made = collect({table})`, then `{made} = {rest}`"


def on_the_table(library: str, does: str, name: str = "") -> str | None:
    """What another library does on the table before the pipeline, where the grammar has no word for it, in the reader's own line:
    `, so let pandas make the column on the table first: `loans["x"] = loans["pages"].interpolate()``. None where the line does not show it."""
    line = None if _asking else _read()
    around = None if line is None else _in_a_step(line)
    if around is None:
        return None
    step, verb = around
    later = f". `collect` makes the table, and {library}'{'' if library.endswith('s') else 's'} own functions take it from there"
    grouped = any(word.arg == "by" for word in step.keywords)
    if verb not in ("add", "keep", "summarize") or grouped and verb == "keep":
        return later
    # The reader's own piece of the line, up to the function of god's around it.
    part, reach = line.here, (ast.Attribute, ast.Call, ast.Subscript) if verb == "keep" else (ast.Attribute, ast.Call, ast.Subscript, ast.BinOp, ast.UnaryOp, ast.keyword)
    while (up := line.above.get(part)) is not None and up is not step and isinstance(up, reach):
        if isinstance(up, ast.keyword) and line.above.get(up) is step or isinstance(up, ast.Call) and _of_god(line.held(up.func)):
            break
        part = up
    # A word of god's works on no column of the table itself, so it cannot stand in a line for the table.
    ours = any(isinstance(each, ast.Call) and _of_god(line.held(each.func)) for each in ast.walk(part))
    if ours or grouped or verb == "summarize":
        told = _god_first(line, step, verb, part, library) if name != "explode" else None
        if told is not None or ours or grouped:
            return told or later
    whole = line.above.get(part)
    called = whole.arg if isinstance(whole, ast.keyword) and line.above.get(whole) is step and verb != "keep" else None
    before = line.pipe.left if line.pipe is not None else step.args[0] if step.args else None
    if before is None:
        return None
    held = line.held(before)
    here = isinstance(before, ast.Name) and is_frame(held)
    head = held if here else line.head()
    if head is None or type(head).__module__.partition(".")[0] != "pandas" and here:
        return None
    table = before.id if here else "made"
    columns = {}
    for node in ast.walk(part):
        named = node.attr if isinstance(node, ast.Attribute) else node.slice.value if isinstance(node, ast.Subscript) and isinstance(node.slice, ast.Constant) else None
        if isinstance(named, str) and line.held(node.value) is col:
            columns[node] = f'{table}["{named}"]'
    text = line.text(part, columns)
    if not columns or text is None or '"' in "".join(columns.values()).replace(f'{table}["', "").replace('"]', ""):
        return None
    if verb == "summarize":
        if called is None:
            return later
        return f", so let {library} work it out on the table: `{text}`" if here else \
            f". Let `collect` make the table of the steps before this one, `made`, and {library} the answer: `{text}`"
    if name == "explode":
        # Its rows are more than the table's, so no column of the table can hold them.
        inner = part
        while isinstance(inner, (ast.Call, ast.Subscript)) or isinstance(inner, ast.Attribute) and inner.attr != "explode":
            inner = inner.func if isinstance(inner, ast.Call) else inner.value
        pieces = line.text(inner.value, columns) if isinstance(inner, ast.Attribute) else None
        if pieces is None:
            return None
        new = called or "piece"
        does, made = "make the rows", f'{table} = {table}.assign({new}={pieces}).explode("{new}")'
    else:
        made = f'{table}["{called or "answer"}"] = {text}'
    then = "" if called else line.text(step, {part: "col.answer"})
    after = f", then `{then}`" if then else ""
    if here:
        return f", so let {library} {does} on the table first: `{made}`{after}"
    return f". Let `collect` make the table of the steps before this one, `made`, and {library} the {'rows' if name == 'explode' else 'column'}: `{made}`{after}"


def asked_of_values(value) -> str | None:
    """What is said of `{"day": 0.3, "night": 0.2}[col.tariff]` and of `col.tariff in {"day", "night"}`: values that a dictionary or a set
    holds, asked by a column. None where the line does not show them."""
    line = None if _asking else _read()
    here = None if line is None else line.here
    if isinstance(here, ast.Set):
        columns = [line.text(each) for each in here.elts]
        return None if None in columns else ("Python's braces make a set, which holds single values, and a column has one on every row. "
                                             f"Several columns go in square brackets: `[{', '.join(columns)}]`")
    if isinstance(here, ast.Dict):
        return f"a dictionary's keys are single values, and a column has one on every row. The column's name can be a key: `{{{value._column!r}: ...}}`" \
            .replace("'", '"') if value._column else None
    if isinstance(here, ast.Subscript) or isinstance(here, ast.Call) and getattr(here.func, "attr", "") == "get" and here.args:
        of, key = (here.value, here.slice) if isinstance(here, ast.Subscript) else (here.func.value, here.args[0])
        asked = line.text(key)
        try:
            pairs = line.worked_out(of, {}) if not isinstance(of, ast.Dict) else dict(zip(map(ast.literal_eval, of.keys), map(ast.literal_eval, of.values)))
        except (_Unread, GodError, ValueError):
            return None
        if asked is None or not isinstance(pairs, dict) or not 0 < len(pairs) <= 20:
            return None
        written = [_python_written(each) for pair in pairs.items() for each in pair]
        if "..." in written:
            return None
        rest = "None" if isinstance(here, ast.Subscript) or len(here.args) < 2 else line.text(here.args[1])
        return ("a dictionary is asked by one value, and a column has one on every row. The grammar's word is `look_up`: "
                f"`look_up({asked}, {', '.join(written)}, otherwise = {rest})`")
    if isinstance(here, ast.Compare) and len(here.ops) == 1 and isinstance(here.ops[0], (ast.In, ast.NotIn)):
        asked, among = line.text(here.left), here.comparators[0]
        listed = line.text(among)
        if asked is None or listed is None:
            return None
        inside = listed[1:-1].strip() if isinstance(among, ast.Set) else listed
        invert = "~" if isinstance(here.ops[0], ast.NotIn) else ""
        return ("a set is asked for one value, and a column has one on every row. The grammar's word is `is_in`: "
                f"`{invert}is_in({asked}, {inside})`")
    return None


def joined_by_python() -> str | None:
    """The text between the pieces in `", ".join(col.note)`. None where the line does not show it."""
    line = None if _asking else _read()
    call = None if line is None else line.here
    called = call.func if isinstance(call, ast.Call) else None
    between = called.value if isinstance(called, ast.Attribute) and called.attr == "join" and len(call.args) == 1 else None
    return between.value if isinstance(between, ast.Constant) and isinstance(between.value, str) else None


def handed_table() -> str | None:
    """The table whose column a method was handed, `members` in `.map(members.set_index("member")["kind"])`. None where the line does not show it."""
    line = None if _asking else _read()
    node = line.here.args[0] if line is not None and isinstance(line.here, ast.Call) and line.here.args else None
    while isinstance(node, (ast.Attribute, ast.Subscript, ast.Call)):
        node = node.func if isinstance(node, ast.Call) else node.value
    return node.id if isinstance(node, ast.Name) and is_frame(line.held(node)) else None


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
