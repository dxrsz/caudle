//! Rust interop: `rust fn` definitions whose bodies are Rust source, `rust
//! type` handles, and `crate` dependencies.
//!
//! The idea is borrowed from Crubit: nobody writes FFI by hand. From each
//! `rust fn` signature this module generates an `extern "C"` thunk that
//! converts Caudle values to Rust types, runs the body, converts the result
//! back, and turns panics and `Err` into Caudle faults. All thunks and all
//! `crate` dependencies go into one generated Cargo project, which `rustc`
//! type-checks when the definition is written, so the database still never
//! holds code that does not compile.
//!
//! The result is one library exporting `tn_f<id>` with the same calling
//! convention as compiled Caudle functions (64-bit words in, a word out), so
//! the interpreter, development code and release builds all call it the same
//! way they call each other.

use crate::db::{hash, Db};
use crate::syntax::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const VERSION: &str = "glue-12";

pub struct Glue {
    pub cargo_toml: String,
    pub lib_rs: String,
    /// Ids of the `rust fn` definitions.
    pub fns: Vec<usize>,
    /// For error messages: (first generated line, last, name, return type).
    /// The first generated line corresponds to the `rust fn` line.
    regions: Vec<(usize, usize, String, String)>,
    pub hash: String,
}

pub fn is_rust(item: &Item) -> bool {
    matches!(item.kind, ItemKind::RustFn { .. } | ItemKind::RustType(_) | ItemKind::Crate(_))
}

fn is_handle(t: &Ty, db: &Db) -> bool {
    matches!(t, Ty::Struct(n) if matches!(db.names.get(n).map(|id| &db.defs[id].item.kind), Some(ItemKind::RustType(_))))
}

/// The Rust type of a value inside a callback's signature: converted where
/// Caudle and Rust both have the type, otherwise opaque.
fn callback_type(t: &Ty, db: &Db) -> String {
    match t {
        Ty::Unit => "()".into(),
        Ty::Mut(_) => "caudle::Mut".into(),
        t if crate::check::converts(t) => arg_type(t, db),
        _ => "caudle::Any".into(),
    }
}

/// How a parameter of this type appears to the Rust body.
fn arg_type(t: &Ty, db: &Db) -> String {
    match t {
        Ty::Int => "i64".into(),
        Ty::Bool => "bool".into(),
        Ty::Float => "f64".into(),
        Ty::Tuple(ts) => format!("({},)", ts.iter().map(|t| arg_type(t, db)).collect::<Vec<_>>().join(", ")),
        Ty::Text => "&str".into(),
        Ty::List(t) => format!("Vec<{}>", arg_type(t, db)),
        Ty::Struct(_) if is_handle(t, db) => {
            let Ty::Struct(n) = t else { unreachable!() };
            format!("&mut {}", rust_path(n, db))
        }
        _ => "caudle::Any".into(),
    }
}

/// The marker type that says which Caudle type a result must convert to.
fn marker(t: &Ty) -> String {
    match t {
        Ty::Int => "caudle::Int".into(),
        Ty::Bool => "caudle::Bool".into(),
        Ty::Text => "caudle::Text".into(),
        Ty::Float => "caudle::Float".into(),
        Ty::Tuple(ts) => format!("({},)", ts.iter().map(marker).collect::<Vec<_>>().join(", ")),
        Ty::List(t) if crate::check::converts(t) => format!("caudle::List<{}>", marker(t)),
        Ty::Unit => "caudle::Unit".into(),
        _ => "caudle::Opaque".into(),
    }
}

fn rust_path(name: &str, db: &Db) -> String {
    match db.names.get(name).map(|id| &db.defs[id].item.kind) {
        Some(ItemKind::RustType(path)) => path.clone(),
        _ => "()".into(),
    }
}

