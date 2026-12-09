"""invoice ... commands."""
from .. import table
from ..domain.calendar import format_date
from ..money import format_amount
from ..registry import query
from . import render
from .annotations import show_lines


@query("invoice show ID")
def invoice_show(app, args):
    inv = app.state.invoices.get(args[0])
    c = app.state.customers.get(inv.customer_id)
    app.say("invoice: %s" % inv.id)
    app.say("order: %s" % inv.order_id)
    app.say("customer: %s %s" % (c.id, c.name))
    app.say("date: %s" % format_date(inv.date))
    app.say("due: %s" % format_date(inv.due))
    if inv.dunning_level:
        app.say("dunning level: %d" % inv.dunning_level)
    show_lines(app, "invoice", inv.id)
    q = app.state.catalogue.qty_text
    render.lines_table(app, [(l.sku, l.name, q(l.sku, l.qty), l.price, l.disc_pct, l.amount)
                             for l in inv.lines], currency=inv.currency)
    m = inv.currency
    render.closing(app, inv.summary, m)
    app.say("paid: %s" % format_amount(inv.paid, m))
    if inv.credited:
        app.say("credited: %s" % format_amount(inv.credited, m))
    app.say("balance: %s" % format_amount(inv.balance, m))


@query("invoice list [CUSTOMER]")
def invoice_list(app, args):
    cid = app.state.customers.get(args[0]).id if args else None
    today = app.state.clock.today
    app.table([table.text("invoice"), table.text("order"), table.text("customer"),
               table.text("date"), table.text("due"), table.number("total"),
               table.number("balance"), table.text("status")],
              [(i.id, i.order_id, i.customer_id, format_date(i.date), format_date(i.due),
                format_amount(i.total, i.currency), format_amount(i.balance, i.currency),
                i.status(today))
               for i in app.state.invoices.all(cid)])
