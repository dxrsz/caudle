"""Runs every ticket example and compares with its expected output.

Expected output comes from examples/NN.out when the ticket supplied one,
otherwise from tests/golden/NN.out (output reviewed by hand when the
ticket was closed).
"""

import glob
import io
import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)

from quiver.session import Session  # noqa: E402


def run_script(text):
    session = Session()
    out = []
    for line in text.split("\n"):
        out.extend(session.feed(line))
    out.extend(session.close())
    return "".join(s + "\n" for s in out)


class ExampleTests(unittest.TestCase):
    pass


def _make(inp, expected_path):
    def test(self):
        with open(inp, encoding="utf-8") as f:
            got = run_script(f.read())
        with open(expected_path, encoding="utf-8") as f:
            want = f.read()
        self.assertEqual(want, got)
    return test


for inp in sorted(glob.glob(os.path.join(ROOT, "examples", "*.in"))):
    n = os.path.basename(inp)[:-3]
    for candidate in (os.path.join(ROOT, "examples", n + ".out"), os.path.join(HERE, "golden", n + ".out")):
        if os.path.exists(candidate):
            setattr(ExampleTests, "test_example_" + n, _make(inp, candidate))
            break

if __name__ == "__main__":
    unittest.main()
