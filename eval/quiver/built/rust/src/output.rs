//! Formatting of result tables and change summaries.

use crate::graph::Graph;
use crate::value::{Value, format_float};

/// The rows a statement returns.
#[derive(Debug, Clone, Default)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

impl Table {
    pub fn render(&self, g: &Graph, out: &mut String) {
        let cells: Vec<Vec<(String, bool)>> =
            self.rows.iter().map(|r| r.iter().map(|v| (v.render(g), v.is_number())).collect()).collect();
        let mut widths: Vec<usize> = self.columns.iter().map(|c| c.chars().count()).collect();
        for row in &cells {
            for (i, (s, _)) in row.iter().enumerate() {
                widths[i] = widths[i].max(s.chars().count());
            }
        }
        let header: Vec<(String, bool)> = self.columns.iter().map(|c| (c.clone(), false)).collect();
        write_line(&header, &widths, out);
        let dashes: Vec<(String, bool)> = widths.iter().map(|w| ("-".repeat(*w), false)).collect();
        write_line(&dashes, &widths, out);
        if cells.is_empty() {
            out.push_str("(no rows)\n");
        }
        for row in &cells {
            write_line(row, &widths, out);
        }
    }
}

impl Table {
    /// A header line and a line per row; text without quotes, null empty,
    /// and cells with commas, quotes or line breaks quoted.
    pub fn render_csv(&self, g: &Graph, out: &mut String) {
        let line = |cells: Vec<String>| cells.into_iter().map(|c| csv_cell(&c)).collect::<Vec<_>>().join(",");
        out.push_str(&line(self.columns.clone()));
        out.push('\n');
        for row in &self.rows {
            let cells = row
                .iter()
                .map(|v| match v {
                    Value::Null => String::new(),
                    Value::Str(s) => s.clone(),
                    other => other.render(g),
                })
                .collect();
            out.push_str(&line(cells));
            out.push('\n');
        }
    }

    /// An array of objects, one per row, keys in column order.
    pub fn render_json(&self, g: &Graph, out: &mut String) {
        let rows: Vec<Json> = self
            .rows
            .iter()
            .map(|r| Json::Object(self.columns.iter().cloned().zip(r.iter().map(|v| Json::from_value(v, g))).collect()))
            .collect();
        Json::Array(rows).write(0, out);
        out.push('\n');
    }
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// A JSON document, printed with two spaces of indentation.
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<Json>),
    /// Keys in the order given.
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn from_value(v: &Value, g: &Graph) -> Json {
        match v {
            Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(*b),
            Value::Int(i) => Json::Number(i.to_string()),
            Value::Float(f) if f.is_finite() => Json::Number(format_float(*f)),
            Value::Float(f) => Json::Str(format_float(*f)),
            Value::Str(s) => Json::Str(s.clone()),
            Value::List(items) => Json::Array(items.iter().map(|i| Json::from_value(i, g)).collect()),
            Value::Map(m) => Json::Object(m.iter().map(|(k, v)| (k.clone(), Json::from_value(v, g))).collect()),
            Value::Node(id) => {
                let n = g.node(*id);
                let labels = n.map(|n| n.labels.iter().map(|l| Json::Str(l.clone())).collect()).unwrap_or_default();
                let props = n.map(|n| props_json(&n.props, g)).unwrap_or(Json::Object(vec![]));
                Json::Object(vec![
                    ("id".into(), Json::Str(format!("n{}", id))),
                    ("labels".into(), Json::Array(labels)),
                    ("properties".into(), props),
                ])
            }
            Value::Rel(id) => {
                let r = g.rel(*id);
                let typ = r.map(|r| Json::Str(r.typ.clone())).unwrap_or(Json::Null);
                let props = r.map(|r| props_json(&r.props, g)).unwrap_or(Json::Object(vec![]));
                Json::Object(vec![
                    ("id".into(), Json::Str(format!("e{}", id))),
                    ("type".into(), typ),
                    ("properties".into(), props),
                ])
            }
            Value::Path(p) => {
                let mut items = Vec::new();
                for (i, n) in p.nodes.iter().enumerate() {
                    if i > 0 {
                        items.push(Json::from_value(&Value::Rel(p.rels[i - 1]), g));
                    }
                    items.push(Json::from_value(&Value::Node(*n), g));
                }
                Json::Array(items)
            }
            Value::Date(_) | Value::Duration(_) => Json::Str(v.render(g)),
            Value::Remote(r) => Json::from_value(&r.value, &r.graph),
        }
    }

    pub fn write(&self, indent: usize, out: &mut String) {
        let pad = |n: usize| "  ".repeat(n);
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Number(n) => out.push_str(n),
            Json::Str(s) => json_string(s, out),
            Json::Array(items) if items.is_empty() => out.push_str("[]"),
            Json::Array(items) => {
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&pad(indent + 1));
                    item.write(indent + 1, out);
                    out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(indent));
                out.push(']');
            }
            Json::Object(entries) if entries.is_empty() => out.push_str("{}"),
            Json::Object(entries) => {
                out.push_str("{\n");
                for (i, (k, v)) in entries.iter().enumerate() {
                    out.push_str(&pad(indent + 1));
                    json_string(k, out);
                    out.push_str(": ");
                    v.write(indent + 1, out);
                    out.push_str(if i + 1 < entries.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(indent));
                out.push('}');
            }
        }
    }
}

