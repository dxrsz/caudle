"""Money owed and received."""
from ..errors import CommandError
from . import events, posting


def owed(st, customer_id):
    return sum(i.balance for i in st.invoices.unpaid(customer_id))


def receive_payment(st, customer, amount, invoice=None):
    """Record a payment and allocate it: to ``invoice`` if given, else to the
    customer's unpaid invoices, earliest due first. Any rest is credit.
    Returns (payment, allocations)."""
    if invoice is not None:
        if invoice.customer_id != customer.id:
            raise CommandError("invoice %s is not for %s" % (invoice.id, customer.id))
        if invoice.balance <= 0:
            raise CommandError("nothing owed on %s" % invoice.id)
        targets = [invoice]
    else:
        targets = st.invoices.unpaid(customer.id)
    today = st.clock.today
    rate = st.currencies.rate_on(customer.currency, today)
    pay = st.stamp(st.credits.new_payment(customer.id, today, amount))
    pay.currency, pay.rate = customer.currency, rate
    made = st.credits.allocate_to(pay, targets, today)
    posting.payment(st, pay, made)
    events.payment_received(st, pay)
    return pay, made
