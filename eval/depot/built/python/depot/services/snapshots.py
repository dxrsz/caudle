"""Saving, restoring and comparing copies of the whole business state."""
import datetime
import re

from ..errors import CommandError

_NAME = re.compile(r"[a-z0-9][a-z0-9_-]*\Z")


class Snapshot:
    def __init__(self, name, date, state):
        self.name = name
        self.date = date
        self.state = state


def records(state):
    """Products, customers, orders, invoices and journal entries held."""
    return (len(state.catalogue.all()) + len(state.customers.all()) + len(state.orders.all())
            + len(state.invoices.all()) + len(state.books.entries))


def save(st, name):
    if not _NAME.match(name):
        raise CommandError("invalid snapshot name %s" % name)
    st.snapshots[name] = Snapshot(name, st.clock.today, st.copy())


def get(st, name):
    s = st.snapshots.get(name)
    if s is None:
        raise CommandError("no snapshot %s" % name)
    return s


def restore(st, name):
    """A new state as the snapshot was, keeping the audit log and snapshots."""
    snap = get(st, name)
    twin = snap.state.copy()
    twin.audit = st.audit
    twin.snapshots = st.snapshots
    return twin


def drop(st, name):
    get(st, name)
    del st.snapshots[name]


# ------------------------------------------------------------ comparing

def _plain(v, depth=0):
    """A comparable plain-data form of a business object."""
    if depth > 6:
        return None
    if isinstance(v, (str, int, float, bool, type(None), datetime.date)):
        return v
    if isinstance(v, (list, tuple)):
        return tuple(_plain(x, depth + 1) for x in v)
    if isinstance(v, (set, frozenset)):
        return tuple(sorted(repr(_plain(x, depth + 1)) for x in v))
    if isinstance(v, dict):
        return tuple(sorted((repr(k), _plain(x, depth + 1)) for k, x in v.items()))
    if callable(v):
        return None
    if hasattr(v, "__dict__"):
        return (type(v).__name__,) + _plain(vars(v), depth + 1)
    return repr(v)


def _kinds(state):
    return [
        ("products", {p.sku: p for p in state.catalogue.all()}),
        ("customers", {c.id: c for c in state.customers.all()}),
        ("orders", {o.id: o for o in state.orders.all()}),
        ("invoices", {i.id: i for i in state.invoices.all()}),
        ("stock", {(w, s): (q, r) for w, s, q, r, _ in state.stock.lines()}),
        ("journal entries", {e.id: e for e in state.books.entries}),
    ]


def diff(st, name):
    """[(kind, added, removed, changed)] for kinds that differ."""
    snap = get(st, name)
    out = []
    for (kind, now), (_, then) in zip(_kinds(st), _kinds(snap.state)):
        added = len(set(now) - set(then))
        removed = len(set(then) - set(now))
        changed = sum(1 for k in set(now) & set(then) if _plain(now[k]) != _plain(then[k]))
        if added or removed or changed:
            out.append((kind, added, removed, changed))
    return out
