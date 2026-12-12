//! The interpreter embedded in a WebAssembly page.
//!
//! A page built this way carries the parser, checker and interpreter, and is
//! given its Caudle definitions as text at run time (`load`). Loading again
//! replaces them, so a change to the definitions reaches a page that is
//! already open, without rebuilding or reloading it.
//!
//! The runtime (`rt.c`) is linked in as `caudle_rt.o`, which `caudle build --wasm`
//! writes. The functions below named `tr_host_*` are what the runtime's C
//! library shim asks of its host.
//!
//! Memory: every block the runtime allocates during a call is freed when the
//! call returns, after the generated binding has copied the result into Rust
//! values. The texts of literals are the exception; they live as long as the
//! definitions do.

use crate::check::{check_item, rt_id, Env, RT};
use crate::interp::{self, Machine};
use crate::print::{short, stored};
use crate::syntax::*;
use std::alloc::{alloc, dealloc, Layout};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;

extern "C" {
    /// The runtime's functions, in `check::RT` order.
    static tr_rt_table: [*mut c_void; RT.len()];
    static mut tr_slots: *const *mut c_void;
    static mut tr_host: usize;
    static mut tr_where: usize;
    static mut tr_at: i64;
}

struct Program {
    machine: Machine<'static>,
    items: &'static [Item],
    names: HashMap<String, usize>,
}

const HEAD: usize = 16;
thread_local! {
    static PROGRAM: Cell<Option<&'static Program>> = const { Cell::new(None) };
    static ARENA: RefCell<Vec<(*mut u8, usize)>> = const { RefCell::new(Vec::new()) };
    static KEEP: Cell<bool> = const { Cell::new(false) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ERR: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static PRINT: RefCell<fn(&str)> = const { RefCell::new(|_| {}) };
    static FAULT: RefCell<fn(&str)> = const { RefCell::new(|_| {}) };
}

/// What to do with a Caudle fault, given its message, instead of a Rust panic.
/// The function should not return: in a page, throw a JavaScript exception
/// (with wasm-bindgen, `|m| wasm_bindgen::throw_str(m)`), which leaves Rust in
/// a better state than a panic does. If it does return, the fault panics.
pub fn set_fault(f: fn(&str)) {
    FAULT.with(|p| *p.borrow_mut() = f);
}

/// Where Caudle's `print` goes, one line at a time. Nowhere by default.
pub fn set_print(f: fn(&str)) {
    PRINT.with(|p| *p.borrow_mut() = f);
}

/// Replaces the running definitions with those in `bundle` (the text `caudle
/// bundle` writes). `expect` lists the functions the page calls with the
/// signatures its bindings were generated for. If one is missing or has
/// changed shape, nothing is replaced and the reason is returned: the page's
/// Rust was compiled against the old shape and must be rebuilt.
///
/// Returns the number of definitions loaded.
pub fn load(bundle: &str, expect: &[(&str, &str)]) -> Result<usize, String> {
    let mut items = parse_items(bundle)?;
    let mut env = Env::default();
    let mut names = HashMap::new();
    for (id, item) in items.iter().enumerate() {
        env.add(id, item);
        names.insert(item.name.clone(), id);
    }
    for (name, signature) in expect {
        let found = names.get(*name).map(|id| stored().interface(&items[*id]));
        match found {
            Some(have) if have == *signature => {}
            Some(have) => {
                return Err(format!(
                    "`{name}` is now `{have}` but this page was built for `{signature}`; rebuild the page"
                ))
            }
            None => return Err(format!("`{name}` is not in the definitions; rebuild the page")),
        }
    }
    for item in items.iter_mut() {
        check_item(item, &env).map_err(|e| format!("{} `{}`: {e}", item.kind_word(), item.name))?;
    }
    // The old definitions are not freed: code from them may be on the stack,
    // and their literals are referred to by address. They are small.
    let items: &'static [Item] = Box::leak(items.into_boxed_slice());
    let fns = items
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Fn(f) => Some((f, item.line)),
            _ => None,
        })
        .collect();
    let machine = Machine {
        fns,
        native: vec![std::ptr::null_mut(); items.len()],
        rt: unsafe { tr_rt_table.to_vec() },
        at: &raw mut tr_at,
        push: rt_id("push"),
        list_len: rt_id("list_len"),
        map_set: rt_id("map_set"),
        sort_by: rt_id("sort_by"),
        fault: rt_id("fault"),
        retain: rt_id("retain"),
        handles: Default::default(), shapes: Default::default(),
        muts: items
            .iter()
            .map(|item| match &item.kind {
                ItemKind::Fn(f) => f.changes().iter().enumerate().filter(|(_, m)| **m).fold(0, |m, (i, _)| m | 1 << i),
                _ => 0,
            })
            .collect(),
        cur: Default::default(),
        frame: std::cell::Cell::new(std::ptr::null()),
        slot_refs: Default::default(),
        fn_values: Default::default(), cur_id: Default::default(), cur_tag: Default::default(), lifted: Default::default(),
        closure: rt_id("closure"),
        ctx: rt_id("ctx_push"),
        // The stack here starts just above address zero and grows down. A
        // call this close to the bottom is refused with a fault, which names
        // the function; running off the end would name nothing.
        stack_floor: std::cell::Cell::new(48 * 1024),
        // Measured under Node: about 1,000 interpreted calls fit in the
        // JavaScript engine's stack (it varies with how the build came
        // out). Stop well short, with an explanation: saying where the fault
        // was needs stack too.
        max_depth: 700,
        depth: Cell::new(0),
        bail: Cell::new(false),
        tables: Default::default(), early: Default::default(),
        bail_value: Cell::new(0),
        bail_jump: Cell::new(0),
        literal: |on| KEEP.with(|k| k.set(on)),
    };
    let program: &'static Program = Box::leak(Box::new(Program { machine, items, names }));
    unsafe {
        // No definition is compiled here, so every slot is empty and the
        // runtime's `tr_call` comes back in through `host_call`.
        tr_slots = program.machine.native.as_ptr();
        tr_host = interp::host_call as *const () as usize;
        tr_where = where_hook as *const () as usize;
        interp::MACHINE = &program.machine;
    }
    PROGRAM.with(|p| p.set(Some(program)));
    Ok(items.len())
}

