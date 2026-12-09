//! Credit control: limits, holds and exposure.

use super::Depot;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

impl Depot {
    /// Totals of the customer's confirmed orders not yet shipped, leaving out
    /// one order if given.
    pub fn on_order(&self, cust: u32, except: Option<u32>) -> Money {
        self.orders
            .values()
            .filter(|o| o.customer == cust && o.holds_reservation() && Some(o.id) != except)
            .map(|o| {
                let invoiced: Money = self.invoices_for_order(o.id).map(|i| i.totals.total).sum();
                self.order_totals(o).total - invoiced
            })
            .sum()
    }

    /// What the customer owes plus what is on order, less their credit.
    pub fn exposure(&self, cust: u32) -> Money {
        self.owed(cust) + self.on_order(cust, None) - self.credit(cust)
    }

    /// Checks that an order may be confirmed for credit reasons.
    pub fn check_credit(&self, order_id: u32) -> Result<()> {
        let o = &self.orders[&order_id];
        let c = &self.customers[&o.customer];
        if c.on_hold {
            fail!("customer {} is on hold", c.code());
        }
        if c.limit > Money::ZERO {
            let exposure =
                self.owed(c.id) + self.on_order(c.id, Some(o.id)) + self.order_totals(o).total - self.credit(c.id);
            if exposure > c.limit {
                fail!("credit limit exceeded: {} limit {}, exposure {}", c.code(), c.limit, exposure);
            }
        }
        Ok(())
    }
}
