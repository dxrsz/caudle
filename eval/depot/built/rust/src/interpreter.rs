//! Runs a script: one line at a time, with variables, blocks, and undo.
//!
//! Undo works by replaying: the audit log holds exactly the commands that
//! made the current state, and the program is deterministic, so the state
//! before the last command is what replaying all the others produces.

use crate::commands::{
    Args, Output, Registry, command_area, dispatch_events, help, render_notice, run_standing_orders,
};
use crate::date::Date;
use crate::domain::Depot;
use crate::domain::audit::AuditEntry;
use crate::domain::users::{Area, SYSTEM};
use crate::error::{Error, Result};
use crate::errors;
use crate::fail;
use crate::lexer::{split_words, split_words_full};
use crate::script::block::{self, Stmt};
use std::collections::BTreeMap;

use crate::script::macros::Macro;
use crate::script::{self, Value, Vars};
use crate::table::{self, Align::*, Mode, Table};

/// Most times a loop may go round.
const LOOP_LIMIT: i64 = 10000;

pub struct Interpreter {
    registry: Registry,
    pub depot: Depot,
    /// Script variables; not part of the business state, so not undone.
    vars: Vars,
    /// The user typing.
    user: String,
    /// Whether changes are recorded in the audit log (not while jobs run:
    /// they belong to the date command that ran them).
    recording: bool,
    /// Steps undone, most recent last, that `redo` can put back: a command,
    /// or the commands of a transaction.
    redo: Vec<Vec<AuditEntry>>,
    /// How many errors of each code have been printed.
    error_counts: BTreeMap<u16, usize>,
    /// The open transaction, if any.
    tx: Option<Transaction>,
    /// The transaction changes are recorded as part of.
    group: Option<u32>,
    last_tx: u32,
    /// A command reading lines of data, the lines read so far, and the line
    /// that ends them.
    data: Option<(String, Vec<String>, &'static str)>,
    /// Lines of a block still being read, waiting for its `end`.
    pending: Vec<String>,
    /// How many blocks are open in `pending`.
    depth: usize,
    macros: BTreeMap<String, Macro>,
    /// How many macro calls are in progress.
    macro_depth: usize,
    /// An error that stops everything up to the outermost macro call.
    abort: Option<Error>,
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new()
    }
}

impl Interpreter {
    pub fn new() -> Self {
        Interpreter {
            registry: Registry::new(),
            depot: Depot::default(),
            vars: Vars::default(),
            redo: Vec::new(),
            tx: None,
            error_counts: BTreeMap::new(),
            group: None,
            last_tx: 0,
            user: SYSTEM.to_string(),
            recording: true,
            data: None,
            pending: Vec::new(),
            depth: 0,
            macros: BTreeMap::new(),
            macro_depth: 0,
            abort: None,
        }
    }

    /// Feeds one line of the script and returns what it prints. Lines of a
    /// block are held until its `end` arrives, then the block runs.
    pub fn run_line(&mut self, line: &str) -> Output {
        // Lines of data for a command that reads them, up to its terminator.
        if let Some((cmd, data, end)) = &mut self.data {
            if self.depth > 0 {
                self.pending.push(line.to_string());
            }
            if line.trim() != *end {
                data.push(line.to_string());
                return Vec::new();
            }
            let (cmd, data) = (cmd.clone(), std::mem::take(data));
            self.data = None;
            if self.depth > 0 {
                return Vec::new();
            }
            return self.run_simple(&cmd, &data);
        }
        let kw = block::keyword(line);
        let data_end = self.registry.data_end(line);
        if self.depth > 0 {
            self.pending.push(line.to_string());
            if let Some(end) = data_end {
                // Inside a block the data stays in `pending`; only track it.
                self.data = Some((line.to_string(), Vec::new(), end));
            } else if block::opens(kw) {
                self.depth += 1;
            } else if kw == "end" {
                self.depth -= 1;
                if self.depth == 0 {
                    let lines = std::mem::take(&mut self.pending);
                    return match block::parse(&lines, &|l| self.registry.data_end(l)) {
                        Ok(stmt) => {
                            let mut out = Vec::new();
                            self.run_stmt(&stmt, &mut out);
                            out
                        }
                        Err(e) => vec![self.report(&e)],
                    };
                }
            }
            return Vec::new();
        }
        if block::opens(kw) {
            self.pending.push(line.to_string());
            self.depth = 1;
            return Vec::new();
        }
        match kw {
            "end" => return vec![self.report(&Error::new("end without a block"))],
            "else" => return vec![self.report(&Error::new("else without a block"))],
            _ => {}
        }
        if let Some(end) = data_end {
            self.data = Some((line.to_string(), Vec::new(), end));
            return Vec::new();
        }
        self.run_simple(line, &[])
    }

