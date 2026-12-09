"""Checking that the books agree with themselves. Never changes anything."""
from ..domain import books as gl
from ..domain import orders
from ..domain.currencies import to_base
from ..errors import CommandError
from ..money import format_money


def check(st):
    """Lines describing each problem found (empty if all is well)."""
    problems = []
    problems += _stock(st)
    problems += _journal(st)
    problems += _balances(st)
    problems += _references(st)
    return problems


def _stock(st):
    out = []
    q = st.catalogue.qty_text
    wanted = {}
    for o in st.orders.all():
        if o.status in orders.OPEN_STATUSES:
            for l in o.lines:
                for w, sku, lot, n in l.allocs:
                    key = (w, sku)
                    wanted[key] = wanted.get(key, 0) + n
    seen = set()
    for wh, sku, on_hand, reserved, _ in st.stock.lines():
        seen.add((wh, sku))
        if on_hand < 0 and not st.settings.negative_stock:
            out.append("stock %s %s: on hand %s is below zero" % (wh, sku, q(sku, on_hand)))
        if reserved > on_hand:
            out.append("stock %s %s: reserved %s is more than on hand %s"
                       % (wh, sku, q(sku, reserved), q(sku, on_hand)))
        if reserved != wanted.get((wh, sku), 0):
            out.append("stock %s %s: reserved %s but orders are waiting for %s"
                       % (wh, sku, q(sku, reserved), q(sku, wanted.get((wh, sku), 0))))
    for (wh, sku), n in sorted(wanted.items()):
        if (wh, sku) not in seen and st.stock.reserved(wh, sku) != n:
            out.append("stock %s %s: reserved %s but orders are waiting for %s"
                       % (wh, sku, q(sku, st.stock.reserved(wh, sku)), q(sku, n)))
    return out


def _journal(st):
    out = []
    debits = credits = 0
    for e in st.books.entries:
        d = sum(l.debit for l in e.lines)
        c = sum(l.credit for l in e.lines)
        debits += d
        credits += c
        if d != c:
            out.append("journal %s does not balance: debits %s, credits %s"
                       % (e.id, format_money(d), format_money(c)))
    if debits != credits:
        out.append("ledger does not balance: debits %s, credits %s"
                   % (format_money(debits), format_money(credits)))
    return out


def _account(st, code):
    d, c = st.books.balances().get(code, (0, 0))
    return st.books.account(code).balance(d, c)


def _balances(st):
    out = []
    owed = 0
    for inv in st.invoices.all():
        if inv.balance <= 0:
            continue
        if inv.balance == inv.total and inv.base_cleared == 0:
            owed += inv.base_total
        else:
            owed += to_base(inv.balance, inv.rate)
    rec = _account(st, gl.RECEIVABLES)
    if rec != owed:
        out.append("receivables %s but invoices owe %s" % (format_money(rec), format_money(owed)))
    held = sum(to_base(s.unallocated, s.rate) for s in st.credits.sources())
    cc = _account(st, gl.CUSTOMER_CREDIT)
    if cc != held:
        out.append("customer credit %s but customers hold %s"
                   % (format_money(cc), format_money(held)))
    worth = sum(on_hand * st.catalogue.get(sku).cost for _, sku, on_hand, _, _ in st.stock.lines())
    worth += sum(n * st.catalogue.get(sku).cost for sku, n in st.stock.transit.items())
    inv_acct = _account(st, gl.INVENTORY)
    if inv_acct != worth:
        out.append("inventory %s but stock is worth %s"
                   % (format_money(inv_acct), format_money(worth)))
    return out


def _exists(fn, *args):
    try:
        fn(*args)
        return True
    except CommandError:
        return False


def _references(st):
    out = []
    cat, cust = st.catalogue, st.customers
    for o in st.orders.all():
        if not _exists(cust.get, o.customer_id):
            out.append("order %s: no customer %s" % (o.id, o.customer_id))
        for l in o.lines:
            if not cat.exists(l.sku):
                out.append("order %s: no product %s" % (o.id, l.sku))
        if o.warehouse and not _exists(st.warehouses.get, o.warehouse):
            out.append("order %s: no warehouse %s" % (o.id, o.warehouse))
    for inv in st.invoices.all():
        if not _exists(cust.get, inv.customer_id):
            out.append("invoice %s: no customer %s" % (inv.id, inv.customer_id))
        if inv.order_id != "-" and not _exists(st.orders.get, inv.order_id):
            out.append("invoice %s: no order %s" % (inv.id, inv.order_id))
    for s in st.credits.sources():
        if not _exists(cust.get, s.customer_id):
            out.append("%s: no customer %s" % (s.id, s.customer_id))
    for cn in st.credits.credit_notes():
        if not _exists(st.orders.get, cn.order_id):
            out.append("%s: no order %s" % (cn.id, cn.order_id))
        for i in cn.invoice_ids:
            if not _exists(st.invoices.get, i):
                out.append("%s: no invoice %s" % (cn.id, i))
    return out
