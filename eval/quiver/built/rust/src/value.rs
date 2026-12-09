//! Runtime values and how they print.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::graph::{Graph, NodeId, RelId};
use crate::temporal::{Date, Duration};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<Value>),
    Map(BTreeMap<String, Value>),
    Node(NodeId),
    Rel(RelId),
    Path(Path),
    Date(Date),
    Duration(Duration),
    /// A node, relationship or path of a graph other than the one in use
    /// (read with `FROM`).
    Remote(Remote),
}

/// A value that belongs to another graph, with that graph.
#[derive(Debug, Clone)]
pub struct Remote {
    pub graph: Rc<Graph>,
    pub name: Rc<str>,
    pub value: Box<Value>,
}

impl PartialEq for Remote {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.graph, &other.graph) && self.value == other.value
    }
}

impl Remote {
    /// Marks every node, relationship and path in `v` as belonging to `graph`.
    pub fn wrap(v: Value, graph: &Rc<Graph>, name: &Rc<str>) -> Value {
        match v {
            Value::Node(_) | Value::Rel(_) | Value::Path(_) => {
                Value::Remote(Remote { graph: graph.clone(), name: name.clone(), value: Box::new(v) })
            }
            Value::List(items) => Value::List(items.into_iter().map(|i| Remote::wrap(i, graph, name)).collect()),
            Value::Map(m) => Value::Map(m.into_iter().map(|(k, i)| (k, Remote::wrap(i, graph, name))).collect()),
            other => other,
        }
    }

    /// The inverse of `wrap` for values of `graph`; nodes and relationships
    /// of any other graph become null.
    pub fn unwrap_for(v: Value, graph: &Rc<Graph>) -> Value {
        match v {
            Value::Remote(r) if Rc::ptr_eq(&r.graph, graph) => *r.value,
            Value::Remote(_) | Value::Node(_) | Value::Rel(_) | Value::Path(_) => Value::Null,
            Value::List(items) => Value::List(items.into_iter().map(|i| Remote::unwrap_for(i, graph)).collect()),
            Value::Map(m) => Value::Map(m.into_iter().map(|(k, i)| (k, Remote::unwrap_for(i, graph))).collect()),
            other => other,
        }
    }
}

/// A path: `nodes` has one more entry than `rels`, and `rels[i]` joins
/// `nodes[i]` and `nodes[i + 1]` (in either direction).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub nodes: Vec<NodeId>,
    pub rels: Vec<RelId>,
}

impl Value {
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    pub fn is_number(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Float(_))
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }

    /// The name of this value's type, as used in error messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "Null",
            Value::Bool(_) => "Boolean",
            Value::Int(_) => "Integer",
            Value::Float(_) => "Float",
            Value::Str(_) => "String",
            Value::List(_) => "List",
            Value::Map(_) => "Map",
            Value::Node(_) => "Node",
            Value::Rel(_) => "Relationship",
            Value::Path(_) => "Path",
            Value::Remote(r) => r.value.type_name(),
            Value::Date(_) => "Date",
            Value::Duration(_) => "Duration",
        }
    }

    /// Renders the value the way it appears in results.
    pub fn render(&self, g: &Graph) -> String {
        let mut s = String::new();
        self.render_into(g, &mut s);
        s
    }

    pub fn render_into(&self, g: &Graph, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Int(i) => out.push_str(&i.to_string()),
            Value::Float(f) => out.push_str(&format_float(*f)),
            Value::Str(s) => quote_into(s, out),
            Value::List(items) => {
                out.push('[');
                for (i, v) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    v.render_into(g, out);
                }
                out.push(']');
            }
            Value::Map(m) => render_map(m, g, out),
            Value::Node(id) => g.render_node(*id, out),
            Value::Rel(id) => g.render_rel(*id, out),
            Value::Path(p) => g.render_path(p, out),
            Value::Remote(r) => r.value.render_into(&r.graph, out),
            Value::Date(d) => out.push_str(&d.to_string()),
            Value::Duration(d) => out.push_str(&d.to_string()),
        }
    }
}

pub fn render_map(m: &BTreeMap<String, Value>, g: &Graph, out: &mut String) {
    out.push('{');
    for (i, (k, v)) in m.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(k);
        out.push_str(": ");
        v.render_into(g, out);
    }
    out.push('}');
}

/// At most six decimal places, trailing zeros removed, at least one kept.
pub fn format_float(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let mut s = format!("{:.6}", f);
    while s.ends_with('0') && !s.ends_with(".0") {
        s.pop();
    }
    if s == "-0.0" {
        s = "0.0".into();
    }
    s
}

