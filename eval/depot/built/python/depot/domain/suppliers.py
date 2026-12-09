"""Suppliers."""
from ..errors import CommandError


class Supplier:
    def __init__(self, id, name):
        self.id = id
        self.name = name


class Suppliers:
    def __init__(self):
        self._by_id = {}
        self._next = 1

    def add(self, name):
        s = Supplier("S%03d" % self._next, name)
        self._next += 1
        self._by_id[s.id] = s
        return s

    def get(self, id):
        s = self._by_id.get(id)
        if s is None:
            raise CommandError("no supplier %s" % id)
        return s

    def all(self):
        return sorted(self._by_id.values(), key=lambda s: int(s.id[1:]))
