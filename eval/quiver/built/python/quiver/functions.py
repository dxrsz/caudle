"""Built-in functions: scalar functions and aggregates.

Scalar functions are registered with ``@scalar(name, min_args, max_args)``
and receive already-evaluated arguments. Aggregates are classes with
``add(value)`` and ``result()``.
"""

import math

from .errors import QueryError
from .values import check_int, distinct_key, order_compare, type_name, is_number

SCALARS = {}


def scalar(name, min_args, max_args=None):
    def register(fn):
        SCALARS[name] = (fn, min_args, min_args if max_args is None else max_args)
        return fn
    return register


def _expect(name, value, *types):
    """Raises unless value is one of the given Python types."""
    if type(value) not in types:
        names = {list: "List", str: "String", dict: "Map", int: "Integer", float: "Float", bool: "Boolean"}
        wanted = " or ".join(names.get(t, t.__name__) for t in types)
        raise QueryError("%s expected %s, not %s" % (name, wanted, type_name(value)))


# ---------------------------------------------------------------- lists

@scalar("size", 1)
def fn_size(v):
    if v is None:
        return None
    _expect("size", v, list, str)
    return len(v)


@scalar("head", 1)
def fn_head(v):
    if v is None:
        return None
    _expect("head", v, list)
    return v[0] if v else None


@scalar("last", 1)
def fn_last(v):
    if v is None:
        return None
    _expect("last", v, list)
    return v[-1] if v else None


@scalar("tail", 1)
def fn_tail(v):
    if v is None:
        return None
    _expect("tail", v, list)
    return v[1:]


@scalar("reverse", 1)
def fn_reverse(v):
    if v is None:
        return None
    _expect("reverse", v, list, str)
    return v[::-1]


@scalar("range", 2, 3)
def fn_range(start, end, step=1):
    for v in (start, end, step):
        if v is None:
            raise QueryError("range expected Integer arguments, not Null")
        _expect("range", v, int)
    if step == 0:
        raise QueryError("range step cannot be zero")
    if step > 0:
        return list(range(start, end + 1, step))
    return list(range(start, end - 1, step))


@scalar("keys", 1)
def fn_keys(v):
    from .graph import Node, Relationship
    if v is None:
        return None
    if isinstance(v, (Node, Relationship)):
        return sorted(v.properties)
    _expect("keys", v, dict)
    return sorted(v)


def null_in(fn):
    """Wraps a scalar so that any null argument gives null."""
    def wrapper(*args):
        if any(a is None for a in args):
            return None
        return fn(*args)
    wrapper.__name__ = fn.__name__
    return wrapper


# ---------------------------------------------------------------- text

def _text_fn(name, op):
    @scalar(name.lower(), 1)
    @null_in
    def fn(v):
        _expect(name, v, str)
        return op(v)
    return fn


_text_fn("toUpper", str.upper)
_text_fn("toLower", str.lower)
_text_fn("trim", lambda t: t.strip(" \t\n\r"))
_text_fn("lTrim", lambda t: t.lstrip(" \t\n\r"))
_text_fn("rTrim", lambda t: t.rstrip(" \t\n\r"))


def _non_negative(name, n):
    _expect(name, n, int)
    if n < 0:
        raise QueryError("%s expected a non-negative Integer, not %d" % (name, n))
    return n


@scalar("substring", 2, 3)
@null_in
def fn_substring(t, start, length=None):
    _expect("substring", t, str)
    _non_negative("substring", start)
    if length is None:
        return t[start:]
    _non_negative("substring", length)
    return t[start:start + length]


@scalar("left", 2)
@null_in
def fn_left(t, n):
    _expect("left", t, str)
    return t[:_non_negative("left", n)]


@scalar("right", 2)
@null_in
def fn_right(t, n):
    _expect("right", t, str)
    n = _non_negative("right", n)
    return t[len(t) - n:] if n else ""


@scalar("replace", 3)
@null_in
def fn_replace(t, old, new):
    for v in (t, old, new):
        _expect("replace", v, str)
    return t.replace(old, new)


@scalar("split", 2)
@null_in
def fn_split(t, sep):
    _expect("split", t, str)
    _expect("split", sep, str)
    if sep == "":
        return list(t)
    return t.split(sep)


