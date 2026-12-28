"""How Python names a column, and what you can say about one.

**This is the Python half of the one piece of real logic that lives in a host.**
Its opposite number is the R translator, and the two exist to do the same job by
different means: turn what someone wrote in their own language into the grammar's
own text.

The means differ because the languages do. R captures an expression without
evaluating it and reads its syntax tree, so `total` and `rank` there are
names in a tree and no function called `total` exists. Python evaluates as it
goes, so the same words have to be real objects that build a sentence as they are
called. **Same decisions, different mechanism**, and that difference is exactly
why the parity harness compares the two: a translator can only drift from its
twin, never from itself.

The one rule that shapes everything here: an operator on a column returns a piece
of the grammar's text rather than a value. `col.region == "West"` is not a
comparison, it is the sentence `[region] is "West"` being written down.
"""

from __future__ import annotations

import datetime
import json
import keyword
import numbers
import operator
import re
import sys
from decimal import Decimal

__all__ = ["col", "Expr"]


# Around each column an f-string or a `+` made into text: an invisible
# separator, so the text still reads as written where it is printed.
_MARK = "\u2063"
# Just inside the first mark, where Python was given a format for the column,
# `f"{col.revenue / 3:.2f}"`: another invisible sign, so the refusal knows the
# text it reads is not the expression's own.
_SHAPED = "\u2062"


def _shaped(text: str, spec: str, strict: bool) -> str:
    """A column's text, marked, as Python's format `spec` shapes it.

    **The format is kept on the text that shows** (2026-12-06): `f"{str(col.region):>12}"`
    lost its width, since the mark took the place of the text. Text from
    `str(col.x)` is Python's own text, so a format that text cannot take is
    refused as Python refuses it (`strict`). An expression's text is shown
    whole where its format is one for numbers, as it was, so the refusal
    that follows is god's."""
    if not spec:
        return f"{_MARK}{text}{_MARK}"
    try:
        shown = format(text, spec)
    except (TypeError, ValueError):
        if strict:
            raise
        shown = text
    return f"{_MARK}{_SHAPED}{shown}{_MARK}"


class _Written(str):
    """`str(col.x)`: the expression's text, as it always was, kept apart from
    text a reader wrote, so that handing it to a pipeline is refused."""

    __slots__ = ()

    def __add__(self, other):
        if isinstance(other, str):
            return _marked(self) + _marked(other)
        return NotImplemented

    def __radd__(self, other):
        if isinstance(other, str):
            return _marked(other) + _marked(self)
        return NotImplemented

    # **`str(col.x)` inside an f-string, `.format` or `%` is marked as the
    # column itself is** (2026-12-06). Each of them copies a piece of text
    # into the text it builds, and the copy lost the kind that says a column
    # made it: `f"{str(col.region)}"`, `f"{col.region!s}"`, and the
    # `"Region %s" % (col.region,)` that Python 3.11 and later compile as an
    # f-string, all reached a pipeline as plain text.
    def __format__(self, spec) -> str:
        if _inside_god():
            return format(str.__str__(self), spec)
        return _shaped(str.__str__(self), spec, strict=True)

    def __str__(self) -> str:
        if _python_formatting():
            return _marked(self)
        return str.__str__(self)


def _module_name(frame) -> str:
    """The name of the module a frame's code belongs to, or "" where it has
    none that is text.

    **Asked of every frame god walks past** (2026-12-06): code run with
    `exec` names its own globals, and one whose `__name__` was a number
    stopped a note, a `str(col.x)` and a table's name with Python's
    `AttributeError` about `partition`."""
    name = frame.f_globals.get("__name__", "")
    return name if isinstance(name, str) else ""


def _caller(depth: int):
    """The frame `depth` frames above the function that asks, or None where
    the stack is not that deep.

    **Python can ask for a column's text with none of its own frames above**
    (2026-12-06): `atexit.register(print, str(col.region))` prints it after
    the reader's code has ended, and `sys._getframe(2)` there was Python's
    `ValueError: call stack is not deep enough`."""
    try:
        return sys._getframe(depth + 1)
    except ValueError:
        return None


def _inside_god() -> bool:
    """Whether the code asking for an expression's text is god's own, two
    frames up: the caller of the method that asks."""
    frame = _caller(2)
    return frame is not None and _module_name(frame).partition(".")[0] == "god"


def _python_formatting() -> bool:
    """Whether Python's `%` asked for this text, two frames up: the reader's
    statement is at the step that does `%`.

    **`"Region %s" % col.region` was the text `"Region [region]"`**
    (2026-12-06), handed to a pipeline without a word. `%` runs no Python
    code of its own, so the one sign of it is the step the reader's own line
    is at when it asks for the column's text. Its text is marked then, as an f-string's
    is, for `_refuse_written` to find."""
    frame = _caller(2)
    if frame is None:
        return False
    try:
        if _module_name(frame).partition(".")[0] == "god":
            return False
        steps, place, _ = _instructions(frame.f_code)
        at = frame.f_lasti
        while at > 0 and at not in place:
            at -= 2
        k = place.get(at)
        if k is None:
            return False
        step = steps[k]
        # `%` is its own step on Python 3.10, and one kind of `BINARY_OP` from
        # 3.11: 6 for `%` and 19 for `%=`.
        modulo = step.opname in ("BINARY_MODULO", "INPLACE_MODULO") or (
            step.opname == "BINARY_OP" and step.arg in (6, 19)
        )
        return modulo and _readers_own(frame)
    except Exception:
        return False
    finally:
        del frame


# The folders Python's own library and the packages installed beside it are
# read from, each as written and as the file system resolves it: read once,
# when a `%` first asks.
_LIBRARIES: tuple = ()


def _readers_own(frame) -> bool:
    """Whether a frame's code is the reader's own, rather than Python's
    standard library or a package installed beside it.

    **`logging.info("cond: %s", col.revenue > 100)` wrote invisible marks
    into the log** (2026-12-06). logging does the `%` itself, in its own
    code, and the text it makes goes to a log, never to a pipeline; so does
    `warnings.warn(UserWarning(col.x))`. Only a `%` the reader wrote makes
    text that a pipeline may be handed. The standard library is known by its
    module's name, which Python lists, since a library's files may be
    reached through a link; an installed package by the folder it is in."""
    global _LIBRARIES
    import os

    module = _module_name(frame).partition(".")[0]
    if module in getattr(sys, "stdlib_module_names", ()):
        return False
    filename = frame.f_code.co_filename
    if filename.startswith("<frozen "):
        return False
    if not _LIBRARIES:
        import site
        import sysconfig

        paths = sysconfig.get_paths()
        places = [paths.get(key) for key in ("stdlib", "platstdlib", "purelib", "platlib")]
        try:
            places += site.getsitepackages()
        except Exception:
            pass
        try:
            places.append(site.getusersitepackages())
        except Exception:
            pass
        _LIBRARIES = tuple({
            os.path.join(os.path.normcase(written), "")
            for place in places if place
            for written in (place, os.path.realpath(place))
        })
    for written in (filename, os.path.realpath(filename)):
        if os.path.normcase(written).startswith(_LIBRARIES):
            return False
    return True


def _marked(text: str) -> str:
    """Text with each column in it marked: `str(col.x)` marked whole."""
    plain = str.__str__(text)
    return f"{_MARK}{plain}{_MARK}" if isinstance(text, _Written) else plain


def _refuse_written(value: str) -> None:
    """Text Python made of a column is refused, with the word that makes text
    of each row's value: `to_text` for one column, `join_text` for more."""
    if not isinstance(value, _Written) and _MARK not in value:
        return
    parts = _marked(value).split(_MARK)
    pieces, numbers_at, unread, shaped, quoted = [], [], 0, 0, 0
    for k, part in enumerate(parts):
        if k % 2:
            # **Each piece is spelled as the reader writes it in Python**
            # (2026-12-06). A computed one stood in the grammar's own words,
            # `join_text("Total: ", ([revenue] * 2))`, which Python cannot
            # read. One it cannot spell stands as dots, as a condition the
            # `if` message cannot spell does.
            #
            # **One Python was given a format for stands as dots**
            # (2026-12-06): `f"{col.revenue / 3:.2f}"` was shown
            # `to_text(col.revenue / 3)`, which drops the `.2f` without a
            # word. And a number is handed to `join_text` through `to_text`,
            # where its own operator says it is one: `join_text("Total: ",
            # col.revenue * 2)` was an example the grammar refuses, since
            # `join_text` joins text.
            if part.startswith(_SHAPED):
                read = None
                shaped += 1
            else:
                read = _in_python_read(part)
            spelled = None if read is None else read[0]
            if read is not None and _a_number(*read):
                numbers_at.append(len(pieces))
            unread += spelled is None
            pieces.append(spelled or "...")
        elif part:
            # **A double quote cannot be written in a text value**, so a piece
            # holding one is never offered in an example (2026-12-06): pasted,
            # it was refused again.
            if '"' in part:
                quoted += 1
                pieces.append("...")
            else:
                pieces.append(json.dumps(part, ensure_ascii=False))
    columns = len(parts) // 2
    if len(pieces) == 1:
        word, example = "to_text", f"to_text({pieces[0]})"
    else:
        for k in numbers_at:
            pieces[k] = f"to_text({pieces[k]})"
        word, example = "join_text", f"join_text({', '.join(pieces)})"
    held = (
        "a column in it is only its name in brackets, not its values"
        if columns == 1
        else "the columns in it are only their names in brackets, not their values"
    )
    what = []
    if unread:
        what.append("the expression you put in the text" if unread == 1 else "the expressions you put in the text")
    if quoted:
        what.append("your own text")
    where = ""
    if what:
        where = f", with {' and '.join(what)} where the dots are"
        if unread + quoted > 1:
            where += ", in their order"
    if shaped:
        where += (
            ". The format Python was given for it is not kept, since the grammar writes each value its own way"
            if shaped == 1
            else ". The formats Python was given for them are not kept, since the grammar writes each value its own way"
        )
    if quoted:
        where += ". A text value cannot hold a double quote, because the grammar ends one at the first and has no escape"
    raise GodError(
        f"Python made this text itself, once, before the pipeline ran, so {held}. "
        f"The grammar's word for text made from each row is `{word}`: `{example}`{where}"
    )


