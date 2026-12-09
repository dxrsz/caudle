"""The command loop: reads script lines, dispatches them, prints results."""

import datetime
import io
import re
import sys

from .errors import CommandError
from . import blocks, error_codes, expr, macros, pipes
from .functions import evaluate
from .lexer import join_words, split_spans, split_words
from . import table
from .registry import registry
from .domain import users
from .domain.calendar import format_date
from .history import History
from .services import standing
from .state import State
from . import commands  # noqa: F401  (registers all commands)


TRANSACTION_WORDS = ("begin", "commit", "rollback")


class App(History):
    """Holds the business state, the output stream and undo/redo history.

    Undo works by replay: the state is rebuilt from scratch by running every
    recorded command except the last. Since the same input always gives the
    same result, that is exactly the state as if it had never been typed.
    """

    def __init__(self, out=None):
        self.out = out or sys.stdout
        self.state = State()
        self.data = None  # data lines for the command running now
        self.init_history()
        self.error_counts = {}  # code -> errors printed by this script
        self.pipe = None  # output filter for the command running now
        self.user = users.SYSTEM  # who is typing
        self.variables = {}  # script variables, for $NAME and expressions
        self.macros = {}  # name -> Macro
        self.templates = {}  # name -> template lines
        self.depth = 0  # macro calls in progress

    def say(self, text=""):
        self.out.write(text + "\n")

    def error(self, message):
        """Print an error line with its code, and count it."""
        code = error_codes.code_for(message).code
        if not self.replaying:
            self.error_counts[code] = self.error_counts.get(code, 0) + 1
        self.say("error[%s]: %s" % (code, message))

    def table(self, columns, rows):
        for line in pipes.render(self.pipe, columns, rows):
            self.say(line)

    def made(self, id):
        """A command made something: print ``added ID`` and set ``$last``."""
        self.say("added %s" % id)
        self.set_last(id)

    def set_last(self, id):
        self.variables["last"] = id

    def execute(self, line, data=None, by_job=False):
        """Run one script line, printing its output or error. ``data`` is the
        lines following it for commands that read data; ``by_job`` marks a
        command run by a scheduled job."""
        if not line.strip() or line.lstrip()[0] == "#":
            return
        counted = not by_job and line.split()[0] not in TRANSACTION_WORDS
        saved_pipe = self.pipe
        try:
            line, pipe_words = pipes.split(line)
            if pipe_words is not None:
                self.pipe = pipes.parse(pipe_words)
            spans = split_spans(line)
            if not spans:
                return
            words = [w for w, _ in spans]
            # A macro may share its name with a group of built-in commands
            # (e.g. "count"); the built-in wins only for its own sub-commands.
            if words[0] in self.macros and registry.find(words) is None:
                counted = False  # its own lines are counted
                self.call_macro(self.macros[words[0]],
                                [expr.substitute(a, self.variables) for a in words[1:]])
                return
            cmd, args = registry.resolve(words)
            self._check_permission(cmd, words, args)
            if cmd.raw:
                rest = expr.substitute(line[spans[len(cmd.name) - 1][1]:], self.variables,
                                       expr.to_literal)
                expanded = " ".join(cmd.name) + " " + rest.strip()
                arg = rest
            else:
                args = [expr.substitute(a, self.variables) for a in args]
                registry.check_args(cmd, args)
                expanded = join_words(list(cmd.name) + args)
                arg = args
            self.invoke(cmd, arg, line.strip(), expanded, data, by_job)
        except CommandError as e:
            self.error(str(e))
            if counted:
                self.note_command(failed=True)
            return
        finally:
            self.pipe = saved_pipe
        if counted:
            self.note_command(failed=False)

    def move_date(self, target):
        """Move the business date to ``target``, running scheduled jobs on
        each day they fall due, in date order then the order they were added.
        While a job runs, the business date is its day."""
        clock = self.state.clock
        start = clock.today
        clock.set(target)  # checks it is not backwards
        clock.today = start
        self.record_now()
        day = start
        while day < target:
            day += datetime.timedelta(days=1)
            due = self.state.jobs.due_on(day)
            orders_due = self.state.standing.due_on(day)
            if not due and not orders_due:
                continue
            clock.today = day
            for job in due:
                self.say("job %s (%s):" % (job.name, format_date(day)))
                saved = self.user
                self.user = job.user
                try:
                    self.execute(job.command, by_job=True)
                finally:
                    self.user = saved
                job.advance()
            for so in orders_due:
                self.say(standing.run(self.state, so))
                so.advance()
        clock.today = target

    def _check_permission(self, cmd, words, args):
        try:
            user = self.state.users.get(self.user)
        except CommandError:
            user = self.state.users.get(users.SYSTEM)  # e.g. undone away
        area = users.area_for(cmd.name, args, cmd.readonly)
        if not user.may(area):
            raise CommandError("permission denied: %s (%s) may not %s"
                               % (user.name, user.role, " ".join(words[:2])))

    def run(self, stream):
        lines = [raw.rstrip("\r\n") for raw in stream]
        self.run_nodes(blocks.parse(lines))
        if self.txn is not None:
            self.rollback()
            self.error("transaction rolled back: script ended inside it")

    def run_nodes(self, nodes):
        for node in nodes:
            kind = node[0]
            if kind == "line":
                self.execute(node[1], node[2])
            elif kind == "error":
                self.error(node[1])
            else:
                try:
                    getattr(self, "_run_" + kind)(*node[1:])
                except CommandError as e:
                    self.error(str(e))

    def call_macro(self, macro, args):
        if len(args) != len(macro.params):
            raise CommandError("usage: " + macro.usage)
        if self.depth >= macros.MAX_DEPTH:
            raise macros.TooDeep()
        self.depth += 1
        try:
            self.run_nodes(blocks.parse(macro.expand(args)))
        except macros.TooDeep:
            if self.depth > 1:
                raise
            self.error("macros nested more than %d deep" % macros.MAX_DEPTH)
        finally:
            self.depth -= 1

    def _run_define(self, header, lines):
        name, params = macros.parse_header(header, registry.is_builtin)
        self.macros[name] = macros.Macro(name, params, lines)
        self.say("defined %s" % name)

    def _run_template(self, name, lines):
        if not re.match(r"[a-z][a-z0-9_-]*\Z", name):
            raise CommandError("usage: template define NAME")
        from . import templates
        templates.parse(lines)  # report structural mistakes now
        self.templates[name] = lines
        self.say("defined %s" % name)

    def condition(self, text, word):
        if not text.strip():
            raise CommandError("usage: %s EXPRESSION" % word)
        value = evaluate(self, expr.substitute(text, self.variables, expr.to_literal))
        if not isinstance(value, bool):
            raise CommandError("%s needs true or false, not %s" % (word, expr.type_name(value)))
        return value

    def _run_if(self, cond, then_nodes, else_nodes):
        self.run_nodes(then_nodes if self.condition(cond, "if") else else_nodes)

    def _run_repeat(self, count, body):
        if not count.strip():
            raise CommandError("usage: repeat N")
        n = evaluate(self, expr.substitute(count, self.variables, expr.to_literal))
        if isinstance(n, bool) or not isinstance(n, int) or n < 0:
            raise CommandError("repeat needs a whole number, not %s" % expr.to_text(n))
        if n > blocks.MAX_LOOPS:
            raise CommandError("loop ran more than %d times" % blocks.MAX_LOOPS)
        had, old = "i" in self.variables, self.variables.get("i")
        try:
            for i in range(1, n + 1):
                self.variables["i"] = i
                self.run_nodes(body)
        finally:
            if had:
                self.variables["i"] = old
            else:
                self.variables.pop("i", None)

    def _run_while(self, cond, body):
        rounds = 0
        while self.condition(cond, "while"):
            rounds += 1
            if rounds > blocks.MAX_LOOPS:
                raise CommandError("loop ran more than %d times" % blocks.MAX_LOOPS)
            self.run_nodes(body)


def main():
    App().run(sys.stdin)
