"""Business events, and the notifications they trigger.

``emit`` is called where things happen, with a function building the fields
of what the event is about; it is only called when some rule wants them.
"""
from .. import documents, expr, templates
from ..errors import CommandError
from ..expr import Money


def emit(st, event, context):
    rules = st.notifications.rules(event)
    if not rules:
        return
    ctx = context()
    from ..functions import functions
    for rule in rules:
        try:
            if rule.when is not None:
                tree = expr.parse(rule.when)
                for name in expr.variables_used(tree):
                    if name not in ctx:
                        raise CommandError("unknown field %s" % name)
                ok = expr.evaluate(tree, ctx, {})
                if ok is not True:
                    continue
            text = "\n".join(templates.render([rule.text], ctx, {}))
        except CommandError as e:
            text = "(could not write message: %s)" % e
        st.notifications.post(st.clock.today, rule.to, event, text)


def _customer(st, customer_id):
    c = st.customers.get(customer_id)
    return {"customer.id": c.id, "customer.name": c.name, "customer.city": c.city or "-"}


def order_event(st, event, order, **extra):
    def context():
        ctx = documents.order_context(st, order)
        ctx.update(extra)
        return ctx
    emit(st, event, context)


def invoice_raised(st, inv):
    emit(st, "invoice.raised", lambda: documents.invoice_context(st, inv))


def payment_received(st, pay):
    def context():
        ctx = {"id": pay.id, "amount": Money(pay.amount), "date": pay.date,
               "currency": pay.currency, "credit": Money(pay.unallocated)}
        ctx.update(_customer(st, pay.customer_id))
        return ctx
    emit(st, "payment.received", context)


def return_created(st, cn):
    def context():
        ctx = {"id": cn.id, "order": cn.order_id, "sku": cn.sku, "qty": cn.qty,
               "reason": cn.reason, "value": Money(cn.amount), "date": cn.date}
        ctx.update(_customer(st, cn.customer_id))
        return ctx
    emit(st, "return.created", context)


def stock_watch(st):
    """A Stock watcher raising ``stock.low`` when available stock of a
    product at a warehouse falls below the product's reorder point."""
    def watch(wh, sku, before, after):
        p = st.catalogue.get(sku)
        if p.reorder and before >= p.reorder > after:
            emit(st, "stock.low", lambda: {
                "sku": sku, "name": p.name, "wh": wh, "available": after,
                "reorder": p.reorder})
    return watch
