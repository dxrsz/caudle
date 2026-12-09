//! Transfers: stock on its way from one warehouse to another.

use std::fmt;

use super::{Depot, ids};
use crate::date::Date;
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferStatus {
    Draft,
    Sent,
    PartReceived,
    Received,
}

impl fmt::Display for TransferStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            TransferStatus::Draft => "draft",
            TransferStatus::Sent => "sent",
            TransferStatus::PartReceived => "part-received",
            TransferStatus::Received => "received",
        })
    }
}

#[derive(Debug, Clone)]
pub struct TransferLine {
    pub sku: String,
    pub qty: i64,
    pub received: i64,
}

#[derive(Debug, Clone)]
pub struct Transfer {
    pub id: u32,
    pub from: String,
    pub to: String,
    pub status: TransferStatus,
    pub created: Date,
    pub sent: Option<Date>,
    pub lines: Vec<TransferLine>,
}

impl Transfer {
    pub fn code(&self) -> String {
        ids::TRANSFER.format(self.id)
    }

    fn require(&self, status: TransferStatus) -> Result<()> {
        if self.status != status {
            fail!("transfer {} is {}", self.code(), self.status);
        }
        Ok(())
    }
}

impl Depot {
    pub fn transfer(&self, code: &str) -> Result<&Transfer> {
        match ids::TRANSFER.parse(code).and_then(|id| self.transfers.get(&id)) {
            Some(t) => Ok(t),
            None => fail!("no transfer {code}"),
        }
    }

    fn transfer_mut(&mut self, code: &str) -> Result<&mut Transfer> {
        let id = self.transfer(code)?.id;
        Ok(self.transfers.get_mut(&id).expect("checked"))
    }

    pub fn new_transfer(&mut self, from: &str, to: &str) -> Result<u32> {
        self.warehouse(from)?;
        self.warehouse(to)?;
        if from == to {
            fail!("cannot move stock to the same warehouse");
        }
        self.last_transfer_id += 1;
        let id = self.last_transfer_id;
        let t = Transfer {
            id,
            from: from.to_string(),
            to: to.to_string(),
            status: TransferStatus::Draft,
            created: self.today,
            sent: None,
            lines: Vec::new(),
        };
        self.made(t.code());
        self.transfers.insert(id, t);
        Ok(id)
    }

    /// Adds to a draft transfer what is available to send; returns the
    /// line's quantity.
    pub fn add_to_transfer(&mut self, code: &str, sku: &str, qty: i64) -> Result<i64> {
        let t = self.transfer(code)?;
        t.require(TransferStatus::Draft)?;
        let already = t.lines.iter().find(|l| l.sku == sku).map_or(0, |l| l.qty);
        self.check_stock_change(&t.from, sku, -(already + qty))?;
        let t = self.transfer_mut(code)?;
        match t.lines.iter_mut().find(|l| l.sku == sku) {
            Some(l) => l.qty += qty,
            None => t.lines.push(TransferLine { sku: sku.to_string(), qty, received: 0 }),
        }
        Ok(already + qty)
    }

    /// Takes the stock out of the sending warehouse; it is then in transit.
    pub fn send_transfer(&mut self, code: &str) -> Result<()> {
        let t = self.transfer(code)?.clone();
        t.require(TransferStatus::Draft)?;
        if t.lines.is_empty() {
            fail!("transfer {code} has no lines");
        }
        self.ensure_not_counting(&t.from)?;
        for l in &t.lines {
            self.check_stock_change(&t.from, &l.sku, -l.qty)?;
        }
        for l in &t.lines {
            let picks = self.pick_removal(&t.from, &l.sku, l.qty, None)?;
            self.take_from_lots(&t.from, &l.sku, &picks);
            self.change_stock(&t.from, &l.sku, -l.qty, &format!("transfer {code} out"))?;
        }
        let today = self.today;
        let t = self.transfer_mut(code)?;
        t.status = TransferStatus::Sent;
        t.sent = Some(today);
        Ok(())
    }

    /// Books stock in transit into the receiving warehouse: one product's
    /// quantity, or everything still to come. Returns (SKU, received so far,
    /// sent, now on hand) for each product booked in.
    pub fn receive_transfer(&mut self, code: &str, part: Option<(&str, i64)>) -> Result<Vec<(String, i64, i64, i64)>> {
        let t = self.transfer(code)?.clone();
        if !matches!(t.status, TransferStatus::Sent | TransferStatus::PartReceived) {
            fail!("transfer {code} is {}", t.status);
        }
        self.ensure_not_counting(&t.to)?;
        let todo: Vec<(String, i64)> = match part {
            Some((sku, qty)) => {
                let Some(l) = t.lines.iter().find(|l| l.sku == sku) else { fail!("{sku} is not on {code}") };
                if qty > l.qty - l.received {
                    fail!("only {} of {sku} still to come", self.fmt_qty(sku, l.qty - l.received));
                }
                vec![(sku.to_string(), qty)]
            }
            None => {
                t.lines.iter().filter(|l| l.qty > l.received).map(|l| (l.sku.clone(), l.qty - l.received)).collect()
            }
        };
        let mut done = Vec::new();
        for (sku, qty) in todo {
            let t = self.transfer_mut(code)?;
            let l = t.lines.iter_mut().find(|l| l.sku == sku).expect("listed");
            l.received += qty;
            let (got, sent) = (l.received, l.qty);
            let to = t.to.clone();
            let on_hand = self.change_stock(&to, &sku, qty, &format!("transfer {code} in"))?;
            done.push((sku, got, sent, on_hand));
        }
        let t = self.transfer_mut(code)?;
        t.status = if t.lines.iter().all(|l| l.received >= l.qty) {
            TransferStatus::Received
        } else {
            TransferStatus::PartReceived
        };
        Ok(done)
    }

    /// Stock in transit by SKU.
    pub fn in_transit(&self) -> std::collections::BTreeMap<String, i64> {
        let mut m = std::collections::BTreeMap::new();
        for t in
            self.transfers.values().filter(|t| matches!(t.status, TransferStatus::Sent | TransferStatus::PartReceived))
        {
            for l in &t.lines {
                *m.entry(l.sku.clone()).or_insert(0) += l.qty - l.received;
            }
        }
        m.retain(|_, q| *q != 0);
        m
    }
}
