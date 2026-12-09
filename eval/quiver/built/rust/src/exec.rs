//! Runs a parsed query against the graph, clause by clause.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::ast::*;
use crate::csv;
use crate::err_at;
use crate::error::{At, Error, Result};
use crate::eval::{Ctx, Row, truth};
use crate::graph::Graph;
use crate::matcher::Matcher;
use crate::output::{Stats, Table};
use crate::procedures;
use crate::project;
use crate::security::Permissions;
use crate::session::{Session, StoredQuery};
use crate::triggers::Event;
use crate::value::{Remote, Value};

pub struct Outcome {
    pub table: Option<Table>,
    pub stats: Stats,
    /// For PROFILE: each clause's keyword, the rows that left it, and its text.
    pub profile: Vec<(String, usize, String)>,
    /// What the query did that triggers may respond to.
    pub events: Vec<Event>,
}

pub struct Executor<'g> {
    pub graph: &'g mut Graph,
    pub session: &'g Session,
    pub stats: Stats,
    /// Variables in scope, in alphabetical order.
    scope: BTreeSet<String>,
    /// The data lines given to LOAD CSV.
    data: &'g [String],
    pub(crate) events: Vec<Event>,
    /// Where errors and changes in this query are placed.
    placement: Placement,
    /// Whether to record PROFILE rows.
    profiling: bool,
    /// For a clause with its own WHERE, the rows before the WHERE.
    before_where: Option<usize>,
    /// The other graphs of the database, which `FROM` reads.
    others: Option<&'g Others>,
    /// What the user may write, if they are not an admin.
    pub(crate) perms: Option<Rc<Permissions>>,
}

/// The graphs not in use, by name.
pub type Others = BTreeMap<String, Rc<Graph>>;

/// How positions in a query relate to the statement being reported on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// The query is the statement: its positions are the statement's.
    Own,
    /// The query runs on behalf of the statement's text at this place (a
    /// stored query called from it).
    At(usize),
    /// The query's positions mean nothing to the statement (a trigger).
    Nowhere,
}

impl Placement {
    /// Translates an error from a query run with this placement.
    pub fn error(self, e: Error) -> Error {
        match self {
            Placement::Own => e,
            Placement::At(p) => Error { pos: None, ..e }.at(p),
            Placement::Nowhere => Error { pos: None, ..e },
        }
    }
}

impl<'g> Executor<'g> {
    pub fn new(graph: &'g mut Graph, session: &'g Session) -> Self {
        Executor {
            graph,
            session,
            stats: Stats::default(),
            scope: BTreeSet::new(),
            data: &[],
            events: Vec::new(),
            placement: Placement::Own,
            profiling: false,
            before_where: None,
            others: None,
            perms: None,
        }
    }

    /// Sets how this query's positions relate to the statement.
    pub fn placed(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Notes that the changes about to be made come from `pos`.
    pub(crate) fn note_origin(&mut self, pos: usize) {
        let origin = match self.placement {
            Placement::Own => Some(pos),
            Placement::At(p) => Some(p),
            Placement::Nowhere => None,
        };
        self.graph.set_origin(origin);
    }

    /// Limits what the query may write.
    pub fn with_permissions(mut self, perms: Option<Rc<Permissions>>) -> Self {
        self.perms = perms;
        self
    }

    /// Lets `FROM` read the other graphs.
    pub fn with_graphs(mut self, others: Option<&'g Others>) -> Self {
        self.others = others;
        self
    }

    /// Records PROFILE rows while running.
    pub fn profiled(mut self, on: bool) -> Self {
        self.profiling = on;
        self
    }

    /// Supplies the lines that LOAD CSV reads.
    pub fn with_data(mut self, data: &'g [String]) -> Self {
        self.data = data;
        self
    }

    pub(crate) fn ctx(&self) -> Ctx<'_> {
        Ctx { graph: self.graph, session: self.session }
    }

    pub fn run(self, q: &Query) -> Result<Outcome> {
        self.run_from(q, Row::new())
    }