/// Calls a loaded function with its arguments as runtime words.
pub fn call(name: &str, args: &[i64]) -> i64 {
    let Some(program) = PROGRAM.with(|p| p.get()) else {
        panic!("Caudle function `{name}` was called before any definitions were loaded");
    };
    // A call that faulted never counted its way back up.
    program.machine.depth.set(0);
    match program.names.get(name) {
        Some(id) => program.machine.call(*id, args),
        None => panic!("no Caudle function `{name}` is loaded"),
    }
}

/// On a fault, adds the function and source line to the message.
unsafe extern "C" fn where_hook(at: i64) {
    let Some(program) = PROGRAM.with(|p| p.get()) else { return };
    let (id, rel) = ((at >> 24) as usize, (at & 0xff_ffff) as usize);
    let Some(item) = program.items.get(id) else { return };
    let shown = short().item(item);
    let line = item.doc.len() + rel;
    let note = match shown.lines().nth(line) {
        Some(src) => format!("  at {}, line {}: {}\n", item.name, line + 1, src.trim()),
        None => format!("  at {}\n", item.name),
    };
    ERR.with(|e| e.borrow_mut().extend_from_slice(note.as_bytes()));
}

pub fn mark() -> usize {
    ARENA.with(|a| a.borrow().len())
}

/// Frees everything allocated since `mark`.
///
/// # Safety
/// Nothing allocated since `mark` may be used afterwards.
pub unsafe fn reset(mark: usize) {
    extern "C" {
        fn tr_ctx_reset() -> i64;
    }
    // The tables that hold what each `with` set are in the arena too.
    tr_ctx_reset();
    // A literal being made when a fault struck would leave this set.
    KEEP.with(|k| k.set(false));
    // The constants a call made are freed with the rest: the next call
    // that uses one makes it again.
    if let Some(program) = PROGRAM.with(|p| p.get()) {
        program.machine.tables.borrow_mut().clear();
    }
    empty(mark);
}

thread_local! {
    // The values the page holds between calls (0: a free place), and,
    // while a call's memory is emptied, the blocks those need.
    static HELD: RefCell<Vec<i64>> = const { RefCell::new(Vec::new()) };
    static NEEDED: RefCell<std::collections::HashSet<usize>> = RefCell::new(std::collections::HashSet::new());
}

/// A Caudle value the page holds between calls: a struct, an enum, a map,
/// anything that does not cross as data. It is what a function gave
/// back, and can only be given to a function again. It lasts until it is
/// dropped.
pub struct Kept(usize);

impl Kept {
    /// (For the generated bindings.)
    pub fn hold(w: i64) -> Kept {
        HELD.with(|h| {
            let mut h = h.borrow_mut();
            match h.iter().position(|x| *x == 0) {
                Some(i) => {
                    h[i] = w;
                    Kept(i)
                }
                None => {
                    h.push(w);
                    Kept(h.len() - 1)
                }
            }
        })
    }

