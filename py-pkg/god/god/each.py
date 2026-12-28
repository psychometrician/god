"""A function of the reader's own, as the value that it makes of a column.

god runs no function on each row, so ``.apply(lambda p: "long" if p > 300 else "short")`` is refused. To say the same in the
grammar's words, the function is read here: it is worked with a stand-in for the value, once for each way through it, and what comes
out is ``when(col.pages > 300, "long", otherwise = "short")``.

**Nothing of the reader's is run that could do anything else.** The function sees the stand-in, plain values, and the few functions
below. A name that is not one of these, a loop, a ``try`` or a question of another kind ends the reading, and the message has general
words then."""

from __future__ import annotations

import dis
import re
import types

from .columns import Expr, GodError, _argument, _bare, _carried, _each, _of_god, _value

# How often a function is worked, at the most, and how many questions one way through it may ask.
_TURNS, _QUESTIONS = 60, 12


class _Unsaid(BaseException):
    """The function does something that no line is made of."""


class _Asks(BaseException):
    """The function asks a question that this way through it has no answer for yet."""


class _Way:
    """One way through a function: the answers to its questions, one after another, and the texts that it puts together."""

    def __init__(self, answers: tuple[bool, ...]):
        self.answers, self.asked, self.formatted = answers, 0, []

    def answer(self, question) -> bool:
        if self.asked >= len(self.answers):
            raise _Asks(question)
        self.asked += 1
        return self.answers[self.asked - 1]


# Python's own methods of a text, and what a date is asked, under the names that the engine reads.
_OF_A_TEXT = frozenset("upper lower strip lstrip rstrip split replace startswith endswith title capitalize zfill removeprefix "
                       "removesuffix isdigit isnumeric isdecimal count".split())
_OF_A_DATE = frozenset("weekday isoweekday strftime date day_name month_name total_seconds".split())
_PART_OF_A_DATE = frozenset("year month day hour minute second quarter days dayofweek dayofyear".split())


class _Each(Expr):
    """The value of a row, or what the function has made of it so far."""

    __slots__ = ("_way", "_asks", "_equal", "_same")

    def __init__(self, text: str, way: _Way, asks: bool = False, negation: str | None = None, column: str | None = None, equal=None):
        super().__init__(text, negation=negation, column=column)
        self._way, self._asks, self._equal, self._same = way, asks, equal, None

    def _put(self, text: str) -> _Each:
        return _Each(text, self._way)

    def __bool__(self):
        if not self._asks:
            raise _Unsaid
        # `t != "Emma"` is yes to Python where there is no `t`, and nothing here, so the other question is the one that is asked.
        return not self._way.answer(self._same) if self._same is not None else self._way.answer(self)

    def __hash__(self):
        raise _Unsaid

    def __iter__(self):
        raise _Unsaid

    def __len__(self):
        raise _Unsaid

    def __float__(self):
        raise _Unsaid

    __int__ = __index__ = __float__

    def __contains__(self, piece):
        # Python makes a yes or no of this, so the question is asked here.
        return bool(_Each(f"({_bare(self._text)} contains {_value(piece)})", self._way, True))

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        if name in _PART_OF_A_DATE:
            return self._put(f".dt.{name}({_bare(self._text)})")
        kind = "str" if name in _OF_A_TEXT else "dt" if name in _OF_A_DATE else None
        if kind is None:
            raise _Unsaid

        def method(*args, **kwargs):
            if kwargs:
                raise _Unsaid
            given = [_bare(self._text), *map(_carried, args)]
            if name == "replace":
                given.append("regex = no")
            made = self._put(f".{kind}.{name}({', '.join(given)})")
            made._asks = name in ("startswith", "endswith", "isdigit", "isnumeric", "isdecimal")
            return made

        return method

    def __getitem__(self, key):
        if isinstance(key, slice):
            if key.step is not None:
                raise _Unsaid
            return self._put(f".str.slice({', '.join([_bare(self._text), _carried(key.start), _carried(key.stop)])})")
        if isinstance(key, bool) or not isinstance(key, int):
            raise _Unsaid
        return self._put(f".str.get({_bare(self._text)}, {key})")

    def __format__(self, how):
        # The text that Python makes holds the place of the value, and is taken apart afterwards.
        self._way.formatted.append((self, how))
        return f"\x02{len(self._way.formatted) - 1}\x03"

    def __str__(self):
        return format(self, "")


