"""discount ... commands."""
from .. import table
from ..domain.discounts import AMOUNT, PERCENT, Discount, check_code, parse_percent
from ..errors import CommandError
from ..money import format_money, parse_money
from ..registry import command, query


@command("discount add CODE percent|amount VALUE [min MONEY]")
def discount_add(app, args):
    code = check_code(args[0])
    kind = args[1]
    if kind == PERCENT:
        value = parse_percent(args[2])
    elif kind == AMOUNT:
        value = parse_money(args[2])
        if value <= 0:
            raise CommandError("invalid amount %s" % args[2])
    else:
        raise CommandError("usage: discount add CODE percent|amount VALUE [min MONEY]")
    minimum = None
    if len(args) == 5:
        if args[3] != "min":
            raise CommandError("usage: discount add CODE percent|amount VALUE [min MONEY]")
        minimum = parse_money(args[4])
        if minimum < 0:
            raise CommandError("invalid amount %s" % args[4])
    app.state.discounts.add(Discount(code, kind, value, minimum))
    app.made(code)


@query("discount list")
def discount_list(app, args):
    app.table([table.text("code"), table.text("kind"), table.number("value"), table.number("min")],
              [(d.code, d.kind, d.describe_value(),
                "-" if d.minimum is None else format_money(d.minimum))
               for d in app.state.discounts.all()])
