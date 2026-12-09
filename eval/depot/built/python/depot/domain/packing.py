"""Cartons, and packing an order's items into them."""
import re

from ..errors import CommandError

_CODE = re.compile(r"[A-Z0-9-]{1,12}\Z")


def fits(item_size, box_size):
    """Each of the item's sorted sizes fits the box's sorted sizes."""
    return all(a <= b for a, b in zip(sorted(item_size), sorted(box_size)))


def volume(size):
    l, w, h = size
    return l * w * h


class Carton:
    def __init__(self, code, size, max_grams):
        self.code = code
        self.size = size
        self.max_grams = max_grams

    @property
    def volume(self):
        return volume(self.size)

    def can_hold(self, size, grams):
        return fits(size, self.size) and grams <= self.max_grams


class Cartons:
    def __init__(self):
        self._by_code = {}

    def add(self, code, size, max_grams):
        if not _CODE.match(code):
            raise CommandError("invalid carton code %s" % code)
        if code in self._by_code:
            raise CommandError("carton %s already exists" % code)
        self._by_code[code] = Carton(code, size, max_grams)

    def all(self):
        return [self._by_code[k] for k in sorted(self._by_code)]


class Packed:
    """A carton in use."""

    def __init__(self, no, carton):
        self.no = no
        self.carton = carton
        self.volume = 0
        self.grams = 0
        self.contents = {}  # sku -> qty, in the order first packed

    def has_room(self, size, grams):
        return (fits(size, self.carton.size)
                and self.volume + volume(size) <= self.carton.volume
                and self.grams + grams <= self.carton.max_grams)

    def put(self, sku, size, grams):
        self.volume += volume(size)
        self.grams += grams
        self.contents[sku] = self.contents.get(sku, 0) + 1

    @property
    def percent_full(self):
        return self.volume * 100 // self.carton.volume if self.carton.volume else 0


def pack(items, cartons):
    """Pack ``items`` [(sku, size, grams, qty)] into ``cartons``: largest
    volume first (then heaviest, then SKU); each unit into the first carton
    started with room, else a new carton, the smallest that can hold it."""
    units = []
    for sku, size, grams, qty in items:
        units += [(sku, size, grams)] * qty
    units.sort(key=lambda u: (-volume(u[1]), -u[2], u[0]))
    by_volume = sorted(cartons, key=lambda c: (c.volume, c.code))
    packed = []
    for sku, size, grams in units:
        box = next((p for p in packed if p.has_room(size, grams)), None)
        if box is None:
            carton = next((c for c in by_volume if c.can_hold(size, grams)), None)
            if carton is None:
                raise CommandError("%s fits no carton" % sku)
            box = Packed(len(packed) + 1, carton)
            packed.append(box)
        box.put(sku, size, grams)
    return packed