/// Generates the Cargo project for every Rust definition in the database, or
/// `None` if there is no `rust fn`.
pub fn generate(db: &mut Db) -> R<Option<Glue>> {
    let fns: Vec<usize> = db.defs.values().filter(|d| matches!(d.item.kind, ItemKind::RustFn { .. })).map(|d| d.id).collect();
    if fns.is_empty() {
        return Ok(None);
    }
    db.load(&fns)?;
    let mut deps = String::new();
    for d in db.defs.values() {
        if let ItemKind::Crate(spec) = &d.item.kind {
            deps.push_str(&format!("{} = {spec}\n", d.item.name));
        }
    }
    let cargo_toml = format!(
        "[package]\nname = \"caudle_glue\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[lib]\ncrate-type = [\"cdylib\", \"staticlib\"]\npath = \"lib.rs\"\n\n[dependencies]\n{deps}\n[profile.release]\nopt-level = 2\ndebug = false\n\n[workspace]\n"
    );
    let mut lib = String::from(PRELUDE);
    let mut regions = Vec::new();
    for id in &fns {
        let d = &db.defs[id];
        let ItemKind::RustFn { params, ret, body, path } = &d.item.kind else { unreachable!() };
        let words: Vec<String> = (0..params.len()).map(|i| format!("a{i}: i64")).collect();
        lib.push_str(&format!("\n#[no_mangle]\npub unsafe extern \"C\" fn tn_f{id}({}) -> i64 {{\n    caudle::guard(move || {{\n        let _roots = caudle::roots(&[{}]);\n", words.join(", "), (0..params.len()).map(|i| format!("a{i}")).collect::<Vec<_>>().join(", ")));
        for (i, p) in params.iter().enumerate() {
            if let Ty::Fn(ps, r) = &p.ty {
                // A Caudle function arrives as a Rust closure that converts its
                // arguments, calls the function by id, and converts the result.
                let args: Vec<String> = ps.iter().enumerate().map(|(k, t)| format!("p{k}: {}", callback_type(t, db))).collect();
                let words: Vec<String> = ps
                    .iter()
                    .enumerate()
                    .map(|(k, t)| {
                        // What the function changes goes to it as it came:
                        // the address of the caller's value.
                        if matches!(t, Ty::Mut(_)) {
                            return format!("p{k}.0");
                        }
                        let m = if crate::check::converts(t) { marker(t) } else { "caudle::Opaque".into() };
                        format!("caudle::IntoCaudle::<{m}>::into_caudle(p{k})")
                    })
                    .collect();
                let call = format!("caudle::call(a{i}, &[{}])", words.join(", "));
                let (ret, body) = match &**r {
                    Ty::Unit => ("()".to_string(), format!("{{ {call}; }}")),
                    t => (callback_type(t, db), format!("{{ let w = {call}; unsafe {{ caudle::FromCaudle::from_caudle(w) }} }}")),
                };
                lib.push_str(&format!("        let {} = move |{}| -> {ret} {body};\n", p.name, args.join(", ")));
                continue;
            }
            if p.mutable {
                lib.push_str(&format!("        let {}: caudle::Mut = caudle::Mut(a{i});\n", p.name));
                continue;
            }
            let conv = if is_handle(&p.ty, db) {
                let Ty::Struct(n) = &p.ty else { unreachable!() };
                // Held for the length of the call: Rust is given `&mut`, and a
                // second `&mut` to the same value (the same value passed twice,
                // or a callback that calls back in with it) must not exist.
                lib.push_str(&format!("        let _held{i} = caudle::hold(a{i});\n"));
                format!("caudle::handle::<{}>(a{i})", rust_path(n, db))
            } else {
                format!("caudle::FromCaudle::from_caudle(a{i})")
            };
            // A text parameter named `..._bytes` arrives as raw bytes, unchecked.
            let ty = if p.ty == Ty::Text && p.name.ends_with("_bytes") { "&[u8]".to_string() } else { arg_type(&p.ty, db) };
            lib.push_str(&format!("        let {}: {ty} = {conv};\n", p.name));
        }
        let first = lib.lines().count() + 1;
        if *path {
            let names: Vec<&str> = params.iter().map(|p| p.name.as_str()).collect();
            lib.push_str(&format!("        let out = {body}({});\n", names.join(", ")));
        } else {
            // The body is pasted unchanged so that a line of the definition
            // is a fixed distance from a line of the generated file.
            lib.push_str(&format!("        let out = (move || {{{body}}})();\n"));
        }
        let convert = match ret {
            Ty::Struct(n) if is_handle(ret, db) => format!("caudle::IntoHandle::<{}>::into_handle(out)", rust_path(n, db)),
            t => format!("caudle::IntoCaudle::<{}>::into_caudle(out)", marker(t)),
        };
        lib.push_str(&format!("        {convert}\n    }})\n}}\n"));
        regions.push((first, lib.lines().count() - 2, d.item.name.clone(), ret.to_string()));
    }
    let hash = hash(&format!("{VERSION}\n{cargo_toml}\n{lib}"));
    Ok(Some(Glue { cargo_toml, lib_rs: lib, fns, regions, hash }))
}

