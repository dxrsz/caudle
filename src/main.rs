use tern::{cgen, check, db, interp, native, print, rust, syntax, wasm};

use db::Db;
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;
use syntax::*;

const USAGE: &str = "tern: a definition database with an interpreter and a compiler

usage: tern [--db DIR] COMMAND        (DIR defaults to $TERN_DB, then ./tern.db)

write
  put [FILE...]       add or replace definitions (reads stdin without FILE);
                      checked first, applied only if the whole database still checks
  rm NAME...          remove definitions nothing else uses
  mv OLD NEW          rename a definition and every reference to it

read
  ls [TEXT]           one-line signatures, optionally only names containing TEXT
  show NAME...|--all  the definition text, ready to edit and `put` back
                      (--stored prints the fully explicit form the database keeps)
  view NAME...|--all  a Python-like reading view (not accepted by `put`)
  deps NAME           the definitions whose interfaces NAME relies on
  users NAME          the definitions that rely on NAME's interface
  check               recheck everything from scratch
  reindex             rebuild the index from defs/ (after changing defs/ with git)

run
  run [--interp] [--no-warm] [--stats]
                      run `main`: compiled code where it is current, the
                      interpreter for anything edited since; then compile the
                      rest in the background (unless --no-warm).
                      --mix 0|1 interprets every other function, for testing
  warm                compile every function that is not current
  build -o FILE       optimised standalone executable
  build --wasm DIR NAME...
                      the named functions for the browser, for a wasm32 Rust
                      crate: compiled, and (for hot reload) interpreted
  bundle -o FILE NAME...
                      keep FILE holding the definitions of the named functions,
                      rewritten after every put, rm and mv; an interpreted page
                      loads it and picks up changes (--remove FILE; no
                      arguments lists them)
  status              how many functions have current compiled code
";

fn read_inputs(files: &[String]) -> R<String> {
    let mut text = String::new();
    if files.is_empty() {
        std::io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
    }
    for f in files {
        text.push_str(&std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?);
        text.push('\n');
    }
    Ok(text)
}

fn salt() -> String {
    format!("{}|{}", cgen::VERSION, db::hash(native::RUNTIME))
}

/// Records which compiled library is current and, per function id, the key
/// of the version it contains. A function runs compiled only when its key
/// still matches; otherwise it has been edited since and is interpreted.
struct Manifest {
    lib: PathBuf,
    keys: HashMap<usize, String>,
}

fn read_manifest(db: &Db) -> Option<Manifest> {
    let cache = db.dir.join("cache");
    let text = std::fs::read_to_string(cache.join("manifest")).ok()?;
    let mut lines = text.lines();
    let lib = cache.join(lines.next()?);
    if !lib.exists() {
        return None;
    }
    let keys = lines.filter_map(|l| l.split_once(' ')).filter_map(|(id, k)| Some((id.parse().ok()?, k.to_string()))).collect();
    Some(Manifest { lib, keys })
}

fn current_keys(db: &Db) -> Vec<(usize, String)> {
    let salt = salt();
    db.fn_ids().into_iter().map(|id| (id, db.key(id, &salt))).collect()
}

fn main_id(db: &Db) -> R<usize> {
    let d = db.get("main").map_err(|_| "there is no `fn main()` to run".to_string())?;
    match &d.item.kind {
        ItemKind::Fn(f) if f.params.is_empty() && f.ret == Ty::Unit => Ok(d.id),
        _ => Err("`main` must be `fn main()` with no parameters and no result".into()),
    }
}

