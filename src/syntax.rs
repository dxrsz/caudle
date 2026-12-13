//! Tokens, the syntax tree, and the parser.
//!
//! One tree serves both the text a model submits and the stored form. The
//! checker fills in the resolved parts (local slots, callee ids, field
//! positions, the types of `let` bindings).

use std::cell::Cell;

pub type R<T> = Result<T, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Int,
    Bool,
    Text,
    Unit,
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Float,
    /// An integer of any size.
    Big,
    Tuple(Vec<Ty>),
    /// `result[T]`: a T, or an error message.
    Result(Box<Ty>, Box<Ty>),
    /// A value or nothing: `option[T]`.
    Opt(Box<Ty>),
    /// `fn(A, B) -> R`: a function, by name. Its value is the definition's id.
    Fn(Vec<Ty>, Box<Ty>),
    /// `mut T`, in the parameters of a function type only: a parameter the
    /// function changes for its caller.
    Mut(Box<Ty>),
    /// A type parameter of the function being defined, `T` in
    /// `fn last[T](xs: list[T]) -> T`, and its position among them.
    Var(String, usize),
    Struct(String),
    /// A struct with type parameters, and the types given for them:
    /// `Pair[int, text]`.
    Of(String, Vec<Ty>),
    /// The type of a binding whose value failed to check; it only exists
    /// while more errors are being collected.
    Error,
}

impl Ty {
    /// `result[t]`: a `t`, or an error that is a text.
    pub fn res(t: Ty) -> Ty {
        Ty::Result(Box::new(t), Box::new(Ty::Text))
    }
}

/// Whether a type mentions the type parameter of this number.
pub fn ty_mentions(t: &Ty, i: usize) -> bool {
    match t {
        Ty::Var(_, v) => *v == i,
        Ty::Result(t, e) => ty_mentions(t, i) || ty_mentions(e, i),
        Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => ty_mentions(t, i),
        Ty::Map(k, v) => ty_mentions(k, i) || ty_mentions(v, i),
        Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter().any(|t| ty_mentions(t, i)),
        Ty::Fn(ps, r) => ps.iter().any(|t| ty_mentions(t, i)) || ty_mentions(r, i),
        _ => false,
    }
}

/// The type parameters of an enum, read from its variants' fields.
pub fn enum_tparams(variants: &[(String, Vec<Param>)]) -> Vec<String> {
    let all: Vec<Param> = variants.iter().flat_map(|v| v.1.iter().cloned()).collect();
    struct_tparams(&all)
}

