"""Tax classes."""
import re

from ..errors import CommandError

_CODE = re.compile(r"[a-z]+\Z")


def check_code(text):
    if not _CODE.match(text):
        raise CommandError("invalid tax class %s" % text)
    return text


class TaxClass:
    def __init__(self, code, rate):
        self.code = code
        self.rate = rate  # whole percent


class TaxClasses:
    def __init__(self):
        self._by_code = {}

    def add(self, tc):
        if tc.code in self._by_code:
            raise CommandError("tax class %s already exists" % tc.code)
        self._by_code[tc.code] = tc

    def get(self, code):
        tc = self._by_code.get(code)
        if tc is None:
            raise CommandError("no tax class %s" % code)
        return tc

    def find(self, code):
        return self._by_code.get(code)

    def all(self):
        return [self._by_code[k] for k in sorted(self._by_code)]
