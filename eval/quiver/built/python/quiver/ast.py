"""Syntax tree for statements and expressions."""


class Node:
    """Base for every syntax-tree node; gives a readable repr for tests.

    ``pos``, when set, is the offset in the statement text that errors about
    this node point at (see ``position``). It takes no part in equality.
    """

    __slots__ = ("pos",)

    def __repr__(self):
        fields = ", ".join("%s=%r" % (f, getattr(self, f)) for f in self.__slots__)
        return "%s(%s)" % (type(self).__name__, fields)

    def __eq__(self, other):
        return type(self) is type(other) and all(
            getattr(self, f) == getattr(other, f) for f in self.__slots__)

    def __hash__(self):
        return id(self)


def position(node):
    return getattr(node, "pos", None)


def children(node):
    """The syntax-tree nodes directly inside ``node``."""
    for f in node.__slots__:
        v = getattr(node, f)
        if isinstance(v, Node):
            yield v
        elif isinstance(v, (list, tuple)):
            for x in v:
                if isinstance(x, Node):
                    yield x
                elif isinstance(x, tuple):
                    for y in x:
                        if isinstance(y, Node):
                            yield y


def walk(node):
    """Every node in the tree under ``node``, including itself (pre-order)."""
    yield node
    for c in children(node):
        yield from walk(c)


# ---------------------------------------------------------------- expressions

class Expr(Node):
    __slots__ = ()


class Literal(Expr):
    __slots__ = ("value",)

    def __init__(self, value):
        self.value = value


class Variable(Expr):
    __slots__ = ("name",)

    def __init__(self, name):
        self.name = name


class Parameter(Expr):
    __slots__ = ("name",)

    def __init__(self, name):
        self.name = name


class Unary(Expr):
    """op is '-', '+' or 'NOT'."""
    __slots__ = ("op", "operand")

    def __init__(self, op, operand):
        self.op = op
        self.operand = operand


class Binary(Expr):
    """Arithmetic ('+', '-', '*', '/', '%', '^') and logic ('AND', 'OR', 'XOR')."""
    __slots__ = ("op", "left", "right")

    def __init__(self, op, left, right):
        self.op = op
        self.left = left
        self.right = right


class Comparison(Expr):
    """A chain such as ``a < b <= c``: ops[i] sits between operands[i] and operands[i+1]."""
    __slots__ = ("ops", "operands")

    def __init__(self, ops, operands):
        self.ops = ops
        self.operands = operands


class IsNull(Expr):
    __slots__ = ("operand", "negated")

    def __init__(self, operand, negated):
        self.operand = operand
        self.negated = negated


class StringPredicate(Expr):
    """op is 'STARTS WITH', 'ENDS WITH', 'CONTAINS' or '=~'."""
    __slots__ = ("op", "left", "right")

    def __init__(self, op, left, right):
        self.op = op
        self.left = left
        self.right = right


class In(Expr):
    __slots__ = ("item", "collection")

    def __init__(self, item, collection):
        self.item = item
        self.collection = collection


class FunctionCall(Expr):
    """``name([DISTINCT] args [ORDER BY ...]) [FILTER (WHERE cond)]``.

    star is True for ``count(*)``; name is lower-cased. order_by (a list of
    SortItem) and filter only appear on aggregates.
    """
    __slots__ = ("name", "args", "distinct", "star", "order_by", "filter")

    def __init__(self, name, args, distinct=False, star=False, order_by=None, filter=None):
        self.name = name
        self.args = args
        self.distinct = distinct
        self.star = star
        self.order_by = order_by or []
        self.filter = filter


class ListComprehension(Expr):
    """``[var IN source WHERE where | projection]``; where and projection may be None."""
    __slots__ = ("var", "source", "where", "projection")

    def __init__(self, var, source, where, projection):
        self.var = var
        self.source = source
        self.where = where
        self.projection = projection

    def scoped_variables(self):
        yield self.source, ()
        if self.where is not None:
            yield self.where, (self.var,)
        if self.projection is not None:
            yield self.projection, (self.var,)


class Case(Expr):
    """``CASE [subject] WHEN a THEN b ... [ELSE c] END``; whens is a list of (when, then)."""
    __slots__ = ("subject", "whens", "default")

    def __init__(self, subject, whens, default):
        self.subject = subject
        self.whens = whens
        self.default = default


