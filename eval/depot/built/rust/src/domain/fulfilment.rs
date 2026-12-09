//! Getting orders out of the door: reserving stock, backorders, shipping and
//! cancelling. An order's lines may be filled from several warehouses; each
//! line keeps its part at each one.

use super::lots::{LotShipment, Reservation};
use super::notice::Notice;
use super::notify::Event;
use super::order::{Order, Status};
use super::{Depot, ledger};
use crate::error::Result;
use crate::fail;
use crate::money::Money;

/// Where an order is to be filled from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    /// One warehouse; with `partial`, what is short waits on backorder.
    One { wh: &'a str, partial: bool },
    /// Whichever warehouses have the stock, nearest the customer first.
    Any,
}

/// How a line is to be reserved: (warehouse, quantity, what is held).
type LinePlan = Vec<(String, i64, Vec<Reservation>)>;

impl Depot {
    /// Quantity of an ordinary product reserved at a warehouse by open
    /// orders, including as a component of kits.
    pub fn reserved(&self, wh: &str, sku: &str) -> i64 {
        self.reservations_at(wh).filter(|r| r.sku == sku).map(|r| r.qty).sum()
    }

    /// Warehouses in the order to fill a customer's order from: nearest by
    /// road where both have places, then the rest in code order.
    pub fn warehouses_by_distance(&self, customer: u32) -> Vec<String> {
        let to = self.customers.get(&customer).and_then(|c| c.place.clone());
        let mut v: Vec<(Option<i64>, String)> = self
            .warehouses
            .values()
            .map(|w| {
                let km = match (&w.place, &to) {
                    (Some(from), Some(to)) => self.route(from, to).ok().map(|r| r.km),
                    _ => None,
                };
                (km, w.code.clone())
            })
            .collect();
        v.sort_by(|a, b| (a.0.is_none(), a.0, &a.1).cmp(&(b.0.is_none(), b.0, &b.1)));
        v.into_iter().map(|(_, c)| c).collect()
    }

    /// Works out what each line would reserve.
    fn plan_reservations(&self, o: &Order, source: Source) -> Result<Vec<LinePlan>> {
        let code = o.code();
        // Lines are reserved in turn, each seeing what earlier ones took.
        let mut pending: Vec<Reservation> = Vec::new();
        let mut plan = Vec::with_capacity(o.lines.len());
        match source {
            Source::One { wh, partial } => {
                for l in &o.lines {
                    let avail = self.available_with(wh, &l.sku, &pending).max(0);
                    if !partial && l.qty > avail {
                        let (need, avail) = (self.fmt_qty(&l.sku, l.qty), self.fmt_qty(&l.sku, avail));
                        fail!("short of {} at {wh}: need {need}, available {avail}", l.sku);
                    }
                    let take = l.qty.min(avail);
                    let held = self.reserve(wh, &l.sku, take, &pending);
                    pending.extend(held.iter().cloned());
                    plan.push(vec![(wh.to_string(), take, held)]);
                }
                if plan.iter().all(|p| p[0].1 == 0) {
                    fail!("nothing available for {code} at {wh}");
                }
            }
            Source::Any => {
                let order = self.warehouses_by_distance(o.customer);
                for l in &o.lines {
                    let mut need = l.qty;
                    let mut parts = Vec::new();
                    for wh in &order {
                        if need == 0 {
                            break;
                        }
                        let take = self.available_with(wh, &l.sku, &pending).max(0).min(need);
                        if take > 0 {
                            let held = self.reserve(wh, &l.sku, take, &pending);
                            pending.extend(held.iter().cloned());
                            parts.push((wh.clone(), take, held));
                            need -= take;
                        }
                    }
                    if need > 0 {
                        let avail: i64 = parts.iter().map(|p| p.1).sum();
                        let (need, avail) = (self.fmt_qty(&l.sku, l.qty), self.fmt_qty(&l.sku, avail));
                        fail!("short of {} at all warehouses: need {need}, available {avail}", l.sku);
                    }
                    plan.push(parts);
                }
            }
        }
        Ok(plan)
    }

    /// Reserves the order's stock. Returns the warehouses it is filled from.
    pub fn confirm_order(&mut self, order: &str, source: Source) -> Result<Vec<String>> {
        if let Source::One { wh, .. } = source {
            self.warehouse(wh)?;
        }
        let o = self.order(order)?;
        if !matches!(o.status, Status::Draft | Status::Approved) {
            fail!("order {order} is {}", o.status);
        }
        if o.lines.is_empty() {
            fail!("order {order} has no lines");
        }
        self.check_approval(o)?;
        self.check_credit(o.id)?;
        let delivery = self.delivery_charge(o)?;
        let plan = self.plan_reservations(o, source)?;
        let mut used: Vec<String> = plan.iter().flatten().filter(|p| p.1 > 0).map(|p| p.0.clone()).collect();
        used.sort();
        used.dedup();
        let home = match source {
            Source::One { wh, .. } => wh.to_string(),
            Source::Any => used.first().cloned().unwrap_or_default(),
        };
        let today = self.today;
        let o = self.order_mut(order)?;
        o.status = Status::Confirmed;
        o.warehouse = Some(home);
        o.confirmed = Some(today);
        o.delivery = delivery;
        let id = o.id;
        for (l, parts) in o.lines.iter_mut().zip(plan) {
            for (wh, take, held) in parts {
                l.hold(&wh, take, held);
            }
        }
        self.note_holding(id);
        self.emit(Event::OrderConfirmed(id));
        Ok(used)
    }

