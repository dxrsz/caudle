//! Invoices: raised when an order ships, keeping their own copy of the lines
//! and amounts.

use super::currency::Rate;
use super::notify::Event;
use super::order::Order;
use super::totals::{LinePromo, Parts, Totals};
use super::{Depot, ids, ledger};
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

/// A priced line as it appears on an order or invoice.
#[derive(Debug, Clone)]
pub struct DocLine {
    pub sku: String,
    pub name: String,
    pub qty: i64,
    pub price: Money,
    pub disc_pct: i64,
    pub amount: Money,
    /// The product's case size, for showing the quantity.
    pub pack: i64,
    /// Where the line stands, on a confirmed order.
    pub fulfilment: Option<Fulfilment>,
}

#[derive(Debug, Clone, Copy)]
pub struct Fulfilment {
    pub reserved: i64,
    pub backorder: i64,
    pub shipped: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceStatus {
    Open,
    Overdue,
    Paid,
}

impl InvoiceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            InvoiceStatus::Open => "open",
            InvoiceStatus::Overdue => "overdue",
            InvoiceStatus::Paid => "paid",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Invoice {
    pub id: u32,
    /// When it was raised, among everything that happens.
    pub seq: u64,
    /// The invoice-number prefix in force when it was raised.
    pub prefix: String,
    /// The order it bills, if any (a late fee bills none).
    pub order: Option<u32>,
    /// The warehouse the goods went from, for an order's invoice.
    pub warehouse: Option<String>,
    pub customer: u32,
    pub date: Date,
    pub due: Date,
    pub lines: Vec<DocLine>,
    pub discount_code: Option<String>,
    pub totals: Totals,
    /// The exchange rate on the invoice's date.
    pub rate: Rate,
    /// What has been paid against it.
    pub paid: Money,
    /// What credit notes have taken off it.
    pub credited: Money,
    /// How far chasing has gone: 1 and 2 are reminders, 3 a hold.
    pub dunning_level: u8,
}

impl Invoice {
    pub fn code(&self) -> String {
        ids::with_prefix(&self.prefix, self.id, ids::INVOICE_WIDTH)
    }

    pub fn balance(&self) -> Money {
        self.totals.total - self.paid - self.credited
    }

    pub fn status(&self, today: Date) -> InvoiceStatus {
        if self.balance() <= Money::ZERO {
            InvoiceStatus::Paid
        } else if today > self.due {
            InvoiceStatus::Overdue
        } else {
            InvoiceStatus::Open
        }
    }
}

impl Depot {
    /// An invoice's code, by its number.
    pub fn invoice_code(&self, id: u32) -> String {
        self.invoices.get(&id).map_or_else(|| ids::INVOICE.format(id), Invoice::code)
    }

    pub fn invoice(&self, code: &str) -> Result<&Invoice> {
        match ids::trailing_number(code).and_then(|id| self.invoices.get(&id)).filter(|i| i.code() == code) {
            Some(i) => Ok(i),
            None => fail!("no invoice {code}"),
        }
    }

    /// The order's lines as they would be printed.
    pub fn doc_lines(&self, o: &Order) -> Vec<DocLine> {
        let confirmed = o.confirmed.is_some();
        o.lines
            .iter()
            .map(|l| DocLine {
                sku: l.sku.clone(),
                name: self.product_name(&l.sku),
                qty: l.qty,
                price: l.price,
                disc_pct: l.disc_pct,
                amount: l.amount(),
                pack: self.pack(&l.sku),
                fulfilment: confirmed.then(|| Fulfilment {
                    reserved: l.reserved,
                    backorder: l.backorder(),
                    shipped: l.shipped,
                }),
            })
            .collect()
    }

    pub fn product_name(&self, sku: &str) -> String {
        self.products.get(sku).map(|p| p.name.clone()).unwrap_or_default()
    }

    /// What earlier invoices for an order charged for a product: amount,
    /// net and tax.
    pub fn invoiced(&self, order_id: u32, sku: &str) -> (Money, Money, Money) {
        let s = self.invoiced_full(order_id, sku);
        (s.0, s.1, s.2)
    }

