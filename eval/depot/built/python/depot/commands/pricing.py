"""price ... commands."""
import datetime

from .. import table, validate
from ..domain.calendar import format_date, parse_date
from ..errors import CommandError
from ..domain.pricing import check_tier
from ..money import HALF_UP, format_money, round_div
from ..registry import command, query


def from_date(st, words, usage):
    """The date in a trailing ``from DATE`` (today or later), or today."""
    if not words:
        return st.clock.today
    if len(words) != 2 or words[0] != "from":
        raise CommandError("usage: " + usage)
    d = parse_date(words[1])
    if d < st.clock.today:
        raise CommandError("%s is in the past" % format_date(d))
    return d


@command("price set SKU TIER PRICE [from DATE]")
def price_set(app, args):
    st = app.state
    p = st.catalogue.get(args[0])
    tier = check_tier(args[1])
    price = validate.price(args[2])
    since = from_date(st, args[3:], "price set SKU TIER PRICE [from DATE]")
    st.prices.set_tier(p.sku, tier, price, since)
    when = "" if since == st.clock.today else " from %s" % format_date(since)
    app.say("%s %s price %s%s" % (p.sku, tier, format_money(price), when))


@command("price break SKU MINQTY PRICE")
def price_break(app, args):
    p = app.state.catalogue.get(args[0])
    qty = validate.quantity(args[1])
    price = validate.price(args[2])
    app.state.prices.set_break(p.sku, qty, price, app.state.clock.today)
    app.say("%s break %d price %s" % (p.sku, qty, format_money(price)))


@query("price show SKU")
def price_show(app, args):
    p = app.state.catalogue.get(args[0])
    app.table([table.text("kind"), table.text("for"), table.number("price")],
              [(k, f, format_money(v))
               for k, f, v in app.state.prices.entries(p, app.state.clock.today)])


@query("price history SKU")
def price_history(app, args):
    p = app.state.catalogue.get(args[0])
    app.table([table.text("kind"), table.text("for"), table.number("price"),
               table.text("from"), table.text("to")],
              [(k, f, format_money(v), format_date(start), format_date(end) if end else "-")
               for k, f, v, start, end in app.state.prices.history(p)])


def _change(old, new):
    if not old:
        return "-"
    tenths = round_div((new - old) * 1000, old, HALF_UP)
    sign = "+" if tenths >= 0 else "-"
    return "%s%d.%d%%" % (sign, abs(tenths) // 10, abs(tenths) % 10)


@query("report pricechanges DAYS")
def report_pricechanges(app, args):
    st = app.state
    days = validate.count(args[0], "days")
    today = st.clock.today
    end = today + datetime.timedelta(days=days)
    rows = []
    for p in st.catalogue.all():
        for kind, who, since, old, new in st.prices.changes(p, today, end):
            rows.append((since, p.sku, kind, who, old, new))
    rows.sort(key=lambda r: (r[0], r[1]))
    app.table([table.text("sku"), table.text("kind"), table.text("for"), table.number("old"),
               table.number("new"), table.text("from"), table.number("change")],
              [(sku, kind, who, format_money(old) if old is not None else "-",
                format_money(new), format_date(since), _change(old, new))
               for since, sku, kind, who, old, new in rows])


@command("price clear SKU")
def price_clear(app, args):
    p = app.state.catalogue.get(args[0])
    app.state.prices.clear(p.sku)
    app.say("cleared prices for %s" % p.sku)
