//! A value that changes on given dates: prices with a history and a future.

use crate::date::Date;
use crate::money::Money;

#[derive(Debug, Clone, Default)]
pub struct Timeline {
    /// (from, value), earliest first; each holds until the next begins.
    entries: Vec<(Date, Money)>,
}

impl Timeline {
    pub fn starting(from: Date, value: Money) -> Self {
        Timeline { entries: vec![(from, value)] }
    }

    /// The value in force on a day, if any yet.
    pub fn at(&self, day: Date) -> Option<Money> {
        self.entries.iter().rev().find(|(from, _)| *from <= day).map(|(_, v)| *v)
    }

    /// Sets the value from a day on, until the next change already set.
    pub fn set(&mut self, from: Date, value: Money) {
        match self.entries.iter_mut().find(|(d, _)| *d == from) {
            Some(e) => e.1 = value,
            None => {
                self.entries.push((from, value));
                self.entries.sort_by_key(|e| e.0);
            }
        }
    }

    /// Each value with the days it holds: (from, until, value); `until` is
    /// None for the last.
    pub fn spans(&self) -> Vec<(Date, Option<Date>, Money)> {
        self.entries
            .iter()
            .enumerate()
            .map(|(i, (from, v))| (*from, self.entries.get(i + 1).map(|(next, _)| next.add_days(-1)), *v))
            .collect()
    }

    /// Changes that take effect after `after` and on or before `until`:
    /// (from, old value, new value).
    pub fn changes_between(&self, after: Date, until: Date) -> Vec<(Date, Option<Money>, Money)> {
        self.entries
            .iter()
            .filter(|(from, _)| *from > after && *from <= until)
            .map(|(from, v)| (*from, self.at(from.add_days(-1)), *v))
            .collect()
    }
}
