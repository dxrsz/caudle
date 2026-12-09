//! Business events, the rules that turn them into messages, and the outbox.

use super::Depot;
use crate::date::Date;
use crate::error::Result;
use crate::fail;

/// Something that happened, that rules may tell people about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    OrderConfirmed(u32),
    OrderShipped(u32),
    InvoiceRaised(u32),
    PaymentReceived(u32),
    BackorderFilled { order: u32, sku: String, qty: i64 },
    ReturnCreated(u32),
    StockLow { wh: String, sku: String, available: i64 },
}

pub const EVENT_NAMES: [&str; 7] = [
    "order.confirmed",
    "order.shipped",
    "invoice.raised",
    "payment.received",
    "backorder.filled",
    "return.created",
    "stock.low",
];

impl Event {
    pub fn name(&self) -> &'static str {
        match self {
            Event::OrderConfirmed(_) => "order.confirmed",
            Event::OrderShipped(_) => "order.shipped",
            Event::InvoiceRaised(_) => "invoice.raised",
            Event::PaymentReceived(_) => "payment.received",
            Event::BackorderFilled { .. } => "backorder.filled",
            Event::ReturnCreated(_) => "return.created",
            Event::StockLow { .. } => "stock.low",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub no: u32,
    pub event: String,
    pub to: String,
    pub text: String,
    pub when: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub no: u32,
    pub date: Date,
    pub to: String,
    pub event: String,
    pub text: String,
}

impl Depot {
    /// Notes that something happened.
    pub fn emit(&mut self, e: Event) {
        self.events.push(e);
    }

    pub fn add_rule(&mut self, event: &str, to: &str, text: &str, when: Option<String>) -> Result<u32> {
        if !EVENT_NAMES.contains(&event) {
            fail!("unknown event {event}");
        }
        self.last_rule_no += 1;
        let no = self.last_rule_no;
        let rule = Rule { no, event: event.to_string(), to: to.to_string(), text: text.to_string(), when };
        self.rules.push(rule);
        Ok(no)
    }

    pub fn remove_rule(&mut self, no: u32) -> Result<()> {
        let Some(i) = self.rules.iter().position(|r| r.no == no) else { fail!("no rule {no}") };
        self.rules.remove(i);
        Ok(())
    }

    pub fn send(&mut self, to: &str, event: &str, text: String) {
        self.last_message_no += 1;
        let no = self.last_message_no;
        let m = Message { no, date: self.today, to: to.to_string(), event: event.to_string(), text };
        self.outbox.push(m);
    }

    /// Products with a reorder point, and their available stock at each
    /// warehouse, to compare after a command for `stock.low`.
    pub fn stock_levels(&self) -> Vec<(String, String, i64)> {
        let mut v = Vec::new();
        for p in self.products.values().filter(|p| p.reorder > 0) {
            for wh in self.warehouses.keys() {
                v.push((wh.clone(), p.sku.clone(), self.available(wh, &p.sku)));
            }
        }
        v
    }

    /// Raises `stock.low` where available stock has fallen below the
    /// reorder point since `before`.
    pub fn check_stock_levels(&mut self, before: &[(String, String, i64)]) {
        for (wh, sku, was) in before {
            let reorder = self.products.get(sku).map_or(0, |p| p.reorder);
            let now = self.available(wh, sku);
            if *was >= reorder && now < reorder {
                self.emit(Event::StockLow { wh: wh.clone(), sku: sku.clone(), available: now });
            }
        }
    }
}
