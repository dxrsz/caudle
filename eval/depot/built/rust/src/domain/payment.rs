//! Money received from customers, and how it is applied to invoices.

use super::notify::Event;
use super::{Depot, ids, ledger};
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

/// Where part of a payment went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Allocation {
    Invoice(u32, Money),
    Credit(Money),
}

#[derive(Debug, Clone)]
pub struct Payment {
    pub id: u32,
    pub seq: u64,
    pub customer: u32,
    pub date: Date,
    pub amount: Money,
    pub currency: String,
    pub allocations: Vec<Allocation>,
}

impl Payment {
    pub fn code(&self) -> String {
        ids::PAYMENT.format(self.id)
    }
}

impl Depot {
    /// Records a payment. With an invoice named, it pays that invoice;
    /// otherwise the customer's unpaid invoices, earliest due first. Anything
    /// left over becomes credit.
    pub fn receive_payment(&mut self, customer: &str, amount: Money, invoice: Option<&str>) -> Result<u32> {
        let c = self.customer(customer)?;
        let (cust, currency) = (c.id, c.currency.clone());
        if amount <= Money::ZERO {
            fail!("invalid amount {amount}");
        }
        let targets: Vec<u32> = match invoice {
            Some(code) => {
                let inv = self.invoice(code)?;
                if inv.customer != cust {
                    fail!("invoice {code} is not for {customer}");
                }
                if inv.balance() <= Money::ZERO {
                    fail!("nothing owed on {code}");
                }
                vec![inv.id]
            }
            None => self.unpaid_invoices(cust),
        };
        let mut left = amount;
        let mut allocations = Vec::new();
        for id in targets {
            if left <= Money::ZERO {
                break;
            }
            let inv = self.invoices.get_mut(&id).expect("listed");
            let pay = left.min(inv.balance());
            inv.paid += pay;
            left -= pay;
            allocations.push(Allocation::Invoice(id, pay));
        }
        if left > Money::ZERO {
            *self.credits.entry(cust).or_default() += left;
            allocations.push(Allocation::Credit(left));
        }
        self.last_payment_id += 1;
        let id = self.last_payment_id;
        // Receivables come off at each invoice's own rate; the cash and any
        // credit are worth today's.
        let rate = self.rate_today(&currency);
        let relieved: Money = allocations
            .iter()
            .map(|a| match a {
                Allocation::Invoice(i, m) => self.invoices[i].rate.to_base(*m),
                Allocation::Credit(_) => Money::ZERO,
            })
            .sum();
        self.post_fx(
            format!("payment {}", ids::PAYMENT.format(id)),
            &[(ledger::CASH, rate.to_base(amount))],
            &[(ledger::RECEIVABLES, relieved), (ledger::CUSTOMER_CREDIT, rate.to_base(left))],
        );
        self.made(ids::PAYMENT.format(id));
        let seq = self.next_seq();
        self.payments.insert(id, Payment { id, seq, customer: cust, date: self.today, amount, currency, allocations });
        self.emit(Event::PaymentReceived(id));
        Ok(id)
    }

    /// The customer's invoices with something owed, earliest due first.
    pub fn unpaid_invoices(&self, cust: u32) -> Vec<u32> {
        let mut v: Vec<_> =
            self.invoices_for_customer(cust).filter(|i| i.balance() > Money::ZERO).map(|i| (i.due, i.id)).collect();
        v.sort();
        v.into_iter().map(|(_, id)| id).collect()
    }

    pub fn credit(&self, cust: u32) -> Money {
        self.credits.get(&cust).copied().unwrap_or_default()
    }

    /// What the customer owes across their invoices.
    pub fn owed(&self, cust: u32) -> Money {
        self.invoices_for_customer(cust).map(|i| i.balance()).sum()
    }

    /// Uses a customer's credit against an invoice just raised.
    pub fn apply_credit(&mut self, invoice: u32) {
        let inv = self.invoices.get_mut(&invoice).expect("exists");
        let Some(credit) = self.credits.get_mut(&inv.customer) else { return };
        let use_ = (*credit).min(inv.balance());
        if use_ > Money::ZERO {
            inv.paid += use_;
            *credit -= use_;
            let memo = format!("credit used {}", inv.code());
            let (inv_rate, currency) = (inv.rate, inv.totals.currency.clone());
            let now = self.rate_today(&currency).to_base(use_);
            self.post_fx(memo, &[(ledger::CUSTOMER_CREDIT, now)], &[(ledger::RECEIVABLES, inv_rate.to_base(use_))]);
        }
    }
}
