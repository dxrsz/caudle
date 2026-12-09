//! The history of changes, for HISTORY, UNDO and REDO.

use std::collections::BTreeMap;

use crate::graph::ChangeLog;
use crate::output::Stats;
use crate::session::StoredQuery;

pub type Queries = BTreeMap<String, StoredQuery>;

/// One undoable step: a statement, or a committed transaction.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub text: String,
    pub stats: Stats,
    /// The changes to each graph, in the order they were made.
    pub changes: Vec<(String, ChangeLog)>,
    /// The stored queries before and after, if they changed.
    pub queries: Option<(Queries, Queries)>,
}

impl Entry {
    fn touches(&self, graph: &str) -> bool {
        self.changes.iter().any(|(g, _)| g == graph)
    }

    /// Adds a later statement's changes to this entry.
    fn merge(&mut self, later: Entry) {
        if self.text.is_empty() {
            self.text = later.text;
        } else {
            self.text = format!("{}; {}", self.text, later.text);
        }
        self.stats.add(&later.stats);
        for (g, log) in later.changes {
            match self.changes.last_mut() {
                Some((last, l)) if *last == g => l.extend(log),
                _ => self.changes.push((g, log)),
            }
        }
        if let Some((before, after)) = later.queries {
            self.queries = Some(match self.queries.take() {
                Some((first, _)) => (first, after),
                None => (before, after),
            });
        }
    }
}

#[derive(Debug, Default)]
pub struct History {
    done: Vec<Entry>,
    undone: Vec<Entry>,
    /// The entry an open transaction is building.
    pending: Option<Entry>,
}

impl History {
    /// Notes a statement that changed something.
    pub fn record(&mut self, e: Entry) {
        match &mut self.pending {
            Some(p) => p.merge(e),
            None => {
                self.done.push(e);
                self.undone.clear();
            }
        }
    }

    pub fn begin(&mut self) {
        self.pending = Some(Entry::default());
    }

    pub fn commit(&mut self) {
        if let Some(p) = self.pending.take()
            && !p.text.is_empty()
        {
            self.done.push(p);
            self.undone.clear();
        }
    }

    pub fn rollback(&mut self) {
        self.pending = None;
    }

    pub fn take_undo(&mut self) -> Option<Entry> {
        self.done.pop()
    }

    pub fn take_redo(&mut self) -> Option<Entry> {
        self.undone.pop()
    }

    /// Files an entry that was just undone, ready to be redone.
    pub fn undone(&mut self, e: Entry) {
        self.undone.push(e);
    }

    /// Files an entry that was just redone.
    pub fn redone(&mut self, e: Entry) {
        self.done.push(e);
    }

    /// Forgets everything (after RESTORE).
    pub fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
    }

    /// Forgets the steps that changed a graph that is gone or replaced.
    pub fn forget_graph(&mut self, graph: &str) {
        self.done.retain(|e| !e.touches(graph));
        self.undone.retain(|e| !e.touches(graph));
    }

    /// The last `n` steps (all if `None`), numbered from 1.
    pub fn last(&self, n: Option<usize>) -> impl Iterator<Item = (usize, &Entry)> {
        let skip = n.map_or(0, |n| self.done.len().saturating_sub(n));
        self.done.iter().enumerate().skip(skip).map(|(i, e)| (i + 1, e))
    }
}
