//! A database session: the graphs, and what persists between statements.
//!
//! Statements arrive as lines; the splitter turns them into statements,
//! each of which is parsed and run atomically. Statements about the
//! database as a whole (transactions, checkpoints, graphs, stored queries,
//! parameters) are handled here; the rest run against the graph in use.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::ast::{self, Format, Show, Statement};
use crate::checkpoint::{self, Checkpoints, Snapshot};
use crate::error::{Error, Result};
use crate::eval::{Ctx, Row};
use crate::exec::{self, Executor};
use crate::graph::Graph;
use crate::history::{Entry, History, Queries};
use crate::output::{Stats, Table};
use crate::schema::ConstraintKind;
use crate::security::{Permissions, Security};
use crate::session::{ActiveLimits, Limits, Session, StoredQuery};
use crate::splitter::{Source, Splitter};
use crate::value::{Key, Value};
use crate::{check, dump, err, err_at, help, integrity, introspect, parser, rename, schema, triggers};

/// The graph every database starts with.
pub const MAIN: &str = "main";

pub struct Database {
    /// Every graph, by name. A graph is shared with snapshots until it is
    /// changed.
    graphs: BTreeMap<String, Rc<Graph>>,
    /// The graph in use.
    current: String,
    session: Session,
    /// The state to go back to if the open transaction is rolled back.
    transaction: Option<Snapshot>,
    /// A LOAD CSV statement waiting for its data lines, and those lines.
    pending_load: Option<(Source, Vec<String>)>,
    splitter: Splitter,
    checkpoints: Checkpoints,
    history: History,
    security: Security,
    limits: Limits,
}

impl Default for Database {
    fn default() -> Self {
        Self::new()
    }
}

/// What a statement prints: its output, or its error with where it is.
fn report(src: &Source, r: Result<String>) -> String {
    match r {
        Ok(s) => s,
        Err(e) => {
            let Some(pos) = e.pos else { return format!("error: {}\n", e) };
            let (line, col) = src.locate(pos);
            let place = if src.lines.len() > 1 {
                format!("at line {}, column {}", line + 1, col)
            } else {
                format!("at column {}", col)
            };
            let typed = src.lines.get(line).map(String::as_str).unwrap_or("");
            format!("error: {} {}\n  {}\n  {}^\n", e, place, typed, " ".repeat(col - 1))
        }
    }
}

/// Whether two sets of stored queries are the same.
fn same_queries(a: &Queries, b: &Queries) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|((n, x), (m, y))| n == m && x.text == y.text && x.params == y.params)
}

/// Text cut to `max` characters, with `...` if it was longer.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}...", text.chars().take(max).collect::<String>())
    }
}

impl Database {
    pub fn new() -> Self {
        Database {
            graphs: BTreeMap::from([(MAIN.to_string(), Rc::new(Graph::new()))]),
            current: MAIN.to_string(),
            session: Session::default(),
            transaction: None,
            pending_load: None,
            splitter: Splitter::default(),
            checkpoints: Checkpoints::default(),
            history: History::default(),
            security: Security::default(),
            limits: Limits::default(),
        }
    }

    // ---- input ---------------------------------------------------------

    /// Handles one input line and returns what it prints (possibly nothing).
    pub fn run_line(&mut self, line: &str) -> String {
        if let Some((_, lines)) = &mut self.pending_load {
            if line.trim() != "." {
                lines.push(line.trim_end_matches('\r').to_string());
                return String::new();
            }
            let (stmt, lines) = self.pending_load.take().unwrap();
            let r = self.execute(&stmt.text, &lines);
            return report(&stmt, r);
        }
        let mut out = String::new();
        for stmt in self.splitter.feed(line) {
            out.push_str(&self.run_source(&stmt));
        }
        out
    }

