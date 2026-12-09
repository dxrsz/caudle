"""Runtime values: classification, printing, equality and ordering.

Values are plain Python objects:
    None            null
    bool            boolean
    int             integer (64-bit range enforced by arithmetic)
    float           float
    str             string
    list            list
    dict            map
    graph.Node / graph.Relationship / Path  graph entities
Note that bool is a subclass of int in Python, so always test with
``type(v) is int`` (see ``is_int``) rather than isinstance.
"""

import datetime
import math

from .errors import QueryError
from .graph import Node, Relationship, Path

INT_MIN = -(1 << 63)
INT_MAX = (1 << 63) - 1


def check_int(v):
    """Raises if an integer result falls outside the 64-bit range."""
    if v < INT_MIN or v > INT_MAX:
        raise QueryError("integer overflow")
    return v


def is_int(v):
    return type(v) is int


def is_float(v):
    return type(v) is float


def is_number(v):
    t = type(v)
    return t is int or t is float


def is_bool(v):
    return type(v) is bool


def is_string(v):
    return type(v) is str


def is_list(v):
    return type(v) is list


def is_map(v):
    return type(v) is dict


def type_name(v):
    """The Cypher type name, used in error messages."""
    if v is None:
        return "Null"
    t = type(v)
    if t is bool:
        return "Boolean"
    if t is int:
        return "Integer"
    if t is float:
        return "Float"
    if t is str:
        return "String"
    if t is list:
        return "List"
    if t is dict:
        return "Map"
    if t is Node:
        return "Node"
    if t is Relationship:
        return "Relationship"
    if t is Path:
        return "Path"
    if t is datetime.date:
        return "Date"
    return t.__name__


# ---------------------------------------------------------------- printing

def format_float(f):
    if math.isnan(f):
        return "NaN"
    if math.isinf(f):
        return "Infinity" if f > 0 else "-Infinity"
    s = "%.6f" % f
    s = s.rstrip("0")
    if s.endswith("."):
        s += "0"
    if s == "-0.0":
        s = "0.0"
    return s


_STRING_ESCAPES = {'"': '\\"', "\\": "\\\\", "\n": "\\n", "\t": "\\t", "\r": "\\r",
                   "\b": "\\b", "\f": "\\f"}


def format_string(s):
    return '"' + "".join(_STRING_ESCAPES.get(c, c) for c in s) + '"'


def format_key(k):
    return k


def format_map(m):
    return "{" + ", ".join("%s: %s" % (format_key(k), format_value(m[k])) for k in sorted(m)) + "}"


def format_value(v):
    if v is None:
        return "null"
    t = type(v)
    if t is bool:
        return "true" if v else "false"
    if t is int:
        return str(v)
    if t is float:
        return format_float(v)
    if t is str:
        return format_string(v)
    if t is list:
        return "[" + ", ".join(format_value(x) for x in v) + "]"
    if t is dict:
        return format_map(v)
    if t is Node:
        return format_node(v)
    if t is Relationship:
        return format_relationship(v)
    if t is Path:
        return format_path(v)
    if t is datetime.date:
        from .temporal import format_date
        return format_date(v)
    raise TypeError("cannot format %r" % (v,))


def format_node(node):
    s = "(n%d" % node.id
    for label in sorted(node.labels):
        s += ":" + label
    if node.properties:
        s += " " + format_map(node.properties)
    return s + ")"


def format_relationship(rel, with_properties=True):
    s = "[e%d:%s" % (rel.id, rel.type)
    if with_properties and rel.properties:
        s += " " + format_map(rel.properties)
    return s + "]"


def format_path(path):
    """Nodes (as bare ids) and relationships (id and type) in order, as in
    ``(n1)-[e1:KNOWS]->(n2)<-[e4:LIKES]-(n3)``."""
    parts = ["(n%d)" % path.nodes[0].id]
    for i, rel in enumerate(path.relationships):
        if rel.start is path.nodes[i]:
            parts.append("-" + format_relationship(rel, False) + "->")
        else:
            parts.append("<-" + format_relationship(rel, False) + "-")
        parts.append("(n%d)" % path.nodes[i + 1].id)
    return "".join(parts)


# ---------------------------------------------------------------- equality

