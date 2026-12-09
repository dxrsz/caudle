"""The in-memory graph store.

Every change goes through a Graph method that records how to undo it, so a
statement that fails part way can be rolled back completely. The store
keeps a label index (always) and property indexes (on request) up to date
through the same methods.
"""

from .errors import QueryError


class Node:
    __slots__ = ("id", "labels", "properties", "out_rels", "in_rels", "deleted")

    def __init__(self, id, labels, properties):
        self.id = id
        self.labels = set(labels)
        self.properties = dict(properties)
        self.out_rels = {}   # rel id -> Relationship, in creation order
        self.in_rels = {}
        self.deleted = False

    def __repr__(self):
        return "Node(n%d)" % self.id


class Relationship:
    __slots__ = ("id", "type", "start", "end", "properties", "deleted")

    def __init__(self, id, type, start, end, properties):
        self.id = id
        self.type = type
        self.start = start
        self.end = end
        self.properties = dict(properties)
        self.deleted = False

    def other(self, node):
        return self.end if self.start is node else self.start

    def __repr__(self):
        return "Rel(e%d)" % self.id


class Path:
    """An alternating sequence of nodes and relationships, starting and ending with a node."""
    __slots__ = ("nodes", "relationships")

    def __init__(self, nodes, relationships):
        self.nodes = list(nodes)
        self.relationships = list(relationships)

    def __repr__(self):
        return "Path(%r, %r)" % (self.nodes, self.relationships)


def _key(value):
    """values.distinct_key, imported on first use (values imports this module)."""
    global _key
    from .values import distinct_key
    _key = distinct_key
    return distinct_key(value)


class PropertyIndex:
    """Nodes with ``label`` grouped by the value of property ``key``."""

    def __init__(self, label, key):
        self.label = label
        self.key = key
        self.entries = {}    # value key -> {node id: node}
        self.size = 0

    def covers(self, node):
        return self.label in node.labels and self.key in node.properties

    def add(self, node):
        bucket = self.entries.setdefault(_key(node.properties[self.key]), {})
        bucket[node.id] = node
        self.size += 1

    def remove(self, node):
        k = _key(node.properties[self.key])
        bucket = self.entries[k]
        del bucket[node.id]
        if not bucket:
            del self.entries[k]
        self.size -= 1

    def lookup(self, value):
        """Candidate nodes whose property may equal value, in creation order."""
        bucket = self.entries.get(_key(value), {})
        return [bucket[i] for i in sorted(bucket)]


class Constraint:
    """A rule every node with ``label`` must keep.

    kind is "unique" or "exists" (on property key), "type" (key must hold a
    value of type ``detail``) or "check" (``expr``, a condition over the
    variable ``var`` written as ``detail``, must not be false).
    """

    def __init__(self, label, key, kind, detail=None, var=None, expr=None):
        self.label = label
        self.key = key
        self.kind = kind
        self.detail = detail
        self.var = var
        self.expr = expr
        if kind == "check":
            from . import ast
            keys = sorted({n.key for n in ast.walk(expr) if isinstance(n, ast.Property)
                           and isinstance(n.subject, ast.Variable) and n.subject.name == var})
            self.key = keys[0] if len(keys) == 1 else None

    @property
    def ident(self):
        if self.kind == "check":
            return (self.label, "check", self.var, repr(self.expr))
        return (self.label, self.kind, self.key, self.detail)

    def describe(self):
        if self.kind == "check":
            return "check :%s(%s)" % (self.label, self.detail)
        if self.kind == "type":
            return "type :%s(%s) IS %s" % (self.label, self.key, self.detail)
        return "%s :%s(%s)" % (self.kind, self.label, self.key)

    KIND_ORDER = {"unique": 0, "exists": 1, "type": 2, "check": 3}

    def sort_key(self):
        return (self.label, self.key or "", self.KIND_ORDER[self.kind], self.detail or "")


TYPE_CHECKS = {
    "INTEGER": lambda v: type(v) is int,
    "FLOAT": lambda v: type(v) is float,
    "NUMBER": lambda v: type(v) in (int, float),
    "STRING": lambda v: type(v) is str,
    "BOOLEAN": lambda v: type(v) is bool,
    "DATE": lambda v: type(v).__name__ == "date",
    "LIST": lambda v: type(v) is list,
}


