"""user ... and login commands."""
from .. import table
from ..registry import command, query, registry


@command("user add NAME ROLE")
def user_add(app, args):
    app.state.users.add(args[0], args[1])
    app.made(args[0])


@query("user list")
def user_list(app, args):
    app.table([table.text("name"), table.text("role")],
              [(u.name, u.role) for u in app.state.users.all()])


@registry.command("login NAME", readonly=True)
def login(app, args):
    app.user = app.state.users.get(args[0]).name
    app.say("logged in as %s" % app.user)
