"""Discount codes."""
import re

from ..errors import CommandError
from ..money import format_money, percent_of

PERCENT = "percent"
AMOUNT = "amount"
_CODE = re.compile(r"[A-Z0-9-]{1,12}\Z")


def check_code(text):
    if not _CODE.match(text):
        raise CommandError("invalid discount code %s" % text)
    return text


def parse_percent(text, allow_zero=False):
    """A whole percentage, 1 to 100 (or 0 to 100)."""
    if not text.isdigit() or int(text) > 100 or (int(text) == 0 and not allow_zero):
        raise CommandError("invalid percent %s" % text)
    return int(text)


def format_percent(pct):
    return "%d%%" % pct


class Discount:
    def __init__(self, code, kind, value, minimum=None):
        self.code = code
        self.kind = kind
        self.value = value  # percent, or cents
        self.minimum = minimum  # cents, or None

    def describe_value(self):
        return format_percent(self.value) if self.kind == PERCENT else format_money(self.value)

    def amount_off(self, subtotal):
        """What this code takes off lines coming to ``subtotal``."""
        if self.minimum is not None and subtotal < self.minimum:
            return 0
        off = percent_of(subtotal, self.value) if self.kind == PERCENT else self.value
        return max(0, min(off, subtotal))


class Discounts:
    def __init__(self):
        self._by_code = {}

    def add(self, d):
        if d.code in self._by_code:
            raise CommandError("discount %s already exists" % d.code)
        self._by_code[d.code] = d

    def get(self, code):
        d = self._by_code.get(code)
        if d is None:
            raise CommandError("no discount %s" % code)
        return d

    def all(self):
        return [self._by_code[k] for k in sorted(self._by_code)]
