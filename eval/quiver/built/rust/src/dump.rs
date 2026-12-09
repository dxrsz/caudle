//! DUMP: statements that rebuild the graph in an empty database.

use std::collections::BTreeMap;

use crate::graph::{Graph, NodeId, Props};
use crate::session::Session;
use crate::value::Value;

pub fn dump(g: &Graph, session: &Session) -> String {
    let mut out = String::new();
    for ((label, prop), idx) in g.indexes() {
        if idx.explicit {
            out.push_str(&format!("CREATE INDEX ON :{}({})\n", ident(label), ident(prop)));
        }
    }
    for ((label, prop), _) in g.text_indexes() {
        out.push_str(&format!("CREATE TEXT INDEX ON :{}({})\n", ident(label), ident(prop)));
    }
    for c in g.constraints() {
        out.push_str(&c.statement());
        out.push('\n');
    }
    for (name, q) in &session.queries {
        out.push_str(&format!("DEFINE {}({}) AS {}\n", ident(name), q.params.join(", "), q.text));
    }
    // Nodes are renumbered from 1 in the rebuilt graph.
    let mut number: BTreeMap<NodeId, i64> = BTreeMap::new();
    for (i, id) in g.node_ids().enumerate() {
        let n = g.node(id).unwrap();
        let num = i as i64 + 1;
        number.insert(id, num);
        let mut props = n.props.clone();
        props.insert("_id".into(), Value::Int(num));
        let labels: String = n.labels.iter().map(|l| format!(":{}", ident(l))).collect();
        out.push_str(&format!("CREATE ({} {})\n", labels, map(g, &props)).replace("( {", "({"));
    }
    for id in g.rel_ids() {
        let r = g.rel(id).unwrap();
        let props = if r.props.is_empty() { String::new() } else { format!(" {}", map(g, &r.props)) };
        out.push_str(&format!(
            "MATCH (a {{_id: {}}}), (b {{_id: {}}}) CREATE (a)-[:{}{}]->(b)\n",
            number[&r.src],
            number[&r.dst],
            ident(&r.typ),
            props
        ));
    }
    if g.node_count() > 0 {
        out.push_str("MATCH (n) REMOVE n._id\n");
    }
    // Triggers come last, so that rebuilding the graph does not fire them.
    for t in g.triggers() {
        out.push_str(&t.statement());
        out.push('\n');
    }
    out
}

/// A property map as it is written in a query.
fn map(g: &Graph, props: &Props) -> String {
    let items: Vec<String> = props.iter().map(|(k, v)| format!("{}: {}", ident(k), literal(g, v))).collect();
    format!("{{{}}}", items.join(", "))
}

/// A value written so that a query reads it back as the same value.
fn literal(g: &Graph, v: &Value) -> String {
    match v {
        Value::Date(d) => format!("date(\"{}\")", d),
        Value::Duration(d) => format!("duration({{months: {}, days: {}}})", d.months, d.days),
        Value::List(items) => format!("[{}]", items.iter().map(|i| literal(g, i)).collect::<Vec<_>>().join(", ")),
        other => other.render(g),
    }
}

/// A name, in backticks unless it is a plain identifier.
pub fn ident(name: &str) -> String {
    let plain = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if plain { name.to_string() } else { format!("`{}`", name) }
}