    /// Called at the end of the script: a block still open is an error.
    pub fn finish(&mut self) -> Output {
        if self.tx.is_some() {
            let mut out = self.finish_blocks();
            self.end_transaction(false);
            out.push(self.report(&Error::new("transaction rolled back: script ended inside it")));
            return out;
        }
        self.finish_blocks()
    }

    fn finish_blocks(&mut self) -> Output {
        if let Some((cmd, data, _)) = self.data.take()
            && self.depth == 0
        {
            // Data running to the end of the script is taken as complete.
            return self.run_simple(&cmd, &data);
        }
        if self.depth > 0 {
            self.depth = 0;
            self.pending.clear();
            return vec![self.report(&Error::new("block without end"))];
        }
        Vec::new()
    }

    fn run_simple(&mut self, line: &str, data: &[String]) -> Output {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return Vec::new();
        }
        let is_tx = matches!(block::keyword(line), "begin" | "commit" | "rollback");
        let result = self.execute(line, data);
        if let Some(tx) = self.tx.as_mut().filter(|_| !is_tx) {
            tx.commands += 1;
            tx.failed += result.is_err() as usize;
        }
        match result {
            Ok(out) => out,
            Err(e) => vec![self.report(&e)],
        }
    }

    fn run_stmts(&mut self, stmts: &[Stmt], out: &mut Output) {
        for s in stmts {
            if self.abort.is_some() {
                return;
            }
            self.run_stmt(s, out);
        }
    }

    fn run_stmt(&mut self, stmt: &Stmt, out: &mut Output) {
        if let Err(e) = self.try_run_stmt(stmt, out) {
            let line = self.report(&e);
            out.push(line);
        }
    }

    fn try_run_stmt(&mut self, stmt: &Stmt, out: &mut Output) -> Result<()> {
        match stmt {
            Stmt::Line(l, data) => out.extend(self.run_simple(l, data)),
            Stmt::If { cond, then, otherwise } => {
                if self.eval(cond)?.as_bool()? {
                    self.run_stmts(then, out);
                } else {
                    self.run_stmts(otherwise, out);
                }
            }
            Stmt::Repeat { count, body } => {
                let n = match self.eval(count)? {
                    Value::Int(n) if n >= 0 => n,
                    v => fail!("invalid repeat count {v}"),
                };
                let saved = self.vars.get("i").ok().cloned();
                let mut result = Ok(());
                for i in 1..=n {
                    if i > LOOP_LIMIT {
                        result = Err(Error::new(format!("loop ran more than {LOOP_LIMIT} times")));
                        break;
                    }
                    self.vars.set("i", Value::Int(i));
                    self.run_stmts(body, out);
                    if self.abort.is_some() {
                        break;
                    }
                }
                match saved {
                    Some(v) => self.vars.set("i", v),
                    None => self.vars.remove("i"),
                }
                result?;
            }
            Stmt::While { cond, body } => {
                let mut rounds = 0;
                while self.eval(cond)?.as_bool()? {
                    rounds += 1;
                    if rounds > LOOP_LIMIT {
                        fail!("loop ran more than {LOOP_LIMIT} times");
                    }
                    self.run_stmts(body, out);
                    if self.abort.is_some() {
                        break;
                    }
                }
            }
            Stmt::Define { name, params, body } => out.push(self.define(name, params, body)?),
        }
        Ok(())
    }

    fn eval(&self, expr: &str) -> Result<Value> {
        script::evaluate(expr, &self.vars, &self.depot)
    }

    fn execute(&mut self, line: &str, data: &[String]) -> Result<Output> {
        self.depot.apply_settings();
        // Expressions read variables themselves; other commands have
        // `$NAME` replaced first.
        let first = block::keyword(line);
        let line = if first == "let" || first == "print" { line.to_string() } else { self.vars.substitute(line)? };
        let (line, filter) = split_filter(&line)?;
        let line = line.as_str();
        let words = split_words(line)?;
        if let Some(mode) = filter {
            // The filter applies to this command's tables only.
            table::set_mode(mode);
            let result = self.execute_words(line, &words, data);
            table::set_mode(Mode::Text);
            return result;
        }
        self.execute_words(line, &words, data)
    }

    fn execute_words(&mut self, line: &str, words: &[String], data: &[String]) -> Result<Output> {
        let words = words.to_vec();
        match words.first().map(String::as_str) {
            None => return Ok(Vec::new()),
            Some("undo") => {
                self.require(Area::Admin, "undo")?;
                return self.undo(&words);
            }
            Some("redo") => {
                self.require(Area::Admin, "redo")?;
                return self.redo(&words);
            }
            Some("login") => return self.login(&words),
            Some("help") => return help(&self.registry, &words[1..]),
            Some("errors") if words.get(1).is_some_and(|w| w == "count") => return self.error_count(&words),
            Some("begin") => return self.begin(&words),
            Some("commit") => return self.commit(&words),
            Some("rollback") => return self.rollback(&words),
            Some("let") => return self.let_(line, &words),
            Some("print") if self.registry.find(&words).is_err() => return self.print(line, &words),
            Some("macro") if words.len() == 2 && words[1] == "list" => return Ok(self.macro_list()),
            Some("macro") => fail!("usage: macro list"),
            Some(name) if self.macros.contains_key(name) => return self.call_macro(&words),
            _ => {}
        }
        let cmd = self.registry.find(&words)?;
        let area = command_area(cmd, &words[cmd.name_len().min(words.len())..]);
        let what = words.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
        self.require(area, &what)?;
        let (out, mutated) = self.apply(line, &words, data)?;
        if mutated {
            self.redo.clear();
        }
        if let Some(id) = self.depot.made.take() {
            self.vars.set("last", Value::Text(id));
        }
        Ok(out)
    }

    /// `let NAME = EXPRESSION`
    fn let_(&mut self, line: &str, words: &[String]) -> Result<Output> {
        const USAGE: &str = "usage: let NAME = EXPRESSION";
        let rest = line.trim_start().strip_prefix("let").unwrap_or("");
        let Some((name, expr)) = rest.split_once('=') else {
            return Err(Error::new(USAGE));
        };
        let name = name.trim();
        if words.len() < 4 || name.is_empty() || expr.trim().is_empty() {
            return Err(Error::new(USAGE));
        }
        if !script::valid_name(name) {
            fail!("invalid variable name {name}");
        }
        let v = self.eval(expr)?;
        self.vars.set(name, v);
        Ok(Vec::new())
    }

    /// `print EXPRESSION`
    fn print(&mut self, line: &str, words: &[String]) -> Result<Output> {
        if words.len() < 2 {
            fail!("usage: print EXPRESSION");
        }
        let expr = line.trim_start().strip_prefix("print").unwrap_or("");
        Ok(vec![self.eval(expr)?.to_string()])
    }

    fn undo(&mut self, words: &[String]) -> Result<Output> {
        if words.len() != 1 {
            fail!("usage: undo");
        }
        let Some(last) = self.depot.audit.entries.last() else {
            fail!("nothing to undo");
        };
        if self.tx.is_some() {
            fail!("cannot undo inside a transaction");
        }
        if let Some(year) = last.command.strip_prefix("year close ") {
            fail!("cannot undo past the close of year {}", year.trim());
        }
        let group = last.group;
        let mut keep = std::mem::take(&mut self.depot.audit.entries);
        // A transaction is undone as one step.
        let cut = match group {
            Some(g) => keep.iter().rposition(|e| e.group != Some(g)).map_or(0, |i| i + 1),
            None => keep.len() - 1,
        };
        let undone: Vec<AuditEntry> = keep.split_off(cut);
        self.depot = Depot::default();
        self.replay(&keep)?;
        let text = match group {
            Some(_) => format!("transaction of {} commands", undone.len()),
            None => undone[0].command.clone(),
        };
        self.redo.push(undone);
        Ok(vec![format!("undone: {text}")])
    }

    fn redo(&mut self, words: &[String]) -> Result<Output> {
        if words.len() != 1 {
            fail!("usage: redo");
        }
        let Some(step) = self.redo.pop() else {
            fail!("nothing to redo");
        };
        self.replay(&step)?;
        match step[0].group {
            Some(_) => Ok(vec![format!("redone: transaction of {} commands", step.len())]),
            None => Ok(vec![format!("redone: {}", step[0].command)]),
        }
    }

    /// Runs recorded commands again, as the users who ran them.
    fn replay(&mut self, entries: &[AuditEntry]) -> Result<()> {
        let (me, group) = (std::mem::take(&mut self.user), self.group);
        let mut result = Ok(());
        for e in entries {
            let words = split_words(&e.command).expect("recorded commands parse");
            self.user = e.user.clone();
            self.group = e.group;
            if let Err(err) = self.apply(&e.command, &words, &e.data) {
                result = Err(err);
                break;
            }
        }
        self.user = me;
        self.group = group;
        self.depot.apply_settings();
        result
    }

    /// Runs a command against the state, recording it if it changed
    /// anything. Returns its output and whether it was a change.
    fn apply(&mut self, line: &str, words: &[String], data: &[String]) -> Result<(Output, bool)> {
        let cmd = self.registry.find(words)?;
        let skip = cmd.name_len();
        if !cmd.arity_ok(words.len() - skip) {
            fail!("usage: {}", cmd.usage);
        }
        let (run, mutates) = (cmd.run, cmd.mutates);
        self.depot.notices.clear();
        self.depot.made = None;
        self.depot.unchanged = false;
        let raw = match split_words_full(line)?.get(skip) {
            Some(w) => &line[w.start..],
            None => "",
        };
        self.depot.apply_settings();
        self.depot.actor = self.user.clone();
        self.depot.events.clear();
        let levels = self.depot.stock_levels();
        let started = self.depot.today;
        let result = run(&mut self.depot, &Args { words: &words[skip..], raw, data });
        self.depot.apply_settings();
        let mut out = result?;
        self.depot.check_stock_levels(&levels);
        dispatch_events(&mut self.depot);
        let mutates = mutates && !self.depot.unchanged;
        if mutates && self.recording {
            self.depot.audit.record(started, &self.user, line.trim(), data, self.group);
        }
        let notices = std::mem::take(&mut self.depot.notices);
        out.extend(notices.iter().map(|n| render_notice(&self.depot, n)));
        // A date command moves the date last, running the jobs due on the
        // way; their output comes first.
        if let Some(target) = self.depot.date_target.take() {
            let mut jobs_out = self.move_date(target);
            jobs_out.append(&mut out);
            out = jobs_out;
        }
        Ok((out, mutates))
    }
}

