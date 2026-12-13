//! The interpreter: walks resolved definitions directly.
//!
//! Values are the same 64-bit words compiled code uses, and every operation
//! with a non-obvious edge goes through the shared C runtime, so a call may
//! cross between interpreted and compiled definitions in either direction.
//!
//! Memory follows the runtime's rule: a function borrows its arguments and
//! owns what it returns. `eval` gives a value the caller owns (when its type
//! is a counted one); `peek` gives one to read and no more, which for a local
//! is the local itself. A frame owns every counted local and drops them all
//! when the function is left.

use crate::check::*;
use crate::syntax::*;
use std::ffi::c_void;

/// A function written with `|...|`, as the definition a call of it runs.
pub struct Lifted {
    pub def: FnDef,
    pub refs: Vec<u8>,
    pub owner: usize,
}

pub struct Machine<'a> {
    /// Resolved functions by id, each with the line its `fn` is on; `None`
    /// for ids that are compiled or unused.
    pub fns: Vec<Option<(&'a FnDef, u32)>>,
    /// The runtime's record of where execution is: `id << 24 | line`, with
    /// lines counted from the `fn` line.
    pub at: *mut i64,
    /// Compiled entry points by id; null when the definition is interpreted.
    pub native: Vec<*mut c_void>,
    /// Runtime functions in `check::RT` order.
    pub rt: Vec<*mut c_void>,
    pub push: usize,
    pub list_len: usize,
    pub map_set: usize,
    pub sort_by: usize,
    pub fault: usize,
    /// Called with true before, and false after, making the text of a
    /// literal, which is kept for as long as the definition is. A host whose
    /// memory is emptied after each call uses it to keep these apart.
    pub literal: fn(bool),
    /// Runtime id of `retain`; `drop`, `forever` and `refs` follow it.
    pub retain: usize,
    /// The names of `rust type`s: values of those are Rust's own pointers,
    /// not counted blocks.
    pub handles: std::collections::HashSet<String>,
    /// For each definition id, a bit for each `mut` parameter; and the bits
    /// of the function now running. Such a local holds the address of the
    /// word the caller's value is in.
    pub muts: Vec<u32>,
    pub cur: std::cell::Cell<u32>,
    /// The locals of the function now running. A function with type
    /// parameters has, in its first locals, whether each is a counted type.
    pub frame: std::cell::Cell<*const i64>,
    /// For each function run so far, which of its locals hold counted values.
    /// (1: counted. 2 + i: counted if type parameter i is.)
    pub slot_refs: std::cell::RefCell<Vec<Option<std::rc::Rc<Vec<u8>>>>>,
    /// What each struct and enum is made of, to show values with.
    pub shapes: std::collections::HashMap<String, Shape>,
    /// The function being run (for one written inside another, the one
    /// around it).
    pub cur_id: std::cell::Cell<usize>,
    /// What `exec` adds to a line number to say where the program is.
    pub cur_tag: std::cell::Cell<i64>,
    /// The functions written with `|...|` that have been made so far, by
    /// what their blocks call them.
    pub lifted: std::cell::RefCell<std::collections::HashMap<i64, *const Lifted>>,
    /// The block that stands for each function used as a value.
    pub fn_values: std::cell::RefCell<Vec<i64>>,
    /// The runtime's `closure`.
    pub closure: usize,
    /// Runtime id of `ctx_push`; `ctx_get` is one before it, `ctx_pop` one after.
    pub ctx: usize,
    /// Set when an `expr?` inside a larger expression met an error: the rest
    /// of that expression is skipped and the statement returns `bail_value`.
    pub bail: std::cell::Cell<bool>,
    /// The list of each constant that is one, made at its first use and
    /// kept: by where its value is written.
    pub tables: std::cell::RefCell<std::collections::HashMap<usize, i64>>,
    /// For each block that has them, by where its statements are: the
    /// locals to let go after each statement, as compiled code does (a
    /// local is dropped after the last statement of its block that names it).
    pub early: std::cell::RefCell<std::collections::HashMap<usize, Option<std::rc::Rc<Vec<Vec<usize>>>>, std::hash::BuildHasherDefault<ByAddress>>>,
    pub bail_value: std::cell::Cell<i64>,
    /// 1 or 2 when what set `bail` was a `break` or a `continue`.
    pub bail_jump: std::cell::Cell<u8>,
    /// The lowest address the stack may reach before a call is refused with a
    /// fault, or 0 for no check. Without it, recursion that is too deep ends
    /// the process with no explanation.
    pub stack_floor: std::cell::Cell<usize>,
    /// How many interpreted calls may be in progress at once, or 0 for no
    /// limit. A browser's own stack is small and cannot be measured from
    /// inside, so there the limit is a count.
    pub max_depth: usize,
    pub depth: std::cell::Cell<usize>,
}

/// The machine running, for calls that come back in from C.
pub static mut MACHINE: *const Machine<'static> = std::ptr::null();
/// The function `sort_by` is currently ordering with.
/// The fields of each struct, and the variants of each enum with theirs.
pub enum Shape {
    Struct(Vec<(String, Ty)>),
    Enum(Vec<(String, Vec<Ty>)>),
}

/// What a failed `expect` needs to show any value.
#[cfg(not(target_arch = "wasm32"))]
pub fn shapes(db: &crate::db::Db) -> std::collections::HashMap<String, Shape> {
    let mut out = std::collections::HashMap::new();
    for d in db.defs.values() {
        match &d.item.kind {
            ItemKind::Struct(fields) => {
                out.insert(d.item.name.clone(), Shape::Struct(fields.iter().map(|p| (p.name.clone(), p.ty.clone())).collect()));
            }
            ItemKind::Enum(variants) => {
                let vs = variants.iter().map(|v| (v.0.clone(), v.1.iter().map(|p| p.ty.clone()).collect())).collect();
                out.insert(d.item.name.clone(), Shape::Enum(vs));
            }
            _ => {}
        }
    }
    out
}

/// Hashes an address by multiplying it: the keys are where blocks of
/// statements are, looked up each time one runs.
#[derive(Default)]
pub struct ByAddress(u64);
impl std::hash::Hasher for ByAddress {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ *b as u64).wrapping_mul(0x100000001b3);
        }
    }
    fn write_usize(&mut self, n: usize) {
        self.0 = (n as u64).wrapping_mul(0x9e3779b97f4a7c15);
    }
}

