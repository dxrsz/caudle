"""Runs a parsed statement against the graph.

A statement is a pipeline of clauses. Rows (dicts from variable name to
value) flow from one clause to the next; the first clause receives a
single empty row.
"""

import contextlib
import functools

from . import ast
from .errors import QueryError, QuiverError
from . import csvdata, functions
from .evaluator import AGG, Context, Evaluator, truth
from .graph import Graph, Node, Relationship, Path
from .matcher import Matcher
from .output import Result, Stats
from .parser import contains_aggregate
from .semantic import pattern_variables
from .values import check_property_value, distinct_key, order_compare, type_name


@contextlib.contextmanager
def place(node):
    """Gives errors raised inside without a place the place of node."""
    try:
        yield
    except QuiverError as err:
        if err.pos is None:
            err.pos = ast.position(node)
        raise


class Executor:
    random = None   # functions.Random for rand(n); set by the session
    def __init__(self, db, params=None, data=None, today=None, checkpoints=None, user=None, budget=None):
        self.db = db
        self.graph = graph = db.graph   # the graph in use: all writes go here
        self.user = user                # security.Principal, or None for no restrictions
        self.visible = None if user is None or user.is_admin else user.can_read
        self.ctx = Context(graph, params, today, self.visible)
        self.ctx.budget = budget
        self.ctx.random = Executor.random
        self.budget = budget
        self.ev = Evaluator(self.ctx)
        self.stats = Stats()
        self.columns = None
        self.column_keys = None  # internal row keys of the columns when names repeat
        self.matcher = Matcher(graph, self.ev, self.visible)
        self.scope = []      # named variables currently in scope, in order of introduction
        self.deleted_nodes = []
        self.data = data or []   # lines following the statement (LOAD CSV)
        self.text = None         # plain output lines (DUMP)
        self.events = []         # (kind, node, key, old value) for triggers
        self.positions = True    # whether places in the text mean anything (not when nested)
        self.profile = None      # list of [CLAUSE, ROWS, DETAIL] while profiling
        self.checkpoints = checkpoints
        self._before_where = None

    def run(self, statement):
        """Runs a Query or Union; returns a Result."""
        if statement.profile:
            self.profile = []
        self._check_admin(statement)
        columns, rows = self._run_statement(statement)
        self._fire_triggers()
        if self.budget is not None:
            self.budget.check_rows(len(rows))
            self.budget.check_changes(self.stats.changes())
        self._check_deletions()
        self.graph.check_constraints(self._evaluate_plain)
        if statement.output is not None and columns is None:
            raise QueryError("only a statement that returns rows can be output as " + statement.output,
                             statement.output_pos)
        result = Result(columns, rows, self.stats, self.text, statement.output)
        result.profile = self.profile
        return result

    def nested(self, params):
        """An executor for a stored query or trigger run as part of this statement.

        Its errors have no place in this statement's text, so it reports none.
        """
        sub = Executor(self.db, params, today=self.ctx.today, user=self.user, budget=self.budget)
        sub.stats = self.stats
        sub.deleted_nodes = self.deleted_nodes
        sub.events = self.events
        sub.positions = False
        return sub

    def run_nested(self, statement, params, row=None):
        """Runs a stored query as part of this statement; returns its rows as dicts."""
        sub = self.nested(params)
        try:
            columns, rows = sub._run_statement(statement, row)
        except QuiverError as e:
            e.pos = None
            raise
        finally:
            self.graph.cause = None
        if columns is None:
            return []
        return [dict(zip(columns, r)) for r in rows]

    def _run_statement(self, statement, row=None):
        if isinstance(statement, ast.Union):
            columns = None
            rows = []
            for i, part in enumerate(statement.parts):
                if i and self.profile is not None:
                    union_entry = ["UNION ALL" if statement.all else "UNION", 0,
                                   "UNION ALL" if statement.all else "UNION"]
                    self.profile.append(union_entry)
                part_columns, part_rows = self._run_query(part, row)
                if columns is not None and part_columns != columns:
                    raise QueryError("all parts of a UNION must return the same column names")
                columns = part_columns
                rows.extend(part_rows)
            if not statement.all:
                seen = set()
                unique = []
                for row in rows:
                    key = tuple(distinct_key(v) for v in row)
                    if key not in seen:
                        seen.add(key)
                        unique.append(row)
                rows = unique
            if self.profile is not None:
                for entry in self.profile:
                    if entry[0] in ("UNION", "UNION ALL") and entry[1] == 0:
                        entry[1] = len(rows)
            return columns, rows
        return self._run_query(statement, row)

    def _run_query(self, query, row=None):
        """Runs one single query; returns (columns or None, rows as lists)."""
        self.columns = None
        self.column_keys = None
        self.scope = list(row or {})
        rows = [dict(row or {})]
        if len(query.clauses) == 1 and isinstance(query.clauses[0], ast.Call) \
                and query.clauses[0].yields is None:
            clause = query.clauses[0]
            rows = self._call(clause, rows)
            self.columns = self._call_names(clause)
            return self.columns, [[r[c] for c in self.columns] for r in rows]
        for clause in query.clauses:
            handler = getattr(self, "_" + type(clause).__name__.lower(), None)
            if handler is None:
                raise QueryError("unsupported clause %s" % type(clause).__name__)
            self._before_where = None
            rows = handler(clause, rows)
            self._update_scope(clause)
            if self.profile is not None:
                self._profile_clause(clause, rows)
        if self.columns is None:
            return None, []
        keys = self.column_keys or self.columns
        return self.columns, [[r[k] for k in keys] for r in rows]

    def _profile_clause(self, clause, rows):
        detail = clause.text or ""
        if clause.where_text is not None:
            self.profile.append([clause_keyword(clause), self._before_where, cut(detail)])
            self.profile.append(["WHERE", len(rows), cut(clause.where_text)])
        else:
            self.profile.append([clause_keyword(clause), len(rows), cut(detail)])

    def _update_scope(self, clause):
        if isinstance(clause, (ast.Match, ast.Create, ast.Merge)):
            for v in pattern_variables(clause.pattern):
                if v not in self.scope:
                    self.scope.append(v)
        elif isinstance(clause, ast.Subquery):
            for v in self._subquery_columns:
                if v not in self.scope:
                    self.scope.append(v)
        elif isinstance(clause, ast.Call):
            for v in self._call_names(clause):
                if v not in self.scope:
                    self.scope.append(v)
        elif isinstance(clause, (ast.Unwind, ast.LoadCsv)):
            if clause.var not in self.scope:
                self.scope.append(clause.var)
        elif isinstance(clause, ast.With):
            self.scope = list(self._with_names)

    # ------------------------------------------------------------ clauses

    def _return(self, clause, rows):
        """RETURN may repeat a column name (RETURN rand(9), rand(9)); repeats are
        kept apart internally under keys that cannot clash with a name."""
        proj = clause.projection
        items = self._expand_star(proj.star, proj.items, rows)
        self.columns = [item.name for item in items]
        keyed = []
        seen = set()
        for i, item in enumerate(items):
            if item.name in seen:
                item = ast.ProjectionItem(item.expr, "%s\0%d" % (item.name, i), item.aliased)
            seen.add(item.name)
            keyed.append(item)
        self.column_keys = [item.name for item in keyed]
        return self._project(proj, keyed, rows)

    def _with(self, clause, rows):
        proj = clause.projection
        items = self._expand_star(proj.star, proj.items, rows)
        self._column_names(items)
        self._with_names = [item.name for item in items]
        out = self._project(proj, items, rows)
        if clause.where is not None:
            self._before_where = len(out)
            out = [r for r in out if truth(self.ev.eval(clause.where, r)) is True]
        return out

    def _project(self, proj, items, rows):
        """Projects rows through items, then DISTINCT, ORDER BY, SKIP and LIMIT."""
        projected = []   # (output row, environment for ORDER BY)
        if any(contains_aggregate(item.expr) for item in items):
            rows = self._aggregate(items, rows)
        for row in rows:
            out = {item.name: self.ev.eval(item.expr, row) for item in items}
            env = out if proj.distinct else dict(row, **out)
            projected.append((out, env))
        if proj.distinct:
            seen = set()
            unique = []
            for out, env in projected:
                key = tuple(distinct_key(out[item.name]) for item in items)
                if key not in seen:
                    seen.add(key)
                    unique.append((out, env))
            projected = unique
        if proj.order_by:
            projected = self._sort(proj.order_by, items, projected)
        skip = self._count(proj.skip, "SKIP")
        limit = self._count(proj.limit, "LIMIT")
        if skip:
            projected = projected[skip:]
        if limit is not None:
            projected = projected[:limit]
        return [out for out, env in projected]

    def _aggregate(self, items, rows):
        """Groups rows by the non-aggregate items; returns one row per group.

        Each returned row is the group's first input row plus, under AGG,
        the result of every aggregate call in the items.
        """
        keys = [item for item in items if not contains_aggregate(item.expr)]
        calls = [n for item in items for n in ast.walk(item.expr)
                 if isinstance(n, ast.FunctionCall) and functions.is_aggregate(n.name)]

        def new_group(row):
            return row, [functions.make_aggregate(c) for c in calls]

        groups = {}
        for row in rows:
            key = tuple(distinct_key(self.ev.eval(item.expr, row)) for item in keys)
            group = groups.get(key)
            if group is None:
                group = groups[key] = new_group(row)
            for call, acc in zip(calls, group[1]):
                if call.filter is not None and truth(self.ev.eval(call.filter, row), "FILTER") is not True:
                    continue
                if call.star:
                    acc.add(1)
                    continue
                extra = [self.ev.eval(arg, row) for arg in call.args[1:]]
                extra += [self.ev.eval(s.expr, row) for s in call.order_by]
                with place(call):
                    acc.offer(self.ev.eval(call.args[0], row), *extra)
        if not keys and not groups:
            groups[()] = new_group({})
        out = []
        for first, accs in groups.values():
            r = dict(first)
            r[AGG] = {id(c): acc.result() for c, acc in zip(calls, accs)}
            out.append(r)
        return out

    def _sort(self, order_by, items, projected):
        keyed = []
        for out, env in projected:
            keys = []
            for sort in order_by:
                for item in items:
                    if item.expr == sort.expr:
                        keys.append(out[item.name])
                        break
                else:
                    keys.append(self.ev.eval(sort.expr, env))
            keyed.append((keys, out, env))
        directions = [s.descending for s in order_by]

        def cmp(x, y):
            for a, b, desc in zip(x[0], y[0], directions):
                c = order_compare(a, b)
                if c:
                    return -c if desc else c
            return 0
        keyed.sort(key=functools.cmp_to_key(cmp))
        return [(out, env) for _, out, env in keyed]

    def _count(self, expr, what):
        if expr is None:
            return None
        v = self.ev.eval(expr, {})
        if type(v) is not int or v < 0:
            raise QueryError("%s must be a non-negative integer" % what, ast.position(expr))
        return v

    def _expand_star(self, star, items, rows):
        if not star:
            return items
        names = sorted(self.scope)
        return [ast.ProjectionItem(ast.Variable(n), n, False) for n in names] + list(items)

    def _column_names(self, items):
        names = [item.name for item in items]
        seen = set()
        for n in names:
            if n in seen:
                raise QueryError("duplicate column name %s" % n)
            seen.add(n)
        return names

    def _call_names(self, clause):
        from .procedures import lookup
        if clause.yields is None:
            return list(lookup(clause.name, self.graph).columns)
        return [alias for _, alias in clause.yields]

    def _call(self, clause, rows):
        from .procedures import lookup
        proc = lookup(clause.name, self.graph)
        yields = clause.yields or [(c, c) for c in proc.columns]
        out = []
        for row in rows:
            args = [self.ev.eval(a, row) for a in clause.args]
            with place(clause):
                results = proc.call(self, args)
            for result in results:
                r = dict(row)
                for column, alias in yields:
                    r[alias] = result[column]
                if clause.where is not None and truth(self.ev.eval(clause.where, r)) is not True:
                    continue
                out.append(r)
        return out

    def _subquery(self, clause, rows):
        imports = clause.imports
        out = []
        for row in rows:
            sub = self.nested(self.ctx.params)
            sub.positions = self.positions
            start = row if any(imports) else {}
            if isinstance(clause.statement, ast.Union):
                columns, results = sub._run_statement(clause.statement, start)
            else:
                columns, results = sub._run_query(clause.statement, start)
            if columns is None:
                out.append(row)
                continue
            for values in results:
                merged = dict(row)
                merged.update(zip(columns, values))
                out.append(merged)
        self._subquery_columns = columns_of(clause)
        return out

    def _foreach(self, clause, rows):
        saved_scope = list(self.scope)
        for row in rows:
            items = self.ev.eval(clause.source, row)
            if items is None:
                continue
            if type(items) is not list:
                raise QueryError("FOREACH expected a List, not %s" % type_name(items), ast.position(clause))
            for x in items:
                inner = [dict(row, **{clause.var: x})]
                for c in clause.clauses:
                    inner = getattr(self, "_" + type(c).__name__.lower())(c, inner)
        self.scope = saved_scope
        return rows

    def _loadcsv(self, clause, rows):
        records = csvdata.parse(self.data, clause.headers)
        out = []
        for row in rows:
            for rec in records:
                r = dict(row)
                r[clause.var] = rec
                out.append(r)
        return out

    def _unwind(self, clause, rows):
        out = []
        for row in rows:
            value = self.ev.eval(clause.expr, row)
            if value is None:
                continue
            items = value if type(value) is list else [value]
            for x in items:
                r = dict(row)
                r[clause.var] = x
                out.append(r)
        return out

    def _match(self, clause, rows):
        matcher = self.matcher
        if clause.graph is not None:
            matcher = Matcher(self.db.get(clause.graph), self.ev, self.visible)
        out = []
        matched = 0
        for row in rows:
            found = False
            for r in matcher.match(clause.pattern, row):
                matched += 1
                if clause.where is not None and truth(self.ev.eval(clause.where, r)) is not True:
                    continue
                found = True
                out.append(r)
            if clause.optional and not found:
                r = dict(row)
                for var in pattern_variables(clause.pattern):
                    r.setdefault(var, None)
                out.append(r)
        self._before_where = matched
        return out

    def _create(self, clause, rows):
        out = []
        for row in rows:
            row = dict(row)
            for part in clause.pattern:
                self._create_part(part, row)
            out.append(row)
        return out

    def _merge(self, clause, rows):
        out = []
        part = clause.part
        for row in rows:
            for el in part.elements:
                props = self.matcher._props(el.props, row)
                for k, v in (props or {}).items():
                    if v is None:
                        raise QueryError("cannot merge using null property value for %s" % k, ast.position(el))
            matches = list(self.matcher.match([part], row))
            if matches:
                for m in matches:
                    for item in clause.on_match:
                        self._set_item(item, m)
                    out.append(m)
            else:
                r = dict(row)
                self._create_part(part, r, merge=True)
                for item in clause.on_create:
                    self._set_item(item, r)
                out.append(r)
        return out

    def _create_part(self, part, row, merge=False):
        for rel_pat in part.rels:
            self._check_creatable_rel(rel_pat, row, merge)
        nodes = [self._create_node(p, row) for p in part.nodes]
        rels = []
        for i, rel_pat in enumerate(part.rels):
            a, b = nodes[i], nodes[i + 1]
            self._writable(a)
            self._writable(b)
            self._may_write(a.labels, "create relationship :" + rel_pat.types[0] + " from node")
            self._may_write(b.labels, "create relationship :" + rel_pat.types[0] + " to node")
            if rel_pat.direction == "in":
                a, b = b, a
            props = self._properties(rel_pat.props, row)
            rel = self.graph.create_relationship(rel_pat.types[0], a, b, props)
            self.stats.relationships_created += 1
            self.stats.properties_set += len(rel.properties)
            if rel_pat.var is not None:
                row[rel_pat.var] = rel
            rels.append(rel)
        if part.var is not None:
            row[part.var] = Path(nodes, rels)
        return nodes

    def _check_creatable_rel(self, rel_pat, row, merge=False):
        if rel_pat.var is not None and rel_pat.var in row:
            raise QueryError("variable %s already declared" % rel_pat.var, ast.position(rel_pat))
        if rel_pat.direction == "both" and not merge:
            raise QueryError("only directed relationships can be created", ast.position(rel_pat))
        if len(rel_pat.types) != 1:
            raise QueryError("a created relationship needs exactly one type", ast.position(rel_pat))
        if rel_pat.length is not None:
            raise QueryError("variable length relationships cannot be created", ast.position(rel_pat))

    def _create_node(self, pat, row):
        if pat.var is not None and pat.var in row:
            existing = row[pat.var]
            if pat.labels or pat.props is not None:
                raise QueryError("variable %s already declared" % pat.var, ast.position(pat))
            if type(existing) is not Node:
                raise QueryError("variable %s is not a Node" % pat.var, ast.position(pat))
            return existing
        props = self._properties(pat.props, row)
        self._may_write(pat.labels, "create node")
        self.graph.cause = self._place(pat)
        node = self.graph.create_node(pat.labels, props)
        self.events.append(("CREATE", node, None, None))
        self.stats.nodes_created += 1
        self.stats.labels_added += len(node.labels)
        self.stats.properties_set += len(node.properties)
        if pat.var is not None:
            row[pat.var] = node
        return node

    def _properties(self, expr, row):
        if expr is None:
            return {}
        m = self.ev.eval(expr, row)
        if type(m) is not dict:
            raise QueryError("properties must be a Map, not %s" % type_name(m))
        for v in m.values():
            check_property_value(v)
        return m

    # ------------------------------------------------------------ SET / REMOVE

    def _set(self, clause, rows):
        for row in rows:
            for item in clause.items:
                with place(item):
                    self._set_item(item, row)
        return rows

    def _snapshot_eval(self, expr, row):
        self.ctx.snapshot = True
        try:
            return self.ev.eval(expr, row)
        finally:
            self.ctx.snapshot = False

    def _set_item(self, item, row):
        self.graph.cause = self._place(item)
        if isinstance(item, ast.SetProperty):
            target = self._snapshot_eval(item.subject, row)
            value = check_property_value(self._snapshot_eval(item.value, row))
            if target is None:
                return
            self._require_entity(target, "SET")
            self._assign(target, item.key, value)
        elif isinstance(item, ast.SetProperties):
            target = self._variable(item.var, row)
            value = self._snapshot_eval(item.value, row)
            if target is None:
                return
            self._require_entity(target, "SET")
            if isinstance(value, (Node, Relationship)):
                value = dict(self.ctx.graph.properties_before(value))
            if value is None:
                value = {}
            if type(value) is not dict:
                raise QueryError("SET expected a Map, not %s" % type_name(value))
            for v in value.values():
                check_property_value(v)
            if not item.merge:
                for key in list(target.properties):
                    if value.get(key) is None:
                        self._assign(target, key, None)
            for key, v in value.items():
                self._assign(target, key, v)
        else:
            target = self._variable(item.var, row)
            if target is None:
                return
            if type(target) is not Node:
                raise QueryError("labels can only be set on a Node, not %s" % type_name(target))
            self._writable(target)
            self._may_write(target.labels | set(item.labels), "change node")
            for label in item.labels:
                if self.graph.add_label(target, label):
                    self.stats.labels_added += 1

    def _assign(self, target, key, value):
        old = target.properties.get(key)
        if value is None:
            if not self.graph.remove_property(target, key):
                return
            self.stats.properties_removed += 1
        else:
            self.graph.set_property(target, key, value)
            self.stats.properties_set += 1
        if type(target) is Node:
            self.events.append(("SET", target, key, old))

    def _remove(self, clause, rows):
        for row in rows:
            for item in clause.items:
                with place(item):
                    self._remove_item(item, row)
        return rows

    def _remove_item(self, item, row):
        self.graph.cause = self._place(item)
        if isinstance(item, ast.RemoveProperty):
            target = self.ev.eval(item.subject, row)
            if target is None:
                return
            self._require_entity(target, "REMOVE")
            self._assign(target, item.key, None)
        else:
            target = self._variable(item.var, row)
            if target is None:
                return
            if type(target) is not Node:
                raise QueryError("labels can only be removed from a Node, not %s" % type_name(target))
            self._writable(target)
            self._may_write(target.labels, "change node")
            for label in item.labels:
                if self.graph.remove_label(target, label):
                    self.stats.labels_removed += 1

    # ------------------------------------------------------------ DELETE

    def _delete(self, clause, rows):
        for row in rows:
            for expr in clause.exprs:
                with place(expr):
                    self._delete_value(self.ev.eval(expr, row), clause.detach, self._place(expr))
        return rows

    def _delete_value(self, value, detach, pos=None):
        if value is None:
            return
        if isinstance(value, (Node, Relationship)):
            self._writable(value)
            self._may_change(value, "delete")
        if type(value) is Node:
            if detach:
                for rel in list(value.out_rels.values()) + list(value.in_rels.values()):
                    self._may_change(rel, "delete")
                    if self.graph.delete_relationship(rel):
                        self.stats.relationships_deleted += 1
            if self.graph.delete_node(value):
                self.stats.nodes_deleted += 1
                self.deleted_nodes.append((value, pos))
                self.events.append(("DELETE", value, None, None))
        elif type(value) is Relationship:
            if self.graph.delete_relationship(value):
                self.stats.relationships_deleted += 1
        elif type(value) is Path:
            for rel in value.relationships:
                self._delete_value(rel, detach, pos)
            for node in value.nodes:
                self._delete_value(node, detach, pos)
        else:
            raise QueryError("DELETE expected a Node, Relationship or Path, not %s" % type_name(value))

    def _check_deletions(self):
        for node, pos in self.deleted_nodes:
            if node.out_rels or node.in_rels:
                raise QueryError("cannot delete n%d because it still has relationships" % node.id, pos)

    # ------------------------------------------------------------ schema

    def _createindex(self, clause, rows):
        if clause.text_index:
            self.graph.create_text_index(clause.label, clause.key)
        else:
            self.graph.create_index(clause.label, clause.key)
        self.stats.indexes_added += 1
        return rows

    def _dropindex(self, clause, rows):
        if clause.text_index:
            self.graph.drop_text_index(clause.label, clause.key)
        else:
            self.graph.drop_index(clause.label, clause.key)
        self.stats.indexes_removed += 1
        return rows

    def _createconstraint(self, clause, rows):
        self.graph.create_constraint(self._constraint(clause), self._evaluate_plain)
        self.stats.constraints_added += 1
        return rows

    def _dropconstraint(self, clause, rows):
        self.graph.drop_constraint(self._constraint(clause))
        self.stats.constraints_removed += 1
        return rows

    def _showconstraints(self, clause, rows):
        self.columns = ["LABEL", "PROPERTY", "KIND", "DETAIL"]
        cs = sorted(self.graph.constraints.values(), key=lambda c: c.sort_key())
        return [{"LABEL": c.label, "PROPERTY": c.key or "-", "KIND": c.kind, "DETAIL": c.detail or "-"}
                for c in cs]

    @staticmethod
    def _constraint(clause):
        from .graph import Constraint
        return Constraint(clause.label, clause.key, clause.kind, clause.detail, clause.var, clause.expr)

    def _evaluate_plain(self, expr, row):
        """Evaluates an expression on current values (for check constraints)."""
        try:
            return Evaluator(Context(self.graph, {}, self.ctx.today)).eval(expr, row)
        except QuiverError as e:
            e.pos = None
            raise

    def _show(self, clause, rows):
        g = self.graph
        what = clause.what
        if what == "LABELS":
            counts = {}
            for n in g.nodes.values():
                for l in n.labels:
                    counts[l] = counts.get(l, 0) + 1
            self.columns = ["LABEL", "NODES"]
            return [{"LABEL": l, "NODES": counts[l]} for l in sorted(counts)]
        if what == "TYPES":
            counts = {}
            for r in g.relationships.values():
                counts[r.type] = counts.get(r.type, 0) + 1
            self.columns = ["TYPE", "RELATIONSHIPS"]
            return [{"TYPE": t, "RELATIONSHIPS": counts[t]} for t in sorted(counts)]
        if what == "KEYS":
            nodes, rels = {}, {}
            for n in g.nodes.values():
                for k in n.properties:
                    nodes[k] = nodes.get(k, 0) + 1
            for r in g.relationships.values():
                for k in r.properties:
                    rels[k] = rels.get(k, 0) + 1
            self.columns = ["KEY", "NODES", "RELATIONSHIPS"]
            return [{"KEY": k, "NODES": nodes.get(k, 0), "RELATIONSHIPS": rels.get(k, 0)}
                    for k in sorted(set(nodes) | set(rels))]
        if what == "USERS":
            self.columns = ["USER", "ROLE"]
            users = self.db.security.users
            return [{"USER": u, "ROLE": users[u]} for u in sorted(users)]
        if what == "ROLES":
            self.columns = ["ROLE", "USERS"]
            sec = self.db.security
            return [{"ROLE": r, "USERS": sum(1 for u in sec.users.values() if u == r)} for r in sorted(sec.roles)]
        if what == "GRANTS":
            self.columns = ["ROLE", "ACCESS", "ON"]
            return self.db.security.grant_rows()
        if what == "GRAPHS":
            self.columns = ["NAME", "NODES", "RELATIONSHIPS", "IN USE"]
            return [{"NAME": name, "NODES": len(gr.nodes), "RELATIONSHIPS": len(gr.relationships),
                     "IN USE": "*" if name == self.db.current else ""}
                    for name, gr in sorted(self.db.graphs.items())]
        if what == "CHECKPOINTS":
            self.columns = ["NAME", "NODES", "RELATIONSHIPS"]
            return self.checkpoints.rows() if self.checkpoints else []
        if what == "TRIGGERS":
            self.columns = ["NAME", "EVENT", "LABEL", "PROPERTY", "ACTION"]
            return [{"NAME": t.name, "EVENT": t.event, "LABEL": t.label, "PROPERTY": t.key,
                     "ACTION": t.text} for t in g.triggers.values()]
        if what == "QUERIES":
            self.columns = ["NAME", "PARAMETERS", "QUERY"]
            return [{"NAME": q.name, "PARAMETERS": list(q.params), "QUERY": q.text}
                    for q in (g.stored_queries[n] for n in sorted(g.stored_queries))]
        if what == "SCHEMA":
            counts = {}
            for r in g.relationships.values():
                for a in sorted(r.start.labels) or ["-"]:
                    for b in sorted(r.end.labels) or ["-"]:
                        key = (a, r.type, b)
                        counts[key] = counts.get(key, 0) + 1
            self.columns = ["FROM", "TYPE", "TO", "COUNT"]
            return [{"FROM": a, "TYPE": t, "TO": b, "COUNT": counts[(a, t, b)]}
                    for (a, t, b) in sorted(counts)]
        # STATS
        labels = set()
        for n in g.nodes.values():
            labels |= n.labels
        types = {r.type for r in g.relationships.values()}
        self.columns = ["NODES", "RELATIONSHIPS", "LABELS", "TYPES", "INDEXES", "CONSTRAINTS"]
        return [{"NODES": len(g.nodes), "RELATIONSHIPS": len(g.relationships), "LABELS": len(labels),
                 "TYPES": len(types), "INDEXES": len(g.indexes) + len(g.text_indexes), "CONSTRAINTS": len(g.constraints)}]

    # ------------------------------------------------------------ triggers

    MAX_TRIGGER_DEPTH = 10

    def _fire_triggers(self):
        """Runs the triggers that this statement's changes fired, round by round."""
        triggers = self.graph.triggers
        depth = 0
        while self.events and triggers:
            events, self.events = self.events, []
            depth += 1
            if depth > self.MAX_TRIGGER_DEPTH:
                raise QueryError("triggers nested more than %d deep" % self.MAX_TRIGGER_DEPTH)
            for trigger in list(triggers.values()):
                for node, old in self._trigger_matches(trigger, events):
                    params = {}
                    if trigger.event == "SET":
                        params = {"old": old, "new": node.properties.get(trigger.key)}
                    self.graph.reset_snapshot()
                    self.run_nested(trigger.statement, params, {trigger.var: node})

    @staticmethod
    def _trigger_matches(trigger, events):
        """(node, old value) once per node the trigger applies to, in order of first event."""
        seen = {}
        for kind, node, key, old in events:
            if kind != trigger.event or node.id in seen:
                continue
            if kind == "SET" and key != trigger.key:
                continue
            if kind != "DELETE" and node.deleted:
                continue
            if trigger.label not in node.labels:
                continue
            seen[node.id] = (node, old)
        return list(seen.values())

    def _createtrigger(self, clause, rows):
        from .semantic import check
        params = dict.fromkeys(["old", "new"]) if clause.event == "SET" else {}
        try:
            check(clause.statement, params, self.graph, scope={clause.var})
        except QuiverError as e:
            if e.pos is not None:
                e.pos += clause.statement.offset
            raise
        self.graph.create_trigger(clause)
        self.stats.triggers_added += 1
        return rows

    def _droptrigger(self, clause, rows):
        self.graph.drop_trigger(clause.name)
        self.stats.triggers_removed += 1
        return rows

    # ------------------------------------------------------------ stored queries

    def _define(self, clause, rows):
        from .procedures import StoredQuery
        from .semantic import check
        calls = {n.name for n in ast.walk(clause.statement) if isinstance(n, (ast.Call, ast.Run))}
        if clause.name in calls:
            raise QueryError("a stored query cannot call itself")
        try:
            columns = check(clause.statement, dict.fromkeys(clause.params), self.graph)
        except QuiverError as e:
            if e.pos is not None:
                e.pos += clause.statement.offset
            raise
        seen = set()
        pending = list(calls)
        while pending:
            name = pending.pop()
            if name == clause.name:
                raise QueryError("a stored query cannot call itself")
            if name in seen or name not in self.graph.stored_queries:
                continue
            seen.add(name)
            pending.extend(self.graph.stored_queries[name].calls())
        self.graph.define_query(StoredQuery(clause.name, clause.params, clause.text, clause.statement, columns))
        self.stats.queries_added += 1
        return rows

    def _dropquery(self, clause, rows):
        self.graph.drop_query(clause.name)
        self.stats.queries_removed += 1
        return rows

    def _run(self, clause, rows):
        from .procedures import lookup
        proc = lookup(clause.name, self.graph, stored_only=True)
        args = [self.ev.eval(a, {}) for a in clause.args]
        with place(clause):
            proc.check_arity(len(args))
        out = self.run_nested(proc.statement, dict(zip(proc.params, args)))
        self.columns = list(proc.columns) if proc.columns else None
        return out

    def _rename(self, clause, rows):
        from . import rename
        if clause.what == "label":
            nodes, rels = rename.rename_label(self.db, clause.old, clause.new)
        elif clause.what == "type":
            nodes, rels = rename.rename_type(self.db, clause.old, clause.new)
        else:
            nodes, rels = rename.rename_key(self.db, clause.owner[0], clause.owner[1], clause.old, clause.new)
        self.stats.nodes_changed += nodes
        self.stats.relationships_changed += rels
        return rows

    def _securitycommand(self, clause, rows):
        a = clause.action
        if a == "CREATE ROLE":
            self.db.change_security(lambda sec: sec.create_role(clause.name))
            self.text = ["role created"]
        elif a == "CREATE USER":
            self.db.change_security(lambda sec: sec.create_user(clause.name, clause.role))
            self.text = ["user created"]
        else:
            grant = a == "GRANT"
            self.db.change_security(lambda sec: sec.change_access(grant, clause.kind, clause.label, clause.role))
            self.text = ["granted" if grant else "revoked"]
        return rows

    def _integrity(self, clause, rows):
        from . import integrity
        if clause.action == "CHECK":
            problems = integrity.database_problems(self.db, self.checkpoints, self._evaluator_for)
        else:
            problems = integrity.repair(self.graph, self._evaluate_plain)
        self.text = problems or ["ok"]
        return rows

    def _evaluator_for(self, graph):
        def evaluate(expr, row):
            return Evaluator(Context(graph, {}, self.ctx.today)).eval(expr, row)
        return evaluate

    def _graphcommand(self, clause, rows):
        db = self.db
        if clause.action == "CREATE":
            db.create_graph(clause.name)
            self.text = ["graph created"]
        elif clause.action == "DROP":
            db.drop_graph(clause.name)
            self.text = ["graph dropped"]
        elif clause.action == "COPY":
            db.copy_graph(clause.name, clause.target)
            self.text = ["graph copied"]
        else:
            db.use(clause.name)
            self.text = ["using " + clause.name]
        return rows

    def _checkpointcommand(self, clause, rows):
        from .checkpoints import Checkpoints, diff
        if self.checkpoints is None:
            self.checkpoints = Checkpoints()
        store = self.checkpoints
        if clause.action in ("CHECKPOINT", "RESTORE") and self.db.in_transaction:
            raise QueryError("%s cannot be used inside a transaction" % clause.action, ast.position(clause))
        if clause.action == "CHECKPOINT":
            store.save(clause.name, self.db)
            self.text = ["checkpoint saved"]
        elif clause.action == "RESTORE":
            self.db.restore(store.get(clause.name))
            self.text = ["checkpoint restored"]
        elif clause.action == "DROP":
            store.drop(clause.name)
            self.text = ["checkpoint dropped"]
        else:
            changes = diff(store.get(clause.name).graphs.get(self.db.current, Graph()), self.graph)
            if not changes:
                self.text = ["no differences"]
            else:
                self.columns = ["CHANGE", "KIND", "ID", "DETAIL"]
                return changes
        return rows

    def _dump(self, clause, rows):
        from .dump import dump
        self.text = dump(self.graph)
        return rows

    def _showindexes(self, clause, rows):
        self.columns = ["LABEL", "PROPERTY", "ENTRIES", "KIND"]
        found = [(label, key, "value", index) for (label, key), index in self.graph.indexes.items()]
        found += [(label, key, "text", index) for (label, key), index in self.graph.text_indexes.items()]
        found.sort(key=lambda f: f[:3])
        return [{"LABEL": label, "PROPERTY": key, "ENTRIES": index.size, "KIND": kind}
                for label, key, kind, index in found]

    def _variable(self, name, row):
        return self.ev.eval(ast.Variable(name), row)

    def _place(self, node):
        return ast.position(node) if self.positions else None

    def _require_entity(self, target, what):
        if not isinstance(target, (Node, Relationship)):
            raise QueryError("%s expected a Node or Relationship, not %s" % (what, type_name(target)))
        self._writable(target)
        self._may_change(target, "change")

    def _may_write(self, labels, attempt):
        if self.user is not None and not self.user.can_write(labels):
            from .security import describe_labels
            raise QueryError("permission denied: %s%s" % (attempt, (" " + describe_labels(labels)) if labels else ""))

    def _may_change(self, entity, verb):
        """Checks write access to a node, or to both nodes of a relationship."""
        if self.user is None:
            return
        if type(entity) is Node:
            self._may_write(entity.labels, verb + " node")
        else:
            self._may_write(entity.start.labels, "%s relationship :%s from node" % (verb, entity.type))
            self._may_write(entity.end.labels, "%s relationship :%s to node" % (verb, entity.type))

    ADMIN_ONLY = (ast.CreateIndex, ast.DropIndex, ast.CreateConstraint, ast.DropConstraint, ast.Define,
                  ast.DropQuery, ast.CreateTrigger, ast.DropTrigger, ast.Rename, ast.Dump,
                  ast.SecurityCommand)

    def _check_admin(self, statement):
        if self.user is None or self.user.is_admin:
            return
        parts = statement.parts if isinstance(statement, ast.Union) else [statement]
        for part in parts:
            for clause in part.clauses:
                name = admin_command(clause)
                if name is not None:
                    raise QueryError("permission denied: " + name)

    @property
    def read_view(self):
        """The graph as this statement's user may read it (for algorithms)."""
        if self.visible is None:
            return self.graph
        from .graph import GraphView
        return GraphView(self.graph, self.visible)

    def _writable(self, entity):
        """Writes go only to the graph in use."""
        if not self.graph.owns(entity) and not entity.deleted:
            raise QueryError("%s belongs to another graph; only the graph in use can be changed"
                             % ("n%d" % entity.id if type(entity) is Node else "e%d" % entity.id))