class Expr:
    """A piece of a sentence, in the grammar's words.

    Operators build bigger pieces rather than computing anything. Nothing here
    knows what is in the table, and nothing here checks: whether `[revenue]`
    exists and whether `total` may appear where it was written are the grammar's
    questions, answered once, in one place, for both languages.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> col.revenue > 110
    god expression: ([revenue] > 110)
    >>> sales = pd.DataFrame({"region": ["West", "East"], "revenue": [100, 120]})
    >>> collect(sales >> keep(col.revenue > 110))
      region  revenue
    0   East      120
    """

    __slots__ = ("_text", "_negation", "_column", "_brings", "_pair", "_subject")

    def __init__(
        self,
        text: str,
        negation: str | None = None,
        column: str | None = None,
        brings=None,
        pair=None,
        subject=None,
    ):
        self._text = text
        # The table this expression reads, when it reads one. `matching` is the
        # only expression that names a table, and `keep` has to hand that table
        # over with the pipeline; nothing else in a sentence reaches outside the
        # one table at its head.
        self._brings = brings
        # Two forms have a better spelling for their own negation than wrapping
        # them in `not` would give, and reaching it matters because it is what a
        # person would have written by hand.
        self._negation = negation
        # The bare name, when this expression is nothing but a column. `pick`,
        # `by` and `sort` take names rather than values, and this is how they
        # tell the difference without parsing the text back.
        self._column = column
        # The two column names, when this expression is one column `is`
        # another. A join key names both sides and needs them apart; the same
        # reason `_column` exists, one level up.
        self._pair = pair
        # The column a comparison `is` asks about, so Python's `in`, which
        # asks each value `==` the column, is told the reader's own column.
        self._subject = subject

    def __str__(self) -> str:
        # **Python's `str(col.x)` and an f-string with a column in it** were
        # the text `"[x]"`, handed to a pipeline as a value without a word
        # (2026-12-05). Python makes that text itself, once, before anything
        # runs, so it holds the column's name and none of its values. It is
        # still the expression's text, so it prints and compares as before,
        # and `_value` refuses it with `to_text` or `join_text`. god's own
        # code writes its sentences this way, and gets the plain text.
        # Python's `%` copies the text into its own, so there it is marked
        # (`_python_formatting`).
        if _inside_god():
            return self._text
        if _python_formatting():
            return f"{_MARK}{self._text}{_MARK}"
        return _Written(self._text)

    def __format__(self, spec) -> str:
        # An f-string joins its pieces into plain text, so each column in it
        # is marked, invisibly, for `_value` to find and name.
        if _inside_god():
            return format(self._text, spec)
        return _shaped(self._text, spec, strict=False)

    def __repr__(self) -> str:
        return f"god expression: {self._text}"

    def __bool__(self):
        """What Python's `and`, `or`, `not`, `if`, `while`, `assert` and `in`
        are told: a condition is asked of every row, so it has no one yes or
        no here."""
        # A condition is a column expression, not a yes or no, so Python's
        # `and`, `or`, `in` and `if` have nothing true or false to read here.
        # Refusing beats the alternative: an object is truthy by default, so
        # every one of those would quietly answer yes.
        from .run import GodError

        # **`col.region in ["West", "East"]` asks each value `==` the column
        # and then this** (round 20's finding 6), so it was told `&` and `|`,
        # which lead nowhere near the word the reader wanted.
        #
        # **`not in` is told its `~`** (round 21's finding 1): it is the same
        # instruction, and was told the example for `in`, which pasted keeps
        # exactly the rows the reader asked to leave out.
        #
        # **The reader's own line is put right where it can be read** (2026-12-27). `and`, two comparisons with no
        # parentheses, `5 < col.price < 20` and `max(col.price, 10)` were all told one sentence about `&`, `|` and `~`.
        from .line import called_by_python, said_of_every_row

        called = called_by_python()
        if called is not None and called[0] in ("max", "min") and len(called[1]) > 1:
            told = _told_by_the_engine(f"{called[0]}({', '.join(map(_argument, called[1]))})")
            if told is not None:
                raise GodError(f"Python's `{called[0]}` asks which of its values is the {'largest' if called[0] == 'max' else 'smallest'}, "
                               f"and a column has a value on every row. {told}")
        said = said_of_every_row()
        if said is not None:
            raise GodError(said)
        asked = _python_asking_in()
        if asked:
            subject, where = Expr("", column=self._subject)._spelled("the column")
            if self._subject is None:
                subject, where = "...", f", with what `{asked}` asked about where the dots are"
            invert = "~" if asked == "not in" else ""
            raise GodError(
                f"Python's `{asked}` asks each value whether it is the column, and wants one yes or no, "
                f"where a column has one on every row. Ask it of each row: `{invert}is_in({subject}, ...)`{where}"
            )
        # **Python's `if` is told `when`** (2026-12-05), as R's is: `"large"
        # if col.revenue > 150 else "small"` was told only `&`, `|` and `~`,
        # which never reach a choice made on each row. The reader's condition
        # is this expression, spelled back in Python, and the two values are
        # read from the statement where it chose between two written out.
        #
        # **The message names no statement** (2026-12-06). It said "Python's
        # `if`", and `while`, `assert` and an `elif` ask with the same step,
        # so a loop and an assert were told about an `if` they did not write,
        # and an `if` statement whose two values were read was told about
        # `if ... else`. What all of them do is ask for one yes or no.
        asked = _python_choosing()
        if asked is not None:
            chose, whole = asked
            # The condition is this expression only where the choice asked
            # it; where a function in the condition asked, it stands as dots.
            condition = _in_python(self._text) if whole else None
            dots = [] if condition is not None else ["the condition"]
            if chose:
                yes, no = chose
            else:
                yes = no = '"..."'
                dots.append("the value for yes and the value for no")
            example = f"when({condition or '...'}, {yes}, otherwise={no})"
            where = f", with {' and '.join(dots)} where the dots are" if dots else ""
            told = (
                "this is a column expression, and Python asked it for one yes or no, where a column "
                "has a yes or no on every row. The grammar's word for a choice on each row is "
                f"`when`: `{example}`{where}"
            )
            if chose and whole:
                raise GodError(told)
            raise GodError(
                f"{told}. Combine conditions with `&`, `|` and `~`, and hand the whole expression "
                "to a verb"
            )
        # **The parentheses are said, because a missing pair arrives here too**
        # (2026-12-22): Python reads `col.revenue > 100 & col.cost < 50` as
        # `col.revenue > (100 & col.cost) < 50`, and asks this of the first
        # half. The reader had written `&` and was told only to write `&`.
        raise GodError(
            "this is a column expression, not a yes or no. Combine conditions "
            "with `&`, `|` and `~`, each comparison in its own parentheses, as in "
            "`(col.revenue > 100) & (col.cost < 50)`, and hand the whole expression to a verb"
        )

    # -- the words where the hosts disagree ---------------------------------

    def __eq__(self, other):
        return _infix(self, "is", other)

    def __ne__(self, other):
        return _infix(self, "is not", other)

    def __lt__(self, other):
        return _infix(self, "<", other)

    def __le__(self, other):
        return _infix(self, "<=", other)

    def __gt__(self, other):
        return _infix(self, ">", other)

    def __ge__(self, other):
        return _infix(self, ">=", other)

    def __and__(self, other):
        return _infix(self, "and", other)

    def __or__(self, other):
        return _infix(self, "or", other)

    def __rand__(self, other):
        return _infix(other, "and", self)

    def __ror__(self, other):
        return _infix(other, "or", self)

    def __invert__(self):
        """`~`, because Python cannot overload `not`.

        `not` is a keyword whose result Python coerces to a bool, so a class
        cannot see it at all. `~` is the only prefix operator available, which
        makes it the spelling rather than a choice between spellings.
        """
        if self._negation is not None:
            return Expr(self._negation, brings=self._brings)
        # The table travels through the negation, because an anti join reads the
        # other table exactly as much as a semi join does.
        return Expr(f"(not {_grouped(self._text)})", brings=self._brings)

    # -- arithmetic ----------------------------------------------------------

    def __add__(self, other):
        return _infix(self, "+", other)

    def __sub__(self, other):
        return _infix(self, "-", other)

    def __mul__(self, other):
        return _infix(self, "*", other)

    def __truediv__(self, other):
        return _infix(self, "/", other)

    def __radd__(self, other):
        return _infix(other, "+", self)

    def __rsub__(self, other):
        return _infix(other, "-", self)

    def __rmul__(self, other):
        return _infix(other, "*", self)

    def __rtruediv__(self, other):
        return _infix(other, "/", self)

    def __neg__(self):
        return Expr(f"-{self._text}")

    # Python's own spellings of two of the arithmetic shelf's words
    # (2026-11-14), as R's `abs(x)` and `x^2` are read: `abs(col.n)` and
    # `col.n ** 2`. Python's `round` is not one of them: it takes a half to the
    # even neighbour, and `round_to` takes it away from zero. Each has a
    # docstring because `help(Expr)` printed this comment in place of one
    # (round 18).
    def __abs__(self):
        """``abs(col.n)`` is god's ``absolute(col.n)``."""
        return Expr(f"absolute({_bare(self._text)})")

    def __pow__(self, exponent):
        """``col.n ** 2`` is god's ``power(col.n, 2)``."""
        return Expr(f"power({_bare(self._text)}, {_argument(exponent)})")

    def __rpow__(self, base):
        """``2 ** col.n`` is god's ``power(2, col.n)``, which the grammar
        refuses with the words for an exponent: it is written out."""
        return Expr(f"power({_argument(base)}, {_bare(self._text)})")

    # Python's `%` and `//` (2026-12-04), as R's `%%` and `%/%` are read.
    # Python's remainder takes the sign of the divisor and its whole division
    # goes to the whole number below, which is what `remainder` and
    # `round_below` of a division are. Without these, `col.n % 2` was
    # Python's own `TypeError`.
    def __mod__(self, divisor):
        """``col.n % 3`` is god's ``remainder(col.n, 3)``."""
        return Expr(f"remainder({_bare(self._text)}, {_argument(divisor)})")

    def __rmod__(self, number):
        """``10 % col.n`` is god's ``remainder(10, col.n)``."""
        return Expr(f"remainder({_argument(number)}, {_bare(self._text)})")

    def __floordiv__(self, divisor):
        """``col.n // 3`` is god's ``round_below(col.n / 3)``."""
        return Expr(f"round_below({_argument(_infix(self, '/', divisor))})")

    def __rfloordiv__(self, number):
        """``10 // col.n`` is god's ``round_below(10 / col.n)``."""
        return Expr(f"round_below({_argument(_infix(number, '/', self))})")

    def __round__(self, places=None):
        """What Python's `round` is told: god's word is `round_to`, which
        takes a half away from nought, where Python's takes it to the even
        neighbour."""
        # Not taken as `round_to`: Python's `round` takes a half to the even
        # neighbour, so reading it as god's word would answer 3 where the
        # reader's own `round(2.5)` answers 2. The call goes on, and the engine
        # tells the word with all of the reader's own value in it.
        # `round(x)` is to a whole number, so 0.
        return Expr(f"round({_argument(self)}, {_argument(0 if places is None else places)})")

    # `math.floor`, `math.ceil` and `math.trunc` ask a value of its own, and each has a word (2026-12-27).
    def __floor__(self):
        """``math.floor(col.n)`` goes on for the engine to tell ``round_below(col.n)``."""
        return Expr(f"floor({_argument(self)})")

    def __ceil__(self):
        """``math.ceil(col.n)`` goes on for the engine to tell ``round_above(col.n)``."""
        return Expr(f"ceil({_argument(self)})")

    def __trunc__(self):
        """``math.trunc(col.n)`` goes on for the engine to tell its words."""
        return Expr(f"trunc({_argument(self)})")

    # -- numpy's functions, and Python's own, handed a column ----------------
    #
    # **Round 18 found numpy answering for god, wrongly and without a word.**
    # `np.mean(col.revenue)` made a one-element array of the expression and
    # took its mean, `[revenue] / 1`, so an `add` answered each row's own
    # value; `np.sqrt` and `np.log` were numpy's `TypeError`, and `sum`, `len`
    # and `math.sqrt` Python's. Each now does what R does with its own
    # spelling. numpy's `abs`, `sqrt`, `log` and `power` are read as god's
    # words, as R reads `abs()`, `sqrt()`, `log()` and `^`. Every other numpy
    # function is written under its own name for the engine, which tells the
    # grammar's word for it, as R's `mean` and `sum` are told `average` and
    # `total`. Python's own `sum`, `len` and `math` never hand god anything
    # to write, so they are refused here, in god's words, as `round` is.
    #
    # Nothing here imports numpy: numpy calls these only when it is loaded.

    # **pandas asks a column of its own first** (2026-12-27): `(sales.revenue > 100) & (col.region ==
    # "West")` ended in pandas' `TypeError`. An operand that stands above its tables is asked instead,
    # so the message is the one that the other order gets.
    __pandas_priority__ = 5000

    def __array_ufunc__(self, ufunc, method, *inputs, **kwargs):
        """numpy's element-wise functions of a column: `np.sqrt`, `np.abs`,
        `np.log` and `np.power` read as the grammar's words, numpy's operators
        as the column's own, and the rest told the grammar's word."""
        if method != "__call__" or "out" in kwargs:
            return NotImplemented
        name = ufunc.__name__
        # numpy hands an operator between its own value and a column here
        # too, `np.float64(2.5) * col.x` or a threshold from `.mean()`, so
        # those go to the column's own operator, as they did before numpy
        # had a way in. A comparison arrives with numpy's number made an array
        # of no dimensions, which is one number, not a column of data.
        #
        # **numpy's date stays numpy's** (2026-12-06), for `_value` to write:
        # `.item()` of one held to the nanosecond is a whole number, so
        # `np.datetime64("2026-01-15T00:00:00.000000000") < col.when` was
        # written `[when] > 1768435200000000000` without a word.
        inputs = tuple(
            (x[()] if getattr(getattr(x, "dtype", None), "kind", "") == "M" else x.item())
            if not isinstance(x, Expr) and getattr(x, "ndim", None) == 0 and hasattr(x, "item") else x
            for x in inputs
        )
        operator = _NUMPY_OPERATORS.get(name)
        if operator is not None and len(inputs) == 2:
            left, right = inputs
            ahead, behind = operator
            if isinstance(left, Expr):
                return getattr(left, ahead)(right)
            return getattr(right, behind)(left)
        if len(inputs) == 1 and name in _NUMPY_READ:
            return Expr(f"{_NUMPY_READ[name]}({_argument(inputs[0])})")
        through = _NUMPY_THROUGH.get(name)
        if through is not None and len(inputs) == 1:
            return through(inputs[0])
        if name == "power" and len(inputs) == 2:
            return Expr(f"power({_argument(inputs[0])}, {_argument(inputs[1])})")
        return _numpy_named(name, inputs)

    def __array_function__(self, func, types, args, kwargs):
        """numpy's functions of a column that are not a ufunc, `np.mean`,
        `np.round` and `np.where` among them, written under numpy's own name
        for the engine, which tells the grammar's word."""
        # `np.round(col.x, decimals=2)` names its places, `np.average` its
        # weights and a reduction its rows with `where=`, and each is carried.
        # Nothing else numpy takes by name changes what god's word is told.
        name = func.__name__
        if name == "select":
            # **`np.select` takes lists** (round 19's finding 4), which a
            # value cannot be, so it was told `is_in`. Its questions and
            # answers go on in pairs, the default last, and are told `when`.
            given = dict(zip(("condlist", "choicelist", "default"), args))
            given.update(kwargs)
            # A default only where the reader wrote one: numpy's own is 0,
            # which beside answers in text would be an example refused again.
            pairs = zip(_each(given.get("condlist", [])), _each(given.get("choicelist", [])))
            default = [given["default"]] if "default" in given else []
            return _numpy_named(name, [x for pair in pairs for x in pair] + default)
        # **A column only inside a list is one value of numpy's own array**
        # (round 20's finding 1): `np.stack([col.revenue, col.cost])` is
        # numpy's, which makes an array of the two and works it out with their
        # own operators, as on 0.2.3. Nothing here is a function of a column.
        if not any(isinstance(a, Expr) for a in (*args, *kwargs.values())):
            implementation = getattr(func, "_implementation", None)
            return NotImplemented if implementation is None else implementation(*args, **kwargs)
        if name == "average":
            # **The weights go on** (round 20's finding 2): dropped, the
            # example was the unweighted mean, and pasted answered it without
            # a word. numpy's second place is the axis, which a column has one
            # of, so the weights are handed on second.
            given = dict(zip(("a", "axis", "weights"), args))
            given.update(kwargs)
            weights = given.get("weights")
            return _numpy_named(name, [given.get("a")] + ([] if weights is None else [weights]))
        given = list(args)
        if "decimals" in kwargs:
            given.append(kwargs["decimals"])
        # `np.std(col.x, ddof=1)`. A column has one direction, and an answer one shape.
        by_name = {word: value for word, value in kwargs.items()
                   if word not in ("decimals", "where", "axis", "out", "keepdims", "dtype", "overwrite_input", "initial")}
        # `np.mean(col.x, where=col.y > 50)` is the mean of the rows asked
        # for, which `when` with `otherwise missing` writes: the rest are holes,
        # and every aggregate of god's skips them.
        rows = kwargs.get("where")
        if isinstance(rows, Expr) and given:
            given[0] = Expr(f"when({_bare(rows._text)}, {_argument(given[0])}, otherwise missing)")
        return _numpy_named(name, given, by_name)

    def __array__(self, dtype=None, copy=None):
        """A column as numpy holds it: one value, the expression, so numpy's
        sum of several columns is written with the columns' own `+`. pandas,
        which asks for the values a table holds, is told the grammar's word."""
        # **pandas' `isna` asks for an array** (round 19's finding 10). With
        # none, it read a column as one value that is not missing, and
        # `keep(pd.isna(col.cost))` kept no rows, without a word.
        asking = _pandas_asking()
        if asking is not None:
            self._refuse_host(asking, "an array")
        # **numpy handed a list of columns makes an array of them** (round
        # 20's finding 1): `np.sum([col.revenue, col.cost], axis=0)` and
        # `np.mean` of the same are worked out with the columns' own operators,
        # as on 0.2.3, where refusing here stopped them. numpy is loaded, since
        # it is the one asking.
        import numpy

        held = numpy.empty((), dtype=object)
        held[()] = self
        return held

    def __iter__(self):
        """What Python's `sum`, `max`, `min`, `sorted` and a loop are told."""
        asking = _pandas_asking()
        if asking is not None:
            self._refuse_host(asking, "a list")
        subject, where = self._spelled("the column")
        from .line import called_by_python, chosen_as_polars

        if _asked_from("polars", "when"):
            whole = chosen_as_polars() or f'when({subject}, "yes", otherwise = "no")'
            raise GodError("polars' `pl.when` works on polars' own columns. The grammar's word is `when`, which takes its questions "
                           f"and answers in one place, and the rest by name: `{whole}`{where if whole.startswith('when(...') else ''}")
        from .line import joined_by_python

        between = joined_by_python()
        if between is not None:
            raise GodError("Python's `join` reads a list of texts, and a column in a pipeline is not one. The grammar's word is `join_rows`, "
                           f"which puts the values of several rows into one text: `join_rows({subject}, {json.dumps(between, ensure_ascii=False)})`{where}")
        called = called_by_python()
        if called and called[0] in ("any", "all") and len(called[1]) == 1:
            raise GodError(_asked_by_python(called[0], self._text, subject))
        word = {"max": "largest", "min": "smallest", "sum": "total"}.get(called[0]) if called and len(called[1]) == 1 else None
        if word is not None:
            raise GodError(f"Python's `{called[0]}` reads a list of values, and a column in a pipeline is not one. "
                           f"The grammar's word is `{word}`: `{word}({subject})`{where}")
        raise GodError(
            "a column is not a list of values in Python, so `sum`, `max`, `min`, `sorted` "
            "and a loop have nothing to read. The grammar's words work on the whole column: "
            f"`total({subject})`, `largest({subject})` or `smallest({subject})`{where}"
        )

    def __getitem__(self, key):
        """``col.price[col.customer == "Ana"]``, some of a column's values, goes on for the grammar
        to tell its word for that, and ``col.cost[0]`` is told that a column has no positions here."""
        # **This also makes pandas read a column as a list of values rather
        # than one** (round 19's finding 10). pandas calls anything with
        # `__float__` a single number, so `pd.isna(col.cost)` asked whether
        # the column itself was missing, answered no, and `keep` kept no rows
        # without a word. With this, pandas asks for an array, and is told
        # `is_missing`.
        if isinstance(key, Expr):
            return Expr(f"some_of({_bare(self._text)}, {_bare(key._text)})")
        # pandas' `code.str.split("-", expand=True)[0]` is one piece of each text.
        if isinstance(key, int) and self._text.startswith(".str.split("):
            return Expr(f".str.get({self._text}, {key})")
        # The first of what `shop.mode()` or `shop.value_counts()` answers. The engine tells the method alone.
        if isinstance(key, int) and self._text.startswith(_ANSWERS_SEVERAL):
            return self
        subject, where = self._spelled("the column")
        # `note[:3]` is the first rows of a pandas column and the first characters of a text of Python's.
        if isinstance(key, slice) and key.step is None:
            start, stop = key.start, key.stop
            some = (stop, "first", "take", "first_characters") if start in (None, 0) and isinstance(stop, int) and stop > 0 else \
                (-start, "last", "take_last", "last_characters") if stop is None and isinstance(start, int) and start < 0 else None
            if some is not None:
                n, end, rows, letters = some
                raise GodError(f"a column has no positions in Python, so `[...]` has nothing to read. The {end} {n} rows are the step "
                               f"`{rows}({n})`, and the {end} {n} characters of each text are `{letters}({subject}, {n})`{where}")
        raise GodError(
            "a column has no positions in Python, so `[...]` has nothing to read. The grammar "
            f"takes rows with `take(3)`, `first({subject})` or `last({subject})`{where}"
        )

    def __contains__(self, value):
        """What Python's `in` and `not in` are told, with the column on its
        right."""
        # Without this, Python's `in` would look for `__iter__` and be told
        # about `sum`. `not in` is told its `~`, as `__bool__` tells it.
        from .line import said_of_every_row

        said = said_of_every_row() if isinstance(value, str) else None
        if said is not None:
            raise GodError(said)
        asked = _python_asking_in() or "in"
        invert = "~" if asked == "not in" else ""
        subject, where = self._spelled("the column")
        raise GodError(
            f"Python's `{asked}` asks one yes or no of the whole column, and a column has one on "
            f"every row. Ask it of each row: `{invert}is_in({subject}, ...)` for one of several values, "
            f"or `{invert}contains({subject}, ...)` for a piece of text{where}"
        )

    def __len__(self):
        """What Python's `len` is told, and pandas' functions that count first."""
        # **pandas' `to_datetime`, `to_numeric` and `Series` ask `len` first**
        # (round 19's finding 3), and were told about `characters`, a call the
        # reader never wrote. They are told the pandas word's own.
        asking = _pandas_asking()
        if asking is not None:
            self._refuse_host(asking, "a length")
        subject, where = self._spelled("a column of text")
        raise GodError(
            "a column is not a list of values in Python, so `len` has nothing to count. "
            f"The grammar counts the rows with `row_count()`, and each text's characters with "
            f"`characters({subject})`{where}"
        )

    def __float__(self):
        """What Python's `float` and `math` are told."""
        from .line import called_by_python

        subject, where = self._spelled("the column")
        called = called_by_python()
        told = {"float": "to_number({})", "sqrt": "square_root({})", "log": "log({})", "log10": "log({}, 10)", "log2": "log({}, 2)",
                "isnan": "is_missing({})"}
        if called and len(called[1]) == 1 and called[0] != "isinf":
            each = f"Python's `{called[0]}` works on one number, and a column has one on every row. "
            line = told.get(called[0])
            if line is not None:
                raise GodError(f"{each}The grammar's word is `{line.partition('(')[0]}`: `{line.format(subject)}`{where}")
            # `math.exp(average(log(col.price)))` was told `log` of it, which asks for something else (2026-12-27).
            raise GodError(f"{each}The grammar has no word for it. numpy's `np.{called[0]}` works on every row, of a column before the "
                           "pipeline or of the table that `collect` makes")
        raise GodError(
            "a column is not one number in Python, so `float` and `math` have nothing to read. "
            f"The grammar's words work on every row: `to_number({subject})`, "
            f"`square_root({subject})` or `log({subject})`{where}"
        )

    def __int__(self):
        """What Python's `int` is told."""
        # Round 19's question 19: `int` was Python's own `TypeError`, beside
        # `float`, which is told the grammar's words.
        subject, where = self._spelled("the column")
        raise GodError(
            "a column is not one number in Python, so `int` has nothing to read. "
            f"The grammar's words work on every row: `round_below({subject})` for the whole "
            f"number below, or `round_to({subject}, 0)` for the nearest{where}"
        )

    def _refuse_host(self, asking, what):
        """pandas' own function of a column, told the grammar's word for it."""
        subject, where = self._spelled("the column")
        if asking is not None and asking not in _PANDAS_WORDS and asking not in ("cut", "qcut", "to_timedelta"):
            # `sales[col.price > 5]` and `sales.assign(double = col.price * 2)`, a plain table that was handed god's columns.
            from .theirs import asked_of_a_table

            said = asked_of_a_table()
            if said is not None:
                raise GodError(said)
        if asking in _PANDAS_WORDS and asking != "to_datetime" and self._column is None and not _all_ours(self._text):
            # `pd.to_numeric(col.fine.str.replace("$", ""))`, with another library's method inside.
            told = _told_by_the_engine(f"pd.{asking}({_bare(self._text)})", kinds=("text", "date", "number"), whole=True)
            told = told and re.sub(r"^there is no function called `[^`]+`(?:; |\. )", "", told)
            if told is not None:
                raise GodError(f"pandas' `{asking}` reads the values a table holds, and a column in a pipeline holds none until the pipeline runs. "
                               + told[:1].upper() + told[1:])
        if asking is None:
            raise GodError(
                f"a column is not {what} of values in Python, so numpy and pandas have nothing "
                "to read until the pipeline runs. The grammar's words work on every row: "
                f"`to_number({subject})`, `to_date({subject})` or `is_missing({subject})`{where}"
            )
        word = _PANDAS_WORDS.get(asking)
        named = f"pandas' `{asking}`" if asking else "pandas"
        lead = (
            f"{named} reads the values a table holds, and a column in a pipeline "
            "holds none until the pipeline runs."
        )
        if asking in ("cut", "qcut"):
            told = _told_as_a_call(self._text, asking)
            if told is not None:
                raise GodError(f"{lead} {told}")
        if asking == "to_timedelta":
            # pandas' own way to move each row's date by a count of its own.
            each = {"D": "", "DAY": "", "DAYS": "", "W": " * 7"}.get(str(_pandas_was_given("to_timedelta", "unit")).upper())
            raise GodError(f"{lead} " + (
                "The grammar counts time in whole days, with `days_after` and `days_between`" if each is None else
                "The grammar moves a date by days with `days_after`, and how many may be a column: "
                f"`days_after(col.day, {subject}{each})`, with your date for `col.day`{where}"))
        if word is None:
            raise GodError(
                f"{lead} Write it in the grammar's words, which work on every row: "
                f"`to_number({subject})`, `to_date({subject})` or `is_missing({subject})`{where}"
            )
        # `to_datetime` keeps the time of day and `to_date` drops it, and a
        # pandas reader uses the one name for both.
        note = ""
        if asking == "to_datetime":
            pattern, day_first = _pandas_dates_asked()
            told = _told_of_a_pattern(self._text, pattern)
            if told is not None:
                raise GodError(f"{lead} {told}")
            subject = f"{subject}{_date_order_of(pattern, day_first)}"
            note = f". Where only the day is wanted, `to_date({subject})`"
        raise GodError(f"{lead} The grammar asks it of every row: `{word.format(subject)}`{where}{note}")

    # -- pandas' and polars' methods, written on a column ---------------------
    #
    # **A pandas reader writes `col.revenue.mean()`** (2026-12-04), and it was
    # Python's `AttributeError: 'Expr' object has no attribute 'mean'`. A column in a
    # pipeline holds no values until the pipeline runs, so the method has nothing to
    # read, and the reader is told the grammar's word for it.
    #
    # **The call goes to the engine with everything in it** (2026-12-26), as
    # `np.mean(col.revenue)` does and as R's `mean(revenue)` does. Each method had its
    # words in a table here, which held a part of what was asked: `.rank(ascending=False)`
    # was told `rank(col.x)` and `.diff(2)` the change from one row back. A line that runs
    # and answers another question is worse than none.
    #
    # Only the names the grammar has a word for. Any other is Python's own
    # `AttributeError`, and so is every name beginning `_`, so nothing that asks
    # whether a value has an attribute is answered by god.

    def __getattr__(self, name):
        """Another library's method of a column: ``col.revenue.mean()`` goes on for the
        grammar to tell its own word, ``average(col.revenue)``. ``col.name.str`` and
        ``col.d.dt`` are told the grammar's functions for text and dates."""
        # **A copy is asked for its names before it has any** (2026-12-27), so `copy.copy(col.price)` and a pickled one asked for `_text`
        # here, which asked for `_text`, until Python stopped it.
        if name.startswith("_"):
            raise AttributeError(f"{type(self).__name__!r} object has no attribute {name!r}")
        # `shop.mode().iloc[0]` and `shop.value_counts().index[0]`: the engine tells the method alone.
        if name in ("iloc", "loc", "index", "values") and self._text.startswith(_ANSWERS_SEVERAL):
            return self
        accessor = _PANDAS_ACCESSORS.get(name)
        if accessor is not None:
            subject, where = self._spelled("the column")
            whose = "polars'" if name == "list" else "pandas'"
            alone = _PandasMethod(
                f"`.{name}` is {whose} {accessor[0]}, and a column in a pipeline holds no values "
                f"until the pipeline runs. The grammar's words for it are "
                f"{accessor[1].format(s=subject)}{where}"
            )
            # **What stands behind it goes on with it** (2026-12-27): `col.code.str[0:2]` is told
            # `first_characters(col.code, 2)`, where every call was told this one list.
            if name in ("str", "dt", "list") and _goes_on():
                return _Behind(self, name, alone)
            raise alone
        # A column's name is a text, and Python's own `replace` of one is `replace_text`, as the engine says.
        a_name = self._text in ("name", "kind")
        told = None if a_name else _TOLD_HERE.get(name)
        if told is None and name not in _METHODS and not (a_name and name == "replace"):
            # `col.day.year` and `col.title.split(";")`, with no `.dt` and no `.str` between: the engine has a word for the most of them.
            behind = None if a_name else "dt" if name in _OF_A_DATE else "str" if name in _OF_A_TEXT else None
            if behind is not None:
                return _Asked(f".{behind}.{name}", self)
            raise _no_word_for(self, name)

        # **With no parentheses it is the same method** (2026-12-27): `summarize(m = col.price.mean)` was told that god does
        # not know how to write `<function Expr.__getattr__.<locals>.method at 0x10ff0cf60>`, and so was pandas' `.is_unique`,
        # which takes none.
        if told is None:
            return _Asked(f".{name}", self)

        def method(*args, **kwargs):
            # **A function of the reader's own is read** (2026-12-27): `.apply(lambda p: "long" if p > 300 else "short")` was told
            # three examples of what such a function might do, and is told its own `when`.
            made = _made_by(self, name, args, kwargs) if name in _RUNS_A_FUNCTION and args else None
            if made is not None:
                return Expr(f".{name}({_bare(self._text)}, {_bare(made._text)})")
            handed_on = _of_another_kind(self, name, args, kwargs)
            if handed_on is not None:
                return handed_on
            # **What stands behind it goes into one line with it** (2026-12-27): `.map({...}).fillna(0)` was told the `look_up`
            # alone, and that line in place of the whole left the holes as they were.
            whole = _values_changed(self, name, args, kwargs) if name in ("map", "replace") and _another_behind() else None
            if whole is not None:
                return whole
            whose, said = told
            subject, where = self._spelled("the column")
            joined = _told_of_a_table(subject, args[0]) if name == "map" and args and "..." not in subject else None
            if joined is not None:
                word, example, *more = joined
                raise GodError(f"`.map()` is pandas' method, and a column in a pipeline holds no values until the pipeline runs. "
                               f"The grammar's word for it is {word}: `{example}`{''.join(more)}")
            word, example = said(subject, self._column, args, kwargs)
            if word is None:
                raise GodError(f"`.{name}()` is {whose} method. {example}{where if '...' in example else ''}")
            raise GodError(
                f"`.{name}()` is {whose} method, and a column in a pipeline holds no values until "
                f"the pipeline runs. The grammar's word for it is {word}: `{example}`{where}"
            )

        method.__name__ = name
        return method

    def _refuse_many(self, asked: str, values):
        """`.isin(vip.customer)` and `.isin(wanted)` with many values: `is_in` takes what the reader
        handed over as it stands, and an example names it rather than writing it out."""
        many = _column_of_data(values) or (isinstance(values, (list, tuple, set, frozenset)) and len(values) > 10)
        if not many:
            return
        from .line import handed_as

        subject, where = self._spelled("the column")
        given = handed_as(values)
        if given is None:
            where = f"{where}{' and' if where else ', with'} what `{asked}` was handed where the dots are"
        raise GodError(f"this question about a set of values is written `is_in({subject}, {given or '...'})`{where}")

    def _spelled(self, what: str):
        """This expression as a reader would write it, for an example, and
        what to say where it is not one column."""
        if self._column is None:
            # `name` and `value` are written as they stand: `name.lower()` is
            # told `lower(name)`.
            if self._text in ("name", "kind", "value"):
                return self._text, ""
            # A computed value is written out where it is short and every word in it is one of god's.
            computed = _in_python(self._text) if _all_ours(self._text) else None
            if computed is not None and len(computed) <= 60:
                return computed, ""
            return "...", f", with {what} where the dots are"
        # `col` turns down a name beginning `__`, which Python keeps for itself.
        if self._column.isidentifier() and not keyword.iskeyword(self._column) \
                and not self._column.startswith("__"):
            return f"col.{self._column}", ""
        return f"col[{self._column!r}]", ""

    def __hash__(self):
        """What a dictionary or a set is told: `{"day": 0.3, "night": 0.2}[col.tariff]` and `col.tariff in {"day", "night"}`."""
        # An expression is not a value, so it has no hash. Python's own `TypeError` said that and named `god.columns.Expr`
        # (2026-12-27). This is one too, for whoever asks whether a value has a hash.
        from .line import asked_of_values

        if _pandas_asking() is not None:
            # `sales.sort_values(col.price)` ended in pandas' `KeyError: god expression: [price]`.
            from .theirs import asked_of_a_table

            said = asked_of_a_table()
            if said is not None:
                raise GodError(said)
        subject, where = self._spelled("the column")
        raise _NoHash(asked_of_values(self) or (
            "a dictionary and a set are asked by one value, and a column has one on every row. Values changed one by one are "
            f'`look_up({subject}, "W", "West", otherwise = None)`, and one of several values is `is_in({subject}, "W", "E")`{where}'))

    def __call__(self, *args, **kwargs):
        """What `col.notna()` and `col.groupby("shop")` are told: `col` is not the table, and a column is no function."""
        library = _module_name(_caller(1)).partition(".")[0]
        if library == "pandas":
            # pandas calls whatever it is handed that can be called, and goes on with what comes back.
            if _caller(1).f_code.co_name == "apply_if_callable":
                return self
            self._refuse_host(_pandas_asking(), "a function")
        if self._column is None:
            raise GodError("a value in a pipeline is not a function, so no parentheses go behind it")
        name = self._column
        lead = f"`{self._spelled('')[0]}` is the column called `{name}`, because `col` stands for the table's columns and is not the table"
        if name in ("groupby", "group_by", "over"):
            by = [f"col.{each}" if isinstance(each, str) and each.isidentifier() else _python_written(each) for each in _flat_list(args)]
            by = "..." if not by or "..." in by else by[0] if len(by) == 1 else f"[{', '.join(by)}]"
            raise GodError(f"{lead}. The group goes in the verb, after its values: `by = {by}`")
        told = _told_by_the_engine(f".{name}([price])", whole=True) if name in _METHODS and not args else None
        example = re.search(r"`([^`]*col\.price[^`]*)`\.?", told or "")
        raise GodError(f"{lead}. " + (f"The grammar's word goes around one column: `{example.group(1)}`" if example else
                                     "A column is named without parentheses, and what is done with it goes around it, as in `average(col.price)`"))


