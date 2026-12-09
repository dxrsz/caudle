"""Working out what an order comes to: discounts, tax and total."""
from ..money import percent_of, round_div
from .invoices import Summary


def allocate(amount, weights):
    """Share ``amount`` cents between ``weights`` in proportion, in whole cents.

    Leftover cents go one each to the largest remainders, earliest first on a tie.
    """
    whole = sum(weights)
    if whole == 0 or amount == 0:
        return [0] * len(weights)
    shares = []
    remainders = []
    for i, w in enumerate(weights):
        q, r = divmod(amount * w, whole)
        shares.append(q)
        remainders.append((-r, i))
    left = amount - sum(shares)
    for _, i in sorted(remainders)[:left]:
        shares[i] += 1
    return shares


class LineTotals:
    def __init__(self, line, promo, promo_value, discount_share, tax_class, tax,
                 inclusive=False):
        self.line = line
        self.promo = promo  # the buy promotion applied, or None
        self.promo_value = promo_value
        self.amount = line.amount - promo_value  # after line discount and promotion
        self.discount_share = discount_share
        self.net = self.amount - discount_share - (tax if inclusive else 0)
        self.tax_class = tax_class
        self.tax = tax


class OrderTotals:
    def __init__(self, subtotal, discount_code, discount, lines, order_promo=None,
                 delivery=None, inclusive=False):
        """``delivery`` is (label, amount, TaxClass or None, tax) or None.
        With ``inclusive``, amounts include their tax."""
        self.inclusive = inclusive
        self.subtotal = subtotal
        self.delivery = delivery
        self.discount_code = discount_code  # code or promotion name, or None
        self.order_promo = order_promo  # the spend promotion applied, or None
        self.discount = discount
        self.net = sum(lt.net for lt in lines)
        if delivery:
            self.net += delivery[1] - (delivery[3] if inclusive else 0)
        self.lines = lines
        self.taxes = {}  # tax class code -> (TaxClass, amount)
        charged = [(lt.tax_class, lt.tax) for lt in lines]
        if delivery:
            charged.append((delivery[2], delivery[3]))
        for tc, tax in charged:
            if tax:
                prev = self.taxes.get(tc.code, (tc, 0))[1]
                self.taxes[tc.code] = (tc, prev + tax)
        self.tax = sum(tax for _, tax in charged)
        self.total = self.net + self.tax

    def tax_lines(self):
        """(TaxClass, amount) for each class with tax, in code order."""
        return [self.taxes[k] for k in sorted(self.taxes)]

    def delivery_for_invoice(self):
        """The delivery charge as ``summarize`` takes it, or None."""
        if not self.delivery:
            return None
        label, amount, tc, tax = self.delivery
        return (label, amount, tc.code if tc else None, tc.rate if tc else None, tax)

    def summary(self):
        return Summary(self.subtotal, self.discount_code, self.discount, self.net,
                       [(tc.code, tc.rate, amt) for tc, amt in self.tax_lines()],
                       self.total,
                       self.delivery[0] if self.delivery else None,
                       self.delivery[1] if self.delivery else 0, self.inclusive)


def tax_on(amount, rate, inclusive):
    """Tax at ``rate`` percent on ``amount``; if ``inclusive`` the amount
    already includes it and the tax is worked out backwards."""
    if inclusive:
        return round_div(amount * rate, 100 + rate)
    return percent_of(amount, rate)


def order_totals(order, tax_class_for, exempt, promotions=None, delivery=None):
    """``tax_class_for(sku)`` gives a TaxClass or None; ``exempt`` skips tax;
    ``promotions`` (a Promotions) apply by themselves at the order's date.
    Orders priced with tax included (``order.tax_inclusive``) have tax worked
    out backwards from each line's amount.

    Each line gets its best buy promotion. The order then gets the better of
    its discount code and its best spend promotion, shared between lines."""
    date = order.created
    line_promos = [promotions.best_for_line(l, date) if promotions else (None, 0)
                   for l in order.lines]
    amounts = [l.amount - v for l, (_, v) in zip(order.lines, line_promos)]
    subtotal = sum(amounts)
    code_value = order.discount.amount_off(subtotal) if order.discount else 0
    promo, promo_value = (promotions.best_for_order(subtotal, date) if promotions
                          else (None, 0))
    promo_value = min(promo_value, subtotal)
    if promo is not None and promo_value > code_value:
        label, discount, order_promo = promo.name, promo_value, promo
    else:
        label = order.discount.code if order.discount else None
        discount, order_promo = code_value, None
    inclusive = getattr(order, "tax_inclusive", False)
    shares = allocate(discount, amounts)
    lines = []
    for l, (p, pv), share in zip(order.lines, line_promos, shares):
        tc = None if exempt else tax_class_for(l.sku)
        tax = tax_on(l.amount - pv - share, tc.rate, inclusive) if tc else 0
        lines.append(LineTotals(l, p, pv, share, tc, tax, inclusive))
    if delivery:
        dlabel, damount, dtc = delivery
        dtc = None if exempt else dtc
        delivery = (dlabel, damount, dtc, tax_on(damount, dtc.rate, inclusive) if dtc else 0)
    return OrderTotals(subtotal, label, discount, lines, order_promo, delivery, inclusive)
