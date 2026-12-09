"""currency ... commands."""
from .. import table
from ..domain.calendar import format_date, parse_date
from ..domain.currencies import BASE, check_code, format_rate, parse_rate
from ..registry import command, query


@command("currency add CODE")
def currency_add(app, args):
    code = check_code(args[0])
    app.state.currencies.add(code)
    app.made(code)


@command("currency rate CODE RATE [DATE]")
def currency_rate(app, args):
    st = app.state
    code = st.currencies.check(args[0])
    rate = parse_rate(args[1])
    since = parse_date(args[2]) if len(args) > 2 else st.clock.today
    st.currencies.set_rate(code, rate, since)
    app.say("%s rate %s from %s" % (code, format_rate(rate), format_date(since)))


@query("currency list")
def currency_list(app, args):
    st = app.state
    rows = []
    for code in st.currencies.codes():
        rate, since = st.currencies.current(code, st.clock.today)
        rows.append((code, format_rate(rate) if rate else "-",
                     "base" if code == BASE else (format_date(since) if since else "-")))
    app.table([table.text("code"), table.number("rate"), table.text("since")], rows)