class _Behind(Expr):
    """A column with pandas' `.str` or `.dt` behind it, or polars' `.list`, whose next word says what
    is asked: `col.code.str.len()` and `col.code.str[0]`. Read as a value, it is refused with the
    grammar's words for its kind."""

    __slots__ = ("_of", "_way", "_alone")

    def __init__(self, of: Expr, way: str, alone: GodError):
        super().__init__("")
        self._of, self._way, self._alone = of, way, alone
        # Read as a value it has no text, and `__getattr__` says so.
        del self._text

    def __getattr__(self, name):
        if name == "_text":
            raise self._alone
        if name.startswith("_"):
            raise AttributeError(f"{type(self).__name__!r} object has no attribute {name!r}")
        return _Asked(f".{self._way}.{name}", self._of)

    def __getitem__(self, key):
        # pandas' `code.str[0]` and `code.str[0:2]`.
        if isinstance(key, slice):
            ends = [key.start, key.stop] if key.step is None else [key.start, key.stop, key.step]
            return _Asked(f".{self._way}.slice", self._of)(*ends)
        return _Asked(f".{self._way}.get", self._of)(key)


class _Asked(Expr):
    """Another library's method of a column, `.mean`, or what stands behind `.str` or `.dt`, as pandas' `.dt.year` with no
    parentheses and as polars' `.dt.year()` with them. It goes on to the engine, which has the word for it."""

    __slots__ = ("_name", "_of")

    def __init__(self, name: str, of: Expr):
        super().__init__(f"{name}({_bare(of._text)})")
        self._name, self._of = name, of

    def __call__(self, *args, **kwargs):
        if self._name == ".dt.isocalendar" and not args and not kwargs:
            return _Calendar(self._of)
        if self._name in (".isin", ".is_in") and len(args) == 1 and not kwargs:
            self._of._refuse_many(self._name[1:], args[0])
        # `.transform(lambda s: s - s.mean())` was told the list of every word (2026-12-27).
        if self._name in _GIVES_THE_COLUMN and args and callable(args[0]) and not isinstance(args[0], (Expr, type)):
            return self._made_of_all(args[0], args[1:], kwargs)
        given = [_carried(a) for a in args] + [f"{word} = {_carried(value)}" for word, value in kwargs.items()]
        # polars' `.dt.weekday()` counts from Monday, which is 1, as god does, and pandas' `.dt.weekday` from 0 (2026-12-27).
        if self._name == ".dt.weekday" and not given:
            given = ["week_start = 1"]
        return Expr(f"{self._name}({', '.join([_bare(self._of._text), *given])})")

    def _made_of_all(self, function, more, named):
        """What a function that pandas gives the whole column makes of it, in the grammar's words."""
        from .each import made_of
        from .line import on_the_table

        made = made_of(function, self._of, *more, all_of_it=True, **named)
        if made is not None:
            return Expr(f"{self._name}({_bare(self._of._text)}, {_bare(made._text)})")
        first = on_the_table("pandas", "run it")
        raise GodError(f"`{self._name}()` is pandas' method. god runs no function of Python's on a column, because the whole sentence is "
                       "worked out in one place" + (first or ". Write what it does in the grammar's words, as `largest(col.price) - smallest(col.price)`"))


class _Calendar(Expr):
    """pandas' `col.day.dt.isocalendar()`, a table of the year, the week and the day of the week, one of which stands behind it."""

    __slots__ = ("_of",)

    def __init__(self, of: Expr):
        super().__init__(f".dt.isocalendar({_bare(of._text)})")
        self._of = of

    def __getattr__(self, name):
        part = {"week": "isoweek", "year": "isoyear", "day": "isoweekday"}.get(name)
        if part is None:
            raise AttributeError(f"{type(self).__name__!r} object has no attribute {name!r}")
        return _Asked(f".dt.{part}", self._of)

    def __getitem__(self, name):
        return getattr(self, name) if name in ("week", "year", "day") else super().__getitem__(name)


def _goes_on() -> bool:
    """Whether the reader's own next step after `.str` is another name or a bracket. `hasattr(col.code,
    "str")` asks only whether it is there, and is told no."""
    here, after = _step_and_next(_caller(2))
    return here in ("LOAD_ATTR", "LOAD_METHOD") and after.startswith("LOAD_")


def _another_behind() -> bool:
    """Whether the reader's own next step after this call is another method, `.map({...}).fillna(0)`."""
    here, after = _step_and_next(_caller(2))
    return here.startswith("CALL") and after in ("LOAD_ATTR", "LOAD_METHOD")


def _step_and_next(frame) -> tuple[str, str]:
    """The step that the reader's own line is at, and the one behind it, by their names.

    **While a method of this package runs, Python 3.11 and 3.12 stand in the empty places behind the call** (2026-12-27), where
    no step begins. So `.map({...}).fillna(0)` was told a line without its `fillna` there, and with it from 3.13 on."""
    if frame is None:
        return "", ""
    steps, place, _ = _instructions(frame.f_code)
    at = frame.f_lasti
    while at > 0 and at not in place:
        at -= 2
    k = place.get(at)
    return (steps[k].opname, steps[k + 1].opname) if k is not None and k + 1 < len(steps) else ("", "")


# pandas' methods that answer several values, one of which a reader takes by its place.
_ANSWERS_SEVERAL = (".mode(", ".unique(", ".value_counts(")

# numpy's operators, as the column's own methods: the one to call when the
# column is on the left, and its mirror when the column is on the right.
_NUMPY_OPERATORS = {
    "add": ("__add__", "__radd__"),
    "subtract": ("__sub__", "__rsub__"),
    "multiply": ("__mul__", "__rmul__"),
    "divide": ("__truediv__", "__rtruediv__"),
    "true_divide": ("__truediv__", "__rtruediv__"),
    "less": ("__lt__", "__gt__"),
    "less_equal": ("__le__", "__ge__"),
    "greater": ("__gt__", "__lt__"),
    "greater_equal": ("__ge__", "__le__"),
    "equal": ("__eq__", "__eq__"),
    "not_equal": ("__ne__", "__ne__"),
    "bitwise_and": ("__and__", "__rand__"),
    "bitwise_or": ("__or__", "__ror__"),
    "logical_and": ("__and__", "__rand__"),
    "logical_or": ("__or__", "__ror__"),
    # `np.mod` is `np.remainder` by another name, and both are Python's `%`.
    "remainder": ("__mod__", "__rmod__"),
    "floor_divide": ("__floordiv__", "__rfloordiv__"),
}

# **numpy's operators in all but name** (round 19's finding 1). Before numpy
# had a way in, it worked these out from the column's own operators, so
# `np.square(col.cost)` answered `[cost] * [cost]`; the hook then caught them
# and the engine told the grammar's list. They go through the operators again.
# `np.invert` is `np.bitwise_not` too, by the same name.
_NUMPY_THROUGH = {
    "square": lambda x: x * x,
    "reciprocal": lambda x: 1 / x,
    "negative": operator.neg,
    "positive": lambda x: x,
    "invert": operator.invert,
    "logical_not": operator.invert,
}

# pandas' functions a column is handed to, and the grammar's word for each,
# where it has one. `isnull` and `notnull` are the same functions as these.
_PANDAS_WORDS = {
    "to_datetime": "to_datetime({})",
    "to_numeric": "to_number({})",
    "isna": "is_missing({})",
    "notna": "~is_missing({})",
}


def _date_order_of(pattern, day_first=False) -> str:
    """The second argument `to_date` takes for a date another library reads
    with `format="%m/%d/%Y"` or `dayfirst=True`, or nothing for year first."""
    first = pattern.lstrip("%-").lower()[:1] if isinstance(pattern, str) else ""
    if day_first is True or first in ("d", "e"):
        return ', "day first"'
    return ', "month first"' if first in ("m", "b") else ""


def _told_of_a_pattern(text: str, pattern) -> str | None:
    """What is told of a column whose dates are written by a pattern that the grammar has no word for: a month's name, a year in two
    digits, or nothing between the parts (2026-12-27). None where which part comes first is all there is to say.

    The line is of the reader's own table, where their source shows its name."""
    from .line import table_in_front

    if not isinstance(pattern, str) or "\"" in pattern or "\\" in pattern or not re.search(r"%-?[bByh]|%Y%m%d|%d%m%Y|%m%d%Y", pattern):
        return None
    return _told_by_the_engine(f"to_date({_bare(text)}, \"{pattern}\")", table=table_in_front() or "your_data", kinds=("text",), whole=True)


def _columns_in(text: str) -> list[str]:
    """The columns that a piece of a sentence names. A bracket in a quoted text, `"[$,]"`, names none."""
    return list(dict.fromkeys(re.findall(r"\[([^\[\]]*)\]", re.sub(r'"[^"]*"', '""', text))))


def _told_by_the_engine(asked: str, step: str = "add [x] as", table: str = "table", kinds=("number", "text", "date"), whole: bool = False) -> str | None:
    """What the engine says of a call of another library's, `max([price], 10)`, after the name of it: the grammar's own
    words, with the reader's columns in them. None where it answers, or a column's name cannot be handed over.

    What the columns hold is not known here. The first kind is taken whose answer ends in a line. With `whole`, all that is said."""
    from .engine import ask
    from .run import _binary

    names = _columns_in(asked)
    if not names or any(mark in name for name in names for mark in "\"'\\"):
        return None
    first = None
    for kind in kinds:
        columns = ",".join(f"{name}:{kind}" for name in names)
        _, said, code = ask(_binary(), ["--language", "python", "--columns", columns], f"{table} then {step} {asked}")
        said = said.split("\n  |")[0].split("\n   |")[0]
        told = (said.partition("illegal: ")[2] if whole else said.partition(". ")[2]).strip()
        if code and told.endswith("`"):
            return told
        first = first or (told if code else None)
    return first or None


def _told_as_a_call(text: str, asking: str) -> str | None:
    """What the engine says of `pd.cut(col.n, [0, 3, 9])`, asked as the call it is (2026-12-27). It was told three words
    that cut nothing. None where a part of the call is not a plain value."""
    frame = _caller(2)
    while frame is not None and not (frame.f_code.co_name == asking and _module_name(frame).startswith("pandas.")):
        frame = frame.f_back
    if frame is None:
        return None

    def plain(value):
        if isinstance(value, (list, tuple)) or type(value).__module__ in ("numpy", "pandas") and hasattr(value, "tolist"):
            parts = [plain(each) for each in (value if isinstance(value, (list, tuple)) else value.tolist())]
            return f"c({', '.join(parts)})" if parts and all(parts) else None
        if isinstance(value, float) and value in (float("inf"), float("-inf")):
            return "[Inf]" if value > 0 else "0 - [Inf]"
        return _value(value) if isinstance(value, (int, float, str)) and not isinstance(value, bool) else None

    given = frame.f_locals
    pieces = [plain(given.get("bins" if asking == "cut" else "q"))]
    if given.get("labels") is False:
        pieces.append("labels = no")
    elif given.get("labels") is not None:
        pieces.append(plain(given["labels"]))
    if not all(pieces):
        return None
    if given.get("right") is False:
        pieces.append("right = no")
    if given.get("include_lowest") is True:
        pieces.append("include_lowest = yes")
    return _told_by_the_engine(f"{asking}({_bare(text)}, {', '.join(pieces)})")


def _pandas_was_given(asking: str, argument: str):
    """What a reader gave one of pandas' functions beside the column, read from its own frame."""
    frame = _caller(2)
    while frame is not None:
        if frame.f_code.co_name == asking and _module_name(frame).startswith("pandas."):
            return frame.f_locals.get(argument)
        frame = frame.f_back
    return None


def _pandas_dates_asked():
    """The `format` and `dayfirst` a reader gave `pd.to_datetime`, read from
    its own frame, since a column is handed to it and nothing else is."""
    frame = _caller(2)
    while frame is not None:
        if frame.f_code.co_name == "to_datetime" and _module_name(frame).startswith("pandas."):
            given = frame.f_locals
            return given.get("format"), given.get("dayfirst")
        frame = frame.f_back
    return None, None


def _python_asking_in():
    """Which of Python's `in` and `not in` asked for a yes or no, or None where
    neither did. The reader's own line is two frames up, from `__bool__` and
    `__contains__` alike, since a list's `in` is not Python."""
    # `in` and `not in` are one instruction, told apart by its argument, 0 or
    # 1, in the byte after it: so on every Python from 3.9 to 3.14.
    import opcode

    frame = _caller(2)
    if frame is None:
        return None
    code, at = frame.f_code.co_code, frame.f_lasti
    if not (0 <= at < len(code) - 1) or code[at] != opcode.opmap.get("CONTAINS_OP"):
        return None
    return "not in" if code[at + 1] & 1 else "in"


# The jumps an `if` reads its yes or no with, on Pythons 3.10 to 3.14, and
# which way round each goes: the ones that jump on a yes put the value for no
# first.
_IF_JUMPS = {
    "POP_JUMP_IF_FALSE": True, "POP_JUMP_FORWARD_IF_FALSE": True, "POP_JUMP_BACKWARD_IF_FALSE": True,
    "POP_JUMP_IF_TRUE": False, "POP_JUMP_FORWARD_IF_TRUE": False, "POP_JUMP_BACKWARD_IF_TRUE": False,
}
_JUMPS_OVER = ("JUMP_FORWARD", "JUMP", "JUMP_NO_INTERRUPT", "JUMP_ABSOLUTE")
_JUMPS_ALWAYS = _JUMPS_OVER + ("JUMP_BACKWARD", "JUMP_BACKWARD_NO_INTERRUPT")
_CONSTANTS = ("LOAD_CONST", "LOAD_SMALL_INT")
# The steps after which nothing more of a statement runs.
_ENDS = ("RETURN_VALUE", "RETURN_CONST", "RAISE_VARARGS", "RERAISE")
# The steps that take a value as it is: storing it under a name, returning
# or yielding it, and the prompt's echo of it on 3.10 and 3.11.
_TAKES_WHOLE = (
    "STORE_FAST", "STORE_NAME", "STORE_GLOBAL", "STORE_DEREF", "STORE_FAST_LOAD_FAST", "RETURN_VALUE", "YIELD_VALUE",
    "PRINT_EXPR",
)


def _python_choosing():
    """Whether Python asked for the yes or no to choose with, and what it
    chose between: None where nothing chose, the two values as Python writes
    them, for yes and for no, where it chose between two values written out,
    and `()` where it chose between anything else. An `if`, an `elif`, a
    `while`, an `assert` and `... if ... else ...` all choose with one step.

    **Read from the reader's statement, as `_python_asking_in` reads `in`.**
    The step that asked is the test, or the jump after it, and an `if` is a
    jump that reads the yes or no and keeps nothing: `and` and `or` copy the
    value first, since they hand it on, and `not` is a step of its own. The
    two values are the steps on either side of the jump, each a value written
    out, and each followed by the same rest of the statement, read to its end
    by `_same_rest`. The reader's own line is two frames up, from
    `__bool__`.

    Answered as the values and whether the yes or no was asked by the choice
    itself, of the reader's whole condition. **A function in the condition
    asks it too** (2026-12-06): `if any([col.x > 1, col.y > 2])` and
    `if operator.not_(col.x > 1)` hand the column to `any` and `not_`, which
    ask it for a yes or no, so the condition read from it was one piece of
    the reader's, or its opposite."""
    frame = _caller(2)
    if frame is None or _module_name(frame).partition(".")[0] == "god":
        return None
    try:
        return _choosing(frame)
    except Exception:
        return None