    /// Called at the end of the input; returns what to print.
    pub fn finish(&mut self) -> String {
        let mut out = String::new();
        if let Some(stmt) = self.splitter.finish() {
            out.push_str(&self.run_source(&stmt));
        }
        if let Some((stmt, lines)) = self.pending_load.take() {
            let r = self.execute(&stmt.text, &lines);
            out.push_str(&report(&stmt, r));
        }
        if let Some(snapshot) = self.transaction.take() {
            self.restore(snapshot);
            self.history.rollback();
            out.push_str("error: transaction left open; rolled back\n");
        }
        out
    }

    /// Runs one complete statement (or starts collecting LOAD CSV data).
    fn run_source(&mut self, stmt: &Source) -> String {
        if parser::starts_load_csv(&stmt.text) {
            self.pending_load = Some((stmt.clone(), Vec::new()));
            return String::new();
        }
        let r = self.execute(&stmt.text, &[]);
        report(stmt, r)
    }

    // ---- whole-database state ------------------------------------------

    fn snapshot(&self) -> Snapshot {
        Snapshot { graphs: self.graphs.clone(), current: self.current.clone(), queries: self.session.queries.clone() }
    }

    fn restore(&mut self, s: Snapshot) {
        self.graphs = s.graphs;
        self.current = s.current;
        self.session.queries = s.queries;
    }

    fn graph(&self) -> &Graph {
        &self.graphs[&self.current]
    }

    /// Refuses a stored query that would call itself, directly or through
    /// other stored queries.
    fn check_not_recursive(&self, name: &str, query: &ast::Query) -> Result<()> {
        let mut todo = exec::called_names(query);
        let mut seen = BTreeSet::new();
        while let Some(n) = todo.pop() {
            if n == name {
                return err!("a stored query cannot call itself");
            }
            if seen.insert(n.clone())
                && let Some(sq) = self.session.queries.get(&n)
            {
                todo.extend(exec::called_names(&sq.query));
            }
        }
        Ok(())
    }

    fn known_graph(&self, name: &str) -> Result<()> {
        if self.graphs.contains_key(name) { Ok(()) } else { err!("unknown graph {}", name) }
    }

    // ---- statements ----------------------------------------------------

    /// Runs a statement atomically: on error nothing is changed.
    fn execute(&mut self, src: &str, data: &[String]) -> Result<String> {
        let (stmt, format, profile) = parser::parse(src)?;
        let applies = !self.security.is_admin() || self.limits.admins;
        self.session.limits = ActiveLimits {
            rows: self.limits.rows.filter(|_| applies),
            steps: self.limits.steps.filter(|_| applies),
            changes: self.limits.changes.filter(|_| applies),
            steps_taken: Default::default(),
        };
        if let Some(what) = stmt.admin_only()
            && !self.security.is_admin()
        {
            return err!("permission denied: {}", what);
        }
        let queries_before = self.session.queries.clone();
        if let Some(out) = self.database_statement(&stmt)? {
            if matches!(stmt, Statement::Define { .. } | Statement::DropQuery(_)) {
                let stats = match stmt {
                    Statement::Define { .. } => Stats { queries_added: 1, ..Default::default() },
                    _ => Stats { queries_removed: 1, ..Default::default() },
                };
                let queries = Some((queries_before, self.session.queries.clone()));
                self.history.record(Entry { text: src.to_string(), stats, changes: vec![], queries });
            }
            return Ok(out);
        }
        // Everything else runs against the graph in use, taken out of the
        // map so that the others can be read while it is changed.
        let name = self.current.clone();
        let mut rc = self.graphs.remove(&name).expect("the graph in use exists");
        let perms = self.security.permissions().map(Rc::new);
        // A user who may not read everything works on a copy without what
        // they may not see; their changes are then carried over.
        let mut view = perms.as_ref().map(|p| rc.filtered(|n| p.can_read(&n.labels)));
        let g = match &mut view {
            Some(v) => v,
            None => Rc::make_mut(&mut rc),
        };
        g.begin();
        let mut result = self.graph_statement(g, &stmt, format, profile, data, perms);
        if result.is_ok()
            && let Some((c, node, pos)) = schema::check_graph(g, &self.session)
        {
            let e = Error::new(format!("constraint violated: {} on n{}", c, node));
            result = Err(match pos {
                Some(p) => e.at(p),
                None => e,
            });
        }
        let result = match result {
            Ok((out, stats)) => {
                let mut log = g.commit_log();
                if view.is_some() {
                    let g = view.as_mut().unwrap();
                    let redo = g.reverse(log);
                    log = Rc::make_mut(&mut rc).reverse(redo);
                }
                let queries_after = &self.session.queries;
                let queries =
                    (!same_queries(&queries_before, queries_after)).then(|| (queries_before, queries_after.clone()));
                if !log.is_empty() || queries.is_some() {
                    self.history.record(Entry {
                        text: src.to_string(),
                        stats,
                        changes: vec![(name.clone(), log)],
                        queries,
                    });
                }
                Ok(out)
            }
            Err(e) => {
                g.rollback();
                Err(e)
            }
        };
        self.graphs.insert(name, rc);
        result
    }

