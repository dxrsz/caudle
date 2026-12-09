"""Carriers and their delivery rates by zone and weight."""
import re

from ..errors import CommandError

_CODE = re.compile(r"[A-Z0-9-]{1,12}\Z")
_ZONE = re.compile(r"[a-z][a-z0-9-]*\Z")


def check_code(text):
    if not _CODE.match(text):
        raise CommandError("invalid carrier code %s" % text)
    return text


def check_zone(text):
    if not _ZONE.match(text):
        raise CommandError("invalid zone %s" % text)
    return text


class Carrier:
    def __init__(self, code, name):
        self.code = code
        self.name = name
        self.rates = {}  # zone -> {up to grams: price}

    def price(self, zone, grams):
        """Price of the lightest band in ``zone`` taking ``grams``, or None."""
        bands = sorted(self.rates.get(zone, {}).items())
        for upto, price in bands:
            if grams <= upto:
                return price
        return None


class Carriers:
    def __init__(self):
        self._by_code = {}

    def add(self, c):
        if c.code in self._by_code:
            raise CommandError("carrier %s already exists" % c.code)
        self._by_code[c.code] = c

    def get(self, code):
        c = self._by_code.get(code)
        if c is None:
            raise CommandError("no carrier %s" % code)
        return c

    def all(self):
        return [self._by_code[k] for k in sorted(self._by_code)]
