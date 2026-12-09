//! CHECK, REPAIR and deliberate damage for reproducing reports.

use std::collections::BTreeSet;

use crate::check;
use crate::graph::{Entity, Graph};
use crate::schema::{self, ConstraintKind, PropType};
use crate::session::Session;
use crate::value::{Key, Value};

/// Every problem with one graph, one line each.
pub fn problems(g: &Graph, session: &Session) -> Vec<String> {
    let mut out = Vec::new();
    for rid in g.rel_ids() {
        let r = g.rel(rid).unwrap();
        if g.node(r.src).is_none() {
            out.push(format!("relationship e{} has a missing start node n{}", rid, r.src));
        }
        if g.node(r.dst).is_none() {
            out.push(format!("relationship e{} has a missing end node n{}", rid, r.dst));
        }
    }
    for ((label, prop), idx) in g.indexes() {
        let want = g.expected_index(label, prop);
        let held: BTreeSet<(Key, u64)> =
            idx.entries.iter().flat_map(|(k, ids)| ids.iter().map(move |id| (k.clone(), *id))).collect();
        let wanted: BTreeSet<(Key, u64)> =
            want.entries.iter().flat_map(|(k, ids)| ids.iter().map(move |id| (k.clone(), *id))).collect();
        for (_, id) in wanted.difference(&held) {
            out.push(format!("index :{}({}) is missing n{}", label, prop, id));
        }
        for (_, id) in held.difference(&wanted) {
            out.push(format!("index :{}({}) wrongly holds n{}", label, prop, id));
        }
    }
    for ((label, prop), idx) in g.text_indexes() {
        let want = g.expected_text_index(label, prop);
        for id in want.docs().difference(idx.docs()) {
            out.push(format!("text index :{}({}) is missing n{}", label, prop, id));
        }
        for id in idx.docs().difference(want.docs()) {
            out.push(format!("text index :{}({}) wrongly holds n{}", label, prop, id));
        }
        if want.docs() == idx.docs() && !want.same_as(idx) {
            out.push(format!("text index :{}({}) has wrong words", label, prop));
        }
    }
    out.extend(constraint_problems(g, session));
    out
}

/// One line per node that breaks a constraint.
pub fn constraint_problems(g: &Graph, session: &Session) -> Vec<String> {
    let mut out = Vec::new();
    for c in g.constraints() {
        for id in g.nodes_with_label(&c.label) {
            if schema::violation(g, session, c, &BTreeSet::from([id])) == Some(id) {
                out.push(format!("constraint {} is broken by n{}", c, id));
            }
        }
    }
    out
}

/// Problems with the stored queries, and with a graph's triggers.
pub fn definition_problems(g: &Graph, session: &Session) -> Vec<String> {
    let mut out = Vec::new();
    for (name, sq) in &session.queries {
        let r = crate::parser::parse_query(&sq.text).and_then(|q| check::check_query(&q, session));
        if let Err(e) = r {
            out.push(format!("stored query {}: {}", name, e));
        }
    }
    for t in g.triggers() {
        let r = crate::parser::parse_query(&t.text)
            .and_then(|q| check::check_query_in(&q, session, [t.var.clone()].into()));
        if let Err(e) = r {
            out.push(format!("trigger {}: {}", t.name, e));
        }
    }
    out
}

/// Rebuilds indexes and removes relationships with a missing end; reports
/// what it did and the constraint violations it leaves.
pub fn repair(g: &mut Graph, session: &Session) -> Vec<String> {
    let mut out = Vec::new();
    let broken: Vec<u64> = g
        .rel_ids()
        .filter(|r| {
            let rel = g.rel(*r).unwrap();
            g.node(rel.src).is_none() || g.node(rel.dst).is_none()
        })
        .collect();
    for rid in broken {
        g.delete_rel(rid);
        out.push(format!("removed relationship e{}", rid));
    }
    for (label, prop, text) in g.rebuild_indexes() {
        out.push(format!("repaired {} :{}({})", if text { "text index" } else { "index" }, label, prop));
    }
    out.extend(constraint_problems(g, session).into_iter().map(|p| format!("{} (not repaired)", p)));
    out
}

/// Damages the first constraint: the first node with the property gets a
/// value that breaks it.
pub fn corrupt_constraint(g: &mut Graph) -> bool {
    let Some(c) = g.constraints().next().cloned() else { return false };
    let holders: Vec<u64> = g
        .nodes_with_label(&c.label)
        .into_iter()
        .filter(|id| g.node(*id).unwrap().props.contains_key(&c.prop))
        .collect();
    let Some(first) = holders.first().copied() else { return false };
    let e = |id| Entity::Node(id);
    match &c.kind {
        ConstraintKind::Unique => {
            let Some(second) = holders.get(1).copied() else { return false };
            let v = g.node(first).unwrap().props[&c.prop].clone();
            g.set_prop(e(second), &c.prop, v);
        }
        ConstraintKind::Exists => {
            g.set_prop(e(first), &c.prop, Value::Null);
        }
        ConstraintKind::Type(t) => {
            let wrong = if *t == PropType::String { Value::Int(0) } else { Value::Str("corrupt".into()) };
            g.set_prop(e(first), &c.prop, wrong);
        }
        ConstraintKind::Check(_) => return false,
    }
    true
}
