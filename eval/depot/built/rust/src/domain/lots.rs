//! Lots: named batches of stock, some with an expiry date.
//!
//! The total on hand per warehouse and product is kept in `Depot::stock`;
//! named lots record how much of it belongs to each lot. Whatever is not in
//! a named lot is "no lot".

use super::Depot;
use crate::date::Date;
use crate::error::Result;
use crate::fail;

/// A lot name, or None for stock in no lot.
pub type LotRef = Option<String>;

/// Stock held for an order line: so many of a product from one lot. A kit's
/// line holds its components.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reservation {
    /// The warehouse it is held at.
    pub wh: String,
    pub sku: String,
    pub lot: LotRef,
    pub qty: i64,
}

#[derive(Debug, Clone)]
pub struct Lot {
    pub name: String,
    pub expires: Option<Date>,
    pub qty: i64,
}

/// A product's stock at a warehouse by lot, as reservations see it.
#[derive(Debug, Clone)]
pub struct Bucket {
    pub lot: LotRef,
    pub expires: Option<Date>,
    pub qty: i64,
    pub reserved: i64,
}

impl Bucket {
    pub fn free(&self) -> i64 {
        self.qty - self.reserved
    }
}

/// One shipment out of a lot, for tracing.
#[derive(Debug, Clone)]
pub struct LotShipment {
    pub lot: String,
    pub sku: String,
    pub order: u32,
    pub customer: u32,
    pub qty: i64,
    pub date: Date,
}

impl Depot {
    fn lots_of(&self, wh: &str, sku: &str) -> &[Lot] {
        self.lots.get(&(wh.to_string(), sku.to_string())).map_or(&[], Vec::as_slice)
    }

    /// Stock held in a lot (zero if there is no such lot).
    pub fn lot_qty(&self, wh: &str, sku: &str, lot: &LotRef) -> i64 {
        match lot {
            Some(name) => self.lots_of(wh, sku).iter().find(|l| &l.name == name).map_or(0, |l| l.qty),
            None => self.on_hand(wh, sku) - self.lots_of(wh, sku).iter().map(|l| l.qty).sum::<i64>(),
        }
    }

    /// What open orders have reserved from a lot.
    pub fn lot_reserved(&self, wh: &str, sku: &str, lot: &LotRef) -> i64 {
        self.reservations_at(wh).filter(|r| r.sku == sku && &r.lot == lot).map(|r| r.qty).sum()
    }

    /// Everything open orders hold at a warehouse.
    pub fn reservations_at<'a>(&'a self, wh: &'a str) -> impl Iterator<Item = &'a Reservation> {
        self.holding_orders()
            .flat_map(|o| o.lines.iter())
            .flat_map(|l| l.reservations.iter())
            .filter(move |r| r.wh == wh)
    }

    /// The product's stock at a warehouse by lot: lots that expire soonest
    /// first, then lots with no expiry, then stock in no lot.
    pub fn buckets(&self, wh: &str, sku: &str) -> Vec<Bucket> {
        self.buckets_with(wh, sku, &[])
    }

    /// As `buckets`, counting `pending` reservations not yet made as held.
    fn buckets_with(&self, wh: &str, sku: &str, pending: &[Reservation]) -> Vec<Bucket> {
        let extra = |lot: &LotRef| -> i64 {
            pending.iter().filter(|r| r.wh == wh && r.sku == sku && &r.lot == lot).map(|r| r.qty).sum()
        };
        let mut named: Vec<&Lot> = self.lots_of(wh, sku).iter().collect();
        named.sort_by_key(|l| (l.expires.is_none(), l.expires));
        let mut out: Vec<Bucket> = named
            .into_iter()
            .map(|l| {
                let lot = Some(l.name.clone());
                let reserved = self.lot_reserved(wh, sku, &lot) + extra(&lot);
                Bucket { lot, expires: l.expires, qty: l.qty, reserved }
            })
            .collect();
        let reserved = self.lot_reserved(wh, sku, &None) + extra(&None);
        out.push(Bucket { lot: None, expires: None, qty: self.lot_qty(wh, sku, &None), reserved });
        out
    }