fn quote_into(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Cypher equality: `None` means the answer is null (unknown).
pub fn equals(a: &Value, b: &Value) -> Option<bool> {
    use Value::*;
    match (a, b) {
        (Null, _) | (_, Null) => None,
        (Int(x), Int(y)) => Some(x == y),
        (Int(_) | Float(_), Int(_) | Float(_)) => Some(a.as_f64() == b.as_f64()),
        (Bool(x), Bool(y)) => Some(x == y),
        (Str(x), Str(y)) => Some(x == y),
        (List(x), List(y)) => {
            if x.len() != y.len() {
                return Some(false);
            }
            let mut unknown = false;
            for (p, q) in x.iter().zip(y) {
                match equals(p, q) {
                    Some(false) => return Some(false),
                    None => unknown = true,
                    Some(true) => {}
                }
            }
            if unknown { None } else { Some(true) }
        }
        (Map(x), Map(y)) => {
            if x.len() != y.len() || x.keys().ne(y.keys()) {
                return Some(false);
            }
            let mut unknown = false;
            for (p, q) in x.values().zip(y.values()) {
                match equals(p, q) {
                    Some(false) => return Some(false),
                    None => unknown = true,
                    Some(true) => {}
                }
            }
            if unknown { None } else { Some(true) }
        }
        (Node(x), Node(y)) => Some(x == y),
        (Rel(x), Rel(y)) => Some(x == y),
        (Path(x), Path(y)) => Some(x == y),
        (Remote(x), Remote(y)) => Some(x == y),
        (Date(x), Date(y)) => Some(x == y),
        (Duration(x), Duration(y)) => Some(x == y),
        _ => Some(false),
    }
}

/// Cypher ordering comparison for `<`, `>` etc.: `None` when the values
/// are not comparable (the result is null).
pub fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    use Value::*;
    match (a, b) {
        (Int(x), Int(y)) => Some(x.cmp(y)),
        (Int(_) | Float(_), Int(_) | Float(_)) => a.as_f64()?.partial_cmp(&b.as_f64()?),
        (Str(x), Str(y)) => Some(x.cmp(y)),
        (Bool(x), Bool(y)) => Some(x.cmp(y)),
        (Date(x), Date(y)) => Some(x.cmp(y)),
        (List(x), List(y)) => {
            for (p, q) in x.iter().zip(y) {
                match compare(p, q)? {
                    Ordering::Equal => {}
                    o => return Some(o),
                }
            }
            Some(x.len().cmp(&y.len()))
        }
        _ => None,
    }
}

/// A total order over all values, used for sorting and grouping
/// (Cypher's ORDER BY order: maps, nodes, relationships, lists, strings,
/// booleans, numbers, then null last).
pub fn total_cmp(a: &Value, b: &Value) -> Ordering {
    fn rank(v: &Value) -> u8 {
        match v {
            Value::Map(_) => 0,
            Value::Node(_) => 1,
            Value::Rel(_) => 2,
            Value::Path(_) => 4,
            Value::Remote(r) => rank(&r.value),
            Value::Date(_) => 8,
            Value::Duration(_) => 8,
            Value::List(_) => 3,
            Value::Str(_) => 5,
            Value::Bool(_) => 6,
            Value::Int(_) | Value::Float(_) => 7,
            Value::Null => 9,
        }
    }
    use Value::*;
    match (a, b) {
        (Int(x), Int(y)) => x.cmp(y),
        (Int(_) | Float(_), Int(_) | Float(_)) => {
            let (x, y) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            x.total_cmp(&y)
        }
        (Str(x), Str(y)) => x.cmp(y),
        (Bool(x), Bool(y)) => x.cmp(y),
        (List(x), List(y)) => {
            for (p, q) in x.iter().zip(y) {
                match total_cmp(p, q) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
            x.len().cmp(&y.len())
        }
        (Map(x), Map(y)) => {
            for ((k1, v1), (k2, v2)) in x.iter().zip(y) {
                match k1.cmp(k2).then_with(|| total_cmp(v1, v2)) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
            x.len().cmp(&y.len())
        }
        (Node(x), Node(y)) => x.cmp(y),
        (Rel(x), Rel(y)) => x.cmp(y),
        (Path(x), Path(y)) => x.nodes.cmp(&y.nodes).then_with(|| x.rels.cmp(&y.rels)),
        (Remote(x), Remote(y)) => x.name.cmp(&y.name).then_with(|| total_cmp(&x.value, &y.value)),
        (Date(x), Date(y)) => x.cmp(y),
        (Duration(x), Duration(y)) => x.cmp(y),
        (Date(_), Duration(_)) => Ordering::Less,
        (Duration(_), Date(_)) => Ordering::Greater,
        _ => rank(a).cmp(&rank(b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats() {
        assert_eq!(format_float(2.0), "2.0");
        assert_eq!(format_float(1.0 / 3.0), "0.333333");
        assert_eq!(format_float(3.5), "3.5");
    }
}

/// A value ordered and compared by `total_cmp`, for sorting, grouping and
/// DISTINCT (where `null` equals `null`).
#[derive(Debug, Clone)]
pub struct Key(pub Value);

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        total_cmp(&self.0, &other.0) == Ordering::Equal
    }
}

impl Eq for Key {}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Key {
    fn cmp(&self, other: &Self) -> Ordering {
        total_cmp(&self.0, &other.0)
    }
}
