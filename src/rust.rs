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

const VERSION: &str = "glue-14";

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

/// Rust types that mirror the Caudle types named in `rust fn` signatures:
/// a struct for a struct, an enum for an enum, `Option`, `Result`, `Vec`,
/// and for a map a `Vec` of pairs in the map's order. A value of such a
/// type crosses by value: the generated code reads the runtime's blocks
/// into the Rust type and builds blocks from it (see rt.c for the layouts,
/// which are the plain ones whenever a program has Rust in it).
struct Mirror<'d> {
    db: &'d Db,
    /// Caudle type as written -> Rust name, for those made so far.
    made: std::collections::BTreeMap<String, String>,
    used: std::collections::BTreeSet<String>,
    out: String,
    derives: &'static str,
}

impl Mirror<'_> {
    fn is_handle(&self, n: &str) -> bool {
        matches!(self.db.names.get(n).map(|id| &self.db.defs[id].item.kind), Some(ItemKind::RustType(_)))
    }

    fn is_ref(&self, t: &Ty) -> bool {
        crate::check::is_ref(t, &|n| self.is_handle(n))
    }

    /// The fields of a struct, or the variants of an enum, of this type.
    fn shape(&self, t: &Ty) -> Option<Result<Vec<(String, Ty)>, Vec<(String, Vec<(String, Ty)>)>>> {
        let (n, args): (&String, &[Ty]) = match t {
            Ty::Struct(n) => (n, &[]),
            Ty::Of(n, args) => (n, args),
            _ => return None,
        };
        let chosen: Vec<Option<Ty>> = args.iter().cloned().map(Some).collect();
        let put = |ps: &[Param]| ps.iter().map(|p| (p.name.clone(), crate::check::subst(&p.ty, &chosen))).collect::<Vec<_>>();
        match &self.db.defs[self.db.names.get(n)?].item.kind {
            ItemKind::Struct(fields) => Some(Ok(put(fields))),
            ItemKind::Enum(variants) => Some(Err(variants.iter().map(|(v, ps)| (v.clone(), put(ps))).collect())),
            _ => None,
        }
    }

    /// Whether a value of this type can cross by value.
    fn can(&self, t: &Ty, seen: &mut Vec<String>) -> bool {
        match t {
            Ty::Int | Ty::Bool | Ty::Float | Ty::Text => true,
            Ty::List(t) | Ty::Opt(t) => self.can(t, seen),
            Ty::Result(t, e) => (**t == Ty::Unit || self.can(t, seen)) && self.can(e, seen),
            Ty::Tuple(ts) => ts.len() <= 4 && ts.iter().all(|t| self.can(t, seen)),
            Ty::Map(k, v) => self.can(k, seen) && self.can(v, seen),
            Ty::Struct(_) | Ty::Of(..) => {
                let key = t.to_string();
                if seen.contains(&key) {
                    return true;
                }
                seen.push(key);
                match self.shape(t) {
                    Some(Ok(fields)) => fields.iter().all(|f| self.can(&f.1, seen)),
                    Some(Err(variants)) => variants.iter().all(|v| v.1.iter().all(|f| self.can(&f.1, seen))),
                    None => false,
                }
            }
            _ => false,
        }
    }

    /// Whether this type crosses by value and is more than plain data (which
    /// has conversions of its own: a `text` argument is a `&str`).
    fn mirrors(&self, t: &Ty) -> bool {
        !crate::check::converts(t) && self.can(t, &mut Vec::new())
    }

    /// Whether a value of type `from` can hold one of the type written `to`.
    fn reaches(&self, from: &Ty, to: &str, seen: &mut Vec<String>) -> bool {
        match from {
            Ty::List(t) | Ty::Opt(t) => self.reaches(t, to, seen),
            Ty::Result(t, e) => self.reaches(t, to, seen) || self.reaches(e, to, seen),
            Ty::Tuple(ts) => ts.iter().any(|t| self.reaches(t, to, seen)),
            Ty::Map(k, v) => self.reaches(k, to, seen) || self.reaches(v, to, seen),
            Ty::Struct(_) | Ty::Of(..) => {
                let key = from.to_string();
                if key == to {
                    return true;
                }
                if seen.contains(&key) {
                    return false;
                }
                seen.push(key);
                match self.shape(from) {
                    Some(Ok(fields)) => fields.iter().any(|f| self.reaches(&f.1, to, seen)),
                    Some(Err(variants)) => variants.iter().any(|v| v.1.iter().any(|f| self.reaches(&f.1, to, seen))),
                    None => false,
                }
            }
            _ => false,
        }
    }

    /// The Rust type. Inside the definition of `owner`, a type that can hold
    /// an `owner` and is not already behind a `Vec` is boxed.
    fn ty(&mut self, t: &Ty, owner: Option<&str>, behind: bool) -> String {
        match t {
            Ty::Int => "i64".into(),
            Ty::Bool => "bool".into(),
            Ty::Float => "f64".into(),
            Ty::Text => "String".into(),
            Ty::Unit => "()".into(),
            Ty::List(t) => format!("Vec<{}>", self.ty(t, owner, true)),
            Ty::Opt(t) => format!("Option<{}>", self.ty(t, owner, behind)),
            Ty::Result(t, e) => format!("Result<{}, {}>", self.ty(t, owner, behind), self.ty(e, owner, behind)),
            Ty::Tuple(ts) => format!("({},)", ts.iter().map(|t| self.ty(t, owner, behind)).collect::<Vec<_>>().join(", ")),
            Ty::Map(k, v) => format!("Vec<({}, {})>", self.ty(k, owner, true), self.ty(v, owner, true)),
            _ => {
                let name = self.named(t);
                match owner {
                    Some(o) if !behind && self.reaches(t, o, &mut Vec::new()) => format!("Box<{name}>"),
                    _ => name,
                }
            }
        }
    }

    fn boxed(&self, t: &Ty, owner: Option<&str>, behind: bool) -> bool {
        matches!(t, Ty::Struct(_) | Ty::Of(..)) && !behind && owner.is_some_and(|o| self.reaches(t, o, &mut Vec::new()))
    }

    /// Rust that reads the word `w` as a value of this type.
    fn read(&mut self, t: &Ty, w: &str, owner: Option<&str>, behind: bool) -> String {
        match t {
            Ty::Int => w.to_string(),
            Ty::Bool => format!("({w} != 0)"),
            Ty::Float => format!("f64::from_bits({w} as u64)"),
            Ty::Text => format!("String::from_utf8_lossy(caudle::bytes({w})).into_owned()"),
            Ty::Unit => "()".into(),
            Ty::List(item) => {
                let one = self.read(item, "x", owner, true);
                format!("caudle::items({w}).iter().map(|&x| {one}).collect::<Vec<_>>()")
            }
            Ty::Opt(v) => {
                let one = self.read(v, "*p.add(1)", owner, behind);
                format!("{{ let p = {w} as *const i64; if *p == 0 {{ Some({one}) }} else {{ None }} }}")
            }
            Ty::Result(v, e) => {
                let (good, bad) = (self.read(v, "*p.add(1)", owner, behind), self.read(e, "*p.add(1)", owner, behind));
                format!("{{ let p = {w} as *const i64; if *p == 0 {{ Ok({good}) }} else {{ Err({bad}) }} }}")
            }
            Ty::Tuple(ts) => {
                let parts: Vec<String> = ts.iter().enumerate().map(|(i, t)| self.read(t, &format!("*p.add({i})"), owner, behind)).collect();
                format!("{{ let p = {w} as *const i64; ({},) }}", parts.join(", "))
            }
            Ty::Map(k, v) => {
                let (key, val) = (self.read(k, "k", owner, true), self.read(v, "v", owner, true));
                format!("caudle::entries({w}).into_iter().map(|(k, v)| ({key}, {val})).collect::<Vec<_>>()")
            }
            _ => {
                let name = self.named(t);
                if self.boxed(t, owner, behind) {
                    format!("Box::new(from_{name}({w}))")
                } else {
                    format!("from_{name}({w})")
                }
            }
        }
    }

    /// Rust that makes the value `v` of this type into a word that is its own.
    fn write(&mut self, t: &Ty, v: &str, owner: Option<&str>, behind: bool) -> String {
        match t {
            Ty::Int => v.to_string(),
            Ty::Bool => format!("({v} as i64)"),
            Ty::Float => format!("({v}.to_bits() as i64)"),
            Ty::Text => format!("caudle::text({v}.as_bytes())"),
            Ty::Unit => "0".into(),
            Ty::List(item) => {
                let one = self.write(item, "x", owner, true);
                format!("caudle::list({v}.into_iter().map(|x| {one}), {})", self.is_ref(item))
            }
            Ty::Opt(inner) => {
                let one = self.write(inner, "x", owner, behind);
                format!("match {v} {{ Some(x) => caudle::block(&[0, {one}], {}), None => caudle::block(&[1, 0], 0) }}", (self.is_ref(inner) as u64) << 1)
            }
            Ty::Result(good, bad) => {
                let (g, b) = (self.write(good, "x", owner, behind), self.write(bad, "x", owner, behind));
                format!("match {v} {{ Ok(x) => caudle::block(&[0, {g}], {}), Err(x) => caudle::block(&[1, {b}], {}) }}", (self.is_ref(good) as u64) << 1, (self.is_ref(bad) as u64) << 1)
            }
            Ty::Tuple(ts) => {
                let parts: Vec<String> = ts.iter().enumerate().map(|(i, t)| self.write(t, &format!("t.{i}"), owner, behind)).collect();
                let mask = ts.iter().enumerate().fold(0u64, |m, (i, t)| m | (self.is_ref(t) as u64) << i);
                format!("{{ let t = {v}; caudle::block(&[{}], {mask}) }}", parts.join(", "))
            }
            Ty::Map(k, val) => {
                let (key, value) = (self.write(k, "k", owner, true), self.write(val, "v", owner, true));
                format!("caudle::map({v}.into_iter().map(|(k, v)| ({key}, {value})), {}, {}, {})", crate::check::key_kind(k), self.is_ref(k), self.is_ref(val))
            }
            _ => {
                let name = self.named(t);
                if self.boxed(t, owner, behind) {
                    format!("into_{name}(*{v})")
                } else {
                    format!("into_{name}({v})")
                }
            }
        }
    }

    /// The Rust name of a struct or enum, defining it (and its conversions)
    /// the first time it is asked for.
    fn named(&mut self, t: &Ty) -> String {
        let key = t.to_string();
        if let Some(n) = self.made.get(&key) {
            return n.clone();
        }
        let leaf = match t {
            Ty::Struct(n) | Ty::Of(n, _) => leaf(n).to_string(),
            _ => unreachable!(),
        };
        // (A type with type parameters, or a name two scopes both have: the whole of it, spelt as a name.)
        let whole: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let name = if matches!(t, Ty::Of(..)) || self.used.contains(&leaf) { whole } else { leaf };
        self.used.insert(name.clone());
        self.made.insert(key.clone(), name.clone());
        let derives = self.derives;
        let mut def = String::new();
        match self.shape(t).unwrap() {
            Ok(fields) => {
                let tys: Vec<String> = fields.iter().map(|f| self.ty(&f.1, Some(&key), false)).collect();
                let reads: Vec<String> = fields.iter().enumerate().map(|(i, f)| format!("{}: {}", field(&f.0), self.read(&f.1, &format!("*p.add({i})"), Some(&key), false))).collect();
                let writes: Vec<String> = fields.iter().map(|f| self.write(&f.1, &format!("v.{}", field(&f.0)), Some(&key), false)).collect();
                let mask = fields.iter().enumerate().fold(0u64, |m, (i, f)| m | (self.is_ref(&f.1) as u64) << i);
                def.push_str(&format!("\n/// The Caudle struct `{key}`.\n#[derive({derives})]\npub struct {name} {{\n"));
                for (f, ty) in fields.iter().zip(&tys) {
                    def.push_str(&format!("    pub {}: {ty},\n", field(&f.0)));
                }
                def.push_str(&format!("}}\npub unsafe fn from_{name}(w: i64) -> {name} {{\n    let p = w as *const i64;\n    {name} {{ {} }}\n}}\npub unsafe fn into_{name}(v: {name}) -> i64 {{\n    caudle::block(&[{}], {mask})\n}}\n", reads.join(", "), writes.join(", ")));
            }
            Err(variants) => {
                def.push_str(&format!("\n/// The Caudle enum `{key}`.\n#[derive({derives})]\npub enum {name} {{\n"));
                let (mut reads, mut writes) = (String::new(), String::new());
                for (tag, (v, fields)) in variants.iter().enumerate() {
                    if fields.is_empty() {
                        def.push_str(&format!("    {v},\n"));
                        reads.push_str(&format!("        {tag} => {name}::{v},\n"));
                        writes.push_str(&format!("        {name}::{v} => caudle::block(&[{tag}, 0], 0),\n"));
                        continue;
                    }
                    let tys: Vec<String> = fields.iter().map(|f| self.ty(&f.1, Some(&key), false)).collect();
                    def.push_str(&format!("    {v} {{ {} }},\n", fields.iter().zip(&tys).map(|(f, ty)| format!("{}: {ty}", field(&f.0))).collect::<Vec<_>>().join(", ")));
                    let rs: Vec<String> = fields.iter().enumerate().map(|(i, f)| format!("{}: {}", field(&f.0), self.read(&f.1, &format!("*p.add({})", i + 1), Some(&key), false))).collect();
                    reads.push_str(&format!("        {tag} => {name}::{v} {{ {} }},\n", rs.join(", ")));
                    let ws: Vec<String> = fields.iter().map(|f| self.write(&f.1, &field(&f.0), Some(&key), false)).collect();
                    let mask = fields.iter().enumerate().fold(0u64, |m, (i, f)| m | (self.is_ref(&f.1) as u64) << (i + 1));
                    let names: Vec<String> = fields.iter().map(|f| field(&f.0)).collect();
                    writes.push_str(&format!("        {name}::{v} {{ {} }} => caudle::block(&[{tag}, {}], {mask}),\n", names.join(", "), ws.join(", ")));
                }
                def.push_str(&format!("}}\npub unsafe fn from_{name}(w: i64) -> {name} {{\n    let p = w as *const i64;\n    match *p {{\n{reads}        _ => caudle::fault(\"a value of `{key}` that is none of its variants reached Rust\"),\n    }}\n}}\npub unsafe fn into_{name}(v: {name}) -> i64 {{\n    match v {{\n{writes}    }}\n}}\n"));
            }
        }
        self.out.push_str(&def);
        name
    }
}