/// A value as text, for a failed `expect`, written the way it would be in
/// a program. `None` for what cannot be shown (a function, a Rust value).
fn render(v: i64, ty: &Ty, shapes: &std::collections::HashMap<String, Shape>, big: &dyn Fn(&str, i64) -> String, raw: &dyn Fn(&str, i64) -> i64, out: &mut String) -> Option<()> {
    // (A long value is cut short, once.)
    if out.ends_with("...") {
        return Some(());
    }
    if out.len() > 2000 {
        out.push_str("...");
        return Some(());
    }
    let word = |i: usize| unsafe { *(v as *const i64).add(i) };
    let list = |out: &mut String, open: &str, items: &mut dyn Iterator<Item = (i64, &Ty)>, close: &str| -> Option<()> {
        out.push_str(open);
        for (i, (w, t)) in items.enumerate() {
            if out.ends_with("...") {
                return Some(());
            }
            if i > 0 {
                out.push_str(", ");
            }
            render(w, t, shapes, big, raw, out)?;
        }
        if !out.ends_with("...") {
            out.push_str(close);
        }
        Some(())
    };
    match ty {
        Ty::Int => out.push_str(&v.to_string()),
        Ty::Bool => out.push_str(&(v != 0).to_string()),
        Ty::Float => out.push_str(&big("float_to_text", v)),
        Ty::Big => out.push_str(&big("big_to_text", v)),
        Ty::Text => unsafe {
            let len = *(v as *const i64) as usize;
            let bytes = std::slice::from_raw_parts((v as *const u8).add(8), len);
            // Text is bytes: what is not UTF-8 is shown byte by byte.
            out.push('"');
            for chunk in bytes.utf8_chunks() {
                // (Escapes as a program writes them.)
                for c in chunk.valid().chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\t' => out.push_str("\\t"),
                        '\r' => out.push_str("\\r"),
                        c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
                        c => out.push(c),
                    }
                }
                for b in chunk.invalid() {
                    out.push_str(&format!("\\x{b:02x}"));
                }
            }
            out.push('"');
        },
        Ty::List(t) => {
            let d = word(2) as *const i64;
            list(out, "[", &mut (0..word(0) as usize).map(|i| (unsafe { *d.add(i) }, &**t)), "]")?;
        }
        Ty::Tuple(ts) => list(out, "(", &mut ts.iter().enumerate().map(|(i, t)| (word(i), t)), ")")?,
        Ty::Map(k, val) => {
            // (A map that is changes over another is walked as a plain one.)
            let whole = if word(7) != 0 { raw("map_plain", v) } else { 0 };
            let word = |i: usize| unsafe { *((if whole != 0 { whole } else { v }) as *const i64).add(i) };
            let (used, e) = (word(2) as usize, word(4) as *const i64);
            out.push('{');
            let mut first = true;
            for i in 0..used {
                // (An entry: key, value, and a word whose lowest bit says it is there.)
                let ent = unsafe { std::slice::from_raw_parts(e.add(i * 3), 3) };
                if ent[2] & 1 == 0 {
                    continue;
                }
                if out.ends_with("...") {
                    return Some(());
                }
                if !first {
                    out.push_str(", ");
                }
                first = false;
                render(ent[0], k, shapes, big, raw, out)?;
                if out.ends_with("...") {
                    return Some(());
                }
                out.push_str(": ");
                render(ent[1], val, shapes, big, raw, out)?;
            }
            if !out.ends_with("...") {
                out.push('}');
            }
            if whole != 0 {
                raw("drop", whole);
            }
        }
        Ty::Result(t, failed) => match (word(0), &**t) {
            (0, Ty::Unit) => out.push_str("ok()"),
            (0, t) => list(out, "ok(", &mut std::iter::once((word(1), t)), ")")?,
            _ => list(out, "err(", &mut std::iter::once((word(1), &**failed)), ")")?,
        },
        Ty::Opt(t) => match word(0) {
            0 => list(out, "some(", &mut std::iter::once((word(1), &**t)), ")")?,
            _ => out.push_str("none"),
        },
        Ty::Of(n, args) if matches!(shapes.get(n)?, Shape::Enum(_)) => {
            let Shape::Enum(variants) = shapes.get(n)? else { return None };
            let chosen: Vec<Option<Ty>> = args.iter().cloned().map(Some).collect();
            let (name, tys) = variants.get(word(0) as usize)?;
            let tys: Vec<Ty> = tys.iter().map(|t| crate::check::subst(t, &chosen)).collect();
            out.push_str(crate::syntax::leaf(n));
            out.push('.');
            out.push_str(name);
            if !tys.is_empty() {
                list(out, "(", &mut tys.iter().enumerate().map(|(i, t)| (word(i + 1), t)), ")")?;
            }
        }
        Ty::Of(n, args) => {
            let Shape::Struct(fields) = shapes.get(n)? else { return None };
            out.push_str(crate::syntax::leaf(n));
            out.push_str(" { ");
            for (i, (name, t)) in crate::check::fields_for(fields, args).iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(name);
                out.push_str(": ");
                render(word(i), t, shapes, big, raw, out)?;
                if out.ends_with("...") {
                    return Some(());
                }
            }
            out.push_str(" }");
        }
        Ty::Struct(n) => match shapes.get(n)? {
            Shape::Struct(fields) => {
                out.push_str(crate::syntax::leaf(n));
                out.push_str(" { ");
                for (i, (name, t)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(name);
                    out.push_str(": ");
                    render(word(i), t, shapes, big, raw, out)?;
                    if out.ends_with("...") {
                        return Some(());
                    }
                }
                out.push_str(" }");
            }
            Shape::Enum(variants) => {
                let (name, tys) = variants.get(word(0) as usize)?;
                out.push_str(crate::syntax::leaf(n));
                out.push('.');
                out.push_str(name);
                if !tys.is_empty() {
                    list(out, "(", &mut tys.iter().enumerate().map(|(i, t)| (word(i + 1), t)), ")")?;
                }
            }
        },
        _ => return None,
    }
    Some(())
}

/// At statement level: if an `expr?` in what was just evaluated met an
/// error, return it from the function now.
macro_rules! stop {
    ($s:expr) => {
        if let Some(r) = $s.bailed() {
            return $s.flow(r);
        }
    };
}

static mut SORT_FN: usize = 0;
/// While a test runs: one byte per definition id, set when it is called.
pub static mut COVER: *mut u8 = std::ptr::null_mut();
pub static mut COVER_LEN: usize = 0;
/// Locals of a function that fit in its native stack frame.
const SMALL_FRAME: usize = 16;

/// Entry point for compiled code (and the runtime's `tr_call`) reaching a
/// definition that is interpreted.
pub unsafe extern "C" fn host_call(id: i64, argv: *const i64, argc: i64) -> i64 {
    let args = std::slice::from_raw_parts(argv, argc as usize);
    // (Below zero: a function written inside an interpreted one.)
    if id < 0 {
        return (*MACHINE).call_lambda(-1 - id, args);
    }
    (*MACHINE).call(id as usize, args)
}

/// What the runtime's sort calls to compare two items while interpreting.
unsafe extern "C" fn sort_before(a: i64, b: i64) -> i64 {
    (*MACHINE).call(SORT_FN, &[a, b])
}

/// Whether an expression plainly has nothing to do with the local in `slot`.
fn apart(e: &Expr, slot: usize) -> bool {
    match &e.kind {
        EK::Str(..) | EK::Int(_) | EK::Hex(..) | EK::Float(_) | EK::Char(_) | EK::Bool(_) => true,
        EK::Local(_, s) => *s != slot,
        EK::Call(_, args, _) => args.iter().all(|a| apart(a, slot)),
        EK::Field(o, _, _) => apart(o, slot),
        EK::Index(a, b) | EK::Bin(_, a, b) => apart(a, slot) && apart(b, slot),
        _ => false,
    }
}

enum Flow {
    Next,
    Break,
    Continue,
    Ret(i64),
}

#[inline]
unsafe fn call_ptr(p: *mut c_void, a: &[i64]) -> i64 {
    use std::mem::transmute as t;
    match a.len() {
        0 => t::<_, unsafe extern "C" fn() -> i64>(p)(),
        1 => t::<_, unsafe extern "C" fn(i64) -> i64>(p)(a[0]),
        2 => t::<_, unsafe extern "C" fn(i64, i64) -> i64>(p)(a[0], a[1]),
        3 => t::<_, unsafe extern "C" fn(i64, i64, i64) -> i64>(p)(a[0], a[1], a[2]),
        4 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3]),
        5 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4]),
        6 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5]),
        7 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
        8 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
        9 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8]),
        10 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9]),
        11 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10]),
        12 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11]),
        13 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12]),
        14 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13]),
        15 => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13], a[14]),
        _ => t::<_, unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13], a[14], a[15]),
    }
}

impl<'a> Machine<'a> {
    pub fn call(&self, id: usize, args: &[i64]) -> i64 {
        unsafe {
            if id < COVER_LEN {
                *COVER.add(id) = 1;
            }
        }
        let native = self.native[id];
        if !native.is_null() {
            return unsafe { call_ptr(native, args) };
        }
        let here = 0u8;
        if (&here as *const u8 as usize) < self.stack_floor.get() {
            let msg = "recursion is too deep: the stack is full";
            let text = self.rt(RT_TEXT_NEW, &[msg.as_ptr() as i64, msg.len() as i64]);
            self.rt(self.fault, &[text]);
        }
        let depth = self.depth.get() + 1;
        if self.max_depth != 0 && depth > self.max_depth {
            let msg = format!("recursion is too deep: more than {} calls at once (interpreted in a browser; the compiled build goes much deeper)", self.max_depth);
            let text = self.rt(RT_TEXT_NEW, &[msg.as_ptr() as i64, msg.len() as i64]);
            self.rt(self.fault, &[text]);
        }
        self.depth.set(depth);
        let (f, base) = self.fns[id].expect("definition is neither compiled nor resolved");
        let refs = self.refs_of(id, f);
        let out = self.run(f, id, base, &refs, self.muts.get(id).copied().unwrap_or(0), args);
        self.depth.set(depth - 1);
        out
    }

