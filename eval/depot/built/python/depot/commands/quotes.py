"""quote ... commands and report quotes."""
from .. import table, validate
from ..domain import quotes
from ..domain.calendar import format_date
from ..domain.discounts import parse_percent
from ..errors import CommandError
from ..money import HALF_UP, format_amount, round_div
from ..registry import command, query
from ..services import pricing, sales
from ..services.totals import totals
from . import render


@command("quote new CUSTOMER [DAYS]")
def quote_new(app, args):
    st = app.state
    c = st.customers.get(args[0])
    days = validate.count(args[1], "days") if len(args) > 1 else 14
    q = st.quotes.new(c.id, st.clock.today, days, c.currency)
    q.tax_inclusive = st.settings.tax_inclusive
    app.made(q.id)


@command("quote add QUOTE SKU QTY")
def quote_add(app, args):
    st = app.state
    q = st.quotes.get(args[0])
    p = st.catalogue.get(args[1])
    qty = st.catalogue.parse_qty(p.sku, args[2])
    line = pricing.add_line(st, q, p, qty)
    app.say("%s %s qty %s" % (q.id, p.sku, st.catalogue.qty_text(p.sku, line.qty)))


@command("quote remove QUOTE SKU")
def quote_remove(app, args):
    q = app.state.quotes.get(args[0])
    q.remove(args[1])
    app.say("removed %s from %s" % (args[1], q.id))


@command("quote discount QUOTE CODE")
def quote_discount(app, args):
    q = app.state.quotes.get(args[0])
    d = None if args[1] == "none" else app.state.discounts.get(args[1])
    q.set_discount(d)
    app.say("%s discount %s" % (q.id, d.code if d else "none"))


@command("quote linediscount QUOTE SKU PERCENT")
def quote_linediscount(app, args):
    q = app.state.quotes.get(args[0])
    pct = parse_percent(args[2], allow_zero=True)
    q.set_line_discount(args[1], pct)
    app.say("%s %s discount %d%%" % (q.id, args[1], pct))


@query("quote show QUOTE")
def quote_show(app, args):
    st = app.state
    q = st.quotes.get(args[0])
    c = st.customers.get(q.customer_id)
    app.say("quote: %s" % q.id)
    app.say("customer: %s %s" % (c.id, c.name))
    app.say("status: %s" % q.status)
    app.say("created: %s" % format_date(q.created))
    app.say("expires: %s" % format_date(q.expires))
    if q.order_id:
        app.say("order: %s" % q.order_id)
    if q.lost_reason:
        app.say("lost: %s" % q.lost_reason)
    qt = st.catalogue.qty_text
    render.lines_table(app, [(l.sku, st.catalogue.get(l.sku).name, qt(l.sku, l.qty), l.price,
                              l.disc_pct, l.amount) for l in q.lines], currency=q.currency)
    render.closing(app, totals(st, q).summary(), q.currency)


@query("quote list [CUSTOMER]")
def quote_list(app, args):
    st = app.state
    cid = st.customers.get(args[0]).id if args else None
    app.table([table.text("quote"), table.text("customer"), table.text("expires"),
               table.number("total"), table.text("status")],
              [(q.id, q.customer_id, format_date(q.expires),
                format_amount(totals(st, q).total, q.currency), q.status)
               for q in st.quotes.all(cid)])


@command("quote accept QUOTE")
def quote_accept(app, args):
    st = app.state
    q = st.quotes.get(args[0])
    q.require(quotes.OPEN)
    if not q.lines:
        raise CommandError("quote %s has no lines" % q.id)
    order = sales.new_order(st, st.customers.get(q.customer_id))
    q.copy_lines_to(order)
    q.accepted(order.id)
    app.say("%s accepted: order %s" % (q.id, order.id))
    app.set_last(order.id)


@command("quote lose QUOTE REASON")
def quote_lose(app, args):
    q = app.state.quotes.get(args[0])
    q.lose(validate.name(args[1], "reason"))
    app.say("%s lost" % q.id)


@query("report quotes")
def report_quotes(app, args):
    counts = {s: 0 for s in (quotes.ACCEPTED, quotes.LOST, quotes.EXPIRED, quotes.OPEN)}
    for q in app.state.quotes.all():
        counts[q.status] += 1
    for status in (quotes.ACCEPTED, quotes.LOST, quotes.EXPIRED, quotes.OPEN):
        app.say("%s: %d" % (status, counts[status]))
    decided = counts[quotes.ACCEPTED] + counts[quotes.LOST] + counts[quotes.EXPIRED]
    if decided:
        tenths = round_div(counts[quotes.ACCEPTED] * 1000, decided, HALF_UP)
        app.say("conversion: %d.%d%%" % (tenths // 10, tenths % 10))
    else:
        app.say("conversion: -")
