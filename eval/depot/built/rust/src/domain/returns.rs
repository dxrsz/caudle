//! Goods coming back from shipped orders, and the credit notes they raise.

use std::fmt;

use super::notify::Event;
use super::payment::Allocation;
use super::{Depot, ids, ledger};
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Unwanted,
    Faulty,
    Damaged,
}

impl Reason {
    pub fn parse(s: &str) -> Result<Reason> {
        Ok(match s {
            "unwanted" => Reason::Unwanted,
            "faulty" => Reason::Faulty,
            "damaged" => Reason::Damaged,
            _ => fail!("invalid reason {s}"),
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Unwanted => "unwanted",
            Reason::Faulty => "faulty",
            Reason::Damaged => "damaged",
        }
    }

    /// Whether the goods go back into stock.
    pub fn restocks(self) -> bool {
        self != Reason::Damaged
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

/// A return, identified by the credit note it raised.
#[derive(Debug, Clone)]
pub struct Return {
    pub id: u32,
    pub seq: u64,
    pub order: u32,
    pub customer: u32,
    pub sku: String,
    /// The warehouse the goods came back to.
    pub wh: String,
    pub qty: i64,
    pub reason: Reason,
    pub date: Date,
    pub value: Money,
    /// The value before tax.
    pub net: Money,
    pub currency: String,
    pub allocations: Vec<Allocation>,
}

impl Return {
    pub fn code(&self) -> String {
        ids::CREDIT_NOTE.format(self.id)
    }
}

impl Depot {
    /// How many of a product have already come back to a warehouse from an
    /// order.
    pub fn returned_qty(&self, order: u32, sku: &str, wh: &str) -> i64 {
        self.returns.values().filter(|r| r.order == order && r.sku == sku && r.wh == wh).map(|r| r.qty).sum()
    }

    /// Takes goods back from a shipped order to the warehouse they went
    /// from, and raises a credit note. A line shipped from more than one
    /// warehouse needs the warehouse named.
    pub fn create_return(
        &mut self,
        order: &str,
        sku: &str,
        qty: i64,
        reason: Reason,
        from: Option<&str>,
    ) -> Result<u32> {
        let o = self.order(order)?;
        if !o.has_shipped() {
            fail!("order {order} is {}", o.status);
        }
        let Some(line) = o.line(sku) else {
            fail!("{sku} is not on {order}");
        };
        let (order_id, customer) = (o.id, o.customer);
        let currency = o.currency.clone();
        let sources: Vec<&str> = line.split.iter().filter(|p| p.shipped > 0).map(|p| p.wh.as_str()).collect();
        let wh = match from {
            Some(w) if sources.contains(&w) => w.to_string(),
            Some(w) => fail!("{sku} was not shipped from {w}"),
            None if sources.len() > 1 => {
                let (last, rest) = sources.split_last().expect("several");
                fail!("{sku} shipped from {} and {last}: say which", rest.join(", "));
            }
            None => sources.first().map(|s| s.to_string()).or(o.warehouse.clone()).expect("shipped from somewhere"),
        };
        let shipped = line.split.iter().find(|p| p.wh == wh).map_or(line.shipped, |p| p.shipped);
        let left = shipped - self.returned_qty(order_id, sku, &wh);
        if qty > left {
            fail!("only {} left to return", self.fmt_qty(sku, left));
        }
        let cost_back = line.shipped_cost.scale(qty, line.shipped);
        // The invoices for what went from this warehouse.
        let targets: Vec<u32> = self
            .invoices_for_order(order_id)
            .filter(|i| i.warehouse.as_deref() == Some(wh.as_str()))
            .filter(|i| i.lines.iter().any(|l| l.sku == sku))
            .map(|i| i.id)
            .collect();
        let (mut net, mut tax) = (Money::ZERO, Money::ZERO);
        for inv in targets.iter().map(|i| &self.invoices[i]) {
            for (i, _) in inv.lines.iter().enumerate().filter(|(_, l)| l.sku == sku) {
                net += inv.totals.line_nets[i];
                tax += inv.totals.line_taxes[i];
            }
        }
        let (net_back, tax_back) = (net.scale(qty, shipped), tax.scale(qty, shipped));
        let value = net_back + tax_back;

        self.last_return_id += 1;
        let id = self.last_return_id;
        let mut allocations = Vec::new();
        let mut rest = value;
        let mut relieved = Money::ZERO;
        for inv_id in targets {
            let inv = self.invoices.get_mut(&inv_id).expect("exists");
            let against = rest.min(inv.balance()).max(Money::ZERO);
            if against > Money::ZERO {
                inv.credited += against;
                rest -= against;
                relieved += inv.rate.to_base(against);
                allocations.push(Allocation::Invoice(inv_id, against));
            }
        }
        if rest > Money::ZERO {
            *self.credits.entry(customer).or_default() += rest;
            allocations.push(Allocation::Credit(rest));
        }
        self.made(ids::CREDIT_NOTE.format(id));
        let seq = self.next_seq();
        self.returns.insert(
            id,
            Return {
                id,
                seq,
                order: order_id,
                customer,
                sku: sku.to_string(),
                wh: wh.clone(),
                qty,
                reason,
                date: self.today,
                value,
                net: net_back,
                currency: currency.clone(),
                allocations,
            },
        );
        let code = ids::CREDIT_NOTE.format(id);
        let restock_cost = if reason.restocks() { cost_back } else { Money::ZERO };
        let rate = self.rate_today(&currency);
        self.post_fx(
            format!("credit note {code}"),
            &[
                (ledger::SALES_RETURNS, rate.to_base(net_back)),
                (ledger::TAX_PAYABLE, rate.to_base(tax_back)),
                (ledger::INVENTORY, restock_cost),
            ],
            &[
                (ledger::RECEIVABLES, relieved),
                (ledger::CUSTOMER_CREDIT, rate.to_base(rest)),
                (ledger::COST_OF_SALES, restock_cost),
            ],
        );
        if reason.restocks() {
            // Goods come back at the cost they shipped at, shared over a
            // kit's components by what they cost now.
            let parts = self.components(sku);
            let weights: Vec<Money> = parts.iter().map(|(c, n)| self.product_cost(c) * (qty * n)).collect();
            let shares = super::totals::allocate(cost_back, &weights);
            for ((c, n), value) in parts.iter().zip(shares) {
                let value = if parts.len() == 1 { cost_back } else { value };
                self.absorb(c, qty * n, value);
                self.change_stock(&wh, c, qty * n, &format!("return {code}"))?;
            }
        }
        self.emit(Event::ReturnCreated(id));
        Ok(id)
    }
}
