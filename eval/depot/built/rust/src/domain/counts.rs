//! Stock counts: checking what is really on the shelves.

use std::collections::BTreeMap;

use super::Depot;
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone, Default)]
pub struct Count {
    /// What the system believed was on hand when the count started.
    pub expected: BTreeMap<String, i64>,
    /// What was found.
    pub counted: BTreeMap<String, i64>,
}

impl Count {
    /// Every product in the count: expected or entered, in SKU order.
    pub fn skus(&self) -> Vec<String> {
        let mut v: Vec<String> = self.expected.keys().chain(self.counted.keys()).cloned().collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn expected(&self, sku: &str) -> i64 {
        self.expected.get(sku).copied().unwrap_or(0)
    }
}

impl Depot {
    /// Fails if a count is open at the warehouse: its stock cannot change.
    pub fn ensure_not_counting(&self, wh: &str) -> Result<()> {
        if self.counts.contains_key(wh) {
            fail!("count in progress at {wh}");
        }
        Ok(())
    }

    pub fn count(&self, wh: &str) -> Result<&Count> {
        match self.counts.get(wh) {
            Some(c) => Ok(c),
            None => fail!("no count open at {wh}"),
        }
    }

    /// Starts a count; returns how many products it expects.
    pub fn start_count(&mut self, wh: &str) -> Result<usize> {
        self.warehouse(wh)?;
        if self.counts.contains_key(wh) {
            fail!("a count is already open at {wh}");
        }
        let expected: BTreeMap<String, i64> =
            self.stock.iter().filter(|((w, _), q)| w == wh && **q != 0).map(|((_, s), q)| (s.clone(), *q)).collect();
        let n = expected.len();
        self.counts.insert(wh.to_string(), Count { expected, counted: BTreeMap::new() });
        Ok(n)
    }

    pub fn enter_count(&mut self, wh: &str, sku: &str, qty: i64) -> Result<()> {
        self.count(wh)?;
        self.product(sku)?;
        if self.is_kit(sku) {
            fail!("{sku} is a kit and holds no stock");
        }
        self.counts.get_mut(wh).expect("checked").counted.insert(sku.to_string(), qty);
        Ok(())
    }

    pub fn cancel_count(&mut self, wh: &str) -> Result<()> {
        self.count(wh)?;
        self.counts.remove(wh);
        Ok(())
    }

    /// Adjusts stock to what was counted and closes the count. Returns each
    /// product's (expected, counted) where they differ.
    pub fn finish_count(&mut self, wh: &str) -> Result<Vec<(String, i64, i64)>> {
        let c = self.count(wh)?.clone();
        let missing: Vec<&String> = c.expected.keys().filter(|s| !c.counted.contains_key(*s)).collect();
        if !missing.is_empty() {
            let list: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
            fail!("not counted: {}", list.join(", "));
        }
        for (sku, &counted) in &c.counted {
            let reserved = self.reserved(wh, sku);
            if counted < reserved {
                fail!("{sku} counted {} but {} reserved", self.fmt_qty(sku, counted), self.fmt_qty(sku, reserved));
            }
        }
        self.counts.remove(wh);
        let mut variances = Vec::new();
        for sku in c.skus() {
            let counted = c.counted[&sku];
            let have = self.on_hand(wh, &sku);
            if counted != have {
                self.adjust_stock(wh, &sku, counted - have, "count", None)?;
            }
            if counted != c.expected(&sku) {
                variances.push((sku.clone(), c.expected(&sku), counted));
            }
        }
        Ok(variances)
    }
}
