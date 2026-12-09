//! C generation.
//!
//! Development: one C file per function, compiled to its own shared library.
//! Calls to other definitions go through the slot table, so a callee can be
//! compiled, recompiled or interpreted without touching its callers.
//!
//! Release: every function in one C file with the runtime included, direct
//! calls, and the C compiler's whole-program optimisation.
//!
//! Each intermediate value gets its own C temporary, in source order. C
//! leaves the evaluation order of operands and arguments unspecified; this
//! pins it to the interpreter's left-to-right order.
//!
//! Every value is one 64-bit word, and a result, enum value, tuple or struct
//! is a word pointing at a block. A release build keeps two kinds out of the
//! heap while they are in a local, a parameter or a function's result: a
//! `result`, and a value of an enum none of whose variants has more than one
//! field. Those are small C structs there (`Repr`), and become a block only
//! when stored in a list, map, struct or another value. They cannot be
//! changed or compared, so nothing can tell the difference.

use crate::check::*;
use crate::db::Db;
use crate::syntax::*;
use std::collections::BTreeSet;

pub const VERSION: &str = "cgen-9";

/// How a value is held in C. The number with an enum has a bit set for each
/// variant that has no field: those share one block per variant.
#[derive(Clone, Copy, PartialEq)]
enum Repr {
    /// One word.
    W,
    /// `tr_res`: a result of a one-word value.
    Res,
    /// `tr_en`: a value of a flat enum.
    En(u64),
    /// `tr_res2`: a result of a flat enum.
    ResEn(u64),
}

impl Repr {
    fn c(self) -> &'static str {
        match self {
            Repr::W => "int64_t",
            Repr::Res => "tr_res",
            Repr::En(_) => "tr_en",
            Repr::ResEn(_) => "tr_res2",
        }
    }
    /// C for the word form of `c`, which is held this way.
    fn boxed(self, c: &str) -> String {
        match self {
            Repr::W => c.to_string(),
            Repr::Res => format!("tr_res_box({c})"),
            Repr::En(m) => format!("tr_en_box({c}, UINT64_C({m}))"),
            Repr::ResEn(m) => format!("tr_res2_box({c}, UINT64_C({m}))"),
        }
    }
    /// C for this form of the word `c`.
    fn unboxed(self, c: &str) -> String {
        match self {
            Repr::W => c.to_string(),
            Repr::Res => format!("tr_res_un({c})"),
            Repr::En(_) => format!("tr_en_un({c})"),
            Repr::ResEn(_) => format!("tr_res2_un({c})"),
        }
    }
}

fn flat(db: &Db, ty: &Ty) -> Option<u64> {
    let Ty::Struct(n) = ty else { return None };
    let ItemKind::Enum(vs) = &db.get(n).ok()?.item.kind else { return None };
    if vs.len() > 64 || vs.iter().any(|(_, fields)| fields.len() > 1) {
        return None;
    }
    Some(vs.iter().enumerate().filter(|(_, v)| v.1.is_empty()).fold(0, |m, (i, _)| m | 1 << i))
}

fn repr(db: &Db, unbox: bool, ty: &Ty) -> Repr {
    if !unbox {
        return Repr::W;
    }
    match ty {
        Ty::Result(t) => flat(db, t).map_or(Repr::Res, Repr::ResEn),
        t => flat(db, t).map_or(Repr::W, Repr::En),
    }
}

/// The C forms of a function's parameters and result, when it is one this
/// build compiles (a Rust function takes and gives words).
fn shape(db: &Db, unbox: bool, id: usize) -> (Vec<Repr>, Repr) {
    match &db.defs[&id].item.kind {
        ItemKind::Fn(f) => (f.params.iter().map(|p| repr(db, unbox, &p.ty)).collect(), repr(db, unbox, &f.ret)),
        _ => (vec![Repr::W; arity(db, id)], Repr::W),
    }
}