/// Macros.
impl Interpreter {
    /// Most macro calls that may be in progress at once.
    const MACRO_DEPTH_LIMIT: usize = 50;

    fn define(&mut self, name: &str, params: &[String], body: &[String]) -> Result<String> {
        if self.registry.is_builtin(name) {
            fail!("{name} is a built-in command");
        }
        if !script::valid_name(name) {
            fail!("invalid macro name {name}");
        }
        if let Some(p) = params.iter().find(|p| !script::valid_name(p)) {
            fail!("invalid parameter name {p}");
        }
        let m = Macro { name: name.to_string(), params: params.to_vec(), body: body.to_vec() };
        self.macros.insert(name.to_string(), m);
        Ok(format!("defined {name}"))
    }

    fn call_macro(&mut self, words: &[String]) -> Result<Output> {
        let m = &self.macros[&words[0]];
        let args = &words[1..];
        if args.len() != m.params.len() {
            fail!("usage: {}", m.usage());
        }
        if self.macro_depth >= Self::MACRO_DEPTH_LIMIT {
            self.abort = Some(Error::new(format!("macros nested more than {} deep", Self::MACRO_DEPTH_LIMIT)));
            return Ok(Vec::new());
        }
        let stmts = block::parse_lines(&m.expand(args), &|l| self.registry.data_end(l))?;
        let mut out = Vec::new();
        self.macro_depth += 1;
        self.run_stmts(&stmts, &mut out);
        self.macro_depth -= 1;
        if self.macro_depth == 0
            && let Some(e) = self.abort.take()
        {
            let line = self.report(&e);
            out.push(line);
        }
        Ok(out)
    }

