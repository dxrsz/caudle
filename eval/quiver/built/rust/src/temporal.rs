//! Dates and durations.

use std::fmt;

use crate::err;
use crate::error::Result;

/// A calendar date (proleptic Gregorian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// Days since 1970-01-01.
    days: i64,
}

impl Date {
    pub fn from_ymd(y: i64, m: u32, d: u32) -> Option<Date> {
        if !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
            return None;
        }
        Some(Date { days: days_from_civil(y, m, d) })
    }

    pub fn from_days(days: i64) -> Date {
        Date { days }
    }

    pub fn days(self) -> i64 {
        self.days
    }

    /// Parses `YYYY-MM-DD`.
    pub fn parse(s: &str) -> Result<Date> {
        let bad = || err!("invalid date \"{}\"", s);
        let parts: Vec<&str> = s.split('-').collect();
        if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
            return bad();
        }
        let (Ok(y), Ok(m), Ok(d)) = (parts[0].parse::<i64>(), parts[1].parse::<u32>(), parts[2].parse::<u32>()) else {
            return bad();
        };
        if !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) {
            return bad();
        }
        match Date::from_ymd(y, m, d) {
            Some(date) => Ok(date),
            None => bad(),
        }
    }

    pub fn ymd(self) -> (i64, u32, u32) {
        civil_from_days(self.days)
    }

    pub fn year(self) -> i64 {
        self.ymd().0
    }

    pub fn month(self) -> u32 {
        self.ymd().1
    }

    pub fn day(self) -> u32 {
        self.ymd().2
    }

    /// 1 for Monday to 7 for Sunday.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday.
        ((self.days + 3).rem_euclid(7) + 1) as u32
    }

    pub fn day_of_year(self) -> u32 {
        (self.days - days_from_civil(self.year(), 1, 1) + 1) as u32
    }

    /// The ISO 8601 week-numbering year and week.
    pub fn iso_week(self) -> (i64, u32) {
        // The week belongs to the year of its Thursday.
        let thursday = Date { days: self.days - self.weekday() as i64 + 4 };
        let y = thursday.year();
        let week = (thursday.day_of_year() - 1) / 7 + 1;
        (y, week)
    }

    pub fn quarter(self) -> u32 {
        (self.month() - 1) / 3 + 1
    }

    /// Adds whole months, keeping the day unless the month is too short,
    /// in which case the result is its last day.
    pub fn add_months(self, months: i64) -> Option<Date> {
        let (y, m, d) = self.ymd();
        let total = y.checked_mul(12)?.checked_add(m as i64 - 1)?.checked_add(months)?;
        let ny = total.div_euclid(12);
        let nm = (total.rem_euclid(12) + 1) as u32;
        Date::from_ymd(ny, nm, d.min(days_in_month(ny, nm)))
    }

    pub fn add_days(self, days: i64) -> Option<Date> {
        Some(Date { days: self.days.checked_add(days)? })
    }

    /// Adds a duration: months first, then days.
    pub fn plus(self, d: Duration) -> Option<Date> {
        self.add_months(d.months)?.add_days(d.days)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.ymd();
        write!(f, "{:04}-{:02}-{:02}", y, m, d)
    }
}

/// A length of time in months and days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Duration {
    pub months: i64,
    pub days: i64,
}

impl Duration {
    pub fn negate(self) -> Duration {
        Duration { months: -self.months, days: -self.days }
    }

    /// The whole years, months and days from `a` to `b`: the most months
    /// that fit, then the days left over.
    pub fn between(a: Date, b: Date) -> Duration {
        if b < a {
            return Duration::between(b, a).negate();
        }
        let (ay, am, _) = a.ymd();
        let (by, bm, _) = b.ymd();
        let mut months = (by - ay) * 12 + (bm as i64 - am as i64);
        while months > 0 && a.add_months(months).is_none_or(|d| d > b) {
            months -= 1;
        }
        let base = a.add_months(months).unwrap_or(a);
        Duration { months, days: b.days - base.days }
    }
}

impl fmt::Display for Duration {
    /// ISO 8601: `P1Y2M10D`; a zero duration is `P0D`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::from("P");
        let (y, m) = (self.months / 12, self.months % 12);
        if y != 0 {
            s.push_str(&format!("{}Y", y));
        }
        if m != 0 {
            s.push_str(&format!("{}M", m));
        }
        if self.days != 0 || s.len() == 1 {
            s.push_str(&format!("{}D", self.days));
        }
        f.write_str(&s)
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

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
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
    fn round_trip_and_fields() {
        let d = Date::parse("2025-06-30").unwrap();
        assert_eq!(d.to_string(), "2025-06-30");
        assert_eq!(d.weekday(), 1);
        assert_eq!(d.iso_week(), (2025, 27));
        assert_eq!(d.day_of_year(), 181);
        assert!(Date::parse("2025-02-30").is_err());
    }

    #[test]
    fn month_arithmetic() {
        let d = Date::parse("2025-01-31").unwrap();
        assert_eq!(d.add_months(1).unwrap().to_string(), "2025-02-28");
        let between = Duration::between(Date::parse("2024-01-15").unwrap(), Date::parse("2025-03-20").unwrap());
        assert_eq!(between, Duration { months: 14, days: 5 });
    }
}
