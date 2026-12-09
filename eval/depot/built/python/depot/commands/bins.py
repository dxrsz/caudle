"""bin add, stock put, stock bins and picklist."""
from .. import table
from ..domain import orders
from ..domain.bins import walk_key
from ..errors import CommandError
from ..registry import command, query
from ..services import picking


@command("bin add WH BIN")
def bin_add(app, args):
    wh = app.state.warehouses.get(args[0]).code
    app.state.bins.add(wh, args[1])
    app.say("added bin %s at %s" % (args[1], wh))


@command("stock put WH SKU BIN QTY")
def stock_put(app, args):
    st = app.state
    wh = st.warehouses.get(args[0]).code
    sku = st.catalogue.get(args[1]).sku
    st.bins.check(wh, args[2])
    qty = st.catalogue.parse_qty(sku, args[3])
    st.bins.put(wh, sku, args[2], qty, st.stock.on_hand(wh, sku))
    held = st.bins.contents(wh, sku, st.stock.on_hand(wh, sku))
    app.say("%s %s in %s: %s" % (wh, sku, args[2], st.catalogue.qty_text(sku, held[args[2]])))


@query("stock bins WH")
def stock_bins(app, args):
    st = app.state
    wh = st.warehouses.get(args[0]).code
    q = st.catalogue.qty_text
    rows, loose = [], []
    for _, sku, on_hand, _, _ in st.stock.lines(wh):
        held = st.bins.contents(wh, sku, on_hand)
        rows += [(b, sku, n) for b, n in held.items()]
        rest = on_hand - sum(held.values())
        if rest:
            loose.append(("-", sku, q(sku, rest)))
    rows.sort(key=lambda r: (r[0], r[1]))
    app.table([table.text("bin"), table.text("sku"), table.number("qty")],
              [(b, s, q(s, n)) for b, s, n in rows] + loose)


@query("picklist ORDER")
def picklist(app, args):
    st = app.state
    o = st.orders.get(args[0])
    if o.status not in orders.OPEN_STATUSES:
        raise CommandError("order %s is %s" % (o.id, o.status))
    q = st.catalogue.qty_text
    app.table([table.text("bin"), table.text("sku"), table.text("name"), table.number("qty")],
              [(b or "-", s, st.catalogue.get(s).name, q(s, n))
               for _, b, s, n in picking.picks(st, o)])
