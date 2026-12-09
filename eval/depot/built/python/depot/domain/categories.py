"""Product categories, arranged as a tree."""
import re

from ..errors import CommandError

_CODE = re.compile(r"[a-z]+\Z")


def check_code(text):
    if not _CODE.match(text):
        raise CommandError("invalid category code %s" % text)
    return text


class Category:
    def __init__(self, code, name, parent=None):
        self.code = code
        self.name = name
        self.parent = parent


class Categories:
    def __init__(self):
        self._by_code = {}

    def add(self, cat):
        if cat.code in self._by_code:
            raise CommandError("category %s already exists" % cat.code)
        self._by_code[cat.code] = cat

    def get(self, code):
        c = self._by_code.get(code)
        if c is None:
            raise CommandError("no category %s" % code)
        return c

    def children(self, code):
        return sorted((c for c in self._by_code.values() if c.parent == code),
                      key=lambda c: c.code)

    def remove(self, code):
        self.get(code)
        if self.children(code):
            raise CommandError("category %s has sub-categories" % code)
        del self._by_code[code]

    def walk(self, code=None, depth=0):
        """(depth, category) for every category below ``code``, depth first."""
        for c in self.children(code):
            yield depth, c
            yield from self.walk(c.code, depth + 1)

    def subtree(self, code):
        """The set of codes for ``code`` and everything inside it."""
        self.get(code)
        return {code} | {c.code for _, c in self.walk(code)}