fn lib_ext() -> &'static str {
    if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    }
}

pub fn shared_path(db: &Db, glue: &Glue) -> PathBuf {
    db.dir.join("cache").join(format!("rust-{}.lib", &glue.hash[..16]))
}

pub fn static_path(db: &Db, glue: &Glue) -> PathBuf {
    db.dir.join("cache").join(format!("rust-{}.a", &glue.hash[..16]))
}

fn libs_path(db: &Db, glue: &Glue) -> PathBuf {
    db.dir.join("cache").join(format!("rust-{}.libs", &glue.hash[..16]))
}

/// What a release executable must link besides the static library: the
/// system libraries and frameworks the crates in it use. The Rust compiler
/// reports them when it builds the library (see `ensure`).
pub fn link_args(db: &Db, glue: &Glue) -> Vec<String> {
    match std::fs::read_to_string(libs_path(db, glue)) {
        Ok(s) if !s.trim().is_empty() => s.split_whitespace().map(|a| a.to_string()).collect(),
        _ => {
            let fallback: &[&str] = if cfg!(target_os = "macos") {
                &["-framework", "CoreFoundation", "-liconv", "-lSystem", "-lc", "-lm"]
            } else {
                &["-lgcc_s", "-lutil", "-lrt", "-lpthread", "-lm", "-ldl", "-lc"]
            };
            fallback.iter().map(|a| a.to_string()).collect()
        }
    }
}

