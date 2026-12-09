"""Quantities of products sold in packs (cases): ``3cs``, ``2cs+5``, ``5``.

Stock is always kept in single units; packs only change how quantities are
typed and shown.
"""
import re

from .errors import CommandError

_QTY = re.compile(r"([+-]?)(?:(\d+)cs(?:\+(\d+))?|(\d+))\Z")


def parse(text, pack, signed=False, sku="product"):
    """Units in ``text``. Unsigned quantities must be above zero; signed ones
    (changes) must not be zero."""
    m = _QTY.match(text)
    what = "change" if signed else "quantity"
    if not m or (m.group(1) and not signed):
        raise CommandError("invalid %s %s" % (what, text))
    if m.group(2) is not None:
        if pack <= 1:
            raise CommandError("%s is not sold in cases" % sku)
        units = int(m.group(2)) * pack + int(m.group(3) or 0)
    else:
        units = int(m.group(4))
    if units == 0:
        raise CommandError("invalid %s %s" % (what, text))
    return -units if m.group(1) == "-" else units


def format(qty, pack):
    """``2cs+5``, ``3cs`` or ``5`` (just units when under a case)."""
    if pack <= 1 or abs(qty) < pack:
        return str(qty)
    sign = "-" if qty < 0 else ""
    cases, units = divmod(abs(qty), pack)
    return "%s%dcs" % (sign, cases) + ("+%d" % units if units else "")
