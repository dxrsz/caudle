"""Rendering lists as aligned text tables. Every list Depot prints uses this."""

LEFT = "left"
RIGHT = "right"


class Column:
    def __init__(self, header, align=LEFT):
        self.header = header.upper()
        self.align = align


def text(header):
    return Column(header, LEFT)


def number(header):
    """A right-aligned column, for quantities and money."""
    return Column(header, RIGHT)


def render(columns, rows):
    """Return the lines of a table; ``(none)`` when there are no rows."""
    if not rows:
        return ["(none)"]
    cells = [[c.header for c in columns]] + [[str(v) for v in r] for r in rows]
    widths = [max(len(row[i]) for row in cells) for i in range(len(columns))]

    def line(row):
        parts = []
        for col, w, v in zip(columns, widths, row):
            parts.append(v.rjust(w) if col.align == RIGHT else v.ljust(w))
        return "  ".join(parts).rstrip()

    out = [line(cells[0]), "  ".join("-" * w for w in widths)]
    out.extend(line(r) for r in cells[1:])
    return out
