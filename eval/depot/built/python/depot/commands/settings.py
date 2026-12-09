"""config ... commands."""
from .. import table
from ..registry import command, query


@command("config set KEY VALUE")
def config_set(app, args):
    old = app.state.settings.set(args[0], args[1])
    app.say("%s %s -> %s" % (args[0], old, app.state.settings.get(args[0])))


@query("config get KEY")
def config_get(app, args):
    app.say(app.state.settings.get(args[0]))


@query("config list")
def config_list(app, args):
    app.table([table.text("key"), table.text("value"), table.text("default")],
              app.state.settings.rows())
