use super::currency::BASE;
use super::pricing::Tier;
use super::{Depot, ids};
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone)]
pub struct Customer {
    pub id: u32,
    pub name: String,
    pub city: Option<String>,
    /// The date it was added.
    pub since: Date,
    pub tier: Tier,
    /// An exempt customer pays no tax.
    pub exempt: bool,
    /// Payment terms in days.
    pub terms: i64,
    /// Credit limit; zero means none.
    pub limit: Money,
    pub on_hold: bool,
    /// Delivery zone.
    pub zone: String,
    /// Where the customer is.
    pub place: Option<String>,
    /// The currency the customer trades in.
    pub currency: String,
    /// The sales rep looking after the customer.
    pub rep: Option<u32>,
}

impl Customer {
    pub fn code(&self) -> String {
        customer_code(self.id)
    }
}

pub fn customer_code(id: u32) -> String {
    ids::CUSTOMER.format(id)
}

pub fn parse_customer_code(s: &str) -> Option<u32> {
    ids::CUSTOMER.parse(s)
}

impl Depot {
    pub fn customer(&self, code: &str) -> Result<&Customer> {
        match parse_customer_code(code).and_then(|id| self.customers.get(&id)) {
            Some(c) => Ok(c),
            None => fail!("no customer {code}"),
        }
    }

    pub fn customer_mut(&mut self, code: &str) -> Result<&mut Customer> {
        match parse_customer_code(code).and_then(|id| self.customers.get_mut(&id)) {
            Some(c) => Ok(c),
            None => fail!("no customer {code}"),
        }
    }

    pub fn add_customer(&mut self, name: String, city: Option<String>) -> u32 {
        self.last_customer_id += 1;
        let id = self.last_customer_id;
        self.made(customer_code(id));
        self.customers.insert(
            id,
            Customer {
                id,
                name,
                city,
                since: self.today,
                tier: Tier::default(),
                exempt: false,
                terms: self.config.terms_default,
                limit: Money::ZERO,
                on_hold: false,
                zone: "local".to_string(),
                place: None,
                currency: BASE.to_string(),
                rep: None,
            },
        );
        id
    }

    pub fn remove_customer(&mut self, code: &str) -> Result<Customer> {
        let id = self.customer(code)?.id;
        if self.orders.values().any(|o| o.customer == id) {
            fail!("customer {code} has orders");
        }
        Ok(self.customers.remove(&id).expect("checked"))
    }
}