    /// Runs a query starting from one row of bound variables.
    pub fn run_from(self, q: &Query, start: Row) -> Result<Outcome> {
        let placement = self.placement;
        self.run_clauses(q, start).map_err(|e| placement.error(e))
    }

    fn run_clauses(mut self, q: &Query, start: Row) -> Result<Outcome> {
        self.scope.extend(start.keys().cloned());
        let mut rows: Vec<Row> = vec![start];
        let mut table = None;
        let mut profile = Vec::new();
        for (i, clause) in q.clauses.iter().enumerate() {
            self.before_where = None;
            rows = self.exec_clause(clause, rows, &mut table)?;
            if self.profiling {
                let text = q.texts.get(i).cloned().unwrap_or_default();
                let after = match clause {
                    Clause::Return(_) => table.as_ref().map_or(0, |t| t.rows.len()),
                    _ => rows.len(),
                };
                match text.where_ {
                    Some(w) => {
                        profile.push((clause.keyword().to_string(), self.before_where.unwrap_or(after), text.text));
                        profile.push(("WHERE".to_string(), after, w));
                    }
                    None => profile.push((clause.keyword().to_string(), after, text.text)),
                }
            }
        }
        Ok(Outcome { table, stats: self.stats, events: self.events, profile })
    }

    /// Runs one clause over the rows so far, giving the rows that follow.
    /// RETURN (and a CALL standing alone) put their result in `table`.
    fn exec_clause(&mut self, clause: &Clause, mut rows: Vec<Row>, table: &mut Option<Table>) -> Result<Vec<Row>> {
        {
            match clause {
                Clause::Match(m) => {
                    self.scope.extend(pattern_vars(&m.patterns));
                    let (out, matched) = match &m.from {
                        Some((name, pos)) => match self.others.and_then(|o| o.get(name)) {
                            Some(g) => self.match_elsewhere(m, name, g.clone(), rows)?,
                            None => return err_at!(*pos, "unknown graph {}", name),
                        },
                        None => self.match_clause(m, rows)?,
                    };
                    rows = out;
                    self.before_where = Some(if m.optional { rows.len() } else { matched });
                }
                Clause::Create(patterns) => {
                    self.scope.extend(pattern_vars(patterns));
                    rows = self.create(patterns, rows)?;
                }
                Clause::Call(c) => {
                    let (cols, out) = self.call(c, rows)?;
                    rows = out;
                    if c.yields.is_none() {
                        // A CALL standing alone prints everything it yields.
                        let table_rows = rows
                            .iter()
                            .map(|r| cols.iter().map(|c| r.get(c).cloned().unwrap_or(Value::Null)).collect())
                            .collect();
                        *table = Some(Table { columns: cols.clone(), rows: table_rows });
                    }
                    self.scope.extend(cols);
                }
                Clause::LoadCsv { headers, var } => {
                    self.scope.insert(var.clone());
                    rows = self.load_csv(*headers, var, rows)?;
                }
                Clause::Unwind { expr, var } => {
                    self.scope.insert(var.clone());
                    rows = self.unwind(expr, var, rows)?;
                }
                Clause::Merge(m) => {
                    self.scope.extend(pattern_vars(std::slice::from_ref(&m.pattern)));
                    rows = self.merge(m, rows)?;
                }
                Clause::Set(items) => self.set(items, &rows)?,
                Clause::Remove(items) => self.remove(items, &rows)?,
                Clause::Delete { detach, exprs } => self.delete(*detach, exprs, &rows)?,
                Clause::With { proj, where_ } => {
                    let out = project::project(&self.ctx(), proj, &self.scope, &rows)?;
                    self.scope = out.columns.iter().cloned().collect();
                    rows = out.into_rows();
                    self.before_where = Some(rows.len());
                    if let Some(w) = where_ {
                        rows = self.filter(w, rows)?;
                    }
                }
                Clause::Return(p) => {
                    *table = Some(self.project(p, &rows)?);
                    rows = Vec::new();
                }
                Clause::Foreach { var, list, clauses } => self.foreach(var, list, clauses, &rows)?,
                Clause::Subquery { parts, all, .. } => {
                    let (cols, out) = self.subquery(parts, *all, rows)?;
                    rows = out;
                    self.scope.extend(cols);
                }
            }
        }
        Ok(rows)
    }

