"""A session: one graph and its parameters; input lines run one at a time.

A line is one of:
  - a query (anything the parser accepts),
  - transaction control: BEGIN, COMMIT, ROLLBACK,
  - a client command starting with ':' (parameters).
"""

import re

from . import ast
from .errors import QuiverError, ParseError, QueryError, UnknownStatement
from .history import Entry, History, Recorded
from .evaluator import Context, Evaluator
from .checkpoints import Checkpoints
from .executor import Executor
from .database import Database
from .output import render, render_table
from .parser import Parser, parse
from .reader import StatementReader
from .functions import Random
from .limits import Limits
from .security import ROOT
from .semantic import check
from .temporal import DEFAULT_TODAY, parse_date


_LOAD_CSV = re.compile(r"\s*LOAD\s+CSV\b", re.IGNORECASE)


class Session:
    def __init__(self):
        self.db = Database()
        self.params = {}
        self.today = DEFAULT_TODAY
        self.checkpoints = Checkpoints()
        self._pending = None   # (statement, data lines) while reading LOAD CSV data
        self._reader = StatementReader()
        self.history = History()
        self._tx_records = None  # statements that changed things in the open transaction
        self.user = ROOT
        self.limits = Limits()
        self.random = Random()

    def feed(self, line):
        """Takes the next input line; returns the output lines it completes."""
        if self._pending is not None:
            if line.strip() == ".":
                return self._finish_pending()
            self._pending[1].append(line)
            return []
        return self._run_statements(self._reader.add(line))

    def _run_statements(self, statements):
        out = []
        for statement in statements:
            if self._pending is not None:
                out.append("error: statement after LOAD CSV on the same line ignored")
                continue
            if _LOAD_CSV.match(statement.text):
                self._pending = (statement, [])
                continue
            out.extend(self.execute(statement))
        return out

    def _finish_pending(self):
        statement, data = self._pending
        self._pending = None
        return self._query(statement, data)

    def execute(self, statement):
        """Runs one statement (a reader.Statement or plain text); returns the output lines."""
        text = str(statement).strip()
        if not text or text.startswith("//"):
            return []
        try:
            if text.startswith(":"):
                return self._command(text)
            control = self._transaction_control(text)
            if control is not None:
                return control
            history = self._history_command(text)
            if history is not None:
                return history
        except QuiverError as e:
            return error_lines(e, statement)
        return self._query(statement)

    def _query(self, statement, data=None):
        text = str(statement).strip()
        graph_name = self.db.current
        try:
            query, result, actions = self._run(text, data, self.params, self.today)
        except QuiverError as e:
            return error_lines(e, statement)
        except RecursionError:
            return ["error: statement too deeply nested"]
        except Exception as e:  # a bug: report it and keep the session usable
            return ["error: internal error: %s: %s" % (type(e).__name__, e)]
        self._remember(query, text, data, graph_name, result, actions)
        return render(result)

    def _run(self, text, data, params, today):
        """Runs one statement as a unit; returns (query, result, undo actions)."""
        Executor.random = self.random
        self.db.begin()
        try:
            query = parse(text)
            check(query, params, self.db.graph)
            principal = self._principal()
            result = Executor(self.db, params, data, today, self.checkpoints, principal,
                              self.limits.budget(principal)).run(query)
        except BaseException:
            self.db.rollback()
            raise
        return query, result, self.db.commit()

    def _corrupt(self, what):
        from .integrity import corrupt
        graph = self.db.graph

        def evaluate(expr, row):
            return Evaluator(Context(graph, {}, self.today)).eval(expr, row)
        self.db.begin()
        try:
            corrupt(graph, what, evaluate)
        except BaseException:
            self.db.rollback()
            raise
        self.db.commit()
        return ["corrupted " + what]

    def _principal(self):
        """The user statements run as (root again if the user has gone, as after ROLLBACK)."""
        sec = self.db.security
        return sec.principal(self.user if self.user in sec.users else ROOT)

    # ------------------------------------------------------------ history

    def _remember(self, query, text, data, graph_name, result, actions):
        first = query.clauses[0] if isinstance(query, ast.Query) else None
        if isinstance(first, ast.CheckpointCommand) and first.action == "RESTORE":
            self.history.forget()
            return
        if isinstance(first, ast.GraphCommand):
            if first.action == "DROP":
                self.history.forget(first.name)
            elif first.action == "COPY":
                self.history.forget(first.target)
            return
        if not result.stats.any():
            return
        record = Recorded(text, data, self.params, self.today, graph_name, result.stats)
        if self._tx_records is not None:
            self._tx_records.append(record)
        else:
            self.history.add(Entry([record], actions))

    def _help(self, text):
        from . import help
        rest = text.strip().rstrip(";").strip()[len("HELP"):].strip()
        if not rest:
            return render_table(["STATEMENT", "PURPOSE"], help.listing())
        if rest.upper() == "FUNCTIONS":
            return render_table(["FUNCTION", "ARGUMENTS", "RETURNS"], help.functions_table())
        words = rest.split(None, 1)
        if words[0].upper() == "SEARCH" and len(words) == 2:
            return render_table(["STATEMENT", "PURPOSE"], help.search(words[1]))
        return help.describe(rest)

    def _history_command(self, text):
        if text.split(None, 1)[0].upper() == "HELP":
            return self._help(text)
        p = Parser(text)
        if p.at_keyword("HISTORY"):
            p.advance()
            last = None
            if p.tok.kind == "int":
                last = p.advance().value
            p.expect_end()
            return render_table(["NO", "STATEMENT", "EFFECT"], self.history.rows(last))
        if p.at_keyword("UNDO", "REDO"):
            word = p.advance().value.upper()
            p.expect_end()
            if self.db.in_transaction:
                raise QueryError("%s cannot be used inside a transaction" % word)
            return self._undo() if word == "UNDO" else self._redo()
        return None

    def _undo(self):
        if not self.history.entries:
            raise QueryError("nothing to undo")
        entry = self.history.entries.pop()
        self.db.undo(entry.actions)
        self.history.undone.append(entry)
        return ["undone: " + entry.text]

    def _redo(self):
        if not self.history.undone:
            raise QueryError("nothing to redo")
        entry = self.history.undone.pop()
        actions = []
        try:
            for rec in entry.statements:
                saved = self.db.current
                self.db.current = rec.graph if rec.graph in self.db.graphs else saved
                try:
                    _, _, done = self._run(rec.source, rec.data, rec.params, rec.today)
                finally:
                    self.db.current = saved
                actions.extend(done)
        except QuiverError as e:
            self.db.undo(actions)
            self.history.undone.append(entry)
            raise QueryError("cannot redo: " + e.message)
        self.history.add(Entry(entry.statements, actions), keep_redo=True)
        return ["redone: " + entry.text]

    # ------------------------------------------------------------ transactions

    _CONTROL = {"BEGIN": ("begin_transaction", "begun"),
                "COMMIT": ("commit_transaction", "committed"),
                "ROLLBACK": ("rollback_transaction", "rolled back")}

    def _transaction_control(self, text):
        word = text.rstrip(";").strip().upper()
        if word not in self._CONTROL:
            return None
        method, message = self._CONTROL[word]
        actions = getattr(self.db, method)()
        if word == "BEGIN":
            self._tx_records = []
        elif word == "COMMIT":
            records, self._tx_records = self._tx_records or [], None
            if records:
                self.history.add(Entry(records, actions))
        else:
            self._tx_records = None
        return [message]

    def close(self):
        """Ends the session: unfinished LOAD CSV data runs, an open transaction is rolled back."""
        out = self._run_statements(self._reader.finish())
        if self._pending is not None:
            out.extend(self._finish_pending())
        if self.db.in_transaction:
            self.db.rollback_transaction()
            self._tx_records = None
            out.append("error: transaction left open; rolled back")
        return out

    # ------------------------------------------------------------ client commands

    def _command(self, text):
        try:
            return self._run_command(text)
        except QuiverError as e:
            if e.pos is not None:
                e.pos += 1   # the command was parsed without its leading ':'
            raise

    def _run_command(self, text):
        p = Parser(text[1:])
        word = p.tok
        if word.is_keyword("PARAMS"):
            p.advance()
            if p.accept_keyword("CLEAR"):
                p.expect_end()
                self.params.clear()
                return ["no changes"]
            p.expect_end()
            rows = [[name, self.params[name]] for name in sorted(self.params)]
            return render_table(["NAME", "VALUE"], rows)
        if word.is_keyword("PARAM"):
            p.advance()
            name = p.name()
            p.expect_op("=")
            p.expect_op(">")
            expr = p.expression()
            p.expect_end()
            check(ast.Query([ast.Return(ast.Projection(False, [ast.ProjectionItem(expr, "", True)],
                                                       False, [], None, None))]), self.params)
            value = Evaluator(Context(self.db.graph, self.params, self.today)).eval(expr, {})
            if value is None:
                self.params.pop(name, None)
            else:
                self.params[name] = value
            return ["no changes"]
        if word.is_keyword("SEED"):
            p.advance()
            value = Evaluator(Context(self.db.graph, {}, self.today)).eval(p.expression(), {})
            p.expect_end()
            if type(value) is not int:
                raise QueryError("the seed must be an Integer")
            self.random.x = value
            return ["no changes"]
        if word.is_keyword("DEBUG"):
            p.advance()
            p.expect_keyword("CORRUPT")
            what = p.name()
            p.expect_end()
            if not self._principal().is_admin:
                raise QueryError("permission denied: :debug")
            return self._corrupt(what)
        if word.is_keyword("LIMITS"):
            p.advance()
            p.expect_end()
            return render_table(["LIMIT", "VALUE"], self.limits.rows())
        if word.is_keyword("LIMIT"):
            p.advance()
            name = p.name()
            if p.at_keyword("OFF", "ON"):
                value = p.advance().value.lower()
            else:
                value = Evaluator(Context(self.db.graph, {}, self.today)).eval(p.expression(), {})
            p.expect_end()
            if not self._principal().is_admin:
                raise QueryError("permission denied: :limit")
            if name == "admins":
                self.limits.set(name, value)
            else:
                self.limits.set(name, None if value == "off" else value)
            return ["no changes"]
        if word.is_keyword("LOGIN"):
            p.advance()
            name = p.name()
            p.expect_end()
            self.db.security.principal(name)
            self.user = name
            return ["no changes"]
        if word.is_keyword("TODAY"):
            self.today = parse_date(text[1:].strip()[len("today"):].strip())
            return ["no changes"]
        raise UnknownStatement(text.split()[0])


def error_lines(error, statement):
    """The lines reporting an error, with the place it happened when it has one."""
    locate = getattr(statement, "locate", None)
    if error.pos is None or locate is None:
        return ["error: " + error.message]
    line, column, typed = locate(error.pos)
    if statement.multiline:
        where = "at line %d, column %d" % (line, column)
    else:
        where = "at column %d" % column
    return ["error: %s %s" % (error.message, where),
            "  " + typed.rstrip(),
            "  " + " " * (column - 1) + "^"]