    /// Reverses a history entry; returns the entry that reverses it back.
    fn reverse(&mut self, e: Entry) -> Entry {
        let mut inverse = Vec::new();
        for (name, log) in e.changes.into_iter().rev() {
            if let Some(rc) = self.graphs.get_mut(&name) {
                inverse.push((name, Rc::make_mut(rc).reverse(log)));
            }
        }
        let queries = e.queries.map(|(before, after)| {
            self.session.queries = before.clone();
            (after, before)
        });
        Entry { text: e.text, stats: e.stats, changes: inverse, queries }
    }

    /// Statements about the database as a whole; `None` if `stmt` is not one.
    fn database_statement(&mut self, stmt: &Statement) -> Result<Option<String>> {
        let out = match stmt {
            Statement::Begin => {
                if self.transaction.is_some() {
                    return err!("a transaction is already open");
                }
                self.transaction = Some(self.snapshot());
                self.history.begin();
                "begun\n".to_string()
            }
            Statement::Commit => {
                if self.transaction.take().is_none() {
                    return err!("no transaction is open");
                }
                self.history.commit();
                "committed\n".to_string()
            }
            Statement::Rollback => {
                let Some(s) = self.transaction.take() else { return err!("no transaction is open") };
                self.restore(s);
                self.history.rollback();
                "rolled back\n".to_string()
            }
            Statement::SetLimit { name, value } => {
                if !self.security.is_admin() {
                    return err!("permission denied: :limit");
                }
                match name.as_str() {
                    "rows" => self.limits.rows = *value,
                    "steps" => self.limits.steps = *value,
                    "changes" => self.limits.changes = *value,
                    "admins" => self.limits.admins = value.is_some(),
                    _ => return err!("unknown limit {}", name),
                }
                "no changes\n".to_string()
            }
            Statement::ShowLimits => {
                let v = |x: Option<u64>| x.map_or(Value::Str("off".into()), |n| Value::Int(n as i64));
                let rows = vec![
                    vec![Value::Str("admins".into()), Value::Str(if self.limits.admins { "on" } else { "off" }.into())],
                    vec![Value::Str("changes".into()), v(self.limits.changes)],
                    vec![Value::Str("rows".into()), v(self.limits.rows)],
                    vec![Value::Str("steps".into()), v(self.limits.steps)],
                ];
                let mut out = String::new();
                Table { columns: vec!["LIMIT".into(), "VALUE".into()], rows }.render(self.graph(), &mut out);
                out
            }
            Statement::Help(topic) => match help::help(topic)? {
                help::HelpOutput::Text(t) => t,
                help::HelpOutput::Table(t) => {
                    let mut out = String::new();
                    t.render(self.graph(), &mut out);
                    out
                }
            },
            Statement::Check => {
                let mut lines = integrity::problems(self.graph(), &self.session);
                lines.extend(integrity::definition_problems(self.graph(), &self.session));
                for (name, g) in &self.graphs {
                    if *name != self.current {
                        lines.extend(
                            integrity::problems(g, &self.session).into_iter().map(|p| format!("graph {}: {}", name, p)),
                        );
                    }
                }
                for (cp, snap) in self.checkpoints.all() {
                    for (name, g) in &snap.graphs {
                        let prefix = if *name == snap.current {
                            format!("checkpoint {}: ", cp)
                        } else {
                            format!("checkpoint {}: graph {}: ", cp, name)
                        };
                        lines.extend(
                            integrity::problems(g, &self.session).into_iter().map(|p| format!("{}{}", prefix, p)),
                        );
                    }
                }
                if lines.is_empty() { "ok\n".to_string() } else { lines.join("\n") + "\n" }
            }
            Statement::Repair => {
                let session = &self.session;
                let g = Rc::make_mut(self.graphs.get_mut(&self.current).expect("the graph in use exists"));
                let lines = integrity::repair(g, session);
                if lines.is_empty() { "ok\n".to_string() } else { lines.join("\n") + "\n" }
            }
            Statement::Corrupt(what) => {
                let g = Rc::make_mut(self.graphs.get_mut(&self.current).expect("the graph in use exists"));
                let done = match what.to_ascii_lowercase().as_str() {
                    "index" => g.corrupt_index(),
                    "edge" => g.corrupt_edge(),
                    "constraint" => integrity::corrupt_constraint(g),
                    _ => return err!("unknown corruption {}", what),
                };
                if !done {
                    return err!("nothing to corrupt");
                }
                format!("corrupted {}\n", what.to_ascii_lowercase())
            }
            Statement::Login(user) => {
                self.security.login(user)?;
                "no changes\n".to_string()
            }
            Statement::CreateUser { name, role } => {
                self.security.create_user(name, role)?;
                "user created\n".to_string()
            }
            Statement::CreateRole(name) => {
                self.security.create_role(name)?;
                "role created\n".to_string()
            }
            Statement::Grant { revoke, access, target, role } => {
                if *revoke {
                    self.security.revoke(role, *access, target.clone())?;
                    "revoked\n".to_string()
                } else {
                    self.security.grant(role, *access, target.clone())?;
                    "granted\n".to_string()
                }
            }
            Statement::Show(what @ (Show::Users | Show::Roles | Show::Grants)) => {
                let t = match what {
                    Show::Users => self.security.users_table(),
                    Show::Roles => self.security.roles_table(),
                    _ => self.security.grants_table(),
                };
                let mut out = String::new();
                t.render(self.graph(), &mut out);
                out
            }
            Statement::Undo | Statement::Redo => {
                let undo = matches!(stmt, Statement::Undo);
                let word = if undo { "UNDO" } else { "REDO" };
                if self.transaction.is_some() {
                    return err!("{} cannot be used inside a transaction", word);
                }
                let taken = if undo { self.history.take_undo() } else { self.history.take_redo() };
                let Some(e) = taken else {
                    return err!("nothing to {}", word.to_lowercase());
                };
                let text = e.text.clone();
                let back = self.reverse(e);
                if undo {
                    self.history.undone(back);
                    format!("undone: {}\n", text)
                } else {
                    self.history.redone(back);
                    format!("redone: {}\n", text)
                }
            }
            Statement::History(n) => {
                let rows = self
                    .history
                    .last(*n)
                    .map(|(i, e)| {
                        vec![
                            Value::Int(i as i64),
                            Value::Str(shorten(&e.text, 50)),
                            Value::Str(e.stats.summary().unwrap_or_default()),
                        ]
                    })
                    .collect();
                let columns = ["NO", "STATEMENT", "EFFECT"].iter().map(|c| c.to_string()).collect();
                let mut out = String::new();
                Table { columns, rows }.render(self.graph(), &mut out);
                out
            }
            Statement::Checkpoint(name) => {
                if self.transaction.is_some() {
                    return err!("CHECKPOINT cannot be used inside a transaction");
                }
                self.checkpoints.save(name, self.snapshot());
                "checkpoint saved\n".to_string()
            }
            Statement::Restore(name) => {
                if self.transaction.is_some() {
                    return err!("RESTORE cannot be used inside a transaction");
                }
                let Some(saved) = self.checkpoints.get(name).cloned() else {
                    return err!("unknown checkpoint {}", name);
                };
                let mut restored = saved.clone();
                // Numbers are never used again, even after going back.
                for (n, g) in restored.graphs.iter_mut() {
                    if let Some(now) = self.graphs.get(n) {
                        let mut copy = (**now).clone();
                        copy.restore_from(g);
                        *g = Rc::new(copy);
                    }
                }
                self.restore(restored);
                self.history.clear();
                "checkpoint restored\n".to_string()
            }
            Statement::DropCheckpoint(name) => {
                if !self.checkpoints.drop(name) {
                    return err!("unknown checkpoint {}", name);
                }
                "checkpoint dropped\n".to_string()
            }
            Statement::Diff(name) => {
                let Some(saved) = self.checkpoints.get(name) else {
                    return err!("unknown checkpoint {}", name);
                };
                let empty = Graph::new();
                let old = saved.graphs.get(&self.current).map(|g| &**g).unwrap_or(&empty);
                let mut out = String::new();
                match checkpoint::diff(old, self.graph()) {
                    Some(t) => t.render(self.graph(), &mut out),
                    None => out.push_str("no differences\n"),
                }
                out
            }
            Statement::Show(Show::Checkpoints) => {
                let mut out = String::new();
                self.checkpoints.table().render(self.graph(), &mut out);
                out
            }
            Statement::Show(Show::Graphs) => {
                let rows = self
                    .graphs
                    .iter()
                    .map(|(n, g)| {
                        vec![
                            Value::Str(n.clone()),
                            Value::Int(g.node_count() as i64),
                            Value::Int(g.rel_count() as i64),
                            Value::Str(if *n == self.current { "*" } else { "" }.into()),
                        ]
                    })
                    .collect();
                let columns = ["NAME", "NODES", "RELATIONSHIPS", "IN USE"].iter().map(|c| c.to_string()).collect();
                let mut out = String::new();
                Table { columns, rows }.render(self.graph(), &mut out);
                out
            }
            Statement::CreateGraph(name) => {
                if self.graphs.contains_key(name) {
                    return err!("graph {} already exists", name);
                }
                self.graphs.insert(name.clone(), Rc::new(Graph::new()));
                "graph created\n".to_string()
            }
            Statement::DropGraph(name) => {
                self.known_graph(name)?;
                if name == MAIN || *name == self.current {
                    return err!("graph {} cannot be dropped", name);
                }
                self.graphs.remove(name);
                self.history.forget_graph(name);
                "graph dropped\n".to_string()
            }
            Statement::UseGraph(name) => {
                self.known_graph(name)?;
                self.current = name.clone();
                format!("using {}\n", name)
            }
            Statement::CopyGraph { from, to } => {
                self.known_graph(from)?;
                let copy = self.graphs[from].clone();
                self.graphs.insert(to.clone(), copy);
                self.history.forget_graph(to);
                "graph copied\n".to_string()
            }
            Statement::Define { name, params, text, query } => {
                self.check_not_recursive(name, query)?;
                check::check_query(query, &self.session)?;
                let sq = StoredQuery { params: params.clone(), text: text.clone(), query: Rc::new(query.clone()) };
                self.session.queries.insert(name.clone(), sq);
                "added 1 query\n".to_string()
            }
            Statement::DropQuery(name) => {
                if self.session.queries.remove(name).is_none() {
                    return err!("unknown query {}", name);
                }
                "removed 1 query\n".to_string()
            }
            Statement::SetParam { name, value } => {
                check::expr(value, &Default::default())?;
                let v = Ctx { graph: self.graph(), session: &self.session }.eval(value, &Row::new())?;
                if v.is_null() {
                    self.session.params.remove(name);
                } else {
                    self.session.params.insert(name.clone(), v);
                }
                "no changes\n".to_string()
            }
            Statement::ShowParams => {
                let rows = self.session.params.iter().map(|(k, v)| vec![Value::Str(k.clone()), v.clone()]).collect();
                let columns = vec!["NAME".to_string(), "VALUE".to_string()];
                let mut out = String::new();
                Table { columns, rows }.render(self.graph(), &mut out);
                out
            }
            Statement::SetToday(d) => {
                self.session.today = *d;
                "no changes\n".to_string()
            }
            Statement::Seed(k) => {
                self.session.rand.set(*k);
                "no changes\n".to_string()
            }
            Statement::ClearParams => {
                self.session.params.clear();
                "no changes\n".to_string()
            }
            _ => return Ok(None),
        };
        Ok(Some(out))
    }

