"""Values that change over time: a list of (from date, value)."""


class Timeline:
    def __init__(self, start, value):
        self.changes = [(start, value)]

    def set(self, since, value):
        """``value`` from ``since`` on (replacing a change on that date)."""
        self.changes = sorted([c for c in self.changes if c[0] != since] + [(since, value)],
                              key=lambda c: c[0])

    def on(self, date):
        """The value in force on ``date`` (the first value before any change)."""
        value = self.changes[0][1]
        for since, v in self.changes:
            if since <= date:
                value = v
        return value

    def periods(self):
        """(value, from, to or None) for each change, in date order."""
        out = []
        for i, (since, v) in enumerate(self.changes):
            end = None
            if i + 1 < len(self.changes):
                import datetime
                end = self.changes[i + 1][0] - datetime.timedelta(days=1)
            out.append((v, since, end))
        return out

    def changes_between(self, start, end):
        """(date, old value, new value) for changes after ``start`` up to ``end``."""
        out = []
        for i, (since, v) in enumerate(self.changes):
            if start < since <= end:
                old = self.changes[i - 1][1] if i else None
                out.append((since, old, v))
        return out
