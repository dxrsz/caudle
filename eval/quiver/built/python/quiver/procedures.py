"""Procedures callable with ``CALL name(args) [YIELD ...]``.

Each procedure declares its result columns and is a function taking the
graph and the evaluated arguments, returning a list of rows (dicts keyed by
column name). Names are matched case-insensitively.
"""

from .errors import QueryError
from .values import type_name

PROCEDURES = {}


class Procedure:
    def __init__(self, name, columns, fn, min_args, max_args):
        self.name = name
        self.columns = columns
        self.fn = fn
        self.min_args = min_args
        self.max_args = max_args

    def check_arity(self, n):
        if not self.min_args <= n <= self.max_args:
            if self.min_args == self.max_args:
                raise QueryError("%s takes %d argument%s" % (self.name, self.min_args,
                                                              "" if self.min_args == 1 else "s"))
            raise QueryError("%s takes %d to %d arguments" % (self.name, self.min_args, self.max_args))

    def call(self, executor, args):
        self.check_arity(len(args))
        return self.fn(executor.read_view, *args)


def procedure(name, columns, min_args=0, max_args=None):
    def register(fn):
        PROCEDURES[name.lower()] = Procedure(name, columns, fn, min_args,
                                             min_args if max_args is None else max_args)
        return fn
    return register


class StoredQuery:
    """A query saved with DEFINE; callable like a procedure."""

    def __init__(self, name, params, text, statement, columns):
        self.name = name
        self.params = params
        self.text = text
        self.statement = statement
        self.columns = columns or []
        self.min_args = self.max_args = len(params)

    check_arity = Procedure.check_arity

    def calls(self):
        """Names of the procedures this query calls."""
        return {n.name for n in ast_walk(self.statement) if type(n).__name__ in ("Call", "Run")}

    def call(self, executor, args):
        self.check_arity(len(args))
        return executor.run_nested(self.statement, dict(zip(self.params, args)))


def ast_walk(node):
    from . import ast
    return ast.walk(node)


def lookup(name, graph=None, stored_only=False):
    """A built-in procedure or a stored query."""
    if not stored_only:
        proc = PROCEDURES.get(name.lower())
        if proc is not None:
            return proc
    if graph is not None and name in graph.stored_queries:
        return graph.stored_queries[name]
    raise QueryError(("unknown query " if stored_only else "unknown procedure ") + name)


def _optional_type(name, rel_type):
    if rel_type is not None and type(rel_type) is not str:
        raise QueryError("%s expected a String relationship type, not %s" % (name, type_name(rel_type)))
    return rel_type


def _rels(graph, rel_type=None):
    return [r for r in graph.relationships.values() if rel_type is None or r.type == rel_type]


# ---------------------------------------------------------------- algorithms

@procedure("algo.degree", ["node", "in", "out", "total"], 0, 1)
def degree(graph, rel_type=None):
    rel_type = _optional_type("algo.degree", rel_type)
    rows = []
    for node in graph.nodes.values():
        n_in = sum(1 for r in graph.in_rels(node) if rel_type is None or r.type == rel_type)
        n_out = sum(1 for r in graph.out_rels(node) if rel_type is None or r.type == rel_type)
        rows.append({"node": node, "in": n_in, "out": n_out, "total": n_in + n_out})
    return rows


def undirected_components(graph, rel_type=None):
    """Maps node id -> component number (1, 2, ... in order of earliest node)."""
    parent = {nid: nid for nid in graph.nodes}

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x
    for r in _rels(graph, rel_type):
        a, b = find(r.start.id), find(r.end.id)
        if a != b:
            parent[max(a, b)] = min(a, b)
    numbers = {}
    result = {}
    for nid in graph.nodes:
        root = find(nid)
        if root not in numbers:
            numbers[root] = len(numbers) + 1
        result[nid] = numbers[root]
    return result


@procedure("algo.components", ["node", "component"], 0, 1)
def components(graph, rel_type=None):
    rel_type = _optional_type("algo.components", rel_type)
    comp = undirected_components(graph, rel_type)
    return [{"node": n, "component": comp[n.id]} for n in graph.nodes.values()]


# ---------------------------------------------------------------- weighted paths

def _direction(name, value):
    if value is None:
        return "out"
    if value == "both":
        return "both"
    if value == "out":
        return "out"
    raise QueryError('%s direction must be "both"' % name)


