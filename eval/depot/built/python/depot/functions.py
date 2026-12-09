"""Functions available to script expressions, and evaluating them."""
import datetime

from . import expr
from .domain.calendar import parse_date
from .errors import CommandError
from .services import accounts
from .services.totals import totals


def _want(args, n, name):
    if len(args) != n:
        raise CommandError("%s takes %d argument%s" % (name, n, "" if n == 1 else "s"))


def _text(v, name):
    if not isinstance(v, str):
        raise CommandError("%s needs text, not %s" % (name, expr.type_name(v)))
    return v


def _number(v, name):
    if isinstance(v, bool) or not isinstance(v, (int, expr.Money)):
        raise CommandError("%s needs a number, not %s" % (name, expr.type_name(v)))
    return v


def _pick(args, name, smaller):
    _want(args, 2, name)
    a, b = _number(args[0], name), _number(args[1], name)
    money = isinstance(a, expr.Money) or isinstance(b, expr.Money)
    x = a.cents if isinstance(a, expr.Money) else a * (100 if money else 1)
    y = b.cents if isinstance(b, expr.Money) else b * (100 if money else 1)
    v = min(x, y) if smaller else max(x, y)
    return expr.Money(v) if money else v


def functions(app):
    """The functions available to expressions, bound to the app's state."""
    st = app.state

    def f_abs(args):
        _want(args, 1, "abs")
        v = _number(args[0], "abs")
        return expr.Money(abs(v.cents)) if isinstance(v, expr.Money) else abs(v)

    def f_len(args):
        _want(args, 1, "len")
        return len(_text(args[0], "len"))

    def f_onhand(args):
        _want(args, 2, "onhand")
        wh = st.warehouses.get(_text(args[0], "onhand")).code
        sku = st.catalogue.get(_text(args[1], "onhand")).sku
        return st.stock.on_hand(wh, sku)

    def f_available(args):
        _want(args, 2, "available")
        wh = st.warehouses.get(_text(args[0], "available")).code
        sku = st.catalogue.get(_text(args[1], "available")).sku
        return st.stock.available(wh, sku)

    def f_price(args):
        _want(args, 1, "price")
        return expr.Money(st.catalogue.get(_text(args[0], "price")).price)

    def f_owed(args):
        _want(args, 1, "owed")
        c = st.customers.get(_text(args[0], "owed"))
        return expr.Money(accounts.owed(st, c.id))

    def f_total(args):
        _want(args, 1, "total")
        o = st.orders.get(_text(args[0], "total"))
        return expr.Money(totals(st, o).total)

    def f_workdays(args):
        _want(args, 2, "workdays")
        a, b = (parse_date(expr.to_text(v)) if isinstance(v, (str, datetime.date))
                else _text(v, "workdays") for v in args)
        return st.clock.working_days(a, b)

    def f_has(args):
        _want(args, 2, "has")
        return _text(args[1], "has") in _text(args[0], "has").split()

    def f_pad(args):
        _want(args, 2, "pad")
        n, width = args
        for v in (n, width):
            if isinstance(v, bool) or not isinstance(v, int):
                raise CommandError("pad needs a whole number, not %s" % expr.type_name(v))
        return ("-" if n < 0 else "") + str(abs(n)).rjust(width - (1 if n < 0 else 0), "0")

    return {
        "pad": f_pad,
        "has": f_has,
        "workdays": f_workdays,
        "min": lambda a: _pick(a, "min", True),
        "max": lambda a: _pick(a, "max", False),
        "abs": f_abs,
        "len": f_len,
        "onhand": f_onhand,
        "available": f_available,
        "price": f_price,
        "owed": f_owed,
        "total": f_total,
    }


def evaluate(app, text):
    return expr.evaluate(expr.parse(text), app.variables, functions(app))
