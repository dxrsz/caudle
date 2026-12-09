use std::fmt;

use super::Depot;
use super::timeline::Timeline;
use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

/// How a product is sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Unit {
    #[default]
    Each,
    Box,
    Kg,
    M,
}

impl Unit {
    pub fn parse(s: &str) -> Result<Unit> {
        Ok(match s {
            "each" => Unit::Each,
            "box" => Unit::Box,
            "kg" => Unit::Kg,
            "m" => Unit::M,
            _ => fail!("invalid unit {s}"),
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Unit::Each => "each",
            Unit::Box => "box",
            Unit::Kg => "kg",
            Unit::M => "m",
        }
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct Product {
    pub sku: String,
    pub name: String,
    /// The base price over time.
    pub prices: Timeline,
    pub category: Option<String>,
    pub unit: Unit,
    pub tax_class: Option<String>,
    /// Average cost of the stock held.
    pub cost: Money,
    /// How many a case holds; 1 means not sold in cases.
    pub pack: i64,
    /// For a kit, its components and how many of each.
    pub kit: Option<Vec<(String, i64)>>,
    /// Weight in grams.
    pub weight: i64,
    /// Below this much available at a warehouse, stock is low.
    pub reorder: i64,
    /// Length, width and height in millimetres.
    pub size: [i64; 3],
    /// Days from ordering to delivery.
    pub lead_time: i64,
    /// Who it is usually bought from.
    pub supplier: Option<u32>,
}

impl Product {
    /// The base price on a day (the first price, before there was one).
    pub fn price_on(&self, day: Date) -> Money {
        self.prices.at(day).or_else(|| self.prices.spans().first().map(|s| s.2)).unwrap_or_default()
    }

    /// A product priced from a day on.
    pub fn new(sku: String, name: String, price: Money, from: Date) -> Self {
        Product {
            sku,
            name,
            prices: Timeline::starting(from, price),
            category: None,
            unit: Unit::default(),
            tax_class: None,
            cost: Money::ZERO,
            pack: 1,
            kit: None,
            weight: 0,
            reorder: 0,
            size: [0; 3],
            lead_time: 0,
            supplier: None,
        }
    }
}

/// A SKU is 1 to 12 characters, each a capital letter, a digit or `-`.
pub fn valid_sku(s: &str) -> bool {
    (1..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
}

impl Depot {
    pub fn product(&self, sku: &str) -> Result<&Product> {
        match self.products.get(sku) {
            Some(p) => Ok(p),
            None => fail!("no product {sku}"),
        }
    }

    pub fn product_mut(&mut self, sku: &str) -> Result<&mut Product> {
        match self.products.get_mut(sku) {
            Some(p) => Ok(p),
            None => fail!("no product {sku}"),
        }
    }

    pub fn add_product(&mut self, p: Product) -> Result<()> {
        if self.products.contains_key(&p.sku) {
            fail!("product {} already exists", p.sku);
        }
        self.made(p.sku.clone());
        self.products.insert(p.sku.clone(), p);
        Ok(())
    }

    pub fn remove_product(&mut self, sku: &str) -> Result<Product> {
        self.product(sku)?;
        if self.total_on_hand(sku) != 0 {
            fail!("product {sku} has stock");
        }
        if self.orders.values().any(|o| o.line(sku).is_some()) {
            fail!("product {sku} is on an order");
        }
        Ok(self.products.remove(sku).expect("checked"))
    }

    /// Products in SKU order, optionally only those filed in a category or
    /// any category inside it.
    pub fn products_in(&self, category: Option<&str>) -> Result<Vec<&Product>> {
        if let Some(c) = category {
            self.category(c)?;
        }
        Ok(self
            .products
            .values()
            .filter(|p| match category {
                None => true,
                Some(c) => p.category.as_deref().is_some_and(|pc| self.category_within(pc, c)),
            })
            .collect())
    }
}
