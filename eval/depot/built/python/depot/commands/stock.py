"""warehouse ... and stock ... commands."""
from .. import table, validate
from ..domain.calendar import format_date, parse_date
from ..domain.warehouses import Warehouse
from ..errors import CommandError
from ..money import format_money
from ..registry import command, query
from ..services import costing, sales
from . import render


@command("warehouse add CODE NAME")
def warehouse_add(app, args):
    code = validate.warehouse_code(args[0])
    name = validate.name(args[1])
    app.state.warehouses.add(Warehouse(code, name))
    app.made(code)


@query("warehouse list")
def warehouse_list(app, args):
    app.table([table.text("code"), table.text("name")],
              [(w.code, w.name) for w in app.state.warehouses.all()])


def _wh_sku(app, wh, sku):
    app.state.warehouses.get(wh)
    if app.state.catalogue.get(sku).is_kit:
        raise CommandError("%s is a kit and holds no stock" % sku)


def _on_hand_line(app, wh, sku):
    st = app.state
    return "%s %s on hand %s" % (wh, sku, st.catalogue.qty_text(sku, st.stock.on_hand(wh, sku)))


_RECEIVE = "stock receive WH SKU QTY [COST] [lot LOT [expires DATE]]"


def _options(args, allowed, usage):
    """Parse trailing ``keyword value`` pairs into a dict."""
    if len(args) % 2:
        raise CommandError("usage: " + usage)
    out = {}
    for i in range(0, len(args), 2):
        if args[i] not in allowed or args[i] in out:
            raise CommandError("usage: " + usage)
        out[args[i]] = args[i + 1]
    return out


def _lot_line(app, wh, sku, lot):
    st = app.state
    l = st.stock.lot(wh, sku, lot)
    return "%s, lot %s %s" % (_on_hand_line(app, wh, sku), lot,
                              st.catalogue.qty_text(sku, l.on_hand))


@command("stock receive WH SKU QTY [COST] [lot LOT] [expires DATE]")
def stock_receive(app, args):
    wh, sku = args[0], args[1]
    _wh_sku(app, wh, sku)
    qty = app.state.catalogue.parse_qty(sku, args[2])
    rest = args[3:]
    cost = None
    if len(rest) % 2:
        cost = validate.price(rest[0])
        rest = rest[1:]
    opts = _options(rest, ("lot", "expires"), _RECEIVE)
    lot = validate.lot(opts["lot"]) if "lot" in opts else None
    if "expires" in opts and lot is None:
        raise CommandError("expires needs a lot")
    expires = parse_date(opts["expires"]) if "expires" in opts else None
    fills = costing.receive(app.state, wh, sku, qty, cost, "receive %s %s" % (wh, sku),
                            lot=lot, expires=expires)
    app.say(_lot_line(app, wh, sku, lot) if lot else _on_hand_line(app, wh, sku))
    render.filled(app, fills)


@command("stock adjust WH SKU CHANGE REASON [lot LOT]")
def stock_adjust(app, args):
    wh, sku = args[0], args[1]
    _wh_sku(app, wh, sku)
    change = app.state.catalogue.parse_qty(sku, args[2], signed=True)
    reason = validate.name(args[3], "reason")
    opts = _options(args[4:], ("lot",), "stock adjust WH SKU CHANGE REASON [lot LOT]")
    lot = opts.get("lot")
    fills = costing.adjust(app.state, wh, sku, change, reason, lot)
    app.say(_lot_line(app, wh, sku, lot) if lot else _on_hand_line(app, wh, sku))
    render.filled(app, fills)


@command("stock move FROM TO SKU QTY")
def stock_move(app, args):
    src, dst, sku = args[0], args[1], args[2]
    _wh_sku(app, src, sku)
    app.state.warehouses.get(dst)
    if src == dst:
        raise CommandError("cannot move stock to the same warehouse")
    app.state.counts.check_free(src)
    app.state.counts.check_free(dst)
    qty = app.state.catalogue.parse_qty(sku, args[3])
    app.state.stock.move(src, dst, sku, qty)
    app.say("%s, %s" % (_on_hand_line(app, src, sku), _on_hand_line(app, dst, sku)))
    render.filled(app, sales.stock_arrived(app.state, dst, sku))


