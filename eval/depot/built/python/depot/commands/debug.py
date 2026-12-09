"""check, and debug poke for support."""
from ..errors import CommandError
from ..money import parse_money
from ..registry import command, query
from ..services import integrity


@query("check")
def check(app, args):
    for line in integrity.check(app.state) or ["ok"]:
        app.say(line)


def _poke_stock(st, ident, field, value):
    wh, sep, sku = ident.partition(":")
    if not sep:
        raise CommandError("stock is named WH:SKU")
    st.warehouses.get(wh)
    st.catalogue.get(sku)
    if not value.lstrip("-").isdigit():
        raise CommandError("invalid number %s" % value)
    n = int(value)
    stock = st.stock
    if field == "onhand":
        lot = stock._get_or_make(wh, sku, None, None)
        lot.on_hand += n - stock.on_hand(wh, sku)
    elif field == "reserved":
        lot = stock._get_or_make(wh, sku, None, None)
        lot.reserved += n - stock.reserved(wh, sku)
    else:
        raise CommandError("cannot poke stock %s" % field)


def _poke_invoice(st, ident, field, value):
    inv = st.invoices.get(ident)
    cents = parse_money(value)
    if field == "balance":
        inv.paid = inv.total - inv.credited - cents
    elif field == "paid":
        inv.paid = cents
    elif field == "credited":
        inv.credited = cents
    else:
        raise CommandError("cannot poke invoice %s" % field)


_POKERS = {"stock": _poke_stock, "invoice": _poke_invoice}


@command("debug poke WHAT ID FIELD VALUE")
def debug_poke(app, args):
    what, ident, field, value = args
    poke = _POKERS.get(what)
    if poke is None:
        raise CommandError("cannot poke %s" % what)
    poke(app.state, ident, field, value)
    app.say("poked %s %s %s = %s" % (what, ident, field, value))