def _kept(name: str, asks: bool):
    """An operator of a column's, whose answer goes on as the function's own value."""
    plain = getattr(Expr, name)

    def method(self, *others):
        # `x == x` is no for a missing value, and `x != x` is how a reader asks for one.
        if name in ("__eq__", "__ne__") and isinstance(others[0], _Each) and others[0]._text == self._text:
            return _there(self) if name == "__eq__" else _missing(self)
        # Python's `+` puts texts together, and the grammar's adds numbers.
        if name in ("__add__", "__radd__") and isinstance(others[0], str):
            return self._put(f"glue({', '.join([_bare(self._text), _value(others[0])][:: 1 if name == '__add__' else -1])})")
        made = plain(self, *others)
        if not isinstance(made, Expr):
            return made
        equal = (self._text, _value(others[0])) if name == "__eq__" and not isinstance(others[0], Expr) else None
        new = type(self)(made._text, self._way, asks, made._negation, made._column, equal)
        if name == "__ne__":
            new._same = self == others[0]
        return new

    method.__name__ = name
    return method


for _name in ("add", "radd", "sub", "rsub", "mul", "rmul", "truediv", "rtruediv", "mod", "rmod", "floordiv", "rfloordiv", "pow", "rpow",
              "neg", "pos", "abs", "round", "floor", "ceil", "trunc"):
    if hasattr(Expr, f"__{_name}__"):
        setattr(_Each, f"__{_name}__", _kept(f"__{_name}__", False))
for _name in ("eq", "ne", "lt", "le", "gt", "ge", "and", "rand", "or", "ror", "invert"):
    setattr(_Each, f"__{_name}__", _kept(f"__{_name}__", True))


class _EachRow:
    """A row of the table, `d` in `lambda d: d.price * d["quantity"]`, whose parts are its columns."""

    def __init__(self, way: _Way):
        self._way = way

    def __getitem__(self, name):
        from .columns import piece

        if not isinstance(name, str):
            raise _Unsaid
        return _Each(f"[{piece(name)}]", self._way, column=name)

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        return self[name]


# What pandas answers of a whole column, which is what `.agg`, `.transform` and `.pipe` hand to a function.
_OF_ALL = frozenset("mean sum min max median std count nunique first last quantile cumsum shift diff rank abs round fillna size".split())


class _All(_Each):
    """The whole column, `s` in `.transform(lambda s: s - s.mean())`."""

    __slots__ = ()

    def _put(self, text: str) -> _All:
        return _All(text, self._way)

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        if name == "values":
            return _Values(self)
        if name == "dropna":
            return lambda: _Filled(self)
        if name == "is_unique":
            # One yes or no of the whole column. It was read as a question of each row, which kept the rows of a kind that is there once.
            asked = self._put(f".is_unique({_bare(self._text)})")
            asked._asks = True
            return asked.all()
        if name in ("unique", "tolist", "to_list"):
            return lambda: _Values(self)
        if name == "str":
            return _TextsOf(self)
        if name not in _OF_ALL and name not in _ASKS_OF_ALL:
            raise _Unsaid

        def method(*args, **kwargs):
            if name == "isin":
                args = tuple(args[0]) if len(args) == 1 and isinstance(args[0], (list, tuple, set, frozenset)) else _unsaid()
            given = [_bare(self._text), *map(_carried, args), *(f"{word} = {_carried(value)}" for word, value in kwargs.items())]
            made = self._put(f".{name}({', '.join(given)})")
            made._asks = name in _ASKS_OF_ALL
            return made

        return method

    def __getitem__(self, key):
        raise _Unsaid

    # pandas asks the index here, and `.values` asks the values.
    def __contains__(self, piece):
        raise _Unsaid


