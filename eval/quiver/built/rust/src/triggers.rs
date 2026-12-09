//! Triggers: stored actions that run after a statement for each node it
//! created, deleted, or set a property on.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::ast::Query;
use crate::err;
use crate::error::Result;
use crate::eval::Row;
use crate::exec::{Executor, Others, Placement};
use crate::graph::{Graph, NodeId};
use crate::output::Stats;
use crate::session::Session;
use crate::value::Value;

/// How deep triggers may set off other triggers.
pub const MAX_DEPTH: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerEvent {
    Create,
    Delete,
    Set,
}

impl TriggerEvent {
    pub fn name(self) -> &'static str {
        match self {
            TriggerEvent::Create => "CREATE",
            TriggerEvent::Delete => "DELETE",
            TriggerEvent::Set => "SET",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Trigger {
    pub name: String,
    pub event: TriggerEvent,
    pub var: String,
    pub label: String,
    /// For `ON SET`, the property watched.
    pub prop: Option<String>,
    /// The action as written.
    pub text: String,
    pub action: Rc<Query>,
}

impl Trigger {
    /// The trigger as a statement, for DUMP.
    pub fn statement(&self) -> String {
        let prop = self.prop.as_ref().map(|p| format!(".{}", p)).unwrap_or_default();
        format!(
            "CREATE TRIGGER {} ON {} ({}:{}){} DO {}",
            self.name,
            self.event.name(),
            self.var,
            self.label,
            prop,
            self.text
        )
    }

    fn matches(&self, g: &Graph, e: &Event) -> bool {
        match e {
            Event::Created(id) => {
                self.event == TriggerEvent::Create && g.node(*id).is_some_and(|n| n.labels.contains(&self.label))
            }
            Event::Deleted(_, labels) => self.event == TriggerEvent::Delete && labels.contains(&self.label),
            Event::Set(id, key, _, _) => {
                self.event == TriggerEvent::Set
                    && self.prop.as_deref() == Some(key.as_str())
                    && g.node(*id).is_some_and(|n| n.labels.contains(&self.label))
            }
        }
    }
}

/// Something a statement did that a trigger may respond to.
#[derive(Debug, Clone)]
pub enum Event {
    Created(NodeId),
    /// The node, and the labels it had.
    Deleted(NodeId, BTreeSet<String>),
    /// The node, the property, and its old and new values.
    Set(NodeId, String, Value, Value),
}

impl Event {
    fn node(&self) -> NodeId {
        match self {
            Event::Created(id) | Event::Deleted(id, _) | Event::Set(id, ..) => *id,
        }
    }
}

/// Runs the triggers that `events` fire, then those their actions fire,
/// and so on, adding their changes to `stats`.
pub fn fire(
    graph: &mut Graph,
    session: &Session,
    others: Option<&Others>,
    mut events: Vec<Event>,
    stats: &mut Stats,
) -> Result<()> {
    let mut depth = 0;
    while !events.is_empty() {
        let triggers: Vec<Trigger> = graph.triggers().cloned().collect();
        let mut next = Vec::new();
        let mut fired = false;
        for t in &triggers {
            for e in &events {
                if !t.matches(graph, e) {
                    continue;
                }
                if !fired {
                    fired = true;
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return err!("triggers nested more than {} deep", MAX_DEPTH);
                    }
                }
                let mut s = session.clone();
                if let Event::Set(_, _, old, new) = e {
                    s.params.insert("old".into(), old.clone());
                    s.params.insert("new".into(), new.clone());
                }
                let mut row = Row::new();
                row.insert(t.var.clone(), Value::Node(e.node()));
                let outcome =
                    Executor::new(graph, &s).placed(Placement::Nowhere).with_graphs(others).run_from(&t.action, row)?;
                stats.add(&outcome.stats);
                next.extend(outcome.events);
            }
        }
        events = next;
    }
    Ok(())
}