class PatternPredicate(Expr):
    """A pattern used as a boolean: true if it matches with the current bindings."""
    __slots__ = ("part",)

    def __init__(self, part):
        self.part = part


class PatternComprehension(Expr):
    """``[part WHERE where | projection]``; variables new in part are local."""
    __slots__ = ("part", "where", "projection")

    def __init__(self, part, where, projection):
        self.part = part
        self.where = where
        self.projection = projection

    def scoped_variables(self):
        local = pattern_part_variables(self.part)
        for el in self.part.elements:
            if el.props is not None:
                yield el.props, local
        if self.where is not None:
            yield self.where, local
        yield self.projection, local


def pattern_part_variables(part):
    names = [part.var] if part.var is not None else []
    names += [el.var for el in part.elements if el.var is not None]
    return tuple(names)


class Quantifier(Expr):
    """``all|any|none|single(var IN source WHERE where)``."""
    __slots__ = ("kind", "var", "source", "where")

    def __init__(self, kind, var, source, where):
        self.kind = kind
        self.var = var
        self.source = source
        self.where = where

    def scoped_variables(self):
        yield self.source, ()
        yield self.where, (self.var,)


class Reduce(Expr):
    """``reduce(acc = init, var IN source | expr)``."""
    __slots__ = ("acc", "init", "var", "source", "expr")

    def __init__(self, acc, init, var, source, expr):
        self.acc = acc
        self.init = init
        self.var = var
        self.source = source
        self.expr = expr

    def scoped_variables(self):
        yield self.init, ()
        yield self.source, ()
        yield self.expr, (self.acc, self.var)


class MapProjection(Expr):
    """``subject {.key, .*, name: expr, var}``.

    items are (kind, key, expr) with kind "property" (.key), "all" (.*),
    "literal" (key: expr) or "variable" (a variable copied under its name).
    """
    __slots__ = ("subject", "items")

    def __init__(self, subject, items):
        self.subject = subject
        self.items = items


class ListLiteral(Expr):
    __slots__ = ("items",)

    def __init__(self, items):
        self.items = items


class MapLiteral(Expr):
    """entries: list of (key, expr) in source order."""
    __slots__ = ("entries",)

    def __init__(self, entries):
        self.entries = entries


class Property(Expr):
    __slots__ = ("subject", "key")

    def __init__(self, subject, key):
        self.subject = subject
        self.key = key


class Index(Expr):
    __slots__ = ("subject", "index")

    def __init__(self, subject, index):
        self.subject = subject
        self.index = index


class Slice(Expr):
    """``subject[start..end]``; either bound may be None."""
    __slots__ = ("subject", "start", "end")

    def __init__(self, subject, start, end):
        self.subject = subject
        self.start = start
        self.end = end


# ---------------------------------------------------------------- patterns

class NodePattern(Node):
    """``(var:Label1:Label2 {props})``; props is a MapLiteral, Parameter or None."""
    __slots__ = ("var", "labels", "props")

    def __init__(self, var, labels, props):
        self.var = var
        self.labels = labels
        self.props = props


class RelPattern(Node):
    """``-[var:T1|T2 *min..max {props}]->``.

    direction is 'out' (->), 'in' (<-) or 'both' (-). length is None for a
    single hop, else (min, max) with None for an open bound.
    """
    __slots__ = ("var", "types", "props", "direction", "length")

    def __init__(self, var, types, props, direction, length):
        self.var = var
        self.types = types
        self.props = props
        self.direction = direction
        self.length = length


class PatternPart(Node):
    """A chain node, rel, node, rel, ..., node; ``var`` names the whole path.

    shortest is None, "shortest" (shortestPath) or "all" (allShortestPaths).
    """
    __slots__ = ("var", "elements", "shortest")

    def __init__(self, var, elements, shortest=None):
        self.var = var
        self.elements = elements
        self.shortest = shortest

    @property
    def nodes(self):
        return self.elements[0::2]

    @property
    def rels(self):
        return self.elements[1::2]


# ---------------------------------------------------------------- clauses

class Clause(Node):
    """A clause; text is its source (without a trailing WHERE, which is where_text)."""
    __slots__ = ("text", "where_text")


class ProjectionItem(Node):
    """``expr [AS alias]``; ``name`` is the alias or the expression's source text."""
    __slots__ = ("expr", "name", "aliased")

    def __init__(self, expr, name, aliased):
        self.expr = expr
        self.name = name
        self.aliased = aliased


