//! Promotions: buy-N-get-M-free on a product, and spend-and-save on orders.

use std::fmt;

use super::Depot;
use super::discount::percent_of;
use super::order::{Order, OrderLine};
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromoKind {
    /// M free with every N bought of one product.
    Buy { sku: String, n: i64, m: i64 },
    /// P percent off an order whose lines come to at least `min`.
    Spend { min: Money, percent: i64 },
}

#[derive(Debug, Clone)]
pub struct Promo {
    pub name: String,
    pub kind: PromoKind,
    pub from: Option<Date>,
    pub to: Option<Date>,
}

impl Promo {
    pub fn active_on(&self, d: Date) -> bool {
        self.from.is_none_or(|f| d >= f) && self.to.is_none_or(|t| d <= t)
    }

    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            PromoKind::Buy { .. } => "buy",
            PromoKind::Spend { .. } => "spend",
        }
    }

    /// What a `buy` promotion saves on an order line.
    pub fn line_saving(&self, l: &OrderLine) -> Money {
        let PromoKind::Buy { sku, n, m } = &self.kind else { return Money::ZERO };
        if *sku != l.sku {
            return Money::ZERO;
        }
        let free = (l.qty / (n + m)) * m;
        let gross = l.price * free;
        gross - percent_of(gross, l.disc_pct)
    }

    /// What a `spend` promotion takes off lines coming to `subtotal`.
    pub fn order_saving(&self, subtotal: Money) -> Money {
        match self.kind {
            PromoKind::Spend { min, percent } if subtotal >= min => percent_of(subtotal, percent).min(subtotal),
            _ => Money::ZERO,
        }
    }
}

impl fmt::Display for PromoKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PromoKind::Buy { sku, n, m } => write!(f, "buy {n} {sku} get {m} free"),
            PromoKind::Spend { min, percent } => write!(f, "spend {min} get {percent}% off"),
        }
    }
}

/// Promotion names are lower-case letters, digits and `-`.
pub fn valid_promo_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Depot {
    pub fn add_promo(&mut self, p: Promo) -> Result<()> {
        if !valid_promo_name(&p.name) {
            fail!("invalid promotion name {}", p.name);
        }
        if self.promos.contains_key(&p.name) {
            fail!("promotion {} already exists", p.name);
        }
        if let PromoKind::Buy { sku, .. } = &p.kind {
            self.product(sku)?;
        }
        self.made(p.name.clone());
        self.promos.insert(p.name.clone(), p);
        Ok(())
    }

    pub fn remove_promo(&mut self, name: &str) -> Result<Promo> {
        match self.promos.remove(name) {
            Some(p) => Ok(p),
            None => fail!("no promotion {name}"),
        }
    }

    /// The `buy` promotion worth most on a line, and what it saves.
    pub fn best_line_promo(&self, o: &Order, l: &OrderLine) -> Option<(&Promo, Money)> {
        let mut best: Option<(&Promo, Money)> = None;
        for p in self.promos.values().filter(|p| p.active_on(o.created)) {
            let s = p.line_saving(l);
            if s > Money::ZERO && best.is_none_or(|(_, b)| s > b) {
                best = Some((p, s));
            }
        }
        best
    }

    /// The `spend` promotion worth most on an order, and what it saves.
    pub fn best_order_promo(&self, o: &Order, subtotal: Money) -> Option<(&Promo, Money)> {
        let mut best: Option<(&Promo, Money)> = None;
        for p in self.promos.values().filter(|p| p.active_on(o.created)) {
            let s = p.order_saving(subtotal);
            if s > Money::ZERO && best.is_none_or(|(_, b)| s > b) {
                best = Some((p, s));
            }
        }
        best
    }
}
