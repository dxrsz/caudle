"""Finds the ways a MATCH pattern fits the graph.

``match_pattern`` takes a row of existing bindings and yields one extended
row per match. Nodes are tried in creation order and relationships in
creation order, so results are deterministic. Within one pattern a
relationship is never used twice (Cypher's relationship isomorphism).
"""

from .errors import QueryError
from .graph import Node, Relationship, Path
from .values import equals, type_name


class Matcher:
    def __init__(self, graph, evaluator, visible=None):
        self.graph = graph
        self.ev = evaluator
        self.visible = visible   # node -> bool, or None when everything is visible

    def match(self, parts, row):
        """Yields rows extending ``row`` for each way all parts match."""
        yield from self._parts(parts, 0, dict(row), set())

    def _parts(self, parts, i, row, used):
        if i == len(parts):
            yield dict(row)
            return
        part = parts[i]
        for r, used2, path in self._part(part, row, used):
            if part.var is not None:
                if part.var in r and r[part.var] is not None:
                    # Path variables cannot be rebound; treat as an error like Neo4j.
                    raise QueryError("variable %s already defined" % part.var)
                r = dict(r)
                r[part.var] = path
            yield from self._parts(parts, i + 1, r, used2)

    # ------------------------------------------------------------ one chain

    def _part(self, part, row, used):
        """Yields (row, used_rels, Path) for one chain."""
        if part.shortest:
            yield from self._shortest(part, row, used)
            return
        elements = part.elements
        first = elements[0]
        for node in self._node_candidates(first, row):
            r = self._bind(row, first.var, node)
            if r is None:
                continue
            yield from self._extend(elements, 1, r, used, [node], [])

    def _extend(self, elements, i, row, used, nodes, rels):
        if i >= len(elements):
            yield row, used, Path(nodes, rels)
            return
        rel_pat = elements[i]
        node_pat = elements[i + 1]
        current = nodes[-1]
        if rel_pat.length is None:
            for rel, nxt in self._steps(current, rel_pat, row, used):
                if not self._node_ok(node_pat, nxt, row):
                    continue
                r = self._bind(row, rel_pat.var, rel)
                if r is None:
                    continue
                r = self._bind(r, node_pat.var, nxt)
                if r is None:
                    continue
                yield from self._extend(elements, i + 2, r, used | {rel.id}, nodes + [nxt], rels + [rel])
        else:
            lo, hi = rel_pat.length
            lo = 1 if lo is None else lo
            for seq, end_nodes in self._var_length(current, rel_pat, row, used, lo, hi):
                nxt = end_nodes[-1]
                if not self._node_ok(node_pat, nxt, row):
                    continue
                r = self._bind(row, rel_pat.var, list(seq))
                if r is None:
                    continue
                r = self._bind(r, node_pat.var, nxt)
                if r is None:
                    continue
                yield from self._extend(elements, i + 2, r, used | {x.id for x in seq},
                                        nodes + end_nodes[1:], rels + list(seq))

    def _shortest(self, part, row, used):
        """shortestPath / allShortestPaths: breadth-first from each start node."""
        start_pat, rel_pat, end_pat = part.elements
        hi = rel_pat.length[1]
        want_all = part.shortest == "all"
        for start in self._node_candidates(start_pat, row):
            r0 = self._bind(row, start_pat.var, start)
            if r0 is None:
                continue
            for seq, nodes in self._bfs(start, rel_pat, row, used, hi, want_all):
                end = nodes[-1]
                if not self._node_ok(end_pat, end, r0):
                    continue
                r = self._bind(r0, rel_pat.var, list(seq))
                if r is None:
                    continue
                r = self._bind(r, end_pat.var, end)
                if r is None:
                    continue
                yield r, used | {x.id for x in seq}, Path(nodes, seq)

    def _bfs(self, start, rel_pat, row, used, hi, want_all):
        """Yields shortest paths from start to each reachable node, nearest first.

        With want_all, every shortest path to each node; otherwise the first
        in order of relationship creation.
        """
        reached = {start.id: 0}
        level = [([], [start])]
        yield level[0]
        depth = 0
        while level and (hi is None or depth < hi):
            depth += 1
            nxt = []
            for seq, nodes in level:
                for rel, other in self._steps(nodes[-1], rel_pat, row, used | {x.id for x in seq}):
                    first = reached.get(other.id)
                    if first is None:
                        reached[other.id] = depth
                    elif not (want_all and first == depth):
                        continue
                    path = (seq + [rel], nodes + [other])
                    nxt.append(path)
                    yield path
            level = nxt

    def _var_length(self, start, rel_pat, row, used, lo, hi):
        """Yields (relationship list, node list including start) for each path of lo..hi hops.

        Shorter paths come first; paths of one length come in the order of
        their relationships' creation.
        """
        if hi is not None and hi < lo:
            return
        level = [([], [start])]
        depth = 0
        while level:
            if depth >= lo:
                for seq, nodes in level:
                    yield seq, nodes
            if hi is not None and depth >= hi:
                return
            nxt_level = []
            for seq, nodes in level:
                taken = used | {x.id for x in seq}
                for rel, nxt in self._steps(nodes[-1], rel_pat, row, taken):
                    nxt_level.append((seq + [rel], nodes + [nxt]))
            level = nxt_level
            depth += 1

    def _steps(self, node, rel_pat, row, used):
        """Relationships leaving ``node`` that fit rel_pat, with the node at the other end."""
        props = self._props(rel_pat.props, row)
        if rel_pat.direction == "out":
            cands = [(r, r.end) for r in node.out_rels.values()]
        elif rel_pat.direction == "in":
            cands = [(r, r.start) for r in node.in_rels.values()]
        else:
            seen = {}
            for r in node.out_rels.values():
                seen[r.id] = (r, r.end)
            for r in node.in_rels.values():
                if r.id not in seen:
                    seen[r.id] = (r, r.start)
            cands = [seen[k] for k in sorted(seen)]
        visible = self.visible
        budget = self.ev.ctx.budget
        for rel, other in sorted(cands, key=lambda c: c[0].id):
            if rel.id in used:
                continue
            if visible is not None and not visible(other):
                continue
            if budget is not None:
                budget.step()
            if rel_pat.types and rel.type not in rel_pat.types:
                continue
            if not _props_match(rel, props):
                continue
            yield rel, other

    # ------------------------------------------------------------ nodes

    def _node_candidates(self, pat, row):
        if pat.var is not None and pat.var in row:
            v = row[pat.var]
            if v is None:
                return []
            if type(v) is not Node:
                raise QueryError("variable %s is a %s, not a Node" % (pat.var, type_name(v)))
            return [v] if self._node_ok(pat, v, row) else []
        props = self._props(pat.props, row)
        index = self.graph.find_index(pat.labels, props) if props and pat.labels else None
        if index is not None:
            candidates = index.lookup(props[index.key])
        else:
            candidates = self.graph.nodes_with_labels(pat.labels)
        visible = self.visible
        return [n for n in candidates if _node_fits(n, pat.labels, props)
                and (visible is None or visible(n))]

    def _node_ok(self, pat, node, row):
        return _node_fits(node, pat.labels, self._props(pat.props, row))

    def _props(self, expr, row):
        if expr is None:
            return None
        m = self.ev.eval(expr, row)
        if m is None:
            return None
        if type(m) is not dict:
            raise QueryError("pattern properties must be a Map, not %s" % type_name(m))
        return m

    @staticmethod
    def _bind(row, var, value):
        """Binds var to value, or checks an existing binding agrees. None if it does not."""
        if var is None:
            return row
        if var in row:
            existing = row[var]
            if type(value) is list:
                ok = type(existing) is list and [x.id for x in existing] == [x.id for x in value]
            else:
                ok = existing is value
            return row if ok else None
        r = dict(row)
        r[var] = value
        return r


def _node_fits(node, labels, props):
    for label in labels:
        if label not in node.labels:
            return False
    return _props_match(node, props)


def _props_match(entity, props):
    if not props:
        return True
    for k, v in props.items():
        if equals(entity.properties.get(k), v) is not True:
            return False
    return True
