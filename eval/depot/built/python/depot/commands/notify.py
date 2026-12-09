"""notify ... and outbox ... commands."""
from .. import table, validate
from ..domain.calendar import format_date
from ..errors import CommandError
from ..lexer import split_spans
from ..registry import command, query, registry

_USAGE = "notify add EVENT TO TEXT [when EXPRESSION]"


@registry.command(_USAGE, raw=True)
def notify_add(app, text):
    spans = split_spans(text)
    if len(spans) < 3:
        raise CommandError("usage: " + _USAGE)
    (event, _), (to, _), (body, end) = spans[:3]
    rest = text[end:].strip()
    when = None
    if rest:
        if not rest.startswith("when ") or not rest[5:].strip():
            raise CommandError("usage: " + _USAGE)
        when = rest[5:].strip()
        from .. import expr
        expr.parse(when)  # report mistakes now
    validate.name(to, "recipient")
    r = app.state.notifications.add(event, to, body, when)
    app.say("added rule %d" % r.no)


@query("notify list")
def notify_list(app, args):
    app.table([table.number("no"), table.text("event"), table.text("to"),
               table.text("text"), table.text("when")],
              [(r.no, r.event, r.to, r.text, r.when or "-")
               for r in app.state.notifications.rules()])


@command("notify remove N")
def notify_remove(app, args):
    no = validate.quantity(args[0])
    app.state.notifications.remove(no)
    app.say("removed rule %d" % no)


@query("outbox list")
def outbox_list(app, args):
    app.table([table.number("no"), table.text("date"), table.text("to"), table.text("event")],
              [(m.no, format_date(m.date), m.to, m.event)
               for m in app.state.notifications.outbox])


@query("outbox show N")
def outbox_show(app, args):
    if not args[0].isdigit():
        raise CommandError("no message %s" % args[0])
    m = app.state.notifications.message(int(args[0]))
    app.say("no: %d" % m.no)
    app.say("date: %s" % format_date(m.date))
    app.say("to: %s" % m.to)
    app.say("event: %s" % m.event)
    for line in m.text.split("\n"):
        app.say(line)


@command("outbox clear")
def outbox_clear(app, args):
    n = len(app.state.notifications.outbox)
    app.state.notifications.clear()
    app.say("cleared %d" % n)
