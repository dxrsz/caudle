"""Customer orders."""
from ..errors import CommandError
from ..money import percent_of
from .stock import merge


DRAFT = "draft"
PENDING = "pending"  # waiting for approval
APPROVED = "approved"
CONFIRMED = "confirmed"
PART_SHIPPED = "part-shipped"
SHIPPED = "shipped"
CANCELLED = "cancelled"


class OrderLine:
    def __init__(self, sku, qty, price):
        self.sku = sku
        self.qty = qty
        self.price = price
        self.disc_pct = 0
        # Once confirmed: qty = reserved + shipped + cancelled + backorder.
        self.reserved_at = {}  # warehouse -> units reserved there
        self.allocs = []  # [(wh, sku, lot, qty)] of stock making up the reservations
        self.shipped_at = {}  # warehouse -> units shipped from there
        self.cancelled = 0
        # What has been invoiced so far, so the last shipment takes the rest.
        self.invoiced_amount = 0
        self.invoiced_net = 0
        self.invoiced_tax = 0

    @property
    def reserved(self):
        return sum(self.reserved_at.values())

    @property
    def shipped(self):
        return sum(self.shipped_at.values())

    def reserve(self, wh, units, allocs):
        self.reserved_at[wh] = self.reserved_at.get(wh, 0) + units
        self.allocs = merge(self.allocs + allocs)

    @property
    def backorder(self):
        return self.qty - self.reserved - self.shipped - self.cancelled

    @property
    def outstanding(self):
        """Not yet shipped nor cancelled."""
        return self.qty - self.shipped - self.cancelled

    @property
    def gross(self):
        return self.qty * self.price

    @property
    def amount(self):
        """After the line's own discount."""
        return self.gross - percent_of(self.gross, self.disc_pct)


class LineDocument:
    """A document made of priced product lines with an optional discount
    code: orders and quotations. Subclasses say when lines may change
    (``EDITABLE``) and what an edit does (``_edited``)."""

    KIND = "document"
    EDITABLE = ()

    def __init__(self, id, customer_id, created, currency="GBP", seq=0):
        self.id = id
        self.seq = seq  # creation order
        self.currency = currency  # the customer's, when it was made
        self.created = created
        self.customer_id = customer_id
        self.lines = []  # in the order first added
        self.discount = None  # a Discount, or None
        self.tax_inclusive = False  # prices include tax (set when made)
        self.delivery = None  # (carrier code, name, price) when charged

    def require(self, *statuses):
        if self.status not in statuses:
            raise CommandError("%s %s is %s" % (self.KIND, self.id, self.status))

    def line(self, sku):
        for l in self.lines:
            if l.sku == sku:
                return l
        return None

    def _edited(self):
        """Called when lines change."""

    def add(self, sku, qty, price_for):
        """Add ``qty`` of ``sku``; ``price_for(total_qty)`` prices the line."""
        self.require(*self.EDITABLE)
        self._edited()
        l = self.line(sku)
        if l is None:
            l = OrderLine(sku, qty, price_for(qty))
            self.lines.append(l)
        else:
            l.qty += qty
            l.price = price_for(l.qty)
        return l

    def remove(self, sku):
        self.require(*self.EDITABLE)
        l = self.line(sku)
        if l is None:
            raise CommandError("%s is not on %s" % (sku, self.id))
        self._edited()
        self.lines.remove(l)

    def set_discount(self, discount):
        self.require(*self.EDITABLE)
        self._edited()
        self.discount = discount

    def set_line_discount(self, sku, pct):
        self.require(*self.EDITABLE)
        l = self.line(sku)
        if l is None:
            raise CommandError("%s is not on %s" % (sku, self.id))
        self._edited()
        l.disc_pct = pct


class Order(LineDocument):
    KIND = "order"
    EDITABLE = (DRAFT, APPROVED)

    def __init__(self, id, customer_id, created, currency="GBP", seq=0):
        super().__init__(id, customer_id, created, currency, seq)
        self.confirmed = None
        self.shipped = None
        self.cancelled = None
        self.status = DRAFT
        self.warehouse = None  # set when confirmed: the first of ``warehouses``
        self.warehouses = []  # where it is filled from, in order of preference
        self.invoice_ids = []  # one per shipment
        self.carrier = None  # carrier code chosen while draft
        self.delivery_invoiced = False
        self.confirm_seq = None  # order of confirmation, for backorder priority
        self.submitted_by = None  # approval: who asked, when, who approved
        self.submitted = None
        self.approved_by = None
        self.rejected = None  # the reason last given

    def _edited(self):
        """Lines changed: an approved order needs approving again."""
        if self.status == APPROVED:
            self.status = DRAFT
            self.approved_by = None


