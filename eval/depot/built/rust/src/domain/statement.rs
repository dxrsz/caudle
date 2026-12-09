//! Statements of account: a customer's charges and payments over time.

use super::Depot;
use crate::date::Date;
use crate::money::Money;

/// One line of a statement.
#[derive(Debug, Clone)]
pub struct StatementLine {
    pub date: Date,
    seq: u64,
    pub reference: String,
    pub detail: String,
    pub charge: Money,
    pub payment: Money,
}

impl StatementLine {
    /// What the line does to the balance.
    pub fn change(&self) -> Money {
        self.charge - self.payment
    }
}

impl Depot {
    /// Everything charged to or paid by a customer, in the order it happened.
    pub fn statement_lines(&self, cust: u32) -> Vec<StatementLine> {
        let mut lines = Vec::new();
        for i in self.invoices_for_customer(cust) {
            let detail = match i.order {
                Some(o) => format!("order {}", self.order_code(o)),
                None => i.lines.first().map(|l| l.name.clone()).unwrap_or_default(),
            };
            lines.push(StatementLine {
                date: i.date,
                seq: i.seq,
                reference: i.code(),
                detail,
                charge: i.totals.total,
                payment: Money::ZERO,
            });
        }
        for p in self.payments.values().filter(|p| p.customer == cust) {
            lines.push(StatementLine {
                date: p.date,
                seq: p.seq,
                reference: p.code(),
                detail: "payment".into(),
                charge: Money::ZERO,
                payment: p.amount,
            });
        }
        for r in self.returns.values().filter(|r| r.customer == cust) {
            let detail = format!("return {} {} {}", self.order_code(r.order), r.sku, self.fmt_qty(&r.sku, r.qty));
            lines.push(StatementLine {
                date: r.date,
                seq: r.seq,
                reference: r.code(),
                detail,
                charge: Money::ZERO,
                payment: r.value,
            });
        }
        lines.sort_by_key(|l| (l.date, l.seq));
        lines
    }

    /// What the customer owes on invoices now past due.
    pub fn overdue(&self, cust: u32) -> Money {
        self.invoices_for_customer(cust)
            .filter(|i| self.today > i.due)
            .map(|i| i.balance())
            .filter(|b| *b > Money::ZERO)
            .sum()
    }
}
