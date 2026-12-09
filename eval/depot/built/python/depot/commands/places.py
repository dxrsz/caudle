"""place, road and route commands, and order delivery estimates."""
from .. import table, validate
from ..domain import orders
from ..domain.calendar import format_day
from ..domain.places import Place, check_code
from ..errors import CommandError
from ..registry import command, query

KM_PER_DAY = 400


@command("place add CODE NAME")
def place_add(app, args):
    code = check_code(args[0])
    app.state.places.add(Place(code, validate.name(args[1])))
    app.made(code)


@command("road add A B KM")
def road_add(app, args):
    km = validate.quantity(args[2])
    app.state.places.add_road(args[0], args[1], km)
    app.say("road %s %s %d km" % (args[0], args[1], km))


def _route_text(path, km):
    return "%s (%d km)" % (" -> ".join(path), km)


@query("route FROM TO")
def route(app, args):
    app.say(_route_text(*app.state.places.route(args[0], args[1])))


@query("place list")
def place_list(app, args):
    app.table([table.text("code"), table.text("name")],
              [(p.code, p.name) for p in app.state.places.all()])


@query("road list")
def road_list(app, args):
    app.table([table.text("from"), table.text("to"), table.number("km")],
              app.state.places.roads())


@command("warehouse set CODE place VALUE")
def warehouse_set(app, args):
    w = app.state.warehouses.get(args[0])
    if args[1] != "place":
        raise CommandError("unknown field %s" % args[1])
    old, w.place = w.place or "-", app.state.places.get(args[2]).code
    app.say("%s place %s -> %s" % (w.code, old, w.place))


@query("order eta ORDER")
def order_eta(app, args):
    st = app.state
    o = st.orders.get(args[0])
    if o.confirmed is None:
        raise CommandError("order %s is %s" % (o.id, o.status))
    o.require(*orders.OPEN_STATUSES)
    wh = st.warehouses.get(o.warehouse)
    c = st.customers.get(o.customer_id)
    if not wh.place:
        raise CommandError("warehouse %s has no place" % wh.code)
    if not c.place:
        raise CommandError("customer %s has no place" % c.id)
    path, km = st.places.route(wh.place, c.place)
    days = max(1, -(-km // KM_PER_DAY))
    app.say("route: " + _route_text(path, km))
    app.say("eta: " + format_day(st.clock.add_working(st.clock.today, days)))
