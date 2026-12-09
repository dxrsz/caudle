"""Money in a customer's favour: payments received and credit notes issued,
and how they are allocated to invoices.

Every allocation links a credit source (payment or credit note) to an
invoice. What a source has not allocated is the customer's credit, used
against later invoices, oldest source first.
"""
from ..errors import CommandError

PAYMENT = "payment"
CREDIT_NOTE = "credit note"


class Allocation:
    def __init__(self, source_id, invoice_id, amount, date):
        self.source_id = source_id
        self.invoice_id = invoice_id
        self.amount = amount
        self.date = date


class Source:
    kind = None

    def __init__(self, id, seq, customer_id, date, amount):
        self.id = id
        self.seq = seq  # creation order across all sources
        self.customer_id = customer_id
        self.date = date
        self.amount = amount
        self.allocated = 0
        self.currency = "GBP"
        self.rate = 10000  # base value of one unit on the source's date

    @property
    def unallocated(self):
        return self.amount - self.allocated


class Payment(Source):
    kind = PAYMENT


class CreditNote(Source):
    """Raised when goods come back; ``net`` + ``tax`` is its amount."""
    kind = CREDIT_NOTE

    def __init__(self, id, seq, customer_id, date, net, tax, order_id, invoice_ids,
                 sku, qty, reason):
        super().__init__(id, seq, customer_id, date, net + tax)
        self.net = net
        self.tax = tax
        self.order_id = order_id
        self.invoice_ids = invoice_ids
        self.sku = sku
        self.qty = qty
        self.reason = reason


class CreditBook:
    def __init__(self):
        self._sources = {}  # in the order made
        self._by_customer = {}  # customer id -> {id: source}, in order
        self._seq = 0
        self._next_payment = 1
        self._next_note = 1
        self.allocations = []

    def _add(self, src):
        self._sources[src.id] = src
        self._by_customer.setdefault(src.customer_id, {})[src.id] = src
        return src

    def new_payment(self, customer_id, date, amount):
        self._seq += 1
        p = Payment("PAY-%04d" % self._next_payment, self._seq, customer_id, date, amount)
        self._next_payment += 1
        return self._add(p)

    def new_credit_note(self, customer_id, date, net, tax, order_id, invoice_ids,
                        sku, qty, reason):
        self._seq += 1
        cn = CreditNote("CN-%05d" % self._next_note, self._seq, customer_id, date,
                        net, tax, order_id, invoice_ids, sku, qty, reason)
        self._next_note += 1
        return self._add(cn)

    def get(self, id):
        s = self._sources.get(id)
        if s is None:
            raise CommandError("no payment or credit note %s" % id)
        return s

    def sources(self, customer_id=None, kind=None):
        """Payments and credit notes in the order made, filtered as asked."""
        pool = (self._sources if customer_id is None
                else self._by_customer.get(customer_id, {})).values()
        return [s for s in pool if kind is None or s.kind == kind]

    def payments(self, customer_id=None):
        return self.sources(customer_id, PAYMENT)

    def credit_notes(self, customer_id=None):
        return self.sources(customer_id, CREDIT_NOTE)

    def credit(self, customer_id):
        """Money in the customer's favour not yet put against an invoice."""
        return sum(s.unallocated for s in self.sources(customer_id))

    def allocate(self, source, invoice, amount, date):
        """Put ``amount`` of ``source`` against ``invoice``."""
        assert 0 < amount <= source.unallocated and amount <= invoice.balance
        source.allocated += amount
        if source.kind == PAYMENT:
            invoice.paid += amount
        else:
            invoice.credited += amount
        a = Allocation(source.id, invoice.id, amount, date)
        self.allocations.append(a)
        return a

    def allocate_to(self, source, invoices, date):
        """Allocate ``source`` across ``invoices`` in order until it runs out."""
        made = []
        for inv in invoices:
            share = min(source.unallocated, inv.balance)
            if share > 0:
                made.append(self.allocate(source, inv, share, date))
        return made

    def apply_credit(self, customer_id, invoices, date):
        """Use the customer's unallocated money, oldest first, against
        ``invoices`` in the order given. Returns the allocations made."""
        made = []
        for s in self.sources(customer_id):
            made += self.allocate_to(s, invoices, date)
        return made

    def rename_sku(self, old, new):
        for s in self._sources.values():
            if getattr(s, "sku", None) == old:
                s.sku = new

    def rename_customer(self, old, new):
        for s in self._sources.values():
            if s.customer_id == old:
                s.customer_id = new
        self._by_customer = {}
        for s in self._sources.values():
            self._by_customer.setdefault(s.customer_id, {})[s.id] = s
