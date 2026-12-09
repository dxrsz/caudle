//! What an order comes to: discounts shared over lines, then tax.

use super::Depot;
use super::discount::percent_of;
use super::order::Order;
use crate::money::Money;

/// Tax charged under one class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxLine {
    pub class: String,
    pub percent: i64,
    pub amount: Money,
}

/// What a promotion saved on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinePromo {
    pub name: String,
    pub sku: String,
    pub saving: Money,
}

/// Delivery on an order or invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryLine {
    pub carrier: String,
    pub price: Money,
    pub tax: Money,
    pub class: Option<(String, i64)>,
}

/// The pieces totals are worked out from.
pub struct Parts {
    pub tax_inclusive: bool,
    pub currency: String,
    pub amounts: Vec<Money>,
    pub line_promos: Vec<Option<LinePromo>>,
    pub line_nets: Vec<Money>,
    pub line_taxes: Vec<Money>,
    pub line_classes: Vec<Option<(String, i64)>>,
    pub discount_label: Option<String>,
    pub order_promo: Option<String>,
    pub delivery: Option<DeliveryLine>,
}

/// What an order comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totals {
    /// Whether prices include tax (and so tax is taken out, not added).
    pub tax_inclusive: bool,
    /// The currency all the amounts are in.
    pub currency: String,
    /// The lines, after line discounts and line promotions.
    pub subtotal: Money,
    /// What the order's discount code or promotion takes off.
    pub discount: Money,
    /// What the discount is: a code or a promotion's name.
    pub discount_label: Option<String>,
    /// The `spend` promotion applied, if it is the discount.
    pub order_promo: Option<String>,
    /// The delivery charge, and its tax class and tax.
    pub delivery: Option<DeliveryLine>,
    /// Subtotal less discount, plus delivery.
    pub net: Money,
    /// Each line's promotion, if any.
    pub line_promos: Vec<Option<LinePromo>>,
    /// Each line's net amount (after its share of the order discount).
    pub line_nets: Vec<Money>,
    /// Each line's tax.
    pub line_taxes: Vec<Money>,
    /// Each line's tax class and percentage, if taxed.
    pub line_classes: Vec<Option<(String, i64)>>,
    /// Tax by class, in class code order.
    pub taxes: Vec<TaxLine>,
    pub tax: Money,
    pub total: Money,
}

/// Shares `whole` between parts in proportion to `weights`, in whole cents.
/// Cents left over go one each to the parts with the largest remainders,
/// earliest first on a tie.
pub fn allocate(whole: Money, weights: &[Money]) -> Vec<Money> {
    let total: i128 = weights.iter().map(|w| w.cents() as i128).sum();
    if total == 0 {
        return vec![Money::ZERO; weights.len()];
    }
    let w = whole.cents() as i128;
    let mut shares: Vec<i128> = Vec::with_capacity(weights.len());
    let mut rems: Vec<(i128, usize)> = Vec::with_capacity(weights.len());
    for (i, x) in weights.iter().enumerate() {
        let n = w * x.cents() as i128;
        shares.push(n.div_euclid(total));
        rems.push((n.rem_euclid(total), i));
    }
    let mut left = w - shares.iter().sum::<i128>();
    rems.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, i) in rems {
        if left <= 0 {
            break;
        }
        shares[i] += 1;
        left -= 1;
    }
    shares.into_iter().map(|c| Money(c as i64)).collect()
}