    /// As `invoiced`, with what promotions saved as well.
    fn invoiced_full(&self, order_id: u32, sku: &str) -> (Money, Money, Money, Money) {
        let mut sums = (Money::ZERO, Money::ZERO, Money::ZERO, Money::ZERO);
        for inv in self.invoices_for_order(order_id) {
            for (i, l) in inv.lines.iter().enumerate().filter(|(_, l)| l.sku == sku) {
                sums.0 += l.amount;
                sums.1 += inv.totals.line_nets[i];
                sums.2 += inv.totals.line_taxes[i];
                sums.3 += inv.totals.line_promos[i].as_ref().map_or(Money::ZERO, |p| p.saving);
            }
        }
        sums
    }

    /// Raises an invoice, dated today, for a shipment: the quantity sent of
    /// each order line (by index). Each line is charged its share of the
    /// line's amount, net and tax; the shipment that completes a line is
    /// charged whatever is left, so the invoices add up to the order exactly.
    /// Returns the invoice id.
    pub fn raise_invoice(&mut self, order_id: u32, shipment: &[(usize, i64)], wh: &str) -> u32 {
        let o = &self.orders[&order_id];
        let full = self.order_totals(o);
        let mut lines = Vec::new();
        let (mut amounts, mut nets, mut taxes, mut classes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut promos = Vec::new();
        for &(idx, q) in shipment {
            let l = &o.lines[idx];
            let (amount, net, tax) = (l.amount(), full.line_nets[idx], full.line_taxes[idx]);
            let promo = full.line_promos[idx].clone();
            let saving = promo.as_ref().map_or(Money::ZERO, |p| p.saving);
            let (a, n, t, s) = if l.shipped + l.cancelled >= l.qty && l.cancelled == 0 {
                let prior = self.invoiced_full(order_id, &l.sku);
                (amount - prior.0, net - prior.1, tax - prior.2, saving - prior.3)
            } else {
                (amount.scale(q, l.qty), net.scale(q, l.qty), tax.scale(q, l.qty), saving.scale(q, l.qty))
            };
            promos.push(promo.map(|p| LinePromo { saving: s, ..p }));
            lines.push(DocLine {
                sku: l.sku.clone(),
                name: self.product_name(&l.sku),
                qty: q,
                price: l.price,
                disc_pct: l.disc_pct,
                amount: a,
                pack: self.pack(&l.sku),
                fulfilment: None,
            });
            amounts.push(a);
            nets.push(n);
            taxes.push(t);
            classes.push(full.line_classes[idx].clone());
        }
        // Delivery is charged on the order's first invoice.
        let first = self.invoices_for_order(order_id).next().is_none();
        let delivery = if first { full.delivery.clone() } else { None };
        let customer = o.customer;
        let discount_code = o.discount.clone();
        let terms = self.customers.get(&customer).map_or(30, |c| c.terms);
        self.last_invoice_id += 1;
        let id = self.last_invoice_id;
        let inv = Invoice {
            id,
            seq: self.next_seq(),
            prefix: self.config.invoice_prefix.clone(),
            order: Some(order_id),
            warehouse: Some(wh.to_string()),
            customer,
            date: self.today,
            due: self.next_working_day(self.today.add_days(terms)),
            rate: self.rate_today(&full.currency),
            lines,
            discount_code,
            totals: Totals::build(Parts {
                tax_inclusive: full.tax_inclusive,
                currency: full.currency.clone(),
                amounts,
                line_promos: promos,
                line_nets: nets,
                line_taxes: taxes,
                line_classes: classes,
                discount_label: full.discount_label.clone(),
                order_promo: full.order_promo.clone(),
                delivery,
            }),
            paid: Money::ZERO,
            credited: Money::ZERO,
            dunning_level: 0,
        };
        let (net, tax) = (inv.rate.to_base(inv.totals.net), inv.rate.to_base(inv.totals.tax));
        let total = net + tax;
        let memo = format!("invoice {}", inv.code());
        self.made(inv.code());
        self.insert_invoice(inv);
        self.post(memo, &[(ledger::RECEIVABLES, total)], &[(ledger::SALES, net), (ledger::TAX_PAYABLE, tax)]);
        self.emit(Event::InvoiceRaised(id));
        self.apply_credit(id);
        id
    }
}