/// Brings compiled code up to date: compiles the functions with no cached
/// object file, then links every function's object into one library.
fn warm(db: &mut Db, quiet: bool) -> R<()> {
    let start = Instant::now();
    let cache = db.dir.join("cache");
    // Loaded so the new library can be loaded here once it is linked.
    native::open(&native::ensure_runtime(&cache)?, true)?;
    let keys = current_keys(db);
    let stale: Vec<&(usize, String)> = keys.iter().filter(|(_, k)| !cache.join(format!("{k}.o")).exists()).collect();
    db.resolve(&stale.iter().map(|s| s.0).collect::<Vec<_>>())?;
    for (id, k) in &stale {
        let src = cache.join(format!("{k}.c"));
        std::fs::write(&src, cgen::dev_unit(db, *id)).map_err(|e| format!("{}: {e}", src.display()))?;
    }
    native::objects(&cache, &stale.iter().map(|s| s.1.clone()).collect::<Vec<_>>())?;
    let compiled = start.elapsed();
    let old = read_manifest(db);
    let fresh = old.as_ref().is_some_and(|m| m.keys.len() == keys.len() && keys.iter().all(|(id, k)| m.keys.get(id) == Some(k)));
    if !fresh && !keys.is_empty() {
        let all: Vec<String> = keys.iter().map(|k| k.1.clone()).collect();
        let name = format!("code-{}.lib", &db::hash(&all.join(" "))[..16]);
        native::link(&cache, &all, &cache.join(&name))?;
        let text: String = keys.iter().map(|(id, k)| format!("{id} {k}\n")).collect();
        let tmp = cache.join(format!("manifest.tmp{}", std::process::id()));
        std::fs::write(&tmp, format!("{name}\n{text}")).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, cache.join("manifest")).map_err(|e| e.to_string())?;
        if let Some(m) = old {
            if m.lib != cache.join(&name) {
                let _ = std::fs::remove_file(m.lib);
            }
        }
    }
    if !quiet {
        println!(
            "compiled {} function(s) in {} ms, {} already current; {} in {} ms",
            stale.len(),
            compiled.as_millis(),
            keys.len() - stale.len(),
            if fresh { "library already current" } else { "linked and loaded" },
            (start.elapsed() - compiled).as_millis()
        );
    }
    Ok(())
}


static mut PLACE: *const (PathBuf, Vec<String>) = std::ptr::null();

/// Called by the runtime when a program faults: prints the function and the
/// source line it was on. Lines are counted from the `fn` line, so they stay
/// right when the comment above a function changes.
unsafe extern "C" fn where_hook(at: i64) {
    let (dir, names) = &*PLACE;
    let (id, rel) = ((at >> 24) as usize, (at & 0xff_ffff) as usize);
    let Some(name) = names.get(id).filter(|n| !n.is_empty()) else { return };
    // Show the line as `tern show` prints it, not as it is stored.
    let text = std::fs::read_to_string(db::def_path(dir, id)).unwrap_or_default();
    let body = text.split_once('\n').map_or("", |p| p.1);
    let Some(mut item) = parse_items(body).ok().and_then(|mut v| v.pop()) else { return };
    // The file names other definitions by id; show their names.
    let by_id = |n: &str| ref_id(n).and_then(|id| names.get(id).cloned());
    db::map_names(&mut item, &by_id, false, None);
    let shown = print::short().item(&item);
    let line = item.doc.len() + rel;
    match shown.lines().nth(line) {
        Some(src) => eprintln!("  at {name}, line {} of `tern show {name}`: {}", line + 1, src.trim()),
        None => eprintln!("  at {name}"),
    }
}

