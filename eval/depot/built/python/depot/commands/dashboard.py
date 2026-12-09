"""dashboard: the business at a glance."""
from .. import table
from ..domain import books as gl
from ..domain import orders
from ..domain.calendar import format_day
from ..domain.currencies import to_base
from ..money import format_money
from ..registry import query
from ..services import dunning, reordering

STATUS_ORDER = (orders.DRAFT, orders.PENDING, orders.APPROVED, orders.CONFIRMED,
                orders.PART_SHIPPED, orders.SHIPPED, orders.CANCELLED)


def _sales(st, year, month):
    """Net of invoices dated in the month less credit notes, in base currency."""
    total = 0
    for inv in st.invoices.all():
        if (inv.date.year, inv.date.month) == (year, month):
            total += to_base(inv.summary.net, inv.rate)
    for cn in st.credits.credit_notes():
        if (cn.date.year, cn.date.month) == (year, month):
            total -= to_base(cn.net, cn.rate)
    return total


@query("dashboard")
def dashboard(app, args):
    st = app.state
    today = st.clock.today
    app.say("date: %s" % format_day(today))
    counts = {}
    for o in st.orders.all():
        counts[o.status] = counts.get(o.status, 0) + 1
    app.say("orders: %s" % (", ".join("%s %d" % (s, counts[s]) for s in STATUS_ORDER
                                       if s in counts) or "none"))
    last = (today.year - 1, 12) if today.month == 1 else (today.year, today.month - 1)
    app.say("sales this month: %s" % format_money(_sales(st, today.year, today.month)))
    app.say("sales last month: %s" % format_money(_sales(st, *last)))
    owed = sum(to_base(i.balance, i.rate) for i in st.invoices.all() if i.balance > 0)
    overdue = sum(to_base(i.balance, i.rate) for i in dunning.overdue(st))
    app.say("owed: %s" % format_money(owed))
    app.say("overdue: %s" % format_money(overdue))
    value = sum(q * st.catalogue.get(sku).cost for _, sku, q, _, _ in st.stock.lines())
    value += sum(n * st.catalogue.get(sku).cost for sku, n in st.stock.transit.items())
    app.say("stock value: %s" % format_money(value))
    app.say("below reorder: %d" % len(reordering.suggestions(st)))
    app.say("backorders waiting: %d" % len(st.orders.waiting()))
    app.say("awaiting approval: %d" % counts.get(orders.PENDING, 0))
    d, c = st.books.balances().get(gl.CASH, (0, 0))
    app.say("cash: %s" % format_money(d - c))
    debtors = {}
    for i in st.invoices.all():
        if i.balance > 0:
            debtors[i.customer_id] = debtors.get(i.customer_id, 0) + to_base(i.balance, i.rate)
    top = sorted(debtors.items(), key=lambda kv: (-kv[1], kv[0]))[:5]
    app.table([table.text("customer"), table.text("name"), table.number("owed")],
              [(cid, st.customers.get(cid).name, format_money(v)) for cid, v in top])
