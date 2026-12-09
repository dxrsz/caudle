"""promo ... commands."""
from .. import table, validate
from ..domain.calendar import format_date, parse_date
from ..domain.discounts import parse_percent
from ..domain.promotions import BUY, SPEND, Promotion, check_name
from ..errors import CommandError
from ..registry import command, query

_USAGE = ("promo add NAME buy SKU N get M free [from DATE to DATE] | "
          "promo add NAME spend MONEY percent P [from DATE to DATE]")


@command(_USAGE)
def promo_add(app, args):
    st = app.state
    name = check_name(args[0])
    words = args[1:]
    start = end = None
    if len(words) >= 4 and words[-4] == "from" and words[-2] == "to":
        start, end = parse_date(words[-3]), parse_date(words[-1])
        if end < start:
            raise CommandError("promotion ends before it starts")
        words = words[:-4]
    if words[:1] == [BUY] and len(words) == 6 and words[3] == "get" and words[5] == "free":
        p = Promotion(name, BUY, start, end)
        p.sku = st.catalogue.get(words[1]).sku
        p.buy = validate.quantity(words[2])
        p.free = validate.quantity(words[4])
    elif words[:1] == [SPEND] and len(words) == 4 and words[2] == "percent":
        p = Promotion(name, SPEND, start, end)
        p.minimum = validate.price(words[1])
        p.percent = parse_percent(words[3])
    else:
        raise CommandError("usage: " + _USAGE)
    st.promotions.add(p)
    app.made(name)


@query("promo list")
def promo_list(app, args):
    app.table([table.text("name"), table.text("kind"), table.text("details"),
               table.text("from"), table.text("to")],
              [(p.name, p.kind, p.describe(),
                format_date(p.start) if p.start else "-",
                format_date(p.end) if p.end else "-")
               for p in app.state.promotions.all()])


@command("promo remove NAME")
def promo_remove(app, args):
    app.state.promotions.remove(args[0])
    app.say("removed %s" % args[0])
