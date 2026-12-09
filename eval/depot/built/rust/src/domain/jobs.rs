//! Scheduled jobs: commands run as the business date moves on.

use std::fmt;

use super::Depot;
use crate::date::{Date, days_in_month};
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedule {
    /// Every N days, starting N days after the job was added.
    Every(i64),
    /// On a day of each month (the last day, in a month too short).
    Monthly(u32),
}

impl fmt::Display for Schedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Schedule::Every(n) => write!(f, "every {n} days"),
            Schedule::Monthly(d) => write!(f, "monthly {d}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Job {
    pub name: String,
    pub schedule: Schedule,
    /// The day it was added; it is first due after this.
    pub added: Date,
    pub command: String,
    /// The user it runs as.
    pub user: String,
}

impl Job {
    /// Whether the job is due on a day.
    pub fn due_on(&self, day: Date) -> bool {
        if day <= self.added {
            return false;
        }
        match self.schedule {
            Schedule::Every(n) => day.days_since(self.added) % n == 0,
            Schedule::Monthly(dom) => {
                let (y, m, d) = day.ymd();
                d == dom.min(days_in_month(y, m))
            }
        }
    }

    /// The first day after `after` that the job is due.
    pub fn next_after(&self, after: Date) -> Date {
        let mut day = after.max(self.added).add_days(1);
        while !self.due_on(day) {
            day = day.add_days(1);
        }
        day
    }
}

/// Job names are lower-case letters, digits and `-`.
pub fn valid_job_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Depot {
    pub fn add_job(&mut self, job: Job) -> Result<()> {
        if !valid_job_name(&job.name) {
            fail!("invalid job name {}", job.name);
        }
        if self.jobs.iter().any(|j| j.name == job.name) {
            fail!("job {} already exists", job.name);
        }
        self.made(job.name.clone());
        self.jobs.push(job);
        Ok(())
    }

    pub fn remove_job(&mut self, name: &str) -> Result<Job> {
        let Some(i) = self.jobs.iter().position(|j| j.name == name) else { fail!("no job {name}") };
        Ok(self.jobs.remove(i))
    }

    /// The jobs due on a day, in the order they were added.
    pub fn jobs_due(&self, day: Date) -> Vec<Job> {
        self.jobs.iter().filter(|j| j.due_on(day)).cloned().collect()
    }
}
