//! Demand history, forecasts, and what to buy.

use super::Depot;
use super::purchasing::PoStatus;
use crate::date::Month;

/// What to buy of a product.
#[derive(Debug, Clone)]
pub struct Suggestion {
    pub sku: String,
    pub available: i64,
    pub on_order: i64,
    pub reorder: i64,
    pub forecast: i64,
    pub suggest: i64,
    pub supplier: Option<u32>,
}

impl Depot {
    /// Quantity shipped in a month, less what came back in it.
    pub fn demand(&self, sku: &str, m: Month) -> i64 {
        let shipped: i64 = self
            .invoices
            .values()
            .filter(|i| Month::of(i.date) == m)
            .flat_map(|i| i.lines.iter())
            .filter(|l| l.sku == sku)
            .map(|l| l.qty)
            .sum();
        let returned: i64 =
            self.returns.values().filter(|r| r.sku == sku && Month::of(r.date) == m).map(|r| r.qty).sum();
        shipped - returned
    }

    /// The six whole months before this one, oldest first, with demand.
    pub fn demand_history(&self, sku: &str) -> Vec<(Month, i64)> {
        let this = Month::of(self.today);
        (1..=6).rev().map(|back| this.minus(back)).map(|m| (m, self.demand(sku, m))).collect()
    }

    /// The average demand of the last three whole months, rounded down.
    pub fn forecast(&self, sku: &str) -> i64 {
        let h = self.demand_history(sku);
        h[3..].iter().map(|(_, q)| q).sum::<i64>().div_euclid(3)
    }

    /// Quantity still to come on purchase orders.
    pub fn on_purchase_order(&self, sku: &str) -> i64 {
        self.purchase_orders
            .values()
            .filter(|p| matches!(p.status, PoStatus::Draft | PoStatus::Sent | PoStatus::PartReceived))
            .flat_map(|p| p.lines.iter())
            .filter(|l| l.sku == sku)
            .map(|l| l.outstanding())
            .sum()
    }

    /// Products below their reorder level, counting what is on order, and
    /// how many to buy: up to the level, plus the forecast over the lead
    /// time, in whole cases.
    pub fn reorder_suggestions(&self) -> Vec<Suggestion> {
        let mut out = Vec::new();
        for p in self.products.values().filter(|p| p.reorder > 0 && p.kit.is_none()) {
            let available: i64 = self.warehouses.keys().map(|wh| self.available(wh, &p.sku)).sum();
            let on_order = self.on_purchase_order(&p.sku);
            if available + on_order >= p.reorder {
                continue;
            }
            let forecast = self.forecast(&p.sku);
            let lead = (forecast * p.lead_time + 29).div_euclid(30);
            let mut suggest = p.reorder - available - on_order + lead;
            if p.pack > 1 {
                suggest = (suggest + p.pack - 1) / p.pack * p.pack;
            }
            out.push(Suggestion {
                sku: p.sku.clone(),
                available,
                on_order,
                reorder: p.reorder,
                forecast,
                suggest,
                supplier: p.supplier,
            });
        }
        out
    }
}
