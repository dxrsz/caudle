"""Delivery charges: order weights and carrier prices."""
from ..errors import CommandError


def weight(st, order):
    """The order's weight in grams."""
    return sum(l.qty * st.catalogue.get(l.sku).weight for l in order.lines)


def quotes(st, order):
    """[(carrier, price)] for carriers that can take the order, cheapest first."""
    zone = st.customers.get(order.customer_id).zone
    grams = weight(st, order)
    found = []
    for c in st.carriers.all():
        price = c.price(zone, grams)
        if price is not None:
            found.append((c, price))
    return sorted(found, key=lambda cp: (cp[1], cp[0].code))


def charge(st, order):
    """(code, name, price) for the order's chosen carrier, or None if none
    was chosen. Raises if the carrier cannot take the order."""
    if order.carrier is None:
        return None
    c = st.carriers.get(order.carrier)
    zone = st.customers.get(order.customer_id).zone
    grams = weight(st, order)
    price = c.price(zone, grams)
    if price is None:
        raise CommandError("%s cannot take %dg to %s" % (c.code, grams, zone))
    return (c.code, c.name, price)
