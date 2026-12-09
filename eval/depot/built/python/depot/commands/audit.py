"""audit ... commands."""
from .. import table, validate
from ..domain.calendar import format_date
from ..errors import CommandError
from ..registry import query

_USAGE = "audit list [last N] [match TEXT]"


@query(_USAGE)
def audit_list(app, args):
    last = match = None
    seen = set()
    for i in range(0, len(args), 2):
        key, value = args[i], args[i + 1]
        if key in seen or key not in ("last", "match"):
            raise CommandError("usage: " + _USAGE)
        seen.add(key)
        if key == "last":
            last = validate.count(value)
        else:
            match = value
    app.table([table.number("seq"), table.text("date"), table.text("user"),
               table.text("command")],
              [(e.seq, format_date(e.date), e.user, e.command)
               for e in app.state.audit.select(last, match)])


@query("audit count")
def audit_count(app, args):
    app.say(str(len(app.state.audit.entries)))


# undo and redo are not themselves recorded, so they register as queries.
@query("undo")
def undo(app, args):
    app.say("undone: %s" % app.undo())


@query("redo")
def redo(app, args):
    app.say("redone: %s" % app.redo())


@query("begin")
def begin(app, args):
    app.begin()
    app.say("transaction started")


@query("commit")
def commit(app, args):
    txn = app.commit()
    app.say("committed %d command%s" % (txn.commands, "" if txn.commands == 1 else "s"))


@query("rollback")
def rollback(app, args):
    txn = app.rollback()
    app.say("rolled back %d command%s" % (txn.commands, "" if txn.commands == 1 else "s"))
