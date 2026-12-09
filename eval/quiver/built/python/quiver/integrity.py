"""CHECK, REPAIR and deliberate damage (:debug corrupt) for support."""

from . import ast
from .errors import QuiverError, QueryError
from .graph import Constraint, PropertyIndex, TextIndex, words_of
from .values import distinct_key


# ---------------------------------------------------------------- checking

def graph_problems(graph, evaluate):
    """Problems with one graph's relationships, indexes, constraints and triggers."""
    problems = []
    for rel in graph.relationships.values():
        for end, node in (("start", rel.start), ("end", rel.end)):
            if graph.nodes.get(node.id) is not node:
                problems.append("relationship e%d has a missing %s node n%d" % (rel.id, end, node.id))
    for (label, key) in sorted(graph.indexes):
        problems += index_problems(graph, graph.indexes[(label, key)])
    for (label, key) in sorted(graph.text_indexes):
        problems += text_index_problems(graph, graph.text_indexes[(label, key)])
    problems += constraint_problems(graph, evaluate)
    for name, trigger in graph.triggers.items():
        problems += text_problems("trigger", name, trigger.text, graph)
    return problems


def _expected(graph, index):
    return {node.id: node for node in graph.nodes_with_labels([index.label]) if index.covers(node)}


def index_problems(graph, index):
    where = "index :%s(%s)" % (index.label, index.key)
    expected = _expected(graph, index)
    actual = {}
    for value_key, bucket in index.entries.items():
        for nid, node in bucket.items():
            actual[nid] = (value_key, node)
    problems = []
    for nid in sorted(set(expected) | set(actual)):
        if nid not in actual:
            problems.append("%s is missing n%d" % (where, nid))
        elif nid not in expected or actual[nid][1] is not expected[nid]:
            problems.append("%s has n%d, which it should not" % (where, nid))
        elif actual[nid][0] != distinct_key(expected[nid].properties[index.key]):
            problems.append("%s has n%d under the wrong value" % (where, nid))
    return problems


def text_index_problems(graph, index):
    where = "text index :%s(%s)" % (index.label, index.key)
    expected = _expected(graph, index)
    problems = []
    for nid in sorted(set(expected) | set(index.words)):
        if nid not in index.words:
            problems.append("%s is missing n%d" % (where, nid))
        elif nid not in expected:
            problems.append("%s has n%d, which it should not" % (where, nid))
        elif index.words[nid] != words_of(expected[nid].properties[index.key]):
            problems.append("%s has n%d under the wrong words" % (where, nid))
    return problems


def constraint_problems(graph, evaluate):
    problems = []
    for c in sorted(graph.constraints.values(), key=Constraint.sort_key):
        for node in graph.nodes_with_labels([c.label]):
            if graph._breaks(c, node, True, evaluate):
                problems.append("constraint %s is broken by n%d" % (c.describe(), node.id))
    return problems


def text_problems(what, name, text, graph):
    """A stored query's or trigger's text: does it parse, and do the procedures it calls exist?"""
    from .parser import parse
    from .procedures import lookup
    try:
        statement = parse(text)
    except QuiverError as e:
        return ["%s %s does not parse: %s" % (what, name, e.message)]
    problems = []
    for node in ast.walk(statement):
        if isinstance(node, (ast.Call, ast.Run)):
            try:
                lookup(node.name, graph, stored_only=isinstance(node, ast.Run))
            except QueryError:
                problems.append("%s %s calls unknown procedure %s" % (what, name, node.name))
    return problems


def query_problems(stored, graph):
    problems = []
    for name in sorted(stored):
        problems += text_problems("stored query", name, stored[name].text, graph)
    return problems


def database_problems(db, checkpoints, evaluate_in):
    """Every problem in the database: the graph in use, other graphs, checkpoints.

    evaluate_in(graph) gives an evaluate(expr, row) function reading that graph.
    """
    problems = graph_problems(db.graph, evaluate_in(db.graph))
    problems += query_problems(db.stored_queries, db.graph)
    for name in sorted(db.graphs):
        if name != db.current:
            g = db.graphs[name]
            problems += ["graph %s: %s" % (name, p) for p in graph_problems(g, evaluate_in(g))]
    if checkpoints is not None:
        for cp_name, snap in checkpoints.saved.items():
            for g_name in sorted(snap.graphs, key=lambda n: (n != snap.current, n)):
                g = snap.graphs[g_name]
                prefix = "checkpoint %s: " % cp_name if g_name == snap.current else \
                    "checkpoint %s, graph %s: " % (cp_name, g_name)
                problems += [prefix + p for p in graph_problems(g, evaluate_in(g))]
            problems += ["checkpoint %s: %s" % (cp_name, p)
                         for p in query_problems(snap.stored_queries, snap.graph)]
    return problems


