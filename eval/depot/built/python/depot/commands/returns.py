"""return ... commands."""
from .. import table, validate
from ..domain.calendar import format_date
from ..money import format_amount
from ..registry import command, query
from ..services import returns
from . import render


@command("return create ORDER SKU QTY REASON [WH]")
def return_create(app, args):
    st = app.state
    order = st.orders.get(args[0])
    qty = st.catalogue.parse_qty(st.catalogue.get(args[1]).sku, args[2])
    wh = st.warehouses.get(args[4]).code if len(args) > 4 else None
    cn, made, fills = returns.create(st, order, args[1], qty, args[3], wh)
    app.set_last(cn.id)
    m = lambda cents: format_amount(cents, cn.currency)  # noqa: E731
    parts = ["%s %s" % (a.invoice_id, m(a.amount)) for a in made]
    if cn.unallocated:
        parts.append("credit %s" % m(cn.unallocated))
    app.say("%s credit %s: %s" % (cn.id, m(cn.amount), ", ".join(parts)))
    render.filled(app, fills)


@query("return list [CUSTOMER]")
def return_list(app, args):
    cid = app.state.customers.get(args[0]).id if args else None
    app.table([table.text("return"), table.text("order"), table.text("sku"),
               table.number("qty"), table.text("reason"), table.text("date"),
               table.number("value")],
              [(cn.id, cn.order_id, cn.sku, app.state.catalogue.qty_text(cn.sku, cn.qty), cn.reason, format_date(cn.date),
                format_amount(cn.amount, cn.currency)) for cn in app.state.credits.credit_notes(cid)])
