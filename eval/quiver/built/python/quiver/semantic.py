"""Checks a parsed statement before it runs.

Catches mistakes that must be reported even when no rows would reach the
offending expression, such as a variable that is never defined.
"""

from . import ast
from .errors import QueryError


def check(query, params=None, graph=None, scope=None):
    """Checks a statement; returns its result column names (None if it returns nothing).

    scope holds variables already bound when the statement starts (triggers).
    """
    if isinstance(query, ast.Union):
        columns = None
        for part in query.parts:
            Checker(graph).query(part)
            last = part.clauses[-1]
            if not isinstance(last, ast.Return):
                raise QueryError("each part of a UNION must end with RETURN")
            if last.projection.star:
                names = None
            else:
                names = [item.name for item in last.projection.items]
            if columns is not None and names is not None and names != columns:
                raise QueryError("all parts of a UNION must return the same column names")
            columns = names if columns is None else columns
    else:
        checker = Checker(graph)
        checker.scope = set(scope or ())
        checker.query(query)
        columns = checker.columns
    defining = isinstance(query, ast.Query) and query.clauses and \
        isinstance(query.clauses[0], (ast.Define, ast.CreateTrigger))
    if params is not None and not defining:
        for node in ast.walk(query):
            if isinstance(node, ast.Parameter) and node.name not in params:
                raise QueryError("parameter $%s is not set" % node.name, ast.position(node))
    return columns


def free_variables(expr):
    """Names an expression reads from its row, in order of first use."""
    return [v.name for v in free_variable_nodes(expr)]


def free_variable_nodes(expr):
    """The Variable nodes (first use of each name) an expression reads from its row."""
    out = []
    _free(expr, set(), out)
    return out


def _free(e, bound, out):
    if isinstance(e, ast.Variable):
        if e.name not in bound and all(v.name != e.name for v in out):
            out.append(e)
        return
    scoped = getattr(e, "scoped_variables", None)
    if scoped is not None:
        # Constructs that introduce their own variables (comprehensions and
        # the like) describe which children see which names.
        for child, names in scoped():
            _free(child, bound | set(names), out)
        return
    for c in ast.children(e):
        _free(c, bound, out)