def _choosing(frame):
    steps, place, _ = _instructions(frame.f_code)
    at = frame.f_lasti
    while at > 0 and at not in place:
        at -= 2
    k = place.get(at)
    if k is None:
        return None
    start, j = k, k
    if steps[j].opname not in _IF_JUMPS:
        j += 1
        while j < len(steps) and steps[j].opname in ("TO_BOOL", "NOT_TAKEN"):
            j += 1
    if j >= len(steps) or steps[j].opname not in _IF_JUMPS:
        return None
    if start > 0 and steps[start - 1].opname == "COPY":
        return None
    # The choice asks with its jump, or with the test just before it on 3.13
    # and later; a call there asked for the yes or no itself. Python 3.14
    # writes `any(...)` and `all(...)` of a generator as a loop of its own,
    # which asks each value it is handed.
    whole = (
        steps[start].opname in _IF_JUMPS or steps[start].opname in ("TO_BOOL", "COMPARE_OP")
    ) and not (start > 0 and steps[start - 1].opname == "FOR_ITER")
    passed = j + 1
    while passed < len(steps) and steps[passed].opname == "NOT_TAKEN":
        passed += 1
    jumped = place.get(steps[j].argval)
    if jumped is None or passed >= len(steps):
        return (), whole
    if steps[passed].opname not in _CONSTANTS or steps[jumped].opname not in _CONSTANTS:
        return (), whole
    # **A value is shown only where it is all of its branch** (2026-12-06).
    # The step after each value has to take it as it is: the two branches
    # meet there, as a choice written inside a line does, or each stores or
    # returns it in the same place. `"large" + unit if ... else "small" +
    # unit`, `2 * rate if ...` and `"large".upper() if ...` were shown the
    # values `"large"`, `2` and `"large"`, since what each branch did next
    # was the same; pasted, `when` answered the values without the rest.
    #
    # Python often writes what follows a choice once under each value, so
    # `add(size="large" if ... else "small")` reads `"large"` and then the
    # call. That call works the value together with what stood before the
    # choice, so it is outside it: the step takes two values or more, or its
    # place in the reader's line holds the condition too.
    ahead, behind = _landing(steps, place, passed + 1), _landing(steps, place, jumped + 1)
    if ahead is None or behind is None:
        return (), whole
    if ahead != behind and not (
        (steps[ahead].opname, steps[ahead].argval) == (steps[behind].opname, steps[behind].argval)
        and (
            steps[ahead].opname in _TAKES_WHOLE
            or (_beyond_choice(steps, ahead, steps[j]) and _beyond_choice(steps, behind, steps[j]))
        )
    ):
        return (), whole
    # **The rest of the statement is read to its end** (2026-12-06). It was
    # the three steps after each value, which ran past the end of the code
    # where the choice ended it: a `return "large" if ... else "small"` on
    # every Python but 3.11, and an assignment on a script's last line or at a
    # notebook's top level on 3.12 and 3.13, were told dots for the values
    # they wrote. And three equal steps named the values of an `if` whose
    # two branches went on to differ.
    if not _same_rest(steps, place, passed + 1, jumped + 1):
        return (), whole
    values = [_in_python_value(steps[passed].argval), _in_python_value(steps[jumped].argval)]
    # A `None` returned at once is also the return Python writes for code that
    # ends without one, so `while ...: return 1` read as a choice of `1` and a
    # `None` the reader never wrote. And one value on both sides is no choice:
    # `"Y" if ... or True else "N"` read as `"Y"` and `"Y"`.
    if None in values or values[0] == values[1]:
        return (), whole
    for k in (passed, jumped):
        if steps[k].argval is None and k + 1 < len(steps) and steps[k + 1].opname == "RETURN_VALUE":
            return (), whole
    return (tuple(values) if _IF_JUMPS[steps[j].opname] else tuple(reversed(values))), whole


def _beyond_choice(steps, k, jump) -> bool:
    """Whether the steps from `k`, just after a value a choice made, belong
    to what holds the choice rather than to the value's own branch.

    Steps that work only what was loaded after the value are read past. The
    first that takes the value is outside the choice where it takes it
    together with one or more from before the choice, as a call takes its
    argument or `+` its right side; where it stores it whole under a key or
    an attribute; or where Python places it, from 3.11, on a stretch of the
    reader's line that holds the condition as well. A call's names for its
    arguments, written just before it, are the call's."""
    depth = 0
    while k < len(steps):
        step = steps[k]
        if step.opname in ("KW_NAMES", "PRECALL", "CACHE", "NOT_TAKEN", "NOP"):
            k += 1
            continue
        if (
            step.opname == "LOAD_CONST" and isinstance(step.argval, tuple)
            and k + 1 < len(steps) and steps[k + 1].opname in ("CALL_KW", "CALL_FUNCTION_KW")
        ):
            k += 1
            continue
        if step.opname in ("STORE_SUBSCR", "STORE_ATTR"):
            return depth == (2 if step.opname == "STORE_SUBSCR" else 1)
        if depth == 0 and _takes_from_before(step):
            return True
        # `(size := "large" if ... else "small")` copies the value, and
        # stores the copy whole.
        if depth == 0 and step.opname == "COPY" and step.arg == 1:
            return k + 1 < len(steps) and steps[k + 1].opname in _TAKES_WHOLE
        pops, pushes = _stack_step(step)
        if pops is None:
            return False
        if pops <= depth:
            depth += pushes - pops
            k += 1
            continue
        return _holds_condition(step, jump)
    return False


def _holds_condition(step, jump) -> bool:
    """Whether Python places a step on a stretch of the reader's line that
    holds the whole of the condition a jump asked; never on 3.10, which
    places steps by line alone."""
    here, asked = getattr(step, "positions", None), getattr(jump, "positions", None)
    if here is None or asked is None or None in tuple(here) or None in tuple(asked):
        return False
    return (here.lineno, here.col_offset) <= (asked.lineno, asked.col_offset) and (
        here.end_lineno, here.end_col_offset
    ) >= (asked.end_lineno, asked.end_col_offset)


def _takes_from_before(step) -> bool:
    """Whether a step takes the value on top of Python's stack together with
    at least one more beneath it."""
    name, arg = step.opname, step.arg or 0
    if name in ("CALL", "CALL_KW"):
        return True
    if name in ("CALL_FUNCTION", "CALL_METHOD", "CALL_FUNCTION_KW"):
        return arg >= 1
    if name.startswith(("BINARY_", "INPLACE_")) or name in ("COMPARE_OP", "CONTAINS_OP", "IS_OP"):
        return True
    if name in ("BUILD_LIST", "BUILD_TUPLE", "BUILD_SET", "BUILD_STRING"):
        return arg >= 2
    return name in ("BUILD_MAP", "LIST_APPEND", "SET_ADD", "MAP_ADD")


def _same_rest(steps, place, a, b):
    """Whether the steps from `a` and from `b` do the same, step by step, until
    they meet or the statement ends: then the two values are handed to one
    rest, and the `if` chose between values. Python writes that rest once,
    jumped to from the first value, or once under each value, and a choice
    that ends the code ends each copy with its return. False wherever the two
    differ or cannot be read to an end, so the values stay dots."""
    for _ in range(len(steps)):
        a, b = _landing(steps, place, a), _landing(steps, place, b)
        if a is None or b is None:
            return False
        if a == b:
            return True
        here, there = steps[a], steps[b]
        if (here.opname, here.argval) != (there.opname, there.argval):
            return False
        if here.opname in _ENDS:
            return True
        a, b = a + 1, b + 1
    return False


def _landing(steps, place, k):
    """The step `k` leads to, past every jump that always jumps; None past the
    end of the code."""
    for _ in range(len(steps)):
        if k is None or k >= len(steps):
            return None
        if steps[k].opname not in _JUMPS_ALWAYS:
            return k
        k = place.get(steps[k].argval)
    return None


def _in_python_value(value):
    """A value written out in Python, as a reader would paste it; None where
    it is not one the grammar writes."""
    if isinstance(value, bool) or value is None:
        return repr(value)
    if isinstance(value, str):
        return None if '"' in value else json.dumps(value, ensure_ascii=False)
    if isinstance(value, (int, float)) and value == value and abs(value) != float("inf"):
        return repr(value)
    return None


# How tightly each of Python's operators holds what stands on either side,
# so an example has parentheses where Python needs them and nowhere else.
_COMPARED, _EITHER, _BOTH, _SUM, _PRODUCT, _SIGN, _WHOLE = 1, 2, 3, 4, 5, 6, 9

# The grammar's operators, as Python writes each, and how tightly it holds.
_PYTHON_OPERATORS = {
    "is": ("==", _COMPARED), "is not": ("!=", _COMPARED),
    ">": (">", _COMPARED), "<": ("<", _COMPARED), ">=": (">=", _COMPARED), "<=": ("<=", _COMPARED),
    "or": ("|", _EITHER), "and": ("&", _BOTH),
    "+": ("+", _SUM), "-": ("-", _SUM), "*": ("*", _PRODUCT), "/": ("/", _PRODUCT),
}
# The grammar's words that are one value, as Python writes each.
_PYTHON_VALUES = {"yes": "True", "no": "False", "missing": "None",
                  "name": "name", "value": "value", "kind": "kind"}
# One piece of the grammar's text: a column, a text value, a number, a word,
# or a sign.
_GRAMMAR_PIECE = re.compile(
    r'\s*(\[(?:"[^"]*"|[^\]]*)\]|"[^"]*"|\d+(?:\.\d+)?|\.?[A-Za-z_][A-Za-z0-9_.]*|>=|<=|[-+*/<>(),{}=])'
)


def _in_python(text: str):
    """An expression in the grammar's words, spelled back as Python writes
    it, for an example: `([revenue] * 2)` is `col.revenue * 2`. None for
    anything it cannot read, which an example shows as dots."""
    read = _in_python_read(text)
    return None if read is None else read[0]


def _all_ours(text: str) -> bool:
    """Whether every function in an expression is one of god's, so that a line with it runs."""
    from . import verbs

    called = re.findall(r"([\w.]+)\(", re.sub(r'\[[^\]]*\]|"[^"]*"', "", text))
    return all(hasattr(verbs, word) and _of_god(getattr(verbs, word)) for word in called)


def _as_the_reader_wrote(value) -> str:
    """A computed value for a message, `lower(col.region)`, with another library's method behind its
    column: `col.region.str.lower()`."""
    spelled = _in_python(value._text)
    if spelled is None:
        asked = re.fullmatch(r"\.([\w.]+)\((\[[^\[\]]*\])((?:, .*)?)\)", value._text)
        of = _in_python(asked.group(2)) if asked else None
        spelled = f"{of}.{asked.group(1)}({'...' if asked.group(3) else ''})" if of else None
    return f"`{spelled}`" if spelled else "this"


# The grammar's functions whose answer is always a number, so a piece of an
# f-string made by one goes to `join_text` through `to_text`.
_NUMBER_WORDS = frozenset({
    "absolute", "average", "characters", "days_between", "log", "median", "percentile", "power", "rank",
    "remainder", "round_above", "round_below", "round_to", "row_count", "row_number",
    "running_total", "square_root", "standard_deviation", "total", "unique_count",
})


def _a_number(spelled: str, holds: int) -> bool:
    """Whether an expression, as `_in_python_read` spelled it, is a number
    by its own outermost word: arithmetic, a minus sign, or a function that
    answers only numbers. A column alone may be a number or not, and is not
    one here, since nothing here knows the table."""
    if holds in (_SUM, _PRODUCT):
        return True
    if holds == _SIGN:
        return spelled.startswith("-")
    word, paren, _ = spelled.partition("(")
    return holds == _WHOLE and bool(paren) and word in _NUMBER_WORDS


def _in_python_read(text: str):
    """`_in_python`'s spelling, with how tightly its outermost operator
    holds, or None where it cannot read the text.

    **It reads what the binding writes** (2026-12-06), where it read one
    column compared with one value, so an f-string's `{col.revenue * 2}` was
    shown in the grammar's own words: columns, values, the operators, `~`,
    `is_in`, `is_missing`, the three text tests and god's functions. Each
    operator the binding writes is in its own parentheses, so Python's
    parentheses are put back from how tightly each operator holds. A word
    it does not know, as a quantifier's `any`, numpy's `np.mean` or `rank`'s
    `descending`, leaves the whole as dots: an example spelled half right
    would paste as a different expression."""
    pieces = []
    at = 0
    while text[at:].strip():
        found = _GRAMMAR_PIECE.match(text, at)
        if found is None:
            return None
        pieces.append(found.group(1))
        at = found.end()
    functions = _python_functions()
    place = 0

    def peek():
        return pieces[place] if place < len(pieces) else None

    def take(expected=None):
        nonlocal place
        piece = peek()
        if piece is None or (expected is not None and piece != expected):
            raise ValueError(text)
        place += 1
        return piece

    def held(part, looser):
        spelled, holds = part
        return f"({spelled})" if looser(holds) else spelled

    def operand():
        piece = take()
        if piece == "(":
            if peek() == "not":
                take()
                inner = whole()
                take(")")
                return "~" + held(inner, lambda h: h < _SIGN), _SIGN
            inner = whole()
            take(")")
            return inner
        if piece == "-":
            return "-" + held(operand(), lambda h: h < _SIGN), _SIGN
        if piece.startswith("["):
            return _spelled_name(piece[1:-1]), _WHOLE
        if piece.startswith('"'):
            return json.dumps(piece[1:-1], ensure_ascii=False), _WHOLE
        if piece[0].isdigit():
            return piece, _WHOLE
        if piece in _PYTHON_VALUES:
            return _PYTHON_VALUES[piece], _WHOLE
        # `col.price.shift(2)` and `col.price[col.customer == "Ana"]`, which the
        # grammar refuses, as the reader wrote them.
        if (piece.startswith(".") or piece == "some_of") and peek() == "(":
            take("(")
            subject = held(whole(), lambda h: h < _WHOLE)
            given = []
            while peek() != ")":
                take(",")
                named = ""
                if place + 1 < len(pieces) and pieces[place + 1] == "=":
                    named = f"{take()}="
                    take("=")
                given.append(named + whole()[0])
            take(")")
            return (f"{subject}{piece}({', '.join(given)})" if piece != "some_of" else f"{subject}[{given[0]}]"), _WHOLE
        if piece == "c" and peek() == "(":
            take("(")
            listed = []
            while peek() != ")":
                if listed:
                    take(",")
                listed.append(whole()[0])
            take(")")
            return f"[{', '.join(listed)}]", _WHOLE
        if piece in functions and peek() == "(":
            take("(")
            arguments = []
            while peek() != ")":
                if arguments:
                    take(",")
                named = ""
                if peek() == "otherwise":
                    take()
                    named = "otherwise="
                arguments.append(named + whole()[0])
            take(")")
            return f"{piece}({', '.join(arguments)})", _WHOLE
        raise ValueError(text)

    def whole():
        left = operand()
        word = peek()
        if word in (None, ")", ",", "}"):
            return left
        take()
        while f"{word} {peek()}" in ("is not", "is in", "is not in", "starts with", "ends with"):
            word = f"{word} {take()}"
        if word in ("is", "is not") and peek() == "missing":
            take()
            return (f"is_missing({left[0]})", _WHOLE) if word == "is" else (f"~is_missing({left[0]})", _SIGN)
        if word in ("is in", "is not in"):
            take("{")
            values = [whole()[0]]
            while peek() == ",":
                take()
                values.append(whole()[0])
            take("}")
            asked = f"is_in({left[0]}, {', '.join(values)})"
            return (asked, _WHOLE) if word == "is in" else (f"~{asked}", _SIGN)
        if word in ("starts with", "ends with", "contains"):
            return f"{word.replace(' ', '_')}({left[0]}, {operand()[0]})", _WHOLE
        if word not in _PYTHON_OPERATORS:
            raise ValueError(text)
        python, holds = _PYTHON_OPERATORS[word]
        right = operand()
        # Python reads `a < b < c` as two comparisons, so a comparison on
        # either side of another keeps its parentheses; and `a - (b - c)`
        # keeps them on the right of any operator.
        left = held(left, lambda h: h < holds or h == holds == _COMPARED)
        return f"{left} {python} {held(right, lambda h: h <= holds)}", holds

    try:
        spelled, holds = whole()
    except ValueError:
        return None
    return (spelled, holds) if place == len(pieces) else None


def _python_functions():
    """god's functions, by the names Python calls them: the words an
    example may hold. Read from the package, so a function added later is
    one of them without a line here."""
    package = sys.modules.get(__name__.rpartition(".")[0])
    return {
        word for word in getattr(package, "__all__", ())
        if word.islower() and isinstance(getattr(package, word, None), type(_python_functions))
    }


def _refuse_python_compared(value, seat: str) -> None:
    """**A truth Python's own `==` or `!=` made is refused where a verb is
    handed it whole** (2026-12-05). A column of another package, gog's
    `gog.col.region` beside god's `col.region` on one page, has no `==` of
    god's, so Python compared the two objects itself and handed `keep` one
    `False`: the sentence `keep where no` kept no rows without a word, and
    `!=` kept every row. The reader's statement is read as `_python_asking_in`
    reads `in`: the step before the call is the comparison. `keep(True)`,
    written out, has none, and is a sentence, as R's `keep(TRUE)` is.

    **It says what was handed, not what was misspelled** (2026-12-06):
    `n = 3; keep(n == 3)` compares two values of the reader's own and has no
    column in it, and was told "A column is written `col.region`", which
    read as a column written wrong.

    **Every comparison of Python's is read, not only `==` and `!=`**
    (2026-12-06): `keep(n > 3)`, with `n` a number of the reader's, was the
    sentence `keep where yes`, which kept every row without a word. `in` and
    `not in` make one truth for the whole table the same way. A truth an
    `and`, an `or` or an `if` may have handed on instead is the reader's to
    choose, `keep(everything or col.region == "West")`, and is a sentence:
    Python lands there by a jump, past the comparison."""
    if not isinstance(value, bool):
        return
    frame = sys._getframe(1)
    while frame is not None and _module_name(frame).partition(".")[0] == "god":
        frame = frame.f_back
    if frame is None:
        return
    try:
        steps, place, _ = _instructions(frame.f_code)
    except Exception:
        return
    # Python 3.11 and 3.12 point past the call, into the caches after it.
    at = frame.f_lasti
    while at > 0 and at not in place:
        at -= 2
    k = place.get(at)
    if k is None:
        return
    if getattr(steps[k], "is_jump_target", False):
        return
    k -= 1
    while k >= 0 and steps[k].opname in ("PRECALL", "CACHE", "TO_BOOL"):
        if getattr(steps[k], "is_jump_target", False):
            return
        k -= 1
    if k < 0 or steps[k].opname not in ("COMPARE_OP", "CONTAINS_OP"):
        return
    raise GodError(
        f"`{seat}` was handed Python's own `{value}`: a comparison of two Python values, which "
        f"Python made before god saw it, so it is the same for every row. A condition on a column "
        f'names the column with god\'s `col`: `{seat}(col.region == "West")`'
    )


def _refuse_python_is(value, seat: str | None = None) -> None:
    """**A truth Python's `is` made of a column is refused** (round 20's
    finding 7). `is` and `is not` cannot be hooked: Python answers them of the
    column object itself, once, and god is handed a plain `True` or `False`,
    which is a sentence. So `keep(col.cost is None)` kept no rows without a
    word, and a linter turns `col.cost == None`, which god reads, into it.

    The reader's own statement is read, as `_python_asking_in` reads `in`: its
    instructions back from the call it is making to where the statement began.
    It is the first frame outside god, since each verb is called through its
    door. A truth written out, `keep(True)`, has no `is` behind it and is a
    sentence still, as R's `keep(TRUE)` is.

    **It is asked wherever god writes a truth** (round 22's findings 2 and 3),
    not only where a verb is handed one whole: `_value` asks it with no seat,
    so `(col.cost is None) & …` and `total(to_number(col.cost is None))` are
    read too, and named by the operator or the function the truth was handed
    to. A verb handed a column expression asks it as well, since
    `col.cost is None or …` hands on only what stood on the other side of the
    `or`."""
    if isinstance(value, Expr):
        if seat is None:
            return
    elif not isinstance(value, bool):
        return
    frame, door = sys._getframe(1), None
    while frame is not None and _module_name(frame).partition(".")[0] == "god":
        door, frame = frame, frame.f_back
    if frame is None:
        return
    asked = _python_asked_is(frame, joined_only=isinstance(value, Expr))
    if asked is None:
        return
    word, example, where, road, made = asked
    if road in ("and", "or"):
        from .line import holes_asked

        whole = holes_asked()
        if whole is not None:
            raise GodError(f"Python answers `{word}` itself, of the column as a whole, and `{road}` then reads one `{made}` "
                           f"for the whole table. Ask it of each row: `{whole}`")
        # Each side in parentheses, since Python's `&` and `|` bind before
        # `>`, where its `and` and `or` bind after (round 23's finding 4).
        raise GodError(
            f"Python answers `{word}` itself, of the column as a whole, and `{road}` then reads one "
            f"`{made}` for the whole table. Ask it of each row, with `{example}` where the `{word}` "
            f"stands and `{'&' if road == 'and' else '|'}` for `{road}`, each side in parentheses"
            f"{where.replace(', with ', ', and ', 1)}"
        )
    if isinstance(value, Expr):
        return
    if seat is None and door is not None:
        name = door.f_code.co_name
        seat = _DUNDER_SYMBOL.get(name) if name.startswith("__") else name
    if road == "whole" and seat is not None:
        # A truth written out beside the one an `is` made, in the same call,
        # is a sentence: the other's own turn names it.
        if value is not made:
            return
        raise GodError(
            f"Python answers `{word}` itself, of the column as a whole, so `{seat}` was handed one "
            f"`{value}` for the whole table. Ask it of each row: `{example}`{where}"
        )
    raise GodError(
        f"Python answers `{word}` itself, of the column as a whole, and makes one `{made}` for the "
        f"whole table. Ask it of each row, with `{example}` where the `{word}` stands"
        f"{where.replace(', with ', ', and ', 1)}"
    )


