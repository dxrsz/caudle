"""standing ... commands."""
import re

from .. import table
from ..domain.calendar import format_date
from ..errors import CommandError
from ..registry import command, query

_ITEM = re.compile(r"([A-Z0-9-]{1,12}):(\S+)\Z")
_USAGE = "standing add CUSTOMER WH every N days SKU:QTY ..."


@command("standing add CUSTOMER WH every N days SKU:QTY...")
def standing_add(app, args):
    st = app.state
    c = st.customers.get(args[0])
    wh = st.warehouses.get(args[1]).code
    if args[2] != "every" or args[4] not in ("days", "day"):
        raise CommandError("usage: " + _USAGE)
    if not args[3].isdigit() or int(args[3]) == 0:
        raise CommandError("invalid number of days %s" % args[3])
    items = []
    for text in args[5:]:
        m = _ITEM.match(text)
        if not m:
            raise CommandError("invalid item %s" % text)
        sku = st.catalogue.get(m.group(1)).sku
        items.append((sku, st.catalogue.parse_qty(sku, m.group(2))))
    s = st.standing.add(c.id, wh, int(args[3]), items, st.clock.today)
    app.made(s.id)


@query("standing list")
def standing_list(app, args):
    st = app.state
    app.table([table.text("id"), table.text("customer"), table.text("wh"),
               table.text("every"), table.text("next"), table.text("items")],
              [(s.id, s.customer_id, s.warehouse, "%d days" % s.every, format_date(s.next),
                " ".join("%s:%s" % (sku, st.catalogue.qty_text(sku, q)) for sku, q in s.items))
               for s in st.standing.all()])


@command("standing stop ID")
def standing_stop(app, args):
    app.state.standing.stop(args[0])
    app.say("stopped %s" % args[0])
