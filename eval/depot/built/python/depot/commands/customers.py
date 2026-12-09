"""customer ... commands."""
from .. import table, validate
from ..validate import parse_yes_no, yes_no
from ..domain.calendar import format_date
from ..domain.carriers import check_zone
from ..domain.pricing import check_tier
from ..money import format_money, parse_money
from ..services import identity
from .annotations import show_lines
from ..errors import CommandError
from ..registry import command, query


def _city(c):
    return c.city if c.city else "-"


@command("customer add NAME [CITY]")
def customer_add(app, args):
    name = validate.name(args[0])
    city = args[1] if len(args) > 1 and args[1].strip() else None
    c = app.state.customers.add(name, city, app.state.clock.today)
    c.terms = app.state.settings.default_terms
    app.made(c.id)


@query("customer show ID")
def customer_show(app, args):
    c = app.state.customers.get(args[0])
    app.say("id: %s" % c.id)
    app.say("name: %s" % c.name)
    app.say("city: %s" % _city(c))
    app.say("tier: %s" % c.tier)
    app.say("exempt: %s" % yes_no(c.exempt))
    app.say("terms: %d" % c.terms)
    app.say("limit: %s" % format_money(c.limit))
    app.say("hold: %s" % ("on" if c.hold else "off"))
    app.say("zone: %s" % c.zone)
    app.say("currency: %s" % c.currency)
    app.say("rep: %s" % (c.rep or "-"))
    app.say("since: %s" % format_date(c.since))
    show_lines(app, "customer", c.id)


@command("customer set ID name|city|tier|exempt|terms|limit|zone|place|currency|rep VALUE")
def customer_set(app, args):
    c = app.state.customers.get(args[0])
    field, value = args[1], args[2]
    if field == "name":
        old, c.name = c.name, validate.name(value)
        new = c.name
    elif field == "city":
        old = _city(c)
        c.city = value if value.strip() else None
        new = _city(c)
    elif field == "tier":
        old, c.tier = c.tier, check_tier(value)
        new = c.tier
    elif field == "exempt":
        old = yes_no(c.exempt)
        c.exempt = parse_yes_no(value)
        new = yes_no(c.exempt)
    elif field == "terms":
        old, c.terms = c.terms, validate.count(value, "terms")
        new = c.terms
    elif field == "limit":
        limit = parse_money(value)
        if limit < 0:
            raise CommandError("invalid amount %s" % value)
        old, c.limit = format_money(c.limit), limit
        new = format_money(limit)
    elif field == "zone":
        old, c.zone = c.zone, check_zone(value)
        new = c.zone
    elif field == "rep":
        old, c.rep = c.rep or "-", app.state.reps.get(value).id
        new = c.rep
    elif field == "currency":
        old, c.currency = c.currency, app.state.currencies.check(value)
        new = c.currency
    elif field == "place":
        old, c.place = c.place or "-", app.state.places.get(value).code
        new = c.place
    else:
        raise CommandError("unknown field %s" % field)
    app.say("%s %s %s -> %s" % (c.id, field, old, new))


@command("customer remove ID")
def customer_remove(app, args):
    app.state.customers.get(args[0])
    if app.state.orders.any_for_customer(args[0]):
        raise CommandError("customer %s has orders" % args[0])
    app.state.customers.remove(args[0])
    app.say("removed %s" % args[0])


@query("customer list")
def customer_list(app, args):
    app.table([table.text("id"), table.text("name"), table.text("city"), table.text("tier")],
              [(c.id, c.name, _city(c), c.tier) for c in app.state.customers.all()])


@command("customer hold ID on|off")
def customer_hold(app, args):
    c = app.state.customers.get(args[0])
    if args[1] not in ("on", "off"):
        raise CommandError("expected on or off, not %s" % args[1])
    c.hold = args[1] == "on"
    app.say("%s hold %s" % (c.id, args[1]))


@command("customer merge FROM INTO")
def customer_merge(app, args):
    identity.merge_customers(app.state, args[0], args[1])
    app.say("merged %s into %s" % (args[0], args[1]))
