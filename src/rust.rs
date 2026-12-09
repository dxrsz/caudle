//! Rust interop: `rust fn` definitions whose bodies are Rust source, `rust
//! type` handles, and `crate` dependencies.
//!
//! The idea is borrowed from Crubit: nobody writes FFI by hand. From each
//! `rust fn` signature this module generates an `extern "C"` thunk that
//! converts Tern values to Rust types, runs the body, converts the result
//! back, and turns panics and `Err` into Tern faults. All thunks and all
//! `crate` dependencies go into one generated Cargo project, which `rustc`
//! type-checks when the definition is written, so the database still never
//! holds code that does not compile.
//!
//! The result is one library exporting `tn_f<id>` with the same calling
//! convention as compiled Tern functions (64-bit words in, a word out), so
//! the interpreter, development code and release builds all call it the same
//! way they call each other.

use crate::db::{hash, Db};
use crate::syntax::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const VERSION: &str = "glue-5";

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

/// How a parameter of this type appears to the Rust body.
fn arg_type(t: &Ty, db: &Db) -> String {
    match t {
        Ty::Int => "i64".into(),
        Ty::Bool => "bool".into(),
        Ty::Float => "f64".into(),
        Ty::Tuple(ts) => format!("({},)", ts.iter().map(|t| arg_type(t, db)).collect::<Vec<_>>().join(", ")),
        Ty::Text => "&str".into(),
        Ty::List(t) => format!("Vec<{}>", arg_type(t, db)),
        Ty::Struct(n) => format!("&mut {}", rust_path(n, db)),
        _ => "()".into(),
    }
}