def _weight(rel, key):
    """The cost of following rel, or None if it cannot be followed."""
    w = rel.properties.get(key)
    if type(w) not in (int, float) or w < 0 or w != w:
        return None
    return w


def _neighbours(graph, node, key, direction):
    rels = list(graph.out_rels(node))
    if direction == "both":
        rels += [r for r in graph.in_rels(node) if r.id not in node.out_rels]
        rels.sort(key=lambda r: r.id)
    for r in rels:
        w = _weight(r, key)
        if w is not None:
            yield r, r.other(node), w


def cheapest_paths(graph, source, key, direction):
    """Dijkstra from source. Returns {node id: (cost, nodes, rels)} for every reachable node.

    Ties on cost go to fewer relationships, then to the path found first.
    """
    import heapq
    best = {}
    heap = [(0, 0, 0, source.id, source, [source], [])]
    seq = 1
    while heap:
        cost, hops, _, nid, node, nodes, rels = heapq.heappop(heap)
        if nid in best:
            continue
        best[nid] = (cost, nodes, rels)
        for rel, other, w in _neighbours(graph, node, key, direction):
            if other.id in best:
                continue
            heapq.heappush(heap, (cost + w, hops + 1, seq, other.id, other, nodes + [other], rels + [rel]))
            seq += 1
    return best


def _check_node(name, v):
    from .graph import Node
    if type(v) is not Node:
        raise QueryError("%s expected a Node, not %s" % (name, type_name(v)))


@procedure("algo.dijkstra", ["path", "cost"], 3, 4)
def dijkstra(graph, source, target, key, direction=None):
    from .graph import Path
    if source is None or target is None:
        return []
    _check_node("algo.dijkstra", source)
    _check_node("algo.dijkstra", target)
    if type(key) is not str:
        raise QueryError("algo.dijkstra expected a String property name, not %s" % type_name(key))
    found = cheapest_paths(graph, source, key, _direction("algo.dijkstra", direction)).get(target.id)
    if found is None:
        return []
    cost, nodes, rels = found
    return [{"path": Path(nodes, rels), "cost": cost}]


@procedure("algo.distances", ["node", "cost"], 2, 3)
def distances(graph, source, key, direction=None):
    if source is None:
        return []
    _check_node("algo.distances", source)
    if type(key) is not str:
        raise QueryError("algo.distances expected a String property name, not %s" % type_name(key))
    best = cheapest_paths(graph, source, key, _direction("algo.distances", direction))
    order = sorted(best, key=lambda nid: (best[nid][0], nid))
    return [{"node": graph.nodes[nid], "cost": best[nid][0]} for nid in order]


# ---------------------------------------------------------------- ranking and structure

@procedure("algo.pagerank", ["node", "score"], 2)
def pagerank(graph, iterations, damping):
    if type(iterations) is not int or iterations < 0:
        raise QueryError("algo.pagerank iterations must be a non-negative integer")
    if type(damping) not in (int, float) or not 0 <= damping <= 1:
        raise QueryError("algo.pagerank damping must be between 0 and 1")
    nodes = list(graph.nodes.values())
    n = len(nodes)
    if n == 0:
        return []
    score = {node.id: 1.0 / n for node in nodes}
    out_degree = {node.id: len(list(graph.out_rels(node))) for node in nodes}
    for _ in range(iterations):
        dangling = sum(score[node.id] for node in nodes if not out_degree[node.id])
        new = {}
        for node in nodes:
            incoming = 0.0
            for rel in graph.in_rels(node):
                incoming += score[rel.start.id] / out_degree[rel.start.id]
            new[node.id] = (1.0 - damping) / n + damping * (incoming + dangling / n)
        score = new
    # Sort on a rounded score so that ties do not depend on the last bits of
    # floating-point arithmetic.
    order = sorted(nodes, key=lambda node: (-round(score[node.id], 9), node.id))
    return [{"node": node, "score": score[node.id]} for node in order]


