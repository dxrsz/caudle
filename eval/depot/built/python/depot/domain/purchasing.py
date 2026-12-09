"""Purchase orders to suppliers."""
from ..errors import CommandError

DRAFT = "draft"
SENT = "sent"
PART_RECEIVED = "part-received"
RECEIVED = "received"
CANCELLED = "cancelled"


class POLine:
    def __init__(self, sku, qty, cost):
        self.sku = sku
        self.qty = qty
        self.cost = cost
        self.received = 0
        self.cancelled = 0

    @property
    def amount(self):
        return self.qty * self.cost

    @property
    def outstanding(self):
        return self.qty - self.received - self.cancelled


class PurchaseOrder:
    def __init__(self, id, supplier_id, warehouse, created):
        self.id = id
        self.supplier_id = supplier_id
        self.warehouse = warehouse
        self.created = created
        self.sent = None
        self.lines = []
        self.status = DRAFT

    def require(self, *statuses):
        if self.status not in statuses:
            raise CommandError("purchase order %s is %s" % (self.id, self.status))

    def line(self, sku):
        for l in self.lines:
            if l.sku == sku:
                return l
        raise CommandError("%s is not on %s" % (sku, self.id))

    def add(self, sku, qty, cost):
        self.require(DRAFT)
        for l in self.lines:
            if l.sku == sku:
                l.qty += qty
                return l
        l = POLine(sku, qty, cost)
        self.lines.append(l)
        return l

    def send(self, today):
        self.require(DRAFT)
        if not self.lines:
            raise CommandError("purchase order %s has no lines" % self.id)
        self.status = SENT
        self.sent = today

    def check_receive(self, sku, qty, qty_text=lambda sku, q: str(q)):
        self.require(SENT, PART_RECEIVED)
        l = self.line(sku)
        if qty > l.outstanding:
            raise CommandError("only %s of %s still to come" % (qty_text(sku, l.outstanding), sku))
        return l

    def receive(self, sku, qty):
        l = self.check_receive(sku, qty)
        l.received += qty
        self.status = PART_RECEIVED if any(x.outstanding for x in self.lines) else RECEIVED
        return l

    def cancel(self):
        self.require(DRAFT, SENT, PART_RECEIVED)
        if any(l.received for l in self.lines):
            for l in self.lines:
                l.cancelled = l.qty - l.received
            self.status = RECEIVED
        else:
            self.status = CANCELLED

    @property
    def total(self):
        return sum(l.amount for l in self.lines)


class PurchaseOrders:
    def __init__(self):
        self._by_id = {}
        self._next = 1

    def new(self, supplier_id, warehouse, today):
        po = PurchaseOrder("PO%04d" % self._next, supplier_id, warehouse, today)
        self._next += 1
        self._by_id[po.id] = po
        return po

    def get(self, id):
        po = self._by_id.get(id)
        if po is None:
            raise CommandError("no purchase order %s" % id)
        return po

    def all(self):
        return sorted(self._by_id.values(), key=lambda p: int(p.id[2:]))

    def rename_sku(self, old, new):
        for po in self._by_id.values():
            for l in po.lines:
                if l.sku == old:
                    l.sku = new
