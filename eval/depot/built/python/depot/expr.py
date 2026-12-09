"""Script expressions: values, parsing and evaluation.

Values are Python ``int`` (whole numbers), ``Money`` (cents), ``str`` (text)
and ``bool``. Operators, loosest first: or, and, not, comparisons,
+ -, * / %, unary -, and brackets.
"""
import datetime
import functools
import re

from .errors import CommandError
from .money import format_money, parse_money, round_div


class Money:
    __slots__ = ("cents",)

    def __init__(self, cents):
        self.cents = cents

    def __eq__(self, other):
        return isinstance(other, Money) and other.cents == self.cents

    def __hash__(self):
        return hash(self.cents)


def type_name(v):
    if isinstance(v, datetime.date):
        return "date"
    if isinstance(v, bool):
        return "true/false"
    if isinstance(v, int):
        return "number"
    if isinstance(v, Money):
        return "money"
    return "text"


def to_text(v):
    """How a value prints and how ``$NAME`` substitutes into a command."""
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, int):
        return str(v)
    if isinstance(v, Money):
        return format_money(v.cents)
    if isinstance(v, datetime.date):
        from .domain.calendar import format_date
        return format_date(v)
    return v


def to_literal(v):
    """How a value is written inside an expression."""
    if isinstance(v, datetime.date):
        return '"%s"' % v.isoformat()  # dates are always typed the iso way
    if isinstance(v, str):
        return '"%s"' % v
    return to_text(v)


# ---------------------------------------------------------------- tokens

_TOKEN = re.compile(r"""
    \s*(?:
      (?P<money>\d+\.\d+)
    | (?P<int>\d+)
    | (?P<text>"[^"]*")
    | (?P<name>[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)*)
    | (?P<op>==|!=|<=|>=|[-+*/%<>(),])
    | (?P<bad>\S)
    )""", re.VERBOSE)

_KEYWORDS = {"and", "or", "not", "true", "false"}


def tokenize(text):
    tokens = []
    pos = 0
    text = text.rstrip()
    while pos < len(text):
        m = _TOKEN.match(text, pos)
        pos = m.end()
        kind = m.lastgroup
        value = m.group(kind)
        if kind == "bad":
            if value == '"':
                raise CommandError("unterminated quote")
            raise CommandError("unexpected %s in expression" % value)
        if kind == "name" and value in _KEYWORDS:
            kind = "op" if value in ("and", "or", "not") else "bool"
        tokens.append((kind, value))
    return tokens


# ---------------------------------------------------------------- parser
# The parser produces a small tree of tuples, evaluated by ``evaluate``.

class _Parser:
    def __init__(self, tokens):
        self.tokens = tokens
        self.i = 0

    def peek(self):
        return self.tokens[self.i] if self.i < len(self.tokens) else (None, None)

    def take(self):
        tok = self.peek()
        self.i += 1
        return tok

    def accept(self, op):
        if self.peek() == ("op", op):
            self.i += 1
            return True
        return False

    def expect(self, op):
        if not self.accept(op):
            self.fail()

    def fail(self):
        kind, value = self.peek()
        if kind is None:
            raise CommandError("incomplete expression")
        raise CommandError("unexpected %s in expression" % value)

    def parse(self):
        if not self.tokens:
            raise CommandError("empty expression")
        node = self.or_()
        if self.i < len(self.tokens):
            self.fail()
        return node

    def or_(self):
        node = self.and_()
        while self.accept("or"):
            node = ("or", node, self.and_())
        return node

    def and_(self):
        node = self.not_()
        while self.accept("and"):
            node = ("and", node, self.not_())
        return node

    def not_(self):
        if self.accept("not"):
            return ("not", self.not_())
        return self.compare()

    def compare(self):
        node = self.sum()
        kind, value = self.peek()
        if kind == "op" and value in ("==", "!=", "<", "<=", ">", ">="):
            self.take()
            node = (value, node, self.sum())
        return node

    def sum(self):
        node = self.product()
        while True:
            kind, value = self.peek()
            if kind == "op" and value in ("+", "-"):
                self.take()
                node = (value, node, self.product())
            else:
                return node

    def product(self):
        node = self.unary()
        while True:
            kind, value = self.peek()
            if kind == "op" and value in ("*", "/", "%"):
                self.take()
                node = (value, node, self.unary())
            else:
                return node

    def unary(self):
        if self.accept("-"):
            return ("neg", self.unary())
        return self.atom()

    def atom(self):
        kind, value = self.take()
        if kind == "int":
            return ("value", int(value))
        if kind == "money":
            return ("value", Money(parse_money(value)))
        if kind == "text":
            return ("value", value[1:-1])
        if kind == "bool":
            return ("value", value == "true")
        if kind == "name":
            if self.accept("("):
                args = []
                if not self.accept(")"):
                    args.append(self.or_())
                    while self.accept(","):
                        args.append(self.or_())
                    self.expect(")")
                return ("call", value, args)
            return ("var", value)
        if (kind, value) == ("op", "("):
            node = self.or_()
            self.expect(")")
            return node
        self.i -= 1
        self.fail()


@functools.lru_cache(maxsize=4096)
def parse(text):
    """The tree for an expression (cached: trees are never changed)."""
    return _Parser(tokenize(text)).parse()


