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

use crate::check::*;
use crate::db::Db;
use crate::syntax::*;
use std::collections::BTreeSet;

pub const VERSION: &str = "cgen-8";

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

    fn expr(&mut self, e: &Expr) -> String {
        match &e.kind {
            EK::Int(n) => format!("INT64_C({n})"),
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
                let before = if self.release || *id == self.id {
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
                let v = self.expr(init);
                self.line(&format!("v{slot} = {v};"));
            }
            SK::Assign(target, value) => match &target.kind {
                EK::Local(_, slot) => {
                    let v = self.expr(value);
                    self.line(&format!("v{slot} = {v};"));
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
                        self.line(&format!("v{slot} = ((int64_t *){v})[{i}];"));
                    }
                }
            }
            SK::Match { subject, arms, els } => {
                self.line("{");
                self.ind += 1;
                let s = self.expr(subject);
                let s = self.temp(&s);
                let tag = self.temp(&format!("((int64_t *){s})[0]"));
                let mut first = true;
                for arm in arms {
                    self.line(&format!("{}if ({tag} == {}) {{", if first { "" } else { "} else " }, arm.tag));
                    first = false;
                    self.ind += 1;
                    for (i, (name, slot)) in arm.binds.iter().enumerate() {
                        if name != "_" {
                            self.line(&format!("v{slot} = ((int64_t *){s})[{}];", i + 1));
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
                self.line(&format!("v{slot} = tr_list_get({l}, {i});"));
                self.ind -= 1;
                self.block(body);
                self.line("}");
                self.ind -= 1;
                self.line("}");
            }
            SK::Return(Some(v)) => {
                let v = self.expr(v);
                let v = if self.withs > 0 { self.temp(&v) } else { v };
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
                self.expr(x);
            }
        }
    }

    fn function(&mut self, f: &FnDef) {
        let n = f.params.len();
        let head = format!("int64_t tn_f{}({})", self.id, params(n, "v"));
        self.line(&format!("{}{head} {{", if self.release { "static " } else { "" }));
        self.ind += 1;
        if f.nlocals > n {
            let locals: Vec<String> = (n..f.nlocals).map(|i| format!("v{i} = 0")).collect();
            self.line(&format!("int64_t {};", locals.join(", ")));
        }
        self.ind -= 1;
        self.block(&f.body);
        self.line("  return 0;");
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
    let mut g = Gen { db, release: false, id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, loops: Vec::new(), ind: 0, tag, at: 0 };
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
    let ids: Vec<usize> = db.fn_ids().into_iter().filter(|id| only.map_or(true, |o| o.contains(id))).collect();
    for id in &ids {
        c.push_str(&format!("static int64_t tn_f{id}({});\n", params(arity(db, *id), "v")));
    }
    let mut bodies = String::new();
    for id in &ids {
        let ItemKind::Fn(f) = &db.defs[id].item.kind else { unreachable!() };
        let mut g = Gen { db, release: true, id: *id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, loops: Vec::new(), ind: 0, tag: 0, at: 0 };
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