class Journal:
    """Undo actions: those of the statement being run, and of the open transaction.

    A statement runs between begin() and commit()/rollback(). An explicit
    transaction gathers the undo actions of the statements committed in it so
    that they can all be undone together.
    """

    def __init__(self):
        self.statement = None
        self.transaction = None

    def record(self, action):
        if self.statement is not None:
            self.statement.append(action)

    def begin(self):
        self.statement = []

    def commit(self):
        """Ends the statement; returns its undo actions."""
        actions = self.statement or []
        if self.transaction is not None:
            self.transaction.extend(actions)
        self.statement = None
        return actions

    def rollback(self):
        undo, self.statement = self.statement or [], None
        for action in reversed(undo):
            action()

    @property
    def in_transaction(self):
        return self.transaction is not None

    def begin_transaction(self):
        if self.transaction is not None:
            raise QueryError("a transaction is already open")
        self.transaction = []

    def commit_transaction(self):
        """Ends the transaction; returns its undo actions."""
        if self.transaction is None:
            raise QueryError("no transaction is open")
        actions, self.transaction = self.transaction, None
        return actions

    def rollback_transaction(self):
        if self.transaction is None:
            raise QueryError("no transaction is open")
        undo, self.transaction = self.transaction, None
        for action in reversed(undo):
            action()


class TextIndex:
    """The words of a text property of nodes with ``label``: runs of letters
    and digits, lower-cased."""

    def __init__(self, label, key):
        self.label = label
        self.key = key
        self.words = {}      # node id -> list of words
        self.nodes = {}      # node id -> node

    @property
    def size(self):
        return len(self.words)

    def covers(self, node):
        return self.label in node.labels and type(node.properties.get(self.key)) is str

    def add(self, node):
        self.words[node.id] = words_of(node.properties[self.key])
        self.nodes[node.id] = node

    def remove(self, node):
        del self.words[node.id]
        del self.nodes[node.id]


def words_of(text):
    import re
    return [w.lower() for w in re.findall(r"[^\W_]+", text)]


