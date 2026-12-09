"""order ... commands."""
from .. import table, validate
from ..domain.currencies import from_base, to_base
from ..domain import orders
from ..services import pricing, sales
from ..domain.calendar import format_date
from ..domain.discounts import format_percent, parse_percent
from ..money import format_amount, format_money, format_ratio
from ..errors import CommandError
from ..registry import command, query
from . import render
from .annotations import show_lines


@command("order new CUSTOMER")
def order_new(app, args):
    c = app.state.customers.get(args[0])
    o = sales.new_order(app.state, c)
    app.made(o.id)


@command("order add ORDER SKU QTY")
def order_add(app, args):
    o = app.state.orders.get(args[0])
    p = app.state.catalogue.get(args[1])
    qty = app.state.catalogue.parse_qty(p.sku, args[2])
    line = pricing.add_line(app.state, o, p, qty)
    app.say("%s %s qty %s" % (o.id, p.sku, app.state.catalogue.qty_text(p.sku, line.qty)))


@command("order remove ORDER SKU")
def order_remove(app, args):
    o = app.state.orders.get(args[0])
    o.remove(args[1])
    app.say("removed %s from %s" % (args[1], o.id))


@query("order show ORDER")
def order_show(app, args):
    st = app.state
    o = st.orders.get(args[0])
    c = st.customers.get(o.customer_id)
    app.say("order: %s" % o.id)
    app.say("customer: %s %s" % (c.id, c.name))
    app.say("status: %s" % o.status)
    if o.warehouse:
        app.say("warehouse: %s" % ", ".join(o.warehouses or [o.warehouse]))
    app.say("created: %s" % format_date(o.created))
    if o.submitted_by:
        app.say("submitted: %s by %s" % (format_date(o.submitted), o.submitted_by))
    if o.approved_by:
        app.say("approved by: %s" % o.approved_by)
    if o.rejected:
        app.say("rejected: %s" % o.rejected)
    for label, d in (("confirmed", o.confirmed), ("shipped", o.shipped),
                     ("cancelled", o.cancelled)):
        if d:
            app.say("%s: %s" % (label, format_date(d)))
    show_lines(app, "order", o.id)
    q = st.catalogue.qty_text
    render.lines_table(app, [(l.sku, st.catalogue.get(l.sku).name, q(l.sku, l.qty), l.price,
                              l.disc_pct, l.amount) for l in o.lines],
                       [(q(l.sku, l.reserved), q(l.sku, l.backorder), q(l.sku, l.shipped))
                        for l in o.lines]
                       if o.confirmed else None, o.currency)
    if len(o.warehouses) > 1:
        rows = []
        for w in o.warehouses:
            for l in o.lines:
                r, s = l.reserved_at.get(w, 0), l.shipped_at.get(w, 0)
                if r or s:
                    rows.append((w, l.sku, q(l.sku, r), q(l.sku, s)))
        app.table([table.text("wh"), table.text("sku"), table.number("reserved"),
                   table.number("shipped")], rows)
    t = sales.totals(st, o)
    for lt in t.lines:
        if lt.promo:
            app.say("promo %s: %s %s off" % (lt.promo.name, lt.line.sku,
                                             format_amount(lt.promo_value, o.currency)))
    if t.order_promo:
        app.say("promo %s: order %s off" % (t.order_promo.name, format_amount(t.discount, o.currency)))
    render.closing(app, t.summary(), o.currency)


@query("order list [CUSTOMER]")
def order_list(app, args):
    cid = None
    if args:
        cid = app.state.customers.get(args[0]).id
    app.table([table.text("order"), table.text("customer"), table.number("lines"),
               table.number("total"), table.text("status"), table.text("created")],
              [(o.id, o.customer_id, len(o.lines),
                format_amount(sales.totals(app.state, o).total, o.currency), o.status,
                format_date(o.created))
               for o in app.state.orders.all(cid)])