    /// (For the generated bindings.)
    pub fn word(&self) -> i64 {
        HELD.with(|h| h.borrow()[self.0])
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        HELD.with(|h| h.borrow_mut()[self.0] = 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tr_host_keep(block: *mut u8) -> i32 {
    NEEDED.with(|n| n.borrow_mut().insert(block as usize)) as i32
}

thread_local! {
    static SCRUB: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For tests: overwrite each block as it is freed, so that anything
/// still used after its call ended shows at once.
pub fn set_scrub(on: bool) {
    SCRUB.with(|s| s.set(on));
}

/// Frees the blocks made since `mark`, apart from those a held value needs.
unsafe fn empty(mark: usize) {
    extern "C" {
        fn tr_keep(w: i64) -> i64;
    }
    let held: Vec<i64> = HELD.with(|h| h.borrow().iter().copied().filter(|w| *w != 0).collect());
    NEEDED.with(|n| n.borrow_mut().clear());
    for w in held {
        tr_keep(w);
    }
    ARENA.with(|a| {
        let mut a = a.borrow_mut();
        if mark >= a.len() {
            return;
        }
        let made = a.split_off(mark);
        let scrub = SCRUB.with(|s| s.get());
        NEEDED.with(|n| {
            let n = n.borrow();
            for (p, size) in made {
                if n.contains(&(p.add(HEAD) as usize)) {
                    a.push((p, size));
                } else {
                    if scrub {
                        // (Volatile: a plain write to memory about to be freed is dropped.)
                            for i in 0..size {
                                std::ptr::write_volatile(p.add(i), 0xdd);
                            }
                    }
                    dealloc(p, Layout::from_size_align_unchecked(size, 16));
                }
            }
        });
    });
}

#[no_mangle]
unsafe extern "C" fn tr_host_malloc(n: usize) -> *mut u8 {
    let size = n + HEAD;
    let p = alloc(Layout::from_size_align_unchecked(size, 16));
    if p.is_null() {
        panic!("Caudle ran out of memory");
    }
    *(p as *mut usize) = n;
    if !KEEP.with(|k| k.get()) {
        ARENA.with(|a| a.borrow_mut().push((p, size)));
    }
    p.add(HEAD)
}

#[no_mangle]
unsafe extern "C" fn tr_host_realloc(p: *mut u8, n: usize) -> *mut u8 {
    let q = tr_host_malloc(n);
    if !p.is_null() {
        let old = *(p.sub(HEAD) as *const usize);
        std::ptr::copy_nonoverlapping(p, q, old.min(n));
    }
    q
}

#[no_mangle]
unsafe extern "C" fn tr_host_write(fd: i32, p: *const u8, n: i32) {
    let bytes = std::slice::from_raw_parts(p, n as usize);
    if fd == 2 {
        ERR.with(|e| e.borrow_mut().extend_from_slice(bytes));
        return;
    }
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        o.extend_from_slice(bytes);
        while let Some(at) = o.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = o.drain(..=at).collect();
            PRINT.with(|f| (f.borrow())(&String::from_utf8_lossy(&line[..at])));
        }
    });
}

/// A Caudle fault: becomes a Rust panic carrying the fault message.
#[no_mangle]
extern "C" fn tr_host_exit(_code: i32) {
    let message = ERR.with(|e| String::from_utf8_lossy(&std::mem::take(&mut *e.borrow_mut())).trim().to_string());
    let hook = FAULT.with(|f| *f.borrow());
    hook(&message);
    panic!("{message}");
}

#[no_mangle]
unsafe extern "C" fn tr_host_fmt(d: f64, style: i32, prec: i32, buf: *mut u8, cap: i32) -> i32 {
    let prec = prec.max(0) as usize;
    let s = match style as u8 {
        // C writes the exponent with a sign and at least two digits.
        b'e' => {
            let t = format!("{:.*e}", prec, d);
            let (m, e) = t.split_once('e').unwrap();
            let e: i32 = e.parse().unwrap();
            format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
        }
        b'f' => format!("{:.*}", prec, d),
        _ => format!("{d}"),
    };
    let n = s.len().min(cap as usize);
    std::ptr::copy_nonoverlapping(s.as_ptr(), buf, n);
    n as i32
}

#[no_mangle]
unsafe extern "C" fn tr_host_strtod(p: *const u8, n: i32, ok: *mut i32) -> f64 {
    let parsed = std::str::from_utf8(std::slice::from_raw_parts(p, n as usize)).ok().and_then(|s| s.parse::<f64>().ok());
    *ok = parsed.is_some() as i32;
    parsed.unwrap_or(0.0)
}

#[no_mangle]
extern "C" fn tr_host_math(op: i32, a: f64, b: f64) -> f64 {
    match op {
        0 => a.powf(b),
        1 => a % b,
        _ => a.round(),
    }
}
