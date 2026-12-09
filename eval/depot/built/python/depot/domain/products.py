"""The product catalogue."""
import datetime

from .. import quantities
from .timeline import Timeline
from ..errors import CommandError


UNITS = ("each", "box", "kg", "m")


def check_unit(text):
    if text not in UNITS:
        raise CommandError("invalid unit %s" % text)
    return text


class Product:
    def __init__(self, sku, name, price, created=None):
        self.sku = sku
        self.name = name
        self.price = price  # as at the business date; see ``prices``
        self.prices = Timeline(created or datetime.date.min, price)
        self.category = None
        self.unit = "each"
        self.tax_class = None
        self.cost = 0  # average unit cost of stock held
        self.pack = 1  # units in a case; 1 means not sold in cases
        self.components = []  # [(sku, qty)] when the product is a kit
        self.weight = 0  # grams
        self.size = (0, 0, 0)  # length, width, height in mm
        self.leadtime = 0  # days to get more from the supplier
        self.supplier = None  # supplier id
        self.reorder = 0  # reorder point: stock.low when available falls below

    @property
    def is_kit(self):
        return bool(self.components)


class Catalogue:
    def __init__(self):
        self._products = {}

    def get(self, sku):
        p = self._products.get(sku)
        if p is None:
            raise CommandError("no product %s" % sku)
        return p

    def exists(self, sku):
        return sku in self._products

    def add(self, product):
        if product.sku in self._products:
            raise CommandError("product %s already exists" % product.sku)
        self._products[product.sku] = product

    def remove(self, sku):
        self.get(sku)
        del self._products[sku]

    def all(self):
        return [self._products[k] for k in sorted(self._products)]

    def qty_text(self, sku, qty):
        """A quantity of ``sku`` as it is shown: in cases where it has a pack."""
        p = self._products.get(sku)
        return quantities.format(qty, p.pack if p else 1)

    def parse_qty(self, sku, text, signed=False):
        return quantities.parse(text, self.get(sku).pack, signed, sku)

    def parts(self, sku):
        """Base products (not kits) making one ``sku``: [(sku, qty)]."""
        p = self._products.get(sku)
        if p is None or not p.is_kit:
            return [(sku, 1)]
        out = {}
        for c, q in p.components:
            for base, n in self.parts(c):
                out[base] = out.get(base, 0) + q * n
        return list(out.items())

    def contains(self, kit_sku, sku):
        """True if ``kit_sku`` is or contains ``sku``, through any kits."""
        if kit_sku == sku:
            return True
        p = self._products.get(kit_sku)
        return any(self.contains(c, sku) for c, _ in (p.components if p else []))

    def cost_of(self, sku):
        """Average unit cost; for a kit, the cost of its components."""
        p = self.get(sku)
        if p.is_kit:
            return sum(self.cost_of(c) * q for c, q in p.components)
        return p.cost

    def kits(self):
        return [p for p in self.all() if p.is_kit]

    def refresh_prices(self, today):
        """Bring every product's current price up to ``today``."""
        for p in self._products.values():
            p.price = p.prices.on(today)

    def in_category(self, codes):
        return [p for p in self.all() if p.category in codes]

    def rename_sku(self, old, new):
        p = self._products.pop(old)
        p.sku = new
        self._products[new] = p
        for other in self._products.values():
            other.components = [(new if c == old else c, q) for c, q in other.components]
