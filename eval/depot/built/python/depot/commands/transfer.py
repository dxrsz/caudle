"""export csv / import csv commands."""
from .. import csvio, expr, finder
from ..errors import CommandError
from ..registry import command, query
from ..services import imports


@query("export csv WHAT")
def export_csv(app, args):
    kind = finder.get_kind(app, args[0], "export")
    fields = [f for f in kind.fields.values() if f.exported]
    app.say(csvio.format_row([f.name for f in fields]))
    for r in kind.records():
        values = []
        for f in fields:
            v = f.get(r)
            values.append("" if f.missing is not None and v == f.missing else expr.to_text(v))
        app.say(csvio.format_row(values))


@command("import csv products|customers [strict]")
def import_csv(app, args):
    what = args[0]
    if what not in ("products", "customers"):
        raise CommandError("cannot import %s" % what)
    if len(args) > 1 and args[1] != "strict":
        raise CommandError("usage: import csv products|customers [strict]")
    rows = csvio.parse(app.data or [])
    errors, imported, skipped = imports.run(app.state, what, rows, len(args) > 1)
    for n, message in errors:
        app.say("row %d: %s" % (n, message))
    app.say("imported %d, skipped %d" % (imported, skipped))
    app.changed = imported > 0


@query("export json KIND [ID]")
def export_json(app, args):
    from .. import jsonout
    entry = jsonout.KINDS.get(args[0])
    if entry is None:
        raise CommandError("cannot export %s" % args[0])
    build, get_one, get_all = entry
    st = app.state
    if len(args) > 1:
        data = build(st, get_one(st, args[1]))
    else:
        data = [build(st, r) for r in get_all(st)]
    for line in jsonout.dumps(data).split("\n"):
        app.say(line)
