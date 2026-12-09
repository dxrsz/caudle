//! Carriers, their rates, and delivery charges on orders.

use std::collections::BTreeMap;

use super::Depot;
use super::order::Order;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone)]
pub struct Carrier {
    pub code: String,
    pub name: String,
    /// Price bands by zone: (up to grams, price), lightest first.
    pub rates: BTreeMap<String, Vec<(i64, Money)>>,
}

impl Carrier {
    /// The price of the lightest band that takes `grams` to `zone`.
    pub fn price(&self, zone: &str, grams: i64) -> Option<Money> {
        self.rates.get(zone)?.iter().find(|(upto, _)| grams <= *upto).map(|(_, p)| *p)
    }
}

/// The delivery charge fixed on an order when it was confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryCharge {
    pub carrier: String,
    pub price: Money,
}

/// Carrier codes are 1 to 8 capital letters or digits.
pub fn valid_carrier_code(s: &str) -> bool {
    (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

impl Depot {
    pub fn carrier(&self, code: &str) -> Result<&Carrier> {
        match self.carriers.get(code) {
            Some(c) => Ok(c),
            None => fail!("no carrier {code}"),
        }
    }

    pub fn add_carrier(&mut self, code: &str, name: String) -> Result<()> {
        if !valid_carrier_code(code) {
            fail!("invalid carrier code {code}");
        }
        if self.carriers.contains_key(code) {
            fail!("carrier {code} already exists");
        }
        self.made(code.to_string());
        self.carriers.insert(code.to_string(), Carrier { code: code.to_string(), name, rates: BTreeMap::new() });
        Ok(())
    }

    /// Sets the price for parcels up to a weight to a zone.
    pub fn set_rate(&mut self, code: &str, zone: &str, upto: i64, price: Money) -> Result<()> {
        self.carrier(code)?;
        let c = self.carriers.get_mut(code).expect("checked");
        let bands = c.rates.entry(zone.to_string()).or_default();
        match bands.iter_mut().find(|(u, _)| *u == upto) {
            Some(b) => b.1 = price,
            None => {
                bands.push((upto, price));
                bands.sort_by_key(|b| b.0);
            }
        }
        Ok(())
    }

    /// A product's weight in grams; a kit with none of its own weighs what
    /// its components do.
    pub fn product_weight(&self, sku: &str) -> i64 {
        match self.products.get(sku) {
            Some(p) if p.weight == 0 && p.kit.is_some() => {
                self.components(sku).iter().map(|(c, n)| self.product_weight(c) * n).sum()
            }
            Some(p) => p.weight,
            None => 0,
        }
    }

    pub fn order_weight(&self, o: &Order) -> i64 {
        o.lines.iter().map(|l| self.product_weight(&l.sku) * l.qty).sum()
    }

    pub fn order_zone(&self, o: &Order) -> String {
        self.customers.get(&o.customer).map_or_else(|| "local".to_string(), |c| c.zone.clone())
    }

    /// Chooses a carrier for a draft order (`None` to clear it).
    pub fn set_order_carrier(&mut self, order: &str, code: Option<&str>) -> Result<()> {
        self.order(order)?.require_editable()?;
        if let Some(c) = code {
            self.carrier(c)?;
        }
        self.order_mut(order)?.carrier = code.map(str::to_string);
        Ok(())
    }

    /// The delivery charge for an order with its chosen carrier, if any.
    pub fn delivery_charge(&self, o: &Order) -> Result<Option<DeliveryCharge>> {
        let Some(code) = &o.carrier else { return Ok(None) };
        let c = self.carrier(code)?;
        let (zone, grams) = (self.order_zone(o), self.order_weight(o));
        match c.price(&zone, grams) {
            Some(price) => Ok(Some(DeliveryCharge { carrier: c.name.clone(), price })),
            None => fail!("{code} cannot take {grams}g to {zone}"),
        }
    }

    /// Every carrier that could take an order, cheapest first.
    pub fn quotes(&self, o: &Order) -> Vec<(&Carrier, i64, Money)> {
        let (zone, grams) = (self.order_zone(o), self.order_weight(o));
        let mut q: Vec<_> =
            self.carriers.values().filter_map(|c| c.price(&zone, grams).map(|p| (c, grams, p))).collect();
        q.sort_by(|a, b| a.2.cmp(&b.2).then(a.0.code.cmp(&b.0.code)));
        q
    }
}