@scalar("tostring", 1)
@null_in
def fn_to_string(v):
    from .values import format_float
    t = type(v)
    if t is str:
        return v
    if t is bool:
        return "true" if v else "false"
    if t is int:
        return str(v)
    if t is float:
        return format_float(v)
    import datetime
    if t is datetime.date:
        from .temporal import format_date
        return format_date(v)
    raise QueryError("toString expected a String, Number, Boolean or Date, not %s" % type_name(v))


# ---------------------------------------------------------------- numbers

def _parse_number(text):
    """Parses text as a Cypher number literal; None if it is not one."""
    t = text.strip()
    try:
        if t.lower().startswith(("0x", "-0x")):
            return int(t, 16)
        return int(t)
    except ValueError:
        pass
    try:
        f = float(t)
    except ValueError:
        return None
    if t.lower() in ("nan", "inf", "-inf", "+inf", "infinity", "-infinity", "+infinity"):
        return None
    return f


@scalar("tointeger", 1)
@null_in
def fn_to_integer(v):
    t = type(v)
    if t is int:
        return v
    if t is bool:
        return 1 if v else 0
    if t is float:
        if math.isnan(v) or math.isinf(v):
            return None
        return check_int(int(v))
    if t is str:
        n = _parse_number(v)
        if n is None:
            return None
        if type(n) is float:
            if math.isnan(n) or math.isinf(n):
                return None
            n = int(n)
        return check_int(n)
    raise QueryError("toInteger expected a String, Number or Boolean, not %s" % type_name(v))


@scalar("tofloat", 1)
@null_in
def fn_to_float(v):
    t = type(v)
    if t is float:
        return v
    if t is int:
        return float(v)
    if t is str:
        n = _parse_number(v)
        return None if n is None else float(n)
    raise QueryError("toFloat expected a String or Number, not %s" % type_name(v))


def _number_arg(name, v):
    if not is_number(v):
        raise QueryError("%s expected a Number, not %s" % (name, type_name(v)))


@scalar("abs", 1)
@null_in
def fn_abs(v):
    _number_arg("abs", v)
    return check_int(abs(v)) if type(v) is int else abs(v)


@scalar("sign", 1)
@null_in
def fn_sign(v):
    _number_arg("sign", v)
    if type(v) is float and math.isnan(v):
        return 0
    return (v > 0) - (v < 0)


@scalar("round", 1)
@null_in
def fn_round(v):
    _number_arg("round", v)
    if type(v) is int:
        return float(v)
    if math.isnan(v) or math.isinf(v):
        return v
    return float(math.floor(v + 0.5))


@scalar("floor", 1)
@null_in
def fn_floor(v):
    _number_arg("floor", v)
    if type(v) is float and (math.isnan(v) or math.isinf(v)):
        return v
    return float(math.floor(v))


@scalar("ceil", 1)
@null_in
def fn_ceil(v):
    _number_arg("ceil", v)
    if type(v) is float and (math.isnan(v) or math.isinf(v)):
        return v
    return float(math.ceil(v))


# ---------------------------------------------------------------- general

@scalar("coalesce", 1, math.inf)
def fn_coalesce(*args):
    for a in args:
        if a is not None:
            return a
    return None


# ---------------------------------------------------------------- graph

def _entity(name, v, *kinds):
    from .graph import Node, Relationship
    allowed = kinds or (Node, Relationship)
    if type(v) not in allowed:
        wanted = " or ".join(k.__name__ for k in allowed)
        raise QueryError("%s expected a %s, not %s" % (name, wanted, type_name(v)))


@scalar("id", 1)
@null_in
def fn_id(v):
    from .graph import Node
    _entity("id", v)
    return ("n%d" if type(v) is Node else "e%d") % v.id


@scalar("labels", 1)
@null_in
def fn_labels(v):
    from .graph import Node
    _entity("labels", v, Node)
    return sorted(v.labels)


@scalar("type", 1)
@null_in
def fn_type(v):
    from .graph import Relationship
    _entity("type", v, Relationship)
    return v.type


@scalar("properties", 1)
@null_in
def fn_properties(v):
    if type(v) is dict:
        return dict(v)
    _entity("properties", v)
    return dict(v.properties)


@scalar("startnode", 1)
@null_in
def fn_start_node(v):
    from .graph import Relationship
    _entity("startNode", v, Relationship)
    return v.start


@scalar("endnode", 1)
@null_in
def fn_end_node(v):
    from .graph import Relationship
    _entity("endNode", v, Relationship)
    return v.end


@scalar("length", 1)
@null_in
def fn_length(v):
    from .graph import Path
    if type(v) is not Path:
        raise QueryError("length expected a Path, not %s" % type_name(v))
    return len(v.relationships)


