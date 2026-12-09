"""RENAME LABEL / TYPE / KEY: renames in the data and in everything that
mentions the name (indexes, constraints, stored queries and triggers).

Query texts are rewritten token by token, so that a stored query or trigger
reads exactly as written except for the renamed name:

- a label is a name after ``:`` outside a map (in a node pattern, after
  ``SET n``, in ``ON :Label(...)``); a relationship type is a name after
  ``:`` or ``|`` inside ``[...]``;
- a property key is renamed in ``v.key`` where ``v`` is known to carry the
  label (or type), and as a key of the property map of such a pattern.
"""

import re

from .errors import QueryError
from .graph import Constraint, PropertyIndex, TextIndex
from .lexer import tokenize, IDENT, QIDENT, OP

_PLAIN = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")


def quote(name):
    return name if _PLAIN.match(name) else "`" + name.replace("`", "``") + "`"


# ---------------------------------------------------------------- text rewriting

def _name_tokens(tokens):
    """Yields (index, role, context) for each name token.

    role is "label", "type", "key" (property access or map key) or None;
    context is the innermost open bracket record.
    """
    stack = [{"op": None, "labels": [], "types": [], "var": None, "parent": None}]
    for i, tok in enumerate(tokens):
        ctx = stack[-1]
        if tok.kind == OP and tok.value in "([{":
            stack.append({"op": tok.value, "labels": [], "types": [], "var": None, "parent": ctx})
            continue
        if tok.kind == OP and tok.value in ")]}":
            if len(stack) > 1:
                stack.pop()
            continue
        if tok.kind not in (IDENT, QIDENT):
            continue
        prev = tokens[i - 1] if i else None
        nxt = tokens[i + 1] if i + 1 < len(tokens) else None
        if prev is not None and prev.kind == OP and prev.value == ":" and ctx["op"] != "{":
            role = "type" if ctx["op"] == "[" else "label"
            (ctx["types"] if role == "type" else ctx["labels"]).append(tok.value)
            yield i, role, ctx
        elif prev is not None and prev.kind == OP and prev.value == "|" and ctx["op"] == "[" and ctx["types"]:
            ctx["types"].append(tok.value)
            yield i, "type", ctx
        elif prev is not None and prev.kind == OP and prev.value == ".":
            yield i, "key", ctx
        elif ctx["op"] == "{" and nxt is not None and nxt.kind == OP and nxt.value == ":" \
                and prev is not None and prev.kind == OP and prev.value in "{,":
            yield i, "mapkey", ctx
        else:
            if ctx["op"] in ("(", "[") and ctx["var"] is None and prev is not None \
                    and prev.kind == OP and prev.value == ctx["op"]:
                ctx["var"] = tok.value
            yield i, None, ctx


def _owner_variables(tokens, owner_role, owner_name):
    """Variables declared in a pattern with the owning label (or type)."""
    found = set()
    for i, role, ctx in _name_tokens(tokens):
        if role == owner_role and tokens[i].value == owner_name and ctx["var"] is not None:
            found.add(ctx["var"])
    return found


def rewrite(text, what, old, new, owner=None, variables=()):
    """Text with a label, type or key renamed.

    what is "label", "type" or "key"; for a key, owner is ("label", L) or
    ("type", T) and variables are names already known to be such entities.
    """
    tokens = tokenize(text)
    targets = []
    if what in ("label", "type"):
        for i, role, ctx in _name_tokens(tokens):
            if role == what and tokens[i].value == old:
                targets.append(i)
    else:
        owner_role, owner_name = owner
        known = set(variables) | _owner_variables(tokens, owner_role, owner_name)
        for i, role, ctx in _name_tokens(tokens):
            if tokens[i].value != old:
                continue
            if role == "key":
                subject = tokens[i - 2] if i >= 2 else None
                if subject is not None and subject.kind in (IDENT, QIDENT) and subject.value in known:
                    targets.append(i)
            elif role == "mapkey":
                parent = ctx["parent"]
                pattern_op = "(" if owner_role == "label" else "["
                names = parent and parent["op"] == pattern_op and \
                    (parent["labels"] if owner_role == "label" else parent["types"])
                if names and owner_name in names:
                    targets.append(i)
    if not targets:
        return text
    out = []
    last = 0
    for i in targets:
        tok = tokens[i]
        out.append(text[last:tok.start])
        out.append(quote(new))
        last = tok.end
    out.append(text[last:])
    return "".join(out)


# ---------------------------------------------------------------- the database

def _replace(graph, attr, value):
    """Sets graph.attr to value, recording how to undo it."""
    old = getattr(graph, attr)
    setattr(graph, attr, value)
    graph._record(lambda: setattr(graph, attr, old))


def _reparse_triggers(graph, change):
    """Applies change(trigger) -> (label, key, var, text) to every trigger."""
    from .parser import parse
    from . import ast
    triggers = {}
    for name, t in graph.triggers.items():
        label, key, text = change(t)
        if (label, key, text) == (t.label, t.key, t.text):
            triggers[name] = t
            continue
        statement = parse(text)
        triggers[name] = ast.CreateTrigger(t.name, t.event, t.var, label, key, text, statement)
    _replace(graph, "triggers", triggers)


