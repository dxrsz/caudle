"""Settings (``config``): named values with defaults and checks.

Some settings change how things work everywhere (rounding, date format);
those are applied to the modules that use them whenever they change, and
reset when a fresh State is made.
"""
import re

from . import money
from .domain import calendar
from .errors import CommandError


def _choice(*options):
    def check(value):
        if value not in options:
            raise CommandError("%s must be one of %s" % ("value", ", ".join(options)))
        return value
    return check


def _days(value):
    if not value.isdigit():
        raise CommandError("invalid number of days %s" % value)
    return value


def _prefix(value):
    if not re.match(r"[A-Z][A-Z0-9-]{0,5}\Z", value):
        raise CommandError("invalid prefix %s" % value)
    return value


def _money(value):
    cents = money.parse_money(value)
    if cents < 0:
        raise CommandError("negative amount")
    return money.format_money(cents)


# key -> (default, check)
DEFINITIONS = {
    "approval.threshold": ("0.00", _money),
    "late.fee": ("12.00", _money),
    "bill.tolerance": ("0.50", _money),
    "tax.inclusive": ("no", _choice("no", "yes")),
    "rounding": (money.HALF_UP, _choice(*money.ROUNDING_MODES)),
    "terms.default": ("30", _days),
    "order.prefix": ("O", _prefix),
    "invoice.prefix": ("INV-", _prefix),
    "stock.negative": ("no", _choice("no", "yes")),
    "date.format": (calendar.ISO, _choice(*calendar.DATE_FORMATS)),
}


class Settings:
    def __init__(self):
        self._values = {k: d for k, (d, _) in DEFINITIONS.items()}
        self._apply()

    def _check_key(self, key):
        if key not in DEFINITIONS:
            raise CommandError("unknown setting %s" % key)

    def get(self, key):
        self._check_key(key)
        return self._values[key]

    def set(self, key, value):
        self._check_key(key)
        try:
            value = DEFINITIONS[key][1](value)
        except CommandError:
            raise CommandError("invalid value for %s: %s" % (key, value))
        old = self._values[key]
        self._values[key] = value
        self._apply()
        return old

    def _apply(self):
        money.rounding = self._values["rounding"]
        calendar.date_format = self._values["date.format"]

    def rows(self):
        """(key, value, default) in key order."""
        return [(k, self._values[k], DEFINITIONS[k][0]) for k in sorted(DEFINITIONS)]

    # typed accessors
    @property
    def default_terms(self):
        return int(self._values["terms.default"])

    @property
    def order_prefix(self):
        return self._values["order.prefix"]

    @property
    def invoice_prefix(self):
        return self._values["invoice.prefix"]

    @property
    def approval_threshold(self):
        return money.parse_money(self._values["approval.threshold"])

    @property
    def bill_tolerance(self):
        return money.parse_money(self._values["bill.tolerance"])

    @property
    def late_fee(self):
        return money.parse_money(self._values["late.fee"])

    @property
    def tax_inclusive(self):
        return self._values["tax.inclusive"] == "yes"

    @property
    def negative_stock(self):
        return self._values["stock.negative"] == "yes"
