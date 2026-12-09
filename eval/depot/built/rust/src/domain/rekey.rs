//! Merging customers and renaming products: changing a key everywhere it
//! is used.

use std::collections::BTreeMap;

use super::Depot;
use super::promo::PromoKind;
use crate::error::Result;
use crate::fail;

/// Renames keys of a map that are, or contain, a SKU.
fn rekey<K: Ord + Clone, V>(map: &mut BTreeMap<K, V>, change: impl Fn(&K) -> Option<K>) {
    let moves: Vec<(K, K)> = map.keys().filter_map(|k| change(k).map(|n| (k.clone(), n))).collect();
    for (old, new) in moves {
        if let Some(v) = map.remove(&old) {
            map.insert(new, v);
        }
    }
}

impl Depot {
    /// Folds one customer into another: everything that named FROM names
    /// INTO, and FROM goes. INTO's own settings stay.
    pub fn merge_customers(&mut self, from: &str, into: &str) -> Result<()> {
        let (a, b) = (self.customer(from)?, self.customer(into)?);
        if a.id == b.id {
            fail!("cannot merge a customer into itself");
        }
        if a.currency != b.currency {
            fail!("{from} and {into} use different currencies");
        }
        let (old, new) = (a.id, b.id);
        for o in self.orders.values_mut().filter(|o| o.customer == old) {
            o.customer = new;
        }
        for i in self.invoices.values_mut().filter(|i| i.customer == old) {
            i.customer = new;
        }
        self.reindex_customer(old, new);
        for p in self.payments.values_mut().filter(|p| p.customer == old) {
            p.customer = new;
        }
        for r in self.returns.values_mut().filter(|r| r.customer == old) {
            r.customer = new;
        }
        for s in self.standing_orders.values_mut().filter(|s| s.customer == old) {
            s.customer = new;
        }
        for s in self.lot_shipments.iter_mut().filter(|s| s.customer == old) {
            s.customer = new;
        }
        if let Some(c) = self.credits.remove(&old) {
            *self.credits.entry(new).or_default() += c;
        }
        self.customers.remove(&old);
        let key = |id: u32| ("customer".to_string(), super::customer::customer_code(id));
        self.move_annotations(&key(old), &key(new));
        Ok(())
    }

    /// Changes a SKU everywhere it appears.
    pub fn rename_product(&mut self, old: &str, new: &str) -> Result<()> {
        self.product(old)?;
        if self.products.contains_key(new) {
            fail!("product {new} already exists");
        }
        let (o, n) = (old.to_string(), new.to_string());
        let swap = |s: &mut String| {
            if *s == o {
                *s = n.clone();
            }
        };

        let mut p = self.products.remove(old).expect("checked");
        p.sku = n.clone();
        self.products.insert(n.clone(), p);
        for p in self.products.values_mut() {
            for (c, _) in p.kit.iter_mut().flatten() {
                swap(c);
            }
        }
        rekey(&mut self.price_lists, |k| (*k == o).then(|| n.clone()));
        rekey(&mut self.stock, |(w, s)| (*s == o).then(|| (w.clone(), n.clone())));
        rekey(&mut self.lots, |(w, s)| (*s == o).then(|| (w.clone(), n.clone())));
        rekey(&mut self.bin_stock, |(w, b, s)| (*s == o).then(|| (w.clone(), b.clone(), n.clone())));
        for m in &mut self.movements {
            swap(&mut m.sku);
        }
        for s in &mut self.lot_shipments {
            swap(&mut s.sku);
        }
        for pr in self.promos.values_mut() {
            if let PromoKind::Buy { sku, .. } = &mut pr.kind {
                swap(sku);
            }
        }
        for ord in self.orders.values_mut() {
            for l in &mut ord.lines {
                swap(&mut l.sku);
                for r in &mut l.reservations {
                    swap(&mut r.sku);
                }
            }
        }
        for inv in self.invoices.values_mut() {
            for l in &mut inv.lines {
                swap(&mut l.sku);
            }
            for lp in inv.totals.line_promos.iter_mut().flatten() {
                swap(&mut lp.sku);
            }
        }
        for po in self.purchase_orders.values_mut() {
            for l in &mut po.lines {
                swap(&mut l.sku);
            }
        }
        for r in self.returns.values_mut() {
            swap(&mut r.sku);
        }
        for s in self.standing_orders.values_mut() {
            for (sku, _) in &mut s.items {
                swap(sku);
            }
        }
        for c in self.counts.values_mut() {
            rekey(&mut c.expected, |k| (*k == o).then(|| n.clone()));
            rekey(&mut c.counted, |k| (*k == o).then(|| n.clone()));
        }
        self.move_annotations(&("product".to_string(), o.clone()), &("product".to_string(), n.clone()));
        Ok(())
    }
}
