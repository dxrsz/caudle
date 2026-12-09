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
];
pub const INTERNAL: usize = 7;
pub const RT_DIV: usize = 0;
pub const RT_MOD: usize = 1;
pub const RT_ALLOC: usize = 2;
pub const RT_LIST_NEW: usize = 3;
pub const RT_LIST_GET: usize = 4;
pub const RT_LIST_SET: usize = 5;
pub const RT_TEXT_NEW: usize = 6;

/// Short spellings accepted on input and expanded once, at write time.
pub const SUGAR: &[&str] = &["print", "len", "str"];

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
}

struct Ck<'a> {
    env: &'a Env,
    scopes: Vec<Vec<(String, usize, Ty, bool)>>,
    n: usize,
    ret: Ty,
    deps: BTreeSet<String>,
    loops: usize,
}

fn e<T>(line: u32, msg: String) -> R<T> {
    Err(format!("line {line}: {msg}"))
}

fn returns(body: &[Stmt]) -> bool {
    match body.last().map(|s| &s.kind) {
        Some(SK::Return(_)) => true,
        Some(SK::If(_, t, f)) => returns(t) && returns(f),
        Some(SK::Expr(Expr { kind: EK::Call(n, _, _), .. })) => n == "fault",
        _ => false,
    }
}

/// Checks one definition and expands it in place. Returns the names of the
/// definitions whose interfaces it relies on.
pub fn check_item(item: &mut Item, env: &Env) -> R<BTreeSet<String>> {
    let line = item.line;
    let upper = item.name.as_bytes()[0].is_ascii_uppercase();
    let mut ck = Ck { env, scopes: vec![Vec::new()], n: 0, ret: Ty::Unit, deps: BTreeSet::new(), loops: 0 };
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
            ck.stmts(&mut f.body)?;
            if f.ret != Ty::Unit && !returns(&f.body) {
                return e(line, format!("`{}` must end with `return` on every path (it returns {})", item.name, f.ret));
            }
            f.nlocals = ck.n;
        }
    }
    ck.deps.remove(&item.name);
    Ok(ck.deps)
}

impl<'a> Ck<'a> {
    fn ty(&mut self, t: &Ty, line: u32) -> R<()> {
        match t {
            Ty::List(t) => self.ty(t, line),
            Ty::Struct(n) => {
                if !self.env.structs.contains_key(n) {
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
        if self.scopes.iter().flatten().any(|v| v.0 == name) {
            return e(line, format!("`{name}` is already defined here; choose another name"));
        }
        let slot = self.n;
        self.n += 1;
        self.scopes.last_mut().unwrap().push((name.to_string(), slot, ty, mutable));
        Ok(slot)
    }

    fn lookup(&self, name: &str) -> Option<&(String, usize, Ty, bool)> {
        self.scopes.iter().flatten().find(|v| v.0 == name)
    }

    fn block(&mut self, body: &mut [Stmt]) -> R<()> {
        self.scopes.push(Vec::new());
        let r = self.stmts(body);
        self.scopes.pop();
        r
    }

    fn stmts(&mut self, body: &mut [Stmt]) -> R<()> {
        for s in body {
            self.stmt(s)?;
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
                self.expr(target, None)?;
                if let EK::Local(name, _) = &target.kind {
                    if !self.lookup(name).unwrap().3 {
                        return e(line, format!("`{name}` cannot be reassigned; declare it with `var`"));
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
            if both(Ty::Text) && matches!(op, Op::Add | Op::Eq | Op::Ne) {
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let name = if op == Op::Add { "text_concat" } else { "text_eq" };
                let call = EK::Call(name.into(), vec![*l, *r], Callee::Rt(rt_id(name)));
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
        let ty = match &mut x.kind {
            EK::Int(_) => Ty::Int,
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
                let fields = &env.structs[s].1;
                let Some(i) = fields.iter().position(|f| f.0 == *fname) else {
                    return e(line, format!("struct `{s}` has no field `{fname}`"));
                };
                *idx = i;
                self.deps.insert(s.clone());
                fields[i].1.clone()
            }
            EK::Index(l, i) => {
                self.expr(l, None)?;
                self.want(i, &Ty::Int, "a list index")?;
                match &l.ty {
                    Ty::List(t) => (**t).clone(),
                    t => return e(line, format!("only a list can be indexed, found {t} (for text use `substr` or `ord`)")),
                }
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
            EK::Bin(..) => unreachable!(),
        };
        x.ty = ty;
        Ok(())
    }

    fn call(&mut self, name: &mut String, args: &mut [Expr], callee: &mut Callee, line: u32) -> R<Ty> {
        let env = self.env;
        if let Some((id, params, ret)) = env.fns.get(name.as_str()) {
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
        for i in 0..args.len() {
            let elem = match (name.as_str(), i, args.first().map(|a| &a.ty)) {
                ("push", 1, Some(Ty::List(t))) => Some(t.as_ref().clone()),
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
            _ => {
                let got: Vec<String> = tys.iter().map(|t| t.to_string()).collect();
                return e(line, format!("`{name}` does not accept ({})", got.join(", ")));
            }
        };
        *name = stored.to_string();
        *callee = Callee::Rt(rt_id(stored));
        Ok(ret)
    }
}
