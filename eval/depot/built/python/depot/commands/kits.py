"""kit ... commands."""
import re

from .. import table
from ..errors import CommandError
from ..registry import command, query

_COMPONENT = re.compile(r"([A-Z0-9-]{1,12}):(\d+)\Z")


@command("kit define SKU COMPONENT:QTY...")
def kit_define(app, args):
    st = app.state
    kit = st.catalogue.get(args[0])
    components = []
    for text in args[1:]:
        m = _COMPONENT.match(text)
        if not m or int(m.group(2)) == 0:
            raise CommandError("invalid component %s" % text)
        sku, qty = st.catalogue.get(m.group(1)).sku, int(m.group(2))
        if st.catalogue.contains(sku, kit.sku):
            raise CommandError("kit %s cannot contain itself" % kit.sku)
        if any(c == sku for c, _ in components):
            raise CommandError("component %s given twice" % sku)
        components.append((sku, qty))
    if st.stock.total(kit.sku):
        raise CommandError("product %s has stock" % kit.sku)
    kit.components = components
    app.say("defined kit %s" % kit.sku)


def _available(st, sku):
    """Free units of ``sku`` across warehouses (kits: how many can be made)."""
    return sum(max(0, st.stock.units_available(w.code, sku)) for w in st.warehouses.all())


@query("kit show SKU")
def kit_show(app, args):
    st = app.state
    kit = st.catalogue.get(args[0])
    if not kit.is_kit:
        raise CommandError("product %s is not a kit" % kit.sku)
    q = st.catalogue.qty_text
    app.table([table.text("component"), table.text("name"), table.number("qty"),
               table.number("available")],
              [(c, st.catalogue.get(c).name, q(c, n), q(c, _available(st, c)))
               for c, n in kit.components])
    app.say("can make: %s" % q(kit.sku, _available(st, kit.sku)))


@query("kit list")
def kit_list(app, args):
    app.table([table.text("kit"), table.text("name"), table.text("components")],
              [(k.sku, k.name, " ".join("%s:%d" % c for c in k.components))
               for k in app.state.catalogue.kits()])
