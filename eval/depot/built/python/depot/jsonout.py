"""Records as JSON-ready dicts, in a fixed key order."""
import json

from .domain.calendar import format_date
from .money import format_money
from .services import accounts
from .services.totals import totals


def dumps(obj):
    return json.dumps(obj, indent=2, ensure_ascii=False)


def _m(cents):
    return format_money(cents)


def _d(date):
    return format_date(date) if date else None


def _summary(s):
    return {
        "subtotal": _m(s.subtotal),
        "discount_code": s.discount_code,
        "discount": _m(s.discount),
        "net": _m(s.net),
        "taxes": [{"code": code, "percent": rate, "amount": _m(amount)}
                  for code, rate, amount in s.taxes],
        "total": _m(s.total),
    }


def product(st, p):
    return {
        "sku": p.sku,
        "name": p.name,
        "price": _m(p.price),
        "cost": _m(p.cost),
        "category": p.category,
        "unit": p.unit,
        "taxclass": p.tax_class,
    }


def customer(st, c):
    return {
        "id": c.id,
        "name": c.name,
        "city": c.city,
        "tier": c.tier,
        "exempt": c.exempt,
        "terms": c.terms,
        "limit": _m(c.limit),
        "hold": c.hold,
        "since": _d(c.since),
        "owed": _m(accounts.owed(st, c.id)),
        "credit": _m(st.credits.credit(c.id)),
    }


def order(st, o):
    t = totals(st, o)
    return {
        "id": o.id,
        "customer": o.customer_id,
        "status": o.status,
        "warehouse": o.warehouse,
        "created": _d(o.created),
        "confirmed": _d(o.confirmed),
        "shipped": _d(o.shipped),
        "cancelled": _d(o.cancelled),
        "lines": [{
            "sku": l.sku,
            "name": st.catalogue.get(l.sku).name,
            "qty": l.qty,
            "price": _m(l.price),
            "discount_percent": l.disc_pct,
            "amount": _m(l.amount),
            "reserved": l.reserved,
            "backorder": l.backorder if o.confirmed else 0,
            "shipped": l.shipped,
        } for l in o.lines],
        "totals": _summary(t.summary()),
        "invoices": list(o.invoice_ids),
    }


def invoice(st, inv):
    return {
        "id": inv.id,
        "order": inv.order_id,
        "customer": inv.customer_id,
        "date": _d(inv.date),
        "due": _d(inv.due),
        "status": inv.status(st.clock.today),
        "lines": [{
            "sku": l.sku,
            "name": l.name,
            "qty": l.qty,
            "price": _m(l.price),
            "discount_percent": l.disc_pct,
            "amount": _m(l.amount),
        } for l in inv.lines],
        "totals": _summary(inv.summary),
        "paid": _m(inv.paid),
        "credited": _m(inv.credited),
        "balance": _m(inv.balance),
    }


KINDS = {
    # kind: (builder, get one, list all)
    "product": (product, lambda st, k: st.catalogue.get(k), lambda st: st.catalogue.all()),
    "customer": (customer, lambda st, k: st.customers.get(k), lambda st: st.customers.all()),
    "order": (order, lambda st, k: st.orders.get(k), lambda st: st.orders.all()),
    "invoice": (invoice, lambda st, k: st.invoices.get(k), lambda st: st.invoices.all()),
}