    /// Sends what is reserved on an order, at one warehouse or at each in
    /// turn, raising an invoice for each. Returns (warehouse, invoice).
    pub fn ship_order(&mut self, order: &str, only: Option<&str>) -> Result<Vec<(String, u32, Status)>> {
        let o = self.order(order)?;
        if !o.holds_reservation() {
            fail!("order {order} is {}", o.status);
        }
        let mut from: Vec<String> = o
            .lines
            .iter()
            .flat_map(|l| l.split.iter())
            .filter(|p| p.reserved > 0 && only.is_none_or(|w| w == p.wh))
            .map(|p| p.wh.clone())
            .collect();
        from.sort();
        from.dedup();
        if from.is_empty() {
            match only {
                Some(wh) => fail!("nothing reserved on {order} at {wh}"),
                None => fail!("nothing reserved on {order}"),
            }
        }
        for wh in &from {
            self.ensure_not_counting(wh)?;
        }
        let mut done = Vec::new();
        for wh in from {
            let invoice = self.ship_from(order, &wh)?;
            done.push((wh, invoice, self.order(order)?.status));
        }
        Ok(done)
    }

    /// Sends what is reserved at one warehouse and raises its invoice.
    fn ship_from(&mut self, order: &str, wh: &str) -> Result<u32> {
        let o = self.order(order)?;
        let code = o.code();
        let (o_id, customer) = (o.id, o.customer);
        let today = self.today;
        let costs: Vec<Money> = o.lines.iter().map(|l| self.product_cost(&l.sku)).collect();
        let picks = self.pick_list_at(o, wh);
        self.take_from_bins(wh, &picks);
        let o = self.order_mut(order)?;
        let mut shipment = Vec::new();
        let mut held = Vec::new();
        let mut cost = Money::ZERO;
        for (i, l) in o.lines.iter_mut().enumerate() {
            let q = l.part_mut(wh).reserved;
            if q == 0 {
                continue;
            }
            l.shipped_cost += costs[i] * q;
            cost += costs[i] * q;
            shipment.push((i, q));
            let (here, rest): (Vec<Reservation>, Vec<Reservation>) =
                std::mem::take(&mut l.reservations).into_iter().partition(|r| r.wh == wh);
            l.reservations = rest;
            held.extend(here);
            let part = l.part_mut(wh);
            part.shipped += q;
            part.reserved = 0;
            l.shipped += q;
            l.reserved -= q;
        }
        let waiting = o.lines.iter().any(|l| l.backorder() > 0 || l.reserved > 0);
        o.status = if waiting { Status::PartShipped } else { Status::Shipped };
        o.shipped = Some(today);
        self.note_holding(o_id);
        for r in &held {
            self.take_from_lots(wh, &r.sku, &[(r.lot.clone(), r.qty)]);
            if let Some(name) = &r.lot {
                let s = LotShipment {
                    lot: name.clone(),
                    sku: r.sku.clone(),
                    order: o_id,
                    customer,
                    qty: r.qty,
                    date: today,
                };
                self.lot_shipments.push(s);
            }
            self.change_stock(wh, &r.sku, -r.qty, &format!("ship {code}"))?;
        }
        self.post(format!("ship {code}"), &[(ledger::COST_OF_SALES, cost)], &[(ledger::INVENTORY, cost)]);
        self.emit(Event::OrderShipped(o_id));
        Ok(self.raise_invoice(o_id, &shipment, wh))
    }

    /// Cancels what has not shipped. An order with nothing shipped becomes
    /// `cancelled`; one part-shipped is closed as `shipped`.
    pub fn cancel_order(&mut self, order: &str) -> Result<()> {
        let today = self.today;
        let o = self.order_mut(order)?;
        match o.status {
            Status::Draft | Status::Confirmed | Status::PartShipped => {}
            _ => fail!("order {order} is {}", o.status),
        }
        let shipped_any = o.has_shipped();
        for l in &mut o.lines {
            l.reserved = 0;
            l.reservations.clear();
            for p in &mut l.split {
                p.reserved = 0;
            }
            l.cancelled = l.qty - l.shipped;
        }
        o.status = if shipped_any { Status::Shipped } else { Status::Cancelled };
        o.cancelled = Some(today);
        let id = o.id;
        self.note_holding(id);
        Ok(())
    }

    /// Reserves newly arrived stock of a product for orders waiting at a
    /// warehouse (for it, or for kits containing it), oldest confirmed order
    /// first, lines in order.
    pub fn fill_backorders(&mut self, wh: &str, sku: &str) {
        let mut waiting: Vec<_> =
            self.holding_orders().filter(|o| o.warehouse.as_deref() == Some(wh)).map(|o| (o.confirmed, o.id)).collect();
        waiting.sort();
        for (_, id) in waiting {
            for i in 0..self.orders[&id].lines.len() {
                let l = &self.orders[&id].lines[i];
                let uses = self.components(&l.sku).iter().any(|(c, _)| c == sku);
                if !uses || l.backorder() <= 0 {
                    continue;
                }
                let line_sku = l.sku.clone();
                let q = l.backorder().min(self.available(wh, &line_sku));
                if q <= 0 {
                    continue;
                }
                let held = self.reserve(wh, &line_sku, q, &[]);
                self.orders.get_mut(&id).expect("listed").lines[i].hold(wh, q, held);
                self.notices.push(Notice::BackorderFilled { order: id, sku: line_sku.clone(), qty: q });
                self.emit(Event::BackorderFilled { order: id, sku: line_sku, qty: q });
            }
        }
    }
}