fn props_json(props: &crate::graph::Props, g: &Graph) -> Json {
    Json::Object(props.iter().map(|(k, v)| (k.clone(), Json::from_value(v, g))).collect())
}

fn json_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_line(cells: &[(String, bool)], widths: &[usize], out: &mut String) {
    let mut line = String::new();
    for (i, (s, right)) in cells.iter().enumerate() {
        if i > 0 {
            line.push_str("  ");
        }
        let pad = widths[i] - s.chars().count();
        if *right {
            line.push_str(&" ".repeat(pad));
            line.push_str(s);
        } else {
            line.push_str(s);
            line.push_str(&" ".repeat(pad));
        }
    }
    out.push_str(line.trim_end());
    out.push('\n');
}

/// Counts of what a statement changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub nodes_created: usize,
    pub rels_created: usize,
    pub props_set: usize,
    pub labels_added: usize,
    pub props_removed: usize,
    pub labels_removed: usize,
    pub nodes_deleted: usize,
    pub rels_deleted: usize,
    pub indexes_added: usize,
    pub indexes_removed: usize,
    pub constraints_added: usize,
    pub constraints_removed: usize,
    pub queries_added: usize,
    pub queries_removed: usize,
    pub triggers_added: usize,
    pub triggers_removed: usize,
    /// Nodes and relationships changed by a rename.
    pub nodes_changed: usize,
    pub rels_changed: usize,
}

impl Stats {
    pub fn add(&mut self, o: &Stats) {
        self.nodes_created += o.nodes_created;
        self.rels_created += o.rels_created;
        self.props_set += o.props_set;
        self.labels_added += o.labels_added;
        self.props_removed += o.props_removed;
        self.labels_removed += o.labels_removed;
        self.nodes_deleted += o.nodes_deleted;
        self.rels_deleted += o.rels_deleted;
        self.indexes_added += o.indexes_added;
        self.indexes_removed += o.indexes_removed;
        self.constraints_added += o.constraints_added;
        self.constraints_removed += o.constraints_removed;
        self.queries_added += o.queries_added;
        self.queries_removed += o.queries_removed;
        self.triggers_added += o.triggers_added;
        self.triggers_removed += o.triggers_removed;
        self.nodes_changed += o.nodes_changed;
        self.rels_changed += o.rels_changed;
    }

    pub fn is_empty(&self) -> bool {
        *self == Stats::default()
    }

    /// How many things were created, set or deleted.
    pub fn changes(&self) -> usize {
        self.nodes_created
            + self.rels_created
            + self.props_set
            + self.labels_added
            + self.props_removed
            + self.labels_removed
            + self.nodes_deleted
            + self.rels_deleted
    }

    /// The summary line, or `None` if nothing changed.
    pub fn summary(&self) -> Option<String> {
        let parts: Vec<String> = [
            (self.nodes_created, "created", "node", "nodes"),
            (self.rels_created, "created", "relationship", "relationships"),
            (self.props_set, "set", "property", "properties"),
            (self.labels_added, "added", "label", "labels"),
            (self.props_removed, "removed", "property", "properties"),
            (self.labels_removed, "removed", "label", "labels"),
            (self.nodes_deleted, "deleted", "node", "nodes"),
            (self.rels_deleted, "deleted", "relationship", "relationships"),
            (self.indexes_added, "added", "index", "indexes"),
            (self.indexes_removed, "removed", "index", "indexes"),
            (self.constraints_added, "added", "constraint", "constraints"),
            (self.constraints_removed, "removed", "constraint", "constraints"),
            (self.queries_added, "added", "query", "queries"),
            (self.queries_removed, "removed", "query", "queries"),
            (self.triggers_added, "added", "trigger", "triggers"),
            (self.triggers_removed, "removed", "trigger", "triggers"),
            (self.nodes_changed, "changed", "node", "nodes"),
            (self.rels_changed, "changed", "relationship", "relationships"),
        ]
        .iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, verb, one, many)| format!("{} {} {}", verb, n, if *n == 1 { one } else { many }))
        .collect();
        if parts.is_empty() { None } else { Some(parts.join(", ")) }
    }
}
