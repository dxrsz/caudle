//! Type checking, name resolution and expansion to the explicit stored form.
//!
//! A definition is checked against the *interfaces* of other definitions
//! only: a function's parameter and result types, a struct's fields. Nothing
//! is ever inferred across a definition boundary, which is what lets the
//! database recheck and recompile one definition at a time.

use crate::syntax::*;
use std::collections::{BTreeSet, HashMap};

/// Runtime functions, all `int64_t f(int64_t, ...)`. The C symbol is `tr_`
/// plus the name. The first `INTERNAL` are not callable from source.
pub const RT: &[(&str, usize)] = &[
    ("div", 2),
    ("mod", 2),
    ("alloc", 1),
    ("list_new", 1),
    ("list_get", 2),
    ("list_set", 3),
    ("text_new", 2),
    ("map_new", 1),
    ("print_int", 1),
    ("print_text", 1),
    ("print_bool", 1),
    ("list_len", 1),
    ("text_len", 1),
    ("int_to_text", 1),
    ("bool_to_text", 1),
    ("push", 2),
    ("pop", 1),
    ("text_concat", 2),
    ("text_eq", 2),
    ("substr", 3),
    ("ord", 2),
    ("chr", 1),
    ("parse_int", 1),
    ("input", 0),
    ("fault", 1),
    ("text_cmp", 2),
    ("map_get", 2),
    ("map_set", 3),
    ("map_has", 2),
    ("map_get_or", 3),
    ("map_remove", 2),
    ("map_keys", 1),
    ("map_len", 1),
    ("sort_ints", 1),
    ("sort_texts", 1),
    ("order_ints", 1),
    ("order_texts", 1),
    ("split", 2),
    ("fields", 1),
    ("trim", 1),
    ("join", 2),
    ("find", 2),
    ("lower", 1),
    ("upper", 1),
    ("is_int", 1),
    ("min", 2),
    ("max", 2),
    ("abs", 1),
    ("insert", 3),
    ("remove_at", 2),
    ("repeat", 2),
    ("reverse", 1),
    ("slice", 3),
    ("fields_on", 2),
    ("is_digits", 1),
    ("is_digit", 1),
    ("is_alpha", 1),
    ("is_space", 1),
    ("sort_by", 2),
    ("heap_push", 2),
    ("heap_pop", 1),
    ("pad_left", 3),
    ("words", 1),
];
pub const INTERNAL: usize = 8;
pub const RT_MAP_NEW: usize = 7;
pub const RT_DIV: usize = 0;
pub const RT_MOD: usize = 1;
pub const RT_ALLOC: usize = 2;
pub const RT_LIST_NEW: usize = 3;
pub const RT_LIST_GET: usize = 4;
pub const RT_LIST_SET: usize = 5;
pub const RT_TEXT_NEW: usize = 6;

/// Short spellings accepted on input and expanded once, at write time.
pub const SUGAR: &[&str] = &["print", "len", "str", "has", "get", "remove", "keys", "sort", "order"];
// `sort_by` is in RT so that `is_builtin` knows it; the checker handles it specially.

pub fn rt_id(name: &str) -> usize {
    RT.iter().position(|(n, _)| *n == name).expect("runtime function")
}

pub fn is_builtin(name: &str) -> bool {
    SUGAR.contains(&name) || RT[INTERNAL..].iter().any(|(n, _)| *n == name)
}

pub const MAX_PARAMS: usize = 8;

/// The interfaces of every definition: all a checker may look at.
#[derive(Default)]
pub struct Env {
    pub fns: HashMap<String, (usize, Vec<Ty>, Ty)>,
    pub structs: HashMap<String, (usize, Vec<(String, Ty)>)>,
    /// Rust types: present in `structs` with no fields, and only obtainable
    /// from a `rust fn`.
    pub opaque: std::collections::HashSet<String>,
    /// Enums: their variants, each with its fields, in declaration order.
    pub enums: HashMap<String, (usize, Vec<(String, Vec<(String, Ty)>)>)>,
}

/// Whether a value of this type can be handed to or returned from Rust.
fn bridgeable(t: &Ty, env: &Env, nested: bool) -> bool {
    match t {
        Ty::Int | Ty::Bool | Ty::Text => true,
        Ty::Unit => !nested,
        Ty::List(t) => bridgeable(t, env, true) && !matches!(**t, Ty::Struct(_)),
        Ty::Struct(n) => !nested && env.opaque.contains(n),
        Ty::Map(..) | Ty::Error => false,
    }
}

struct Ck<'a> {
    env: &'a Env,
    scopes: Vec<Vec<(String, usize, Ty, bool)>>,
    n: usize,
    ret: Ty,
    deps: BTreeSet<String>,
    loops: usize,
    errors: Vec<String>,
    /// Set when the statement being checked reads a binding whose own
    /// definition failed; errors in such a statement are consequences, not news.
    touched: std::cell::Cell<bool>,
}