fn run(db: &mut Db, interp_only: bool, stats: bool, warm_after: bool, mix: Option<usize>) -> R<()> {
    let start = Instant::now();
    let main = main_id(db)?;
    let rt_lib = native::open(&native::ensure_runtime(&db.dir.join("cache"))?, true)?;
    let slots = db.defs.keys().next_back().map_or(0, |m| m + 1);
    let mut native_fns: Vec<*mut c_void> = vec![std::ptr::null_mut(); slots];
    let mut interpreted = Vec::new();
    let manifest = if interp_only { None } else { read_manifest(db) };
    let code = match &manifest {
        Some(m) => Some(native::open(&m.lib, false)?),
        None => None,
    };
    for (id, key) in current_keys(db) {
        match (&manifest, code) {
            (Some(m), Some(code)) if mix != Some(id % 2) && m.keys.get(&id) == Some(&key) => {
                native_fns[id] = native::sym(code, &format!("tn_f{id}"))?;
            }
            _ => interpreted.push(id),
        }
    }
    // Rust functions are always native: their library is built when they
    // are written, so this is normally just a load.
    if let Some(glue) = rust::generate(db)? {
        rust::ensure(db, &glue)?;
        let lib = native::open(&rust::shared_path(db, &glue), false)?;
        for id in &glue.fns {
            native_fns[*id] = native::sym(lib, &format!("tn_f{id}"))?;
        }
    }
    db.resolve(&interpreted)?;
    if warm_after && !interp_only && !interpreted.is_empty() {
        if let Ok(exe) = std::env::current_exe() {
            use std::process::Stdio;
            let _ = std::process::Command::new(exe)
                .arg("--db")
                .arg(&db.dir)
                .args(["warm", "--quiet"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }
    let mut fns: Vec<Option<(&FnDef, u32)>> = vec![None; slots];
    for id in &interpreted {
        if let ItemKind::Fn(f) = &db.defs[id].item.kind {
            fns[*id] = Some((f, db.defs[id].item.line));
        }
    }
    let mut names = vec![String::new(); slots];
    for d in db.defs.values() {
        names[d.id] = d.item.name.clone();
    }
    let place = (db.dir.clone(), names);
    let mut rt = Vec::new();
    for (name, _) in check::RT {
        rt.push(native::sym(rt_lib, &format!("tr_{name}"))?);
    }
    let n_native = native_fns.iter().filter(|p| !p.is_null()).count();
    let at = native::sym(rt_lib, "tr_at")? as *mut i64;
    let (push, list_len, map_set) = (check::rt_id("push"), check::rt_id("list_len"), check::rt_id("map_set"));
    let sort_by = check::rt_id("sort_by");
    // Stop interpreted recursion 32 MB short of the end of the stack.
    let marker = 0u8;
    let stack_floor = if cfg!(target_os = "macos") { (&marker as *const u8 as usize).saturating_sub(480 << 20) } else { 0 };
    let fault = check::rt_id("fault");
    let machine =
        interp::Machine { fns, native: native_fns, rt, at, push, list_len, map_set, sort_by, fault, free: check::rt_id("free"), pin: check::rt_id("gc_pin"), literal: |_| {}, stack_floor, max_depth: 0, depth: std::cell::Cell::new(0) };
    unsafe {
        *(native::sym(rt_lib, "tr_slots")? as *mut *const *mut c_void) = machine.native.as_ptr();
        *(native::sym(rt_lib, "tr_host")? as *mut usize) = interp::host_call as *const () as usize;
        *(native::sym(rt_lib, "tr_where")? as *mut usize) = where_hook as *const () as usize;
        PLACE = &place;
        interp::MACHINE = std::mem::transmute::<*const interp::Machine<'_>, *const interp::Machine<'static>>(&machine);
    }
    let ready = start.elapsed();
    machine.call(main, &[]);
    native::flush_c_stdout();
    if stats {
        let names: Vec<&str> = interpreted.iter().map(|id| db.defs[id].item.name.as_str()).collect();
        let shown = if names.is_empty() || names.len() > 8 { String::new() } else { format!(" ({})", names.join(", ")) };
        eprintln!(
            "[tern] {n_native} compiled, {} interpreted{shown}; ready in {:.1} ms, ran in {:.1} ms",
            interpreted.len(),
            ready.as_secs_f64() * 1e3,
            (start.elapsed() - ready).as_secs_f64() * 1e3
        );
    }
    Ok(())
}

fn build(db: &mut Db, out: &Path) -> R<()> {
    let start = Instant::now();
    let main = main_id(db)?;
    let ids: Vec<usize> = db.defs.keys().copied().collect();
    db.resolve(&ids)?;
    let src = db.dir.join("cache").join("release.c");
    let (mut rust_fns, mut extra) = (Vec::new(), Vec::new());
    if let Some(glue) = rust::generate(db)? {
        rust::ensure(db, &glue)?;
        extra.push(rust::static_path(db, &glue).to_string_lossy().into_owned());
        extra.extend(rust::link_args(db, &glue));
        rust_fns = glue.fns;
    }
    let unit = cgen::release_unit(db, Some(main), native::RUNTIME, &rust_fns, None, false);
    std::fs::write(&src, unit).map_err(|e| format!("{}: {e}", src.display()))?;
    native::executable(&src, out, &extra)?;
    println!("built {} from {} definitions in {} ms", out.display(), ids.len(), start.elapsed().as_millis());
    Ok(())
}

fn select<'a>(db: &'a mut Db, args: &[String]) -> R<Vec<&'a db::Def>> {
    if args.is_empty() {
        return Err("give one or more names, or --all".into());
    }
    let mut ids: Vec<usize> = if args[0] == "--all" {
        db.defs.keys().copied().collect()
    } else {
        args.iter().map(|n| db.get(n).map(|d| d.id)).collect::<R<_>>()?
    };
    if args[0] == "--all" {
        ids.sort_by_key(|id| (matches!(db.defs[id].item.kind, ItemKind::Fn(_)), db.defs[id].item.name.clone()));
    }
    db.load(&ids)?;
    Ok(ids.iter().map(|id| &db.defs[id]).collect())
}

fn real_main() -> R<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut dir = PathBuf::from(std::env::var("TERN_DB").unwrap_or_else(|_| "tern.db".into()));
    if args.first().map(|s| s.as_str()) == Some("--db") {
        if args.len() < 2 {
            return Err("--db needs a directory".into());
        }
        dir = PathBuf::from(&args[1]);
        args.drain(..2);
    }
    let Some(cmd) = args.first().cloned() else {
        print!("{USAGE}");
        return Ok(());
    };
    let rest = &args[1..];
    if matches!(cmd.as_str(), "help" | "--help" | "-h") {
        print!("{USAGE}");
        return Ok(());
    }
    // Absolute, because Cargo and the C compiler are run from other folders.
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let dir = dir.canonicalize().map_err(|e| format!("{}: {e}", dir.display()))?;
    if cmd == "reindex" {
        // Rebuilding must work when the index is the thing that is damaged.
        let _ = std::fs::remove_file(dir.join("index"));
    }
    if cmd == "run" {
        if let Some(bad) = rest.iter().find(|a| !["--interp", "--no-warm", "--stats", "--mix", "0", "1"].contains(&a.as_str())) {
            return Err(format!("`run` does not take `{bad}`; it takes --interp, --no-warm, --stats and --mix 0|1"));
        }
    }
    let mut db = Db::open(&dir, matches!(cmd.as_str(), "put" | "rm" | "mv" | "reindex" | "bundle"))?;
    let mut result = command(&mut db, &cmd, rest);
    if result.is_ok() && matches!(cmd.as_str(), "put" | "rm" | "mv") {
        result = refresh_bundles(&mut db, false);
    }
    log(&dir, &args, result.as_ref().err().map_or("ok", |e| e.as_str()));
    result
}

