//! Aged debt: unpaid balances by how late they are.

use super::Depot;
use crate::money::Money;

pub const BUCKETS: [&str; 5] = ["current", "1-30", "31-60", "61-90", "over 90"];

/// Which bucket a balance falls in, by days past due.
pub fn bucket(days_late: i64) -> usize {
    match days_late {
        ..=0 => 0,
        1..=30 => 1,
        31..=60 => 2,
        61..=90 => 3,
        _ => 4,
    }
}

impl Depot {
    /// A customer's unpaid balances by bucket.
    pub fn aging(&self, cust: u32) -> [Money; 5] {
        let mut b = [Money::ZERO; 5];
        for id in self.unpaid_invoices(cust) {
            let inv = &self.invoices[&id];
            b[bucket(self.today.days_since(inv.due))] += inv.balance();
        }
        b
    }
}