def equals(a, b):
    """Cypher ``=``: True, False or None (unknown)."""
    if a is None or b is None:
        return None
    ta, tb = type(a), type(b)
    if ta in (int, float) and tb in (int, float):
        return a == b
    if ta is not tb:
        return False
    if ta is list:
        if len(a) != len(b):
            return False
        unknown = False
        for x, y in zip(a, b):
            r = equals(x, y)
            if r is False:
                return False
            if r is None:
                unknown = True
        return None if unknown else True
    if ta is dict:
        if set(a) != set(b):
            return False
        unknown = False
        for k in a:
            r = equals(a[k], b[k])
            if r is False:
                return False
            if r is None:
                unknown = True
        return None if unknown else True
    if ta is Node or ta is Relationship:
        return a.id == b.id
    if ta is Path:
        return [x.id for x in a.nodes] == [x.id for x in b.nodes] and \
            [x.id for x in a.relationships] == [x.id for x in b.relationships]
    return a == b


def compare(a, b):
    """Cypher ``<`` family: -1, 0, 1, or None when the values are not comparable."""
    if a is None or b is None:
        return None
    ta, tb = type(a), type(b)
    if ta in (int, float) and tb in (int, float):
        if (ta is float and math.isnan(a)) or (tb is float and math.isnan(b)):
            return None
        return (a > b) - (a < b)
    if ta is not tb:
        return None
    if ta is str or ta is bool or ta is datetime.date:
        return (a > b) - (a < b)
    if ta is list:
        for x, y in zip(a, b):
            c = compare(x, y)
            if c is None:
                return None
            if c != 0:
                return c
        return (len(a) > len(b)) - (len(a) < len(b))
    return None


# ---------------------------------------------------------------- total order (ORDER BY)

def _order_rank(v):
    if v is None:
        return 8
    t = type(v)
    if t is int or t is float:
        return 7
    if t is bool:
        return 6
    if t is str:
        return 5
    if t is datetime.date:
        return 4.5
    if t is Path:
        return 4
    if t is list:
        return 3
    if t is Relationship:
        return 2
    if t is Node:
        return 1
    if t is dict:
        return 0
    return 9


def order_compare(a, b):
    """Total order used by ORDER BY (ascending): -1, 0 or 1."""
    ra, rb = _order_rank(a), _order_rank(b)
    if ra != rb:
        return -1 if ra < rb else 1
    if ra == 8:
        return 0
    if ra == 7:
        an, bn = type(a) is float and math.isnan(a), type(b) is float and math.isnan(b)
        if an or bn:
            return (an > bn) - (an < bn)
        return (a > b) - (a < b)
    if ra in (6, 5, 4.5):
        return (a > b) - (a < b)
    if ra in (1, 2):
        return (a.id > b.id) - (a.id < b.id)
    if ra == 3:
        return _order_sequence(a, b)
    if ra == 4:
        return _order_sequence(_path_items(a), _path_items(b))
    if ra == 0:
        ka, kb = sorted(a), sorted(b)
        c = _order_sequence(ka, kb)
        if c:
            return c
        return _order_sequence([a[k] for k in ka], [b[k] for k in kb])
    return 0


def _path_items(p):
    items = [p.nodes[0]]
    for r, n in zip(p.relationships, p.nodes[1:]):
        items.extend((r, n))
    return items


def _order_sequence(a, b):
    for x, y in zip(a, b):
        c = order_compare(x, y)
        if c:
            return c
    return (len(a) > len(b)) - (len(a) < len(b))


# ---------------------------------------------------------------- equivalence (DISTINCT, grouping)

def distinct_key(v):
    """A hashable key such that equivalent values (as DISTINCT sees them) share it."""
    if v is None:
        return ("null",)
    t = type(v)
    if t is bool:
        return ("bool", v)
    if t is int or t is float:
        if t is float and math.isnan(v):
            return ("nan",)
        return ("num", v)
    if t is str:
        return ("str", v)
    if t is list:
        return ("list", tuple(distinct_key(x) for x in v))
    if t is dict:
        return ("map", tuple((k, distinct_key(v[k])) for k in sorted(v)))
    if t is Node:
        return ("node", v.id)
    if t is Relationship:
        return ("rel", v.id)
    if t is datetime.date:
        return ("date", v.toordinal())
    if t is Path:
        return ("path", tuple(n.id for n in v.nodes), tuple(r.id for r in v.relationships))
    return ("other", id(v))


# ---------------------------------------------------------------- storable values

_SCALAR_TYPES = (bool, int, float, str, datetime.date)


def check_property_value(v):
    """Raises unless v can be stored as a property (null means 'remove')."""
    if v is None or type(v) in _SCALAR_TYPES:
        return v
    if type(v) is list:
        kinds = set()
        for x in v:
            if type(x) not in _SCALAR_TYPES:
                raise QueryError("cannot store a List containing %s as a property value" % type_name(x))
            kinds.add(float if type(x) is int else type(x))
        if len(kinds) > 1:
            raise QueryError("cannot store a List of mixed types as a property value")
        return v
    raise QueryError("cannot store a %s as a property value" % type_name(v))
