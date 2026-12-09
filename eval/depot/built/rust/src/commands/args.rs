//! Parsing of individual command arguments.

use crate::domain::product::valid_sku;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

pub fn sku(s: &str) -> Result<String> {
    if !valid_sku(s) {
        fail!("invalid SKU {s}");
    }
    Ok(s.to_string())
}

pub fn price(s: &str) -> Result<Money> {
    let m = Money::parse(s)?;
    if m.is_negative() {
        fail!("negative price {s}");
    }
    Ok(m)
}

pub fn name(s: &str) -> Result<String> {
    if s.trim().is_empty() {
        fail!("empty name");
    }
    Ok(s.to_string())
}

/// A whole number greater than zero.
pub fn quantity(s: &str) -> Result<i64> {
    match s.parse::<i64>() {
        Ok(n) if n > 0 && s.bytes().all(|b| b.is_ascii_digit()) => Ok(n),
        _ => fail!("invalid quantity {s}"),
    }
}

/// A whole-number percentage from 0 to 100.
pub fn percent(s: &str) -> Result<i64> {
    match s.parse::<i64>() {
        Ok(n) if (0..=100).contains(&n) && s.bytes().all(|b| b.is_ascii_digit()) => Ok(n),
        _ => fail!("invalid percent {s}"),
    }
}

pub fn yes_no(s: &str) -> Result<bool> {
    match s {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => fail!("expected yes or no, got {s}"),
    }
}

pub fn show_yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

/// A whole number of days, zero or more.
pub fn days(s: &str) -> Result<i64> {
    match s.parse::<i64>() {
        Ok(n) if n >= 0 && s.bytes().all(|b| b.is_ascii_digit()) => Ok(n),
        _ => fail!("invalid number of days {s}"),
    }
}

/// An amount of money greater than zero.
pub fn positive_money(s: &str) -> Result<Money> {
    let m = Money::parse(s)?;
    if m <= Money::ZERO {
        fail!("invalid amount {s}");
    }
    Ok(m)
}

/// An amount of money, zero or more.
pub fn non_negative_money(s: &str) -> Result<Money> {
    let m = Money::parse(s)?;
    if m < Money::ZERO {
        fail!("invalid amount {s}");
    }
    Ok(m)
}

pub fn on_off(s: &str) -> Result<bool> {
    match s {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => fail!("expected on or off, got {s}"),
    }
}

pub fn true_false(s: &str) -> Result<bool> {
    match s {
        "true" | "yes" | "on" => Ok(true),
        "false" | "no" | "off" => Ok(false),
        _ => fail!("expected true or false, got {s}"),
    }
}

/// An optional `from DATE` ending: a day today or later.
pub fn from_date(d: &crate::domain::Depot, rest: &[String], usage: &str) -> Result<Option<crate::date::Date>> {
    match rest {
        [] => Ok(None),
        [kw, date] if kw == "from" => {
            let day = crate::date::Date::parse(date)?;
            if day < d.today {
                fail!("{day} is in the past");
            }
            Ok(Some(day))
        }
        _ => fail!("usage: {usage}"),
    }
}
