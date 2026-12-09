//! Snapshots: saved copies of everything, to compare with or go back to.

use std::collections::BTreeMap;
use std::fmt::Debug;

use super::Depot;
use crate::date::Date;
use crate::error::Result;
use crate::fail;

#[derive(Clone)]
pub struct Snapshot {
    pub date: Date,
    /// Everything but the snapshots and the audit log.
    pub state: Box<Depot>,
}

/// How one kind of record differs between a snapshot and now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindDiff {
    pub kind: &'static str,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
}

/// Compares two keyed collections of records.
fn compare<K: Ord, V: Debug>(kind: &'static str, then: &BTreeMap<K, V>, now: &BTreeMap<K, V>) -> KindDiff {
    let added = now.keys().filter(|k| !then.contains_key(k)).count();
    let removed = then.keys().filter(|k| !now.contains_key(k)).count();
    let changed =
        now.iter().filter(|(k, v)| then.get(k).is_some_and(|old| format!("{old:?}") != format!("{v:?}"))).count();
    KindDiff { kind, added, removed, changed }
}

impl Depot {
    /// How many products, customers, orders, invoices and journal entries.
    pub fn record_count(&self) -> usize {
        self.products.len() + self.customers.len() + self.orders.len() + self.invoices.len() + self.ledger.entries.len()
    }

    /// A copy of everything but the snapshots and the audit log.
    fn state_copy(&self) -> Depot {
        let mut copy = self.clone();
        copy.snapshots.clear();
        copy.audit = Default::default();
        copy
    }

    pub fn save_snapshot(&mut self, name: &str) -> Result<()> {
        if name.is_empty() {
            fail!("empty name");
        }
        let snap = Snapshot { date: self.today, state: Box::new(self.state_copy()) };
        self.snapshots.insert(name.to_string(), snap);
        Ok(())
    }

    pub fn snapshot(&self, name: &str) -> Result<&Snapshot> {
        match self.snapshots.get(name) {
            Some(s) => Ok(s),
            None => fail!("no snapshot {name}"),
        }
    }

    /// Puts everything back as it was, keeping the snapshots and the audit
    /// log.
    pub fn restore_snapshot(&mut self, name: &str) -> Result<()> {
        let state = (*self.snapshot(name)?.state).clone();
        let snapshots = std::mem::take(&mut self.snapshots);
        let audit = std::mem::take(&mut self.audit);
        *self = state;
        self.snapshots = snapshots;
        self.audit = audit;
        Ok(())
    }

    pub fn drop_snapshot(&mut self, name: &str) -> Result<()> {
        self.snapshot(name)?;
        self.snapshots.remove(name);
        Ok(())
    }

    /// What has changed since a snapshot, kind by kind.
    pub fn diff_snapshot(&self, name: &str) -> Result<Vec<KindDiff>> {
        let then = &self.snapshot(name)?.state;
        let entries = |d: &Depot| -> BTreeMap<u32, String> {
            d.ledger.entries.iter().map(|e| (e.id, format!("{e:?}"))).collect()
        };
        Ok(vec![
            compare("products", &then.products, &self.products),
            compare("customers", &then.customers, &self.customers),
            compare("orders", &then.orders, &self.orders),
            compare("invoices", &then.invoices, &self.invoices),
            compare("stock", &then.stock, &self.stock),
            compare("journal entries", &entries(then), &entries(self)),
        ])
    }
}
