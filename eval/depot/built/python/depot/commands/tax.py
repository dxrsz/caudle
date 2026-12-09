"""taxclass ... commands."""
from .. import table
from ..domain.discounts import format_percent, parse_percent
from ..domain.tax import TaxClass, check_code
from ..registry import command, query


@command("taxclass add CODE PERCENT")
def taxclass_add(app, args):
    code = check_code(args[0])
    rate = parse_percent(args[1], allow_zero=True)
    app.state.tax_classes.add(TaxClass(code, rate))
    app.made(code)


@query("taxclass list")
def taxclass_list(app, args):
    app.table([table.text("code"), table.number("percent")],
              [(t.code, format_percent(t.rate)) for t in app.state.tax_classes.all()])
