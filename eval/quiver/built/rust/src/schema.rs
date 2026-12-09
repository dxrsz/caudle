//! Schema objects: constraints, and checking the graph against them.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;

use crate::ast::Expr;
use crate::eval::{Ctx, Row, truth};
use crate::graph::{Graph, NodeId};
use crate::session::Session;
use crate::value::{Key, Value};

/// The kinds of value a type constraint can require.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PropType {
    Integer,
    Float,
    Number,
    String,
    Boolean,
    Date,
    List,
}

impl PropType {
    pub fn parse(word: &str) -> Option<PropType> {
        Some(match word.to_ascii_uppercase().as_str() {
            "INTEGER" => PropType::Integer,
            "FLOAT" => PropType::Float,
            "NUMBER" => PropType::Number,
            "STRING" => PropType::String,
            "BOOLEAN" => PropType::Boolean,
            "DATE" => PropType::Date,
            "LIST" => PropType::List,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            PropType::Integer => "INTEGER",
            PropType::Float => "FLOAT",
            PropType::Number => "NUMBER",
            PropType::String => "STRING",
            PropType::Boolean => "BOOLEAN",
            PropType::Date => "DATE",
            PropType::List => "LIST",
        }
    }

    pub fn admits(self, v: &Value) -> bool {
        matches!(
            (self, v),
            (PropType::Integer, Value::Int(_))
                | (PropType::Float, Value::Float(_))
                | (PropType::Number, Value::Int(_) | Value::Float(_))
                | (PropType::String, Value::Str(_))
                | (PropType::Boolean, Value::Bool(_))
                | (PropType::Date, Value::Date(_))
                | (PropType::List, Value::List(_))
        )
    }
}

/// A condition every node with the label must meet (or leave unknown).
#[derive(Debug, Clone)]
pub struct Check {
    /// The variable the condition calls the node.
    pub var: String,
    /// The condition as written.
    pub text: String,
    pub expr: Rc<Expr>,
}

impl PartialEq for Check {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl Eq for Check {}

impl PartialOrd for Check {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Check {
    fn cmp(&self, other: &Self) -> Ordering {
        self.text.cmp(&other.text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConstraintKind {
    /// No two nodes with the label share a value of the property.
    Unique,
    /// Every node with the label has the property.
    Exists,
    /// The property, where present, is of this type.
    Type(PropType),
    /// The condition is true or null for every node with the label.
    Check(Check),
}

impl ConstraintKind {
    pub fn name(&self) -> &'static str {
        match self {
            ConstraintKind::Unique => "unique",
            ConstraintKind::Exists => "exists",
            ConstraintKind::Type(_) => "type",
            ConstraintKind::Check(_) => "check",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Constraint {
    pub label: String,
    /// The property constrained (for a check, the first one it reads).
    pub prop: String,
    pub kind: ConstraintKind,
}

impl Constraint {
    /// The DETAIL shown by SHOW CONSTRAINTS.
    pub fn detail(&self) -> String {
        match &self.kind {
            ConstraintKind::Type(t) => t.name().to_string(),
            ConstraintKind::Check(c) => c.text.clone(),
            _ => "-".to_string(),
        }
    }

    /// The constraint as a statement, for DUMP.
    pub fn statement(&self) -> String {
        let (l, p) = (ident(&self.label), ident(&self.prop));
        match &self.kind {
            ConstraintKind::Unique => format!("CREATE CONSTRAINT ON (n:{}) ASSERT n.{} IS UNIQUE", l, p),
            ConstraintKind::Exists => format!("CREATE CONSTRAINT ON (n:{}) ASSERT exists(n.{})", l, p),
            ConstraintKind::Type(t) => format!("CREATE CONSTRAINT ON (n:{}) ASSERT n.{} IS {}", l, p, t.name()),
            ConstraintKind::Check(c) => format!("CREATE CONSTRAINT ON ({}:{}) ASSERT {}", ident(&c.var), l, c.text),
        }
    }
}

fn ident(s: &str) -> String {
    crate::dump::ident(s)
}

impl fmt::Display for Constraint {
    /// `unique :P(email)`, `type :P(age) IS INTEGER`, `check :P(p.age >= 0)`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ConstraintKind::Type(t) => write!(f, "type :{}({}) IS {}", self.label, self.prop, t.name()),
            ConstraintKind::Check(c) => write!(f, "check :{}({})", self.label, c.text),
            k => write!(f, "{} :{}({})", k.name(), self.label, self.prop),
        }
    }
}

/// The first node (in creation order) of `among` that breaks `c`; for a
/// unique constraint that is the second node holding a value.
pub fn violation(g: &Graph, session: &Session, c: &Constraint, among: &BTreeSet<NodeId>) -> Option<NodeId> {
    for id in among {
        let Some(n) = g.node(*id) else { continue };
        if !n.labels.contains(&c.label) {
            continue;
        }
        let bad = match &c.kind {
            ConstraintKind::Exists => !n.props.contains_key(&c.prop),
            ConstraintKind::Type(t) => n.props.get(&c.prop).is_some_and(|v| !t.admits(v)),
            ConstraintKind::Check(check) => {
                let mut row = Row::new();
                row.insert(check.var.clone(), Value::Node(*id));
                let ctx = Ctx { graph: g, session };
                match ctx.eval(&check.expr, &row) {
                    Ok(v) => truth(v, "ASSERT").ok().flatten() == Some(false),
                    Err(_) => true,
                }
            }
            ConstraintKind::Unique => {
                // Report the second holder; it may be later than `id`.
                if let Some(second) = unique_clash(g, c, *id) {
                    return Some(first_of(among, g, session, c, second));
                }
                false
            }
        };
        if bad {
            return Some(*id);
        }
    }
    None
}

/// For a unique constraint, the earliest node that is the second holder of
/// some value among the nodes of `among`; `candidate` is one such.
fn first_of(among: &BTreeSet<NodeId>, g: &Graph, _session: &Session, c: &Constraint, candidate: NodeId) -> NodeId {
    among.iter().filter_map(|id| unique_clash(g, c, *id)).min().unwrap_or(candidate)
}

/// If node `id` shares its value with another node, the second (in creation
/// order) of the nodes holding that value.
fn unique_clash(g: &Graph, c: &Constraint, id: NodeId) -> Option<NodeId> {
    let n = g.node(id)?;
    if !n.labels.contains(&c.label) {
        return None;
    }
    let v = n.props.get(&c.prop)?;
    let holders: Vec<NodeId> = match g.index(&c.label, &c.prop) {
        Some(idx) => idx.entries.get(&Key(v.clone())).map(|s| s.iter().copied().collect()).unwrap_or_default(),
        None => g
            .nodes_with_label(&c.label)
            .into_iter()
            .filter(|o| g.node(*o).unwrap().props.get(&c.prop).is_some_and(|w| Key(w.clone()) == Key(v.clone())))
            .collect(),
    };
    holders.get(1).copied()
}

/// The first constraint broken by the nodes changed by the current
/// statement, with the node that breaks it and the place that changed it.
pub fn check_graph(g: &Graph, session: &Session) -> Option<(Constraint, NodeId, Option<usize>)> {
    if g.constraints().next().is_none() {
        return None;
    }
    let touched = g.touched_nodes();
    if touched.is_empty() {
        return None;
    }
    for c in g.constraints() {
        if let Some(n) = violation(g, session, c, &touched) {
            return Some((c.clone(), n, g.origin_of(n)));
        }
    }
    None
}

/// The first node that already breaks a constraint about to be created.
pub fn check_new(g: &Graph, session: &Session, c: &Constraint) -> Option<NodeId> {
    let all: BTreeSet<NodeId> = g.nodes_with_label(&c.label).into_iter().collect();
    violation(g, session, c, &all)
}