const MAX_ERRORS: usize = 6;

fn e<T>(line: u32, msg: String) -> R<T> {
    Err(format!("line {line}: {msg}"))
}

fn returns(body: &[Stmt]) -> bool {
    match body.last().map(|s| &s.kind) {
        Some(SK::Return(_)) => true,
        Some(SK::If(_, t, f)) => returns(t) && returns(f),
        // A `match` without `else` covers every variant (the checker insists).
        Some(SK::Match { arms, els, .. }) => arms.iter().all(|a| returns(&a.body)) && els.as_ref().map_or(true, |e| returns(e)),
        Some(SK::Expr(Expr { kind: EK::Call(n, _, _), .. })) => n == "@fault",
        _ => false,
    }
}

/// Checks one definition and expands it in place. Returns the names of the
/// definitions whose interfaces it relies on.
pub fn check_item(item: &mut Item, env: &Env) -> R<BTreeSet<String>> {
    let line = item.line;
    let upper = item.name.as_bytes()[0].is_ascii_uppercase();
    let mut ck = Ck {
        env,
        scopes: vec![Vec::new()],
        n: 0,
        ret: Ty::Unit,
        deps: BTreeSet::new(),
        loops: 0,
        errors: Vec::new(),
        touched: std::cell::Cell::new(false),
    };
    match &mut item.kind {
        ItemKind::Struct(fields) => {
            if !upper {
                return e(line, format!("struct names start with a capital letter: `{}`", item.name));
            }
            for (i, f) in fields.iter().enumerate() {
                ck.ty(&f.ty, line)?;
                if fields[..i].iter().any(|g| g.name == f.name) {
                    return e(line, format!("field `{}` is listed twice", f.name));
                }
            }
        }
        ItemKind::Fn(f) => {
            if upper {
                return e(line, format!("function names start with a lowercase letter: `{}`", item.name));
            }
            if f.params.len() > MAX_PARAMS {
                return e(line, format!("a function takes at most {MAX_PARAMS} parameters; group them in a struct"));
            }
            ck.ty(&f.ret, line)?;
            ck.ret = f.ret.clone();
            for p in &f.params {
                ck.ty(&p.ty, line)?;
                ck.declare(&p.name, p.ty.clone(), false, line)?;
            }
            ck.scopes.push(Vec::new());
            ck.stmts(&mut f.body)?;
            if f.ret != Ty::Unit && !returns(&f.body) {
                let last = f.body.last().map_or(line, |s| s.line);
                ck.errors.push(format!(
                    "line {last}: `{}` returns {}, so every path must end with `return` (or `fault`); the last statement does not",
                    item.name, f.ret
                ));
            }
            if !ck.errors.is_empty() {
                return Err(ck.errors.join("\n"));
            }
            f.nlocals = ck.n;
        }
        ItemKind::RustFn { params, ret, .. } => {
            if upper {
                return e(line, format!("function names start with a lowercase letter: `{}`", item.name));
            }
            if params.len() > MAX_PARAMS {
                return e(line, format!("a function takes at most {MAX_PARAMS} parameters"));
            }
            let tys = params.iter().map(|p| &p.ty).chain(std::iter::once(&*ret));
            for t in tys {
                ck.ty(t, line)?;
                if !bridgeable(t, env, false) {
                    return e(line, format!(
                        "a `rust fn` cannot take or return {t}: use int, bool, text, lists of those, or a `rust type`"
                    ));
                }
            }
            for (i, p) in params.iter().enumerate() {
                if params[..i].iter().any(|q| q.name == p.name) {
                    return e(line, format!("parameter `{}` is listed twice", p.name));
                }
            }
        }
        ItemKind::Enum(variants) => {
            if !upper {
                return e(line, format!("enum names start with a capital letter: `{}`", item.name));
            }
            if variants.is_empty() {
                return e(line, "an enum needs at least one variant".into());
            }
            for (i, (v, fields)) in variants.iter().enumerate() {
                if !v.as_bytes()[0].is_ascii_uppercase() {
                    return e(line, format!("variant names start with a capital letter: `{v}`"));
                }
                if variants[..i].iter().any(|w| w.0 == *v) {
                    return e(line, format!("variant `{v}` is listed twice"));
                }
                for f in fields {
                    ck.ty(&f.ty, line)?;
                }
            }
        }
        ItemKind::RustType(_) => {
            if !upper {
                return e(line, format!("type names start with a capital letter: `{}`", item.name));
            }
        }
        ItemKind::Crate(_) => {}
    }
    ck.deps.remove(&item.name);
    Ok(ck.deps)
}

