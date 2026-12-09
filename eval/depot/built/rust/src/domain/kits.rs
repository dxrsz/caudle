//! Kits: products made up of other products. A kit holds no stock; ordering
//! one reserves and ships its components.

use super::Depot;
use super::lots::Reservation;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

impl Depot {
    pub fn is_kit(&self, sku: &str) -> bool {
        self.products.get(sku).is_some_and(|p| p.kit.is_some())
    }

    /// The ordinary products one of `sku` is made of, with how many of each,
    /// following kits inside kits. An ordinary product is made of itself.
    pub fn components(&self, sku: &str) -> Vec<(String, i64)> {
        let mut out: Vec<(String, i64)> = Vec::new();
        self.add_components(sku, 1, &mut out);
        out
    }

    fn add_components(&self, sku: &str, times: i64, out: &mut Vec<(String, i64)>) {
        match self.products.get(sku).and_then(|p| p.kit.as_ref()) {
            Some(parts) => {
                for (c, n) in parts {
                    self.add_components(c, times * n, out);
                }
            }
            None => match out.iter_mut().find(|(s, _)| s == sku) {
                Some(e) => e.1 += times,
                None => out.push((sku.to_string(), times)),
            },
        }
    }

    /// Whether `sku` is `target` or contains it, through any depth of kits.
    fn contains(&self, sku: &str, target: &str) -> bool {
        sku == target
            || self
                .products
                .get(sku)
                .and_then(|p| p.kit.as_ref())
                .is_some_and(|parts| parts.iter().any(|(c, _)| self.contains(c, target)))
    }

    pub fn define_kit(&mut self, sku: &str, parts: Vec<(String, i64)>) -> Result<()> {
        self.product(sku)?;
        for (c, _) in &parts {
            self.product(c)?;
            if self.contains(c, sku) {
                fail!("kit {sku} cannot contain itself");
            }
        }
        if self.total_on_hand(sku) != 0 {
            fail!("product {sku} has stock");
        }
        self.product_mut(sku)?.kit = Some(parts);
        Ok(())
    }

    /// What open orders could have of a product at a warehouse, beyond those
    /// `pending`: for a kit, how many complete kits its components make.
    pub fn available_with(&self, wh: &str, sku: &str, pending: &[Reservation]) -> i64 {
        if !self.is_kit(sku) {
            return self.unit_available(wh, sku, pending);
        }
        self.components(sku).iter().map(|(c, n)| self.unit_available(wh, c, pending) / n).min().unwrap_or(0)
    }

    pub fn available(&self, wh: &str, sku: &str) -> i64 {
        self.available_with(wh, sku, &[])
    }

    /// Reserves `qty` of a product (a kit's components, for a kit), beyond
    /// those `pending`. The caller has checked enough is available.
    pub fn reserve(&self, wh: &str, sku: &str, qty: i64, pending: &[Reservation]) -> Vec<Reservation> {
        let mut out = Vec::new();
        for (c, n) in self.components(sku) {
            let mut all = pending.to_vec();
            all.extend(out.iter().cloned());
            out.extend(self.allocate_lots(wh, &c, qty * n, &all));
        }
        out
    }

    /// A product's cost: its average cost, or for a kit the cost of its
    /// components.
    pub fn product_cost(&self, sku: &str) -> Money {
        match self.products.get(sku) {
            Some(p) => match &p.kit {
                Some(parts) => parts.iter().map(|(c, n)| self.product_cost(c) * *n).sum(),
                None => p.cost,
            },
            None => Money::ZERO,
        }
    }
}
