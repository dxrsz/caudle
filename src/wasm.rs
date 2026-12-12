//! `caudle build --wasm DIR NAME...`: Caudle functions for the browser.
//!
//! Takes the named functions and everything they use, compiles them (with the
//! runtime and a small C library shim) to one WebAssembly object file, and
//! writes Rust bindings beside it. A Rust crate built for wasm32 links the
//! object and includes the bindings, then calls the functions like any Rust
//! function: `caudle_app::check_title("...")`.
//!
//! Each call into Caudle runs in an arena that is emptied when the call
//! returns, after the result has been copied into Rust values. That is why
//! only data crosses here (numbers, text, lists, tuples, results of those):
//! nothing made by Caudle outlives the call.

use crate::check::converts;
use crate::db::Db;
use crate::syntax::*;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

const LIBC: &str = include_str!("wasm_libc.c");

/// The Rust type a value of this Caudle type becomes on return.
/// Whether a page holds a value of this type as it is (a `Kept`) instead
/// of taking it apart into data: a struct, an enum, a map, an option.
fn held(t: &Ty) -> bool {
    !converts(t) && !matches!(t, Ty::Unit | Ty::Fn(..) | Ty::Mut(_) | Ty::Var(..) | Ty::Tuple(_))
}

/// What may come back to a page: data, held values, and tuples of those.
fn returns(t: &Ty) -> bool {
    match t {
        Ty::Tuple(ts) => ts.iter().all(returns),
        t => converts(t) || held(t),
    }
}

fn owned(t: &Ty) -> String {
    match t {
        t if held(t) => "caudle_host::Kept".into(),
        Ty::Int => "i64".into(),
        Ty::Bool => "bool".into(),
        Ty::Float => "f64".into(),
        Ty::Text => "String".into(),
        Ty::List(t) => format!("Vec<{}>", owned(t)),
        Ty::Tuple(ts) => format!("({},)", ts.iter().map(owned).collect::<Vec<_>>().join(", ")),
        _ => "()".into(),
    }
}

fn marker(t: &Ty) -> String {
    match t {
        Ty::Int => "caudle::Int".into(),
        Ty::Bool => "caudle::Bool".into(),
        Ty::Float => "caudle::Float".into(),
        Ty::Text => "caudle::Text".into(),
        Ty::List(t) => format!("caudle::List<{}>", marker(t)),
        Ty::Tuple(ts) => format!("({},)", ts.iter().map(marker).collect::<Vec<_>>().join(", ")),
        _ => "caudle::Unit".into(),
    }
}

/// The named functions and everything they rely on: the ids of the named
/// functions, of every function, and of every definition.
pub fn closure(db: &Db, names: &[String]) -> R<(Vec<usize>, BTreeSet<usize>, BTreeSet<usize>)> {
    if names.is_empty() {
        return Err("name the functions to make available to the page".into());
    }
    let mut exports = Vec::new();
    let mut fns: BTreeSet<usize> = BTreeSet::new();
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    let mut todo: Vec<(usize, String)> = Vec::new();
    for n in names {
        let d = db.get(n)?;
        let ItemKind::Fn(f) = &d.item.kind else {
            return Err(format!("`{n}` is not a Caudle function"));
        };
        let ret_ok = match &f.ret {
            Ty::Unit => true,
            Ty::Result(t, e) => converts(t) && **e == Ty::Text,
            t => returns(t),
        };
        if let Some(p) = f.params.iter().find(|p| p.mutable) {
            return Err(format!(
                "`{n}` cannot be called from the browser: `mut {}` would change what the page holds where it is. Take it plain and return the new value (`fn {n}(...) -> {}`)",
                p.name,
                crate::print::short().ty(&p.ty)
            ));
        }
        if !ret_ok || f.params.iter().any(|p| !converts(&p.ty) && !held(&p.ty)) {
            return Err(format!(
                "`{n}` cannot be called from the browser: a parameter is int, bool, float, text, a list or tuple of those, or a value the page holds as it is (a struct, enum, map or option, which only a function gives it); the result is one of those, a tuple of them, or a result[...] of data"
            ));
        }
        exports.push(d.id);
        todo.push((d.id, n.clone()));
    }
    while let Some((id, via)) = todo.pop() {
        if !seen.insert(id) {
            continue;
        }
        let d = &db.defs[&id];
        match d.item.kind {
            ItemKind::Fn(_) => {
                fns.insert(id);
            }
            ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::Context { .. } => {}
            _ => {
                return Err(format!(
                    "`{via}` uses the {} `{}`, which is Rust and is not part of a browser build",
                    d.item.kind_word(),
                    d.item.name
                ))
            }
        }
        for dep in &d.deps {
            if let Some(dep_id) = db.names.get(dep) {
                todo.push((*dep_id, d.item.name.clone()));
            }
        }
    }
    Ok((exports, fns, seen))
}

