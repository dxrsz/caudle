"""Parses the inline data of LOAD CSV."""

from .errors import QueryError


def parse_line(text, number):
    """Splits one line into values: text, or None for an empty unquoted value."""
    values = []
    i = 0
    n = len(text)
    while True:
        if i < n and text[i] == '"':
            i += 1
            buf = []
            while True:
                if i >= n:
                    raise QueryError("line %d: unterminated quote" % number)
                c = text[i]
                if c == '"':
                    if i + 1 < n and text[i + 1] == '"':
                        buf.append('"')
                        i += 2
                        continue
                    i += 1
                    break
                buf.append(c)
                i += 1
            if i < n and text[i] != ",":
                raise QueryError("line %d: unexpected text after a quoted value" % number)
            values.append("".join(buf))
        else:
            j = text.find(",", i)
            if j < 0:
                j = n
            field = text[i:j]
            values.append(field if field != "" else None)
            i = j
        if i >= n:
            return values
        i += 1  # the comma


def parse(lines, headers):
    """Returns the rows: maps (with headers) or lists, all with the same width."""
    rows = []
    width = None
    names = None
    for number, line in enumerate(lines, 1):
        values = parse_line(line, number)
        if width is None:
            width = len(values)
            if headers:
                names = [v if v is not None else "" for v in values]
                continue
        elif len(values) != width:
            raise QueryError("line %d: expected %d value%s, found %d"
                             % (number, width, "" if width == 1 else "s", len(values)))
        rows.append(dict(zip(names, values)) if headers else values)
    return rows
