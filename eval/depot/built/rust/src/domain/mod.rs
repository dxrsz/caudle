//! The business data and its rules, independent of the command language.

pub mod aging;
pub mod approvals;
pub mod audit;
pub mod bills;
pub mod bins;
pub mod budget;
pub mod calendar;
pub mod category;
pub mod config;
pub mod counts;
pub mod credit;
pub mod currency;
pub mod customer;
pub mod delivery;
pub mod discount;
pub mod dunning;
pub mod fulfilment;
pub mod ids;
pub mod index;
pub mod integrity;
pub mod invoice;
pub mod jobs;
pub mod kits;
pub mod ledger;
pub mod lots;
pub mod notes;
pub mod notice;
pub mod notify;
pub mod order;
pub mod packing;
pub mod packs;
pub mod payment;
pub mod pricing;
pub mod product;
pub mod promo;
pub mod purchasing;
pub mod quotes;
pub mod rekey;
pub mod reorder;
pub mod reps;
pub mod returns;
pub mod routes;
pub mod snapshots;
pub mod standing;
pub mod statement;
pub mod stock;
pub mod tax;
pub mod timeline;
pub mod totals;
pub mod transfers;
pub mod users;

use std::collections::BTreeMap;

use crate::date::Date;
use crate::error::Result;
use crate::fail;

pub use customer::Customer;
pub use order::Order;
pub use product::Product;
pub use stock::{Movement, Warehouse};

/// Everything the program knows. Lives for one run.
#[derive(Default, Clone)]
pub struct Depot {
    /// The business date.
    pub today: Date,
    pub products: BTreeMap<String, Product>,
    /// Tier prices and breaks by SKU.
    pub price_lists: BTreeMap<String, pricing::PriceList>,
    pub discounts: BTreeMap<String, discount::Discount>,
    pub tax_classes: BTreeMap<String, tax::TaxClass>,
    pub invoices: BTreeMap<u32, invoice::Invoice>,
    pub last_invoice_id: u32,
    pub payments: BTreeMap<u32, payment::Payment>,
    pub last_payment_id: u32,
    /// Unused credit by customer.
    pub credits: BTreeMap<u32, crate::money::Money>,
    pub returns: BTreeMap<u32, returns::Return>,
    pub last_return_id: u32,
    /// Side effects of the current command, to report after its output.
    pub notices: Vec<notice::Notice>,
    pub suppliers: BTreeMap<u32, purchasing::Supplier>,
    pub last_supplier_id: u32,
    pub purchase_orders: BTreeMap<u32, purchasing::PurchaseOrder>,
    pub last_po_id: u32,
    pub ledger: ledger::Ledger,
    pub audit: audit::AuditLog,
    /// The id of the last thing the current command made, if any.
    pub made: Option<String>,
    /// Set by a command that, this time, changed nothing.
    pub unchanged: bool,
    /// Document templates by name: their lines.
    pub templates: BTreeMap<String, Vec<String>>,
    pub promos: BTreeMap<String, promo::Promo>,
    pub carriers: BTreeMap<String, delivery::Carrier>,
    /// Holidays by date: their names.
    pub holidays: BTreeMap<Date, String>,
    pub places: BTreeMap<String, routes::Place>,
    /// Roads by the two places they join, as entered: length in km.
    pub roads: BTreeMap<(String, String), i64>,
    pub currencies: BTreeMap<String, currency::Currency>,
    pub users: BTreeMap<String, users::User>,
    pub config: config::Config,
    /// The user running the current command.
    pub actor: String,
    /// Events raised by the current command, waiting to be dispatched.
    pub events: Vec<notify::Event>,
    pub rules: Vec<notify::Rule>,
    pub last_rule_no: u32,
    pub outbox: Vec<notify::Message>,
    pub last_message_no: u32,
    pub jobs: Vec<jobs::Job>,
    /// Where a date command is moving the business date to; the
    /// interpreter moves it there day by day, running jobs.
    pub date_target: Option<Date>,
    pub standing_orders: BTreeMap<u32, standing::Standing>,
    pub last_standing_id: u32,
    pub reps: BTreeMap<u32, reps::Rep>,
    pub last_rep_id: u32,
    pub commission_plan: reps::Plan,
    /// Open stock counts by warehouse.
    pub counts: BTreeMap<String, counts::Count>,
    /// Bins by warehouse, and what each holds by (warehouse, bin, SKU).
    pub bins: BTreeMap<String, std::collections::BTreeSet<String>>,
    pub bin_stock: BTreeMap<(String, String, String), i64>,
    pub cartons: BTreeMap<String, packing::Carton>,
    pub snapshots: BTreeMap<String, snapshots::Snapshot>,
    /// Counts things that happen, to order them within a day.
    pub last_seq: u64,
    /// Budgets by (account, month).
    pub budgets: BTreeMap<(ledger::AccountCode, crate::date::Month), crate::money::Money>,
    pub quotes: BTreeMap<u32, quotes::Quote>,
    pub last_quote_id: u32,
    pub transfers: BTreeMap<u32, transfers::Transfer>,
    pub last_transfer_id: u32,
    pub notes: BTreeMap<notes::RecordKey, notes::Notes>,
    pub tags: BTreeMap<notes::RecordKey, std::collections::BTreeSet<String>>,
    /// Lookups kept up to date beside the records.
    pub idx: index::Indexes,
    pub bills: BTreeMap<u32, bills::Bill>,
    pub last_bill_id: u32,
    pub categories: BTreeMap<String, category::Category>,
    pub customers: BTreeMap<u32, Customer>,
    pub last_customer_id: u32,
    pub warehouses: BTreeMap<String, Warehouse>,
    /// On-hand quantity by (warehouse, SKU). Zero entries are removed.
    pub stock: BTreeMap<(String, String), i64>,
    pub movements: Vec<Movement>,
    /// Named lots by (warehouse, SKU).
    pub lots: BTreeMap<(String, String), Vec<lots::Lot>>,
    pub lot_shipments: Vec<lots::LotShipment>,
    pub orders: BTreeMap<u32, Order>,
    pub last_order_id: u32,
}

impl Depot {
    pub fn set_date(&mut self, d: Date) -> Result<()> {
        if d < self.today {
            fail!("date cannot move backwards");
        }
        self.date_target = Some(d);
        Ok(())
    }
}

impl Depot {
    /// Notes that the current command made something with this id.
    pub fn made(&mut self, id: String) {
        self.made = Some(id);
    }
}

impl Depot {
    /// The next number in the order things happen.
    pub fn next_seq(&mut self) -> u64 {
        self.last_seq += 1;
        self.last_seq
    }
}