# The operator a truth was handed to, by the method Python called for it.
_DUNDER_SYMBOL = {
    "__and__": "&", "__rand__": "&", "__or__": "|", "__ror__": "|",
    "__eq__": "==", "__ne__": "!=", "__lt__": "<", "__le__": "<=", "__gt__": ">", "__ge__": ">=",
    "__add__": "+", "__radd__": "+", "__sub__": "-", "__rsub__": "-",
    "__mul__": "*", "__rmul__": "*", "__truediv__": "/", "__rtruediv__": "/",
}


# The values a reader compares with `is` that god reads as a hole: `None`, and
# numpy's, math's and pandas' own, by the names they are spelled with.
_HOLES = ("nan", "NaN", "NA", "NaT")

# Each piece of code's instructions, read once: a verb handed a column
# expression asks every time it is called, and is answered at once where no
# `is` in the code is joined by `and` or `or`.
_READ: dict = {}


def _instructions(code):
    found = _READ.get(code)
    if found is None:
        import dis

        steps = _folded(dis.get_instructions(code))
        joined = any(step.opname == "IS_OP" and _joins(steps, k, len(steps))[1] is not None for k, step in enumerate(steps))
        found = steps, {step.offset: n for n, step in enumerate(steps)}, joined
        if len(_READ) >= 64:
            _READ.clear()
        _READ[code] = found
    return found


def _folded(steps):
    """The instructions with each `EXTENDED_ARG` read into the one it extends,
    as `dis` already reads its argument (round 24's findings 1 to 4). Python
    writes one before any argument past 255: a far jump, a late name or
    constant, an attribute past 127 from 3.12. Every helper here reads the
    step beside another, so a prefix between an `is` and its `or`, or inside
    an operand, hid what stood there. The step keeps the prefix's offset and
    its mark as a jump's target, since a jump to it lands on the prefix."""
    out, prefix = [], None
    for step in steps:
        if step.opname == "EXTENDED_ARG":
            if prefix is None:
                prefix = step
            continue
        if prefix is not None:
            if "label" in step._fields:
                # 3.13 and later mark a jump's target by its label.
                label = prefix.label if prefix.label is not None else step.label
                step = step._replace(offset=prefix.offset, label=label)
            else:
                target = prefix.is_jump_target or step.is_jump_target
                step = step._replace(offset=prefix.offset, is_jump_target=target)
            prefix = None
        out.append(step)
    return tuple(out)


def _python_asked_is(frame, joined_only: bool = False):
    """The word, the example, what follows it, the truth's road and the truth
    the `is` made, where an `is` or `is not` in the reader's statement came
    before the call `frame` is making; None where none did, where it asked
    about no column, or where the statement cannot be read. `joined_only`
    asks only for one Python's `and` or `or` joined to more."""
    try:
        steps, place, joined = _instructions(frame.f_code)
        if joined_only and not joined:
            return None
        # Python 3.11 and 3.12 point past the call, into the caches after it.
        at = frame.f_lasti
        while at > 0 and at not in place:
            at -= 2
        end = place.get(at)
        if end is None:
            return None
        k = _is_before(steps, end)
        if k is None:
            return None
        negated, road = _is_road(steps, k, end)
        if road is None:
            return None
        asked = _is_example(steps[:k], negated, frame)
    except Exception:
        return None
    if asked is None:
        return None
    return (*asked, road, negated)


# Python's `and` and `or`: on 3.10 and 3.11 an instruction of their own, and
# from 3.12 a copy of the left side, asked as a truth. 3.11 spells its plain
# jumps forward.
_POP_JUMPS = ("POP_JUMP_IF_FALSE", "POP_JUMP_IF_TRUE", "POP_JUMP_FORWARD_IF_FALSE", "POP_JUMP_FORWARD_IF_TRUE")
_JUMPS = ("JUMP_IF_FALSE_OR_POP", "JUMP_IF_TRUE_OR_POP", *_POP_JUMPS)


def _bool_jump(steps, n):
    """Where the left side of the `and` or `or` jumping at `n` ends, or None
    where that jump is not one."""
    name = steps[n].opname
    if name in ("JUMP_IF_FALSE_OR_POP", "JUMP_IF_TRUE_OR_POP"):
        return n - 1
    if name not in _POP_JUMPS:
        return None
    m = n - 1
    if m >= 0 and steps[m].opname == "TO_BOOL":
        m -= 1
    if m >= 0 and steps[m].opname == "COPY" and steps[m].arg == 1:
        return m - 1
    # 3.10 and 3.11 write `a and b or c` with a plain jump to `c`, which
    # stands just after the `or`'s own.
    t = next((i for i, step in enumerate(steps) if step.offset == steps[n].argval), None)
    if t and steps[t - 1].opname in ("JUMP_IF_FALSE_OR_POP", "JUMP_IF_TRUE_OR_POP"):
        return n - 1
    return None


def _is_before(steps, end):
    """The place of the nearest `is` back from the call at `end`, read across
    Python's `and` and `or` and stopped where the statement began."""
    k = end - 1
    while k >= 0:
        step = steps[k]
        if step.opname == "IS_OP":
            return k
        # A place a jump lands began a statement, or an `if`'s value, unless
        # every jump landing here is an `and` or an `or` of this statement.
        if getattr(step, "is_jump_target", False):
            landing = [n for n in range(k) if steps[n].opname in _JUMPS and steps[n].argval == step.offset]
            if not landing or any(_bool_jump(steps, n) is None for n in landing):
                return None
        if step.opname in ("JUMP_IF_FALSE_OR_POP", "JUMP_IF_TRUE_OR_POP"):
            k -= 1
            continue
        if step.opname in _POP_JUMPS and _bool_jump(steps, k) == k - 1:
            k -= 1
            continue
        if step.opname == "POP_TOP":
            n = k - 1
            if n >= 0 and steps[n].opname == "NOT_TAKEN":
                n -= 1
            left = _bool_jump(steps, n) if n >= 0 and steps[n].opname.startswith("POP_JUMP") else None
            if left is None:
                return None
            k = left
            continue
        # Where the statement began: a value stored, dropped or returned.
        if step.opname.startswith(("STORE_", "POP_", "RETURN_", "JUMP", "DELETE_", "RESUME")):
            return None
        k -= 1
    return None


def _joins(steps, k, end):
    """Whether the truth the `is` at `k` made was turned over by `not`, the
    place of the `and` or `or` that joins it to more, or None, and the place
    after both."""
    negated = bool(steps[k].arg)
    n = k + 1
    while n < end and steps[n].opname in ("UNARY_NOT", "TO_BOOL"):
        if steps[n].opname == "UNARY_NOT":
            negated = not negated
        n += 1
    if n < end and (
        steps[n].opname in ("JUMP_IF_FALSE_OR_POP", "JUMP_IF_TRUE_OR_POP")
        or (steps[n].opname in _POP_JUMPS and _bool_jump(steps, n) == n - 1)
    ):
        return negated, n, n
    if n + 1 < end and steps[n].opname == "COPY" and steps[n].arg == 1:
        m = n + 2 if steps[n + 1].opname == "TO_BOOL" else n + 1
        if m < end and steps[m].opname in ("POP_JUMP_IF_FALSE", "POP_JUMP_IF_TRUE"):
            return negated, m, n
    return negated, None, n


def _is_road(steps, k, end):
    """Whether the truth the `is` at `k` made was turned over by `not` on its
    way to the call at `end`, and its road: "whole" where it is handed on as
    made, "and" or "or" where Python's own joined it to more, and "part" where
    anything else worked it; None where it went to no argument of this call.
    Python 3.14 writes `not a is b` as `is` and then `not`, where 3.10 to 3.13
    write one `is not` (round 22's finding 1)."""
    negated, joins, n = _joins(steps, k, end)
    # Joined, it reaches this call only where the `and` or `or` ends before
    # it does.
    if joins is not None and steps[joins].argval > steps[end].offset:
        return negated, None
    # **The truth is followed by its place on Python's stack**, through what
    # works it, to the call (round 23's findings 1 and 2): what stands there
    # when the call is made is what the truth became. An `and` or `or` handed
    # to the reader's own function, `load(fresh=… is None or force) >>
    # keep(…)`, made the table under `keep`'s arguments, and is not `keep`'s.
    held, worked, read = 1, False, True
    while n < end:
        pops, pushes = _road_step(steps[n])
        if pops is None:
            read = False
            break
        if pops >= held:
            # Taken off the stack: what this puts in its place is the truth's
            # work, or, after an `and` or an `or`, the value handed on.
            worked = worked or held > 0
            held = pushes
        else:
            held += pushes - pops
        n += 1
    if read:
        takes = _takes(steps[end])
        if held == 0 or (takes is not None and held - 1 >= takes):
            return negated, None
    if joins is not None:
        return negated, "and" if "FALSE" in steps[joins].opname else "or"
    return negated, "part" if worked or not read else "whole"


def _road_step(step):
    """As `_stack_step`, and for Python's `and` and `or` read as they go on
    to their right side, which is where a call after them is made."""
    name = step.opname
    if name == "COPY" and step.arg == 1:
        return 0, 1
    if name == "POP_TOP" or name in _JUMPS:
        return 1, 0
    return _stack_step(step)


def _takes(step):
    """How many values on top of Python's stack the instruction a reader's
    frame is at was handed, or None where that cannot be told."""
    name = step.opname
    if name.startswith(("BINARY_", "COMPARE_OP", "CONTAINS_OP", "IS_OP")):
        return 2
    if name in ("CALL", "CALL_FUNCTION", "CALL_METHOD"):
        return step.arg
    if name in ("CALL_KW", "CALL_FUNCTION_KW"):
        return step.arg + 1
    return None


# The instructions that only put a value on Python's stack, of those a call's
# later arguments are made of.
_LOADS = (
    "LOAD_CONST", "LOAD_SMALL_INT", "LOAD_NAME", "LOAD_GLOBAL", "LOAD_FAST", "LOAD_FAST_BORROW",
    "LOAD_FAST_CHECK", "LOAD_DEREF", "LOAD_CLOSURE", "LOAD_COMMON_CONSTANT", "LOAD_FAST_LOAD_FAST",
    "LOAD_FAST_BORROW_LOAD_FAST_BORROW", "PUSH_NULL",
)


def _stack_step(step):
    """How many values an instruction takes off Python's stack and how many it
    puts on, for those a call's later arguments are made of; (None, None) for
    any other, which is read as working the truth."""
    import dis

    name = step.opname
    if name in ("KW_NAMES", "PRECALL", "NOP", "NOT_TAKEN", "EXTENDED_ARG", "CACHE"):
        return 0, 0
    try:
        effect = dis.stack_effect(step.opcode, step.arg if step.opcode >= dis.HAVE_ARGUMENT else None)
    except ValueError:
        return None, None
    if name in _LOADS:
        return 0, effect
    if name in ("LOAD_ATTR", "LOAD_METHOD"):
        return 1, effect + 1
    # 3.11 counts a call's arguments off at `PRECALL`, and 3.12 on at `CALL`.
    if name == "CALL":
        return step.arg + 2, 1
    if name.startswith(("BINARY_", "COMPARE_OP", "CONTAINS_OP", "IS_OP", "UNARY_", "TO_BOOL", "CALL_", "BUILD_", "FORMAT_")):
        return 1 - effect, 1
    return None, None


def _is_example(before, negated: bool, frame):
    word = "is not" if negated else "is"
    before = _unpaired(before)
    right, at = _is_operand(before, len(before), frame)
    left = _is_operand(before, at, frame)[0] if at is not None else None
    # **Only an `is` of a column is Python's own mistake** (round 22's finding
    # 4, and round 23's findings 1 to 3): `limit is not None`, `opts["limit"]
    # is None` and `cache.get(name) is None` ask about a setting of the
    # reader's, and its one truth is meant for every row. So is an `is` of
    # anything not read as a column, and the truth is the reader's own.
    if not any(side is not None and side[0] == "column" for side in (left, right)):
        return None
    if left is None or left[0] != "column":
        left, right = right, left
    subject = left[1]
    if right == ("hole",):
        invert = "~" if negated else ""
        if subject is None:
            return word, f"{invert}is_missing(...)", f", with what `{word}` asked about where the dots are"
        # A reader who writes `god.col.cost` has the function as `god.is_missing`.
        package = re.match(r"\w+\.(?=col\b)", subject)
        return word, f"{invert}{package.group() if package else ''}is_missing({subject})", ""
    equal = "!=" if negated else "=="
    if subject is not None and right is not None and right[0] == "value":
        return word, f"{subject} {equal} {right[1]}", ""
    return word, f"{subject or '(...)'} {equal} ...", f", with what `{word}` compared where the dots are"


_MISSING = object()

# The instructions that load a value by a name of the reader's, and where
# each looks it up.
_NAMED = {
    "LOAD_NAME": ("f_locals", "f_globals", "f_builtins"),
    "LOAD_GLOBAL": ("f_globals", "f_builtins"),
    "LOAD_FAST": ("f_locals",),
    "LOAD_FAST_BORROW": ("f_locals",),
    "LOAD_FAST_CHECK": ("f_locals",),
    "LOAD_DEREF": ("f_locals",),
}

# Python 3.13 and 3.14 load two of a function's names in one instruction
# (round 23's finding 2).
_PAIRED = ("LOAD_FAST_LOAD_FAST", "LOAD_FAST_BORROW_LOAD_FAST_BORROW")

# The libraries whose tables and columns a reader may name in an `is`, by the
# package their types come from: asked of these alone, so that nothing of the
# reader's own runs.
_HOSTS = ("pandas", "polars", "pyspark", "numpy", "pyarrow", "modin", "dask")


def _unpaired(steps):
    """The instructions, with each load of two names read as two loads."""
    import dis

    out = []
    for step in steps:
        if step.opname in _PAIRED and isinstance(step.argval, tuple):
            out.extend(
                step._replace(opname="LOAD_FAST", opcode=dis.opmap["LOAD_FAST"], argval=name) for name in step.argval
            )
        else:
            out.append(step)
    return out


def _is_hole(value) -> bool:
    return value is None or type(value).__name__ in ("NAType", "NaTType") or (
        isinstance(value, numbers.Real) and value != value
    )


def _looked_up(step, frame):
    """What the reader's name an instruction loads holds, or `_MISSING`."""
    scopes = _NAMED.get(step.opname)
    if scopes is None or not isinstance(step.argval, str):
        return _MISSING
    for scope in scopes:
        names = getattr(frame, scope)
        if step.argval in names:
            return names[step.argval]
    return _MISSING


def _of_host(value) -> bool:
    return type(value).__module__.partition(".")[0] in _HOSTS


def _host_column(table, name) -> bool:
    """Whether a host's table has a column of this name."""
    if not _of_host(table) or is_lazy_frame(table) or not is_frame(table):
        return False
    try:
        # An Arrow table's `columns` are its values, and its names are elsewhere.
        return name in list(getattr(table, "column_names", table.columns))
    except Exception:
        return False


def _of_god(value) -> bool:
    """Whether a value is god's own: `col`, a column expression, the module,
    or one of its functions, any of which makes a column of what it is
    handed."""
    if value is col or isinstance(value, Expr):
        return True
    module = value.__name__ if isinstance(value, type(sys)) else getattr(value, "__module__", None)
    return isinstance(module, str) and module.partition(".")[0] == "god"


def _operand_start(steps, end):
    """Where the one value the instructions ending at `end` put on Python's
    stack began to be made, or None where that cannot be read back: a jump
    among them, or an instruction this does not know."""
    need, k = 1, end
    while k > 0:
        k -= 1
        step = steps[k]
        pops, pushes = _stack_step(step)
        if pops is None or "JUMP" in step.opname or pushes > need:
            return None
        need += pops - pushes
        if need == 0:
            return k
        if getattr(step, "is_jump_target", False):
            return None
    return None


def _is_method(step) -> bool:
    return step.opname == "LOAD_METHOD" or (
        step.opname == "LOAD_ATTR" and sys.version_info >= (3, 12) and bool(step.arg & 1)
    )


def _read_back(span, frame):
    """What a name of the reader's holds, and an attribute, a written item or
    a dict's `.get` of it, read where each is kept so that nothing of the
    reader's runs; with its spelling. None where the instructions are anything
    else, or what they hold cannot be read so."""
    value = _looked_up(span[0], frame)
    spelled = span[0].argval
    n = 1
    while n < len(span) and value is not _MISSING:
        step = span[n]
        if step.opname in ("LOAD_ATTR", "LOAD_METHOD") and not _is_method(step) and isinstance(step.argval, str):
            name = step.argval
            if value is col:
                value = getattr(col, name)
            elif _host_column(value, name):
                # The reader's own column, where it is the whole operand: one
                # of its values, `sales.cost.iloc[2]`, is a value of theirs.
                value = _HostColumn(name) if n == len(span) - 1 else _MISSING
            else:
                try:
                    value = vars(value).get(name, _MISSING)
                except TypeError:
                    value = _MISSING
            spelled, n = f"{spelled}.{name}", n + 1
            continue
        key = span[n] if span[n].opname in ("LOAD_CONST", "LOAD_SMALL_INT") else None
        after = span[n + 1] if n + 1 < len(span) else None
        if key is not None and after is not None and (
            after.opname == "BINARY_SUBSCR" or (after.opname == "BINARY_OP" and after.argrepr == "[]")
        ):
            key = key.argval
            if value is col and isinstance(key, str):
                value = col[key]
            elif isinstance(key, str) and _host_column(value, key):
                value = _HostColumn(key) if n + 1 == len(span) - 1 else _MISSING
            elif isinstance(value, dict):
                value = dict.get(value, key, _MISSING)
            elif isinstance(value, (list, tuple)) and type(key) is int and -len(value) <= key < len(value):
                value = value[key]
            else:
                value = _MISSING
            spelled, n = f"{spelled}[{_written(key)}]", n + 2
            continue
        # A dict's `.get`, with its key written out, and its default too.
        if _is_method(step) and step.argval == "get" and isinstance(value, dict):
            written = []
            m = n + 1
            while m < len(span) and span[m].opname in ("LOAD_CONST", "LOAD_SMALL_INT"):
                written.append(span[m].argval)
                m += 1
            while m < len(span) and span[m].opname == "PRECALL":
                m += 1
            if m == len(span) - 1 and span[m].opname in ("CALL", "CALL_METHOD") and span[m].arg == len(written) in (1, 2):
                return dict.get(value, *written), f"{spelled}.get({', '.join(_written(w) for w in written)})"
        return None
    return (value, spelled) if value is not _MISSING else None


class _HostColumn:
    """A column of the reader's own table, `sales.cost` or `sales["cost"]`,
    named rather than read, with the name it was named by.

    **The name is carried to the example** (ruled 2026-12-02): a reader who
    wrote `sales.cost is None` is told `is_missing(col.cost)`, god's own
    spelling of their column, where the dots filled with `sales.cost` would be
    pandas' `AttributeError`. A column kept in a name of the reader's, or
    computed, is not one of these: `s` cannot be told from `sales.cost * 2`.
    """

    __slots__ = ("name",)

    def __init__(self, name: str):
        self.name = name

    def spelled(self) -> str:
        if self.name.isidentifier() and not keyword.iskeyword(self.name):
            return f"col.{self.name}"
        return f"col[{_written(self.name)}]"


def _written(value) -> str:
    """A value written out as Python spells it, a text in double quotes."""
    if isinstance(value, str) and '"' not in value and "\\" not in value:
        return f'"{value}"'
    return repr(value)


