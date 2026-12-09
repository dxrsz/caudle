"""Aged debt: unpaid invoice balances bucketed by days past due."""

BUCKETS = ("current", "1-30", "31-60", "61-90", "over 90")


def days_late(invoice, today):
    return max(0, (today - invoice.due).days)


def bucket(days):
    """Index into BUCKETS for an invoice ``days`` past due."""
    if days <= 0:
        return 0
    if days <= 30:
        return 1
    if days <= 60:
        return 2
    if days <= 90:
        return 3
    return 4


def aged(invoices, today):
    """Bucketed balances (a list, one per BUCKET) for ``invoices``."""
    sums = [0] * len(BUCKETS)
    for inv in invoices:
        if inv.balance > 0:
            sums[bucket(days_late(inv, today))] += inv.balance
    return sums