class SortItem(Node):
    __slots__ = ("expr", "descending")

    def __init__(self, expr, descending):
        self.expr = expr
        self.descending = descending


class Projection(Node):
    """The body shared by RETURN and WITH.

    star means every variable in scope comes first; order_by is a list of
    SortItem; skip and limit are expressions or None.
    """
    __slots__ = ("star", "items", "distinct", "order_by", "skip", "limit")

    def __init__(self, star, items, distinct, order_by, skip, limit):
        self.star = star
        self.items = items
        self.distinct = distinct
        self.order_by = order_by
        self.skip = skip
        self.limit = limit


class Return(Clause):
    __slots__ = ("projection",)

    def __init__(self, projection):
        self.projection = projection


class With(Clause):
    __slots__ = ("projection", "where")

    def __init__(self, projection, where):
        self.projection = projection
        self.where = where


class Unwind(Clause):
    __slots__ = ("expr", "var")

    def __init__(self, expr, var):
        self.expr = expr
        self.var = var


class LoadCsv(Clause):
    """``LOAD CSV [WITH HEADERS] AS var``; the data lines come with the statement."""
    __slots__ = ("headers", "var")

    def __init__(self, headers, var):
        self.headers = headers
        self.var = var


class Call(Clause):
    """``CALL name(args) [YIELD col [AS alias], ... [WHERE cond]]``.

    yields is None when there is no YIELD (all columns, under their own names).
    """
    __slots__ = ("name", "args", "yields", "where")

    def __init__(self, name, args, yields, where):
        self.name = name
        self.args = args
        self.yields = yields
        self.where = where


class Subquery(Clause):
    """``CALL { statement }``, run once per incoming row."""
    __slots__ = ("statement",)

    def __init__(self, statement):
        self.statement = statement

    @property
    def imports(self):
        """Whether the subquery begins by importing outer variables with WITH."""
        parts = self.statement.parts if isinstance(self.statement, Union) else [self.statement]
        return [isinstance(p.clauses[0], With) for p in parts]


class Foreach(Clause):
    """``FOREACH (var IN source | clauses)``."""
    __slots__ = ("var", "source", "clauses")

    def __init__(self, var, source, clauses):
        self.var = var
        self.source = source
        self.clauses = clauses


class Match(Clause):
    """graph names another graph to read (FROM name MATCH ...), or is None."""
    __slots__ = ("pattern", "where", "optional", "graph")

    def __init__(self, pattern, where, optional, graph=None):
        self.pattern = pattern
        self.where = where
        self.optional = optional
        self.graph = graph


class Merge(Clause):
    """``MERGE part [ON CREATE SET ...] [ON MATCH SET ...]``; the actions are SET item lists."""
    __slots__ = ("part", "on_create", "on_match")

    def __init__(self, part, on_create, on_match):
        self.part = part
        self.on_create = on_create
        self.on_match = on_match

    @property
    def pattern(self):
        return [self.part]


class Create(Clause):
    __slots__ = ("pattern",)

    def __init__(self, pattern):
        self.pattern = pattern


class SetProperty(Node):
    """``subject.key = value``."""
    __slots__ = ("subject", "key", "value")

    def __init__(self, subject, key, value):
        self.subject = subject
        self.key = key
        self.value = value


class SetProperties(Node):
    """``var = map`` (replace) or ``var += map`` (merge)."""
    __slots__ = ("var", "value", "merge")

    def __init__(self, var, value, merge):
        self.var = var
        self.value = value
        self.merge = merge


class SetLabels(Node):
    __slots__ = ("var", "labels")

    def __init__(self, var, labels):
        self.var = var
        self.labels = labels


class RemoveProperty(Node):
    __slots__ = ("subject", "key")

    def __init__(self, subject, key):
        self.subject = subject
        self.key = key


class RemoveLabels(Node):
    __slots__ = ("var", "labels")

    def __init__(self, var, labels):
        self.var = var
        self.labels = labels


class Set(Clause):
    __slots__ = ("items",)

    def __init__(self, items):
        self.items = items


class Remove(Clause):
    __slots__ = ("items",)

    def __init__(self, items):
        self.items = items


class Delete(Clause):
    __slots__ = ("exprs", "detach")

    def __init__(self, exprs, detach):
        self.exprs = exprs
        self.detach = detach