    /// Runs a subquery once per row, joining each row to the rows it
    /// returns (or passing the row on if it returns nothing at all).
    fn subquery(&mut self, parts: &[Query], all: bool, rows: Vec<Row>) -> Result<(Vec<String>, Vec<Row>)> {
        let columns = stored_columns(&parts[0]);
        let mut out = Vec::new();
        for row in rows {
            let mut results: Vec<Vec<Value>> = Vec::new();
            let mut returns = false;
            for q in parts {
                let start = if crate::check::imports(q) { row.clone() } else { Row::new() };
                let outcome = Executor::new(self.graph, self.session)
                    .placed(self.placement)
                    .with_graphs(self.others)
                    .with_permissions(self.perms.clone())
                    .run_from(q, start)?;
                self.stats.add(&outcome.stats);
                self.events.extend(outcome.events);
                if let Some(t) = outcome.table {
                    returns = true;
                    results.extend(t.rows);
                }
            }
            if !returns {
                out.push(row);
                continue;
            }
            if !all && parts.len() > 1 {
                let mut seen = std::collections::BTreeSet::new();
                results.retain(|r| seen.insert(r.iter().cloned().map(crate::value::Key).collect::<Vec<_>>()));
            }
            for vals in results {
                let mut r = row.clone();
                r.extend(columns.iter().cloned().zip(vals));
                out.push(r);
            }
        }
        Ok((columns, out))
    }

    /// Runs the clauses of a FOREACH once for each item of the list, for
    /// each row; the rows themselves pass on unchanged.
    fn foreach(&mut self, var: &str, list: &Expr, clauses: &[Clause], rows: &[Row]) -> Result<()> {
        let saved = self.scope.clone();
        self.scope.insert(var.to_string());
        for row in rows {
            let items = match self.ctx().eval(list, row)? {
                Value::Null => continue,
                Value::List(items) => items,
                other => vec![other],
            };
            for item in items {
                let mut r = row.clone();
                r.insert(var.to_string(), item);
                let mut inner = vec![r];
                let mut ignored = None;
                for c in clauses {
                    inner = self.exec_clause(c, inner, &mut ignored)?;
                }
            }
        }
        self.scope = saved;
        Ok(())
    }

    // ---- reading -------------------------------------------------------

    /// MATCH against another graph: what it binds belongs to that graph.
    fn match_elsewhere(&self, m: &Match, name: &str, g: Rc<Graph>, rows: Vec<Row>) -> Result<(Vec<Row>, usize)> {
        let vars = pattern_vars(&m.patterns);
        let label: Rc<str> = Rc::from(name);
        let there = Ctx { graph: &g, session: self.session };
        let matcher = Matcher::new(&there);
        let ctx = self.ctx();
        let mut out = Vec::new();
        let mut matched = 0;
        for row in rows {
            // The pattern sees its variables as that graph's own values.
            let mut local = row.clone();
            for v in &vars {
                if let Some(val) = local.get_mut(v) {
                    *val = Remote::unwrap_for(std::mem::replace(val, Value::Null), &g);
                }
            }
            let mut found = Vec::new();
            for r in matcher.match_all(&m.patterns, &local)? {
                matched += 1;
                let mut joined = row.clone();
                for v in &vars {
                    if !row.contains_key(v)
                        && let Some(val) = r.get(v)
                    {
                        joined.insert(v.clone(), Remote::wrap(val.clone(), &g, &label));
                    }
                }
                let keep = match &m.where_ {
                    Some(w) => truth(ctx.eval(w, &joined)?, "WHERE")? == Some(true),
                    None => true,
                };
                if keep {
                    found.push(joined);
                }
            }
            if found.is_empty() && m.optional {
                let mut r = row.clone();
                for v in &vars {
                    r.entry(v.clone()).or_insert(Value::Null);
                }
                found.push(r);
            }
            out.extend(found);
        }
        Ok((out, matched))
    }

