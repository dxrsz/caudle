"""snapshot ... commands."""
from .. import table
from ..domain.calendar import format_date, format_day
from ..registry import command, query
from ..services import snapshots


@command("snapshot save NAME")
def snapshot_save(app, args):
    snapshots.save(app.state, args[0])
    app.say("saved %s" % args[0])


@query("snapshot list")
def snapshot_list(app, args):
    app.table([table.text("name"), table.text("date"), table.number("records")],
              [(s.name, format_date(s.date), snapshots.records(s.state))
               for s in sorted(app.state.snapshots.values(), key=lambda s: s.name)])


@command("snapshot restore NAME")
def snapshot_restore(app, args):
    app.state = snapshots.restore(app.state, args[0])
    app.say("restored %s: %s" % (args[0], format_day(app.state.clock.today)))


@query("snapshot diff NAME")
def snapshot_diff(app, args):
    rows = snapshots.diff(app.state, args[0])
    if not rows:
        app.say("no differences")
        return
    app.table([table.text("kind"), table.number("added"), table.number("removed"),
               table.number("changed")], rows)


@command("snapshot drop NAME")
def snapshot_drop(app, args):
    snapshots.drop(app.state, args[0])
    app.say("dropped %s" % args[0])
