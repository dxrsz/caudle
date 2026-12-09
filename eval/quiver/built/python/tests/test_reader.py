import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from quiver.reader import StatementReader  # noqa: E402


def read(*lines):
    r = StatementReader()
    out = []
    for line in lines:
        out.extend(s.text for s in r.add(line))
    out.extend(s.text for s in r.finish())
    return out


class ReaderTests(unittest.TestCase):
    def test_semicolons_and_comments(self):
        self.assertEqual(read('RETURN 1; RETURN "a;b" // c'), ["RETURN 1", 'RETURN "a;b"'])

    def test_brackets_continue(self):
        self.assertEqual(read("RETURN [1,", "  2] AS x"), ["RETURN [1,\n  2] AS x"])

    def test_backslash_continues(self):
        self.assertEqual(read("MATCH (n) \\", "RETURN n"), ["MATCH (n)  \nRETURN n"])

    def test_new_statement_ends_open_bracket(self):
        self.assertEqual(read("RETURN (1", "RETURN 2"), ["RETURN (1", "RETURN 2"])

    def test_locate(self):
        r = StatementReader()
        r.add("RETURN 1; RETURN [")
        (s,) = r.add("  x + 1]")
        self.assertEqual(s.locate(s.text.index("x")), (2, 3, "  x + 1]"))


if __name__ == "__main__":
    unittest.main()


class RenameTextTests(unittest.TestCase):
    def test_label_and_key_rewrites(self):
        from quiver.rename import rewrite
        q = 'MATCH (p:Person {age: 3})-[:KNOWS]->(x {age: 1}) SET p:Person WHERE p.age > x.age RETURN {age: p.age}'
        self.assertEqual(rewrite(q, "label", "Person", "Human"),
                         'MATCH (p:Human {age: 3})-[:KNOWS]->(x {age: 1}) SET p:Human WHERE p.age > x.age '
                         'RETURN {age: p.age}')
        self.assertEqual(rewrite(q, "key", "age", "years", ("label", "Person")),
                         'MATCH (p:Person {years: 3})-[:KNOWS]->(x {age: 1}) SET p:Person WHERE p.years > x.age '
                         'RETURN {age: p.years}')
        self.assertEqual(rewrite(q, "type", "KNOWS", "LIKES"), q.replace("KNOWS", "LIKES"))