def _is_operand(before, end: int, frame):
    """What the instructions ending at `end` loaded, and where they began:
    ("hole",), ("column", spelling) with no spelling where a column is made
    by more than a name, ("value", spelling), or ("other",), a value of the
    reader's that is not a column; or None, and no place, where they cannot
    be read back."""
    start = _operand_start(before, end)
    if start is None:
        return None, None
    span = before[start:end]
    first = span[0]
    if len(span) == 1 and first.opname == "LOAD_CONST" and first.argval is None:
        return ("hole",), start
    if len(span) == 2 and span[1].opname == "LOAD_ATTR" and span[1].argval in _HOLES and first.opname.startswith("LOAD_"):
        return ("hole",), start
    if len(span) == 1 and first.opname in ("LOAD_CONST", "LOAD_SMALL_INT") and isinstance(first.argval, (bool, int, float, str)):
        return ("value", _written(first.argval)), start
    found = _read_back(span, frame) if first.opname in _NAMED else None
    if found is not None:
        value, spelled = found
        if isinstance(value, Expr):
            return ("column", spelled), start
        if isinstance(value, _HostColumn):
            return ("column", value.spelled()), start
        if value is col or (_of_host(value) and _column_of_data(value)):
            return ("column", None), start
        return (("hole",) if _is_hole(value) else ("other",)), start
    # Made by more than a name: a column where god's own made it.
    if any(_of_god(_looked_up(step, frame)) for step in span):
        return ("column", None), start
    return ("other",), start


def _pandas_asking():
    """The pandas function that handed a column to Python's `len`, to a loop or
    to numpy, by the name a reader called it with: None where pandas did not
    ask, and "" where it asked from a name no reader writes.

    pandas reaches `len` and `__array__` through its own helpers, so the
    outermost of the pandas frames above the caller is the one the reader
    wrote: `to_datetime` above `should_cache`, and `Series` for its
    `__init__`."""
    frame = _caller(2)
    found = None
    while frame is not None:
        module = _module_name(frame)
        if not (module == "pandas" or module.startswith("pandas.")):
            break
        found = getattr(frame.f_code, "co_qualname", frame.f_code.co_name)
        frame = frame.f_back
    if found is None:
        return None
    if found.endswith(".__init__"):
        return found.rsplit(".", 2)[-2]
    found = found.rsplit(".", 1)[-1]
    return "" if found.startswith("_") or found == "wrapper" else found


def _asked_from(package: str, name: str) -> bool:
    """Whether another package's function of this name is what handed the column on, `pl.when(col.price > 10)`."""
    frame = _caller(2)
    while frame is not None and _module_name(frame).partition(".")[0] == package:
        if frame.f_code.co_name == name:
            return True
        frame = frame.f_back
    return False


# numpy's four that mean what a word of the grammar means, read as that word,
# as R reads its own `abs()`, `sqrt()` and `log()`. `power` is read in its
# own arm, since it takes two.
_NUMPY_READ = {"absolute": "absolute", "fabs": "absolute", "sqrt": "square_root", "log": "log"}


def _python_written(value) -> str:
    """A value the reader handed a pandas method, as they would write it in an
    example, or the dots where it is not a plain value."""
    if isinstance(value, bool) or value is None:
        return repr(value)
    if isinstance(value, (int, float)):
        return repr(value)
    if isinstance(value, str):
        return json.dumps(value, ensure_ascii=False)
    # A column, or a calculation on one, is shown as it was written.
    if isinstance(value, Expr):
        return _in_python(value._text) or "..."
    return "..."


# The methods of a column that the engine has words for: pandas', polars', and Python's own of a text.
_METHODS = frozenset("""
    mean sum min max median quantile std var nunique n_unique unique count len mode value_counts first last
    cumsum cum_sum cum_count rank shift diff pct_change latest
    abs round sqrt log log10 floor ceil pow mod clip add sub mul div truediv floordiv gt ge lt le eq ne
    isna isnull notna notnull is_null is_nan is_not_null is_not_nan is_missing isin is_in between is_between
    duplicated is_duplicated is_unique is_first_distinct idxmax idxmin arg_max arg_min
    astype cast fillna fill_null fill_nan ffill bfill forward_fill backward_fill
    filter where mask over rolling rolling_mean rolling_sum rolling_min rolling_max rolling_median rolling_std
    upper lower strip startswith starts_with starts endswith ends_with ends contains size is_last_distinct
    expanding groupby group_by transform agg aggregate pipe any all combine_first dropna drop_nulls
    nlargest nsmallest top_k bottom_k to_list tolist implode sign log1p log2 trunc cut qcut
    cumcount argmax argmin max_by min_by case_when drop_nans multiply subtract divide null_count exp xor
""".split())

# What a date and a text are asked behind `.dt` and `.str`, where a reader wrote it of the column itself.
_OF_A_DATE = frozenset("""
    year month day hour minute second quarter weekday isoweekday dayofweek day_of_week dayofyear day_of_year days_in_month daysinmonth
    day_name month_name weekofyear isocalendar strftime to_period date time normalize total_seconds is_month_start is_month_end is_leap_year
""".split())
_OF_A_TEXT = frozenset("""
    split title capitalize casefold zfill ljust rjust lstrip rstrip removeprefix removesuffix isdigit isnumeric isdecimal
""".split())


def _carried(value) -> str:
    """What another library's method was given, as the grammar writes it: a list as `c(...)`, a kind
    of value by its name, and what no sentence can hold as the dots an example has for it."""
    if isinstance(value, Expr):
        return _bare(value._text)
    if isinstance(value, (list, tuple, set, frozenset)):
        return f"c({', '.join(_carried(each) for each in _each(value))})"
    # `astype(str)`, `astype(np.float64)`, `cast(pl.Date)` and pandas' `Int64Dtype()`.
    kind = type(value)
    if kind.__name__.endswith(("DType", "Dtype")) or (kind.__module__ or "").startswith("numpy.dtype"):
        return json.dumps(str(getattr(value, "name", value)), ensure_ascii=False)
    if isinstance(value, type) or kind.__name__ == "DataTypeClass":
        return json.dumps(value.__name__, ensure_ascii=False)
    if callable(value) or isinstance(value, dict):
        return '"..."'
    return _value(value)


def _name_in_the_verb(s, column, args, kwargs):
    name = args[0] if args and isinstance(args[0], str) and args[0].isidentifier() else "answer"
    return None, f"A new column's name goes in front of its value: `add({name} = {s})`"


def _asked_by_python(called: str, text: str, subject: str) -> str:
    """`keep(any(where(starts_with(name, "q")) > 4))` and `keep(any(col.price > 3))`: Python's own `any`, which reads a list of answers."""
    says = f"Python's `{called}` reads a list of answers, and a question in a pipeline is not one"
    ours = "where_any" if called == "any" else "where_every"
    chosen = re.search(r"\(where (\((?:[^()]|\([^()]*\))*\)|[^()]*)\)", text)
    if chosen is not None:
        test = _in_python(text.replace(chosen[0], "value", 1))
        asked = _in_python(chosen[1])
        if test and asked:
            return f"{says}. The grammar's word is `{ours}`, which says which columns it asks, and then the question: `{ours}({_bare(asked)}, {_bare(test)})`"
    if re.search(r"(?<![\w.\"])value(?![\w\"])", text):
        which = 'name != ""' if " is missing" in text else 'kind == "text"' if '"' in text else 'kind == "number"'
        return f"{says}. The grammar's word is `{ours}`, which says which columns it asks, and then the question: `{ours}({which}, {subject})`"
    if subject == "...":
        return f"{says}. `keep` looks at one row at a time, so it needs no `{called}`"
    # A row with a missing value says neither yes nor no, so `all` counts the ones that say yes.
    many = f"total(to_number({subject})) {'> 0' if called == 'any' else '== row_count()'}"
    return f"{says}. `keep` looks at one row at a time, so it needs no `{called}`: `{subject}`. Of all the rows of a group: `{many}`"


# pandas' and polars' methods that run a function on each value.
_RUNS_A_FUNCTION = ("apply", "map", "map_elements")
# pandas' methods that hand a function the whole column.
_GIVES_THE_COLUMN = (".agg", ".aggregate", ".transform", ".pipe")
# What those methods take beside the function and what the function is given.
_NOT_FOR_IT = ("na_action", "return_dtype", "skip_nulls", "strategy", "convert_dtype", "by_row", "pass_name", "returns_scalar")


def _made_by(of, name: str, args, kwargs):
    """What the function in `.apply(size)` makes of the column, in the grammar's words. None where it is no function, or cannot be read."""
    if not callable(args[0]) or isinstance(args[0], Expr):
        return None
    from .each import made_of

    more = (*args[1:], *kwargs.get("args", ())) if name == "apply" else ()
    named = {word: value for word, value in kwargs.items() if word != "args" and word not in _NOT_FOR_IT}
    return made_of(args[0], of, *more, **named)


def _told_function(s, column, args, kwargs):
    """A function of the reader's own that is not read, `.apply(size)` with a loop in it."""
    from .line import on_the_table

    s = s if column or s == "..." or re.fullmatch(r"\w+(\(.*\))?", s) else f"({s})"
    first = on_the_table("pandas", "run it")
    return None, (
        "god runs no function of Python's on each row, because the whole sentence is worked out in one place"
        + (f"{first}. In" if first else ". Write what it does in")
        + f" the grammar's words{', what a function does is' if first else ':'} `{s} * 2` for a sum, `when({s} > 10, \"big\", otherwise = \"small\")` "
        f'for a choice, and `look_up({s}, "W", "West", otherwise = {s})` for values changed one by one'
    )


def _no_word_for(of, name: str) -> AttributeError:
    """What `col.pages.interpolate()` is told, a method of pandas' or of polars' that the grammar has no word for: what the library does
    on the table first, in the reader's own line. Any other name is Python's own `AttributeError`, and so is one that code of a library's
    asks about."""
    plain = AttributeError(f"{type(of).__name__!r} object has no attribute {name!r}")
    if name.startswith("_") or not _readers_own(_caller(2)):
        return plain
    pandas, polars = sys.modules.get("pandas"), sys.modules.get("polars")
    library = "pandas" if hasattr(getattr(pandas, "Series", None), name) else "polars" if hasattr(getattr(polars, "Expr", None), name) else None
    if library is None:
        return plain
    from .line import on_the_table

    lead = f"`.{name}` is {library}' own, and the grammar has no word for it"
    rows = _ABOUT_ROWS.get(name)
    if rows is not None:
        return _PandasMethod(f"`.{name}` is about the rows of the table, and a column in a pipeline has none of its own. {rows.format(s=of._spelled('')[0])}")
    first = on_the_table(library, "make the column" if name not in _MAKES_ONE_ANSWER else "work it out", name)
    return _PandasMethod(lead + (first or f", so let {library} make the column on the table before the pipeline, and name it here"))


# pandas' methods of a column that are steps on the table.
_ABOUT_ROWS = {
    "head": "The step that takes the first rows is `take(3)`", "tail": "The step that takes the last rows is `take_last(3)`",
    "take": "The step that takes the first rows is `take(3)`", "sort_values": "The step that puts them in order is `sort({s})`",
    "sort": "The step that puts them in order is `sort({s})`", "sort_index": "The step that puts them in order is `sort({s})`",
    "drop_duplicates": "The steps that keep each value once are `pick({s}) >> drop_duplicates()`",
}
# pandas' methods that answer once for a whole column.
_MAKES_ONE_ANSWER = frozenset("corr cov skew kurt kurtosis sem prod product autocorr describe".split())


def _told_of_a_table(s, values) -> tuple | None:
    """`.map(members.set_index("member")["kind"])`, whose values are another table's column: the step is a `join`. None where what was handed
    over is no such column."""
    of_pandas = type(values).__module__.partition(".")[0] == "pandas" and type(values).__name__ == "Series"
    if not of_pandas:
        return None
    from .line import handed_table

    key, brought = getattr(values.index, "name", None), getattr(values, "name", None)
    if not isinstance(key, str):
        plain = {k: v for k, v in list(values.items())[:11]} if len(values) <= 10 else None
        return _told_map(s, None, (plain,), {}) if plain and _maps(plain) and all(isinstance(v, (str, int, float)) for v in plain.values()) else None
    theirs = _spelled_name(key)
    table = handed_table() or "other_table"
    by = theirs if s == theirs else f"{s} == {theirs}"
    return "`join`, which brings the columns of the other table", f"join({table}, by = {by})", (
        f". Every column of `{table}` comes with `{brought}`" if isinstance(brought, str) else "")


def _maps(given) -> bool:
    """Whether this is a dictionary from written values, as `.map({"Ana": 1})` takes."""
    return isinstance(given, dict) and bool(given) and all(isinstance(k, (str, int, float)) for k in given)


def _values_changed(of, name: str, args, kwargs):
    """`.map({...})` and `.replace(...)` as the value that god's words make of them, or None where they have no words for it."""
    from . import verbs

    if name == "map":
        given = args[0] if args else None
        return verbs.look_up(of, *(each for pair in given.items() for each in pair), otherwise=None) if _maps(given) else None
    pairs = _replaces(args, kwargs)
    if pairs is None or kwargs.get("regex") is True:
        return None
    rest, whole = of, [each for pair in pairs if not _is_hole(pair[0]) for each in pair]
    for hole, filled in pairs:
        if _is_hole(hole):
            rest = verbs.first_present(of, filled)
    return verbs.look_up(of, *(None if _is_hole(each) else each for each in whole), otherwise=rest) if whole else rest


def _told_map(s, column, args, kwargs):
    given = args[0] if args else None
    if _maps(given):
        pairs = ", ".join(f"{_python_written(k)}, {_python_written(v)}" for k, v in given.items())
        return "`look_up`", f"look_up({s}, {pairs}, otherwise = None)"
    if callable(given) and not isinstance(given, Expr):
        return _told_function(s, column, args, kwargs)
    return "`look_up`, for values changed one by one", f'look_up({s}, "W", "West", otherwise = {s})'


def _old_and_new(args, kwargs):
    """What `.replace(...)` was handed, by place or by pandas' and polars' names."""
    given = dict(zip(("old", "new"), args))
    return (given.get("old", kwargs.get("to_replace", kwargs.get("old", _MISSING))),
            given.get("new", kwargs.get("value", kwargs.get("new", _MISSING))))


def _written_as_one(v) -> bool:
    return _is_hole(v) or isinstance(v, (str, int, float)) or type(v).__module__ == "numpy"


def _replaces(args, kwargs):
    """The pairs that `.replace(...)` changes, or None where it was handed something else."""
    old, new = _old_and_new(args, kwargs)
    if isinstance(old, dict) and old and all(map(_written_as_one, [*old, *old.values()])):
        return list(old.items())
    if isinstance(old, (list, tuple)) and old and isinstance(new, (list, tuple)) and len(old) == len(new) and all(map(_written_as_one, [*old, *new])):
        return list(zip(old, new))
    if old is not _MISSING and new is not _MISSING and _written_as_one(old) and _written_as_one(new):
        return [(old, new)]
    return None


def _of_another_kind(of, name: str, args, kwargs):
    """`.replace({True: "yes", False: "no"})` as the call that the engine tells (2026-12-27). A column holds one kind of value, so
    what the other rows become hangs on both kinds, and `otherwise = col.paid` was refused. None where each new value is of the
    kind of the old one. polars' `.replace_strict` says itself what the others become."""
    def kind(value):
        return bool if isinstance(value, bool) else str if isinstance(value, str) else float

    pairs = _replaces(args, kwargs) if name in ("replace", "replace_strict") else None
    if not pairs or kwargs.get("regex") is True or any(_is_hole(old) for old, _ in pairs):
        return None
    if name == "replace" and all(_is_hole(new) or kind(new) is kind(old) for old, new in pairs):
        return None
    given = [_carried(None if _is_hole(each) else each) for pair in pairs for each in pair]
    if kwargs.get("default") is not None:
        given.append(f"default = {_carried(kwargs['default'])}")
    return Expr(f".{name}({', '.join([_bare(of._text), *given])})")


def _told_replace(s, column, args, kwargs):
    """`shop.replace("Ulm", "Aachen")`, which changes whole values, with a hole, a list and a dictionary each in the
    words that they take (2026-12-27). `price.replace(np.nan, 0)` was told a `look_up` of `nan`."""
    def put(v):
        return "None" if _is_hole(v) else _python_written(v)

    old, new = _old_and_new(args, kwargs)
    pairs = _replaces(args, kwargs)
    if pairs is None:
        several = isinstance(old, (list, tuple)) and len(old) > 1 and not any(map(_is_hole, old)) and all(map(_written_as_one, old))
        if several and new is not _MISSING and _written_as_one(new):
            return "`when`", f"when(is_in({s}, {', '.join(map(put, old))}), {put(new)}, otherwise = {s})"
        return "`look_up`", f'look_up({s}, "old", "new", otherwise = {s})'
    of = s
    for hole, filled in pairs:
        if _is_hole(hole):
            of = f"first_present({s}, {put(filled)})"
    pairs = [(k, v) for k, v in pairs if not _is_hole(k)]
    if not pairs:
        return "`first_present`", of
    if len(pairs) == 1 and _is_hole(pairs[0][1]) and of == s:
        return "`when`", f"when({s} != {put(pairs[0][0])}, {s}, otherwise = None)"
    whole = f"look_up({s}, {', '.join(f'{put(k)}, {put(v)}' for k, v in pairs)}, otherwise = {of})"
    first, text = pairs[0][0], len(pairs) == 1 and isinstance(pairs[0][0], str) and isinstance(pairs[0][1], str)
    if kwargs.get("regex") is True:
        return None, f"The grammar reads no patterns. A whole value is changed by `{whole}`, and a part of each text by `replace_text`, which takes plain text"
    if text and first:
        return None, f"It changes a whole value, which is `{whole}`. A part of each text is changed by `replace_text({s}, {put(first)}, {put(pairs[0][1])})`"
    return "`look_up`", whole


def _largest_first(s, column, args, kwargs):
    # `sort(col.shop, col.price.desc())` has a column in front of it, and `desc=True` would turn that one too.
    named = f", and beside other columns it says which one: `desc={s}`" if column else ""
    return None, f"The largest comes first with `desc`: `sort({s if column else '...'}, desc=True)`{named}"


def _smallest_first(s, column, args, kwargs):
    return None, f"Smallest first is what `sort` does with nothing said, so the column stands alone: `{s if column else '...'}`"


def _choice(s, column, args, kwargs):
    return None, ("`when` takes its questions and answers in one place, and the rest by name: "
                  '`when(col.revenue > 100, "big", otherwise = "small")`')


# **What is told here and not by the engine**: a call that is about Python's own name for the answer,
# a dictionary or a function of the reader's, which no sentence can hold, and the word of a verb.
_TOLD_HERE = {
    "alias": ("polars'", _name_in_the_verb),
    "desc": ("another library's", _largest_first),
    "asc": ("another library's", _smallest_first),
    "map": ("pandas'", _told_map),
    "apply": ("pandas'", _told_function),
    "map_elements": ("polars'", _told_function),
    "replace": ("another library's", _told_replace),
    "replace_strict": ("polars'", _told_replace),
    "then": ("polars'", _choice),
    "otherwise": ("polars'", _choice),
}

# pandas' accessors, which are attributes rather than calls, so they are told
# at once: what each is, and the grammar's functions for it.
_PANDAS_ACCESSORS = {
    # The tests are named too (2026-12-05): `.str.startswith` and
    # `.str.contains` are what a pandas reader reaches for first, and the
    # message named only the functions that change text.
    "str": (
        "accessor for text",
        "`lower({s})`, `trim({s})`, `characters({s})` or `replace_text({s}, ...)`, "
        'and its tests are `starts_with({s}, "...")`, `ends_with({s}, "...")` and `contains({s}, "...")`. '
        "A date in text is read by `to_date({s})`, and one with a time by `to_datetime({s})`",
    ),
    "dt": ("accessor for dates", "`year({s})`, `month({s})`, `day({s})`, `weekday({s})` or `hour({s})`"),
    "list": ("way to the values in a list",
             '`split_text({s}, "-", 1)`, which takes one piece of a text, and `join_rows({s}, ", ")`, which puts '
             "the values of several rows into one text"),
    "iloc": ("way to a value by its place", "`first({s})` and `last({s})`, after a `sort`"),
    "loc": ("way to some of the values", "`when(col.customer == \"Ana\", {s}, otherwise = None)`, with the question in front"),
}


def _numpy_named(name: str, args, by_name=None) -> Expr:
    """A numpy function the grammar does not read, written under numpy's own
    name, so the engine refuses it at the reader's line and tells the word:
    `np.mean([revenue])` is told `average([revenue])`."""
    given = [_argument(a) for a in args] + [f"{word} = {_carried(value)}" for word, value in (by_name or {}).items()]
    asked = Expr(f"np.{name}({', '.join(given)})")
    if not _has_a_word(asked._text):
        # `np.exp(col.price)` was told the list of every word (2026-12-27).
        from .line import on_the_table

        first = on_the_table("numpy", "make the column")
        if first is not None:
            raise GodError(f"the grammar has no word for numpy's `{name}`{first}")
    return asked


