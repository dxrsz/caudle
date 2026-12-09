"""statement CUSTOMER [FROM TO]."""
from .. import table
from ..domain.calendar import format_date, parse_date
from ..errors import CommandError
from ..money import format_amount
from ..registry import query
from ..services import accounts, dunning, statements


@query("statement CUSTOMER [FROM TO]")
def statement(app, args):
    st = app.state
    c = st.customers.get(args[0])
    start = end = None
    if len(args) > 1:
        start, end = parse_date(args[1]), parse_date(args[2])
        if start > end:
            raise CommandError("%s is after %s" % (format_date(start), format_date(end)))
    m = lambda cents: format_amount(cents, c.currency)  # noqa: E731
    opening, rows = statements.statement(st, c.id, start, end)
    app.say("statement: %s %s" % (c.id, c.name))
    if start is None:
        app.say("period: all")
    else:
        app.say("period: %s to %s" % (format_date(start), format_date(end)))
        app.say("opening balance: %s" % m(opening))
    app.table([table.text("date"), table.text("ref"), table.text("detail"),
               table.number("charge"), table.number("payment"), table.number("balance")],
              [(format_date(d), ref, detail, m(charge) if charge else "",
                m(paid) if paid else "", m(bal)) for d, ref, detail, charge, paid, bal in rows])
    overdue = sum(i.balance for i in dunning.overdue(st) if i.customer_id == c.id)
    app.say("owed: %s" % m(accounts.owed(st, c.id)))
    app.say("overdue: %s" % m(overdue))
    credit = st.credits.credit(c.id)
    if credit:
        app.say("credit: %s" % m(credit))
