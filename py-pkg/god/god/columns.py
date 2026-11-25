"""How Python names a column, and what you can say about one.

**This is the Python half of the one piece of real logic that lives in a host.**
Its opposite number is the R translator, and the two exist to do the same job by
different means: turn what someone wrote in their own language into the grammar's
own text.

The means differ because the languages do. R captures an expression without
evaluating it and reads its syntax tree, so `total` and `descending` there are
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

import keyword
import numbers
from decimal import Decimal

__all__ = ["col", "Expr"]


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

    __slots__ = ("_text", "_negation", "_column", "_brings", "_pair")

    def __init__(
        self,
        text: str,
        negation: str | None = None,
        column: str | None = None,
        brings=None,
        pair=None,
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

    def __str__(self) -> str:
        return self._text

    def __repr__(self) -> str:
        return f"god expression: {self._text}"

    def __bool__(self):
        # A condition is a column expression, not a yes or no, so Python's
        # `and`, `or`, `in` and `if` have nothing true or false to read here.
        # Refusing beats the alternative: an object is truthy by default, so
        # every one of those would quietly answer yes.
        from .run import GodError

        raise GodError(
            "this is a column expression, not a yes or no. Combine conditions "
            "with `&`, `|` and `~`, and hand the whole expression to a verb"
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

    # -- the three text tests ------------------------------------------------
    #
    # Methods, for the same reason `is_in` and `is_missing` are: these sit
    # between their operands in the grammar, and Python has no way to add an
    # infix word. The subject is written either way, which is the point.

    def starts(self, value):
        """`col.product.starts("W")`, or `name.starts("q")` for a column's name."""
        return Expr(f"({self._text} starts {_value(value)})")

    def ends(self, value):
        """`col.file.ends(".csv")`, or `name.ends("_id")` for a column's name."""
        return Expr(f"({self._text} ends {_value(value)})")

    def contains(self, value):
        """`col.note.contains("urgent")`, or `name.contains("rev")` for a name."""
        return Expr(f"({self._text} contains {_value(value)})")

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
        return Expr(f"absolute({self._text})")

    def __pow__(self, exponent):
        """``col.n ** 2`` is god's ``power(col.n, 2)``."""
        return Expr(f"power({self._text}, {_value(exponent)})")

    def __round__(self, places=None):
        # Not taken as `round_to`: Python's `round` takes a half to the even
        # neighbour, so reading it as god's word would answer 3 where the
        # reader's own `round(2.5)` answers 2. Without this, the reader met
        # `type Expr doesn't define __round__ method`.
        #
        # **The example is the reader's own call** (round 18's staging): it
        # named `col.price`, a column the reader may not have, and two places
        # where they asked for one. `round(x)` is to a whole number, so 0.
        if self._column is None:
            subject = "..."
        elif self._column.isidentifier() and not keyword.iskeyword(self._column):
            subject = f"col.{self._column}"
        else:
            subject = f"col[{self._column!r}]"
        if places is None:
            places = 0
        elif isinstance(places, bool) or not isinstance(places, int):
            places = 2
        where = "" if self._column is not None else ", with what you handed `round` where the dots are"
        raise GodError(
            "god's word for rounding is `round_to`, which takes a half away from zero, where "
            f"Python's own `round` takes it to the even neighbour: `round_to({subject}, {places})`{where}"
        )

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

    def __array_ufunc__(self, ufunc, method, *inputs, **kwargs):
        if method != "__call__" or "out" in kwargs:
            return NotImplemented
        name = ufunc.__name__
        # numpy hands an operator between its own value and a column here
        # too, `np.float64(2.5) * col.x` or a threshold from `.mean()`, so
        # those go to the column's own operator, as they did before numpy
        # had a way in. A comparison arrives with numpy's number made an array
        # of no dimensions, which is one number, not a column of data.
        inputs = tuple(
            x.item() if not isinstance(x, Expr) and getattr(x, "ndim", None) == 0 and hasattr(x, "item") else x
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
            return Expr(f"{_NUMPY_READ[name]}({_value(inputs[0])})")
        if name == "negative" and len(inputs) == 1:
            return -inputs[0]
        if name == "power" and len(inputs) == 2:
            return Expr(f"power({_value(inputs[0])}, {_value(inputs[1])})")
        return _numpy_named(name, inputs)

    def __array_function__(self, func, types, args, kwargs):
        # `np.round(col.x, decimals=2)` names its places; nothing else numpy
        # takes by name changes what god's word would be told.
        given = list(args)
        if "decimals" in kwargs:
            given.append(kwargs["decimals"])
        return _numpy_named(func.__name__, given)

    def __iter__(self):
        subject, where = self._spelled("the column")
        raise GodError(
            "a column is not a list of values in Python, so `sum`, `max`, `min` and a loop "
            "have nothing to read. The grammar's words work on the whole column: "
            f"`total({subject})`, `largest({subject})` or `smallest({subject})`{where}"
        )

    def __contains__(self, value):
        # Without this, Python's `in` would look for `__iter__` and be told
        # about `sum`.
        subject, where = self._spelled("the column")
        raise GodError(
            "Python's `in` asks one yes or no of the whole column, and a column has one on "
            f"every row. Ask it of each row: `{subject}.is_in([...])` for one of several values, "
            f"or `{subject}.contains(...)` for a piece of text{where}"
        )

    def __len__(self):
        subject, where = self._spelled("a column of text")
        raise GodError(
            "a column is not a list of values in Python, so `len` has nothing to count. "
            f"The grammar counts the rows with `row_count()`, and each text's characters with "
            f"`characters({subject})`{where}"
        )

    def __float__(self):
        subject, where = self._spelled("the column")
        raise GodError(
            "a column is not one number in Python, so `float` and `math` have nothing to read. "
            f"The grammar's words work on every row: `to_number({subject})`, "
            f"`square_root({subject})` or `log({subject})`{where}"
        )

    def _spelled(self, what: str):
        """This expression as a reader would write it, for an example, and
        what to say where it is not one column."""
        if self._column is None:
            return "...", f", with {what} where the dots are"
        if self._column.isidentifier() and not keyword.iskeyword(self._column):
            return f"col.{self._column}", ""
        return f"col[{self._column!r}]", ""

    # -- the two the grammar spells with words -------------------------------

    def is_in(self, values):
        """`[region] in {"West", "East"}`.

        Python's `in` cannot be reached: it calls `__contains__` on the thing on
        the right and coerces the answer to a bool, so an expression object never
        sees it. A method is the only route, and `{ }` around the values is a set
        literal in Python as well as in the grammar, so the two lines look alike.

        **A set is sorted before it is written, and it has to be.** Python
        randomizes string hashing per process, so iterating the same set literal
        gives a different order on every run. Written out as they came, the same
        pipeline would emit different text each time it was executed, which
        breaks the one promise this project makes. A list or a tuple keeps the
        order it was written in, because that order was chosen by a person.
        """
        items = ", ".join(_value(v) for v in _each(values))
        if not items:
            raise GodError("a set needs at least one value")
        return Expr(
            f"({self._text} in {{{items}}})",
            negation=f"({self._text} not in {{{items}}})",
        )

    def is_missing(self):
        """`[cost] is missing`, and `~col.cost.is_missing()` for the other way."""
        return Expr(
            f"({self._text} is missing)",
            negation=f"({self._text} is not missing)",
        )

    # An expression is not a value, so it has no meaningful hash. Defining
    # `__eq__` already removed the inherited one; saying so here is for the
    # reader rather than for Python.
    __hash__ = None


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
}