# What asks something of each value, and of all the answers (2026-12-28): `(g.sky == "fog").any() and g.rain.notna().all()`.
_ASKS_OF_ALL = frozenset("any all isna isnull notna notnull isin eq ne gt ge lt le between".split())


class _TextsOf:
    """What pandas asks of each text of a column, `g.sky.str.startswith("f")`."""

    def __init__(self, of: _All):
        self._of = of

    def __getattr__(self, name):
        if name not in ("contains", "startswith", "endswith", "lower", "upper", "strip", "len"):
            raise _Unsaid

        def method(*args, **kwargs):
            given = [_bare(self._of._text), *map(_carried, args), *(f"{word} = {_carried(value)}" for word, value in kwargs.items())]
            made = self._of._put(f".str.{name}({', '.join(given)})")
            made._asks = name in ("contains", "startswith", "endswith")
            return made

        return method


class _Values:
    """The values of a column in a group, `"fog" in g.sky.values`, `g.sky.unique()` or `set(g.sky)`, which is whether any row has it."""

    def __init__(self, of: _All):
        self._of = of

    def __contains__(self, value):
        return bool((self._of == value).any())

    # `{"fog", "clear"} <= set(g.sky)`, and `set(g.sky) <= {"fog", "clear"}`.
    def __ge__(self, values):
        return all(value in self for value in sorted(values, key=repr))

    def __le__(self, values):
        return bool(self._of.isin(sorted(values, key=repr)).all())


class _Filled:
    """`g.price.dropna()`, whose length is how many prices there are. What else is asked of it is read in another place."""

    def __init__(self, of: _All):
        self._of = of

    def _count(self) -> _All:
        return self._of._put(f"total(to_number({_bare(self._of._text)} is not missing))")

    def __getattr__(self, name):
        if name == "size":
            return self._count()
        if name == "shape":
            return (self._count(),)
        raise _Unsaid


class _EachGroup(_EachRow):
    """The rows of a group, `g` in `.filter(lambda g: g.price.sum() > 20)`, whose parts are whole columns."""

    def __getitem__(self, name):
        from .columns import piece

        if not isinstance(name, str):
            raise _Unsaid
        return _All(f"[{piece(name)}]", self._way, column=name)

    @property
    def shape(self):
        # `g.shape[0] > 2` is `len(g) > 2`.
        return (_All("row_count()", self._way),)


class _Held:
    """A dictionary of the reader's own, asked by the value: `rates[s]` and `rates.get(s, 0)` are a `look_up`."""

    def __init__(self, values: dict):
        self._values = values

    def _asked(self, key, otherwise):
        from .verbs import look_up

        if not isinstance(key, _Each):
            raise _Unsaid
        return key._put(look_up(Expr(key._text, column=key._column), *(each for pair in self._values.items() for each in pair), otherwise=otherwise)._text)

    def __getitem__(self, key):
        return self._asked(key, None) if isinstance(key, _Each) else self._values[key]

    def get(self, key, otherwise=None):
        return self._asked(key, otherwise) if isinstance(key, _Each) else self._values.get(key, otherwise)

    def __contains__(self, key):
        return key in tuple(self._values)


def _of_a_value(plain, of):
    """A function of Python's own that answers for the stand-in, and is itself for any other value."""
    return lambda *args, **kwargs: of(args[0], *args[1:]) if args and isinstance(args[0], _Each) and not kwargs else plain(*args, **kwargs)


def _missing(value) -> _Each:
    return _Each(f"({_bare(value._text)} is missing)", value._way, True, negation=f"({_bare(value._text)} is not missing)")