/// Bundles are files of definitions that pages load at run time. Each is
/// registered with the functions it is for, and rewritten after every write
/// to the database, which is how an edit reaches a page that is already open.
fn bundles(db: &Db) -> Vec<(PathBuf, Vec<String>)> {
    let text = std::fs::read_to_string(db.dir.join("bundles")).unwrap_or_default();
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(file, names)| (PathBuf::from(file), names.split(' ').map(|n| n.to_string()).collect()))
        .collect()
}

fn refresh_bundles(db: &mut Db, announce: bool) -> R<()> {
    for (file, names) in bundles(db) {
        match wasm::bundle_text(db, &names) {
            Ok(text) => {
                if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
                    // Written whole, then moved into place, so a page never reads half of it.
                    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
                    let done = std::fs::write(&tmp, &text).and_then(|_| std::fs::rename(&tmp, &file));
                    match done {
                        Ok(()) => println!("bundle {} updated", file.display()),
                        Err(e) => println!("bundle {} not updated: {e}", file.display()),
                    }
                } else if announce {
                    println!("bundle {} is current", file.display());
                }
            }
            Err(e) => println!(
                "bundle {} NOT updated, so pages keep their old definitions: {e}\n  fix the definitions, or register it again with: tern bundle -o {} NAME...",
                file.display(),
                file.display()
            ),
        }
    }
    Ok(())
}

