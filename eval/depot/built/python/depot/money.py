"""Exact money: amounts are ints holding cents."""
import re

from .errors import CommandError

_MONEY = re.compile(r"-?\d+(\.\d{1,2})?\Z")


def parse_money(text):
    """Parse ``3``, ``3.5``, ``-0.05`` into cents; anything else is an error."""
    if not _MONEY.match(text):
        raise CommandError("invalid amount %s" % text)
    neg = text.startswith("-")
    if neg:
        text = text[1:]
    whole, _, frac = text.partition(".")
    cents = int(whole) * 100 + int((frac + "00")[:2])
    return -cents if neg else cents


BASE_CURRENCY = "GBP"


def format_amount(cents, currency):
    """Money with its currency code after it, unless it is the base currency."""
    text = format_money(cents)
    return text if currency in (None, BASE_CURRENCY) else "%s %s" % (text, currency)


def format_money(cents):
    sign = "-" if cents < 0 else ""
    cents = abs(cents)
    return "%s%d.%02d" % (sign, cents // 100, cents % 100)


HALF_UP = "half-up"
HALF_EVEN = "half-even"
DOWN = "down"
ROUNDING_MODES = (HALF_UP, HALF_EVEN, DOWN)

# How calculations that round to the cent do so; set from the settings.
rounding = HALF_UP


def round_div(n, d, mode=None):
    """``n / d`` rounded to a whole number by ``mode`` (default: the setting).
    Halves round away from zero (half-up) or to even; down drops the rest."""
    mode = mode or rounding
    sign = -1 if (n < 0) != (d < 0) else 1
    n, d = abs(n), abs(d)
    q, r = divmod(n, d)
    if mode == DOWN:
        pass
    elif 2 * r > d or (2 * r == d and (mode == HALF_UP or q % 2 == 1)):
        q += 1
    return sign * q


def share_of(amount, part, whole):
    """``amount * part / whole`` rounded to the cent."""
    return round_div(amount * part, whole)


def percent_of(cents, pct):
    """``pct`` percent of ``cents``, rounded to the cent."""
    return round_div(cents * pct, 100)


def format_ratio(part, whole):
    """``part`` as a percentage of ``whole`` to one decimal, halves up: ``35.5%``."""
    if whole == 0:
        return "-"
    tenths = round_div(part * 1000, whole, HALF_UP)
    sign = "-" if tenths < 0 else ""
    tenths = abs(tenths)
    return "%s%d.%d%%" % (sign, tenths // 10, tenths % 10)
