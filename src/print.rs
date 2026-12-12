//! Two renderings of the same tree.
//!
//! * the stored form: explicit, canonical, and what `put` accepts back;
//! * the reading view: Python-like, with everything the compiler needs but a
//!   reader does not (binding types, resolved builtin names) left out.

use crate::syntax::*;

pub fn op_str(op: Op, py: bool) -> &'static str {
    match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => if py { "//" } else { "/" },
        Op::Mod => "%",
        Op::Eq => "==",
        Op::Ne => "!=",
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Gt => ">",
        Op::Ge => ">=",
        Op::And => if py { "and" } else { "&&" },
        Op::Or => if py { "or" } else { "||" },
    }
}

fn prec(op: Op) -> u8 {
    match op {
        Op::Or => 1,
        Op::And => 2,
        Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => 3,
        Op::Add | Op::Sub => 8,
        Op::Mul | Op::Div | Op::Mod => 9,
    }
}

fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\0' => o.push_str("\\0"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

thread_local! {
    /// The names of the variables and parameters of the definition being
    /// printed. A built-in called where one of them has its name keeps
    /// its `@`: without it the text, put back, would call the variable.
    static BOUND: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

fn bind(params: &[Param], body: &[Stmt]) {
    let names = std::cell::RefCell::new(std::collections::HashSet::new());
    for p in params {
        names.borrow_mut().insert(p.name.clone());
    }
    crate::check::walk(
        body,
        &mut |e| {
            if let EK::Lambda(l) = &e.kind {
                names.borrow_mut().extend(l.params.iter().map(|p| p.0.clone()));
            }
        },
        &mut |s| match &s.kind {
            SK::Let { name, .. } => {
                names.borrow_mut().insert(name.clone());
            }
            SK::For { var, .. } | SK::ForEach { var, .. } => {
                names.borrow_mut().insert(var.clone());
            }
            SK::LetTuple { names: ns, .. } => names.borrow_mut().extend(ns.iter().map(|n| n.0.clone())),
            SK::Match { arms, .. } => names.borrow_mut().extend(arms.iter().flat_map(|a| a.binds.iter().map(|b| b.0.clone()))),
            _ => {}
        },
    );
    BOUND.with(|b| *b.borrow_mut() = names.into_inner());
}

fn bound(name: &str) -> bool {
    BOUND.with(|b| b.borrow().contains(name))
}

thread_local! {
    /// While a signature is being printed: it is one line, whatever it holds.
    static ONE_LINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A text of two lines or more, as a block: `"""`, its lines, `"""`. Each
/// line starts with a mark that the statement being printed turns into its
/// indentation.
fn text_block(s: &str) -> Option<String> {
    let rows: Vec<&str> = s.split('\n').collect();
    if rows.len() < 2 || s.len() < 24 || rows.iter().filter(|r| !r.is_empty()).count() < 2 {
        return None;
    }
    let mut o = String::from("\"\"\"\n");
    for row in rows {
        if row.is_empty() {
            o.push('\n');
            continue;
        }
        o.push('\x01');
        let quotes = row.contains("\"\"\"");
        let last = row.len().saturating_sub(1);
        for (i, c) in row.char_indices() {
            match c {
                '\r' => o.push_str("\\r"),
                '\t' => o.push_str("\\t"),
                '"' if quotes => o.push_str("\\\""),
                '\\' => o.push_str("\\\\"),
                '\0' => o.push_str("\\0"),
                // (A space that ends a line would be lost to an editor.)
                ' ' if i == last => o.push_str("\\x20"),
                c if (c as u32) < 0x20 || c as u32 == 0x7f => o.push_str(&format!("\\x{:02x}", c as u32)),
                c => o.push(c),
            }
        }
        o.push('\n');
    }
    o.push_str("\x01\"\"\"");
    Some(o)
}

pub struct Pr<'a> {
    /// Maps the name of a definition to what is printed for it. The identity
    /// for people; ids when hashing, so that a rename changes no hash.
    pub namer: &'a dyn Fn(&str) -> String,
    pub py: bool,
    pub doc: bool,
    /// Print the short spellings (`+` on text, `len`, `m[k]`) in place of
    /// the stored ones (`text_concat`, `list_len`, `map_get`).
    pub sugar: bool,
    /// Whether a definition has this name. A built-in that a definition
    /// shadows keeps its `@` in the short form so the text means the same
    /// when it is written back.
    pub user: &'a dyn Fn(&str) -> bool,
}

fn nobody(_: &str) -> bool {
    false
}

fn same(n: &str) -> String {
    n.to_string()
}

/// The explicit form the database keeps.
pub fn stored() -> Pr<'static> {
    Pr { namer: &same, py: false, doc: true, sugar: false, user: &nobody }
}

/// The stored form with the short spellings put back: what a model reads and edits.
pub fn short() -> Pr<'static> {
    Pr { namer: &same, py: false, doc: true, sugar: true, user: &nobody }
}

/// The Python-like view for people.
pub fn reading() -> Pr<'static> {
    Pr { namer: &same, py: true, doc: true, sugar: true, user: &nobody }
}

