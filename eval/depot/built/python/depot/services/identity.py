"""Changing who or what records refer to: merging customers, renaming SKUs.

Every part of the state that refers to products by SKU, or to customers by
id, provides ``rename_sku`` / ``rename_customer``; these functions call them
all, so a new part of the state that holds such references must be added here.
"""
from .. import validate
from ..errors import CommandError


def _sku_holders(st):
    return [st.catalogue, st.stock, st.bins, st.prices, st.promotions, st.orders,
            st.invoices, st.purchase_orders, st.credits, st.standing, st.counts, st.quotes,
            st.transfers, st.annotations]


def _customer_holders(st):
    return [st.orders, st.invoices, st.credits, st.standing, st.stock, st.notifications,
            st.quotes, st.annotations]


def rename_product(st, old, new):
    st.catalogue.get(old)
    validate.sku(new)
    if st.catalogue.exists(new):
        raise CommandError("product %s already exists" % new)
    for holder in _sku_holders(st):
        holder.rename_sku(old, new)


def merge_customers(st, source, target):
    a = st.customers.get(source)
    b = st.customers.get(target)
    if a.id == b.id:
        raise CommandError("cannot merge %s into itself" % a.id)
    if a.currency != b.currency:
        raise CommandError("%s uses %s but %s uses %s" % (a.id, a.currency, b.id, b.currency))
    for holder in _customer_holders(st):
        holder.rename_customer(a.id, b.id)
    st.customers.remove(a.id)
