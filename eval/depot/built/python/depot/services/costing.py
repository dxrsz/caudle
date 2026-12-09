"""Average cost of stock: goods coming in, adjustments."""
from ..money import share_of
from . import posting, sales


def bring_in(st, wh, sku, qty, value, reason, lots=None, expires=None):
    """Put ``qty`` of ``sku`` into ``wh`` worth ``value`` in all (None: at the
    current average cost), updating the average. ``lots`` is [(lot, qty)]
    (default: all in no lot). Returns (value, rounding): rounding is what
    the stock's value moved beyond ``value`` because the new average cost
    was rounded to the cent, so the books can follow the valuation."""
    st.counts.check_free(wh)
    lots = lots or [(None, qty)]
    for lot, _ in lots:
        st.stock.check_lot(wh, sku, lot, expires)
    product = st.catalogue.get(sku)
    rounding = 0
    if value is None:
        value = qty * product.cost
    else:
        held = st.stock.total(sku)
        before = held * product.cost
        product.cost = share_of(before + value, 1, held + qty)
        rounding = (held + qty) * product.cost - before - value
    for lot, n in lots:
        st.stock.change(wh, sku, n, reason, lot, expires)
    return value, rounding


def receive(st, wh, sku, qty, cost, reason, from_supplier=False, lot=None, expires=None):
    """Stock arriving at ``cost`` each (None: the current average), into
    ``lot`` if given. Posts it and returns the backorders filled."""
    value, rounding = bring_in(st, wh, sku, qty, None if cost is None else qty * cost,
                               reason, [(lot, qty)], expires)
    posting.stock_in(st, value, from_supplier, reason, rounding)
    return sales.stock_arrived(st, wh, sku)


def adjust(st, wh, sku, change, reason, lot=None):
    """Count stock up or down at average cost. Returns backorders filled."""
    st.counts.check_free(wh)
    negative = st.settings.negative_stock
    if not negative:
        st.stock.check_change(wh, sku, change, lot)
    value = change * st.catalogue.get(sku).cost
    st.stock.change(wh, sku, change, reason, lot, allow_negative=negative)
    posting.stock_adjusted(st, value, "adjust %s %s %s" % (wh, sku, reason))
    return sales.stock_arrived(st, wh, sku) if change > 0 else []
