//! Quotations: priced offers that may become orders.

use std::fmt;

use super::order::Order;
use super::{Depot, ids};
use crate::date::Date;
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStatus {
    Open,
    Expired,
    Accepted,
    Lost,
}

impl fmt::Display for QuoteStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            QuoteStatus::Open => "open",
            QuoteStatus::Expired => "expired",
            QuoteStatus::Accepted => "accepted",
            QuoteStatus::Lost => "lost",
        })
    }
}

#[derive(Debug, Clone)]
pub struct Quote {
    pub id: u32,
    /// The lines and terms offered, priced as an order would be.
    pub doc: Order,
    /// The last day it is good for.
    pub expires: Date,
    /// Accepted or lost; open or expired otherwise, by the date.
    pub outcome: Option<QuoteStatus>,
    pub lost_reason: Option<String>,
    pub order: Option<u32>,
}

impl Quote {
    pub fn code(&self) -> String {
        ids::QUOTE.format(self.id)
    }

    pub fn status(&self, today: Date) -> QuoteStatus {
        match self.outcome {
            Some(s) => s,
            None if today > self.expires => QuoteStatus::Expired,
            None => QuoteStatus::Open,
        }
    }
}

impl Depot {
    pub fn quote(&self, code: &str) -> Result<&Quote> {
        match ids::QUOTE.parse(code).and_then(|id| self.quotes.get(&id)) {
            Some(q) => Ok(q),
            None => fail!("no quote {code}"),
        }
    }

    /// The quote, if it is still open to change or accept.
    fn open_quote(&mut self, code: &str) -> Result<&mut Quote> {
        let today = self.today;
        let q = self.quote(code)?;
        let status = q.status(today);
        if status != QuoteStatus::Open {
            fail!("quote {code} is {status}");
        }
        let id = q.id;
        Ok(self.quotes.get_mut(&id).expect("checked"))
    }

    pub fn new_quote(&mut self, customer: &str, days: i64) -> Result<u32> {
        let customer = self.customer(customer)?.id;
        self.last_quote_id += 1;
        let id = self.last_quote_id;
        let doc = self.blank_order(0, customer);
        let q = Quote { id, doc, expires: self.today.add_days(days), outcome: None, lost_reason: None, order: None };
        self.made(q.code());
        self.quotes.insert(id, q);
        Ok(id)
    }

    pub fn add_to_quote(&mut self, code: &str, sku: &str, qty: i64) -> Result<i64> {
        self.open_quote(code)?;
        let (new_qty, price) = self.price_line(&self.quote(code)?.doc, sku, qty)?;
        self.open_quote(code)?.doc.put_line(sku, new_qty, price);
        Ok(new_qty)
    }

    pub fn remove_from_quote(&mut self, code: &str, sku: &str) -> Result<()> {
        let q = self.open_quote(code)?;
        let Some(i) = q.doc.lines.iter().position(|l| l.sku == sku) else { fail!("{sku} is not on {code}") };
        q.doc.lines.remove(i);
        Ok(())
    }

    pub fn set_quote_discount(&mut self, code: &str, discount: Option<&str>) -> Result<()> {
        self.open_quote(code)?;
        if let Some(c) = discount {
            self.discount(c)?;
        }
        self.open_quote(code)?.doc.discount = discount.map(str::to_string);
        Ok(())
    }

    /// Turns an open quote into a draft order at the quoted prices.
    pub fn accept_quote(&mut self, code: &str) -> Result<u32> {
        let doc = self.open_quote(code)?.doc.clone();
        self.last_order_id += 1;
        let id = self.last_order_id;
        let mut o = self.blank_order(id, doc.customer);
        o.lines = doc.lines;
        o.discount = doc.discount;
        o.currency = doc.currency;
        o.tax_inclusive = doc.tax_inclusive;
        self.made(o.code());
        self.orders.insert(id, o);
        let q = self.open_quote(code)?;
        q.outcome = Some(QuoteStatus::Accepted);
        q.order = Some(id);
        Ok(id)
    }

    pub fn lose_quote(&mut self, code: &str, reason: &str) -> Result<()> {
        let q = self.open_quote(code)?;
        q.outcome = Some(QuoteStatus::Lost);
        q.lost_reason = Some(reason.to_string());
        Ok(())
    }
}
