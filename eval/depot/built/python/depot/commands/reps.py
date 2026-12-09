"""rep ..., commission plan and report commission."""
from .. import table, validate
from ..domain.calendar import format_date, parse_month
from ..domain.currencies import to_base
from ..domain.discounts import parse_percent
from ..errors import CommandError
from ..money import format_money, parse_money
from ..registry import command, query


@command("rep add NAME")
def rep_add(app, args):
    app.made(app.state.reps.add(validate.name(args[0])).id)


@command("commission plan UPTO:PERCENT...")
def commission_plan(app, args):
    plan = []
    lower = 0
    for i, text in enumerate(args):
        upto, sep, pct = text.partition(":")
        if not sep:
            raise CommandError("invalid slice %s" % text)
        last = i == len(args) - 1
        if upto == "rest":
            if not last:
                raise CommandError("rest must come last")
            plan.append((None, parse_percent(pct, allow_zero=True)))
            continue
        if last:
            raise CommandError("the plan must end with rest:PERCENT")
        cents = parse_money(upto)
        if cents <= lower:
            raise CommandError("slices must go up: %s" % text)
        plan.append((cents, parse_percent(pct, allow_zero=True)))
        lower = cents
    app.state.reps.plan = plan
    app.say("commission plan: %s" % " ".join(
        "%s:%d%%" % ("rest" if u is None else format_money(u), p) for u, p in plan))


def _documents(st, rep_id, year, month):
    """(id, date, customer, net in base) of a rep's invoices and credit notes
    dated in the month; credit notes count against."""
    customers = {c.id for c in st.customers.all() if c.rep == rep_id}
    docs = []
    for inv in st.invoices.all():
        if inv.customer_id in customers and (inv.date.year, inv.date.month) == (year, month):
            docs.append((inv.id, inv.date, inv.customer_id, to_base(inv.summary.net, inv.rate),
                         0, inv.seq))
    for cn in st.credits.credit_notes():
        if cn.customer_id in customers and (cn.date.year, cn.date.month) == (year, month):
            docs.append((cn.id, cn.date, cn.customer_id, -to_base(cn.net, cn.rate), 1, cn.seq))
    docs.sort(key=lambda d: (d[1], d[4], d[5]))  # by date, invoices first
    return [d[:4] for d in docs]


@query("report commission YYYY-MM [REP]")
def report_commission(app, args):
    st = app.state
    year, month = parse_month(args[0])
    if len(args) > 1:
        rep = st.reps.get(args[1])
        docs = _documents(st, rep.id, year, month)
        app.table([table.text("document"), table.text("date"), table.text("customer"),
                   table.number("net")],
                  [(d, format_date(dt), c, format_money(n)) for d, dt, c, n in docs])
        sales = sum(d[3] for d in docs)
        app.say("sales: %s" % format_money(sales))
        app.say("commission: %s" % format_money(st.reps.commission(sales)))
        return
    rows = []
    total_sales = total_comm = 0
    for rep in st.reps.all():
        sales = sum(d[3] for d in _documents(st, rep.id, year, month))
        comm = st.reps.commission(sales)
        total_sales += sales
        total_comm += comm
        rows.append((rep.id, rep.name, format_money(sales), format_money(comm)))
    if rows:
        rows.append(("TOTAL", "", format_money(total_sales), format_money(total_comm)))
    app.table([table.text("rep"), table.text("name"), table.number("sales"),
               table.number("commission")], rows)
