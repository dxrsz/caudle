"""Invoices: frozen copies of what was shipped and what is owed."""
import datetime

from ..errors import CommandError

OPEN = "open"
OVERDUE = "overdue"
PAID = "paid"


class InvoiceLine:
    """A copy of an order line as it was invoiced."""

    def __init__(self, sku, name, qty, price, disc_pct, amount, net, tax, tax_code, tax_rate,
                 unit_cost):
        self.sku = sku
        self.unit_cost = unit_cost  # average cost when shipped
        self.tax_code = tax_code  # None when untaxed
        self.tax_rate = tax_rate
        self.net = net  # after the order discount share
        self.tax = tax
        self.returned = 0
        self.lots = []  # [lot, qty shipped, qty returned]
        self.name = name
        self.qty = qty
        self.price = price
        self.disc_pct = disc_pct
        self.amount = amount


class Summary:
    """The closing figures of an order or invoice."""

    def __init__(self, subtotal, discount_code, discount, net, taxes, total,
                 delivery_label=None, delivery=0, inclusive=False):
        self.subtotal = subtotal
        self.delivery_label = delivery_label  # carrier name, when charged
        self.delivery = delivery  # included in net
        self.inclusive = inclusive  # amounts include tax
        self.discount_code = discount_code  # None when no code applied
        self.discount = discount
        self.net = net
        self.taxes = taxes  # [(code, rate, amount)] in code order
        self.total = total


def summarize(lines, discount_code, delivery=None, inclusive=False):
    """The Summary of a set of InvoiceLines, plus ``delivery`` if charged:
    (label, amount, tax code or None, tax rate, tax). With ``inclusive``,
    line amounts include their tax."""
    subtotal = sum(l.amount for l in lines)
    net = sum(l.net for l in lines)
    discount = subtotal - net - (sum(l.tax for l in lines) if inclusive else 0)
    taxes = {}
    charged = [(l.tax_code, l.tax_rate, l.tax) for l in lines]
    if delivery:
        net += delivery[1] - (delivery[4] if inclusive else 0)
        charged.append(delivery[2:])
    for code, rate, tax in charged:
        if tax:
            r, amt = taxes.get(code, (rate, 0))
            taxes[code] = (r, amt + tax)
    tax_list = [(code, taxes[code][0], taxes[code][1]) for code in sorted(taxes)]
    return Summary(subtotal, discount_code, discount, net, tax_list,
                   net + sum(t[2] for t in tax_list),
                   delivery[0] if delivery else None, delivery[1] if delivery else 0,
                   inclusive)


class Invoice:
    def __init__(self, id, order_id, customer_id, date, due, lines, summary):
        self.id = id
        self.order_id = order_id
        self.customer_id = customer_id
        self.date = date
        self.due = due
        self.lines = lines
        self.summary = summary
        self.currency = "GBP"
        self.rate = 10000  # base value of one unit on the invoice date
        self.base_total = 0  # total in base currency, as booked
        self.base_cleared = 0  # base value taken off receivables so far
        self.warehouse = None  # shipped from
        self.dunning_level = 0  # reminders and steps taken when overdue
        self.fee_for = None  # for a late fee invoice, the invoice it is for
        self.paid = 0  # by payments
        self.credited = 0  # by credit notes

    def line(self, sku):
        for l in self.lines:
            if l.sku == sku:
                return l
        return None

    @property
    def total(self):
        return self.summary.total

    @property
    def balance(self):
        return self.total - self.paid - self.credited

    def status(self, today):
        if self.balance <= 0:
            return PAID
        return OVERDUE if today > self.due else OPEN


class Invoices:
    def __init__(self):
        self._by_id = {}  # in the order raised
        self._by_customer = {}  # customer id -> {invoice id: invoice}, in order
        self._next = 1

    def for_order(self, order):
        return [self.get(i) for i in order.invoice_ids]

    def raise_for(self, order, customer, lines, summary, today, clock=None, prefix="INV-"):
        due = today + datetime.timedelta(days=customer.terms)
        if clock is not None:
            due = clock.next_working(due)
        inv = Invoice("%s%05d" % (prefix, self._next), order.id if order else "-",
                      customer.id, today, due, lines, summary)
        inv.seq = self._next
        self._next += 1
        self._by_id[inv.id] = inv
        self._by_customer.setdefault(inv.customer_id, {})[inv.id] = inv
        return inv

    def get(self, id):
        inv = self._by_id.get(id)
        if inv is None:
            raise CommandError("no invoice %s" % id)
        return inv

    def all(self, customer_id=None):
        """Invoices in the order they were raised, all or one customer's."""
        if customer_id is None:
            return list(self._by_id.values())
        return list(self._by_customer.get(customer_id, {}).values())

    def unpaid(self, customer_id):
        """The customer's invoices with something owed, earliest due first."""
        return sorted((i for i in self.all(customer_id) if i.balance > 0),
                      key=lambda i: (i.due, i.id))

    def rename_sku(self, old, new):
        for inv in self._by_id.values():
            for l in inv.lines:
                if l.sku == old:
                    l.sku = new

    def rename_customer(self, old, new):
        for inv in self._by_id.values():
            if inv.customer_id == old:
                inv.customer_id = new
        self._by_customer = {}
        for inv in self._by_id.values():
            self._by_customer.setdefault(inv.customer_id, {})[inv.id] = inv
