"""Shared pieces of output used by several commands."""
from .. import table
from ..domain.discounts import format_percent
from ..money import format_amount


def lines_table(app, lines, progress=None, currency=None):
    """The SKU/NAME/QTY/PRICE/DISC/AMOUNT table of an order or invoice.

    ``lines`` are (sku, name, qty, price, disc_pct, amount); ``progress``,
    if given, adds (reserved, backorder, shipped) columns for each line."""
    cols = [table.text("sku"), table.text("name"), table.number("qty"),
            table.number("price"), table.number("disc"), table.number("amount")]
    m = lambda cents: format_amount(cents, currency)  # noqa: E731
    rows = [[sku, name, qty, m(price),
             format_percent(disc) if disc else "-", m(amount)]
            for sku, name, qty, price, disc, amount in lines]
    if progress is not None:
        cols += [table.number("reserved"), table.number("backorder"),
                 table.number("shipped")]
        rows = [r + list(p) for r, p in zip(rows, progress)]
    app.table(cols, rows)


def closing(app, s, currency=None):
    """delivery / subtotal / discount / net / tax / total lines of a Summary."""
    def format_money(cents):
        return format_amount(cents, currency)

    if s.delivery_label:
        app.say("delivery (%s): %s" % (s.delivery_label, format_money(s.delivery)))
    app.say("subtotal: %s" % format_money(s.subtotal))
    if s.discount_code:
        app.say("discount: %s (%s)" % (format_money(s.discount), s.discount_code))
    if getattr(s, "inclusive", False):
        app.say("total: %s" % format_money(s.total))
        for code, rate, amount in s.taxes:
            app.say("includes tax %s %s: %s" % (code, format_percent(rate), format_money(amount)))
        app.say("net: %s" % format_money(s.net))
        return
    app.say("net: %s" % format_money(s.net))
    for code, rate, amount in s.taxes:
        app.say("tax %s %s: %s" % (code, format_percent(rate), format_money(amount)))
    app.say("total: %s" % format_money(s.total))


def filled(app, fills):
    """Report backorders filled by stock arriving."""
    for order, sku, qty in fills:
        app.say("backorder filled: %s %s %s" % (order.id, sku, app.state.catalogue.qty_text(sku, qty)))
