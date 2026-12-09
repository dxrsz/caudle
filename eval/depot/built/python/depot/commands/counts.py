"""count ... commands: stock counts."""
from .. import quantities, table
from ..errors import CommandError
from ..registry import command, query
from ..services import costing


def _qty(st, sku, text):
    if text == "0":
        return 0
    return st.catalogue.parse_qty(sku, text)


@command("count start WH")
def count_start(app, args):
    st = app.state
    wh = st.warehouses.get(args[0]).code
    expected = {sku: on_hand for w, sku, on_hand, _, _ in st.stock.lines(wh)}
    st.counts.start(wh, expected)
    app.say("count started at %s: %d product%s" % (wh, len(expected),
                                                   "" if len(expected) == 1 else "s"))


@command("count enter WH SKU QTY")
def count_enter(app, args):
    st = app.state
    count = st.counts.get(st.warehouses.get(args[0]).code)
    p = st.catalogue.get(args[1])
    if p.is_kit:
        raise CommandError("%s is a kit and holds no stock" % p.sku)
    qty = _qty(st, p.sku, args[2])
    count.counted[p.sku] = qty
    app.say("%s %s counted %s" % (count.wh, p.sku, st.catalogue.qty_text(p.sku, qty)))


@query("count show WH")
def count_show(app, args):
    st = app.state
    count = st.counts.get(st.warehouses.get(args[0]).code)
    q = st.catalogue.qty_text
    rows = []
    for sku in count.skus():
        exp = count.expected.get(sku, 0)
        if sku in count.counted:
            got = count.counted[sku]
            rows.append((sku, q(sku, exp), q(sku, got), "%+d" % (got - exp) if got != exp else "0"))
        else:
            rows.append((sku, q(sku, exp), "-", "-"))
    app.table([table.text("sku"), table.number("expected"), table.number("counted"),
               table.number("variance")], rows)


@command("count finish WH")
def count_finish(app, args):
    st = app.state
    wh = st.warehouses.get(args[0]).code
    count = st.counts.get(wh)
    missing = [sku for sku, on_hand, *_ in
               [(s, q) for _, s, q, _, _ in st.stock.lines(wh)] if sku not in count.counted]
    if missing:
        raise CommandError("not counted: %s" % " ".join(missing))
    for sku, got in sorted(count.counted.items()):
        reserved = st.stock.reserved(wh, sku)
        if got < reserved:
            raise CommandError("%s counted %s but %s reserved"
                               % (sku, st.catalogue.qty_text(sku, got),
                                  st.catalogue.qty_text(sku, reserved)))
    st.counts.close(wh)
    q = st.catalogue.qty_text
    for sku, got in sorted(count.counted.items()):
        have = st.stock.on_hand(wh, sku)
        if got != have:
            costing.adjust(st, wh, sku, got - have, "count")
            app.say("%s %s variance %+d (expected %s, counted %s)"
                    % (wh, sku, got - have, q(sku, have), q(sku, got)))
    app.say("count finished at %s" % wh)


@command("count cancel WH")
def count_cancel(app, args):
    wh = app.state.warehouses.get(args[0]).code
    app.state.counts.close(wh)
    app.say("count cancelled at %s" % wh)
