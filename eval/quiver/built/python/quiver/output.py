"""Renders statement results as text, following the charter's conventions."""

import datetime

from .values import format_float, format_value, is_number


class Stats:
    """Counts of what a statement changed, in the order they are reported."""

    ORDER = [
        ("nodes_created", "created", "node", "nodes"),
        ("relationships_created", "created", "relationship", "relationships"),
        ("properties_set", "set", "property", "properties"),
        ("labels_added", "added", "label", "labels"),
        ("properties_removed", "removed", "property", "properties"),
        ("labels_removed", "removed", "label", "labels"),
        ("nodes_deleted", "deleted", "node", "nodes"),
        ("relationships_deleted", "deleted", "relationship", "relationships"),
        ("nodes_changed", "changed", "node", "nodes"),
        ("relationships_changed", "changed", "relationship", "relationships"),
        ("indexes_added", "added", "index", "indexes"),
        ("indexes_removed", "removed", "index", "indexes"),
        ("constraints_added", "added", "constraint", "constraints"),
        ("constraints_removed", "removed", "constraint", "constraints"),
        ("queries_added", "added", "query", "queries"),
        ("queries_removed", "removed", "query", "queries"),
        ("triggers_added", "added", "trigger", "triggers"),
        ("triggers_removed", "removed", "trigger", "triggers"),
    ]

    def __init__(self):
        for field, _, _, _ in self.ORDER:
            setattr(self, field, 0)

    CHANGES = ("nodes_created", "relationships_created", "properties_set", "labels_added",
               "properties_removed", "labels_removed", "nodes_deleted", "relationships_deleted")

    def changes(self):
        """How many things were created, set or deleted (for :limit changes)."""
        return sum(getattr(self, f) for f in self.CHANGES)

    def any(self):
        return any(getattr(self, f) for f, _, _, _ in self.ORDER)

    def summary(self):
        parts = []
        for field, verb, one, many in self.ORDER:
            n = getattr(self, field)
            if n:
                parts.append("%s %d %s" % (verb, n, one if n == 1 else many))
        return ", ".join(parts)


class Result:
    """What a statement produced: an optional table and the change counts."""

    def __init__(self, columns=None, rows=None, stats=None, text=None, output=None):
        self.columns = columns      # None when the statement returns nothing
        self.rows = rows or []
        self.stats = stats or Stats()
        self.text = text            # plain output lines (DUMP), printed as they are
        self.output = output        # None (table), "csv", "json" or "count"
        self.profile = None         # rows of the PROFILE table, if profiling


def render_table(columns, rows):
    cells = [[format_value(v) for v in row] for row in rows]
    right = [[is_number(v) for v in row] for row in rows]
    widths = [len(c) for c in columns]
    for row in cells:
        for i, c in enumerate(row):
            widths[i] = max(widths[i], len(c))
    lines = [_line([c.ljust(w) for c, w in zip(columns, widths)]),
             _line(["-" * w for w in widths])]
    if not rows:
        lines.append("(no rows)")
    for row, rflags in zip(cells, right):
        lines.append(_line([c.rjust(w) if r else c.ljust(w) for c, r, w in zip(row, rflags, widths)]))
    return lines


def _line(parts):
    return "  ".join(parts).rstrip()


def render(result):
    if result.text is not None:
        return list(result.text)
    lines = []
    if result.columns is not None:
        if result.output == "csv":
            lines.extend(render_csv(result.columns, result.rows))
        elif result.output == "json":
            lines.extend(render_json(result.columns, result.rows))
        elif result.output == "count":
            lines.append(str(len(result.rows)))
        else:
            lines.extend(render_table(result.columns, result.rows))
    if result.stats.any():
        lines.append(result.stats.summary())
    elif result.columns is None:
        lines.append("no changes")
    if result.profile is not None:
        lines.extend(render_table(["CLAUSE", "ROWS", "DETAIL"], result.profile))
    return lines


# ---------------------------------------------------------------- csv

def csv_cell(value):
    if value is None:
        return ""
    text = value if type(value) is str else format_value(value)
    return csv_quote(text)


def csv_quote(text):
    if any(c in text for c in ',"\n\r'):
        return '"' + text.replace('"', '""') + '"'
    return text


def render_csv(columns, rows):
    lines = [",".join(csv_quote(c) for c in columns)]
    for row in rows:
        lines.append(",".join(csv_cell(v) for v in row))
    return lines


# ---------------------------------------------------------------- json

def _json_string(s):
    import json
    return json.dumps(s, ensure_ascii=False)


def _json_scalar(v):
    if v is None:
        return "null"
    t = type(v)
    if t is bool:
        return "true" if v else "false"
    if t is int:
        return str(v)
    if t is float:
        text = format_float(v)
        return _json_string(text) if text in ("NaN", "Infinity", "-Infinity") else text
    if t is str:
        return _json_string(v)
    if t is datetime.date:
        return _json_string(format_value(v))
    return None


def json_structure(v):
    """Turns a value into JSON-shaped data: dicts (ordered), lists and scalars."""
    from .graph import Node, Relationship, Path
    t = type(v)
    if t is list:
        return [json_structure(x) for x in v]
    if t is dict:
        return {k: json_structure(v[k]) for k in sorted(v)}
    if t is Node:
        return {"id": "n%d" % v.id, "labels": sorted(v.labels), "properties": json_structure(v.properties)}
    if t is Relationship:
        return {"id": "e%d" % v.id, "type": v.type, "properties": json_structure(v.properties)}
    if t is Path:
        return {"nodes": [json_structure(n) for n in v.nodes],
                "relationships": [json_structure(r) for r in v.relationships]}
    return v


def json_lines(v, indent=0):
    """JSON text for JSON-shaped data, two spaces per level, as a list of lines."""
    pad = "  " * indent
    if type(v) is list:
        if not v:
            return ["[]"]
        out = ["["]
        for i, x in enumerate(v):
            sub = json_lines(x, indent + 1)
            sub[0] = pad + "  " + sub[0]
            if i < len(v) - 1:
                sub[-1] += ","
            out.extend(sub)
        out.append(pad + "]")
        return out
    if type(v) is dict:
        if not v:
            return ["{}"]
        out = ["{"]
        keys = list(v)
        for i, k in enumerate(keys):
            sub = json_lines(v[k], indent + 1)
            sub[0] = pad + "  " + _json_string(k) + ": " + sub[0]
            if i < len(keys) - 1:
                sub[-1] += ","
            out.extend(sub)
        out.append(pad + "}")
        return out
    return [_json_scalar(v)]


def render_json(columns, rows):
    data = [{c: json_structure(v) for c, v in zip(columns, row)} for row in rows]
    return json_lines(data)
