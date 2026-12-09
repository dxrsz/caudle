"""Statements of account: a customer's charges and payments with a running
balance."""


def entries(st, customer_id):
    """(date, stamp, ref, detail, charge, payment) for every invoice, late
    fee, payment and credit note, in the order they happened."""
    out = []
    for inv in st.invoices.all(customer_id):
        if inv.fee_for:
            detail = "late fee for %s" % inv.fee_for
        else:
            detail = "order %s" % inv.order_id
        out.append((inv.date, getattr(inv, "stamp", 0), inv.id, detail, inv.total, 0))
    for s in st.credits.sources(customer_id):
        if s.kind == "payment":
            detail = "payment"
        else:
            detail = "return %s %s %s" % (s.order_id, s.sku, st.catalogue.qty_text(s.sku, s.qty)
                                          if st.catalogue.exists(s.sku) else s.qty)
        out.append((s.date, getattr(s, "stamp", 0), s.id, detail, 0, s.amount))
    out.sort(key=lambda e: (e[0], e[1]))
    return out


def statement(st, customer_id, start=None, end=None):
    """(opening balance or None, [(date, ref, detail, charge, payment, balance)])."""
    balance = 0
    opening = None
    rows = []
    for date, _, ref, detail, charge, paid in entries(st, customer_id):
        if end is not None and date > end:
            break
        if start is not None and date < start:
            balance += charge - paid
            continue
        if opening is None:
            opening = balance
        balance += charge - paid
        rows.append((date, ref, detail, charge, paid, balance))
    if start is not None and opening is None:
        opening = balance
    return (opening if start is not None else None), rows