    pub fn is_expired(&self, expires: Option<Date>) -> bool {
        expires.is_some_and(|e| e < self.today)
    }

    /// Units of an ordinary product that open orders could have, beyond
    /// those `pending`: not reserved and not expired.
    pub fn unit_available(&self, wh: &str, sku: &str, pending: &[Reservation]) -> i64 {
        self.buckets_with(wh, sku, pending)
            .iter()
            .filter(|b| !self.is_expired(b.expires))
            .map(|b| b.free().max(0))
            .sum()
    }

    /// Picks up to `qty` free, unexpired units of an ordinary product,
    /// soonest-expiring lots first, beyond those `pending`.
    pub fn allocate_lots(&self, wh: &str, sku: &str, qty: i64, pending: &[Reservation]) -> Vec<Reservation> {
        let mut left = qty;
        let mut picks = Vec::new();
        for b in self.buckets_with(wh, sku, pending) {
            if left == 0 {
                break;
            }
            if self.is_expired(b.expires) || b.free() <= 0 {
                continue;
            }
            let take = b.free().min(left);
            left -= take;
            picks.push(Reservation { wh: wh.to_string(), sku: sku.to_string(), lot: b.lot, qty: take });
        }
        picks
    }

    /// Chooses which lots unreserved stock leaves from when it is taken away
    /// by hand or moved: expired lots first, then stock in no lot, then
    /// soonest-expiring lots. With a lot named, only that lot.
    pub fn pick_removal(&self, wh: &str, sku: &str, qty: i64, lot: Option<&str>) -> Result<Vec<(LotRef, i64)>> {
        if let Some(name) = lot {
            let lot = Some(name.to_string());
            let free = self.lot_qty(wh, sku, &lot) - self.lot_reserved(wh, sku, &lot);
            if qty > free {
                fail!("only {} in lot {name}", self.fmt_qty(sku, free.max(0)));
            }
            return Ok(vec![(lot, qty)]);
        }
        let buckets = self.buckets(wh, sku);
        let (expired, fresh): (Vec<_>, Vec<_>) = buckets.into_iter().partition(|b| self.is_expired(b.expires));
        let (nolot, named): (Vec<_>, Vec<_>) = fresh.into_iter().partition(|b| b.lot.is_none());
        let mut left = qty;
        let mut picks = Vec::new();
        for b in expired.into_iter().chain(nolot).chain(named) {
            if left == 0 {
                break;
            }
            let take = b.free().max(0).min(left);
            if take > 0 {
                left -= take;
                picks.push((b.lot, take));
            }
        }
        Ok(picks)
    }

    /// Changes a named lot's quantity, making the lot if needed.
    pub fn change_lot(&mut self, wh: &str, sku: &str, name: &str, expires: Option<Date>, change: i64) {
        let lots = self.lots.entry((wh.to_string(), sku.to_string())).or_default();
        match lots.iter_mut().find(|l| l.name == name) {
            Some(l) => {
                l.qty += change;
                if expires.is_some() {
                    l.expires = expires;
                }
            }
            None => lots.push(Lot { name: name.to_string(), expires, qty: change }),
        }
    }

    pub fn lot_expiry(&self, wh: &str, sku: &str, name: &str) -> Option<Date> {
        self.lots_of(wh, sku).iter().find(|l| l.name == name).and_then(|l| l.expires)
    }

    /// Takes stock out of the lots given (stock in no lot needs nothing).
    pub fn take_from_lots(&mut self, wh: &str, sku: &str, picks: &[(LotRef, i64)]) {
        for (lot, q) in picks {
            if let Some(name) = lot {
                self.change_lot(wh, sku, name, None, -q);
            }
        }
    }

    /// Whether a lot of this name has ever existed.
    pub fn lot_known(&self, name: &str) -> bool {
        self.lots.values().flatten().any(|l| l.name == name) || self.lot_shipments.iter().any(|s| s.lot == name)
    }
}