@procedure("algo.triangles", ["node", "triangles"])
def triangles(graph):
    neighbours = {nid: set() for nid in graph.nodes}
    for r in graph.relationships.values():
        a, b = r.start.id, r.end.id
        if a != b:
            neighbours[a].add(b)
            neighbours[b].add(a)
    rows = []
    for node in graph.nodes.values():
        ns = sorted(neighbours[node.id])
        count = 0
        for i, x in enumerate(ns):
            nx = neighbours[x]
            for y in ns[i + 1:]:
                if y in nx:
                    count += 1
        rows.append({"node": node, "triangles": count})
    return rows


# ---------------------------------------------------------------- ordering

def _type_arg(name, rel_type):
    if type(rel_type) is not str:
        raise QueryError("%s expected a String relationship type, not %s" % (name, type_name(rel_type)))
    return rel_type


def _out(graph, node, rel_type):
    return [r for r in graph.out_rels(node) if r.type == rel_type]


def simple_cycles(graph, rel_type):
    """Every simple directed cycle as (nodes, rels), each starting at its earliest node;
    shortest first, then by relationship creation order."""
    found = []
    for start in graph.nodes.values():
        def walk(node, nodes, rels, on_path):
            for rel in _out(graph, node, rel_type):
                nxt = rel.end
                if nxt is start:
                    found.append((nodes + [start], rels + [rel]))
                elif nxt.id > start.id and nxt.id not in on_path:
                    on_path.add(nxt.id)
                    walk(nxt, nodes + [nxt], rels + [rel], on_path)
                    on_path.discard(nxt.id)
        walk(start, [start], [], {start.id})
    found.sort(key=lambda c: (len(c[1]), [r.id for r in c[1]]))
    return found


def _cycle_error(name, graph, rel_type):
    nodes, _ = simple_cycles(graph, rel_type)[0]
    return QueryError("%s found a cycle: %s" % (name, " -> ".join("n%d" % n.id for n in nodes)))


def _topological(name, graph, rel_type):
    """Nodes in topological order (earliest created first among the ready ones)."""
    import heapq
    indegree = {nid: 0 for nid in graph.nodes}
    for r in graph.relationships.values():
        if r.type == rel_type:
            indegree[r.end.id] += 1
    ready = [nid for nid, d in indegree.items() if d == 0]
    heapq.heapify(ready)
    order = []
    while ready:
        nid = heapq.heappop(ready)
        node = graph.nodes[nid]
        order.append(node)
        for rel in _out(graph, node, rel_type):
            indegree[rel.end.id] -= 1
            if indegree[rel.end.id] == 0:
                heapq.heappush(ready, rel.end.id)
    if len(order) < len(graph.nodes):
        raise _cycle_error(name, graph, rel_type)
    return order


@procedure("algo.toposort", ["node", "position"], 1)
def toposort(graph, rel_type):
    rel_type = _type_arg("algo.toposort", rel_type)
    return [{"node": n, "position": i} for i, n in enumerate(_topological("algo.toposort", graph, rel_type), 1)]


@procedure("algo.layers", ["node", "layer"], 1)
def layers(graph, rel_type):
    rel_type = _type_arg("algo.layers", rel_type)
    layer = {}
    for node in _topological("algo.layers", graph, rel_type):
        incoming = [layer[r.start.id] for r in graph.in_rels(node) if r.type == rel_type]
        layer[node.id] = max(incoming) + 1 if incoming else 1
    return [{"node": n, "layer": layer[n.id]} for n in graph.nodes.values()]


@procedure("algo.cycles", ["cycle"], 1)
def cycles(graph, rel_type):
    from .graph import Path
    rel_type = _type_arg("algo.cycles", rel_type)
    return [{"cycle": Path(nodes, rels)} for nodes, rels in simple_cycles(graph, rel_type)]


# ---------------------------------------------------------------- neighbourhoods

def neighbours(graph, node, rel_type=None, direction="both"):
    """Ids of the nodes next to node (itself excluded)."""
    out = set()
    if direction in ("both", "out"):
        out.update(r.end.id for r in graph.out_rels(node) if rel_type is None or r.type == rel_type)
    if direction in ("both", "in"):
        out.update(r.start.id for r in graph.in_rels(node) if rel_type is None or r.type == rel_type)
    out.discard(node.id)
    return out