fn head(db: &Db, unbox: bool, id: usize) -> String {
    let (ps, r) = shape(db, unbox, id);
    let list: Vec<String> = ps.iter().enumerate().map(|(i, p)| format!("{} v{i}", p.c())).collect();
    format!("{} tn_f{id}({})", r.c(), if list.is_empty() { "void".to_string() } else { list.join(", ") })
}

/// The name by which a function is called with words: itself, or a wrapper.
fn entry(db: &Db, unbox: bool, id: usize) -> String {
    let (ps, r) = shape(db, unbox, id);
    if r == Repr::W && ps.iter().all(|p| *p == Repr::W) { format!("tn_f{id}") } else { format!("tn_w{id}") }
}

struct Gen<'a> {
    db: &'a Db,
    release: bool,
    /// Whether results and flat enums are kept out of the heap.
    unbox: bool,
    /// How each local is held, and the function's result.
    slots: Vec<Repr>,
    ret: Repr,
    id: usize,
    out: String,
    statics: String,
    callees: BTreeSet<usize>,
    tmp: usize,
    lit: usize,
    /// How many `with` blocks enclose the statement being written, and for
    /// each enclosing loop, how many enclosed it.
    withs: usize,
    loops: Vec<usize>,
    ind: usize,
    /// `id << 24 | -line of fn`, so adding a line gives the runtime's
    /// location word for a statement.
    tag: i64,
    /// The location word of the statement being generated.
    at: i64,
}

fn params(n: usize, name: &str) -> String {
    if n == 0 {
        return "void".into();
    }
    (0..n).map(|i| format!("int64_t {name}{i}")).collect::<Vec<_>>().join(", ")
}