impl Depot {
    pub fn order_totals(&self, o: &Order) -> Totals {
        let amounts: Vec<Money> = o.lines.iter().map(|l| l.amount()).collect();
        let line_promos: Vec<Option<LinePromo>> = o
            .lines
            .iter()
            .map(|l| {
                self.best_line_promo(o, l).map(|(p, saving)| LinePromo {
                    name: p.name.clone(),
                    sku: l.sku.clone(),
                    saving,
                })
            })
            .collect();
        let bases: Vec<Money> = amounts.iter().zip(&line_promos).map(|(a, p)| *a - saving(p)).collect();
        let subtotal: Money = bases.iter().copied().sum();

        // The order gets its discount code or its best `spend` promotion,
        // whichever is worth more.
        let code = o.discount.as_ref().map(|c| {
            let off = self.discounts.get(c).map_or(Money::ZERO, |d| d.amount_off(subtotal));
            (c.clone(), off)
        });
        let promo = self.best_order_promo(o, subtotal).map(|(p, s)| (p.name.clone(), s));
        let (discount_label, discount, order_promo) = match (code, promo) {
            (Some((c, cv)), Some((_, pv))) if cv > pv => (Some(c), cv, None),
            (_, Some((p, pv))) => (Some(p.clone()), pv, Some(p)),
            (Some((c, cv)), None) => (Some(c), cv, None),
            (None, None) => (None, Money::ZERO, None),
        };

        let shares = allocate(discount, &bases);
        // What each line comes to after the discount: net of tax, unless
        // prices include tax, when the tax is taken out of it below.
        let mut line_nets: Vec<Money> = bases.iter().zip(&shares).map(|(a, s)| *a - *s).collect();
        let inclusive = o.tax_inclusive;
        let exempt = self.customers.get(&o.customer).is_some_and(|c| c.exempt);
        let mut line_taxes = vec![Money::ZERO; o.lines.len()];
        let mut line_classes = vec![None; o.lines.len()];
        if !exempt {
            for (i, (l, net)) in o.lines.iter().zip(&line_nets).enumerate() {
                let Some(class) = self.products.get(&l.sku).and_then(|p| p.tax_class.as_ref()) else { continue };
                let Some(tc) = self.tax_classes.get(class) else { continue };
                line_taxes[i] = tax_on(*net, tc.percent, inclusive);
                line_classes[i] = Some((class.clone(), tc.percent));
            }
        }
        if inclusive {
            for (net, tax) in line_nets.iter_mut().zip(&line_taxes) {
                *net -= *tax;
            }
        }
        let delivery = o.delivery.as_ref().map(|dc| {
            let class =
                if exempt { None } else { self.tax_classes.get("standard").map(|tc| (tc.code.clone(), tc.percent)) };
            let tax = class.as_ref().map_or(Money::ZERO, |(_, pct)| tax_on(dc.price, *pct, inclusive));
            DeliveryLine { carrier: dc.carrier.clone(), price: dc.price, tax, class }
        });
        Totals::build(Parts {
            tax_inclusive: inclusive,
            currency: o.currency.clone(),
            amounts,
            line_promos,
            line_nets,
            line_taxes,
            line_classes,
            discount_label,
            order_promo,
            delivery,
        })
    }
}

/// Tax at a percentage: on top of an amount, or, when prices include tax,
/// the part of the amount that is tax.
pub fn tax_on(amount: Money, pct: i64, inclusive: bool) -> Money {
    if inclusive { amount.scale(pct, 100 + pct) } else { percent_of(amount, pct) }
}

fn saving(p: &Option<LinePromo>) -> Money {
    p.as_ref().map_or(Money::ZERO, |p| p.saving)
}

impl Totals {
    /// Works out totals from their parts.
    pub fn build(p: Parts) -> Totals {
        let Parts {
            tax_inclusive,
            currency,
            amounts,
            line_promos,
            line_nets,
            line_taxes,
            line_classes,
            discount_label,
            order_promo,
            delivery,
        } = p;
        let subtotal: Money = amounts.iter().zip(&line_promos).map(|(a, p)| *a - saving(p)).sum();
        let lines_net: Money = line_nets.iter().copied().sum();
        // Delivery's price includes its tax when prices do.
        let delivered =
            delivery.as_ref().map_or(Money::ZERO, |d| if tax_inclusive { d.price - d.tax } else { d.price });
        let lines_tax: Money = if tax_inclusive { line_taxes.iter().copied().sum() } else { Money::ZERO };
        let net = lines_net + delivered;
        let mut by_class: std::collections::BTreeMap<String, (i64, Money)> = Default::default();
        let delivery_tax = delivery.as_ref().map(|d| (&d.tax, &d.class));
        for (tax, class) in line_taxes.iter().zip(&line_classes).chain(delivery_tax) {
            if let Some((c, pct)) = class {
                by_class.entry(c.clone()).or_insert((*pct, Money::ZERO)).1 += *tax;
            }
        }
        let taxes: Vec<TaxLine> =
            by_class.into_iter().map(|(class, (percent, amount))| TaxLine { class, percent, amount }).collect();
        let tax: Money = taxes.iter().map(|t| t.amount).sum();
        Totals {
            tax_inclusive,
            currency,
            subtotal,
            discount: subtotal - lines_net - lines_tax,
            discount_label,
            order_promo,
            delivery,
            net,
            line_promos,
            line_nets,
            line_taxes,
            line_classes,
            taxes,
            tax,
            total: net + tax,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocate_largest_remainder() {
        let s = allocate(Money(300), &[Money(750), Money(799), Money(931)]);
        assert_eq!(s.iter().map(|m| m.cents()).sum::<i64>(), 300);
        assert_eq!(allocate(Money(1), &[Money(1), Money(1)]), vec![Money(1), Money(0)]);
    }
}
