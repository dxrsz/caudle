"""Credit limits and holds."""
from ..domain import orders
from ..errors import CommandError
from ..money import format_money
from . import accounts
from .totals import totals


def on_order(st, customer_id):
    """What the customer's open orders come to beyond what has been invoiced."""
    total = 0
    for o in st.orders.all(customer_id):
        if o.status in orders.OPEN_STATUSES:
            total += totals(st, o).total - sum(i.total for i in st.invoices.for_order(o))
    return total


def exposure(st, customer_id, extra=0):
    return (accounts.owed(st, customer_id) + on_order(st, customer_id) + extra
            - st.credits.credit(customer_id))


def check_can_confirm(st, customer, order):
    if customer.hold:
        raise CommandError("customer %s is on hold" % customer.id)
    if customer.limit:
        e = exposure(st, customer.id, totals(st, order).total)
        if e > customer.limit:
            raise CommandError("credit limit exceeded: %s limit %s, exposure %s"
                               % (customer.id, format_money(customer.limit), format_money(e)))
