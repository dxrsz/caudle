#!/usr/bin/env python3
"""Check every error message raised in the code has a catalogued code.

Finds CommandError("...") literals and the few errors printed directly,
fills in their changing parts, and reports any that only match the
fallback "unclassified error" entry.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
from depot import error_codes  # noqa: E402

LITERAL = re.compile(r'(?:CommandError|self\.error)\(\s*"((?:[^"\\]|\\.)*)"')
# Generic messages whose wording is filled in by the caller; their concrete
# forms are listed in EXTRA instead.
GENERIC = {"cannot %s %s", "invalid %s %s", "empty %s", "%s must be one of %s",
           "%s %s is %s"}
# Messages built from a variable part, listed by hand.
EXTRA = ["empty reference", "empty note", "empty name", "empty reason", "empty memo", "empty recipient",
         "invalid days 0", "invalid terms x", "invalid weight x", "invalid size x",
         "invalid reorder point x", "invalid lead time x", "invalid number x",
         "invalid quantity 0", "invalid change 0", "cannot find x", "cannot summarize x",
         "cannot export x", "else without a block", "if without end",
         "template without end", "define without end", "data not ended with ."]


def main():
    bad = 0
    for dirpath, _, files in os.walk(os.path.join(ROOT, "depot")):
        for f in files:
            if not f.endswith(".py") or f == "error_codes.py":
                continue
            text = open(os.path.join(dirpath, f)).read()
            for m in LITERAL.finditer(text):
                if m.group(1) in GENERIC:
                    continue
                msg = m.group(1).replace("%%", "\x00").replace("%s", "X").replace("%d", "1")
                msg = msg.replace("\x00", "%")
                if error_codes.code_for(msg) is error_codes.FALLBACK:
                    print("%s: unclassified: %s" % (f, m.group(1)))
                    bad += 1
    for msg in EXTRA:
        if error_codes.code_for(msg) is error_codes.FALLBACK:
            print("unclassified: %s" % msg)
            bad += 1
    print("ok" if not bad else "%d unclassified" % bad)


main()
