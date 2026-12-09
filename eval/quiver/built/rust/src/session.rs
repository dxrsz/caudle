//! What lasts for a whole session outside the graphs: parameters, the
//! date that counts as today, and stored queries.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::err;
use crate::error::Result;

use crate::ast::Query;
use crate::temporal::Date;
use crate::value::Value;

#[derive(Debug, Clone)]
pub struct Session {
    pub params: BTreeMap<String, Value>,
    pub today: Date,
    /// Stored queries, shared by all graphs.
    pub queries: BTreeMap<String, StoredQuery>,
    /// The limits that apply to the statement being run.
    pub limits: ActiveLimits,
    /// The state of `rand` (shared by copies of the session).
    pub rand: Rc<Cell<u64>>,
}

/// Where `rand`'s sequence starts unless `:seed` says otherwise.
pub const DEFAULT_SEED: u64 = 42;

impl Session {
    /// The next number from 0 to n - 1 of the fixed sequence.
    pub fn rand(&self, n: u64) -> u64 {
        let x = (self.rand.get().wrapping_mul(1103515245).wrapping_add(12345)) % 2147483648;
        self.rand.set(x);
        (x / 65536) % n
    }
}

/// Limits as they apply to one statement, and its use of them so far.
#[derive(Debug, Clone, Default)]
pub struct ActiveLimits {
    pub rows: Option<u64>,
    pub steps: Option<u64>,
    pub changes: Option<u64>,
    /// Relationships followed so far (shared with nested queries).
    pub steps_taken: Rc<Cell<u64>>,
}

impl ActiveLimits {
    /// Counts one relationship followed; fails past the limit.
    pub fn step(&self) -> Result<()> {
        let n = self.steps_taken.get() + 1;
        self.steps_taken.set(n);
        match self.steps {
            Some(max) if n > max => err!("limit exceeded: steps {}", max),
            _ => Ok(()),
        }
    }

    pub fn check_rows(&self, n: usize) -> Result<()> {
        match self.rows {
            Some(max) if n as u64 > max => err!("limit exceeded: rows {}", max),
            _ => Ok(()),
        }
    }

    pub fn check_changes(&self, n: usize) -> Result<()> {
        match self.changes {
            Some(max) if n as u64 > max => err!("limit exceeded: changes {}", max),
            _ => Ok(()),
        }
    }
}

/// The limits set with `:limit`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Limits {
    pub rows: Option<u64>,
    pub steps: Option<u64>,
    pub changes: Option<u64>,
    /// Whether the limits apply to admins too.
    pub admins: bool,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            params: BTreeMap::new(),
            today: Date::from_ymd(2025, 1, 1).expect("valid date"),
            queries: BTreeMap::new(),
            limits: ActiveLimits::default(),
            rand: Rc::new(Cell::new(DEFAULT_SEED)),
        }
    }
}

/// A query stored with DEFINE.
#[derive(Debug, Clone)]
pub struct StoredQuery {
    pub params: Vec<String>,
    /// The query as written.
    pub text: String,
    pub query: Rc<Query>,
}
