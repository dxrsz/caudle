"""Suppliers' bills: matching, approving, paying; what suppliers are owed."""
from ..domain import bills as b
from ..domain import books as gl
from ..errors import CommandError


def received_value(po):
    return sum(l.received * l.cost for l in po.lines)


def _post_difference(st, bill):
    diff = bill.difference
    memo = "bill %s variance" % bill.id
    if diff > 0:
        st.books.post(st.clock.today, memo, [(gl.PRICE_VARIANCE, diff)], [(gl.PAYABLES, diff)])
    elif diff < 0:
        st.books.post(st.clock.today, memo, [(gl.PAYABLES, -diff)],
                      [(gl.PRICE_VARIANCE, -diff)])


def add(st, supplier, po, ref, amount):
    """Record a bill for ``po``; approve it if it is within tolerance."""
    if po.supplier_id != supplier.id:
        raise CommandError("purchase order %s is not from %s" % (po.id, supplier.id))
    expected = received_value(po) - st.bills.billed(po.id)
    bill = st.bills.add(supplier.id, po.id, ref, amount, expected, st.clock.today)
    if abs(bill.difference) > st.settings.bill_tolerance:
        bill.status = b.ON_HOLD
    else:
        bill.status = b.APPROVED
        _post_difference(st, bill)
    return bill


def release(st, bill):
    bill.require(b.ON_HOLD)
    bill.status = b.APPROVED
    _post_difference(st, bill)


def pay(st, bill):
    bill.require(b.APPROVED)
    bill.status = b.PAID
    st.books.post(st.clock.today, "pay %s" % bill.id, [(gl.PAYABLES, bill.amount)],
                  [(gl.CASH, bill.amount)])


def owed(st, supplier_id):
    """Goods received from the supplier, plus approved differences, less
    what has been paid."""
    total = sum(received_value(po) for po in st.purchase_orders.all()
                if po.supplier_id == supplier_id)
    for bill in st.bills.all(supplier_id):
        if bill.status in (b.APPROVED, b.PAID):
            total += bill.difference
        if bill.status == b.PAID:
            total -= bill.amount
    return total