    /// A function written with `|...|`, called with its arguments and then
    /// the values it copied in.
    #[inline(never)]
    fn call_lambda(&self, target: i64, args: &[i64]) -> i64 {
        let l = *self.lifted.borrow().get(&target).expect("a function value from nowhere");
        let l = unsafe { &*l };
        let depth = self.depth.get() + 1;
        self.depth.set(depth);
        let base = self.fns[l.owner].map_or(0, |f| f.1);
        let out = self.run(&l.def, l.owner, base, &l.refs, 0, args);
        self.depth.set(depth - 1);
        out
    }

    /// Runs a function's body in a frame of its own.
    #[inline(always)]
    fn run(&self, f: &FnDef, id: usize, base: u32, refs: &[u8], changes: u32, args: &[i64]) -> i64 {
        let n = f.nlocals.max(args.len());
        let tag = ((id as i64) << 24) - base as i64;
        let outer = self.cur.replace(changes);
        let outer_id = self.cur_id.replace(id);
        let outer_tag = self.cur_tag.replace(tag);
        let mut small = [0i64; SMALL_FRAME];
        let mut large = Vec::new();
        let frame: &mut [i64] = if n <= SMALL_FRAME {
            &mut small[..n]
        } else {
            large.resize(n, 0);
            &mut large
        };
        frame[..args.len()].copy_from_slice(args);
        let outer_frame = self.frame.replace(frame.as_ptr());
        // The frame owns its locals: it takes its own reference to each
        // argument, which the caller only lent.
        let counted = |code: u8, frame: &[i64]| code == 1 || (code >= 2 && frame[code as usize - 2] != 0);
        for i in 0..args.len() {
            if counted(refs[i], frame) {
                self.rt(self.retain, &[frame[i]]);
            }
        }
        let flow = self.exec(&f.body, frame, tag);
        for (i, code) in refs.iter().enumerate() {
            if frame[i] != 0 && counted(*code, frame) {
                self.rt(self.retain + 1, &[frame[i]]);
            }
        }
        self.frame.set(outer_frame);
        let out = match flow {
            Flow::Ret(v) => v,
            _ => 0,
        };
        self.cur.set(outer);
        self.cur_id.set(outer_id);
        self.cur_tag.set(outer_tag);
        out
    }

    /// The value of a function written with `|...|` (out of line: `eval`
    /// must stay small).
    #[inline(never)]
    fn make_lambda(&self, l: &Lambda, f: &mut [i64]) -> i64 {
        let target = ((self.cur_id.get() as i64) << 8) | l.index as i64;
        if !self.lifted.borrow().contains_key(&target) {
            let def = l.lifted();
            let refs = self.refs_for(&def);
            let made = Box::new(Lifted { def, refs, owner: self.cur_id.get() });
            self.lifted.borrow_mut().insert(target, Box::into_raw(made));
        }
        let mask = l.captures.iter().enumerate().filter(|(_, c)| self.counted(&c.1.ty)).fold(0u64, |m, (i, _)| m | 1 << i);
        let b = self.rt(self.closure, &[2, target, l.captures.len() as i64, mask as i64]);
        for (i, c) in l.captures.iter().enumerate() {
            let v = self.eval(&c.1, f);
            unsafe { *(b as *mut i64).add(2 + i) = v };
        }
        self.made(b)
    }

    /// The value that stands for a function: one block for each, for ever.
    #[inline(never)]
    fn fn_value(&self, id: usize) -> i64 {
        let mut all = self.fn_values.borrow_mut();
        if all.len() <= id {
            all.resize(id + 1, 0);
        }
        if all[id] == 0 {
            let b = self.rt(self.closure, &[0, id as i64, 0, 0]);
            self.rt(self.retain + 2, &[b]);
            all[id] = b;
        }
        all[id]
    }

    /// What a function value is: its kind and its target (see `tr_call`).
    #[inline]
    fn target(&self, v: i64) -> (i64, i64) {
        unsafe { (*(v as *const i64) & 255, *(v as *const i64).add(1)) }
    }

    /// Calls a function value.
    #[inline(never)]
    fn call_value(&self, v: i64, args: &[i64]) -> i64 {
        match self.target(v) {
            (0, id) => self.call(id as usize, args),
            // One made here: its arguments, then what it copied in.
            (2, target) => {
                let l = unsafe { &**self.lifted.borrow().get(&target).expect("a function value from nowhere") };
                let extra = l.def.params.len() - args.len();
                let mut all = [0i64; MAX_PARAMS];
                all[..args.len()].copy_from_slice(args);
                for i in 0..extra {
                    all[args.len() + i] = unsafe { *(v as *const i64).add(2 + i) };
                }
                self.call_lambda(target, &all[..args.len() + extra])
            }
            // Something else made it: the runtime knows how to call it.
            _ => self.rt(self.closure + 1, &[v, args.as_ptr() as i64, args.len() as i64]),
        }
    }

    fn refs_of(&self, id: usize, f: &FnDef) -> std::rc::Rc<Vec<u8>> {
        let mut all = self.slot_refs.borrow_mut();
        if all.len() <= id {
            all.resize(id + 1, None);
        }
        if all[id].is_none() {
            all[id] = Some(std::rc::Rc::new(self.refs_for(f)));
        }
        all[id].clone().unwrap()
    }

    /// For each local of a function, whether the frame owns a reference.
    fn refs_for(&self, f: &FnDef) -> Vec<u8> {
        // A `mut` parameter is an address, which the frame does not own.
        local_types(f)
            .iter()
            .enumerate()
            .map(|(i, t)| match t {
                _ if f.params.get(i).map_or(false, |p| p.mutable) => 0,
                Some(Ty::Var(_, v)) => 2 + *v as u8,
                Some(t) => self.counted(t) as u8,
                None => 0,
            })
            .collect()
    }

    /// Whether a value of this type is a reference to a counted block.
    #[inline]
    fn counted(&self, t: &Ty) -> bool {
        match t {
            Ty::Int | Ty::Bool | Ty::Unit | Ty::Float | Ty::Mut(_) | Ty::Error => false,
            // Known only to the caller, who said so in a hidden argument.
            Ty::Var(_, i) => unsafe { *self.frame.get().add(*i) != 0 },
            Ty::Struct(n) => self.handles.is_empty() || !self.handles.contains(n),
            _ => true,
        }
    }

    #[inline]
    fn keep(&self, v: i64) -> i64 {
        self.rt(self.retain, &[v]);
        v
    }

    #[inline]
    fn drop(&self, v: i64) {
        self.rt(self.retain + 1, &[v]);
    }

    /// A value to read and no more, and whether it must be dropped after:
    /// a local or a literal is read where it stands.
    #[inline]
    fn peek(&self, e: &Expr, f: &mut [i64]) -> (i64, bool) {
        match &e.kind {
            EK::Local(_, slot) => (self.local(f, *slot), false),
            _ => (self.eval(e, f), self.counted(&e.ty)),
        }
    }

    #[inline]
    fn unpeek(&self, v: (i64, bool)) {
        if v.1 {
            self.drop(v.0);
        }
    }

    #[inline]
    fn is_mut(&self, slot: usize) -> bool {
        slot < 32 && self.cur.get() >> slot & 1 != 0
    }

    /// The value of a local: for a `mut` parameter, what its address holds.
    #[inline]
    fn local(&self, f: &[i64], slot: usize) -> i64 {
        if self.is_mut(slot) {
            unsafe { *(f[slot] as *const i64) }
        } else {
            f[slot]
        }
    }

    /// The block in the word at an address, as one nothing else refers to.
    #[inline]
    fn own(&self, at: *mut i64) -> i64 {
        self.rt(self.retain + 4, &[at as i64])
    }

