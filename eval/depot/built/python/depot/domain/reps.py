"""Sales reps and the commission plan."""
from ..errors import CommandError
from ..money import round_div


class Rep:
    def __init__(self, id, name):
        self.id = id
        self.name = name


class Reps:
    def __init__(self):
        self._by_id = {}
        self._next = 1
        self.plan = []  # [(up to cents or None for the rest, percent)]

    def add(self, name):
        r = Rep("R%02d" % self._next, name)
        self._next += 1
        self._by_id[r.id] = r
        return r

    def get(self, id):
        r = self._by_id.get(id)
        if r is None:
            raise CommandError("no rep %s" % id)
        return r

    def all(self):
        return [self._by_id[k] for k in sorted(self._by_id)]

    def commission(self, sales):
        """Commission on ``sales`` cents: each slice at its own percentage."""
        if sales <= 0:
            return 0
        total = 0  # in cents * percent
        lower = 0
        for upto, pct in self.plan:
            top = sales if upto is None else min(sales, upto)
            if top > lower:
                total += (top - lower) * pct
            if upto is None or sales <= upto:
                break
            lower = upto
        return round_div(total, 100)
