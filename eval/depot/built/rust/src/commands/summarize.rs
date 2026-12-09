//! `summarize`: grouping records and aggregating their fields.

use std::collections::BTreeMap;

use super::records::{Kind, kind};
use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::fail;
use crate::lexer::split_words_full;
use crate::script::Value;
use crate::table::{Align, Align::*, Table};

const USAGE: &str = "summarize WHAT by FIELD[,FIELD] AGGREGATE,... [where EXPRESSION]";

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("summarize", "summarize WHAT by FIELDS AGGREGATES [where EXPRESSION...]", summarize));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Func {
    Count,
    Sum,
    Avg,
    Min,
    Max,
}

struct Aggregate {
    func: Func,
    /// The field aggregated (none for `count`).
    field: Option<usize>,
    header: String,
}

fn parse_aggregate(k: &Kind, s: &str) -> Result<Aggregate> {
    if s == "count" {
        return Ok(Aggregate { func: Func::Count, field: None, header: "count".into() });
    }
    let Some((name, rest)) = s.split_once('(') else { fail!("invalid aggregate {s}") };
    let Some(field) = rest.strip_suffix(')') else { fail!("invalid aggregate {s}") };
    let func = match name {
        "sum" => Func::Sum,
        "avg" => Func::Avg,
        "min" => Func::Min,
        "max" => Func::Max,
        _ => fail!("invalid aggregate {s}"),
    };
    Ok(Aggregate { func, field: Some(k.index(field)?), header: s.to_string() })
}

impl Aggregate {
    fn compute(&self, rows: &[&Vec<Value>]) -> Result<String> {
        let Some(f) = self.field else { return Ok(rows.len().to_string()) };
        let vals: Vec<&Value> = rows.iter().map(|r| &r[f]).collect();
        let Some(first) = vals.first() else { return Ok("-".into()) };
        Ok(match self.func {
            Func::Count => unreachable!(),
            Func::Min | Func::Max => {
                let mut best = *first;
                for v in &vals[1..] {
                    let o = v.compare(best)?;
                    if (self.func == Func::Min && o.is_lt()) || (self.func == Func::Max && o.is_gt()) {
                        best = v;
                    }
                }
                best.to_string()
            }
            Func::Sum | Func::Avg => {
                let mut sum = match first {
                    Value::Int(_) => Value::Int(0),
                    Value::Money(_) => Value::Money(crate::money::Money::ZERO),
                    v => fail!("cannot add up {}", v.type_name()),
                };
                for v in &vals {
                    sum = sum.add(v)?;
                }
                if self.func == Func::Avg { sum.div(&Value::Int(vals.len() as i64))? } else { sum }.to_string()
            }
        })
    }
}

fn summarize(d: &mut Depot, a: &Args) -> Result<Output> {
    let words = split_words_full(a.raw)?;
    let what = &words[0].text;
    let Some(k) = kind(what) else { fail!("cannot find {what}") };
    if words.len() < 4 || words[1].text != "by" {
        fail!("usage: {USAGE}");
    }
    let group: Vec<usize> = words[2].text.split(',').map(|f| k.index(f)).collect::<Result<_>>()?;
    let aggs: Vec<Aggregate> = words[3].text.split(',').map(|s| parse_aggregate(&k, s)).collect::<Result<_>>()?;
    let filter = match words.get(4) {
        None => None,
        Some(w) if w.text == "where" && !w.quoted && words.len() > 5 => Some(k.filter(&a.raw[words[5].start..])?),
        Some(_) => fail!("usage: {USAGE}"),
    };
    let rows = k.select(d, filter.as_ref())?;

    // Group by the grouping fields' values, in their order.
    let mut groups: Vec<(Vec<Value>, Vec<&Vec<Value>>)> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for row in &rows {
        let key: Vec<Value> = group.iter().map(|&i| row[i].clone()).collect();
        let id = key.iter().map(|v| format!("{v}\u{1f}")).collect::<String>();
        let n = *index.entry(id).or_insert_with(|| {
            groups.push((key, Vec::new()));
            groups.len() - 1
        });
        groups[n].1.push(row);
    }
    let mut err = None;
    groups.sort_by(|x, y| {
        for (a, b) in x.0.iter().zip(&y.0) {
            match a.compare(b) {
                Ok(o) if o.is_ne() => return o,
                Ok(_) => {}
                Err(e) => {
                    err.get_or_insert(e);
                }
            }
        }
        std::cmp::Ordering::Equal
    });
    if let Some(e) = err {
        return Err(e);
    }

    let mut cols: Vec<(&str, Align)> = group.iter().map(|&i| k.fields[i]).collect();
    for ag in &aggs {
        let align = match ag.field {
            None => Right,
            Some(i) if ag.func == Func::Min || ag.func == Func::Max => k.fields[i].1,
            Some(_) => Right,
        };
        cols.push((&ag.header, align));
    }
    let mut t = Table::new(&cols);
    for (key, members) in &groups {
        let mut row: Vec<String> = key.iter().map(super::find::display).collect();
        for ag in &aggs {
            row.push(ag.compute(members)?);
        }
        t.row(row);
    }
    if t.is_empty() {
        return Ok(t.render());
    }
    let all: Vec<&Vec<Value>> = rows.iter().collect();
    let mut total = vec!["TOTAL".to_string()];
    total.extend(std::iter::repeat_n(String::new(), group.len() - 1));
    for ag in &aggs {
        total.push(ag.compute(&all)?);
    }
    t.row(total);
    Ok(t.render())
}
