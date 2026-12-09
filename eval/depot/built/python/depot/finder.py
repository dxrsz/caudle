"""The ``find`` command's record kinds, fields and query engine."""
from . import expr, table
from .errors import CommandError
from .services import accounts
from .services.totals import totals

M = expr.Money


class Field:
    def __init__(self, name, get, numeric=False, missing=None, exported=True):
        self.name = name
        self.exported = exported  # included in export csv
        self.get = get  # record -> expression value
        self.numeric = numeric
        self.missing = missing  # the value shown when there is none, if any


class Kind:
    def __init__(self, name, records, fields, default):
        self.name = name
        self.records = records  # state -> records in list order
        self.fields = {f.name: f for f in fields}
        self.default = default

    def field(self, name):
        f = self.fields.get(name)
        if f is None:
            raise CommandError("unknown field %s" % name)
        return f


def _kinds(st):
    def owed(c):
        return M(accounts.owed(st, c.id))

    def tags(kind, key):
        return Field("tags", lambda r: " ".join(st.annotations.tags(kind, key(r))),
                     exported=False)

    return {
        "products": Kind("products", st.catalogue.all, [
            Field("sku", lambda p: p.sku),
            Field("name", lambda p: p.name),
            Field("price", lambda p: M(p.price), True),
            Field("cost", lambda p: M(p.cost), True),
            Field("category", lambda p: p.category or "-", missing="-"),
            Field("unit", lambda p: p.unit),
            Field("taxclass", lambda p: p.tax_class or "none", missing="none"),
            tags("product", lambda p: p.sku),
        ], ["sku", "name", "price", "category", "unit"]),
        "customers": Kind("customers", st.customers.all, [
            Field("id", lambda c: c.id),
            Field("name", lambda c: c.name),
            Field("city", lambda c: c.city or "-", missing="-"),
            Field("tier", lambda c: c.tier),
            Field("owed", owed, True),
            Field("credit", lambda c: M(st.credits.credit(c.id)), True),
            Field("limit", lambda c: M(c.limit), True),
            Field("hold", lambda c: c.hold),
            tags("customer", lambda c: c.id),
        ], ["id", "name", "city", "tier"]),
        "orders": Kind("orders", st.orders.all, [
            Field("id", lambda o: o.id),
            Field("customer", lambda o: o.customer_id),
            Field("status", lambda o: o.status),
            Field("created", lambda o: o.created),
            Field("lines", lambda o: len(o.lines), True),
            Field("total", lambda o: M(totals(st, o).total), True),
            tags("order", lambda o: o.id),
        ], ["id", "customer", "lines", "total", "status", "created"]),
        "invoices": Kind("invoices", st.invoices.all, [
            Field("id", lambda i: i.id),
            Field("order", lambda i: i.order_id),
            Field("customer", lambda i: i.customer_id),
            Field("date", lambda i: i.date),
            Field("due", lambda i: i.due),
            Field("total", lambda i: M(i.total), True),
            Field("balance", lambda i: M(i.balance), True),
            Field("status", lambda i: i.status(st.clock.today)),
            tags("invoice", lambda i: i.id),
        ], ["id", "order", "customer", "date", "due", "total", "balance", "status"]),
        "stock": Kind("stock", st.stock.lines, [
            Field("wh", lambda r: r[0]),
            Field("sku", lambda r: r[1]),
            Field("onhand", lambda r: r[2], True),
            Field("reserved", lambda r: r[3], True),
            Field("available", lambda r: r[4], True),
        ], ["wh", "sku", "onhand", "reserved", "available"]),
    }


CLAUSES = ("where", "sort", "limit", "show")


def split_clauses(text):
    """Split ``find`` text into its kind and clauses, honouring quotes.
    Returns (kind word, {clause: text})."""
    words = []  # (word, start, end) outside quotes
    i, n = 0, len(text)
    while i < n:
        if text[i].isspace():
            i += 1
            continue
        start = i
        while i < n and not text[i].isspace():
            if text[i] == '"':
                end = text.find('"', i + 1)
                if end < 0:
                    raise CommandError("unterminated quote")
                i = end
            i += 1
        words.append((text[start:i], start, i))
    if not words:
        raise CommandError("usage: find WHAT [where EXPRESSION] [sort FIELD [desc]] "
                           "[limit N] [show FIELD,...]")
    kind = words[0][0]
    marks = [(w, s, e) for w, s, e in words[1:] if w in CLAUSES]
    clauses = {}
    if words[1:] and (not marks or marks[0][1] != words[1][1]):
        raise CommandError("unexpected %s" % words[1][0])
    for k, (w, s, e) in enumerate(marks):
        if w in clauses:
            raise CommandError("%s given twice" % w)
        stop = marks[k + 1][1] if k + 1 < len(marks) else n
        body = text[e:stop].strip()
        if not body:
            raise CommandError("%s needs a value" % w)
        clauses[w] = body
    return kind, clauses


def get_kind(app, word, verb="find"):
    kind = _kinds(app.state).get(word)
    if kind is None:
        raise CommandError("cannot %s %s" % (verb, word))
    return kind


def select(app, kind, where_text):
    """The kind's records, in list order, for which ``where_text`` is true."""
    where = None
    if where_text is not None:
        where = expr.parse(where_text)
        for name in expr.variables_used(where):
            if name not in kind.fields and name not in app.variables:
                raise CommandError("unknown field %s" % name)
    records = kind.records()
    if where is None:
        return records
    from .functions import functions
    fns = functions(app)
    kept = []
    for r in records:
        env = dict(app.variables)
        env.update({name: f.get(r) for name, f in kind.fields.items()})
        ok = expr.evaluate(where, env, fns)
        if not isinstance(ok, bool):
            raise CommandError("where needs true or false, not %s" % expr.type_name(ok))
        if ok:
            kept.append(r)
    return kept


def run(app, text):
    """Evaluate a find; returns (columns, rows) for a table."""
    kind_word, clauses = split_clauses(text)
    kind = get_kind(app, kind_word)

    show = kind.default
    if "show" in clauses:
        show = [s.strip() for s in clauses["show"].split(",")]
        if any(not s for s in show):
            raise CommandError("invalid show list")
    columns = [kind.field(name) for name in show]

    sort_field, desc = None, False
    if "sort" in clauses:
        parts = clauses["sort"].split()
        if len(parts) > 2 or (len(parts) == 2 and parts[1] != "desc"):
            raise CommandError("usage: sort FIELD [desc]")
        sort_field, desc = kind.field(parts[0]), len(parts) == 2

    limit = None
    if "limit" in clauses:
        if not clauses["limit"].isdigit():
            raise CommandError("invalid limit %s" % clauses["limit"])
        limit = int(clauses["limit"])

    records = select(app, kind, clauses.get("where"))
    if sort_field is not None:
        records = sorted(records, key=lambda r: expr.sort_key(sort_field.get(r)),
                         reverse=desc)
    if limit is not None:
        records = records[:limit]
    cols = [table.number(f.name) if f.numeric else table.text(f.name) for f in columns]
    rows = [[expr.to_text(f.get(r)) for f in columns] for r in records]
    return cols, rows
