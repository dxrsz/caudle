//! The syntax tree produced by the parser.

use crate::schema::Constraint;
use crate::value::Value;

/// What RENAME renames.
#[derive(Debug, Clone)]
pub enum Rename {
    Label {
        old: String,
        new: String,
    },
    Type {
        old: String,
        new: String,
    },
    /// A property of nodes with label `owner`, or of relationships of type
    /// `owner` when `is_type`.
    Key {
        owner: String,
        is_type: bool,
        old: String,
        new: String,
    },
}

/// How a statement's table is printed (`| csv` and so on at the end).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Table,
    Csv,
    Json,
    Count,
}

#[derive(Debug, Clone)]
pub enum Statement {
    Query(Query),
    /// `query UNION [ALL] query ...`
    Union {
        parts: Vec<Query>,
        all: bool,
    },
    /// `CREATE [TEXT] INDEX ON :Label(prop)`
    CreateIndex {
        label: String,
        prop: String,
        text: bool,
    },
    DropIndex {
        label: String,
        prop: String,
        text: bool,
    },
    CreateConstraint(Constraint),
    DropConstraint(Constraint),
    /// `DEFINE name(params) AS query`
    Define {
        name: String,
        params: Vec<String>,
        text: String,
        query: Query,
    },
    /// `RUN name(args)`; `pos` is where the name is.
    Run {
        name: String,
        args: Vec<Expr>,
        pos: usize,
    },
    /// `DROP QUERY name`
    DropQuery(String),
    /// `CREATE TRIGGER name ON event (var:Label)[.prop] DO clauses`
    CreateTrigger(crate::triggers::Trigger),
    DropTrigger(String),
    Rename(Rename),
    CreateUser {
        name: String,
        role: String,
    },
    CreateRole(String),
    /// `GRANT` (or, if `revoke`, `REVOKE`) access on a target to a role.
    Grant {
        revoke: bool,
        access: crate::security::Access,
        target: crate::security::Target,
        role: String,
    },
    /// `:login name`
    Login(String),
    /// `:limit name value`; `None` for `off` (and for `admins`, `on` is 1).
    SetLimit {
        name: String,
        value: Option<u64>,
    },
    /// `:limits`
    ShowLimits,
    /// `HELP [topic]`: the rest of the line.
    Help(String),
    /// `CHECK`
    Check,
    /// `REPAIR`
    Repair,
    /// `:debug corrupt what`
    Corrupt(String),
    Undo,
    Redo,
    /// `HISTORY [n]`
    History(Option<usize>),
    CreateGraph(String),
    DropGraph(String),
    UseGraph(String),
    CopyGraph {
        from: String,
        to: String,
    },
    Checkpoint(String),
    Restore(String),
    DropCheckpoint(String),
    Diff(String),
    /// `DUMP`: statements that rebuild the graph.
    Dump,
    /// `SHOW ...`: a table describing the graph.
    Show(Show),
    /// `:param name => expr` (a null value removes it)
    SetParam {
        name: String,
        value: Expr,
    },
    /// `:params`
    ShowParams,
    /// `:params clear`
    ClearParams,
    /// `:today 2025-06-30`
    SetToday(crate::temporal::Date),
    /// `:seed k`
    Seed(u64),
    Begin,
    Commit,
    Rollback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Indexes,
    Constraints,
    Labels,
    Types,
    Keys,
    Schema,
    Stats,
    Queries,
    Triggers,
    Checkpoints,
    Graphs,
    Users,
    Roles,
    Grants,
}

#[derive(Debug, Clone)]
pub struct Query {
    pub clauses: Vec<Clause>,
    /// The text of each clause, for PROFILE.
    pub texts: Vec<ClauseText>,
}

/// A clause as written; a WHERE that belongs to it is kept apart.
#[derive(Debug, Clone, Default)]
pub struct ClauseText {
    pub text: String,
    pub where_: Option<String>,
}