def _rewrite_queries(db, change):
    from .parser import parse
    from .procedures import StoredQuery
    stored = db.stored_queries
    old = dict(stored)
    for name, q in old.items():
        text = change(q.text)
        if text != q.text:
            stored[name] = StoredQuery(q.name, q.params, text, parse(text), q.columns)

    def undo():
        stored.clear()
        stored.update(old)
    db.journal.record(undo)


def _rebuild_indexes(graph, mapping):
    """Re-keys indexes and constraints: mapping(label, key) -> (label, key)."""
    indexes = {}
    for (label, key), index in graph.indexes.items():
        nl, nk = mapping(label, key)
        if (nl, nk) == (label, key):
            indexes[(label, key)] = index
        else:
            fresh = PropertyIndex(nl, nk)
            for node in graph.nodes_with_labels([nl]):
                if fresh.covers(node):
                    fresh.add(node)
            indexes[(nl, nk)] = fresh
    _replace(graph, "indexes", indexes)
    _replace(graph, "constraint_indexes", {mapping(l, k) for (l, k) in graph.constraint_indexes})
    texts = {}
    for (label, key), index in graph.text_indexes.items():
        nl, nk = mapping(label, key)
        if (nl, nk) != (label, key):
            index = TextIndex(nl, nk)
            for node in graph.nodes_with_labels([nl]):
                if index.covers(node):
                    index.add(node)
        texts[(nl, nk)] = index
    _replace(graph, "text_indexes", texts)


def rename_label(db, old, new):
    graph = db.graph
    if old == new:
        raise QueryError("label %s is renamed to itself" % old)
    if graph.by_label.get(new):
        raise QueryError("label %s is already in use" % new)
    nodes = graph.nodes_with_labels([old])
    mentioned = any(l == old for l, _ in graph.indexes) or \
        any(c.label == old for c in graph.constraints.values()) or \
        any(t.label == old for t in graph.triggers.values())
    if not nodes and not mentioned:
        raise QueryError("label %s is not in use" % old)
    for node in nodes:
        graph.remove_label(node, old)
        graph.add_label(node, new)
    _rebuild_indexes(graph, lambda l, k: (new if l == old else l, k))
    constraints = {}
    for c in graph.constraints.values():
        if c.label == old:
            c = Constraint(new, c.key, c.kind, c.detail, c.var, c.expr)
        constraints[c.ident] = c
    _replace(graph, "constraints", constraints)
    _reparse_triggers(graph, lambda t: (new if t.label == old else t.label, t.key,
                                        rewrite(t.text, "label", old, new)))
    _rewrite_queries(db, lambda text: rewrite(text, "label", old, new))
    return len(nodes), 0


def rename_type(db, old, new):
    graph = db.graph
    if old == new:
        raise QueryError("type %s is renamed to itself" % old)
    rels = [r for r in graph.relationships.values() if r.type == old]
    if any(r.type == new for r in graph.relationships.values()):
        raise QueryError("type %s is already in use" % new)
    if not rels:
        raise QueryError("type %s is not in use" % old)
    for rel in rels:
        rel.type = new

        def undo(rel=rel):
            rel.type = old
        graph._record(undo)
    _reparse_triggers(graph, lambda t: (t.label, t.key, rewrite(t.text, "type", old, new)))
    _rewrite_queries(db, lambda text: rewrite(text, "type", old, new))
    return 0, len(rels)


def rename_key(db, owner_role, owner_name, old, new):
    graph = db.graph
    if old == new:
        raise QueryError("key %s is renamed to itself" % old)
    if owner_role == "label":
        entities = graph.nodes_with_labels([owner_name])
    else:
        entities = [r for r in graph.relationships.values() if r.type == owner_name]
    if any(new in e.properties for e in entities):
        where = ":" + owner_name if owner_role == "label" else "[:%s]" % owner_name
        raise QueryError("key %s is already in use on %s" % (new, where))
    changed = [e for e in entities if old in e.properties]
    for e in changed:
        value = e.properties[old]
        graph.remove_property(e, old)
        graph.set_property(e, new, value)
    owner = (owner_role, owner_name)
    if owner_role == "label":
        _rebuild_indexes(graph, lambda l, k: (l, new if (l == owner_name and k == old) else k))
        constraints = {}
        for c in graph.constraints.values():
            if c.label == owner_name:
                if c.kind == "check":
                    detail = rewrite(c.detail, "key", old, new, owner, {c.var})
                    if detail != c.detail:
                        from .parser import Parser
                        c = Constraint(c.label, None, "check", detail, c.var, Parser(detail).expression())
                elif c.key == old:
                    c = Constraint(c.label, new, c.kind, c.detail)
            constraints[c.ident] = c
        _replace(graph, "constraints", constraints)

        def change_trigger(t):
            if t.label != owner_name:
                return t.label, t.key, t.text
            key = new if t.key == old else t.key
            return t.label, key, rewrite(t.text, "key", old, new, owner, {t.var})
        _reparse_triggers(graph, change_trigger)
    _rewrite_queries(db, lambda text: rewrite(text, "key", old, new, owner))
    if owner_role == "label":
        return len(changed), 0
    return 0, len(changed)