def _has_a_word(text: str) -> bool:
    """Whether the engine tells a word of the grammar's for a call of another library's, and not the list of them all."""
    from .engine import ask
    from .run import _binary

    names = _columns_in(text)
    if not names or any(mark in name for name in names for mark in "\"'\\"):
        return True
    _, said, _ = ask(_binary(), ["--language", "python", "--columns", ",".join(f"{name}:number" for name in names)], f"table then add [x] as {text}")
    return "The grammar has: " not in said


def _in_our_words(value) -> str | None:
    """A value of several calls in the grammar's own words, asked of the engine where one of them is another library's.

    **All of it, or nothing.** The engine gives the whole step where the columns are of the kinds that the calls ask for, and else a
    line for the first call alone: `not shop.str.startswith("a")` was told `starts_with(col.shop, "a")` (2026-12-27). So the kinds
    are tried, and the shortest line is the one with no `to_number` or `to_text` that only another kind needs. A line for one call is
    taken only where the value is one call."""
    from itertools import product

    if _all_ours(value._text):
        return _in_python(value._text)
    from .engine import ask
    from .run import _binary

    names, kinds = _columns_in(value._text), ("number", "text", "date")
    if not names or any(mark in name for name in names for mark in "\"'\\"):
        return None
    found = []
    for each in product(kinds, repeat=len(names)) if len(names) <= 3 else [(kind,) * len(names) for kind in kinds]:
        columns = ",".join(f"{name}:{kind}" for name, kind in zip(names, each))
        _, said, code = ask(_binary(), ["--language", "python", "--columns", columns], f"table then mutate [x] as {value._text}")
        whole = re.search(r"`(?:>> )?add\(x = ([^`]*)\)`", said.split("\n")[0]) if code else None
        if whole:
            found.append(whole.group(1))
    if found:
        return min(found, key=len)
    told = re.findall(r"`([^`]+)`", _told_by_the_engine(value._text, "mutate [x] as") or "") if _is_one_call(value._text) else None
    return told[-1] if told else None


def _is_one_call(text: str) -> bool:
    """Whether a value is one call and nothing beside it, `.str.len([shop])`: the parenthesis behind its name closes at its end."""
    plain, deep = re.sub(r'\[[^\]]*\]|"[^"]*"', "_", text), 0
    if not re.match(r"[\w.]+\(", plain):
        return False
    for at, mark in enumerate(plain):
        deep += (mark == "(") - (mark == ")")
        if mark == ")" and not deep:
            return at == len(plain) - 1
    return False


def _flat_list(given) -> list:
    return [each for one in given for each in (one if isinstance(one, (list, tuple)) else [one])]


class GodError(Exception):
    """A pipeline god refused. The one exception a caller has to know.

    **Every refusal is one of these, wherever it was raised**, and that is what
    lets a reader write one `except` around a pipeline. The grammar's own
    refusals arrive from the engine; a few are raised here instead, before a
    sentence is even built, because a whole table where a column belongs is a
    mistake worth naming at the point it is made rather than letting it reach
    the engine as something stranger.

    It lives in this module rather than beside `run` because this is the lower
    one: a binding-level refusal cannot subclass an error defined above it
    without a cycle. `run` re-exports it, so `from god.run import GodError`
    still means what it always did.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West"], "revenue": [100]})
    >>> products = pd.DataFrame({"product": ["Widget"]})

    >>> try:
    ...     collect(sales >> keep(col.reveune > 1))
    ... except GodError as refusal:
    ...     print(refusal)
    <BLANKLINE>
    illegal: there is no column called `reveune`. Did you mean `revenue`? The table has: region, revenue
      |
    2 |   then keep where ([reveune] > 1)
      |                    ^^^^^^^^^

    >>> try:
    ...     collect(sales >> pick(products))
    ... except GodError as refusal:
    ...     print(refusal)
    `pick` names a column, and this is a whole table. A column of it is written `col.name`
    """

    # Shown as `god.GodError`, the name a reader imports, wherever it is raised.
    # A question only a table can answer already said so and every other refusal
    # said `god.columns.GodError`, two names at one prompt for one exception.
    __module__ = "god"

    def _render_traceback_(self):
        # **A notebook shows the refusal and nothing else.** IPython and Jupyter
        # print what this returns in place of a traceback, so a refused cell
        # reads as R's `Error:` and the message, where it used to put a frame
        # from inside this package above the words. A plain prompt has no such
        # hook and still shows the one frame of the public function a reader
        # called. The qualified name, because a subclass of god's own shows
        # itself as `GodError` that way, and `__name__` would undo it here.
        return [f"{type(self).__qualname__}: {self}"]


class _NoHash(GodError, TypeError):
    """A column handed to a dictionary or a set. A `TypeError` as well, which is how Python and pandas ask whether a value has a hash."""

    __module__ = "god"
    __qualname__ = "GodError"


class _PandasMethod(GodError, AttributeError):
    """pandas' `.str` or `.dt`, asked of a column in a pipeline.

    **An `AttributeError` as well**, because these are attributes rather than
    calls, and `hasattr` and `getattr` with a default catch only that: a
    library asking whether a value has a `.str` is told no, as before, where a
    `GodError` alone would have stopped it.
    """

    __module__ = "god"
    __qualname__ = "GodError"


def _door(function):
    """**A refusal arrives under the one frame of the function the reader
    called** (round 16), the promise ``_render_traceback_`` makes for a plain
    prompt. `run` and its kin keep it by catching their own refusals, and
    ``god_table`` and seven verbs that refuse inside a helper showed two to
    four of god's frames above the words: ``rename``, its ``<genexpr>`` and
    ``name_of``. Wrapped here, the refusal is raised again from this frame
    with what is under it taken off, and the frame is named for the function
    wrapped, so a script reads ``in rename``.
    """
    import functools

    @functools.wraps(function)
    def door(*args, **kwargs):
        try:
            return function(*args, **kwargs)
        except GodError as refusal:
            from .habits import table_inside

            told = table_inside(function, args, kwargs)
            if told is None:
                raise refusal.with_traceback(None) from None
        except TypeError:
            # **An argument the function does not take** (2026-12-22) was
            # Python's own error, which names it and says nothing of what god
            # calls the same thing. Only that one: a `TypeError` from inside is
            # somebody else's, and goes on as it is.
            from .habits import misfit, table_inside

            told = table_inside(function, args, kwargs) or misfit(function, args, kwargs)
            if told is None:
                raise
        if not isinstance(told, str):
            return told
        from .habits import Misfit

        raise Misfit(told)

    try:
        door.__code__ = door.__code__.replace(co_name=function.__name__, co_qualname=function.__qualname__)
    except TypeError:
        # Python 3.10's code has no qualified name to set.
        door.__code__ = door.__code__.replace(co_name=function.__name__)
    return door


class _Columns:
    """`col`, the one name Python adds to the grammar.

    R writes a bare `revenue` because it can look a name up in the data before
    the scope. Python has no such hook, so a column says it is one. That is the
    second of the two differences between the languages, and the whole of it.

    `col["order date"]` is for a name that is not a Python identifier. The
    grammar's own words `name`, `value` and `kind` are not columns and are
    written bare; they stand inside `where(...)` and are shown there.

    Examples
    --------
    >>> import pandas as pd
    >>> from god import *
    >>> sales = pd.DataFrame({"region": ["West", "East", "West"],
    ...                       "revenue": [100, 120, 150]})
    >>> collect(sales >> keep(col.revenue > 110))
      region  revenue
    0   East      120
    1   West      150
    """

    __slots__ = ()

    def __getattr__(self, name: str) -> Expr:
        # Dunder probes, and the single-underscore ones notebook frontends
        # send (`_ipython_canary_...`, `_repr_html_`), have to miss: an Expr
        # answered there convinces a frontend this object is something it is
        # not. A real column whose name starts with one underscore still
        # works.
        if name.startswith("__") or name.startswith(("_ipython_", "_repr_")):
            raise AttributeError(name)
        return Expr(f"[{piece(name)}]", column=name)

    def __getitem__(self, name: str) -> Expr:
        """For a column whose name is not a Python identifier: `col["order date"]`."""
        # **A column's name is text** (round 14): `col[sales]` made a column
        # named after the printed table, and the engine showed it whole.
        if isinstance(name, (list, tuple)) and len(name) > 1 and all(isinstance(each, str) for each in name):
            # pandas' `sales[["jan", "feb"]]` (2026-12-27).
            from .line import asked_behind

            asked = asked_behind()
            if asked in _GOES_ON_WITH_SEVERAL:
                # The engine tells what is made of each of them, or asked of them all.
                return Expr(f"[{', '.join(map(piece, name))}]")
            word = {"sum": "total", "mean": "average", "max": "largest", "min": "smallest", "median": "median",
                    "std": "standard_deviation"}.get(asked)
            one_by_one, named = ", ".join(map(_spelled_name, name)), ", ".join(map(_python_written, name))
            across = f"`{word or 'average'}(where(is_in(name, {named})))`"
            raise GodError(f"`col[...]` takes the name of one column, and this is {len(name)}. " + (
                f"The answer across them on each row is {across}" if word else
                f"Name each one, as in `pick({one_by_one})`. An answer across them on each row takes a `where`, for example {across}"))
        if not isinstance(name, str):
            raise GodError(f"`col[...]` takes a column's name, as text, and this is {handed(name)}")
        return Expr(f"[{piece(name)}]", column=name)

    def __repr__(self) -> str:
        return "col: write col.name for a column"


# What stands behind `col[["q1", "q2"]]` that makes something of each of them.
_GOES_ON_WITH_SEVERAL = frozenset("a sign|isna|isnull|notna|notnull|is_null|is_not_null|fillna|fill_null|abs|round|gt|ge|lt|le|eq|ne|add|sub|mul|div".split("|"))

col = _Columns()


# -- writing a value out -----------------------------------------------------


def _infix(left, word: str, right) -> Expr:
    # **A length of time goes on as the call that made it** (2026-12-27), and the engine says what the grammar has for it:
    # it knows whether the column beside it has a time of day, and what the whole question is.
    left, right = (x if (length := _length(x)) is None else length for x in (left, right))
    # **One column `is` another is remembered as a pair**, because `join` and
    # `matching` need the two names rather than the finished text: a join key is
    # written `by [customer_id] is [id]` with no parentheses, and reading them
    # back out of `"([customer_id] is [id])"` would be parsing this file's own
    # output. Everywhere else the pair is ignored and this is an ordinary
    # condition.
    pair = None
    if (
        word == "is"
        and isinstance(left, Expr)
        and isinstance(right, Expr)
        and left._column is not None
        and right._column is not None
    ):
        pair = (left._column, right._column)
    # **One `==` asks about one value** (2026-12-27): `name == ["q1", "q2"]` was told `is_in(col.name, ...)`.
    if word in ("is", "is not") and isinstance(left, Expr) and isinstance(right, (list, tuple, set, frozenset)) and right:
        from .line import said_of_several

        asked = left._column is None and left._text or None
        # The names of the columns that were written stand in quotes beside `name`.
        told = None if asked == "name" and any(isinstance(v, Expr) for v in right) else said_of_several(right)
        if told is None:
            each = [f'"{v._column}"' if asked == "name" and isinstance(v, Expr) and v._column else _python_written(v) for v in right]
            told = (f"one `{'==' if word == 'is' else '!='}` asks about one value, and this is a list of {len(right)}. Whether a value is one of them is "
                    f"`is_in`: `{'' if word == 'is' else '~'}is_in({_in_python(_bare(left._text)) or 'col.name'}, {', '.join(each)})`")
        raise GodError(told)
    subject = left._column if word == "is" and isinstance(left, Expr) else None
    return Expr(f"({_operand(left)} {word} {_operand(right)})", pair=pair, subject=subject)


def _length(value) -> Expr | None:
    """A length of time as the call that a reader writes for it, `pd.Timedelta(days = 30)`, and None for anything else.

    The unit is the largest that counts it whole. pandas' `DateOffset` and dateutil's `relativedelta` hold months and
    years as well, and one with several of its own at once is none of these. No library is imported: a value names its
    own type. numpy's `NaT` stays as it is, for `_value` to write as missing."""
    home, kind = type(value).__module__.split(".")[0], type(value).__name__
    called = {"timedelta64": "np.timedelta64", "DateOffset": "pd.DateOffset", "Timedelta": "pd.Timedelta"}.get(kind, kind)
    if kind == "timedelta64" and home == "numpy":
        numpy = sys.modules["numpy"]
        if numpy.isnat(value):
            return None
        unit, each = numpy.datetime_data(value)
        count = int(value.astype("int64")) * each
        if unit in ("Y", "M"):
            return Expr(f"{called}({'years' if unit == 'Y' else 'months'} = {count})")
        value = datetime.timedelta(seconds=float(value / numpy.timedelta64(1, "s")))
    if isinstance(value, datetime.timedelta):
        seconds = value.total_seconds()
        unit, size = next((each for each in (("days", 86400), ("hours", 3600), ("minutes", 60)) if seconds % each[1] == 0), ("seconds", 1))
        return Expr(f"{called}({unit} = {round(seconds / size)})")
    if (home, kind) == ("pandas", "DateOffset"):
        times, parts = value.n, dict(value.kwds) or {"days": 1}
    elif (home, kind) == ("dateutil", "relativedelta"):
        times, parts = 1, {unit: getattr(value, unit) for unit in ("years", "months", "days", "hours", "minutes", "seconds")}
    else:
        return None
    parts = {unit: count * times for unit, count in parts.items() if count}
    if set(parts) == {"years", "months"}:
        parts = {"months": parts["years"] * 12 + parts["months"]}
    if len(parts) != 1 or not set(parts) <= {"years", "months", "weeks", "days", "hours", "minutes", "seconds"}:
        return None
    ((unit, count),) = parts.items()
    return Expr(f"{called}({unit} = {round(count)})")


def _is_an_offset(value) -> bool:
    """Whether it is one of pandas' steps along a calendar, `pd.offsets.MonthEnd(1)`."""
    return any(kind.__name__ == "BaseOffset" and kind.__module__.startswith("pandas.") for kind in type(value).__mro__)


def _operand(value) -> str:
    return _grouped(value._text) if isinstance(value, Expr) else _value(value)


def _argument(value) -> str:
    """One argument of a function, as the grammar writes it.

    **Without the pair of parentheses its operator put around it**
    (2026-12-05): `round_below(col.revenue / 7)` was written
    `round_below(([revenue] / 7))`, two pairs where the reader wrote one,
    since the function's own pair already holds the argument whole. R's half
    writes the same sentence."""
    return _bare(value._text) if isinstance(value, Expr) else _value(value)


def _bare(text: str) -> str:
    """`text` without its outer pair of parentheses, where one pair encloses
    the whole of it: `([a] - [b]) / ([c] - [d])` keeps both of its pairs. A
    quantifier keeps its pair, since `any ... as ...` runs on to the end of
    what holds it (`_grouped`). Brackets and text values are read past, as a
    name or a text value may hold a parenthesis."""
    if not (text.startswith("(") and text.endswith(")")):
        return text
    depth, quoted, bracket = 0, False, False
    for k, ch in enumerate(text):
        if quoted:
            quoted = ch != '"'
        elif ch == '"':
            quoted = True
        elif bracket:
            bracket = ch != "]"
        elif ch == "[":
            bracket = True
        elif ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                inner = text[1:-1]
                if k != len(text) - 1 or inner.startswith(("any ", "every ")):
                    return text
                return inner
    return text


def _grouped(text: str) -> str:
    """A quantifier in parentheses, wherever it is a part and not the whole.

    **`any … as …` ends where the sentence ends**, so written bare beside `&`
    it took the `and` into its own test: `where_any(…) & (col.cost > 1)`
    became one quantifier asking both questions, and answered, where R wrote
    the quantifier as a group and the grammar refused it. Only a quantifier's
    text begins with the word `any` or `every`, because a column is in
    brackets and a function ends in `(`. At the head of a `keep` it is the
    whole condition and stays bare, which is the sentence R writes.
    """
    return f"({text})" if text.startswith(("any ", "every ")) else text


def _value(value) -> str:
    """A Python value, as the grammar writes it."""
    if isinstance(value, Expr):
        return value._text

    _refuse_polars(value)
    if isinstance(value, _Marker):
        return value._in_a_value()
    # `bool` before `int`, because in Python a bool **is** an int and the wrong
    # order would write `yes` as `1`. One Python's `is` made of a column is
    # refused here, wherever it was handed (round 22's findings 2 and 3).
    if isinstance(value, bool):
        _refuse_python_is(value)
        return "yes" if value else "no"

    # **Every way a host holds a missing value is `missing`**: `None`, and
    # pandas' own two, `NaN` and `pd.NA`. R's half writes its `NA` and `NaN`
    # the same way, and this refused both of pandas', so one sentence was
    # writable in one language and not the other. Infinity is still refused in
    # both: it is a number the grammar has no digits for, not an absent one.
    if value is None or type(value).__name__ in ("NAType", "NaTType"):
        return "missing"
    if isinstance(value, numbers.Real) and value != value:
        return "missing"
    # numpy's date, read as Python's: its `NaT` is missing too.
    if type(value).__name__ == "datetime64":
        value = _numpy_moment(value)
        if value is None:
            return "missing"

    # **A day Python holds is written as the grammar writes a day**
    # (2026-12-05): `datetime.date(2026, 1, 15)` was refused as a value god
    # could not write, where the grammar has `to_date("2026-01-15")`. A date
    # with a time of day is written with it, in `to_datetime` (2026-12-22).
    # pandas' `Timestamp` is one of those, and its `NaT` is missing above.
    #
    # **pandas' `Timestamp` at midnight, with no time zone, is a day**
    # (2026-12-06). pandas has no value for a day alone, so it hands a reader
    # a `Timestamp` for one: `pd.Timestamp("2026-01-15")`, `pd.to_datetime`
    # of a date, and `df.day.max()` of a column of days were each refused as
    # "a date with a time of day, 2026-01-15 00:00:00". The grammar compares
    # a column of dates and times with `to_date` at midnight, so the answer
    # is pandas' own.
    if _pandas_day(value):
        return f'to_date("{value:%Y-%m-%d}")'
    if isinstance(value, datetime.datetime):
        # **A zone is refused rather than dropped**: a column of times without
        # one would be compared with another moment, and nothing would say so.
        if value.tzinfo is not None:
            raise GodError(
                f"a date and a time in a time zone, {value}, cannot be written into a sentence: the grammar's "
                "times have no zone. god reads a column that has a zone in UTC, so beside one write the value in UTC: "
                "`value.astimezone(datetime.timezone.utc).replace(tzinfo=None)`. Beside a column that has none, write it "
                "on that column's clock"
            )
        if getattr(value, "nanosecond", 0):
            raise GodError(
                f"{value} is finer than a millionth of a second, which is as far as the grammar's times go. "
                'Round it first: `value.round("us")`'
            )
        part = f"{value:%f}".rstrip("0")
        return f'to_datetime("{value:%Y-%m-%d %H:%M:%S}{"." + part if part else ""}")'
    if isinstance(value, datetime.date):
        return f'to_date("{value.isoformat()}")'

    if isinstance(value, str):
        _refuse_written(value)
        # The grammar closes a text value at the first `"` and has no escape, so
        # a value containing one cannot be written at all. Refusing here names
        # the problem; passing it through would end the sentence somewhere the
        # caller did not intend. **The way round is Python's** (2026-12-05):
        # `contains` on the text around the quote was considered and left out,
        # since it answers a comparison alone, and loosely, where this value
        # may be an answer, a filling or a piece of `replace_text`.
        if '"' in value:
            raise GodError(
                "a text value cannot hold a double quote, because the grammar ends a text value at "
                "the first one and has no escape. Replace the double quote in Python before the pipeline"
            )
        return f'"{value}"'

    # **A length of time is refused by name** (2026-12-06), before the
    # numbers: numpy's `timedelta64` counts as a whole number to Python, so
    # `add(x=np.timedelta64(2, "h"))` reached `int()` and was Python's own
    # `TypeError`, and Python's `timedelta` was "god does not know how to
    # write". numpy's `NaT` of one is missing, as its date's is.
    if isinstance(value, datetime.timedelta) or type(value).__name__ in ("timedelta64", "relativedelta") or _is_an_offset(value):
        if type(value).__name__ == "timedelta64" and sys.modules["numpy"].isnat(value):
            return "missing"
        raise GodError(
            f"a length of time, {value}, cannot be written into a sentence: the grammar has no value "
            "for one. A date moved by whole days is `days_after`, and the days between two dates "
            "are `days_between`"
        )

    # `numbers.Real` rather than `int` and `float`, so a numpy scalar is a
    # number too: `sales.revenue.max()` is an `np.int64`, which is not an `int`,
    # and handing one to a pipeline was refused as a value god could not write.
    if isinstance(value, numbers.Real):
        return _number(value)

    if isinstance(value, _Columns):
        raise GodError(f"god writes a value here, and this is {_BARE_COL}")
    # **A column of values is told in the reader's own line** (2026-12-26), as in R:
    # `average(orders.price)` was told only to name the column.
    from .line import said_of_column, said_of_several

    data = data_named(value)
    if data is not None:
        told = (said_of_column(value) or said_of_several(value)) if _column_of_data(value) else None
        raise GodError(told or f"god writes a value here, and this is {data}")
    # **A list is named by its length, never printed** (round 14): every
    # value was written back, one line of 4,937 characters for a thousand.
    if isinstance(value, (list, tuple, set)):
        # Several columns where one belongs go on to the engine, which has the `where` for them (2026-12-27).
        if len(value) > 1 and all(isinstance(each, Expr) and each._column is not None for each in value):
            return f"[{', '.join(piece(each._column) for each in value)}]"
        # `summarize(pages = [col.pages.min(), col.pages.max()])` (2026-12-27).
        if len(value) > 1 and isinstance(value, (list, tuple)) and all(isinstance(each, Expr) for each in value):
            written = [_in_our_words(each) or "..." for each in value]
            named = [re.sub(r"^(\w+)\(col\.(\w+)\)$", r"\1_\2", one) if re.match(r"^\w+\(col\.\w+\)$", one) else f"answer_{k + 1}"
                     for k, one in enumerate(written)]
            raise GodError(f"god makes one column of each value here, and this is a list of {len(value)}. Give each its own name: "
                           + "`" + ", ".join(f"{name} = {one}" for name, one in zip(named, written)) + "`")
        raise GodError(said_of_several(value) or (
            f"god writes one value here, and this is a list of {len(value)}. "
            "To ask whether a column holds one of several values, write `is_in(col.name, ...)`"
        ))
    # pandas' `assign(total=lambda d: d.price * 2)`.
    asked = asked_of_col(value)
    if asked is not None:
        raise GodError("god writes a value here, and this is a function. " + (asked[1] or f"What it works out is written `{asked[0]}`"))
    alone = no_parentheses(value) or _function_alone(value)
    if alone is not None:
        raise GodError(alone)
    written = repr(value)
    if len(written) > 60:
        written = written[:57] + "..."
    raise GodError(
        f"god does not know how to write `{written}` in a pipeline"
    )