    /// Evaluates, in the order written, the indexes and keys on the way to
    /// what an expression names. `place` then uses them.
    fn keys(&self, e: &Expr, f: &mut [i64], out: &mut Vec<(i64, bool)>) {
        match &unheld(e).kind {
            EK::Field(o, _, _) => self.keys(o, f, out),
            EK::Index(l, i) => {
                self.keys(l, f, out);
                out.push((self.eval(i, f), false));
            }
            EK::Call(_, args, _) => {
                self.keys(&args[0], f, out);
                out.push(self.peek(&args[1], f));
            }
            _ => {}
        }
    }

    /// The address of the word that holds what an expression names, with
    /// every block on the way made this code's alone. Nothing is evaluated
    /// here: `keys` did that, and this comes after everything else a
    /// statement evaluates.
    fn place(&self, e: &Expr, f: &mut [i64], keys: &mut std::vec::IntoIter<(i64, bool)>) -> *mut i64 {
        match &unheld(e).kind {
            EK::Local(_, slot) if self.is_mut(*slot) => f[*slot] as *mut i64,
            EK::Local(_, slot) => unsafe { f.as_mut_ptr().add(*slot) },
            EK::Context(_, id, _) => self.rt(self.ctx + 3, &[*id as i64]) as *mut i64,
            EK::Field(o, _, idx) => unsafe { (self.own(self.place(o, f, keys)) as *mut i64).add(*idx) },
            EK::Index(l, _) => {
                let at = self.place(l, f, keys);
                let i = keys.next().unwrap();
                self.rt(self.retain + 5, &[self.own(at), i.0]) as *mut i64
            }
            EK::Call(_, args, _) => {
                let at = self.place(&args[0], f, keys);
                let k = keys.next().unwrap();
                let slot = self.rt(self.retain + 6, &[self.own(at), k.0]) as *mut i64;
                self.unpeek(k);
                slot
            }
            _ => unreachable!("the checker allows only places here"),
        }
    }

    /// Gives up the keys of a place that will not be reached after all.
    fn unkeys(&self, keys: Vec<(i64, bool)>) {
        for k in keys {
            self.unpeek(k);
        }
    }

    /// Sets a local to a value the frame now owns.
    #[inline]
    fn put(&self, f: &mut [i64], slot: usize, v: i64, counted: bool) {
        let old = f[slot];
        f[slot] = v;
        if counted {
            self.drop(old);
        }
    }

    /// Evaluates a statement's right-hand side, giving a value the caller
    /// owns. For `expr?` an error result comes back as `Err`, to be returned
    /// from the function unchanged.
    #[inline]
    fn tried(&self, e: &Expr, f: &mut [i64]) -> Result<i64, i64> {
        let EK::Try(inner) = &e.kind else {
            let v = self.eval(e, f);
            return match self.bailed() {
                Some(r) => Err(r),
                None => Ok(v),
            };
        };
        let r = self.eval(inner, f);
        if let Some(r) = self.bailed() {
            return Err(r);
        }
        unsafe {
            let p = r as *const i64;
            if *p == 0 {
                let v = *p.add(1);
                if self.counted(&e.ty) {
                    self.keep(v);
                }
                self.drop(r);
                Ok(v)
            } else {
                Err(r)
            }
        }
    }

    /// How a statement ends once it has a value to leave with: the function
    /// returns it, unless what stopped the statement was a `break` or a
    /// `continue` written where a value was expected.
    #[inline]
    fn flow(&self, r: i64) -> Flow {
        match self.bail_jump.replace(0) {
            1 => Flow::Break,
            2 => Flow::Continue,
            _ => Flow::Ret(r),
        }
    }

    /// The error to return, if an `expr?` in the expression just evaluated met one.
    #[inline]
    fn bailed(&self) -> Option<i64> {
        if self.bail.get() {
            self.bail.set(false);
            Some(self.bail_value.get())
        } else {
            None
        }
    }

    fn rt(&self, i: usize, args: &[i64]) -> i64 {
        unsafe { call_ptr(self.rt[i], args) }
    }

    /// Runs a block that is a statement's (a branch, a loop's body, an
    /// arm), then lets go of what it declared: a variable ends with its
    /// block, as in compiled code, so a later change to something it held
    /// need not copy.
    #[inline(always)]
    fn inner(&self, body: &[Stmt], f: &mut [i64], tag: i64) -> Flow {
        let flow = self.exec(body, f, tag);
        self.close(body, f);
        flow
    }

