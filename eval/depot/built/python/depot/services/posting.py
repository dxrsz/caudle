"""Journal entries for business events. Each function posts one entry."""
from ..domain import books as gl
from ..domain.currencies import to_base


def _post(st, memo, debits, credits):
    return st.books.post(st.clock.today, memo, debits, credits)


def _rounding_lines(rounding):
    """Debit and credit lines moving Inventory by ``rounding`` (the average
    cost's rounding) against Stock adjustments."""
    if rounding > 0:
        return [(gl.INVENTORY, rounding)], [(gl.STOCK_ADJUSTMENTS, rounding)]
    if rounding < 0:
        return [(gl.STOCK_ADJUSTMENTS, -rounding)], [(gl.INVENTORY, -rounding)]
    return [], []


def stock_in(st, value, from_supplier, memo, rounding=0):
    """Stock arriving at a cost."""
    other = gl.PAYABLES if from_supplier else gl.STOCK_ADJUSTMENTS
    dr, cr = _rounding_lines(rounding)
    _post(st, memo, [(gl.INVENTORY, value)] + dr, [(other, value)] + cr)


def stock_adjusted(st, value, memo):
    """``value`` is signed: positive when stock goes up."""
    if value >= 0:
        _post(st, memo, [(gl.INVENTORY, value)], [(gl.STOCK_ADJUSTMENTS, value)])
    else:
        _post(st, memo, [(gl.STOCK_ADJUSTMENTS, -value)], [(gl.INVENTORY, -value)])


def shipment(st, cost, memo):
    _post(st, memo, [(gl.COST_OF_SALES, cost)], [(gl.INVENTORY, cost)])


# Amounts in a customer's currency are booked in base currency. Receivables
# are cleared at the value they were booked at (the invoice's rate); money
# received or credited is valued at its own date's rate; the difference goes
# to Exchange differences.

def invoice(st, inv):
    s = inv.summary
    tax = sum(t[2] for t in s.taxes)
    total_b = to_base(s.total, inv.rate)
    tax_b = to_base(tax, inv.rate)
    inv.base_total = total_b
    _post(st, "invoice %s" % inv.id, [(gl.RECEIVABLES, total_b)],
          [(gl.SALES, total_b - tax_b), (gl.TAX_PAYABLE, tax_b)])


def late_fee(st, inv):
    total_b = to_base(inv.summary.total, inv.rate)
    inv.base_total = total_b
    _post(st, "late fee %s" % inv.id, [(gl.RECEIVABLES, total_b)], [(gl.LATE_FEES, total_b)])


def _cleared(st, allocations):
    """Base value taken off receivables by ``allocations`` (already applied to
    their invoices): at each invoice's rate, the last clearing what is left."""
    total = 0
    for a in allocations:
        inv = st.invoices.get(a.invoice_id)
        if inv.balance <= 0:
            value = inv.base_total - inv.base_cleared
        else:
            value = to_base(a.amount, inv.rate)
        inv.base_cleared += value
        total += value
    return total


def _exchange(value_in, cleared):
    """Lines for the difference between money's value and what it cleared."""
    diff = value_in - cleared
    return ([(gl.EXCHANGE, -diff)], []) if diff < 0 else ([], [(gl.EXCHANGE, diff)])


def payment(st, pay, allocations):
    cash_b = to_base(pay.amount, pay.rate)
    allocated = sum(a.amount for a in allocations)
    alloc_b = to_base(allocated, pay.rate)
    cleared = _cleared(st, allocations)
    ex_dr, ex_cr = _exchange(alloc_b, cleared)
    _post(st, "payment %s" % pay.id, [(gl.CASH, cash_b)] + ex_dr,
          [(gl.RECEIVABLES, cleared), (gl.CUSTOMER_CREDIT, cash_b - alloc_b)] + ex_cr)


def credit_applied(st, allocations, memo):
    used_b = sum(to_base(a.amount, st.credits.get(a.source_id).rate) for a in allocations)
    cleared = _cleared(st, allocations)
    ex_dr, ex_cr = _exchange(used_b, cleared)
    _post(st, memo, [(gl.CUSTOMER_CREDIT, used_b)] + ex_dr, [(gl.RECEIVABLES, cleared)] + ex_cr)


def credit_note(st, cn, allocations, restock_cost, rounding=0):
    net_b = to_base(cn.net, cn.rate)
    tax_b = to_base(cn.tax, cn.rate)
    allocated = sum(a.amount for a in allocations)
    alloc_b = to_base(allocated, cn.rate)
    cleared = _cleared(st, allocations)
    ex_dr, ex_cr = _exchange(alloc_b, cleared)
    r_dr, r_cr = _rounding_lines(rounding)
    _post(st, "credit note %s" % cn.id,
          [(gl.SALES_RETURNS, net_b), (gl.TAX_PAYABLE, tax_b), (gl.INVENTORY, restock_cost)]
          + ex_dr + r_dr,
          [(gl.RECEIVABLES, cleared), (gl.CUSTOMER_CREDIT, net_b + tax_b - alloc_b),
           (gl.COST_OF_SALES, restock_cost)] + ex_cr + r_cr)


def manual(st, debit, credit, amount, memo, date=None):
    return st.books.post(date or st.clock.today, memo, [(debit, amount)], [(credit, amount)])
