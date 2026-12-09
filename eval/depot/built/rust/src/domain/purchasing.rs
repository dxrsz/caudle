//! Suppliers and purchase orders.

use std::fmt;

use super::{Depot, ids, ledger};
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone)]
pub struct Supplier {
    pub id: u32,
    pub name: String,
}

impl Supplier {
    pub fn code(&self) -> String {
        ids::SUPPLIER.format(self.id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoStatus {
    Draft,
    Sent,
    PartReceived,
    Received,
    Cancelled,
}

impl PoStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PoStatus::Draft => "draft",
            PoStatus::Sent => "sent",
            PoStatus::PartReceived => "part-received",
            PoStatus::Received => "received",
            PoStatus::Cancelled => "cancelled",
        }
    }
}

impl fmt::Display for PoStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct PoLine {
    pub sku: String,
    pub ordered: i64,
    pub received: i64,
    /// No longer expected: cancelled before it arrived.
    pub cancelled: i64,
    pub cost: Money,
}

impl PoLine {
    pub fn amount(&self) -> Money {
        self.cost * self.ordered
    }

    pub fn outstanding(&self) -> i64 {
        self.ordered - self.received - self.cancelled
    }
}

#[derive(Debug, Clone)]
pub struct PurchaseOrder {
    pub id: u32,
    pub supplier: u32,
    pub warehouse: String,
    pub status: PoStatus,
    pub created: Date,
    pub sent: Option<Date>,
    pub lines: Vec<PoLine>,
}

impl PurchaseOrder {
    pub fn code(&self) -> String {
        ids::PURCHASE_ORDER.format(self.id)
    }

    pub fn total(&self) -> Money {
        self.lines.iter().map(PoLine::amount).sum()
    }

    pub fn require(&self, status: PoStatus) -> Result<()> {
        if self.status != status {
            fail!("purchase order {} is {}", self.code(), self.status);
        }
        Ok(())
    }

    fn require_open(&self) -> Result<()> {
        if !matches!(self.status, PoStatus::Sent | PoStatus::PartReceived) {
            fail!("purchase order {} is {}", self.code(), self.status);
        }
        Ok(())
    }
}

impl Depot {
    pub fn supplier(&self, code: &str) -> Result<&Supplier> {
        match ids::SUPPLIER.parse(code).and_then(|id| self.suppliers.get(&id)) {
            Some(s) => Ok(s),
            None => fail!("no supplier {code}"),
        }
    }

    pub fn add_supplier(&mut self, name: String) -> u32 {
        self.last_supplier_id += 1;
        let id = self.last_supplier_id;
        self.made(ids::SUPPLIER.format(id));
        self.suppliers.insert(id, Supplier { id, name });
        id
    }

    pub fn purchase_order(&self, code: &str) -> Result<&PurchaseOrder> {
        match ids::PURCHASE_ORDER.parse(code).and_then(|id| self.purchase_orders.get(&id)) {
            Some(p) => Ok(p),
            None => fail!("no purchase order {code}"),
        }
    }

    fn purchase_order_mut(&mut self, code: &str) -> Result<&mut PurchaseOrder> {
        match ids::PURCHASE_ORDER.parse(code).and_then(|id| self.purchase_orders.get_mut(&id)) {
            Some(p) => Ok(p),
            None => fail!("no purchase order {code}"),
        }
    }

    pub fn new_purchase_order(&mut self, supplier: &str, wh: &str) -> Result<u32> {
        let supplier = self.supplier(supplier)?.id;
        self.warehouse(wh)?;
        self.last_po_id += 1;
        let id = self.last_po_id;
        let po = PurchaseOrder {
            id,
            supplier,
            warehouse: wh.to_string(),
            status: PoStatus::Draft,
            created: self.today,
            sent: None,
            lines: Vec::new(),
        };
        self.made(ids::PURCHASE_ORDER.format(id));
        self.purchase_orders.insert(id, po);
        Ok(id)
    }

    /// Adds to a draft purchase order; returns the line's quantity.
    pub fn add_to_po(&mut self, po: &str, sku: &str, qty: i64, cost: Money) -> Result<i64> {
        self.purchase_order(po)?.require(PoStatus::Draft)?;
        self.product(sku)?;
        let p = self.purchase_order_mut(po)?;
        match p.lines.iter_mut().find(|l| l.sku == sku) {
            Some(l) => {
                l.ordered += qty;
                l.cost = cost;
                Ok(l.ordered)
            }
            None => {
                p.lines.push(PoLine { sku: sku.to_string(), ordered: qty, received: 0, cancelled: 0, cost });
                Ok(qty)
            }
        }
    }

    pub fn send_po(&mut self, po: &str) -> Result<()> {
        let today = self.today;
        let p = self.purchase_order_mut(po)?;
        p.require(PoStatus::Draft)?;
        if p.lines.is_empty() {
            fail!("purchase order {po} has no lines");
        }
        p.status = PoStatus::Sent;
        p.sent = Some(today);
        Ok(())
    }

    /// Takes delivery of goods into stock. Returns (received so far, ordered,
    /// now on hand).
    pub fn receive_po(&mut self, po: &str, sku: &str, qty: i64) -> Result<(i64, i64, i64)> {
        let p = self.purchase_order(po)?;
        p.require_open()?;
        let Some(l) = p.lines.iter().find(|l| l.sku == sku) else {
            fail!("{sku} is not on {po}");
        };
        if qty > l.outstanding() {
            fail!("only {} of {sku} still to come", self.fmt_qty(sku, l.outstanding()));
        }
        let wh = p.warehouse.clone();
        let code = p.code();
        let p = self.purchase_order_mut(po)?;
        let l = p.lines.iter_mut().find(|l| l.sku == sku).expect("checked");
        l.received += qty;
        let (received, ordered, cost) = (l.received, l.ordered, l.cost);
        p.status =
            if p.lines.iter().all(|l| l.outstanding() == 0) { PoStatus::Received } else { PoStatus::PartReceived };
        let on_hand =
            self.receive_stock(&wh, sku, qty, Some(cost), None, ledger::PAYABLES, &format!("receive {code}"))?;
        Ok((received, ordered, on_hand))
    }

    /// Cancels what has not arrived. A purchase order with nothing received
    /// becomes `cancelled`; one part-received is closed as `received`.
    pub fn cancel_po(&mut self, po: &str) -> Result<()> {
        let p = self.purchase_order_mut(po)?;
        if !matches!(p.status, PoStatus::Draft | PoStatus::Sent | PoStatus::PartReceived) {
            fail!("purchase order {po} is {}", p.status);
        }
        let any = p.lines.iter().any(|l| l.received > 0);
        for l in &mut p.lines {
            l.cancelled = l.ordered - l.received;
        }
        p.status = if any { PoStatus::Received } else { PoStatus::Cancelled };
        Ok(())
    }
}