@procedure("algo.bfs", ["node", "distance"], 2, 4)
def bfs(graph, start, depth, rel_type=None, direction=None):
    if start is None:
        return []
    _check_node("algo.bfs", start)
    if type(depth) is not int or depth < 0:
        raise QueryError("algo.bfs depth must be a non-negative integer")
    rel_type = _optional_type("algo.bfs", rel_type)
    if direction is None:
        direction = "both"
    if direction not in ("both", "out", "in"):
        raise QueryError('algo.bfs direction must be "out", "in" or "both"')
    distance = {start.id: 0}
    frontier = [start.id]
    for d in range(1, depth + 1):
        nxt = []
        for nid in frontier:
            for other in sorted(neighbours(graph, graph.nodes[nid], rel_type, direction)):
                if other not in distance:
                    distance[other] = d
                    nxt.append(other)
        frontier = nxt
    order = sorted(distance, key=lambda nid: (distance[nid], nid))
    return [{"node": graph.nodes[nid], "distance": distance[nid]} for nid in order]


def _jaccard(a_ids, b_ids):
    """The Jaccard score as an exact fraction (numerator, denominator)."""
    union = len(a_ids | b_ids)
    if union == 0:
        return (0, 1)
    return (len(a_ids & b_ids), union)


@procedure("algo.common", ["node"], 2)
def common(graph, a, b):
    if a is None or b is None:
        return []
    _check_node("algo.common", a)
    _check_node("algo.common", b)
    both = neighbours(graph, a) & neighbours(graph, b)
    return [{"node": graph.nodes[nid]} for nid in sorted(both)]


@procedure("algo.jaccard", ["score"], 2)
def jaccard(graph, a, b):
    if a is None or b is None:
        return []
    _check_node("algo.jaccard", a)
    _check_node("algo.jaccard", b)
    num, den = _jaccard(neighbours(graph, a), neighbours(graph, b))
    return [{"score": num / den}]


@procedure("algo.similar", ["node", "score"], 2)
def similar(graph, a, n):
    from fractions import Fraction
    if a is None:
        return []
    _check_node("algo.similar", a)
    if type(n) is not int or n < 0:
        raise QueryError("algo.similar count must be a non-negative integer")
    mine = neighbours(graph, a)
    scored = []
    for other in graph.nodes.values():
        if other is a:
            continue
        num, den = _jaccard(mine, neighbours(graph, other))
        if num:
            scored.append((Fraction(num, den), other))
    scored.sort(key=lambda s: (-s[0], s[1].id))
    return [{"node": node, "score": float(score)} for score, node in scored[:n]]



# ---------------------------------------------------------------- text search

def _parse_text_query(text):
    """Groups of alternatives: every group must match; within one, any alternative.

    An alternative is (word, is_prefix).
    """
    from .graph import words_of
    groups = []
    joining = False
    for raw in text.split():
        if raw == "OR":
            joining = bool(groups)
            continue
        prefix = raw.endswith("*")
        words = words_of(raw)
        if not words:
            continue
        term = [(w, False) for w in words[:-1]] + [(words[-1], prefix)]
        for i, alt in enumerate(term):
            if joining and i == 0:
                groups[-1].append(alt)
            else:
                groups.append([alt])
        joining = False
    return groups


def _occurrences(words, alt):
    word, prefix = alt
    if prefix:
        return sum(1 for w in words if w.startswith(word))
    return sum(1 for w in words if w == word)


@procedure("text.search", ["node", "score"], 1, 2)
def text_search(graph, query, label=None):
    if query is None:
        return []
    if type(query) is not str:
        raise QueryError("text.search expected a String, not %s" % type_name(query))
    if label is not None and type(label) is not str:
        raise QueryError("text.search expected a String label, not %s" % type_name(label))
    groups = _parse_text_query(query)
    if not groups:
        return []
    words = {}
    nodes = {}
    for (index_label, _), index in sorted(graph.text_indexes.items()):
        if label is not None and index_label != label:
            continue
        for nid, ws in index.words.items():
            if nid not in graph.nodes:
                continue
            words.setdefault(nid, []).extend(ws)
            nodes[nid] = index.nodes[nid]
    scored = []
    for nid, ws in words.items():
        total = 0
        for group in groups:
            count = sum(_occurrences(ws, alt) for alt in group)
            if count == 0:
                break
            total += count
        else:
            scored.append((total, nid))
    scored.sort(key=lambda s: (-s[0], s[1]))
    return [{"node": nodes[nid], "score": score} for score, nid in scored]
