"""carrier ... commands, and choosing and quoting delivery for orders."""
from .. import table, validate
from ..domain.carriers import Carrier, check_code, check_zone
from ..domain import orders
from ..errors import CommandError
from ..money import format_money
from ..registry import command, query
from ..services import delivery


@command("carrier add CODE NAME")
def carrier_add(app, args):
    code = check_code(args[0])
    app.state.carriers.add(Carrier(code, validate.name(args[1])))
    app.made(code)


@command("carrier rate CODE ZONE UPTO_GRAMS PRICE")
def carrier_rate(app, args):
    c = app.state.carriers.get(args[0])
    zone = check_zone(args[1])
    upto = validate.quantity(args[2])
    price = validate.price(args[3])
    c.rates.setdefault(zone, {})[upto] = price
    app.say("%s %s up to %dg %s" % (c.code, zone, upto, format_money(price)))


@command("order carrier ORDER CODE")
def order_carrier(app, args):
    o = app.state.orders.get(args[0])
    o.require(orders.DRAFT)
    code = None if args[1] == "none" else app.state.carriers.get(args[1]).code
    o.carrier = code
    app.say("%s carrier %s" % (o.id, code or "none"))


@query("order quote ORDER")
def order_quote(app, args):
    st = app.state
    o = st.orders.get(args[0])
    grams = delivery.weight(st, o)
    app.table([table.text("carrier"), table.text("name"), table.number("weight"),
               table.number("price")],
              [(c.code, c.name, grams, format_money(price))
               for c, price in delivery.quotes(st, o)])
