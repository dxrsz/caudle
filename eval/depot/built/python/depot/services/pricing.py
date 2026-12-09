"""Putting products on orders at the right price."""
from ..domain.currencies import from_base


def add_line(st, order, product, qty):
    """Add ``qty`` of ``product`` to ``order``, priced for the customer's tier
    and currency (the line is priced again for its new quantity)."""
    tier = st.customers.get(order.customer_id).tier
    rate = st.currencies.rate_on(order.currency, st.clock.today)
    when = order.created  # lines are priced as at the order's date
    return order.add(product.sku, qty,
                     lambda q: from_base(st.prices.unit_price(product, tier, q, when), rate))
