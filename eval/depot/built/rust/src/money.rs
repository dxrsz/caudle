use std::fmt;
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

use crate::error::{Error, Result};

/// An exact amount of money, in cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Money(pub i64);

impl Money {
    pub const ZERO: Money = Money(0);

    pub fn cents(self) -> i64 {
        self.0
    }

    pub fn is_negative(self) -> bool {
        self.0 < 0
    }

    /// Parses `3`, `3.5`, `3.50`, `-3.00`. More than two decimals is an error.
    pub fn parse(s: &str) -> Result<Money> {
        Self::try_parse(s).ok_or_else(|| Error::new(format!("invalid amount {s}")))
    }

    fn try_parse(s: &str) -> Option<Money> {
        let (neg, body) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        let (whole, frac) = match body.split_once('.') {
            Some((w, f)) => (w, f),
            None => (body, ""),
        };
        if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if body.contains('.') && (frac.is_empty() || frac.len() > 2) {
            return None;
        }
        if !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let whole: i64 = whole.parse().ok()?;
        let mut frac_cents: i64 = if frac.is_empty() { 0 } else { frac.parse().ok()? };
        if frac.len() == 1 {
            frac_cents *= 10;
        }
        let cents = whole.checked_mul(100)?.checked_add(frac_cents)?;
        Some(Money(if neg { -cents } else { cents }))
    }

    /// Multiplies by a rational `num/den`, rounding to the cent the way
    /// the `rounding` setting says.
    pub fn scale(self, num: i64, den: i64) -> Money {
        let n = self.0 as i128 * num as i128;
        let d = den as i128;
        let q = n / d;
        let r = n % d;
        let away = q + n.signum() * d.signum();
        let q = match rounding() {
            Rounding::HalfUp if (r * 2).abs() >= d.abs() => away,
            Rounding::HalfEven if (r * 2).abs() > d.abs() || ((r * 2).abs() == d.abs() && q % 2 != 0) => away,
            _ => q,
        };
        Money(q as i64)
    }
}

/// How amounts are rounded to the cent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rounding {
    /// Halves away from zero.
    #[default]
    HalfUp,
    /// Halves to the even cent.
    HalfEven,
    /// Towards zero.
    Down,
}

thread_local! {
    static ROUNDING: std::cell::Cell<Rounding> = const { std::cell::Cell::new(Rounding::HalfUp) };
}

/// Sets how amounts are rounded from now on (the `rounding` setting).
pub fn set_rounding(r: Rounding) {
    ROUNDING.with(|c| c.set(r));
}

pub fn rounding() -> Rounding {
    ROUNDING.with(|c| c.get())
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        let s = format!("{sign}{}.{:02}", abs / 100, abs % 100);
        f.pad(&s)
    }
}

impl Add for Money {
    type Output = Money;
    fn add(self, o: Money) -> Money {
        Money(self.0 + o.0)
    }
}

impl AddAssign for Money {
    fn add_assign(&mut self, o: Money) {
        self.0 += o.0;
    }
}

impl Sub for Money {
    type Output = Money;
    fn sub(self, o: Money) -> Money {
        Money(self.0 - o.0)
    }
}

impl SubAssign for Money {
    fn sub_assign(&mut self, o: Money) {
        self.0 -= o.0;
    }
}

impl Neg for Money {
    type Output = Money;
    fn neg(self) -> Money {
        Money(-self.0)
    }
}

impl Mul<i64> for Money {
    type Output = Money;
    fn mul(self, n: i64) -> Money {
        Money(self.0 * n)
    }
}

impl std::iter::Sum for Money {
    fn sum<I: Iterator<Item = Money>>(iter: I) -> Money {
        iter.fold(Money::ZERO, |a, b| a + b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_print() {
        assert_eq!(Money::parse("3").unwrap().to_string(), "3.00");
        assert_eq!(Money::parse("3.5").unwrap().to_string(), "3.50");
        assert_eq!(Money::parse("0.05").unwrap().to_string(), "0.05");
        assert_eq!(Money::parse("-3").unwrap().to_string(), "-3.00");
        assert!(Money::parse("1.999").is_err());
        assert!(Money::parse("1.").is_err());
        assert!(Money::parse(".5").is_err());
        assert!(Money::parse("abc").is_err());
    }

    #[test]
    fn scale_rounds_half_away() {
        assert_eq!(Money(5).scale(1, 2), Money(3));
        assert_eq!(Money(-5).scale(1, 2), Money(-3));
        assert_eq!(Money(4).scale(1, 2), Money(2));
    }
}
