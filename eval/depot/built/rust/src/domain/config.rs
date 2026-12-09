//! Settings: `config set KEY VALUE`.

use super::Depot;
use crate::date::{self, DateFormat};
use crate::error::Result;
use crate::fail;
use crate::money::{self, Money, Rounding};

#[derive(Debug, Clone)]
pub struct Config {
    pub bill_tolerance: Money,
    pub tax_inclusive: bool,
    pub late_fee: Money,
    pub approval_threshold: Money,
    pub rounding: Rounding,
    pub terms_default: i64,
    pub order_prefix: String,
    pub invoice_prefix: String,
    pub stock_negative: bool,
    pub date_format: DateFormat,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            bill_tolerance: Money(50),
            tax_inclusive: false,
            late_fee: Money(1200),
            approval_threshold: Money::ZERO,
            rounding: Rounding::HalfUp,
            terms_default: 30,
            order_prefix: "O".into(),
            invoice_prefix: "INV-".into(),
            stock_negative: false,
            date_format: DateFormat::Iso,
        }
    }
}

/// Every setting's key, in the order they are listed.
pub const KEYS: [&str; 10] = [
    "approval.threshold",
    "bill.tolerance",
    "date.format",
    "invoice.prefix",
    "late.fee",
    "order.prefix",
    "rounding",
    "stock.negative",
    "tax.inclusive",
    "terms.default",
];

fn rounding_name(r: Rounding) -> &'static str {
    match r {
        Rounding::HalfUp => "half-up",
        Rounding::HalfEven => "half-even",
        Rounding::Down => "down",
    }
}

fn valid_prefix(s: &str) -> bool {
    (1..=6).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase() || b == b'-')
}

impl Config {
    /// A setting's value as text.
    pub fn get(&self, key: &str) -> Result<String> {
        Ok(match key {
            "approval.threshold" => self.approval_threshold.to_string(),
            "late.fee" => self.late_fee.to_string(),
            "bill.tolerance" => self.bill_tolerance.to_string(),
            "rounding" => rounding_name(self.rounding).into(),
            "terms.default" => self.terms_default.to_string(),
            "order.prefix" => self.order_prefix.clone(),
            "invoice.prefix" => self.invoice_prefix.clone(),
            "stock.negative" => if self.stock_negative { "yes" } else { "no" }.into(),
            "tax.inclusive" => if self.tax_inclusive { "yes" } else { "no" }.into(),
            "date.format" => match self.date_format {
                DateFormat::Iso => "iso".into(),
                DateFormat::Uk => "uk".into(),
            },
            _ => fail!("unknown setting {key}"),
        })
    }

    /// Changes a setting from text.
    pub fn set(&mut self, key: &str, value: &str) -> Result<()> {
        self.get(key)?;
        let bad = || -> Result<()> { fail!("invalid value for {key}: {value}") };
        match key {
            "rounding" => {
                self.rounding = match value {
                    "half-up" => Rounding::HalfUp,
                    "half-even" => Rounding::HalfEven,
                    "down" => Rounding::Down,
                    _ => return bad(),
                }
            }
            "approval.threshold" => match Money::parse(value) {
                Ok(m) if m >= Money::ZERO => self.approval_threshold = m,
                _ => return bad(),
            },
            "bill.tolerance" => match Money::parse(value) {
                Ok(m) if m >= Money::ZERO => self.bill_tolerance = m,
                _ => return bad(),
            },
            "late.fee" => match Money::parse(value) {
                Ok(m) if m >= Money::ZERO => self.late_fee = m,
                _ => return bad(),
            },
            "terms.default" => match value.parse::<i64>() {
                Ok(n) if n >= 0 && value.bytes().all(|b| b.is_ascii_digit()) => self.terms_default = n,
                _ => return bad(),
            },
            "order.prefix" | "invoice.prefix" if !valid_prefix(value) => return bad(),
            "order.prefix" => self.order_prefix = value.into(),
            "invoice.prefix" => self.invoice_prefix = value.into(),
            "stock.negative" => {
                self.stock_negative = match value {
                    "yes" => true,
                    "no" => false,
                    _ => return bad(),
                }
            }
            "tax.inclusive" => {
                self.tax_inclusive = match value {
                    "yes" => true,
                    "no" => false,
                    _ => return bad(),
                }
            }
            "date.format" => {
                self.date_format = match value {
                    "iso" => DateFormat::Iso,
                    "uk" => DateFormat::Uk,
                    _ => return bad(),
                }
            }
            _ => unreachable!("checked by get"),
        }
        Ok(())
    }
}

impl Depot {
    /// Makes the settings that apply everywhere (rounding, date format)
    /// take effect.
    pub fn apply_settings(&self) {
        money::set_rounding(self.config.rounding);
        date::set_date_format(self.config.date_format);
    }
}