def no_parentheses(value) -> "str | None":
    """What `summarize(n = row_count)` is told, a word of god's own that was handed over without being called. None for
    anything else."""
    if not callable(value) or not _of_god(value) or isinstance(value, Expr) or not getattr(value, "__name__", ""):
        return None
    from inspect import signature

    inside = "..." if signature(value).parameters else ""
    what = ", and what it works on goes in its parentheses" if inside else ", so it is written with its parentheses"
    return f"`{value.__name__}` is a function{what}: `{value.__name__}({inside})`"


def _function_alone(value) -> "str | None":
    """What `summarize(avg = np.mean)` is told, a function of numpy's or of Python's that was handed over without being called
    (2026-12-27). The message had its address in memory. None for anything else."""
    if not callable(value) or isinstance(value, (type, Expr)):
        return None
    name = getattr(value, "__name__", None) or ""
    if not name.isidentifier():
        return ("god writes a value here, and this is a function of Python's. What it works out is written in the grammar's words, "
                "as in `col.price * 2`")
    from .engine import ask
    from .run import _binary

    _, said, _ = ask(_binary(), ["--language", "python", "--columns", "price:number"], f"table then add [x] as {name}([price])")
    word = re.search(r"grammar's word for it is (`[^`]+`(?:: `[^`]+`)?)", said)
    told = f"The grammar's word for it is {word.group(1)}" if word else "What it works out is written in the grammar's words, as in `col.price * 2`"
    return f"god writes a value here, and `{name}` is a function. {told}"


def _numpy_moment(value):
    """numpy's `datetime64` as Python's own value: a `datetime.date` where it
    is a day, at midnight or held to the day, a `datetime.datetime` where it
    has a time of day, and None where it is `NaT`. numpy is loaded, since
    the value is numpy's. A moment Python cannot hold, finer than a millionth
    of a second or thousands of years off, stays as it was, and is refused as
    a value god cannot write."""
    numpy = sys.modules["numpy"]
    if numpy.isnat(value):
        return None
    try:
        day = value.astype("datetime64[D]")
        fine = value.astype("datetime64[us]")
        moment = day.item() if day == value else fine.item() if fine == value else value
    except OverflowError:
        moment = _numpy_fine_moment(numpy, value)
    return moment if isinstance(moment, datetime.date) else value


# How many of numpy's three finest units make a second.
_FINER_THAN_NANOSECONDS = {"ps": 10**12, "fs": 10**15, "as": 10**18}


def _numpy_fine_moment(numpy, value):
    """numpy's `datetime64` held to the picosecond or finer, as
    `_numpy_moment` answers.

    **numpy cannot turn one of these into a day**, so `np.datetime64(0,
    "as")` was Python's `OverflowError` about a conversion factor
    (2026-12-06). Such a moment lies within days of 1970, and is counted
    here in Python's whole numbers, which do not overflow: a day where it
    is midnight, and a date and time otherwise."""
    unit, many = numpy.datetime_data(value.dtype)
    per_second = _FINER_THAN_NANOSECONDS.get(unit)
    if per_second is None:
        return value
    seconds, rest = divmod(int(value.astype("int64")) * many, per_second)
    if rest * 10**6 % per_second:
        return value
    moment = datetime.datetime(1970, 1, 1) + datetime.timedelta(
        seconds=seconds, microseconds=rest * 10**6 // per_second
    )
    if not rest and moment.time() == datetime.time():
        return moment.date()
    return moment


def _pandas_day(value) -> bool:
    """Whether this is pandas' `Timestamp` of a day: at midnight, to the
    nanosecond, and with no time zone."""
    kind = type(value)
    return (
        kind.__name__ == "Timestamp"
        and kind.__module__.partition(".")[0] == "pandas"
        and value.tzinfo is None
        and value.time() == datetime.time()
        and not getattr(value, "nanosecond", 0)
    )


def _column_of_data(value) -> bool:
    """Whether this is one column of a table, held as its values: a pandas or
    polars Series, a numpy array. Asked of the object, as `is_frame` asks."""
    return (
        hasattr(value, "dtype")
        and hasattr(value, "__len__")
        and not is_frame(value)
        and not isinstance(value, (str, bytes))
    )


# **`col` alone is named as that** (2026-12-09). Handed where a value or a
# column goes, it was shown by its `repr`, so a reader was told "`col: write
# col.name for a column` is _Columns, not a column name", which is the hint
# and the class of the object, and never the mistake.
_BARE_COL = "`col` alone, with no column named after it. A column is written `col.revenue`"


def handed(value) -> str:
    """What a value is, in a few words and never printed: for a refusal of
    the binding's own, which says what goes there and what it was given.

    **Round 14 found the binding naming what goes there and not what it was
    handed**, in eleven families of refusal, and printing the rest whole: a
    list of a thousand values was one line of 4,937 characters.
    """
    if isinstance(value, _Columns):
        return "`col` alone"
    data = data_named(value)
    if data is not None:
        return data.split(".")[0]
    if isinstance(value, bool):
        return "yes" if value else "no"
    if isinstance(value, (list, tuple, set)):
        return f"a list of {len(value)}"
    if isinstance(value, str):
        shown = value if len(value) <= 40 else value[:37] + "..."
        return f'the text "{shown}"'
    if isinstance(value, numbers.Real):
        return f"the number {value!r}"
    if value is None:
        return "nothing, `None`"
    if isinstance(value, Expr) and (written := _in_python(value._text)) is not None:
        return f"`{written}`"
    return type(value).__name__


def data_named(value):
    """What a value is, said without printing it, when it is data god never
    writes: a whole table, or one column of one. `None` for anything else.

    **`repr` of a table is the table**, so a message holding one arrived with
    the rows in the middle of it: 53 lines of a notebook for a table of fifty
    columns, and the fix named nowhere (round 13). A column is named by its own
    name, which is what the sentence wants in its place.
    """
    if is_frame(value):
        return "a whole table. A column of it is written `col.name`"
    if _column_of_data(value):
        name = getattr(value, "name", None)
        named = _spelled_name(name) if isinstance(name, str) and name else "col.name"
        return f"a whole column of values. Name the column instead: `{named}`"
    return None


def asked_of_col(value, verb: str = "add"):
    """What a function written in place, pandas' `lambda d: d.price * 2`, makes of god's own columns, and None for anything
    else. A `lambda` is one expression, asked once."""
    if getattr(value, "__name__", "") != "<lambda>" or getattr(value.__code__, "co_argcount", 0) != 1:
        return None
    from .each import asked_of

    try:
        # With nothing in reach that could do anything else (2026-12-28).
        made = asked_of(value, col)
    except Exception:  # noqa: BLE001 - only an example is lost
        return None
    return as_a_reader_writes(made, verb) if isinstance(made, Expr) else None


def as_a_reader_writes(made: Expr, verb: str = "add") -> tuple[str, str | None]:
    """An expression in Python's words, and what the engine says of it where one of them is another library's: `lambda d:
    d.price.mean()` was told `col.price.mean()`, which was refused in its turn (2026-12-27).

    The engine tells the whole of a step that is in another library's word, so it is asked in one."""
    told = None if _all_ours(made._text) else _told_by_the_engine(made._text, "filter where" if verb == "keep" else "mutate [x] as")
    told = told and re.sub(r"^The grammar's word for it is `\w+`[.:] ?", "", told)
    # The column is called `x` for this question alone.
    told = told and re.sub(r"`(?:>> )?add\(x = (.*)\)`", r"`\1`", told)
    return _in_python(made._text) or "...", told and re.sub(r"(`[^`]+`)\. The whole of it: \1$", r"\1", told)


def _number(value) -> str:
    """A number, in plain digits and never fewer than it holds.

    Python writes large and small numbers as `1e+05`, and the grammar reads
    digits and at most one point. This wrote ten decimal places, which turned
    `1e-12` into `0.0`.

    A whole number is written whole. Anything else gets fifteen significant
    digits when they read back as the same number, which every decimal a person
    types does, and otherwise the seventeen that reproduce any double: `0.1 +
    0.2` goes out as `0.30000000000000004`. R's twin applies the same rule, so
    the two languages write one sentence.
    """
    if isinstance(value, numbers.Integral):
        return str(int(value))
    value = float(value)
    if value != value or value in (float("inf"), float("-inf")):
        raise GodError(f"god cannot write `{value}` as a number")
    if value == int(value):
        return f"{int(value)}.0"
    short = _decimal(value, 15)
    return short if float(short) == value else _decimal(value, 17)


def _decimal(value: float, digits: int) -> str:
    """`value` in plain digits with `digits` significant figures.

    Built from the correctly rounded `e` format and written out positionally,
    with the same steps as R's twin, so the two write the same digits.
    """
    written = format(Decimal(format(value, f".{digits - 1}e")), "f")
    return written.rstrip("0").rstrip(".") if "." in written else written


def _each(values):
    """The values in a set, in an order that does not change between runs.

    An ordered collection keeps the order it was written in. An unordered one is
    sorted, because Python's per-process hash randomization means a `set` yields
    its members differently on every run, and a pipeline whose text depends on
    which run wrote it is not one pipeline.
    """
    # An expression is one value, though it has an `__iter__`: the one that
    # refuses Python's `sum` (round 18).
    if isinstance(values, (str, bytes, Expr)) or not hasattr(values, "__iter__"):
        return [values]
    if isinstance(values, (list, tuple)):
        return list(values)
    try:
        return sorted(values)
    except TypeError:
        # Values that cannot be ordered against each other. Nothing here can make
        # them deterministic, so say so rather than emit a different sentence
        # each run.
        raise GodError(
            "god cannot put these values in a settled order, and the same "
            "pipeline has to read the same way every time. Write them as a "
            "list: [\"West\", \"East\"]"
        ) from None


def _pipeline(value) -> bool:
    """Whether this is god's own pipeline, which makes a whole table. Asked of
    its class by name, since `verbs` imports this module."""
    kind = type(value)
    return kind.__module__ == "god.verbs" and kind.__name__ == "Pipeline"


# Tables whose rows are not read yet, and each one's own method that reads them.
_NOT_READ = {
    "polars": {"LazyFrame": "collect"},
    "pyarrow": {"Dataset": "to_table", "Scanner": "to_table", "RecordBatchReader": "read_all"},
}


def not_read(table) -> tuple[str, str, str] | None:
    """A table whose rows are not read yet: its library, its kind, and the method
    that reads it. Asked of its class alone. An Arrow reader gives its rows once,
    so a sentence asked twice would find none the second time."""
    library = type(table).__module__.partition(".")[0]
    for kind in type(table).__mro__:
        if method := _NOT_READ.get(library, {}).get(kind.__name__):
            return library, kind.__name__, method
    return None


def is_lazy_frame(table) -> bool:
    return not_read(table) is not None


def is_frame(table) -> bool:
    """Whether this looks like a table.

    Asked of the object rather than of pandas, so a polars frame or anything
    else shaped like a table is not turned away for having the wrong parentage.

    **A Spark frame has no length and cannot be asked for one**, because counting
    its rows is a job rather than an attribute. So the question is whether it can
    say what its columns are, which every table can, and then whether it can be
    measured *or* describe its own types.

    It lives here rather than beside the verbs because two things need it now:
    a verb deciding whether it was handed a table, and a column position saying
    so when it was.
    """
    # **A polars lazy frame is asked nothing** (round 15): its `columns` and
    # `dtypes` resolve the plan, and polars warns that it is expensive, so
    # reading them here showed a reader polars' warnings before god's words.
    # It is a table, refused by the run in god's words.
    if is_lazy_frame(table):
        return True
    if not hasattr(table, "columns"):
        return False
    # **`col` answers every name, `columns` and `dtypes` among them**, so it
    # looked like a table, and in a script that ran `from god import *` a
    # misspelled table was offered "Did you mean `col`?" (round 13).
    if isinstance(getattr(table, "columns", None), Expr):
        return False
    return hasattr(table, "__len__") or hasattr(table, "dtypes")


def piece(name: str) -> str:
    """A name as one piece of a bracket, quoted where a bare piece cannot hold it.

    A bare piece is trimmed, ends at `,` or `]`, and is a quoted name when it
    begins with `"`, so a name that meets any of those is written in quotes:
    `["price (USD, net)"]` (§2.3). The engine's own printer follows the same
    rule, so the two write one sentence.
    """
    if name != name.strip() or any(c in name for c in ",[]") or name.startswith('"'):
        return f'"{name}"'
    return name


class _Marker:
    """What `all_but` and `where` hand a verb: not a value and
    not a column, but a word about the columns, which only some places take.

    **Shown as the reader's own code** (2026-12-06). A message that named
    one where it does not go showed `<god.verbs._AllBut object at 0x...>`,
    which is Python's name for the object and none of the reader's words.
    Each kind writes its own `__repr__`, in the spelling the reader used."""

    __slots__ = ()

    def _in_a_value(self) -> str:
        """The word as the engine reads it where a value belongs, for the ones that it has an answer to."""
        raise GodError(f"god writes a value here, and `{self!r}` is a word about the columns")

    def __getattr__(self, name):
        """`where(kind == "number").mean()` (2026-12-27), a method of the columns that it chooses, which the engine has the word for."""
        if name.startswith("_"):
            raise AttributeError(f"{type(self).__name__!r} object has no attribute {name!r}")
        return getattr(Expr(self._in_a_value()), name)

    def __bool__(self):
        """Python's `and`, `or`, `not` and `if`, as they are told of a column."""
        return bool(Expr(self._in_a_value()))


def _spelled_name(written: str) -> str:
    """A column name as a bracket holds it, `region` or `"price (USD)"`,
    spelled as a reader writes the column: `col.region`."""
    if len(written) >= 2 and written.startswith('"') and written.endswith('"'):
        written = written[1:-1]
    return Expr("", column=written)._spelled("x")[0]


def _refuse_polars(value):
    """**polars' and PySpark's own columns are told god's** (2026-12-22):
    `pl.col("revenue")` was shown by its `repr`, an address in memory, and said
    not to be something god can write."""
    library = {"polars": "polars", "pyspark": "PySpark"}.get((type(value).__module__ or "").split(".")[0])
    if library is None or type(value).__name__ not in ("Expr", "Selector", "Column", "When", "Then", "ChainedWhen", "ChainedThen"):
        return
    named = None
    if library == "polars":
        try:
            named = next(iter(value.meta.root_names()), None)
        except Exception:  # noqa: BLE001 - only an example is lost
            named = None
    whose = "polars'" if library == "polars" else "PySpark's"
    said, step = f"this is {whose} column, which only {library} reads", None
    ours = f"{said}. god's is written `{_spelled_name(named) if named else 'col.revenue'}`"
    if library == "polars":
        from .theirs import with_gods_columns

        try:
            step = with_gods_columns(ours.removeprefix(f"{said}. "))
        except GodError as refusal:
            first = str(refusal).strip().splitlines()[0].removeprefix("illegal: ")
            raise GodError(f"{ours}. {first[:1].upper()}{first[1:]}") from None
    raise GodError(f"{said}. {step}" if step else ours)


def name_of(value, where: str) -> str:
    """The column a name-taking position was given, spelled for a bracket.

    `pick`, `by` and `sort` take columns rather than values, so being handed an
    expression is a mistake worth naming at the point it is made rather than
    letting it arrive at the grammar as something stranger.
    """
    if isinstance(value, Expr) and value._column is not None:
        return piece(value._column)
    if isinstance(value, str):
        return piece(value)
    # **What it was handed is named rather than printed**, and the case that
    # forced this is a whole table: `repr` of a DataFrame is the frame, so the
    # message arrived with rows and columns in the middle of it and the reader
    # had to find the sentence around them. Every verb that takes columns could
    # produce it.
    if isinstance(value, _Columns):
        raise GodError(f"`{where}` names a column, and this is {_BARE_COL}")
    data = data_named(value)
    if data is not None:
        from .line import said_of_column

        told = said_of_column(value, where) if _column_of_data(value) else None
        raise GodError(told or f"`{where}` names a column, and this is {data}")
    if isinstance(value, (list, tuple, set)):
        # Every list of columns has gone to the engine by now (2026-12-27), and one column goes in here.
        if not value:
            raise GodError(f"`{where}` needs the name of a column, and this is a list with nothing in it")
        names = [_spelled_name(v) if isinstance(v, str) else _in_python(v._text) if isinstance(v, Expr) else "" for v in value]
        shown = f"{where}={names[0]}" if where in ("name", "value") else f"`{names[0]}`"
        one = f", with no list around it: {shown}" if len(names) == 1 and names[0] else ""
        raise GodError(f"`{where}` takes one column{one or f', and this is a list of {len(names)}'}")
    if isinstance(value, Expr):
        if value._text in ("name", "kind", "value"):
            # A reader whose table has a column of that name (2026-12-27) was told that `name` is a computed value.
            raise GodError(f"`{where}` names a column, and `{value._text}` alone is a word that goes inside `where`. "
                           f"A column that is called {value._text} is written `col.{value._text}`")
        raise GodError(
            f"`{where}` names a column, and {_as_the_reader_wrote(value)} is a computed value. "
            f"Make it a column first with `add`, then name it here"
        )
    _refuse_polars(value)
    # **A pipeline is named, never shown** (2026-12-06): its `repr` runs the
    # query, so `sort(sales >> take(1))` ran a pipeline to print its rows into
    # the message, and `sort(take(1))` said "`god verb: take` is _Verb".
    kind = type(value)
    if kind.__module__ == "god.verbs" and kind.__name__ == "Pipeline":
        raise GodError(
            f"`{where}` names a column, and this is a pipeline, which makes a whole table. "
            f"A column is written `col.region`"
        )
    if kind.__module__ == "god.verbs" and kind.__name__ == "_Verb":
        raise GodError(
            f"`{where}` names a column, and this is the verb `{value._name}`, a step of a pipeline. "
            f"A step goes after `>>`, and a column is written `col.region`"
        )
    # Anything else is small enough to show, and shown with its kind, because
    # `3.14` alone does not say why it is wrong. A word about the columns is
    # shown as the reader wrote it, which says what it is without its kind.
    written = repr(value)
    if len(written) > 60:
        written = written[:57] + "..."
    # **No step does it for a `where` here** (2026-12-27), and the message says where one goes.
    if kind.__module__ == "god.verbs" and kind.__name__ == "_Where":
        raise GodError(
            f"`{where}` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, "
            "`summarize`, `keep`, `rename` and `lengthen`"
        )
    if isinstance(value, _Marker):
        raise GodError(f"`{where}` names a column, and `{written}` is not a column name")
    raise GodError(
        f"`{where}` names a column, and `{written}` is "
        f"{type(value).__name__}, not a column name"
    )
