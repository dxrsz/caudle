"""errors ... commands: the error code catalogue."""
from .. import error_codes, table
from ..errors import CommandError
from ..registry import query


@query("errors list [GROUP]")
def errors_list(app, args):
    group = None
    if args:
        if not args[0].isdigit() or int(args[0]) not in error_codes.GROUPS:
            raise CommandError("invalid number %s" % args[0])
        group = args[0]
    app.table([table.text("code"), table.text("message")],
              [(e.code, e.template) for e in error_codes.ENTRIES
               if group is None or e.code[1] == group])


@query("errors explain CODE")
def errors_explain(app, args):
    e = error_codes.BY_CODE.get(args[0])
    if e is None:
        raise CommandError("no error code %s" % args[0])
    app.say("%s: %s" % (e.code, e.template))
    app.say(e.explanation)


@query("errors count")
def errors_count(app, args):
    app.table([table.text("code"), table.number("count")],
              sorted(app.error_counts.items()))
