"""product ... commands."""
from .. import table, validate
from ..domain.categories import check_code
from ..domain.products import Product, check_unit
from ..errors import CommandError
from ..money import format_money
from ..domain.calendar import format_date
from ..registry import command, query
from .pricing import from_date
from ..services import identity
from .annotations import show_lines


@command("product add SKU NAME PRICE")
def product_add(app, args):
    sku = validate.sku(args[0])
    name = validate.name(args[1])
    price = validate.price(args[2])
    app.state.catalogue.add(Product(sku, name, price, app.state.clock.today))
    app.made(sku)


@query("product show SKU")
def product_show(app, args):
    p = app.state.catalogue.get(args[0])
    app.say("sku: %s" % p.sku)
    app.say("name: %s" % p.name)
    app.say("price: %s" % format_money(p.price))
    app.say("cost: %s" % format_money(app.state.catalogue.cost_of(p.sku)))
    app.say("category: %s" % (p.category or "-"))
    app.say("unit: %s" % p.unit)
    app.say("taxclass: %s" % (p.tax_class or "none"))
    app.say("pack: %d" % p.pack)
    app.say("weight: %d" % p.weight)
    app.say("reorder: %d" % p.reorder)
    app.say("size: %s" % " ".join(map(str, p.size)))
    app.say("leadtime: %d" % p.leadtime)
    app.say("supplier: %s" % (p.supplier or "-"))
    show_lines(app, "product", p.sku)


@command("product price SKU PRICE [from DATE]")
def product_price(app, args):
    st = app.state
    p = st.catalogue.get(args[0])
    new = validate.price(args[1])
    since = from_date(st, args[2:], "product price SKU PRICE [from DATE]")
    old = p.prices.on(since)
    p.prices.set(since, new)
    p.price = p.prices.on(st.clock.today)
    when = "" if since == st.clock.today else " from %s" % format_date(since)
    app.say("%s price %s -> %s%s" % (p.sku, format_money(old), format_money(new), when))


@command("product remove SKU")
def product_remove(app, args):
    app.state.catalogue.get(args[0])
    if app.state.stock.total(args[0]):
        raise CommandError("product %s has stock" % args[0])
    if app.state.orders.any_with_sku(args[0]):
        raise CommandError("product %s is on an order" % args[0])
    app.state.catalogue.remove(args[0])
    app.state.prices.clear(args[0])
    app.say("removed %s" % args[0])


@command("product set SKU name|category|unit|taxclass|pack|weight|reorder|leadtime|supplier VALUE"
         " | product set SKU size LENGTH WIDTH HEIGHT")
def product_set(app, args):
    p = app.state.catalogue.get(args[0])
    field, value = args[1], args[2]
    if field == "size":
        if len(args) != 5:
            raise CommandError("usage: product set SKU size LENGTH WIDTH HEIGHT")
        old = " ".join(map(str, p.size))
        p.size = tuple(validate.count(a, "size") for a in args[2:5])
        app.say("%s size %s -> %s" % (p.sku, old, " ".join(map(str, p.size))))
        return
    if len(args) != 3:
        raise CommandError("usage: product set SKU FIELD VALUE")
    if field == "name":
        old, p.name = p.name, validate.name(value)
    elif field == "category":
        if value != "-":
            app.state.categories.get(check_code(value))
        old, p.category = p.category or "-", (None if value == "-" else value)
    elif field == "unit":
        old, p.unit = p.unit, check_unit(value)
    elif field == "pack":
        if not value.isdigit() or int(value) == 0:
            raise CommandError("invalid pack %s" % value)
        pack = int(value)
        old, p.pack = p.pack, pack
        value = str(pack)
    elif field == "weight":
        old, p.weight = p.weight, validate.count(value, "weight")
        value = str(p.weight)
    elif field == "reorder":
        old, p.reorder = p.reorder, validate.count(value, "reorder point")
        value = str(p.reorder)
    elif field == "leadtime":
        old, p.leadtime = p.leadtime, validate.count(value, "lead time")
        value = str(p.leadtime)
    elif field == "supplier":
        old, p.supplier = p.supplier or "-", app.state.suppliers.get(value).id
    elif field == "taxclass":
        new = None if value in ("none", "-") else app.state.tax_classes.get(value).code
        old, p.tax_class = p.tax_class or "none", new
        value = new or "none"
    else:
        raise CommandError("unknown field %s" % field)
    app.say("%s %s %s -> %s" % (p.sku, field, old, value))


@query("product list [CATEGORY]")
def product_list(app, args):
    if args:
        products = app.state.catalogue.in_category(app.state.categories.subtree(args[0]))
    else:
        products = app.state.catalogue.all()
    app.table([table.text("sku"), table.text("name"), table.number("price"),
               table.text("category"), table.text("unit")],
              [(p.sku, p.name, format_money(p.price), p.category or "-", p.unit)
               for p in products])


@command("product rename OLD NEW")
def product_rename(app, args):
    identity.rename_product(app.state, args[0], args[1])
    app.say("renamed %s to %s" % (args[0], args[1]))
