"""date ... commands."""
import datetime

from .. import table, validate
from ..domain.calendar import format_date, format_day, parse_date, parse_month
from ..errors import CommandError
from ..registry import command, query


@query("date")
def date_show(app, args):
    app.say(format_day(app.state.clock.today))


@command("date set YYYY-MM-DD")
def date_set(app, args):
    app.move_date(parse_date(args[0]))
    app.say(format_day(app.state.clock.today))


@command("date advance N [working]")
def date_advance(app, args):
    clock = app.state.clock
    n = validate.count(args[0], "days")
    if len(args) > 1:
        if args[1] != "working":
            raise CommandError("usage: date advance N [working]")
        app.move_date(clock.add_working(clock.today, n))
    else:
        app.move_date(clock.today + datetime.timedelta(days=n))
    app.say(format_day(clock.today))


@command("holiday add DATE NAME")
def holiday_add(app, args):
    d = parse_date(args[0])
    name = validate.name(args[1])
    app.state.clock.add_holiday(d, name)
    app.say("added holiday %s %s" % (format_day(d), name))


@query("holiday list")
def holiday_list(app, args):
    hols = app.state.clock.holidays
    app.table([table.text("date"), table.text("day"), table.text("name")],
              [(format_date(d), format_day(d)[-3:], hols[d]) for d in sorted(hols)])


@query("calendar YYYY-MM")
def calendar(app, args):
    year, month = parse_month(args[0])
    for line in app.state.clock.month_lines(year, month):
        app.say(line)