    /// The rows after matching, and how many matches there were before
    /// the clause's WHERE.
    fn match_clause(&self, m: &Match, rows: Vec<Row>) -> Result<(Vec<Row>, usize)> {
        let ctx = self.ctx();
        let matcher = Matcher::new(&ctx);
        let mut out = Vec::new();
        let mut matched = 0;
        for row in rows {
            let mut found = Vec::new();
            for r in matcher.match_all(&m.patterns, &row)? {
                matched += 1;
                let keep = match &m.where_ {
                    Some(w) => truth(ctx.eval(w, &r)?, "WHERE")? == Some(true),
                    None => true,
                };
                if keep {
                    found.push(r);
                }
            }
            if found.is_empty() && m.optional {
                let mut r = row.clone();
                for v in pattern_vars(&m.patterns) {
                    r.entry(v).or_insert(Value::Null);
                }
                found.push(r);
            }
            out.extend(found);
        }
        Ok((out, matched))
    }

    /// Runs a procedure or stored query once per row; returns the
    /// variables it binds and the new rows.
    fn call(&mut self, c: &crate::ast::Call, rows: Vec<Row>) -> Result<(Vec<String>, Vec<Row>)> {
        let callee = Callee::find(self.session, &c.name).at(c.pos)?;
        let columns = callee.columns();
        let bind: Vec<(usize, String)> = match &c.yields {
            Some(items) => items
                .iter()
                .map(|(col, var)| match columns.iter().position(|x| x == col) {
                    Some(i) => Ok((i, var.clone())),
                    None => err_at!(c.pos, "{} has no column {}", c.name, col),
                })
                .collect::<Result<_>>()?,
            None => columns.iter().enumerate().map(|(i, c)| (i, c.clone())).collect(),
        };
        let mut out = Vec::new();
        for row in rows {
            let args = {
                let ctx = self.ctx();
                c.args.iter().map(|a| ctx.eval(a, &row)).collect::<Result<Vec<_>>>()?
            };
            let results = match &callee {
                Callee::Builtin(p) => p.call(self.graph, &args).at(c.pos)?,
                Callee::Stored(name, sq) => self.run_stored(name, sq, args, c.pos)?.rows,
            };
            let ctx = self.ctx();
            for result in results {
                let mut r = row.clone();
                for (i, var) in &bind {
                    r.insert(var.clone(), result[*i].clone());
                }
                if let Some(w) = &c.where_
                    && truth(ctx.eval(w, &r)?, "WHERE")? != Some(true)
                {
                    continue;
                }
                out.push(r);
            }
        }
        Ok((bind.into_iter().map(|(_, v)| v).collect(), out))
    }

    /// Runs a stored query with its parameters bound to `args`, counting
    /// its changes as this statement's.
    pub fn run_stored(&mut self, name: &str, sq: &StoredQuery, args: Vec<Value>, pos: usize) -> Result<Table> {
        if args.len() != sq.params.len() {
            let n = sq.params.len();
            return err_at!(pos, "{} takes {} argument{}", name, n, if n == 1 { "" } else { "s" });
        }
        let mut session = self.session.clone();
        for (p, v) in sq.params.iter().zip(args) {
            session.params.insert(p.clone(), v);
        }
        let placement = match self.placement {
            Placement::Own => Placement::At(pos),
            other => other,
        };
        let outcome = Executor::new(self.graph, &session)
            .placed(placement)
            .with_graphs(self.others)
            .with_permissions(self.perms.clone())
            .run(&sq.query)?;
        self.stats.add(&outcome.stats);
        self.events.extend(outcome.events);
        Ok(outcome.table.unwrap_or_default())
    }

