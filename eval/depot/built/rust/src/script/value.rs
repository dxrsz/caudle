//! Values that script variables and expressions hold.

use std::cmp::Ordering;
use std::fmt;

use crate::date::Date;
use crate::error::Result;
use crate::fail;
use crate::money::Money;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Money(Money),
    Text(String),
    Bool(bool),
    Date(Date),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{n}"),
            Value::Money(m) => write!(f, "{m}"),
            Value::Text(s) => f.write_str(s),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Date(d) => write!(f, "{d}"),
        }
    }
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "number",
            Value::Money(_) => "money",
            Value::Text(_) => "text",
            Value::Bool(_) => "true/false",
            Value::Date(_) => "date",
        }
    }

    pub fn as_bool(&self) -> Result<bool> {
        match self {
            Value::Bool(b) => Ok(*b),
            v => fail!("expected true or false, got {}", v.type_name()),
        }
    }

    pub fn as_text(&self) -> Result<&str> {
        match self {
            Value::Text(s) => Ok(s),
            v => fail!("expected text, got {}", v.type_name()),
        }
    }

    /// Whole numbers widen to money.
    fn as_money(&self) -> Option<Money> {
        match self {
            Value::Int(n) => Some(Money(n * 100)),
            Value::Money(m) => Some(*m),
            _ => None,
        }
    }

    fn is_number(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Money(_))
    }

    pub fn add(&self, o: &Value) -> Result<Value> {
        Ok(match (self, o) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a.checked_add(*b).ok_or_else(overflow)?),
            (Value::Text(a), Value::Text(b)) => Value::Text(format!("{a}{b}")),
            (a, b) if a.is_number() && b.is_number() => Value::Money(a.as_money().unwrap() + b.as_money().unwrap()),
            (a, b) => fail!("cannot add {} and {}", a.type_name(), b.type_name()),
        })
    }

    pub fn sub(&self, o: &Value) -> Result<Value> {
        Ok(match (self, o) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a.checked_sub(*b).ok_or_else(overflow)?),
            (a, b) if a.is_number() && b.is_number() => Value::Money(a.as_money().unwrap() - b.as_money().unwrap()),
            (a, b) => fail!("cannot subtract {} from {}", b.type_name(), a.type_name()),
        })
    }

    pub fn mul(&self, o: &Value) -> Result<Value> {
        Ok(match (self, o) {
            (Value::Int(a), Value::Int(b)) => Value::Int(a.checked_mul(*b).ok_or_else(overflow)?),
            (Value::Money(a), Value::Int(b)) | (Value::Int(b), Value::Money(a)) => Value::Money(*a * *b),
            (Value::Money(_), Value::Money(_)) => fail!("cannot multiply money by money"),
            (a, b) => fail!("cannot multiply {} by {}", a.type_name(), b.type_name()),
        })
    }

    pub fn div(&self, o: &Value) -> Result<Value> {
        Ok(match (self, o) {
            (_, Value::Int(0)) => fail!("division by zero"),
            (Value::Int(a), Value::Int(b)) => Value::Int(a / b),
            (Value::Money(a), Value::Int(b)) => Value::Money(a.scale(1, *b)),
            (a, b) => fail!("cannot divide {} by {}", a.type_name(), b.type_name()),
        })
    }

    pub fn rem(&self, o: &Value) -> Result<Value> {
        Ok(match (self, o) {
            (_, Value::Int(0)) => fail!("division by zero"),
            (Value::Int(a), Value::Int(b)) => Value::Int(a % b),
            (a, b) => fail!("cannot take remainder of {} by {}", a.type_name(), b.type_name()),
        })
    }

    pub fn neg(&self) -> Result<Value> {
        Ok(match self {
            Value::Int(a) => Value::Int(-a),
            Value::Money(m) => Value::Money(-*m),
            v => fail!("cannot negate {}", v.type_name()),
        })
    }

    pub fn compare(&self, o: &Value) -> Result<Ordering> {
        Ok(match (self, o) {
            (Value::Int(a), Value::Int(b)) => a.cmp(b),
            (Value::Text(a), Value::Text(b)) => a.cmp(b),
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Date(a), Value::Date(b)) => a.cmp(b),
            (Value::Date(a), Value::Text(b)) => a.cmp(&Date::parse(b)?),
            (Value::Text(a), Value::Date(b)) => Date::parse(a)?.cmp(b),
            (a, b) if a.is_number() && b.is_number() => a.as_money().unwrap().cmp(&b.as_money().unwrap()),
            (a, b) => fail!("cannot compare {} with {}", a.type_name(), b.type_name()),
        })
    }
}

fn overflow() -> crate::error::Error {
    crate::error::Error::new("number too large")
}
