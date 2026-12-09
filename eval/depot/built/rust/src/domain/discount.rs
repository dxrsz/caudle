//! Discount codes, and what they take off an order.

use super::Depot;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscountKind {
    /// A whole-number percentage of the order's lines.
    Percent(i64),
    /// A fixed amount off.
    Amount(Money),
}

#[derive(Debug, Clone)]
pub struct Discount {
    pub code: String,
    pub kind: DiscountKind,
    /// The order's lines must come to at least this for the code to apply.
    pub min: Option<Money>,
}

impl Discount {
    /// What this code takes off lines coming to `subtotal`. Never more than
    /// the subtotal.
    pub fn amount_off(&self, subtotal: Money) -> Money {
        if self.min.is_some_and(|m| subtotal < m) {
            return Money::ZERO;
        }
        let off = match self.kind {
            DiscountKind::Percent(p) => percent_of(subtotal, p),
            DiscountKind::Amount(m) => m,
        };
        off.min(subtotal).max(Money::ZERO)
    }
}

/// A whole-number percentage of an amount, rounded to the nearest cent,
/// halves up.
pub fn percent_of(m: Money, pct: i64) -> Money {
    m.scale(pct, 100)
}

/// Discount codes are 1 to 12 capital letters or digits.
pub fn valid_discount_code(s: &str) -> bool {
    (1..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

impl Depot {
    pub fn discount(&self, code: &str) -> Result<&Discount> {
        match self.discounts.get(code) {
            Some(d) => Ok(d),
            None => fail!("no discount {code}"),
        }
    }

    pub fn add_discount(&mut self, d: Discount) -> Result<()> {
        if !valid_discount_code(&d.code) {
            fail!("invalid discount code {}", d.code);
        }
        if self.discounts.contains_key(&d.code) {
            fail!("discount {} already exists", d.code);
        }
        self.made(d.code.clone());
        self.discounts.insert(d.code.clone(), d);
        Ok(())
    }
}
