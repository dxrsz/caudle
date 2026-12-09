"""Dates and durations.

A date is a ``datetime.date``. A duration is an ordinary map with any of the
keys years, months, weeks and days (whole numbers), so the result of
``duration.between`` can itself be added to a date.
"""

import calendar
import datetime
import re

from .errors import QueryError

DEFAULT_TODAY = datetime.date(2025, 1, 1)

_DATE_TEXT = re.compile(r"^(\d{4})-(\d{2})-(\d{2})$")

DURATION_KEYS = ("years", "months", "weeks", "days")


def parse_date(text):
    from .values import format_string
    m = _DATE_TEXT.match(text.strip())
    if m:
        try:
            return datetime.date(int(m.group(1)), int(m.group(2)), int(m.group(3)))
        except ValueError:
            pass
    raise QueryError("invalid date %s" % format_string(text))


def date_from_map(m):
    from .values import format_value
    for k in m:
        if k not in ("year", "month", "day"):
            raise QueryError("invalid date component %s" % k)
    try:
        values = [m.get("year"), m.get("month", 1), m.get("day", 1)]
        if any(type(v) is not int for v in values):
            raise ValueError
        return datetime.date(*values)
    except ValueError:
        raise QueryError("invalid date %s" % format_value(m))


def format_date(d):
    return "%04d-%02d-%02d" % (d.year, d.month, d.day)


def date_property(d, key):
    if key == "year":
        return d.year
    if key == "month":
        return d.month
    if key == "day":
        return d.day
    if key == "weekday":
        return d.isoweekday()
    if key == "week":
        return d.isocalendar()[1]
    if key == "dayOfYear":
        return d.timetuple().tm_yday
    raise QueryError("a Date has no property %s" % key)


def check_duration(m):
    """Validates a duration map; returns it with only the duration keys."""
    from .values import type_name
    if type(m) is not dict:
        raise QueryError("duration expected a Map, not %s" % type_name(m))
    for k, v in m.items():
        if k not in DURATION_KEYS:
            raise QueryError("invalid duration component %s" % k)
        if type(v) is not int:
            raise QueryError("duration component %s must be an Integer, not %s" % (k, type_name(v)))
    return dict(m)


def add_months(d, months):
    total = d.year * 12 + (d.month - 1) + months
    year, month = divmod(total, 12)
    month += 1
    if not 1 <= year <= 9999:
        raise QueryError("date out of range")
    day = min(d.day, calendar.monthrange(year, month)[1])
    return datetime.date(year, month, day)


def add_duration(d, dur, sign=1):
    """Adds (sign 1) or subtracts (sign -1) a duration: months and years first, then weeks and days."""
    dur = check_duration(dur)
    months = dur.get("years", 0) * 12 + dur.get("months", 0)
    days = dur.get("weeks", 0) * 7 + dur.get("days", 0)
    d = add_months(d, sign * months)
    try:
        return d + datetime.timedelta(days=sign * days)
    except OverflowError:
        raise QueryError("date out of range")


def between(a, b):
    """{years, months, days} such that a + that duration is b."""
    if b < a:
        r = between(b, a)
        return {k: -v for k, v in r.items()}
    months = (b.year - a.year) * 12 + (b.month - a.month)
    if add_months(a, months) > b:
        months -= 1
    days = (b - add_months(a, months)).days
    return {"years": months // 12, "months": months % 12, "days": days}
