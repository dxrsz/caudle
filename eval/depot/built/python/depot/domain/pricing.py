"""Customer tiers, tier prices and quantity breaks."""
from ..errors import CommandError
from .timeline import Timeline

TIERS = ("retail", "trade", "key")


def check_tier(text):
    if text not in TIERS:
        raise CommandError("invalid tier %s" % text)
    return text


class ProductPrices:
    def __init__(self):
        self.tiers = {}   # tier -> Timeline of prices
        self.breaks = {}  # min qty -> (price, date set)


class PriceBook:
    def __init__(self):
        self._by_sku = {}

    def for_sku(self, sku):
        return self._by_sku.setdefault(sku, ProductPrices())

    def set_tier(self, sku, tier, price, since):
        tiers = self.for_sku(sku).tiers
        if tier in tiers:
            tiers[tier].set(since, price)
        else:
            tiers[tier] = Timeline(since, price)

    def tier_price(self, sku, tier, date):
        """The tier's price on ``date``, or None if it had none yet."""
        pp = self._by_sku.get(sku)
        t = pp.tiers.get(tier) if pp else None
        if t is None or date < t.changes[0][0]:
            return None
        return t.on(date)

    def set_break(self, sku, min_qty, price, since):
        self.for_sku(sku).breaks[min_qty] = (price, since)

    def clear(self, sku):
        self._by_sku.pop(sku, None)

    def entries(self, product, date):
        """(kind, for, price) rows in force on ``date``: base, tiers, breaks."""
        pp = self._by_sku.get(product.sku, ProductPrices())
        rows = [("base", "-", product.prices.on(date))]
        for t in TIERS:
            price = self.tier_price(product.sku, t, date)
            if price is not None:
                rows.append(("tier", t, price))
        rows += [("break", str(q), pp.breaks[q][0]) for q in sorted(pp.breaks)]
        return rows

    def history(self, product):
        """(kind, for, price, from, to or None) for every price, past and future."""
        pp = self._by_sku.get(product.sku, ProductPrices())
        rows = [("base", "-") + period for period in product.prices.periods()]
        for t in TIERS:
            if t in pp.tiers:
                rows += [("tier", t) + period for period in pp.tiers[t].periods()]
        rows += [("break", str(q), pp.breaks[q][0], pp.breaks[q][1], None)
                 for q in sorted(pp.breaks)]
        return rows

    def changes(self, product, start, end):
        """(kind, for, date, old, new) for changes after ``start`` up to ``end``."""
        pp = self._by_sku.get(product.sku, ProductPrices())
        out = [("base", "-") + c for c in product.prices.changes_between(start, end)]
        for t in TIERS:
            if t in pp.tiers:
                out += [("tier", t) + c for c in pp.tiers[t].changes_between(start, end)]
        return out

    def unit_price(self, product, tier, qty, date):
        """The lowest of base price, tier price and any break ``qty`` reaches,
        as at ``date``."""
        candidates = [product.prices.on(date)]
        tier_price = self.tier_price(product.sku, tier, date)
        if tier_price is not None:
            candidates.append(tier_price)
        pp = self._by_sku.get(product.sku)
        if pp:
            candidates += [p for q, (p, _) in pp.breaks.items() if qty >= q]
        return min(candidates)

    def rename_sku(self, old, new):
        if old in self._by_sku:
            self._by_sku[new] = self._by_sku.pop(old)
