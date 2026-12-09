//! Currencies and exchange rates. The books are kept in the base currency.

use std::fmt;

use super::Depot;
use crate::date::Date;
use crate::error::{Error, Result};
use crate::fail;
use crate::money::Money;

pub const BASE: &str = "GBP";

/// How much base currency one unit is worth, in ten-thousandths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rate(pub i64);

impl Rate {
    pub const ONE: Rate = Rate(10_000);

    /// Parses a rate with up to four decimals, greater than zero.
    pub fn parse(s: &str) -> Result<Rate> {
        let bad = || Error::new(format!("invalid rate {s}"));
        let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
        let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty() || !digits(whole) || !digits(frac) || frac.len() > 4 || (s.contains('.') && frac.is_empty())
        {
            return Err(bad());
        }
        let w: i64 = whole.parse().map_err(|_| bad())?;
        let f: i64 = format!("{frac:0<4}").parse().map_err(|_| bad())?;
        let r = w.checked_mul(10_000).and_then(|x| x.checked_add(f)).ok_or_else(bad)?;
        if r <= 0 {
            return Err(bad());
        }
        Ok(Rate(r))
    }

    /// An amount in this currency, in base currency.
    pub fn to_base(self, m: Money) -> Money {
        m.scale(self.0, 10_000)
    }

    /// A base-currency amount in this currency.
    pub fn from_base(self, m: Money) -> Money {
        m.scale(10_000, self.0)
    }
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&format!("{}.{:04}", self.0 / 10_000, self.0 % 10_000))
    }
}

#[derive(Debug, Clone)]
pub struct Currency {
    pub code: String,
    /// Rates by the date they apply from, earliest first.
    pub rates: Vec<(Date, Rate)>,
}

/// Currency codes are three capital letters.
pub fn valid_currency_code(s: &str) -> bool {
    s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase())
}

impl Depot {
    pub fn currency(&self, code: &str) -> Result<()> {
        if code == BASE || self.currencies.contains_key(code) {
            return Ok(());
        }
        fail!("no currency {code}")
    }

    pub fn add_currency(&mut self, code: &str) -> Result<()> {
        if !valid_currency_code(code) {
            fail!("invalid currency code {code}");
        }
        if code == BASE || self.currencies.contains_key(code) {
            fail!("currency {code} already exists");
        }
        self.made(code.to_string());
        self.currencies.insert(code.to_string(), Currency { code: code.to_string(), rates: Vec::new() });
        Ok(())
    }

    pub fn set_rate_from(&mut self, code: &str, rate: Rate, from: Date) -> Result<()> {
        if code == BASE {
            fail!("{BASE} is the base currency");
        }
        self.currency(code)?;
        let c = self.currencies.get_mut(code).expect("checked");
        c.rates.retain(|(d, _)| *d != from);
        c.rates.push((from, rate));
        c.rates.sort_by_key(|r| r.0);
        Ok(())
    }

    /// The rate for a currency on a date: the latest set on or before it.
    pub fn rate_on(&self, code: &str, date: Date) -> Rate {
        if code == BASE {
            return Rate::ONE;
        }
        self.currencies
            .get(code)
            .and_then(|c| c.rates.iter().rev().find(|(d, _)| *d <= date).or(c.rates.first()))
            .map_or(Rate::ONE, |(_, r)| *r)
    }

    pub fn rate_today(&self, code: &str) -> Rate {
        self.rate_on(code, self.today)
    }
}

/// An amount with its currency code after it, unless it is the base.
pub fn in_currency(m: Money, currency: &str) -> String {
    if currency == BASE { m.to_string() } else { format!("{m} {currency}") }
}
