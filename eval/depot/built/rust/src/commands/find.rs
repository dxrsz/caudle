//! `find`: searching records with an expression.

use super::records::kind;
use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
use crate::lexer::split_words_full;
use crate::script::Value;
use crate::table::{Align, Table};

const USAGE: &str = "find WHAT [where EXPRESSION] [sort FIELD [desc]] [limit N] [show FIELD,...]";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("find", "find WHAT [OPTIONS...]", find));
}

struct Query {
    filter: Option<String>,
    sort: Option<(String, bool)>,
    limit: Option<usize>,
    show: Option<Vec<String>>,
}

const CLAUSES: [&str; 4] = ["where", "sort", "limit", "show"];

/// Reads the clauses after WHAT from the raw text.
fn parse_query(raw: &str) -> Result<Query> {
    let words = split_words_full(raw)?;
    let mut q = Query { filter: None, sort: None, limit: None, show: None };
    let is_clause = |i: usize| words.get(i).is_some_and(|w| !w.quoted && CLAUSES.contains(&w.text.as_str()));
    let mut i = 1;
    while i < words.len() {
        if !is_clause(i) {
            fail!("usage: {USAGE}");
        }
        let clause = words[i].text.as_str();
        i += 1;
        match clause {
            "where" => {
                let start = i;
                while i < words.len() && !is_clause(i) {
                    i += 1;
                }
                if start == i {
                    fail!("usage: {USAGE}");
                }
                let end = words.get(i).map_or(raw.len(), |w| w.start);
                q.filter = Some(raw[words[start].start..end].trim().to_string());
            }
            "sort" => {
                let Some(f) = words.get(i).filter(|_| !is_clause(i)) else { fail!("usage: {USAGE}") };
                i += 1;
                let desc = words.get(i).is_some_and(|w| w.text == "desc" && !w.quoted);
                if desc {
                    i += 1;
                }
                q.sort = Some((f.text.clone(), desc));
            }
            "limit" => {
                let Some(n) = words.get(i).and_then(|w| w.text.parse::<usize>().ok()) else {
                    fail!("usage: {USAGE}");
                };
                i += 1;
                q.limit = Some(n);
            }
            _ => {
                let Some(f) = words.get(i) else { fail!("usage: {USAGE}") };
                i += 1;
                q.show = Some(f.text.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect());
            }
        }
    }
    Ok(q)
}

fn find(d: &mut Depot, a: &Args) -> Result<Output> {
    let what = &a[0];
    let Some(k) = kind(what) else { fail!("cannot find {what}") };
    let q = parse_query(a.raw)?;
    let filter = q.filter.as_deref().map(|t| k.filter(t)).transpose()?;
    let sort = q.sort.as_ref().map(|(f, desc)| k.index(f).map(|i| (i, *desc))).transpose()?;
    let shown: Vec<usize> = match &q.show {
        Some(fields) => fields.iter().map(|f| k.index(f)).collect::<Result<_>>()?,
        None => k.default.iter().map(|f| k.index(f)).collect::<Result<_>>()?,
    };
    let mut rows = k.select(d, filter.as_ref())?;
    if let Some((i, desc)) = sort {
        let mut err = None;
        rows.sort_by(|x, y| {
            let o = x[i].compare(&y[i]).unwrap_or_else(|e| {
                err.get_or_insert(e);
                std::cmp::Ordering::Equal
            });
            if desc { o.reverse() } else { o }
        });
        if let Some(e) = err {
            return Err(e);
        }
    }
    if let Some(n) = q.limit {
        rows.truncate(n);
    }
    let cols: Vec<(&str, Align)> = shown.iter().map(|&i| k.fields[i]).collect();
    let mut t = Table::new(&cols);
    for row in rows {
        t.row(shown.iter().map(|&i| display(&row[i])).collect());
    }
    Ok(t.render())
}

/// How a field shows in a table: an empty value as `-`.
pub fn display(v: &Value) -> String {
    match v {
        Value::Text(s) if s.is_empty() => "-".to_string(),
        v => v.to_string(),
    }
}