def _there(value) -> _Each:
    return _Each(f"({_bare(value._text)} is not missing)", value._way, True, negation=f"({_bare(value._text)} is missing)")


_OWN = {
    "set": lambda *x: _Values(x[0]) if x and isinstance(x[0], _All) else set(*x),
    "len": lambda x: x._count() if isinstance(x, _Filled) else _All("row_count()", x._way) if isinstance(x, (_All, _EachGroup)) else
                     x._put(f".str.len({_bare(x._text)})") if isinstance(x, _Each) else len(x),
    "str": _of_a_value(str, lambda x: x._put(f".astype({_bare(x._text)}, \"str\")")),
    "int": _of_a_value(int, lambda x: x._put(f".astype({_bare(x._text)}, \"int\")")),
    "float": _of_a_value(float, lambda x: x._put(f".astype({_bare(x._text)}, \"float\")")),
    "round": round, "abs": abs, "min": min, "max": max, "bool": bool,
    # Python's own words for the questions of a whole column.
    "any": lambda x: x.any() if isinstance(x, _All) else any(x),
    "all": lambda x: x.all() if isinstance(x, _All) else all(x),
}


def _asks_missing(plain=None):
    return lambda value: _missing(value) if isinstance(value, _Each) else value != value or value is None


_MODULES = {
    "math": types.SimpleNamespace(isnan=_asks_missing()),
    "numpy": types.SimpleNamespace(isnan=_asks_missing(), nan=float("nan")),
    "pandas": types.SimpleNamespace(isna=_asks_missing(), isnull=_asks_missing(), NA=None, NaT=None,
                                    notna=lambda value: _there(value) if isinstance(value, _Each) else value == value and value is not None),
}
for _name in ("sqrt", "log", "log10", "log2", "exp", "floor", "ceil"):
    for _of in ("math", "numpy"):
        setattr(_MODULES[_of], _name, lambda x, _name=_name: x._put(f"np.{_name}({_argument(x)})") if isinstance(x, _Each) else _unsaid())
_MODULES["pandas"].notnull = _MODULES["pandas"].notna
for _name in ("mean", "sum", "min", "max", "median", "std"):
    setattr(_MODULES["numpy"], _name, lambda x, _name=_name: x._put(f"np.{_name}({_argument(x)})") if isinstance(x, _All) else _unsaid())


def _unsaid(*_):
    raise _Unsaid


def _seen(value, deep: int = 0):
    """What the function sees of a value that stands outside it: a plain one, a list of those, a word of god's, or a helper of the
    reader's own, which is read as the function is."""
    if value is None or isinstance(value, (bool, int, float, str)):
        return value
    if isinstance(value, (list, tuple, set, frozenset)) and len(value) <= _QUESTIONS and all(isinstance(each, (bool, int, float, str)) for each in value):
        return tuple(_each(value))
    if isinstance(value, dict) and 0 < len(value) <= _QUESTIONS and all(
            isinstance(key, (str, int, float)) and isinstance(each, (bool, int, float, str)) for key, each in value.items()):
        return _Held(value)
    if isinstance(value, types.ModuleType) and value.__name__ in _MODULES:
        return _MODULES[value.__name__]
    if isinstance(value, types.FunctionType):
        return value if _of_god(value) else _read_again(value, deep + 1)
    raise _Unsaid


# What a function may ask of these, where it is asked of whole columns. None of them reads or writes a file.
_ASKED_OF = {
    "math": frozenset("sqrt log log10 log2 exp floor ceil isnan nan inf pi".split()),
    "numpy": frozenset("where select sqrt log log10 log2 log1p exp floor ceil trunc round abs sign power mod maximum minimum fmax fmin isnan isin nan "
                       "inf mean sum min max std var median percentile quantile clip nanmean nansum nanmin nanmax cumsum diff char pi".split()),
    "pandas": frozenset("isna isnull notna notnull to_datetime to_numeric Timedelta Timestamp DateOffset cut qcut NA NaT".split()),
    "datetime": frozenset("timedelta date datetime".split()),
}