@command("order confirm ORDER WH [partial] | order confirm ORDER any")
def order_confirm(app, args):
    o = app.state.orders.get(args[0])
    if args[1] == "any":
        if len(args) > 2:
            raise CommandError("usage: order confirm ORDER WH [partial] | order confirm ORDER any")
        sales.confirm(app.state, o, None)
        app.say("%s confirmed from %s" % (o.id, ", ".join(o.warehouses)))
        return
    wh = app.state.warehouses.get(args[1]).code
    if len(args) > 2 and args[2] != "partial":
        raise CommandError("usage: order confirm ORDER WH [partial] | order confirm ORDER any")
    sales.confirm(app.state, o, wh, partial=len(args) > 2)
    app.say("%s confirmed" % o.id)


@command("order ship ORDER [WH]")
def order_ship(app, args):
    st = app.state
    o = st.orders.get(args[0])
    wh = st.warehouses.get(args[1]).code if len(args) > 1 else None
    invoices = sales.ship(st, o, wh)
    for inv in invoices:
        where = " from %s" % inv.warehouse if len(o.warehouses) > 1 else ""
        app.say("%s %s, invoice %s%s" % (o.id, o.status, inv.id, where))
    app.set_last(invoices[-1].id)


@command("order cancel ORDER")
def order_cancel(app, args):
    o = app.state.orders.get(args[0])
    sales.cancel(app.state, o)
    if o.status == "cancelled":
        app.say("%s cancelled" % o.id)
    else:
        app.say("%s cancelled what had not shipped" % o.id)


@command("order discount ORDER CODE")
def order_discount(app, args):
    o = app.state.orders.get(args[0])
    d = None if args[1] == "none" else app.state.discounts.get(args[1])
    o.set_discount(d)
    app.say("%s discount %s" % (o.id, d.code if d else "none"))


@command("order linediscount ORDER SKU PERCENT")
def order_linediscount(app, args):
    o = app.state.orders.get(args[0])
    pct = parse_percent(args[2], allow_zero=True)
    o.set_line_discount(args[1], pct)
    app.say("%s %s discount %s" % (o.id, args[1], format_percent(pct)))


@query("order margin ORDER")
def order_margin(app, args):
    st = app.state
    o = st.orders.get(args[0])
    by_sku = {}
    for inv in st.invoices.for_order(o):
        for l in inv.lines:
            qty, net, cost = by_sku.get(l.sku, (0, 0, 0))
            # margin is in base currency: nets convert at the invoice's rate
            by_sku[l.sku] = (qty + l.qty, net + to_base(l.net, inv.rate),
                             cost + l.qty * l.unit_cost)
    rows = []
    for line in o.lines:
        if line.sku in by_sku:
            qty, net, cost = by_sku[line.sku]
            rows.append((line.sku, st.catalogue.qty_text(line.sku, qty), format_money(net), format_money(cost),
                         format_money(net - cost)))
    app.table([table.text("sku"), table.number("qty"), table.number("net"),
               table.number("cost"), table.number("margin")], rows)
    net = sum(v[1] for v in by_sku.values())
    cost = sum(v[2] for v in by_sku.values())
    app.say("net: %s" % format_money(net))
    app.say("cost: %s" % format_money(cost))
    app.say("margin: %s (%s)" % (format_money(net - cost), format_ratio(net - cost, net)))


@command("order submit ORDER")
def order_submit(app, args):
    o = app.state.orders.get(args[0])
    orders.submit(o, app.user, app.state.clock.today)
    app.say("%s pending" % o.id)


@command("order approve ORDER")
def order_approve(app, args):
    o = app.state.orders.get(args[0])
    orders.approve(o, app.user)
    app.say("%s approved" % o.id)


@command("order reject ORDER REASON")
def order_reject(app, args):
    o = app.state.orders.get(args[0])
    orders.reject(o, validate.name(args[1], "reason"))
    app.say("%s rejected" % o.id)