class Checker:
    def __init__(self, graph=None):
        self.graph = graph
        self.scope = set()
        self.columns = None   # names returned by the final RETURN (or standalone CALL)

    def query(self, q):
        if len(q.clauses) == 1 and isinstance(q.clauses[0], ast.Call):
            self.columns = self._call(q.clauses[0])
            return
        for i, clause in enumerate(q.clauses):
            if isinstance(clause, ast.Return) and i != len(q.clauses) - 1:
                raise QueryError("RETURN must be the last clause")
            handler = getattr(self, "_" + type(clause).__name__.lower(), None)
            if handler is not None:
                handler(clause)
        last = q.clauses[-1] if q.clauses else None
        if isinstance(last, READING_CLAUSES):
            raise QueryError("a query cannot end with %s" % clause_name(last))

    def expr(self, e, scope=None):
        if e is None:
            return
        scope = self.scope if scope is None else scope
        for node in ast.walk(e):
            if isinstance(node, ast.PatternPredicate):
                for name in ast.pattern_part_variables(node.part):
                    if name not in scope:
                        raise QueryError("a pattern used as a condition cannot introduce new variables: %s"
                                         % name, ast.position(node))
        for v in free_variable_nodes(e):
            if v.name not in scope:
                raise QueryError("variable %s is not defined" % v.name, ast.position(v))

    def pattern(self, pattern, scope):
        for part in pattern:
            for el in part.elements:
                self.expr(el.props, scope)

    # ------------------------------------------------------------ clauses

    def _match(self, c):
        new = self.scope | set(pattern_variables(c.pattern))
        self.pattern(c.pattern, new)
        self.scope = new
        self.expr(c.where)

    def _call(self, c):
        from .procedures import lookup
        with_place(c, lambda: lookup(c.name, self.graph))
        proc = lookup(c.name, self.graph)
        for a in c.args:
            self.expr(a)
        if c.yields is None:
            names = list(proc.columns)
        else:
            names = []
            for column, alias in c.yields:
                if column not in proc.columns:
                    raise QueryError("%s has no column %s" % (proc.name, column), ast.position(c))
                names.append(alias)
        self.scope = self.scope | set(names)
        self.expr(c.where)
        return names

    def _run(self, c):
        from .procedures import lookup
        with_place(c, lambda: lookup(c.name, self.graph, stored_only=True))
        proc = lookup(c.name, self.graph, stored_only=True)
        for a in c.args:
            self.expr(a)
        self.columns = proc.columns

    def _subquery(self, c):
        statement = c.statement
        parts = statement.parts if isinstance(statement, ast.Union) else [statement]
        columns = None
        for part in parts:
            inner = Checker(self.graph)
            if isinstance(part.clauses[0], ast.With):
                inner.scope = set(self.scope)
            inner.query(part)
            if inner.columns is not None:
                if columns is not None and inner.columns != columns:
                    raise QueryError("all parts of a UNION must return the same column names",
                                     ast.position(c))
                columns = inner.columns
        for name in columns or []:
            if name in self.scope:
                raise QueryError("variable %s is already defined" % name, ast.position(c))
        self.scope = self.scope | set(columns or [])

    def _foreach(self, c):
        self.expr(c.source)
        outer = self.scope
        self.scope = outer | {c.var}
        for clause in c.clauses:
            handler = getattr(self, "_" + type(clause).__name__.lower(), None)
            if handler is not None:
                handler(clause)
        self.scope = outer

    def _loadcsv(self, c):
        self.scope = self.scope | {c.var}

    def _unwind(self, c):
        self.expr(c.expr)
        self.scope = self.scope | {c.var}

    def _create(self, c):
        new = self.scope | set(pattern_variables(c.pattern))
        self.pattern(c.pattern, new)
        self.scope = new

    def _merge(self, c):
        new = self.scope | set(pattern_variables(c.pattern))
        self.pattern(c.pattern, new)
        self.scope = new
        self._set(ast.Set(c.on_create))
        self._set(ast.Set(c.on_match))

    def _set(self, c):
        for item in c.items:
            if isinstance(item, ast.SetProperty):
                self.expr(item.subject)
                self.expr(item.value)
            elif isinstance(item, ast.SetProperties):
                self.expr(ast.Variable(item.var))
                self.expr(item.value)
            else:
                self.expr(ast.Variable(item.var))

    def _remove(self, c):
        for item in c.items:
            if isinstance(item, ast.RemoveProperty):
                self.expr(item.subject)
            else:
                self.expr(ast.Variable(item.var))

    def _delete(self, c):
        for e in c.exprs:
            self.expr(e)

    def _return(self, c):
        before = self.scope
        self.projection(c.projection)
        p = c.projection
        self.columns = (sorted(before) if p.star else []) + [item.name for item in p.items]

    def _with(self, c):
        for item in c.projection.items:
            if not item.aliased and not isinstance(item.expr, ast.Variable):
                raise QueryError("expression in WITH must be aliased (use AS)")
        self.scope = self.projection(c.projection, "WITH")
        self.expr(c.where)

    def projection(self, p, clause="RETURN"):
        """Checks a RETURN/WITH body; returns the names visible after it."""
        if p.star and not self.scope:
            raise QueryError("%s * has no variables to project" % clause)
        for item in p.items:
            self.expr(item.expr)
        names = {item.name for item in p.items}
        if p.star:
            names |= self.scope
        order_scope = names if p.distinct else self.scope | names
        for s in p.order_by:
            if p.distinct and any(s.expr == item.expr for item in p.items):
                continue
            self.expr(s.expr, order_scope)
        self.expr(p.skip, set())
        self.expr(p.limit, set())
        return names


def pattern_variables(pattern):
    """Variables a pattern introduces, in order of appearance."""
    names = []
    for part in pattern:
        if part.var is not None and part.var not in names:
            names.append(part.var)
        for el in part.elements:
            if el.var is not None and el.var not in names:
                names.append(el.var)
    return names


READING_CLAUSES = (ast.Match, ast.With, ast.Unwind, ast.LoadCsv, ast.Call, ast.Subquery)


def clause_name(c):
    if isinstance(c, ast.Match):
        return "OPTIONAL MATCH" if c.optional else "MATCH"
    if isinstance(c, ast.LoadCsv):
        return "LOAD CSV"
    if isinstance(c, (ast.Call, ast.Subquery)):
        return "CALL"
    return type(c).__name__.upper()


def with_place(node, fn):
    """Runs fn; an error it raises without a place gets node's place."""
    try:
        return fn()
    except QueryError as e:
        if e.pos is None:
            e.pos = ast.position(node)
        raise
