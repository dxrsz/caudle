//! Checks a query before it runs: every variable must be defined where it
//! is used, and aggregates may appear only where they are allowed.

use std::collections::BTreeSet;

use crate::ast::*;
use crate::error::{At, Result};
use crate::exec::{Callee, pattern_vars};
use crate::session::Session;
use crate::{err, err_at};

pub fn check_query(q: &Query, g: &Session) -> Result<()> {
    check_query_in(q, g, BTreeSet::new())
}

/// Checks a query that starts with the variables in `scope` bound.
pub fn check_query_in(q: &Query, g: &Session, scope: BTreeSet<String>) -> Result<()> {
    check_clauses(&q.clauses, g, scope).map(|_| ())
}

/// Checks clauses in order; returns the scope after them.
fn check_clauses(clauses: &[Clause], g: &Session, mut scope: BTreeSet<String>) -> Result<BTreeSet<String>> {
    for clause in clauses {
        match clause {
            Clause::Match(m) => {
                scope.extend(pattern_vars(&m.patterns));
                patterns(&m.patterns, &scope)?;
                if let Some(w) = &m.where_ {
                    no_aggregate_in_where(w)?;
                    expr(w, &scope)?;
                }
            }
            Clause::Create(ps) => {
                scope.extend(pattern_vars(ps));
                patterns(ps, &scope)?;
            }
            Clause::Call(c) => {
                let columns = Callee::find(g, &c.name).at(c.pos)?.columns();
                for a in &c.args {
                    expr(a, &scope)?;
                }
                match &c.yields {
                    Some(items) => {
                        for (col, var) in items {
                            if !columns.contains(col) {
                                return err_at!(c.pos, "{} has no column {}", c.name, col);
                            }
                            scope.insert(var.clone());
                        }
                    }
                    None => scope.extend(columns),
                }
                if let Some(w) = &c.where_ {
                    expr(w, &scope)?;
                }
            }
            Clause::LoadCsv { var, .. } => {
                scope.insert(var.clone());
            }
            Clause::Unwind { expr: e, var } => {
                expr(e, &scope)?;
                scope.insert(var.clone());
            }
            Clause::Merge(m) => {
                scope.extend(pattern_vars(std::slice::from_ref(&m.pattern)));
                patterns(std::slice::from_ref(&m.pattern), &scope)?;
                set_items(m.on_create.iter().chain(&m.on_match), &scope)?;
            }
            Clause::Set(items) => set_items(items.iter(), &scope)?,
            Clause::Remove(items) => {
                for item in items {
                    match item {
                        RemoveItem::Prop { target, .. } => expr(target, &scope)?,
                        RemoveItem::Labels { var, pos, .. } => defined(var, &scope).at(*pos)?,
                    }
                }
            }
            Clause::Delete { exprs, .. } => {
                for (e, _) in exprs {
                    expr(e, &scope)?;
                }
            }
            Clause::With { proj, where_ } => {
                for item in &proj.items {
                    if item.name == item.text && !matches!(item.expr, Expr::Var(..)) {
                        return err!("expression in WITH must be aliased (use AS)");
                    }
                }
                scope = projection(proj, &scope)?;
                if let Some(w) = where_ {
                    no_aggregate_in_where(w)?;
                    expr(w, &scope)?;
                }
            }
            Clause::Return(p) => {
                scope = projection(p, &scope)?;
            }
            Clause::Subquery { parts, pos, .. } => {
                let mut returned: Option<Vec<String>> = None;
                for q in parts {
                    let inner = if imports(q) { scope.clone() } else { BTreeSet::new() };
                    check_clauses(&q.clauses, g, inner)?;
                    let cols = crate::exec::stored_columns(q);
                    if let Some(r) = &returned
                        && *r != cols
                    {
                        return err_at!(*pos, "all parts of a UNION must return the same column names");
                    }
                    returned = Some(cols);
                }
                for c in returned.unwrap_or_default() {
                    if scope.contains(&c) {
                        return err_at!(*pos, "variable {} is already defined", c);
                    }
                    scope.insert(c);
                }
            }
            Clause::Foreach { var, list, clauses } => {
                expr(list, &scope)?;
                let mut inner = scope.clone();
                inner.insert(var.clone());
                check_clauses(clauses, g, inner)?;
            }
        }
    }
    Ok(scope)
}

