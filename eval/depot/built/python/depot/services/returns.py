"""Goods coming back from customers, and the credit notes they raise."""
from ..domain import orders
from ..errors import CommandError
from ..domain.stock import merge
from ..money import share_of
from . import costing, events, posting, sales

REASONS = ("unwanted", "faulty", "damaged")
RESTOCK = ("unwanted", "faulty")


def create(st, order, sku, qty, reason, wh=None):
    """Take back ``qty`` of ``sku`` from what ``order`` has shipped, into the
    warehouse it shipped from (``wh`` says which, if more than one).

    Earliest shipments are returned against first. Returns (credit note,
    allocations, backorders filled by the restocked goods)."""
    if reason not in REASONS:
        raise CommandError("invalid reason %s" % reason)
    if not order.invoice_ids:
        order.require(orders.SHIPPED, orders.PART_SHIPPED)
    shipped = [(inv, inv.line(sku)) for inv in st.invoices.for_order(order)
               if inv.line(sku) is not None]
    if wh is not None:
        shipped = [(inv, line) for inv, line in shipped
                   if (inv.warehouse or order.warehouse) == wh]
    if not shipped:
        raise CommandError("%s has not shipped on %s" % (sku, order.id)
                           + (" from %s" % wh if wh else ""))
    sources = {inv.warehouse or order.warehouse for inv, _ in shipped}
    if len(sources) > 1:
        raise CommandError("%s shipped from %s: say which" % (sku, " and ".join(sorted(sources))))
    home = sources.pop()
    portions = []  # (invoice, invoice line, qty)
    need = qty
    left = 0
    for inv, line in shipped:
        free = line.qty - line.returned
        left += free
        take = min(free, need)
        if take > 0:
            portions.append((inv, line, take))
            need -= take
    if need > 0:
        raise CommandError("only %s left to return" % st.catalogue.qty_text(sku, left))
    today = st.clock.today
    net = tax = cost = 0
    lots = []
    for inv, line, take in portions:
        left = take
        for entry in line.lots:
            n = min(left, entry[1] - entry[2])
            if n > 0:
                entry[2] += n
                lots.append((entry[0], n))
                left -= n
        if left:
            lots.append((None, left))
        line.returned += take
        net += share_of(line.net, take, line.qty)
        tax += share_of(line.tax, take, line.qty)
        cost += take * line.unit_cost
    filled = []
    restock_cost = rounding = 0
    if reason in RESTOCK and st.catalogue.get(sku).is_kit:
        # a kit comes back as its components, at their average cost
        for part, per in st.catalogue.parts(sku):
            restock_cost += costing.bring_in(st, home, part, qty * per, None,
                                             "return %s" % order.id)[0]
            filled += sales.stock_arrived(st, home, part)
    elif reason in RESTOCK:
        restock_cost, rounding = costing.bring_in(st, home, sku, qty, cost,
                                                  "return %s" % order.id, merge(lots))
        filled = sales.stock_arrived(st, home, sku)
    invoices = [inv for inv, _, _ in portions]
    cn = st.credits.new_credit_note(order.customer_id, today, net, tax, order.id,
                                    [i.id for i in invoices], sku, qty, reason)
    st.stamp(cn)
    cn.currency = order.currency
    cn.rate = st.currencies.rate_on(order.currency, today)
    made = st.credits.allocate_to(cn, invoices, today)
    posting.credit_note(st, cn, made, restock_cost, rounding)
    events.return_created(st, cn)
    return cn, made, filled
