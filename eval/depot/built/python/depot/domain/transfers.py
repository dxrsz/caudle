"""Transfers of stock between warehouses, which take time to arrive."""
from ..errors import CommandError

DRAFT = "draft"
SENT = "sent"
PART_RECEIVED = "part-received"
RECEIVED = "received"


class TransferLine:
    def __init__(self, sku, qty):
        self.sku = sku
        self.qty = qty
        self.received = 0
        self.lots = []  # [lot, expires, qty not yet arrived], as sent

    @property
    def outstanding(self):
        return self.qty - self.received

    def take_lots(self, qty):
        """The lots of the next ``qty`` to arrive, removed from the line."""
        out = []
        for entry in self.lots:
            n = min(qty, entry[2])
            if n:
                out.append((entry[0], entry[1], n))
                entry[2] -= n
                qty -= n
        self.lots = [e for e in self.lots if e[2]]
        return out


class Transfer:
    def __init__(self, id, src, dst, created, seq):
        self.id = id
        self.seq = seq
        self.src = src
        self.dst = dst
        self.created = created
        self.sent = None
        self.lines = []
        self.status = DRAFT

    def require(self, *statuses):
        if self.status not in statuses:
            raise CommandError("transfer %s is %s" % (self.id, self.status))

    def line(self, sku):
        for l in self.lines:
            if l.sku == sku:
                return l
        return None

    def qty_of(self, sku):
        l = self.line(sku)
        return l.qty if l else 0

    def add(self, sku, qty):
        self.require(DRAFT)
        l = self.line(sku)
        if l is None:
            l = TransferLine(sku, qty)
            self.lines.append(l)
        else:
            l.qty += qty
        return l

    def mark_received(self):
        self.status = PART_RECEIVED if any(l.outstanding for l in self.lines) else RECEIVED


class Transfers:
    def __init__(self):
        self._by_id = {}
        self._next = 1

    def new(self, src, dst, today):
        t = Transfer("T%04d" % self._next, src, dst, today, self._next)
        self._next += 1
        self._by_id[t.id] = t
        return t

    def get(self, id):
        t = self._by_id.get(id)
        if t is None:
            raise CommandError("no transfer %s" % id)
        return t

    def all(self):
        return sorted(self._by_id.values(), key=lambda t: t.seq)

    def rename_sku(self, old, new):
        for t in self._by_id.values():
            for l in t.lines:
                if l.sku == old:
                    l.sku = new