impl Statement {
    /// For a statement only an admin may run, the words naming it.
    pub fn admin_only(&self) -> Option<&'static str> {
        Some(match self {
            Statement::CreateIndex { text: false, .. } => "CREATE INDEX",
            Statement::CreateIndex { text: true, .. } => "CREATE TEXT INDEX",
            Statement::DropIndex { text: false, .. } => "DROP INDEX",
            Statement::DropIndex { text: true, .. } => "DROP TEXT INDEX",
            Statement::CreateConstraint(_) => "CREATE CONSTRAINT",
            Statement::DropConstraint(_) => "DROP CONSTRAINT",
            Statement::Define { .. } => "DEFINE",
            Statement::DropQuery(_) => "DROP QUERY",
            Statement::CreateTrigger(_) => "CREATE TRIGGER",
            Statement::DropTrigger(_) => "DROP TRIGGER",
            Statement::Rename(_) => "RENAME",
            Statement::CreateUser { .. } => "CREATE USER",
            Statement::CreateRole(_) => "CREATE ROLE",
            Statement::Grant { revoke: false, .. } => "GRANT",
            Statement::Grant { revoke: true, .. } => "REVOKE",
            Statement::CreateGraph(_) => "CREATE GRAPH",
            Statement::DropGraph(_) => "DROP GRAPH",
            Statement::CopyGraph { .. } => "COPY GRAPH",
            Statement::Checkpoint(_) => "CHECKPOINT",
            Statement::Restore(_) => "RESTORE",
            Statement::DropCheckpoint(_) => "DROP CHECKPOINT",
            Statement::Corrupt(_) => ":debug",
            Statement::Repair => "REPAIR",
            Statement::Show(Show::Users) => "SHOW USERS",
            Statement::Show(Show::Roles) => "SHOW ROLES",
            Statement::Show(Show::Grants) => "SHOW GRANTS",
            _ => return None,
        })
    }
}

