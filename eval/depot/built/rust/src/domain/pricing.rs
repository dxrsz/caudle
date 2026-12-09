//! What a customer pays: base prices, tier prices and quantity breaks.

use std::collections::BTreeMap;
use std::fmt;

use super::Depot;
use super::timeline::Timeline;
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

/// A customer's price tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub enum Tier {
    #[default]
    Retail,
    Trade,
    Key,
}

impl Tier {
    pub fn parse(s: &str) -> Result<Tier> {
        Ok(match s {
            "retail" => Tier::Retail,
            "trade" => Tier::Trade,
            "key" => Tier::Key,
            _ => fail!("invalid tier {s}"),
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Retail => "retail",
            Tier::Trade => "trade",
            Tier::Key => "key",
        }
    }
}

impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

/// Special prices set for one product beyond its base price.
#[derive(Debug, Clone, Default)]
pub struct PriceList {
    /// Tier prices over time.
    pub tiers: BTreeMap<Tier, Timeline>,
    /// Price by minimum quantity on one order line.
    pub breaks: BTreeMap<i64, Money>,
}

impl Depot {
    /// Sets a tier's price from a day on.
    pub fn set_tier_price(&mut self, sku: &str, tier: Tier, price: Money, from: Date) -> Result<()> {
        self.product(sku)?;
        self.price_lists.entry(sku.to_string()).or_default().tiers.entry(tier).or_default().set(from, price);
        Ok(())
    }

    /// Sets the base price from a day on; returns the price it replaces
    /// on that day.
    pub fn set_base_price(&mut self, sku: &str, price: Money, from: Date) -> Result<Money> {
        let p = self.product_mut(sku)?;
        let old = p.price_on(from);
        p.prices.set(from, price);
        Ok(old)
    }

    /// A tier's price on a day, if it has one.
    pub fn tier_price(&self, sku: &str, tier: Tier, day: Date) -> Option<Money> {
        self.price_lists.get(sku)?.tiers.get(&tier)?.at(day)
    }

    pub fn set_price_break(&mut self, sku: &str, min_qty: i64, price: Money) -> Result<()> {
        self.product(sku)?;
        self.price_lists.entry(sku.to_string()).or_default().breaks.insert(min_qty, price);
        Ok(())
    }

    pub fn clear_prices(&mut self, sku: &str) -> Result<()> {
        self.product(sku)?;
        self.price_lists.remove(sku);
        Ok(())
    }

    /// The unit price a customer of a tier pays for a quantity on one line,
    /// as on a day: the lowest of the base price, the tier price and any
    /// break reached.
    pub fn unit_price(&self, sku: &str, tier: Tier, qty: i64, day: Date) -> Result<Money> {
        let mut best = self.product(sku)?.price_on(day);
        if let Some(p) = self.tier_price(sku, tier, day) {
            best = best.min(p);
        }
        if let Some(pl) = self.price_lists.get(sku) {
            for (_, &p) in pl.breaks.range(..=qty) {
                best = best.min(p);
            }
        }
        Ok(best)
    }
}
