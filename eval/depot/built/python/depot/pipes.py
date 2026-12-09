"""Output filters after a command: ``| csv``, ``| count``, ``| first N``.

They change how tables print; other lines print as they are.
"""
from . import csvio, table
from .errors import CommandError


def split(line):
    """(command text, filter words or None): the filter follows the last
    ``|`` outside double quotes."""
    in_quote = False
    bar = -1
    for i, c in enumerate(line):
        if c == '"':
            in_quote = not in_quote
        elif c == "|" and not in_quote:
            bar = i
    if bar < 0:
        return line, None
    return line[:bar], line[bar + 1:].split()


def parse(words):
    """A filter: ("csv",), ("count",) or ("first", n)."""
    if words == ["csv"]:
        return ("csv",)
    if words == ["count"]:
        return ("count",)
    if len(words) == 2 and words[0] == "first" and words[1].isdigit():
        return ("first", int(words[1]))
    raise CommandError("unknown output filter %s" % " ".join(words))


def render(pipe, columns, rows):
    """The lines a table prints as under ``pipe`` (None: as a table)."""
    if pipe is None:
        return table.render(columns, rows)
    if pipe[0] == "count":
        return [str(len(rows))]
    if pipe[0] == "first":
        return table.render(columns, rows[:pipe[1]])
    header = [c.header.lower().replace(" ", "_") for c in columns]
    return [csvio.format_row(header)] + [csvio.format_row([str(v) for v in r]) for r in rows]
