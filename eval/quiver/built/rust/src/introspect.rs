//! The SHOW statements: tables that describe the graph itself.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::Show;
use crate::graph::Graph;
use crate::output::Table;
use crate::session::Session;
use crate::value::Value;

pub fn show(g: &Graph, session: &Session, what: Show) -> Table {
    match what {
        Show::Indexes => {
            let mut rows: Vec<(&String, &String, usize, &str)> =
                g.indexes().map(|((l, p), idx)| (l, p, idx.len(), "value")).collect();
            rows.extend(g.text_indexes().map(|((l, p), idx)| (l, p, idx.len(), "text")));
            rows.sort();
            table(
                &["LABEL", "PROPERTY", "ENTRIES", "KIND"],
                rows.into_iter().map(|(l, p, n, k)| vec![text(l), text(p), int(n), text(k)]).collect(),
            )
        }
        Show::Constraints => table(
            &["LABEL", "PROPERTY", "KIND", "DETAIL"],
            g.constraints()
                .map(|c| vec![text(&c.label), text(&c.prop), text(c.kind.name()), text(&c.detail())])
                .collect(),
        ),
        Show::Labels => {
            table(&["LABEL", "NODES"], label_counts(g).into_iter().map(|(l, n)| vec![text(&l), int(n)]).collect())
        }
        Show::Types => {
            table(&["TYPE", "RELATIONSHIPS"], type_counts(g).into_iter().map(|(t, n)| vec![text(&t), int(n)]).collect())
        }
        Show::Keys => keys(g),
        Show::Checkpoints | Show::Graphs | Show::Users | Show::Roles | Show::Grants => {
            unreachable!("answered by the database")
        }
        Show::Triggers => table(
            &["NAME", "EVENT", "LABEL", "PROPERTY", "ACTION"],
            g.triggers()
                .map(|t| {
                    vec![
                        text(&t.name),
                        text(t.event.name()),
                        text(&t.label),
                        t.prop.as_deref().map(text).unwrap_or(Value::Null),
                        text(&t.text),
                    ]
                })
                .collect(),
        ),
        Show::Queries => table(
            &["NAME", "PARAMETERS", "QUERY"],
            session
                .queries
                .iter()
                .map(|(n, q)| vec![text(n), Value::List(q.params.iter().map(|p| text(p)).collect()), text(&q.text)])
                .collect(),
        ),
        Show::Schema => schema(g),
        Show::Stats => table(
            &["NODES", "RELATIONSHIPS", "LABELS", "TYPES", "INDEXES", "CONSTRAINTS"],
            vec![vec![
                int(g.node_count()),
                int(g.rel_count()),
                int(label_counts(g).len()),
                int(type_counts(g).len()),
                int(g.indexes().count() + g.text_indexes().count()),
                int(g.constraints().count()),
            ]],
        ),
    }
}

fn table(columns: &[&str], rows: Vec<Vec<Value>>) -> Table {
    Table { columns: columns.iter().map(|c| c.to_string()).collect(), rows }
}

fn text(s: &str) -> Value {
    Value::Str(s.to_string())
}

fn int(n: usize) -> Value {
    Value::Int(n as i64)
}

fn label_counts(g: &Graph) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for id in g.node_ids() {
        for l in &g.node(id).unwrap().labels {
            *m.entry(l.clone()).or_insert(0) += 1;
        }
    }
    m
}

fn type_counts(g: &Graph) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for id in g.rel_ids() {
        *m.entry(g.rel(id).unwrap().typ.clone()).or_insert(0) += 1;
    }
    m
}

fn keys(g: &Graph) -> Table {
    let mut m: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for id in g.node_ids() {
        for k in g.node(id).unwrap().props.keys() {
            m.entry(k.clone()).or_default().0 += 1;
        }
    }
    for id in g.rel_ids() {
        for k in g.rel(id).unwrap().props.keys() {
            m.entry(k.clone()).or_default().1 += 1;
        }
    }
    table(&["KEY", "NODES", "RELATIONSHIPS"], m.into_iter().map(|(k, (n, r))| vec![text(&k), int(n), int(r)]).collect())
}

/// Counts of (from label, type, to label); a node with no label counts as `-`.
fn schema(g: &Graph) -> Table {
    let labels_of = |id| -> BTreeSet<String> {
        let ls = &g.node(id).unwrap().labels;
        if ls.is_empty() { BTreeSet::from(["-".to_string()]) } else { ls.clone() }
    };
    let mut m: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    for id in g.rel_ids() {
        let r = g.rel(id).unwrap();
        for from in labels_of(r.src) {
            for to in labels_of(r.dst) {
                *m.entry((from.clone(), r.typ.clone(), to)).or_insert(0) += 1;
            }
        }
    }
    table(
        &["FROM", "TYPE", "TO", "COUNT"],
        m.into_iter().map(|((f, t, to), n)| vec![text(&f), text(&t), text(&to), int(n)]).collect(),
    )
}
