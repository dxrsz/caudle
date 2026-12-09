"""The ``summarize`` command: grouping records and aggregating fields."""
import re

from . import expr, finder, table
from .errors import CommandError

USAGE = "summarize WHAT by FIELD[,FIELD] AGGREGATE,... [where EXPRESSION]"
_AGG = re.compile(r"(sum|avg|min|max)\(([a-z_]+)\)\Z")


class Aggregate:
    def __init__(self, text, kind):
        self.header = text
        if text == "count":
            self.fn, self.field = "count", None
            return
        m = _AGG.match(text)
        if not m:
            raise CommandError("invalid aggregate %s" % text)
        self.fn, self.field = m.group(1), kind.field(m.group(2))

    @property
    def numeric(self):
        return self.fn in ("count", "sum", "avg") or self.field.numeric

    def apply(self, records):
        if self.fn == "count":
            return len(records)
        values = [self.field.get(r) for r in records]
        if self.fn in ("min", "max"):
            pick = min if self.fn == "min" else max
            return pick(values, key=expr.sort_key)
        money = any(isinstance(v, expr.Money) for v in values)
        for v in values:
            if isinstance(v, bool) or not isinstance(v, (int, expr.Money)):
                raise CommandError("cannot %s %s" % (self.fn, self.field.name))
        total = sum(v.cents if isinstance(v, expr.Money) else v for v in values)
        if self.fn == "sum":
            return expr.Money(total) if money else total
        n = len(values)
        if money:
            return expr.Money(expr._round_div(total, n))
        q = abs(total) // n
        return q if total >= 0 else -q


def _split(text):
    """(kind, group fields, aggregates, where text or None)."""
    where = None
    m = re.search(r'\swhere\s', text)
    # 'where' outside quotes: there are no quotes before it in this syntax.
    if m and '"' not in text[:m.start()]:
        text, where = text[:m.start()], text[m.end():].strip()
        if not where:
            raise CommandError("usage: " + USAGE)
    words = text.split()
    if len(words) < 4 or words[1] != "by":
        raise CommandError("usage: " + USAGE)
    return words[0], words[2], "".join(words[3:]), where


def run(app, text):
    kind_word, group_text, agg_text, where = _split(text)
    kind = finder.get_kind(app, kind_word, "summarize")
    groups = [kind.field(name) for name in group_text.split(",")]
    aggs = [Aggregate(a, kind) for a in agg_text.split(",")]
    records = finder.select(app, kind, where)

    buckets = {}
    for r in records:
        key = tuple(f.get(r) for f in groups)
        buckets.setdefault(key, []).append(r)
    rows = []
    for key in sorted(buckets, key=lambda k: tuple(expr.sort_key(v) for v in k)):
        rows.append([expr.to_text(v) for v in key]
                    + [expr.to_text(a.apply(buckets[key])) for a in aggs])
    if rows:
        rows.append(["TOTAL"] + [""] * (len(groups) - 1)
                    + [expr.to_text(a.apply(records)) for a in aggs])
    cols = [table.number(f.name) if f.numeric else table.text(f.name) for f in groups]
    cols += [table.number(a.header) if a.numeric else table.text(a.header) for a in aggs]
    return cols, rows
