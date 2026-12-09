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
//! Memory: a function borrows its arguments and owns what it returns (see
//! the runtime). Here every value of a counted type is either borrowed (a
//! local read where it stands) or owned (anything made or fetched): what
//! borrows an owned value drops it afterwards, and what keeps a borrowed one
//! retains it. A function owns its locals and drops them all at its one
//! exit, `out`.

use crate::check::*;
use crate::db::Db;
use crate::syntax::*;
use std::collections::BTreeSet;

pub const VERSION: &str = "cgen-10";

/// C for a value, and whether this code owns a reference that it must hand
/// on or drop. Always false for a type that is not counted.
type Val = (String, bool);

struct Gen<'a> {
    db: &'a Db,
    release: bool,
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
    /// Which locals hold a counted value, and which of those the function
    /// owns (all but a parameter it never assigns to).
    refs: Vec<bool>,
    owns: Vec<bool>,
    /// Owned temporaries not yet handed on or dropped, for a `?` that leaves
    /// from the middle of an expression.
    live: Vec<String>,
    /// How many hidden locals hold a value across statements (`h0`, ...).
    hidden: usize,
}

fn params(n: usize, name: &str) -> String {
    if n == 0 {
        return "void".into();
    }
    (0..n).map(|i| format!("int64_t {name}{i}")).collect::<Vec<_>>().join(", ")
}