    #[inline(never)]
    fn close(&self, body: &[Stmt], f: &mut [i64]) {
        for s in body {
            match &s.kind {
                SK::Let { init, slot, .. } => {
                    if self.counted(&init.ty) {
                        self.put(f, *slot, 0, true);
                    }
                }
                SK::LetTuple { names, init, .. } => {
                    let Ty::Tuple(ts) = &init.ty else { continue };
                    for (i, (name, slot)) in names.iter().enumerate() {
                        if name != "_" && self.counted(&ts[i]) {
                            self.put(f, *slot, 0, true);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    #[inline(never)]
    fn early_of(&self, body: &[Stmt]) -> Option<std::rc::Rc<Vec<Vec<usize>>>> {
        let key = body.as_ptr() as usize;
        if let Some(e) = self.early.borrow().get(&key) {
            return e.clone();
        }
        let mut early: Vec<Vec<usize>> = vec![Vec::new(); body.len()];
        let mut any = false;
        if std::env::var("CAUDLE_NO_EARLY").is_err() {
            for (i, s) in body.iter().enumerate() {
                let slots: Vec<usize> = match &s.kind {
                    SK::Let { slot, init, .. } if self.counted(&init.ty) => vec![*slot],
                    SK::LetTuple { names, init, .. } => {
                        let Ty::Tuple(ts) = &init.ty else { unreachable!() };
                        names.iter().enumerate().filter(|(k, n)| n.0 != "_" && self.counted(&ts[*k])).map(|(_, n)| n.1).collect()
                    }
                    _ => Vec::new(),
                };
                for slot in slots {
                    let last = (i + 1..body.len()).rev().find(|j| crate::check::names_local(&body[*j], slot)).unwrap_or(i);
                    if last + 1 < body.len() {
                        early[last].push(slot);
                        any = true;
                    }
                }
            }
        }
        let e = if any { Some(std::rc::Rc::new(early)) } else { None };
        self.early.borrow_mut().insert(key, e.clone());
        e
    }

    /// (Apart, to keep the frame of what runs statements small.)
    #[inline(never)]
    fn let_go(&self, early: &Option<std::rc::Rc<Vec<Vec<usize>>>>, after: usize, f: &mut [i64]) {
        if let Some(e) = early {
            for slot in &e[after] {
                let old = f[*slot];
                f[*slot] = 0;
                self.drop(old);
            }
        }
    }

    #[inline(always)]
    fn exec(&self, body: &[Stmt], f: &mut [i64], tag: i64) -> Flow {
        self.steps(body, f, tag, true)
    }

    /// (`whole`: these statements are all of their block. Where more of
    /// the block follows them, as the value of an arm does, nothing is let
    /// go early: what follows may name it.)
    fn steps(&self, body: &[Stmt], f: &mut [i64], tag: i64, whole: bool) -> Flow {
        let early = if whole && body.len() > 1 { self.early_of(body) } else { None };
        for (si, s) in body.iter().enumerate() {
            if si > 0 && early.is_some() {
                self.let_go(&early, si - 1, f);
            }
            unsafe { *self.at = tag + s.line as i64 };
            match &s.kind {
                SK::Let { init, slot, .. } => match self.tried(init, f) {
                    Ok(v) => self.put(f, *slot, v, self.counted(&init.ty)),
                    Err(e) => return self.flow(e),
                },
                SK::LetTuple { names, init, .. } => match self.tried(init, f) {
                    Ok(v) => {
                        let Ty::Tuple(ts) = &init.ty else { unreachable!() };
                        for (i, (name, slot)) in names.iter().enumerate() {
                            if name != "_" {
                                let part = unsafe { *(v as *const i64).add(i) };
                                let counted = self.counted(&ts[i]);
                                if counted {
                                    self.keep(part);
                                }
                                self.put(f, *slot, part, counted);
                            }
                        }
                        self.drop(v);
                    }
                    Err(e) => return self.flow(e),
                },
                // Indexes and keys, then the value, then the way to where it goes.
                // `s = s + more` on a text variable adds to it where it is,
                // as compiled code does.
                SK::Assign(Expr { kind: EK::Local(_, slot), .. }, Expr { kind: EK::Call(n, args, _), .. })
                    if n == "@text_concat" && args.len() == 2 && matches!(&args[0].kind, EK::Local(_, s) if s == slot) && !self.is_mut(*slot) && apart(&args[1], *slot) =>
                {
                    let more = self.eval(&args[1], f);
                    if let Some(r) = self.bailed() {
                        return self.flow(r);
                    }
                    static APPEND: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
                    let append = *APPEND.get_or_init(|| crate::check::rt_id("text_append"));
                    f[*slot] = self.rt(append, &[f[*slot], more]);
                    self.drop(more);
                }
                SK::Assign(target, value) => {
                    let mut keys = Vec::new();
                    let (to, index) = match &target.kind {
                        EK::Index(l, i) => {
                            self.keys(l, f, &mut keys);
                            (&**l, Some(self.eval(i, f)))
                        }
                        EK::Field(o, _, _) => {
                            self.keys(o, f, &mut keys);
                            (&**o, None)
                        }
                        _ => (target, None),
                    };
                    if let Some(r) = self.bailed() {
                        self.unkeys(keys);
                        return self.flow(r);
                    }
                    let v = match self.tried(value, f) {
                        Ok(v) => v,
                        Err(e) => {
                            self.unkeys(keys);
                            return self.flow(e);
                        }
                    };
                    let counted = self.counted(&value.ty);
                    match (&target.kind, index) {
                        (EK::Local(_, slot), _) if !self.is_mut(*slot) => self.put(f, *slot, v, counted),
                        (_, Some(i)) => {
                            let at = self.place(to, f, &mut keys.into_iter());
                            self.rt(RT_LIST_SET, &[self.own(at), i, v]);
                            if counted {
                                self.drop(v);
                            }
                        }
                        // A field, or a `mut` parameter as a whole.
                        _ => {
                            let at = self.place(to, f, &mut keys.into_iter());
                            let at = match &target.kind {
                                EK::Field(_, _, idx) => unsafe { (self.own(at) as *mut i64).add(*idx) },
                                _ => at,
                            };
                            let old = unsafe { *at };
                            unsafe { *at = v };
                            if counted {
                                self.drop(old);
                            }
                        }
                    }
                }
                SK::If(c, t, e) => {
                    let c = self.eval(c, f);
                    stop!(self);
                    let branch = if c != 0 { t } else { e };
                    match self.inner(branch, f, tag) {
                        Flow::Next => {}
                        other => return other,
                    }
                }
                SK::Expect(whole) => {
                    // `expect a && b` is `expect a` then `expect b`: the one
                    // that fails is the one reported.
                    fn parts<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
                        match &e.kind {
                            EK::Bin(Op::And, l, r) => {
                                parts(l, out);
                                parts(r, out);
                            }
                            _ => out.push(e),
                        }
                    }
                    let mut all = Vec::new();
                    parts(whole, &mut all);
                    for c in all {
                    // A comparison has its two sides evaluated once each and
                    // kept, so that a failure can say what they were.
                    let cmp = |op: &Op| matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge);
                    let text_cmp = |x: &Expr| matches!(&x.kind, EK::Call(n, args, _) if n == "@text_cmp" && args.len() == 2);
                    let (held, sides) = match &c.kind {
                        // Two texts in order: compared by the runtime, and
                        // the result compared with 0.
                        EK::Bin(op, l, r) if cmp(op) && text_cmp(l) && matches!(r.kind, EK::Int(0)) => {
                            let EK::Call(_, args, Callee::Rt(i)) = &l.kind else { unreachable!() };
                            let (a, b) = (self.eval(&args[0], f), self.eval(&args[1], f));
                            stop!(self);
                            let c = self.rt(*i, &[a, b]);
                            let held = match op {
                                Op::Eq => c == 0,
                                Op::Ne => c != 0,
                                Op::Lt => c < 0,
                                Op::Le => c <= 0,
                                Op::Gt => c > 0,
                                _ => c >= 0,
                            };
                            (held, Some(((a, &args[0].ty), (b, &args[1].ty))))
                        }
                        // `a != b` on whole values is "not equal".
                        EK::Not(inner) if matches!(&inner.kind, EK::Call(_, args, Callee::Rt(i)) if args.len() == 2 && *i != self.sort_by) => {
                            let EK::Call(_, args, Callee::Rt(i)) = &inner.kind else { unreachable!() };
                            let (a, b) = (self.eval(&args[0], f), self.eval(&args[1], f));
                            stop!(self);
                            (self.rt(*i, &[a, b]) == 0, Some(((a, &args[0].ty), (b, &args[1].ty))))
                        }
                        EK::Bin(op, l, r) if cmp(op) => {
                            let (a, b) = (self.eval(l, f), self.eval(r, f));
                            stop!(self);
                            let held = match op {
                                Op::Eq => a == b,
                                Op::Ne => a != b,
                                Op::Lt => a < b,
                                Op::Le => a <= b,
                                Op::Gt => a > b,
                                _ => a >= b,
                            };
                            (held, Some(((a, &l.ty), (b, &r.ty))))
                        }
                        EK::Call(_, args, Callee::Rt(i)) if args.len() == 2 && *i != self.sort_by => {
                            let (a, b) = (self.eval(&args[0], f), self.eval(&args[1], f));
                            stop!(self);
                            (self.rt(*i, &[a, b]) != 0, Some(((a, &args[0].ty), (b, &args[1].ty))))
                        }
                        _ => {
                            let v = self.eval(c, f);
                            stop!(self);
                            (v != 0, None)
                        }
                    };
                    if !held {
                        let mut msg = format!("expect failed: {}", crate::print::short().expr(whole, 1));
                        if !std::ptr::eq(c, whole) {
                            msg.push_str(&format!("\n      the part that failed: {}", crate::print::short().expr(c, 1)));
                        }
                        if let Some(((a, ta), (b, tb))) = sides {
                            let (mut left, mut right) = (String::new(), String::new());
                            let raw = |how: &str, w: i64| {
                                if how == "drop" {
                                    self.drop(w);
                                    return 0;
                                }
                                self.rt(crate::check::rt_id(how), &[w])
                            };
                            let big = |how: &str, w: i64| {
                                let t = self.rt(crate::check::rt_id(how), &[w]);
                                let s = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts((t as *const u8).add(8), *(t as *const i64) as usize)).into_owned() };
                                self.drop(t);
                                s
                            };
                            if render(a, ta, &self.shapes, &big, &raw, &mut left).is_some() && render(b, tb, &self.shapes, &big, &raw, &mut right).is_some() {
                                msg.push_str(&both_sides(&left, &right));
                            }
                        }
                        let text = self.rt(RT_TEXT_NEW, &[msg.as_ptr() as i64, msg.len() as i64]);
                        self.rt(self.fault, &[text]);
                    }
                    if let Some(((a, ta), (b, tb))) = sides {
                        if self.counted(ta) {
                            self.drop(a);
                        }
                        if self.counted(tb) {
                            self.drop(b);
                        }
                    }
                    }
                }
                SK::With { id, value, body, .. } => {
                    let v = self.eval(value, f);
                    stop!(self);
                    // The context takes over the reference.
                    self.rt(self.ctx, &[*id as i64, v, self.counted(&value.ty) as i64]);
                    // Whatever way the body is left, the old value comes back.
                    let flow = self.inner(body, f, tag);
                    self.rt(self.ctx + 1, &[]);
                    match flow {
                        Flow::Next => {}
                        other => return other,
                    }
                }
                SK::While(c, body) => {
                    loop {
                        let c = self.eval(c, f);
                        stop!(self);
                        if c == 0 {
                            break;
                        }
                        match self.inner(body, f, tag) {
                            Flow::Break => break,
                            Flow::Ret(v) => return Flow::Ret(v),
                            _ => {}
                        }
                        // The condition is on the `while` line, not the body's last.
                        unsafe { *self.at = tag + s.line as i64 };
                    }
                }
                SK::For { slot, lo, hi, body, .. } => {
                    let mut i = self.eval(lo, f);
                    let hi = self.eval(hi, f);
                    stop!(self);
                    while i < hi {
                        f[*slot] = i;
                        match self.inner(body, f, tag) {
                            Flow::Break => break,
                            Flow::Ret(v) => return Flow::Ret(v),
                            _ => {}
                        }
                        i += 1;
                    }
                }
                SK::Match { subject, arms, els, mutable } => {
                    let at = tag;
                    let held = self.peek(subject, f);
                    if let Some(r) = self.bailed() {
                        self.unpeek(held);
                        return self.flow(r);
                    }
                    let p = held.0 as *const i64;
                    let which = unsafe { *p } as usize;
                    let body = match arms.iter().find(|a| a.tag == which) {
                        Some(arm) => {
                            for (i, (name, slot)) in arm.binds.iter().enumerate() {
                                // (`match mut` names places: nothing to copy.)
                                if name != "_" && !*mutable {
                                    let part = unsafe { *p.add(1 + i) };
                                    let counted = self.counted(&arm.tys[i]);
                                    if counted {
                                        self.keep(part);
                                    }
                                    self.put(f, *slot, part, counted);
                                }
                            }
                            Some(&arm.body)
                        }
                        None => els.as_ref(),
                    };
                    self.unpeek(held);
                    if let Some(body) = body {
                        match self.inner(body, f, at) {
                            Flow::Next => {}
                            other => return other,
                        }
                    }
                }
                // `for i in range(a, b)` with the library's `range` counts,
                // as compiled code does.
                SK::ForEach { slot, list: Expr { kind: EK::Call(name, args, _), .. }, body, .. } if crate::check::counted(name, args).is_some() => {
                    let step = crate::check::counted(name, args).unwrap();
                    let lo = self.eval(&args[0], f);
                    stop!(self);
                    let hi = self.eval(&args[1], f);
                    stop!(self);
                    let mut i = lo;
                    while if step > 0 { i < hi } else { i > hi } {
                        unsafe { *self.at = tag + s.line as i64 };
                        f[*slot] = i;
                        match self.inner(body, f, tag) {
                            Flow::Break => break,
                            Flow::Ret(v) => return Flow::Ret(v),
                            _ => {}
                        }
                        let gap = if step > 0 { (hi as u64).wrapping_sub(i as u64) } else { (i as u64).wrapping_sub(hi as u64) };
                        i = if gap > step.unsigned_abs() { i.wrapping_add(step) } else { hi };
                    }
                }
                // `for line in input()`: a line at a time, as compiled code reads it.
                SK::ForEach { slot, list: Expr { kind: EK::Call(_, args, Callee::Rt(i)), .. }, body, .. } if RT[*i].0 == "input" && args.is_empty() => {
                    let has = RT.iter().position(|r| r.0 == "has_line").unwrap();
                    let read = RT.iter().position(|r| r.0 == "read_line").unwrap();
                    while self.rt(has, &[]) != 0 {
                        unsafe { *self.at = tag + s.line as i64 };
                        let item = self.rt(read, &[]);
                        self.put(f, *slot, item, true);
                        match self.inner(body, f, tag) {
                            Flow::Break => break,
                            Flow::Ret(v) => return Flow::Ret(v),
                            _ => {}
                        }
                    }
                }
                SK::ForEach { slot, list, body, .. } => {
                    let l = self.eval(list, f);
                    stop!(self);
                    let counted = matches!(&list.ty, Ty::List(t) if self.counted(t));
                    let mut i = 0;
                    while i < self.rt(self.list_len, &[l]) {
                        unsafe { *self.at = tag + s.line as i64 };
                        let item = self.rt(RT_LIST_GET, &[l, i]);
                        self.put(f, *slot, item, counted);
                        match self.inner(body, f, tag) {
                            Flow::Break => break,
                            Flow::Ret(v) => {
                                self.drop(l);
                                return Flow::Ret(v);
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                    self.drop(l);
                }
                SK::Return(v) => {
                    let v = v.as_ref().map_or(0, |v| self.eval(v, f));
                    stop!(self);
                    return self.flow(v);
                }
                SK::Comment(_) => {}
                SK::Break => return Flow::Break,
                SK::Continue => return Flow::Continue,
                // `m[k] = f()?` is stored as `map_set(m, k, f()?)`.
                SK::Expr(Expr { kind: EK::Call(_, args, Callee::Rt(i)), .. })
                    if *i == self.map_set && args.len() == 3 && matches!(args[2].kind, EK::Try(_)) =>
                {
                    let mut keys = Vec::new();
                    self.keys(&args[0], f, &mut keys);
                    let k = self.peek(&args[1], f);
                    let v = match self.bailed() {
                        Some(r) => Err(r),
                        None => self.tried(&args[2], f),
                    };
                    match v {
                        Ok(v) => {
                            let at = self.place(&args[0], f, &mut keys.into_iter());
                            self.rt(*i, &[self.own(at), k.0, v]);
                            if self.counted(&args[2].ty) {
                                self.drop(v);
                            }
                            self.unpeek(k);
                        }
                        Err(e) => {
                            self.unkeys(keys);
                            self.unpeek(k);
                            return self.flow(e);
                        }
                    }
                }
                SK::Expr(x) => match self.tried(x, f) {
                    Ok(v) => {
                        if self.counted(&x.ty) {
                            self.drop(v);
                        }
                    }
                    Err(e) => return self.flow(e),
                },
            }
        }
        Flow::Next
    }

    /// A new block of words for parts of these types, with the mask that
    /// says which are references.
    fn block<'t>(&self, words: usize, first: usize, tys: impl Iterator<Item = &'t Ty>) -> i64 {
        let mask = tys.enumerate().filter(|(_, t)| self.counted(t)).fold(0u64, |m, (i, _)| m | 1 << (i + first));
        self.rt(RT_ALLOC, &[words as i64, mask as i64])
    }

    /// The value of an expression. If its type is a counted one, the caller
    /// owns the reference returned.
    /// A constant's value. A list is made at its first use, and kept.
    /// (Apart from `eval`, whose frame every nested expression pays for.)
    #[inline(never)]
    fn table(&self, default: &Expr, f: &mut [i64]) -> i64 {
        if !matches!(default.kind, EK::ListLit(_)) {
            return self.eval(default, f);
        }
        let key = default as *const Expr as usize;
        if let Some(l) = self.tables.borrow().get(&key) {
            return *l;
        }
        let l = self.eval(default, f);
        self.rt(self.retain + 2, &[l]);
        self.tables.borrow_mut().insert(key, l);
        l
    }

    fn eval(&self, e: &Expr, f: &mut [i64]) -> i64 {
        // An `expr?` earlier in this expression met an error: nothing more
        // of it is evaluated.
        if self.bail.get() {
            return 0;
        }
        match &e.kind {
            EK::Int(n) => *n,
            EK::Char(c) => *c as i64,
            EK::Hex(n, _) => *n,
            EK::Bool(b) => *b as i64,
            EK::Str(s, cache) => {
                let mut v = cache.get();
                if v == 0 {
                    (self.literal)(true);
                    v = self.rt(RT_TEXT_NEW, &[s.as_ptr() as i64, s.len() as i64]);
                    (self.literal)(false);
                    // Only the syntax tree refers to it: it is never freed.
                    self.rt(self.retain + 2, &[v]);
                    cache.set(v);
                }
                v
            }
            EK::Local(_, slot) => {
                let v = self.local(f, *slot);
                if self.counted(&e.ty) {
                    self.keep(v);
                }
                v
            }
            EK::Context(_, id, default) if *id & crate::check::CONST != 0 => self.table(default, f),
            EK::Context(_, id, default) => {
                let d = self.peek(default, f);
                let v = self.rt(self.ctx - 1, &[*id as i64, d.0]);
                if self.counted(&e.ty) {
                    self.keep(v);
                }
                self.unpeek(d);
                v
            }
            EK::Call(_, args, Callee::Rt(i)) if *i == self.sort_by => {
                let EK::FnRef(_, id) = &args[1].kind else { unreachable!() };
                let mut keys = Vec::new();
                self.keys(&args[0], f, &mut keys);
                if self.bail.get() {
                    self.unkeys(keys);
                    return 0;
                }
                let at = self.place(&args[0], f, &mut keys.into_iter());
                let list = (self.own(at), false);
                let lent = context_root(&args[0]);
                if let Some(c) = lent {
                    self.rt(self.ctx + 4, &[c as i64]);
                }
                // A comparison may itself sort, so restore afterwards.
                let r = unsafe {
                    let outer = SORT_FN;
                    SORT_FN = *id;
                    let r = self.rt(*i, &[list.0, sort_before as *const () as i64]);
                    SORT_FN = outer;
                    r
                };
                if let Some(c) = lent {
                    self.rt(self.ctx + 5, &[c as i64]);
                }
                self.unpeek(list);
                r
            }
            EK::Variant(_, _, args, tag) => {
                let p = self.block(args.len() + 1, 1, args.iter().map(|x| &x.ty));
                unsafe { *(p as *mut i64) = *tag as i64 };
                for (i, x) in args.iter().enumerate() {
                    let v = self.eval(x, f);
                    unsafe { *(p as *mut i64).add(i + 1) = v };
                }
                self.made(p)
            }
            // A function written here: a block that says which, with a copy
            // of each variable its body names.
            EK::Lambda(l) => self.make_lambda(l, f),
            // `return` where a value was expected: the function's result is
            // set, and everything on the way out lets go of what it holds,
            // as for an error met by `?`.
            EK::Jump(go_on) => {
                if !self.bail.get() {
                    self.bail_value.set(0);
                    self.bail_jump.set(1 + *go_on as u8);
                    self.bail.set(true);
                }
                0
            }
            EK::Leave(v) => {
                let r = v.as_ref().map_or(0, |v| self.eval(v, f));
                if !self.bail.get() {
                    self.bail_value.set(r);
                    self.bail.set(true);
                }
                0
            }
            EK::IfElse(c, a, b) => {
                if self.eval(c, f) != 0 {
                    self.eval(a, f)
                } else {
                    self.eval(b, f)
                }
            }
            EK::Match(st) => self.eval_match(st, f),
            EK::FnRef(_, id) => self.fn_value(*id),
            EK::Flag(inner) => self.eval(inner, f),
            EK::Float(x) => x.to_bits() as i64,
            EK::Tuple(parts) => {
                let p = self.block(parts.len(), 0, parts.iter().map(|x| &x.ty));
                for (i, x) in parts.iter().enumerate() {
                    let v = self.eval(x, f);
                    unsafe { *(p as *mut i64).add(i) = v };
                }
                self.made(p)
            }
            // `expr?` inside a larger expression. (As a whole right-hand side
            // it is handled by `tried`, without the flag.)
            EK::Try(inner) => {
                let r = self.eval(inner, f);
                if self.bail.get() {
                    return 0;
                }
                unsafe {
                    let p = r as *const i64;
                    if *p == 0 {
                        let v = *p.add(1);
                        if self.counted(&e.ty) {
                            self.keep(v);
                        }
                        self.drop(r);
                        v
                    } else {
                        self.bail_value.set(r);
                        self.bail.set(true);
                        0
                    }
                }
            }
            EK::Call(_, args, callee) => {
                let mut a = [0i64; MAX_PARAMS];
                let mut owned = [false; MAX_PARAMS];
                // What it changes where it is: the first argument of some
                // built-ins, and a function's `mut` parameters.
                let changes: u32 = match callee {
                    Callee::Fn(id) => self.muts.get(*id).copied().unwrap_or(0),
                    Callee::Rt(i) => MUTATORS.contains(&RT[*i].0) as u32,
                    Callee::Local(slot) => match self.target(self.local(f, *slot)) {
                        (0, id) => self.muts.get(id as usize).copied().unwrap_or(0),
                        _ => 0,
                    },
                    _ => 0,
                };
                if changes == 0 {
                    for (i, x) in args.iter().enumerate() {
                        (a[i], owned[i]) = self.peek(x, f);
                    }
                } else {
                    // Everything is evaluated in the order written, each
                    // value this code's own so that a change does not show
                    // through it; then come the ways to what is changed.
                    let mut ways: [Vec<(i64, bool)>; MAX_PARAMS] = Default::default();
                    for (i, x) in args.iter().enumerate() {
                        if changes >> i & 1 == 0 {
                            (a[i], owned[i]) = (self.eval(x, f), self.counted(&x.ty));
                        } else {
                            self.keys(x, f, &mut ways[i]);
                        }
                    }
                    for (i, x) in args.iter().enumerate() {
                        if changes >> i & 1 == 0 {
                            continue;
                        }
                        let keys = std::mem::take(&mut ways[i]);
                        if self.bail.get() {
                            self.unkeys(keys);
                            continue;
                        }
                        let at = self.place(x, f, &mut keys.into_iter());
                        a[i] = if matches!(callee, Callee::Rt(_)) { self.own(at) } else { at as i64 };
                    }
                }
                // A context changed through a `mut` parameter is lent to the
                // call: not reachable by name until it returns.
                let lends = changes != 0 && !self.bail.get() && !matches!(callee, Callee::Rt(_));
                if lends {
                    for (i, x) in args.iter().enumerate() {
                        if changes >> i & 1 != 0 {
                            if let Some(c) = context_root(x) {
                                self.rt(self.ctx + 4, &[c as i64]);
                            }
                        }
                    }
                }
                let v = if self.bail.get() {
                    0
                } else {
                    match callee {
                        Callee::Fn(id) => {
                            let here = unsafe { *self.at };
                            let v = self.call(*id, &a[..args.len()]);
                            unsafe { *self.at = here };
                            v
                        }
                        Callee::Rt(i) => {
                            let v = self.rt(*i, &a[..args.len()]);
                            // A list or map the runtime made without knowing
                            // what it holds.
                            if matches!(e.ty, Ty::List(_) | Ty::Map(..)) && matches!(RT[*i].0, "list_new" | "repeat" | "slice" | "map_new") {
                                let holds = match &e.ty {
                                    Ty::List(item) => self.counted(item) as i64,
                                    Ty::Map(k, v) => self.counted(k) as i64 | (self.counted(v) as i64) << 1,
                                    _ => 0,
                                };
                                if holds != 0 {
                                    self.rt(self.retain + 3, &[v, holds]);
                                }
                            }
                            v
                        }
                        Callee::Local(slot) => {
                            let here = unsafe { *self.at };
                            let v = self.call_value(self.local(f, *slot), &a[..args.len()]);
                            unsafe { *self.at = here };
                            v
                        }
                        Callee::Unresolved => unreachable!(),
                    }
                };
                if lends {
                    for (i, x) in args.iter().enumerate() {
                        if changes >> i & 1 != 0 {
                            if let Some(c) = context_root(x) {
                                self.rt(self.ctx + 5, &[c as i64]);
                            }
                        }
                    }
                }
                for i in 0..args.len() {
                    if owned[i] {
                        self.drop(a[i]);
                    }
                }
                v
            }
            EK::Field(o, _, idx) => {
                let o = self.peek(o, f);
                if self.bail.get() {
                    self.unpeek(o);
                    return 0;
                }
                let v = unsafe { *(o.0 as *const i64).add(*idx) };
                if self.counted(&e.ty) {
                    self.keep(v);
                }
                self.unpeek(o);
                v
            }
            EK::Index(l, i) => {
                let l = self.peek(l, f);
                let i = self.eval(i, f);
                if self.bail.get() {
                    self.unpeek(l);
                    return 0;
                }
                let v = self.rt(RT_LIST_GET, &[l.0, i]);
                self.unpeek(l);
                v
            }
            EK::Bin(op, l, r) => {
                let a = self.eval(l, f);
                match op {
                    Op::And => return if a != 0 { self.eval(r, f) } else { 0 },
                    Op::Or => return if a != 0 { 1 } else { self.eval(r, f) },
                    _ => {}
                }
                let b = self.eval(r, f);
                if self.bail.get() {
                    return 0;
                }
                match op {
                    Op::Add => a.wrapping_add(b),
                    Op::Sub => a.wrapping_sub(b),
                    Op::Mul => a.wrapping_mul(b),
                    Op::Div => self.rt(RT_DIV, &[a, b]),
                    Op::Mod => self.rt(RT_MOD, &[a, b]),
                    Op::Eq => (a == b) as i64,
                    Op::Ne => (a != b) as i64,
                    Op::Lt => (a < b) as i64,
                    Op::Le => (a <= b) as i64,
                    Op::Gt => (a > b) as i64,
                    Op::Ge => (a >= b) as i64,
                    Op::And | Op::Or => unreachable!(),
                }
            }
            EK::Neg(v) => self.eval(v, f).wrapping_neg(),
            EK::Not(v) => (self.eval(v, f) == 0) as i64,
            EK::StructLit(_, fields) => {
                let mask = fields.iter().filter(|(_, x, _)| self.counted(&x.ty)).fold(0u64, |m, (_, _, idx)| m | 1 << idx);
                let p = self.rt(RT_ALLOC, &[fields.len() as i64, mask as i64]);
                for (_, x, idx) in fields {
                    let v = self.eval(x, f);
                    unsafe { *(p as *mut i64).add(*idx) = v };
                }
                self.made(p)
            }
            EK::ListLit(items) => {
                let counted = matches!(&e.ty, Ty::List(t) if self.counted(t));
                let l = self.rt(RT_LIST_NEW, &[items.len() as i64]);
                if counted {
                    self.rt(self.retain + 3, &[l, 1]);
                }
                for x in items {
                    let v = self.eval(x, f);
                    if self.bail.get() {
                        break;
                    }
                    self.rt(self.push, &[l, v]);
                    if counted {
                        self.drop(v);
                    }
                }
                self.made(l)
            }
            EK::MapLit(entries) => {
                let Ty::Map(kt, vt) = &e.ty else { unreachable!() };
                let m = self.rt(RT_MAP_NEW, &[if let Ty::Var(..) = &**kt { if self.counted(kt) { 3 } else { 0 } } else { crate::check::key_kind(kt) }]);
                let (keys, values) = (self.counted(kt), self.counted(vt));
                if values {
                    self.rt(self.retain + 3, &[m, 2]);
                }
                for (k, v) in entries {
                    let k = self.eval(k, f);
                    let v = self.eval(v, f);
                    if !self.bail.get() {
                        self.rt(self.map_set, &[m, k, v]);
                    }
                    if keys {
                        self.drop(k);
                    }
                    if values {
                        self.drop(v);
                    }
                }
                self.made(m)
            }
        }
    }

    /// A `match` used as a value. On its own, and never inlined: `eval`
    /// calls itself, a browser's stack is small, and everything rare that
    /// is kept out of `eval` keeps its stack frame small.
    #[inline(never)]
    fn eval_match(&self, st: &Stmt, f: &mut [i64]) -> i64 {
        let SK::Match { subject, arms, els, .. } = &st.kind else { unreachable!() };
        let held = self.peek(subject, f);
        if self.bail.get() {
            self.unpeek(held);
            return 0;
        }
        let p = held.0 as *const i64;
        let which = unsafe { *p } as usize;
        let body = match arms.iter().find(|a| a.tag == which) {
            Some(arm) => {
                for (i, (name, slot)) in arm.binds.iter().enumerate() {
                    if name != "_" {
                        let part = unsafe { *p.add(1 + i) };
                        let counted = self.counted(&arm.tys[i]);
                        if counted {
                            self.keep(part);
                        }
                        self.put(f, *slot, part, counted);
                    }
                }
                Some(&arm.body)
            }
            None => els.as_ref(),
        };
        self.unpeek(held);
        let Some((last, before)) = body.and_then(|b| b.split_last()) else { return 0 };
        // What comes before the value: `let`s and calls. An error met by a
        // `?` among them leaves as it would from anywhere in an expression.
        if !before.is_empty() && self.arm_lines(before, f) {
            return 0;
        }
        match &last.kind {
            SK::Expr(v) => self.eval(v, f),
            _ => 0,
        }
    }

    /// Runs what comes before an arm's value; true if a `?` there left.
    /// (Apart, so that evaluating an expression needs no more stack.)
    #[inline(never)]
    fn arm_lines(&self, before: &[Stmt], f: &mut [i64]) -> bool {
        let (r, jump) = match self.steps(before, f, self.cur_tag.get(), false) {
            Flow::Next => return false,
            Flow::Ret(r) => (r, 0),
            Flow::Break => (0, 1),
            Flow::Continue => (0, 2),
        };
        self.bail_value.set(r);
        self.bail_jump.set(jump);
        self.bail.set(true);
        true
    }

    /// A block just built, unless an `expr?` among its parts met an error:
    /// then it and what it holds so far are dropped.
    #[inline]
    fn made(&self, p: i64) -> i64 {
        if self.bail.get() {
            self.drop(p);
            0
        } else {
            p
        }
    }
}

/// The two sides of a failed `expect`: whole, or, where one is long, the
/// part around where they first differ. (Apart from the interpreter's own
/// function, whose frame every interpreted call pays for.)
#[inline(never)]
fn both_sides(left: &str, right: &str) -> String {
    let cut = |v: &str, from: usize| -> String {
        let all: Vec<char> = v.chars().collect();
        if all.len() <= 400 {
            return v.to_string();
        }
        let start = from.saturating_sub(60).min(all.len().saturating_sub(200));
        let end = (start + 200).min(all.len());
        let part: String = all[start..end].iter().collect();
        format!("{}{part}{} ({} characters in all)", if start > 0 { "..." } else { "" }, if end < all.len() { "..." } else { "" }, all.len())
    };
    // Values are written out only so far: two that differ later look the same.
    if left == right && left.ends_with("...") {
        let shown: String = left.chars().take(120).collect();
        return format!(
            "\n  both sides begin: {shown}...\n  (the first {} characters of the two are the same, and no more of a value is written out: expect on smaller parts, such as a length, one key or one item, to find where they differ)",
            left.chars().count().saturating_sub(3)
        );
    }
    let apart = left.chars().zip(right.chars()).take_while(|(a, b)| a == b).count();
    let mut msg = format!("\n  left:  {}\n  right: {}", cut(left, apart), cut(right, apart));
    if left.chars().count() > 400 || right.chars().count() > 400 {
        msg.push_str(&format!("\n  (they first differ at character {})", apart + 1));
    }
    msg
}

/// Tasks take turns (see the runtime): what the machine knows of the
/// function it is in is the running task's, so it is kept aside while
/// another has the turn. `what`: 0 keeps it, 1 puts it back, 2 is a task's
/// first turn, on a stack that ends at `floor`.
pub unsafe extern "C" fn turn_host(what: i64, buf: *mut i64, floor: i64) {
    let m = &*MACHINE;
    let buf = std::slice::from_raw_parts_mut(buf, 16);
    match what {
        0 => {
            buf[0] = m.cur.get() as i64;
            buf[1] = m.frame.get() as i64;
            buf[2] = m.cur_id.get() as i64;
            buf[3] = m.cur_tag.get();
            buf[4] = m.depth.get() as i64;
            buf[5] = m.bail.get() as i64;
            buf[6] = m.bail_value.get();
            buf[7] = m.bail_jump.get() as i64;
            buf[8] = m.stack_floor.get() as i64;
        }
        1 => {
            m.cur.set(buf[0] as u32);
            m.frame.set(buf[1] as *const i64);
            m.cur_id.set(buf[2] as usize);
            m.cur_tag.set(buf[3]);
            m.depth.set(buf[4] as usize);
            m.bail.set(buf[5] != 0);
            m.bail_value.set(buf[6]);
            m.bail_jump.set(buf[7] as u8);
            m.stack_floor.set(buf[8] as usize);
        }
        _ => {
            buf.fill(0);
            buf[8] = floor;
        }
    }
}
