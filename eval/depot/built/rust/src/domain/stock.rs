use super::Depot;
use super::ledger::{self, AccountCode};
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone)]
pub struct Warehouse {
    pub code: String,
    pub name: String,
    pub place: Option<String>,
}

/// A warehouse code is 2 to 6 capital letters.
pub fn valid_warehouse_code(s: &str) -> bool {
    (2..=6).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase())
}

/// One change to stock, kept for the record.
#[allow(dead_code)] // A history kept for reports to come.
#[derive(Debug, Clone)]
pub struct Movement {
    pub warehouse: String,
    pub sku: String,
    pub change: i64,
    pub reason: String,
}

impl Depot {
    pub fn warehouse(&self, code: &str) -> Result<&Warehouse> {
        match self.warehouses.get(code) {
            Some(w) => Ok(w),
            None => fail!("no warehouse {code}"),
        }
    }

    pub fn add_warehouse(&mut self, w: Warehouse) -> Result<()> {
        if self.warehouses.contains_key(&w.code) {
            fail!("warehouse {} already exists", w.code);
        }
        self.made(w.code.clone());
        self.warehouses.insert(w.code.clone(), w);
        Ok(())
    }

    pub fn on_hand(&self, wh: &str, sku: &str) -> i64 {
        self.stock.get(&(wh.to_string(), sku.to_string())).copied().unwrap_or(0)
    }

    /// Total on hand for a product across all warehouses.
    pub fn total_on_hand(&self, sku: &str) -> i64 {
        self.stock.iter().filter(|((_, s), _)| s == sku).map(|(_, q)| *q).sum()
    }

    /// Checks that a change can be applied without going below zero.
    pub fn check_stock_change(&self, wh: &str, sku: &str, change: i64) -> Result<()> {
        self.warehouse(wh)?;
        self.product(sku)?;
        if self.is_kit(sku) {
            fail!("{sku} is a kit and holds no stock");
        }
        let have = self.on_hand(wh, sku);
        let reserved = self.reserved(wh, sku);
        if have - reserved + change < 0 {
            if reserved > 0 {
                fail!("only {} available", self.fmt_qty(sku, have - reserved));
            }
            fail!("only {} on hand", self.fmt_qty(sku, have));
        }
        Ok(())
    }

    /// Applies a change to stock and returns the new amount on hand.
    pub fn change_stock(&mut self, wh: &str, sku: &str, change: i64, reason: &str) -> Result<i64> {
        self.check_stock_change(wh, sku, change)?;
        Ok(self.apply_stock_change(wh, sku, change, reason))
    }

    /// Applies a change to stock without checking it, returning the new
    /// amount on hand.
    fn apply_stock_change(&mut self, wh: &str, sku: &str, change: i64, reason: &str) -> i64 {
        let key = (wh.to_string(), sku.to_string());
        let q = self.stock.entry(key.clone()).or_insert(0);
        *q += change;
        let now = *q;
        if now == 0 {
            self.stock.remove(&key);
        }
        self.movements.push(Movement {
            warehouse: wh.to_string(),
            sku: sku.to_string(),
            change,
            reason: reason.to_string(),
        });
        if change > 0 {
            self.fill_backorders(wh, sku);
        } else {
            self.fit_bins(wh, sku);
        }
        now
    }

    /// Moves stock between warehouses; returns the new amounts at each.
    pub fn move_stock(&mut self, from: &str, to: &str, sku: &str, qty: i64) -> Result<(i64, i64)> {
        self.warehouse(from)?;
        self.warehouse(to)?;
        self.ensure_not_counting(from)?;
        self.ensure_not_counting(to)?;
        if from == to {
            fail!("cannot move stock to the same warehouse");
        }
        self.check_stock_change(from, sku, -qty)?;
        let picks = self.pick_removal(from, sku, qty, None)?;
        self.take_from_lots(from, sku, &picks);
        for (lot, n) in &picks {
            if let Some(name) = lot {
                let expires = self.lot_expiry(from, sku, name);
                self.change_lot(to, sku, name, expires, *n);
            }
        }
        let a = self.change_stock(from, sku, -qty, &format!("move to {to}"))?;
        let b = self.change_stock(to, sku, qty, &format!("move from {from}"))?;
        Ok((a, b))
    }
}

