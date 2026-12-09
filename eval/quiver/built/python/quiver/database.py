"""A database: several named graphs, the stored queries they share, and the
undo journal that makes statements and transactions cover all of them."""

import copy

from .errors import QueryError
from .graph import Graph, Journal
from .security import Security

MAIN = "main"


class Database:
    def __init__(self):
        self.journal = Journal()
        self.stored_queries = {}
        self.graphs = {MAIN: self._new_graph()}
        self.current = MAIN
        self.security = Security()

    def _new_graph(self):
        return Graph(self.journal, self.stored_queries)

    @property
    def graph(self):
        """The graph in use."""
        return self.graphs[self.current]

    def get(self, name):
        if name not in self.graphs:
            raise QueryError("unknown graph " + name)
        return self.graphs[name]

    # ------------------------------------------------------------ statements and transactions

    def begin(self):
        self.journal.begin()
        for g in self.graphs.values():
            g.start_statement()

    def commit(self):
        """Ends the statement; returns its undo actions."""
        actions = self.journal.commit()
        for g in self.graphs.values():
            g.end_statement()
        return actions

    def rollback(self):
        self.journal.rollback()
        self._after_undo()

    @property
    def in_transaction(self):
        return self.journal.in_transaction

    def begin_transaction(self):
        self.journal.begin_transaction()

    def commit_transaction(self):
        return self.journal.commit_transaction()

    def undo(self, actions):
        """Runs undo actions gathered earlier (UNDO)."""
        for action in reversed(actions):
            action()
        self._after_undo()

    def rollback_transaction(self):
        self.journal.rollback_transaction()
        self._after_undo()

    def _after_undo(self):
        for g in self.graphs.values():
            g.end_statement()
        if self.current not in self.graphs:
            self.current = MAIN

    # ------------------------------------------------------------ graphs

    def _replace_graphs(self, graphs):
        old = self.graphs
        self.graphs = graphs

        def undo():
            self.graphs = old
        self.journal.record(undo)

    def create_graph(self, name):
        if name in self.graphs:
            raise QueryError("graph %s already exists" % name)
        graphs = dict(self.graphs)
        graphs[name] = self._new_graph()
        self._replace_graphs(graphs)

    def drop_graph(self, name):
        self.get(name)
        if name == MAIN:
            raise QueryError("graph main cannot be dropped")
        if name == self.current:
            raise QueryError("graph %s is in use" % name)
        graphs = dict(self.graphs)
        del graphs[name]
        self._replace_graphs(graphs)

    def copy_graph(self, source, target):
        copied = self._copy(self.get(source))
        graphs = dict(self.graphs)
        graphs[target] = copied
        self._replace_graphs(graphs)

    def use(self, name):
        self.get(name)
        self.current = name

    def _copy(self, graph):
        """A deep copy of one graph that still shares the journal and stored queries."""
        memo = {id(self.journal): self.journal, id(self.stored_queries): self.stored_queries}
        return copy.deepcopy(graph, memo)

    def change_security(self, change):
        """Applies change(security), recording how to undo it."""
        old = copy.deepcopy(self.security)
        change(self.security)

        def undo():
            self.security = old
        self.journal.record(undo)

    # ------------------------------------------------------------ checkpoints

    def snapshot(self):
        """A detached copy of every graph and the stored queries."""
        memo = {id(self.journal): self.journal}
        graphs, queries = copy.deepcopy((self.graphs, self.stored_queries), memo)
        return Snapshot(graphs, queries, self.current)

    def restore(self, snap):
        """Puts every graph and the stored queries back as in snap.

        Node and relationship numbers already handed out stay used.
        """
        memo = {id(self.journal): self.journal}
        graphs, queries = copy.deepcopy((snap.graphs, snap.stored_queries), memo)
        for name, g in graphs.items():
            g.journal = self.journal
            g.stored_queries = queries
            now = self.graphs.get(name)
            if now is not None:
                g.next_node_id = max(g.next_node_id, now.next_node_id)
                g.next_rel_id = max(g.next_rel_id, now.next_rel_id)
        self.graphs = graphs
        self.stored_queries.clear()
        self.stored_queries.update(queries)
        for g in self.graphs.values():
            g.stored_queries = self.stored_queries
        if self.current not in self.graphs:
            self.current = MAIN


class Snapshot:
    def __init__(self, graphs, stored_queries, current):
        self.graphs = graphs
        self.stored_queries = stored_queries
        self.current = current

    @property
    def graph(self):
        return self.graphs[self.current]
