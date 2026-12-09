"""Importing products and customers from CSV rows.

Each row is checked against the state as it would be after the rows before
it; bad rows are reported and skipped, or in strict mode nothing is imported.
"""
from .. import validate
from ..domain.categories import check_code as check_category
from ..domain.pricing import check_tier
from ..domain.products import Product, check_unit
from ..errors import CommandError
from ..money import parse_money

PRODUCT_FIELDS = ("sku", "name", "price", "cost", "category", "unit", "taxclass")
PRODUCT_REQUIRED = ("sku", "name", "price")
CUSTOMER_FIELDS = ("name", "city", "tier", "limit", "hold", "terms", "exempt")
CUSTOMER_REQUIRED = ("name",)


def _columns(header, known, required):
    cols = [h.strip() for h in header]
    for c in cols:
        if c not in known:
            raise CommandError("unknown column %s" % c)
    if len(set(cols)) != len(cols):
        raise CommandError("repeated column")
    for r in required:
        if r not in cols:
            raise CommandError("missing column %s" % r)
    return cols


def _product(st, rec, seen):
    sku = validate.sku(rec["sku"])
    if st.catalogue.exists(sku) or sku in seen:
        raise CommandError("product %s already exists" % sku)
    p = Product(sku, validate.name(rec["name"]), validate.price(rec["price"]), st.clock.today)
    if rec.get("cost"):
        p.cost = validate.price(rec["cost"])
    if rec.get("category"):
        p.category = st.categories.get(check_category(rec["category"])).code
    if rec.get("unit"):
        p.unit = check_unit(rec["unit"])
    if rec.get("taxclass") and rec["taxclass"] != "none":
        p.tax_class = st.tax_classes.get(rec["taxclass"]).code
    seen.add(sku)
    return p


def _customer(st, rec):
    """Checked customer fields; the customer is made when importing."""
    out = {"name": validate.name(rec["name"]), "city": rec.get("city") or None}
    if rec.get("tier"):
        out["tier"] = check_tier(rec["tier"])
    if rec.get("limit"):
        limit = parse_money(rec["limit"])
        if limit < 0:
            raise CommandError("invalid amount %s" % rec["limit"])
        out["limit"] = limit
    if rec.get("hold"):
        if rec["hold"] not in ("on", "off", "true", "false", "yes", "no"):
            raise CommandError("invalid hold %s" % rec["hold"])
        out["hold"] = rec["hold"] in ("on", "true", "yes")
    if rec.get("terms"):
        out["terms"] = validate.count(rec["terms"], "terms")
    if rec.get("exempt"):
        out["exempt"] = validate.parse_yes_no(rec["exempt"])
    return out


def run(st, what, rows, strict):
    """Import ``rows`` (header first). Returns (errors [(row n, message)],
    imported count, skipped count)."""
    if not rows:
        raise CommandError("no header")
    if what == "products":
        cols = _columns(rows[0], PRODUCT_FIELDS, PRODUCT_REQUIRED)
    else:
        cols = _columns(rows[0], CUSTOMER_FIELDS, CUSTOMER_REQUIRED)
    good, errors = [], []
    seen = set()
    for n, row in enumerate(rows[1:], start=1):
        try:
            if len(row) != len(cols):
                raise CommandError("expected %d values, found %d" % (len(cols), len(row)))
            rec = dict(zip(cols, row))
            good.append(_product(st, rec, seen) if what == "products" else _customer(st, rec))
        except CommandError as e:
            errors.append((n, str(e)))
    total = len(rows) - 1
    if strict and errors:
        return errors, 0, total
    for item in good:
        if what == "products":
            st.catalogue.add(item)
        else:
            c = st.customers.add(item.pop("name"), item.pop("city"), st.clock.today)
            c.terms = st.settings.default_terms
            for k, v in item.items():
                setattr(c, k, v)
    return errors, len(good), total - len(good)