# numpy's four that mean what a word of the grammar means, read as that word,
# as R reads its own `abs()`, `sqrt()` and `log()`. `power` is read in its
# own arm, since it takes two.
_NUMPY_READ = {"absolute": "absolute", "sqrt": "square_root", "log": "log"}


def _numpy_named(name: str, args) -> Expr:
    """A numpy function the grammar does not read, written under numpy's own
    name, so the engine refuses it at the reader's line and tells the word:
    `np.mean([revenue])` is told `average([revenue])`."""
    return Expr(f"np.{name}({', '.join(_value(a) for a in args)})")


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
            raise refusal.with_traceback(None) from None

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
        if not isinstance(name, str):
            raise GodError(f"`col[...]` takes a column's name, as text, and this is {handed(name)}")
        return Expr(f"[{piece(name)}]", column=name)

    def __repr__(self) -> str:
        return "col: write col.name for a column"


col = _Columns()


# -- writing a value out -----------------------------------------------------


def _infix(left, word: str, right) -> Expr:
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
    return Expr(f"({_operand(left)} {word} {_operand(right)})", pair=pair)


def _operand(value) -> str:
    return _grouped(value._text) if isinstance(value, Expr) else _value(value)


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

    # `bool` before `int`, because in Python a bool **is** an int and the wrong
    # order would write `yes` as `1`.
    if isinstance(value, bool):
        return "yes" if value else "no"

    # **Every way a host holds a missing value is `missing`**: `None`, and
    # pandas' own two, `NaN` and `pd.NA`. R's half writes its `NA` and `NaN`
    # the same way, and this refused both of pandas', so one sentence was
    # writable in one language and not the other. Infinity is still refused in
    # both: it is a number the grammar has no digits for, not an absent one.
    if value is None or type(value).__name__ == "NAType":
        return "missing"
    if isinstance(value, numbers.Real) and value != value:
        return "missing"

    if isinstance(value, str):
        # The grammar closes a text value at the first `"` and has no escape, so
        # a value containing one cannot be written at all. Refusing here names
        # the problem; passing it through would end the sentence somewhere the
        # caller did not intend.
        if '"' in value:
            raise GodError(
                "god cannot yet write a text value containing a double quote, "
                "and will not guess where it ends"
            )
        return f'"{value}"'

    # `numbers.Real` rather than `int` and `float`, so a numpy scalar is a
    # number too: `sales.revenue.max()` is an `np.int64`, which is not an `int`,
    # and handing one to a pipeline was refused as a value god could not write.
    if isinstance(value, numbers.Real):
        return _number(value)

    data = data_named(value)
    if data is not None:
        raise GodError(f"god writes a value here, and this is {data}")
    # **A list is named by its length, never printed** (round 14): every
    # value was written back, one line of 4,937 characters for a thousand.
    if isinstance(value, (list, tuple, set)):
        raise GodError(
            f"god writes one value here, and this is a list of {len(value)}. "
            "To ask whether a column holds one of several values, write `col.name.is_in([...])`"
        )
    written = repr(value)
    if len(written) > 60:
        written = written[:57] + "..."
    raise GodError(
        f"god does not know how to write `{written}` in a pipeline"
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


def handed(value) -> str:
    """What a value is, in a few words and never printed: for a refusal of
    the binding's own, which says what goes there and what it was given.

    **Round 14 found the binding naming what goes there and not what it was
    handed**, in eleven families of refusal, and printing the rest whole: a
    list of a thousand values was one line of 4,937 characters.
    """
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
        if isinstance(name, str) and name.isidentifier():
            return f"a column of a table, as its values. Name the column instead: `col.{name}`"
        if isinstance(name, str) and name:
            return f"a column of a table, as its values. Name the column instead: `col[{name!r}]`"
        return "a column of a table, as its values. Name the column instead: `col.name`"
    return None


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


def is_lazy_frame(table) -> bool:
    """Whether this is a polars lazy frame, asked of its class alone."""
    kind = type(table)
    return kind.__name__ == "LazyFrame" and kind.__module__.split(".")[0] == "polars"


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
    data = data_named(value)
    if data is not None:
        raise GodError(f"`{where}` names a column, and this is {data}")
    if isinstance(value, (list, tuple, set)):
        raise GodError(
            f"`{where}` takes its columns one at a time rather than in a list: "
            f"`{where}(col.a, col.b)`"
        )
    if isinstance(value, Expr):
        raise GodError(
            f"`{where}` names a column, and `{value._text}` is a computed value. "
            f"Make it a column first with `add`, then name it here"
        )
    # Anything else is small enough to show, and shown with its kind, because
    # `3.14` alone does not say why it is wrong.
    written = repr(value)
    if len(written) > 60:
        written = written[:57] + "..."
    raise GodError(
        f"`{where}` names a column, and `{written}` is "
        f"{type(value).__name__}, not a column name"
    )
