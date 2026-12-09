//! Suppliers' bills, matched against what was received, and paying them.

use std::fmt;

use super::{Depot, ids, ledger};
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BillStatus {
    OnHold,
    Approved,
    Paid,
}

impl fmt::Display for BillStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            BillStatus::OnHold => "on hold",
            BillStatus::Approved => "approved",
            BillStatus::Paid => "paid",
        })
    }
}

#[derive(Debug, Clone)]
pub struct Bill {
    pub id: u32,
    pub supplier: u32,
    pub po: u32,
    pub reference: String,
    pub amount: Money,
    /// The cost of what had been received and not yet billed when it came.
    pub expected: Money,
    pub status: BillStatus,
}

impl Bill {
    pub fn code(&self) -> String {
        ids::BILL.format(self.id)
    }

    fn require(&self, status: BillStatus) -> Result<()> {
        if self.status != status {
            fail!("bill {} is {}", self.code(), self.status);
        }
        Ok(())
    }
}

impl Depot {
    pub fn bill(&self, code: &str) -> Result<&Bill> {
        match ids::BILL.parse(code).and_then(|id| self.bills.get(&id)) {
            Some(b) => Ok(b),
            None => fail!("no bill {code}"),
        }
    }

    fn bill_mut(&mut self, code: &str) -> Result<&mut Bill> {
        let id = self.bill(code)?.id;
        Ok(self.bills.get_mut(&id).expect("checked"))
    }

    /// The cost of what has been received on a purchase order.
    pub fn received_value(&self, po: u32) -> Money {
        self.purchase_orders.get(&po).map_or(Money::ZERO, |p| p.lines.iter().map(|l| l.cost * l.received).sum())
    }

    /// Records a supplier's bill for a purchase order. Within the tolerance
    /// of what is expected it is approved, the difference going to purchase
    /// price variance; beyond it, it is put on hold.
    pub fn add_bill(&mut self, supplier: &str, po: &str, reference: &str, amount: Money) -> Result<u32> {
        let s = self.supplier(supplier)?.id;
        let p = self.purchase_order(po)?;
        if p.supplier != s {
            fail!("purchase order {po} is not from {supplier}");
        }
        let po_id = p.id;
        let matched: Money = self.bills.values().filter(|b| b.po == po_id).map(|b| b.expected).sum();
        let expected = (self.received_value(po_id) - matched).max(Money::ZERO);
        let diff = amount - expected;
        let status = if diff.cents().abs() > self.config.bill_tolerance.cents() {
            BillStatus::OnHold
        } else {
            BillStatus::Approved
        };
        self.last_bill_id += 1;
        let id = self.last_bill_id;
        let bill = Bill { id, supplier: s, po: po_id, reference: reference.to_string(), amount, expected, status };
        self.made(bill.code());
        self.bills.insert(id, bill);
        if status == BillStatus::Approved {
            self.post_variance(id);
        }
        Ok(id)
    }

    /// Posts the difference between a bill and what was expected.
    fn post_variance(&mut self, id: u32) {
        let b = &self.bills[&id];
        let (diff, memo) = (b.amount - b.expected, format!("bill {}", b.code()));
        if diff > Money::ZERO {
            self.post(memo, &[(ledger::PRICE_VARIANCE, diff)], &[(ledger::PAYABLES, diff)]);
        } else if diff < Money::ZERO {
            self.post(memo, &[(ledger::PAYABLES, -diff)], &[(ledger::PRICE_VARIANCE, -diff)]);
        }
    }

    pub fn release_bill(&mut self, code: &str) -> Result<()> {
        let b = self.bill_mut(code)?;
        b.require(BillStatus::OnHold)?;
        b.status = BillStatus::Approved;
        let id = b.id;
        self.post_variance(id);
        Ok(())
    }

    pub fn pay_bill(&mut self, code: &str) -> Result<Money> {
        let b = self.bill_mut(code)?;
        b.require(BillStatus::Approved)?;
        b.status = BillStatus::Paid;
        let (amount, memo) = (b.amount, format!("pay {}", b.code()));
        self.post(memo, &[(ledger::PAYABLES, amount)], &[(ledger::CASH, amount)]);
        Ok(amount)
    }

    /// What is owed to a supplier: what has been received from them at cost,
    /// adjusted by approved bills, less what has been paid.
    pub fn owed_to(&self, supplier: u32) -> Money {
        let received: Money =
            self.purchase_orders.values().filter(|p| p.supplier == supplier).map(|p| self.received_value(p.id)).sum();
        let bills = self.bills.values().filter(|b| b.supplier == supplier);
        let variance: Money =
            bills.clone().filter(|b| b.status != BillStatus::OnHold).map(|b| b.amount - b.expected).sum();
        let paid: Money = bills.filter(|b| b.status == BillStatus::Paid).map(|b| b.amount).sum();
        received + variance - paid
    }
}
