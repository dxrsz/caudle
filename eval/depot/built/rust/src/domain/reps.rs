//! Sales reps and their commission.

use super::discount::percent_of;
use super::{Depot, ids};
use crate::date::Month;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone)]
pub struct Rep {
    pub id: u32,
    pub name: String,
}

impl Rep {
    pub fn code(&self) -> String {
        ids::REP.format(self.id)
    }
}

/// Commission on monthly sales, slice by slice: each (up to, percent) pays
/// on sales up to that amount beyond the slice before; `rest` beyond all.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub slices: Vec<(Money, i64)>,
    pub rest: i64,
}

impl Plan {
    pub fn commission(&self, sales: Money) -> Money {
        let mut paid = Money::ZERO;
        let mut floor = Money::ZERO;
        for &(upto, pct) in &self.slices {
            if sales <= floor {
                return paid;
            }
            let slice = sales.min(upto) - floor;
            paid += percent_of(slice, pct);
            floor = upto;
        }
        if sales > floor {
            paid += percent_of(sales - floor, self.rest);
        }
        paid
    }
}

/// A document counting towards a rep's sales.
#[derive(Debug, Clone)]
pub struct SaleDoc {
    pub code: String,
    pub date: crate::date::Date,
    pub customer: u32,
    /// Net amount in base currency; negative for a credit note.
    pub net: Money,
}

impl Depot {
    pub fn rep(&self, code: &str) -> Result<&Rep> {
        match ids::REP.parse(code).and_then(|id| self.reps.get(&id)) {
            Some(r) => Ok(r),
            None => fail!("no rep {code}"),
        }
    }

    pub fn add_rep(&mut self, name: String) -> u32 {
        self.last_rep_id += 1;
        let id = self.last_rep_id;
        self.made(ids::REP.format(id));
        self.reps.insert(id, Rep { id, name });
        id
    }

    /// A rep's invoices and credit notes dated in a month, by date.
    pub fn rep_sales(&self, rep: u32, m: Month) -> Vec<SaleDoc> {
        let theirs = |cust: u32| self.customers.get(&cust).is_some_and(|c| c.rep == Some(rep));
        let mut docs: Vec<SaleDoc> = self
            .invoices
            .values()
            .filter(|i| theirs(i.customer) && Month::of(i.date) == m)
            .map(|i| SaleDoc { code: i.code(), date: i.date, customer: i.customer, net: i.rate.to_base(i.totals.net) })
            .collect();
        docs.extend(self.returns.values().filter(|r| theirs(r.customer) && Month::of(r.date) == m).map(|r| {
            let net = self.rate_on(&r.currency, r.date).to_base(r.net);
            SaleDoc { code: r.code(), date: r.date, customer: r.customer, net: -net }
        }));
        docs.sort_by_key(|d| d.date);
        docs
    }
}
