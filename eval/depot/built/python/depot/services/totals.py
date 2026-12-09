"""Working out an order's figures from the current state."""
from ..domain.totals import order_totals


def totals(st, order):
    """Discounts, tax and total for ``order`` as things stand now."""
    customer = st.customers.get(order.customer_id)

    def tax_class_for(sku):
        code = st.catalogue.get(sku).tax_class
        return st.tax_classes.get(code) if code else None

    delivery = None
    if order.delivery:
        tc = st.tax_classes.find("standard")
        delivery = (order.delivery[1], order.delivery[2], tc)
    return order_totals(order, tax_class_for, customer.exempt, st.promotions, delivery)
