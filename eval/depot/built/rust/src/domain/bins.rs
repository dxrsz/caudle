//! Bins: where in a warehouse stock is kept, and the order a picker walks.

use std::collections::BTreeMap;

use super::Depot;
use super::order::Order;
use crate::error::Result;
use crate::fail;

/// Where a bin comes in a picker's walk: aisles in order; bays up the odd
/// aisles (A, C, E...) and down the even ones; levels in order.
pub fn walk_key(bin: &str) -> Option<(u32, i64, u32)> {
    let mut parts = bin.split('-');
    let (aisle, bay, level) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || aisle.is_empty() || !aisle.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(bay) || !digits(level) {
        return None;
    }
    let a = aisle.bytes().fold(0u32, |n, b| n * 26 + (b - b'A') as u32 + 1) - 1;
    let bay: i64 = bay.parse().ok()?;
    let bay = if a % 2 == 0 { bay } else { -bay };
    Some((a, bay, level.parse().ok()?))
}

/// What to fetch for an order: (bin, SKU, quantity); a bin of None is stock
/// in no bin.
pub type Pick = (Option<String>, String, i64);

impl Depot {
    pub fn add_bin(&mut self, wh: &str, bin: &str) -> Result<()> {
        self.warehouse(wh)?;
        if walk_key(bin).is_none() {
            fail!("invalid bin {bin}");
        }
        let bins = self.bins.entry(wh.to_string()).or_default();
        if !bins.insert(bin.to_string()) {
            fail!("bin {bin} already exists at {wh}");
        }
        Ok(())
    }

    /// How much of a product at a warehouse is in bins.
    pub fn binned(&self, wh: &str, sku: &str) -> i64 {
        self.bin_stock.iter().filter(|((w, _, s), _)| w == wh && s == sku).map(|(_, q)| *q).sum()
    }

    /// Puts stock that is on hand but in no bin into a bin; returns what the
    /// bin now holds.
    pub fn put_away(&mut self, wh: &str, sku: &str, bin: &str, qty: i64) -> Result<i64> {
        self.warehouse(wh)?;
        self.product(sku)?;
        if !self.bins.get(wh).is_some_and(|b| b.contains(bin)) {
            fail!("no bin {bin} at {wh}");
        }
        let loose = self.on_hand(wh, sku) - self.binned(wh, sku);
        if qty > loose {
            fail!("only {} of {sku} not in a bin", self.fmt_qty(sku, loose.max(0)));
        }
        let q = self.bin_stock.entry((wh.to_string(), bin.to_string(), sku.to_string())).or_insert(0);
        *q += qty;
        Ok(*q)
    }

    /// A product's bins at a warehouse that hold some, in walking order.
    fn bins_holding(&self, wh: &str, sku: &str) -> Vec<(String, i64)> {
        let mut v: Vec<(String, i64)> = self
            .bin_stock
            .iter()
            .filter(|((w, _, s), q)| w == wh && s == sku && **q > 0)
            .map(|((_, b, _), q)| (b.clone(), *q))
            .collect();
        v.sort_by_key(|(b, _)| walk_key(b));
        v
    }

    /// What to fetch for what is reserved on an order, in walking order:
    /// each product is taken from its bins in turn, then from no bin.
    pub fn pick_list(&self, o: &Order) -> Vec<Pick> {
        match o.warehouse.as_deref() {
            Some(wh) => self.pick_list_at(o, wh),
            None => Vec::new(),
        }
    }

    /// What to fetch at one warehouse for what is reserved there.
    pub fn pick_list_at(&self, o: &Order, wh: &str) -> Vec<Pick> {
        // Products in the order their lines come, with how many to fetch.
        let mut wanted: Vec<(String, i64)> = Vec::new();
        for r in o.lines.iter().flat_map(|l| l.reservations.iter()).filter(|r| r.wh == wh) {
            match wanted.iter_mut().find(|(s, _)| *s == r.sku) {
                Some(e) => e.1 += r.qty,
                None => wanted.push((r.sku.clone(), r.qty)),
            }
        }
        let mut picks: Vec<(Option<(u32, i64, u32)>, usize, Pick)> = Vec::new();
        for (i, (sku, mut need)) in wanted.into_iter().enumerate() {
            for (bin, have) in self.bins_holding(wh, &sku) {
                if need == 0 {
                    break;
                }
                let take = have.min(need);
                need -= take;
                picks.push((walk_key(&bin), i, (Some(bin), sku.clone(), take)));
            }
            if need > 0 {
                picks.push((None, i, (None, sku, need)));
            }
        }
        // Bins in walking order, then stock in no bin.
        picks.sort_by_key(|a| (a.0.is_none(), a.0, a.1));
        picks.into_iter().map(|p| p.2).collect()
    }

    /// Takes picked stock out of its bins.
    pub fn take_from_bins(&mut self, wh: &str, picks: &[Pick]) {
        for (bin, sku, qty) in picks {
            if let Some(bin) = bin {
                let key = (wh.to_string(), bin.clone(), sku.clone());
                if let Some(q) = self.bin_stock.get_mut(&key) {
                    *q -= qty;
                    if *q <= 0 {
                        self.bin_stock.remove(&key);
                    }
                }
            }
        }
    }

    /// Keeps bins from holding more than is on hand, emptying them from the
    /// far end of the walk.
    pub fn fit_bins(&mut self, wh: &str, sku: &str) {
        let mut over = self.binned(wh, sku) - self.on_hand(wh, sku).max(0);
        if over <= 0 {
            return;
        }
        let mut bins = self.bins_holding(wh, sku);
        bins.reverse();
        for (bin, have) in bins {
            if over == 0 {
                break;
            }
            let take = have.min(over);
            over -= take;
            self.take_from_bins(wh, &[(Some(bin), sku.to_string(), take)]);
        }
    }

    /// Stock in each bin at a warehouse, by bin then SKU.
    pub fn bin_contents(&self, wh: &str) -> BTreeMap<(String, String), i64> {
        self.bin_stock
            .iter()
            .filter(|((w, _, _), q)| w == wh && **q > 0)
            .map(|((_, b, s), q)| ((b.clone(), s.clone()), *q))
            .collect()
    }
}