@scalar("nodes", 1)
@null_in
def fn_nodes(v):
    from .graph import Path
    _entity("nodes", v, Path)
    return list(v.nodes)


@scalar("relationships", 1)
@null_in
def fn_relationships(v):
    from .graph import Path
    _entity("relationships", v, Path)
    return list(v.relationships)


# ---------------------------------------------------------------- dates

def _date_arg(name, v):
    import datetime
    if type(v) is not datetime.date:
        raise QueryError("%s expected a Date, not %s" % (name, type_name(v)))


@scalar("duration", 1)
@null_in
def fn_duration(m):
    from .temporal import check_duration
    return check_duration(m)


@scalar("duration.between", 2)
@null_in
def fn_duration_between(a, b):
    from .temporal import between
    _date_arg("duration.between", a)
    _date_arg("duration.between", b)
    return between(a, b)


@scalar("duration.indays", 2)
@null_in
def fn_duration_in_days(a, b):
    _date_arg("duration.inDays", a)
    _date_arg("duration.inDays", b)
    return (b - a).days


def fn_date(ctx, args):
    """date() is today; date(text) or date({year, month, day}) builds one."""
    from . import temporal
    if len(args) > 1:
        raise QueryError("date takes 0 to 1 arguments")
    if not args:
        return ctx.today
    v = args[0]
    if v is None:
        return None
    if type(v) is str:
        return temporal.parse_date(v)
    if type(v) is dict:
        return temporal.date_from_map(v)
    _date_arg("date", v)
    return v