fn bundle_command(db: &mut Db, rest: &[String]) -> R<()> {
    let mut all = bundles(db);
    match rest.first().map(|s| s.as_str()) {
        None => {
            for (file, names) in &all {
                println!("{}: {}", file.display(), names.join(" "));
            }
            if all.is_empty() {
                println!("no bundles; make one with: tern bundle -o FILE NAME...");
            }
            return Ok(());
        }
        Some("-o") | Some("--remove") if rest.len() >= 2 => {
            let given = Path::new(&rest[1]);
            let parent = given.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            let file = parent.canonicalize().map_err(|e| format!("{}: {e}", parent.display()))?.join(given.file_name().ok_or("give a file name")?);
            all.retain(|(f, _)| *f != file);
            if rest[0] == "-o" {
                let names = rest[2..].to_vec();
                // Fails here, before anything is registered, if the functions cannot go to a page.
                wasm::bundle_text(db, &names)?;
                all.push((file, names));
            }
        }
        _ => return Err("usage: tern bundle -o FILE NAME...   |   tern bundle --remove FILE   |   tern bundle".into()),
    }
    let text: String = all.iter().map(|(f, n)| format!("{}\t{}\n", f.display(), n.join(" "))).collect();
    std::fs::write(db.dir.join("bundles"), text).map_err(|e| e.to_string())?;
    refresh_bundles(db, true)
}

