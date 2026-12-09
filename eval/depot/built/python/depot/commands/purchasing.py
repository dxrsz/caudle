"""supplier ... and po ... commands."""
from .. import table, validate
from ..domain.calendar import format_date
from ..money import format_money
from ..registry import command, query
from ..services import costing
from . import render
from .annotations import show_lines


@command("supplier add NAME")
def supplier_add(app, args):
    s = app.state.suppliers.add(validate.name(args[0]))
    app.made(s.id)


@query("supplier list")
def supplier_list(app, args):
    app.table([table.text("id"), table.text("name")],
              [(s.id, s.name) for s in app.state.suppliers.all()])


@command("po new SUPPLIER WH")
def po_new(app, args):
    s = app.state.suppliers.get(args[0])
    wh = app.state.warehouses.get(args[1])
    po = app.state.purchase_orders.new(s.id, wh.code, app.state.clock.today)
    app.made(po.id)


@command("po add PO SKU QTY COST")
def po_add(app, args):
    po = app.state.purchase_orders.get(args[0])
    p = app.state.catalogue.get(args[1])
    if p.is_kit:
        raise CommandError("%s is a kit and holds no stock" % p.sku)
    qty = app.state.catalogue.parse_qty(p.sku, args[2])
    cost = validate.price(args[3])
    line = po.add(p.sku, qty, cost)
    app.say("%s %s qty %s" % (po.id, p.sku, app.state.catalogue.qty_text(p.sku, line.qty)))


@command("po send PO")
def po_send(app, args):
    po = app.state.purchase_orders.get(args[0])
    po.send(app.state.clock.today)
    app.say("%s sent" % po.id)


@command("po receive PO SKU QTY")
def po_receive(app, args):
    st = app.state
    po = st.purchase_orders.get(args[0])
    qty = st.catalogue.parse_qty(st.catalogue.get(args[1]).sku, args[2])
    po.check_receive(args[1], qty, st.catalogue.qty_text)
    line = po.receive(args[1], qty)
    fills = costing.receive(st, po.warehouse, line.sku, qty, line.cost,
                            "receive %s" % po.id, from_supplier=True)
    q = st.catalogue.qty_text
    app.say("%s %s received %s of %s, %s on hand %s"
            % (po.id, line.sku, q(line.sku, line.received), q(line.sku, line.qty),
               po.warehouse, q(line.sku, st.stock.on_hand(po.warehouse, line.sku))))
    render.filled(app, fills)


@command("po cancel PO")
def po_cancel(app, args):
    po = app.state.purchase_orders.get(args[0])
    po.cancel()
    if po.status == "cancelled":
        app.say("%s cancelled" % po.id)
    else:
        app.say("%s cancelled what had not arrived" % po.id)


@query("po show PO")
def po_show(app, args):
    st = app.state
    po = st.purchase_orders.get(args[0])
    s = st.suppliers.get(po.supplier_id)
    app.say("po: %s" % po.id)
    app.say("supplier: %s %s" % (s.id, s.name))
    app.say("warehouse: %s" % po.warehouse)
    app.say("status: %s" % po.status)
    app.say("created: %s" % format_date(po.created))
    if po.sent:
        app.say("sent: %s" % format_date(po.sent))
    show_lines(app, "po", po.id)
    app.table([table.text("sku"), table.number("ordered"), table.number("received"),
               table.number("cost"), table.number("amount")],
              [(l.sku, st.catalogue.qty_text(l.sku, l.qty),
                st.catalogue.qty_text(l.sku, l.received),
                format_money(l.cost), format_money(l.amount))
               for l in po.lines])
    app.say("total: %s" % format_money(po.total))


@query("po list")
def po_list(app, args):
    app.table([table.text("po"), table.text("supplier"), table.text("wh"),
               table.text("status"), table.number("total")],
              [(po.id, po.supplier_id, po.warehouse, po.status, format_money(po.total))
               for po in app.state.purchase_orders.all()])