pub fn short_name(n: &str) -> Option<&'static str> {
    Some(match n {
        "print_int" | "print_text" | "print_bool" => "print",
        "list_len" | "text_len" | "map_len" => "len",
        "int_to_text" | "bool_to_text" | "any_to_text" => "str",
        "map_has" => "has",
        "starts_at" => "starts_with",
        "map_get_or" => "get",
        "map_remove" => "remove",
        "map_keys" => "keys",
        "map_values" => "values",
        "text_contains" | "list_contains" => "contains",
        "list_index_of" => "index_of",
        "sum_ints" | "sum_floats" => "sum",
        "sorted_ints" | "sorted_texts" | "sorted_floats" => "sorted",
        "unique_ints" | "unique_texts" => "unique",
        "min_ints" | "min_floats" => "min",
        "max_ints" | "max_floats" => "max",
        "sort_ints" | "sort_texts" | "sort_floats" => "sort",
        "order_ints" | "order_texts" | "order_floats" => "order",
        "fields_on" => "fields",
        "print_float" | "print_big" => "print",
        "float_to_text" | "big_to_text" => "str",
        "int_to_float" => "float",
        "float_to_int" => "int",
        "int_to_big" => "big",
        "big_to_int" => "to_int",
        "float_abs" | "big_abs" => "abs",
        "float_min" => "min",
        "float_max" => "max",
        _ => return None,
    })
}

/// `float_add` and `big_lt` are how `a + b` and `a < b` are stored.
fn wide_op(bare: &str) -> Option<Op> {
    let suffix = bare.strip_prefix("float_").or_else(|| bare.strip_prefix("big_"))?;
    Some(match suffix {
        "add" => Op::Add,
        "sub" => Op::Sub,
        "mul" => Op::Mul,
        "div" => Op::Div,
        "mod" => Op::Mod,
        "lt" => Op::Lt,
        "le" => Op::Le,
        "gt" => Op::Gt,
        "ge" => Op::Ge,
        "eq" => Op::Eq,
        "ne" => Op::Ne,
        _ => return None,
    })
}

fn char_lit(c: u8) -> Option<String> {
    Some(match c {
        b'\n' => "'\\n'".into(),
        b'\r' => "'\\r'".into(),
        b'\t' => "'\\t'".into(),
        b'\'' => "'\\''".into(),
        b'\\' => "'\\\\'".into(),
        0 => "'\\0'".into(),
        32..=126 => format!("'{}'", c as char),
        _ => return None,
    })
}

impl<'a> Pr<'a> {
    pub fn ty(&self, t: &Ty) -> String {
        match t {
            Ty::List(t) => format!("list[{}]", self.ty(t)),
            Ty::Map(k, v) => format!("{}[{}, {}]", if self.py { "dict" } else { "map" }, self.ty(k), self.ty(v)),
            Ty::Struct(n) => (self.namer)(n),
            Ty::Of(n, args) => format!("{}[{}]", (self.namer)(n), args.iter().map(|t| self.ty(t)).collect::<Vec<_>>().join(", ")),
            Ty::Result(t, e) if **t == Ty::Unit && **e == Ty::Text => "result".to_string(),
            Ty::Result(t, e) if **e == Ty::Text => format!("result[{}]", self.ty(t)),
            Ty::Result(t, e) if **t == Ty::Unit => format!("result[ok, {}]", self.ty(e)),
            Ty::Result(t, e) => format!("result[{}, {}]", self.ty(t), self.ty(e)),
            Ty::Opt(t) => format!("option[{}]", self.ty(t)),
            Ty::Mut(t) => format!("mut {}", self.ty(t)),
            Ty::Var(n, _) => n.clone(),
            Ty::Fn(ps, r) => {
                let parts: Vec<String> = ps.iter().map(|t| self.ty(t)).collect();
                if self.py {
                    format!("Callable[[{}], {}]", parts.join(", "), self.ty(r))
                } else if **r == Ty::Unit {
                    format!("fn({})", parts.join(", "))
                } else {
                    format!("fn({}) -> {}", parts.join(", "), self.ty(r))
                }
            }
            Ty::Tuple(ts) => {
                let parts: Vec<String> = ts.iter().map(|t| self.ty(t)).collect();
                if self.py { format!("tuple[{}]", parts.join(", ")) } else { format!("({})", parts.join(", ")) }
            }
            Ty::Big if self.py => "int".into(),
            Ty::Text if self.py => "str".into(),
            Ty::Unit if self.py => "None".into(),
            t => t.to_string(),
        }
    }

    fn wrap(s: String, p: u8, min: u8) -> String {
        if p < min {
            format!("({s})")
        } else {
            s
        }
    }

    fn infix(&self, op: Op, l: &Expr, r: &Expr, min: u8) -> String {
        let p = prec(op);
        Self::wrap(format!("{} {} {}", self.expr(l, p), op_str(op, self.py), self.expr(r, p + 1)), p, min)
    }