class _Library:
    """A library as such a function sees it: the names above, and no others."""

    def __init__(self, module):
        self._module = module

    def __getattr__(self, name):
        if name.startswith("__") or name not in _ASKED_OF[self._module.__name__]:
            raise _Unsaid
        return getattr(self._module, name)


def _seen_by_columns(value, deep: int = 0):
    """What a function sees of a value outside it where it is asked of whole columns, as `_seen` is for one that is asked of a value."""
    if isinstance(value, types.ModuleType) and value.__name__ in _ASKED_OF:
        return _Library(value)
    if isinstance(value, types.FunctionType):
        return value if _of_god(value) else _read_again(value, deep + 1, _seen_by_columns)
    kind = type(value) if not isinstance(value, type) else value
    if isinstance(value, Expr) or value is None or (kind.__module__ or "").partition(".")[0] in ("datetime", "pandas") and kind.__name__ in (
            "date", "datetime", "timedelta", "Timestamp", "Timedelta", "DateOffset"):
        return value
    plain = (bool, int, float, str)
    if isinstance(value, plain):
        return value
    if isinstance(value, (list, tuple, set, frozenset)) and all(isinstance(each, plain) for each in value):
        # One of its own, because a function may put something into the reader's.
        return list(value) if isinstance(value, list) else tuple(value) if isinstance(value, tuple) else set(value)
    if isinstance(value, dict) and all(isinstance(each, plain) for pair in value.items() for each in pair):
        return dict(value)
    # `np.where` by its own name, `from numpy import where`.
    module = (getattr(value, "__module__", None) or type(value).__module__ or "").partition(".")[0]
    if getattr(value, "__name__", "") in _ASKED_OF.get(module, ()):
        return value
    raise _Unsaid


def asked_of(function, what):
    """What a function of the reader's makes of a column, or of all the columns: `lambda d: np.where(d.price > 5, "a", "b")` of `col`.

    **It is asked with nothing in reach that could do anything else** (2026-12-27). It was called as it stood, once, so
    `west.assign(z = f)` ran whatever `f` does, and wrote its file. `None` where it cannot be asked so, and the words are general then."""
    try:
        if isinstance(function, types.FunctionType) and not _of_god(function):
            return _read_again(function, 0, _seen_by_columns)(what)
        return _seen_by_columns(function)(what)
    except _Unsaid:
        return None


def _read_again(function, deep: int = 0, seen_as=None) -> types.FunctionType:
    """The same function with nothing in reach but the stand-in's own words and plain values. `seen_as` says what it sees of a value
    that stands outside it."""
    _seen = seen_as or globals()["_seen"]
    code = function.__code__
    steps = list(dis.get_instructions(code))
    # A loop, a `try`, a function inside it and a question about `None` itself have no line. A function that is asked of whole columns may
    # hold another, which has no more in reach than it has.
    not_read = _NOT_READ if seen_as is None else _NOT_READ - {"MAKE_FUNCTION", "IS_OP"}
    if deep > 2 or getattr(code, "co_exceptiontable", b"") or any(
            "BACKWARD" in step.opname or step.opname.endswith(("IF_NONE", "IF_NOT_NONE")) or step.opname in not_read for step in steps):
        raise _Unsaid
    seen = {"__builtins__": {}} if seen_as is None else {"__builtins__": {}, "__name__": function.__globals__.get("__name__")}
    # A name that is read, and not the name of a method: `t.lower()` beside god's own `lower`.
    for name in {step.argval for step in steps if step.opname in ("LOAD_GLOBAL", "LOAD_NAME")}:
        if name in function.__globals__:
            seen[name] = _seen(function.__globals__[name], deep)
        elif name in _OWN:
            seen[name] = _OWN[name]
        else:
            raise _Unsaid
    # `p in {"a", "b"}` asks a set for a value's hash, and a list asks whether each is it.
    code = code.replace(co_consts=tuple(tuple(_each(each)) if isinstance(each, frozenset) else each for each in code.co_consts))
    held = tuple(types.CellType(_seen(cell.cell_contents, deep)) for cell in function.__closure__ or ())
    again = types.FunctionType(code, seen, function.__name__, tuple(_seen(each, deep) for each in function.__defaults__ or ()), held)
    again.__kwdefaults__ = {name: _seen(value, deep) for name, value in (function.__kwdefaults__ or {}).items()} or None
    return again