def columns_of(clause):
    """The names a CALL { } subquery returns."""
    statement = clause.statement
    part = statement.parts[0] if isinstance(statement, ast.Union) else statement
    return [item.name for item in part.clauses[-1].projection.items] \
        if isinstance(part.clauses[-1], ast.Return) and not part.clauses[-1].projection.star else []


PROFILE_DETAIL_WIDTH = 40


def cut(text):
    """Clause text for PROFILE: at most 40 characters, then '...' if there was more."""
    if len(text) > PROFILE_DETAIL_WIDTH:
        return text[:PROFILE_DETAIL_WIDTH] + "..."
    return text


def clause_keyword(clause):
    if isinstance(clause, ast.Match):
        return "OPTIONAL MATCH" if clause.optional else "MATCH"
    if isinstance(clause, ast.Delete):
        return "DETACH DELETE" if clause.detach else "DELETE"
    if isinstance(clause, (ast.Call, ast.Subquery)):
        return "CALL"
    if isinstance(clause, ast.LoadCsv):
        return "LOAD CSV"
    return type(clause).__name__.upper()


def admin_command(clause):
    """The name of the admin-only command a clause is, or None if anyone may run it."""
    if isinstance(clause, ast.GraphCommand):
        return None if clause.action == "USE" else clause.action + " GRAPH"
    if isinstance(clause, ast.CheckpointCommand):
        return None if clause.action == "DIFF" else \
            ("DROP CHECKPOINT" if clause.action == "DROP" else clause.action)
    if isinstance(clause, ast.SecurityCommand):
        return clause.action
    if isinstance(clause, (ast.CreateIndex, ast.DropIndex)):
        verb = "CREATE" if type(clause) is ast.CreateIndex else "DROP"
        return verb + (" TEXT" if clause.text_index else "") + " INDEX"
    names = {ast.CreateConstraint: "CREATE CONSTRAINT", ast.DropConstraint: "DROP CONSTRAINT",
             ast.Define: "DEFINE", ast.DropQuery: "DROP QUERY", ast.CreateTrigger: "CREATE TRIGGER",
             ast.DropTrigger: "DROP TRIGGER", ast.Rename: "RENAME", ast.Dump: "DUMP"}
    if isinstance(clause, ast.Integrity):
        return "REPAIR" if clause.action == "REPAIR" else None
    return names.get(type(clause))
