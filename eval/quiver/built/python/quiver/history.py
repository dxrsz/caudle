"""The history of changes, for HISTORY, UNDO and REDO.

Each entry is one statement that changed the database, or one committed
transaction. It keeps the undo actions the journal gathered for it, and
what is needed to run its statements again for REDO.
"""

import re

from .output import Stats

STATEMENT_WIDTH = 50


class Recorded:
    """One statement as it ran: text, LOAD CSV data, parameters, today, graph, effect."""

    def __init__(self, text, data, params, today, graph, stats):
        self.text = re.sub(r"\s*\n\s*", " ", text)
        self.source = text
        self.data = data
        self.params = dict(params)
        self.today = today
        self.graph = graph
        self.stats = stats


class Entry:
    def __init__(self, statements, actions):
        self.statements = statements
        self.actions = actions

    @property
    def text(self):
        return "; ".join(s.text for s in self.statements)

    @property
    def graphs(self):
        return {s.graph for s in self.statements}

    @property
    def effect(self):
        total = Stats()
        for s in self.statements:
            for field, _, _, _ in Stats.ORDER:
                setattr(total, field, getattr(total, field) + getattr(s.stats, field))
        return total.summary()


class History:
    def __init__(self):
        self.entries = []
        self.undone = []    # entries that REDO can put back, most recent last

    def add(self, entry, keep_redo=False):
        self.entries.append(entry)
        if not keep_redo:
            self.undone = []

    def forget(self, graph=None):
        """Drops what touched a graph (every graph when graph is None)."""
        if graph is None:
            self.entries = []
            self.undone = []
        else:
            self.entries = [e for e in self.entries if graph not in e.graphs]
            self.undone = [e for e in self.undone if graph not in e.graphs]

    def rows(self, last=None):
        numbered = list(enumerate(self.entries, 1))
        if last is not None:
            numbered = numbered[len(numbered) - last:] if last else []
        return [[no, cut(e.text), e.effect] for no, e in numbered]


def cut(text, width=STATEMENT_WIDTH):
    return text if len(text) <= width else text[:width] + "..."
