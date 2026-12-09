use super::delivery::DeliveryCharge;
use super::discount::percent_of;
use super::lots::Reservation;
use super::{Depot, ids};
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone)]
pub struct OrderLine {
    pub sku: String,
    pub qty: i64,
    /// The product's price when the line was first added.
    pub price: Money,
    /// Percentage taken off this line (0 for none).
    pub disc_pct: i64,
    /// Held for this line at the order's warehouse, not yet shipped.
    pub reserved: i64,
    /// The stock held: which products (a kit's components) from which lots
    /// at which warehouses.
    pub reservations: Vec<Reservation>,
    /// How much of the line is reserved and has shipped at each warehouse.
    pub split: Vec<WhPart>,
    /// Sent so far.
    pub shipped: i64,
    /// No longer wanted: cancelled before it shipped.
    pub cancelled: i64,
    /// Average cost of what has shipped, at the moment it shipped.
    pub shipped_cost: Money,
}

impl OrderLine {
    /// A warehouse's part of the line, made if it has none yet.
    pub fn part_mut(&mut self, wh: &str) -> &mut WhPart {
        if let Some(i) = self.split.iter().position(|p| p.wh == wh) {
            return &mut self.split[i];
        }
        self.split.push(WhPart { wh: wh.to_string(), reserved: 0, shipped: 0 });
        self.split.last_mut().expect("just pushed")
    }

    /// Reserves more of the line at a warehouse.
    pub fn hold(&mut self, wh: &str, qty: i64, held: Vec<Reservation>) {
        if qty == 0 {
            return;
        }
        self.reserved += qty;
        self.part_mut(wh).reserved += qty;
        for r in held {
            match self.reservations.iter_mut().find(|e| e.wh == r.wh && e.sku == r.sku && e.lot == r.lot) {
                Some(e) => e.qty += r.qty,
                None => self.reservations.push(r),
            }
        }
    }

    /// Quantity times price, before any line discount.
    pub fn gross(&self) -> Money {
        self.price * self.qty
    }

    /// Still waiting for stock, once the order is confirmed.
    pub fn backorder(&self) -> i64 {
        self.qty - self.reserved - self.shipped - self.cancelled
    }

    /// What the line comes to after its discount.
    pub fn amount(&self) -> Money {
        let g = self.gross();
        g - percent_of(g, self.disc_pct)
    }
}

/// One warehouse's part of an order line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhPart {
    pub wh: String,
    pub reserved: i64,
    pub shipped: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Draft,
    /// Waiting for approval.
    Pending,
    Approved,
    Confirmed,
    PartShipped,
    Shipped,
    Cancelled,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Draft => "draft",
            Status::Pending => "pending",
            Status::Approved => "approved",
            Status::Confirmed => "confirmed",
            Status::PartShipped => "part-shipped",
            Status::Shipped => "shipped",
            Status::Cancelled => "cancelled",
        }
    }
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct Order {
    pub id: u32,
    /// The order-number prefix in force when it was made.
    pub prefix: String,
    pub customer: u32,
    pub status: Status,
    /// The warehouse stock is reserved at, once confirmed.
    pub warehouse: Option<String>,
    pub created: Date,
    pub confirmed: Option<Date>,
    pub shipped: Option<Date>,
    pub cancelled: Option<Date>,
    /// Lines in the order they were first added.
    pub lines: Vec<OrderLine>,
    /// The discount code on the order, if any.
    pub discount: Option<String>,
    /// The carrier chosen, and the charge fixed when confirmed.
    pub carrier: Option<String>,
    /// The customer's currency when the order was made; prices are in it.
    pub currency: String,
    /// Whether its prices include tax (the setting when it was made).
    pub tax_inclusive: bool,
    pub delivery: Option<DeliveryCharge>,
    /// Who asked for approval and when; who approved it; why it was rejected.
    pub submitted: Option<(Date, String)>,
    pub approved: Option<(Date, String)>,
    pub rejected: Option<String>,
}

impl Order {
    pub fn code(&self) -> String {
        ids::with_prefix(&self.prefix, self.id, ids::ORDER_WIDTH)
    }

    pub fn line(&self, sku: &str) -> Option<&OrderLine> {
        self.lines.iter().find(|l| l.sku == sku)
    }

    /// Fails unless the order is in the given status.
    pub fn require(&self, status: Status) -> Result<()> {
        if self.status != status {
            fail!("order {} is {}", self.code(), self.status);
        }
        Ok(())
    }

    /// Sets a product's line to a quantity and unit price, adding the line
    /// if it is new.
    pub fn put_line(&mut self, sku: &str, qty: i64, price: Money) {
        match self.lines.iter_mut().find(|l| l.sku == sku) {
            Some(l) => {
                l.qty = qty;
                l.price = price;
            }
            None => self.lines.push(OrderLine {
                sku: sku.to_string(),
                qty,
                price,
                disc_pct: 0,
                reserved: 0,
                reservations: Vec::new(),
                split: Vec::new(),
                shipped: 0,
                cancelled: 0,
                shipped_cost: Money::ZERO,
            }),
        }
    }

    /// Fails unless the order's lines may be changed: a draft, or an
    /// approved order (which goes back to draft when changed).
    pub fn require_editable(&self) -> Result<()> {
        if !matches!(self.status, Status::Draft | Status::Approved) {
            fail!("order {} is {}", self.code(), self.status);
        }
        Ok(())
    }

