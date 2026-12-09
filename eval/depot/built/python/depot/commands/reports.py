"""report ... commands."""
from .. import table
from ..domain import aging
from ..domain.calendar import format_date
from ..money import format_amount, format_money
from ..services.totals import totals
from ..errors import CommandError
from ..registry import query, registry
from ..services import accounts, credit, reordering


@query("report aging [CUSTOMER]")
def report_aging(app, args):
    st = app.state
    today = st.clock.today
    if args:
        c = st.customers.get(args[0])
        app.table([table.text("invoice"), table.text("due"), table.number("days late"),
                   table.number("balance")],
                  [(i.id, format_date(i.due), aging.days_late(i, today),
                    format_money(i.balance)) for i in st.invoices.unpaid(c.id)])
        return
    rows = []
    totals = [0] * (len(aging.BUCKETS) + 1)
    for c in st.customers.all():
        sums = aging.aged(st.invoices.unpaid(c.id), today)
        if not any(sums):
            continue
        sums.append(sum(sums))
        totals = [a + b for a, b in zip(totals, sums)]
        rows.append([c.id, c.name] + [format_money(v) for v in sums])
    if rows:
        rows.append(["TOTAL", ""] + [format_money(v) for v in totals])
    app.table([table.text("customer"), table.text("name")]
              + [table.number(b) for b in aging.BUCKETS] + [table.number("total")], rows)


@query("report credit")
def report_credit(app, args):
    st = app.state
    rows = []
    for c in st.customers.all():
        if not c.limit and not c.hold:
            continue
        owed = accounts.owed(st, c.id)
        pending = credit.on_order(st, c.id)
        headroom = c.limit - credit.exposure(st, c.id) if c.limit else None
        rows.append((c.id, c.name, format_money(c.limit) if c.limit else "-",
                     format_money(owed), format_money(pending),
                     "-" if headroom is None else format_money(headroom),
                     "on" if c.hold else "off"))
    app.table([table.text("customer"), table.text("name"), table.number("limit"),
               table.number("owed"), table.number("on order"), table.number("headroom"),
               table.text("hold")], rows)


@query("report backorders")
def report_backorders(app, args):
    st = app.state
    app.table([table.text("order"), table.text("customer"), table.text("wh"),
               table.text("sku"), table.number("waiting")],
              [(o.id, o.customer_id, o.warehouse, l.sku, st.catalogue.qty_text(l.sku, l.backorder))
               for o, l in st.orders.waiting()])


@query("report approvals")
def report_approvals(app, args):
    st = app.state
    app.table([table.text("order"), table.text("customer"), table.number("total"),
               table.text("submitted by"), table.text("date")],
              [(o.id, o.customer_id, format_amount(totals(st, o).total, o.currency),
                o.submitted_by, format_date(o.submitted))
               for o in st.orders.all() if o.status == "pending"])


@query("report demand SKU")
def report_demand(app, args):
    st = app.state
    p = st.catalogue.get(args[0])
    q = st.catalogue.qty_text
    app.table([table.text("month"), table.number("qty")],
              [(reordering.month_label(m), q(p.sku, n)) for m, n in reordering.demand(st, p.sku)])
    app.say("forecast per month: %s" % q(p.sku, reordering.forecast(st, p.sku)))


def _reorder_table(app):
    st = app.state
    q = st.catalogue.qty_text
    app.table([table.text("sku"), table.number("available"), table.number("on order"),
               table.number("reorder"), table.number("forecast"), table.number("suggest"),
               table.text("supplier")],
              [(p.sku, q(p.sku, a), q(p.sku, o), q(p.sku, p.reorder), q(p.sku, f),
                q(p.sku, n), p.supplier or "-")
               for p, a, o, f, n in reordering.suggestions(st)])


@registry.command("report reorder [create WH]", readonly=False)
def report_reorder(app, args):
    if not args:
        app.changed = False
        _reorder_table(app)
        return
    if args[0] != "create":
        raise CommandError("usage: report reorder [create WH]")
    st = app.state
    wh = st.warehouses.get(args[1]).code
    made, skipped = reordering.create_orders(st, wh)
    for po in made:
        app.made(po.id)
    for sku in skipped:
        app.say("%s: no supplier" % sku)
    if not made and not skipped:
        app.say("nothing to order")
    app.changed = bool(made)