/// A Caudle field name as a Rust one (`type`, `match` and the like are raw).
fn field(n: &str) -> String {
    const WORDS: &[&str] = &["as", "async", "await", "box", "const", "crate", "dyn", "enum", "extern", "fn", "impl", "loop", "macro", "mod", "move", "pub", "ref", "static", "trait", "type", "unsafe", "use", "where", "yield", "abstract", "become", "do", "final", "override", "priv", "try", "typeof", "unsized", "virtual", "struct", "gen"];
    match n {
        "self" | "super" | "Self" => format!("{n}_"),
        n if WORDS.contains(&n) => format!("r#{n}"),
        n => n.to_string(),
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
    // The Rust types for the structs, enums and the like that signatures
    // name come first, so that a body's lines stay where they are counted.
    let has = |name: &str, with: &str| db.defs.values().any(|d| matches!(&d.item.kind, ItemKind::Crate(spec) if d.item.name == name && spec.contains(with)));
    let serde = has("serde", "derive");
    let mut m = Mirror {
        db,
        made: Default::default(),
        used: Default::default(),
        out: String::new(),
        derives: if serde { "Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize" } else { "Clone, Debug, PartialEq" },
    };
    for id in &fns {
        let ItemKind::RustFn { params, ret, .. } = &db.defs[id].item.kind else { unreachable!() };
        let mut tys: Vec<&Ty> = vec![ret];
        for p in params {
            match &p.ty {
                Ty::Fn(ps, r) => {
                    tys.extend(ps.iter());
                    tys.push(r);
                }
                t => tys.push(t),
            }
        }
        for t in tys {
            if m.mirrors(t) {
                m.ty(t, None, false);
            }
        }
    }
    lib.push_str(&m.out);
    if serde && has("serde_json", "") {
        lib.push_str(SHAPE);
    }
    for id in &fns {
        let d = &db.defs[id];
        let ItemKind::RustFn { params, ret, body, path } = &d.item.kind else { unreachable!() };
        let words: Vec<String> = (0..params.len()).map(|i| format!("a{i}: i64")).collect();
        lib.push_str(&format!("\n#[no_mangle]\npub unsafe extern \"C\" fn tn_f{id}({}) -> i64 {{\n    caudle::guard(move || {{\n        let _roots = caudle::roots(&[{}]);\n", words.join(", "), (0..params.len()).map(|i| format!("a{i}")).collect::<Vec<_>>().join(", ")));
        // What `==` on a `rust type` calls: a value is equal to itself, and
        // could not be lent to the body twice.
        if db.defs[id].item.name.ends_with("_eq") && params.len() == 2 && params[0].ty == params[1].ty && is_handle(&params[0].ty, db) && *ret == Ty::Bool {
            lib.push_str("        if a0 == a1 {\n            return 1;\n        }\n");
        }
        for (i, p) in params.iter().enumerate() {
            if let Ty::Fn(ps, r) = &p.ty {
                // A Caudle function arrives as a Rust closure that converts its
                // arguments, calls the function by id, and converts the result.
                let args: Vec<String> = ps.iter().enumerate().map(|(k, t)| format!("p{k}: {}", if m.mirrors(t) { m.ty(t, None, false) } else { callback_type(t, db) })).collect();
                let words: Vec<String> = ps
                    .iter()
                    .enumerate()
                    .map(|(k, t)| {
                        // What the function changes goes to it as it came:
                        // the address of the caller's value.
                        if matches!(t, Ty::Mut(_)) {
                            return format!("p{k}.0");
                        }
                        if m.mirrors(t) {
                            return format!("unsafe {{ {} }}", m.write(t, &format!("p{k}"), None, false));
                        }
                        let m = if crate::check::converts(t) { marker(t) } else { "caudle::Opaque".into() };
                        format!("caudle::IntoCaudle::<{m}>::into_caudle(p{k})")
                    })
                    .collect();
                // What was built for the call to read, and a result that was
                // read into a Rust value, are Rust's to free.
                let built: Vec<String> = ps.iter().enumerate().filter(|(_, t)| m.mirrors(t)).map(|(k, _)| format!(" caudle::free(ws[{k}]);")).collect();
                let call = format!("let ws = [{}]; let w = caudle::call(a{i}, &ws);{}", words.join(", "), built.concat());
                let (ret, body) = match &**r {
                    Ty::Unit => ("()".to_string(), format!("{{ {call} }}")),
                    t if m.mirrors(t) => (m.ty(t, None, false), format!("{{ {call} let out = unsafe {{ {} }}; caudle::free(w); out }}", m.read(t, "w", None, false))),
                    t => (callback_type(t, db), format!("{{ {call} unsafe {{ caudle::FromCaudle::from_caudle(w) }} }}")),
                };
                lib.push_str(&format!("        let {} = move |{}| -> {ret} {body};\n", p.name, args.join(", ")));
                continue;
            }
            if p.mutable {
                lib.push_str(&format!("        let {}: caudle::Mut = caudle::Mut(a{i});\n", p.name));
                continue;
            }
            if m.mirrors(&p.ty) {
                let (ty, read) = (m.ty(&p.ty, None, false), m.read(&p.ty, &format!("a{i}"), None, false));
                lib.push_str(&format!("        let {}: {ty} = unsafe {{ {read} }};\n", p.name));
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
            // A Caudle result is a Rust `Result`. Where its error is a text,
            // any error that can be displayed will do.
            Ty::Result(good, bad) if m.mirrors(ret) || ((**bad == Ty::Text || m.mirrors(bad)) && (**good == Ty::Unit || crate::check::converts(good) || is_handle(good, db))) => {
                // (A fallible constructor: `-> result[Regex]`.)
                let (gt, g) = match &**good {
                    Ty::Struct(n) if is_handle(good, db) => {
                        let path = rust_path(n, db);
                        (path.clone(), format!("caudle::IntoHandle::<{path}>::into_handle(x)"))
                    }
                    _ => (m.ty(good, None, false), m.write(good, "x", None, false)),
                };
                let b = if **bad == Ty::Text { "caudle::text(x.to_string().as_bytes())".to_string() } else { m.write(bad, "x", None, false) };
                let ty = if **bad == Ty::Text { format!("Result<{gt}, _>") } else { format!("Result<{gt}, {}>", m.ty(bad, None, false)) };
                format!("let out: {ty} = out;\n        unsafe {{ match out {{ Ok(x) => caudle::block(&[0, {g}], {}), Err(x) => caudle::block(&[1, {b}], 2) }} }}", (m.is_ref(good) as u64) << 1)
            }
            t if m.mirrors(t) => {
                let ty = m.ty(t, None, false);
                format!("let out: {ty} = caudle::Settle::<{ty}>::settle(out);\n        unsafe {{ {} }}", m.write(t, "out", None, false))
            }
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
/// With `serde` and `serde_json` among the crates: one shape to another.
const SHAPE: &str = r#"
/// A value of one type as a value of another of the same shape: a crate's
/// type as the Rust type of a Caudle struct, or the other way, through
/// serde. Say which type is wanted: `let c: Config = shape(theirs)?;`.
pub fn shape<A: serde::Serialize, B: serde::de::DeserializeOwned>(a: A) -> Result<B, String> {
    serde_json::to_value(a).and_then(serde_json::from_value).map_err(|e| e.to_string())
}
"#;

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
        fn tr_alloc(words: i64, mask: i64) -> i64;
        fn tr_map_new(kind: i64) -> i64;
        fn tr_map_set(map: i64, k: i64, v: i64) -> i64;
        fn tr_map_plain(map: i64) -> i64;
        fn tr_drop_if(w: i64, counted: i64) -> i64;
    }

    // For the generated conversions of structs, enums, options, results and
    // maps: reading the runtime's blocks, and making them.
    pub unsafe fn items(w: i64) -> &'static [i64] {
        let l = w as *const RList;
        std::slice::from_raw_parts((*l).d, (*l).len as usize)
    }
    /// A map's keys and values, in its order.
    pub unsafe fn entries(w: i64) -> Vec<(i64, i64)> {
        // (A map kept as changes over another is read as one whole map. An
        // entry is its key, its value, and a word whose lowest bit says it is there.)
        let m = tr_map_plain(w);
        let p = m as *const i64;
        let (used, e) = (*p.add(2) as usize, *p.add(4) as *const i64);
        let out = (0..used).filter(|i| *e.add(i * 3 + 2) & 1 != 0).map(|i| (*e.add(i * 3), *e.add(i * 3 + 1))).collect();
        tr_drop_if(m, 1);
        out
    }
    pub fn free(w: i64) {
        unsafe { tr_drop_if(w, 1) };
    }
    /// A block of these words; `mask` has a bit for each that is a reference.
    pub unsafe fn block(words: &[i64], mask: u64) -> i64 {
        let p = tr_alloc(words.len() as i64, mask as i64) as *mut i64;
        std::ptr::copy_nonoverlapping(words.as_ptr(), p, words.len());
        p as i64
    }
    pub unsafe fn list(items: impl Iterator<Item = i64>, refs: bool) -> i64 {
        let l = tr_list_new(0);
        if refs {
            tr_refs(l, 1);
        }
        for x in items {
            tr_push_own(l, x);
        }
        l
    }
    pub unsafe fn map(entries: impl Iterator<Item = (i64, i64)>, kind: i64, keys: bool, values: bool) -> i64 {
        let m = tr_map_new(kind);
        if values {
            tr_refs(m, 2);
        }
        for (k, v) in entries {
            // (The map takes references of its own.)
            tr_map_set(m, k, v);
            tr_drop_if(k, keys as i64);
            tr_drop_if(v, values as i64);
        }
        m
    }
    /// What a body gives where a struct or the like is wanted: the value,
    /// or a `Result` of it, whose `Err` is a fault.
    pub trait Settle<T> {
        fn settle(self) -> T;
    }
    impl<T> Settle<T> for T {
        fn settle(self) -> T {
            self
        }
    }
    impl<T, E: Display> Settle<T> for Result<T, E> {
        fn settle(self) -> T {
            match self {
                Ok(v) => v,
                Err(e) => fault(&e.to_string()),
            }
        }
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
