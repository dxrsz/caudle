//! Projection: the shared body of RETURN and WITH (items, DISTINCT,
//! ORDER BY, SKIP and LIMIT).

use std::collections::{BTreeMap, BTreeSet};

use crate::aggregate::aggregate;

use crate::ast::{Expr, ProjItem, Projection};
use crate::error::{At, Result};
use crate::eval::{Ctx, Row};
use crate::value::{Key, Value, total_cmp};
use crate::{err, err_at};

/// The result of a projection: named columns and their rows.
pub struct Projected {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

impl Projected {
    /// The rows as variable bindings, for the clauses that follow WITH.
    pub fn into_rows(self) -> Vec<Row> {
        let cols = self.columns;
        self.rows.into_iter().map(|vals| cols.iter().cloned().zip(vals).collect()).collect()
    }
}

/// One output row before sorting: its values, and the variables ORDER BY may
/// still refer to.
struct Pending {
    vals: Vec<Value>,
    env: Row,
}

pub fn project(ctx: &Ctx, p: &Projection, scope: &BTreeSet<String>, rows: &[Row]) -> Result<Projected> {
    let items = expand_items(p, scope)?;
    let columns: Vec<String> = items.iter().map(|i| i.name.clone()).collect();

    let mut pending = if items.iter().any(|i| i.expr.contains_aggregate()) {
        group(ctx, &items, rows)?
    } else {
        let mut pending = Vec::with_capacity(rows.len());
        for row in rows {
            let vals = items.iter().map(|i| ctx.eval(&i.expr, row)).collect::<Result<Vec<_>>>()?;
            pending.push(Pending { vals, env: row.clone() });
        }
        pending
    };
    for r in &mut pending {
        for (item, v) in items.iter().zip(&r.vals) {
            r.env.insert(item.name.clone(), v.clone());
        }
    }

    if p.distinct {
        let mut seen = BTreeSet::new();
        pending.retain(|r| seen.insert(r.vals.iter().cloned().map(Key).collect::<Vec<_>>()));
        // After DISTINCT only the returned columns remain visible.
        for r in &mut pending {
            r.env = columns.iter().cloned().zip(r.vals.iter().cloned()).collect();
        }
    }

    if !p.order.is_empty() {
        let mut keyed = Vec::with_capacity(pending.len());
        for r in pending {
            let mut keys = Vec::with_capacity(p.order.len());
            for s in &p.order {
                let v = match columns.iter().position(|c| *c == s.text) {
                    Some(i) => r.vals[i].clone(),
                    None => ctx.eval(&s.expr, &r.env)?,
                };
                keys.push(v);
            }
            keyed.push((keys, r));
        }
        keyed.sort_by(|(a, _), (b, _)| {
            for (i, s) in p.order.iter().enumerate() {
                let o = total_cmp(&a[i], &b[i]);
                let o = if s.descending { o.reverse() } else { o };
                if o.is_ne() {
                    return o;
                }
            }
            std::cmp::Ordering::Equal
        });
        pending = keyed.into_iter().map(|(_, r)| r).collect();
    }

    let skip = count(ctx, p.skip.as_ref(), "SKIP")?.unwrap_or(0);
    let limit = count(ctx, p.limit.as_ref(), "LIMIT")?;
    let rows = pending.into_iter().skip(skip).take(limit.unwrap_or(usize::MAX)).map(|r| r.vals).collect();
    Ok(Projected { columns, rows })
}

/// Groups rows by the items that are not aggregates and computes the
/// aggregates for each group. Groups keep the order of their first row.
fn group(ctx: &Ctx, items: &[ProjItem], rows: &[Row]) -> Result<Vec<Pending>> {
    // Replace each aggregate call by a hidden variable holding its value.
    let mut aggs: Vec<Expr> = Vec::new();
    let rewritten: Vec<Option<Expr>> = items
        .iter()
        .map(|i| {
            if !i.expr.contains_aggregate() {
                return None;
            }
            Some(i.expr.clone().rewrite(&mut |e| {
                if e.is_aggregate() {
                    aggs.push(e);
                    Expr::Var(agg_var(aggs.len() - 1), 0)
                } else {
                    e
                }
            }))
        })
        .collect();
    let key_items: Vec<usize> = (0..items.len()).filter(|i| rewritten[*i].is_none()).collect();

    let mut index: BTreeMap<Vec<Key>, usize> = BTreeMap::new();
    let mut groups: Vec<(Vec<Value>, Vec<&Row>)> = Vec::new();
    for row in rows {
        let keys = key_items.iter().map(|i| ctx.eval(&items[*i].expr, row)).collect::<Result<Vec<_>>>()?;
        let k: Vec<Key> = keys.iter().cloned().map(Key).collect();
        let g = *index.entry(k).or_insert_with(|| {
            groups.push((keys, Vec::new()));
            groups.len() - 1
        });
        groups[g].1.push(row);
    }
    if groups.is_empty() && key_items.is_empty() {
        groups.push((Vec::new(), Vec::new()));
    }

    let empty = Row::new();
    let mut out = Vec::with_capacity(groups.len());
    for (keys, members) in groups {
        let mut env = members.first().map(|r| (*r).clone()).unwrap_or_else(|| empty.clone());
        for (i, a) in aggs.iter().enumerate() {
            env.insert(agg_var(i), aggregate(ctx, a, &members)?);
        }
        let mut keys = keys.into_iter();
        let mut vals = Vec::with_capacity(items.len());
        for r in &rewritten {
            vals.push(match r {
                None => keys.next().unwrap(),
                Some(e) => ctx.eval(e, &env)?,
            });
        }
        for i in 0..aggs.len() {
            env.remove(&agg_var(i));
        }
        out.push(Pending { vals, env });
    }
    Ok(out)
}

/// The hidden variable holding the i-th aggregate's value. The space keeps
/// it from clashing with any name a query can write.
fn agg_var(i: usize) -> String {
    format!(" agg{}", i)
}

/// The listed items, with `*` expanded to every variable in scope.
fn expand_items(p: &Projection, scope: &BTreeSet<String>) -> Result<Vec<ProjItem>> {
    let mut items = Vec::new();
    if p.star {
        if scope.is_empty() {
            return err!("RETURN * has no variables to return");
        }
        for v in scope {
            items.push(ProjItem { expr: Expr::Var(v.clone(), 0), name: v.clone(), text: v.clone(), pos: 0 });
        }
    }
    items.extend(p.items.iter().cloned());
    Ok(items)
}

/// Evaluates SKIP or LIMIT, which must be a non-negative whole number.
fn count(ctx: &Ctx, e: Option<&(Expr, usize)>, what: &str) -> Result<Option<usize>> {
    let Some((e, pos)) = e else { return Ok(None) };
    match ctx.eval(e, &Row::new()).at(*pos)? {
        Value::Int(n) if n >= 0 => Ok(Some(n as usize)),
        _ => err_at!(*pos, "{} must be a non-negative integer", what),
    }
}