    pub fn expr(&self, e: &Expr, min: u8) -> String {
        match &e.kind {
            // (The smallest int has no decimal form that reads back: its
            // digits alone do not fit.)
            EK::Int(i64::MIN) => "0x8000000000000000".to_string(),
            EK::Int(n) => n.to_string(),
            EK::Hex(n, 2) => format!("0b{:b}", *n as u64),
            EK::Hex(n, _) => format!("0x{:x}", *n as u64),
            EK::Bool(b) => match (self.py, *b) {
                (true, true) => "True".into(),
                (true, false) => "False".into(),
                (false, b) => b.to_string(),
            },
            EK::Str(s, _) => match text_block(s) {
                Some(block) if !self.py && !ONE_LINE.with(|f| f.get()) => block,
                _ => quote(s),
            },
            EK::Local(n, _) => n.clone(),
            EK::Context(n, _, _) => (self.namer)(n),
            EK::Char(c) => match (char_lit(*c), self.py) {
                (Some(l), false) => l,
                (Some(l), true) => format!("ord({l})"),
                (None, _) => c.to_string(),
            },
            // Hidden; never written.
            EK::Flag(_) => String::new(),
            // The checker's mark on an argument: written as the argument.
            EK::Call(n, args, _) if n == "@held" && args.len() == 1 => self.expr(&args[0], min),
            EK::Call(n, args, callee) => {
                let shown: Vec<Expr> = args.iter().filter(|a| !matches!(a.kind, EK::Flag(_))).cloned().collect();
                let args = &shown;
                // Equality on a type parameter is always written `==`: the
                // hidden argument it carries is not for writing.
                // So is equality on whole values: beside it an empty `[]`
                // takes its type from the other side.
                if (n == "@eq_any" || n == "@eq") && args.len() == 2 {
                    return self.infix(Op::Eq, &args[0], &args[1], min);
                }
                if n == "@list_concat" && args.len() == 2 {
                    return self.infix(Op::Add, &args[0], &args[1], min);
                }
                // print(a, b): kept as one text joined with spaces.
                if self.sugar && n == "@print_text" && args.len() == 1 {
                    let mut parts: Vec<&Expr> = Vec::new();
                    let mut at = &args[0];
                    while let EK::Call(c, two, _) = &at.kind {
                        if c != "@text_concat" || two.len() != 2 { break }
                        parts.push(&two[1]);
                        at = &two[0];
                    }
                    parts.push(at);
                    parts.reverse();
                    let space = |x: &Expr| matches!(&x.kind, EK::Str(t, _) if t == " ");
                    if parts.len() >= 3 && parts.len() % 2 == 1 && parts.iter().enumerate().all(|(i, x)| (i % 2 == 1) == space(x)) {
                        let shown: Vec<String> = parts.iter().step_by(2).map(|x| match &x.kind {
                            EK::Call(c, inner, _) if matches!(c.as_str(), "@int_to_text" | "@bool_to_text" | "@float_to_text" | "@big_to_text" | "@any_to_text") && !inner.is_empty() => self.expr(&inner[0], 1),
                            _ => self.expr(x, 1),
                        }).collect();
                        let name = if !self.py && ((self.user)("print") || bound("print")) { "@print" } else { "print" };
                        return format!("{name}({})", shown.join(", "));
                    }
                }
                if self.sugar && args.len() == 2 && (n == "@text_concat" || n == "@list_concat" || n == "@text_eq" || n == "@eq") {
                    let op = if n == "@text_concat" || n == "@list_concat" { Op::Add } else { Op::Eq };
                    return self.infix(op, &args[0], &args[1], min);
                }
                if let (true, Some(bare)) = (self.sugar, n.strip_prefix('@')) {
                    if let (Some(op), 2) = (wide_op(bare), args.len()) {
                        // Division on floats is real division, also in the reading view.
                        let s = format!(
                            "{} {} {}",
                            self.expr(&args[0], prec(op)),
                            if op == Op::Div && bare.starts_with("float") { "/" } else { op_str(op, self.py) },
                            self.expr(&args[1], prec(op) + 1)
                        );
                        return Self::wrap(s, prec(op), min);
                    }
                    if (bare == "float_neg" || bare == "big_neg") && args.len() == 1 {
                        return Self::wrap(format!("-{}", self.expr(&args[0], 10)), 10, min);
                    }
                }
                // The bit operators are the built-ins of these names.
                if self.sugar && args.len() == 2 {
                    let bit = match n.as_str() {
                        "@bit_or" => Some(("|", 4)),
                        "@bit_xor" => Some(("^", 5)),
                        "@bit_and" => Some(("&", 6)),
                        "@shift_left" => Some(("<<", 7)),
                        "@shift_right" => Some((">>", 7)),
                        _ => None,
                    };
                    if let Some((sym, p)) = bit {
                        return Self::wrap(format!("{} {sym} {}", self.expr(&args[0], p), self.expr(&args[1], p + 1)), p, min);
                    }
                }
                if self.sugar && args.len() == 2 && n == "@map_get" {
                    return format!("{}[{}]", self.expr(&args[0], 11), self.expr(&args[1], 1));
                }
                // Calling what an expression gives.
                if n.starts_with("@apply") {
                    let rest: Vec<String> = args[1..].iter().map(|a| self.expr(a, 1)).collect();
                    return format!("{}({})", self.expr(&args[0], 11), rest.join(", "));
                }
                let name = match n.strip_prefix('@') {
                    // Called through a local variable: not a definition's name.
                    None if matches!(callee, Callee::Local(_)) => n.clone(),
                    None => (self.namer)(n),
                    Some(bare) if self.sugar => {
                        let short = short_name(bare).unwrap_or(bare);
                        if !self.py && ((self.user)(short) || bound(short)) { format!("@{short}") } else { short.to_string() }
                    }
                    Some(_) => n.clone(),
                };
                // (`str` of a whole value: its second argument is the
                // checker's, a description of the type.)
                let args = if self.sugar && n == "@any_to_text" { &args[..1] } else { &args[..] };
                let a: Vec<String> = args.iter().map(|a| self.expr(a, 1)).collect();
                format!("{name}({})", a.join(", "))
            }
            EK::Field(o, f, _) => match crate::check::part_name(f) {
                // A name a `match mut` arm gave to this field.
                Some(name) => name.to_string(),
                None => format!("{}.{f}", self.expr(o, 11)),
            },
            EK::Index(l, i) => format!("{}[{}]", self.expr(l, 11), self.expr(i, 1)),
            EK::Bin(op, l, r) => {
                // `text_cmp(a, b) < 0` is how `a < b` on text is stored.
                if let (true, EK::Call(n, args, _), EK::Int(0)) = (self.sugar, &l.kind, &r.kind) {
                    if (n == "@text_cmp" || n == "@cmp") && args.len() == 2 && matches!(op, Op::Lt | Op::Le | Op::Gt | Op::Ge) {
                        return self.infix(*op, &args[0], &args[1], min);
                    }
                }
                self.infix(*op, l, r, min)
            }
            EK::Neg(v) => Self::wrap(format!("-{}", self.expr(v, 10)), 10, min),
            EK::Not(v) => {
                if let EK::Call(n, args, _) = &v.kind {
                    let shown: Vec<&Expr> = args.iter().filter(|a| !matches!(a.kind, EK::Flag(_))).collect();
                    if (n == "@eq_any" || n == "@eq" || (self.sugar && n == "@text_eq")) && shown.len() == 2 {
                        return self.infix(Op::Ne, shown[0], shown[1], min);
                    }
                }
                if self.py {
                    Self::wrap(format!("not {}", self.expr(v, 10)), 2, min)
                } else {
                    Self::wrap(format!("!{}", self.expr(v, 10)), 10, min)
                }
            }
            EK::StructLit(n, fields) => {
                let name = (self.namer)(n);
                if self.py {
                    let f: Vec<String> = fields.iter().map(|(k, v, _)| format!("{k}={}", self.expr(v, 1))).collect();
                    format!("{name}({})", f.join(", "))
                } else {
                    let f: Vec<String> = fields.iter().map(|(k, v, _)| format!("{k}: {}", self.expr(v, 1))).collect();
                    if f.is_empty() { format!("{name} {{}}") } else { format!("{name} {{ {} }}", f.join(", ")) }
                }
            }
            EK::ListLit(items) => {
                let a: Vec<String> = items.iter().map(|a| self.expr(a, 1)).collect();
                format!("[{}]", a.join(", "))
            }
            EK::MapLit(entries) => {
                let a: Vec<String> = entries.iter().map(|(k, v)| format!("{}: {}", self.expr(k, 1), self.expr(v, 1))).collect();
                format!("{{{}}}", a.join(", "))
            }
            EK::Float(x) => format!("{x:?}"),
            EK::Tuple(parts) => {
                let a: Vec<String> = parts.iter().map(|a| self.expr(a, 1)).collect();
                format!("({})", a.join(", "))
            }
            EK::Try(v) => self.asked(v),
            EK::Leave(Some(v)) => format!("return {}", self.expr(v, 1)),
            EK::Leave(None) => "return".to_string(),
            EK::Jump(go_on) => if *go_on { "continue" } else { "break" }.to_string(),
            EK::Lambda(l) => {
                let params: Vec<String> = l
                    .params
                    .iter()
                    .map(|p| match &p.1 {
                        Some(t) => format!("{}: {}", p.0, self.ty(t)),
                        None => p.0.clone(),
                    })
                    .collect();
                // (A built-in named where a function is wanted, `map(ws, len)`,
                // is kept as `|__a0| len(__a0)`: written as the name again.)
                if self.sugar && !params.is_empty() && params.len() <= 6 && l.params.iter().enumerate().all(|(i, p)| p.0 == format!("__a{i}")) {
                    let body = self.expr(&l.body, 0);
                    let names: Vec<&str> = l.params.iter().map(|p| p.0.as_str()).collect();
                    if let Some(name) = body.strip_suffix(&format!("({})", names.join(", "))) {
                        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':') {
                            return name.to_string();
                        }
                    }
                }
                let head = if params.is_empty() { "||".to_string() } else { format!("|{}|", params.join(", ")) };
                Self::wrap(format!("{head} {}", self.expr(&l.body, 0)), 1, min)
            }
            // An option is `some(v)` or `none`.
            EK::Variant(en, v, args, _) if en == "option" => {
                if v == "None" {
                    return "none".to_string();
                }
                let mark = if !self.py && (!self.sugar || (self.user)("some")) { "@" } else { "" };
                format!("{mark}some({})", self.expr(&args[0], 1))
            }
            // A result is built with `ok(v)` or `err(message)`.
            EK::Variant(en, v, args, _) if en == "result" => {
                let name = if v == "Ok" { "ok" } else { "err" };
                let mark = if !self.py && (!self.sugar || (self.user)(name)) { "@" } else { "" };
                let a: Vec<String> = args.iter().filter(|a| a.ty != Ty::Unit || v != "Ok").map(|a| self.expr(a, 1)).collect();
                format!("{mark}{name}({})", a.join(", "))
            }
            EK::Variant(en, v, args, _) => {
                let a: Vec<String> = args.iter().map(|a| self.expr(a, 1)).collect();
                let tail = if args.is_empty() { String::new() } else { format!("({})", a.join(", ")) };
                format!("{}.{v}{tail}", (self.namer)(en))
            }
            EK::IfElse(c, a, b) => {
                if self.py {
                    Self::wrap(format!("{} if {} else {}", self.expr(a, 2), self.expr(c, 2), self.expr(b, 1)), 0, min)
                } else {
                    // A nested `else if` is printed back as one chain.
                    let tail = match b.kind {
                        EK::IfElse(..) => self.expr(b, 0),
                        _ => format!("{{ {} }}", self.expr(b, 1)),
                    };
                    // It starts with `if` and ends with `}`, so it never needs parentheses.
                    format!("if {} {{ {} }} else {tail}", self.expr(c, 1), self.expr(a, 1))
                }
            }
            EK::FnRef(n, _) => (self.namer)(n),
            EK::Match(s) => {
                let SK::Match { subject, arms, els, .. } = &s.kind else { unreachable!() };
                // (`x?` on an option is the `match` that it means.)
                if arms.len() == 2 && (arms[0].binds.first().is_some_and(|b| b.0 == "?") || arms[1].binds.first().is_some_and(|b| b.0 == "?e")) {
                    return self.asked(subject);
                }
                // (What comes before an arm's value: `let`s and calls.)
                let value = |body: &[Stmt]| {
                    let mut parts = Vec::new();
                    for st in body {
                        let mut text = String::new();
                        // (On one line, so a text in it is not a block.)
                        let was = ONE_LINE.with(|f| f.replace(true));
                        self.stmt(st, 0, "", &mut text);
                        ONE_LINE.with(|f| f.set(was));
                        parts.push(text.trim_end().replace('\n', " "));
                    }
                    parts.join("; ")
                };
                let mut parts: Vec<String> = Vec::new();
                let mut heads: Vec<String> = Vec::new();
                for (i, arm) in arms.iter().enumerate() {
                    let names: Vec<&str> = arm.binds.iter().map(|b| b.0.as_str()).collect();
                    let binds = if names.is_empty() { String::new() } else { format!("({})", names.join(", ")) };
                    heads.push(format!("{}{binds}", arm.variant));
                    let body = value(&arm.body);
                    if self.sugar && !self.py && arms.get(i + 1).is_some_and(|next| value(&next.body) == body) {
                        continue;
                    }
                    parts.push(format!("{} {{ {body} }}", heads.join(", ")));
                    heads.clear();
                }
                if let Some(body) = els {
                    parts.push(format!("else {{ {} }}", value(body)));
                }
                format!("match {} {{ {} }}", self.expr(subject, 1), parts.join(" "))
            }
        }
    }

    /// `x?`. A `match` or `if` before the `?` keeps its brackets.
    fn asked(&self, v: &Expr) -> String {
        let inner = self.expr(v, 11);
        let whole = (inner.starts_with("match ") || inner.starts_with("if ")) && !inner.ends_with('?');
        if whole { format!("({inner})?") } else { format!("{inner}?") }
    }

    /// The right-hand side of a statement. A list too long for one line is
    /// written one item to a line, so that a table of data can be read, and
    /// changed a line at a time.
    /// For `target = target OP more`: the operator and `more`.
    fn compound<'e>(&self, target: &Expr, v: &'e Expr) -> Option<(&'static str, &'e Expr)> {
        self.compound_at(&self.expr(target, 1), v)
    }

    fn compound_at<'e>(&self, t: &str, v: &'e Expr) -> Option<(&'static str, &'e Expr)> {
        let (l, r) = match &v.kind {
            EK::Bin(_, l, r) => (&**l, &**r),
            EK::Call(_, args, _) if args.len() == 2 => (&args[0], &args[1]),
            _ => return None,
        };
        if self.expr(l, 20) != t {
            return None;
        }
        let whole = self.expr(v, 1);
        let rest = whole.strip_prefix(t)?.strip_prefix(' ')?;
        let sym = ["+", "-", "*", "/", "%", "|", "&", "^"].into_iter().find(|s| rest.strip_prefix(s).is_some_and(|x| x.starts_with(' ')))?;
        Some((sym, r))
    }

    fn rhs(&self, e: &Expr, pad: &str, before: usize) -> String {
        let flat = self.expr(e, 1);
        let EK::ListLit(items) = &e.kind else { return flat };
        if self.py || items.len() < 2 || pad.len() + before + flat.len() <= 100 {
            return flat;
        }
        let mut out = String::from("[\n");
        for item in items {
            out.push_str(&format!("{pad}  {},\n", self.expr(item, 1)));
        }
        out.push_str(&format!("{pad}]"));
        out
    }

    /// A block's statements as text, for telling whether two are the same.
    pub fn body_text(&self, body: &[Stmt]) -> String {
        let mut out = String::new();
        self.block(body, 0, &mut out);
        out
    }

    fn block(&self, body: &[Stmt], ind: usize, out: &mut String) {
        let pad = if self.py { "    " } else { "  " }.repeat(ind);
        if self.py && body.is_empty() {
            out.push_str(&format!("{pad}pass\n"));
        }
        for s in body {
            self.stmt(s, ind, &pad, out);
        }
    }

    fn stmt(&self, s: &Stmt, ind: usize, pad: &str, out: &mut String) {
        let mut text = String::new();
        self.stmt_as(s, ind, pad, &mut text);
        // (The lines of a text of several lines, under this statement.)
        if text.contains('\x01') {
            text = text.replace('\x01', &format!("{pad}  "));
        }
        out.push_str(&text);
    }

    fn stmt_as(&self, s: &Stmt, ind: usize, pad: &str, out: &mut String) {
        let py = self.py;
        let (open, close) = if py { (":", String::new()) } else { (" {", format!("{pad}}}\n")) };
        match &s.kind {
            SK::Let { name, mutable, ty, init, .. } => {
                let v = self.rhs(init, &pad, name.len() + 12);
                if py {
                    out.push_str(&format!("{pad}{name} = {v}\n"));
                } else {
                    let kw = if *mutable { "var" } else { "let" };
                    let t = ty.as_ref().map(|t| format!(": {}", self.ty(t))).unwrap_or_default();
                    out.push_str(&format!("{pad}{kw} {name}{t} = {v}\n"));
                }
            }
            // `a = a + b` is how `a += b` is kept, and is shown as that again.
            SK::Assign(target, v) if !py && self.sugar && !has_call(target) && self.compound(target, v).is_some() => {
                let (sym, more) = self.compound(target, v).unwrap();
                let t = self.expr(target, 1);
                out.push_str(&format!("{pad}{t} {sym}= {}\n", self.rhs(more, &pad, t.len() + 4)));
            }
            SK::Assign(t, v) => {
                let t = self.expr(t, 1);
                out.push_str(&format!("{pad}{t} = {}\n", self.rhs(v, &pad, t.len() + 3)));
            }
            SK::If(..) => {
                let mut cur = s;
                let mut first = true;
                loop {
                    let SK::If(c, t, f) = &cur.kind else { unreachable!() };
                    let kw = match (first, py) {
                        (true, _) => format!("{pad}if"),
                        (false, true) => format!("{pad}elif"),
                        (false, false) => format!("{pad}}} else if"),
                    };
                    out.push_str(&format!("{kw} {}{open}\n", self.expr(c, 1)));
                    self.block(t, ind + 1, out);
                    first = false;
                    if f.len() == 1 && matches!(f[0].kind, SK::If(..)) {
                        cur = &f[0];
                        continue;
                    }
                    if !f.is_empty() {
                        out.push_str(&if py { format!("{pad}else:\n") } else { format!("{pad}}} else {{\n") });
                        self.block(f, ind + 1, out);
                    }
                    break;
                }
                out.push_str(&close);
            }
            SK::Expect(c) => out.push_str(&format!("{pad}expect {}\n", self.expr(c, 1))),
            SK::Comment(c) => {
                let mark = if py { "#" } else { "//" };
                out.push_str(format!("{pad}{mark} {c}").trim_end());
                out.push('\n');
            }
            SK::With { name, value, body, .. } => {
                out.push_str(&format!("{pad}with {} = {}{open}\n", (self.namer)(name), self.expr(value, 1)));
                self.block(body, ind + 1, out);
                out.push_str(&close);
            }
            SK::While(c, body) => {
                out.push_str(&format!("{pad}while {}{open}\n", self.expr(c, 1)));
                self.block(body, ind + 1, out);
                out.push_str(&close);
            }
            SK::For { var, lo, hi, body, .. } => {
                if py {
                    let range = match lo.kind {
                        EK::Int(0) => format!("range({})", self.expr(hi, 1)),
                        _ => format!("range({}, {})", self.expr(lo, 1), self.expr(hi, 1)),
                    };
                    out.push_str(&format!("{pad}for {var} in {range}:\n"));
                } else {
                    out.push_str(&format!("{pad}for {var} in {}..{} {{\n", self.expr(lo, 1), self.expr(hi, 1)));
                }
                self.block(body, ind + 1, out);
                out.push_str(&close);
            }
            SK::LetTuple { names, mutable, init } => {
                let list: Vec<&str> = names.iter().map(|n| n.0.as_str()).collect();
                let v = self.expr(init, 1);
                if py {
                    out.push_str(&format!("{pad}{} = {v}\n", list.join(", ")));
                } else {
                    out.push_str(&format!("{pad}{} ({}) = {v}\n", if *mutable { "var" } else { "let" }, list.join(", ")));
                }
            }
            SK::Match { subject, arms, els, mutable } => {
                let inner = if py { "    " } else { "  " }.repeat(ind + 1);
                out.push_str(&format!("{pad}match {}{}{open}\n", if *mutable { "mut " } else { "" }, self.expr(subject, 1)));
                // Arms next to each other with the same body are written
                // as one: `A, B(x) { ... }`.
                let mut heads: Vec<String> = Vec::new();
                for (i, arm) in arms.iter().enumerate() {
                    let names: Vec<&str> = arm.binds.iter().map(|b| b.0.as_str()).collect();
                    let binds = if names.is_empty() { String::new() } else { format!("({})", names.join(", ")) };
                    heads.push(format!("{}{binds}", arm.variant));
                    let mut body = String::new();
                    self.block(&arm.body, ind + 2, &mut body);
                    if self.sugar && !py {
                        if let Some(next) = arms.get(i + 1) {
                            let mut after = String::new();
                            self.block(&next.body, ind + 2, &mut after);
                            if after == body {
                                continue;
                            }
                        }
                    }
                    let head = heads.join(", ");
                    heads.clear();
                    out.push_str(&if py { format!("{inner}case {head}:\n") } else { format!("{inner}{head} {{\n") });
                    out.push_str(&body);
                    if !py {
                        out.push_str(&format!("{inner}}}\n"));
                    }
                }
                if let Some(body) = els {
                    out.push_str(&if py { format!("{inner}case _:\n") } else { format!("{inner}else {{\n") });
                    self.block(body, ind + 2, out);
                    if !py {
                        out.push_str(&format!("{inner}}}\n"));
                    }
                }
                out.push_str(&close);
            }
            SK::ForEach { var, list, body, .. } => {
                // `for (a, b) in ...`, written back as it was.
                let pair = match body.first().map(|s| &s.kind) {
                    Some(SK::LetTuple { names, mutable: false, init: Expr { kind: EK::Local(from, _), .. } }) if from == var && *var == each_name(names) => {
                        let names: Vec<&str> = names.iter().map(|n| n.0.as_str()).collect();
                        Some(format!("({})", names.join(", ")))
                    }
                    _ => None,
                };
                out.push_str(&format!("{pad}for {} in {}{open}\n", pair.as_deref().unwrap_or(var), self.expr(list, 1)));
                self.block(if pair.is_some() { &body[1..] } else { body }, ind + 1, out);
                out.push_str(&close);
            }
            SK::Return(Some(v)) => out.push_str(&format!("{pad}return {}\n", self.rhs(v, &pad, 7))),
            SK::Return(None) => out.push_str(&format!("{pad}return\n")),
            SK::Break => out.push_str(&format!("{pad}break\n")),
            SK::Continue => out.push_str(&format!("{pad}continue\n")),
            SK::Expr(x) => {
                // `m[k] = v` is stored as a call, except when `v` ends in `?`:
                // that is only allowed on the right of an assignment, so the
                // assignment is what must be read back.
                if let EK::Call(n, a, _) = &x.kind {
                    if n == "@map_set" && a.len() == 3 && (self.sugar || matches!(a[2].kind, EK::Try(_))) {
                        let t = format!("{}[{}]", self.expr(&a[0], 11), self.expr(&a[1], 1));
                        // (`m[k] = m[k] + v` is how `m[k] += v` is kept.)
                        if self.sugar && !self.py && !has_call(&a[0]) && !has_call(&a[1]) {
                            if let Some((sym, more)) = self.compound_at(&t, &a[2]) {
                                out.push_str(&format!("{pad}{t} {sym}= {}\n", self.expr(more, 1)));
                                return;
                            }
                        }
                        out.push_str(&format!("{pad}{t} = {}\n", self.expr(&a[2], 1)));
                        return;
                    }
                }
                out.push_str(&format!("{pad}{}\n", self.expr(x, 1)))
            }
        }
    }

    fn variants(&self, variants: &[(String, Vec<Param>)]) -> Vec<String> {
        variants
            .iter()
            .map(|(v, fields)| {
                let f: Vec<String> = fields.iter().map(|p| format!("{}: {}", p.name, self.ty(&p.ty))).collect();
                if f.is_empty() { v.clone() } else { format!("{v}({})", f.join(", ")) }
            })
            .collect()
    }

    /// The one-line signature: for a function this is its whole interface.
    pub fn sig(&self, item: &Item) -> String {
        let name = (self.namer)(&item.name);
        match &item.kind {
            ItemKind::Fn(f) => {
                let mut p: Vec<String> = f.declared().map(|p| format!("{}{}: {}", if p.mutable { "mut " } else { "" }, p.name, self.ty(&p.ty))).collect();
                let needs = p.split_off(p.len() - f.needs.min(p.len()));
                let ret = if f.ret == Ty::Unit { String::new() } else { format!(" -> {}", self.ty(&f.ret)) };
                let kw = if self.py { "def" } else { "fn" };
                let types = if f.tparams.is_empty() { String::new() } else { format!("[{}]", f.tparams.join(", ")) };
                let wh = if needs.is_empty() { String::new() } else { format!(" where {}", needs.join(", ")) };
                format!("{kw} {name}{types}({}){ret}{wh}", p.join(", "))
            }
            ItemKind::Struct(fields) => {
                let p: Vec<String> = fields.iter().map(|p| format!("{}: {}", p.name, self.ty(&p.ty))).collect();
                let types = crate::syntax::struct_tparams(fields);
                let types = if types.is_empty() { String::new() } else { format!("[{}]", types.join(", ")) };
                if p.is_empty() { format!("struct {name}{types} {{}}") } else { format!("struct {name}{types} {{ {} }}", p.join(", ")) }
            }
            ItemKind::RustFn { params, ret, .. } => {
                let p: Vec<String> = params.iter().map(|p| format!("{}{}: {}", if p.mutable { "mut " } else { "" }, p.name, self.ty(&p.ty))).collect();
                let ret = if *ret == Ty::Unit { String::new() } else { format!(" -> {}", self.ty(ret)) };
                format!("rust fn {name}({}){ret}", p.join(", "))
            }
            ItemKind::Enum(variants) => {
                let types = crate::syntax::enum_tparams(variants);
                let types = if types.is_empty() { String::new() } else { format!("[{}]", types.join(", ")) };
                format!("enum {name}{types} {{ {} }}", self.variants(variants).join(", "))
            }
            ItemKind::RustType(path) => format!("rust type {name} = {path}"),
            ItemKind::Crate(spec) => format!("crate {name} = {spec}"),
            ItemKind::Test(_) => format!("test {name}"),
            ItemKind::Context { ty, default, mutable, constant } => {
                ONE_LINE.with(|f| f.set(true));
                let value = self.expr(default, 1);
                ONE_LINE.with(|f| f.set(false));
                let word = if *constant { "const " } else if *mutable { "context mut " } else { "context " };
                format!("{word}{name}: {} = {value}", self.ty(ty))
            }
        }
    }

    /// What other definitions may depend on: types only, no parameter names.
    pub fn interface(&self, item: &Item) -> String {
        match &item.kind {
            ItemKind::Fn(f) => {
                let p: Vec<String> = f.declared().map(|p| format!("{}{}", if p.mutable { "mut " } else { "" }, self.ty(&p.ty))).collect();
                let types = if f.tparams.is_empty() { String::new() } else { format!("[{}]", f.tparams.len()) };
                format!("fn{types}({}) -> {}", p.join(", "), self.ty(&f.ret))
            }
            ItemKind::RustFn { params, ret, .. } => {
                let p: Vec<String> = params.iter().map(|p| format!("{}{}", if p.mutable { "mut " } else { "" }, self.ty(&p.ty))).collect();
                format!("fn({}) -> {}", p.join(", "), self.ty(ret))
            }
            // Nothing depends on a test.
            ItemKind::Test(_) => "test".to_string(),
            // A context's default is part of what its readers are compiled against.
            ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::RustType(_) | ItemKind::Crate(_) | ItemKind::Context { .. } => self.sig(item),
        }
    }

    pub fn item(&self, item: &Item) -> String {
        let mut out = String::new();
        if self.doc {
            for d in &item.doc {
                out.push_str(&format!("{} {d}\n", if self.py { "#" } else { "//" }));
            }
        }
        match &item.kind {
            ItemKind::Fn(f) => {
                out.push_str(&self.sig(item));
                out.push_str(if self.py { ":\n" } else { " {\n" });
                bind(&f.params, &f.body);
                self.block(&f.body, 1, &mut out);
                bind(&[], &[]);
                if !self.py {
                    out.push_str("}\n");
                }
            }
            ItemKind::Test(f) => {
                out.push_str(&self.sig(item));
                out.push_str(if self.py { ":\n" } else { " {\n" });
                bind(&[], &f.body);
                self.block(&f.body, 1, &mut out);
                bind(&[], &[]);
                if !self.py {
                    out.push_str("}\n");
                }
            }
            // Rust is shown as written, in every view.
            ItemKind::RustFn { body, path, .. } => {
                out.push_str(&self.sig(item).replace("def ", "fn "));
                out.push_str(&if *path { format!(" = {body}\n") } else { format!(" {{{body}}}\n") });
            }
            // (Its value in full: a text of several lines as one.)
            ItemKind::Context { ty, default, mutable, constant } if !self.py => {
                let word = if *constant { "const " } else if *mutable { "context mut " } else { "context " };
                out.push_str(&format!("{word}{}: {} = {}\n", (self.namer)(&item.name), self.ty(ty), self.expr(default, 1).replace('\x01', "  ")));
            }
            ItemKind::RustType(_) | ItemKind::Crate(_) | ItemKind::Context { .. } => {
                out.push_str(&self.sig(item));
                out.push('\n');
            }
            ItemKind::Enum(variants) => {
                let types = crate::syntax::enum_tparams(variants);
                let types = if types.is_empty() { String::new() } else { format!("[{}]", types.join(", ")) };
                out.push_str(&format!("enum {}{types} {{\n", (self.namer)(&item.name)));
                for v in self.variants(variants) {
                    out.push_str(&format!("  {v},\n"));
                }
                out.push_str("}\n");
            }
            ItemKind::Struct(fields) => {
                let name = (self.namer)(&item.name);
                if self.py {
                    let types = crate::syntax::struct_tparams(fields);
                    let types = if types.is_empty() { String::new() } else { format!("[{}]", types.join(", ")) };
                    out.push_str(&format!("class {name}{types}:\n"));
                    for p in fields {
                        out.push_str(&format!("    {}: {}\n", p.name, self.ty(&p.ty)));
                    }
                    if fields.is_empty() {
                        out.push_str("    pass\n");
                    }
                } else {
                    let types = crate::syntax::struct_tparams(fields);
                    let types = if types.is_empty() { String::new() } else { format!("[{}]", types.join(", ")) };
                    out.push_str(&format!("struct {name}{types} {{\n"));
                    for p in fields {
                        out.push_str(&format!("  {}: {},\n", p.name, self.ty(&p.ty)));
                    }
                    out.push_str("}\n");
                }
            }
        }
        out
    }
}
