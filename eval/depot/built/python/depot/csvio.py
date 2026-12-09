"""Reading and writing CSV text."""
import csv

from .errors import CommandError


def format_value(text):
    """Quote a value if it has a comma, a quote, or leading/trailing space."""
    if "," in text or '"' in text or text != text.strip() or "\n" in text:
        return '"%s"' % text.replace('"', '""')
    return text


def format_row(values):
    return ",".join(format_value(v) for v in values)


def parse(lines):
    """Rows (lists of strings) from CSV lines."""
    try:
        return [row for row in csv.reader(lines, strict=True)]
    except csv.Error as e:
        raise CommandError("bad CSV: %s" % e)
