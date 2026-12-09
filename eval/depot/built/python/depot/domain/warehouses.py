"""Warehouses."""
from ..errors import CommandError


class Warehouse:
    def __init__(self, code, name):
        self.code = code
        self.name = name
        self.place = None  # place code, for routes


class Warehouses:
    def __init__(self):
        self._by_code = {}

    def add(self, wh):
        if wh.code in self._by_code:
            raise CommandError("warehouse %s already exists" % wh.code)
        self._by_code[wh.code] = wh

    def get(self, code):
        w = self._by_code.get(code)
        if w is None:
            raise CommandError("no warehouse %s" % code)
        return w

    def all(self):
        return [self._by_code[k] for k in sorted(self._by_code)]