impl Clause {
    /// The keyword PROFILE shows for the clause.
    pub fn keyword(&self) -> &'static str {
        match self {
            Clause::Match(m) if m.optional => "OPTIONAL MATCH",
            Clause::Match(_) => "MATCH",
            Clause::Create(_) => "CREATE",
            Clause::Set(_) => "SET",
            Clause::Remove(_) => "REMOVE",
            Clause::Delete { detach: true, .. } => "DETACH DELETE",
            Clause::Delete { .. } => "DELETE",
            Clause::With { .. } => "WITH",
            Clause::Merge(_) => "MERGE",
            Clause::Unwind { .. } => "UNWIND",
            Clause::Call(_) | Clause::Subquery { .. } => "CALL",
            Clause::Foreach { .. } => "FOREACH",
            Clause::LoadCsv { .. } => "LOAD CSV",
            Clause::Return(_) => "RETURN",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Clause {
    Match(Match),
    Create(Vec<Pattern>),
    Set(Vec<SetItem>),
    Remove(Vec<RemoveItem>),
    /// Each expression with where it starts.
    Delete {
        detach: bool,
        exprs: Vec<(Expr, usize)>,
    },
    With {
        proj: Projection,
        where_: Option<Expr>,
    },
    Merge(Merge),
    Unwind {
        expr: Expr,
        var: String,
    },
    Call(Call),
    /// `CALL { query [UNION query ...] }`, run once per incoming row; `pos`
    /// is where CALL is written.
    Subquery {
        parts: Vec<Query>,
        all: bool,
        pos: usize,
    },
    /// `FOREACH (var IN list | clauses)`
    Foreach {
        var: String,
        list: Expr,
        clauses: Vec<Clause>,
    },
    /// `LOAD CSV [WITH HEADERS] AS var`: one row per line of the data that
    /// follows the statement.
    LoadCsv {
        headers: bool,
        var: String,
    },
    Return(Projection),
}

/// `CALL name(args) [YIELD col [AS var], ... [WHERE cond]]`
#[derive(Debug, Clone)]
pub struct Call {
    pub name: String,
    /// Where the name is.
    pub pos: usize,
    pub args: Vec<Expr>,
    /// The yielded columns and the variables they bind; `None` for all.
    pub yields: Option<Vec<(String, String)>>,
    pub where_: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct Merge {
    pub pattern: Pattern,
    pub on_create: Vec<SetItem>,
    pub on_match: Vec<SetItem>,
}

#[derive(Debug, Clone)]
pub enum SetItem {
    /// `target.key = value`
    Prop { target: Expr, key: String, value: Expr, pos: usize },
    /// `n:A:B`
    Labels { var: String, labels: Vec<String>, pos: usize },
    /// `n = {map}`
    Replace { var: String, value: Expr, pos: usize },
    /// `n += {map}`
    Merge { var: String, value: Expr, pos: usize },
}

impl SetItem {
    /// Where the item starts.
    pub fn pos(&self) -> usize {
        match self {
            SetItem::Prop { pos, .. }
            | SetItem::Labels { pos, .. }
            | SetItem::Replace { pos, .. }
            | SetItem::Merge { pos, .. } => *pos,
        }
    }
}

#[derive(Debug, Clone)]
pub enum RemoveItem {
    Prop { target: Expr, key: String, pos: usize },
    Labels { var: String, labels: Vec<String>, pos: usize },
}

impl RemoveItem {
    pub fn pos(&self) -> usize {
        match self {
            RemoveItem::Prop { pos, .. } | RemoveItem::Labels { pos, .. } => *pos,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Match {
    pub optional: bool,
    pub patterns: Vec<Pattern>,
    pub where_: Option<Expr>,
    /// `FROM name`: the graph to read, and where its name is written.
    pub from: Option<(String, usize)>,
}

/// A path pattern: a node followed by any number of (relationship, node) steps.
#[derive(Debug, Clone)]
pub struct Pattern {
    /// Where the pattern starts.
    pub pos: usize,
    pub var: Option<String>,
    /// Set for `shortestPath(...)` and `allShortestPaths(...)`.
    pub shortest: Option<Shortest>,
    pub start: NodePat,
    pub steps: Vec<(RelPat, NodePat)>,
}

impl Pattern {
    /// The property-map expressions written in the pattern.
    pub fn prop_exprs(&self) -> Vec<&Expr> {
        let mut v: Vec<&Expr> = self.start.props.iter().collect();
        for (r, n) in &self.steps {
            v.extend(r.props.iter());
            v.extend(n.props.iter());
        }
        v
    }

    /// The variables the pattern names, in order of appearance.
    pub fn vars(&self) -> Vec<&String> {
        let mut v: Vec<&String> = Vec::new();
        v.extend(self.var.iter());
        v.extend(self.start.var.iter());
        for (r, n) in &self.steps {
            v.extend(r.var.iter());
            v.extend(n.var.iter());
        }
        v
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortest {
    One,
    All,
}

#[derive(Debug, Clone, Default)]
pub struct NodePat {
    /// Where the node pattern starts.
    pub pos: usize,
    pub var: Option<String>,
    pub labels: Vec<String>,
    pub props: Option<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// `-[]->`
    Out,
    /// `<-[]-`
    In,
    /// `-[]-`
    Both,
}

#[derive(Debug, Clone)]
pub struct RelPat {
    /// Where the relationship pattern starts.
    pub pos: usize,
    pub var: Option<String>,
    pub types: Vec<String>,
    pub props: Option<Expr>,
    pub dir: Direction,
    /// `*min..max` for variable-length relationships.
    pub length: Option<(Option<u64>, Option<u64>)>,
}

#[derive(Debug, Clone)]
pub struct Projection {
    pub distinct: bool,
    /// `RETURN *`: every variable in scope, before any listed items.
    pub star: bool,
    pub items: Vec<ProjItem>,
    pub order: Vec<SortItem>,
    /// SKIP and LIMIT, each with where its expression starts.
    pub skip: Option<(Expr, usize)>,
    pub limit: Option<(Expr, usize)>,
}

#[derive(Debug, Clone)]
pub struct SortItem {
    pub expr: Expr,
    /// The expression as written, to recognise a returned column.
    pub text: String,
    pub descending: bool,
}

#[derive(Debug, Clone)]
pub struct ProjItem {
    pub expr: Expr,
    /// The column name: the alias, or the expression's text as written.
    pub name: String,
    /// The expression's text as written.
    pub text: String,
    /// Where the expression starts.
    pub pos: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Xor,
    StartsWith,
    EndsWith,
    Contains,
    In,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Plus,
    Not,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Lit(Value),
    /// A variable, and where it is written.
    Var(String, usize),
    Param(String, usize),
    List(Vec<Expr>),
    Map(Vec<(String, Expr)>),
    Prop(Box<Expr>, String),
    /// An operator applied to one or two operands, with where the operator is.
    Unary(UnOp, Box<Expr>, usize),
    Binary(BinOp, Box<Expr>, Box<Expr>, usize),
    /// `x IS NULL`, or `x IS NOT NULL` when the flag is set.
    IsNull(Box<Expr>, bool),
    /// A function call; `name` is lower-cased; `pos` is where it is written.
    /// An aggregate may sort its input (`collect(x ORDER BY y)`) and keep
    /// only some rows (`FILTER (WHERE cond)`).
    Call {
        name: String,
        distinct: bool,
        args: Vec<Expr>,
        pos: usize,
        order: Vec<SortItem>,
        filter: Option<Box<Expr>>,
    },
    /// `count(*)`, with any FILTER.
    CountStar(usize, Option<Box<Expr>>),
    /// `list[i]` or `map[key]`
    Index(Box<Expr>, Box<Expr>),
    /// `list[from..to]`, either end optional
    Slice(Box<Expr>, Option<Box<Expr>>, Option<Box<Expr>>),
    /// `CASE [subject] WHEN .. THEN .. [ELSE ..] END`
    Case {
        subject: Option<Box<Expr>>,
        branches: Vec<(Expr, Expr)>,
        otherwise: Option<Box<Expr>>,
    },
    /// A pattern used as a condition: true if it can be matched.
    PatternPred(Box<Pattern>),
    /// `[(a)-->(b) WHERE cond | map]`
    PatternComp {
        pattern: Box<Pattern>,
        cond: Option<Box<Expr>>,
        map: Box<Expr>,
    },
    /// `all(x IN list WHERE cond)` and the like.
    Quantifier {
        kind: Quantifier,
        var: String,
        list: Box<Expr>,
        cond: Box<Expr>,
        pos: usize,
    },
    /// `reduce(acc = init, x IN list | expr)`
    Reduce {
        acc: String,
        init: Box<Expr>,
        var: String,
        list: Box<Expr>,
        expr: Box<Expr>,
        pos: usize,
    },
    /// `base {.key, key: expr, .*}`
    MapProjection {
        base: Box<Expr>,
        items: Vec<MapProjItem>,
    },
    /// `[var IN list WHERE cond | map]`
    ListComp {
        var: String,
        list: Box<Expr>,
        cond: Option<Box<Expr>>,
        map: Option<Box<Expr>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantifier {
    All,
    Any,
    None,
    Single,
}

impl Quantifier {
    pub fn name(self) -> &'static str {
        match self {
            Quantifier::All => "all",
            Quantifier::Any => "any",
            Quantifier::None => "none",
            Quantifier::Single => "single",
        }
    }
}

#[derive(Debug, Clone)]
pub enum MapProjItem {
    /// `.key`
    Prop(String),
    /// `.*`
    AllProps,
    /// `key: expr`, or a bare variable `v` (as `v: v`)
    Entry(String, Expr),
}

/// Names of the aggregate functions.
pub const AGGREGATES: &[&str] = &[
    "count",
    "sum",
    "avg",
    "min",
    "max",
    "collect",
    "stdev",
    "stdevp",
    "variance",
    "percentilecont",
    "percentiledisc",
    "median",
    "mode",
];

impl Expr {
    pub fn is_aggregate(&self) -> bool {
        match self {
            Expr::CountStar(..) => true,
            Expr::Call { name, .. } => AGGREGATES.contains(&name.as_str()),
            _ => false,
        }
    }

    /// The expressions directly inside this one.
    pub fn children(&self) -> Vec<&Expr> {
        match self {
            Expr::Lit(_) | Expr::Var(..) | Expr::Param(..) => vec![],
            Expr::CountStar(_, filter) => filter.iter().map(|x| &**x).collect(),
            Expr::List(items) => items.iter().collect(),
            Expr::Map(entries) => entries.iter().map(|(_, e)| e).collect(),
            Expr::Prop(e, _) | Expr::Unary(_, e, _) | Expr::IsNull(e, _) => vec![e],
            Expr::Binary(_, l, r, _) | Expr::Index(l, r) => vec![l, r],
            Expr::Call { args, order, filter, .. } => {
                let mut v: Vec<&Expr> = args.iter().collect();
                v.extend(order.iter().map(|s| &s.expr));
                v.extend(filter.iter().map(|x| &**x));
                v
            }
            Expr::Slice(a, b, c) => {
                let mut v: Vec<&Expr> = vec![a];
                v.extend(b.iter().map(|x| &**x));
                v.extend(c.iter().map(|x| &**x));
                v
            }
            Expr::Case { subject, branches, otherwise } => {
                let mut v: Vec<&Expr> = subject.iter().map(|x| &**x).collect();
                for (w, t) in branches {
                    v.push(w);
                    v.push(t);
                }
                v.extend(otherwise.iter().map(|x| &**x));
                v
            }
            Expr::ListComp { list, cond, map, .. } => {
                let mut v: Vec<&Expr> = vec![list];
                v.extend(cond.iter().map(|x| &**x));
                v.extend(map.iter().map(|x| &**x));
                v
            }
            Expr::PatternPred(p) => p.prop_exprs(),
            Expr::Quantifier { list, cond, .. } => vec![list, cond],
            Expr::Reduce { init, list, expr, .. } => vec![init, list, expr],
            Expr::MapProjection { base, items } => {
                let mut v: Vec<&Expr> = vec![base];
                for i in items {
                    if let MapProjItem::Entry(_, e) = i {
                        v.push(e);
                    }
                }
                v
            }
            Expr::PatternComp { pattern, cond, map } => {
                let mut v = pattern.prop_exprs();
                v.extend(cond.iter().map(|x| &**x));
                v.push(map);
                v
            }
        }
    }

    /// Calls `f` on this expression and every expression inside it.
    pub fn walk(&self, f: &mut dyn FnMut(&Expr)) {
        f(self);
        for c in self.children() {
            c.walk(f);
        }
    }

    /// Where the expression's error should point, if it has a place of its own.
    pub fn pos(&self) -> Option<usize> {
        match self {
            Expr::Var(_, p)
            | Expr::Param(_, p)
            | Expr::Unary(_, _, p)
            | Expr::Binary(_, _, _, p)
            | Expr::CountStar(p, _) => Some(*p),
            Expr::Call { pos, .. } | Expr::Quantifier { pos, .. } | Expr::Reduce { pos, .. } => Some(*pos),
            Expr::PatternPred(pat) => Some(pat.pos),
            _ => None,
        }
    }

    /// Whether an aggregate function appears anywhere in this expression.
    pub fn contains_aggregate(&self) -> bool {
        let mut found = false;
        self.walk(&mut |e| found |= e.is_aggregate());
        found
    }

    /// Rebuilds the expression bottom-up, letting `f` replace any node.
    pub fn rewrite(self, f: &mut dyn FnMut(Expr) -> Expr) -> Expr {
        let e = match self {
            Expr::List(items) => Expr::List(items.into_iter().map(|e| e.rewrite(f)).collect()),
            Expr::Map(entries) => Expr::Map(entries.into_iter().map(|(k, e)| (k, e.rewrite(f))).collect()),
            Expr::Prop(e, k) => Expr::Prop(Box::new(e.rewrite(f)), k),
            Expr::Unary(op, e, p) => Expr::Unary(op, Box::new(e.rewrite(f)), p),
            Expr::IsNull(e, n) => Expr::IsNull(Box::new(e.rewrite(f)), n),
            Expr::Binary(op, l, r, p) => Expr::Binary(op, Box::new(l.rewrite(f)), Box::new(r.rewrite(f)), p),
            Expr::Call { name, distinct, args, pos, order, filter } => Expr::Call {
                name,
                distinct,
                args: args.into_iter().map(|e| e.rewrite(f)).collect(),
                pos,
                order,
                filter,
            },
            Expr::Index(a, b) => Expr::Index(Box::new(a.rewrite(f)), Box::new(b.rewrite(f))),
            Expr::Slice(a, b, c) => Expr::Slice(
                Box::new(a.rewrite(f)),
                b.map(|e| Box::new(e.rewrite(f))),
                c.map(|e| Box::new(e.rewrite(f))),
            ),
            Expr::Case { subject, branches, otherwise } => Expr::Case {
                subject: subject.map(|e| Box::new(e.rewrite(f))),
                branches: branches.into_iter().map(|(w, t)| (w.rewrite(f), t.rewrite(f))).collect(),
                otherwise: otherwise.map(|e| Box::new(e.rewrite(f))),
            },
            Expr::PatternComp { pattern, cond, map } => {
                Expr::PatternComp { pattern, cond: cond.map(|e| Box::new(e.rewrite(f))), map: Box::new(map.rewrite(f)) }
            }
            Expr::Quantifier { kind, var, list, cond, pos } => {
                Expr::Quantifier { kind, var, list: Box::new(list.rewrite(f)), cond: Box::new(cond.rewrite(f)), pos }
            }
            Expr::Reduce { acc, init, var, list, expr, pos } => Expr::Reduce {
                acc,
                init: Box::new(init.rewrite(f)),
                var,
                list: Box::new(list.rewrite(f)),
                expr: Box::new(expr.rewrite(f)),
                pos,
            },
            Expr::MapProjection { base, items } => Expr::MapProjection {
                base: Box::new(base.rewrite(f)),
                items: items
                    .into_iter()
                    .map(|i| match i {
                        MapProjItem::Entry(k, e) => MapProjItem::Entry(k, e.rewrite(f)),
                        other => other,
                    })
                    .collect(),
            },
            Expr::ListComp { var, list, cond, map } => Expr::ListComp {
                var,
                list: Box::new(list.rewrite(f)),
                cond: cond.map(|e| Box::new(e.rewrite(f))),
                map: map.map(|e| Box::new(e.rewrite(f))),
            },
            other => other,
        };
        f(e)
    }
}