fn command(db: &mut Db, cmd: &str, rest: &[String]) -> R<()> {
    let has = |flag: &str| rest.iter().any(|a| a == flag);
    match cmd {
        "put" => {
            let text = read_inputs(rest)?;
            for line in db.put(&text)? {
                println!("{line}");
            }
        }
        "rm" => {
            db.rm(rest)?;
            println!("removed {}", rest.join(", "));
        }
        "mv" => {
            let [old, new] = rest else { return Err("usage: tern mv OLD NEW".into()) };
            let n = db.mv(old, new)?;
            // A bundle that names the old function now means the new one.
            let all = bundles(db);
            if all.iter().any(|(_, names)| names.contains(old)) {
                let text: String = all
                    .iter()
                    .map(|(f, names)| {
                        let names: Vec<&str> = names.iter().map(|n| if n == old { new.as_str() } else { n.as_str() }).collect();
                        format!("{}\t{}\n", f.display(), names.join(" "))
                    })
                    .collect();
                std::fs::write(db.dir.join("bundles"), text).map_err(|e| e.to_string())?;
            }
            println!("renamed `{old}` to `{new}`; rewrote {n} stored definition, recompiled none");
        }
        "ls" => {
            let mut lines: Vec<String> = db
                .defs
                .values()
                .filter(|d| rest.first().map_or(true, |t| d.item.name.contains(t.as_str())))
                .map(|d| {
                    let note = if check::is_builtin(&d.item.name) && matches!(d.item.kind, ItemKind::Fn(_) | ItemKind::RustFn { .. }) {
                        format!("    // takes the place of the built-in `{0}`; `@{0}(...)` calls the built-in", d.item.name)
                    } else {
                        String::new()
                    };
                    print::stored().sig(&d.item) + &note
                })
                .collect();
            lines.sort();
            for l in lines {
                println!("{l}");
            }
        }
        "show" | "view" => {
            let stored = has("--stored");
            let names: Vec<String> = rest.iter().filter(|a| *a != "--stored").cloned().collect();
            let pr = match (cmd, stored) {
                ("view", _) => print::reading(),
                (_, true) => print::stored(),
                _ => print::short(),
            };
            let fns: std::collections::HashSet<String> = db.names.keys().cloned().collect();
            let user = |n: &str| fns.contains(n);
            let pr = print::Pr { user: &user, ..pr };
            let texts: Vec<String> = select(db, &names)?.iter().map(|d| pr.item(&d.item)).collect();
            print!("{}", texts.join("\n"));
        }
        "deps" | "users" => {
            let [name] = rest else { return Err(format!("usage: tern {cmd} NAME")) };
            db.get(name)?;
            let mut ids: Vec<usize> = if cmd == "users" {
                db.dependents(name)
            } else {
                db.get(name)?.deps.iter().filter_map(|n| db.names.get(n).copied()).collect()
            };
            ids.sort_by_key(|id| db.defs[id].item.name.clone());
            for id in ids {
                println!("{}", print::stored().sig(&db.defs[&id].item));
            }
        }
        "reindex" => {
            let n = db.rebuild_index()?;
            println!("rebuilt the index from {n} stored definitions");
        }
        "check" => {
            let ids: Vec<usize> = db.defs.keys().copied().collect();
            db.resolve(&ids)?;
            println!("ok: all {} definitions check", ids.len());
        }
        "status" => {
            let ids = db.fn_ids();
            let m = read_manifest(db);
            let current = current_keys(db).iter().filter(|(id, k)| m.as_ref().is_some_and(|m| m.keys.get(id) == Some(k))).count();
            println!("{} definitions, {} functions, {current} with current compiled code", db.defs.len(), ids.len());
        }
        "warm" => warm(db, has("--quiet"))?,
        "run" => {
            // --mix 0|1 (for testing): interpret every function with that id parity.
            let mix = rest.iter().position(|a| a == "--mix").and_then(|i| rest.get(i + 1)).and_then(|v| v.parse().ok());
            run(db, has("--interp"), has("--stats"), !has("--no-warm") && mix.is_none(), mix)?
        }
        "bundle" => bundle_command(db, rest)?,
        "build" if rest.first().map(|s| s.as_str()) == Some("--wasm") => {
            let Some(dir) = rest.get(1) else { return Err("usage: tern build --wasm DIR NAME...".into()) };
            println!("{}", wasm::build(db, Path::new(dir), &rest[2..])?);
        }
        "build" => {
            let [flag, out] = rest else { return Err("usage: tern build -o FILE".into()) };
            if flag != "-o" {
                return Err("usage: tern build -o FILE".into());
            }
            build(db, Path::new(out))?;
        }
        other => return Err(format!("unknown command `{other}`; run `tern help`")),
    }
    Ok(())
}

/// Appends one line per command to `<db>/log`: time, outcome, command. A
/// record of how the database was used; nothing reads it back.
fn log(dir: &Path, args: &[String], outcome: &str) {
    use std::io::Write;
    if args.iter().any(|a| a == "--quiet") {
        return;
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let first = outcome.lines().next().unwrap_or("");
    if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(dir.join("log")) {
        let _ = writeln!(f, "{secs}\t{}\t{first}", args.join(" "));
    }
}

fn main() {
    // Interpreted and compiled frames share one stack, so it needs room. On
    // macOS the program must also run on the first thread, where windows are
    // allowed; build.rs makes that thread's stack large. Elsewhere a big
    // thread is simpler.
    #[cfg(target_os = "macos")]
    let outcome: std::thread::Result<R<()>> = Ok(real_main());
    #[cfg(not(target_os = "macos"))]
    let outcome = std::thread::Builder::new().stack_size(1 << 30).spawn(real_main).expect("thread").join();
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
        Err(_) => std::process::exit(101),
    }
}
