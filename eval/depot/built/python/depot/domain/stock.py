"""Stock on hand per warehouse and product, held in lots.

Each (warehouse, SKU) holds a list of lots. A lot has a name (None for stock
received without one), an optional expiry date, a quantity on hand and a
quantity reserved for confirmed orders. Stock past its expiry date is not
available. Orders reserve from lots that expire soonest first; lots with no
expiry, then stock in no lot, come last.

Reservations are returned as allocations: lists of (lot name, qty). The
``*_units`` methods work in units of a product that may be a kit, made of
parts (``self.parts``); their allocations are lists of (sku, lot, qty).
"""
from ..errors import CommandError


class Movement:
    def __init__(self, wh, sku, change, reason, lot=None):
        self.wh = wh
        self.sku = sku
        self.change = change
        self.reason = reason
        self.lot = lot


class Lot:
    def __init__(self, name, expires):
        self.name = name
        self.expires = expires
        self.on_hand = 0
        self.reserved = 0

    @property
    def free(self):
        return self.on_hand - self.reserved

    def expired(self, today):
        return self.expires is not None and today > self.expires

    def fefo_key(self):
        """Soonest expiry first; then lots without expiry; then no lot."""
        if self.name is None:
            return (2, "", None)
        if self.expires is None:
            return (1, self.name, None)
        return (0, self.expires.isoformat(), self.name)


def merge(allocs):
    """Combine allocations [(key..., qty)] into one list, by key, in first order."""
    out = {}
    for a in allocs:
        out[a[:-1]] = out.get(a[:-1], 0) + a[-1]
    return [k + (q,) for k, q in out.items() if q]


