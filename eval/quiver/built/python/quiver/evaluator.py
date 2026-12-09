"""Evaluates expressions against a row of variable bindings."""

import datetime
import math

from . import ast
from . import functions
from .errors import QueryError
from .graph import Node, Relationship
from .values import (check_int, is_number, is_bool, type_name, equals, compare)


# Rows produced for aggregation carry the aggregate results under this key,
# mapping id(FunctionCall) -> value.
AGG = object()


class Context:
    """What an expression can see besides the current row."""

    def __init__(self, graph, params=None, today=None, visible=None):
        from .temporal import DEFAULT_TODAY
        self.graph = graph
        self.visible = visible   # node -> bool for the user's read access, or None (all)
        self.budget = None       # limits.Budget counting this statement's work, or None
        self.random = None       # functions.Random behind rand(n), shared by the session
        self.params = params or {}
        self.today = today or DEFAULT_TODAY
        # While True, entities are read as they were when the statement began
        # (SET evaluates its right-hand sides this way).
        self.snapshot = False

    def properties(self, entity):
        if self.snapshot:
            return self.graph.properties_before(entity)
        return entity.properties

    def labels(self, node):
        if self.snapshot:
            return self.graph.labels_before(node)
        return node.labels


class Evaluator:
    def __init__(self, ctx):
        self.ctx = ctx
        self._dispatch = {
            ast.Literal: self._literal,
            ast.Variable: self._variable,
            ast.Parameter: self._parameter,
            ast.Unary: self._unary,
            ast.Binary: self._binary,
            ast.Comparison: self._comparison,
            ast.IsNull: self._is_null,
            ast.StringPredicate: self._string_predicate,
            ast.In: self._in,
            ast.FunctionCall: self._function,
            ast.Case: self._case,
            ast.PatternPredicate: self._pattern_predicate,
            ast.PatternComprehension: self._pattern_comprehension,
            ast.Quantifier: self._quantifier,
            ast.Reduce: self._reduce,
            ast.MapProjection: self._map_projection,
            ast.ListLiteral: self._list,
            ast.ListComprehension: self._list_comprehension,
            ast.MapLiteral: self._map,
            ast.Property: self._property,
            ast.Index: self._index,
            ast.Slice: self._slice,
        }

    def eval(self, expr, row):
        try:
            fn = self._dispatch[type(expr)]
        except KeyError:
            raise QueryError("cannot evaluate %s" % type(expr).__name__)
        try:
            return fn(expr, row)
        except QueryError as err:
            # The innermost expression with a place claims the error.
            if err.pos is None:
                err.pos = getattr(expr, "pos", None)
            raise

    # ------------------------------------------------------------ leaves

    def _literal(self, e, row):
        v = e.value
        if type(v) is int:
            check_int(v)
        return v

    def _variable(self, e, row):
        try:
            return row[e.name]
        except KeyError:
            raise QueryError("variable %s is not defined" % e.name)

    def _parameter(self, e, row):
        try:
            return self.ctx.params[e.name]
        except KeyError:
            raise QueryError("parameter $%s is not set" % e.name)

    def _is_null(self, e, row):
        v = self.eval(e.operand, row)
        return (v is not None) if e.negated else (v is None)

    def _string_predicate(self, e, row):
        a = self.eval(e.left, row)
        b = self.eval(e.right, row)
        if type(a) is not str or type(b) is not str:
            return None
        if e.op == "STARTS WITH":
            return a.startswith(b)
        if e.op == "ENDS WITH":
            return a.endswith(b)
        if e.op == "CONTAINS":
            return b in a
        return regex_match(a, b)

    def _in(self, e, row):
        return list_contains(self.eval(e.collection, row), self.eval(e.item, row))

    def _function(self, e, row):
        if functions.is_aggregate(e.name):
            results = row.get(AGG)
            if results is None or id(e) not in results:
                raise QueryError("aggregate function %s is not allowed here" % e.name)
            return results[id(e)]
        args = [self.eval(a, row) for a in e.args]
        special = functions.CONTEXT_FUNCTIONS.get(e.name)
        if special is not None:
            return special(self.ctx, args)
        return functions.call_scalar(e.name, args)

    def _list(self, e, row):
        return [self.eval(x, row) for x in e.items]

    @property
    def matcher(self):
        m = getattr(self, "_matcher", None)
        if m is None:
            from .matcher import Matcher
            m = self._matcher = Matcher(self.ctx.graph, self, self.ctx.visible)
        return m

    def _pattern_predicate(self, e, row):
        for _ in self.matcher.match([e.part], row):
            return True
        return False

    def _pattern_comprehension(self, e, row):
        out = []
        for r in self.matcher.match([e.part], row):
            if e.where is not None and truth(self.eval(e.where, r)) is not True:
                continue
            out.append(self.eval(e.projection, r))
        return out

    def _case(self, e, row):
        if e.subject is not None:
            subject = self.eval(e.subject, row)
            for when, then in e.whens:
                if equals(subject, self.eval(when, row)) is True:
                    return self.eval(then, row)
        else:
            for when, then in e.whens:
                if truth(self.eval(when, row), "CASE WHEN") is True:
                    return self.eval(then, row)
        return None if e.default is None else self.eval(e.default, row)

    def _iterable(self, e, what):
        if e is None:
            return None
        if type(e) is not list:
            raise QueryError("%s expected a List, not %s" % (what, type_name(e)))
        return e

    def _quantifier(self, e, row):
        source = self._iterable(self.eval(e.source, row), e.kind)
        if source is None:
            return None
        inner = dict(row)
        trues = 0
        nulls = 0
        for x in source:
            inner[e.var] = x
            r = truth(self.eval(e.where, inner), e.kind)
            if r is True:
                trues += 1
            elif r is None:
                nulls += 1
        falses = len(source) - trues - nulls
        if e.kind == "all":
            return False if falses else (None if nulls else True)
        if e.kind == "any":
            return True if trues else (None if nulls else False)
        if e.kind == "none":
            return False if trues else (None if nulls else True)
        # single
        if trues > 1:
            return False
        if nulls:
            return None
        return trues == 1

    def _reduce(self, e, row):
        acc = self.eval(e.init, row)
        source = self._iterable(self.eval(e.source, row), "reduce")
        if source is None:
            return None
        inner = dict(row)
        for x in source:
            inner[e.acc] = acc
            inner[e.var] = x
            acc = self.eval(e.expr, inner)
        return acc

    def _map_projection(self, e, row):
        subject = self.eval(e.subject, row)
        if subject is None:
            return None
        if isinstance(subject, (Node, Relationship)):
            props = self.ctx.properties(subject)
        elif type(subject) is dict:
            props = subject
        else:
            raise QueryError("map projection expected a Node, Relationship or Map, not %s" % type_name(subject))
        out = {}
        for kind, key, expr in e.items:
            if kind == "all":
                out.update(props)
            elif kind == "property":
                out[key] = props.get(key)
            else:
                out[key] = self.eval(expr, row)
        return out

    def _list_comprehension(self, e, row):
        source = self.eval(e.source, row)
        if source is None:
            return None
        if type(source) is not list:
            raise QueryError("list comprehension expected a List, not %s" % type_name(source))
        out = []
        inner = dict(row)
        for x in source:
            inner[e.var] = x
            if e.where is not None and truth(self.eval(e.where, inner), "WHERE") is not True:
                continue
            out.append(x if e.projection is None else self.eval(e.projection, inner))
        return out

    def _map(self, e, row):
        return {k: self.eval(x, row) for k, x in e.entries}

    # ------------------------------------------------------------ access

    def _property(self, e, row):
        return self.get_property(self.eval(e.subject, row), e.key)

    def get_property(self, subject, key):
        if isinstance(subject, (Node, Relationship)):
            return self.ctx.properties(subject).get(key)
        return get_property(subject, key)

    def _index(self, e, row):
        subject = self.eval(e.subject, row)
        index = self.eval(e.index, row)
        if subject is None or index is None:
            return None
        if type(subject) is list:
            if type(index) is not int:
                raise QueryError("list index must be an Integer, not %s" % type_name(index))
            n = len(subject)
            if index < 0:
                index += n
            if 0 <= index < n:
                return subject[index]
            return None
        if type(index) is str and (type(subject) is dict or isinstance(subject, (Node, Relationship))):
            return self.get_property(subject, index)
        raise QueryError("cannot index %s with %s" % (type_name(subject), type_name(index)))

    def _slice(self, e, row):
        subject = self.eval(e.subject, row)
        lo = None if e.start is None else self.eval(e.start, row)
        hi = None if e.end is None else self.eval(e.end, row)
        if subject is None:
            return None
        if (e.start is not None and lo is None) or (e.end is not None and hi is None):
            return None
        if type(subject) is not list:
            raise QueryError("cannot slice %s" % type_name(subject))
        for b in (lo, hi):
            if b is not None and type(b) is not int:
                raise QueryError("list index must be an Integer, not %s" % type_name(b))
        return subject[lo:hi]

    # ------------------------------------------------------------ operators

    def _unary(self, e, row):
        v = self.eval(e.operand, row)
        if e.op == "NOT":
            return logical_not(v)
        if v is None:
            return None
        if not is_number(v):
            raise QueryError("cannot apply unary %s to %s" % (e.op, type_name(v)))
        if e.op == "-":
            return check_int(-v) if type(v) is int else -v
        return v

    def _binary(self, e, row):
        op = e.op
        if op in ("AND", "OR", "XOR"):
            return logical(op, self.eval(e.left, row), self.eval(e.right, row))
        return arithmetic(op, self.eval(e.left, row), self.eval(e.right, row))

    def _comparison(self, e, row):
        values = [self.eval(x, row) for x in e.operands]
        result = True
        for i, op in enumerate(e.ops):
            r = compare_op(op, values[i], values[i + 1])
            result = logical("AND", result, r)
            if result is False:
                return False
        return result


