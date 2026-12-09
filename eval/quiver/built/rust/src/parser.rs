//! Recursive-descent parser from tokens to the syntax tree.

use crate::ast::*;
use crate::error::Result;
use crate::lexer::{Tok, Token, tokenize};
use crate::schema::{Check, Constraint, ConstraintKind, PropType};
use crate::security::{Access, Target};
use crate::triggers::{Trigger, TriggerEvent};
use crate::value::Value;
use crate::{err, err_at};

/// Parses the text of a query on its own (a stored query, a trigger action).
pub fn parse_query(src: &str) -> Result<Query> {
    let toks = tokenize(src)?;
    let mut p = Parser { src, toks, pos: 0, expr_start: 0, where_start: None };
    let q = p.query()?;
    if !p.at_end() {
        return p.unexpected();
    }
    Ok(q)
}

/// Parses an expression on its own (a check constraint's condition).
pub fn parse_expr(src: &str) -> Result<Expr> {
    let toks = tokenize(src)?;
    let mut p = Parser { src, toks, pos: 0, expr_start: 0, where_start: None };
    let e = p.expr()?;
    if !p.at_end() {
        return p.unexpected();
    }
    Ok(e)
}

/// The words that begin statements.
pub fn statement_keywords() -> &'static [&'static str] {
    CLAUSE_WORDS
}

/// Whether a word begins a statement.
pub fn is_statement_keyword(word: &str) -> bool {
    let w = word.to_ascii_uppercase();
    CLAUSE_WORDS.contains(&w.as_str())
}

/// Whether a line starts a LOAD CSV statement (whose data lines follow).
pub fn starts_load_csv(src: &str) -> bool {
    let mut words = src.split_whitespace();
    words.next().is_some_and(|w| w.eq_ignore_ascii_case("LOAD"))
        && words.next().is_some_and(|w| w.eq_ignore_ascii_case("CSV"))
}

/// Parses a statement, the output format it asks for, and whether it is
/// to be profiled.
pub fn parse(src: &str) -> Result<(Statement, Format, bool)> {
    let toks = tokenize(src)?;
    let mut p = Parser { src, toks, pos: 0, expr_start: 0, where_start: None };
    p.statement()
}

/// Words that begin a clause.
const CLAUSE_WORDS: &[&str] = &[
    "HELP",
    "CHECK",
    "REPAIR",
    "GRANT",
    "REVOKE",
    "UNDO",
    "REDO",
    "HISTORY",
    "RENAME",
    "FROM",
    "USE",
    "COPY",
    "CHECKPOINT",
    "RESTORE",
    "DIFF",
    "PROFILE",
    "DEFINE",
    "RUN",
    "DUMP",
    "BEGIN",
    "COMMIT",
    "ROLLBACK",
    "DROP",
    "SHOW",
    "MATCH",
    "OPTIONAL",
    "CREATE",
    "SET",
    "REMOVE",
    "DELETE",
    "DETACH",
    "WITH",
    "MERGE",
    "UNWIND",
    "LOAD",
    "CALL",
    "FOREACH",
    "RETURN",
];

pub struct Parser<'a> {
    src: &'a str,
    toks: Vec<Token>,
    pos: usize,
    expr_start: usize,
    /// Where the WHERE of the clause being parsed starts, if it has one.
    where_start: Option<usize>,
}

