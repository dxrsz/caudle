//! Aggregate functions: computing one value from a group of rows.

use std::collections::{BTreeMap, BTreeSet};

use crate::ast::{Expr, SortItem};
use crate::err;
use crate::error::{At, Result};
use crate::eval::{Ctx, Row, truth};
use crate::value::{Key, Value, total_cmp};

/// Evaluates the aggregate call `agg` over the rows of one group.
pub fn aggregate(ctx: &Ctx, agg: &Expr, rows: &[&Row]) -> Result<Value> {
    match agg {
        Expr::CountStar(pos, filter) => {
            let kept = keep(ctx, filter.as_deref(), rows).at(*pos)?;
            Ok(Value::Int(kept.len() as i64))
        }
        Expr::Call { name, distinct, args, pos, order, filter } => {
            let kept = keep(ctx, filter.as_deref(), rows).at(*pos)?;
            let sorted = sort(ctx, order, kept).at(*pos)?;
            aggregate_call(ctx, name, *distinct, args, &sorted).at(*pos)
        }
        _ => unreachable!("not an aggregate"),
    }
}

/// The rows a FILTER lets through.
fn keep<'r>(ctx: &Ctx, filter: Option<&Expr>, rows: &[&'r Row]) -> Result<Vec<&'r Row>> {
    let Some(cond) = filter else { return Ok(rows.to_vec()) };
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        if truth(ctx.eval(cond, r)?, "FILTER")? == Some(true) {
            out.push(*r);
        }
    }
    Ok(out)
}

/// The rows in the order an aggregate's ORDER BY asks for (stable).
fn sort<'r>(ctx: &Ctx, order: &[SortItem], rows: Vec<&'r Row>) -> Result<Vec<&'r Row>> {
    if order.is_empty() {
        return Ok(rows);
    }
    let mut keyed = Vec::with_capacity(rows.len());
    for r in rows {
        let keys = order.iter().map(|s| ctx.eval(&s.expr, r)).collect::<Result<Vec<_>>>()?;
        keyed.push((keys, r));
    }
    keyed.sort_by(|(a, _), (b, _)| {
        for (i, s) in order.iter().enumerate() {
            let o = total_cmp(&a[i], &b[i]);
            let o = if s.descending { o.reverse() } else { o };
            if o.is_ne() {
                return o;
            }
        }
        std::cmp::Ordering::Equal
    });
    Ok(keyed.into_iter().map(|(_, r)| r).collect())
}

/// The canonical name of an aggregate, for messages.
fn display_name(name: &str) -> &str {
    match name {
        "percentilecont" => "percentileCont",
        "percentiledisc" => "percentileDisc",
        other => other,
    }
}

fn aggregate_call(ctx: &Ctx, name: &str, distinct: bool, args: &[Expr], rows: &[&Row]) -> Result<Value> {
    let shown = display_name(name);
    let wanted = if name.starts_with("percentile") { 2 } else { 1 };
    if args.len() != wanted {
        return err!("{} takes {} argument{}", shown, wanted, if wanted == 1 { "" } else { "s" });
    }
    let mut vals = Vec::with_capacity(rows.len());
    let mut seen = BTreeSet::new();
    for row in rows {
        let v = ctx.eval(&args[0], row)?;
        if v.is_null() {
            continue;
        }
        if distinct && !seen.insert(Key(v.clone())) {
            continue;
        }
        vals.push(v);
    }
    match name {
        "count" => Ok(Value::Int(vals.len() as i64)),
        "collect" => Ok(Value::List(vals)),
        "sum" => sum(&vals),
        "avg" => {
            if vals.is_empty() {
                return Ok(Value::Null);
            }
            let n = vals.len() as f64;
            match sum(&vals)? {
                Value::Int(i) => Ok(Value::Float(i as f64 / n)),
                Value::Float(f) => Ok(Value::Float(f / n)),
                _ => unreachable!(),
            }
        }
        "min" => Ok(vals.into_iter().min_by(total_cmp).unwrap_or(Value::Null)),
        "max" => Ok(vals.into_iter().max_by(total_cmp).unwrap_or(Value::Null)),
        "stdev" | "stdevp" | "variance" => {
            let xs = numbers(shown, &vals)?;
            let n = xs.len();
            let sample = name != "stdevp";
            if n == 0 || (sample && n < 2) {
                return Ok(Value::Float(0.0));
            }
            let mean = xs.iter().sum::<f64>() / n as f64;
            let squares: f64 = xs.iter().map(|x| (x - mean) * (x - mean)).sum();
            let var = squares / if sample { (n - 1) as f64 } else { n as f64 };
            Ok(Value::Float(if name == "variance" { var } else { var.sqrt() }))
        }
        "median" | "percentilecont" | "percentiledisc" => {
            let p = if name == "median" {
                0.5
            } else {
                let first = rows.first().copied().cloned().unwrap_or_default();
                match ctx.eval(&args[1], &first)?.as_f64() {
                    Some(p) if (0.0..=1.0).contains(&p) => p,
                    _ => return err!("{} percentile must be a number from 0 to 1", shown),
                }
            };
            numbers(shown, &vals)?;
            if vals.is_empty() {
                return Ok(Value::Null);
            }
            let mut sorted = vals;
            sorted.sort_by(total_cmp);
            let at = p * (sorted.len() - 1) as f64;
            if name == "percentiledisc" {
                return Ok(sorted[at.floor() as usize].clone());
            }
            let (lo, hi) = (at.floor() as usize, at.ceil() as usize);
            let (a, b) = (sorted[lo].as_f64().unwrap(), sorted[hi].as_f64().unwrap());
            Ok(Value::Float(a + (b - a) * (at - lo as f64)))
        }
        "mode" => {
            let mut counts: BTreeMap<Key, usize> = BTreeMap::new();
            for v in vals {
                *counts.entry(Key(v)).or_insert(0) += 1;
            }
            // The most common; on a tie the smallest, which comes first.
            let best = counts.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)));
            Ok(best.map(|(k, _)| k.0.clone()).unwrap_or(Value::Null))
        }
        _ => err!("unknown aggregate function {}", name),
    }
}

fn numbers(name: &str, vals: &[Value]) -> Result<Vec<f64>> {
    vals.iter()
        .map(|v| match v.as_f64() {
            Some(f) => Ok(f),
            None => err!("{} expected a number, not {}", name, v.type_name()),
        })
        .collect()
}

fn sum(vals: &[Value]) -> Result<Value> {
    let mut int: i64 = 0;
    let mut float: Option<f64> = None;
    for v in vals {
        match v {
            Value::Int(i) => match float.as_mut() {
                Some(f) => *f += *i as f64,
                None => match int.checked_add(*i) {
                    Some(s) => int = s,
                    None => return err!("integer overflow"),
                },
            },
            Value::Float(x) => *float.get_or_insert(int as f64) += x,
            other => return err!("sum expected a number, not {}", other.type_name()),
        }
    }
    Ok(match float {
        Some(f) => Value::Float(f),
        None => Value::Int(int),
    })
}
