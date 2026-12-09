"""Customers."""
from ..errors import CommandError


class Customer:
    def __init__(self, id, name, city, since):
        self.id = id
        self.since = since
        self.name = name
        self.city = city
        self.tier = "retail"
        self.exempt = False  # from tax
        self.terms = 30  # days to pay
        self.limit = 0  # credit limit in cents; 0 means none
        self.hold = False
        self.zone = "local"  # for delivery rates
        self.currency = "GBP"  # of their orders, invoices and payments
        self.rep = None  # sales rep id
        self.place = None  # place code, for routes


class Customers:
    def __init__(self):
        self._by_id = {}
        self._next = 1

    def new_id(self):
        return "C%03d" % self._next

    def add(self, name, city, since):
        c = Customer(self.new_id(), name, city, since)
        self._next += 1
        self._by_id[c.id] = c
        return c

    def get(self, id):
        c = self._by_id.get(id)
        if c is None:
            raise CommandError("no customer %s" % id)
        return c

    def remove(self, id):
        self.get(id)
        del self._by_id[id]

    def all(self):
        return sorted(self._by_id.values(), key=lambda c: int(c.id[1:]))