    /// Statements that run against the graph in use, `g`.
    fn graph_statement(
        &mut self,
        g: &mut Graph,
        stmt: &Statement,
        format: Format,
        profile: bool,
        data: &[String],
        perms: Option<Rc<Permissions>>,
    ) -> Result<(String, Stats)> {
        if let Statement::Rename(r) = stmt {
            let stats = rename::rename(g, &mut self.session, r)?;
            return Ok((format!("{}\n", stats.summary().unwrap_or_default()), stats));
        }
        let others = Some(&self.graphs);
        let session = &self.session;
        let mut profile_rows: Vec<(String, usize, String)> = Vec::new();
        let (table, stats) = match stmt {
            Statement::Query(q) => {
                check::check_query(q, session)?;
                let outcome = Executor::new(g, session)
                    .with_data(data)
                    .with_graphs(others)
                    .with_permissions(perms.clone())
                    .profiled(profile)
                    .run(q)?;
                let mut stats = outcome.stats;
                profile_rows = outcome.profile;
                triggers::fire(g, session, others, outcome.events, &mut stats)?;
                (outcome.table, stats)
            }
            Statement::Union { parts, all } => {
                for q in parts {
                    check::check_query(q, session)?;
                }
                let mut stats = Stats::default();
                let mut table: Option<Table> = None;
                let mut events = Vec::new();
                let mut union_rows = Vec::new();
                for (i, q) in parts.iter().enumerate() {
                    let outcome = Executor::new(g, session)
                        .with_data(data)
                        .with_graphs(others)
                        .with_permissions(perms.clone())
                        .profiled(profile)
                        .run(q)?;
                    stats.add(&outcome.stats);
                    events.extend(outcome.events);
                    if i > 0 {
                        union_rows.push(profile_rows.len());
                        let word = if *all { "UNION ALL" } else { "UNION" };
                        profile_rows.push((word.to_string(), 0, word.to_string()));
                    }
                    profile_rows.extend(outcome.profile);
                    let t = outcome.table.unwrap_or_default();
                    match &mut table {
                        None => table = Some(t),
                        Some(acc) => {
                            if acc.columns != t.columns {
                                return err!("all parts of a UNION must return the same column names");
                            }
                            acc.rows.extend(t.rows);
                        }
                    }
                }
                triggers::fire(g, session, others, events, &mut stats)?;
                let mut table = table.expect("a UNION has parts");
                if !all {
                    let mut seen = BTreeSet::new();
                    table.rows.retain(|r| seen.insert(r.iter().cloned().map(Key).collect::<Vec<_>>()));
                }
                for i in union_rows {
                    profile_rows[i].1 = table.rows.len();
                }
                (Some(table), stats)
            }
            Statement::Run { name, args, pos } => {
                let Some(sq) = session.queries.get(name).cloned() else {
                    return err_at!(*pos, "unknown query {}", name);
                };
                let ctx = Ctx { graph: g, session };
                let args = args.iter().map(|a| ctx.eval(a, &Row::new())).collect::<Result<Vec<_>>>()?;
                let mut ex = Executor::new(g, session).with_graphs(others).with_permissions(perms.clone());
                let table = ex.run_stored(name, &sq, args, *pos)?;
                let mut stats = ex.stats.clone();
                let events = std::mem::take(&mut ex.events);
                triggers::fire(g, session, others, events, &mut stats)?;
                (Some(table), stats)
            }
            Statement::CreateIndex { label, prop, text } => {
                let kind = if *text { "text index" } else { "index" };
                let created = if *text { g.create_text_index(label, prop) } else { g.create_index(label, prop) };
                if !created {
                    return err!("{} on :{}({}) already exists", kind, label, prop);
                }
                (None, Stats { indexes_added: 1, ..Default::default() })
            }
            Statement::DropIndex { label, prop, text } => {
                let kind = if *text { "text index" } else { "index" };
                let dropped = if *text { g.drop_text_index(label, prop) } else { g.drop_index(label, prop) };
                if !dropped {
                    return err!("no {} on :{}({})", kind, label, prop);
                }
                (None, Stats { indexes_removed: 1, ..Default::default() })
            }
            Statement::CreateConstraint(c) => {
                if g.constraints().any(|x| x == c) {
                    return err!("constraint {} already exists", c);
                }
                if let ConstraintKind::Check(check) = &c.kind {
                    check::expr(&check.expr, &[check.var.clone()].into())?;
                }
                if let Some(n) = schema::check_new(g, session, c) {
                    return err!("cannot create constraint {}: n{} breaks it", c, n);
                }
                g.add_constraint(c.clone());
                (None, Stats { constraints_added: 1, ..Default::default() })
            }
            Statement::DropConstraint(c) => {
                if !g.drop_constraint(c) {
                    return err!("no constraint {}", c);
                }
                (None, Stats { constraints_removed: 1, ..Default::default() })
            }
            Statement::CreateTrigger(t) => {
                check::check_query_in(&t.action, session, [t.var.clone()].into())?;
                if !g.add_trigger(t.clone()) {
                    return err!("trigger {} already exists", t.name);
                }
                (None, Stats { triggers_added: 1, ..Default::default() })
            }
            Statement::DropTrigger(name) => {
                if !g.drop_trigger(name) {
                    return err!("unknown trigger {}", name);
                }
                (None, Stats { triggers_removed: 1, ..Default::default() })
            }
            Statement::Dump => return Ok((dump::dump(g, session), Stats::default())),
            Statement::Show(what) => (Some(introspect::show(g, session, *what)), Stats::default()),
            other => unreachable!("handled by database_statement: {:?}", other),
        };
        if let Some(t) = &table {
            session.limits.check_rows(t.rows.len())?;
        }
        session.limits.check_changes(stats.changes())?;
        let mut out = String::new();
        if let Some(t) = &table {
            match format {
                Format::Table => t.render(g, &mut out),
                Format::Csv => t.render_csv(g, &mut out),
                Format::Json => t.render_json(g, &mut out),
                Format::Count => out.push_str(&format!("{}\n", t.rows.len())),
            }
        }
        match stats.summary() {
            Some(s) => {
                out.push_str(&s);
                out.push('\n');
            }
            None if table.is_none() => out.push_str("no changes\n"),
            None => {}
        }
        if profile {
            let rows = profile_rows
                .into_iter()
                .map(|(kw, n, text)| vec![Value::Str(kw), Value::Int(n as i64), Value::Str(shorten(&text, 40))])
                .collect();
            let columns = ["CLAUSE", "ROWS", "DETAIL"].iter().map(|c| c.to_string()).collect();
            Table { columns, rows }.render(g, &mut out);
        }
        Ok((out, stats))
    }
}
