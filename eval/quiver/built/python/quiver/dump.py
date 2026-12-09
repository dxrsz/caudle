"""DUMP: statements that rebuild the graph in an empty database.

Nodes are numbered by their position in the dump (which is the number they
get when the dump is replayed into an empty database), so dumping a
rebuilt graph gives the same text again.
"""

import datetime
import re

from .values import format_value

_PLAIN_NAME = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")


def quote_name(name):
    if _PLAIN_NAME.match(name):
        return name
    return "`" + name.replace("`", "``") + "`"


def literal(value):
    """A value written so that the parser reads it back."""
    if type(value) is list:
        return "[" + ", ".join(literal(v) for v in value) + "]"
    if type(value) is datetime.date:
        return 'date("%s")' % format_value(value)
    return format_value(value)


def properties(props):
    if not props:
        return ""
    return " {" + ", ".join("%s: %s" % (quote_name(k), literal(props[k])) for k in sorted(props)) + "}"


def dump(graph):
    lines = []
    for (label, key) in sorted(graph.indexes):
        if (label, key) not in graph.constraint_indexes:
            lines.append("CREATE INDEX ON :%s(%s)" % (quote_name(label), quote_name(key)))
    for (label, key) in sorted(graph.text_indexes):
        lines.append("CREATE TEXT INDEX ON :%s(%s)" % (quote_name(label), quote_name(key)))
    for c in sorted(graph.constraints.values(), key=lambda c: c.sort_key()):
        var = "n"
        if c.kind == "check":
            var, rule = c.var, c.detail
        else:
            prop = "n." + quote_name(c.key)
            rule = {"unique": "%s IS UNIQUE" % prop, "exists": "exists(%s)" % prop,
                    "type": "%s IS %s" % (prop, c.detail)}[c.kind]
        lines.append("CREATE CONSTRAINT ON (%s:%s) ASSERT %s" % (quote_name(var), quote_name(c.label), rule))
    for q in _definition_order(graph.stored_queries):
        lines.append("DEFINE %s(%s) AS %s" % (quote_name(q.name), ", ".join(quote_name(p) for p in q.params), q.text))
    position = {}
    for i, node in enumerate(graph.nodes.values(), 1):
        position[node.id] = i
        labels = "".join(":" + quote_name(l) for l in sorted(node.labels))
        props = dict(node.properties)
        props["_id"] = i
        lines.append("CREATE (%s%s)" % (labels, properties(props)))
    for rel in graph.relationships.values():
        lines.append("MATCH (a {_id: %d}), (b {_id: %d}) CREATE (a)-[:%s%s]->(b)"
                     % (position[rel.start.id], position[rel.end.id], quote_name(rel.type),
                        properties(rel.properties)))
    if graph.nodes:
        lines.append("MATCH (n) REMOVE n._id")
    # Triggers last, so that replaying the dump does not fire them.
    for t in graph.triggers.values():
        target = "(%s:%s)" % (quote_name(t.var), quote_name(t.label))
        if t.key is not None:
            target += "." + quote_name(t.key)
        lines.append("CREATE TRIGGER %s ON %s %s DO %s" % (quote_name(t.name), t.event, target, t.text))
    return lines


def _definition_order(stored):
    """Stored queries by name, except that a query comes after those it calls."""
    done = []
    placed = set()

    def place(name, visiting):
        if name in placed or name not in stored or name in visiting:
            return
        visiting.add(name)
        for dep in sorted(stored[name].calls()):
            place(dep, visiting)
        placed.add(name)
        done.append(stored[name])
    for name in sorted(stored):
        place(name, set())
    return done