@query("stock list [WH]")
def stock_list(app, args):
    wh = args[0] if args else None
    if wh is not None:
        app.state.warehouses.get(wh)
    app.table([table.text("wh"), table.text("sku"), table.number("on hand"),
               table.number("reserved"), table.number("available")],
              [(w, s) + tuple(app.state.catalogue.qty_text(s, q) for q in qs)
               for w, s, *qs in app.state.stock.lines(wh)] + _kit_rows(app, wh))


def _kit_rows(app, wh):
    """Kits after ordinary stock: what could be made at each warehouse."""
    st = app.state
    rows = []
    for w in st.warehouses.all():
        if wh is not None and w.code != wh:
            continue
        for k in st.catalogue.kits():
            n = st.stock.units_available(w.code, k.sku)
            if n > 0:
                rows.append((w.code, k.sku, "-", "-", st.catalogue.qty_text(k.sku, n)))
    return rows


@query("report valuation")
def report_valuation(app, args):
    st = app.state
    rows = []
    total = 0
    for wh, sku, on_hand, _, _ in st.stock.lines():
        cost = st.catalogue.get(sku).cost
        total += on_hand * cost
        rows.append((wh, sku, st.catalogue.qty_text(sku, on_hand), format_money(cost),
                     format_money(on_hand * cost)))
    for sku in sorted(st.stock.transit):
        n = st.stock.transit[sku]
        cost = st.catalogue.get(sku).cost
        total += n * cost
        rows.append(("(transit)", sku, st.catalogue.qty_text(sku, n), format_money(cost),
                     format_money(n * cost)))
    if rows:
        rows.append(("TOTAL", "", "", "", format_money(total)))
    app.table([table.text("wh"), table.text("sku"), table.number("on hand"),
               table.number("cost"), table.number("value")], rows)


@query("stock lots [WH]")
def stock_lots(app, args):
    st = app.state
    wh = st.warehouses.get(args[0]).code if args else None
    q = st.catalogue.qty_text
    app.table([table.text("wh"), table.text("sku"), table.text("lot"), table.text("expires"),
               table.number("on hand"), table.number("reserved")],
              [(w, s, l.name or "-", format_date(l.expires) if l.expires else "-",
                q(s, l.on_hand), q(s, l.reserved)) for w, s, l in st.stock.lots(wh)])


def _days(n):
    if n < 0:
        return "expired"
    if n == 0:
        return "today"
    return "%d day%s" % (n, "" if n == 1 else "s")


@query("report expiring DAYS")
def report_expiring(app, args):
    st = app.state
    days = validate.count(args[0], "days")
    today = st.clock.today
    found = [(l.expires, w, s, l) for w, s, l in st.stock.lots()
             if l.expires is not None and (l.expires - today).days <= days]
    found.sort(key=lambda x: (x[0], x[1], x[2], x[3].name))
    q = st.catalogue.qty_text
    app.table([table.text("wh"), table.text("sku"), table.text("lot"), table.text("expires"),
               table.number("on hand"), table.text("status")],
              [(w, s, l.name, format_date(l.expires), q(s, l.on_hand),
                _days((l.expires - today).days)) for _, w, s, l in found])


@query("lot trace LOT")
def lot_trace(app, args):
    st = app.state
    if not st.stock.known_lot(args[0]):
        raise CommandError("no lot %s" % args[0])
    app.table([table.text("order"), table.text("customer"), table.number("qty"),
               table.text("shipped")],
              [(order_id, cust, st.catalogue.qty_text(sku, n), format_date(d))
               for lot, order_id, cust, sku, n, d in st.stock.trace if lot == args[0]])
