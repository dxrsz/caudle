//! The interpreter: walks resolved definitions directly.
//!
//! Values are the same 64-bit words compiled code uses, and every operation
//! with a non-obvious edge goes through the shared C runtime, so a call may
//! cross between interpreted and compiled definitions in either direction.

use crate::check::*;
use crate::syntax::*;
use std::ffi::c_void;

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
    /// Runtime ids of `free` and `gc_pin`.
    pub free: usize,
    pub pin: usize,
    /// Runtime id of `ctx_push`; `ctx_get` is one before it, `ctx_pop` one after.
    pub ctx: usize,
    /// Set when an `expr?` inside a larger expression met an error: the rest
    /// of that expression is skipped and the statement returns `bail_value`.
    pub bail: std::cell::Cell<bool>,
    pub bail_value: std::cell::Cell<i64>,
    /// The lowest address the stack may reach before a call is refused with a
    /// fault, or 0 for no check. Without it, recursion that is too deep ends
    /// the process with no explanation.
    pub stack_floor: usize,
    /// How many interpreted calls may be in progress at once, or 0 for no
    /// limit. A browser's own stack is small and cannot be measured from
    /// inside, so there the limit is a count.
    pub max_depth: usize,
    pub depth: std::cell::Cell<usize>,
}

/// The machine running, for calls that come back in from C.
pub static mut MACHINE: *const Machine<'static> = std::ptr::null();
/// The function `sort_by` is currently ordering with.
/// A value as text, for a failed `expect`: numbers, true/false and text.
fn render(v: i64, ty: &Ty) -> Option<String> {
    Some(match ty {
        Ty::Int => v.to_string(),
        Ty::Bool => (v != 0).to_string(),
        Ty::Float => format!("{:?}", f64::from_bits(v as u64)),
        Ty::Text => unsafe {
            let len = *(v as *const i64) as usize;
            let bytes = std::slice::from_raw_parts((v as *const u8).add(8), len);
            format!("{:?}", String::from_utf8_lossy(bytes))
        },
        _ => return None,
    })
}

/// At statement level: if an `expr?` in what was just evaluated met an
/// error, return it from the function now.
macro_rules! stop {
    ($s:expr) => {
        if let Some(r) = $s.bailed() {
            return Flow::Ret(r);
        }
    };
}

static mut SORT_FN: usize = 0;
/// While a test runs: one byte per definition id, set when it is called.
pub static mut COVER: *mut u8 = std::ptr::null_mut();
pub static mut COVER_LEN: usize = 0;
/// Locals of a function that fit in its native stack frame.
#[cfg(not(target_arch = "wasm32"))]
const SMALL_FRAME: usize = 16;

/// Entry point for compiled code (and the runtime's `tr_call`) reaching a
/// definition that is interpreted.
pub unsafe extern "C" fn host_call(id: i64, argv: *const i64, argc: i64) -> i64 {
    (*MACHINE).call(id as usize, std::slice::from_raw_parts(argv, argc as usize))
}

/// What the runtime's sort calls to compare two items while interpreting.
unsafe extern "C" fn sort_before(a: i64, b: i64) -> i64 {
    (*MACHINE).call(SORT_FN, &[a, b])
}

enum Flow {
    Next,
    Break,
    Continue,
    Ret(i64),
}

type F0 = unsafe extern "C" fn() -> i64;
type F1 = unsafe extern "C" fn(i64) -> i64;
type F2 = unsafe extern "C" fn(i64, i64) -> i64;
type F3 = unsafe extern "C" fn(i64, i64, i64) -> i64;
type F4 = unsafe extern "C" fn(i64, i64, i64, i64) -> i64;
type F5 = unsafe extern "C" fn(i64, i64, i64, i64, i64) -> i64;
type F6 = unsafe extern "C" fn(i64, i64, i64, i64, i64, i64) -> i64;
type F7 = unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64) -> i64;
type F8 = unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64) -> i64;

