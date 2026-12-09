//! Standing orders: orders that repeat every so many days.

use super::fulfilment::Source;
use super::{Depot, ids};
use crate::date::Date;
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone)]
pub struct Standing {
    pub id: u32,
    pub customer: u32,
    pub warehouse: String,
    pub every: i64,
    /// The day it was set up; it is first due `every` days after.
    pub start: Date,
    pub items: Vec<(String, i64)>,
}

impl Standing {
    pub fn code(&self) -> String {
        ids::STANDING.format(self.id)
    }

    pub fn due_on(&self, day: Date) -> bool {
        day > self.start && day.days_since(self.start) % self.every == 0
    }

    pub fn next_after(&self, after: Date) -> Date {
        let mut day = after.max(self.start).add_days(1);
        while !self.due_on(day) {
            day = day.add_days(1);
        }
        day
    }
}

/// What happened when a standing order fell due.
pub enum StandingRun {
    Shipped { order: u32, invoice: u32 },
    Skipped(String),
}

impl Depot {
    pub fn standing(&self, code: &str) -> Result<&Standing> {
        match ids::STANDING.parse(code).and_then(|id| self.standing_orders.get(&id)) {
            Some(s) => Ok(s),
            None => fail!("no standing order {code}"),
        }
    }

    pub fn add_standing(&mut self, customer: &str, wh: &str, every: i64, items: Vec<(String, i64)>) -> Result<u32> {
        let customer = self.customer(customer)?.id;
        self.warehouse(wh)?;
        for (sku, _) in &items {
            self.product(sku)?;
        }
        self.last_standing_id += 1;
        let id = self.last_standing_id;
        let s = Standing { id, customer, warehouse: wh.to_string(), every, start: self.today, items };
        self.made(s.code());
        self.standing_orders.insert(id, s);
        Ok(id)
    }

    pub fn stop_standing(&mut self, code: &str) -> Result<Standing> {
        let id = self.standing(code)?.id;
        Ok(self.standing_orders.remove(&id).expect("checked"))
    }

    /// Makes, confirms and ships the standing orders due today, taking what
    /// is available and backordering the rest.
    pub fn run_standing_orders(&mut self) -> Vec<(u32, StandingRun)> {
        let today = self.today;
        let due: Vec<Standing> = self.standing_orders.values().filter(|s| s.due_on(today)).cloned().collect();
        due.into_iter().map(|s| (s.id, self.run_standing(&s))).collect()
    }

    fn run_standing(&mut self, s: &Standing) -> StandingRun {
        let wh = &s.warehouse;
        if s.items.iter().all(|(sku, _)| self.available(wh, sku) <= 0) {
            return StandingRun::Skipped(format!("nothing available at {wh}"));
        }
        let last_order = self.last_order_id;
        let made = self.made.clone();
        match self.place_standing(s) {
            Ok(run) => run,
            Err(e) => {
                // No order is made: take back the one started.
                self.orders.remove(&(last_order + 1));
                self.last_order_id = last_order;
                self.made = made;
                StandingRun::Skipped(e.to_string())
            }
        }
    }

    fn place_standing(&mut self, s: &Standing) -> Result<StandingRun> {
        let customer = super::customer::customer_code(s.customer);
        let id = self.new_order(&customer)?;
        let code = self.order_code(id);
        for (sku, qty) in &s.items {
            self.add_to_order(&code, sku, *qty)?;
        }
        self.confirm_order(&code, Source::One { wh: &s.warehouse, partial: true })?;
        let invoice = self.ship_order(&code, None)?[0].1;
        Ok(StandingRun::Shipped { order: id, invoice })
    }
}