/// The definitions a page needs, as text it can load at run time: the named
/// functions and everything they rely on, in the stored form.
pub fn bundle_text(db: &mut Db, names: &[String]) -> R<String> {
    let (_, _, all) = closure(db, names)?;
    let ids: Vec<usize> = all.into_iter().collect();
    db.load(&ids)?;
    let parts: Vec<String> = ids.iter().map(|id| crate::print::stored().item(&db.defs[id].item)).collect();
    Ok(parts.join("\n"))
}

fn compile(c_path: &Path, object: &Path) -> R<()> {
    let cc = std::env::var("CAUDLE_WASM_CC").unwrap_or_else(|_| "clang".into());
    let done = Command::new(&cc)
        .args(["--target=wasm32-unknown-unknown", "-O2", "-w", "-ffreestanding", "-nostdlib", "-c"])
        .arg(c_path)
        .arg("-o")
        .arg(object)
        .output()
        .map_err(|e| format!("cannot run {cc} (set CAUDLE_WASM_CC to a clang that can target wasm32): {e}"))?;
    if !done.status.success() {
        return Err(format!("{cc} could not compile for wasm32:\n{}", String::from_utf8_lossy(&done.stderr)));
    }
    Ok(())
}

/// Writes two ways of running the named functions in a page, with the same
/// Rust interface, so a crate can switch between them with a feature flag:
///
/// * `caudle_app.o` + `caudle_app.rs`: the functions compiled. Fastest; changing
///   them means rebuilding the page.
/// * `caudle_rt.o` + `caudle_hot.rs`: only the runtime compiled. The page links
///   the `caudle` library, loads the definitions as text, and interprets them,
///   so they can be replaced while the page is open.
pub fn build(db: &mut Db, out: &Path, names: &[String]) -> R<String> {
    let (exports, fns, _) = closure(db, names)?;
    db.resolve(&fns.iter().copied().collect::<Vec<_>>())?;

    // One C file: shim, runtime (its #includes answered by the shim), functions.
    let runtime: String =
        crate::native::RUNTIME.lines().filter(|l| !l.starts_with("#include <")).collect::<Vec<_>>().join("\n");
    let mut c = crate::cgen::release_unit(db, None, &format!("{LIBC}\n{runtime}"), &[], Some(&fns), true);
    let prelude =
        crate::rust::PRELUDE.replace("#![allow(unused, clippy::all, dependency_on_unit_never_type_fallback)]\n", "").replace("pub mod caudle {", "#[allow(unused, clippy::all)]\npub mod caudle {");
    let mut rs = format!("// Generated by `caudle build --wasm`: compiled functions. Do not edit.\n{prelude}{HOST}");
    rs.push_str("\n/// Whether the Caudle functions are interpreted and can be replaced while the page is open.\npub const HOT: bool = false;\n\n/// Does nothing here: the functions are compiled into the page.\npub fn load(_bundle: &str) -> Result<usize, String> {\n    Ok(0)\n}\n");
    // What a function gives back that is not data, the page holds as it is.
    let kept = "\nimpl caudle::FromCaudle for caudle_host::Kept {\n    unsafe fn from_caudle(w: i64) -> Self {\n        caudle_host::Kept::hold(w)\n    }\n}\n";
    rs.push_str(kept);
    rs.push_str("\nextern \"C\" {\n");
    let mut hot = format!("// Generated by `caudle build --wasm`: interpreted functions. Do not edit.\n{prelude}");
    hot.push_str("\npub use ::caudle::embed as caudle_host;\n\n/// Whether the Caudle functions are interpreted and can be replaced while the page is open.\npub const HOT: bool = true;\n");
    hot.push_str(kept);
    let mut expect = Vec::new();
    let mut wrappers = String::new();
    for id in &exports {
        let d = &db.defs[id];
        let ItemKind::Fn(f) = &d.item.kind else { unreachable!() };
        let n = f.params.len();
        let words = if n == 0 { "void".to_string() } else { (0..n).map(|i| format!("int64_t a{i}")).collect::<Vec<_>>().join(", ") };
        let pass = (0..n).map(|i| format!("a{i}")).collect::<Vec<_>>().join(", ");
        c.push_str(&format!("int64_t caudle_export_{id}({words}) {{ return tn_f{id}({pass}); }}\n"));
        rs.push_str(&format!("    fn caudle_export_{id}({}) -> i64;\n", (0..n).map(|i| format!("a{i}: i64")).collect::<Vec<_>>().join(", ")));

        let params: Vec<String> = f
            .params
            .iter()
            .map(|p| if held(&p.ty) { format!("p_{}: &caudle_host::Kept", p.name) } else { format!("p_{}: impl caudle::IntoCaudle<{}>", p.name, marker(&p.ty)) })
            .collect();
        let args: Vec<String> =
            f.params.iter().map(|p| if held(&p.ty) { format!("p_{}.word()", p.name) } else { format!("caudle::IntoCaudle::into_caudle(p_{})", p.name) }).collect();
        let (ret, take) = match &f.ret {
            Ty::Unit => ("()".to_string(), "let _ = w;".to_string()),
            Ty::Result(t, _) => (
                format!("Result<{}, String>", owned(t)),
                "let p = w as usize as *const i64;\n        let out = if *p == 0 { Ok(caudle::FromCaudle::from_caudle(*p.add(1))) } else { Err(caudle::FromCaudle::from_caudle(*p.add(1))) };".to_string(),
            ),
            t => (owned(t), "let out = caudle::FromCaudle::from_caudle(w);".to_string()),
        };
        expect.push(format!("    ({:?}, {:?}),\n", d.item.name, crate::print::stored().interface(&d.item)));
        // The same function twice: once calling the compiled code, once the interpreter.
        for (text, call) in [
            (&mut wrappers, format!("caudle_export_{id}({})", args.join(", "))),
            (&mut hot, format!("::caudle::embed::call({:?}, &[{}])", d.item.name, args.join(", "))),
        ] {
            for line in &d.item.doc {
                text.push_str(&format!("/// {line}\n"));
            }
            text.push_str(&format!(
                "pub fn {}({}) -> {ret} {{\n    unsafe {{\n        // Empty before as well as after: a call that faulted never cleaned up.\n        caudle_host::reset(0);\n        let w = {call};\n        {take}\n        caudle_host::reset(0);\n        {}\n    }}\n}}\n\n",
                // `money::to_cents` is `money__to_cents` in Rust.
                d.item.name.replace("::", "__"),
                params.join(", "),
                if f.ret == Ty::Unit { "" } else { "out" }
            ));
        }
    }
    rs.push_str("}\n\n");
    rs.push_str(&wrappers);

    hot.push_str(&format!(
        "/// The functions this page calls, with the signatures these bindings were generated for.\nconst EXPECT: &[(&str, &str)] = &[\n{}];\n\n/// Replaces the running definitions with those in `bundle` (the text `caudle bundle` writes).\n/// Refused, leaving the old ones running, if a function above is missing or has changed shape.\npub fn load(bundle: &str) -> Result<usize, String> {{\n    ::caudle::embed::load(bundle, EXPECT)\n}}\n",
        expect.concat()
    ));

    // The runtime alone, for the interpreter, with its functions in a table.
    let table: Vec<String> = crate::check::RT.iter().map(|(n, _)| format!("(void *)tr_{n}")).collect();
    let rt_c = format!("{LIBC}\n{runtime}\nvoid *tr_rt_table[] = {{ {} }};\n", table.join(", "));

    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    for (name, text) in [("caudle_app.c", &c), ("caudle_app.rs", &rs), ("caudle_rt.c", &rt_c), ("caudle_hot.rs", &hot)] {
        let path = out.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    compile(&out.join("caudle_app.c"), &out.join("caudle_app.o"))?;
    compile(&out.join("caudle_rt.c"), &out.join("caudle_rt.o"))?;
    Ok(format!(
        "wrote to {0}: {1} function(s) callable from Rust, {2} compiled in all\n  compiled:    caudle_app.o + caudle_app.rs\n  interpreted: caudle_rt.o + caudle_hot.rs (with `caudle bundle` for the definitions)",
        out.display(),
        exports.len(),
        fns.len()
    ))
}

/// What the C shim asks of its host, written in Rust: an arena for memory,
/// output, float formatting and a little maths.
const HOST: &str = r#"
#[allow(unused, clippy::all)]
pub mod caudle_host {
    use std::alloc::{alloc, dealloc, Layout};
    use std::cell::RefCell;

    const HEAD: usize = 16;
    thread_local! {
        // Every block Caudle has been given since the outermost call began.
        static ARENA: RefCell<Vec<(*mut u8, usize)>> = const { RefCell::new(Vec::new()) };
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

    pub fn mark() -> usize {
        ARENA.with(|a| a.borrow().len())
    }

    /// Frees everything allocated since `mark`.
    pub unsafe fn reset(mark: usize) {
        extern "C" {
            fn tr_ctx_reset() -> i64;
        }
        // The tables that hold what each `with` set are in the arena too.
        tr_ctx_reset();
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
    pub unsafe extern "C" fn tr_host_malloc(n: usize) -> *mut u8 {
        let size = n + HEAD;
        let p = alloc(Layout::from_size_align_unchecked(size, 16));
        if p.is_null() {
            panic!("Caudle ran out of memory");
        }
        *(p as *mut usize) = n;
        ARENA.with(|a| a.borrow_mut().push((p, size)));
        p.add(HEAD)
    }

    #[no_mangle]
    pub unsafe extern "C" fn tr_host_realloc(p: *mut u8, n: usize) -> *mut u8 {
        let q = tr_host_malloc(n);
        if !p.is_null() {
            let old = *(p.sub(HEAD) as *const usize);
            std::ptr::copy_nonoverlapping(p, q, old.min(n));
        }
        q
    }

    #[no_mangle]
    pub unsafe extern "C" fn tr_host_write(fd: i32, p: *const u8, n: i32) {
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
    pub extern "C" fn tr_host_exit(_code: i32) {
        let message = ERR.with(|e| String::from_utf8_lossy(&std::mem::take(&mut *e.borrow_mut())).trim().to_string());
        let hook = FAULT.with(|f| *f.borrow());
        hook(&message);
        panic!("{message}");
    }

    #[no_mangle]
    pub unsafe extern "C" fn tr_host_fmt(d: f64, style: i32, prec: i32, buf: *mut u8, cap: i32) -> i32 {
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
    pub unsafe extern "C" fn tr_host_strtod(p: *const u8, n: i32, ok: *mut i32) -> f64 {
        let parsed = std::str::from_utf8(std::slice::from_raw_parts(p, n as usize)).ok().and_then(|s| s.parse::<f64>().ok());
        *ok = parsed.is_some() as i32;
        parsed.unwrap_or(0.0)
    }

    #[no_mangle]
    pub extern "C" fn tr_host_math(op: i32, a: f64, b: f64) -> f64 {
        match op {
            0 => a.powf(b),
            1 => a % b,
            2 => a.round(),
            3 => a.sin(),
            4 => a.cos(),
            5 => a.tan(),
            6 => a.atan2(b),
            7 => a.exp(),
            8 => a.ln(),
            _ => a.log10(),
        }
    }
}
"#;