#[inline]
unsafe fn call_ptr(p: *mut c_void, a: &[i64]) -> i64 {
    use std::mem::transmute as t;
    match a.len() {
        0 => t::<_, F0>(p)(),
        1 => t::<_, F1>(p)(a[0]),
        2 => t::<_, F2>(p)(a[0], a[1]),
        3 => t::<_, F3>(p)(a[0], a[1], a[2]),
        4 => t::<_, F4>(p)(a[0], a[1], a[2], a[3]),
        5 => t::<_, F5>(p)(a[0], a[1], a[2], a[3], a[4]),
        6 => t::<_, F6>(p)(a[0], a[1], a[2], a[3], a[4], a[5]),
        7 => t::<_, F7>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
        _ => t::<_, F8>(p)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]),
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
        if (&here as *const u8 as usize) < self.stack_floor {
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
        let n = f.nlocals.max(args.len());
        let tag = ((id as i64) << 24) - base as i64;
        // The collector finds a function's working values by reading the
        // native stack, so natively the frame lives there, or for a large
        // function in a block the collector scans. In a browser nothing is
        // collected during a call and the stack is small: use Rust's heap.
        #[cfg(target_arch = "wasm32")]
        let flow = {
            let mut frame = vec![0i64; n];
            frame[..args.len()].copy_from_slice(args);
            self.exec(&f.body, &mut frame, tag)
        };
        #[cfg(not(target_arch = "wasm32"))]
        let flow = if n <= SMALL_FRAME {
            let mut frame = [0i64; SMALL_FRAME];
            frame[..args.len()].copy_from_slice(args);
            self.exec(&f.body, &mut frame[..n], tag)
        } else {
            let p = self.rt(RT_ALLOC, &[n as i64]);
            let frame = unsafe { std::slice::from_raw_parts_mut(p as *mut i64, n) };
            frame[..args.len()].copy_from_slice(args);
            let flow = self.exec(&f.body, frame, tag);
            self.rt(self.free, &[p]);
            flow
        };
        let out = match flow {
            Flow::Ret(v) => v,
            _ => 0,
        };
        self.depth.set(depth - 1);
        out
    }

    /// Evaluates a statement's right-hand side. For `expr?` an error result
    /// comes back as `Err`, to be returned from the function unchanged.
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
                Ok(*p.add(1))
            } else {
                Err(r)
            }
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

    fn exec(&self, body: &[Stmt], f: &mut [i64], tag: i64) -> Flow {
        for s in body {
            unsafe { *self.at = tag + s.line as i64 };
            match &s.kind {
                SK::Let { init, slot, .. } => match self.tried(init, f) {
                    Ok(v) => f[*slot] = v,
                    Err(e) => return Flow::Ret(e),
                },
                SK::LetTuple { names, init, .. } => match self.tried(init, f) {
                    Ok(v) => {
                        for (i, (name, slot)) in names.iter().enumerate() {
                            if name != "_" {
                                f[*slot] = unsafe { *(v as *const i64).add(i) };
                            }
                        }
                    }
                    Err(e) => return Flow::Ret(e),
                },
                SK::Assign(target, value) => match &target.kind {
                    EK::Local(_, slot) => match self.tried(value, f) {
                        Ok(v) => f[*slot] = v,
                        Err(e) => return Flow::Ret(e),
                    },
                    EK::Index(l, i) => {
                        let l = self.eval(l, f);
                        let i = self.eval(i, f);
                        stop!(self);
                        let v = match self.tried(value, f) {
                            Ok(v) => v,
                            Err(e) => return Flow::Ret(e),
                        };
                        self.rt(RT_LIST_SET, &[l, i, v]);
                    }
                    EK::Field(o, _, idx) => {
                        let o = self.eval(o, f);
                        stop!(self);
                        let v = match self.tried(value, f) {
                            Ok(v) => v,
                            Err(e) => return Flow::Ret(e),
                        };
                        unsafe { *(o as *mut i64).add(*idx) = v };
                    }
                    _ => unreachable!(),
                },
                SK::If(c, t, e) => {
                    let c = self.eval(c, f);
                    stop!(self);
                    let branch = if c != 0 { t } else { e };
                    match self.exec(branch, f, tag) {
                        Flow::Next => {}
                        other => return other,
                    }
                }
                SK::Expect(c) => {
                    // A comparison has its two sides evaluated once each and
                    // kept, so that a failure can say what they were.
                    let cmp = |op: &Op| matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge);
                    let (held, sides) = match &c.kind {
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
                        let mut msg = format!("expect failed: {}", crate::print::short().expr(c, 1));
                        if let Some(((a, ta), (b, tb))) = sides {
                            if let (Some(a), Some(b)) = (render(a, ta), render(b, tb)) {
                                msg.push_str(&format!("\n  left:  {a}\n  right: {b}"));
                            }
                        }
                        let text = self.rt(RT_TEXT_NEW, &[msg.as_ptr() as i64, msg.len() as i64]);
                        self.rt(self.fault, &[text]);
                    }
                }
                SK::With { id, value, body, .. } => {
                    let v = self.eval(value, f);
                    stop!(self);
                    self.rt(self.ctx, &[*id as i64, v]);
                    // Whatever way the body is left, the old value comes back.
                    let flow = self.exec(body, f, tag);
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
                        match self.exec(body, f, tag) {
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
                        match self.exec(body, f, tag) {
                            Flow::Break => break,
                            Flow::Ret(v) => return Flow::Ret(v),
                            _ => {}
                        }
                        i += 1;
                    }
                }
                SK::Match { subject, arms, els } => {
                    let at = tag;
                    let p = self.eval(subject, f) as *const i64;
                    stop!(self);
                    let which = unsafe { *p } as usize;
                    let body = match arms.iter().find(|a| a.tag == which) {
                        Some(arm) => {
                            for (i, (name, slot)) in arm.binds.iter().enumerate() {
                                if name != "_" {
                                    f[*slot] = unsafe { *p.add(1 + i) };
                                }
                            }
                            Some(&arm.body)
                        }
                        None => els.as_ref(),
                    };
                    if let Some(body) = body {
                        match self.exec(body, f, at) {
                            Flow::Next => {}
                            other => return other,
                        }
                    }
                }
                SK::ForEach { slot, list, body, .. } => {
                    let l = self.eval(list, f);
                    stop!(self);
                    let mut i = 0;
                    while i < self.rt(self.list_len, &[l]) {
                        unsafe { *self.at = tag + s.line as i64 };
                        f[*slot] = self.rt(RT_LIST_GET, &[l, i]);
                        match self.exec(body, f, tag) {
                            Flow::Break => break,
                            Flow::Ret(v) => return Flow::Ret(v),
                            _ => {}
                        }
                        i += 1;
                    }
                }
                SK::Return(v) => {
                    let v = v.as_ref().map_or(0, |v| self.eval(v, f));
                    stop!(self);
                    return Flow::Ret(v);
                }
                SK::Comment(_) => {}
                SK::Break => return Flow::Break,
                SK::Continue => return Flow::Continue,
                // `m[k] = f()?` is stored as `map_set(m, k, f()?)`.
                SK::Expr(Expr { kind: EK::Call(_, args, Callee::Rt(i)), .. })
                    if *i == self.map_set && args.len() == 3 && matches!(args[2].kind, EK::Try(_)) =>
                {
                    let m = self.eval(&args[0], f);
                    let k = self.eval(&args[1], f);
                    stop!(self);
                    match self.tried(&args[2], f) {
                        Ok(v) => {
                            self.rt(*i, &[m, k, v]);
                        }
                        Err(e) => return Flow::Ret(e),
                    }
                }
                SK::Expr(x) => {
                    if let Err(e) = self.tried(x, f) {
                        return Flow::Ret(e);
                    }
                }
            }
        }
        Flow::Next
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
            EK::Bool(b) => *b as i64,
            EK::Str(s, cache) => {
                let mut v = cache.get();
                if v == 0 {
                    (self.literal)(true);
                    v = self.rt(RT_TEXT_NEW, &[s.as_ptr() as i64, s.len() as i64]);
                    (self.literal)(false);
                    // Only the syntax tree refers to it, which the collector
                    // does not read.
                    self.rt(self.pin, &[v]);
                    cache.set(v);
                }
                v
            }
            EK::Local(_, slot) => f[*slot],
            EK::Context(_, id, default) => {
                let d = self.eval(default, f);
                self.rt(self.ctx - 1, &[*id as i64, d])
            }
            EK::Call(_, args, Callee::Rt(i)) if *i == self.sort_by => {
                let EK::FnRef(_, id) = &args[1].kind else { unreachable!() };
                let list = self.eval(&args[0], f);
                if self.bail.get() {
                    return 0;
                }
                // A comparison may itself sort, so restore afterwards.
                unsafe {
                    let outer = SORT_FN;
                    SORT_FN = *id;
                    let r = self.rt(*i, &[list, sort_before as *const () as i64]);
                    SORT_FN = outer;
                    r
                }
            }
            EK::Variant(_, _, args, tag) => {
                // Parts are stored as they are made: a value held only in a
                // Rust vector would be invisible to the collector.
                let p = self.rt(RT_ALLOC, &[args.len() as i64 + 1]);
                unsafe { *(p as *mut i64) = *tag as i64 };
                for (i, x) in args.iter().enumerate() {
                    let v = self.eval(x, f);
                    unsafe { *(p as *mut i64).add(i + 1) = v };
                }
                p
            }
            EK::IfElse(c, a, b) => {
                if self.eval(c, f) != 0 {
                    self.eval(a, f)
                } else {
                    self.eval(b, f)
                }
            }
            EK::FnRef(_, id) => *id as i64,
            EK::Float(x) => x.to_bits() as i64,
            EK::Tuple(parts) => {
                let p = self.rt(RT_ALLOC, &[parts.len() as i64]);
                for (i, x) in parts.iter().enumerate() {
                    let v = self.eval(x, f);
                    unsafe { *(p as *mut i64).add(i) = v };
                }
                p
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
                        *p.add(1)
                    } else {
                        self.bail_value.set(r);
                        self.bail.set(true);
                        0
                    }
                }
            }
            EK::Call(_, args, callee) => {
                let mut a = [0i64; MAX_PARAMS];
                for (i, x) in args.iter().enumerate() {
                    a[i] = self.eval(x, f);
                }
                if self.bail.get() {
                    return 0;
                }
                match callee {
                    Callee::Fn(id) => {
                        let here = unsafe { *self.at };
                        let v = self.call(*id, &a[..args.len()]);
                        unsafe { *self.at = here };
                        v
                    }
                    Callee::Rt(i) => self.rt(*i, &a[..args.len()]),
                    Callee::Local(slot) => {
                        let here = unsafe { *self.at };
                        let v = self.call(f[*slot] as usize, &a[..args.len()]);
                        unsafe { *self.at = here };
                        v
                    }
                    Callee::Unresolved => unreachable!(),
                }
            }
            EK::Field(o, _, idx) => {
                let o = self.eval(o, f);
                if self.bail.get() {
                    return 0;
                }
                unsafe { *(o as *const i64).add(*idx) }
            }
            EK::Index(l, i) => {
                let l = self.eval(l, f);
                let i = self.eval(i, f);
                if self.bail.get() {
                    return 0;
                }
                self.rt(RT_LIST_GET, &[l, i])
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
                let p = self.rt(RT_ALLOC, &[fields.len() as i64]);
                for (_, x, idx) in fields {
                    let v = self.eval(x, f);
                    unsafe { *(p as *mut i64).add(*idx) = v };
                }
                p
            }
            EK::ListLit(items) => {
                let l = self.rt(RT_LIST_NEW, &[items.len() as i64]);
                for x in items {
                    let v = self.eval(x, f);
                    self.rt(self.push, &[l, v]);
                }
                l
            }
            EK::MapLit(entries) => {
                let text = matches!(&e.ty, Ty::Map(k, _) if **k == Ty::Text) as i64;
                let m = self.rt(RT_MAP_NEW, &[text]);
                for (k, v) in entries {
                    let k = self.eval(k, f);
                    let v = self.eval(v, f);
                    if self.bail.get() {
                        return 0;
                    }
                    self.rt(self.map_set, &[m, k, v]);
                }
                m
            }
        }
    }
}
