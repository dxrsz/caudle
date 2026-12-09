import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from quiver.session import Session  # noqa: E402


def run(*lines):
    s = Session()
    out = []
    for line in lines:
        out.extend(s.feed(line))
    return out


class RollbackTests(unittest.TestCase):
    def test_failed_statement_changes_nothing(self):
        out = run('CREATE (:P {name: "a"})',
                  'CREATE INDEX ON :P(name)',
                  'MATCH (p:P) SET p.name = "b" CREATE (:P {name: "c"}) RETURN 1 / 0',
                  'MATCH (p:P {name: "a"}) RETURN count(*) AS n',
                  'SHOW INDEXES',
                  'CREATE (x) RETURN x')
        self.assertEqual(out[2], "error: division by zero at column 63")
        self.assertEqual(out[7], "1")
        self.assertEqual(out[10], '"P"    "name"          1  "value"')
        self.assertEqual(out[-2], "(n2)")

    def test_index_follows_label_changes(self):
        out = run('CREATE (:P {k: 1}), (:Q {k: 1})',
                  'CREATE INDEX ON :P(k)',
                  'MATCH (q:Q) SET q:P',
                  'MATCH (p:P {k: 1}) RETURN count(*) AS n',
                  'MATCH (p:P) REMOVE p:P',
                  'MATCH (p:P {k: 1}) RETURN count(*) AS n')
        self.assertEqual(out[5], "2")
        self.assertEqual(out[-1], "0")


if __name__ == "__main__":
    unittest.main()
