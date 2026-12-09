"""Currencies and exchange rates.

The books are kept in the base currency. A rate says how much base currency
one unit of another is worth, from a date on; rates are held as whole
ten-thousandths (0.8500 -> 8500).
"""
import re

from ..errors import CommandError
from ..money import round_div

BASE = "GBP"
ONE = 10000  # the rate of the base currency
_CODE = re.compile(r"[A-Z]{3}\Z")
_RATE = re.compile(r"\d+(\.\d{1,4})?\Z")


def check_code(text):
    if not _CODE.match(text):
        raise CommandError("invalid currency %s" % text)
    return text


def parse_rate(text):
    if not _RATE.match(text):
        raise CommandError("invalid rate %s" % text)
    whole, _, frac = text.partition(".")
    rate = int(whole) * ONE + int((frac + "0000")[:4])
    if rate <= 0:
        raise CommandError("invalid rate %s" % text)
    return rate


def format_rate(rate):
    return "%d.%04d" % (rate // ONE, rate % ONE)


def _round_div(n, d):
    return round_div(n, d)


def to_base(cents, rate):
    """Foreign cents worth how many base cents at ``rate``, halves up."""
    return _round_div(cents * rate, ONE)


def from_base(cents, rate):
    """Base cents in foreign cents at ``rate``, halves up."""
    return _round_div(cents * ONE, rate)


class Currencies:
    def __init__(self):
        self._rates = {BASE: []}  # code -> [(since date, rate)] in date order

    def add(self, code):
        if code in self._rates:
            raise CommandError("currency %s already exists" % code)
        self._rates[code] = []

    def check(self, code):
        if code not in self._rates:
            raise CommandError("no currency %s" % code)
        return code

    def set_rate(self, code, rate, since):
        self.check(code)
        if code == BASE:
            raise CommandError("%s is the base currency" % BASE)
        rates = [r for r in self._rates[code] if r[0] != since] + [(since, rate)]
        self._rates[code] = sorted(rates)

    def rate_on(self, code, date):
        """The rate in force on ``date``; raises if there is none."""
        if code == BASE:
            return ONE
        found = None
        for since, rate in self.check(code) and self._rates[code]:
            if since <= date:
                found = rate
        if found is None:
            raise CommandError("no rate for %s on %s" % (code, date.isoformat()))
        return found

    def current(self, code, date):
        """(rate, since) in force on ``date``, or (None, None)."""
        if code == BASE:
            return ONE, None
        found = (None, None)
        for since, rate in self._rates[code]:
            if since <= date:
                found = (rate, since)
        return found

    def codes(self):
        return sorted(self._rates)
