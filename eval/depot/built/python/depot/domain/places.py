"""Places, the roads between them, and shortest routes."""
import heapq
import re

from ..errors import CommandError

_CODE = re.compile(r"[A-Z]{2,6}\Z")


def check_code(text):
    if not _CODE.match(text):
        raise CommandError("invalid place code %s" % text)
    return text


class Place:
    def __init__(self, code, name):
        self.code = code
        self.name = name


class Places:
    def __init__(self):
        self._by_code = {}
        self._roads = {}  # (a, b) with a < b -> km
        self._named = {}  # (a, b) with a < b -> (a, b) as first given

    def add(self, place):
        if place.code in self._by_code:
            raise CommandError("place %s already exists" % place.code)
        self._by_code[place.code] = place

    def get(self, code):
        p = self._by_code.get(code)
        if p is None:
            raise CommandError("no place %s" % code)
        return p

    def all(self):
        return [self._by_code[k] for k in sorted(self._by_code)]

    def add_road(self, a, b, km):
        self.get(a)
        self.get(b)
        if a == b:
            raise CommandError("a road needs two places")
        key = tuple(sorted((a, b)))
        self._roads[key] = km
        self._named.setdefault(key, (a, b))

    def roads(self):
        """(from, to, km) as first given, in that order."""
        return sorted(self._named[k] + (km,) for k, km in self._roads.items())

    def _neighbours(self, code):
        for (a, b), km in self._roads.items():
            if a == code:
                yield b, km
            elif b == code:
                yield a, km

    def route(self, start, end):
        """(places, km) of the shortest route: fewest places on a tie, then
        the earliest alphabetically place by place. Raises if there is none."""
        self.get(start)
        self.get(end)
        best = {}
        queue = [(0, 1, (start,))]
        while queue:
            km, n, path = heapq.heappop(queue)
            here = path[-1]
            if here == end:
                return list(path), km
            if here in best:
                continue
            best[here] = (km, n, path)
            for nxt, d in sorted(self._neighbours(here)):
                if nxt not in best:
                    heapq.heappush(queue, (km + d, n + 1, path + (nxt,)))
        raise CommandError("no route from %s to %s" % (start, end))