def get_property(subject, key):
    if subject is None:
        return None
    if type(subject) is datetime.date:
        from .temporal import date_property
        return date_property(subject, key)
    if isinstance(subject, (Node, Relationship)):
        return subject.properties.get(key)
    if type(subject) is dict:
        return subject.get(key)
    raise QueryError("cannot get property %s of %s" % (key, type_name(subject)))


def list_contains(collection, item):
    """Cypher ``item IN collection``."""
    if collection is None:
        return None
    if type(collection) is not list:
        raise QueryError("IN expected a List, not %s" % type_name(collection))
    unknown = False
    for x in collection:
        r = equals(item, x)
        if r is True:
            return True
        if r is None:
            unknown = True
    return None if unknown else False


def regex_match(text, pattern):
    import re
    try:
        return re.fullmatch(pattern, text) is not None
    except re.error:
        raise QueryError("invalid regular expression %s" % pattern)


def truth(v, what="WHERE"):
    """The value of a condition: True, False or None; anything else is an error."""
    if v is None or type(v) is bool:
        return v
    raise QueryError("%s expected a Boolean, not %s" % (what, type_name(v)))


# ---------------------------------------------------------------- logic

def _check_bool(v, op):
    if v is not None and not is_bool(v):
        raise QueryError("cannot apply %s to %s" % (op, type_name(v)))


