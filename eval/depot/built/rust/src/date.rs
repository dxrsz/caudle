//! Calendar dates, held as a day number so arithmetic is exact.

use std::fmt;

use crate::error::{Error, Result};

/// A day in the proleptic Gregorian calendar; the number counts days from
/// 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(i64);

impl Date {
    pub fn from_ymd(y: i64, m: u32, d: u32) -> Option<Date> {
        if !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
            return None;
        }
        Some(Date(days_from_civil(y, m, d)))
    }

    /// Parses `YYYY-MM-DD`; the date must be a real one.
    pub fn parse(s: &str) -> Result<Date> {
        Self::try_parse(s).ok_or_else(|| Error::new(format!("invalid date {s}")))
    }

    fn try_parse(s: &str) -> Option<Date> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let num = |r: std::ops::Range<usize>| -> Option<i64> {
            let part = &s[r];
            if part.bytes().all(|c| c.is_ascii_digit()) { part.parse().ok() } else { None }
        };
        Date::from_ymd(num(0..4)?, num(5..7)? as u32, num(8..10)? as u32)
    }

    pub fn ymd(self) -> (i64, u32, u32) {
        civil_from_days(self.0)
    }

    pub fn add_days(self, n: i64) -> Date {
        Date(self.0 + n)
    }

    /// Days from `other` to `self` (positive when self is later).
    pub fn days_since(self, other: Date) -> i64 {
        self.0 - other.0
    }

    /// 0 = Monday ... 6 = Sunday.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday.
        ((self.0 + 3).rem_euclid(7)) as u32
    }

    pub fn weekday_name(self) -> &'static str {
        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][self.weekday() as usize]
    }
}

/// The business date a fresh system starts on.
impl Default for Date {
    fn default() -> Self {
        Date::from_ymd(2025, 1, 1).expect("valid")
    }
}

/// How dates are printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateFormat {
    /// 2025-01-31
    #[default]
    Iso,
    /// 31/01/2025
    Uk,
}

thread_local! {
    static FORMAT: std::cell::Cell<DateFormat> = const { std::cell::Cell::new(DateFormat::Iso) };
}

/// Sets how dates are printed from now on (the `date.format` setting).
pub fn set_date_format(f: DateFormat) {
    FORMAT.with(|c| c.set(f));
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.ymd();
        match FORMAT.with(|c| c.get()) {
            DateFormat::Iso => f.pad(&format!("{y:04}-{m:02}-{d:02}")),
            DateFormat::Uk => f.pad(&format!("{d:02}/{m:02}/{y:04}")),
        }
    }
}

/// A calendar month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    pub year: i64,
    pub month: u32,
}

impl Month {
    pub fn of(d: Date) -> Month {
        let (year, month, _) = d.ymd();
        Month { year, month }
    }

    /// Parses `YYYY-MM`.
    pub fn parse(s: &str) -> Result<Month> {
        let b = s.as_bytes();
        let ok = b.len() == 7
            && b[4] == b'-'
            && s[..4].bytes().all(|c| c.is_ascii_digit())
            && s[5..].bytes().all(|c| c.is_ascii_digit());
        if ok {
            let year: i64 = s[..4].parse().unwrap_or(0);
            let month: u32 = s[5..].parse().unwrap_or(0);
            if (1..=12).contains(&month) {
                return Ok(Month { year, month });
            }
        }
        Err(Error::new(format!("invalid period {s}")))
    }

    /// The month `n` months before this one.
    pub fn minus(self, n: i64) -> Month {
        let total = self.year * 12 + self.month as i64 - 1 - n;
        Month { year: total.div_euclid(12), month: (total.rem_euclid(12) + 1) as u32 }
    }

    pub fn first_day(self) -> Date {
        Date::from_ymd(self.year, self.month, 1).expect("valid")
    }

    pub fn last_day(self) -> Date {
        Date::from_ymd(self.year, self.month, days_in_month(self.year, self.month)).expect("valid")
    }
}

impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&format!("{:04}-{:02}", self.year, self.month))
    }
}

pub fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(y) => 29,
        2 => 28,
        _ => 0,
    }
}

// Howard Hinnant's algorithms.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let d = Date::parse("2025-01-01").unwrap();
        assert_eq!(d.to_string(), "2025-01-01");
        assert_eq!(d.weekday_name(), "Wed");
        assert!(Date::parse("2025-02-29").is_err());
        assert!(Date::parse("2024-02-29").is_ok());
    }
}
