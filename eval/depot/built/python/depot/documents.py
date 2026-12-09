"""The fields of invoices and orders as seen by document templates."""
from .expr import Money
from .services.totals import totals


def _customer(st, customer_id):
    c = st.customers.get(customer_id)
    return {"customer.id": c.id, "customer.name": c.name, "customer.city": c.city or "-"}


def _summary(s):
    return {
        "subtotal": Money(s.subtotal),
        "discount": Money(s.discount),
        "net": Money(s.net),
        "tax": Money(sum(t[2] for t in s.taxes)),
        "total": Money(s.total),
    }


def _line(sku, name, qty, price, amount):
    return {"sku": sku, "name": name, "qty": qty, "price": Money(price),
            "amount": Money(amount)}


def invoice_context(st, inv):
    ctx = {"id": inv.id, "order": inv.order_id, "date": inv.date, "due": inv.due,
           "paid": Money(inv.paid), "balance": Money(inv.balance),
           "status": inv.status(st.clock.today)}
    ctx.update(_customer(st, inv.customer_id))
    ctx.update(_summary(inv.summary))
    ctx["lines"] = [_line(l.sku, l.name, l.qty, l.price, l.amount) for l in inv.lines]
    return ctx


def order_context(st, o):
    ctx = {"id": o.id, "date": o.created, "status": o.status}
    ctx.update(_customer(st, o.customer_id))
    ctx.update(_summary(totals(st, o).summary()))
    ctx["lines"] = [_line(l.sku, st.catalogue.get(l.sku).name, l.qty, l.price, l.amount)
                    for l in o.lines]
    return ctx