/// The type parameters of a struct with these fields, in order: they are
/// the ones its fields name.
pub fn struct_tparams(fields: &[Param]) -> Vec<String> {
    fn walk(t: &Ty, out: &mut Vec<Option<String>>) {
        match t {
            Ty::Var(n, i) => {
                if out.len() <= *i {
                    out.resize(*i + 1, None);
                }
                out[*i] = Some(n.clone());
            }
            Ty::Result(t, e) => {
                walk(t, out);
                walk(e, out);
            }
            Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => walk(t, out),
            Ty::Map(k, v) => {
                walk(k, out);
                walk(v, out);
            }
            Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter().for_each(|t| walk(t, out)),
            Ty::Fn(ps, r) => {
                ps.iter().for_each(|t| walk(t, out));
                walk(r, out);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    fields.iter().for_each(|f| walk(&f.ty, &mut out));
    out.into_iter().map(|n| n.unwrap_or_else(|| "T".into())).collect()
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Ty::Int => write!(f, "int"),
            Ty::Bool => write!(f, "bool"),
            Ty::Text => write!(f, "text"),
            Ty::Unit => write!(f, "nothing"),
            Ty::List(t) => write!(f, "list[{t}]"),
            Ty::Map(k, v) => write!(f, "map[{k}, {v}]"),
            Ty::Float => write!(f, "float"),
            Ty::Big => write!(f, "big"),
            Ty::Result(t, e) if **t == Ty::Unit && **e == Ty::Text => write!(f, "result"),
            Ty::Result(t, e) if **e == Ty::Text => write!(f, "result[{t}]"),
            Ty::Result(t, e) if **t == Ty::Unit => write!(f, "result[ok, {e}]"),
            Ty::Result(t, e) => write!(f, "result[{t}, {e}]"),
            Ty::Opt(t) => write!(f, "option[{t}]"),
            Ty::Mut(t) => write!(f, "mut {t}"),
            Ty::Var(n, _) => write!(f, "{n}"),
            Ty::Fn(ps, r) => {
                let parts: Vec<String> = ps.iter().map(|t| t.to_string()).collect();
                write!(f, "fn({})", parts.join(", "))?;
                if **r != Ty::Unit {
                    write!(f, " -> {r}")?;
                }
                Ok(())
            }
            Ty::Tuple(ts) => {
                let parts: Vec<String> = ts.iter().map(|t| t.to_string()).collect();
                write!(f, "({})", parts.join(", "))
            }
            Ty::Error => write!(f, "?"),
            Ty::Struct(n) => write!(f, "{n}"),
            Ty::Of(n, args) => {
                let parts: Vec<String> = args.iter().map(|t| t.to_string()).collect();
                write!(f, "{n}[{}]", parts.join(", "))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Copy, Debug)]
pub enum Callee {
    Unresolved,
    /// A definition in the database, by id.
    Fn(usize),
    /// A runtime function, by position in `check::RT`.
    Rt(usize),
    /// A function held in a local, by the local's slot.
    Local(usize),
}

#[derive(Clone)]
pub struct Expr {
    pub kind: EK,
    pub ty: Ty,
    pub line: u32,
}

#[derive(Clone)]
pub enum EK {
    Int(i64),
    Bool(bool),
    /// A byte written as a character, `'a'`. An int.
    Char(u8),
    /// An int written in hex (16) or binary (2), shown again as written.
    Hex(i64, u8),
    /// The cell caches the runtime text object the interpreter made for it.
    Str(String, Cell<i64>),
    Local(String, usize),
    Call(String, Vec<Expr>, Callee),
    Field(Box<Expr>, String, usize),
    Index(Box<Expr>, Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    StructLit(String, Vec<(String, Expr, usize)>),
    ListLit(Vec<Expr>),
    MapLit(Vec<(Expr, Expr)>),
    /// `Shape.Circle(1)`: enum name, variant name, field values, variant position.
    Variant(String, String, Vec<Expr>, usize),
    /// `if c { a } else { b }` used as a value.
    IfElse(Box<Expr>, Box<Expr>, Box<Expr>),
    /// A function named as an argument (only `sort_by` takes one), with its id.
    FnRef(String, usize),
    Float(f64),
    Tuple(Vec<Expr>),
    /// `expr?`: the value of a `result`, or return its error from the
    /// function. Only valid as the whole right-hand side of a statement.
    Try(Box<Expr>),
    /// `return v` (or `return`) where a value was expected: as an arm of a
    /// `match` or a branch of an `if` used as a value. It leaves the
    /// function, so it has no value of its own.
    Leave(Option<Box<Expr>>),
    /// `break` (false) or `continue` (true) where a value was expected:
    /// an arm of a `match` used as a value that leaves the loop's turn instead.
    Jump(bool),
    /// `|a, b| expr`: a function written where it is used.
    Lambda(Box<Lambda>),
    /// The current value of a `context`: its name, id, and its default,
    /// which is what it reads as outside every `with`.
    Context(String, usize, Box<Expr>),
    /// `match x { A(n) { n + 1 } else { 0 } }` used as a value: a `match`
    /// statement each of whose bodies is one expression.
    Match(Box<Stmt>),
    /// A hidden argument the checker adds in front of a call to a function
    /// with type parameters: whether values of the type chosen for one of
    /// them are counted blocks (0 or 1, or the caller's own such argument).
    Flag(Box<Expr>),
}

#[derive(Clone)]
pub struct Stmt {
    pub kind: SK,
    pub line: u32,
}

#[derive(Clone)]
pub enum SK {
    Let { name: String, mutable: bool, ty: Option<Ty>, init: Expr, slot: usize },
    Assign(Expr, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    For { var: String, slot: usize, lo: Expr, hi: Expr, body: Vec<Stmt> },
    /// `for x in xs`: visits positions 0, 1, ... while they exist.
    ForEach { var: String, slot: usize, list: Expr, body: Vec<Stmt> },
    /// `mutable`: `match mut place { ... }`, whose arms name the variant's
    /// fields where they are, so that they can be changed.
    Match { subject: Expr, arms: Vec<Arm>, els: Option<Vec<Stmt>>, mutable: bool },
    /// `let (a, b) = pair`
    LetTuple { names: Vec<(String, usize)>, mutable: bool, init: Expr },
    Return(Option<Expr>),
    Break,
    Continue,
    Expr(Expr),
    /// `expect condition`, in a test: the test fails here if it is false.
    Expect(Expr),
    /// A comment on a line of its own inside a body. Kept, because the
    /// reason for a line is often worth more than the line.
    Comment(String),
    /// `with name = value { ... }`: the context has that value for
    /// everything the body does and calls, and its old value afterwards.
    With { name: String, id: usize, value: Expr, body: Vec<Stmt> },
}

/// One `Variant(a, b) { ... }` of a `match`. A name of `_` binds nothing.
/// A function written where it is used. Its body is one expression, in a
/// frame of its own: its parameters first, then a copy of each variable of
/// the function around it that the body names, then any names the body
/// declares.
#[derive(Clone)]
pub struct Lambda {
    /// Name, type (written, or taken from where the function is used), slot.
    pub params: Vec<(String, Option<Ty>, usize)>,
    pub body: Expr,
    /// For each variable copied in: its name, how the function around reads
    /// it, and its slot here. Set by the checker.
    pub captures: Vec<(String, Expr, usize)>,
    /// The type of each parameter and then of each copied variable, as the
    /// body sees it. (Inside a function with type parameters, a type
    /// parameter is known here by the slot its flag was copied into.)
    pub inner: Vec<Ty>,
    pub nlocals: usize,
    /// Which of the enclosing definition's functions this is.
    pub index: usize,
}

impl Lambda {
    /// This function as a definition of its own: what a call of it runs.
    pub fn lifted(&self) -> FnDef {
        let param = |name: &str, ty: Ty| Param { name: name.to_string(), ty, mutable: false };
        let names = self.params.iter().map(|p| &p.0).chain(self.captures.iter().map(|c| &c.0));
        let params: Vec<Param> = names.zip(&self.inner).map(|(n, t)| param(n, t.clone())).collect();
        let line = self.body.line;
        let kind = if self.body.ty == Ty::Unit { SK::Expr(self.body.clone()) } else { SK::Return(Some(self.body.clone())) };
        FnDef { tparams: Vec::new(), params, needs: 0, ret: self.body.ty.clone(), body: vec![Stmt { kind, line }], nlocals: self.nlocals }
    }
}

/// The hidden name of the item in `for (a, b) in ...`.
pub fn each_name(names: &[(String, usize)]) -> String {
    let parts: Vec<&str> = names.iter().map(|n| n.0.as_str()).collect();
    format!("each_{}", parts.join("_"))
}

#[derive(Clone)]
pub struct Arm {
    pub variant: String,
    pub binds: Vec<(String, usize)>,
    /// The type of each field of the variant; set by the checker.
    pub tys: Vec<Ty>,
    pub tag: usize,
    pub body: Vec<Stmt>,
    pub line: u32,
}

#[derive(Clone)]
pub struct Param {
    pub name: String,
    pub ty: Ty,
    /// `mut name: type`: the function changes it for its caller.
    pub mutable: bool,
}

#[derive(Clone)]
pub struct FnDef {
    /// Type parameters: `[T, U]` after the name. A function that has them
    /// is given, by the checker, one hidden leading parameter for each
    /// (named `$T`), which says at run time whether values of that type are
    /// counted blocks.
    pub tparams: Vec<String>,
    pub params: Vec<Param>,
    /// How many of the parameters, the last ones, are requirements written
    /// `where name: fn(T, T) -> int`: functions a caller need not write,
    /// found for it by name from the types the call chooses.
    pub needs: usize,
    pub ret: Ty,
    pub body: Vec<Stmt>,
    pub nlocals: usize,
}

impl FnDef {
    /// The parameters as written: without the hidden ones a function with
    /// type parameters is given.
    pub fn declared(&self) -> impl Iterator<Item = &Param> {
        self.params.iter().filter(|p| !p.name.starts_with('$'))
    }
    /// How many arguments a call passes: the hidden ones and the declared.
    pub fn arity(&self) -> usize {
        self.tparams.len() + self.declared().count()
    }
    /// Which arguments of a call are `mut`, hidden ones included.
    pub fn changes(&self) -> Vec<bool> {
        std::iter::repeat(false).take(self.tparams.len()).chain(self.declared().map(|p| p.mutable)).collect()
    }
}

#[derive(Clone)]
pub enum ItemKind {
    Fn(FnDef),
    Struct(Vec<Param>),
    /// Variants, each with its fields.
    Enum(Vec<(String, Vec<Param>)>),
    /// A function whose body is Rust source. `path` means the body was
    /// written as `= some::rust::function` and is called with the parameters.
    RustFn { params: Vec<Param>, ret: Ty, body: String, path: bool },
    /// A Rust type used from Caudle as an opaque handle.
    RustType(String),
    /// A crates.io dependency: the right-hand side of its Cargo.toml line.
    Crate(String),
    /// A test: a body with no parameters and no result, made of ordinary
    /// statements and `expect`. Never part of a program that is run or built.
    Test(FnDef),
    /// A value that code can read without being passed it, set for a stretch
    /// of the program by `with`. The expression is its default, a literal.
    /// `mutable`: declared `context mut`, so code may change it inside a `with`.
    /// A context, or (`constant`) a named value that is never set.
    Context { ty: Ty, default: Expr, mutable: bool, constant: bool },
}

#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub doc: Vec<String>,
    pub kind: ItemKind,
    pub line: u32,
}

impl Item {
    pub fn kind_word(&self) -> &'static str {
        match self.kind {
            ItemKind::Fn(_) => "fn",
            ItemKind::Struct(_) => "struct",
            ItemKind::Enum(_) => "enum",
            ItemKind::RustFn { .. } => "rust fn",
            ItemKind::RustType(_) => "rust type",
            ItemKind::Crate(_) => "crate",
            ItemKind::Context { constant: true, .. } => "const",
            ItemKind::Context { .. } => "context",
            ItemKind::Test(_) => "test",
        }
    }
}

pub const KEYWORDS: &[&str] = &[
    "fn", "struct", "let", "var", "if", "else", "while", "for", "in", "return", "break",
    "continue", "true", "false", "int", "bool", "text", "list", "map", "enum", "match", "float",
];

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Int(i64),
    Float(f64),
    Char(u8),
    Str(String),
    Ident(String),
    Sym(&'static str),
    Nl,
    Comment(String),
    /// Text taken verbatim: a Rust body, a Rust path, a Cargo.toml value.
    Raw(String),
    Eof,
}

fn show(t: &Tok) -> String {
    match t {
        Tok::Int(n) => format!("`{n}`"),
        Tok::Char(_) => "a character".into(),
        Tok::Float(x) => format!("`{x:?}`"),
        Tok::Str(_) => "a text literal".into(),
        Tok::Ident(s) => format!("`{s}`"),
        Tok::Sym(s) => format!("`{s}`"),
        Tok::Nl => "end of line".into(),
        Tok::Comment(_) => "a comment".into(),
        Tok::Raw(_) => "Rust source".into(),
        Tok::Eof => "end of input".into(),
    }
}

const SYMS2: &[&str] = &["->", "..", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "<<", ">>", "|=", "&=", "^="];
const SYMS3: &[&str] = &["<<=", ">>="];
const SYMS1: &[&str] = &[
    "(", ")", "[", "]", "{", "}", ",", ":", ";", ".", "+", "-", "*", "/", "%", "<", ">", "=", "!", "?", "|", "&", "^",
];

thread_local! {
    /// For the text last given to `lex`: the tokens that are numbers written
    /// in hex or binary, by position, and which.
    static RADIX: std::cell::RefCell<std::collections::HashMap<usize, u8>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

thread_local! {
    /// For the text last given to `lex`: the comments inside brackets, and
    /// the line of each.
    static INNER: std::cell::RefCell<Vec<(u32, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// One line of a text of several lines, with its escapes read.
fn unescape(row: &str, line: u32) -> R<Vec<u8>> {
    let b = row.as_bytes();
    let (mut i, mut s) = (0, Vec::new());
    while i < b.len() {
        if b[i] != b'\\' {
            s.push(b[i]);
            i += 1;
            continue;
        }
        let e = match b.get(i + 1) {
            Some(b'n') => b'\n',
            Some(b'r') => b'\r',
            Some(b't') => b'\t',
            Some(b'"') => b'"',
            Some(b'\\') => b'\\',
            Some(b'0') => 0,
            Some(b'x') => match row.get(i + 2..i + 4).and_then(|h| u8::from_str_radix(h, 16).ok()).filter(|v| *v < 0x80) {
                Some(v) => {
                    i += 2;
                    v
                }
                None => return Err(format!("line {line}: `\\x` takes two hex digits below 80, like `\\x1f`; for any byte use `chr(n)`")),
            },
            _ => return Err(format!("line {line}: unknown escape (use \\n \\r \\t \\\" \\\\ \\0 \\x1f; a `\\` itself is written `\\\\`)")),
        };
        s.push(e);
        i += 2;
    }
    Ok(s)
}

fn lex(src: &str) -> R<Vec<(Tok, u32)>> {
    RADIX.with(|r| r.borrow_mut().clear());
    INNER.with(|c| c.borrow_mut().clear());
    let b = src.as_bytes();
    let (mut i, mut line, mut depth) = (0usize, 1u32, 0i32);
    let mut block_end: Option<u32> = None;
    let mut out = Vec::new();
    // Braces open, and whether a `rust fn`, `rust type` or `crate` header is
    // being read, whose `{...}` or `= ...` is taken verbatim.
    let (mut braces, mut raw_next) = (0i32, false);
    while i < b.len() {
        let c = b[i];
        if raw_next && depth == 0 && c == b'{' {
            let (end, lines) = rust_block(src, i).ok_or_else(|| format!("line {line}: this Rust body is never closed"))?;
            out.push((Tok::Raw(src[i + 1..end].to_string()), line));
            line += lines;
            i = end + 1;
            raw_next = false;
        } else if raw_next && depth == 0 && c == b'=' {
            let end = src[i..].find('\n').map_or(b.len(), |n| i + n);
            out.push((Tok::Sym("="), line));
            out.push((Tok::Raw(src[i + 1..end].trim().to_string()), line));
            i = end;
            raw_next = false;
        } else if c == b'\n' {
            if depth == 0 {
                out.push((Tok::Nl, line));
            }
            line += 1;
            i += 1;
        } else if c == b' ' || c == b'\t' || c == b'\r' {
            i += 1;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            let s = i + 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            if depth == 0 {
                // (One after the `"""` that closes a text is on the line of
                // the statement the text is in, as far as keeping it goes.)
                let at = match out.last() {
                    Some((Tok::Str(_), first)) if block_end == Some(line) => *first,
                    _ => line,
                };
                out.push((Tok::Comment(src[s..i].trim().to_string()), at));
            } else {
                // (Inside brackets a line does not end; the parser puts
                // the comment above the statement it is in.)
                INNER.with(|c| c.borrow_mut().push((line, src[s..i].trim().to_string())));
            }
        } else if c == b'0' && matches!(b.get(i + 1), Some(b'x' | b'b')) {
            // 0xFF and 0b1010: all 64 bits, so 0xFFFFFFFFFFFFFFFF is -1.
            let radix = if b[i + 1] == b'x' { 16 } else { 2 };
            let s = i + 2;
            i = s;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let digits: String = src[s..i].chars().filter(|c| *c != '_').collect();
            let n = u64::from_str_radix(&digits, radix).map_err(|_| format!("line {line}: `{}` is not a number that fits in 64 bits", &src[s - 2..i]))?;
            // (Which it was written in is kept, to be shown again: see `RADIX`.)
            RADIX.with(|r| r.borrow_mut().insert(out.len(), radix as u8));
            out.push((Tok::Int(n as i64), line));
        } else if c.is_ascii_digit() {
            let s = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            // `1.5`, `2e9`, `1.5e-3` are floats. Not `0..n` (a range), and
            // not the `0.1` in `pair.0.1` (two tuple positions).
            let after_dot = matches!(out.last(), Some((Tok::Sym("."), _)));
            let frac = b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(|c| c.is_ascii_digit());
            let mut j = if frac { i + 1 } else { i };
            while frac && j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if matches!(b.get(j), Some(b'e' | b'E')) {
                let k = if matches!(b.get(j + 1), Some(b'+' | b'-')) { j + 2 } else { j + 1 };
                if b.get(k).is_some_and(|c| c.is_ascii_digit()) {
                    j = k;
                    while j < b.len() && b[j].is_ascii_digit() {
                        j += 1;
                    }
                }
            }
            if j > i && !after_dot {
                let x = src[s..j].parse::<f64>().map_err(|_| format!("line {line}: `{}` is not a number", &src[s..j]))?;
                if !x.is_finite() {
                    return Err(format!("line {line}: `{}` is too large for a float", &src[s..j]));
                }
                out.push((Tok::Float(x), line));
                i = j;
                continue;
            }
            // (The smallest int has no positive: it is read whole, sign and all.)
            let least = &src[s..i] == "9223372036854775808" && matches!(out.last(), Some((Tok::Sym("-"), _)));
            let n = if least {
                i64::MIN
            } else {
                src[s..i].parse::<i64>().map_err(|_| format!("line {line}: integer `{}` does not fit in 64 bits", &src[s..i]))?
            };
            out.push((Tok::Int(n), line));
        } else if c == b'\'' {
            let (v, len) = match (b.get(i + 1), b.get(i + 2), b.get(i + 3)) {
                (Some(b'\\'), Some(x), Some(b'\'')) => {
                    let v = match x {
                        b'n' => b'\n',
                        b'r' => b'\r',
                        b't' => b'\t',
                        b'\'' => b'\'',
                        b'\\' => b'\\',
                        b'0' => 0,
                        _ => return Err(format!("line {line}: unknown escape in character (use \\n \\t \\' \\\\ \\0)")),
                    };
                    (v, 4)
                }
                (Some(&x), Some(b'\''), _) if x != b'\\' && x != b'\'' && x < 128 => (x, 3),
                _ => return Err(format!("line {line}: a character is one ASCII byte in single quotes, like 'a'; text uses double quotes")),
            };
            out.push((Tok::Char(v), line));
            i += len;
        } else if c == b'"' && b.get(i + 1) == Some(&b'"') && b.get(i + 2) == Some(&b'"') && src[i + 3..].split('\n').next().is_some_and(|rest| rest.trim().is_empty()) && src[i + 3..].contains('\n') {
            // A text of several lines: `"""` ends the line, the text's lines
            // follow, and a line of `"""` closes it. That last line's
            // indentation is taken off every line.
            let first = line;
            let body = &src[i + 3..];
            let mut at = body.find('\n').unwrap() + 1;
            let mut rows: Vec<&str> = Vec::new();
            let indent = loop {
                if at >= body.len() {
                    return Err(format!("line {first}: this text is never closed: end it with a line that is `\"\"\"` alone"));
                }
                let end = body[at..].find('\n').map_or(body.len(), |n| at + n);
                let row = &body[at..end];
                line += 1;
                if row.trim_start_matches([' ', '\t']).starts_with("\"\"\"") {
                    let indent = &row[..row.len() - row.trim_start_matches([' ', '\t']).len()];
                    at += indent.len() + 3;
                    break indent;
                }
                rows.push(row.strip_suffix('\r').unwrap_or(row));
                at = end + 1;
            };
            let mut s = Vec::new();
            for (n, row) in rows.iter().enumerate() {
                let at_line = first + 1 + n as u32;
                if n > 0 {
                    s.push(b'\n');
                }
                let row = match row.strip_prefix(indent) {
                    Some(r) => r,
                    None if row.trim().is_empty() => "",
                    None => return Err(format!("line {at_line}: a line of this text starts left of its closing `\"\"\"`; the closing line's indentation is what is taken off every line")),
                };
                s.extend(unescape(row, at_line)?);
            }
            i += 3 + at;
            block_end = Some(line);
            let s = String::from_utf8(s).map_err(|_| format!("line {first}: text literal is not valid UTF-8"))?;
            out.push((Tok::Str(s), first));
        } else if c == b'"' && b.get(i + 1) == Some(&b'"') && b.get(i + 2) == Some(&b'"') {
            let rest = src[i + 3..].split('\n').next().unwrap_or("");
            return Err(if rest.trim().is_empty() {
                format!("line {line}: this text is never closed: end it with a line that is `\"\"\"` alone")
            } else {
                format!("line {line}: `\"\"\"` starts a text of several lines and must end its line: the text's lines follow, then a line that is `\"\"\"` alone. For a text on one line use one `\"`")
            });
        } else if c == b'"' {
            i += 1;
            let mut s = Vec::new();
            loop {
                match b.get(i) {
                    None | Some(b'\n') => return Err(format!("line {line}: text literal is not closed")),
                    Some(b'"') => break,
                    Some(b'\\') => {
                        let e = match b.get(i + 1) {
                            Some(b'n') => b'\n',
                            Some(b'r') => b'\r',
                            Some(b't') => b'\t',
                            Some(b'"') => b'"',
                            Some(b'\\') => b'\\',
                            Some(b'0') => 0,
                            // `\x41`: one byte, below 80 (a text is UTF-8).
                            Some(b'x') => {
                                let hex = src.get(i + 2..i + 4).and_then(|h| u8::from_str_radix(h, 16).ok()).filter(|v| *v < 0x80);
                                match hex {
                                    Some(v) => {
                                        i += 2;
                                        v
                                    }
                                    None => return Err(format!("line {line}: `\\x` takes two hex digits below 80, like `\\x1f`; for any byte use `chr(n)`")),
                                }
                            }
                            _ => return Err(format!("line {line}: unknown escape (use \\n \\r \\t \\\" \\\\ \\0 \\x1f; for any other byte, `chr(n)`)")),
                        };
                        s.push(e);
                        i += 2;
                    }
                    Some(&x) => {
                        s.push(x);
                        i += 1;
                    }
                }
            }
            i += 1;
            let s = String::from_utf8(s).map_err(|_| format!("line {line}: text literal is not valid UTF-8"))?;
            out.push((Tok::Str(s), line));
        } else if c.is_ascii_alphabetic()
            || c == b'_'
            || (c == b'@' && b.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic()))
            // `#f12`, `#T7`: a definition by id, as the database stores references.
            || (c == b'#' && matches!(b.get(i + 1), Some(b'f' | b'T')) && b.get(i + 2).is_some_and(|n| n.is_ascii_digit()))
            // `::name`: a definition at the top level, from inside a scope.
            || (c == b':' && b.get(i + 1) == Some(&b':') && b.get(i + 2).is_some_and(|n| n.is_ascii_alphabetic() || *n == b'_'))
        {
            // `@name` always means the built-in, even if a definition has that name.
            let s = i;
            i += if c == b':' { 2 } else { 1 };
            // A name may be a path through scopes: `money::convert::to_cents`.
            loop {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                let more = b.get(i) == Some(&b':')
                    && b.get(i + 1) == Some(&b':')
                    && b.get(i + 2).is_some_and(|n| n.is_ascii_alphabetic() || *n == b'_');
                if !more {
                    break;
                }
                i += 2;
            }
            let word = &src[s..i];
            let top = braces == 0 && depth == 0 && matches!(out.last(), None | Some((Tok::Nl | Tok::Comment(_), _)));
            let rest = src[i..].trim_start_matches(' ');
            if top && (word == "crate" || (word == "rust" && (rest.starts_with("fn ") || rest.starts_with("type ")))) {
                raw_next = true;
            }
            out.push((Tok::Ident(word.to_string()), line));
        } else {
            let three = src.get(i..i + 3).and_then(|t| SYMS3.iter().find(|s| **s == t));
            let two = src.get(i..i + 2).and_then(|t| SYMS2.iter().find(|s| **s == t));
            let one = src.get(i..i + 1).and_then(|t| SYMS1.iter().find(|s| **s == t));
            if let Some(s) = three {
                out.push((Tok::Sym(s), line));
                i += 3;
            } else if let Some(s) = two {
                out.push((Tok::Sym(s), line));
                i += 2;
            } else if let Some(s) = one {
                match *s {
                    "(" | "[" => depth += 1,
                    ")" | "]" => depth -= 1,
                    "{" => braces += 1,
                    "}" => braces -= 1,
                    _ => {}
                }
                out.push((Tok::Sym(s), line));
                i += 1;
            } else {
                let ch = src[i..].chars().next().unwrap();
                let hint = match ch {
                    '~' => "; for every bit flipped, write `bit_not(x)`",
                    '\'' => "; text is written in double quotes",
                    _ => "",
                };
                return Err(format!("line {line}: unexpected character `{ch}`{hint}"));
            }
        }
    }
    out.push((Tok::Nl, line));
    out.push((Tok::Eof, line));
    Ok(out)
}

/// Finds the `}` that closes the Rust block opening at `open`, stepping over
/// Rust strings, characters and comments. Returns its position and the number
/// of line breaks inside.
fn rust_block(src: &str, open: usize) -> Option<(usize, u32)> {
    let b = src.as_bytes();
    let (mut i, mut depth, mut lines) = (open, 0i32, 0u32);
    while i < b.len() {
        match b[i] {
            b'\n' => lines += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((i, lines));
                }
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i + 1 < b.len() && b[i + 1] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let mut nest = 1;
                i += 2;
                while i < b.len() && nest > 0 {
                    if b[i] == b'\n' {
                        lines += 1;
                    }
                    if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
                        nest += 1;
                        i += 1;
                    } else if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                        nest -= 1;
                        i += 1;
                    }
                    i += 1;
                }
                continue;
            }
            b'"' => {
                // A raw string `r#"..."#` ends at `"` followed by its hashes.
                let mut hashes = 0;
                while i > hashes && b[i - 1 - hashes] == b'#' {
                    hashes += 1;
                }
                let raw = i > hashes && b[i - 1 - hashes] == b'r';
                i += 1;
                while i < b.len() {
                    if b[i] == b'\n' {
                        lines += 1;
                    }
                    if b[i] == b'\\' && !raw {
                        i += 1;
                    } else if b[i] == b'"' && (!raw || b[i + 1..].iter().take(hashes).filter(|c| **c == b'#').count() == hashes) {
                        break;
                    }
                    i += 1;
                }
            }
            // A character literal, as opposed to a lifetime.
            b'\'' => {
                if b.get(i + 1) == Some(&b'\\') {
                    i += 2;
                    while i < b.len() && b[i] != b'\'' {
                        i += 1;
                    }
                } else if b.get(i + 2) == Some(&b'\'') {
                    i += 2;
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

struct Parser {
    /// Comments passed over where no line ends, to be put above the
    /// statement or definition being read; and those inside brackets,
    /// with their lines.
    stray: Vec<String>,
    inner: Vec<(u32, String)>,
    toks: Vec<(Tok, u32)>,
    p: usize,
    /// Reading a field's name, which may be a word the language keeps for
    /// itself (`var`, `for`): a field is never where such a word can start
    /// anything.
    field: bool,
    /// Set by a `scope a::b` line: where the definitions after it go.
    scope: String,
    /// The type parameters of the function being read.
    tparams: Vec<String>,
}

fn ex(kind: EK, line: u32) -> Expr {
    Expr { kind, ty: Ty::Unit, line }
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.p].0
    }
    fn line(&self) -> u32 {
        self.toks[self.p].1
    }
    fn err<T>(&self, want: &str) -> R<T> {
        // Habits from other languages, met where they cannot be meant.
        let hint = match self.peek() {
            Tok::Ident(w) if w == "and" => "; `and` is written `&&`",
            Tok::Ident(w) if w == "or" => "; `or` is written `||`",
            Tok::Ident(w) if w == "not" => "; `not x` is written `!x`",
            Tok::Ident(w) if w == "elif" || w == "elsif" => "; write `else if`",
            Tok::Ident(w) if w == "then" || w == "do" => "; a block starts with `{`",
            Tok::Ident(w) if w == "in" && want.contains("end of the statement") => "; there is no `in` operator: for a map use `has(m, key)`, for a text `find(t, part) >= 0`, for a list a loop",
            Tok::Ident(w) if w == "if" && want.contains("end of the statement") => "; a value chosen by a condition is written `if c { a } else { b }`",
            Tok::Sym("(") if want.contains("end of the statement") || want == "`)`" || want == "`]`" || want == "`}`" || want == "`{`" => "; values have no methods: `x.f(y)` is written `f(x, y)` (`xs.len()` is `len(xs)`)",
            Tok::Sym(":") if want == "`{`" => "; a block is written `{ ... }`, not with `:`",
            _ => "",
        };
        Err(format!("line {}: expected {want}, found {}{hint}", self.line(), show(self.peek())))
    }
    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }
    fn is_kw(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Ident(x) if x == s)
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.is_sym(s) {
            self.p += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> R<()> {
        if self.eat(s) {
            Ok(())
        } else {
            self.err(&format!("`{s}`"))
        }
    }
    fn ident(&mut self, what: &str) -> R<String> {
        match self.peek().clone() {
            Tok::Ident(s) if reserved(&s) && !self.field => Err(format!("line {}: expected {what}, found `{s}`, which is a reserved word; choose another name", self.line())),
            Tok::Ident(s) => {
                if s.contains("::") {
                    return Err(format!("line {}: expected {what}, found the path `{s}`; only a definition's name may have `::` in it", self.line()));
                }
                self.p += 1;
                Ok(s)
            }
            _ => self.err(what),
        }
    }
    /// What an arm of a `match` names: a variant, or a constant, which may
    /// be in another scope.
    fn arm_name(&mut self, what: &str) -> R<String> {
        match self.peek().clone() {
            Tok::Ident(s) if s.contains("::") && !s.starts_with('@') && !s.starts_with('#') => {
                self.p += 1;
                Ok(s)
            }
            // (A statement where an arm should start: a brace is missing above.)
            Tok::Ident(s) if ["if", "let", "var", "for", "while", "return", "match", "break", "continue", "expect"].contains(&s.as_str()) => {
                self.err(&format!("{what} (a `match` above is still open here: a `}}` is probably missing before this line)"))
            }
            _ => self.ident(what),
        }
    }
    /// The name of a definition being declared: a plain name, or a path
    /// through scopes. Inside `scope a::b`, it is placed in that scope.
    fn def_name(&mut self, what: &str) -> R<String> {
        let line = self.line();
        let s = match self.peek().clone() {
            Tok::Ident(s) if !reserved(&s) => s,
            _ => return self.err(what),
        };
        self.p += 1;
        if s.starts_with("::") || s.starts_with('@') || s.starts_with('#') {
            return Err(format!("line {line}: expected {what}, found `{s}`"));
        }
        // Under `scope a::b`, a name already written `a::b::x` means that,
        // not `a::b::a::b::x`.
        let full = if self.scope.is_empty() || within(&s, &self.scope) { s } else { format!("{}::{s}", self.scope) };
        check_path(&full, true).map_err(|e| format!("line {line}: {e}"))?;
        Ok(full)
    }
    /// Skips line ends, comments and `;`.
    fn skip(&mut self) {
        while matches!(self.peek(), Tok::Nl | Tok::Comment(_)) || self.is_sym(";") {
            if let Tok::Comment(c) = self.peek().clone() {
                self.stray.push(c);
            }
            self.p += 1;
        }
    }
    fn skip_nl(&mut self) {
        while matches!(self.peek(), Tok::Nl | Tok::Comment(_)) {
            // (A comment where a statement or definition goes on: kept,
            // and put above it.)
            if let Tok::Comment(c) = self.peek().clone() {
                self.stray.push(c);
            }
            self.p += 1;
        }
    }

    /// The comments inside brackets on these lines, taken.
    fn inner(&mut self, from: u32, to: u32) -> Vec<String> {
        let mut out = Vec::new();
        self.inner.retain(|(l, c)| {
            let take = from <= *l && *l <= to;
            if take {
                out.push(c.clone());
            }
            !take
        });
        out
    }

    fn ty(&mut self) -> R<Ty> {
        if self.eat("(") {
            let mut parts = vec![self.ty()?];
            while self.eat(",") {
                parts.push(self.ty()?);
            }
            self.expect(")")?;
            if parts.len() < 2 {
                return Err(format!("line {}: a tuple type has two or more parts: `(int, text)`", self.line()));
            }
            return Ok(Ty::Tuple(parts));
        }
        if self.is_kw("fn") {
            self.p += 1;
            self.expect("(")?;
            let mut params = Vec::new();
            while !self.is_sym(")") {
                if matches!(self.peek(), Tok::Ident(s) if s == "mut") {
                    self.p += 1;
                    params.push(Ty::Mut(Box::new(self.ty()?)));
                } else {
                    params.push(self.ty()?);
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(")")?;
            let ret = if self.eat("->") { self.ty()? } else { Ty::Unit };
            return Ok(Ty::Fn(params, Box::new(ret)));
        }
        match self.peek().clone() {
            Tok::Ident(s) => {
                self.p += 1;
                Ok(match s.as_str() {
                    "int" => Ty::Int,
                    "float" => Ty::Float,
                    "big" => Ty::Big,
                    "result" if self.is_sym("[") => {
                        self.p += 1;
                        // (`result[ok, E]`: nothing to give, and an error that is an E.)
                        let t = if matches!(self.peek(), Tok::Ident(s) if s == "ok") && matches!(self.toks.get(self.p + 1).map(|t| &t.0), Some(Tok::Sym(s)) if *s == ",") {
                            self.p += 1;
                            Ty::Unit
                        } else {
                            self.ty()?
                        };
                        let e = if self.eat(",") { self.ty()? } else { Ty::Text };
                        self.expect("]")?;
                        Ty::Result(Box::new(t), Box::new(e))
                    }
                    "option" if self.is_sym("[") => {
                        self.p += 1;
                        let t = self.ty()?;
                        self.expect("]")?;
                        Ty::Opt(Box::new(t))
                    }
                    // (Success or an error, with no value.)
                    "result" => Ty::res(Ty::Unit),
                    "bool" => Ty::Bool,
                    "text" => Ty::Text,
                    "list" => {
                        self.expect("[")?;
                        let t = self.ty()?;
                        self.expect("]")?;
                        Ty::List(Box::new(t))
                    }
                    "map" => {
                        self.expect("[")?;
                        let k = self.ty()?;
                        self.expect(",")?;
                        let v = self.ty()?;
                        self.expect("]")?;
                        Ty::Map(Box::new(k), Box::new(v))
                    }
                    _ => match self.tparams.iter().position(|t| *t == s) {
                        Some(i) => Ty::Var(s, i),
                        // `Pair[int, text]`: a struct with type parameters.
                        None if self.is_sym("[") => {
                            self.p += 1;
                            let mut args = vec![self.ty()?];
                            while self.eat(",") {
                                args.push(self.ty()?);
                            }
                            self.expect("]")?;
                            Ty::Of(s, args)
                        }
                        None => Ty::Struct(s),
                    },
                })
            }
            _ => self.err("a type"),
        }
    }

    fn param(&mut self) -> R<Param> {
        // `mut name: type`: a parameter the function changes for its caller.
        // (`mut` on its own is still an ordinary name.)
        let mutable = matches!(self.peek(), Tok::Ident(s) if s == "mut") && matches!(self.toks.get(self.p + 1).map(|t| &t.0), Some(Tok::Ident(_)));
        if mutable {
            self.p += 1;
        }
        let name = self.ident("a name")?;
        // (Only the name is read as a field's: its type is read as any other.)
        let field = std::mem::take(&mut self.field);
        self.expect(":")?;
        let ty = self.ty()?;
        self.field = field;
        Ok(Param { name, ty, mutable })
    }

    fn raw(&mut self, what: &str) -> R<String> {
        match self.peek().clone() {
            Tok::Raw(s) => {
                self.p += 1;
                Ok(s)
            }
            _ => self.err(what),
        }
    }

    fn params(&mut self) -> R<Vec<Param>> {
        self.expect("(")?;
        let mut params = Vec::new();
        while !self.is_sym(")") {
            params.push(self.param()?);
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        Ok(params)
    }

    fn item(&mut self, doc: Vec<String>) -> R<Item> {
        let line = self.line();
        if self.is_kw("crate") {
            self.p += 1;
            let name = self.ident("a crate name")?;
            self.expect("=")?;
            let spec = self.raw("a version, like `crate regex = \"1\"`")?;
            return Ok(Item { name, doc, kind: ItemKind::Crate(spec), line });
        }
        // `test name { ... }`. `test` is not reserved: it starts a test only
        // here, where a definition is expected.
        if self.is_kw("test") && matches!(self.toks.get(self.p + 1), Some((Tok::Ident(_), _))) {
            self.p += 1;
            let name = self.def_name("a test name")?;
            let body = self.block()?;
            return Ok(Item { name, doc, kind: ItemKind::Test(FnDef { tparams: Vec::new(), params: Vec::new(), needs: 0, ret: Ty::Unit, body, nlocals: 0 }), line });
        }
        // `const name: type = literal`. (`const` is not reserved: it starts
        // a constant only here.)
        if self.is_kw("const") && matches!(self.toks.get(self.p + 1), Some((Tok::Ident(_), _))) && matches!(self.toks.get(self.p + 2), Some((Tok::Sym(":" | "::"), _))) {
            self.p += 1;
            let name = self.def_name("a constant's name")?;
            self.expect(":")?;
            let ty = self.ty()?;
            self.expect("=")?;
            let default = self.expr()?;
            return Ok(Item { name, doc, kind: ItemKind::Context { ty, default, mutable: false, constant: true }, line });
        }
        if self.is_kw("context") {
            self.p += 1;
            let mutable = matches!(self.peek(), Tok::Ident(s) if s == "mut") && matches!(self.toks.get(self.p + 1).map(|t| &t.0), Some(Tok::Ident(_)));
            if mutable {
                self.p += 1;
            }
            let name = self.def_name("a context name")?;
            self.expect(":")?;
            let ty = self.ty()?;
            self.expect("=")?;
            let default = self.expr()?;
            return Ok(Item { name, doc, kind: ItemKind::Context { ty, default, mutable, constant: false }, line });
        }
        if self.is_kw("rust") {
            self.p += 1;
            if self.is_kw("type") {
                self.p += 1;
                let name = self.def_name("a type name")?;
                self.expect("=")?;
                let path = self.raw("a Rust type, like `rust type Regex = regex::Regex`")?;
                return Ok(Item { name, doc, kind: ItemKind::RustType(path), line });
            }
            self.p += 1;
            let name = self.def_name("a function name")?;
            let params = self.params()?;
            let ret = if self.eat("->") { self.ty()? } else { Ty::Unit };
            let path = self.eat("=");
            let body = self.raw("a Rust body `{ ... }` or `= rust::path`")?;
            return Ok(Item { name, doc, kind: ItemKind::RustFn { params, ret, body, path }, line });
        }
        if self.is_kw("enum") {
            self.p += 1;
            let name = self.def_name("an enum name")?;
            // `enum Name[T] { ... }`: types chosen where it is used.
            if leaf(&name).starts_with('_') {
                return Err(format!("line {line}: a type's name starts with a capital letter, so `{}` cannot be one: a enum has no private form (say in its comment that it is internal)", leaf(&name)));
            }
            let tparams = self.type_params(line, "an enum", "enum", &name)?;
            self.tparams = tparams.clone();
            let variants = (|| {
                self.expect("{")?;
                let mut variants = Vec::new();
                loop {
                    self.skip_nl();
                    if self.eat("}") {
                        break;
                    }
                    let v = self.ident("a variant name")?;
                    self.field = true;
                    let fields = if self.is_sym("(") { self.params() } else { Ok(Vec::new()) };
                    self.field = false;
                    let fields = fields?;
                    variants.push((v, fields));
                    if !self.eat(",") && !matches!(self.peek(), Tok::Nl | Tok::Comment(_)) && !self.is_sym("}") {
                        return self.err("`,` or `}`");
                    }
                }
                Ok(variants)
            })();
            self.tparams.clear();
            let variants: Vec<(String, Vec<Param>)> = variants?;
            if let Some(t) = tparams.iter().enumerate().find(|(i, _)| !variants.iter().flat_map(|v| &v.1).any(|f| ty_mentions(&f.ty, *i))) {
                return Err(format!("line {line}: no variant of `{name}` holds a value of the type parameter `{}`; take it out", t.1));
            }
            return Ok(Item { name, doc, kind: ItemKind::Enum(variants), line });
        }
        if self.is_kw("fn") {
            self.p += 1;
            let name = self.def_name("a function name")?;
            // `fn name[T, U](...)`: types the caller chooses.
            let mut tparams = Vec::new();
            if self.eat("[") {
                while !self.is_sym("]") {
                    let t = self.ident("a name for a type, such as T")?;
                    if !t.as_bytes()[0].is_ascii_uppercase() {
                        return Err(format!("line {line}: a type parameter starts with a capital letter: `{t}`"));
                    }
                    tparams.push(t);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("]")?;
            }
            self.tparams = tparams.clone();
            let params = self.params();
            let ret = params.as_ref().ok().map(|_| if self.eat("->") { self.ty() } else { Ok(Ty::Unit) });
            // `where compare: fn(T, T) -> int, ...`: functions the caller's
            // types must come with. Each is a parameter, filled in by name.
            let mut needs: R<Vec<Param>> = Ok(Vec::new());
            if matches!(&ret, Some(Ok(_))) && self.is_kw("where") && matches!(self.toks.get(self.p + 1).map(|t| &t.0), Some(Tok::Ident(_))) {
                self.p += 1;
                needs = (|| {
                    let mut out: Vec<Param> = Vec::new();
                    loop {
                        let at = self.line();
                        let p = self.param()?;
                        if p.mutable || !matches!(p.ty, Ty::Fn(..)) {
                            return Err(format!("line {at}: what follows `where` names a function the types must come with: `where {}: fn(T, T) -> int`", p.name));
                        }
                        out.push(p);
                        if !self.eat(",") {
                            return Ok(out);
                        }
                    }
                })();
            }
            let body = match (&ret, &needs) {
                (Some(Ok(_)), Ok(_)) => Some(self.block()),
                _ => None,
            };
            self.tparams.clear();
            let (mut params, ret, needs) = (params?, ret.unwrap()?, needs?);
            let body = body.unwrap()?;
            if let Some(twice) = needs.iter().find(|n| params.iter().any(|p| p.name == n.name)) {
                return Err(format!("line {line}: `{}` after `where` is also the name of a parameter", twice.name));
            }
            let count = needs.len();
            params.extend(needs);
            Ok(Item { name, doc, kind: ItemKind::Fn(FnDef { tparams, params, needs: count, ret, body, nlocals: 0 }), line })
        } else if self.is_kw("struct") {
            self.p += 1;
            let name = self.def_name("a struct name")?;
            // `struct Name[T, U] { ... }`: types chosen where it is used.
            if leaf(&name).starts_with('_') {
                return Err(format!("line {line}: a type's name starts with a capital letter, so `{}` cannot be one: a struct has no private form (say in its comment that it is internal)", leaf(&name)));
            }
            let tparams = self.type_params(line, "a struct", "struct", &name)?;
            self.tparams = tparams.clone();
            let fields = (|| {
                self.expect("{")?;
                let mut fields = Vec::new();
                loop {
                    self.skip_nl();
                    if self.eat("}") {
                        break;
                    }
                    self.field = true;
                    let field = self.param();
                    self.field = false;
                    fields.push(field?);
                    if !self.eat(",") && !matches!(self.peek(), Tok::Nl | Tok::Comment(_)) && !self.is_sym("}") {
                        return self.err("`,` or `}`");
                    }
                }
                Ok(fields)
            })();
            self.tparams.clear();
            let fields: Vec<Param> = fields?;
            // (The parameters are read back from the fields, so each is used.)
            if let Some(t) = tparams.iter().enumerate().find(|(i, _)| !fields.iter().any(|f| ty_mentions(&f.ty, *i))) {
                return Err(format!("line {line}: no field of `{name}` uses the type parameter `{}`; take it out", t.1));
            }
            Ok(Item { name, doc, kind: ItemKind::Struct(fields), line })
        } else {
            self.err("`fn`, `struct`, `enum`, `rust fn`, `rust type` or `crate`")
        }
    }

    /// `[T, U]` after the name of a struct or an enum, if it is there.
    fn type_params(&mut self, line: u32, what: &str, kw: &str, name: &str) -> R<Vec<String>> {
        let mut tparams = Vec::new();
        if self.eat("[") {
            while !self.is_sym("]") {
                let t = self.ident("a name for a type, such as T")?;
                if !t.as_bytes()[0].is_ascii_uppercase() {
                    return Err(format!("line {line}: a type parameter starts with a capital letter: `{t}`"));
                }
                if tparams.contains(&t) {
                    return Err(format!("line {line}: type parameter `{t}` is listed twice"));
                }
                tparams.push(t);
                if !self.eat(",") {
                    break;
                }
            }
            self.expect("]")?;
            if tparams.is_empty() {
                return Err(format!("line {line}: `[]` after {what}'s name lists its type parameters: `{kw} {name}[T] {{ ... }}`"));
            }
        }
        Ok(tparams)
    }

    fn block(&mut self) -> R<Vec<Stmt>> {
        let open = self.line();
        self.expect("{")?;
        let mut out = Vec::new();
        // (Comments met on the way here belong to the statement around this block.)
        let around = std::mem::take(&mut self.stray);
        loop {
            while matches!(self.peek(), Tok::Nl) || self.is_sym(";") {
                self.p += 1;
            }
            // (A block inside brackets, as a function written in place has:
            // its comments on lines of their own.)
            let here = self.line();
            if here > open {
                for c in self.inner(open, here - 1) {
                    out.push(Stmt { kind: SK::Comment(c), line: here });
                }
            }
            if let Tok::Comment(c) = self.peek().clone() {
                out.push(Stmt { kind: SK::Comment(c), line: self.line() });
                self.p += 1;
                continue;
            }
            if self.eat("}") {
                let mut all = around;
                all.append(&mut self.stray);
                self.stray = all;
                return Ok(out);
            }
            let st = self.stmt()?;
            // Comments inside the statement, where no line ends (in
            // brackets, after an operator, before `else`), go above it.
            let mut within = std::mem::take(&mut self.stray);
            within.extend(self.inner(st.line, self.toks[self.p - 1].1));
            for c in within {
                out.push(Stmt { kind: SK::Comment(c), line: st.line });
            }
            // A comment after a statement on its line is kept on the line above it.
            if let Tok::Comment(c) = self.peek().clone() {
                if self.p > 0 && self.toks[self.p].1 == self.toks[self.p - 1].1 {
                    out.push(Stmt { kind: SK::Comment(c), line: st.line });
                    self.p += 1;
                }
            }
            out.push(st);
            if !matches!(self.peek(), Tok::Nl | Tok::Comment(_)) && !self.is_sym(";") && !self.is_sym("}") {
                return self.err("the end of the statement");
            }
        }
    }

    /// Whether an arm of a `match` starts here with a number or text (and
    /// so the `match` compares values, and is not on an enum).
    fn at_literal(&self) -> bool {
        matches!(self.peek(), Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::Char(_)) || self.is_sym("-") || self.is_kw("true") || self.is_kw("false")
    }

    /// The arms of a `match` on numbers or text: `1, 2 { ... }`,
    /// `"a" { ... }`, `else { ... }`. Each is given as the comparison it
    /// stands for and its body; the `match` is the `if` chain of them.
    fn literal_arms<T>(&mut self, subject: &Expr, mut body: impl FnMut(&mut Parser) -> R<T>) -> R<(Vec<(Expr, T, u32)>, Option<T>)> {
        if has_call(subject) {
            return Err(format!("line {}: a `match` on numbers or text compares its subject with each arm, so the subject cannot hold a call. Put it in a variable first: `let v = ...` then `match v {{ ... }}`", subject.line));
        }
        let (mut arms, mut els) = (Vec::new(), None);
        loop {
            self.skip();
            if self.eat("}") {
                break;
            }
            let line = self.line();
            if self.is_kw("else") {
                self.p += 1;
                if els.is_some() {
                    return Err(format!("line {line}: this `match` has two `else` arms"));
                }
                els = Some(body(self)?);
                continue;
            }
            if els.is_some() {
                return Err(format!("line {line}: `else` is the last arm"));
            }
            let mut cond: Option<Expr> = None;
            loop {
                if !self.at_literal() {
                    return self.err("a number or text to compare with (`1, 2 { ... }`), or `else`");
                }
                let neg = self.eat("-");
                let mut v = self.primary()?;
                if neg && !matches!(v.kind, EK::Int(i64::MIN)) {
                    v = ex(EK::Neg(Box::new(v)), line);
                }
                let same = ex(EK::Bin(Op::Eq, Box::new(subject.clone()), Box::new(v)), line);
                cond = Some(match cond {
                    Some(c) => ex(EK::Bin(Op::Or, Box::new(c), Box::new(same)), line),
                    None => same,
                });
                if !self.eat(",") {
                    break;
                }
                self.skip_nl();
            }
            if self.eat("=") {
                return Err(format!("line {line}: an arm is `1, 2 {{ ... }}`, with no `=>`"));
            }
            arms.push((cond.unwrap(), body(self)?, line));
        }
        Ok((arms, els))
    }

    /// What an arm or branch used as a value holds: an expression, or a
    /// `return`, which leaves the function instead of producing one.
    fn arm_value(&mut self) -> R<Expr> {
        if self.is_kw("break") || self.is_kw("continue") {
            let go_on = self.is_kw("continue");
            let line = self.line();
            self.p += 1;
            return Ok(ex(EK::Jump(go_on), line));
        }
        if !self.is_kw("return") {
            return self.expr();
        }
        let line = self.line();
        self.p += 1;
        self.skip_nl();
        let v = if self.is_sym("}") { None } else { Some(Box::new(self.expr()?)) };
        Ok(ex(EK::Leave(v), line))
    }

    fn stmt(&mut self) -> R<Stmt> {
        let line = self.line();
        let kw = match self.peek() {
            Tok::Ident(s) => s.clone(),
            _ => String::new(),
        };
        let kind = match kw.as_str() {
            "let" | "var" if matches!(self.toks.get(self.p + 1), Some((Tok::Sym("("), _))) => {
                self.p += 2;
                let mut names = Vec::new();
                loop {
                    names.push((self.ident("a name")?, 0));
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
                self.expect("=")?;
                SK::LetTuple { names, mutable: kw == "var", init: self.expr()? }
            }
            "let" | "var" => {
                self.p += 1;
                let name = self.ident("a name")?;
                let ty = if self.eat(":") { Some(self.ty()?) } else { None };
                self.expect("=")?;
                let init = self.expr()?;
                SK::Let { name, mutable: kw == "var", ty, init, slot: 0 }
            }
            "if" => return self.if_stmt(),
            // `expect condition`, unless it is an assignment to a variable of that name.
            "expect" if !matches!(self.toks.get(self.p + 1), Some((Tok::Sym("="), _))) => {
                self.p += 1;
                SK::Expect(self.expr()?)
            }
            // `with name = value { ... }`. `with` is not reserved: it is this
            // statement only when a name and `=` follow.
            "with" if matches!(self.toks.get(self.p + 1), Some((Tok::Ident(_), _))) && matches!(self.toks.get(self.p + 2), Some((Tok::Sym("="), _))) => {
                self.p += 1;
                let Tok::Ident(name) = self.peek().clone() else { unreachable!() };
                self.p += 2;
                let value = self.expr()?;
                // `with a = 1, b = 2 { ... }` sets several: it is the same
                // as one `with` inside another, and is stored that way.
                let mut more = Vec::new();
                while self.eat(",") {
                    let line = self.line();
                    let Tok::Ident(n) = self.peek().clone() else { return self.err("a context's name") };
                    self.p += 1;
                    self.expect("=")?;
                    more.push((n, self.expr()?, line));
                }
                let mut body = self.block()?;
                for (n, v, line) in more.into_iter().rev() {
                    body = vec![Stmt { kind: SK::With { name: n, id: 0, value: v, body }, line }];
                }
                SK::With { name, id: 0, value, body }
            }
            "match" => {
                self.p += 1;
                let mutable = matches!(self.peek(), Tok::Ident(s) if s == "mut") && !matches!(self.toks.get(self.p + 1).map(|t| &t.0), Some(Tok::Sym(s)) if *s == "{");
                if mutable {
                    self.p += 1;
                }
                let subject = self.expr()?;
                self.expect("{")?;
                self.skip();
                if self.at_literal() {
                    if mutable {
                        return Err(format!("line {line}: `match mut` is for an enum; a `match` on numbers or text changes nothing"));
                    }
                    let (arms, els) = self.literal_arms(&subject, |p| p.block())?;
                    // The `if` chain it stands for.
                    let mut rest = els.unwrap_or_default();
                    for (c, body, aline) in arms.into_iter().rev() {
                        rest = vec![Stmt { kind: SK::If(c, body, rest), line: aline }];
                    }
                    return Ok(match rest.pop() {
                        Some(s) if rest.is_empty() && matches!(s.kind, SK::If(..)) => s,
                        other => Stmt { kind: SK::If(ex(EK::Bool(true), line), other.into_iter().chain(rest).collect(), Vec::new()), line },
                    });
                }
                let (mut arms, mut els) = (Vec::new(), None);
                loop {
                    self.skip();
                    if self.eat("}") {
                        break;
                    }
                    let line = self.line();
                    if self.is_kw("else") {
                        self.p += 1;
                        els = Some(self.block()?);
                        continue;
                    }
                    let variant = self.arm_name("a variant name or `else`")?;
                    let mut binds = Vec::new();
                    if self.eat("(") {
                        while !self.is_sym(")") {
                            binds.push((self.ident("a name for the field")?, 0));
                            if !self.eat(",") {
                                break;
                            }
                        }
                        self.expect(")")?;
                    }
                    // `A, B(x) { ... }`: one body for several variants, stored
                    // as an arm each.
                    let mut also: Vec<(String, Vec<(String, usize)>)> = Vec::new();
                    while self.eat(",") {
                        self.skip_nl();
                        let v = self.arm_name("another variant name")?;
                        let mut b = Vec::new();
                        if self.eat("(") {
                            while !self.is_sym(")") {
                                b.push((self.ident("a name for the field")?, 0));
                                if !self.eat(",") {
                                    break;
                                }
                            }
                            self.expect(")")?;
                        }
                        also.push((v, b));
                    }
                    if self.eat("=") {
                        return Err(format!("line {line}: an arm is `Variant(a, b) {{ ... }}`, with no `=>`"));
                    }
                    let body = self.block()?;
                    arms.push(Arm { variant, binds, tys: Vec::new(), tag: 0, body: body.clone(), line });
                    for (variant, binds) in also {
                        arms.push(Arm { variant, binds, tys: Vec::new(), tag: 0, body: body.clone(), line });
                    }
                }
                SK::Match { subject, arms, els, mutable }
            }
            "while" => {
                self.p += 1;
                let c = self.expr()?;
                SK::While(c, self.block()?)
            }
            // `for (a, b) in pairs { ... }` is `for each_a_b in pairs` whose
            // body starts `let (a, b) = each_a_b`.
            "for" if matches!(self.toks.get(self.p + 1), Some((Tok::Sym("("), _))) => {
                self.p += 2;
                let mut names = Vec::new();
                loop {
                    names.push((self.ident("a name")?, 0));
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
                if !self.is_kw("in") {
                    return self.err("`in`");
                }
                self.p += 1;
                let list = self.expr()?;
                let var = each_name(&names);
                let mut body = self.block()?;
                let init = ex(EK::Local(var.clone(), 0), line);
                body.insert(0, Stmt { kind: SK::LetTuple { names, mutable: false, init }, line });
                SK::ForEach { var, slot: 0, list, body }
            }
            "for" => {
                self.p += 1;
                let var = self.ident("a loop variable name")?;
                if !self.is_kw("in") {
                    return self.err("`in`");
                }
                self.p += 1;
                let lo = self.expr()?;
                if self.eat("..") {
                    let hi = self.expr()?;
                    SK::For { var, slot: 0, lo, hi, body: self.block()? }
                } else {
                    SK::ForEach { var, slot: 0, list: lo, body: self.block()? }
                }
            }
            "return" => {
                self.p += 1;
                if matches!(self.peek(), Tok::Nl | Tok::Comment(_)) || self.is_sym("}") || self.is_sym(";") {
                    SK::Return(None)
                } else {
                    SK::Return(Some(self.expr()?))
                }
            }
            "break" => {
                self.p += 1;
                SK::Break
            }
            "continue" => {
                self.p += 1;
                SK::Continue
            }
            _ => {
                let start = self.p;
                let e = self.expr()?;
                let compound = match self.peek() {
                    Tok::Sym("+=") => Some(Ok(Op::Add)),
                    Tok::Sym("-=") => Some(Ok(Op::Sub)),
                    Tok::Sym("*=") => Some(Ok(Op::Mul)),
                    Tok::Sym("/=") => Some(Ok(Op::Div)),
                    Tok::Sym("%=") => Some(Ok(Op::Mod)),
                    Tok::Sym("|=") => Some(Err("@bit_or")),
                    Tok::Sym("&=") => Some(Err("@bit_and")),
                    Tok::Sym("^=") => Some(Err("@bit_xor")),
                    Tok::Sym("<<=") => Some(Err("@shift_left")),
                    Tok::Sym(">>=") => Some(Err("@shift_right")),
                    _ => None,
                };
                if let Some(op) = compound {
                    if !matches!(e.kind, EK::Local(..) | EK::Index(..) | EK::Field(..)) {
                        return Err(format!("line {line}: only a variable, `list[i]` or `value.field` can be assigned to"));
                    }
                    // `a += b` is stored as `a = a + b`, which reads the target
                    // twice. A call in the target would then happen twice.
                    if has_call(&e) {
                        return Err(format!(
                            "line {line}: the left side of a compound assignment is evaluated twice, so it cannot contain a call; put the index or value in a `let` first"
                        ));
                    }
                    let after = self.p + 1;
                    self.p = start;
                    let again = self.expr()?;
                    self.p = after;
                    let rhs = self.expr()?;
                    match op {
                        Ok(op) => SK::Assign(e, ex(EK::Bin(op, Box::new(again), Box::new(rhs)), line)),
                        Err(name) => SK::Assign(e, ex(EK::Call(name.into(), vec![again, rhs], Callee::Unresolved), line)),
                    }
                } else if self.eat("=") {
                    if matches!(e.kind, EK::Tuple(..)) {
                        return Err(format!(
                            "line {line}: several variables cannot be assigned at once; take the parts with `let (x, y) = ...` and assign each (`a = x`)"
                        ));
                    }
                    if !matches!(e.kind, EK::Local(..) | EK::Index(..) | EK::Field(..)) {
                        return Err(format!("line {line}: only a variable, `list[i]` or `value.field` can be assigned to"));
                    }
                    SK::Assign(e, self.expr()?)
                } else {
                    SK::Expr(e)
                }
            }
        };
        Ok(Stmt { kind, line })
    }

    fn if_stmt(&mut self) -> R<Stmt> {
        let line = self.line();
        self.p += 1;
        let c = self.expr()?;
        let then = self.block()?;
        let (save, strays) = (self.p, self.stray.len());
        self.skip_nl();
        let els = if self.is_kw("else") {
            self.p += 1;
            if self.is_kw("if") {
                vec![self.if_stmt()?]
            } else {
                self.block()?
            }
        } else {
            self.p = save;
            self.stray.truncate(strays);
            Vec::new()
        };
        Ok(Stmt { kind: SK::If(c, then, els), line })
    }

    fn expr(&mut self) -> R<Expr> {
        self.bin(1)
    }

    fn bin(&mut self, min: u8) -> R<Expr> {
        let mut l = self.unary()?;
        loop {
            // (Bit operators bind as in Rust and Python: tighter than a
            // comparison, looser than `+`; `<<` tightest, then `&`, `^`, `|`.
            // Each is the built-in of that name.)
            let (op, prec) = match self.peek() {
                Tok::Sym(s) => match *s {
                    "||" => (Ok(Op::Or), 1),
                    "&&" => (Ok(Op::And), 2),
                    "==" => (Ok(Op::Eq), 3),
                    "!=" => (Ok(Op::Ne), 3),
                    "<" => (Ok(Op::Lt), 3),
                    "<=" => (Ok(Op::Le), 3),
                    ">" => (Ok(Op::Gt), 3),
                    ">=" => (Ok(Op::Ge), 3),
                    "|" => (Err("@bit_or"), 4),
                    "^" => (Err("@bit_xor"), 5),
                    "&" => (Err("@bit_and"), 6),
                    "<<" => (Err("@shift_left"), 7),
                    ">>" => (Err("@shift_right"), 7),
                    "+" => (Ok(Op::Add), 8),
                    "-" => (Ok(Op::Sub), 8),
                    "*" => (Ok(Op::Mul), 9),
                    "/" => (Ok(Op::Div), 9),
                    "%" => (Ok(Op::Mod), 9),
                    _ => break,
                },
                _ => break,
            };
            if prec < min {
                break;
            }
            let line = self.line();
            self.p += 1;
            self.skip_nl();
            let r = self.bin(prec + 1)?;
            l = match op {
                Ok(op) => ex(EK::Bin(op, Box::new(l), Box::new(r)), line),
                Err(name) => ex(EK::Call(name.into(), vec![l, r], Callee::Unresolved), line),
            };
        }
        Ok(l)
    }

    fn unary(&mut self) -> R<Expr> {
        let line = self.line();
        if self.eat("-") {
            let v = self.unary()?;
            if matches!(v.kind, EK::Int(i64::MIN)) {
                return Ok(v);
            }
            return Ok(ex(EK::Neg(Box::new(v)), line));
        }
        if self.eat("!") {
            return Ok(ex(EK::Not(Box::new(self.unary()?)), line));
        }
        let mut e = self.primary()?;
        loop {
            let line = self.line();
            if self.eat("?") {
                e = ex(EK::Try(Box::new(e)), line);
            } else if self.eat(".") {
                // `.name` is a struct field; `.0`, `.1` are tuple positions.
                let f = match self.peek().clone() {
                    Tok::Int(n) => {
                        self.p += 1;
                        n.to_string()
                    }
                    _ => {
                        self.field = true;
                        let f = self.ident("a field name");
                        self.field = false;
                        f?
                    }
                };
                e = ex(EK::Field(Box::new(e), f, 0), line);
            } else if self.eat("[") {
                let i = self.expr()?;
                self.expect("]")?;
                e = ex(EK::Index(Box::new(e), Box::new(i)), line);
            } else if self.is_sym("(") && matches!(e.kind, EK::Field(..) | EK::Index(..) | EK::Call(..)) {
                // Calling what a field, an item or a call gives: a function
                // value. (Stored as a call of `@apply` on it.)
                self.p += 1;
                let mut args = vec![e];
                while !self.is_sym(")") {
                    args.push(self.expr()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
                e = ex(EK::Call("@apply".into(), args, Callee::Unresolved), line);
            } else {
                return Ok(e);
            }
        }
    }

    fn primary(&mut self) -> R<Expr> {
        let line = self.line();
        // `|a, b| expr`, and `|| expr` for a function of nothing.
        if self.is_sym("|") || self.is_sym("||") {
            let mut params = Vec::new();
            if !self.eat("||") {
                self.p += 1;
                loop {
                    let name = self.ident("a parameter name")?;
                    let ty = if self.eat(":") { Some(self.ty()?) } else { None };
                    params.push((name, ty, 0));
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("|")?;
            }
            let braced = self.is_sym("{");
            let body = self.expr().map_err(|e| if braced { format!("{e} (a lambda's body is one expression, and `{{` here starts a map: for several statements, write a function and call it)") } else { e })?;
            return Ok(ex(EK::Lambda(Box::new(Lambda { params, body, captures: Vec::new(), inner: Vec::new(), nlocals: 0, index: 0 })), line));
        }
        match self.peek().clone() {
            Tok::Int(n) => {
                let radix = RADIX.with(|r| r.borrow().get(&self.p).copied());
                self.p += 1;
                Ok(ex(radix.map_or(EK::Int(n), |r| EK::Hex(n, r)), line))
            }
            Tok::Float(x) => {
                self.p += 1;
                Ok(ex(EK::Float(x), line))
            }
            // `int(x)` and `float(x)` convert; elsewhere these words are types.
            Tok::Ident(s) if (s == "int" || s == "float") && matches!(self.toks.get(self.p + 1), Some((Tok::Sym("("), _))) => {
                self.p += 2;
                let arg = self.expr()?;
                self.expect(")")?;
                Ok(ex(EK::Call(s, vec![arg], Callee::Unresolved), line))
            }
            Tok::Char(c) => {
                self.p += 1;
                Ok(ex(EK::Char(c), line))
            }
            Tok::Ident(s) if s == "if" => {
                self.p += 1;
                let c = self.expr()?;
                let branch = |p: &mut Parser| -> R<Expr> {
                    p.expect("{")?;
                    p.skip_nl();
                    let v = p.arm_value()?;
                    p.skip_nl();
                    if !p.is_sym("}") {
                        return Err(format!("line {}: as a value, each branch of `if` is one expression: `if c {{ a }} else {{ b }}`. (An `if` statement cannot come before the value of a `match` arm: only `let` lines and calls can; do that work before the `match` or in a function)", p.line()));
                    }
                    p.p += 1;
                    Ok(v)
                };
                let a = branch(self)?;
                if !self.is_kw("else") {
                    return self.err("`else` (an `if` used as a value needs both branches; where a block must end in a value, as an arm of a `match` used as a value does, an `if` that only acts cannot be its last line: put the value after it)");
                }
                self.p += 1;
                let b = if self.is_kw("if") { self.primary()? } else { branch(self)? };
                Ok(ex(EK::IfElse(Box::new(c), Box::new(a), Box::new(b)), line))
            }
            Tok::Ident(s) if s == "match" => {
                self.p += 1;
                let subject = self.expr()?;
                self.expect("{")?;
                let one = |p: &mut Parser| -> R<Vec<Stmt>> {
                    p.expect("{")?;
                    p.skip_nl();
                    // `let`s and calls, then the value.
                    let mut body = Vec::new();
                    loop {
                        let line = p.line();
                        if p.is_kw("let") || p.is_kw("var") {
                            body.push(p.stmt()?);
                            p.skip();
                            continue;
                        }
                        for kw in ["if", "for", "while", "with", "expect"] {
                            if p.is_kw(kw) && kw != "if" {
                                return Err(format!("line {line}: in an arm of a `match` used as a value, what comes before the value may be `let` lines and calls, not `{kw}`; do that work before the `match`, or in a function"));
                            }
                        }
                        let v = p.arm_value()?;
                        p.skip();
                        body.push(Stmt { kind: SK::Expr(v), line });
                        if p.is_sym("}") {
                            break;
                        }
                        if !matches!(body.last().map(|s| &s.kind), Some(SK::Expr(Expr { kind: EK::Call(..) | EK::Try(_), .. }))) {
                            return Err(format!("line {}: in an arm of a `match` used as a value, the last line is the value, and what comes before it may be `let` lines and calls: `A(n) {{ let m = n * 2; m + 1 }}`. (If the `match` was meant to end above this line, a `}}` is missing there.)", p.line()));
                        }
                    }
                    p.p += 1;
                    Ok(body)
                };
                self.skip();
                if self.at_literal() {
                    let (arms, els) = self.literal_arms(&subject, |p| {
                        let line = p.line();
                        let mut b = one(p)?;
                        if b.len() > 1 {
                            return Err(format!("line {line}: an arm of a `match` on numbers or text, used as a value, is one expression; name what you need before the `match`"));
                        }
                        let Some(Stmt { kind: SK::Expr(v), .. }) = b.pop() else { unreachable!() };
                        Ok(v)
                    })?;
                    let Some(mut rest) = els else {
                        return Err(format!("line {line}: a `match` on numbers or text, used as a value, needs an `else {{ ... }}` arm for every other value"));
                    };
                    for (c, v, aline) in arms.into_iter().rev() {
                        rest = ex(EK::IfElse(Box::new(c), Box::new(v), Box::new(rest)), aline);
                    }
                    return Ok(rest);
                }
                let (mut arms, mut els) = (Vec::new(), None);
                loop {
                    self.skip();
                    if self.eat("}") {
                        break;
                    }
                    let aline = self.line();
                    if self.is_kw("else") {
                        self.p += 1;
                        els = Some(one(self)?);
                        continue;
                    }
                    let variant = self.arm_name("a variant name or `else`")?;
                    let mut binds = Vec::new();
                    if self.eat("(") {
                        while !self.is_sym(")") {
                            binds.push((self.ident("a name for the field")?, 0));
                            if !self.eat(",") {
                                break;
                            }
                        }
                        self.expect(")")?;
                    }
                    // `A, B(x) { ... }`: one body for several variants, stored
                    // as an arm each.
                    let mut also: Vec<(String, Vec<(String, usize)>)> = Vec::new();
                    while self.eat(",") {
                        self.skip_nl();
                        let v = self.arm_name("another variant name")?;
                        let mut b = Vec::new();
                        if self.eat("(") {
                            while !self.is_sym(")") {
                                b.push((self.ident("a name for the field")?, 0));
                                if !self.eat(",") {
                                    break;
                                }
                            }
                            self.expect(")")?;
                        }
                        also.push((v, b));
                    }
                    let body = one(self)?;
                    arms.push(Arm { variant, binds, tys: Vec::new(), tag: 0, body: body.clone(), line: aline });
                    for (variant, binds) in also {
                        arms.push(Arm { variant, binds, tys: Vec::new(), tag: 0, body: body.clone(), line: aline });
                    }
                }
                Ok(ex(EK::Match(Box::new(Stmt { kind: SK::Match { subject, arms, els, mutable: false }, line })), line))
            }
            Tok::Str(s) => {
                self.p += 1;
                Ok(ex(EK::Str(s, Cell::new(0)), line))
            }
            Tok::Sym("{") => {
                self.p += 1;
                let mut entries = Vec::new();
                loop {
                    self.skip_nl();
                    if self.eat("}") {
                        break;
                    }
                    let k = self.expr()?;
                    self.expect(":")?;
                    entries.push((k, self.expr()?));
                    self.skip_nl();
                    if !self.eat(",") && !self.is_sym("}") {
                        return self.err("`,` or `}`");
                    }
                }
                Ok(ex(EK::MapLit(entries), line))
            }
            Tok::Ident(s) if s == "true" || s == "false" => {
                self.p += 1;
                Ok(ex(EK::Bool(s == "true"), line))
            }
            Tok::Ident(s) if !reserved(&s) => {
                self.p += 1;
                if self.eat("(") {
                    let mut args = Vec::new();
                    while !self.is_sym(")") {
                        args.push(self.expr()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                    self.expect(")")?;
                    Ok(ex(EK::Call(s, args, Callee::Unresolved), line))
                } else if is_type_name(&s) && self.is_sym(".") {
                    self.p += 1;
                    let v = self.ident("a variant name")?;
                    let mut args = Vec::new();
                    if self.eat("(") {
                        while !self.is_sym(")") {
                            args.push(self.expr()?);
                            if !self.eat(",") {
                                break;
                            }
                        }
                        self.expect(")")?;
                    }
                    Ok(ex(EK::Variant(s, v, args, 0), line))
                } else if is_type_name(&s) && self.is_sym("{") {
                    self.p += 1;
                    let mut fields = Vec::new();
                    loop {
                        self.skip_nl();
                        if self.eat("}") {
                            break;
                        }
                        self.field = true;
                        let f = self.ident("a field name");
                        self.field = false;
                        let f = f?;
                        self.expect(":")?;
                        fields.push((f, self.expr()?, 0));
                        self.skip_nl();
                        if !self.eat(",") && !self.is_sym("}") {
                            return self.err("`,` or `}`");
                        }
                    }
                    Ok(ex(EK::StructLit(s, fields), line))
                } else {
                    Ok(ex(EK::Local(s, 0), line))
                }
            }
            Tok::Sym("(") => {
                self.p += 1;
                let e = self.expr()?;
                if self.eat(",") {
                    let mut parts = vec![e];
                    while !self.is_sym(")") {
                        parts.push(self.expr()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                    self.expect(")")?;
                    if parts.len() < 2 {
                        return Err(format!("line {line}: a tuple has two or more parts; `(x,)` is not one"));
                    }
                    return Ok(ex(EK::Tuple(parts), line));
                }
                self.expect(")")?;
                Ok(e)
            }
            Tok::Sym("[") => {
                self.p += 1;
                let mut items = Vec::new();
                while !self.is_sym("]") {
                    items.push(self.expr()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect("]")?;
                Ok(ex(EK::ListLit(items), line))
            }
            Tok::Sym("+") | Tok::Sym("-") if matches!(self.toks.get(self.p.wrapping_sub(1)), Some((Tok::Sym("+" | "-"), _))) => {
                Err(format!("line {line}: there is no `++` or `--`; write `x += 1` or `x -= 1`"))
            }
            _ => self.err("an expression"),
        }
    }
}

/// Types are capitalised; in stored text a type may also be written `#T<id>`.
fn is_type_name(s: &str) -> bool {
    leaf(s).as_bytes()[0].is_ascii_uppercase() || s.starts_with("#T")
}

/// Whether a word cannot be the name of a variable, parameter or field. The
/// names of types that only ever appear where a type is expected (`text`,
/// `list`, `map`, `bool`) can be: `let text = read()` is too natural to refuse.
fn reserved(s: &str) -> bool {
    KEYWORDS.contains(&s) && !matches!(s, "text" | "list" | "map" | "bool")
}

/// The last part of a path: `to_cents` in `money::convert::to_cents`.
pub fn leaf(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// The scope a name is in: `money::convert` for `money::convert::to_cents`,
/// and the empty text for a name at the top level.
pub fn scope_of(name: &str) -> &str {
    name.rsplit_once("::").map_or("", |(scope, _)| scope)
}

/// Whether `name` is in `scope` or in a scope inside it.
pub fn within(name: &str, scope: &str) -> bool {
    scope.is_empty() || name.strip_prefix(scope).is_some_and(|rest| rest.starts_with("::"))
}

/// Checks a path through scopes. Scope names start with a lower-case letter,
/// so that only the last part says whether the path names a type. With
/// `def`, the last part is a definition's name and may be capitalised.
pub fn check_path(path: &str, def: bool) -> R<()> {
    let parts: Vec<&str> = path.split("::").collect();
    for (i, part) in parts.iter().enumerate() {
        let last = def && i + 1 == parts.len();
        let ok = !part.is_empty()
            && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            && !part.as_bytes()[0].is_ascii_digit()
            && (last || !part.as_bytes()[0].is_ascii_uppercase())
            && !reserved(part);
        if !ok {
            let why = if reserved(part) {
                format!(": `{part}` is a reserved word")
            } else if !last && part.as_bytes().first().is_some_and(|c| c.is_ascii_uppercase()) {
                ": a scope's name starts with a lower-case letter".to_string()
            } else {
                String::new()
            };
            return Err(format!("`{path}` is not a valid {}{why}", if def { "name" } else { "scope" }));
        }
    }
    Ok(())
}

/// The id in a stored reference such as `#f12` or `#T7`.
pub fn ref_id(name: &str) -> Option<usize> {
    name.strip_prefix("#f").or_else(|| name.strip_prefix("#T"))?.parse().ok()
}

pub fn has_call(e: &Expr) -> bool {
    match &e.kind {
        // (A bit operator is a built-in that does nothing but work out a number.)
        EK::Call(n, args, _) if matches!(n.as_str(), "@bit_and" | "@bit_or" | "@bit_xor" | "@shift_left" | "@shift_right") => args.iter().any(has_call),
        // (`some(x)` only makes a value.)
        EK::Call(n, args, _) if matches!(n.as_str(), "some" | "ok" | "err") => args.iter().any(has_call),
        EK::Call(..) => true,
        EK::Field(o, _, _) => has_call(o),
        EK::Index(l, i) => has_call(l) || has_call(i),
        EK::Bin(_, l, r) => has_call(l) || has_call(r),
        EK::Neg(v) | EK::Not(v) => has_call(v),
        EK::IfElse(c, a, b) => has_call(c) || has_call(a) || has_call(b),
        EK::Match(_) => true,
        EK::Flag(_) => false,
        EK::Tuple(parts) | EK::ListLit(parts) => parts.iter().any(has_call),
        EK::Variant(_, _, args, _) => args.iter().any(has_call),
        EK::StructLit(_, fields) => fields.iter().any(|f| has_call(&f.1)),
        EK::MapLit(entries) => entries.iter().any(|(k, v)| has_call(k) || has_call(v)),
        EK::Try(_) | EK::Leave(_) | EK::Jump(_) | EK::Lambda(_) => true,
        _ => false,
    }
}

thread_local! {
    /// For the text last given to `parse_items`: the comments that a blank
    /// line set apart from any definition (the first line of each run, and
    /// how many lines). They belong to nothing, and are not kept.
    pub static APART: std::cell::RefCell<Vec<(u32, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// From the last `parse_items`: each `derive json Name` line's type (in
    /// full) and line.
    pub static DERIVES: std::cell::RefCell<Vec<(String, u32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Parses any number of definitions. Comment lines directly above a
/// definition are kept as its documentation.
pub fn parse_items(src: &str) -> R<Vec<Item>> {
    APART.with(|a| a.borrow_mut().clear());
    DERIVES.with(|d| d.borrow_mut().clear());
    let mut p = Parser { toks: lex(src)?, p: 0, field: false, scope: String::new(), tparams: Vec::new(), stray: Vec::new(), inner: Vec::new() };
    p.inner = INNER.with(|c| std::mem::take(&mut *c.borrow_mut()));
    // `n // 2` is integer division in Python and a comment here, which
    // would quietly store `n`. A comment after code that is just a number is
    // taken to be that mistake.
    for w in p.toks.windows(2) {
        if let ((before, l1), (Tok::Comment(c), l2)) = (&w[0], &w[1]) {
            let c = c.trim();
            // Only a number: `// last` after a field is an ordinary comment.
            let bare = !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit() || b == b'.');
            if l1 == l2 && bare && !matches!(before, Tok::Nl | Tok::Comment(_) | Tok::Sym("{") | Tok::Sym("}") | Tok::Sym(",")) {
                return Err(format!(
                    "line {l2}: `// {c}` after code is a comment, so the line would end before it; whole-number division is written `/`. (If a comment is meant, put a word in it.)"
                ));
            }
        }
    }
    let mut items = Vec::new();
    // The line the previous definition ended on: a comment there trails that
    // definition and is not documentation for the next.
    let mut ended = 0;
    loop {
        let mut doc = Vec::new();
        let mut lines: Vec<u32> = Vec::new();
        loop {
            match p.peek().clone() {
                Tok::Nl => p.p += 1,
                Tok::Sym(";") => p.p += 1,
                Tok::Comment(c) => {
                    if p.line() != ended {
                        // (A comment of several lines is one token.)
                        lines.push(p.line() + c.matches('\n').count() as u32);
                        doc.push(c);
                    } else if let Some(last) = items.last_mut() {
                        // At the end of a definition's last line: its own,
                        // moved above it as one after any line of code is.
                        let last: &mut Item = last;
                        last.doc.push(c);
                    }
                    p.p += 1;
                }
                _ => break,
            }
        }
        // Documentation is the comment directly above: one that a blank
        // line sets apart (a heading for a group, say) is nobody's.
        // (One above a `scope` line heads the scope, not a definition.)
        let mut next = if matches!(p.peek(), Tok::Eof) { u32::MAX } else if p.is_kw("scope") { 0 } else { p.line() };
        let mut keep = doc.len();
        while keep > 0 && lines[keep - 1] + 1 == next {
            keep -= 1;
            next = lines[keep] - doc[keep].matches('\n').count() as u32;
        }
        if keep > 0 {
            let first = lines[0] - doc[0].matches('\n').count() as u32;
            APART.with(|a| a.borrow_mut().push((first, keep)));
            doc.drain(..keep);
        }
        if matches!(p.peek(), Tok::Eof) {
            return Ok(items);
        }
        // `scope a::b` places the definitions that follow in that scope;
        // `scope` alone goes back to the top level.
        if p.is_kw("scope") && matches!(p.toks.get(p.p + 1), Some((Tok::Ident(_) | Tok::Nl | Tok::Eof | Tok::Comment(_), _))) {
            let line = p.line();
            p.p += 1;
            p.scope = match p.peek().clone() {
                Tok::Ident(s) => {
                    p.p += 1;
                    check_path(&s, false).map_err(|e| format!("line {line}: {e}"))?;
                    s
                }
                _ => String::new(),
            };
            if !matches!(p.peek(), Tok::Nl | Tok::Eof | Tok::Comment(_)) {
                return p.err("the end of the line after `scope NAME`");
            }
            continue;
        }
        // `derive json Name, Other`: definitions the tool writes (see `derive`).
        if p.is_kw("derive") && matches!(p.toks.get(p.p + 1), Some((Tok::Ident(w), _)) if w == "json") && matches!(p.toks.get(p.p + 2), Some((Tok::Ident(_), _))) {
            let line = p.line();
            p.p += 2;
            loop {
                let name = p.def_name("the name of a struct or enum")?;
                DERIVES.with(|d| d.borrow_mut().push((name, line)));
                if !p.eat(",") {
                    break;
                }
            }
            if !matches!(p.peek(), Tok::Nl | Tok::Eof | Tok::Comment(_)) {
                return p.err("the end of the line after `derive json NAME`");
            }
            continue;
        }
        let from = p.line();
        items.push(p.item(doc)?);
        ended = p.toks[p.p - 1].1;
        // (Comments among a definition's fields, variants or parameters.)
        let mut within = std::mem::take(&mut p.stray);
        within.extend(p.inner(from, ended));
        items.last_mut().unwrap().doc.extend(within);
    }
}