# Steps of Python's that a line has nothing for.
_NOT_READ = frozenset("IS_OP SETUP_FINALLY MAKE_FUNCTION IMPORT_NAME STORE_GLOBAL STORE_ATTR STORE_SUBSCR YIELD_VALUE RAISE_VARARGS".split())


def _worked(function, value: _Each, more: tuple, named: dict):
    """What a function makes of the stand-in: one of Python's own by its name, `len` and `str.upper`, and any other as it is written."""
    if isinstance(function, types.FunctionType):
        return (function if _of_god(function) else _read_again(function))(value, *map(_seen, more), **{name: _seen(each) for name, each in named.items()})
    if more or named:
        raise _Unsaid
    name = getattr(function, "__name__", "")
    if _OWN.get(name) is not None and getattr(function, "__module__", "") == "builtins":
        return _OWN[name](value)
    # `math.floor`, and `np.sqrt`, which numpy keeps as a value of its own kind.
    module = "numpy" if type(function).__module__.partition(".")[0] == "numpy" else getattr(function, "__module__", "")
    if hasattr(_MODULES.get(module), name):
        return getattr(_MODULES[module], name)(value)
    if getattr(function, "__objclass__", None) is str and name in _OF_A_TEXT:
        return getattr(value, name)()
    if name == "format" and isinstance(getattr(function, "__self__", None), str):
        return function(value)
    raise _Unsaid


def _whole(value, way: _Way):
    """What a way through the function ends in, as the grammar holds it: a text that Python put together is a `join_text` of its pieces."""
    if isinstance(value, str) and "\x02" in value:
        pieces = []
        for part in filter(None, re.split(r"(\x02\d+\x03)", value)):
            if part[0] != "\x02":
                pieces.append(_value(part))
                continue
            of, how = way.formatted[int(part[1:-1])]
            if how and not re.fullmatch(r"0?\d*[df]?|\.\d+f", how):
                raise _Unsaid
            pieces.append(f'sprintf("%{how if how[-1] in "df" else how + "d"}", {_argument(of)})' if how else _bare(of._text))
        if len(pieces) == 1:
            # `f"{p:05d}"` is that text already, and `f"{p}"` makes a text of the value.
            return Expr(pieces[0] if pieces[0].startswith("sprintf(") else f".astype({pieces[0]}, \"str\")")
        return Expr(f"glue({', '.join(pieces)})")
    if isinstance(value, _Each) and value._asks or value is None or isinstance(value, (bool, int, float, str, Expr)):
        return value
    raise _Unsaid


def _tree(work, answers: tuple[bool, ...], turns: list):
    """Every way through the function from here on: what it makes, or a question with what stands behind its yes and its no."""
    if len(turns) >= _TURNS or len(answers) > _QUESTIONS:
        raise _Unsaid
    turns.append(answers)
    try:
        return work(_Way(answers))
    except _Asks as asks:
        question = asks.args[0]
    return _joined(question, _tree(work, (*answers, True), turns), _tree(work, (*answers, False), turns))


def _said(tree) -> str:
    return f"{tree[0]._text} ? {_said(tree[1])} : {_said(tree[2])}" if isinstance(tree, tuple) else _value(tree)


