"""Confirming, shipping and cancelling orders, and filling backorders."""
from ..domain import orders
from ..domain.invoices import InvoiceLine, summarize
from ..money import share_of as share
from ..domain.currencies import from_base
from ..errors import CommandError
from ..money import format_money
from . import credit, delivery, events, picking, posting
from .totals import totals


def new_order(st, customer):
    """Start a draft order for ``customer``, in their currency, priced the
    way the settings say now."""
    order = st.orders.new(customer.id, st.clock.today, customer.currency,
                          st.settings.order_prefix)
    order.tax_inclusive = st.settings.tax_inclusive
    return order


def warehouses_by_distance(st, customer):
    """Warehouses nearest the customer first, by route, where both have
    places and a route exists; then the rest in code order."""
    near, rest = [], []
    for w in st.warehouses.all():
        if customer.place and w.place:
            try:
                near.append((st.places.route(w.place, customer.place)[1], w.code))
                continue
            except CommandError:
                pass
        rest.append(w.code)
    return [code for _, code in sorted(near)] + rest


def confirm(st, order, wh, partial=False):
    """Confirm at warehouse ``wh``, or at any warehouses if ``wh`` is None."""
    order.require(orders.DRAFT, orders.APPROVED)
    customer = st.customers.get(order.customer_id)
    if order.status == orders.DRAFT:
        threshold = st.settings.approval_threshold
        total = totals(st, order).total
        if threshold and total > threshold:
            raise CommandError("order %s needs approval: total %s is over %s"
                               % (order.id, format_money(total), format_money(threshold)))
    order.delivery = delivery.charge(st, order)
    if order.delivery:
        code, name, price = order.delivery
        rate = st.currencies.rate_on(order.currency, st.clock.today)
        order.delivery = (code, name, from_base(price, rate))
    try:
        credit.check_can_confirm(st, customer, order)
        warehouses = warehouses_by_distance(st, customer) if wh is None else None
        orders.confirm(order, wh, st.stock, st.clock.today, st.orders.next_confirm_seq(),
                       partial, warehouses)
    except CommandError:
        order.delivery = None
        raise
    events.order_event(st, "order.confirmed", order)


def _invoice_lines(st, order, sent):
    """InvoiceLines for ``sent`` [(line, qty)]: each line's share of the
    order's amounts, the last shipment of a line taking what is left."""
    t = totals(st, order)
    by_line = {id(lt.line): lt for lt in t.lines}
    result = []
    for line, q, allocs in sent:
        lt = by_line[id(line)]
        if line.outstanding == 0:
            amount = lt.amount - line.invoiced_amount
            net = lt.net - line.invoiced_net
            tax = lt.tax - line.invoiced_tax
        else:
            amount = share(lt.amount, q, line.qty)
            net = share(lt.net, q, line.qty)
            tax = share(lt.tax, q, line.qty)
        line.invoiced_amount += amount
        line.invoiced_net += net
        line.invoiced_tax += tax
        tc = lt.tax_class
        inv_line = InvoiceLine(line.sku, st.catalogue.get(line.sku).name, q, line.price,
                                  line.disc_pct, amount, net, tax,
                                  tc.code if tc else None, tc.rate if tc else None,
                                  st.catalogue.cost_of(line.sku))
        # lot, shipped, returned: for products held in lots (not kits)
        inv_line.lots = [[lot, n, 0] for _, sku, lot, n in allocs if sku == line.sku]
        result.append(inv_line)
    return result


def ship(st, order, wh=None):
    """Ship what is reserved at ``wh`` (or at each warehouse in turn), each
    warehouse's part raising its own invoice; returns the invoices."""
    order.require(*orders.OPEN_STATUSES)
    if wh is not None:
        whs = [wh]
    else:
        whs = orders.reserved_warehouses(order)
        if not whs:
            raise CommandError("nothing reserved on %s" % order.id)
    for w in whs:
        st.counts.check_free(w)
    return [_ship_from(st, order, w) for w in whs]


def _ship_from(st, order, wh):
    customer = st.customers.get(order.customer_id)
    pick_list = picking.picks(st, order, wh)
    sent = orders.ship(order, st.stock, st.clock.today, wh)
    picking.take(st, pick_list)
    for line, q, allocs in sent:
        for _, sku, lot, n in allocs:
            if lot is not None:
                st.stock.trace.append((lot, order.id, order.customer_id, sku, n,
                                       st.clock.today))
    t = totals(st, order)
    code = t.discount_code
    charge = None
    if not order.delivery_invoiced:
        charge = t.delivery_for_invoice()
        order.delivery_invoiced = True
    lines = _invoice_lines(st, order, sent)
    rate = st.currencies.rate_on(order.currency, st.clock.today)
    inv = st.invoices.raise_for(order, customer, lines,
                                summarize(lines, code, charge, order.tax_inclusive),
                                st.clock.today, st.clock, st.settings.invoice_prefix)
    inv.currency, inv.rate = order.currency, rate
    inv.warehouse = wh
    st.stamp(inv)
    order.invoice_ids.append(inv.id)
    posting.shipment(st, sum(l.qty * l.unit_cost for l in lines), "ship %s" % order.id)
    posting.invoice(st, inv)
    used = st.credits.apply_credit(customer.id, [inv], st.clock.today)
    posting.credit_applied(st, used, "credit to %s" % inv.id)
    events.order_event(st, "order.shipped", order)
    events.invoice_raised(st, inv)
    return inv


def cancel(st, order):
    orders.cancel(order, st.stock, st.clock.today)


def stock_arrived(st, wh, sku):
    """Reserve newly available stock for backorders waiting at ``wh``.

    Returns [(order, sku, qty)] filled, in the order they were filled."""
    filled = []
    for order, line in st.orders.waiting(wh):
        if sku not in [s for s, _ in st.stock.parts(line.sku)]:
            continue
        avail = st.stock.units_available(wh, line.sku)
        if avail <= 0:
            continue
        q = min(avail, line.backorder)
        orders.fill(order, line, q, st.stock)
        filled.append((order, line.sku, q))
        events.order_event(st, "backorder.filled", order, sku=line.sku, qty=q)
    return filled
