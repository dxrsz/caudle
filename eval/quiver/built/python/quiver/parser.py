"""Recursive-descent parser from tokens to the syntax tree in ``ast``."""

from . import ast
from . import functions
from .errors import ParseError, UnknownStatement
from .lexer import tokenize, IDENT, QIDENT, INT, FLOAT, STRING, PARAM, OP, EOF

OUTPUT_FORMATS = ("csv", "json", "count")

# Words that start a clause.
CLAUSE_WORDS = {"PROFILE", "RETURN", "WITH", "UNWIND", "LOAD", "CALL", "FOREACH", "MATCH", "OPTIONAL", "CREATE", "SET", "REMOVE", "DELETE", "DETACH", "MERGE", "DROP", "SHOW", "DUMP", "DEFINE", "RUN",
                "CHECKPOINT", "RESTORE", "DIFF", "USE", "COPY", "FROM", "RENAME",
                "GRANT", "REVOKE", "CHECK", "REPAIR"}


def parse(text):
    """Parses one statement."""
    return Parser(text).statement()


class Parser:
    def __init__(self, text):
        self.text = text
        self.tokens = tokenize(text)
        self.pos = 0

    # ------------------------------------------------------------ helpers

    @property
    def tok(self):
        return self.tokens[self.pos]

    def peek(self, offset=1):
        i = min(self.pos + offset, len(self.tokens) - 1)
        return self.tokens[i]

    def advance(self):
        t = self.tokens[self.pos]
        if t.kind != EOF:
            self.pos += 1
        return t

    def error(self, tok=None, expected=None):
        """A ParseError at tok: "expected <what>" if given, else "unexpected <tok>"."""
        tok = tok or self.tok
        if expected is not None:
            return ParseError("expected " + expected, tok.start)
        if tok.kind == EOF:
            return ParseError("unexpected end of input", tok.start)
        return ParseError("unexpected " + self.text[tok.start:tok.end], tok.start)

    @staticmethod
    def at(node, tok):
        """Marks node as belonging to tok's place in the text."""
        node.pos = tok.start
        return node

    def at_keyword(self, *words):
        return self.tok.is_keyword(*words)

    def accept_keyword(self, *words):
        if self.tok.is_keyword(*words):
            return self.advance()
        return None

    def expect_keyword(self, word):
        if not self.tok.is_keyword(word):
            raise self.error(expected=word)
        return self.advance()

    def at_op(self, *ops):
        return self.tok.is_op(*ops)

    def accept_op(self, *ops):
        if self.tok.is_op(*ops):
            return self.advance()
        return None

    def expect_op(self, op):
        if not self.tok.is_op(op):
            raise self.error(expected=op)
        return self.advance()

    def expect_end(self):
        self.accept_op(";")
        if self.tok.kind != EOF:
            raise self.error()

    def name(self):
        """An identifier used as a name (variable, label, key, alias)."""
        if self.tok.kind in (IDENT, QIDENT):
            return self.advance().value
        raise self.error(expected="a name")

    def source(self, start_tok_index, end_tok_index):
        """The source text covered by tokens[start:end], with line breaks between
        tokens (and the indentation around them) turned into single spaces."""
        parts = []
        prev = None
        for tok in self.tokens[start_tok_index:end_tok_index]:
            if prev is not None:
                gap = self.text[prev.end:tok.start]
                parts.append(" " if "\n" in gap else gap)
            parts.append(self.text[tok.start:tok.end])
            prev = tok
        return "".join(parts)

    # ------------------------------------------------------------ statements

    def statement(self):
        first = self.tok
        if first.kind == EOF:
            raise self.error()
        if not (first.kind == IDENT and first.value.upper() in CLAUSE_WORDS):
            word = self.text[first.start:first.end]
            raise UnknownStatement(word, first.start)
        profile = bool(self.accept_keyword("PROFILE"))
        schema = None if profile else self.schema_command()
        statement = ast.Query([schema]) if schema is not None else self.query_or_union()
        statement.profile = profile
        if self.at_op("|"):
            self.advance()
            fmt_tok = self.tok
            fmt = self.name().lower()
            if fmt not in OUTPUT_FORMATS:
                raise ParseError("unknown output format " + fmt_tok.value, fmt_tok.start)
            statement.output = fmt
            statement.output_pos = fmt_tok.start
        self.accept_op(";")
        if self.tok.kind != EOF:
            raise self.error()
        return statement

    def query_or_union(self):
        parts = [self.single_query()]
        kinds = set()
        while self.at_keyword("UNION"):
            union_tok = self.advance()
            kinds.add(bool(self.accept_keyword("ALL")))
            parts.append(self.single_query())
        if len(kinds) > 1:
            raise ParseError("UNION and UNION ALL cannot be mixed", union_tok.start)
        if len(parts) == 1:
            return parts[0]
        return ast.Union(parts, kinds.pop())

    def single_query(self):
        clauses = []
        while self.tok.kind != EOF and not self.at_op(";", "}", "|") and not self.at_keyword("UNION"):
            clauses.append(self.clause())
        if not clauses:
            raise self.error()
        return ast.Query(clauses)

    def schema_command(self):
        """CREATE INDEX / DROP INDEX / SHOW INDEXES, or None if this is not one."""
        if self.at_keyword("CREATE") and self.peek().is_keyword("CONSTRAINT"):
            self.advance()
            self.advance()
            return ast.CreateConstraint(*self.constraint_target())
        if self.at_keyword("DROP") and self.peek().is_keyword("CONSTRAINT"):
            self.advance()
            self.advance()
            return ast.DropConstraint(*self.constraint_target())
        if self.at_keyword("SHOW") and self.peek().is_keyword("CONSTRAINTS"):
            self.advance()
            self.advance()
            return ast.ShowConstraints()
        if self.at_keyword("CREATE") and self.peek().is_keyword("INDEX", "TEXT"):
            self.advance()
            text_index = bool(self.accept_keyword("TEXT"))
            self.expect_keyword("INDEX")
            label, key = self.index_target()
            return ast.CreateIndex(label, key, text_index)
        if self.at_keyword("CREATE") and self.peek().is_keyword("TRIGGER"):
            self.advance()
            self.advance()
            name = self.name()
            self.expect_keyword("ON")
            if not self.at_keyword("CREATE", "DELETE", "SET"):
                raise self.error()
            event = self.advance().value.upper()
            self.expect_op("(")
            var = self.name()
            self.expect_op(":")
            label = self.name()
            self.expect_op(")")
            key = None
            if event == "SET":
                self.expect_op(".")
                key = self.name()
            self.expect_keyword("DO")
            text, statement = self.rest_as_statement()
            return ast.CreateTrigger(name, event, var, label, key, text, statement)
        if self.at_keyword("DROP") and self.peek().is_keyword("TRIGGER"):
            self.advance()
            self.advance()
            return ast.DropTrigger(self.name())
        if self.at_keyword("DROP") and self.peek().is_keyword("QUERY"):
            self.advance()
            self.advance()
            return ast.DropQuery(self.name())
        if self.at_keyword("DROP") and self.peek().is_keyword("CHECKPOINT"):
            self.advance()
            self.advance()
            return ast.CheckpointCommand("DROP", self.name())
        if self.at_keyword("DUMP"):
            self.advance()
            return ast.Dump()
        if self.at_keyword("CHECK", "REPAIR"):
            return ast.Integrity(self.advance().value.upper())
        if self.at_keyword("CREATE") and self.peek().is_keyword("GRAPH"):
            self.advance()
            self.advance()
            return ast.GraphCommand("CREATE", self.name())
        if self.at_keyword("DROP") and self.peek().is_keyword("GRAPH"):
            self.advance()
            self.advance()
            return ast.GraphCommand("DROP", self.name())
        if self.at_keyword("CREATE") and self.peek().is_keyword("ROLE"):
            self.advance()
            self.advance()
            return ast.SecurityCommand("CREATE ROLE", self.name())
        if self.at_keyword("CREATE") and self.peek().is_keyword("USER"):
            self.advance()
            self.advance()
            name = self.name()
            self.expect_keyword("ROLE")
            return ast.SecurityCommand("CREATE USER", name, self.name())
        if self.at_keyword("GRANT", "REVOKE"):
            action = self.advance().value.upper()
            if not self.at_keyword("READ", "WRITE"):
                raise self.error(expected="READ or WRITE")
            kind = self.advance().value.upper()
            self.expect_keyword("ON")
            label = None
            if not self.accept_op("*"):
                self.expect_op(":")
                label = self.name()
            self.expect_keyword("TO" if action == "GRANT" else "FROM")
            return ast.SecurityCommand(action, role=self.name(), kind=kind, label=label)
        if self.at_keyword("RENAME"):
            self.advance()
            if self.accept_keyword("LABEL"):
                old = self.name()
                self.expect_keyword("TO")
                return ast.Rename("label", old, self.name())
            if self.accept_keyword("TYPE"):
                old = self.name()
                self.expect_keyword("TO")
                return ast.Rename("type", old, self.name())
            self.expect_keyword("KEY")
            if self.accept_op("["):
                self.expect_op(":")
                owner = ("type", self.name())
                self.expect_op("]")
            else:
                self.expect_op(":")
                owner = ("label", self.name())
            self.expect_op("(")
            old = self.name()
            self.expect_op(")")
            self.expect_keyword("TO")
            return ast.Rename("key", old, self.name(), owner)
        if self.at_keyword("USE"):
            self.advance()
            return ast.GraphCommand("USE", self.name())
        if self.at_keyword("COPY"):
            self.advance()
            self.expect_keyword("GRAPH")
            name = self.name()
            self.expect_keyword("TO")
            return ast.GraphCommand("COPY", name, self.name())
        if self.at_keyword("CHECKPOINT", "RESTORE", "DIFF"):
            action = self.advance().value.upper()
            return ast.CheckpointCommand(action, self.name())
        if self.at_keyword("DEFINE"):
            self.advance()
            name = self.name()
            self.expect_op("(")
            params = []
            if not self.at_op(")"):
                params.append(self.name())
                while self.accept_op(","):
                    params.append(self.name())
            self.expect_op(")")
            if len(set(params)) != len(params):
                raise ParseError("parameter names must differ")
            self.expect_keyword("AS")
            text, statement = self.rest_as_statement()
            return ast.Define(name, params, text, statement)
        if self.at_keyword("RUN"):
            self.advance()
            name_tok = self.tok
            name = self.name()
            self.expect_op("(")
            args = []
            if not self.at_op(")"):
                args.append(self.expression())
                while self.accept_op(","):
                    args.append(self.expression())
            self.expect_op(")")
            return self.at(ast.Run(name, args), name_tok)
        if self.at_keyword("SHOW"):
            self.advance()
            if self.accept_keyword("INDEXES"):
                return ast.ShowIndexes()
            if self.accept_keyword("QUERIES"):
                return ast.Show("QUERIES")
            if self.accept_keyword("TRIGGERS"):
                return ast.Show("TRIGGERS")
            if self.accept_keyword("CHECKPOINTS"):
                return ast.Show("CHECKPOINTS")
            if self.accept_keyword("GRAPHS"):
                return ast.Show("GRAPHS")
            if self.at_keyword("USERS", "ROLES", "GRANTS"):
                return ast.Show(self.advance().value.upper())
            if self.at_keyword("LABELS", "TYPES", "KEYS", "SCHEMA", "STATS"):
                return ast.Show(self.advance().value.upper())
            raise self.error()
        if self.at_keyword("DROP"):
            self.advance()
            text_index = bool(self.accept_keyword("TEXT"))
            self.expect_keyword("INDEX")
            label, key = self.index_target()
            return ast.DropIndex(label, key, text_index)
        return None

    PROPERTY_TYPES = ("INTEGER", "FLOAT", "NUMBER", "STRING", "BOOLEAN", "DATE", "LIST")

    def constraint_target(self):
        """``ON (v:Label) ASSERT rule``; returns the arguments of a Create/DropConstraint.

        rule is ``v.key IS UNIQUE``, ``exists(v.key)``, ``v.key IS NOT NULL``,
        ``v.key IS <type>`` or any other condition over v (a check).
        """
        self.expect_keyword("ON")
        self.expect_op("(")
        var = self.name()
        self.expect_op(":")
        label = self.name()
        self.expect_op(")")
        self.expect_keyword("ASSERT")
        start = self.pos
        if self.at_keyword("EXISTS") and self.peek().is_op("(") and self.peek(2).value == var \
                and self.peek(3).is_op(".") and self.peek(5).is_op(")"):
            self.advance()
            self.advance()
            key = self.constraint_property(var)
            self.expect_op(")")
            if self.tok.kind == EOF or self.at_op(";"):
                return label, key, "exists", None, var, None
            self.pos = start
        if self.tok.kind in (IDENT, QIDENT) and self.tok.value == var and self.peek().is_op(".") \
                and self.peek(3).is_keyword("IS"):
            key = self.constraint_property(var)
            self.advance()
            if self.accept_keyword("UNIQUE"):
                return label, key, "unique", None, var, None
            if self.at_keyword("NOT") and self.peek().is_keyword("NULL"):
                self.advance()
                self.advance()
                return label, key, "exists", None, var, None
            if self.at_keyword(*self.PROPERTY_TYPES):
                return label, key, "type", self.advance().value.upper(), var, None
            if self.tok.kind == IDENT and not self.at_keyword("NULL", "NOT"):
                raise ParseError("unknown property type " + self.tok.value, self.tok.start)
            self.pos = start
        expr = self.expression()
        text = self.source(start, self.pos)
        return label, None, "check", text, var, expr

    def constraint_property(self, var):
        if self.name() != var:
            raise ParseError("constraint must use variable " + var)
        self.expect_op(".")
        return self.name()

    def rest_as_statement(self):
        """The rest of the input, as text and parsed as a statement of its own."""
        if self.tok.kind == EOF:
            raise self.error()
        offset = self.tok.start
        text = self.text[offset:].strip()
        if text.endswith(";"):
            text = text[:-1].rstrip()
        try:
            statement = parse(text)
        except ParseError as e:
            if e.pos is not None:
                e.pos += offset
            raise
        statement.offset = offset
        self.pos = len(self.tokens) - 1
        return text, statement

    def index_target(self):
        """``ON :Label(key)``."""
        self.expect_keyword("ON")
        self.expect_op(":")
        label = self.name()
        self.expect_op("(")
        key = self.name()
        self.expect_op(")")
        return label, key

    def clause(self):
        """One clause, with its source text recorded for PROFILE."""
        start = self.pos
        self._where_start = None
        c = self._clause()
        end = self.pos
        where_start = self._where_start if getattr(c, "where", None) is not None else None
        c.text = self.source(start, where_start if where_start is not None else end)
        c.where_text = self.source(where_start, end) if where_start is not None else None
        return c

    def _clause(self):
        if self.at_keyword("RETURN"):
            return self.return_clause()
        if self.at_keyword("WITH"):
            self.advance()
            proj = self.projection()
            return ast.With(proj, self.where())
        if self.at_keyword("LOAD"):
            self.advance()
            self.expect_keyword("CSV")
            headers = False
            if self.accept_keyword("WITH"):
                self.expect_keyword("HEADERS")
                headers = True
            self.expect_keyword("AS")
            return ast.LoadCsv(headers, self.name())
        if self.at_keyword("CALL"):
            return self.call_clause()
        if self.at_keyword("FOREACH"):
            return self.foreach_clause()
        if self.at_keyword("UNWIND"):
            self.advance()
            e = self.expression()
            self.expect_keyword("AS")
            return ast.Unwind(e, self.name())
        if self.at_keyword("FROM"):
            self.advance()
            graph = self.name()
            optional = False
            if self.at_keyword("OPTIONAL") and self.peek().is_keyword("MATCH"):
                self.advance()
                optional = True
            clause = self.match_clause(optional)
            clause.graph = graph
            return clause
        if self.at_keyword("MATCH"):
            return self.match_clause(False)
        if self.at_keyword("OPTIONAL") and self.peek().is_keyword("MATCH"):
            self.advance()
            return self.match_clause(True)
        if self.at_keyword("CREATE"):
            self.advance()
            return ast.Create(self.pattern())
        if self.at_keyword("DELETE") or (self.at_keyword("DETACH") and self.peek().is_keyword("DELETE")):
            detach = bool(self.accept_keyword("DETACH"))
            self.expect_keyword("DELETE")
            exprs = [self.expression()]
            while self.accept_op(","):
                exprs.append(self.expression())
            return ast.Delete(exprs, detach)
        if self.at_keyword("SET"):
            self.advance()
            return ast.Set(self.set_items())
        if self.at_keyword("MERGE"):
            self.advance()
            part = self.pattern_part()
            on_create, on_match = [], []
            while self.at_keyword("ON"):
                self.advance()
                if self.accept_keyword("CREATE"):
                    target = on_create
                else:
                    self.expect_keyword("MATCH")
                    target = on_match
                self.expect_keyword("SET")
                target.extend(self.set_items())
            return ast.Merge(part, on_create, on_match)
        if self.at_keyword("REMOVE"):
            self.advance()
            return ast.Remove(self.remove_items())
        raise self.error()

    def set_items(self):
        items = [self.set_item()]
        while self.accept_op(","):
            items.append(self.set_item())
        return items

    def set_item(self):
        start = self.tok
        return self.at(self._set_item(), start)

    def _set_item(self):
        if self.tok.kind in (IDENT, QIDENT) and self.peek().is_op(":"):
            var = self.name()
            return ast.SetLabels(var, self.label_list())
        if self.tok.kind in (IDENT, QIDENT) and self.peek().is_op("=", "+="):
            var = self.name()
            merge = self.advance().value == "+="
            return ast.SetProperties(var, self.expression(), merge)
        target = self.postfix()
        if not isinstance(target, ast.Property):
            raise self.error()
        self.expect_op("=")
        return ast.SetProperty(target.subject, target.key, self.expression())

    def remove_items(self):
        items = [self.remove_item()]
        while self.accept_op(","):
            items.append(self.remove_item())
        return items

    def remove_item(self):
        start = self.tok
        return self.at(self._remove_item(), start)

    def _remove_item(self):
        if self.tok.kind in (IDENT, QIDENT) and self.peek().is_op(":"):
            var = self.name()
            return ast.RemoveLabels(var, self.label_list())
        target = self.postfix()
        if not isinstance(target, ast.Property):
            raise self.error()
        return ast.RemoveProperty(target.subject, target.key)

    def label_list(self):
        labels = []
        while self.accept_op(":"):
            labels.append(self.name())
        return labels

    def foreach_clause(self):
        start = self.expect_keyword("FOREACH")
        self.expect_op("(")
        var = self.name()
        self.expect_keyword("IN")
        source = self.expression()
        self.expect_op("|")
        clauses = []
        while not self.at_op(")"):
            if not self.at_keyword("CREATE", "MERGE", "SET", "REMOVE", "DELETE", "DETACH", "FOREACH"):
                raise self.error(expected="an updating clause")
            clauses.append(self.clause())
        self.expect_op(")")
        if not clauses:
            raise self.error(expected="an updating clause")
        return self.at(ast.Foreach(var, source, clauses), start)

    def call_clause(self):
        start = self.expect_keyword("CALL")
        if self.accept_op("{"):
            statement = self.query_or_union()
            self.expect_op("}")
            return self.at(ast.Subquery(statement), start)
        name_tok = self.tok
        name = self.name()
        while self.accept_op("."):
            name += "." + self.name()
        self.expect_op("(")
        args = []
        if not self.at_op(")"):
            args.append(self.expression())
            while self.accept_op(","):
                args.append(self.expression())
        self.expect_op(")")
        yields = None
        where = None
        if self.accept_keyword("YIELD"):
            yields = []
            while True:
                column = self.name()
                alias = self.name() if self.accept_keyword("AS") else column
                yields.append((column, alias))
                if not self.accept_op(","):
                    break
            where = self.where()
        return self.at(ast.Call(name, args, yields, where), name_tok)

    def match_clause(self, optional):
        self.expect_keyword("MATCH")
        pattern = self.pattern()
        return ast.Match(pattern, self.where(), optional)

    def where(self):
        if not self.at_keyword("WHERE"):
            return None
        self._where_start = self.pos
        self.advance()
        e = self.expression()
        for n in ast.walk(e):
            if isinstance(n, ast.FunctionCall) and functions.is_aggregate(n.name):
                raise ParseError("aggregate functions are not allowed in WHERE", ast.position(n))
        return e

    # ------------------------------------------------------------ patterns

    def pattern(self):
        parts = [self.pattern_part()]
        while self.accept_op(","):
            parts.append(self.pattern_part())
        return parts

    def pattern_part(self):
        var = None
        if self.tok.kind in (IDENT, QIDENT) and self.peek().is_op("="):
            var = self.name()
            self.advance()
        if self.tok.is_keyword("SHORTESTPATH", "ALLSHORTESTPATHS") and self.peek().is_op("("):
            kind_tok = self.advance()
            kind = "shortest" if kind_tok.value.upper() == "SHORTESTPATH" else "all"
            self.expect_op("(")
            elements = self.pattern_chain()
            self.expect_op(")")
            if len(elements) != 3 or elements[1].length is None:
                raise ParseError("%s needs a single variable-length relationship between two nodes"
                                 % ("shortestPath" if kind == "shortest" else "allShortestPaths"),
                                 kind_tok.start)
            lo = elements[1].length[0]
            if lo is not None and lo > 1:
                raise ParseError("shortest paths must have a lower bound of 0 or 1", kind_tok.start)
            return ast.PatternPart(var, elements, kind)
        return ast.PatternPart(var, self.pattern_chain())

    def pattern_chain(self):
        elements = [self.node_pattern()]
        while self.at_op("-", "<"):
            elements.append(self.rel_pattern())
            elements.append(self.node_pattern())
        return elements

    def node_pattern(self):
        start = self.expect_op("(")
        var = None
        if self.tok.kind in (IDENT, QIDENT):
            var = self.name()
        labels = []
        while self.accept_op(":"):
            labels.append(self.name())
        props = self.pattern_properties()
        self.expect_op(")")
        return self.at(ast.NodePattern(var, labels, props), start)

    def pattern_properties(self):
        if self.at_op("{"):
            return self.map_literal()
        if self.tok.kind == PARAM:
            tok = self.advance()
            return self.at(ast.Parameter(tok.value), tok)
        return None

    def rel_pattern(self):
        start = self.tok
        left_arrow = bool(self.accept_op("<"))
        self.expect_op("-")
        var = None
        types = []
        props = None
        length = None
        if self.accept_op("["):
            if self.tok.kind in (IDENT, QIDENT):
                var = self.name()
            if self.accept_op(":"):
                types.append(self.name())
                while self.accept_op("|"):
                    self.accept_op(":")
                    types.append(self.name())
            if self.accept_op("*"):
                length = self.rel_length()
            props = self.pattern_properties()
            self.expect_op("]")
        self.expect_op("-")
        right_arrow = bool(self.accept_op(">"))
        if left_arrow and right_arrow:
            direction = "both"
        elif left_arrow:
            direction = "in"
        elif right_arrow:
            direction = "out"
        else:
            direction = "both"
        return self.at(ast.RelPattern(var, types, props, direction, length), start)

    def rel_length(self):
        lo = hi = None
        if self.tok.kind == INT:
            lo = self.advance().value
        if self.accept_op(".."):
            if self.tok.kind == INT:
                hi = self.advance().value
        elif lo is not None:
            hi = lo
        return (lo, hi)

    def return_clause(self):
        self.expect_keyword("RETURN")
        return ast.Return(self.projection())

    def projection(self):
        """``[DISTINCT] (* | *, items | items) [ORDER BY ...] [SKIP n] [LIMIT n]``."""
        distinct = bool(self.accept_keyword("DISTINCT"))
        star = False
        if self.accept_op("*"):
            star = True
            items = []
            if self.accept_op(","):
                items = self.projection_items()
        else:
            items = self.projection_items()
        order_by = []
        if self.accept_keyword("ORDER"):
            self.expect_keyword("BY")
            order_by.append(self.sort_item())
            while self.accept_op(","):
                order_by.append(self.sort_item())
        skip = limit = None
        if self.accept_keyword("SKIP"):
            skip = self.expression()
        if self.accept_keyword("LIMIT"):
            limit = self.expression()
        return ast.Projection(star, items, distinct, order_by, skip, limit)

    def sort_item(self):
        e = self.expression()
        descending = False
        if self.accept_keyword("DESC", "DESCENDING"):
            descending = True
        else:
            self.accept_keyword("ASC", "ASCENDING")
        return ast.SortItem(e, descending)

    def projection_items(self):
        items = [self.projection_item()]
        while self.accept_op(","):
            items.append(self.projection_item())
        return items

    def projection_item(self):
        start = self.pos
        expr = self.expression()
        text = self.source(start, self.pos)
        if self.accept_keyword("AS"):
            return ast.ProjectionItem(expr, self.name(), True)
        return ast.ProjectionItem(expr, text, False)

    # ------------------------------------------------------------ expressions
    #
    # Precedence, loosest first: OR, XOR, AND, NOT, comparison, + -,
    # * / %, ^, unary + -, postfix, atom.

    def expression(self):
        return self.or_expr()

    def or_expr(self):
        left = self.xor_expr()
        while self.at_keyword("OR"):
            tok = self.advance()
            left = self.at(ast.Binary("OR", left, self.xor_expr()), tok)
        return left

    def xor_expr(self):
        left = self.and_expr()
        while self.at_keyword("XOR"):
            tok = self.advance()
            left = self.at(ast.Binary("XOR", left, self.and_expr()), tok)
        return left

    def and_expr(self):
        left = self.not_expr()
        while self.at_keyword("AND"):
            tok = self.advance()
            left = self.at(ast.Binary("AND", left, self.not_expr()), tok)
        return left

    def not_expr(self):
        if self.at_keyword("NOT"):
            tok = self.advance()
            return self.at(ast.Unary("NOT", self.not_expr()), tok)
        return self.comparison()

    _COMPARE_OPS = ("=", "<>", "!=", "<", "<=", ">", ">=")

    def comparison(self):
        first = self.predicate()
        ops = []
        operands = [first]
        first_op = None
        while self.at_op(*self._COMPARE_OPS):
            first_op = first_op or self.tok
            op = self.advance().value
            if op == "!=":
                op = "<>"
            ops.append(op)
            operands.append(self.predicate())
        if not ops:
            return first
        return self.at(ast.Comparison(ops, operands), first_op)

    def predicate(self):
        """Postfix predicates that bind tighter than comparison: IS NULL, IN, STARTS WITH, ..."""
        e = self.additive()
        while True:
            tok = self.tok
            if self.at_keyword("IS"):
                self.advance()
                negated = bool(self.accept_keyword("NOT"))
                self.expect_keyword("NULL")
                e = ast.IsNull(e, negated)
            elif self.at_keyword("IN"):
                self.advance()
                e = ast.In(e, self.additive())
            elif self.at_keyword("STARTS") and self.peek().is_keyword("WITH"):
                self.advance()
                self.advance()
                e = ast.StringPredicate("STARTS WITH", e, self.additive())
            elif self.at_keyword("ENDS") and self.peek().is_keyword("WITH"):
                self.advance()
                self.advance()
                e = ast.StringPredicate("ENDS WITH", e, self.additive())
            elif self.at_keyword("CONTAINS"):
                self.advance()
                e = ast.StringPredicate("CONTAINS", e, self.additive())
            elif self.at_op("=~"):
                self.advance()
                e = ast.StringPredicate("=~", e, self.additive())
            else:
                return e
            self.at(e, tok)

    def additive(self):
        left = self.multiplicative()
        while self.at_op("+", "-"):
            tok = self.advance()
            left = self.at(ast.Binary(tok.value, left, self.multiplicative()), tok)
        return left

    def multiplicative(self):
        left = self.power()
        while self.at_op("*", "/", "%"):
            tok = self.advance()
            left = self.at(ast.Binary(tok.value, left, self.power()), tok)
        return left

    def power(self):
        left = self.unary()
        while self.at_op("^"):
            tok = self.advance()
            left = self.at(ast.Binary("^", left, self.unary()), tok)
        return left

    def unary(self):
        if self.at_op("-", "+"):
            tok = self.advance()
            operand = self.unary()
            if tok.value == "-" and isinstance(operand, ast.Literal) and type(operand.value) in (int, float):
                # Fold so that -9223372036854775808 is representable.
                return self.at(ast.Literal(-operand.value), tok)
            return self.at(ast.Unary(tok.value, operand), tok)
        return self.postfix()

    def postfix(self):
        e = self.atom()
        while True:
            tok = self.tok
            if self.at_op("{") and isinstance(e, ast.Variable):
                e = self.map_projection(e)
            elif self.accept_op("."):
                e = self.at(ast.Property(e, self.name()), tok)
            elif self.at_op("["):
                self.advance()
                if self.accept_op(".."):
                    hi = None if self.at_op("]") else self.expression()
                    self.expect_op("]")
                    e = self.at(ast.Slice(e, None, hi), tok)
                    continue
                idx = self.expression()
                if self.accept_op(".."):
                    hi = None if self.at_op("]") else self.expression()
                    self.expect_op("]")
                    e = self.at(ast.Slice(e, idx, hi), tok)
                    continue
                self.expect_op("]")
                e = self.at(ast.Index(e, idx), tok)
            else:
                return e

    def case_expression(self):
        start = self.expect_keyword("CASE")
        subject = None
        if not self.at_keyword("WHEN"):
            subject = self.expression()
        whens = []
        while self.accept_keyword("WHEN"):
            when = self.expression()
            self.expect_keyword("THEN")
            whens.append((when, self.expression()))
        if not whens:
            raise self.error(expected="WHEN")
        default = None
        if self.accept_keyword("ELSE"):
            default = self.expression()
        self.expect_keyword("END")
        return self.at(ast.Case(subject, whens, default), start)

    def quantifier(self):
        start = self.advance()
        self.expect_op("(")
        var = self.name()
        self.expect_keyword("IN")
        source = self.expression()
        self.expect_keyword("WHERE")
        where = self.expression()
        self.expect_op(")")
        return self.at(ast.Quantifier(start.value.lower(), var, source, where), start)

    def reduce_expression(self):
        start = self.advance()
        self.expect_op("(")
        acc = self.name()
        self.expect_op("=")
        init = self.expression()
        self.expect_op(",")
        var = self.name()
        self.expect_keyword("IN")
        source = self.expression()
        self.expect_op("|")
        expr = self.expression()
        self.expect_op(")")
        return self.at(ast.Reduce(acc, init, var, source, expr), start)

    def map_projection(self, subject):
        start = self.expect_op("{")
        items = []
        if not self.at_op("}"):
            while True:
                if self.accept_op("."):
                    if self.accept_op("*"):
                        items.append(("all", None, None))
                    else:
                        items.append(("property", self.name(), None))
                elif self.tok.kind in (IDENT, QIDENT) and self.peek().is_op(":"):
                    key = self.name()
                    self.advance()
                    items.append(("literal", key, self.expression()))
                elif self.tok.kind in (IDENT, QIDENT):
                    tok = self.advance()
                    items.append(("variable", tok.value, self.at(ast.Variable(tok.value), tok)))
                else:
                    raise self.error(expected="a map projection item")
                if not self.accept_op(","):
                    break
        self.expect_op("}")
        return self.at(ast.MapProjection(subject, items), start)

    def list_comprehension(self):
        start = self.expect_op("[")
        var = self.name()
        self.expect_keyword("IN")
        source = self.expression()
        where = None
        projection = None
        if self.accept_keyword("WHERE"):
            where = self.expression()
        if self.accept_op("|"):
            projection = self.expression()
        self.expect_op("]")
        return self.at(ast.ListComprehension(var, source, where, projection), start)

    def dotted_function_name(self):
        """If a namespaced call such as ``duration.between(`` starts here, its length in tokens."""
        i = 0
        while self.peek(i).kind == IDENT and self.peek(i + 1).is_op(".") and self.peek(i + 2).kind == IDENT:
            i += 2
            if self.peek(i + 1).is_op("("):
                name = "".join(self.peek(j).value for j in range(i + 1)).lower()
                if functions.is_known(name):
                    return i + 1
        return 0

    def function_call(self, length=1):
        start = self.tok
        written = "".join(self.advance().value for _ in range(length))
        name = written.lower()
        if not functions.is_known(name):
            raise ParseError("unknown function " + written, start.start)
        self.expect_op("(")
        return self.at(self.function_body(name, written, start), start)

    def function_body(self, name, written, start):
        if name == "exists":
            part = self.try_pattern_expression() if self.at_op("(") else None
            if part is not None:
                self.expect_op(")")
                return ast.PatternPredicate(part)
            arg = self.expression()
            self.expect_op(")")
            if not isinstance(arg, ast.Property):
                raise ParseError("exists expects a pattern or a property", start.start)
            return ast.IsNull(arg, True)
        distinct = bool(self.accept_keyword("DISTINCT"))
        if name == "count" and self.at_op("*") and not distinct:
            self.advance()
            self.expect_op(")")
            return ast.FunctionCall(name, [], False, True, filter=self.aggregate_filter())
        args = []
        if not self.at_op(")"):
            args.append(self.expression())
            while self.accept_op(","):
                args.append(self.expression())
        order_by = []
        if name == "collect" and self.accept_keyword("ORDER"):
            self.expect_keyword("BY")
            order_by.append(self.sort_item())
            while self.accept_op(","):
                order_by.append(self.sort_item())
        self.expect_op(")")
        if functions.is_aggregate(name):
            arity = functions.AGGREGATES[name].arity
            if len(args) != arity:
                raise ParseError("%s takes %d argument%s" % (written, arity, "" if arity == 1 else "s"),
                                 start.start)
            for a in args + [s.expr for s in order_by]:
                if contains_aggregate(a):
                    raise ParseError("aggregate functions cannot be nested", start.start)
            return ast.FunctionCall(name, args, distinct, False, order_by, self.aggregate_filter())
        elif name in functions.CONTEXT_FUNCTIONS:
            if distinct:
                raise ParseError("DISTINCT is only allowed in aggregate functions", start.start)
        else:
            if distinct:
                raise ParseError("DISTINCT is only allowed in aggregate functions", start.start)
            _, lo, hi = functions.SCALARS[name]
            if not lo <= len(args) <= hi:
                raise ParseError(_arity_message(written, lo, hi), start.start)
        return ast.FunctionCall(name, args, distinct, False)

    def aggregate_filter(self):
        """``FILTER (WHERE cond)`` after an aggregate, or None."""
        if not (self.at_keyword("FILTER") and self.peek().is_op("(")):
            return None
        self.advance()
        self.expect_op("(")
        self.expect_keyword("WHERE")
        cond = self.expression()
        if contains_aggregate(cond):
            raise ParseError("aggregate functions are not allowed in FILTER", ast.position(cond))
        self.expect_op(")")
        return cond

    def map_literal(self):
        start = self.expect_op("{")
        entries = []
        if not self.at_op("}"):
            while True:
                key = self.name()
                self.expect_op(":")
                entries.append((key, self.expression()))
                if not self.accept_op(","):
                    break
        self.expect_op("}")
        return self.at(ast.MapLiteral(entries), start)

    def try_pattern_expression(self, allow_path_var=False):
        """Parses a relationship pattern if one starts here, else returns None and moves nothing."""
        start = self.pos
        try:
            if allow_path_var:
                part = self.pattern_part()
            else:
                part = ast.PatternPart(None, self.pattern_chain())
        except ParseError:
            self.pos = start
            return None
        if len(part.elements) < 3 or part.shortest:
            self.pos = start
            return None
        return part

    def list_literal(self):
        if self.tok.is_op("[") and self.peek().kind in (IDENT, QIDENT) and self.peek(2).is_keyword("IN"):
            return self.list_comprehension()
        if self.tok.is_op("[") and (self.peek().is_op("(") or self.peek(2).is_op("=")):
            start = self.pos
            self.advance()
            part = self.try_pattern_expression(allow_path_var=True)
            if part is not None and (self.at_keyword("WHERE") or self.at_op("|")):
                where = None
                if self.accept_keyword("WHERE"):
                    where = self.expression()
                self.expect_op("|")
                projection = self.expression()
                self.expect_op("]")
                return self.at(ast.PatternComprehension(part, where, projection), self.tokens[start])
            self.pos = start
        open_tok = self.expect_op("[")
        items = []
        if not self.at_op("]"):
            items.append(self.expression())
            while self.accept_op(","):
                items.append(self.expression())
        self.expect_op("]")
        return self.at(ast.ListLiteral(items), open_tok)

    def atom(self):
        t = self.tok
        if t.kind == INT or t.kind == FLOAT or t.kind == STRING:
            self.advance()
            return self.at(ast.Literal(t.value), t)
        if t.kind == PARAM:
            self.advance()
            return self.at(ast.Parameter(t.value), t)
        if t.kind == OP and t.value == "[":
            return self.list_literal()
        if t.kind == OP and t.value == "{":
            return self.map_literal()
        if t.kind == OP and t.value == "(":
            part = self.try_pattern_expression()
            if part is not None:
                return self.at(ast.PatternPredicate(part), t)
            self.advance()
            e = self.expression()
            self.expect_op(")")
            return e
        if t.kind == IDENT:
            word = t.value.upper()
            if word == "TRUE":
                self.advance()
                return self.at(ast.Literal(True), t)
            if word == "FALSE":
                self.advance()
                return self.at(ast.Literal(False), t)
            if word == "NULL":
                self.advance()
                return self.at(ast.Literal(None), t)
            if word == "CASE":
                return self.case_expression()
            if word in ("ALL", "ANY", "NONE", "SINGLE") and self.peek().is_op("(") \
                    and self.peek(2).kind in (IDENT, QIDENT) and self.peek(3).is_keyword("IN"):
                return self.quantifier()
            if word == "REDUCE" and self.peek().is_op("("):
                return self.reduce_expression()
            if self.peek().is_op("("):
                return self.function_call()
            dotted = self.dotted_function_name()
            if dotted:
                return self.function_call(dotted)
            self.advance()
            return self.at(ast.Variable(t.value), t)
        if t.kind == QIDENT:
            self.advance()
            return self.at(ast.Variable(t.value), t)
        raise self.error(expected="an expression")


def contains_aggregate(expr):
    return any(isinstance(n, ast.FunctionCall) and functions.is_aggregate(n.name) for n in ast.walk(expr))


def _arity_message(name, lo, hi):
    if lo == hi:
        return "%s takes %d argument%s" % (name, lo, "" if lo == 1 else "s")
    if hi == float("inf") or hi is None:
        return "%s takes at least %d argument%s" % (name, lo, "" if lo == 1 else "s")
    return "%s takes %d to %d arguments" % (name, lo, hi)