class Orders:
    def __init__(self):
        self._by_id = {}
        self._next = 1
        self._confirm_seq = 0

    def new(self, customer_id, today, currency="GBP", prefix="O"):
        o = Order("%s%04d" % (prefix, self._next), customer_id, today, currency, self._next)
        self._next += 1
        self._by_id[o.id] = o
        return o

    def get(self, id):
        o = self._by_id.get(id)
        if o is None:
            raise CommandError("no order %s" % id)
        return o

    def discard(self, order):
        """Forget an order just made, as if it never was (its id is reused)."""
        del self._by_id[order.id]
        if order.seq == self._next - 1:
            self._next -= 1

    def all(self, customer_id=None):
        """Orders in the order made (ids are given out in order)."""
        return [o for o in self._by_id.values()
                if customer_id is None or o.customer_id == customer_id]

    def any_for_customer(self, customer_id):
        return any(o.customer_id == customer_id for o in self._by_id.values())

    def next_confirm_seq(self):
        self._confirm_seq += 1
        return self._confirm_seq

    def waiting(self, wh=None, sku=None):
        """(order, line) with backorder, in fill priority: oldest confirmed
        order first, lines in order."""
        found = []
        for o in sorted((o for o in self._by_id.values() if o.status in OPEN_STATUSES),
                        key=lambda o: o.confirm_seq):
            if wh is not None and o.warehouse != wh:
                continue
            for l in o.lines:
                if l.backorder > 0 and (sku is None or l.sku == sku):
                    found.append((o, l))
        return found

    def any_with_sku(self, sku):
        return any(o.line(sku) for o in self._by_id.values())

    def rename_sku(self, old, new):
        for o in self._by_id.values():
            for l in o.lines:
                if l.sku == old:
                    l.sku = new
                l.allocs = [(w, new if s == old else s, lot, n) for w, s, lot, n in l.allocs]

    def rename_customer(self, old, new):
        for o in self._by_id.values():
            if o.customer_id == old:
                o.customer_id = new


OPEN_STATUSES = (CONFIRMED, PART_SHIPPED)


def confirm(order, wh, stock, today, seq, partial=False, warehouses=None):
    """Reserve the lines at ``wh``. Normally all or nothing; with ``partial``
    reserve what is available and leave the rest on backorder. With
    ``warehouses`` (in order of preference) instead of ``wh``, take each line
    from them in turn; all or nothing."""
    q = stock.qty_text
    order.require(DRAFT, APPROVED)
    if not order.lines:
        raise CommandError("order %s has no lines" % order.id)
    # Reserve line by line (lines may share kit components), undoing it all
    # if the order cannot be confirmed.
    done = []  # (line, wh, units, allocs)

    def undo_all():
        for _, _, _, allocs in done:
            stock.release_units(allocs)

    for l in order.lines:
        if warehouses is not None:
            need = l.qty
            for w in warehouses:
                take = min(need, max(0, stock.units_available(w, l.sku)))
                if take:
                    done.append((l, w, take, stock.reserve_units(w, l.sku, take)))
                    need -= take
            if need:
                undo_all()
                raise CommandError("short of %s at all warehouses: need %s, available %s"
                                   % (l.sku, q(l.sku, l.qty), q(l.sku, l.qty - need)))
            continue
        avail = max(0, stock.units_available(wh, l.sku))
        if not partial and avail < l.qty:
            undo_all()
            raise CommandError("short of %s at %s: need %s, available %s"
                               % (l.sku, wh, q(l.sku, l.qty), q(l.sku, avail)))
        n = min(l.qty, avail)
        if n:
            done.append((l, wh, n, stock.reserve_units(wh, l.sku, n)))
    if not done:
        raise CommandError("nothing available for %s at %s" % (order.id, wh))
    for l, w, n, allocs in done:
        l.reserve(w, n, allocs)
    if warehouses is not None:
        used = {w for _, w, _, _ in done}
        order.warehouses = [w for w in warehouses if w in used]
    else:
        order.warehouses = [wh]
    order.warehouse = order.warehouses[0]
    order.status = CONFIRMED
    order.confirmed = today
    order.confirm_seq = seq


def fill(order, line, qty, stock):
    """Reserve ``qty`` more for a backordered line, at the order's warehouse."""
    assert 0 < qty <= line.backorder
    line.reserve(order.warehouse, qty, stock.reserve_units(order.warehouse, line.sku, qty))


def reserved_warehouses(order):
    """Warehouses with stock reserved for the order, in its order of preference."""
    return [w for w in order.warehouses if any(l.reserved_at.get(w) for l in order.lines)]


def ship(order, stock, today, wh):
    """Send everything reserved at ``wh``. Returns [(line, qty, allocation)]."""
    order.require(*OPEN_STATUSES)
    sent = [(l, l.reserved_at.get(wh, 0), [a for a in l.allocs if a[0] == wh])
            for l in order.lines if l.reserved_at.get(wh)]
    if not sent:
        raise CommandError("nothing reserved on %s at %s" % (order.id, wh))
    for l, q, allocs in sent:
        stock.issue_units(allocs, "shipped %s" % order.id)
        l.shipped_at[wh] = l.shipped_at.get(wh, 0) + q
        del l.reserved_at[wh]
        l.allocs = [a for a in l.allocs if a[0] != wh]
    order.status = PART_SHIPPED if any(l.outstanding for l in order.lines) else SHIPPED
    order.shipped = today
    return sent


def cancel(order, stock, today):
    """Cancel what has not shipped. An order with shipments becomes shipped."""
    order.require(DRAFT, PENDING, APPROVED, *OPEN_STATUSES)
    for l in order.lines:
        if l.allocs:
            stock.release_units(l.allocs)
        l.reserved_at = {}
        l.allocs = []
    if any(l.shipped for l in order.lines):
        for l in order.lines:
            l.cancelled = l.qty - l.shipped
        order.status = SHIPPED
    else:
        order.status = CANCELLED
    order.cancelled = today


def submit(order, user, today):
    order.require(DRAFT)
    if not order.lines:
        raise CommandError("order %s has no lines" % order.id)
    order.status = PENDING
    order.submitted_by = user
    order.submitted = today


def approve(order, user):
    order.require(PENDING)
    if user == order.submitted_by:
        raise CommandError("%s submitted %s and may not approve it" % (user, order.id))
    order.status = APPROVED
    order.approved_by = user


def reject(order, reason):
    order.require(PENDING)
    order.status = DRAFT
    order.rejected = reason
