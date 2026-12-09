"""Recording commands in the audit log, undo/redo, and transactions.

Undo works by replay: the state is rebuilt from scratch by running every
recorded command except those undone. Since the same input always gives the
same result, that is exactly the state as if they had never been typed.

A step for undo is the last command recorded, together with the entries of
scheduled jobs it set off, or a whole committed transaction.
"""
import io

from .errors import CommandError
from .lexer import split_spans
from .registry import registry
from .state import State


class Pending:
    """The command running now, to be recorded in the audit log if it
    succeeds and changed something (or earlier, via ``record_now``)."""

    def __init__(self, typed, expanded, data, user, by_job, date, group):
        self.typed = typed
        self.date = date  # the business date when it was typed
        self.expanded = expanded
        self.data = data
        self.user = user
        self.by_job = by_job
        self.group = group  # transaction number, or None
        self.changed = True  # a handler may clear this if it changed nothing
        self.recorded = False


class Transaction:
    def __init__(self, number, saved_state, audit_length, redo_stack):
        self.number = number
        self.saved_state = saved_state  # a copy of the state at ``begin``
        self.snapshots = dict(saved_state.snapshots)
        self.audit_length = audit_length
        self.redo_stack = redo_stack
        self.commands = 0
        self.failed = 0


class History:
    """Mixed into App: needs ``state``, ``user``, ``out``, ``variables``."""

    def init_history(self):
        self.redo_stack = []  # steps undone (lists of audit entries), most recent last
        self.current = None  # the Pending command running now
        self.replaying = False
        self.txn = None  # the open Transaction
        self._txn_count = 0

    # ------------------------------------------------------------ recording

    @property
    def changed(self):
        return self.current.changed if self.current else True

    @changed.setter
    def changed(self, value):
        if self.current:
            self.current.changed = value

    def record_now(self):
        """Record the running command in the audit log now, before what it
        sets off (e.g. scheduled jobs) records its own entries."""
        cur = self.current
        if cur is None or cur.recorded:
            return
        cur.recorded = True
        self.state.audit.record(cur.date, cur.typed, cur.expanded, cur.data,
                                cur.user, cur.by_job, cur.group)
        if not cur.by_job and not self.replaying:
            self.redo_stack = []

    def invoke(self, cmd, handler_arg, typed, expanded, data, by_job, group=None):
        """Run a resolved command's handler, recording it when it is done."""
        prev, prev_data = self.current, self.data
        self.data = data
        if group is None and self.txn is not None:
            group = self.txn.number
        self.current = None if cmd.readonly else Pending(
            typed, expanded, data, self.user, by_job, self.state.clock.today, group)
        try:
            cmd.handler(self, handler_arg)
            if self.current is not None and self.current.changed:
                self.record_now()
        finally:
            self.current, self.data = prev, prev_data

    def _run_quietly(self, entries):
        """Re-run recorded audit entries with output discarded and script
        variables left as they were. Entries made by scheduled jobs are
        skipped: the command that set the jobs off runs them again."""
        saved = self.out, dict(self.variables), self.user, self.replaying
        self.out = io.StringIO()
        self.replaying = True
        try:
            for e in entries:
                if e.by_job:
                    continue
                spans = split_spans(e.expanded)
                cmd, args = registry.resolve([w for w, _ in spans])
                assert not cmd.readonly
                arg = e.expanded[spans[len(cmd.name) - 1][1]:] if cmd.raw else args
                self.user = e.user
                self.invoke(cmd, arg, e.command, e.expanded, e.data, False, e.group)
        finally:
            self.out, self.variables, self.user, self.replaying = saved

    # ------------------------------------------------------------ undo / redo

    def undo(self):
        """Reverse the last step; returns a description of it."""
        if self.txn is not None:
            raise CommandError("cannot undo inside a transaction")
        entries = self.state.audit.entries
        if not entries:
            raise CommandError("nothing to undo")
        i = len(entries) - 1
        while i > 0 and entries[i].by_job:
            i -= 1
        group = entries[i].group
        if group is not None:
            while i > 0 and entries[i - 1].group == group:
                i -= 1
        step = [e for e in entries[i:] if not e.by_job]
        for e in step:
            if e.expanded.startswith("year close "):
                raise CommandError("cannot undo past the close of year %s"
                                   % e.expanded.split()[2])
        history = entries[:i]
        redo = self.redo_stack
        self.state = State()
        self._run_quietly(history)
        self.redo_stack = redo + [step]
        return self._describe(step)

    def redo(self):
        """Put back the last step undone; returns a description of it."""
        if self.txn is not None:
            raise CommandError("cannot redo inside a transaction")
        if not self.redo_stack:
            raise CommandError("nothing to redo")
        step = self.redo_stack.pop()
        self._run_quietly(step)
        return self._describe(step)

    @staticmethod
    def _describe(step):
        if len(step) == 1 and step[0].group is None:
            return step[0].command
        return "transaction of %d command%s" % (len(step), "" if len(step) == 1 else "s")

    # ------------------------------------------------------------ transactions

    def begin(self):
        if self.txn is not None:
            raise CommandError("already in a transaction")
        self._txn_count += 1
        saved = self.state.copy()
        saved.snapshots = self.state.snapshots
        self.txn = Transaction(self._txn_count, saved, len(self.state.audit.entries),
                               list(self.redo_stack))

    def note_command(self, failed):
        """Count a command run inside the open transaction."""
        if self.txn is not None:
            self.txn.commands += 1
            if failed:
                self.txn.failed += 1

    def rollback(self):
        """Take back everything the open transaction did."""
        if self.txn is None:
            raise CommandError("no transaction")
        txn, self.txn = self.txn, None
        audit = self.state.audit
        del audit.entries[txn.audit_length:]
        restored = txn.saved_state.copy()
        restored.audit = audit
        restored.snapshots = txn.saved_state.snapshots
        restored.snapshots.clear()
        restored.snapshots.update(txn.snapshots)
        self.state = restored
        self.redo_stack = txn.redo_stack
        return txn

    def commit(self):
        """End the open transaction; roll it back if anything in it failed."""
        if self.txn is None:
            raise CommandError("no transaction")
        txn = self.txn
        if txn.failed:
            self.rollback()
            raise CommandError("transaction rolled back: %d of %d commands failed"
                               % (txn.failed, txn.commands))
        self.txn = None
        return txn