    pub fn macro_list(&self) -> Output {
        let mut t = Table::new(&[("name", Left), ("parameters", Left), ("lines", Right)]);
        for m in self.macros.values() {
            let params = if m.params.is_empty() { "-".to_string() } else { m.params.join(" ") };
            t.row(vec![m.name.clone(), params, m.body.len().to_string()]);
        }
        t.render()
    }
}

/// Users.
impl Interpreter {
    /// Fails unless the user typing may do work in an area.
    fn require(&self, area: Area, what: &str) -> Result<()> {
        let role = self.depot.user_role(&self.user)?;
        if !role.may(area) {
            fail!("permission denied: {} ({role}) may not {what}", self.user);
        }
        Ok(())
    }

    fn login(&mut self, words: &[String]) -> Result<Output> {
        if words.len() != 2 {
            fail!("usage: login NAME");
        }
        self.depot.user_role(&words[1])?;
        self.user = words[1].clone();
        Ok(vec![format!("logged in as {}", self.user)])
    }
}

/// Scheduled jobs.
impl Interpreter {
    /// Moves the business date on to `target` a day at a time, running the
    /// jobs due each day as the users who added them. Returns their output.
    fn move_date(&mut self, target: Date) -> Output {
        let mut out = Vec::new();
        let mut day = self.depot.today;
        while day < target {
            day = day.add_days(1);
            self.depot.today = day;
            for job in self.depot.jobs_due(day) {
                out.push(format!("job {} ({day}):", job.name));
                let (me, rec) = (std::mem::replace(&mut self.user, job.user.clone()), self.recording);
                self.recording = false;
                out.extend(self.run_simple(&job.command, &[]));
                self.user = me;
                self.recording = rec;
                // A job cannot move the date out from under the others.
                self.depot.today = day;
            }
            out.extend(run_standing_orders(&mut self.depot));
            dispatch_events(&mut self.depot);
        }
        self.depot.today = target;
        out
    }
}