class CreateIndex(Clause):
    """A value index, or with text=True a text (word) index."""
    __slots__ = ("label", "key", "text_index")

    def __init__(self, label, key, text_index=False):
        self.label = label
        self.key = key
        self.text_index = text_index


class DropIndex(CreateIndex):
    __slots__ = ()


class CreateConstraint(Clause):
    """kind is "unique", "exists", "type" (detail is the type name) or "check"
    (detail is the condition's text and expr the condition over var)."""
    __slots__ = ("label", "key", "kind", "detail", "var", "expr")

    def __init__(self, label, key, kind, detail=None, var=None, expr=None):
        self.label = label
        self.key = key
        self.kind = kind
        self.detail = detail
        self.var = var
        self.expr = expr


class DropConstraint(CreateConstraint):
    __slots__ = ()


class ShowConstraints(Clause):
    __slots__ = ()


class Show(Clause):
    """``SHOW what``: what is LABELS, TYPES, KEYS, SCHEMA or STATS."""
    __slots__ = ("what",)

    def __init__(self, what):
        self.what = what


class Define(Clause):
    """``DEFINE name(params) AS text``; statement is the parsed text."""
    __slots__ = ("name", "params", "text", "statement")

    def __init__(self, name, params, text, statement):
        self.name = name
        self.params = params
        self.text = text
        self.statement = statement


class Run(Clause):
    __slots__ = ("name", "args")

    def __init__(self, name, args):
        self.name = name
        self.args = args


class DropQuery(Clause):
    __slots__ = ("name",)

    def __init__(self, name):
        self.name = name


class CreateTrigger(Clause):
    """``CREATE TRIGGER name ON event (var:label)[.key] DO text``; event is CREATE, DELETE or SET."""
    __slots__ = ("name", "event", "var", "label", "key", "text", "statement")

    def __init__(self, name, event, var, label, key, text, statement):
        self.name = name
        self.event = event
        self.var = var
        self.label = label
        self.key = key
        self.text = text
        self.statement = statement


class DropTrigger(Clause):
    __slots__ = ("name",)

    def __init__(self, name):
        self.name = name


class CheckpointCommand(Clause):
    """CHECKPOINT, RESTORE, DIFF or DROP CHECKPOINT (action) with a checkpoint name."""
    __slots__ = ("action", "name")

    def __init__(self, action, name):
        self.action = action
        self.name = name


class GraphCommand(Clause):
    """CREATE GRAPH, DROP GRAPH, USE or COPY GRAPH name TO target (action)."""
    __slots__ = ("action", "name", "target")

    def __init__(self, action, name, target=None):
        self.action = action
        self.name = name
        self.target = target


class Rename(Clause):
    """RENAME LABEL/TYPE old TO new, or RENAME KEY on an owner (("label"|"type", name))."""
    __slots__ = ("what", "old", "new", "owner")

    def __init__(self, what, old, new, owner=None):
        self.what = what
        self.old = old
        self.new = new
        self.owner = owner


class SecurityCommand(Clause):
    """CREATE ROLE name; CREATE USER name ROLE role; GRANT/REVOKE kind ON label TO/FROM role.

    For GRANT and REVOKE, label is None for ``ON *``.
    """
    __slots__ = ("action", "name", "role", "kind", "label")

    def __init__(self, action, name=None, role=None, kind=None, label=None):
        self.action = action
        self.name = name
        self.role = role
        self.kind = kind
        self.label = label


class Integrity(Clause):
    """CHECK or REPAIR (action)."""
    __slots__ = ("action",)

    def __init__(self, action):
        self.action = action


class Dump(Clause):
    __slots__ = ()


class ShowIndexes(Clause):
    __slots__ = ()


class Query(Node):
    """A whole statement: clauses run in order, each feeding rows to the next.

    offset is where its text starts within the statement that holds it
    (stored queries and triggers are statements inside statements).
    """
    __slots__ = ("clauses", "offset", "output", "output_pos", "profile")

    def __init__(self, clauses):
        self.clauses = clauses
        self.offset = 0
        self.output = None       # "csv", "json", "count" or None (a table)
        self.output_pos = None
        self.profile = False


class Union(Node):
    """``part UNION [ALL] part ...``; each part is a Query ending in RETURN."""
    __slots__ = ("parts", "all", "offset", "output", "output_pos", "profile")

    def __init__(self, parts, all):
        self.parts = parts
        self.all = all
        self.offset = 0
        self.output = None
        self.output_pos = None
        self.profile = False
