"""Demand history, forecasts and reorder suggestions."""
import datetime

from ..domain import purchasing

HISTORY_MONTHS = 6
FORECAST_MONTHS = 3


def _months_before(today, n):
    """The ``n`` whole months before today's, oldest first, as (year, month)."""
    y, m = today.year, today.month
    out = []
    for _ in range(n):
        y, m = (y - 1, 12) if m == 1 else (y, m - 1)
        out.append((y, m))
    return list(reversed(out))


def demand(st, sku):
    """[((year, month), qty shipped less returned)] for the history window."""
    months = _months_before(st.clock.today, HISTORY_MONTHS)
    qty = {m: 0 for m in months}
    for inv in st.invoices.all():
        key = (inv.date.year, inv.date.month)
        if key in qty:
            qty[key] += sum(l.qty for l in inv.lines if l.sku == sku)
    for cn in st.credits.credit_notes():
        key = (cn.date.year, cn.date.month)
        if key in qty and cn.sku == sku:
            qty[key] -= cn.qty
    return [(m, qty[m]) for m in months]


def forecast(st, sku):
    """Average of the last three months' demand, rounded down."""
    recent = [q for _, q in demand(st, sku)[-FORECAST_MONTHS:]]
    return max(0, sum(recent) // FORECAST_MONTHS)


def on_order(st, sku):
    """Not yet received on purchase orders still open."""
    return sum(l.outstanding for po in st.purchase_orders.all()
               if po.status in (purchasing.DRAFT, purchasing.SENT, purchasing.PART_RECEIVED)
               for l in po.lines if l.sku == sku)


def available(st, sku):
    return sum(max(0, st.stock.units_available(w.code, sku)) for w in st.warehouses.all())


def suggestions(st):
    """[(product, available, on order, forecast, suggest)] for products below
    their reorder level."""
    out = []
    for p in st.catalogue.all():
        if not p.reorder or p.is_kit:
            continue
        avail, ordered = available(st, p.sku), on_order(st, p.sku)
        if avail + ordered >= p.reorder:
            continue
        fc = forecast(st, p.sku)
        lead = -(-fc * p.leadtime // 30)
        need = p.reorder + lead - avail - ordered
        if p.pack > 1:
            need = -(-need // p.pack) * p.pack
        out.append((p, avail, ordered, fc, need))
    return out


def create_orders(st, wh):
    """Draft purchase orders, one per supplier, for the suggestions.
    Returns (purchase orders made, products skipped for want of a supplier)."""
    by_supplier = {}
    skipped = []
    for p, _, _, _, need in suggestions(st):
        if not p.supplier:
            skipped.append(p.sku)
            continue
        by_supplier.setdefault(p.supplier, []).append((p, need))
    made = []
    for supplier_id in sorted(by_supplier):
        po = st.purchase_orders.new(supplier_id, wh, st.clock.today)
        for p, need in by_supplier[supplier_id]:
            po.add(p.sku, need, p.cost)
        made.append(po)
    return made, skipped


def month_label(ym):
    return datetime.date(ym[0], ym[1], 1).isoformat()[:7]