impl<'a> Gen<'a> {
    fn line(&mut self, s: &str) {
        for _ in 0..self.ind {
            self.out.push_str("  ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn temp(&mut self, value: &str) -> String {
        self.tmp += 1;
        let t = format!("t{}", self.tmp);
        self.line(&format!("int64_t {t} = {value};"));
        t
    }

    fn temp_as(&mut self, r: Repr, value: &str) -> String {
        self.tmp += 1;
        let t = format!("t{}", self.tmp);
        self.line(&format!("{} {t} = {value};", r.c()));
        t
    }

    fn repr(&self, ty: &Ty) -> Repr {
        repr(self.db, self.unbox, ty)
    }

    /// `c`, held as `from`, as C held as `to`. One of them is a word, or
    /// they are the same.
    fn convert(&mut self, c: String, from: Repr, to: Repr) -> String {
        if from == to {
            c
        } else if to == Repr::W {
            self.temp(&from.boxed(&c))
        } else {
            assert!(from == Repr::W);
            self.temp_as(to, &to.unboxed(&c))
        }
    }

    /// The value of an expression as a word.
    fn expr(&mut self, e: &Expr) -> String {
        let (c, r) = self.val(e);
        self.convert(c, r, Repr::W)
    }

    /// The value of an expression held as `to`.
    fn held(&mut self, e: &Expr, to: Repr) -> String {
        let (c, r) = self.val(e);
        self.convert(c, r, to)
    }

    /// Sets a local from C held as `from`.
    fn set(&mut self, slot: usize, c: String, from: Repr) {
        let c = self.convert(c, from, self.slots[slot]);
        self.line(&format!("v{slot} = {c};"));
    }

    /// C for an expression, and how that C holds the value: as a word, or
    /// as its type is held in a local.
    fn val(&mut self, e: &Expr) -> (String, Repr) {
        let c = match &e.kind {
            EK::Local(_, slot) => return (format!("v{slot}"), self.slots[*slot]),
            EK::Variant(_, _, args, tag) if self.repr(&e.ty) != Repr::W => {
                let r = self.repr(&e.ty);
                let made = match r {
                    Repr::ResEn(m) if *tag == 0 => {
                        let v = self.held(&args[0], Repr::En(m));
                        format!("(tr_res2){{ 0, {v} }}")
                    }
                    Repr::ResEn(_) => {
                        let v = self.expr(&args[0]);
                        format!("(tr_res2){{ {tag}, {{ 0, {v}, 0 }} }}")
                    }
                    _ => {
                        let v = args.first().map_or("0".to_string(), |x| self.expr(x));
                        if r == Repr::Res { format!("(tr_res){{ {tag}, {v} }}") } else { format!("(tr_en){{ {tag}, {v}, 0 }}") }
                    }
                };
                return (self.temp_as(r, &made), r);
            }
            EK::IfElse(c, a, b) if self.repr(&e.ty) != Repr::W => {
                let r = self.repr(&e.ty);
                let c = self.expr(c);
                let t = self.temp_as(r, "{ 0 }");
                self.line(&format!("if ({c}) {{"));
                self.ind += 1;
                let a = self.held(a, r);
                self.line(&format!("{t} = {a};"));
                self.ind -= 1;
                self.line("} else {");
                self.ind += 1;
                let b = self.held(b, r);
                self.line(&format!("{t} = {b};"));
                self.ind -= 1;
                self.line("}");
                return (t, r);
            }
            EK::Try(inner) if self.repr(&inner.ty) != Repr::W => {
                let from = self.repr(&inner.ty);
                let r = self.held(inner, from);
                let r = self.temp_as(from, &r);
                let message = if from == Repr::Res { format!("{r}.v") } else { format!("{r}.v.v") };
                let error = match self.ret {
                    Repr::Res => format!("(tr_res){{ {r}.e, {message} }}"),
                    Repr::ResEn(_) => format!("(tr_res2){{ {r}.e, {{ 0, {message}, 0 }} }}"),
                    _ => format!("tr_res_box((tr_res){{ {r}.e, {message} }})"),
                };
                self.line(&format!("if ({r}.e) {{"));
                self.ind += 1;
                self.leave(0);
                self.line(&format!("return {error};"));
                self.ind -= 1;
                self.line("}");
                return match from {
                    Repr::ResEn(m) => (format!("{r}.v"), Repr::En(m)),
                    _ => (format!("{r}.v"), Repr::W),
                };
            }
            EK::Call(_, args, Callee::Fn(id)) if self.unbox => {
                let (ps, r) = shape(self.db, true, *id);
                let a: Vec<String> = args.iter().zip(&ps).map(|(x, p)| self.held(x, *p)).collect();
                return (self.temp_as(r, &format!("tn_f{id}({})", a.join(", "))), r);
            }
            _ => self.word(e),
        };
        (c, Repr::W)
    }

    fn word(&mut self, e: &Expr) -> String {
        match &e.kind {
            EK::Int(n) => format!("INT64_C({n})"),
            EK::Variant(_, _, args, tag) if self.unbox && args.is_empty() && *tag < 64 => format!("(int64_t)&tr_unit[{tag}]"),
            EK::Variant(_, _, args, tag) => {
                let vals: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                let t = self.temp(&format!("tr_alloc({})", args.len() + 1));
                self.line(&format!("((int64_t *){t})[0] = {tag};"));
                for (i, v) in vals.iter().enumerate() {
                    self.line(&format!("((int64_t *){t})[{}] = {v};", i + 1));
                }
                t
            }
            EK::IfElse(c, a, b) => {
                let c = self.expr(c);
                let t = self.temp("0");
                self.line(&format!("if ({c}) {{"));
                self.ind += 1;
                let a = self.expr(a);
                self.line(&format!("{t} = {a};"));
                self.ind -= 1;
                self.line("} else {");
                self.ind += 1;
                let b = self.expr(b);
                self.line(&format!("{t} = {b};"));
                self.ind -= 1;
                self.line("}");
                t
            }
            EK::Float(x) => format!("(int64_t)UINT64_C({})", x.to_bits()),
            EK::Tuple(parts) => {
                let vals: Vec<String> = parts.iter().map(|x| self.expr(x)).collect();
                let t = self.temp(&format!("tr_alloc({})", parts.len()));
                for (i, v) in vals.iter().enumerate() {
                    self.line(&format!("((int64_t *){t})[{i}] = {v};"));
                }
                t
            }
            // `expr?`: an error result is returned from the function as it is.
            EK::Try(inner) => {
                let r = self.expr(inner);
                let r = self.temp(&r);
                if self.withs > 0 {
                    self.line(&format!("if (((int64_t *){r})[0]) {{"));
                    self.ind += 1;
                    self.leave(0);
                    self.line(&format!("return {r};"));
                    self.ind -= 1;
                    self.line("}");
                } else {
                    self.line(&format!("if (((int64_t *){r})[0]) return {r};"));
                }
                self.temp(&format!("((int64_t *){r})[1]"))
            }
            // A function as a value is its definition id.
            EK::FnRef(_, id) => format!("INT64_C({id})"),
            EK::Char(c) => c.to_string(),
            EK::Bool(b) => (*b as i64).to_string(),
            EK::Str(s, _) => {
                self.lit += 1;
                let name = format!("s{}_{}", self.id, self.lit);
                let bytes: String = s.bytes().map(|b| format!("\\{b:03o}")).collect();
                self.statics.push_str(&format!(
                    "static const struct {{ int64_t len; char d[{}]; }} {name} = {{ {}, \"{bytes}\" }};\n",
                    s.len() + 1,
                    s.len()
                ));
                format!("(int64_t)&{name}")
            }
            EK::Local(_, slot) => format!("v{slot}"),
            EK::Context(_, id, default) => {
                let d = self.expr(default);
                self.temp(&format!("tr_ctx_get(INT64_C({id}), {d})"))
            }
            // `sort_by` hands the runtime the address of the comparing function.
            EK::Call(_, args, Callee::Rt(i)) if RT[*i].0 == "sort_by" => {
                let list = self.expr(&args[0]);
                let EK::FnRef(_, id) = &args[1].kind else { unreachable!() };
                let before = if self.release {
                    format!("(int64_t)&{}", entry(self.db, self.unbox, *id))
                } else if *id == self.id {
                    format!("(int64_t)&tn_f{id}")
                } else {
                    self.callees.insert(*id);
                    format!("(int64_t)&c{id}")
                };
                self.temp(&format!("tr_sort_by({list}, {before})"))
            }
            EK::Call(_, args, Callee::Local(slot)) => {
                let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                let list = if a.is_empty() { "0".to_string() } else { a.join(", ") };
                let t = self.temp(&format!("tr_call(v{slot}, (int64_t[]){{ {list} }}, {})", a.len()));
                if !self.release {
                    self.line(&format!("tr_at = INT64_C({});", self.at));
                }
                t
            }
            EK::Call(_, args, callee) => {
                let a: Vec<String> = args.iter().map(|x| self.expr(x)).collect();
                let f = match callee {
                    Callee::Fn(id) if self.release || *id == self.id => format!("tn_f{id}"),
                    Callee::Fn(id) => {
                        self.callees.insert(*id);
                        format!("c{id}")
                    }
                    Callee::Rt(i) => format!("tr_{}", RT[*i].0),
                    Callee::Unresolved | Callee::Local(_) => unreachable!(),
                };
                let t = self.temp(&format!("{f}({})", a.join(", ")));
                if !self.release && matches!(callee, Callee::Fn(_)) {
                    self.line(&format!("tr_at = INT64_C({});", self.at));
                }
                t
            }
            EK::Field(o, _, idx) => {
                let o = self.expr(o);
                self.temp(&format!("((int64_t *){o})[{idx}]"))
            }
            EK::Index(l, i) => {
                let l = self.expr(l);
                let i = self.expr(i);
                self.temp(&format!("tr_list_get({l}, {i})"))
            }
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                let l = self.expr(l);
                let t = self.temp(&l);
                self.line(&format!("if ({}{t}) {{", if *op == Op::And { "" } else { "!" }));
                self.ind += 1;
                let r = self.expr(r);
                self.line(&format!("{t} = {r};"));
                self.ind -= 1;
                self.line("}");
                t
            }
            EK::Bin(op, l, r) => {
                let a = self.expr(l);
                let b = self.expr(r);
                let wrap = |c: &str| format!("(int64_t)((uint64_t){a} {c} (uint64_t){b})");
                let v = match op {
                    Op::Add => wrap("+"),
                    Op::Sub => wrap("-"),
                    Op::Mul => wrap("*"),
                    Op::Div => format!("tr_div({a}, {b})"),
                    Op::Mod => format!("tr_mod({a}, {b})"),
                    Op::Eq => format!("{a} == {b}"),
                    Op::Ne => format!("{a} != {b}"),
                    Op::Lt => format!("{a} < {b}"),
                    Op::Le => format!("{a} <= {b}"),
                    Op::Gt => format!("{a} > {b}"),
                    Op::Ge => format!("{a} >= {b}"),
                    Op::And | Op::Or => unreachable!(),
                };
                self.temp(&v)
            }
            EK::Neg(v) => {
                let v = self.expr(v);
                self.temp(&format!("(int64_t)(0 - (uint64_t){v})"))
            }
            EK::Not(v) => {
                let v = self.expr(v);
                self.temp(&format!("!{v}"))
            }
            EK::StructLit(_, fields) => {
                let vals: Vec<(usize, String)> = fields.iter().map(|(_, x, idx)| (*idx, self.expr(x))).collect();
                let t = self.temp(&format!("tr_alloc({})", fields.len()));
                for (idx, v) in vals {
                    self.line(&format!("((int64_t *){t})[{idx}] = {v};"));
                }
                t
            }
            EK::ListLit(items) => {
                let vals: Vec<String> = items.iter().map(|x| self.expr(x)).collect();
                let t = self.temp(&format!("tr_list_new({})", items.len()));
                for v in vals {
                    self.line(&format!("tr_push({t}, {v});"));
                }
                t
            }
            EK::MapLit(entries) => {
                let text = matches!(&e.ty, Ty::Map(k, _) if **k == Ty::Text) as i64;
                let t = self.temp(&format!("tr_map_new({text})"));
                for (k, v) in entries {
                    let k = self.expr(k);
                    let v = self.expr(v);
                    self.line(&format!("tr_map_set({t}, {k}, {v});"));
                }
                t
            }
        }
    }

    fn block(&mut self, body: &[Stmt]) {
        self.ind += 1;
        for s in body {
            self.stmt(s);
        }
        self.ind -= 1;
    }

    /// Before leaving by `return`, `break` or `continue`: gives back the old
    /// value of every context set by a `with` being left, down to `keep`.
    fn leave(&mut self, keep: usize) {
        for _ in keep..self.withs {
            self.line("tr_ctx_pop();");
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        let is_loop = matches!(s.kind, SK::While(..) | SK::For { .. } | SK::ForEach { .. });
        if is_loop {
            self.loops.push(self.withs);
        }
        self.stmt_inner(s);
        if is_loop {
            self.loops.pop();
        }
    }

    fn stmt_inner(&mut self, s: &Stmt) {
        if !self.release {
            self.at = self.tag + s.line as i64;
            self.line(&format!("tr_at = INT64_C({});", self.at));
        }
        match &s.kind {
            SK::Let { init, slot, .. } => {
                let (v, r) = self.val(init);
                self.set(*slot, v, r);
            }
            SK::Assign(target, value) => match &target.kind {
                EK::Local(_, slot) => {
                    let (v, r) = self.val(value);
                    self.set(*slot, v, r);
                }
                EK::Index(l, i) => {
                    let l = self.expr(l);
                    let i = self.expr(i);
                    let v = self.expr(value);
                    self.line(&format!("tr_list_set({l}, {i}, {v});"));
                }
                EK::Field(o, _, idx) => {
                    let o = self.expr(o);
                    let v = self.expr(value);
                    self.line(&format!("((int64_t *){o})[{idx}] = {v};"));
                }
                _ => unreachable!(),
            },
            SK::If(c, t, e) => {
                let c = self.expr(c);
                self.line(&format!("if ({c}) {{"));
                self.block(t);
                if !e.is_empty() {
                    self.line("} else {");
                    self.block(e);
                }
                self.line("}");
            }
            SK::While(c, body) => {
                self.line("for (;;) {");
                self.ind += 1;
                // The condition is on the `while` line, each time round.
                if !self.release {
                    self.line(&format!("tr_at = INT64_C({});", self.tag + s.line as i64));
                }
                let c = self.expr(c);
                self.line(&format!("if (!{c}) break;"));
                self.ind -= 1;
                self.block(body);
                self.line("}");
            }
            SK::For { slot, lo, hi, body, .. } => {
                self.line("{");
                self.ind += 1;
                let lo = self.expr(lo);
                let hi = self.expr(hi);
                let hi = self.temp(&hi);
                self.line(&format!("for (v{slot} = {lo}; v{slot} < {hi}; v{slot}++) {{"));
                self.block(body);
                self.line("}");
                self.ind -= 1;
                self.line("}");
            }
            SK::LetTuple { names, init, .. } => {
                let v = self.expr(init);
                let v = self.temp(&v);
                for (i, (name, slot)) in names.iter().enumerate() {
                    if name != "_" {
                        self.set(*slot, format!("((int64_t *){v})[{i}]"), Repr::W);
                    }
                }
            }
            SK::Match { subject, arms, els } => {
                self.line("{");
                self.ind += 1;
                let (s, held) = self.val(subject);
                let s = self.temp_as(held, &s);
                let tag = self.temp(&if held == Repr::W { format!("((int64_t *){s})[0]") } else { format!("{s}.e") });
                let mut first = true;
                for arm in arms {
                    self.line(&format!("{}if ({tag} == {}) {{", if first { "" } else { "} else " }, arm.tag));
                    first = false;
                    self.ind += 1;
                    for (i, (name, slot)) in arm.binds.iter().enumerate() {
                        if name == "_" {
                            continue;
                        }
                        match held {
                            Repr::W => self.set(*slot, format!("((int64_t *){s})[{}]", i + 1), Repr::W),
                            Repr::ResEn(m) if arm.tag == 0 => self.set(*slot, format!("{s}.v"), Repr::En(m)),
                            Repr::ResEn(_) => self.set(*slot, format!("{s}.v.v"), Repr::W),
                            _ => self.set(*slot, format!("{s}.v"), Repr::W),
                        }
                    }
                    self.ind -= 1;
                    self.block(&arm.body);
                }
                if let Some(body) = els {
                    self.line(if first { "{" } else { "} else {" });
                    self.block(body);
                }
                if !first || els.is_some() {
                    self.line("}");
                }
                self.ind -= 1;
                self.line("}");
            }
            SK::ForEach { slot, list, body, .. } => {
                self.line("{");
                self.ind += 1;
                let l = self.expr(list);
                let l = self.temp(&l);
                let i = self.temp("0");
                self.line(&format!("for (; {i} < tr_list_len({l}); {i}++) {{"));
                self.ind += 1;
                if !self.release {
                    self.line(&format!("tr_at = INT64_C({});", self.tag + s.line as i64));
                }
                self.set(*slot, format!("tr_list_get({l}, {i})"), Repr::W);
                self.ind -= 1;
                self.block(body);
                self.line("}");
                self.ind -= 1;
                self.line("}");
            }
            SK::Return(Some(v)) => {
                let v = self.held(v, self.ret);
                let v = if self.withs > 0 { self.temp_as(self.ret, &v) } else { v };
                self.leave(0);
                self.line(&format!("return {v};"));
            }
            SK::Return(None) => {
                self.leave(0);
                self.line("return 0;");
            }
            SK::Break => {
                self.leave(*self.loops.last().unwrap_or(&0));
                self.line("break;");
            }
            SK::Continue => {
                self.leave(*self.loops.last().unwrap_or(&0));
                self.line("continue;");
            }
            // Tests are only ever interpreted.
            SK::Expect(_) | SK::Comment(_) => {}
            SK::With { id, value, body, .. } => {
                let v = self.expr(value);
                self.line(&format!("tr_ctx_push(INT64_C({id}), {v});"));
                self.line("{");
                self.withs += 1;
                self.block(body);
                self.withs -= 1;
                self.line("}");
                self.line("tr_ctx_pop();");
            }
            SK::Expr(x) => {
                self.val(x);
            }
        }
    }

    fn function(&mut self, f: &FnDef) {
        let n = f.params.len();
        let mut types: Vec<Option<&Ty>> = vec![None; f.nlocals];
        for (i, p) in f.params.iter().enumerate() {
            types[i] = Some(&p.ty);
        }
        self.local_types(&f.body, &mut types);
        self.slots = types.iter().map(|t| t.map_or(Repr::W, |t| self.repr(t))).collect();
        self.ret = self.repr(&f.ret);
        let head = head(self.db, self.unbox, self.id);
        self.line(&format!("{}{head} {{", if self.release { "static " } else { "" }));
        self.ind += 1;
        for i in n..f.nlocals {
            let r = self.slots[i];
            self.line(&format!("{} v{i} = {};", r.c(), if r == Repr::W { "0" } else { "{ 0 }" }));
        }
        self.ind -= 1;
        self.block(&f.body);
        self.line(&format!("  return {};", if self.ret == Repr::W { "0".to_string() } else { format!("({}){{ 0 }}", self.ret.c()) }));
        self.line("}");
    }

    /// The type of every local that is declared with one that matters here.
    fn local_types<'b>(&self, body: &'b [Stmt], types: &mut Vec<Option<&'b Ty>>) {
        for s in body {
            match &s.kind {
                SK::Let { ty, init, slot, .. } => types[*slot] = Some(ty.as_ref().unwrap_or(&init.ty)),
                SK::LetTuple { names, init, .. } => {
                    if let Ty::Tuple(ts) = &init.ty {
                        for ((_, slot), t) in names.iter().zip(ts) {
                            types[*slot] = Some(t);
                        }
                    }
                }
                SK::ForEach { slot, list, body, .. } => {
                    if let Ty::List(t) = &list.ty {
                        types[*slot] = Some(t);
                    }
                    self.local_types(body, types);
                }
                SK::Match { subject, arms, els } => {
                    for arm in arms {
                        // What a variant binds is held as a word unless it
                        // is the value of a result.
                        if let (Ty::Result(t), 0, Some((_, slot))) = (&subject.ty, arm.tag, arm.binds.first()) {
                            types[*slot] = Some(t);
                        }
                        self.local_types(&arm.body, types);
                    }
                    if let Some(body) = els {
                        self.local_types(body, types);
                    }
                }
                SK::If(_, a, b) => {
                    self.local_types(a, types);
                    self.local_types(b, types);
                }
                SK::While(_, body) | SK::For { body, .. } | SK::With { body, .. } => self.local_types(body, types),
                _ => {}
            }
        }
    }
}

fn arity(db: &Db, id: usize) -> usize {
    match &db.defs[&id].item.kind {
        ItemKind::Fn(f) => f.params.len(),
        ItemKind::RustFn { params, .. } => params.len(),
        _ => unreachable!(),
    }
}

fn rt_protos() -> String {
    let mut s = String::new();
    for (name, n) in RT {
        s.push_str(&format!("extern int64_t tr_{name}({});\n", params(*n, "a")));
    }
    s
}

/// One resolved function as a self-contained C file for a development build.
pub fn dev_unit(db: &Db, id: usize) -> String {
    let d = &db.defs[&id];
    let ItemKind::Fn(f) = &d.item.kind else { unreachable!() };
    let tag = ((id as i64) << 24) - d.item.line as i64;
    let mut g = Gen { db, release: false, unbox: false, slots: Vec::new(), ret: Repr::W, id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, loops: Vec::new(), ind: 0, tag, at: 0 };
    g.function(f);
    let mut c = format!("// {}\n#include <stdint.h>\n", crate::print::stored().sig(&d.item));
    c.push_str("extern void **tr_slots;\nextern int64_t (*tr_host)(int64_t, int64_t *, int64_t);\nextern int64_t tr_at;\n");
    c.push_str("extern int64_t tr_call(int64_t, int64_t *, int64_t);\n");
    c.push_str(&rt_protos());
    c.push_str(&g.statics);
    for callee in &g.callees {
        let n = arity(g.db, *callee);
        let names: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
        let types = if n == 0 { "void".to_string() } else { vec!["int64_t"; n].join(", ") };
        c.push_str(&format!(
            "static inline int64_t c{callee}({}) {{\n  void *f = tr_slots[{callee}];\n  if (__builtin_expect(f != 0, 1)) return ((int64_t (*)({types}))f)({});\n  int64_t av[{}] = {{ {} }};\n  return tr_host({callee}, av, {n});\n}}\n",
            params(n, "a"),
            names.join(", "),
            n.max(1),
            if n == 0 { "0".to_string() } else { names.join(", ") },
        ));
    }
    c.push_str(&g.out);
    c
}

/// The whole program as one C file. Every function must be resolved.
/// `only` limits the functions included (a browser build takes just what it
/// needs); `visible` makes the runtime's functions linkable from outside.
pub fn release_unit(db: &Db, main: Option<usize>, runtime: &str, rust: &[usize], only: Option<&BTreeSet<usize>>, visible: bool) -> String {
    let mut c = format!("#define TR_STATIC\n{}{runtime}\n", if rust.is_empty() && !visible { "" } else { "#define TR_EXTERN\n" });
    for id in rust {
        c.push_str(&format!("extern int64_t tn_f{id}({});\n", params(arity(db, *id), "v")));
    }
    // What a page calls is called with words, so a browser build keeps them.
    let unbox = !visible;
    let ids: Vec<usize> = db.fn_ids().into_iter().filter(|id| only.map_or(true, |o| o.contains(id))).collect();
    for id in &ids {
        c.push_str(&format!("static {};\n", head(db, unbox, *id)));
    }
    // A function that takes or gives a value held out of the heap, as it is
    // called through a function value or by the runtime: with words.
    for id in &ids {
        let (ps, r) = shape(db, unbox, *id);
        let name = entry(db, unbox, *id);
        if name.starts_with("tn_w") {
            let args: Vec<String> = ps.iter().enumerate().map(|(i, p)| p.unboxed(&format!("a{i}"))).collect();
            c.push_str(&format!(
                "static int64_t {name}({}) {{\n  return {};\n}}\n",
                params(ps.len(), "a"),
                r.boxed(&format!("tn_f{id}({})", args.join(", ")))
            ));
        }
    }
    let mut bodies = String::new();
    for id in &ids {
        let ItemKind::Fn(f) = &db.defs[id].item.kind else { unreachable!() };
        let mut g = Gen { db, release: true, unbox, slots: Vec::new(), ret: Repr::W, id: *id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, loops: Vec::new(), ind: 0, tag: 0, at: 0 };
        g.function(f);
        c.push_str(&g.statics);
        bodies.push_str(&format!("// {}\n{}", db.defs[id].item.name, g.out));
    }
    c.push_str(&bodies);
    // Every function by id, for calls through a function value.
    let size = db.defs.keys().next_back().map_or(0, |m| m + 1);
    let callable: BTreeSet<usize> = ids.iter().chain(rust).copied().collect();
    let entries: Vec<String> =
        (0..size).map(|i| if callable.contains(&i) { format!("(void *){}", entry(db, unbox, i)) } else { "0".into() }).collect();
    c.push_str(&format!("void *tr_fn_table[] = {{ {} }};\n", entries.join(", ")));
    if let Some(main) = main {
        c.push_str(&format!("int main(void) {{\n  tn_f{main}();\n  return 0;\n}}\n"));
    }
    c
}
