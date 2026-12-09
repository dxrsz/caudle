//! Working days: weekends and holidays.

use super::Depot;
use crate::date::Date;
use crate::error::Result;
use crate::fail;

impl Depot {
    pub fn is_working_day(&self, d: Date) -> bool {
        d.weekday() < 5 && !self.holidays.contains_key(&d)
    }

    /// The day itself if it is a working day, else the next one that is.
    pub fn next_working_day(&self, mut d: Date) -> Date {
        while !self.is_working_day(d) {
            d = d.add_days(1);
        }
        d
    }

    /// The date `n` working days after `d`.
    pub fn add_working_days(&self, mut d: Date, n: i64) -> Date {
        let mut left = n;
        while left > 0 {
            d = d.add_days(1);
            if self.is_working_day(d) {
                left -= 1;
            }
        }
        d
    }

    /// Working days after `from`, up to and including `to`.
    pub fn working_days_between(&self, from: Date, to: Date) -> i64 {
        let mut n = 0;
        let mut d = from.add_days(1);
        while d <= to {
            if self.is_working_day(d) {
                n += 1;
            }
            d = d.add_days(1);
        }
        n
    }

    pub fn add_holiday(&mut self, d: Date, name: String) -> Result<()> {
        if self.holidays.contains_key(&d) {
            fail!("holiday {d} already exists");
        }
        self.holidays.insert(d, name);
        Ok(())
    }
}
