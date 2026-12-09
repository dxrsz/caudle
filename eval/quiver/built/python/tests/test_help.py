"""HELP must cover everything the product offers."""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from quiver import functions, help, procedures  # noqa: E402
from quiver.parser import CLAUSE_WORDS  # noqa: E402
from quiver.reader import STATEMENT_WORDS  # noqa: E402


class HelpCoverageTests(unittest.TestCase):
    def test_every_function_is_described(self):
        described = {name.lower() for name, _, _, _ in help.FUNCTIONS}
        offered = set(functions.SCALARS) | set(functions.AGGREGATES) | set(functions.CONTEXT_FUNCTIONS) \
            | functions.SPECIAL | {"all", "any", "none", "single", "reduce", "shortestpath", "allshortestpaths"}
        self.assertEqual(sorted(offered - described), [])

    def test_every_procedure_is_described(self):
        names = {e.name for e in help.ENTRIES}
        self.assertEqual(sorted(p for p in procedures.PROCEDURES if p not in {n.lower() for n in names}), [])

    def test_every_statement_word_is_described(self):
        firsts = {e.name.split()[0].upper() for e in help.ENTRIES}
        missing = [w for w in (CLAUSE_WORDS | STATEMENT_WORDS) if w not in firsts and w != "OPTIONAL"]
        self.assertEqual(sorted(missing), [])

    def test_every_entry_describes_itself(self):
        for e in help.ENTRIES:
            self.assertEqual(help.describe(e.name)[0], e.form)


if __name__ == "__main__":
    unittest.main()