/// The marker type that says which Tern type a result must convert to.
fn marker(t: &Ty) -> String {
    match t {
        Ty::Int => "tern::Int".into(),
        Ty::Bool => "tern::Bool".into(),
        Ty::Text => "tern::Text".into(),
        Ty::Float => "tern::Float".into(),
        Ty::Tuple(ts) => format!("({},)", ts.iter().map(marker).collect::<Vec<_>>().join(", ")),
        Ty::List(t) => format!("tern::List<{}>", marker(t)),
        _ => "tern::Unit".into(),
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
        "[package]\nname = \"tern_glue\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[lib]\ncrate-type = [\"cdylib\", \"staticlib\"]\npath = \"lib.rs\"\n\n[dependencies]\n{deps}\n[profile.release]\nopt-level = 2\ndebug = false\n\n[workspace]\n"
    );
    let mut lib = String::from(PRELUDE);
    let mut regions = Vec::new();
    for id in &fns {
        let d = &db.defs[id];
        let ItemKind::RustFn { params, ret, body, path } = &d.item.kind else { unreachable!() };
        let words: Vec<String> = (0..params.len()).map(|i| format!("a{i}: i64")).collect();
        lib.push_str(&format!("\n#[no_mangle]\npub unsafe extern \"C\" fn tn_f{id}({}) -> i64 {{\n    tern::guard(move || {{\n", words.join(", ")));
        let mut handles = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let conv = if let Ty::Struct(n) = &p.ty {
                handles.push(format!("a{i}"));
                format!("tern::handle::<{}>(a{i})", rust_path(n, db))
            } else {
                format!("tern::FromTern::from_tern(a{i})")
            };
            // A text parameter named `..._bytes` arrives as raw bytes, unchecked.
            let ty = if p.ty == Ty::Text && p.name.ends_with("_bytes") { "&[u8]".to_string() } else { arg_type(&p.ty, db) };
            lib.push_str(&format!("        let {}: {ty} = {conv};\n", p.name));
        }
        if handles.len() > 1 {
            lib.push_str(&format!("        tern::distinct(&[{}]);\n", handles.join(", ")));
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
            Ty::Struct(n) => format!("tern::IntoHandle::<{}>::into_handle(out)", rust_path(n, db)),
            t => format!("tern::IntoTern::<{}>::into_tern(out)", marker(t)),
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
    copy(built.join("libtern_glue.a"), &stat)?;
    copy(built.join(format!("libtern_glue.{}", lib_ext())), &shared)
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
const PRELUDE: &str = r#"// Generated by tern. Do not edit.
#![allow(unused, clippy::all)]

pub mod tern {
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
        fn tr_push(list: i64, v: i64) -> i64;
        fn tr_fault(text: i64) -> i64;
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

    /// Tern value to Rust argument.
    pub trait FromTern {
        unsafe fn from_tern(w: i64) -> Self;
    }
    impl FromTern for i64 {
        unsafe fn from_tern(w: i64) -> Self {
            w
        }
    }
    impl FromTern for bool {
        unsafe fn from_tern(w: i64) -> Self {
            w != 0
        }
    }
    impl FromTern for &'static str {
        unsafe fn from_tern(w: i64) -> Self {
            match std::str::from_utf8(bytes(w)) {
                Ok(s) => s,
                Err(_) => fault("a text passed to Rust is not valid UTF-8"),
            }
        }
    }
    impl FromTern for f64 {
        unsafe fn from_tern(w: i64) -> Self {
            f64::from_bits(w as u64)
        }
    }
    // A Tern tuple is a block of words, one per part.
    macro_rules! tuples_in {
        ($(($($t:ident $i:tt),+))*) => {$(
            impl<$($t: FromTern),+> FromTern for ($($t,)+) {
                unsafe fn from_tern(w: i64) -> Self {
                    ($($t::from_tern(*(w as *const i64).add($i)),)+)
                }
            }
        )*};
    }
    tuples_in!((A 0, B 1) (A 0, B 1, C 2) (A 0, B 1, C 2, D 3));
    impl FromTern for &'static [u8] {
        unsafe fn from_tern(w: i64) -> Self {
            bytes(w)
        }
    }
    impl<T: FromTern> FromTern for Vec<T> {
        unsafe fn from_tern(w: i64) -> Self {
            let l = w as *const RList;
            (0..(*l).len as usize).map(|i| T::from_tern(*(*l).d.add(i))).collect()
        }
    }

    /// A `rust type` value is a leaked `Box`; Tern holds the pointer.
    pub unsafe fn handle<T>(w: i64) -> &'static mut T {
        &mut *(w as *mut T)
    }

    /// Two `&mut` to one value would be undefined behaviour in Rust.
    pub fn distinct(handles: &[i64]) {
        for (i, a) in handles.iter().enumerate() {
            if handles[..i].contains(a) {
                fault("the same Rust value was passed twice in one call");
            }
        }
    }

    pub struct Int;
    pub struct Bool;
    pub struct Text;
    pub struct Unit;
    pub struct Float;
    pub struct List<T>(PhantomData<T>);

    /// Rust result to Tern value of the type the marker `M` names.
    pub trait IntoTern<M> {
        fn into_tern(self) -> i64;
    }
    macro_rules! ints {
        ($($t:ty)*) => {$(
            impl IntoTern<Int> for $t {
                fn into_tern(self) -> i64 {
                    self as i64
                }
            }
        )*};
    }
    ints!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);
    impl IntoTern<Float> for f64 {
        fn into_tern(self) -> i64 {
            self.to_bits() as i64
        }
    }
    impl IntoTern<Float> for f32 {
        fn into_tern(self) -> i64 {
            (self as f64).to_bits() as i64
        }
    }
    extern "C" {
        fn tr_alloc(words: i64) -> i64;
    }
    // The marker for a tuple is the tuple of its parts' markers.
    macro_rules! tuples_out {
        ($(($n:expr; $($t:ident $m:ident $i:tt),+))*) => {$(
            impl<$($m, $t: IntoTern<$m>),+> IntoTern<($($m,)+)> for ($($t,)+) {
                fn into_tern(self) -> i64 {
                    unsafe {
                        let p = tr_alloc($n) as *mut i64;
                        $(*p.add($i) = self.$i.into_tern();)+
                        p as i64
                    }
                }
            }
        )*};
    }
    tuples_out!((2; A MA 0, B MB 1) (3; A MA 0, B MB 1, C MC 2) (4; A MA 0, B MB 1, C MC 2, D MD 3));
    impl IntoTern<Bool> for bool {
        fn into_tern(self) -> i64 {
            self as i64
        }
    }
    impl IntoTern<Unit> for () {
        fn into_tern(self) -> i64 {
            0
        }
    }
    impl IntoTern<Text> for String {
        fn into_tern(self) -> i64 {
            text(self.as_bytes())
        }
    }
    impl IntoTern<Text> for &str {
        fn into_tern(self) -> i64 {
            text(self.as_bytes())
        }
    }
    impl IntoTern<Text> for &String {
        fn into_tern(self) -> i64 {
            text(self.as_bytes())
        }
    }
    impl IntoTern<Text> for std::borrow::Cow<'_, str> {
        fn into_tern(self) -> i64 {
            text(self.as_bytes())
        }
    }
    impl IntoTern<Text> for std::borrow::Cow<'_, [u8]> {
        fn into_tern(self) -> i64 {
            text(&self)
        }
    }
    impl IntoTern<Text> for Vec<u8> {
        fn into_tern(self) -> i64 {
            text(&self)
        }
    }
    impl IntoTern<Text> for &[u8] {
        fn into_tern(self) -> i64 {
            text(self)
        }
    }
    impl IntoTern<Text> for char {
        fn into_tern(self) -> i64 {
            text(self.to_string().as_bytes())
        }
    }
    impl<M, T: IntoTern<M>> IntoTern<List<M>> for Vec<T> {
        fn into_tern(self) -> i64 {
            unsafe {
                let l = tr_list_new(self.len() as i64);
                for x in self {
                    tr_push(l, x.into_tern());
                }
                l
            }
        }
    }
    /// An `Err` stops the Tern program with the error as the fault message.
    impl<M, T: IntoTern<M>, E: Display> IntoTern<M> for Result<T, E> {
        fn into_tern(self) -> i64 {
            match self {
                Ok(v) => v.into_tern(),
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

    /// Runs a thunk, turning a panic into a Tern fault.
    pub fn guard<F: FnOnce() -> i64>(f: F) -> i64 {
        static QUIET: std::sync::Once = std::sync::Once::new();
        QUIET.call_once(|| std::panic::set_hook(Box::new(|_| {})));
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