impl<'a> Parser<'a> {
    // ---- token helpers -------------------------------------------------

    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }

    fn peek_at(&self, n: usize) -> &Tok {
        let i = (self.pos + n).min(self.toks.len() - 1);
        &self.toks[i].tok
    }

    fn advance(&mut self) -> &Token {
        let t = &self.toks[self.pos];
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn at_end(&self) -> bool {
        matches!(self.peek(), Tok::Eof)
    }

    /// Byte offset where the current token starts.
    fn here(&self) -> usize {
        self.toks[self.pos].start
    }

    /// Byte offset where the most recently parsed expression started; set
    /// by `expr`.
    fn last_start(&self) -> usize {
        self.expr_start
    }

    /// Byte offset where the previous token ended.
    fn last_end(&self) -> usize {
        if self.pos == 0 { 0 } else { self.toks[self.pos - 1].end }
    }

    /// An error at the current token: it was not wanted here.
    fn unexpected<T>(&self) -> Result<T> {
        let t = &self.toks[self.pos];
        if matches!(t.tok, Tok::Eof) {
            err_at!(t.start, "unexpected end of input")
        } else {
            err_at!(t.start, "unexpected {}", &self.src[t.start..t.end])
        }
    }

    /// An error at the current token: `what` was wanted here.
    fn expected<T>(&self, what: &str) -> Result<T> {
        let t = &self.toks[self.pos];
        if matches!(t.tok, Tok::Invalid(_)) {
            return self.unexpected();
        }
        err_at!(t.start, "expected {}", what)
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s.eq_ignore_ascii_case(kw))
    }

    fn is_kw_at(&self, n: usize, kw: &str) -> bool {
        matches!(self.peek_at(n), Tok::Ident(s) if s.eq_ignore_ascii_case(kw))
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.is_kw(kw) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_kw(&mut self, kw: &str) -> Result<()> {
        if self.eat_kw(kw) { Ok(()) } else { self.expected(kw) }
    }

    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }

    fn eat_sym(&mut self, s: &str) -> bool {
        if self.is_sym(s) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_sym(&mut self, s: &str) -> Result<()> {
        if self.eat_sym(s) { Ok(()) } else { self.expected(s) }
    }

    /// An identifier (plain or backticked) used as a name.
    fn name(&mut self) -> Result<String> {
        match self.peek().clone() {
            Tok::Ident(s) | Tok::Quoted(s) => {
                self.advance();
                Ok(s)
            }
            _ => self.expected("a name"),
        }
    }

    // ---- statements ----------------------------------------------------

    fn statement(&mut self) -> Result<(Statement, Format, bool)> {
        if self.is_sym(":") {
            let stmt = self.command()?;
            if !self.at_end() {
                return self.unexpected();
            }
            return Ok((stmt, Format::Table, false));
        }
        let profile = self.eat_kw("PROFILE");
        let first = match self.peek() {
            Tok::Ident(s) => s.to_ascii_uppercase(),
            Tok::Eof => return err!("empty statement"),
            _ => {
                let t = &self.toks[self.pos];
                return err_at!(t.start, "unknown statement {}", &self.src[t.start..t.end]);
            }
        };
        if !CLAUSE_WORDS.contains(&first.as_str()) {
            let t = &self.toks[self.pos];
            return err_at!(t.start, "unknown statement {}", &self.src[t.start..t.end]);
        }
        let stmt = self.statement_body()?;
        let format = self.format()?;
        self.eat_sym(";");
        if !self.at_end() {
            return self.unexpected();
        }
        if profile && !matches!(stmt, Statement::Query(_) | Statement::Union { .. }) {
            return err!("only a query can be profiled");
        }
        Ok((stmt, format, profile))
    }

    /// `| csv`, `| json` or `| count` at the end of a statement.
    fn format(&mut self) -> Result<Format> {
        if !self.eat_sym("|") {
            return Ok(Format::Table);
        }
        let at = self.here();
        let name = self.name()?;
        match name.to_ascii_lowercase().as_str() {
            "csv" => Ok(Format::Csv),
            "json" => Ok(Format::Json),
            "count" => Ok(Format::Count),
            _ => err_at!(at, "unknown output format {}", name),
        }
    }

    /// A `:command` line.
    fn command(&mut self) -> Result<Statement> {
        self.expect_sym(":")?;
        if self.eat_kw("PARAM") {
            let name = self.name()?;
            self.expect_sym("=>")?;
            let value = self.expr()?;
            return Ok(Statement::SetParam { name, value });
        }
        if self.eat_kw("DEBUG") {
            self.expect_kw("CORRUPT")?;
            return Ok(Statement::Corrupt(self.name()?));
        }
        if self.eat_kw("SEED") {
            return match *self.peek() {
                Tok::Int(n) if n >= 0 => {
                    self.advance();
                    Ok(Statement::Seed(n as u64))
                }
                _ => self.expected("a non-negative integer"),
            };
        }
        if self.eat_kw("LIMITS") {
            return Ok(Statement::ShowLimits);
        }
        if self.eat_kw("LIMIT") {
            let name = self.name()?.to_ascii_lowercase();
            let value = match self.peek().clone() {
                Tok::Int(n) if n >= 0 => Some(n as u64),
                Tok::Ident(w) if w.eq_ignore_ascii_case("off") => None,
                Tok::Ident(w) if w.eq_ignore_ascii_case("on") && name == "admins" => Some(1),
                _ => {
                    if !["rows", "steps", "changes", "admins"].contains(&name.as_str()) {
                        return err!("unknown limit {}", name);
                    }
                    return err!("a limit must be a non-negative integer or off");
                }
            };
            self.advance();
            return Ok(Statement::SetLimit { name, value });
        }
        if self.eat_kw("LOGIN") {
            return Ok(Statement::Login(self.name()?));
        }
        if self.eat_kw("TODAY") {
            // The date is the rest of the line, which the lexer splits up.
            let start = self.here();
            while !self.at_end() {
                self.advance();
            }
            let text = self.src[start..].trim();
            return Ok(Statement::SetToday(crate::temporal::Date::parse(text)?));
        }
        if self.eat_kw("PARAMS") {
            if self.eat_kw("CLEAR") {
                return Ok(Statement::ClearParams);
            }
            return Ok(Statement::ShowParams);
        }
        match self.peek() {
            Tok::Ident(w) => err_at!(self.here(), "unknown command :{}", w),
            _ => self.unexpected(),
        }
    }

    fn statement_body(&mut self) -> Result<Statement> {
        if self.eat_kw("DEFINE") {
            let name = self.name()?;
            self.expect_sym("(")?;
            let mut params = Vec::new();
            if !self.is_sym(")") {
                loop {
                    params.push(self.name()?);
                    if !self.eat_sym(",") {
                        break;
                    }
                }
            }
            self.expect_sym(")")?;
            self.expect_kw("AS")?;
            let text = self.src[self.here()..].trim().trim_end_matches(';').trim_end().to_string();
            let query = self.query()?;
            return Ok(Statement::Define { name, params, text, query });
        }
        if self.eat_kw("RUN") {
            let pos = self.here();
            let name = self.name()?;
            self.expect_sym("(")?;
            let mut args = Vec::new();
            if !self.is_sym(")") {
                loop {
                    args.push(self.expr()?);
                    if !self.eat_sym(",") {
                        break;
                    }
                }
            }
            self.expect_sym(")")?;
            return Ok(Statement::Run { name, args, pos });
        }
        if self.is_kw("CREATE") && self.is_kw_at(1, "TRIGGER") {
            self.advance();
            self.advance();
            return self.create_trigger();
        }
        if self.is_kw("DROP") && self.is_kw_at(1, "TRIGGER") {
            self.advance();
            self.advance();
            return Ok(Statement::DropTrigger(self.name()?));
        }
        if self.is_kw("DROP") && self.is_kw_at(1, "QUERY") {
            self.advance();
            self.advance();
            return Ok(Statement::DropQuery(self.name()?));
        }
        if self.is_kw("CREATE") && self.is_kw_at(1, "USER") {
            self.advance();
            self.advance();
            let name = self.name()?;
            self.expect_kw("ROLE")?;
            return Ok(Statement::CreateUser { name, role: self.name()? });
        }
        if self.is_kw("CREATE") && self.is_kw_at(1, "ROLE") {
            self.advance();
            self.advance();
            return Ok(Statement::CreateRole(self.name()?));
        }
        if self.is_kw("GRANT") || self.is_kw("REVOKE") {
            let revoke = self.is_kw("REVOKE");
            self.advance();
            let access = if self.eat_kw("READ") {
                Access::Read
            } else if self.eat_kw("WRITE") {
                Access::Write
            } else if self.eat_kw("ALL") {
                Access::All
            } else {
                return self.expected("READ, WRITE or ALL");
            };
            self.expect_kw("ON")?;
            let target = if self.eat_sym("*") {
                Target::Everything
            } else {
                self.expect_sym(":")?;
                Target::Label(self.name()?)
            };
            self.expect_kw(if revoke { "FROM" } else { "TO" })?;
            return Ok(Statement::Grant { revoke, access, target, role: self.name()? });
        }
        if self.eat_kw("HELP") {
            let rest = self.src[self.here()..].trim().to_string();
            while !self.at_end() {
                self.advance();
            }
            return Ok(Statement::Help(rest));
        }
        if self.eat_kw("CHECK") {
            return Ok(Statement::Check);
        }
        if self.eat_kw("REPAIR") {
            return Ok(Statement::Repair);
        }
        if self.eat_kw("UNDO") {
            return Ok(Statement::Undo);
        }
        if self.eat_kw("REDO") {
            return Ok(Statement::Redo);
        }
        if self.eat_kw("HISTORY") {
            let n = match *self.peek() {
                Tok::Int(n) if n >= 0 => {
                    self.advance();
                    Some(n as usize)
                }
                _ => None,
            };
            return Ok(Statement::History(n));
        }
        if self.eat_kw("RENAME") {
            return Ok(Statement::Rename(self.rename()?));
        }
        if self.is_kw("CREATE") && self.is_kw_at(1, "GRAPH") {
            self.advance();
            self.advance();
            return Ok(Statement::CreateGraph(self.name()?));
        }
        if self.is_kw("DROP") && self.is_kw_at(1, "GRAPH") {
            self.advance();
            self.advance();
            return Ok(Statement::DropGraph(self.name()?));
        }
        if self.eat_kw("USE") {
            return Ok(Statement::UseGraph(self.name()?));
        }
        if self.eat_kw("COPY") {
            self.expect_kw("GRAPH")?;
            let from = self.name()?;
            self.expect_kw("TO")?;
            let to = self.name()?;
            return Ok(Statement::CopyGraph { from, to });
        }
        if self.eat_kw("CHECKPOINT") {
            return Ok(Statement::Checkpoint(self.name()?));
        }
        if self.eat_kw("RESTORE") {
            return Ok(Statement::Restore(self.name()?));
        }
        if self.eat_kw("DIFF") {
            return Ok(Statement::Diff(self.name()?));
        }
        if self.is_kw("DROP") && self.is_kw_at(1, "CHECKPOINT") {
            self.advance();
            self.advance();
            return Ok(Statement::DropCheckpoint(self.name()?));
        }
        if self.eat_kw("DUMP") {
            return Ok(Statement::Dump);
        }
        if self.eat_kw("BEGIN") {
            return Ok(Statement::Begin);
        }
        if self.eat_kw("COMMIT") {
            return Ok(Statement::Commit);
        }
        if self.eat_kw("ROLLBACK") {
            return Ok(Statement::Rollback);
        }
        if self.is_kw("CREATE")
            && (self.is_kw_at(1, "INDEX") || (self.is_kw_at(1, "TEXT") && self.is_kw_at(2, "INDEX")))
        {
            self.advance();
            let text = self.eat_kw("TEXT");
            self.advance();
            let (label, prop) = self.index_target()?;
            return Ok(Statement::CreateIndex { label, prop, text });
        }
        if self.is_kw("CREATE") && self.is_kw_at(1, "CONSTRAINT") {
            self.advance();
            self.advance();
            return Ok(Statement::CreateConstraint(self.constraint()?));
        }
        if self.is_kw("DROP") && self.is_kw_at(1, "CONSTRAINT") {
            self.advance();
            self.advance();
            return Ok(Statement::DropConstraint(self.constraint()?));
        }
        if self.eat_kw("DROP") {
            let text = self.eat_kw("TEXT");
            self.expect_kw("INDEX")?;
            let (label, prop) = self.index_target()?;
            return Ok(Statement::DropIndex { label, prop, text });
        }
        if self.eat_kw("SHOW") {
            let what = match self.peek() {
                Tok::Ident(w) => w.to_ascii_uppercase(),
                _ => return self.unexpected(),
            };
            let show = match what.as_str() {
                "INDEX" | "INDEXES" => Show::Indexes,
                "CONSTRAINT" | "CONSTRAINTS" => Show::Constraints,
                "LABELS" => Show::Labels,
                "TYPES" => Show::Types,
                "KEYS" => Show::Keys,
                "SCHEMA" => Show::Schema,
                "STATS" => Show::Stats,
                "QUERIES" => Show::Queries,
                "TRIGGERS" => Show::Triggers,
                "CHECKPOINTS" => Show::Checkpoints,
                "GRAPHS" => Show::Graphs,
                "USERS" => Show::Users,
                "ROLES" => Show::Roles,
                "GRANTS" => Show::Grants,
                _ => return self.unexpected(),
            };
            self.advance();
            return Ok(Statement::Show(show));
        }
        let (mut parts, all) = self.union_parts()?;
        if parts.len() == 1 {
            return Ok(Statement::Query(parts.pop().unwrap()));
        }
        Ok(Statement::Union { parts, all })
    }

    /// `query [UNION [ALL] query ...]`: the parts, and whether it is UNION ALL.
    fn union_parts(&mut self) -> Result<(Vec<Query>, bool)> {
        let mut parts = vec![self.query()?];
        let mut all = None;
        while self.is_kw("UNION") {
            let at = self.here();
            self.advance();
            let this_all = self.eat_kw("ALL");
            if all.is_some_and(|a| a != this_all) {
                return err_at!(at, "UNION and UNION ALL cannot be mixed");
            }
            all = Some(this_all);
            parts.push(self.query()?);
        }
        Ok((parts, all.unwrap_or(false)))
    }

    /// `ON (p:Label) ASSERT ...`: `p.prop IS UNIQUE`, `exists(p.prop)`,
    /// `p.prop IS NOT NULL`, `p.prop IS <TYPE>`, or any condition on `p`.
    fn constraint(&mut self) -> Result<Constraint> {
        self.expect_kw("ON")?;
        self.expect_sym("(")?;
        let var = self.name()?;
        self.expect_sym(":")?;
        let label = self.name()?;
        self.expect_sym(")")?;
        self.expect_kw("ASSERT")?;
        let prop_of = |p: &mut Self| -> Result<String> {
            let at = p.here();
            let v = p.name()?;
            if v != var {
                return err_at!(at, "variable {} is not defined", v);
            }
            p.expect_sym(".")?;
            p.name()
        };
        if self.is_kw("EXISTS") && matches!(self.peek_at(1), Tok::Sym("(")) {
            self.advance();
            self.advance();
            let prop = prop_of(self)?;
            self.expect_sym(")")?;
            return Ok(Constraint { label, prop, kind: ConstraintKind::Exists });
        }
        let simple = matches!(self.peek(), Tok::Ident(_) | Tok::Quoted(_))
            && matches!(self.peek_at(1), Tok::Sym("."))
            && matches!(self.peek_at(2), Tok::Ident(_) | Tok::Quoted(_))
            && self.is_kw_at(3, "IS");
        if simple {
            let prop = prop_of(self)?;
            self.expect_kw("IS")?;
            if self.eat_kw("NOT") {
                self.expect_kw("NULL")?;
                return Ok(Constraint { label, prop, kind: ConstraintKind::Exists });
            }
            if self.eat_kw("UNIQUE") {
                return Ok(Constraint { label, prop, kind: ConstraintKind::Unique });
            }
            let at = self.here();
            let word = self.name()?;
            return match PropType::parse(&word) {
                Some(t) => Ok(Constraint { label, prop, kind: ConstraintKind::Type(t) }),
                None => err_at!(at, "unknown property type {}", word),
            };
        }
        let (expr, text) = self.expr_with_text()?;
        let mut prop = None;
        expr.walk(&mut |e| {
            if prop.is_none()
                && let Expr::Prop(base, key) = e
                && matches!(&**base, Expr::Var(v, _) if *v == var)
            {
                prop = Some(key.clone());
            }
        });
        let Some(prop) = prop else {
            return err!("a constraint must use a property of {}", var);
        };
        let check = Check { var, text, expr: std::rc::Rc::new(expr) };
        Ok(Constraint { label, prop, kind: ConstraintKind::Check(check) })
    }

    /// After `CREATE TRIGGER`: `name ON event (var:Label)[.prop] DO clauses`.
    fn create_trigger(&mut self) -> Result<Statement> {
        let name = self.name()?;
        self.expect_kw("ON")?;
        let event = if self.eat_kw("CREATE") {
            TriggerEvent::Create
        } else if self.eat_kw("DELETE") {
            TriggerEvent::Delete
        } else if self.eat_kw("SET") {
            TriggerEvent::Set
        } else {
            return self.expected("CREATE, DELETE or SET");
        };
        self.expect_sym("(")?;
        let var = self.name()?;
        self.expect_sym(":")?;
        let label = self.name()?;
        self.expect_sym(")")?;
        let prop = if event == TriggerEvent::Set {
            self.expect_sym(".")?;
            Some(self.name()?)
        } else {
            None
        };
        self.expect_kw("DO")?;
        let text = self.src[self.here()..].trim().trim_end_matches(';').trim_end().to_string();
        let action = std::rc::Rc::new(self.query()?);
        Ok(Statement::CreateTrigger(Trigger { name, event, var, label, prop, text, action }))
    }

    /// After RENAME: `LABEL a TO b`, `TYPE a TO b`, `KEY :L(a) TO b` or
    /// `KEY [:T](a) TO b`.
    fn rename(&mut self) -> Result<Rename> {
        if self.eat_kw("LABEL") {
            let old = self.name()?;
            self.expect_kw("TO")?;
            return Ok(Rename::Label { old, new: self.name()? });
        }
        if self.eat_kw("TYPE") {
            let old = self.name()?;
            self.expect_kw("TO")?;
            return Ok(Rename::Type { old, new: self.name()? });
        }
        self.expect_kw("KEY")?;
        let is_type = self.eat_sym("[");
        self.expect_sym(":")?;
        let owner = self.name()?;
        if is_type {
            self.expect_sym("]")?;
        }
        self.expect_sym("(")?;
        let old = self.name()?;
        self.expect_sym(")")?;
        self.expect_kw("TO")?;
        Ok(Rename::Key { owner, is_type, old, new: self.name()? })
    }

    /// `ON :Label(prop)`
    fn index_target(&mut self) -> Result<(String, String)> {
        self.expect_kw("ON")?;
        self.expect_sym(":")?;
        let label = self.name()?;
        self.expect_sym("(")?;
        let prop = self.name()?;
        self.expect_sym(")")?;
        Ok((label, prop))
    }

    fn query(&mut self) -> Result<Query> {
        let mut clauses = Vec::new();
        let mut texts = Vec::new();
        loop {
            let start = self.here();
            let before = clauses.len();
            self.where_start = None;
            self.clause(&mut clauses)?;
            if clauses.len() == before {
                break;
            }
            let end = self.last_end();
            let (text, where_) = match self.where_start.take() {
                Some(w) => (self.src[start..w].trim_end().to_string(), Some(self.src[w..end].to_string())),
                None => (self.src[start..end].to_string(), None),
            };
            texts.push(ClauseText { text, where_ });
        }
        if clauses.is_empty() {
            return self.unexpected();
        }
        Ok(Query { clauses, texts })
    }

    /// Parses one clause onto `clauses`, or nothing if none starts here.
    fn clause(&mut self, clauses: &mut Vec<Clause>) -> Result<()> {
        if self.eat_kw("FROM") {
            let at = self.here();
            let graph = self.name()?;
            let optional = self.eat_kw("OPTIONAL");
            self.expect_kw("MATCH")?;
            let mut m = self.match_rest(optional)?;
            m.from = Some((graph, at));
            clauses.push(Clause::Match(m));
            return Ok(());
        }
        {
            if self.eat_kw("MATCH") {
                clauses.push(Clause::Match(self.match_rest(false)?));
            } else if self.is_kw("OPTIONAL") && self.is_kw_at(1, "MATCH") {
                self.advance();
                self.advance();
                clauses.push(Clause::Match(self.match_rest(true)?));
            } else if self.eat_kw("CREATE") {
                clauses.push(Clause::Create(self.pattern_list()?));
            } else if self.eat_kw("SET") {
                clauses.push(Clause::Set(self.set_items()?));
            } else if self.eat_kw("REMOVE") {
                clauses.push(Clause::Remove(self.remove_items()?));
            } else if self.is_kw("DELETE") || (self.is_kw("DETACH") && self.is_kw_at(1, "DELETE")) {
                let detach = self.eat_kw("DETACH");
                self.advance();
                let mut exprs = vec![(self.expr()?, self.last_start())];
                while self.eat_sym(",") {
                    exprs.push((self.expr()?, self.last_start()));
                }
                clauses.push(Clause::Delete { detach, exprs });
            } else if self.is_kw("LOAD") && self.is_kw_at(1, "CSV") {
                self.advance();
                self.advance();
                let headers = if self.eat_kw("WITH") {
                    self.expect_kw("HEADERS")?;
                    true
                } else {
                    false
                };
                self.expect_kw("AS")?;
                let var = self.name()?;
                clauses.push(Clause::LoadCsv { headers, var });
            } else if self.eat_kw("FOREACH") {
                self.expect_sym("(")?;
                let var = self.name()?;
                self.expect_kw("IN")?;
                let list = self.expr()?;
                self.expect_sym("|")?;
                let inner = self.query()?;
                self.expect_sym(")")?;
                clauses.push(Clause::Foreach { var, list, clauses: inner.clauses });
            } else if self.is_kw("CALL") && matches!(self.peek_at(1), Tok::Sym("{")) {
                let pos = self.here();
                self.advance();
                self.advance();
                let (parts, all) = self.union_parts()?;
                self.expect_sym("}")?;
                clauses.push(Clause::Subquery { parts, all, pos });
            } else if self.eat_kw("CALL") {
                clauses.push(Clause::Call(self.call_clause()?));
            } else if self.eat_kw("UNWIND") {
                let expr = self.expr()?;
                self.expect_kw("AS")?;
                let var = self.name()?;
                clauses.push(Clause::Unwind { expr, var });
            } else if self.eat_kw("MERGE") {
                let pattern = self.pattern()?;
                let mut m = Merge { pattern, on_create: Vec::new(), on_match: Vec::new() };
                while self.is_kw("ON") {
                    self.advance();
                    let create = if self.eat_kw("CREATE") {
                        true
                    } else {
                        self.expect_kw("MATCH")?;
                        false
                    };
                    self.expect_kw("SET")?;
                    let items = self.set_items()?;
                    if create { m.on_create.extend(items) } else { m.on_match.extend(items) }
                }
                clauses.push(Clause::Merge(m));
            } else if self.eat_kw("WITH") {
                let proj = self.projection()?;
                let where_ = self.opt_where()?;
                clauses.push(Clause::With { proj, where_ });
            } else if self.eat_kw("RETURN") {
                clauses.push(Clause::Return(self.projection()?));
            }
        }
        Ok(())
    }

    /// `WHERE cond`, if present, noting where it starts.
    fn opt_where(&mut self) -> Result<Option<Expr>> {
        if !self.is_kw("WHERE") {
            return Ok(None);
        }
        self.where_start = Some(self.here());
        self.advance();
        Ok(Some(self.expr()?))
    }

    fn match_rest(&mut self, optional: bool) -> Result<Match> {
        let patterns = self.pattern_list()?;
        let where_ = self.opt_where()?;
        Ok(Match { optional, patterns, where_, from: None })
    }

    fn set_items(&mut self) -> Result<Vec<SetItem>> {
        let mut items = Vec::new();
        loop {
            items.push(self.set_item()?);
            if !self.eat_sym(",") {
                break;
            }
        }
        Ok(items)
    }

    fn set_item(&mut self) -> Result<SetItem> {
        let pos = self.here();
        if matches!(self.peek(), Tok::Ident(_) | Tok::Quoted(_)) {
            match self.peek_at(1) {
                Tok::Sym(":") => {
                    let var = self.name()?;
                    return Ok(SetItem::Labels { var, labels: self.labels()?, pos });
                }
                Tok::Sym("=") => {
                    let var = self.name()?;
                    self.advance();
                    return Ok(SetItem::Replace { var, value: self.expr()?, pos });
                }
                Tok::Sym("+=") => {
                    let var = self.name()?;
                    self.advance();
                    return Ok(SetItem::Merge { var, value: self.expr()?, pos });
                }
                _ => {}
            }
        }
        let (target, key) = self.property_target()?;
        self.expect_sym("=")?;
        Ok(SetItem::Prop { target, key, value: self.expr()?, pos })
    }

    /// `expr.key`, the target of a property assignment or removal.
    fn property_target(&mut self) -> Result<(Expr, String)> {
        let at = self.here();
        match self.postfix()? {
            Expr::Prop(base, key) => Ok((*base, key)),
            _ => err_at!(at, "expected a property"),
        }
    }

    fn labels(&mut self) -> Result<Vec<String>> {
        let mut labels = Vec::new();
        while self.eat_sym(":") {
            labels.push(self.name()?);
        }
        Ok(labels)
    }

    fn remove_items(&mut self) -> Result<Vec<RemoveItem>> {
        let mut items = Vec::new();
        loop {
            let pos = self.here();
            if matches!(self.peek(), Tok::Ident(_) | Tok::Quoted(_)) && matches!(self.peek_at(1), Tok::Sym(":")) {
                let var = self.name()?;
                items.push(RemoveItem::Labels { var, labels: self.labels()?, pos });
            } else {
                let (target, key) = self.property_target()?;
                items.push(RemoveItem::Prop { target, key, pos });
            }
            if !self.eat_sym(",") {
                break;
            }
        }
        Ok(items)
    }

    fn call_clause(&mut self) -> Result<Call> {
        let pos = self.here();
        let mut name = self.name()?;
        while self.eat_sym(".") {
            name.push('.');
            name.push_str(&self.name()?);
        }
        self.expect_sym("(")?;
        let mut args = Vec::new();
        if !self.is_sym(")") {
            loop {
                args.push(self.expr()?);
                if !self.eat_sym(",") {
                    break;
                }
            }
        }
        self.expect_sym(")")?;
        let mut yields = None;
        let mut where_ = None;
        if self.eat_kw("YIELD") {
            let mut items = Vec::new();
            loop {
                let col = self.name()?;
                let var = if self.eat_kw("AS") { self.name()? } else { col.clone() };
                items.push((col, var));
                if !self.eat_sym(",") {
                    break;
                }
            }
            yields = Some(items);
            if self.eat_kw("WHERE") {
                where_ = Some(self.expr()?);
            }
        }
        Ok(Call { name, pos, args, yields, where_ })
    }

    // ---- patterns ------------------------------------------------------

    fn pattern_list(&mut self) -> Result<Vec<Pattern>> {
        let mut v = vec![self.pattern()?];
        while self.eat_sym(",") {
            v.push(self.pattern()?);
        }
        Ok(v)
    }

    fn pattern(&mut self) -> Result<Pattern> {
        let pos = self.here();
        let mut var = None;
        if matches!(self.peek(), Tok::Ident(_) | Tok::Quoted(_)) && matches!(self.peek_at(1), Tok::Sym("=")) {
            var = Some(self.name()?);
            self.advance();
        }
        if let Tok::Ident(w) = self.peek().clone()
            && matches!(self.peek_at(1), Tok::Sym("("))
        {
            let at = self.here();
            let kind = if w.eq_ignore_ascii_case("shortestPath") {
                Shortest::One
            } else if w.eq_ignore_ascii_case("allShortestPaths") {
                Shortest::All
            } else {
                return self.unexpected();
            };
            self.advance();
            self.advance();
            let p = self.pattern_body(pos, var, Some(kind))?;
            self.expect_sym(")")?;
            if p.steps.len() != 1 || p.steps[0].0.length.is_none() {
                return err_at!(at, "{} needs a single variable-length relationship between two nodes", w);
            }
            return Ok(p);
        }
        self.pattern_body(pos, var, None)
    }

    fn pattern_body(&mut self, pos: usize, var: Option<String>, shortest: Option<Shortest>) -> Result<Pattern> {
        let start = self.node_pattern()?;
        let mut steps = Vec::new();
        while self.is_sym("-") || (self.is_sym("<") && matches!(self.peek_at(1), Tok::Sym("-"))) {
            let rel = self.rel_pattern()?;
            let node = self.node_pattern()?;
            steps.push((rel, node));
        }
        Ok(Pattern { pos, var, shortest, start, steps })
    }

    fn node_pattern(&mut self) -> Result<NodePat> {
        let pos = self.here();
        self.expect_sym("(")?;
        let mut n = NodePat { pos, ..Default::default() };
        if matches!(self.peek(), Tok::Ident(_) | Tok::Quoted(_)) {
            n.var = Some(self.name()?);
        }
        while self.eat_sym(":") {
            n.labels.push(self.name()?);
        }
        if self.is_sym("{") || matches!(self.peek(), Tok::Param(_)) {
            n.props = Some(self.props()?);
        }
        self.expect_sym(")")?;
        Ok(n)
    }

    fn props(&mut self) -> Result<Expr> {
        if let Tok::Param(p) = self.peek().clone() {
            let at = self.here();
            self.advance();
            return Ok(Expr::Param(p, at));
        }
        Ok(Expr::Map(self.map_literal()?))
    }

    fn rel_pattern(&mut self) -> Result<RelPat> {
        let pos = self.here();
        let left = self.eat_sym("<");
        self.expect_sym("-")?;
        let mut rel = RelPat { pos, var: None, types: Vec::new(), props: None, dir: Direction::Both, length: None };
        if self.eat_sym("[") {
            if matches!(self.peek(), Tok::Ident(_) | Tok::Quoted(_)) {
                rel.var = Some(self.name()?);
            }
            if self.eat_sym(":") {
                rel.types.push(self.name()?);
                while self.eat_sym("|") {
                    self.eat_sym(":");
                    rel.types.push(self.name()?);
                }
            }
            if self.eat_sym("*") {
                rel.length = Some(self.range()?);
            }
            if self.is_sym("{") || matches!(self.peek(), Tok::Param(_)) {
                rel.props = Some(self.props()?);
            }
            self.expect_sym("]")?;
        }
        self.expect_sym("-")?;
        let right = self.eat_sym(">");
        rel.dir = match (left, right) {
            (true, false) => Direction::In,
            (false, true) => Direction::Out,
            (false, false) => Direction::Both,
            (true, true) => return err_at!(rel.pos, "a relationship cannot point both ways"),
        };
        Ok(rel)
    }

    /// The `min..max` after `*` in a variable-length relationship.
    fn range(&mut self) -> Result<(Option<u64>, Option<u64>)> {
        let int = |p: &mut Self| -> Result<Option<u64>> {
            if let Tok::Int(n) = *p.peek() {
                p.advance();
                if n < 0 {
                    return err_at!(p.here(), "negative length");
                }
                Ok(Some(n as u64))
            } else {
                Ok(None)
            }
        };
        let min = int(self)?;
        if self.eat_sym("..") {
            let max = int(self)?;
            Ok((min, max))
        } else if min.is_some() {
            Ok((min, min))
        } else {
            Ok((None, None))
        }
    }

    /// The body of RETURN (and WITH): items, then ORDER BY, SKIP, LIMIT.
    fn projection(&mut self) -> Result<Projection> {
        let distinct = self.eat_kw("DISTINCT");
        let mut items = Vec::new();
        let star = self.eat_sym("*");
        if !star || self.eat_sym(",") {
            loop {
                let pos = self.here();
                let (expr, text) = self.expr_with_text()?;
                let name = if self.eat_kw("AS") { self.name()? } else { text.clone() };
                items.push(ProjItem { expr, name, text, pos });
                if !self.eat_sym(",") {
                    break;
                }
            }
        }
        let mut order = Vec::new();
        if self.is_kw("ORDER") {
            self.advance();
            self.expect_kw("BY")?;
            order = self.sort_items()?;
        }
        let skip = if self.eat_kw("SKIP") { Some((self.expr()?, self.last_start())) } else { None };
        let limit = if self.eat_kw("LIMIT") { Some((self.expr()?, self.last_start())) } else { None };
        Ok(Projection { distinct, star, items, order, skip, limit })
    }

    /// `expr [ASC|DESC], ...` after ORDER BY.
    fn sort_items(&mut self) -> Result<Vec<SortItem>> {
        let mut order = Vec::new();
        loop {
            let (expr, text) = self.expr_with_text()?;
            let descending = if self.eat_kw("DESC") || self.eat_kw("DESCENDING") {
                true
            } else {
                let _ = self.eat_kw("ASC") || self.eat_kw("ASCENDING");
                false
            };
            order.push(SortItem { expr, text, descending });
            if !self.eat_sym(",") {
                break;
            }
        }
        Ok(order)
    }

    /// An expression together with its source text.
    fn expr_with_text(&mut self) -> Result<(Expr, String)> {
        let start = self.here();
        let expr = self.expr()?;
        Ok((expr, self.src[start..self.last_end()].to_string()))
    }

    // ---- expressions ---------------------------------------------------

    pub fn expr(&mut self) -> Result<Expr> {
        let start = self.here();
        let e = self.or_expr()?;
        self.expr_start = start;
        Ok(e)
    }

    fn or_expr(&mut self) -> Result<Expr> {
        let mut l = self.xor_expr()?;
        while self.is_kw("OR") {
            let at = self.here();
            self.advance();
            let r = self.xor_expr()?;
            l = Expr::Binary(BinOp::Or, Box::new(l), Box::new(r), at);
        }
        Ok(l)
    }

    fn xor_expr(&mut self) -> Result<Expr> {
        let mut l = self.and_expr()?;
        while self.is_kw("XOR") {
            let at = self.here();
            self.advance();
            let r = self.and_expr()?;
            l = Expr::Binary(BinOp::Xor, Box::new(l), Box::new(r), at);
        }
        Ok(l)
    }

    fn and_expr(&mut self) -> Result<Expr> {
        let mut l = self.not_expr()?;
        while self.is_kw("AND") {
            let at = self.here();
            self.advance();
            let r = self.not_expr()?;
            l = Expr::Binary(BinOp::And, Box::new(l), Box::new(r), at);
        }
        Ok(l)
    }

    fn not_expr(&mut self) -> Result<Expr> {
        if self.is_kw("NOT") {
            let at = self.here();
            self.advance();
            let e = self.not_expr()?;
            return Ok(Expr::Unary(UnOp::Not, Box::new(e), at));
        }
        self.comparison()
    }

    fn comparison_op(&self) -> Option<BinOp> {
        match self.peek() {
            Tok::Sym("=") => Some(BinOp::Eq),
            Tok::Sym("<>") | Tok::Sym("!=") => Some(BinOp::Ne),
            Tok::Sym("<") => Some(BinOp::Lt),
            Tok::Sym("<=") => Some(BinOp::Le),
            Tok::Sym(">") => Some(BinOp::Gt),
            Tok::Sym(">=") => Some(BinOp::Ge),
            _ => None,
        }
    }

    /// Comparisons chain: `a < b < c` means `a < b AND b < c`.
    fn comparison(&mut self) -> Result<Expr> {
        let first = self.predicate()?;
        let Some(op) = self.comparison_op() else { return Ok(first) };
        let at = self.here();
        self.advance();
        let mut right = self.predicate()?;
        let mut result = Expr::Binary(op, Box::new(first), Box::new(right.clone()), at);
        while let Some(op) = self.comparison_op() {
            let at = self.here();
            self.advance();
            let next = self.predicate()?;
            let cmp = Expr::Binary(op, Box::new(right), Box::new(next.clone()), at);
            result = Expr::Binary(BinOp::And, Box::new(result), Box::new(cmp), at);
            right = next;
        }
        Ok(result)
    }

    /// String, list and null predicates: `STARTS WITH`, `IN`, `IS NULL`...
    fn predicate(&mut self) -> Result<Expr> {
        let mut e = self.add_sub()?;
        loop {
            let at = self.here();
            let op = if self.is_kw("STARTS") && self.is_kw_at(1, "WITH") {
                self.advance();
                BinOp::StartsWith
            } else if self.is_kw("ENDS") && self.is_kw_at(1, "WITH") {
                self.advance();
                BinOp::EndsWith
            } else if self.is_kw("CONTAINS") {
                BinOp::Contains
            } else if self.is_kw("IN") {
                BinOp::In
            } else if self.is_kw("IS") {
                self.advance();
                let negated = self.eat_kw("NOT");
                self.expect_kw("NULL")?;
                e = Expr::IsNull(Box::new(e), negated);
                continue;
            } else {
                break;
            };
            self.advance();
            let r = self.add_sub()?;
            e = Expr::Binary(op, Box::new(e), Box::new(r), at);
        }
        Ok(e)
    }

    fn add_sub(&mut self) -> Result<Expr> {
        let mut l = self.mul_div()?;
        loop {
            let op = match self.peek() {
                Tok::Sym("+") => BinOp::Add,
                Tok::Sym("-") => BinOp::Sub,
                _ => break,
            };
            let at = self.here();
            self.advance();
            let r = self.mul_div()?;
            l = Expr::Binary(op, Box::new(l), Box::new(r), at);
        }
        Ok(l)
    }

    fn mul_div(&mut self) -> Result<Expr> {
        let mut l = self.power()?;
        loop {
            let op = match self.peek() {
                Tok::Sym("*") => BinOp::Mul,
                Tok::Sym("/") => BinOp::Div,
                Tok::Sym("%") => BinOp::Mod,
                _ => break,
            };
            let at = self.here();
            self.advance();
            let r = self.power()?;
            l = Expr::Binary(op, Box::new(l), Box::new(r), at);
        }
        Ok(l)
    }

    fn power(&mut self) -> Result<Expr> {
        let mut l = self.unary()?;
        while self.is_sym("^") {
            let at = self.here();
            self.advance();
            let r = self.unary()?;
            l = Expr::Binary(BinOp::Pow, Box::new(l), Box::new(r), at);
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<Expr> {
        let at = self.here();
        if self.eat_sym("-") {
            // Fold negative literals so that the most negative integer works.
            if let Tok::Int(n) = *self.peek()
                && !matches!(self.peek_at(1), Tok::Sym("^") | Tok::Sym(".") | Tok::Sym("["))
            {
                self.advance();
                return Ok(Expr::Lit(Value::Int(-n)));
            }
            let e = self.unary()?;
            return Ok(Expr::Unary(UnOp::Neg, Box::new(e), at));
        }
        if self.eat_sym("+") {
            let e = self.unary()?;
            return Ok(Expr::Unary(UnOp::Plus, Box::new(e), at));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut e = self.atom()?;
        if matches!(e, Expr::Var(..)) && self.is_sym("{") {
            e = Expr::MapProjection { base: Box::new(e), items: self.map_projection_items()? };
        }
        loop {
            if self.is_sym(".") {
                self.advance();
                let key = self.name()?;
                e = Expr::Prop(Box::new(e), key);
            } else if self.eat_sym("[") {
                if self.eat_sym("..") {
                    let to = if self.is_sym("]") { None } else { Some(Box::new(self.expr()?)) };
                    self.expect_sym("]")?;
                    e = Expr::Slice(Box::new(e), None, to);
                    continue;
                }
                let first = self.expr()?;
                if self.eat_sym("..") {
                    let to = if self.is_sym("]") { None } else { Some(Box::new(self.expr()?)) };
                    self.expect_sym("]")?;
                    e = Expr::Slice(Box::new(e), Some(Box::new(first)), to);
                } else {
                    self.expect_sym("]")?;
                    e = Expr::Index(Box::new(e), Box::new(first));
                }
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn atom(&mut self) -> Result<Expr> {
        let at = self.here();
        match self.peek().clone() {
            Tok::Int(n) => {
                self.advance();
                Ok(Expr::Lit(Value::Int(n)))
            }
            Tok::Float(f) => {
                self.advance();
                Ok(Expr::Lit(Value::Float(f)))
            }
            Tok::Str(s) => {
                self.advance();
                Ok(Expr::Lit(Value::Str(s)))
            }
            Tok::Param(p) => {
                self.advance();
                Ok(Expr::Param(p, at))
            }
            Tok::Sym("(") => {
                if let Some(p) = self.try_relationship_pattern() {
                    return Ok(Expr::PatternPred(Box::new(p)));
                }
                self.advance();
                let e = self.expr()?;
                self.expect_sym(")")?;
                Ok(e)
            }
            Tok::Sym("[") => {
                self.advance();
                if matches!(self.peek(), Tok::Ident(_) | Tok::Quoted(_)) && self.is_kw_at(1, "IN") {
                    return self.list_comprehension();
                }
                if let Some(e) = self.try_pattern_comprehension()? {
                    return Ok(e);
                }
                let mut items = Vec::new();
                if !self.is_sym("]") {
                    loop {
                        items.push(self.expr()?);
                        if !self.eat_sym(",") {
                            break;
                        }
                    }
                }
                self.expect_sym("]")?;
                Ok(Expr::List(items))
            }
            Tok::Sym("{") => Ok(Expr::Map(self.map_literal()?)),
            Tok::Ident(w) => {
                let upper = w.to_ascii_uppercase();
                match upper.as_str() {
                    "TRUE" => {
                        self.advance();
                        Ok(Expr::Lit(Value::Bool(true)))
                    }
                    "FALSE" => {
                        self.advance();
                        Ok(Expr::Lit(Value::Bool(false)))
                    }
                    "NULL" => {
                        self.advance();
                        Ok(Expr::Lit(Value::Null))
                    }
                    "CASE" => self.case(),
                    "ALL" | "ANY" | "NONE" | "SINGLE"
                        if matches!(self.peek_at(1), Tok::Sym("("))
                            && matches!(self.peek_at(2), Tok::Ident(_) | Tok::Quoted(_))
                            && self.is_kw_at(3, "IN") =>
                    {
                        let kind = match upper.as_str() {
                            "ALL" => Quantifier::All,
                            "ANY" => Quantifier::Any,
                            "NONE" => Quantifier::None,
                            _ => Quantifier::Single,
                        };
                        self.advance();
                        self.advance();
                        let var = self.name()?;
                        self.expect_kw("IN")?;
                        let list = Box::new(self.expr()?);
                        self.expect_kw("WHERE")?;
                        let cond = Box::new(self.expr()?);
                        self.expect_sym(")")?;
                        Ok(Expr::Quantifier { kind, var, list, cond, pos: at })
                    }
                    "REDUCE"
                        if matches!(self.peek_at(1), Tok::Sym("("))
                            && matches!(self.peek_at(2), Tok::Ident(_) | Tok::Quoted(_))
                            && matches!(self.peek_at(3), Tok::Sym("=")) =>
                    {
                        self.advance();
                        self.advance();
                        let acc = self.name()?;
                        self.expect_sym("=")?;
                        let init = Box::new(self.expr()?);
                        self.expect_sym(",")?;
                        let var = self.name()?;
                        self.expect_kw("IN")?;
                        let list = Box::new(self.expr()?);
                        self.expect_sym("|")?;
                        let expr = Box::new(self.expr()?);
                        self.expect_sym(")")?;
                        Ok(Expr::Reduce { acc, init, var, list, expr, pos: at })
                    }
                    "EXISTS" if matches!(self.peek_at(1), Tok::Sym("(")) => {
                        self.advance();
                        self.advance();
                        let e = match self.try_relationship_pattern() {
                            Some(p) => Expr::PatternPred(Box::new(p)),
                            None => Expr::IsNull(Box::new(self.expr()?), true),
                        };
                        self.expect_sym(")")?;
                        Ok(e)
                    }
                    _ if matches!(self.peek_at(1), Tok::Sym("(")) => self.call(),
                    _ if matches!(self.peek_at(1), Tok::Sym("."))
                        && matches!(self.peek_at(2), Tok::Ident(_))
                        && matches!(self.peek_at(3), Tok::Sym("("))
                        && crate::functions::exists(&self.dotted_name_at(0)) =>
                    {
                        self.call()
                    }
                    _ => {
                        self.advance();
                        Ok(Expr::Var(w, at))
                    }
                }
            }
            Tok::Quoted(w) => {
                self.advance();
                Ok(Expr::Var(w, at))
            }
            _ => self.expected("an expression"),
        }
    }

    fn case(&mut self) -> Result<Expr> {
        self.expect_kw("CASE")?;
        let subject = if self.is_kw("WHEN") { None } else { Some(Box::new(self.expr()?)) };
        let mut branches = Vec::new();
        while self.eat_kw("WHEN") {
            let w = self.expr()?;
            self.expect_kw("THEN")?;
            let t = self.expr()?;
            branches.push((w, t));
        }
        if branches.is_empty() {
            return self.unexpected();
        }
        let otherwise = if self.eat_kw("ELSE") { Some(Box::new(self.expr()?)) } else { None };
        self.expect_kw("END")?;
        Ok(Expr::Case { subject, branches, otherwise })
    }

    /// Parses a pattern with at least one relationship if one starts here;
    /// otherwise leaves the position unchanged.
    fn try_relationship_pattern(&mut self) -> Option<Pattern> {
        let save = self.pos;
        match self.pattern() {
            Ok(p) if !p.steps.is_empty() => Some(p),
            _ => {
                self.pos = save;
                None
            }
        }
    }

    /// After `[`: `(a)-->(b) [WHERE cond] | expr]`, if that is what follows.
    fn try_pattern_comprehension(&mut self) -> Result<Option<Expr>> {
        let starts_pattern = self.is_sym("(")
            || (matches!(self.peek(), Tok::Ident(_) | Tok::Quoted(_)) && matches!(self.peek_at(1), Tok::Sym("=")));
        if !starts_pattern {
            return Ok(None);
        }
        let save = self.pos;
        let Some(pattern) = self.try_relationship_pattern() else { return Ok(None) };
        if !self.is_kw("WHERE") && !self.is_sym("|") {
            self.pos = save;
            return Ok(None);
        }
        let cond = if self.eat_kw("WHERE") { Some(Box::new(self.expr()?)) } else { None };
        self.expect_sym("|")?;
        let map = Box::new(self.expr()?);
        self.expect_sym("]")?;
        Ok(Some(Expr::PatternComp { pattern: Box::new(pattern), cond, map }))
    }

    /// The rest of `[x IN list WHERE cond | expr]`, after the `[`.
    fn list_comprehension(&mut self) -> Result<Expr> {
        let var = self.name()?;
        self.expect_kw("IN")?;
        let list = Box::new(self.expr()?);
        let cond = if self.eat_kw("WHERE") { Some(Box::new(self.expr()?)) } else { None };
        let map = if self.eat_sym("|") { Some(Box::new(self.expr()?)) } else { None };
        self.expect_sym("]")?;
        Ok(Expr::ListComp { var, list, cond, map })
    }

    /// `a.b` from the identifiers at offsets n and n + 2.
    fn dotted_name_at(&self, n: usize) -> String {
        match (self.peek_at(n), self.peek_at(n + 2)) {
            (Tok::Ident(a), Tok::Ident(b)) => format!("{}.{}", a, b),
            _ => String::new(),
        }
    }

    fn call(&mut self) -> Result<Expr> {
        let pos = self.here();
        let mut name = self.name()?;
        if self.eat_sym(".") {
            name.push('.');
            name.push_str(&self.name()?);
        }
        let name = name.to_ascii_lowercase();
        self.expect_sym("(")?;
        if name == "count" && self.is_sym("*") && matches!(self.peek_at(1), Tok::Sym(")")) {
            self.advance();
            self.advance();
            let filter = self.agg_filter()?;
            return Ok(Expr::CountStar(pos, filter));
        }
        let distinct = self.eat_kw("DISTINCT");
        let mut args = Vec::new();
        if !self.is_sym(")") {
            loop {
                args.push(self.expr()?);
                if !self.eat_sym(",") {
                    break;
                }
            }
        }
        let mut order = Vec::new();
        if self.is_kw("ORDER") {
            self.advance();
            self.expect_kw("BY")?;
            order = self.sort_items()?;
        }
        self.expect_sym(")")?;
        let filter = self.agg_filter()?;
        Ok(Expr::Call { name, distinct, args, pos, order, filter })
    }

    /// `FILTER (WHERE cond)` after an aggregate.
    fn agg_filter(&mut self) -> Result<Option<Box<Expr>>> {
        if !(self.is_kw("FILTER") && matches!(self.peek_at(1), Tok::Sym("("))) {
            return Ok(None);
        }
        self.advance();
        self.advance();
        self.expect_kw("WHERE")?;
        let cond = self.expr()?;
        self.expect_sym(")")?;
        Ok(Some(Box::new(cond)))
    }

    /// `{.key, key: expr, var, .*}` after a variable.
    fn map_projection_items(&mut self) -> Result<Vec<MapProjItem>> {
        self.expect_sym("{")?;
        let mut items = Vec::new();
        if !self.is_sym("}") {
            loop {
                if self.eat_sym(".") {
                    if self.eat_sym("*") {
                        items.push(MapProjItem::AllProps);
                    } else {
                        items.push(MapProjItem::Prop(self.name()?));
                    }
                } else if matches!(self.peek_at(1), Tok::Sym(":")) {
                    let key = self.name()?;
                    self.expect_sym(":")?;
                    items.push(MapProjItem::Entry(key, self.expr()?));
                } else {
                    let at = self.here();
                    let v = self.name()?;
                    items.push(MapProjItem::Entry(v.clone(), Expr::Var(v, at)));
                }
                if !self.eat_sym(",") {
                    break;
                }
            }
        }
        self.expect_sym("}")?;
        Ok(items)
    }

    pub fn map_literal(&mut self) -> Result<Vec<(String, Expr)>> {
        self.expect_sym("{")?;
        let mut entries = Vec::new();
        if !self.is_sym("}") {
            loop {
                let key = self.name()?;
                self.expect_sym(":")?;
                let value = self.expr()?;
                entries.push((key, value));
                if !self.eat_sym(",") {
                    break;
                }
            }
        }
        self.expect_sym("}")?;
        Ok(entries)
    }
}
