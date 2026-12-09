"""carton ... and order pack."""
from .. import table, validate
from ..domain import orders, packing
from ..errors import CommandError
from ..registry import command, query


@command("carton add CODE LENGTH WIDTH HEIGHT MAXGRAMS")
def carton_add(app, args):
    size = tuple(validate.quantity(a) for a in args[1:4])
    max_grams = validate.quantity(args[4])
    app.state.cartons.add(args[0], size, max_grams)
    app.made(args[0])


@query("carton list")
def carton_list(app, args):
    app.table([table.text("code"), table.number("length"), table.number("width"),
               table.number("height"), table.number("maxgrams")],
              [(c.code,) + c.size + (c.max_grams,) for c in app.state.cartons.all()])


@query("order pack ORDER")
def order_pack(app, args):
    st = app.state
    o = st.orders.get(args[0])
    if o.status not in orders.OPEN_STATUSES:
        raise CommandError("order %s is %s" % (o.id, o.status))
    items = []
    for l in o.lines:
        p = st.catalogue.get(l.sku)
        if l.outstanding:
            items.append((p.sku, p.size, p.weight, l.outstanding))
    packed = packing.pack(items, st.cartons.all())
    for box in packed:
        app.say("carton %d %s: %s; %d g; %d%% full"
                % (box.no, box.carton.code,
                   ", ".join("%s %d" % kv for kv in box.contents.items()),
                   box.grams, box.percent_full))
    app.say("%d carton%s, %d g" % (len(packed), "" if len(packed) == 1 else "s",
                                    sum(b.grams for b in packed)))
