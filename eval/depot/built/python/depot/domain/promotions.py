"""Automatic promotions: "buy N get M free" on a product, and "spend X get P%"
on an order. Each may be limited to a date range (the order's date counts)."""
import re

from ..errors import CommandError
from ..money import format_money, percent_of

BUY = "buy"
SPEND = "spend"
_NAME = re.compile(r"[a-z0-9][a-z0-9_-]*\Z")


def check_name(text):
    if not _NAME.match(text):
        raise CommandError("invalid promotion name %s" % text)
    return text


class Promotion:
    def __init__(self, name, kind, start=None, end=None):
        self.name = name
        self.kind = kind
        self.start = start
        self.end = end
        # buy: sku, buy, free;  spend: minimum, percent
        self.sku = None
        self.buy = self.free = 0
        self.minimum = self.percent = 0

    def active(self, date):
        return ((self.start is None or date >= self.start)
                and (self.end is None or date <= self.end))

    def free_units(self, qty):
        """Units free in a line of ``qty``: M in every N+M."""
        return (qty // (self.buy + self.free)) * self.free

    def line_value(self, line):
        """What this promotion takes off an order line (0 if it does not apply)."""
        if self.kind != BUY or line.sku != self.sku:
            return 0
        return min(self.free_units(line.qty) * line.price, line.amount)

    def order_value(self, subtotal):
        if self.kind != SPEND or subtotal < self.minimum:
            return 0
        return percent_of(subtotal, self.percent)

    def describe(self):
        if self.kind == BUY:
            return "buy %d %s get %d free" % (self.buy, self.sku, self.free)
        return "spend %s get %d%% off" % (format_money(self.minimum), self.percent)


class Promotions:
    def __init__(self):
        self._by_name = {}

    def add(self, promo):
        if promo.name in self._by_name:
            raise CommandError("promotion %s already exists" % promo.name)
        self._by_name[promo.name] = promo

    def remove(self, name):
        if name not in self._by_name:
            raise CommandError("no promotion %s" % name)
        del self._by_name[name]

    def all(self):
        return [self._by_name[k] for k in sorted(self._by_name)]

    def active(self, date, kind):
        return [p for p in self.all() if p.kind == kind and p.active(date)]

    def best_for_line(self, line, date):
        """(promotion, value) worth most on ``line``, or (None, 0)."""
        best, value = None, 0
        for p in self.active(date, BUY):
            v = p.line_value(line)
            if v > value:
                best, value = p, v
        return best, value

    def best_for_order(self, subtotal, date):
        best, value = None, 0
        for p in self.active(date, SPEND):
            v = p.order_value(subtotal)
            if v > value:
                best, value = p, v
        return best, value

    def rename_sku(self, old, new):
        for p in self._by_name.values():
            if p.sku == old:
                p.sku = new