    /// Notes a change to the lines: an approved order needs approving again.
    pub fn edited(&mut self) {
        if self.status == Status::Approved {
            self.status = Status::Draft;
            self.approved = None;
        }
    }

    /// Whether this order currently holds stock reserved.
    pub fn holds_reservation(&self) -> bool {
        matches!(self.status, Status::Confirmed | Status::PartShipped)
    }

    /// The warehouses the order is filled from, in code order.
    pub fn warehouses(&self) -> Vec<String> {
        let mut v: Vec<String> = self.lines.iter().flat_map(|l| l.split.iter()).map(|p| p.wh.clone()).collect();
        v.sort();
        v.dedup();
        if v.is_empty() {
            v.extend(self.warehouse.clone());
        }
        v
    }

    /// Whether any goods have gone out on this order.
    pub fn has_shipped(&self) -> bool {
        self.lines.iter().any(|l| l.shipped > 0)
    }
}

impl Depot {
    /// An order's code, or `-` for none.
    pub fn order_ref(&self, id: Option<u32>) -> String {
        id.map_or_else(|| "-".to_string(), |id| self.order_code(id))
    }

    /// An order's code, by its number.
    pub fn order_code(&self, id: u32) -> String {
        self.orders.get(&id).map_or_else(|| ids::ORDER.format(id), Order::code)
    }

    pub fn order(&self, code: &str) -> Result<&Order> {
        match ids::trailing_number(code).and_then(|id| self.orders.get(&id)).filter(|o| o.code() == code) {
            Some(o) => Ok(o),
            None => fail!("no order {code}"),
        }
    }

    pub(super) fn order_mut(&mut self, code: &str) -> Result<&mut Order> {
        match ids::trailing_number(code).and_then(|id| self.orders.get_mut(&id)).filter(|o| o.code() == code) {
            Some(o) => Ok(o),
            None => fail!("no order {code}"),
        }
    }

    /// A new, empty draft for a customer, dated today, in their currency.
    pub fn blank_order(&self, id: u32, customer: u32) -> Order {
        let c = &self.customers[&customer];
        Order {
            id,
            prefix: self.config.order_prefix.clone(),
            customer,
            status: Status::Draft,
            warehouse: None,
            created: self.today,
            confirmed: None,
            shipped: None,
            cancelled: None,
            lines: Vec::new(),
            discount: None,
            carrier: None,
            currency: c.currency.clone(),
            tax_inclusive: self.config.tax_inclusive,
            delivery: None,
            submitted: None,
            approved: None,
            rejected: None,
        }
    }

    pub fn new_order(&mut self, customer: &str) -> Result<u32> {
        let customer = self.customer(customer)?.id;
        self.last_order_id += 1;
        let o = self.blank_order(self.last_order_id, customer);
        let id = o.id;
        self.made(o.code());
        self.orders.insert(id, o);
        Ok(id)
    }

    /// What a line of a product comes to with `qty` more of it: its new
    /// quantity and unit price, priced as on the document's date.
    pub fn price_line(&self, o: &Order, sku: &str, qty: i64) -> Result<(i64, Money)> {
        let tier = self.customers.get(&o.customer).map(|c| c.tier).unwrap_or_default();
        let new_qty = o.line(sku).map_or(0, |l| l.qty) + qty;
        let rate = self.rate_today(&o.currency);
        Ok((new_qty, rate.from_base(self.unit_price(sku, tier, new_qty, o.created)?)))
    }

    /// Adds a quantity of a product to an order; returns the line's new quantity.
    pub fn add_to_order(&mut self, order: &str, sku: &str, qty: i64) -> Result<i64> {
        let o = self.order(order)?;
        o.require_editable()?;
        let (new_qty, price) = self.price_line(o, sku, qty)?;
        let o = self.order_mut(order)?;
        o.edited();
        o.put_line(sku, new_qty, price);
        Ok(new_qty)
    }

    pub fn remove_from_order(&mut self, order: &str, sku: &str) -> Result<()> {
        let o = self.order_mut(order)?;
        o.require_editable()?;
        let Some(i) = o.lines.iter().position(|l| l.sku == sku) else {
            fail!("{sku} is not on {order}");
        };
        o.edited();
        o.lines.remove(i);
        Ok(())
    }
}

impl Depot {
    /// Puts a discount code on a draft order, or takes it off with `None`.
    pub fn set_order_discount(&mut self, order: &str, code: Option<&str>) -> Result<()> {
        self.order(order)?.require_editable()?;
        if let Some(c) = code {
            self.discount(c)?;
        }
        let o = self.order_mut(order)?;
        o.edited();
        o.discount = code.map(str::to_string);
        Ok(())
    }

    pub fn set_line_discount(&mut self, order: &str, sku: &str, pct: i64) -> Result<()> {
        let o = self.order_mut(order)?;
        o.require_editable()?;
        if o.line(sku).is_none() {
            fail!("{sku} is not on {order}");
        }
        o.edited();
        let l = o.lines.iter_mut().find(|l| l.sku == sku).expect("checked");
        l.disc_pct = pct;
        Ok(())
    }
}
