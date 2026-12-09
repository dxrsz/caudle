"""Suppliers' bills (purchase invoices), matched against what has been
received on purchase orders."""
from ..errors import CommandError

APPROVED = "approved"
ON_HOLD = "on hold"
PAID = "paid"


class Bill:
    def __init__(self, id, supplier_id, po_id, ref, amount, expected, date):
        self.id = id
        self.supplier_id = supplier_id
        self.po_id = po_id
        self.ref = ref
        self.amount = amount
        self.expected = expected  # value of the goods it was matched against
        self.date = date
        self.status = None

    @property
    def difference(self):
        """What the bill asks beyond the goods' value (negative if less)."""
        return self.amount - self.expected

    def require(self, *statuses):
        if self.status not in statuses:
            raise CommandError("bill %s is %s" % (self.id, self.status))


class Bills:
    def __init__(self):
        self._by_id = {}
        self._next = 1

    def add(self, supplier_id, po_id, ref, amount, expected, date):
        b = Bill("BILL-%04d" % self._next, supplier_id, po_id, ref, amount, expected, date)
        self._next += 1
        self._by_id[b.id] = b
        return b

    def get(self, id):
        b = self._by_id.get(id)
        if b is None:
            raise CommandError("no bill %s" % id)
        return b

    def all(self, supplier_id=None):
        return [b for b in self._by_id.values()
                if supplier_id is None or b.supplier_id == supplier_id]

    def billed(self, po_id):
        """Value of a purchase order's goods already matched by bills."""
        return sum(b.expected for b in self._by_id.values() if b.po_id == po_id)