fn handle(db: &Db) -> impl Fn(&str) -> bool + '_ {
    |n| matches!(db.get(n).map(|d| &d.item.kind), Ok(ItemKind::RustType(_)))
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

    fn is_ref(&self, t: &Ty) -> bool {
        is_ref(t, &handle(self.db))
    }

    /// No longer this code's to drop: handed on, or dropped.
    fn moved(&mut self, c: &str) {
        if let Some(i) = self.live.iter().rposition(|x| x == c) {
            self.live.remove(i);
        }
    }

    /// The value as one this code owns and still must hand on (`moved`) or drop.
    fn hold(&mut self, v: Val, ty: &Ty) -> String {
        if v.1 || !self.is_ref(ty) || v.0.starts_with("(int64_t)&s") {
            return v.0;
        }
        let t = self.temp(&format!("tr_retain({})", v.0));
        self.live.push(t.clone());
        t
    }

    /// The value as an owned one, handed on now.
    fn own(&mut self, v: Val, ty: &Ty) -> String {
        let c = self.hold(v, ty);
        self.moved(&c);
        c
    }

    /// Finished with a value that was only used: drop it if it was owned.
    fn done(&mut self, v: &Val) {
        if v.1 {
            self.line(&format!("tr_drop({});", v.0));
            self.moved(&v.0);
        }
    }

    /// The value of an expression that is not counted (a number or a bool),
    /// or of one that is only read here and now.
    fn expr(&mut self, e: &Expr) -> String {
        let v = self.val(e);
        debug_assert!(!v.1, "a counted value used as a plain one");
        v.0
    }

    fn hidden(&mut self) -> String {
        self.hidden += 1;
        format!("h{}", self.hidden - 1)
    }

    /// Sets a local to a value this code owns.
    fn set(&mut self, slot: usize, c: &str) {
        if self.refs[slot] {
            self.line(&format!("tr_drop(v{slot});"));
        }
        self.line(&format!("v{slot} = {c};"));
    }

    /// Leaves the function with `res` set: by `return`, or by `?`.
    fn exit(&mut self) {
        self.leave(0);
        self.line("goto out;");
    }

    fn val(&mut self, e: &Expr) -> Val {
        match &e.kind {
            EK::Int(n) => (format!("INT64_C({n})"), false),
            EK::Float(x) => (format!("(int64_t)UINT64_C({})", x.to_bits()), false),
            EK::FnRef(_, id) => (format!("INT64_C({id})"), false),
            EK::Char(c) => (c.to_string(), false),
            EK::Bool(b) => ((*b as i64).to_string(), false),
            EK::Local(_, slot) => (format!("v{slot}"), false),
            // The text of a literal is never counted or freed.
            EK::Str(s, _) => {
                self.lit += 1;
                let name = format!("s{}_{}", self.id, self.lit);
                let bytes: String = s.bytes().map(|b| format!("\\{b:03o}")).collect();
                self.statics.push_str(&format!(
                    "static const struct {{ uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[{}]; }} {name} = {{ UINT32_MAX, 0, 0, 0, 0, {}, \"{bytes}\" }};\n",
                    s.len() + 1,
                    s.len()
                ));
                (format!("(int64_t)&{name}.len"), false)
            }
            EK::Variant(_, _, args, tag) => {
                let vals: Vec<String> = args.iter().map(|x| { let v = self.val(x); self.hold(v, &x.ty) }).collect();
                let mask = ref_mask(args.iter().map(|x| &x.ty), 1, &handle(self.db));
                let t = self.temp(&format!("tr_alloc({}, UINT64_C({mask}))", args.len() + 1));
                self.line(&format!("((int64_t *){t})[0] = {tag};"));
                for (i, v) in vals.iter().enumerate() {
                    self.line(&format!("((int64_t *){t})[{}] = {v};", i + 1));
                    self.moved(v);
                }
                self.live.push(t.clone());
                (t, true)
            }
            EK::Tuple(parts) => {
                let vals: Vec<String> = parts.iter().map(|x| { let v = self.val(x); self.hold(v, &x.ty) }).collect();
                let mask = ref_mask(parts.iter().map(|x| &x.ty), 0, &handle(self.db));
                let t = self.temp(&format!("tr_alloc({}, UINT64_C({mask}))", parts.len()));
                for (i, v) in vals.iter().enumerate() {
                    self.line(&format!("((int64_t *){t})[{i}] = {v};"));
                    self.moved(v);
                }
                self.live.push(t.clone());
                (t, true)
            }
            EK::StructLit(_, fields) => {
                let vals: Vec<(usize, String)> = fields.iter().map(|(_, x, idx)| { let v = self.val(x); (*idx, self.hold(v, &x.ty)) }).collect();
                let h = handle(self.db);
                let mask = fields.iter().filter(|(_, x, _)| is_ref(&x.ty, &h)).fold(0u64, |m, (_, _, idx)| m | 1 << idx);
                let t = self.temp(&format!("tr_alloc({}, UINT64_C({mask}))", fields.len()));
                for (idx, v) in &vals {
                    self.line(&format!("((int64_t *){t})[{idx}] = {v};"));
                    self.moved(v);
                }
                self.live.push(t.clone());
                (t, true)
            }
            EK::ListLit(items) => {
                let counted = matches!(&e.ty, Ty::List(t) if self.is_ref(t));
                let t = self.temp(&format!("tr_list_new({})", items.len()));
                if counted {
                    self.line(&format!("tr_refs({t}, 1);"));
                }
                self.live.push(t.clone());
                for x in items {
                    let v = self.val(x);
                    if counted {
                        let v = self.own(v, &x.ty);
                        self.line(&format!("tr_push_own({t}, {v});"));
                    } else {
                        self.line(&format!("tr_push({t}, {});", v.0));
                    }
                }
                (t, true)
            }
            EK::MapLit(entries) => {
                let text = matches!(&e.ty, Ty::Map(k, _) if **k == Ty::Text) as i64;
                let t = self.temp(&format!("tr_map_new({text})"));
                let holds = holds(&e.ty, &handle(self.db));
                if holds & 2 != 0 {
                    self.line(&format!("tr_refs({t}, 2);"));
                }
                self.live.push(t.clone());
                for (k, v) in entries {
                    let k = self.val(k);
                    let v = self.val(v);
                    self.line(&format!("tr_map_set({t}, {}, {});", k.0, v.0));
                    self.done(&v);
                    self.done(&k);
                }
                (t, true)
            }
            EK::IfElse(c, a, b) => {
                let c = self.expr(c);
                let t = self.temp("0");
                self.line(&format!("if ({c}) {{"));
                self.ind += 1;
                let v = self.val(a);
                let v = self.own(v, &e.ty);
                self.line(&format!("{t} = {v};"));
                self.ind -= 1;
                self.line("} else {");
                self.ind += 1;
                let v = self.val(b);
                let v = self.own(v, &e.ty);
                self.line(&format!("{t} = {v};"));
                self.ind -= 1;
                self.line("}");
                let owned = self.is_ref(&e.ty);
                if owned {
                    self.live.push(t.clone());
                }
                (t, owned)
            }
            // `expr?`: an error result is returned from the function as it is.
            EK::Try(inner) => {
                let r = self.val(inner);
                self.line(&format!("if (((int64_t *){})[0]) {{", r.0));
                self.ind += 1;
                // Everything else this expression has in hand goes; the
                // error itself is what the function returns.
                for x in self.live.clone() {
                    if x != r.0 {
                        self.line(&format!("tr_drop({x});"));
                    }
                }
                self.line(&if r.1 { format!("res = {};", r.0) } else { format!("res = tr_retain({});", r.0) });
                self.exit();
                self.ind -= 1;
                self.line("}");
                let v = self.temp(&format!("((int64_t *){})[1]", r.0));
                let owned = self.is_ref(&e.ty);
                if owned {
                    self.line(&format!("tr_retain({v});"));
                    self.live.push(v.clone());
                }
                self.done(&r);
                (v, owned)
            }
            EK::Context(_, id, default) => {
                let d = self.val(default);
                let t = self.temp(&format!("tr_ctx_get(INT64_C({id}), {})", d.0));
                let owned = self.is_ref(&e.ty);
                if owned {
                    self.line(&format!("tr_retain({t});"));
                    self.live.push(t.clone());
                }
                self.done(&d);
                (t, owned)
            }
            // `sort_by` hands the runtime the address of the comparing function.
            EK::Call(_, args, Callee::Rt(i)) if RT[*i].0 == "sort_by" => {
                let list = self.val(&args[0]);
                let EK::FnRef(_, id) = &args[1].kind else { unreachable!() };
                let before = if self.release || *id == self.id {
                    format!("(int64_t)&tn_f{id}")
                } else {
                    self.callees.insert(*id);
                    format!("(int64_t)&c{id}")
                };
                let t = self.temp(&format!("tr_sort_by({}, {before})", list.0));
                self.done(&list);
                (t, false)
            }
            EK::Call(_, args, callee) => {
                let a: Vec<Val> = args.iter().map(|x| self.val(x)).collect();
                let codes: Vec<&str> = a.iter().map(|v| v.0.as_str()).collect();
                let call = match callee {
                    Callee::Local(slot) => {
                        let list = if a.is_empty() { "0".to_string() } else { codes.join(", ") };
                        format!("tr_call(v{slot}, (int64_t[]){{ {list} }}, {})", a.len())
                    }
                    Callee::Fn(id) if self.release || *id == self.id => format!("tn_f{id}({})", codes.join(", ")),
                    Callee::Fn(id) => {
                        self.callees.insert(*id);
                        format!("c{id}({})", codes.join(", "))
                    }
                    Callee::Rt(i) => format!("tr_{}({})", RT[*i].0, codes.join(", ")),
                    Callee::Unresolved => unreachable!(),
                };
                let t = self.temp(&call);
                if !self.release && !matches!(callee, Callee::Rt(_)) {
                    self.line(&format!("tr_at = INT64_C({});", self.at));
                }
                // A list or map the runtime made without knowing what it holds.
                if let Callee::Rt(i) = callee {
                    let holds = holds(&e.ty, &handle(self.db));
                    if holds != 0 && matches!(RT[*i].0, "list_new" | "repeat" | "slice" | "map_new") {
                        self.line(&format!("tr_refs({t}, {holds});"));
                    }
                }
                let owned = self.is_ref(&e.ty);
                if owned {
                    self.live.push(t.clone());
                }
                for v in &a {
                    self.done(v);
                }
                (t, owned)
            }
            EK::Field(o, _, idx) => {
                let o = self.val(o);
                let t = self.temp(&format!("((int64_t *){})[{idx}]", o.0));
                let owned = self.is_ref(&e.ty);
                if owned {
                    self.line(&format!("tr_retain({t});"));
                    self.live.push(t.clone());
                }
                self.done(&o);
                (t, owned)
            }
            EK::Index(l, i) => {
                let l = self.val(l);
                let i = self.expr(i);
                let t = self.temp(&format!("tr_list_get({}, {i})", l.0));
                let owned = self.is_ref(&e.ty);
                if owned {
                    self.live.push(t.clone());
                }
                self.done(&l);
                (t, owned)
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
                (t, false)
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
                (self.temp(&v), false)
            }
            EK::Neg(v) => {
                let v = self.expr(v);
                (self.temp(&format!("(int64_t)(0 - (uint64_t){v})")), false)
            }
            EK::Not(v) => {
                let v = self.expr(v);
                (self.temp(&format!("!{v}")), false)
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
        debug_assert!(self.live.is_empty(), "a statement left a value neither handed on nor dropped");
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
                let v = self.val(init);
                let v = self.own(v, &init.ty);
                self.set(*slot, &v);
            }
            SK::Assign(target, value) => match &target.kind {
                EK::Local(_, slot) => {
                    let v = self.val(value);
                    let v = self.own(v, &value.ty);
                    self.set(*slot, &v);
                }
                EK::Index(l, i) => {
                    let l = self.val(l);
                    let i = self.expr(i);
                    let v = self.val(value);
                    self.line(&format!("tr_list_set({}, {i}, {});", l.0, v.0));
                    self.done(&v);
                    self.done(&l);
                }
                EK::Field(o, _, idx) => {
                    let o = self.val(o);
                    let v = self.val(value);
                    let v = self.hold(v, &value.ty);
                    if self.is_ref(&value.ty) {
                        self.line(&format!("tr_drop(((int64_t *){})[{idx}]);", o.0));
                    }
                    self.line(&format!("((int64_t *){})[{idx}] = {v};", o.0));
                    self.moved(&v);
                    self.done(&o);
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
                let v = self.val(init);
                let Ty::Tuple(ts) = &init.ty else { unreachable!() };
                for (i, (name, slot)) in names.iter().enumerate() {
                    if name != "_" {
                        let part = format!("((int64_t *){})[{i}]", v.0);
                        let part = if self.is_ref(&ts[i]) { format!("tr_retain({part})") } else { part };
                        let part = self.temp(&part);
                        self.set(*slot, &part);
                    }
                }
                self.done(&v);
            }
            SK::Match { subject, arms, els } => {
                self.line("{");
                self.ind += 1;
                let s = self.val(subject);
                // Each way on drops the subject once it has what it needs.
                self.moved(&s.0);
                let tag = self.temp(&format!("((int64_t *){})[0]", s.0));
                let mut first = true;
                for arm in arms {
                    self.line(&format!("{}if ({tag} == {}) {{", if first { "" } else { "} else " }, arm.tag));
                    first = false;
                    self.ind += 1;
                    for (i, (name, slot)) in arm.binds.iter().enumerate() {
                        if name != "_" {
                            let part = format!("((int64_t *){})[{}]", s.0, i + 1);
                            let part = if self.is_ref(&arm.tys[i]) { format!("tr_retain({part})") } else { part };
                            let part = self.temp(&part);
                            self.set(*slot, &part);
                        }
                    }
                    if s.1 {
                        self.line(&format!("tr_drop({});", s.0));
                    }
                    self.ind -= 1;
                    self.block(&arm.body);
                }
                self.line(if first { "{" } else { "} else {" });
                if s.1 {
                    self.line(&format!("  tr_drop({});", s.0));
                }
                if let Some(body) = els {
                    self.block(body);
                }
                self.line("}");
                self.ind -= 1;
                self.line("}");
            }
            SK::ForEach { slot, list, body, .. } => {
                self.line("{");
                self.ind += 1;
                // The list is held in a hidden local, so that a `return`
                // from inside the loop drops it with the others.
                let l = self.val(list);
                let l = self.own(l, &list.ty);
                let h = self.hidden();
                self.line(&format!("tr_drop({h});"));
                self.line(&format!("{h} = {l};"));
                let i = self.temp("0");
                self.line(&format!("for (; {i} < tr_list_len({h}); {i}++) {{"));
                self.ind += 1;
                if !self.release {
                    self.line(&format!("tr_at = INT64_C({});", self.tag + s.line as i64));
                }
                let item = self.temp(&format!("tr_list_get({h}, {i})"));
                self.set(*slot, &item);
                self.ind -= 1;
                self.block(body);
                self.line("}");
                self.line(&format!("tr_drop({h});"));
                self.line(&format!("{h} = 0;"));
                self.ind -= 1;
                self.line("}");
            }
            SK::Return(Some(v)) => {
                let x = self.val(v);
                let x = self.own(x, &v.ty);
                self.line(&format!("res = {x};"));
                self.exit();
            }
            SK::Return(None) => self.exit(),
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
                let v = self.val(value);
                let v = self.own(v, &value.ty);
                self.line(&format!("tr_ctx_push(INT64_C({id}), {v}, {});", self.is_ref(&value.ty) as i64));
                self.line("{");
                self.withs += 1;
                self.block(body);
                self.withs -= 1;
                self.line("}");
                self.line("tr_ctx_pop();");
            }
            SK::Expr(x) => {
                let v = self.val(x);
                self.done(&v);
            }
        }
    }

    fn function(&mut self, f: &FnDef) {
        let n = f.params.len();
        let h = handle(self.db);
        self.refs = local_types(f).iter().map(|t| t.map_or(false, |t| is_ref(t, &h))).collect();
        let mut owns = vec![false; self.refs.len()];
        assigned(&f.body, &mut owns);
        for (i, own) in owns.iter_mut().enumerate() {
            *own = self.refs[i] && (i >= n || *own);
        }
        self.owns = owns;
        self.block(&f.body);
        let body = std::mem::take(&mut self.out);
        self.line(&format!("{}int64_t tn_f{}({}) {{", if self.release { "static " } else { "" }, self.id, params(n, "v")));
        let mut locals: Vec<String> = (n..f.nlocals).map(|i| format!("v{i} = 0")).collect();
        locals.extend((0..self.hidden).map(|i| format!("h{i} = 0")));
        locals.push("res = 0".into());
        self.line(&format!("  int64_t {};", locals.join(", ")));
        for i in 0..n {
            if self.owns[i] {
                self.line(&format!("  tr_retain(v{i});"));
            }
        }
        self.out.push_str(&body);
        self.line("out:");
        for i in 0..self.owns.len() {
            if self.owns[i] {
                self.line(&format!("  tr_drop(v{i});"));
            }
        }
        for i in 0..self.hidden {
            self.line(&format!("  tr_drop(h{i});"));
        }
        self.line("  return res;");
        self.line("}");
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
    let mut g = Gen { db, release: false, id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, loops: Vec::new(), ind: 0, tag, at: 0, refs: Vec::new(), owns: Vec::new(), live: Vec::new(), hidden: 0 };
    g.function(f);
    let mut c = format!("// {}\n#include <stdint.h>\n", crate::print::stored().sig(&d.item));
    c.push_str("extern void **tr_slots;\nextern int64_t (*tr_host)(int64_t, int64_t *, int64_t);\nextern int64_t tr_at;\n");
    c.push_str("extern int64_t tr_call(int64_t, int64_t *, int64_t);\nextern int64_t tr_push_own(int64_t, int64_t);\n");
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
    let ids: Vec<usize> = db.fn_ids().into_iter().filter(|id| only.map_or(true, |o| o.contains(id))).collect();
    for id in &ids {
        c.push_str(&format!("static int64_t tn_f{id}({});\n", params(arity(db, *id), "v")));
    }
    let mut bodies = String::new();
    for id in &ids {
        let ItemKind::Fn(f) = &db.defs[id].item.kind else { unreachable!() };
        let mut g = Gen { db, release: true, id: *id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, loops: Vec::new(), ind: 0, tag: 0, at: 0, refs: Vec::new(), owns: Vec::new(), live: Vec::new(), hidden: 0 };
        g.function(f);
        c.push_str(&g.statics);
        bodies.push_str(&format!("// {}\n{}", db.defs[id].item.name, g.out));
    }
    c.push_str(&bodies);
    // Every function by id, for calls through a function value.
    let size = db.defs.keys().next_back().map_or(0, |m| m + 1);
    let callable: BTreeSet<usize> = ids.iter().chain(rust).copied().collect();
    let entries: Vec<String> =
        (0..size).map(|i| if callable.contains(&i) { format!("(void *)tn_f{i}") } else { "0".into() }).collect();
    c.push_str(&format!("void *tr_fn_table[] = {{ {} }};\n", entries.join(", ")));
    if let Some(main) = main {
        c.push_str(&format!("int main(void) {{\n  tn_f{main}();\n  return 0;\n}}\n"));
    }
    c
}
