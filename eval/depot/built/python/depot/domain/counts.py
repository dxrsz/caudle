"""Stock counts (stocktakes) at a warehouse."""
from ..errors import CommandError


class Count:
    def __init__(self, wh, expected):
        self.wh = wh
        self.expected = expected  # sku -> qty believed on hand at the start
        self.counted = {}  # sku -> qty found

    def skus(self):
        return sorted(set(self.expected) | set(self.counted))


class Counts:
    def __init__(self):
        self._open = {}  # wh -> Count

    def start(self, wh, expected):
        if wh in self._open:
            raise CommandError("a count is already open at %s" % wh)
        self._open[wh] = Count(wh, expected)
        return self._open[wh]

    def get(self, wh):
        c = self._open.get(wh)
        if c is None:
            raise CommandError("no count open at %s" % wh)
        return c

    def check_free(self, wh):
        """Raise if a count is open at ``wh`` (its stock cannot change)."""
        if wh in self._open:
            raise CommandError("count in progress at %s" % wh)

    def close(self, wh):
        self.get(wh)
        del self._open[wh]

    def rename_sku(self, old, new):
        for c in self._open.values():
            for d in (c.expected, c.counted):
                if old in d:
                    d[new] = d.pop(old)