class Graph:
    def __init__(self, journal=None, stored_queries=None):
        self.nodes = {}          # id -> Node, in creation order
        self.relationships = {}  # id -> Relationship, in creation order
        self.by_label = {}       # label -> {id: Node}
        self.indexes = {}        # (label, key) -> PropertyIndex
        self.text_indexes = {}   # (label, key) -> TextIndex
        self.constraints = {}    # (label, key, kind) -> Constraint
        self.constraint_indexes = set()   # (label, key) of indexes a unique constraint created
        self._touched = {}       # id -> Node created or changed in this transaction
        self._cause_of = {}      # id -> statement offset of what last changed that node
        self.cause = None        # statement offset of the change being made (set by the executor)
        self.stored_queries = {} if stored_queries is None else stored_queries
                                 # name -> procedures.StoredQuery (shared by a database's graphs)
        self.triggers = {}       # name -> ast.CreateTrigger, in creation order
        self.next_node_id = 1
        self.next_rel_id = 1
        self.journal = journal or Journal()
        self._before = {}        # entity -> (properties, labels) as at the start of the transaction

    # ------------------------------------------------------------ statements

    # The undo log (``journal``) is shared by every graph of a database, so a
    # statement or transaction is undone as a whole. The Database starts and
    # ends statements; these methods reset what a graph keeps per statement.

    def start_statement(self):
        self._before = {}
        self._touched = {}
        self._cause_of = {}
        self.cause = None

    end_statement = start_statement

    @property
    def in_transaction(self):
        return self.journal.in_transaction

    def _record(self, action):
        self.journal.record(action)

    def _remember(self, entity):
        """Keeps the entity's state as it was before its first change in this transaction,
        and notes the node as changed (by whatever ``cause`` says is changing it)."""
        if entity not in self._before:
            labels = set(entity.labels) if isinstance(entity, Node) else None
            self._before[entity] = (dict(entity.properties), labels)
        if isinstance(entity, Node):
            self._touched[entity.id] = entity
            self._cause_of[entity.id] = self.cause

    def properties_before(self, entity):
        """Properties as they were when the transaction began (current ones if unchanged)."""
        saved = self._before.get(entity)
        return entity.properties if saved is None else saved[0]

    def labels_before(self, node):
        saved = self._before.get(node)
        return node.labels if saved is None else saved[1]

    # ------------------------------------------------------------ reading

    def all_nodes(self):
        return list(self.nodes.values())

    def nodes_with_labels(self, labels):
        """Nodes carrying every label in ``labels``, in creation order."""
        if not labels:
            return list(self.nodes.values())
        sets = [self.by_label.get(l, {}) for l in labels]
        smallest = min(sets, key=len)
        return [smallest[i] for i in sorted(smallest)
                if all(l in smallest[i].labels for l in labels)]

    def out_rels(self, node):
        return node.out_rels.values()

    def in_rels(self, node):
        return node.in_rels.values()

    def owns(self, entity):
        """Whether a node or relationship belongs to this graph."""
        if isinstance(entity, Node):
            return self.nodes.get(entity.id) is entity
        return self.relationships.get(entity.id) is entity

    def all_relationships(self):
        return list(self.relationships.values())

    def find_index(self, labels, keys):
        """An index usable for nodes with all ``labels`` and a value for one of ``keys``."""
        for label in labels:
            for key in keys:
                index = self.indexes.get((label, key))
                if index is not None:
                    return index
        return None

    # ------------------------------------------------------------ index upkeep

    def _unindex(self, node):
        for label in node.labels:
            self.by_label[label].pop(node.id, None)
        for index in self._all_indexes():
            if index.covers(node):
                index.remove(node)

    def _index(self, node):
        for label in node.labels:
            self.by_label.setdefault(label, {})[node.id] = node
        for index in self._all_indexes():
            if index.covers(node):
                index.add(node)

    def _all_indexes(self):
        if self.text_indexes:
            return list(self.indexes.values()) + list(self.text_indexes.values())
        return self.indexes.values()

    def _change_node(self, node, change, undo):
        """Applies change() to a live node, keeping indexes right, and records undo."""
        live = not node.deleted
        if live:
            self._unindex(node)
        change()
        if live:
            self._index(node)

        def undo_all():
            if not node.deleted:
                self._unindex(node)
            undo()
            if not node.deleted:
                self._index(node)
        self._record(undo_all)

    # ------------------------------------------------------------ schema

    def create_index(self, label, key):
        if (label, key) in self.indexes:
            raise QueryError("index on :%s(%s) already exists" % (label, key))
        index = PropertyIndex(label, key)
        for node in self.nodes_with_labels([label]):
            if index.covers(node):
                index.add(node)
        self.indexes[(label, key)] = index
        self._record(lambda: self.indexes.pop((label, key)))

    def create_text_index(self, label, key):
        if (label, key) in self.text_indexes:
            raise QueryError("text index on :%s(%s) already exists" % (label, key))
        index = TextIndex(label, key)
        for node in self.nodes_with_labels([label]):
            if index.covers(node):
                index.add(node)
        self.text_indexes[(label, key)] = index
        self._record(lambda: self.text_indexes.pop((label, key)))

    def drop_text_index(self, label, key):
        index = self.text_indexes.pop((label, key), None)
        if index is None:
            raise QueryError("no text index on :%s(%s)" % (label, key))
        self._record(lambda: self.text_indexes.__setitem__((label, key), index))

    def drop_index(self, label, key):
        if (label, key) in self.constraint_indexes:
            raise QueryError("index on :%s(%s) belongs to a constraint" % (label, key))
        index = self.indexes.pop((label, key), None)
        if index is None:
            raise QueryError("no index on :%s(%s)" % (label, key))

        def undo():
            self.indexes[(label, key)] = index
        self._record(undo)

    def create_constraint(self, constraint, evaluate):
        """Adds a constraint, unless it exists or the data already breaks it.

        evaluate(expr, row) evaluates a check constraint's condition.
        """
        ident = constraint.ident
        if ident in self.constraints:
            raise QueryError("constraint %s already exists" % constraint.describe())
        label, key = constraint.label, constraint.key
        broken = self._first_breaking(constraint, self.nodes_with_labels([label]), True, evaluate)
        if broken is not None:
            raise QueryError("cannot create constraint %s: n%d breaks it" % (constraint.describe(), broken.id))
        self.constraints[ident] = constraint
        self._record(lambda: self.constraints.pop(ident))
        if constraint.kind == "unique" and (label, key) not in self.indexes:
            self.create_index(label, key)
            self.constraint_indexes.add((label, key))
            self._record(lambda: self.constraint_indexes.discard((label, key)))

    def drop_constraint(self, wanted):
        ident = wanted.ident
        constraint = self.constraints.pop(ident, None)
        if constraint is None:
            raise QueryError("no constraint %s" % wanted.describe())
        self._record(lambda: self.constraints.__setitem__(ident, constraint))
        label, key = constraint.label, constraint.key
        if constraint.kind == "unique" and (label, key) in self.constraint_indexes:
            self.constraint_indexes.discard((label, key))
            self._record(lambda: self.constraint_indexes.add((label, key)))
            self.drop_index(label, key)

    def check_constraints(self, evaluate=None):
        """Raises if a node created or changed in this transaction breaks a constraint."""
        if not self.constraints:
            return
        touched = [self._touched[i] for i in sorted(self._touched) if not self._touched[i].deleted]
        ordered = sorted(self.constraints.values(), key=Constraint.sort_key)
        for node in touched:
            for c in ordered:
                if self._breaks(c, node, False, evaluate):
                    raise QueryError("constraint violated: %s on n%d" % (c.describe(), node.id),
                                     self._cause_of.get(node.id))

    def _first_breaking(self, constraint, nodes, check_all, evaluate):
        for node in nodes:
            if self._breaks(constraint, node, check_all, evaluate):
                return node
        return None

    def _breaks(self, c, node, check_all, evaluate=None):
        """Whether node breaks constraint c.

        A unique constraint is reported at the later of two clashing nodes,
        unless the earlier one was changed in this transaction and the later
        one was not.
        """
        from .values import distinct_key
        if c.label not in node.labels:
            return False
        if c.kind == "exists":
            return c.key not in node.properties
        if c.kind == "type":
            return c.key in node.properties and not TYPE_CHECKS[c.detail](node.properties[c.key])
        if c.kind == "check":
            try:
                result = evaluate(c.expr, {c.var: node})
            except QueryError:
                return True   # a condition that cannot even be worked out is not kept
            return result is not True and result is not None
        if c.key not in node.properties:
            return False
        value = node.properties[c.key]
        key = distinct_key(value)
        index = self.indexes.get((c.label, c.key))
        others = index.lookup(value) if index is not None else self.nodes_with_labels([c.label])
        for other in others:
            if other is node or c.key not in other.properties:
                continue
            if distinct_key(other.properties[c.key]) != key:
                continue
            if other.id < node.id or (not check_all and other.id not in self._touched):
                return True
        return False

    def reset_snapshot(self):
        """Starts a new 'before' snapshot for SET (each trigger run sees current values)."""
        self._before = {}

    def create_trigger(self, trigger):
        if trigger.name in self.triggers:
            raise QueryError("trigger %s already exists" % trigger.name)
        self.triggers[trigger.name] = trigger
        self._record(lambda: self.triggers.pop(trigger.name))

    def drop_trigger(self, name):
        if name not in self.triggers:
            raise QueryError("unknown trigger " + name)
        old = dict(self.triggers)
        del self.triggers[name]

        def undo():
            self.triggers.clear()
            self.triggers.update(old)
        self._record(undo)

    def define_query(self, stored):
        old = self.stored_queries.get(stored.name)
        self.stored_queries[stored.name] = stored

        def undo():
            if old is None:
                del self.stored_queries[stored.name]
            else:
                self.stored_queries[stored.name] = old
        self._record(undo)

    def drop_query(self, name):
        old = self.stored_queries.pop(name, None)
        if old is None:
            raise QueryError("unknown query " + name)
        self._record(lambda: self.stored_queries.__setitem__(name, old))

    # ------------------------------------------------------------ changes

    def create_node(self, labels, properties):
        node = Node(self.next_node_id, labels, {k: v for k, v in properties.items() if v is not None})
        self.next_node_id += 1
        self.nodes[node.id] = node
        self._index(node)
        self._touched[node.id] = node
        self._cause_of[node.id] = self.cause

        def undo():
            self._unindex(node)
            del self.nodes[node.id]
            self.next_node_id = node.id
        self._record(undo)
        return node

    def create_relationship(self, type, start, end, properties):
        rel = Relationship(self.next_rel_id, type, start, end,
                           {k: v for k, v in properties.items() if v is not None})
        self.next_rel_id += 1
        self.relationships[rel.id] = rel
        start.out_rels[rel.id] = rel
        end.in_rels[rel.id] = rel

        def undo():
            del self.relationships[rel.id]
            del start.out_rels[rel.id]
            del end.in_rels[rel.id]
            self.next_rel_id = rel.id
        self._record(undo)
        return rel

    def set_property(self, entity, key, value):
        """Sets (or, for None, removes) a property. Returns True if a property was removed."""
        if value is None:
            return self.remove_property(entity, key)
        self._remember(entity)
        props = entity.properties
        had = key in props
        old = props.get(key)

        def change():
            props[key] = value

        def undo():
            if had:
                props[key] = old
            else:
                del props[key]
        self._apply(entity, change, undo)
        return False

    def remove_property(self, entity, key):
        """Removes a property; returns True if there was one."""
        props = entity.properties
        if key not in props:
            return False
        self._remember(entity)
        old = props[key]

        def change():
            del props[key]

        def undo():
            props[key] = old
        self._apply(entity, change, undo)
        return True

    def add_label(self, node, label):
        """Returns True if the label was not already there."""
        if label in node.labels:
            return False
        self._remember(node)
        self._change_node(node, lambda: node.labels.add(label), lambda: node.labels.discard(label))
        return True

    def remove_label(self, node, label):
        """Returns True if the label was there."""
        if label not in node.labels:
            return False
        self._remember(node)
        self._change_node(node, lambda: node.labels.discard(label), lambda: node.labels.add(label))
        return True

    def _apply(self, entity, change, undo):
        if isinstance(entity, Node):
            self._change_node(entity, change, undo)
        else:
            change()
            self._record(undo)

    def delete_relationship(self, rel):
        """Returns False if it was already deleted."""
        if rel.deleted:
            return False
        rel.deleted = True
        del self.relationships[rel.id]
        del rel.start.out_rels[rel.id]
        del rel.end.in_rels[rel.id]

        def undo():
            rel.deleted = False
            self.relationships[rel.id] = rel
            rel.start.out_rels[rel.id] = rel
            rel.end.in_rels[rel.id] = rel
            # Keep adjacency in creation order.
            _sort_by_id(rel.start.out_rels)
            _sort_by_id(rel.end.in_rels)
            _sort_by_id(self.relationships)
        self._record(undo)
        return True

    def delete_node(self, node):
        """Deletes the node only; the caller must see that its relationships go too.

        Returns False if it was already deleted.
        """
        if node.deleted:
            return False
        self._unindex(node)
        node.deleted = True
        del self.nodes[node.id]

        def undo():
            node.deleted = False
            self.nodes[node.id] = node
            _sort_by_id(self.nodes)
            self._index(node)
        self._record(undo)
        return True


def _sort_by_id(d):
    items = sorted(d.items())
    d.clear()
    d.update(items)



class GraphView:
    """A graph as one user may read it: only nodes visible(node) says yes to,
    and relationships between such nodes. Offers what the algorithms read."""

    def __init__(self, graph, visible):
        self.graph = graph
        self.visible = visible
        self.nodes = {i: n for i, n in graph.nodes.items() if visible(n)}
        self.relationships = {i: r for i, r in graph.relationships.items()
                              if r.start.id in self.nodes and r.end.id in self.nodes}
        self.text_indexes = graph.text_indexes

    def out_rels(self, node):
        return [r for r in node.out_rels.values() if r.end.id in self.nodes]

    def in_rels(self, node):
        return [r for r in node.in_rels.values() if r.start.id in self.nodes]