impl Depot {
    /// Folds stock coming in, worth `value`, into the product's average
    /// cost. Rounding the average to the cent makes the stock worth a little
    /// more or less than the books say; the difference is posted so the two
    /// agree.
    pub fn absorb(&mut self, sku: &str, qty: i64, value: Money) {
        let Ok(p) = self.product(sku) else { return };
        let avg = p.cost;
        let held = self.total_on_hand(sku).max(0);
        if held + qty <= 0 {
            return;
        }
        let before = avg * held + value;
        let new_avg = before.scale(1, held + qty);
        self.product_mut(sku).expect("checked").cost = new_avg;
        let diff = new_avg * (held + qty) - before;
        let memo = format!("revalue {sku}");
        if diff > Money::ZERO {
            self.post(memo, &[(ledger::INVENTORY, diff)], &[(ledger::STOCK_ADJUSTMENTS, diff)]);
        } else if diff < Money::ZERO {
            self.post(memo, &[(ledger::STOCK_ADJUSTMENTS, -diff)], &[(ledger::INVENTORY, -diff)]);
        }
    }

    /// Takes stock in at a cost, folding it into the product's average cost:
    /// the value of all stock now held divided by the quantity, rounded to
    /// the cent. Without a cost the stock comes in at the current average.
    /// The value is posted to Inventory against `source` (Payables for a
    /// purchase, Stock adjustments otherwise).
    pub fn receive_stock(
        &mut self,
        wh: &str,
        sku: &str,
        qty: i64,
        cost: Option<Money>,
        lot: Option<(&str, Option<Date>)>,
        source: AccountCode,
        memo: &str,
    ) -> Result<i64> {
        self.check_stock_change(wh, sku, qty)?;
        self.ensure_not_counting(wh)?;
        let avg = self.product(sku)?.cost;
        let value = cost.unwrap_or(avg) * qty;
        self.absorb(sku, qty, value);
        if let Some((name, expires)) = lot {
            self.change_lot(wh, sku, name, expires, qty);
        }
        let n = self.change_stock(wh, sku, qty, memo)?;
        self.post(memo, &[(ledger::INVENTORY, value)], &[(source, value)]);
        Ok(n)
    }

    /// Adds or takes away stock by hand, at average cost.
    /// With a lot named, the change is to that lot.
    /// Stock may go below zero this way when the `stock.negative` setting
    /// allows it.
    pub fn adjust_stock(&mut self, wh: &str, sku: &str, change: i64, reason: &str, lot: Option<&str>) -> Result<i64> {
        self.ensure_not_counting(wh)?;
        let negative_ok = self.config.stock_negative && lot.is_none();
        if negative_ok {
            self.check_stock_change(wh, sku, 0)?;
        } else {
            self.check_stock_change(wh, sku, change)?;
        }
        if change < 0 {
            let picks = self.pick_removal(wh, sku, -change, lot)?;
            self.take_from_lots(wh, sku, &picks);
        } else if let Some(name) = lot {
            let expires = self.lot_expiry(wh, sku, name);
            self.change_lot(wh, sku, name, expires, change);
        }
        let n = self.apply_stock_change(wh, sku, change, reason);
        let value = self.product(sku)?.cost * change.abs();
        let memo = format!("adjust {wh} {sku} {reason}");
        if change > 0 {
            self.post(memo, &[(ledger::INVENTORY, value)], &[(ledger::STOCK_ADJUSTMENTS, value)]);
        } else {
            self.post(memo, &[(ledger::STOCK_ADJUSTMENTS, value)], &[(ledger::INVENTORY, value)]);
        }
        Ok(n)
    }
}
