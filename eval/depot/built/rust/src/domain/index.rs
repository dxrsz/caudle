//! Indexes kept beside the records so that busy lookups stay quick: which
//! orders hold stock, and each order's and customer's invoices. They are
//! updated wherever the records they follow change.

use std::collections::{BTreeMap, BTreeSet};

use super::Depot;
use super::invoice::Invoice;

#[derive(Debug, Clone, Default)]
pub struct Indexes {
    /// Orders that hold reserved stock.
    pub holding: BTreeSet<u32>,
    /// Invoice ids by order.
    pub by_order: BTreeMap<u32, Vec<u32>>,
    /// Invoice ids by customer.
    pub by_customer: BTreeMap<u32, Vec<u32>>,
}

impl Depot {
    /// Notes whether an order now holds reserved stock.
    pub fn note_holding(&mut self, order: u32) {
        let holds = self.orders.get(&order).is_some_and(|o| o.holds_reservation());
        if holds {
            self.idx.holding.insert(order);
        } else {
            self.idx.holding.remove(&order);
        }
    }

    /// The orders that hold reserved stock.
    pub fn holding_orders(&self) -> impl Iterator<Item = &super::Order> {
        self.idx.holding.iter().filter_map(|id| self.orders.get(id))
    }

    /// Stores a new invoice.
    pub fn insert_invoice(&mut self, inv: Invoice) {
        if let Some(o) = inv.order {
            self.idx.by_order.entry(o).or_default().push(inv.id);
        }
        self.idx.by_customer.entry(inv.customer).or_default().push(inv.id);
        self.invoices.insert(inv.id, inv);
    }

    pub fn invoices_for_order(&self, order: u32) -> impl Iterator<Item = &Invoice> {
        self.idx.by_order.get(&order).into_iter().flatten().filter_map(|id| self.invoices.get(id))
    }

    pub fn invoices_for_customer(&self, cust: u32) -> impl Iterator<Item = &Invoice> {
        self.idx.by_customer.get(&cust).into_iter().flatten().filter_map(|id| self.invoices.get(id))
    }

    /// Follows a customer's invoices to the customer they are merged into.
    pub fn reindex_customer(&mut self, from: u32, into: u32) {
        if let Some(mut ids) = self.idx.by_customer.remove(&from) {
            let list = self.idx.by_customer.entry(into).or_default();
            list.append(&mut ids);
            list.sort();
        }
    }
}
