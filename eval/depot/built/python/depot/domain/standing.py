"""Standing orders: an order for a customer that repeats every N days."""
import datetime

from ..errors import CommandError


class StandingOrder:
    def __init__(self, id, customer_id, warehouse, every, items, next_date):
        self.id = id
        self.customer_id = customer_id
        self.warehouse = warehouse
        self.every = every
        self.items = items  # [(sku, qty)]
        self.next = next_date

    def advance(self):
        self.next += datetime.timedelta(days=self.every)


class StandingOrders:
    def __init__(self):
        self._by_id = {}
        self._next = 1

    def add(self, customer_id, warehouse, every, items, today):
        s = StandingOrder("SO-%03d" % self._next, customer_id, warehouse, every, items,
                          today + datetime.timedelta(days=every))
        self._next += 1
        self._by_id[s.id] = s
        return s

    def stop(self, id):
        if id not in self._by_id:
            raise CommandError("no standing order %s" % id)
        del self._by_id[id]

    def all(self):
        return [self._by_id[k] for k in sorted(self._by_id)]

    def due_on(self, date):
        return [s for s in self.all() if s.next == date]

    def rename_sku(self, old, new):
        for s in self._by_id.values():
            s.items = [(new if sku == old else sku, q) for sku, q in s.items]

    def rename_customer(self, old, new):
        for s in self._by_id.values():
            if s.customer_id == old:
                s.customer_id = new
