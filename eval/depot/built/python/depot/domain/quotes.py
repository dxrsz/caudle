"""Quotations: priced offers that may become orders."""
import datetime

from ..errors import CommandError
from .orders import LineDocument, OrderLine

OPEN = "open"
EXPIRED = "expired"
ACCEPTED = "accepted"
LOST = "lost"


class Quote(LineDocument):
    KIND = "quote"
    EDITABLE = (OPEN,)

    def __init__(self, id, customer_id, created, days, currency="GBP", seq=0):
        super().__init__(id, customer_id, created, currency, seq)
        self.expires = created + datetime.timedelta(days=days)  # its last day
        self.closed = None  # ACCEPTED or LOST once decided
        self.order_id = None
        self.lost_reason = None
        self.today = None  # callable giving the business date; set by Quotes

    @property
    def status(self):
        if self.closed:
            return self.closed
        return EXPIRED if self.today() > self.expires else OPEN

    def lose(self, reason):
        self.require(OPEN)
        self.closed = LOST
        self.lost_reason = reason

    def accepted(self, order_id):
        self.closed = ACCEPTED
        self.order_id = order_id

    def copy_lines_to(self, order):
        """Put this quotation's lines on ``order`` at the quoted prices."""
        for l in self.lines:
            line = OrderLine(l.sku, l.qty, l.price)
            line.disc_pct = l.disc_pct
            order.lines.append(line)
        order.discount = self.discount
        order.tax_inclusive = self.tax_inclusive


class Quotes:
    def __init__(self):
        self._by_id = {}
        self._next = 1
        self.today = None  # callable giving the business date; set by State

    def new(self, customer_id, today, days, currency):
        q = Quote("Q%04d" % self._next, customer_id, today, days, currency, self._next)
        q.today = lambda: self.today()
        self._next += 1
        self._by_id[q.id] = q
        return q

    def get(self, id):
        q = self._by_id.get(id)
        if q is None:
            raise CommandError("no quote %s" % id)
        return q

    def all(self, customer_id=None):
        return sorted((q for q in self._by_id.values()
                       if customer_id is None or q.customer_id == customer_id),
                      key=lambda q: q.seq)

    def rename_sku(self, old, new):
        for q in self._by_id.values():
            for l in q.lines:
                if l.sku == old:
                    l.sku = new

    def rename_customer(self, old, new):
        for q in self._by_id.values():
            if q.customer_id == old:
                q.customer_id = new
