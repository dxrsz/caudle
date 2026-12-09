"""category ... commands."""
from .. import validate
from ..domain.categories import Category, check_code
from ..errors import CommandError
from ..registry import command, query


@command("category add CODE NAME [PARENT]")
def category_add(app, args):
    code = check_code(args[0])
    name = validate.name(args[1])
    parent = None
    if len(args) > 2:
        parent = app.state.categories.get(args[2]).code
    app.state.categories.add(Category(code, name, parent))
    app.made(code)


@query("category tree")
def category_tree(app, args):
    lines = ["%s%s  %s" % ("  " * depth, c.code, c.name)
             for depth, c in app.state.categories.walk()]
    for line in lines or ["(none)"]:
        app.say(line)


@command("category remove CODE")
def category_remove(app, args):
    app.state.categories.get(args[0])
    if app.state.catalogue.in_category({args[0]}):
        raise CommandError("category %s has products" % args[0])
    app.state.categories.remove(args[0])
    app.say("removed %s" % args[0])
