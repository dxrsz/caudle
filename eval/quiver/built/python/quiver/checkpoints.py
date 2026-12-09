"""Named snapshots of the whole database, and differences against them."""

from .errors import QueryError
from .values import format_node, format_relationship, format_value


class Checkpoints:
    """Kept by the session, outside the graph, so ROLLBACK does not touch them."""

    def __init__(self):
        self.saved = {}   # name -> Graph copy, in the order made

    def save(self, name, db):
        self.saved.pop(name, None)
        self.saved[name] = db.snapshot()

    def get(self, name):
        if name not in self.saved:
            raise QueryError("unknown checkpoint " + name)
        return self.saved[name]

    def drop(self, name):
        self.get(name)
        del self.saved[name]

    def rows(self):
        return [{"NAME": name, "NODES": len(s.graph.nodes), "RELATIONSHIPS": len(s.graph.relationships)}
                for name, s in self.saved.items()]


def diff(old, new):
    """Rows of CHANGE, KIND, ID, DETAIL describing how new differs from old."""
    rows = []
    for kind, before, after, fmt, details in (
            ("node", old.nodes, new.nodes, format_node, _node_changes),
            ("relationship", old.relationships, new.relationships, format_relationship, _rel_changes)):
        prefix = "n" if kind == "node" else "e"
        for i in sorted(set(before) | set(after)):
            if i not in before:
                rows.append(("added", kind, i, fmt(after[i])))
            elif i not in after:
                rows.append(("removed", kind, i, fmt(before[i])))
            else:
                changes = details(before[i], after[i])
                if changes:
                    rows.append(("changed", kind, i, ", ".join(changes)))
        rows = [r if type(r) is dict else
                {"CHANGE": r[0], "KIND": r[1], "ID": prefix + str(r[2]), "DETAIL": r[3]} for r in rows]
    return rows


def _property_changes(a, b):
    from .values import equals
    out = []
    for key in sorted(set(a) | set(b)):
        if key not in b:
            out.append("-" + key)
        elif key not in a:
            out.append("+%s: %s" % (key, format_value(b[key])))
        elif equals(a[key], b[key]) is not True or type(a[key]) is not type(b[key]):
            out.append("%s: %s -> %s" % (key, format_value(a[key]), format_value(b[key])))
    return out


def _node_changes(a, b):
    out = _property_changes(a.properties, b.properties)
    out += ["+" + label for label in sorted(b.labels - a.labels)]
    out += ["-" + label for label in sorted(a.labels - b.labels)]
    return out


def _rel_changes(a, b):
    return _property_changes(a.properties, b.properties)