def _joined(question, yes, no):
    """A question with its two sides, where `a and b` and `a or b` are one question again."""
    # `5 < p < 9` and `a and b` hand on the question itself, whose answer is known on each of its sides.
    turned = _turned(question)
    yes = True if _same_question(yes, question) else False if _same_question(yes, turned) else yes
    no = False if _same_question(no, question) else True if _same_question(no, turned) else no
    # `a and not b`: the `not` is one question too, and was told as a `when` with a question for its answer.
    if yes is False and no is True:
        return turned
    # `not (a and b)` and `not a and b`, of a whole group, are one question as well, whose parts have an answer each (2026-12-28).
    if isinstance(question, _All) and no is True and _is_question(yes):
        return _turned(_both(question, _turned(yes))) if yes._negation is not None else _either(turned, yes)
    if isinstance(question, _All) and yes is False and _is_question(no):
        return _both(turned, no)
    if no is False and _is_question(yes):
        return _both(question, yes)
    if yes is True and _is_question(no):
        return _either(question, no)
    if _said(yes) == _said(no):
        return yes
    if isinstance(yes, tuple) and _said(yes[2]) == _said(no):
        return _joined(_both(question, yes[0]), yes[1], no)
    if isinstance(no, tuple) and _said(no[1]) == _said(yes):
        return _joined(_either(question, no[0]), yes, no[2])
    return question, yes, no


def _is_question(leaf) -> bool:
    return isinstance(leaf, _Each) and leaf._asks


def _turned(question):
    """The question with a `not` in front of it, whose own `not` is the question again."""
    return type(question)((~_plain(question))._text, question._way, True, negation=question._text)


def _same_question(leaf, question) -> bool:
    return _is_question(leaf) and leaf._text == question._text


def _both(one, other):
    return type(one)((_plain(one) & _plain(other))._text, one._way, True)


def _either(one, other):
    """One question or the other, which is `is_in` where each asks whether the same thing is a value."""
    if one._equal is not None and other._equal is not None and one._equal[0] == other._equal[0]:
        values = f"{one._equal[1]}, {other._equal[1]}"
        return type(one)(f"({_bare(one._equal[0])} is in {{{values}}})", one._way, True, equal=(one._equal[0], values))
    return type(one)((_plain(one) | _plain(other))._text, one._way, True)


def _plain(question) -> Expr:
    return Expr(question._text, negation=question._negation)


def _put_together(tree):
    """What the tree comes to, in the grammar's words: a `when` with a question and an answer for each side that is not one more."""
    from .verbs import first_present, when

    if not isinstance(tree, tuple):
        return tree
    question, yes, no = tree
    if isinstance(yes, bool) and isinstance(no, bool):
        return _plain(question) if yes else ~_plain(question)
    for hole, of, filled in (("missing)", no, yes), ("not missing)", yes, no)):
        if isinstance(of, _Each) and question._text == f"({_bare(of._text)} is {hole}" and not isinstance(filled, tuple):
            return first_present(Expr(of._text, column=of._column), filled)
    pairs = []
    while isinstance(tree, tuple):
        question, yes, tree = tree
        pairs += [_plain(question), _put_together(yes)]
    return when(*pairs, otherwise=None if isinstance(tree, float) and tree != tree else tree)


def made_of(function, of: Expr | None, *more, all_of_it: bool = False, **named) -> Expr | None:
    """The value that a function makes of a column, or of a row where `of` is None. None where it cannot be read. With `all_of_it` the
    function is given the whole column, as `.transform` gives it, or all the rows of a group, and not one after another."""

    def work(way: _Way):
        if of is None:
            return _whole(_read_again(function)((_EachGroup if all_of_it else _EachRow)(way)), way)
        return _whole(_worked(function, (_All if all_of_it else _Each)(of._text, way, column=of._column), more, named), way)

    try:
        made = _put_together(_tree(work, (), []))
    except (_Unsaid, _Asks, GodError):
        return None
    except Exception:  # noqa: BLE001 - whatever stops the function here, the reader is told the general words
        return None
    return made if isinstance(made, Expr) else None
