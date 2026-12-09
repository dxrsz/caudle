"""transfer ... commands."""
from .. import table
from ..domain import transfers
from ..domain.calendar import format_date
from ..errors import CommandError
from ..registry import command, query
from ..services import sales
from . import render


@command("transfer new FROM TO")
def transfer_new(app, args):
    st = app.state
    src = st.warehouses.get(args[0]).code
    dst = st.warehouses.get(args[1]).code
    if src == dst:
        raise CommandError("cannot move stock to the same warehouse")
    app.made(st.transfers.new(src, dst, st.clock.today).id)


@command("transfer add TRANSFER SKU QTY")
def transfer_add(app, args):
    st = app.state
    t = st.transfers.get(args[0])
    t.require(transfers.DRAFT)
    p = st.catalogue.get(args[1])
    if p.is_kit:
        raise CommandError("%s is a kit and holds no stock" % p.sku)
    qty = st.catalogue.parse_qty(p.sku, args[2])
    st.stock.check_change(t.src, p.sku, -(t.qty_of(p.sku) + qty))
    line = t.add(p.sku, qty)
    app.say("%s %s qty %s" % (t.id, p.sku, st.catalogue.qty_text(p.sku, line.qty)))


@command("transfer send TRANSFER")
def transfer_send(app, args):
    st = app.state
    t = st.transfers.get(args[0])
    t.require(transfers.DRAFT)
    if not t.lines:
        raise CommandError("transfer %s has no lines" % t.id)
    st.counts.check_free(t.src)
    for l in t.lines:
        st.stock.check_change(t.src, l.sku, -l.qty)
    for l in t.lines:
        l.lots = [list(x) for x in st.stock.send(t.src, l.sku, l.qty, "transfer %s" % t.id)]
    t.status = transfers.SENT
    t.sent = st.clock.today
    app.say("%s sent from %s" % (t.id, t.src))


@command("transfer receive TRANSFER [SKU QTY]")
def transfer_receive(app, args):
    st = app.state
    t = st.transfers.get(args[0])
    t.require(transfers.SENT, transfers.PART_RECEIVED)
    st.counts.check_free(t.dst)
    if len(args) > 1:
        l = t.line(st.catalogue.get(args[1]).sku)
        if l is None:
            raise CommandError("%s is not on %s" % (args[1], t.id))
        qty = st.catalogue.parse_qty(l.sku, args[2])
        if qty > l.outstanding:
            raise CommandError("only %s of %s still to come"
                               % (st.catalogue.qty_text(l.sku, l.outstanding), l.sku))
        arriving = [(l, qty)]
    else:
        arriving = [(l, l.outstanding) for l in t.lines if l.outstanding]
    q = st.catalogue.qty_text
    for l, qty in arriving:
        st.stock.arrive(t.dst, l.sku, l.take_lots(qty), "transfer %s" % t.id)
        l.received += qty
        app.say("%s %s received %s of %s, %s on hand %s"
                % (t.id, l.sku, q(l.sku, l.received), q(l.sku, l.qty), t.dst,
                   q(l.sku, st.stock.on_hand(t.dst, l.sku))))
        render.filled(app, sales.stock_arrived(st, t.dst, l.sku))
    t.mark_received()


@query("transfer list")
def transfer_list(app, args):
    app.table([table.text("transfer"), table.text("from"), table.text("to"),
               table.text("status"), table.text("sent")],
              [(t.id, t.src, t.dst, t.status, format_date(t.sent) if t.sent else "-")
               for t in app.state.transfers.all()])


@query("transfer show TRANSFER")
def transfer_show(app, args):
    st = app.state
    t = st.transfers.get(args[0])
    app.say("transfer: %s" % t.id)
    app.say("from: %s" % t.src)
    app.say("to: %s" % t.dst)
    app.say("status: %s" % t.status)
    app.say("created: %s" % format_date(t.created))
    if t.sent:
        app.say("sent: %s" % format_date(t.sent))
    q = st.catalogue.qty_text
    app.table([table.text("sku"), table.number("qty"), table.number("received")],
              [(l.sku, q(l.sku, l.qty), q(l.sku, l.received)) for l in t.lines])
