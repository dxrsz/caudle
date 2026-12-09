"""job ... commands."""
from .. import table
from ..domain.calendar import format_date
from ..errors import CommandError
from ..lexer import join_words
from ..registry import command, query

_USAGE = "job add NAME every N days COMMAND... | job add NAME monthly DAY COMMAND..."


@command(_USAGE)
def job_add(app, args):
    name, words = args[0], args[1:]
    spec = {"name": name, "user": app.user}
    if words[:1] == ["every"] and len(words) >= 4 and words[2] in ("days", "day"):
        if not words[1].isdigit() or int(words[1]) == 0:
            raise CommandError("invalid number of days %s" % words[1])
        spec["every"] = int(words[1])
        rest = words[3:]
    elif words[:1] == ["monthly"] and len(words) >= 3:
        if not words[1].isdigit() or not 1 <= int(words[1]) <= 31:
            raise CommandError("invalid day %s" % words[1])
        spec["monthly"] = int(words[1])
        rest = words[2:]
    else:
        raise CommandError("usage: " + _USAGE)
    spec["command"] = join_words(rest)
    job = app.state.jobs.add(spec, app.state.clock.today)
    app.made(job.name)


@query("job list")
def job_list(app, args):
    app.table([table.text("name"), table.text("schedule"), table.text("next"),
               table.text("command")],
              [(j.name, j.schedule(), format_date(j.next), j.command)
               for j in app.state.jobs.all()])


@command("job remove NAME")
def job_remove(app, args):
    app.state.jobs.remove(args[0])
    app.say("removed %s" % args[0])