# ---------------------------------------------------------------- evaluation

def _num(v):
    """(cents-or-int, is_money) for a number, else None."""
    if isinstance(v, bool):
        return None
    if isinstance(v, int):
        return v, False
    if isinstance(v, Money):
        return v.cents, True
    return None


def _bad(op, a, b=None):
    if b is None:
        return CommandError("cannot use %s on %s" % (op, type_name(a)))
    return CommandError("cannot use %s on %s and %s" % (op, type_name(a), type_name(b)))


def _round_div(n, d):
    """n / d rounded to a whole number as the settings say."""
    return round_div(n, d)


def _arith(op, a, b):
    if op == "+" and isinstance(a, str) and isinstance(b, str):
        return a + b
    na, nb = _num(a), _num(b)
    if na is None or nb is None:
        raise _bad(op, a, b)
    (x, xm), (y, ym) = na, nb
    if op in ("+", "-"):
        if xm or ym:
            x = x if xm else x * 100
            y = y if ym else y * 100
            return Money(x + y if op == "+" else x - y)
        return x + y if op == "+" else x - y
    if op == "*":
        if xm and ym:
            raise CommandError("cannot multiply money by money")
        return Money(x * y) if (xm or ym) else x * y
    if y == 0:
        raise CommandError("division by zero")
    if op == "/":
        if ym:
            raise CommandError("cannot divide by money")
        if xm:
            return Money(_round_div(x, y))
        q = abs(x) // abs(y)
        return q if (x < 0) == (y < 0) else -q
    # %
    if xm or ym:
        raise CommandError("cannot use % on money")
    r = abs(x) % abs(y)
    return r if x >= 0 else -r


def _compare(op, a, b):
    na, nb = _num(a), _num(b)
    if na is not None and nb is not None:
        x = na[0] if na[1] else na[0] * 100
        y = nb[0] if nb[1] else nb[0] * 100
    elif isinstance(a, datetime.date) or isinstance(b, datetime.date):
        x, y = _as_date(op, a, b, a), _as_date(op, a, b, b)
    elif isinstance(a, str) and isinstance(b, str):
        x, y = a, b
    elif isinstance(a, bool) and isinstance(b, bool) and op in ("==", "!="):
        x, y = a, b
    else:
        raise _bad(op, a, b)
    return {"==": x == y, "!=": x != y, "<": x < y, "<=": x <= y,
            ">": x > y, ">=": x >= y}[op]


def _as_date(op, a, b, v):
    """Dates compare as dates; text on the other side is read as one."""
    if isinstance(v, datetime.date):
        return v
    if isinstance(v, str):
        from .domain.calendar import parse_date
        return parse_date(v)
    raise _bad(op, a, b)


def variables_used(node):
    """Names of the variables a parsed expression refers to."""
    if node[0] == "var":
        return {node[1]}
    if node[0] == "value":
        return set()
    if node[0] == "call":
        return set().union(*[variables_used(a) for a in node[2]]) if node[2] else set()
    return set().union(*[variables_used(n) for n in node[1:] if isinstance(n, tuple)])


def sort_key(v):
    """A key ordering values of one kind sensibly."""
    if isinstance(v, Money):
        return (0, v.cents)
    if isinstance(v, bool):
        return (1, v)
    if isinstance(v, int):
        return (0, v * 100)
    if isinstance(v, datetime.date):
        return (2, v)
    return (3, v)


def _truth(op, v):
    if not isinstance(v, bool):
        raise _bad(op, v)
    return v


def evaluate(node, variables, functions):
    """Evaluate a parsed tree. ``variables`` maps names to values;
    ``functions`` maps names to callables taking a list of values."""
    kind = node[0]
    if kind == "value":
        return node[1]
    if kind == "var":
        if node[1] not in variables:
            raise CommandError("unknown variable %s" % node[1])
        return variables[node[1]]
    if kind == "call":
        fn = functions.get(node[1])
        if fn is None:
            raise CommandError("unknown function %s" % node[1])
        return fn([evaluate(a, variables, functions) for a in node[2]])
    if kind == "neg":
        v = evaluate(node[1], variables, functions)
        n = _num(v)
        if n is None:
            raise _bad("-", v)
        return Money(-n[0]) if n[1] else -n[0]
    if kind == "not":
        return not _truth("not", evaluate(node[1], variables, functions))
    if kind in ("and", "or"):
        left = _truth(kind, evaluate(node[1], variables, functions))
        right = _truth(kind, evaluate(node[2], variables, functions))
        return (left and right) if kind == "and" else (left or right)
    a = evaluate(node[1], variables, functions)
    b = evaluate(node[2], variables, functions)
    if kind in ("+", "-", "*", "/", "%"):
        return _arith(kind, a, b)
    return _compare(kind, a, b)


# ---------------------------------------------------------------- substitution

_VAR = re.compile(r"\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))")


def substitute(text, variables, render=to_text):
    """Replace ``$NAME`` and ``${NAME}`` in ``text`` by the variables' values."""
    if "$" not in text:
        return text

    def rep(m):
        name = m.group(1) or m.group(2)
        if name not in variables:
            raise CommandError("unknown variable %s" % name)
        return render(variables[name])

    return _VAR.sub(rep, text)