/// An open transaction: the state to go back to, and how it is going.
struct Transaction {
    saved: Box<Depot>,
    commands: usize,
    failed: usize,
}

/// Transactions.
impl Interpreter {
    fn begin(&mut self, words: &[String]) -> Result<Output> {
        if words.len() != 1 {
            fail!("usage: begin");
        }
        if self.tx.is_some() {
            fail!("already in a transaction");
        }
        self.last_tx += 1;
        self.group = Some(self.last_tx);
        self.tx = Some(Transaction { saved: Box::new(self.depot.clone()), commands: 0, failed: 0 });
        Ok(vec!["transaction started".to_string()])
    }

    /// Closes the transaction, keeping or taking back what it did.
    fn end_transaction(&mut self, keep: bool) -> Transaction {
        let tx = self.tx.take().expect("in a transaction");
        self.group = None;
        if !keep {
            self.depot = (*tx.saved).clone();
            self.depot.apply_settings();
        }
        tx
    }

    fn commit(&mut self, words: &[String]) -> Result<Output> {
        if words.len() != 1 {
            fail!("usage: commit");
        }
        let Some(tx) = &self.tx else { fail!("no transaction") };
        if tx.failed > 0 {
            let tx = self.end_transaction(false);
            fail!("transaction rolled back: {} of {} commands failed", tx.failed, tx.commands);
        }
        let tx = self.end_transaction(true);
        Ok(vec![format!("committed {}", plural(tx.commands, "command"))])
    }

    fn rollback(&mut self, words: &[String]) -> Result<Output> {
        if words.len() != 1 {
            fail!("usage: rollback");
        }
        if self.tx.is_none() {
            fail!("no transaction");
        }
        let tx = self.end_transaction(false);
        Ok(vec![format!("rolled back {}", plural(tx.commands, "command"))])
    }
}

/// `1 command`, `3 commands`.
fn plural(n: usize, word: &str) -> String {
    if n == 1 { format!("{n} {word}") } else { format!("{n} {word}s") }
}

/// Errors.
impl Interpreter {
    /// The line printed for an error, with its code; counts it.
    fn report(&mut self, e: &Error) -> String {
        let code = errors::code_for(&e.to_string());
        *self.error_counts.entry(code).or_insert(0) += 1;
        format!("error[{}]: {e}", errors::show_code(code))
    }

    fn error_count(&mut self, words: &[String]) -> Result<Output> {
        if words.len() != 2 {
            fail!("usage: errors count");
        }
        let mut t = Table::new(&[("code", Left), ("count", Right)]);
        for (code, n) in &self.error_counts {
            t.row(vec![errors::show_code(*code), n.to_string()]);
        }
        Ok(t.render())
    }
}

/// Splits an output filter off a command line: `product list | csv`.
fn split_filter(line: &str) -> Result<(String, Option<Mode>)> {
    let words = split_words_full(line)?;
    let Some(i) = words.iter().position(|w| w.text == "|" && !w.quoted) else {
        return Ok((line.to_string(), None));
    };
    let rest: Vec<&str> = words[i + 1..].iter().map(|w| w.text.as_str()).collect();
    let mode = match rest.as_slice() {
        ["csv"] => Mode::Csv,
        ["count"] => Mode::Count,
        ["first", n] => match n.parse::<usize>() {
            Ok(count) if n.bytes().all(|b| b.is_ascii_digit()) => Mode::First(count),
            _ => fail!("invalid number {n}"),
        },
        _ => fail!("unknown output filter {}", rest.join(" ")),
    };
    Ok((line[..words[i].start].trim_end().to_string(), Some(mode)))
}