class Stock:
    def __init__(self):
        self._lots = {}  # (wh, sku) -> [Lot]
        self.movements = []
        self.trace = []  # (lot, order id, customer id, sku, qty, date) shipped
        self.transit = {}  # sku -> qty sent between warehouses, not yet arrived
        self.qty_text = lambda sku, qty: str(qty)  # how quantities show in errors
        self.today = None  # callable giving the business date; set by State
        self.parts = lambda sku: [(sku, 1)]  # kit components; set by State
        self.watch = None  # called (wh, sku, available before, after) on a fall

    # ------------------------------------------------------------ lookups

    def _lots_for(self, wh, sku):
        return self._lots.get((wh, sku), [])

    def lot(self, wh, sku, name):
        for l in self._lots_for(wh, sku):
            if l.name == name:
                return l
        return None

    def _usable(self, wh, sku):
        """Lots that can be reserved or taken, in FEFO order."""
        today = self.today()
        return sorted((l for l in self._lots_for(wh, sku) if not l.expired(today)),
                      key=Lot.fefo_key)

    def on_hand(self, wh, sku):
        return sum(l.on_hand for l in self._lots_for(wh, sku))

    def reserved(self, wh, sku):
        return sum(l.reserved for l in self._lots_for(wh, sku))

    def available(self, wh, sku):
        return sum(max(0, l.free) for l in self._usable(wh, sku))

    def total(self, sku):
        """All of ``sku`` owned: on hand anywhere, and in transit."""
        return (sum(l.on_hand for (w, s), lots in self._lots.items() if s == sku for l in lots)
                + self.transit.get(sku, 0))

    def known_lot(self, name):
        return any(l.name == name for lots in self._lots.values() for l in lots)

    # ------------------------------------------------------------ changes

    def check_change(self, wh, sku, change, lot=None):
        """Raise unless ``change`` can be made (taking only free stock)."""
        if change >= 0:
            return
        if lot is not None:
            l = self.lot(wh, sku, lot)
            if l is None:
                raise CommandError("no lot %s of %s at %s" % (lot, sku, wh))
            if l.free + change < 0:
                raise CommandError("only %s in lot %s" % (self.qty_text(sku, l.free), lot))
            return
        if self.available(wh, sku) + change < 0:
            if self.reserved(wh, sku) or self.available(wh, sku) != self.on_hand(wh, sku):
                raise CommandError("only %s available" % self.qty_text(sku, self.available(wh, sku)))
            raise CommandError("only %s on hand" % self.qty_text(sku, self.on_hand(wh, sku)))

    def _get_or_make(self, wh, sku, name, expires):
        l = self.lot(wh, sku, name)
        if l is None:
            l = Lot(name, expires)
            self._lots.setdefault((wh, sku), []).append(l)
        elif expires is not None and l.expires != expires:
            raise CommandError("lot %s expires %s" % (name, l.expires.isoformat()))
        return l

    def check_lot(self, wh, sku, name, expires):
        """Raise if stock cannot be added to lot ``name`` with ``expires``."""
        l = self.lot(wh, sku, name)
        if l is not None and expires is not None and l.expires != expires:
            raise CommandError("lot %s expires %s" % (name, l.expires.isoformat()))

    def _watched(self, wh, sku, before):
        if self.watch is not None:
            after = self.available(wh, sku)
            if after < before:
                self.watch(wh, sku, before, after)

    def change(self, wh, sku, change, reason, lot=None, expires=None, allow_negative=False):
        before = self.available(wh, sku)
        result = self._change(wh, sku, change, reason, lot, expires, allow_negative)
        self._watched(wh, sku, before)
        return result

    def _change(self, wh, sku, change, reason, lot=None, expires=None, allow_negative=False):
        """Add stock (to ``lot``, or no lot) or take free stock away (from
        ``lot``, or else no-lot stock first, then latest-expiring lots).
        Raises, changing nothing, if there is not enough, unless
        ``allow_negative``, when what free stock cannot cover comes off the
        lot (or no-lot stock), taking it below zero. Returns the allocation
        taken or added."""
        if not allow_negative:
            self.check_change(wh, sku, change, lot)
        if change >= 0:
            l = self._get_or_make(wh, sku, lot, expires)
            l.on_hand += change
            self.movements.append(Movement(wh, sku, change, reason, lot))
            return [(lot, change)]
        if lot is not None:
            take = [(self._get_or_make(wh, sku, lot, None), -change)]
        else:
            take = []
            need = -change
            for l in reversed(self._usable(wh, sku)):
                q = min(need, max(0, l.free))
                if q:
                    take.append((l, q))
                    need -= q
            if need:  # only when allowed to go negative
                take.append((self._get_or_make(wh, sku, None, None), need))
        for l, q in take:
            l.on_hand -= q
            self.movements.append(Movement(wh, sku, -q, reason, l.name))
        return [(l.name, q) for l, q in take]

    def move(self, src, dst, sku, qty):
        """Move free stock, soonest-expiring first, keeping its lots."""
        self.check_change(src, sku, -qty)
        before = self.available(src, sku)
        self._move(src, dst, sku, qty)
        self._watched(src, sku, before)

    def send(self, wh, sku, qty, reason):
        """Take free stock out for a transfer, soonest-expiring first; it is
        then in transit. Returns [(lot, expires, qty)] taken."""
        self.check_change(wh, sku, -qty)
        before = self.available(wh, sku)
        taken = []
        need = qty
        for l in self._usable(wh, sku):
            q = min(need, max(0, l.free))
            if q:
                l.on_hand -= q
                self.movements.append(Movement(wh, sku, -q, reason, l.name))
                taken.append((l.name, l.expires, q))
                need -= q
            if not need:
                break
        self.transit[sku] = self.transit.get(sku, 0) + qty
        self._watched(wh, sku, before)
        return taken

    def arrive(self, wh, sku, lots, reason):
        """Book stock in transit into ``wh``: ``lots`` is [(lot, expires, qty)]."""
        for name, expires, q in lots:
            self._get_or_make(wh, sku, name, expires).on_hand += q
            self.movements.append(Movement(wh, sku, q, reason, name))
            self.transit[sku] -= q
            if not self.transit[sku]:
                del self.transit[sku]

    def _move(self, src, dst, sku, qty):
        need = qty
        for l in self._usable(src, sku):
            q = min(need, max(0, l.free))
            if not q:
                continue
            l.on_hand -= q
            self.movements.append(Movement(src, sku, -q, "move to %s" % dst, l.name))
            d = self._get_or_make(dst, sku, l.name, l.expires)
            d.on_hand += q
            self.movements.append(Movement(dst, sku, q, "move from %s" % src, l.name))
            need -= q
            if not need:
                break

    def reserve(self, wh, sku, qty):
        """Reserve up to ``qty`` of free stock, FEFO; returns the allocation."""
        before = self.available(wh, sku)
        allocs = self._reserve(wh, sku, qty)
        self._watched(wh, sku, before)
        return allocs

    def _reserve(self, wh, sku, qty):
        allocs = []
        need = qty
        for l in self._usable(wh, sku):
            q = min(need, max(0, l.free))
            if q:
                l.reserved += q
                allocs.append((l.name, q))
                need -= q
            if not need:
                break
        return allocs

    def release(self, wh, sku, allocs):
        for name, q in allocs:
            l = self.lot(wh, sku, name)
            assert l is not None and l.reserved >= q
            l.reserved -= q

    def issue(self, wh, sku, allocs, reason):
        """Take reserved stock out of the warehouse."""
        self.release(wh, sku, allocs)
        for name, q in allocs:
            self.lot(wh, sku, name).on_hand -= q
            self.movements.append(Movement(wh, sku, -q, reason, name))

    # ------------------------------------------------------------ units (kits)

    def units_available(self, wh, sku):
        """How many of ``sku`` (made from its parts) could be reserved."""
        return min(self.available(wh, s) // q for s, q in self.parts(sku))

    def reserve_units(self, wh, sku, n):
        """Reserve ``n`` of ``sku`` (its parts, for a kit) at ``wh``; returns
        the allocation [(wh, sku, lot, qty)]."""
        allocs = []
        for s, q in self.parts(sku):
            allocs += [(wh, s, lot, k) for lot, k in self.reserve(wh, s, n * q)]
        return allocs

    def _grouped(self, allocs):
        grouped = {}
        for w, s, lot, k in allocs:
            grouped.setdefault((w, s), []).append((lot, k))
        return grouped.items()

    def release_units(self, allocs):
        for (w, s), lots in self._grouped(allocs):
            self.release(w, s, lots)

    def issue_units(self, allocs, reason):
        for (w, s), lots in self._grouped(allocs):
            self.issue(w, s, lots, reason)

    # ------------------------------------------------------------ listings

    def lines(self, wh=None):
        """(wh, sku, on hand, reserved, available) for stock on hand,
        in warehouse then SKU order."""
        out = []
        for (w, s) in sorted(self._lots):
            if wh is not None and w != wh:
                continue
            q = self.on_hand(w, s)
            if q != 0:  # below zero only when negative stock is allowed
                out.append((w, s, q, self.reserved(w, s), self.available(w, s)))
        return out

    def lots(self, wh=None):
        """(wh, sku, Lot) for lots with stock, in warehouse, SKU, FEFO order."""
        out = []
        for (w, s) in sorted(self._lots):
            if wh is not None and w != wh:
                continue
            for l in sorted(self._lots[(w, s)], key=Lot.fefo_key):
                if l.on_hand != 0:
                    out.append((w, s, l))
        return out

    def rename_sku(self, old, new):
        if old in self.transit:
            self.transit[new] = self.transit.pop(old)
        self._lots = {(w, new if s == old else s): lots for (w, s), lots in self._lots.items()}
        for m in self.movements:
            if m.sku == old:
                m.sku = new
        self.trace = [(lot, o, c, new if s == old else s, n, d)
                      for lot, o, c, s, n, d in self.trace]

    def rename_customer(self, old, new):
        self.trace = [(lot, o, new if c == old else c, s, n, d)
                      for lot, o, c, s, n, d in self.trace]
