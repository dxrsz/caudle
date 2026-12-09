"""The business date."""
import datetime
import re

from ..errors import CommandError

_DAYS = ("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
_DATE = re.compile(r"\d{4}-\d{2}-\d{2}\Z")


def parse_date(text):
    if not _DATE.match(text):
        raise CommandError("invalid date %s" % text)
    try:
        return datetime.date(int(text[:4]), int(text[5:7]), int(text[8:]))
    except ValueError:
        raise CommandError("invalid date %s" % text)


ISO = "iso"
UK = "uk"
DATE_FORMATS = (ISO, UK)
date_format = ISO  # how dates are printed; set from the settings


def format_date(d):
    if date_format == UK:
        return "%02d/%02d/%04d" % (d.day, d.month, d.year)
    return d.isoformat()


def format_day(d):
    """``2025-01-01 Wed``"""
    return "%s %s" % (format_date(d), _DAYS[d.weekday()])


MONTHS = ("January", "February", "March", "April", "May", "June", "July",
          "August", "September", "October", "November", "December")
_MONTH = re.compile(r"(\d{4})-(0[1-9]|1[0-2])\Z")


def parse_month(text):
    """``YYYY-MM`` -> (year, month)."""
    m = _MONTH.match(text)
    if not m:
        raise CommandError("invalid month %s" % text)
    return int(m.group(1)), int(m.group(2))


class Clock:
    """The business date, and the working-day calendar."""

    def __init__(self):
        self.listeners = []  # called with the new date whenever it changes
        self._today = datetime.date(2025, 1, 1)
        self.holidays = {}  # date -> name

    @property
    def today(self):
        return self._today

    @today.setter
    def today(self, d):
        if d != self._today:
            self._today = d
            for listen in self.listeners:
                listen(d)

    def add_holiday(self, d, name):
        if d in self.holidays:
            raise CommandError("%s is already a holiday" % format_date(d))
        self.holidays[d] = name

    def is_working(self, d):
        return d.weekday() < 5 and d not in self.holidays

    def next_working(self, d):
        """``d`` if it is a working day, else the next one."""
        while not self.is_working(d):
            d += datetime.timedelta(days=1)
        return d

    def add_working(self, d, n):
        """The date ``n`` working days after ``d``."""
        while n > 0:
            d += datetime.timedelta(days=1)
            if self.is_working(d):
                n -= 1
        return d

    def working_days(self, start, end):
        """Working days after ``start`` up to and including ``end``."""
        if end < start:
            return -self.working_days(end, start)
        n, d = 0, start
        while d < end:
            d += datetime.timedelta(days=1)
            if self.is_working(d):
                n += 1
        return n

    def month_lines(self, year, month):
        """A month as a title, day names, and a grid of 3-character columns
        with a ``*`` after days that are not working days."""
        first = datetime.date(year, month, 1)
        lines = ["%s %d" % (MONTHS[month - 1], year),
                 " ".join(day[:2] for day in _DAYS)]
        cells = ["   "] * first.weekday()
        d = first
        while d.month == month:
            cells.append("%2d%s" % (d.day, " " if self.is_working(d) else "*"))
            d += datetime.timedelta(days=1)
        for i in range(0, len(cells), 7):
            lines.append("".join(cells[i:i + 7]).rstrip())
        return lines

    def set(self, d):
        if d < self.today:
            raise CommandError("date cannot move backwards")
        self.today = d

    def advance(self, days):
        self.set(self.today + datetime.timedelta(days=days))
