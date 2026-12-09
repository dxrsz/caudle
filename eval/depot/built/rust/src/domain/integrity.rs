//! Checking that the books agree with themselves.

use super::Depot;
use super::currency::Rate;
use super::payment::Allocation;
use super::{ids, ledger};
use crate::money::Money;

impl Depot {
    /// Everything that does not add up, one line each.
    pub fn integrity_problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        self.check_stock(&mut p);
        self.check_reservations(&mut p);
        self.check_journal(&mut p);
        self.check_balances(&mut p);
        self.check_references(&mut p);
        p
    }

    fn check_stock(&self, p: &mut Vec<String>) {
        for ((wh, sku), &q) in &self.stock {
            if q < 0 && !self.config.stock_negative {
                p.push(format!("stock {wh} {sku}: on hand {} is below zero", self.fmt_qty(sku, q)));
            }
            let r = self.reserved(wh, sku);
            if r > q && r > 0 {
                let (r, q) = (self.fmt_qty(sku, r), self.fmt_qty(sku, q));
                p.push(format!("stock {wh} {sku}: reserved {r} is more than on hand {q}"));
            }
        }
    }

    fn check_reservations(&self, p: &mut Vec<String>) {
        for o in self.orders.values().filter(|o| o.holds_reservation()) {
            for l in &o.lines {
                let held: i64 = l.reservations.iter().filter(|r| r.sku == l.sku).map(|r| r.qty).sum();
                if !self.is_kit(&l.sku) && held != l.reserved {
                    p.push(format!("order {} {}: reserved {} but holds {held}", o.code(), l.sku, l.reserved));
                }
                if l.reserved > l.qty - l.shipped - l.cancelled {
                    p.push(format!("order {} {}: reserved {} is more than waiting", o.code(), l.sku, l.reserved));
                }
            }
        }
    }

    fn check_journal(&self, p: &mut Vec<String>) {
        let (mut dr, mut cr) = (Money::ZERO, Money::ZERO);
        for e in &self.ledger.entries {
            let d: Money = e.postings.iter().map(|x| x.debit).sum();
            let c: Money = e.postings.iter().map(|x| x.credit).sum();
            if d != c {
                p.push(format!("journal entry {} does not balance: debits {d}, credits {c}", e.code()));
            }
            dr += d;
            cr += c;
        }
        if dr != cr {
            p.push(format!("ledger does not balance: debits {dr}, credits {cr}"));
        }
    }

    fn check_balances(&self, p: &mut Vec<String>) {
        let receivables = self.ledger.balance(ledger::RECEIVABLES);
        let owed: Money = self.invoices.values().map(|i| i.rate.to_base(i.balance())).sum();
        if receivables != owed {
            p.push(format!("receivables {receivables} but invoices owe {owed}"));
        }
        let credit_account = -self.ledger.balance(ledger::CUSTOMER_CREDIT);
        let held: Money = self
            .credits
            .iter()
            .map(|(c, m)| {
                let rate = self.customers.get(c).map_or(Rate::ONE, |c| self.rate_today(&c.currency));
                rate.to_base(*m)
            })
            .sum();
        if credit_account != held {
            p.push(format!("customer credit {credit_account} but customers hold {held}"));
        }
        let inventory = self.ledger.balance(ledger::INVENTORY);
        let worth: Money = self.stock.iter().map(|((_, sku), q)| self.product_cost(sku) * *q).sum::<Money>()
            + self.in_transit().iter().map(|(sku, q)| self.product_cost(sku) * *q).sum::<Money>();
        if inventory != worth {
            p.push(format!("inventory {inventory} but stock is worth {worth}"));
        }
    }

    fn check_references(&self, p: &mut Vec<String>) {
        let cust = |id: u32| self.customers.contains_key(&id);
        for o in self.orders.values() {
            if !cust(o.customer) {
                p.push(format!("order {} refers to missing customer {}", o.code(), ids::CUSTOMER.format(o.customer)));
            }
            for l in o.lines.iter().filter(|l| !self.products.contains_key(&l.sku)) {
                p.push(format!("order {} refers to missing product {}", o.code(), l.sku));
            }
        }
        for i in self.invoices.values() {
            if !cust(i.customer) {
                p.push(format!("invoice {} refers to missing customer {}", i.code(), ids::CUSTOMER.format(i.customer)));
            }
            if let Some(o) = i.order.filter(|o| !self.orders.contains_key(o)) {
                p.push(format!("invoice {} refers to missing order {}", i.code(), ids::ORDER.format(o)));
            }
        }
        for pay in self.payments.values() {
            if !cust(pay.customer) {
                p.push(format!(
                    "payment {} refers to missing customer {}",
                    pay.code(),
                    ids::CUSTOMER.format(pay.customer)
                ));
            }
            for a in &pay.allocations {
                if let Allocation::Invoice(i, _) = a
                    && !self.invoices.contains_key(i)
                {
                    p.push(format!("payment {} refers to missing invoice {}", pay.code(), ids::INVOICE.format(*i)));
                }
            }
        }
        for r in self.returns.values() {
            if !self.orders.contains_key(&r.order) {
                p.push(format!("return {} refers to missing order {}", r.code(), ids::ORDER.format(r.order)));
            }
        }
    }

    /// Overwrites a stored number, for support to reproduce bad data.
    pub fn poke(&mut self, what: &str, id: &str, field: &str, value: &str) -> crate::error::Result<String> {
        use crate::fail;
        match (what, field) {
            ("stock", "onhand") => {
                let Some((wh, sku)) = id.split_once(':') else { fail!("stock is poked as WH:SKU") };
                self.warehouse(wh)?;
                self.product(sku)?;
                let n: i64 = match value.parse() {
                    Ok(n) => n,
                    Err(_) => fail!("invalid number {value}"),
                };
                self.stock.insert((wh.to_string(), sku.to_string()), n);
            }
            ("invoice", "balance") => {
                let m = Money::parse(value)?;
                let code = self.invoice(id)?.code();
                let inv = self.invoices.values_mut().find(|i| i.code() == code).expect("checked");
                inv.paid = inv.totals.total - inv.credited - m;
            }
            ("stock" | "invoice", _) => fail!("cannot poke {what} {field}"),
            _ => fail!("cannot poke {what}"),
        }
        Ok(format!("poked {what} {id} {field} = {value}"))
    }
}