fn write_if_changed(path: &Path, text: &str) -> R<()> {
    if std::fs::read_to_string(path).ok().as_deref() != Some(text) {
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Builds the glue with Cargo unless this exact glue has been built before.
/// On failure the Rust compiler's messages are returned, re-pointed at the
/// definitions they came from.
pub fn ensure(db: &Db, glue: &Glue) -> R<()> {
    let (shared, stat) = (shared_path(db, glue), static_path(db, glue));
    if shared.exists() && stat.exists() {
        return Ok(());
    }
    let dir = db.dir.join("cache").join("rust");
    let cfg = dir.join(".cargo");
    std::fs::create_dir_all(&cfg).map_err(|e| format!("{}: {e}", cfg.display()))?;
    write_if_changed(&dir.join("Cargo.toml"), &glue.cargo_toml)?;
    write_if_changed(&dir.join("lib.rs"), &glue.lib_rs)?;
    // The runtime's functions are found when the library is loaded.
    write_if_changed(
        &cfg.join("config.toml"),
        "[target.'cfg(target_os = \"macos\")']\nrustflags = [\"-C\", \"link-arg=-undefined\", \"-C\", \"link-arg=dynamic_lookup\"]\n",
    )?;
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(&dir)
        .args(["rustc", "--release", "--quiet", "--lib", "--", "--print", "native-static-libs"])
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env("CARGO_TERM_COLOR", "never")
        .env_remove("RUSTFLAGS")
        .output()
        .map_err(|e| format!("cannot run cargo (needed for `rust fn`): {e}"))?;
    if !out.status.success() {
        return Err(explain(glue, &String::from_utf8_lossy(&out.stderr)));
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    if let Some(libs) = stderr.lines().find_map(|l| l.split_once("native-static-libs: ")) {
        let path = libs_path(db, glue);
        std::fs::write(&path, libs.1).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let built = dir.join("target").join("release");
    let copy = |from: PathBuf, to: &Path| {
        let tmp = to.with_extension(format!("tmp{}", std::process::id()));
        std::fs::copy(&from, &tmp).and_then(|_| std::fs::rename(&tmp, to)).map_err(|e| format!("{}: {e}", from.display()))
    };
    copy(built.join("libcaudle_glue.a"), &stat)?;
    copy(built.join(format!("libcaudle_glue.{}", lib_ext())), &shared)
}

/// Rewrites `lib.rs:LINE` positions in compiler output as lines of the
/// definition they fall in, and drops warnings.
fn explain(glue: &Glue, stderr: &str) -> String {
    let locate = |line: usize| glue.regions.iter().find(|r| line >= r.0 && line <= r.1);
    let mut out = Vec::new();
    for block in stderr.split("\n\n") {
        let head = block.lines().next().unwrap_or("");
        if !head.starts_with("error") || head.starts_with("error: could not compile") || head.starts_with("error: aborting") {
            continue;
        }
        let at = block.lines().find_map(|l| l.trim_start().strip_prefix("--> lib.rs:")).and_then(|p| p.split(':').next()?.parse::<usize>().ok());
        let Some(region) = at.and_then(locate) else {
            out.push(format!("error building Rust code: {}", block.trim_end()));
            continue;
        };
        let mut text = Vec::new();
        // The compiler's lists of other candidate types are long and point
        // into the standard library; the first part is what matters.
        for l in block.lines().take_while(|l| !l.starts_with("help: the following") && !l.starts_with("note: required")).take(16) {
            // Gutter lines look like `12 |     code`; position lines like `  --> lib.rs:12:9`.
            let trimmed = l.trim_start();
            let number = trimmed.split(' ').next().and_then(|n| n.parse::<usize>().ok());
            if let Some(p) = trimmed.strip_prefix("--> lib.rs:") {
                let n: usize = p.split(':').next().and_then(|n| n.parse().ok()).unwrap_or(0);
                let note = if n == region.1 { format!(" (the value returned must convert to {})", region.3) } else { String::new() };
                text.push(format!("  --> rust fn `{}`, line {}{note}", region.2, n.saturating_sub(region.0) + 1));
            } else if let (Some(n), true) = (number, trimmed.contains(" |")) {
                let rest = &trimmed[trimmed.find(" |").unwrap()..];
                text.push(format!("{:>4}{rest}", n.saturating_sub(region.0) + 1));
            } else {
                text.push(l.to_string());
            }
        }
        out.push(format!("error in rust fn `{}`: {}", region.2, text.join("\n").trim_start_matches("error").trim_start_matches(": ")));
    }
    if out.is_empty() {
        out.push(format!("error building Rust code:\n{}", stderr.trim_end()));
    }
    out.join("\n")
}

/// Checks that the Rust in the database compiles, building it as a side
/// effect so that the next `run` does not have to.
pub fn verify(db: &mut Db) -> R<()> {
    match generate(db)? {
        Some(glue) => ensure(db, &glue),
        None => Ok(()),
    }
}

/// The fixed part of the generated crate: value conversion both ways.
pub const PRELUDE: &str = r#"// Generated by caudle. Do not edit.
#![allow(unused, clippy::all, dependency_on_unit_never_type_fallback)]

pub mod caudle {
    use std::fmt::Display;
    use std::marker::PhantomData;

    // The runtime's layouts (see rt.c). A text is a length followed by its bytes.
    #[repr(C)]
    pub struct RText {
        pub len: i64,
    }
    #[repr(C)]
    pub struct RList {
        pub len: i64,
        pub cap: i64,
        pub d: *mut i64,
    }
    extern "C" {
        fn tr_text_new(bytes: i64, len: i64) -> i64;
        fn tr_list_new(cap: i64) -> i64;
        fn tr_fault(text: i64) -> i64;
        fn tr_call(id: i64, args: *const i64, n: i64) -> i64;
        fn tr_push_own(list: i64, v: i64) -> i64;
        fn tr_retain(w: i64) -> i64;
        fn tr_refs(w: i64, refs: i64) -> i64;
    }

    /// Caudle lends a `rust fn` its arguments for the length of the call, and
    /// frees nothing it was lent meanwhile, so a `&str` borrowed from a text
    /// stays good wherever Rust puts it. (Kept as a guard for generated code.)
    pub struct Roots;
    pub fn roots(_words: &[i64]) -> Roots {
        Roots
    }

    /// A `mut` parameter: the caller's value, where it is. Rust can pass it
    /// on to a Caudle function that takes a `mut` parameter, and that is all;
    /// it is good only until the `rust fn` returns.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Mut(pub i64);

    /// A Caudle value Rust cannot look inside (a struct, enum, map, ...). It can
    /// be kept, copied, and handed back to Caudle.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct Any(pub i64);
    pub struct Opaque;

    thread_local! {
        static HELD: std::cell::RefCell<Vec<i64>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    static HOME: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();

    /// Calls a Caudle function by id. Caudle runs on one thread, so a callback
    /// from any other thread is refused.
    pub fn call(id: i64, args: &[i64]) -> i64 {
        if HOME.get() != Some(&std::thread::current().id()) {
            fault("Rust called a Caudle function from another thread; callbacks must come from the thread the program runs on");
        }
        unsafe {
            // What it returns, and the arguments made for it, are not given
            // back: Rust may be holding on to any of them.
            tr_call(id, args.as_ptr(), args.len() as i64)
        }
    }

    /// Marks a `rust type` value as lent to Rust until the guard is dropped.
    pub struct Held(i64);
    pub fn hold(w: i64) -> Held {
        HELD.with(|h| {
            if h.borrow().contains(&w) {
                fault("a Rust value was used while a `rust fn` already had it: the same value was passed twice, or a callback used the value its caller was given");
            }
            h.borrow_mut().push(w);
        });
        Held(w)
    }
    impl Drop for Held {
        fn drop(&mut self) {
            HELD.with(|h| h.borrow_mut().retain(|x| *x != self.0));
        }
    }
    impl FromCaudle for Any {
        unsafe fn from_caudle(w: i64) -> Self {
            // Rust may keep it anywhere for any length of time, so it takes
            // a reference that is never given back.
            tr_retain(w);
            Any(w)
        }
    }
    impl IntoCaudle<Opaque> for Any {
        fn into_caudle(self) -> i64 {
            unsafe { tr_retain(self.0) }
        }
    }

    pub fn text(s: &[u8]) -> i64 {
        unsafe { tr_text_new(s.as_ptr() as i64, s.len() as i64) }
    }

    pub fn fault(msg: &str) -> ! {
        unsafe { tr_fault(text(msg.as_bytes())) };
        std::process::exit(2)
    }

    pub unsafe fn bytes(w: i64) -> &'static [u8] {
        let t = w as *const RText;
        std::slice::from_raw_parts((t as *const u8).add(8), (*t).len as usize)
    }

    /// Caudle value to Rust argument.
    pub trait FromCaudle {
        unsafe fn from_caudle(w: i64) -> Self;
    }
    impl FromCaudle for i64 {
        unsafe fn from_caudle(w: i64) -> Self {
            w
        }
    }
    impl FromCaudle for bool {
        unsafe fn from_caudle(w: i64) -> Self {
            w != 0
        }
    }
    impl FromCaudle for &'static str {
        unsafe fn from_caudle(w: i64) -> Self {
            match std::str::from_utf8(bytes(w)) {
                Ok(s) => s,
                Err(_) => fault("a text passed to Rust is not valid UTF-8"),
            }
        }
    }
    impl FromCaudle for String {
        unsafe fn from_caudle(w: i64) -> Self {
            String::from_utf8_lossy(bytes(w)).into_owned()
        }
    }
    impl FromCaudle for f64 {
        unsafe fn from_caudle(w: i64) -> Self {
            f64::from_bits(w as u64)
        }
    }
    // A Caudle tuple is a block of words, one per part.
    macro_rules! tuples_in {
        ($(($($t:ident $i:tt),+))*) => {$(
            impl<$($t: FromCaudle),+> FromCaudle for ($($t,)+) {
                unsafe fn from_caudle(w: i64) -> Self {
                    ($($t::from_caudle(*(w as *const i64).add($i)),)+)
                }
            }
        )*};
    }
    tuples_in!((A 0, B 1) (A 0, B 1, C 2) (A 0, B 1, C 2, D 3));
    impl FromCaudle for &'static [u8] {
        unsafe fn from_caudle(w: i64) -> Self {
            bytes(w)
        }
    }
    impl<T: FromCaudle> FromCaudle for Vec<T> {
        unsafe fn from_caudle(w: i64) -> Self {
            let l = w as *const RList;
            (0..(*l).len as usize).map(|i| T::from_caudle(*(*l).d.add(i))).collect()
        }
    }

    /// A `rust type` value is a leaked `Box`; Caudle holds the pointer.
    pub unsafe fn handle<T>(w: i64) -> &'static mut T {
        &mut *(w as *mut T)
    }

    pub struct Int;
    pub struct Bool;
    pub struct Text;
    pub struct Unit;
    pub struct Float;
    pub struct List<T>(PhantomData<T>);

    /// Whether values of the Caudle type a marker names are counted blocks,
    /// which a tuple or list holding one has to know.
    pub trait Marker {
        const REF: bool;
    }
    impl Marker for Int { const REF: bool = false; }
    impl Marker for Bool { const REF: bool = false; }
    impl Marker for Unit { const REF: bool = false; }
    impl Marker for Float { const REF: bool = false; }
    impl Marker for Text { const REF: bool = true; }
    impl Marker for Opaque { const REF: bool = true; }
    impl<T> Marker for List<T> { const REF: bool = true; }

    /// Rust result to Caudle value of the type the marker `M` names.
    pub trait IntoCaudle<M> {
        fn into_caudle(self) -> i64;
    }
    macro_rules! ints {
        ($($t:ty)*) => {$(
            impl IntoCaudle<Int> for $t {
                fn into_caudle(self) -> i64 {
                    self as i64
                }
            }
        )*};
    }
    ints!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);
    impl IntoCaudle<Float> for f64 {
        fn into_caudle(self) -> i64 {
            self.to_bits() as i64
        }
    }
    impl IntoCaudle<Float> for f32 {
        fn into_caudle(self) -> i64 {
            (self as f64).to_bits() as i64
        }
    }
    extern "C" {
        fn tr_alloc(words: i64, mask: i64) -> i64;
    }
    // The marker for a tuple is the tuple of its parts' markers.
    macro_rules! tuples_out {
        ($(($n:expr; $($t:ident $m:ident $i:tt),+))*) => {$(
            impl<$($m),+> Marker for ($($m,)+) { const REF: bool = true; }
            impl<$($m: Marker, $t: IntoCaudle<$m>),+> IntoCaudle<($($m,)+)> for ($($t,)+) {
                fn into_caudle(self) -> i64 {
                    unsafe {
                        let p = tr_alloc($n, 0 $(| (<$m as Marker>::REF as i64) << $i)+) as *mut i64;
                        $(*p.add($i) = self.$i.into_caudle();)+
                        p as i64
                    }
                }
            }
        )*};
    }
    tuples_out!((2; A MA 0, B MB 1) (3; A MA 0, B MB 1, C MC 2) (4; A MA 0, B MB 1, C MC 2, D MD 3));
    impl IntoCaudle<Bool> for bool {
        fn into_caudle(self) -> i64 {
            self as i64
        }
    }
    // A body that never returns (exit, panic): newer compilers give its
    // value the type `!`, which is named here by way of a function type.
    pub trait Gives {
        type T;
    }
    impl<R> Gives for fn() -> R {
        type T = R;
    }
    impl<M> IntoCaudle<M> for <fn() -> ! as Gives>::T {
        fn into_caudle(self) -> i64 {
            self
        }
    }
    impl IntoCaudle<Unit> for () {
        fn into_caudle(self) -> i64 {
            0
        }
    }
    impl IntoCaudle<Text> for String {
        fn into_caudle(self) -> i64 {
            text(self.as_bytes())
        }
    }
    impl IntoCaudle<Text> for &str {
        fn into_caudle(self) -> i64 {
            text(self.as_bytes())
        }
    }
    impl IntoCaudle<Text> for &String {
        fn into_caudle(self) -> i64 {
            text(self.as_bytes())
        }
    }
    impl IntoCaudle<Text> for std::borrow::Cow<'_, str> {
        fn into_caudle(self) -> i64 {
            text(self.as_bytes())
        }
    }
    impl IntoCaudle<Text> for std::borrow::Cow<'_, [u8]> {
        fn into_caudle(self) -> i64 {
            text(&self)
        }
    }
    impl IntoCaudle<Text> for Vec<u8> {
        fn into_caudle(self) -> i64 {
            text(&self)
        }
    }
    impl IntoCaudle<Text> for &[u8] {
        fn into_caudle(self) -> i64 {
            text(self)
        }
    }
    impl IntoCaudle<Text> for char {
        fn into_caudle(self) -> i64 {
            text(self.to_string().as_bytes())
        }
    }
    impl<M: Marker, T: IntoCaudle<M>> IntoCaudle<List<M>> for Vec<T> {
        fn into_caudle(self) -> i64 {
            unsafe {
                let l = tr_list_new(self.len() as i64);
                if M::REF {
                    tr_refs(l, 1);
                }
                for x in self {
                    tr_push_own(l, x.into_caudle());
                }
                l
            }
        }
    }
    /// An `Err` stops the Caudle program with the error as the fault message.
    impl<M, T: IntoCaudle<M>, E: Display> IntoCaudle<M> for Result<T, E> {
        fn into_caudle(self) -> i64 {
            match self {
                Ok(v) => v.into_caudle(),
                Err(e) => fault(&e.to_string()),
            }
        }
    }

    pub trait IntoHandle<T> {
        fn into_handle(self) -> i64;
    }
    impl<T> IntoHandle<T> for T {
        fn into_handle(self) -> i64 {
            Box::into_raw(Box::new(self)) as i64
        }
    }
    impl<T, E: Display> IntoHandle<T> for Result<T, E> {
        fn into_handle(self) -> i64 {
            match self {
                Ok(v) => Box::into_raw(Box::new(v)) as i64,
                Err(e) => fault(&e.to_string()),
            }
        }
    }

    /// Runs a thunk, turning a panic into a Caudle fault.
    pub fn guard<F: FnOnce() -> i64>(f: F) -> i64 {
        static QUIET: std::sync::Once = std::sync::Once::new();
        QUIET.call_once(|| std::panic::set_hook(Box::new(|_| {})));
        HOME.get_or_init(|| std::thread::current().id());
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            Ok(v) => v,
            Err(p) => {
                let msg = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned());
                fault(&format!("Rust panic: {}", msg.unwrap_or_else(|| "unknown".into())))
            }
        }
    }
}
"#;
