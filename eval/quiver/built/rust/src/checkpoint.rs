//! Snapshots of the whole database: for transactions, and for checkpoints
//! to go back to or compare with.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::graph::{Graph, Props};
use crate::output::Table;
use crate::session::StoredQuery;
use crate::value::Value;

/// Everything a transaction or checkpoint can take back: the graphs (shared
/// until changed), which one is in use, and the stored queries.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub graphs: BTreeMap<String, Rc<Graph>>,
    pub current: String,
    pub queries: BTreeMap<String, StoredQuery>,
}

impl Snapshot {
    /// The graph that was in use.
    pub fn current_graph(&self) -> &Graph {
        &self.graphs[&self.current]
    }
}

#[derive(Debug, Default)]
pub struct Checkpoints {
    /// In the order they were made.
    saved: Vec<(String, Snapshot)>,
}

impl Checkpoints {
    pub fn save(&mut self, name: &str, s: Snapshot) {
        match self.saved.iter_mut().find(|(n, _)| n == name) {
            Some((_, old)) => *old = s,
            None => self.saved.push((name.to_string(), s)),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Snapshot> {
        self.saved.iter().find(|(n, _)| n == name).map(|(_, s)| s)
    }

    /// Every checkpoint, in the order made.
    pub fn all(&self) -> impl Iterator<Item = (&String, &Snapshot)> {
        self.saved.iter().map(|(n, s)| (n, s))
    }

    pub fn drop(&mut self, name: &str) -> bool {
        let before = self.saved.len();
        self.saved.retain(|(n, _)| n != name);
        self.saved.len() != before
    }

    pub fn table(&self) -> Table {
        Table {
            columns: ["NAME", "NODES", "RELATIONSHIPS"].iter().map(|s| s.to_string()).collect(),
            rows: self
                .saved
                .iter()
                .map(|(n, s)| {
                    let g = s.current_graph();
                    vec![Value::Str(n.clone()), Value::Int(g.node_count() as i64), Value::Int(g.rel_count() as i64)]
                })
                .collect(),
        }
    }
}

/// The differences from `old` to `new`, nodes first, in id order; `None`
/// if there are none.
pub fn diff(old: &Graph, new: &Graph) -> Option<Table> {
    let mut rows = Vec::new();
    let row = |change: &str, kind: &str, id: String, detail: String| {
        vec![Value::Str(change.into()), Value::Str(kind.into()), Value::Str(id), Value::Str(detail)]
    };
    let ids: BTreeSet<u64> = old.node_ids().chain(new.node_ids()).collect();
    for id in ids {
        match (old.node(id), new.node(id)) {
            (Some(_), None) => rows.push(row("removed", "node", format!("n{}", id), Value::Node(id).render(old))),
            (None, Some(_)) => rows.push(row("added", "node", format!("n{}", id), Value::Node(id).render(new))),
            (Some(a), Some(b)) => {
                let mut parts = prop_changes(old, &a.props, new, &b.props);
                for l in b.labels.difference(&a.labels) {
                    parts.push(format!("+{}", l));
                }
                for l in a.labels.difference(&b.labels) {
                    parts.push(format!("-{}", l));
                }
                if !parts.is_empty() {
                    rows.push(row("changed", "node", format!("n{}", id), parts.join(", ")));
                }
            }
            (None, None) => {}
        }
    }
    let ids: BTreeSet<u64> = old.rel_ids().chain(new.rel_ids()).collect();
    for id in ids {
        match (old.rel(id), new.rel(id)) {
            (Some(_), None) => {
                rows.push(row("removed", "relationship", format!("e{}", id), Value::Rel(id).render(old)))
            }
            (None, Some(_)) => rows.push(row("added", "relationship", format!("e{}", id), Value::Rel(id).render(new))),
            (Some(a), Some(b)) => {
                let parts = prop_changes(old, &a.props, new, &b.props);
                if !parts.is_empty() {
                    rows.push(row("changed", "relationship", format!("e{}", id), parts.join(", ")));
                }
            }
            (None, None) => {}
        }
    }
    if rows.is_empty() {
        return None;
    }
    Some(Table { columns: ["CHANGE", "KIND", "ID", "DETAIL"].iter().map(|s| s.to_string()).collect(), rows })
}

/// `key: old -> new`, `+key: value` and `-key`, in key order.
fn prop_changes(og: &Graph, old: &Props, ng: &Graph, new: &Props) -> Vec<String> {
    let keys: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    let mut out = Vec::new();
    for k in keys {
        match (old.get(k), new.get(k)) {
            (Some(a), Some(b)) if a != b => out.push(format!("{}: {} -> {}", k, a.render(og), b.render(ng))),
            (None, Some(b)) => out.push(format!("+{}: {}", k, b.render(ng))),
            (Some(_), None) => out.push(format!("-{}", k)),
            _ => {}
        }
    }
    out
}