    fn load_csv(&self, headers: bool, var: &str, rows: Vec<Row>) -> Result<Vec<Row>> {
        let mut lines = Vec::with_capacity(self.data.len());
        for (i, line) in self.data.iter().enumerate() {
            let fields = csv::split_line(line).map_err(|e| Error::new(format!("line {}: {}", i + 1, e)))?;
            lines.push(fields);
        }
        let mut records = Vec::new();
        let mut iter = lines.into_iter().enumerate();
        let names: Option<Vec<String>> = if headers {
            iter.next().map(|(_, h)| h.into_iter().map(|f| f.unwrap_or_default()).collect())
        } else {
            None
        };
        let mut width = names.as_ref().map(|n| n.len());
        for (i, fields) in iter {
            let w = *width.get_or_insert(fields.len());
            if fields.len() != w {
                return Err(Error::new(format!("line {}: expected {} values, found {}", i + 1, w, fields.len())));
            }
            let vals = fields.into_iter().map(|f| f.map(Value::Str).unwrap_or(Value::Null));
            records.push(match &names {
                Some(names) => Value::Map(names.iter().cloned().zip(vals).collect()),
                None => Value::List(vals.collect()),
            });
        }
        let mut out = Vec::with_capacity(rows.len() * records.len());
        for row in rows {
            for rec in &records {
                let mut r = row.clone();
                r.insert(var.to_string(), rec.clone());
                out.push(r);
            }
        }
        Ok(out)
    }

    fn unwind(&self, e: &Expr, var: &str, rows: Vec<Row>) -> Result<Vec<Row>> {
        let ctx = self.ctx();
        let mut out = Vec::new();
        for row in rows {
            let items = match ctx.eval(e, &row)? {
                Value::Null => continue,
                Value::List(items) => items,
                other => vec![other],
            };
            for item in items {
                let mut r = row.clone();
                r.insert(var.to_string(), item);
                out.push(r);
            }
        }
        Ok(out)
    }

    fn filter(&self, cond: &Expr, rows: Vec<Row>) -> Result<Vec<Row>> {
        let ctx = self.ctx();
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            if truth(ctx.eval(cond, &r)?, "WHERE")? == Some(true) {
                out.push(r);
            }
        }
        Ok(out)
    }

    fn project(&self, p: &Projection, rows: &[Row]) -> Result<Table> {
        let ctx = self.ctx();
        let out = project::project(&ctx, p, &self.scope, rows)?;
        Ok(Table { columns: out.columns, rows: out.rows })
    }
}

/// What a CALL clause calls: a built-in procedure or a stored query.
pub enum Callee {
    Builtin(&'static procedures::Procedure),
    Stored(String, StoredQuery),
}

impl Callee {
    pub fn find(session: &Session, name: &str) -> Result<Callee> {
        if let Some(sq) = session.queries.get(name) {
            return Ok(Callee::Stored(name.to_string(), sq.clone()));
        }
        Ok(Callee::Builtin(procedures::lookup(name)?))
    }

    pub fn columns(&self) -> Vec<String> {
        match self {
            Callee::Builtin(p) => p.columns.iter().map(|c| c.to_string()).collect(),
            Callee::Stored(_, sq) => stored_columns(&sq.query),
        }
    }
}

/// The columns a stored query returns: the names of its final RETURN.
pub fn stored_columns(q: &Query) -> Vec<String> {
    match q.clauses.last() {
        Some(Clause::Return(p)) => p.items.iter().map(|i| i.name.clone()).collect(),
        _ => Vec::new(),
    }
}

/// The names a query CALLs.
pub fn called_names(q: &Query) -> Vec<String> {
    q.clauses
        .iter()
        .filter_map(|c| match c {
            Clause::Call(c) => Some(c.name.clone()),
            _ => None,
        })
        .collect()
}

/// The variables a list of patterns introduces, in order of appearance.
pub fn pattern_vars(patterns: &[Pattern]) -> Vec<String> {
    let mut vars = Vec::new();
    let mut add = |v: &Option<String>| {
        if let Some(v) = v
            && !vars.contains(v)
        {
            vars.push(v.clone());
        }
    };
    for p in patterns {
        add(&p.var);
        add(&p.start.var);
        for (r, n) in &p.steps {
            add(&r.var);
            add(&n.var);
        }
    }
    vars
}
