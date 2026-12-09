"""Parsing and checking of command arguments shared by many commands."""
import re

from .errors import CommandError
from .money import parse_money

_SKU = re.compile(r"[A-Z0-9-]{1,12}\Z")
_WAREHOUSE = re.compile(r"[A-Z]{2,6}\Z")
_QTY = re.compile(r"\d+\Z")
_CHANGE = re.compile(r"[+-]?\d+\Z")


def sku(text):
    if not _SKU.match(text):
        raise CommandError("invalid SKU %s" % text)
    return text


def name(text, what="name"):
    if not text.strip():
        raise CommandError("empty %s" % what)
    return text


def price(text):
    cents = parse_money(text)
    if cents < 0:
        raise CommandError("negative price %s" % text)
    return cents


def warehouse_code(text):
    if not _WAREHOUSE.match(text):
        raise CommandError("invalid warehouse code %s" % text)
    return text


def quantity(text):
    """A whole number greater than zero."""
    if not _QTY.match(text) or int(text) == 0:
        raise CommandError("invalid quantity %s" % text)
    return int(text)


def change(text):
    """A non-zero whole number, optionally signed."""
    if not _CHANGE.match(text) or int(text) == 0:
        raise CommandError("invalid change %s" % text)
    return int(text)


def count(text, what="number"):
    """A whole number zero or more."""
    if not _QTY.match(text):
        raise CommandError("invalid %s %s" % (what, text))
    return int(text)


def parse_yes_no(text):
    if text not in ("yes", "no"):
        raise CommandError("expected yes or no, not %s" % text)
    return text == "yes"


def yes_no(flag):
    return "yes" if flag else "no"


def positive_money(text):
    cents = parse_money(text)
    if cents <= 0:
        raise CommandError("invalid amount %s" % text)
    return cents


_LOT = re.compile(r"[A-Za-z0-9-]{1,20}\Z")


def lot(text):
    if not _LOT.match(text):
        raise CommandError("invalid lot %s" % text)
    return text
