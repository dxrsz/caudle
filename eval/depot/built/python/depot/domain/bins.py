"""Storage bins within warehouses, what is in them, and picking order.

A bin is named aisle-bay-level, like ``A-03-2``. Pickers walk aisles in
order: A, C, E... with bays ascending, B, D, F... with bays descending.
"""
import re

from ..errors import CommandError

_BIN = re.compile(r"([A-Z])-(\d{2})-(\d)\Z")


def parse_bin(text):
    m = _BIN.match(text)
    if not m:
        raise CommandError("invalid bin %s" % text)
    return m.group(1), int(m.group(2)), int(m.group(3))


def walk_key(name):
    aisle, bay, level = parse_bin(name)
    n = ord(aisle) - ord("A")
    return (n, bay if n % 2 == 0 else -bay, level)


class Bins:
    def __init__(self):
        self._bins = {}  # wh -> set of bin names
        self._contents = {}  # (wh, sku) -> {bin: qty}

    def add(self, wh, name):
        parse_bin(name)
        bins = self._bins.setdefault(wh, set())
        if name in bins:
            raise CommandError("bin %s already exists at %s" % (name, wh))
        bins.add(name)

    def check(self, wh, name):
        if name not in self._bins.get(wh, ()):
            raise CommandError("no bin %s at %s" % (name, wh))

    def contents(self, wh, sku, on_hand):
        """{bin: qty} for ``sku`` at ``wh``, trimmed (last bins in walking
        order first) if stock has gone down without saying from where."""
        held = self._contents.setdefault((wh, sku), {})
        excess = sum(held.values()) - max(0, on_hand)
        for b in sorted(held, key=walk_key, reverse=True):
            if excess <= 0:
                break
            take = min(excess, held[b])
            held[b] -= take
            excess -= take
        for b in [b for b, q in held.items() if q <= 0]:
            del held[b]
        return held

    def put(self, wh, sku, name, qty, on_hand):
        held = self.contents(wh, sku, on_hand)
        free = on_hand - sum(held.values())
        if qty > free:
            raise CommandError("only %d of %s not in a bin" % (max(0, free), sku))
        held[name] = held.get(name, 0) + qty

    def take(self, wh, sku, name, qty):
        held = self._contents.get((wh, sku), {})
        held[name] -= qty
        if held[name] <= 0:
            del held[name]

    def skus(self, wh):
        return sorted(s for (w, s), held in self._contents.items() if w == wh and held)

    def rename_sku(self, old, new):
        self._contents = {(w, new if s == old else s): held
                          for (w, s), held in self._contents.items()}