# ---------------------------------------------------------------- repairing

def repair(graph, evaluate):
    """Rebuilds wrong indexes and removes relationships with a missing node.

    Returns report lines; constraint violations are reported, not fixed.
    """
    from .rename import _replace
    lines = []
    indexes = {}
    for key in sorted(graph.indexes):
        index = graph.indexes[key]
        if index_problems(graph, index):
            index = PropertyIndex(*key)
            for node in _expected(graph, index).values():
                index.add(node)
            lines.append("repaired index :%s(%s)" % key)
        indexes[key] = index
    _replace(graph, "indexes", indexes)
    texts = {}
    for key in sorted(graph.text_indexes):
        index = graph.text_indexes[key]
        if text_index_problems(graph, index):
            index = TextIndex(*key)
            for node in _expected(graph, index).values():
                index.add(node)
            lines.append("repaired text index :%s(%s)" % key)
        texts[key] = index
    _replace(graph, "text_indexes", texts)
    for rel in list(graph.relationships.values()):
        if graph.nodes.get(rel.start.id) is not rel.start or graph.nodes.get(rel.end.id) is not rel.end:
            graph.delete_relationship(rel)
            lines.append("removed relationship e%d" % rel.id)
    lines += [p + " (not repaired)" for p in constraint_problems(graph, evaluate)]
    return lines


# ---------------------------------------------------------------- damaging

def corrupt(graph, what, evaluate):
    """Damages the graph on purpose. Each change is recorded so a transaction can undo it."""
    if what == "index":
        if not graph.indexes:
            raise QueryError("there is no index to corrupt")
        index = graph.indexes[sorted(graph.indexes)[0]]
        entries = [(nid, k) for k, bucket in index.entries.items() for nid in bucket]
        if not entries:
            raise QueryError("the first index is empty")
        nid, k = min(entries)
        node = index.entries[k][nid]
        index.remove(node)
        graph._record(lambda: index.add(node))
        return
    if what == "edge":
        if not graph.relationships:
            raise QueryError("there is no relationship to corrupt")
        rel = graph.relationships[min(graph.relationships)]
        node = rel.end
        if graph.nodes.get(node.id) is not node:
            raise QueryError("the first relationship has already lost its end node")
        graph._unindex(node)
        del graph.nodes[node.id]

        def undo():
            graph.nodes[node.id] = node
            from .graph import _sort_by_id
            _sort_by_id(graph.nodes)
            graph._index(node)
        graph._record(undo)
        return
    if what == "constraint":
        if not graph.constraints:
            raise QueryError("there is no constraint to corrupt")
        c = sorted(graph.constraints.values(), key=Constraint.sort_key)[0]
        _break_constraint(graph, c, evaluate)
        return
    raise QueryError("unknown corruption " + what)


def _break_constraint(graph, c, evaluate):
    nodes = [n for n in graph.nodes_with_labels([c.label]) if c.key is None or c.key in n.properties]
    if not nodes:
        raise QueryError("no node to corrupt for constraint " + c.describe())
    node = nodes[0]
    if c.kind == "exists":
        graph.remove_property(node, c.key)
    elif c.kind == "unique":
        others = [n for n in nodes[1:] if distinct_key(n.properties[c.key]) !=
                  distinct_key(node.properties[c.key])]
        if not others:
            raise QueryError("cannot corrupt constraint %s: no other value to clash with" % c.describe())
        graph.set_property(node, c.key, others[0].properties[c.key])
    elif c.kind == "type":
        graph.set_property(node, c.key, 0 if c.detail == "STRING" else "corrupt")
    else:
        if c.key is None:
            raise QueryError("cannot corrupt constraint %s" % c.describe())
        props = node.properties
        had, old = c.key in props, props.get(c.key)
        for value in (-1, 0, -1000000000, 1000000000, "", "corrupt", False, True, 0.5):
            props[c.key] = value
            try:
                broken = graph._breaks(c, node, True, evaluate)
            finally:
                if had:
                    props[c.key] = old
                else:
                    del props[c.key]
            if broken:
                graph.set_property(node, c.key, value)
                return
        raise QueryError("cannot corrupt constraint %s: no value is known to break it" % c.describe())