/// Whether a subquery starts with WITH, which brings in outer variables.
pub fn imports(q: &Query) -> bool {
    matches!(q.clauses.first(), Some(Clause::With { .. }))
}

fn no_aggregate_in_where(w: &Expr) -> Result<()> {
    let mut found = None;
    w.walk(&mut |e| {
        if found.is_none() && e.is_aggregate() {
            found = e.pos();
        }
    });
    match found {
        Some(p) => err_at!(p, "aggregate functions are not allowed in WHERE"),
        None => Ok(()),
    }
}

fn set_items<'a>(items: impl Iterator<Item = &'a SetItem>, scope: &BTreeSet<String>) -> Result<()> {
    for item in items {
        match item {
            SetItem::Prop { target, value, .. } => {
                expr(target, scope)?;
                expr(value, scope)?;
            }
            SetItem::Labels { var, pos, .. } => defined(var, scope).at(*pos)?,
            SetItem::Replace { var, value, pos } | SetItem::Merge { var, value, pos } => {
                defined(var, scope).at(*pos)?;
                expr(value, scope)?;
            }
        }
    }
    Ok(())
}

/// Checks a projection and returns the scope that follows it.
fn projection(p: &Projection, scope: &BTreeSet<String>) -> Result<BTreeSet<String>> {
    for item in &p.items {
        expr(&item.expr, scope)?;
    }
    let mut after: BTreeSet<String> = if p.star { scope.clone() } else { BTreeSet::new() };
    after.extend(p.items.iter().map(|i| i.name.clone()));
    let mut order_scope = after.clone();
    if !p.distinct {
        order_scope.extend(scope.iter().cloned());
    }
    for s in &p.order {
        if !after.contains(&s.text) {
            expr(&s.expr, &order_scope)?;
        }
    }
    let empty = BTreeSet::new();
    for (e, _) in p.skip.iter().chain(p.limit.iter()) {
        expr(e, &empty)?;
    }
    Ok(after)
}

fn patterns(ps: &[Pattern], scope: &BTreeSet<String>) -> Result<()> {
    for p in ps {
        let props = std::iter::once(&p.start.props).chain(p.steps.iter().flat_map(|(r, n)| [&r.props, &n.props]));
        for e in props.flatten() {
            expr(e, scope)?;
        }
    }
    Ok(())
}

fn defined(var: &str, scope: &BTreeSet<String>) -> Result<()> {
    if scope.contains(var) { Ok(()) } else { err!("variable {} is not defined", var) }
}

/// Checks that every variable an expression uses is in scope.
pub fn expr(e: &Expr, scope: &BTreeSet<String>) -> Result<()> {
    match e {
        Expr::Var(v, pos) => defined(v, scope).at(*pos),
        Expr::Call { name, pos, .. } if !e.is_aggregate() && !crate::functions::exists(name) => {
            err_at!(*pos, "unknown function {}", name)
        }
        Expr::PatternPred(p) => {
            if let Some(v) = p.vars().into_iter().find(|v| !scope.contains(*v)) {
                return err_at!(p.pos, "a pattern used as a condition cannot introduce new variables: {}", v);
            }
            for e in p.prop_exprs() {
                expr(e, scope)?;
            }
            Ok(())
        }
        Expr::PatternComp { pattern, cond, map } => {
            let mut inner = scope.clone();
            inner.extend(pattern.vars().into_iter().cloned());
            for e in pattern.prop_exprs() {
                expr(e, &inner)?;
            }
            for x in cond.iter().map(|b| &**b).chain(std::iter::once(&**map)) {
                expr(x, &inner)?;
            }
            Ok(())
        }
        Expr::Quantifier { var, list, cond, .. } => {
            expr(list, scope)?;
            let mut inner = scope.clone();
            inner.insert(var.clone());
            expr(cond, &inner)
        }
        Expr::Reduce { acc, init, var, list, expr: body, .. } => {
            expr(init, scope)?;
            expr(list, scope)?;
            let mut inner = scope.clone();
            inner.insert(acc.clone());
            inner.insert(var.clone());
            expr(body, &inner)
        }
        Expr::ListComp { var, list, cond, map } => {
            expr(list, scope)?;
            let mut inner = scope.clone();
            inner.insert(var.clone());
            for x in cond.iter().chain(map.iter()) {
                expr(x, &inner)?;
            }
            Ok(())
        }
        _ => {
            for child in e.children() {
                expr(child, scope)?;
            }
            Ok(())
        }
    }
}