def logical_not(v):
    _check_bool(v, "NOT")
    return None if v is None else not v


def logical(op, a, b):
    _check_bool(a, op)
    _check_bool(b, op)
    if op == "AND":
        if a is False or b is False:
            return False
        if a is None or b is None:
            return None
        return True
    if op == "OR":
        if a is True or b is True:
            return True
        if a is None or b is None:
            return None
        return False
    # XOR
    if a is None or b is None:
        return None
    return a != b


def compare_op(op, a, b):
    if op == "=":
        return equals(a, b)
    if op == "<>":
        r = equals(a, b)
        return None if r is None else not r
    c = compare(a, b)
    if c is None:
        return None
    if op == "<":
        return c < 0
    if op == "<=":
        return c <= 0
    if op == ">":
        return c > 0
    return c >= 0


# ---------------------------------------------------------------- arithmetic

def arithmetic(op, a, b):
    if a is None or b is None:
        return None
    if op == "+":
        return add(a, b)
    if op == "-" and type(a) is datetime.date and type(b) is dict:
        from .temporal import add_duration
        return add_duration(a, b, -1)
    if not (is_number(a) and is_number(b)):
        raise QueryError("cannot apply %s to %s and %s" % (op, type_name(a), type_name(b)))
    both_int = type(a) is int and type(b) is int
    if op == "-":
        return check_int(a - b) if both_int else float(a) - float(b)
    if op == "*":
        return check_int(a * b) if both_int else float(a) * float(b)
    if op == "/":
        if both_int:
            if b == 0:
                raise QueryError("division by zero")
            q = abs(a) // abs(b)
            return check_int(q if (a >= 0) == (b >= 0) else -q)
        return float_div(float(a), float(b))
    if op == "%":
        if both_int:
            if b == 0:
                raise QueryError("division by zero")
            r = abs(a) % abs(b)
            return r if a >= 0 else -r
        a, b = float(a), float(b)
        if b == 0 or math.isinf(a) or math.isnan(a) or math.isnan(b):
            return math.nan
        return math.fmod(a, b)
    if op == "^":
        try:
            return math.pow(float(a), float(b))
        except OverflowError:
            return math.inf
        except ValueError:
            return math.nan
    raise QueryError("unknown operator " + op)


def float_div(a, b):
    if b == 0:
        if a == 0 or math.isnan(a):
            return math.nan
        sign = math.copysign(1.0, a) * math.copysign(1.0, b)
        return math.inf if sign > 0 else -math.inf
    return a / b


def add(a, b):
    ta, tb = type(a), type(b)
    if ta is datetime.date and tb is dict:
        from .temporal import add_duration
        return add_duration(a, b)
    if tb is datetime.date and ta is dict:
        from .temporal import add_duration
        return add_duration(b, a)
    if ta is int and tb is int:
        return check_int(a + b)
    if is_number(a) and is_number(b):
        return float(a) + float(b)
    if ta is str and tb is str:
        return a + b
    if ta is list and tb is list:
        return a + b
    if ta is list:
        return a + [b]
    if tb is list:
        return [a] + b
    if ta is str and is_number(b):
        from .values import format_value
        return a + format_value(b)
    if tb is str and is_number(a):
        from .values import format_value
        return format_value(a) + b
    raise QueryError("cannot apply + to %s and %s" % (type_name(a), type_name(b)))
