"""Running standing orders when they fall due."""
from ..errors import CommandError
from . import pricing, sales


def run(st, standing):
    """Make, confirm (in part if need be) and ship one standing order.
    Returns the line to print."""
    customer = st.customers.get(standing.customer_id)
    wh = standing.warehouse
    try:
        st.counts.check_free(wh)
    except CommandError as e:
        return "standing %s: skipped: %s" % (standing.id, e)
    if all(st.stock.units_available(wh, sku) <= 0 for sku, _ in standing.items):
        return "standing %s: skipped: nothing available at %s" % (standing.id, wh)
    order = sales.new_order(st, customer)
    try:
        for sku, qty in standing.items:
            pricing.add_line(st, order, st.catalogue.get(sku), qty)
        sales.confirm(st, order, standing.warehouse, partial=True)
    except CommandError as e:
        st.orders.discard(order)
        return "standing %s: skipped: %s" % (standing.id, e)
    invoices = sales.ship(st, order)
    return "standing %s: shipped %s %s" % (standing.id, order.id,
                                          " ".join(i.id for i in invoices))
