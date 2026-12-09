//! Approval of large orders before they are confirmed.

use super::Depot;
use super::order::{Order, Status};
use crate::error::Result;
use crate::fail;
use crate::money::Money;

impl Depot {
    /// Whether an order is over the approval threshold.
    pub fn needs_approval(&self, o: &Order) -> bool {
        let limit = self.config.approval_threshold;
        limit > Money::ZERO && self.order_totals(o).total > limit
    }

    /// Fails if a draft order over the threshold has not been approved.
    pub fn check_approval(&self, o: &Order) -> Result<()> {
        if o.status == Status::Draft && self.needs_approval(o) {
            let total = self.order_totals(o).total;
            fail!("order {} needs approval: total {total} is over {}", o.code(), self.config.approval_threshold);
        }
        Ok(())
    }

    pub fn submit_order(&mut self, order: &str) -> Result<()> {
        let (today, who) = (self.today, self.actor.clone());
        let o = self.order_mut(order)?;
        o.require(Status::Draft)?;
        o.status = Status::Pending;
        o.submitted = Some((today, who));
        o.rejected = None;
        Ok(())
    }

    /// Approves a pending order; not by the user who submitted it.
    pub fn approve_order(&mut self, order: &str) -> Result<()> {
        let (today, who) = (self.today, self.actor.clone());
        let o = self.order_mut(order)?;
        o.require(Status::Pending)?;
        if o.submitted.as_ref().is_some_and(|(_, by)| *by == who) {
            fail!("{who} submitted {order} and may not approve it");
        }
        o.status = Status::Approved;
        o.approved = Some((today, who));
        Ok(())
    }

    pub fn reject_order(&mut self, order: &str, reason: &str) -> Result<()> {
        let o = self.order_mut(order)?;
        o.require(Status::Pending)?;
        o.status = Status::Draft;
        o.rejected = Some(reason.to_string());
        Ok(())
    }
}