class Random:
    """The fixed sequence behind rand(n): x = (x * 1103515245 + 12345) mod 2^31."""

    def __init__(self, seed=42):
        self.x = seed

    def next(self, n):
        self.x = (self.x * 1103515245 + 12345) % 2147483648
        return (self.x // 65536) % n


def fn_rand(ctx, args):
    if len(args) != 1:
        raise QueryError("rand takes 1 argument")
    n = args[0]
    if n is None:
        return None
    if type(n) is not int or n <= 0:
        raise QueryError("rand expected a positive Integer")
    return ctx.random.next(n)


CONTEXT_FUNCTIONS = {"date": fn_date, "rand": fn_rand}


# ---------------------------------------------------------------- aggregates

class Aggregate:
    """Accumulates values for one group. Nulls never reach ``add``.

    ``extra`` holds further per-row values: the second argument of the
    percentiles, or the ORDER BY keys of collect.
    """
    arity = 1

    def __init__(self, distinct, call=None):
        self.distinct = distinct
        self.seen = set() if distinct else None
        self.call = call

    def offer(self, value, *extra):
        if value is None:
            return
        if self.distinct:
            key = distinct_key(value)
            if key in self.seen:
                return
            self.seen.add(key)
        self.add(value, *extra)


class Count(Aggregate):
    def __init__(self, distinct, call=None):
        super().__init__(distinct, call)
        self.n = 0

    def add(self, value, *extra):
        self.n += 1

    def result(self):
        return self.n


class Sum(Aggregate):
    def __init__(self, distinct, call=None):
        super().__init__(distinct, call)
        self.total = 0

    def add(self, value, *extra):
        if type(value) is list:
            raise QueryError("sum does not apply to lists; use reduce")
        if not is_number(value):
            raise QueryError("sum expected numbers, not %s" % type_name(value))
        if type(self.total) is int and type(value) is int:
            self.total = check_int(self.total + value)
        else:
            self.total = float(self.total) + float(value)

    def result(self):
        return self.total


class Avg(Aggregate):
    def __init__(self, distinct, call=None):
        super().__init__(distinct, call)
        self.total = 0
        self.n = 0

    def add(self, value, *extra):
        if type(value) is list:
            raise QueryError("avg does not apply to lists; use reduce")
        if not is_number(value):
            raise QueryError("avg expected numbers, not %s" % type_name(value))
        self.total += value
        self.n += 1

    def result(self):
        if self.n == 0:
            return None
        return self.total / self.n


class Min(Aggregate):
    sign = -1
    name = "min"

    def __init__(self, distinct, call=None):
        super().__init__(distinct, call)
        self.best = None

    def add(self, value, *extra):
        if type(value) is list:
            raise QueryError("%s does not apply to lists; use reduce" % self.name)
        if self.best is None or order_compare(value, self.best) * self.sign > 0:
            self.best = value

    def result(self):
        return self.best


class Max(Min):
    sign = 1
    name = "max"


class Collect(Aggregate):
    def __init__(self, distinct, call=None):
        super().__init__(distinct, call)
        self.items = []

    def add(self, value, *keys):
        self.items.append((value, keys))

    def result(self):
        order = self.call.order_by if self.call is not None else []
        items = self.items
        if order:
            import functools

            def cmp(x, y):
                for a, b, s in zip(x[1], y[1], order):
                    c = order_compare(a, b)
                    if c:
                        return -c if s.descending else c
                return 0
            items = sorted(items, key=functools.cmp_to_key(cmp))
        return [v for v, _ in items]


class _Numbers(Aggregate):
    """Collects the numbers of a group."""
    name = "?"

    def __init__(self, distinct, call=None):
        super().__init__(distinct, call)
        self.values = []

    def add(self, value, *extra):
        if type(value) is list:
            raise QueryError("%s does not apply to lists; use reduce" % self.name)
        if not is_number(value):
            raise QueryError("%s expected numbers, not %s" % (self.name, type_name(value)))
        self.values.append(value)


def _sum_squares(values):
    mean = math.fsum(values) / len(values)
    return math.fsum((v - mean) ** 2 for v in values)


class StDev(_Numbers):
    name = "stdev"

    def result(self):
        n = len(self.values)
        return math.sqrt(_sum_squares(self.values) / (n - 1)) if n > 1 else 0.0


class StDevP(_Numbers):
    name = "stdevp"

    def result(self):
        n = len(self.values)
        return math.sqrt(_sum_squares(self.values) / n) if n > 0 else 0.0


class Variance(_Numbers):
    name = "variance"

    def result(self):
        n = len(self.values)
        return _sum_squares(self.values) / (n - 1) if n > 1 else 0.0


class _Percentile(_Numbers):
    arity = 2

    def __init__(self, distinct, call=None):
        super().__init__(distinct, call)
        self.p = None

    def add(self, value, p=0.5, *extra):
        if not is_number(p) or not 0 <= p <= 1:
            raise QueryError("%s percentile must be a number from 0 to 1" % self.name)
        self.p = p
        super().add(value)


class PercentileCont(_Percentile):
    name = "percentileCont"

    def result(self):
        if not self.values:
            return None
        values = sorted(self.values)
        position = self.p * (len(values) - 1)
        lower = int(math.floor(position))
        upper = min(lower + 1, len(values) - 1)
        fraction = position - lower
        return float(values[lower]) + (float(values[upper]) - float(values[lower])) * fraction


class PercentileDisc(_Percentile):
    """The value at or below the percentile's position."""
    name = "percentileDisc"

    def result(self):
        if not self.values:
            return None
        values = sorted(self.values)
        return values[int(math.floor(self.p * (len(values) - 1)))]


class Median(PercentileCont):
    name = "median"
    arity = 1

    def add(self, value, *extra):
        _Percentile.add(self, value, 0.5)


class Mode(Aggregate):
    """The most common value; the smallest of them on a tie."""

    def __init__(self, distinct, call=None):
        super().__init__(distinct, call)
        self.counts = {}

    def add(self, value, *extra):
        key = distinct_key(value)
        if key in self.counts:
            self.counts[key][1] += 1
        else:
            self.counts[key] = [value, 1]

    def result(self):
        best = None
        for value, n in self.counts.values():
            if best is None or n > best[1] or (n == best[1] and order_compare(value, best[0]) < 0):
                best = (value, n)
        return None if best is None else best[0]


AGGREGATES = {
    "count": Count,
    "sum": Sum,
    "avg": Avg,
    "min": Min,
    "max": Max,
    "collect": Collect,
    "stdev": StDev,
    "stdevp": StDevP,
    "variance": Variance,
    "percentilecont": PercentileCont,
    "percentiledisc": PercentileDisc,
    "median": Median,
    "mode": Mode,
}


def make_aggregate(call):
    return AGGREGATES[call.name](call.distinct, call)


def is_aggregate(name):
    return name in AGGREGATES


SPECIAL = {"exists", "date", "rand"}   # parsed into dedicated syntax nodes or needing the context   # parsed into dedicated syntax nodes


def is_known(name):
    return name in AGGREGATES or name in SCALARS or name in SPECIAL


def call_scalar(name, args):
    fn, lo, hi = SCALARS[name]
    return fn(*args)