impl<'a> Ck<'a> {
    fn ty(&mut self, t: &Ty, line: u32) -> R<()> {
        match t {
            Ty::List(t) => self.ty(t, line),
            Ty::Map(k, v) => {
                if !matches!(**k, Ty::Int | Ty::Text) {
                    return e(line, format!("map keys must be int or text, not {k}"));
                }
                self.ty(v, line)
            }
            Ty::Struct(n) => {
                if !self.env.structs.contains_key(n) && !self.env.enums.contains_key(n) {
                    return e(line, format!("unknown type `{n}`"));
                }
                self.deps.insert(n.clone());
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn declare(&mut self, name: &str, ty: Ty, mutable: bool, line: u32) -> R<usize> {
        if name.as_bytes()[0].is_ascii_uppercase() {
            return e(line, format!("variable names start with a lowercase letter: `{name}`"));
        }
        if self.scopes[0].iter().any(|v| v.0 == name) && self.scopes.len() > 1 {
            return e(line, format!("`{name}` is already a parameter of this function; choose another name"));
        }
        if self.scopes.iter().flatten().any(|v| v.0 == name) {
            return e(line, format!("`{name}` is already defined in this scope or an enclosing one; choose another name"));
        }
        let slot = self.n;
        self.n += 1;
        self.scopes.last_mut().unwrap().push((name.to_string(), slot, ty, mutable));
        Ok(slot)
    }

    fn lookup(&self, name: &str) -> Option<&(String, usize, Ty, bool)> {
        let v = self.scopes.iter().flatten().find(|v| v.0 == name);
        if matches!(v, Some((_, _, Ty::Error, _))) {
            self.touched.set(true);
        }
        v
    }

    fn block(&mut self, body: &mut [Stmt]) -> R<()> {
        self.scopes.push(Vec::new());
        let r = self.stmts(body);
        self.scopes.pop();
        r
    }

    /// Checks each statement, collecting errors instead of stopping at the
    /// first, so one write reports everything wrong with a definition.
    fn stmts(&mut self, body: &mut [Stmt]) -> R<()> {
        for s in body {
            self.touched.set(false);
            if let Err(err) = self.stmt(s) {
                if let SK::Let { name, .. } = &s.kind {
                    if self.scopes.iter().flatten().all(|v| v.0 != *name) {
                        self.scopes.last_mut().unwrap().push((name.clone(), 0, Ty::Error, true));
                    }
                }
                if !self.touched.get() && self.errors.len() < MAX_ERRORS {
                    self.errors.push(err);
                }
            }
        }
        Ok(())
    }

    fn want(&mut self, x: &mut Expr, ty: &Ty, what: &str) -> R<()> {
        self.expr(x, Some(ty))?;
        if x.ty != *ty {
            return e(x.line, format!("{what} must be {ty}, found {}", x.ty));
        }
        Ok(())
    }

    fn stmt(&mut self, s: &mut Stmt) -> R<()> {
        let line = s.line;
        match &mut s.kind {
            SK::Let { name, mutable, ty, init, slot } => {
                if let Some(t) = ty {
                    self.ty(t, line)?;
                    let t = t.clone();
                    self.want(init, &t, &format!("the value of `{name}`"))?;
                } else {
                    self.expr(init, None)?;
                    if init.ty == Ty::Unit {
                        return e(line, format!("`{name}` is given a call that returns nothing"));
                    }
                    *ty = Some(init.ty.clone());
                }
                *slot = self.declare(name, init.ty.clone(), *mutable, line)?;
            }
            SK::Assign(target, value) => {
                // `m[k] = v` on a map is stored as the call `map_set(m, k, v)`.
                if let EK::Index(m, k) = &mut target.kind {
                    self.expr(m, None)?;
                    if let Ty::Map(kt, vt) = m.ty.clone() {
                        self.want(k, &kt, "the map key")?;
                        self.want(value, &vt, "the stored value")?;
                        let SK::Assign(target, value) = std::mem::replace(&mut s.kind, SK::Break) else { unreachable!() };
                        let EK::Index(m, k) = target.kind else { unreachable!() };
                        let call = EK::Call("@map_set".into(), vec![*m, *k, value], Callee::Rt(rt_id("map_set")));
                        s.kind = SK::Expr(Expr { kind: call, ty: Ty::Unit, line });
                        return Ok(());
                    }
                }
                self.expr(target, None)?;
                if let EK::Local(name, _) = &target.kind {
                    if !self.lookup(name).unwrap().3 {
                        let own = self.scopes.iter().skip(1).flatten().any(|v| v.0 == *name);
                        return e(line, if own {
                            format!("`{name}` cannot be reassigned; declare it with `var`")
                        } else {
                            format!("`{name}` is a parameter or loop variable and cannot be reassigned; copy it first: `var {name}2 = {name}`")
                        });
                    }
                }
                let t = target.ty.clone();
                self.want(value, &t, "the assigned value")?;
            }
            SK::If(c, t, f) => {
                self.want(c, &Ty::Bool, "an `if` condition")?;
                self.block(t)?;
                self.block(f)?;
            }
            SK::While(c, body) => {
                self.want(c, &Ty::Bool, "a `while` condition")?;
                self.loops += 1;
                self.block(body)?;
                self.loops -= 1;
            }
            SK::For { var, slot, lo, hi, body } => {
                self.want(lo, &Ty::Int, "a range start")?;
                self.want(hi, &Ty::Int, "a range end")?;
                self.scopes.push(Vec::new());
                *slot = self.declare(var, Ty::Int, false, line)?;
                self.loops += 1;
                let r = self.stmts(body);
                self.loops -= 1;
                self.scopes.pop();
                r?;
            }
            SK::Match { subject, arms, els } => {
                self.expr(subject, None)?;
                let env = self.env;
                let variants = match &subject.ty {
                    Ty::Struct(n) if env.enums.contains_key(n) => {
                        self.deps.insert(n.clone());
                        &env.enums[n].1
                    }
                    t => return e(line, format!("`match` needs an enum value, found {t}")),
                };
                for i in 0..arms.len() {
                    let (name, aline) = (arms[i].variant.clone(), arms[i].line);
                    let Some(tag) = variants.iter().position(|v| v.0 == name) else {
                        let all: Vec<&str> = variants.iter().map(|v| v.0.as_str()).collect();
                        return e(aline, format!("{} has no variant `{name}`; it has {}", subject.ty, all.join(", ")));
                    };
                    if arms[..i].iter().any(|a| a.variant == name) {
                        return e(aline, format!("variant `{name}` has two arms"));
                    }
                    let fields = &variants[tag].1;
                    if arms[i].binds.len() != fields.len() {
                        let want: Vec<&str> = fields.iter().map(|f| f.0.as_str()).collect();
                        return e(aline, format!(
                            "`{name}` has {} field(s), so write `{name}{}` (use `_` for one you do not need)",
                            fields.len(),
                            if fields.is_empty() { String::new() } else { format!("({})", want.join(", ")) }
                        ));
                    }
                    arms[i].tag = tag;
                    self.scopes.push(Vec::new());
                    for (j, f) in fields.iter().enumerate() {
                        if arms[i].binds[j].0 != "_" {
                            let bind = arms[i].binds[j].0.clone();
                            arms[i].binds[j].1 = self.declare(&bind, f.1.clone(), false, aline)?;
                        }
                    }
                    let r = self.stmts(&mut arms[i].body);
                    self.scopes.pop();
                    r?;
                }
                match els {
                    Some(body) => self.block(body)?,
                    None => {
                        let missing: Vec<&str> =
                            variants.iter().filter(|v| arms.iter().all(|a| a.variant != v.0)).map(|v| v.0.as_str()).collect();
                        if !missing.is_empty() {
                            return e(line, format!("this `match` does not cover {}; add arms or an `else {{ ... }}`", missing.join(", ")));
                        }
                    }
                }
            }
            SK::ForEach { var, slot, list, body } => {
                self.expr(list, None)?;
                let elem = match &list.ty {
                    Ty::List(t) => (**t).clone(),
                    Ty::Map(..) => return e(line, "`for` cannot walk a map directly; write `for k in keys(m)`".into()),
                    Ty::Text => return e(line, "`for` cannot walk a text; write `for i in 0..len(t)` and use `ord(t, i)`".into()),
                    t => return e(line, format!("`for x in ...` needs a list (or a range `a..b`), found {t}")),
                };
                self.scopes.push(Vec::new());
                *slot = self.declare(var, elem, false, line)?;
                self.loops += 1;
                let r = self.stmts(body);
                self.loops -= 1;
                self.scopes.pop();
                r?;
            }
            SK::Return(v) => {
                let ret = self.ret.clone();
                match v {
                    Some(x) => {
                        if ret == Ty::Unit {
                            return e(line, "this function returns nothing; add `-> type` to its signature".into());
                        }
                        self.want(x, &ret, "the returned value")?;
                    }
                    None if ret != Ty::Unit => return e(line, format!("`return` needs a value of type {ret}")),
                    None => {}
                }
            }
            SK::Break | SK::Continue => {
                if self.loops == 0 {
                    return e(line, "`break` and `continue` are only valid inside a loop".into());
                }
            }
            SK::Expr(x) => self.expr(x, None)?,
        }
        Ok(())
    }

    fn expr(&mut self, x: &mut Expr, want: Option<&Ty>) -> R<()> {
        let line = x.line;
        if let EK::Bin(op, l, r) = &mut x.kind {
            let op = *op;
            self.expr(l, None)?;
            self.expr(r, None)?;
            let (lt, rt) = (l.ty.clone(), r.ty.clone());
            let both = |t: Ty| lt == t && rt == t;
            if both(Ty::Text) && matches!(op, Op::Lt | Op::Le | Op::Gt | Op::Ge) {
                // `a < b` on text is stored as `text_cmp(a, b) < 0`.
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let call = EK::Call("@text_cmp".into(), vec![*l, *r], Callee::Rt(rt_id("text_cmp")));
                let cmp = Box::new(Expr { kind: call, ty: Ty::Int, line });
                x.kind = EK::Bin(op, cmp, Box::new(Expr { kind: EK::Int(0), ty: Ty::Int, line }));
                x.ty = Ty::Bool;
                return Ok(());
            }
            if both(Ty::Text) && matches!(op, Op::Add | Op::Eq | Op::Ne) {
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let name = if op == Op::Add { "text_concat" } else { "text_eq" };
                let call = EK::Call(format!("@{name}"), vec![*l, *r], Callee::Rt(rt_id(name)));
                if op == Op::Ne {
                    x.kind = EK::Not(Box::new(Expr { kind: call, ty: Ty::Bool, line }));
                } else {
                    x.kind = call;
                }
                x.ty = if op == Op::Add { Ty::Text } else { Ty::Bool };
                return Ok(());
            }
            let sym = crate::print::op_str(op, false);
            x.ty = match op {
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Mod if both(Ty::Int) => Ty::Int,
                Op::Lt | Op::Le | Op::Gt | Op::Ge if both(Ty::Int) => Ty::Bool,
                Op::Eq | Op::Ne if both(Ty::Int) || both(Ty::Bool) => Ty::Bool,
                Op::And | Op::Or if both(Ty::Bool) => Ty::Bool,
                _ => return e(line, format!("`{sym}` cannot be applied to {lt} and {rt}")),
            };
            return Ok(());
        }
        if let EK::Index(l, i) = &mut x.kind {
            self.expr(l, None)?;
            match l.ty.clone() {
                Ty::List(t) => {
                    self.want(i, &Ty::Int, "a list index")?;
                    x.ty = *t;
                }
                Ty::Map(k, v) => {
                    // `m[k]` on a map is stored as the call `map_get(m, k)`.
                    self.want(i, &k, "the map key")?;
                    let EK::Index(l, i) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                    x.kind = EK::Call("@map_get".into(), vec![*l, *i], Callee::Rt(rt_id("map_get")));
                    x.ty = *v;
                }
                t => return e(line, format!("only a list or map can be indexed, found {t} (for text use `substr` or `ord`)")),
            }
            return Ok(());
        }
        let ty = match &mut x.kind {
            EK::Int(_) | EK::Char(_) => Ty::Int,
            EK::Bool(_) => Ty::Bool,
            EK::Str(..) => Ty::Text,
            EK::Local(name, slot) => match self.lookup(name) {
                Some(v) => {
                    *slot = v.1;
                    v.2.clone()
                }
                None => return e(line, format!("unknown variable `{name}`")),
            },
            EK::Call(name, args, callee) => self.call(name, args, callee, line)?,
            EK::Field(obj, fname, idx) => {
                self.expr(obj, None)?;
                let Ty::Struct(s) = &obj.ty else {
                    return e(line, format!("`.{fname}` needs a struct value, found {}", obj.ty));
                };
                let env = self.env;
                let Some((_, fields)) = env.structs.get(s) else {
                    return e(line, format!("`{s}` is an enum: use `match` to read its fields, not `.{fname}`"));
                };
                let Some(i) = fields.iter().position(|f| f.0 == *fname) else {
                    return e(line, format!("struct `{s}` has no field `{fname}`"));
                };
                *idx = i;
                self.deps.insert(s.clone());
                fields[i].1.clone()
            }
            EK::Neg(v) => {
                self.want(v, &Ty::Int, "the operand of `-`")?;
                Ty::Int
            }
            EK::Not(v) => {
                self.want(v, &Ty::Bool, "the operand of `!`")?;
                Ty::Bool
            }
            EK::StructLit(name, given) => {
                let env = self.env;
                let Some((_, fields)) = env.structs.get(name.as_str()) else {
                    return e(line, format!("unknown struct `{name}`"));
                };
                if env.opaque.contains(name.as_str()) {
                    return e(line, format!("`{name}` is a Rust type: a value of it can only come from a `rust fn`"));
                }
                self.deps.insert(name.clone());
                for i in 0..given.len() {
                    let fname = given[i].0.clone();
                    let Some(pos) = fields.iter().position(|f| f.0 == fname) else {
                        return e(line, format!("struct `{name}` has no field `{fname}`"));
                    };
                    if given[..i].iter().any(|g| g.0 == fname) {
                        return e(line, format!("field `{fname}` is given twice"));
                    }
                    given[i].2 = pos;
                    self.want(&mut given[i].1, &fields[pos].1, &format!("field `{fname}`"))?;
                }
                if let Some(missing) = fields.iter().find(|f| !given.iter().any(|g| g.0 == f.0)) {
                    return e(line, format!("field `{}` of `{name}` is missing", missing.0));
                }
                Ty::Struct(name.clone())
            }
            EK::ListLit(items) => {
                let mut elem = match want {
                    Some(Ty::List(t)) => Some((**t).clone()),
                    _ => None,
                };
                for it in items.iter_mut() {
                    self.expr(it, elem.as_ref())?;
                    match &elem {
                        Some(t) if *t != it.ty => {
                            return e(it.line, format!("list items must all be {t}, found {}", it.ty));
                        }
                        Some(_) => {}
                        None => elem = Some(it.ty.clone()),
                    }
                }
                match elem {
                    Some(Ty::Unit) => return e(line, "a list cannot hold calls that return nothing".into()),
                    Some(t) => Ty::List(Box::new(t)),
                    None => {
                        return e(line, "an empty list needs a type here: write `let xs: list[int] = []`".into());
                    }
                }
            }
            EK::MapLit(entries) => {
                let (mut kt, mut vt) = match want {
                    Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
                    _ => (None, None),
                };
                for (k, v) in entries.iter_mut() {
                    self.expr(k, kt.as_ref())?;
                    self.expr(v, vt.as_ref())?;
                    match (&kt, &vt) {
                        (Some(a), Some(b)) if *a != k.ty || *b != v.ty => {
                            return e(k.line, format!("map entries must all be {a}: {b}, found {}: {}", k.ty, v.ty));
                        }
                        (Some(_), Some(_)) => {}
                        _ => {
                            kt = Some(k.ty.clone());
                            vt = Some(v.ty.clone());
                        }
                    }
                }
                match (kt, vt) {
                    (Some(k), Some(v)) => {
                        let t = Ty::Map(Box::new(k), Box::new(v));
                        self.ty(&t, line)?;
                        t
                    }
                    _ => return e(line, "an empty map needs a type here: write `let m: map[text, int] = {}`".into()),
                }
            }
            EK::Variant(en, v, args, tag) => {
                let env = self.env;
                let Some((_, variants)) = env.enums.get(en.as_str()) else {
                    return e(line, format!("unknown enum `{en}`"));
                };
                self.deps.insert(en.clone());
                let Some(pos) = variants.iter().position(|w| w.0 == *v) else {
                    let all: Vec<&str> = variants.iter().map(|w| w.0.as_str()).collect();
                    return e(line, format!("`{en}` has no variant `{v}`; it has {}", all.join(", ")));
                };
                let fields = &variants[pos].1;
                if fields.len() != args.len() {
                    return e(line, format!("`{en}.{v}` takes {} value(s), {} given", fields.len(), args.len()));
                }
                for (a, f) in args.iter_mut().zip(fields) {
                    self.want(a, &f.1, &format!("field `{}` of `{en}.{v}`", f.0))?;
                }
                *tag = pos;
                Ty::Struct(en.clone())
            }
            EK::IfElse(c, a, b) => {
                self.want(c, &Ty::Bool, "an `if` condition")?;
                self.expr(a, want)?;
                let t = a.ty.clone();
                if t == Ty::Unit {
                    return e(line, "the branches of an `if` used as a value must produce a value".into());
                }
                self.want(b, &t, "the `else` branch")?;
                t
            }
            EK::FnRef(..) => return e(line, "a function name can only be passed to `sort_by`".into()),
            EK::Bin(..) | EK::Index(..) => unreachable!(),
        };
        x.ty = ty;
        Ok(())
    }

    fn call(&mut self, name: &mut String, args: &mut [Expr], callee: &mut Callee, line: u32) -> R<Ty> {
        // A definition wins over a built-in of the same name, unless the call
        // is written `@name`. The stored form always marks built-ins with `@`,
        // so adding a definition later cannot change what stored code means.
        let env = self.env;
        let forced = name.starts_with('@');
        if forced {
            name.remove(0);
        } else if let Some((id, params, ret)) = env.fns.get(name.as_str()) {
            if params.len() != args.len() {
                return e(line, format!("`{name}` takes {} argument(s), {} given", params.len(), args.len()));
            }
            for (i, (a, t)) in args.iter_mut().zip(params).enumerate() {
                self.want(a, t, &format!("argument {} of `{name}`", i + 1))?;
            }
            *callee = Callee::Fn(*id);
            self.deps.insert(name.clone());
            return Ok(ret.clone());
        }
        if !is_builtin(name) {
            return e(line, format!("unknown function `{name}`"));
        }
        if name == "sort_by" {
            // sort_by(xs, before): `before` names a function (T, T) -> bool.
            let [list, by] = args else { return e(line, format!("`sort_by` is {}", usage("sort_by"))) };
            self.expr(list, None)?;
            let Ty::List(t) = list.ty.clone() else { return e(line, format!("`sort_by` needs a list, found {}", list.ty)) };
            let fname = match &by.kind {
                EK::Local(n, _) | EK::FnRef(n, _) => n.clone(),
                _ => return e(by.line, "the second argument of `sort_by` is the name of a function".into()),
            };
            let Some((id, params, ret)) = env.fns.get(&fname) else {
                return e(by.line, format!("`sort_by` needs the name of a function; there is no function `{fname}`"));
            };
            if params.len() != 2 || params[0] != *t || params[1] != *t || *ret != Ty::Bool {
                return e(by.line, format!("to sort a list[{t}], `{fname}` must be `fn {fname}(a: {t}, b: {t}) -> bool`"));
            }
            by.kind = EK::FnRef(fname.clone(), *id);
            self.deps.insert(fname);
            *name = "@sort_by".into();
            *callee = Callee::Rt(rt_id("sort_by"));
            return Ok(Ty::Unit);
        }
        for i in 0..args.len() {
            // What the first argument says about this one, so `[]` and `{}` can be typed.
            let elem = match (name.as_str(), i, args.first().map(|a| &a.ty)) {
                ("push", 1, Some(Ty::List(t))) | ("insert", 2, Some(Ty::List(t))) => Some(t.as_ref().clone()),
                ("has" | "map_has" | "get" | "map_get_or" | "remove" | "map_remove" | "map_get" | "map_set", 1, Some(Ty::Map(k, _))) => {
                    Some(k.as_ref().clone())
                }
                ("get" | "map_get_or" | "map_set", 2, Some(Ty::Map(_, v))) => Some(v.as_ref().clone()),
                _ => None,
            };
            self.expr(&mut args[i], elem.as_ref())?;
        }
        let tys: Vec<Ty> = args.iter().map(|a| a.ty.clone()).collect();
        use Ty::*;
        let (stored, ret): (&str, Ty) = match (name.as_str(), tys.as_slice()) {
            ("print" | "print_int", [Int]) => ("print_int", Unit),
            ("print" | "print_text", [Text]) => ("print_text", Unit),
            ("print" | "print_bool", [Bool]) => ("print_bool", Unit),
            ("len" | "list_len", [List(_)]) => ("list_len", Int),
            ("len" | "text_len", [Text]) => ("text_len", Int),
            ("str" | "int_to_text", [Int]) => ("int_to_text", Text),
            ("str" | "bool_to_text", [Bool]) => ("bool_to_text", Text),
            ("push", [List(t), v]) if **t == *v => ("push", Unit),
            ("pop", [List(t)]) => ("pop", (**t).clone()),
            ("text_concat", [Text, Text]) => ("text_concat", Text),
            ("text_eq", [Text, Text]) => ("text_eq", Bool),
            ("substr", [Text, Int, Int]) => ("substr", Text),
            ("ord", [Text, Int]) => ("ord", Int),
            ("chr", [Int]) => ("chr", Text),
            ("parse_int", [Text]) => ("parse_int", Int),
            ("input", []) => ("input", List(Box::new(Text))),
            ("fault", [Text]) => ("fault", Unit),
            ("text_cmp", [Text, Text]) => ("text_cmp", Int),
            ("len" | "map_len", [Map(..)]) => ("map_len", Int),
            ("has" | "map_has", [Map(k, _), k2]) if **k == *k2 => ("map_has", Bool),
            ("get" | "map_get_or", [Map(k, v), k2, d]) if **k == *k2 && **v == *d => ("map_get_or", (**v).clone()),
            ("map_get", [Map(k, v), k2]) if **k == *k2 => ("map_get", (**v).clone()),
            ("map_set", [Map(k, v), k2, v2]) if **k == *k2 && **v == *v2 => ("map_set", Unit),
            ("remove" | "map_remove", [Map(k, _), k2]) if **k == *k2 => ("map_remove", Unit),
            ("keys" | "map_keys", [Map(k, _)]) => ("map_keys", List(k.clone())),
            ("sort" | "sort_ints", [List(t)]) if **t == Int => ("sort_ints", Unit),
            ("sort" | "sort_texts", [List(t)]) if **t == Text => ("sort_texts", Unit),
            ("order" | "order_ints", [List(t)]) if **t == Int => ("order_ints", List(Box::new(Int))),
            ("order" | "order_texts", [List(t)]) if **t == Text => ("order_texts", List(Box::new(Int))),
            ("split", [Text, Text]) => ("split", List(Box::new(Text))),
            ("fields", [Text]) => ("fields", List(Box::new(Text))),
            ("fields" | "fields_on", [Text, Text]) => ("fields_on", List(Box::new(Text))),
            ("heap_push", [List(t), Int]) if **t == Int => ("heap_push", Unit),
            ("heap_pop", [List(t)]) if **t == Int => ("heap_pop", Int),
            ("pad_left", [Text, Int, Text]) => ("pad_left", Text),
            ("words", [Text]) => ("words", List(Box::new(Text))),
            ("is_digits", [Text]) => ("is_digits", Bool),
            ("is_digit", [Int]) => ("is_digit", Bool),
            ("is_alpha", [Int]) => ("is_alpha", Bool),
            ("is_space", [Int]) => ("is_space", Bool),
            ("trim", [Text]) => ("trim", Text),
            ("join", [List(t), Text]) if **t == Text => ("join", Text),
            ("find", [Text, Text]) => ("find", Int),
            ("lower", [Text]) => ("lower", Text),
            ("upper", [Text]) => ("upper", Text),
            ("is_int", [Text]) => ("is_int", Bool),
            ("min", [Int, Int]) => ("min", Int),
            ("max", [Int, Int]) => ("max", Int),
            ("abs", [Int]) => ("abs", Int),
            ("insert", [List(t), Int, v]) if **t == *v => ("insert", Unit),
            ("remove_at", [List(t), Int]) => ("remove_at", (**t).clone()),
            ("repeat", [v, Int]) if *v != Unit => ("repeat", List(Box::new(v.clone()))),
            ("reverse", [List(_)]) => ("reverse", Unit),
            ("slice", [List(t), Int, Int]) => ("slice", List(t.clone())),
            _ => {
                let got: Vec<String> = tys.iter().map(|t| t.to_string()).collect();
                return e(line, format!("`{name}` does not accept ({}); it is {}", got.join(", "), usage(name)));
            }
        };
        *name = format!("@{stored}");
        *callee = Callee::Rt(rt_id(stored));
        Ok(ret)
    }
}

/// The accepted argument types of a built-in, for error messages.
fn usage(name: &str) -> &'static str {
    match name {
        "print" => "print(int | bool | text)",
        "len" => "len(list | text | map)",
        "str" => "str(int | bool)",
        "push" => "push(list[T], T)",
        "pop" => "pop(list[T]) -> T",
        "insert" => "insert(list[T], index, T)",
        "remove_at" => "remove_at(list[T], index) -> T",
        "repeat" => "repeat(T, count) -> list[T]",
        "reverse" => "reverse(list[T])",
        "slice" => "slice(list[T], from, to) -> list[T]",
        "sort" => "sort(list[int] | list[text])",
        "order" => "order(list[int] | list[text]) -> list[int]",
        "has" => "has(map[K, V], K) -> bool",
        "get" => "get(map[K, V], K, default V) -> V",
        "remove" => "remove(map[K, V], K)",
        "keys" => "keys(map[K, V]) -> list[K]",
        "substr" => "substr(text, from, to) -> text",
        "ord" => "ord(text, index) -> int",
        "chr" => "chr(int) -> text",
        "parse_int" => "parse_int(text) -> int",
        "is_int" => "is_int(text) -> bool",
        "split" => "split(text, separator text) -> list[text]",
        "fields" => "fields(text) or fields(text, separator bytes) -> list[text]",
        "is_digits" => "is_digits(text) -> bool",
        "sort_by" => "sort_by(list[T], name of a `fn(a: T, b: T) -> bool` that says whether a goes before b)",
        "heap_push" => "heap_push(list[int], int)",
        "heap_pop" => "heap_pop(list[int]) -> int",
        "pad_left" => "pad_left(text, width, fill text) -> text",
        "words" => "words(text) -> list[text]",
        "is_digit" | "is_alpha" | "is_space" => "(int) -> bool, for one byte such as ord(t, i)",
        "join" => "join(list[text], separator text) -> text",
        "find" => "find(text, text) -> int",
        "trim" | "lower" | "upper" => "(text) -> text",
        "min" | "max" => "(int, int) -> int",
        "abs" => "abs(int) -> int",
        "input" => "input() -> list[text]",
        "fault" => "fault(text)",
        _ => "a stored-form built-in; see SPEC.md",
    }
}
