//! Chasing overdue invoices: reminders, late fees, and holds.

use super::invoice::{DocLine, Invoice};
use super::totals::{Parts, Totals};
use super::{Depot, ledger};
use crate::money::Money;

/// Days overdue at which each step is taken.
pub const FIRST_REMINDER: i64 = 7;
pub const SECOND_REMINDER: i64 = 21;
pub const HOLD: i64 = 35;

/// Something `dunning run` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dun {
    FirstReminder { invoice: u32 },
    SecondReminder { invoice: u32, fee_invoice: u32 },
    Hold { invoice: u32 },
}

impl Depot {
    pub fn days_overdue(&self, inv: &Invoice) -> i64 {
        self.today.days_since(inv.due)
    }

    /// Takes every dunning step that is due, invoice by invoice.
    pub fn run_dunning(&mut self) -> Vec<Dun> {
        let mut done = Vec::new();
        let ids: Vec<u32> = self.invoices.keys().copied().collect();
        for id in ids {
            let inv = &self.invoices[&id];
            if inv.balance() <= Money::ZERO {
                continue;
            }
            let (days, level, customer) = (self.days_overdue(inv), inv.dunning_level, inv.customer);
            let code = inv.code();
            let cust_code = super::customer::customer_code(customer);
            if days >= FIRST_REMINDER && level < 1 {
                self.send(&cust_code, "dunning.reminder", format!("first reminder for {code}"));
                self.invoices.get_mut(&id).expect("listed").dunning_level = 1;
                done.push(Dun::FirstReminder { invoice: id });
            }
            if days >= SECOND_REMINDER && level < 2 {
                self.send(&cust_code, "dunning.reminder", format!("second reminder for {code}"));
                let fee = self.config.late_fee;
                let fee_invoice = self.raise_fee(customer, &code, fee);
                self.invoices.get_mut(&id).expect("listed").dunning_level = 2;
                done.push(Dun::SecondReminder { invoice: id, fee_invoice });
            }
            if days >= HOLD && level < 3 {
                if let Some(c) = self.customers.get_mut(&customer) {
                    c.on_hold = true;
                }
                self.invoices.get_mut(&id).expect("listed").dunning_level = 3;
                done.push(Dun::Hold { invoice: id });
            }
        }
        done
    }

    /// Raises an invoice for a late fee, untaxed, credited to Late fees.
    fn raise_fee(&mut self, customer: u32, for_invoice: &str, fee_base: Money) -> u32 {
        let c = &self.customers[&customer];
        let (currency, terms) = (c.currency.clone(), c.terms);
        let rate = self.rate_today(&currency);
        let fee = rate.from_base(fee_base);
        self.last_invoice_id += 1;
        let id = self.last_invoice_id;
        let line = DocLine {
            sku: "-".into(),
            name: format!("late fee for {for_invoice}"),
            qty: 1,
            price: fee,
            disc_pct: 0,
            amount: fee,
            pack: 1,
            fulfilment: None,
        };
        let totals = Totals::build(Parts {
            tax_inclusive: false,
            currency,
            amounts: vec![fee],
            line_promos: vec![None],
            line_nets: vec![fee],
            line_taxes: vec![Money::ZERO],
            line_classes: vec![None],
            discount_label: None,
            order_promo: None,
            delivery: None,
        });
        let inv = Invoice {
            id,
            seq: self.next_seq(),
            prefix: self.config.invoice_prefix.clone(),
            order: None,
            warehouse: None,
            customer,
            date: self.today,
            due: self.next_working_day(self.today.add_days(terms)),
            rate,
            lines: vec![line],
            discount_code: None,
            totals,
            paid: Money::ZERO,
            credited: Money::ZERO,
            dunning_level: 0,
        };
        let memo = format!("late fee {}", inv.code());
        self.insert_invoice(inv);
        let base = rate.to_base(fee);
        self.post(memo, &[(ledger::RECEIVABLES, base)], &[(ledger::LATE_FEES, base)]);
        self.apply_credit(id);
        id
    }
}
