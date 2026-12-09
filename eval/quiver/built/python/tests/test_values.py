import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from quiver.values import format_value, equals, compare  # noqa: E402
from quiver.session import Session  # noqa: E402


def q(*lines):
    s = Session()
    out = []
    for line in lines:
        out.extend(s.feed(line))
    return out


class FormatTests(unittest.TestCase):
    def test_floats(self):
        self.assertEqual(format_value(2.0), "2.0")
        self.assertEqual(format_value(1 / 3), "0.333333")
        self.assertEqual(format_value(-0.0), "0.0")
        self.assertEqual(format_value(float("inf")), "Infinity")

    def test_strings_and_collections(self):
        self.assertEqual(format_value('a"b'), '"a\\"b"')
        self.assertEqual(format_value([1, "a", None]), '[1, "a", null]')
        self.assertEqual(format_value({"n": 1, "name": "Ann"}), '{n: 1, name: "Ann"}')


class SemanticsTests(unittest.TestCase):
    def test_equality(self):
        self.assertIs(equals(1, 1.0), True)
        self.assertIs(equals(None, None), None)
        self.assertIs(equals([1, None], [2, None]), False)
        self.assertIs(equals("1", 1), False)

    def test_compare(self):
        self.assertEqual(compare(1, 2.5), -1)
        self.assertIsNone(compare(1, "a"))

    def test_integer_overflow_and_division(self):
        self.assertEqual(q("RETURN 9223372036854775807 + 1")[0], "error: integer overflow at column 28")
        self.assertEqual(q("RETURN -7 % 3 AS r")[2], "-1")
        self.assertEqual(q("RETURN 1.0 / 0 AS r")[2], "Infinity")


if __name__ == "__main__":
    unittest.main()
