use caudle::{cgen, check, db, features, interp, native, print, refactor, rust, syntax, tests, wasm};

use db::Db;
use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;
use syntax::*;

const USAGE: &str = "caudle: a definition database with an interpreter and a compiler

usage: caudle [--db DIR] COMMAND        (DIR defaults to $CAUDLE_DB, then ./caudle.db)

write
  put [FILE...]       add or replace definitions (reads stdin without FILE);
                      checked first, applied only if the whole database still checks
                      --rm NAME (repeatable) removes a definition in the same
                      write: for one the new code no longer uses
  rm NAME...          remove definitions nothing else uses (`SCOPE::` for all in a scope)
  mv OLD NEW          rename a definition and every reference to it; the new
                      name may be in another scope (--dry-run lists who uses it)
  mv NAME... SCOPE::  move definitions into a scope, keeping their names
  mv OLD:: NEW::      move a whole scope (`::` alone is the top level)
  add-param 'NAME: TYPE' FN... [--from TYPE.field] [--default EXPR] [--dry-run]
                      give the functions a new last parameter and make every
                      caller supply it: a caller given a TYPE passes its field,
                      one with a parameter of that name passes it on, and any
                      other gains the parameter too, and so on up through its
                      callers. `main` passes the default. One checked write.
  rm-param FN NAME [--dry-run]
                      take a parameter away from a function and its argument
                      away from every call; refused while the function uses it
  add-field STRUCT 'NAME: TYPE' [--default EXPR] [--dry-run]
                      give a struct a new last field, and set it to the
                      default everywhere one is made. One checked write.
  rm-field STRUCT NAME [--dry-run]
                      take a field away from a struct and its value away
                      from every place one is made; refused while anything
                      still reads the field
  replace OLD NEW [--in SCOPE] [--name PATTERN] [--dry-run]
                      replace the text OLD with NEW in every definition that
                      has it (as `show` prints them), as one checked write

read
  index [SCOPE] [--depth N] [--all]
                      the scopes as a tree with each definition's signature;
                      a large database shows its scopes only, to descend into
  find [--in SCOPE] [--name PATTERN] [--sig TEXT] [--text TEXT]
       [--uses NAME] [--reaches NAME] [--makes STRUCT]
                      definitions by name (`*` matches anything), by text in
                      the signature or the body, by what they use directly, or
                      by what they reach through any chain of uses
  ls [TEXT]           one-line signatures, optionally only names containing TEXT
  show NAME...|--all  the definition text, ready to edit and `put` back; a
                      scope's name shows everything in it
                      (--stored prints the fully explicit form the database keeps)
  view NAME...|--all  a Python-like reading view (not accepted by `put`)
  deps NAME           the definitions whose interfaces NAME relies on
  users NAME          the definitions that rely on NAME's interface
  check               recheck everything from scratch
  reindex             rebuild the index from defs/ (after changing defs/ with git)

run
  run [--interp] [--built] [--no-warm] [--stats] [--lines] [--limit SECONDS]
                      run `main`: compiled code where it is current, the
                      interpreter for anything edited since; then compile the
                      rest in the background (unless --no-warm).
                      --mix 0|1 interprets every other function, for testing
                      --lines lists, as it ends, the lines the most time
                      was spent on and those that made the most blocks
                      --limit N ends the program as a fault after N seconds
                      (a built program: CAUDLE_TIME_LIMIT=N ./prog)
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
  test --list         every test: pass, FAIL or pending
  test --uncovered [SCOPE]
                      the functions no passing test called when it last ran
  test [NAME|SCOPE...] [--all]
                      run the tests whose results could have changed since
                      they last ran (every write does this too, for up to a
                      few seconds); --all reruns every one
  status              how many functions have current compiled code
  watch [--port N]    a page on this machine that shows the database as it
                      changes: scopes, every definition in each rendering,
                      tests' standing, and the commands as they are run

help
  help rust           using Rust: rust fn, crates, Rust types, callbacks
  help browser        building for a WebAssembly page
  help perf           finding where time and memory go
  help refactor       add-param, add-field, replace across a program
  help reference      the long reference, with the edge cases
";

static PUT_TEXT: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The files `put` is given, and the names after each `--rm`.
fn put_files(rest: &[String]) -> R<(Vec<String>, Vec<String>)> {
    let (mut files, mut remove) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < rest.len() {
        if rest[i] == "--rm" {
            match rest.get(i + 1) {
                Some(n) => remove.push(n.clone()),
                None => return Err("`put --rm` takes the name of a definition to remove in the same write: `caudle put --rm old_helper new.cdl`".into()),
            }
            i += 2;
        } else {
            files.push(rest[i].clone());
            i += 1;
        }
    }
    Ok((files, remove))
}

fn read_inputs(files: &[String]) -> R<String> {
    let mut text = String::new();
    if files.is_empty() {
        std::io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
    }
    for f in files {
        text.push_str(&std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?);
        // A `scope` line in one file does not carry into the next.
        text.push_str(if files.len() > 1 { "\nscope\n" } else { "\n" });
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
    // One compile at a time. A background compile that finds another under
    // way leaves it to it: the next run will start one if still needed.
    let Some(_compiling) = db::compile_lock(&db.dir, !quiet)? else { return Ok(()) };
    // Loaded so the new library can be loaded here once it is linked.
    native::open(&native::ensure_runtime(&cache)?, true)?;
    let keys = current_keys(db);
    let stale: Vec<&(usize, String)> = keys.iter().filter(|(_, k)| !cache.join(format!("{k}.o")).exists()).collect();
    db.resolve(&stale.iter().map(|s| s.0).collect::<Vec<_>>())?;
    for (id, k) in &stale {
        let src = cache.join(format!("{k}.c"));
        // Written whole and then moved into place: a C compiler must never
        // be given half a file.
        let tmp = cache.join(format!("{k}.c.tmp{}", std::process::id()));
        std::fs::write(&tmp, cgen::dev_unit(db, *id)).and_then(|_| std::fs::rename(&tmp, &src)).map_err(|e| format!("{}: {e}", src.display()))?;
    }
    let stale_keys: Vec<String> = stale.iter().map(|s| s.1.clone()).collect();
    let stale = stale.len();
    // Everything from here is the C compiler's work on files named by what
    // they contain. Writers need not wait for it.
    db.unlock();
    native::objects(&cache, &stale_keys)?;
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
        // Old libraries go once they are an hour old: a program started a
        // moment ago may be about to load the one this replaces.
        for e in std::fs::read_dir(&cache).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let old_enough = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 3600);
            if n.starts_with("code-") && n.ends_with(".lib") && n != name && old_enough {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let _ = old;
    }
    if !quiet {
        println!(
            "compiled {} function(s) in {} ms, {} already current; {} in {} ms",
            stale,
            compiled.as_millis(),
            keys.len() - stale,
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
    // Show the line as `caudle show` prints it, not as it is stored.
    let text = std::fs::read_to_string(db::def_path(dir, id)).unwrap_or_default();
    let body = text.split_once('\n').map_or("", |p| p.1);
    let Some(mut item) = parse_items(body).ok().and_then(|mut v| v.pop()) else { return };
    // The file names other definitions by id; show their names.
    let by_id = |n: &str| ref_id(n).and_then(|id| names.get(id).cloned());
    db::map_names(&mut item, &by_id, false, None);
    // (With the names as `show` gives them, so that a line can be found
    // and replaced as it is printed here.)
    item.name = name.clone();
    let all: std::collections::HashSet<String> = names.iter().filter(|n| !n.is_empty()).cloned().collect();
    let item = db::relative(&all, &item);
    let shown = print::short().item(&item);
    let line = item.doc.len() + rel;
    match shown.lines().nth(line) {
        Some(src) => eprintln!("  at {name}, line {} of `caudle show {name}`: {}", line + 1, src.trim()),
        None => eprintln!("  at {name}"),
    }
}

/// What `run --lines` counted for each line: where, blocks made, timer ticks.
static mut LINES: Vec<(i64, i64, i64, i64)> = Vec::new();

unsafe extern "C" fn line_hook(at: i64, blocks: i64, ticks: i64, copied: i64) {
    (*(&raw mut LINES)).push((at, blocks, ticks, copied));
}

static mut LINES_DUMP: Option<unsafe extern "C" fn(unsafe extern "C" fn(i64, i64, i64, i64))> = None;

extern "C" fn lines_at_exit() {
    unsafe {
        let Some(dump) = (*(&raw mut LINES_DUMP)).take() else { return };
        native::flush_c_stdout();
        dump(line_hook);
        let (dir, names) = &*PLACE;
        report_lines(dir, names);
    }
}

/// The line a position is on, as `caudle show` prints it.
fn line_at(dir: &std::path::Path, names: &[String], at: i64) -> Option<(String, usize, String)> {
    let (id, rel) = ((at >> 24) as usize, (at & 0xff_ffff) as usize);
    let name = names.get(id).filter(|n| !n.is_empty())?;
    let text = std::fs::read_to_string(db::def_path(dir, id)).unwrap_or_default();
    let body = text.split_once('\n').map_or("", |p| p.1);
    let mut item = parse_items(body).ok().and_then(|mut v| v.pop())?;
    let by_id = |n: &str| ref_id(n).and_then(|id| names.get(id).cloned());
    db::map_names(&mut item, &by_id, false, None);
    // (With the names as `show` gives them, so that a line can be found
    // and replaced as it is printed here.)
    item.name = name.clone();
    let all: std::collections::HashSet<String> = names.iter().filter(|n| !n.is_empty()).cloned().collect();
    let item = db::relative(&all, &item);
    let shown = print::short().item(&item);
    let line = item.doc.len() + rel;
    Some((name.clone(), line + 1, shown.lines().nth(line).unwrap_or("").trim().to_string()))
}

/// The report of `run --lines`: the lines the most time was spent on, and
/// those that made the most blocks.
fn report_lines(dir: &std::path::Path, names: &[String]) {
    let counts = unsafe { std::mem::take(&mut *(&raw mut LINES)) };
    let (blocks, ticks, copied): (i64, i64, i64) = counts.iter().fold((0, 0, 0), |a, c| (a.0 + c.1, a.1 + c.2, a.2 + c.3));
    let show = |title: String, key: &dyn Fn(&(i64, i64, i64, i64)) -> i64, total: i64| {
        let mut top: Vec<&(i64, i64, i64, i64)> = counts.iter().filter(|c| key(c) > 0).collect();
        top.sort_by_key(|c| (-key(c), c.0));
        eprintln!("{title}");
        for c in top.iter().take(12) {
            let share = 100.0 * key(c) as f64 / total.max(1) as f64;
            match line_at(dir, names, c.0) {
                Some((name, line, src)) => eprintln!("  {share:5.1}%  {:>10}  {name}, line {line}: {}", key(c), src.chars().take(90).collect::<String>()),
                None => eprintln!("  {share:5.1}%  {:>10}  (the standard library)", key(c)),
            }
        }
    };
    eprintln!("[lines] where the program was, {ticks} times looked at 1 ms apart (a line is charged for the built-ins it calls and for what it frees):");
    show("  time:".into(), &|c| c.2, ticks);
    show(format!("  blocks made ({blocks} in all):"), &|c| c.1, blocks);
    // Worth a section only when it is a real share of the work: a program
    // makes many small copies in the ordinary way.
    if copied >= 100_000 {
        show(format!("  items copied because a value about to be changed was held somewhere else too ({copied} in all):"), &|c| c.3, copied);
    }
}

fn run(db: &mut Db, interp_only: bool, stats: bool, warm_after: bool, mix: Option<usize>, lines: bool) -> R<()> {
    let start = Instant::now();
    let main = main_id(db)?;
    let rt_lib = native::open(&native::ensure_runtime(&db.dir.join("cache"))?, true)?;
    let slots = db.defs.keys().next_back().map_or(0, |m| m + 1);
    let mut native_fns: Vec<*mut c_void> = vec![std::ptr::null_mut(); slots];
    let mut interpreted = Vec::new();
    let manifest = if interp_only { None } else { read_manifest(db) };
    // Compiled code that cannot be loaded is never a reason to fail: the
    // function is interpreted instead.
    let code = manifest.as_ref().and_then(|m| native::open(&m.lib, false).ok());
    for (id, key) in current_keys(db) {
        let compiled = match (&manifest, code) {
            (Some(m), Some(code)) if mix != Some(id % 2) && m.keys.get(&id) == Some(&key) => native::sym(code, &format!("tn_f{id}")).ok(),
            _ => None,
        };
        match compiled {
            Some(f) => native_fns[id] = f,
            None => interpreted.push(id),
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
        interp::Machine { fns, native: native_fns, rt, at, push, list_len, map_set, sort_by, fault, retain: check::rt_id("retain"), handles: handles(db), shapes: interp::shapes(db), muts: mut_params(db), cur: Default::default(), frame: std::cell::Cell::new(std::ptr::null()), slot_refs: Default::default(), fn_values: Default::default(), cur_id: Default::default(), cur_tag: Default::default(), lifted: Default::default(), closure: check::rt_id("closure"), ctx: check::rt_id("ctx_push"), literal: |_| {}, stack_floor: std::cell::Cell::new(stack_floor), max_depth: 0, depth: std::cell::Cell::new(0), bail: std::cell::Cell::new(false), tables: Default::default(), early: Default::default(), bail_value: std::cell::Cell::new(0), bail_jump: std::cell::Cell::new(0) };
    unsafe {
        *(native::sym(rt_lib, "tr_slots")? as *mut *const *mut c_void) = machine.native.as_ptr();
        *(native::sym(rt_lib, "tr_host")? as *mut usize) = interp::host_call as *const () as usize;
        *(native::sym(rt_lib, "tr_where")? as *mut usize) = where_hook as *const () as usize;
        *(native::sym(rt_lib, "tr_turn_host")? as *mut usize) = interp::turn_host as *const () as usize;
        PLACE = &place;
        interp::MACHINE = std::mem::transmute::<*const interp::Machine<'_>, *const interp::Machine<'static>>(&machine);
    }
    let ready = start.elapsed();
    // Everything the program needs has been read. Writers need not wait
    // for it to finish.
    db.unlock();
    if lines {
        let start: unsafe extern "C" fn() = unsafe { std::mem::transmute(native::sym(rt_lib, "tr_lines_start")?) };
        unsafe { start() };
    }
    if lines {
        // (Reported however the program ends: by returning, `exit` or a fault.)
        unsafe {
            LINES_DUMP = Some(std::mem::transmute::<_, unsafe extern "C" fn(unsafe extern "C" fn(i64, i64, i64, i64))>(native::sym(rt_lib, "tr_lines_dump")?));
            *(native::sym(rt_lib, "tr_ending")? as *mut extern "C" fn()) = lines_at_exit;
        }
    }
    machine.call(main, &[]);
    native::flush_c_stdout();
    if lines {
        lines_at_exit();
    }
    if stats {
        let names: Vec<&str> = interpreted.iter().map(|id| db.defs[id].item.name.as_str()).collect();
        let shown = if names.is_empty() || names.len() > 8 { String::new() } else { format!(" ({})", names.join(", ")) };
        eprintln!(
            "[caudle] {n_native} compiled, {} interpreted{shown}; ready in {:.1} ms, ran in {:.1} ms",
            interpreted.len(),
            ready.as_secs_f64() * 1e3,
            (start.elapsed() - ready).as_secs_f64() * 1e3
        );
    }
    Ok(())
}

extern "C" {
    fn fork() -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn dup2(from: i32, to: i32) -> i32;
    fn close(fd: i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, n: usize) -> isize;
    fn write(fd: i32, buf: *const c_void, n: usize) -> isize;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(code: i32) -> !;
    fn alarm(seconds: u32) -> u32;
}

unsafe fn read_all(fd: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = read(fd, buf.as_mut_ptr() as *mut c_void, buf.len());
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    close(fd);
    out
}

/// How long one test may run.
const TEST_SECONDS: u32 = 20;

/// Runs tests, each in a process of its own so that a fault, a failed
/// `expect` or a loop that never ends stops that test and nothing else. They
/// are interpreted, which is what lets the definitions each one calls be
/// recorded. `budget` stops starting new tests once that long has passed.
/// Returns, per test run: whether it passed, the time, what it printed, and
/// the definitions it called.
fn run_tests(db: &mut Db, which: &[usize], budget: Option<std::time::Duration>) -> R<Vec<(usize, bool, u64, String, Vec<usize>)>> {
    let rt_lib = native::open(&native::ensure_runtime(&db.dir.join("cache"))?, true)?;
    let slots = db.defs.keys().next_back().map_or(0, |m| m + 1);
    let mut native_fns: Vec<*mut c_void> = vec![std::ptr::null_mut(); slots];
    if let Some(glue) = rust::generate(db)? {
        rust::ensure(db, &glue)?;
        let lib = native::open(&rust::shared_path(db, &glue), false)?;
        for id in &glue.fns {
            native_fns[*id] = native::sym(lib, &format!("tn_f{id}"))?;
        }
    }
    let mut reach = std::collections::BTreeSet::new();
    for t in which {
        reach.extend(tests::closure(db, *t));
    }
    let code: Vec<usize> = reach.iter().copied().filter(|id| matches!(db.defs[id].item.kind, ItemKind::Fn(_) | ItemKind::Test(_))).collect();
    db.resolve(&code)?;
    let mut fns: Vec<Option<(&FnDef, u32)>> = vec![None; slots];
    for id in &code {
        if let ItemKind::Fn(f) | ItemKind::Test(f) = &db.defs[id].item.kind {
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
    let at = native::sym(rt_lib, "tr_at")? as *mut i64;
    let marker = 0u8;
    let stack_floor = if cfg!(target_os = "macos") { (&marker as *const u8 as usize).saturating_sub(480 << 20) } else { 0 };
    let machine = interp::Machine {
        fns,
        native: native_fns,
        rt,
        at,
        push: check::rt_id("push"),
        list_len: check::rt_id("list_len"),
        map_set: check::rt_id("map_set"),
        sort_by: check::rt_id("sort_by"),
        fault: check::rt_id("fault"),
        retain: check::rt_id("retain"),
        handles: handles(db), shapes: interp::shapes(db),
        muts: mut_params(db),
        cur: Default::default(), frame: std::cell::Cell::new(std::ptr::null()),
        slot_refs: Default::default(), fn_values: Default::default(), cur_id: Default::default(), cur_tag: Default::default(), lifted: Default::default(), closure: check::rt_id("closure"),
        ctx: check::rt_id("ctx_push"),
        literal: |_| {},
        stack_floor: std::cell::Cell::new(stack_floor),
        max_depth: 0,
        depth: std::cell::Cell::new(0),
        bail: std::cell::Cell::new(false),
        tables: Default::default(), early: Default::default(),
        bail_value: std::cell::Cell::new(0), bail_jump: std::cell::Cell::new(0),
    };
    let mut cover = vec![0u8; slots];
    let mut out = Vec::new();
    let printed_path = db.dir.join("cache").join(format!("test-output-{}", std::process::id()));
    // Getting ready (the first time, building the runtime) is not the tests' time.
    let start = Instant::now();
    unsafe {
        *(native::sym(rt_lib, "tr_slots")? as *mut *const *mut c_void) = machine.native.as_ptr();
        *(native::sym(rt_lib, "tr_host")? as *mut usize) = interp::host_call as *const () as usize;
        *(native::sym(rt_lib, "tr_where")? as *mut usize) = where_hook as *const () as usize;
        *(native::sym(rt_lib, "tr_turn_host")? as *mut usize) = interp::turn_host as *const () as usize;
        PLACE = &place;
        interp::MACHINE = std::mem::transmute::<*const interp::Machine<'_>, *const interp::Machine<'static>>(&machine);
        for t in which {
            if budget.is_some_and(|b| start.elapsed() > b) {
                break;
            }
            let began = Instant::now();
            let (mut text, mut seen) = ([0i32; 2], [0i32; 2]);
            if pipe(text.as_mut_ptr()) != 0 || pipe(seen.as_mut_ptr()) != 0 {
                return Err("cannot run tests: no pipes".into());
            }
            native::flush_c_stdout();
            // Made here, empty, and handed to the test as its standard output.
            // (Readable too: `printed()` reads back what the test has printed.)
            let printed_file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&printed_path).ok();
            let pid = fork();
            if pid < 0 {
                return Err("cannot run tests: fork failed".into());
            }
            if pid == 0 {
                // The test. What it prints, and any fault, go to the parent.
                // What the test prints is kept apart from why it failed.
                close(text[0]);
                close(seen[0]);
                if let Some(file) = &printed_file {
                    dup2(std::os::fd::AsRawFd::as_raw_fd(file), 1);
                }
                dup2(text[1], 2);
                close(text[1]);
                close(0);
                // During a write, a test gets what is left of the few seconds
                // the write allows; `caudle test` gives each its full time.
                // During a write no single test may take more than a second:
                // one that loops must not use up the time the rest need.
                let left = if budget.is_some() { 1 } else { TEST_SECONDS };
                alarm(left);
                interp::COVER = cover.as_mut_ptr();
                interp::COVER_LEN = cover.len();
                let ended = machine.call(*t, &[]);
                native::flush_c_stdout();
                if ended != 0 {
                    // A `?` in the test met an error and returned it: a
                    // result that is an error is a tag and then its message.
                    let message = *(ended as *const i64).add(1) as *const i64;
                    let bytes = std::slice::from_raw_parts((message as *const u8).add(8), *message as usize);
                    eprintln!("fault: `?` met an error: {}", String::from_utf8_lossy(bytes));
                    _exit(2);
                }
                close(1);
                close(2);
                write(seen[1], cover.as_ptr() as *const c_void, cover.len());
                _exit(0);
            }
            close(text[1]);
            close(seen[1]);
            let printed = String::from_utf8_lossy(&read_all(text[0])).into_owned();
            let called = read_all(seen[0]);
            let mut status = 0i32;
            waitpid(pid, &mut status, 0);
            // (One that ended by itself said which definitions it ran; one
            // that called `exit` did not reach its end.)
            let quit = status == 0 && called.is_empty();
            let pass = status == 0 && !quit;
            let mut msg = printed.trim_end().to_string();
            if quit {
                msg = format!("{msg}\nthe test called `exit` before its end, so what follows was not checked").trim().to_string();
            }
            if status & 0x7f == 14 {
                if budget.is_some() {
                    // Out of time for now, not failed: left pending, and
                    // marked so that later writes do not spend their time
                    // on it again.
                    out.push((*t, false, began.elapsed().as_millis() as u64, tests::SLOW.to_string(), Vec::new()));
                    continue;
                }
                msg = format!("{msg}\nran for more than {TEST_SECONDS} seconds and was stopped").trim().to_string();
            } else if !pass && msg.is_empty() && status & 0x7f == 0 {
                msg = format!("the test called `exit({})` before its end, so what follows was not checked", (status >> 8) & 0xff);
            } else if !pass && msg.is_empty() {
                msg = "stopped without saying why".into();
            }
            if !pass {
                // The last of what it printed, after the reason.
                let said = std::fs::read(&printed_path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                let lines: Vec<&str> = said.lines().collect();
                if !lines.is_empty() {
                    let from = lines.len().saturating_sub(5);
                    msg.push_str(&format!("\nprinted before failing{}:", if from > 0 { " (last 5 lines)" } else { "" }));
                    for l in &lines[from..] {
                        msg.push_str(&format!("\n  {}", clip(l)));
                    }
                }
            }
            let executed = if pass { called.iter().enumerate().filter(|(_, b)| **b != 0).map(|(i, _)| i).collect() } else { Vec::new() };
            out.push((*t, pass, began.elapsed().as_millis() as u64, msg, executed));
        }
        interp::MACHINE = std::ptr::null();
    }
    let _ = std::fs::remove_file(&printed_path);
    Ok(out)
}

/// Brings test results up to date and reports. Reruns only tests whose
/// result could have changed; with `all`, every one. Returns whether any
/// test is failing.
fn test_report(db: &mut Db, only: &[String], all: bool, budget: Option<std::time::Duration>, quiet_if_none: bool) -> R<bool> {
    let mut ids: Vec<usize> = db.defs.values().filter(|d| matches!(d.item.kind, ItemKind::Test(_))).map(|d| d.id).collect();
    if !only.is_empty() {
        // A test by name, or every test in a scope (or under a name).
        ids.retain(|id| {
            let name = &db.defs[id].item.name;
            only.iter().any(|a| a == name || syntax::within(name, a.trim_end_matches("::")))
        });
    }
    if ids.is_empty() {
        if !quiet_if_none {
            println!("no tests{}; a test is written `test name {{ expect ... }}`", if only.is_empty() { "" } else { " there" });
        }
        return Ok(false);
    }
    let mut recs = tests::load(&db.dir);
    recs.retain(|id, _| db.defs.get(id).is_some_and(|d| matches!(d.item.kind, ItemKind::Test(_))));
    let mut stale = Vec::new();
    // Tests that ran out of time during an earlier write and have not been
    // changed since: left for `caudle test`, not tried again on every write.
    let mut slow = Vec::new();
    // Tests whose result changed without running: the code went back to
    // something they had already been run against.
    let mut restored = Vec::new();
    for id in &ids {
        let before = recs.get(id).and_then(|rs| rs.first()).map(|r| (r.key.clone(), r.pass));
        let known = recs.get_mut(id).is_some_and(|rs| tests::settle(db, *id, rs));
        if known && !all {
            let now = &recs[id][0];
            if before.as_ref().is_some_and(|(k, pass)| *k != now.key && *pass != now.pass) && now.msg != tests::SLOW {
                restored.push((*id, now.pass));
            }
        }
        let is_slow = known && recs[id][0].msg == tests::SLOW;
        if is_slow && budget.is_some() && !all {
            slow.push(*id);
        } else if all || !known || is_slow {
            stale.push(*id);
        }
    }
    db.forget();
    let ran = if stale.is_empty() { Vec::new() } else { run_tests(db, &stale, budget)? };
    for (id, pass, ms, msg, executed) in &ran {
        let rec = tests::Rec { key: String::new(), pass: *pass, ms: *ms, executed: executed.clone(), msg: msg.clone() };
        let key = tests::key(db, &tests::basis(db, *id, Some(&rec))).unwrap_or_default();
        let kept = recs.entry(*id).or_default();
        kept.retain(|r| r.key != key);
        kept.insert(0, tests::Rec { key, ..rec });
        kept.truncate(tests::KEPT);
    }
    tests::save(&db.dir, &recs);
    // One that ran out of time is recorded as such, and counts as pending.
    let ran: Vec<_> = ran.into_iter().filter(|r| r.3 != tests::SLOW).collect();
    let ran_ids: Vec<usize> = ran.iter().map(|r| r.0).collect();
    let pending = stale.len() - ran.len() + slow.len();
    let before = stale.len();
    let stale: Vec<usize> = stale.into_iter().filter(|id| !recs.get(id).is_some_and(|r| r[0].msg == tests::SLOW)).collect();
    let newly_slow = before - stale.len();
    let passed = ran.iter().filter(|r| r.1).count();
    let failing: Vec<usize> = ids.iter().copied().filter(|id| !stale.contains(id) || ran_ids.contains(id)).filter(|id| recs.get(id).is_some_and(|r| !r[0].pass && r[0].msg != tests::SLOW)).collect();
    let unaffected = ids.len() - stale.len() - slow.len() - newly_slow;
    let old_failures = failing.iter().filter(|id| !ran_ids.contains(id)).count();
    let mut line = format!("tests: {unaffected} unaffected");
    if old_failures > 0 {
        line.push_str(&format!(" ({old_failures} of them failing as before)"));
    }
    if !ran.is_empty() {
        let ms: u64 = ran.iter().map(|r| r.2).sum();
        line.push_str(&format!(", {} rerun in {ms} ms: {passed} pass", ran.len()));
        if ran.len() > passed {
            line.push_str(&format!(", {} FAIL", ran.len() - passed));
        }
    }
    if pending > 0 {
        line.push_str(&format!(", {pending} pending (run `caudle test` to finish them)"));
    }
    println!("{line}");
    for (id, pass) in &restored {
        println!("  {} is {} again: the code is back to what it was last run against", db.defs[id].item.name, if *pass { "passing" } else { "failing" });
    }
    // Which were rerun, so that the selection can be seen to be right.
    if !ran.is_empty() {
        let mut names: Vec<&str> = ran_ids.iter().map(|id| db.defs[id].item.name.as_str()).collect();
        names.sort();
        let more = if names.len() > 8 { format!(", and {} more", names.len() - 8) } else { String::new() };
        println!("  reran: {}{more}", names[..names.len().min(8)].join(", "));
    }
    for id in &failing {
        let r = &recs[id][0];
        let again = if ran_ids.contains(id) { "FAIL" } else { "still failing" };
        let mut lines = r.msg.lines();
        println!("  {again} {}: {}", db.defs[id].item.name, lines.next().unwrap_or("").trim_start_matches("fault: "));
        for l in lines.take(12) {
            println!("    {}", l.trim_end());
        }
    }
    Ok(!failing.is_empty())
}

/// `caudle run --lines`: the program built as `caudle build` builds it, but
/// keeping its position, and run; then where it was and what it made.
fn run_lines(db: &mut Db, given: &[String]) -> R<()> {
    let main = main_id(db)?;
    let cache = db.dir.join("cache");
    let (prog, counts) = (cache.join("lines-prog"), cache.join("lines.out"));
    cgen::MARKS.store(true, std::sync::atomic::Ordering::Relaxed);
    let made = build_at(db, &prog, main);
    cgen::MARKS.store(false, std::sync::atomic::Ordering::Relaxed);
    made?;
    let size = db.names.values().copied().max().map_or(0, |m| m + 1);
    let mut names = vec![String::new(); size];
    for (n, id) in &db.names {
        names[*id] = n.clone();
    }
    let dir = db.dir.clone();
    db.unlock();
    let _ = std::fs::remove_file(&counts);
    let status = std::process::Command::new(&prog).args(given).env("CAUDLE_LINES_OUT", &counts).status().map_err(|e| format!("{}: {e}", prog.display()))?;
    let text = std::fs::read_to_string(&counts).unwrap_or_default();
    for l in text.lines() {
        let v: Vec<i64> = l.split(' ').filter_map(|x| x.parse().ok()).collect();
        if let [at, blocks, ticks, copied] = v[..] {
            unsafe { (*(&raw mut LINES)).push((at, blocks, ticks, copied)) };
        }
    }
    report_lines(&dir, &names);
    match status.code() {
        Some(0) => Ok(()),
        Some(c) => std::process::exit(c),
        None => Err("the program was stopped by a signal".into()),
    }
}

fn build(db: &mut Db, out: &Path) -> R<()> {
    let start = Instant::now();
    let main = main_id(db)?;
    let built = build_at(db, out, main)?;
    println!("built {} from {built} definitions in {} ms", out.display(), start.elapsed().as_millis());
    Ok(())
}

fn build_at(db: &mut Db, out: &Path, main: usize) -> R<usize> {
    // Only what `main` can reach is built.
    let reached = tests::closure(db, main);
    let ids: Vec<usize> = reached.iter().copied().filter(|id| db.defs.contains_key(id)).collect();
    db.resolve(&ids)?;
    let src = db.dir.join("cache").join("release.c");
    let (mut rust_fns, mut extra) = (Vec::new(), Vec::new());
    if let Some(glue) = rust::generate(db)? {
        rust::ensure(db, &glue)?;
        extra.push(rust::static_path(db, &glue).to_string_lossy().into_owned());
        extra.extend(rust::link_args(db, &glue));
        rust_fns = glue.fns;
    }
    let unit = cgen::release_unit(db, Some(main), native::RUNTIME, &rust_fns, Some(&reached), false);
    std::fs::write(&src, unit).map_err(|e| format!("{}: {e}", src.display()))?;
    native::executable(&src, out, &extra)?;
    Ok(ids.iter().filter(|id| !matches!(db.defs[id].item.kind, ItemKind::Test(_))).count())
}

fn select<'a>(db: &'a mut Db, args: &[String]) -> R<Vec<&'a db::Def>> {
    if args.is_empty() {
        return Err("give one or more names, or --all".into());
    }
    // `--all` is the program: the standard library is shown by naming it (`std::`).
    let mut ids: Vec<usize> = if args[0] == "--all" {
        db.defs.iter().filter(|(_, d)| !caudle::stdlib::is_std(&d.item.name)).map(|(id, _)| *id).collect()
    } else {
        let mut ids = Vec::new();
        for n in expand(db, args)? {
            let id = db.get(&n)?.id;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    };
    if args[0] == "--all" {
        // Scope by scope, and within one, types before functions.
        ids.sort_by_key(|id| {
            let d = &db.defs[id];
            (syntax::scope_of(&d.item.name).to_string(), matches!(d.item.kind, ItemKind::Fn(_)), d.item.name.clone())
        });
    }
    db.load(&ids)?;
    Ok(ids.iter().map(|id| &db.defs[id]).collect())
}

/// Names as given on the command line, with each scope replaced by the
/// definitions in it. `money::` is always a scope; `money` is one when no
/// definition has that name.
fn expand(db: &Db, args: &[String]) -> R<Vec<String>> {
    let mut out = Vec::new();
    for a in args {
        let scope = a.strip_suffix("::");
        if scope.is_none() && db.names.contains_key(a) {
            out.push(a.clone());
            continue;
        }
        let inside = db.in_scope(scope.unwrap_or(a));
        if inside.is_empty() || a.is_empty() {
            return Err(match scope {
                Some(s) => format!("no scope named `{s}`"),
                None => format!("no definition or scope named `{a}`"),
            });
        }
        out.extend(inside);
    }
    Ok(out)
}

/// `caudle index`: the scopes as a tree, each definition as its signature.
fn index(db: &mut Db, rest: &[String]) -> R<()> {
    let all = rest.iter().any(|a| a == "--all");
    let depth: Option<usize> = match rest.iter().position(|a| a == "--depth") {
        Some(i) => Some(rest.get(i + 1).and_then(|v| v.parse().ok()).ok_or("usage: caudle index [SCOPE] [--depth N] [--all]")?),
        None => None,
    };
    let mut skip = false;
    let mut scopes: Vec<String> = rest
        .iter()
        .filter(|a| {
            let flag = a.starts_with("--") || skip;
            skip = *a == "--depth";
            !flag
        })
        .map(|s| s.trim_end_matches("::").to_string())
        .collect();
    if scopes.is_empty() {
        scopes.push(String::new());
    }
    // Functions that only tests call: helpers for them, not the program.
    let reach = |db: &Db, roots: Vec<usize>| {
        let mut all = std::collections::BTreeSet::new();
        for r in roots {
            all.extend(tests::closure(db, r));
        }
        all
    };
    let from_main = reach(db, db.names.get("main").copied().into_iter().collect());
    let from_tests = reach(db, db.defs.values().filter(|d| matches!(d.item.kind, ItemKind::Test(_))).map(|d| d.id).collect());
    let has_main = db.names.contains_key("main");
    let only_tests: std::collections::BTreeSet<usize> = from_tests.iter().copied().filter(|id| has_main && !from_main.contains(id)).collect();
    for (i, scope) in scopes.iter().enumerate() {
        if i > 0 {
            println!();
        }
        index_one(db, scope, all, depth, &only_tests)?;
    }
    Ok(())
}

fn index_one(db: &mut Db, scope: &str, all: bool, depth: Option<usize>, only_tests: &std::collections::BTreeSet<usize>) -> R<()> {
    let scope = scope.to_string();
    let names = db.in_scope(&scope);
    if names.is_empty() {
        return Err(if scope.is_empty() { "the database is empty".into() } else { format!("no scope named `{scope}`") });
    }
    // Large and not asked for in full: the scopes alone, to choose from.
    let outline = !all && depth.is_none() && names.len() > 300;
    let ids: Vec<usize> = names.iter().map(|n| db.names[n]).collect();
    db.load(&ids)?;
    let base = if scope.is_empty() { 0 } else { scope.split("::").count() };
    if !scope.is_empty() {
        println!("{scope}::    ({} definitions)", names.len());
    }
    let mut out = String::new();
    index_scope(db, &scope, base, depth, outline, only_tests, &mut out);
    print!("{out}");
    if outline {
        println!("\n{} definitions: showing scopes only. `caudle index SCOPE` lists one; `caudle index --all` lists everything.", names.len());
    }
    Ok(())
}

fn index_scope(db: &Db, scope: &str, base: usize, depth: Option<usize>, outline: bool, only_tests: &std::collections::BTreeSet<usize>, out: &mut String) {
    let level = if scope.is_empty() { 0 } else { scope.split("::").count() };
    let pad = "  ".repeat(level - base + if base > 0 { 1 } else { 0 });
    let inside = db.in_scope(scope);
    let mut scopes: Vec<String> = Vec::new();
    let mut here: Vec<&String> = Vec::new();
    for n in &inside {
        if syntax::scope_of(n) == scope {
            here.push(n);
        } else {
            let rest = if scope.is_empty() { n.as_str() } else { &n[scope.len() + 2..] };
            let child = rest.split("::").next().unwrap();
            let full = if scope.is_empty() { child.to_string() } else { format!("{scope}::{child}") };
            if scopes.last() != Some(&full) {
                scopes.push(full);
            }
        }
    }
    // Types first, then functions, each by name.
    // Types, then contexts, then functions, then tests; each by name.
    here.sort_by_key(|n| {
        let rank = match db.defs[&db.names[*n]].item.kind {
            ItemKind::Fn(_) | ItemKind::RustFn { .. } => 2,
            ItemKind::Test(_) => 3,
            ItemKind::Context { .. } => 1,
            _ => 0,
        };
        (rank, n.to_string())
    });
    // In an outline, a scope that holds other scopes shows its own few
    // definitions: they are what the scopes inside it share.
    let top_of_outline = outline && (level == base || (!scopes.is_empty() && here.len() <= 12));
    if !outline || top_of_outline {
        for n in here {
            let id = db.names[n];
            let item = db.shown(id);
            let own = item.name.clone();
            let namer = |x: &str| if x == own { syntax::leaf(x).to_string() } else { x.to_string() };
            let pr = print::Pr { namer: &namer, ..print::short() };
            let mut doc = match db.defs[&id].item.doc.first() {
                Some(d) => format!("    // {}", d.trim()),
                None => String::new(),
            };
            if only_tests.contains(&id) && matches!(db.defs[&id].item.kind, ItemKind::Fn(_)) {
                doc.push_str("    (only tests use this)");
            }
            out.push_str(&format!("{pad}{}{doc}\n", clip(&pr.sig(&item))));
        }
    }
    // A long run of small scopes with nothing inside them but definitions.
    let small = |c: &String| {
        let inside = db.in_scope(c);
        inside.len() <= 12 && inside.iter().all(|n| syntax::scope_of(n) == c)
    };
    if outline && scopes.len() > 12 && scopes.iter().all(small) {
        // Many scopes side by side: one line for the lot.
        let total: usize = scopes.iter().map(|c| db.in_scope(c).len()).sum();
        out.push_str(&format!(
            "{pad}{}:: ... {}::    ({} scopes, {total} definitions)\n",
            syntax::leaf(&scopes[0]),
            syntax::leaf(scopes.last().unwrap()),
            scopes.len()
        ));
        return;
    }
    for child in scopes {
        let n = db.in_scope(&child).len();
        // The standard library is one line in an index of the program.
        if child == caudle::stdlib::SCOPE && scope.is_empty() {
            out.push_str(&format!("{pad}std::    ({n} definitions: the standard library; `caudle index std::` lists it)\n"));
            continue;
        }
        out.push_str(&format!("{pad}{}::    ({n} definition{})\n", syntax::leaf(&child), if n == 1 { "" } else { "s" }));
        let deeper = depth.map_or(true, |d| level + 1 - base < d);
        if deeper {
            index_scope(db, &child, base, depth, outline, only_tests, out);
        }
    }
}

/// `caudle add-param 'NAME: TYPE' FN... [--from TYPE.field] [--default EXPR] [--dry-run]`
fn add_param(db: &mut Db, rest: &[String]) -> R<()> {
    const USAGE: &str = "usage: caudle add-param 'NAME: TYPE' FN... [--from TYPE.field] [--default EXPR] [--dry-run]";
    let (mut from, mut default, mut dry) = (None, None, false);
    let mut plain = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--from" | "--default" => {
                let v = rest.get(i + 1).ok_or(USAGE)?.clone();
                if rest[i] == "--from" {
                    from = Some(v)
                } else {
                    default = Some(v)
                }
                i += 1;
            }
            "--dry-run" => dry = true,
            a if a.starts_with("--") => return Err(USAGE.into()),
            a => plain.push(a.to_string()),
        }
        i += 1;
    }
    if plain.len() < 2 {
        return Err(USAGE.into());
    }
    let param = refactor::parse_param(&plain[0])?;
    let plan = refactor::add_param(db, &param, &plain[1..], from.as_deref(), default.as_deref())?;
    let list = |names: &[String]| {
        let shown = names[..names.len().min(6)].join(", ");
        if names.len() > 6 { format!("{shown}, and {} more", names.len() - 6) } else { shown }
    };
    let ty = print::short().ty(&param.ty);
    println!("{} function(s) gain `{}{}: {ty}`: {}", plan.gained.len(), if param.mutable { "mut " } else { "" }, param.name, list(&plan.gained));
    if !plan.sourced.is_empty() {
        let how = &plan.sourced[0].1;
        let names: Vec<String> = plan.sourced.iter().map(|s| s.0.clone()).collect();
        let same = plan.sourced.iter().all(|s| s.1 == *how);
        println!(
            "{} function(s) pass a value they already have{}: {}",
            names.len(),
            if same { format!(" (`{how}`)") } else { String::new() },
            list(&names)
        );
    }
    if !plan.defaulted.is_empty() {
        println!("{} function(s) pass the default `{}`: {}", plan.defaulted.len(), default.as_deref().unwrap_or(""), list(&plan.defaulted));
    }
    println!("{} call(s) changed", plan.calls);
    for n in &plan.notes {
        println!("note: {n}");
    }
    if dry {
        // (Checked as the write would be, so that what is refused is refused here.)
        db.own_lines = true;
        db.dry = true;
        db.put(&plan.text)?;
        println!("dry run: nothing was changed");
        return Ok(());
    }
    db.own_lines = true;
    let report = db.put(&plan.text)?;
    println!("{}", report.last().map_or("", |s| s.as_str()));
    Ok(())
}

/// `caudle replace OLD NEW [--in SCOPE] [--name PATTERN] [--dry-run]`: the same
/// edit to the text of many definitions, as one checked write.
fn replace(db: &mut Db, rest: &[String]) -> R<()> {
    const USAGE: &str = "usage: caudle replace OLD NEW [OLD2 NEW2 ...] [--in SCOPE] [--name PATTERN] [--dry-run]";
    let (mut scope, mut name, mut dry) = (String::new(), None, false);
    let mut plain = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--in" | "--name" => {
                let v = rest.get(i + 1).ok_or(USAGE)?.clone();
                if rest[i] == "--in" {
                    if rest[..i].iter().any(|r| r == "--in") {
                        return Err("`--in` is given twice; one scope at a time (run the command once for each)".into());
                    }
                    scope = v.trim_end_matches("::").to_string()
                } else {
                    name = Some(v)
                }
                i += 1;
            }
            "--dry-run" => dry = true,
            a => plain.push(a.to_string()),
        }
        i += 1;
    }
    // Several OLD NEW pairs are one write: each definition gets them in
    // the order given, and the tests run once, on the result.
    if plain.len() < 2 || plain.len() % 2 != 0 {
        return Err(USAGE.into());
    }
    let pairs: Vec<(&String, &String)> = plain.chunks(2).map(|c| (&c[0], &c[1])).collect();
    for (old, new) in &pairs {
        if old.is_empty() {
            return Err(USAGE.into());
        }
        if old == new {
            return Err("OLD and NEW are the same: there is nothing to replace".into());
        }
    }
    let (old, _) = pairs[0];
    let mut hits = vec![0usize; pairs.len()];
    let mut names = db.in_scope(&scope);
    // (The library is not the program's to edit: left out unless its scope is asked for.)
    if scope != "std" && !scope.starts_with("std::") {
        names.retain(|n| !n.starts_with("std::"));
    }
    if let Some(pattern) = &name {
        names.retain(|n| glob(pattern, n) || glob(pattern, syntax::leaf(n)));
    }
    let ids: Vec<usize> = names.iter().map(|n| db.names[n]).collect();
    db.load(&ids)?;
    let (mut text, mut defs, mut lines) = (String::new(), 0, 0);
    let mut sample = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    for id in ids {
        let item = db.shown(id);
        let scope = syntax::scope_of(&item.name).to_string();
        let user = |n: &str| db.lookup(&scope, n).is_some_and(|f| f != "std::unique");
        let shown = print::Pr { user: &user, ..print::short() }.item(&item);
        // (A later pair may match only what an earlier one wrote.)
        let mut after = shown.clone();
        for (k, (old, new)) in pairs.iter().enumerate() {
            if after.contains(old.as_str()) {
                hits[k] += 1;
                after = after.replace(old.as_str(), new);
            }
        }
        if after == shown && pairs.iter().any(|(old, _)| shown.contains(old.as_str())) {
            return Err(format!("the pairs leave `{}` as it was: a later pair puts back what an earlier one changed (they are applied in the order given)\nnothing was changed", item.name));
        }
        if after == shown {
            if defs == 0 {
                seen.push((item.name.clone(), shown));
            }
            continue;
        }
        seen.clear();
        defs += 1;
        // What goes and what comes, as whole lines: the text may span
        // several, in either direction.
        let (a, b): (Vec<&str>, Vec<&str>) = (shown.lines().collect(), after.lines().collect());
        let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
        let (mut gone, mut come): (Vec<&str>, Vec<&str>) = (a[head..a.len() - tail].to_vec(), b[head..b.len() - tail].to_vec());
        // Same number of lines: show only those that differ.
        if gone.len() == come.len() {
            let keep: Vec<bool> = gone.iter().zip(&come).map(|(x, y)| x != y).collect();
            gone = gone.into_iter().zip(&keep).filter(|(_, k)| **k).map(|(l, _)| l).collect();
            come = come.into_iter().zip(&keep).filter(|(_, k)| **k).map(|(l, _)| l).collect();
        }
        lines += gone.len().max(come.len());
        if sample.len() < 5 {
            let mut s = format!("  {}:", item.name);
            // For a long line, the stretch where the two differ.
            let from = match (gone.first(), come.first()) {
                (Some(a), Some(b)) => a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count().saturating_sub(50),
                _ => 0,
            };
            for l in gone.iter().take(6) {
                s.push_str(&format!("\n    - {}", clip_from(l, from)));
            }
            for l in come.iter().take(6) {
                s.push_str(&format!("\n    + {}", clip_from(l, from)));
            }
            if gone.len() > 6 || come.len() > 6 {
                s.push_str("\n    ...");
            }
            sample.push(s);
        }
        // The edited text must still be that one definition. A changed
        // header, or a brace that ends it early, would act on others.
        if let Err(err) = parse_items(&after) {
            return Err(format!("in `{}` the replacement leaves text that does not parse: {err}\nnothing was changed", item.name));
        }
        let same = parse_items(&after).ok().is_some_and(|v| v.len() == 1 && v[0].name == item.name && v[0].kind_word() == item.kind_word());
        if !same {
            return Err(format!(
                "in `{}` this replacement would change which definition the text defines, or make more than one; `replace` edits definitions in place (to rename, use `caudle mv`)\nnothing was changed",
                item.name
            ));
        }
        text.push_str(&after);
        text.push('\n');
    }
    if defs == 0 && names.is_empty() {
        return Err(format!("no definition matches{}{}\nnothing was changed", name.as_ref().map_or(String::new(), |n| format!(" `--name {n}`")), if scope.is_empty() { String::new() } else { format!(" in `{scope}`") }));
    }
    if defs == 0 {
        // The usual cause is text as it was written, not as it is shown:
        // the line most like it says which.
        let words = |l: &str| -> Vec<String> { l.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty()).map(str::to_string).collect() };
        let first = old.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        let want = words(first);
        let mut best: Option<(usize, String, String)> = None;
        for (name, shown) in &seen {
            for l in shown.lines() {
                let mut have = words(l);
                let mut both = 0;
                for w in &want {
                    if let Some(k) = have.iter().position(|h| h == w) {
                        have.swap_remove(k);
                        both += 1;
                    }
                }
                // (Most of the words asked for, and not a much longer line.)
                if both * 10 >= want.len() * 6 && both * 2 > have.len() && best.as_ref().is_none_or(|b| both * 100 - have.len() > b.0) {
                    best = Some((both * 100 - have.len(), name.clone(), l.trim().to_string()));
                }
            }
        }
        let near = match best {
            Some((_, name, line)) if want.len() >= 2 => format!("\nthe line most like it is in `{name}`:\n    {line}\n`replace` matches text as `show` prints it"),
            _ => String::new(),
        };
        let which = if pairs.len() > 1 { format!(" (pair 1 of {}; no pair matched anything)", pairs.len()) } else { String::new() };
        return Err(format!("`{old}`{which} appears in no definition{}{near}\nnothing was changed", if scope.is_empty() { String::new() } else { format!(" in `{scope}`") }));
    }
    if let Some(k) = hits.iter().position(|h| *h == 0) {
        return Err(format!("`{}` (pair {} of {}) appears in no definition; `replace` matches text as `show` prints it\nnothing was changed", pairs[k].0, k + 1, pairs.len()));
    }
    println!("{lines} line(s) in {defs} definition(s):");
    for s in &sample {
        println!("{s}");
    }
    if defs > sample.len() {
        println!("  ... and {} more definition(s)", defs - sample.len());
    }
    if dry {
        db.own_lines = true;
        db.dry = true;
        db.put(&text)?;
        println!("dry run: nothing was changed");
        return Ok(());
    }
    db.own_lines = true;
    let report = db.put(&text)?;
    println!("{}", report.last().map_or("", |s| s.as_str()));
    Ok(())
}

/// A line cut to a length that can be read: definitions that hold tables of
/// data can have lines of thousands of characters.
fn clip(line: &str) -> String {
    if line.chars().count() <= 160 {
        return line.to_string();
    }
    let cut: String = line.chars().take(150).collect();
    format!("{cut} ... ({} characters)", line.chars().count())
}

/// A long line from where it starts to matter.
fn clip_from(line: &str, from: usize) -> String {
    let n = line.chars().count();
    if n <= 160 {
        return line.trim().to_string();
    }
    let part: String = line.chars().skip(from).take(150).collect();
    format!("{}{}{} ({n} characters)", if from > 0 { "... " } else { "" }, part.trim(), if from + 150 < n { " ..." } else { "" })
}

/// `caudle find`: definitions by name, signature, body text or what they use.
fn find(db: &mut Db, rest: &[String]) -> R<()> {
    const USAGE: &str = "usage: caudle find [--in SCOPE] [--name PATTERN] [--sig TEXT] [--text TEXT] [--uses NAME] [--reaches NAME] [--makes STRUCT]";
    let mut scope = String::new();
    let (mut name, mut sig, mut text, mut uses, mut reaches) = (None, None, None, None, None);
    let mut makes: Option<String> = None;
    let mut i = 0;
    while i < rest.len() {
        let value = rest.get(i + 1).ok_or(USAGE)?.clone();
        match rest[i].as_str() {
            "--in" if rest[..i].iter().any(|r| r == "--in") => return Err("`--in` is given twice; one scope at a time (run the command once for each)".into()),
            "--in" => scope = value.trim_end_matches("::").to_string(),
            "--name" => name = Some(value),
            "--sig" => sig = Some(value),
            "--text" => text = Some(value),
            "--uses" => uses = Some(value),
            "--reaches" => reaches = Some(value),
            "--makes" => makes = Some(value),
            _ => return Err(USAGE.into()),
        }
        i += 2;
    }
    if name.is_none() && sig.is_none() && text.is_none() && uses.is_none() && reaches.is_none() && makes.is_none() {
        return Err(USAGE.into());
    }
    let mut names = db.in_scope(&scope);
    // `--makes Order`: where an `Order { ... }` is written. Shown as text
    // lines, so it becomes a search for the struct's name before a brace.
    if let Some(target) = &makes {
        let ItemKind::Struct(_) = &db.get(target)?.item.kind else { return Err(format!("`{target}` is not a struct")) };
        names.retain(|n| db.defs[&db.names[n]].deps.contains(target));
        let ids: Vec<usize> = names.iter().map(|n| db.names[n]).collect();
        db.load(&ids)?;
        names.retain(|n| refactor::makes(&db.defs[&db.names[n]].item, target) > 0);
        if text.is_none() {
            text = Some(format!("{} {{", syntax::leaf(target)));
        }
    }
    if let Some(pattern) = &name {
        names.retain(|n| glob(pattern, n) || glob(pattern, syntax::leaf(n)));
    }
    if let Some(target) = &uses {
        db.get(target)?;
        names.retain(|n| db.defs[&db.names[n]].deps.contains(target));
    }
    if let Some(target) = &reaches {
        db.get(target)?;
        // Everything that uses the target, or uses something that does.
        let mut reach: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        let mut todo = vec![target.clone()];
        while let Some(n) = todo.pop() {
            for id in db.dependents(&n) {
                if reach.insert(id) {
                    todo.push(db.defs[&id].item.name.clone());
                }
            }
        }
        names.retain(|n| reach.contains(&db.names[n]));
    }
    if let Some(want) = &sig {
        names.retain(|n| print::stored().sig(&db.defs[&db.names[n]].item).contains(want.as_str()));
    }
    let mut count = 0;
    if let Some(want) = &text {
        let ids: Vec<usize> = names.iter().map(|n| db.names[n]).collect();
        db.load(&ids)?;
        for n in &names {
            let id = db.names[n];
            let item = db.shown(id);
            let scope = syntax::scope_of(&item.name).to_string();
            let user = |n: &str| db.lookup(&scope, n).is_some_and(|f| f != "std::unique");
            let shown = print::Pr { user: &user, ..print::short() }.item(&item);
            // The body only: not the comment above the definition, and not
            // its first line, which `--name` and `--sig` search.
            let head = db.defs[&id].item.doc.len();
            let hits: Vec<(usize, &str)> = shown.lines().enumerate().filter(|(i, l)| *i > head && l.contains(want.as_str())).collect();
            if !hits.is_empty() {
                count += 1;
                println!("{}", print::stored().sig(&db.defs[&id].item));
                for (line, src) in hits {
                    println!("    {} | {}", line + 1, clip(src.trim()));
                }
            }
        }
    } else {
        count = names.len();
        for n in &names {
            println!("{}", print::stored().sig(&db.defs[&db.names[n]].item));
        }
    }
    if count == 0 {
        println!("nothing found");
    }
    Ok(())
}

/// Whether `name` matches `pattern`, in which `*` stands for any run of
/// characters. Without a `*`, the pattern may match anywhere in the name.
fn glob(pattern: &str, name: &str) -> bool {
    if !pattern.contains('*') {
        return name.contains(pattern);
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            match rest.strip_prefix(part) {
                Some(r) => rest = r,
                None => return false,
            }
        } else if i + 1 == parts.len() {
            return rest.ends_with(part);
        } else {
            match rest.find(part) {
                Some(at) => rest = &rest[at + part.len()..],
                None => return false,
            }
        }
    }
    true
}

fn real_main() -> R<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut dir = PathBuf::from(std::env::var("CAUDLE_DB").unwrap_or_else(|_| "caudle.db".into()));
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
    // (Reads the database afresh for each change; holds nothing open.)
    if cmd == "watch" && !rest.iter().any(|a| a == "--help" || a == "-h") {
        let port = match rest {
            [] => 7878,
            [flag, n] if flag == "--port" => n.parse().map_err(|_| format!("--port needs a number, not `{n}`"))?,
            _ => return Err("usage: caudle watch [--port N]".into()),
        };
        return caudle::watch::watch(&dir, port);
    }
    const COMMANDS: &[&str] = &[
        "put", "rm", "mv", "add-param", "rm-param", "add-field", "rm-field", "replace", "index", "find", "ls", "show", "view", "deps", "users", "check", "reindex", "test",
        "run", "warm", "build", "bundle", "status", "features", "watch", "help", "--help", "-h",
    ];
    // Checked before the database is opened, which would create it.
    if !COMMANDS.contains(&cmd.as_str()) {
        return Err(format!("unknown command `{cmd}`; run `caudle help`"));
    }
    // `caudle CMD --help`: that command's part of `caudle help`.
    if cmd != "help" && rest.iter().any(|a| a == "--help" || a == "-h") {
        let mut on = false;
        let mut found = false;
        for line in USAGE.lines() {
            let starts = line.starts_with("  ") && !line.starts_with("   ");
            if starts {
                on = line[2..].split(' ').next() == Some(cmd.as_str());
            } else if !line.starts_with("   ") {
                on = false;
            }
            if on {
                println!("{line}");
                found = true;
            }
        }
        if !found {
            print!("{USAGE}");
        }
        return Ok(());
    }
    // `caudle help rust`, `caudle help browser`: the parts of the reference
    // that most programs do not need.
    if cmd == "help" && args.len() > 1 {
        match args[1].as_str() {
            "rust" => print!("{}", include_str!("../docs/rust.md")),
            "browser" => print!("{}", include_str!("../docs/browser.md")),
            "perf" => print!("{}", include_str!("../docs/perf.md")),
            "refactor" => print!("{}", include_str!("../docs/refactor.md")),
            "reference" => print!("{}", include_str!("../docs/reference.md")),
            other => return Err(format!("no help on `{other}`; topics are: rust, browser, perf, refactor, reference")),
        }
        return Ok(());
    }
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
        let flags: Vec<&String> = rest.iter().take_while(|a| *a != "--").collect();
        let after_limit = |i: usize| i > 0 && flags[i - 1] == "--limit" && flags[i].parse::<u32>().is_ok_and(|n| n > 0);
        if let Some((_, bad)) = flags.iter().enumerate().find(|(i, a)| !["--interp", "--built", "--no-warm", "--stats", "--lines", "--mix", "--limit", "0", "1"].contains(&a.as_str()) && !after_limit(*i)) {
            return Err(format!("`run` does not take `{bad}`; it takes --interp, --built, --no-warm, --stats, --lines, --limit SECONDS and --mix 0|1, then `--` and the program's own arguments"));
        }
        if let Some(i) = flags.iter().position(|a| *a == "--limit") {
            match flags.get(i + 1).and_then(|n| n.parse::<u32>().ok()).filter(|n| *n > 0) {
                Some(n) => std::env::set_var("CAUDLE_TIME_LIMIT", n.to_string()),
                None => return Err("`run --limit` takes a number of seconds: `caudle run --limit 10`".into()),
            }
        }
    }
    let writes = matches!(cmd.as_str(), "put" | "rm" | "mv" | "add-param" | "rm-param" | "replace" | "add-field" | "rm-field");
    // What `put` is given is read before the database is locked. In
    // `caudle show x | sed ... | caudle put`, the `show` needs the database too,
    // and would wait for ever for a `put` that was waiting for it.
    if cmd == "put" {
        let _ = PUT_TEXT.set(read_inputs(&put_files(rest)?.0)?);
    }
    // The library is in every database from its first use, whatever that is.
    let fresh = !caudle::stdlib::current(&dir);
    let mut db = Db::open(&dir, writes || fresh || matches!(cmd.as_str(), "reindex" | "bundle"))?;
    if fresh {
        caudle::stdlib::ensure(&mut db)?;
    }
    let before: std::collections::HashMap<usize, String> = if writes { db.defs.iter().map(|(id, d)| (*id, d.own.clone())).collect() } else { Default::default() };
    // A command that writes says what it did only once all of it is done:
    // `caudle replace ... | head -1` closes the pipe after one line, which
    // would otherwise end the command with its change half recorded.
    #[cfg(unix)]
    let held = if writes {
        use std::os::fd::AsRawFd;
        use std::io::Write;
        let _ = std::io::stdout().flush();
        let path = dir.join(format!("out.{}", std::process::id()));
        std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).ok().map(|f| {
            let _ = std::fs::remove_file(&path);
            let saved = unsafe { dup(1) };
            unsafe { dup2(f.as_raw_fd(), 1) };
            (f, saved)
        })
    } else {
        None
    };
    let result = written(&mut db, &dir, &cmd, rest, writes, &before);
    #[cfg(unix)]
    if let Some((mut f, saved)) = held {
        use std::io::{Read, Seek, Write};
        let _ = std::io::stdout().flush();
        unsafe {
            dup2(saved, 1);
            close(saved);
        }
        let mut text = Vec::new();
        let _ = f.seek(std::io::SeekFrom::Start(0));
        let _ = f.read_to_end(&mut text);
        log(&dir, &args, result.as_ref().err().map_or("ok", |e| e.as_str()));
        // (A refused write changed nothing, so what it said it did while
        // working that out is not said.)
        if !result.as_ref().err().is_some_and(|e| e.contains("nothing was changed")) {
            let _ = std::io::stdout().write_all(&text);
        }
        let _ = std::io::stdout().flush();
        return result;
    }
    log(&dir, &args, result.as_ref().err().map_or("ok", |e| e.as_str()));
    result
}

fn written(db: &mut Db, _dir: &Path, cmd: &str, rest: &[String], writes: bool, before: &std::collections::HashMap<usize, String>) -> R<()> {
    let mut db = db;
    let mut result = command(&mut db, &cmd, rest);
    if result.is_ok() && writes && !rest.iter().any(|a| a == "--dry-run") {
        undone_edits(&db, &cmd, &before);
        result = refresh_bundles(&mut db, false);
        // Every write ends by saying where the tests now stand: those the
        // change could affect are rerun, for a few seconds at most.
        if result.is_ok() {
            result = test_report(&mut db, &[], false, Some(std::time::Duration::from_secs(3)), true).map(|_| ());
        }
    }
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
                "bundle {} NOT updated, so pages keep their old definitions: {e}\n  fix the definitions, or register it again with: caudle bundle -o {} NAME...",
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
                println!("no bundles; make one with: caudle bundle -o FILE NAME...");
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
        _ => return Err("usage: caudle bundle -o FILE NAME...   |   caudle bundle --remove FILE   |   caudle bundle".into()),
    }
    let text: String = all.iter().map(|(f, n)| format!("{}\t{}\n", f.display(), n.join(" "))).collect();
    std::fs::write(db.dir.join("bundles"), text).map_err(|e| e.to_string())?;
    refresh_bundles(db, true)
}

/// Says when a `put` sets a definition back to what it was before an
/// editing command (`replace`, `add-field`, ...) changed it: the sign of a
/// file written before those edits being put again whole. What each
/// definition was before its last such edit is kept in the database
/// directory, in `edited`.
fn undone_edits(db: &Db, cmd: &str, before: &std::collections::HashMap<usize, String>) {
    let path = db.dir.join("edited");
    // (For each definition, what it was before each of its last few edits.)
    let mut was: std::collections::BTreeMap<usize, Vec<String>> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' ').and_then(|(id, h)| Some((id.parse().ok()?, h.split(' ').map(str::to_string).collect()))))
        .collect();
    let start = was.clone();
    let mut undone: Vec<&str> = Vec::new();
    for (id, old) in before {
        let Some(d) = db.defs.get(id) else {
            was.remove(id);
            continue;
        };
        if d.own == *old || old.is_empty() {
            continue;
        }
        if cmd == "put" {
            if was.remove(id).is_some_and(|h| h.contains(&d.own)) {
                undone.push(&d.item.name);
            }
        } else if cmd != "mv" {
            let h = was.entry(*id).or_default();
            if !h.contains(old) {
                h.push(old.clone());
                if h.len() > 12 {
                    h.remove(0);
                }
            }
        }
    }
    if !undone.is_empty() {
        undone.sort();
        let names: Vec<String> = undone.iter().take(6).map(|n| format!("`{n}`")).collect();
        let more = if undone.len() > 6 { format!(" and {} more", undone.len() - 6) } else { String::new() };
        println!(
            "note: this put set {}{more} back to what {} before a later `replace`, `add-field` or the like changed {}. If the text put was written before those edits, they are now undone: `caudle show` what is stored before putting a whole file again, or put only what changed",
            names.join(", "),
            if undone.len() == 1 { "it was" } else { "they were" },
            if undone.len() == 1 { "it" } else { "them" }
        );
    }
    if was != start {
        let text: String = was.iter().map(|(id, h)| format!("{id} {}\n", h.join(" "))).collect();
        let _ = std::fs::write(&path, text);
    }
}

fn command(db: &mut Db, cmd: &str, rest: &[String]) -> R<()> {
    let has = |flag: &str| rest.iter().any(|a| a == flag);
    // The library is not the program's to change (its tests may be removed).
    if matches!(cmd, "rm" | "mv" | "add-param" | "rm-param" | "add-field" | "rm-field" | "replace") {
        let lib = |a: &String| {
            let name = a.trim_start_matches("::").trim_end_matches("::");
            (name == "std" || name.starts_with("std::")) && !matches!(db.names.get(name).map(|id| &db.defs[id].item.kind), Some(ItemKind::Test(_)))
        };
        if rest.iter().any(lib) {
            return Err(caudle::stdlib::RESERVED.into());
        }
        if cmd == "rm" && rest.iter().any(|a| a == "::") {
            return Err("`rm ::` would remove every definition, the library's included; name the definitions or scopes to remove\nnothing was changed".into());
        }
    }
    match cmd {
        "put" => {
            let text = PUT_TEXT.get().cloned().ok_or("no input")?;
            // With several files, a line number counts across them all.
            // Say which file, and which line of it.
            let (files, remove) = put_files(rest)?;
            db::Db::removing(&remove);
            let files: Vec<&String> = files.iter().collect();
            let located = |message: String| -> String {
                if files.len() < 2 {
                    return message;
                }
                let mut starts = Vec::new();
                let mut at = 1usize;
                for f in &files {
                    let n = std::fs::read_to_string(f).map_or(0, |t| t.lines().count());
                    starts.push((at, n, f.as_str()));
                    at += n + 2; // the file, then the line that ends its scope
                }
                let mut out = String::new();
                let mut rest = message.as_str();
                while let Some(i) = rest.find("line ") {
                    out.push_str(&rest[..i]);
                    let digits: String = rest[i + 5..].chars().take_while(|c| c.is_ascii_digit()).collect();
                    let n: usize = digits.parse().unwrap_or(0);
                    match starts.iter().rev().find(|(s, len, _)| !digits.is_empty() && n >= *s && n < s + len.max(&1)) {
                        Some((s, _, f)) => out.push_str(&format!("{f} line {}", n - s + 1)),
                        None => out.push_str(&format!("line {digits}")),
                    }
                    rest = &rest[i + 5 + digits.len()..];
                }
                out + rest
            };
            caudle::stdlib::ensure(db)?;
            let outcome = db.put(&text).map_err(&located);
            for line in outcome? {
                // A note's line number counts across the files too.
                println!("{}", if line.starts_with("note: in ") || line.starts_with("note: the comment") || line.contains(" comments (line ") { located(line) } else { line });
            }
            return Ok(());
            #[allow(unreachable_code)]
            for line in db.put(&text)? {
                println!("{line}");
            }
        }
        "rm" => {
            for a in rest {
                if !a.ends_with("::") && !db.names.contains_key(a) {
                    let hint = if db.in_scope(a).is_empty() { String::new() } else { format!("; to remove everything in the scope, write `{a}::`") };
                    return Err(format!("no definition named `{a}`{hint}"));
                }
            }
            let mut names = expand(db, rest)?;
            names.sort();
            names.dedup();
            db.rm(&names)?;
            if names.len() > 8 {
                println!("removed {} definitions", names.len());
            } else {
                println!("removed {}", names.join(", "));
            }
        }
        "index" => index(db, rest)?,
        "test" if has("--uncovered") => {
            // Functions that no passing test called when it last ran. This
            // is what tests executed, not what they could reach.
            let scope = rest.iter().find(|a| !a.starts_with("--")).map(|s| s.trim_end_matches("::").to_string()).unwrap_or_default();
            let recs = tests::load(&db.dir);
            let mut called = std::collections::BTreeSet::new();
            let mut stale = 0;
            for d in db.defs.values().filter(|d| matches!(d.item.kind, ItemKind::Test(_))) {
                match recs.get(&d.id).and_then(|rs| rs.iter().find(|r| tests::current(db, d.id, r))) {
                    Some(r) if r.pass => called.extend(r.executed.iter().copied()),
                    Some(_) => {}
                    None => stale += 1,
                }
            }
            let mut names: Vec<&str> = db
                .defs
                .values()
                .filter(|d| matches!(d.item.kind, ItemKind::Fn(_)) && !called.contains(&d.id) && syntax::within(&d.item.name, &scope) && d.item.name != "main" && (!scope.is_empty() || !caudle::stdlib::is_std(&d.item.name)))
                .map(|d| d.item.name.as_str())
                .collect();
            names.sort();
            let total = db.defs.values().filter(|d| matches!(d.item.kind, ItemKind::Fn(_)) && syntax::within(&d.item.name, &scope) && d.item.name != "main" && (!scope.is_empty() || !caudle::stdlib::is_std(&d.item.name))).count();
            for n in &names {
                println!("{}", print::stored().sig(&db.defs[&db.names[*n]].item));
            }
            println!("{} of {total} function(s) are not called by any passing test", names.len());
            if stale > 0 {
                println!("({stale} test(s) have no current result and were not counted; run `caudle test`)");
            }
        }
        "test" if has("--list") => {
            // Every test and where it stands, without running anything.
            let recs = tests::load(&db.dir);
            let mut rows: Vec<(String, &str)> = db
                .defs
                .values()
                .filter(|d| matches!(d.item.kind, ItemKind::Test(_)))
                .map(|d| {
                    let state = match recs.get(&d.id).and_then(|rs| rs.iter().find(|r| tests::current(db, d.id, r))) {
                        Some(r) if r.msg == tests::SLOW => "pending",
                        Some(r) if r.pass => "pass",
                        Some(_) => "FAIL",
                        None => "pending",
                    };
                    (d.item.name.clone(), state)
                })
                .collect();
            rows.sort();
            for (name, state) in &rows {
                println!("{state:8}{name}");
            }
            if rows.is_empty() {
                println!("no tests; a test is written `test name {{ expect ... }}`");
            }
        }
        "test" => {
            let all = has("--all");
            let names: Vec<String> = rest.iter().filter(|a| *a != "--all").cloned().collect();
            if test_report(db, &names, all, None, false)? {
                return Err("tests are failing".into());
            }
        }
        "add-param" => add_param(db, rest)?,
        "replace" => replace(db, rest)?,
        "rm-param" => {
            let plain: Vec<&String> = rest.iter().filter(|a| !a.starts_with("--")).collect();
            let [target, name] = plain.as_slice() else { return Err("usage: caudle rm-param FN NAME [--dry-run]".into()) };
            let (text, calls) = refactor::rm_param(db, target, name)?;
            println!("`{target}` loses `{name}`; {calls} call(s) no longer pass it");
            if has("--dry-run") {
                db.dry = true;
                db.own_lines = true;
                db.put(&text)?;
                println!("dry run: nothing was changed");
            } else {
                db.own_lines = true;
    let report = db.put(&text)?;
                println!("{}", report.last().map_or("", |s| s.as_str()));
            }
        }
        "add-field" => {
            const USAGE: &str = "usage: caudle add-field STRUCT 'NAME: TYPE' [--default EXPR] [--dry-run]";
            let default = rest.iter().position(|a| a == "--default").and_then(|i| rest.get(i + 1)).cloned();
            let plain: Vec<&String> = rest.iter().enumerate().filter(|(i, a)| !a.starts_with("--") && !(*i > 0 && rest[i - 1] == "--default")).map(|(_, a)| a).collect();
            let [target, field] = plain.as_slice() else { return Err(USAGE.into()) };
            let field = refactor::parse_field(field)?;
            let (text, makers, literals) = refactor::add_field(db, target, &field, default.as_deref())?;
            println!("`{target}` gains `{}: {}`; {literals} place(s) that make one, in {makers} definition(s), now set it", field.name, print::short().ty(&field.ty));
            if has("--dry-run") {
                db.dry = true;
                db.own_lines = true;
                db.put(&text)?;
                println!("dry run: nothing was changed");
            } else {
                db.own_lines = true;
    let report = db.put(&text)?;
                println!("{}", report.last().map_or("", |s| s.as_str()));
            }
        }
        "rm-field" => {
            let plain: Vec<&String> = rest.iter().filter(|a| !a.starts_with("--")).collect();
            let [target, name] = plain.as_slice() else { return Err("usage: caudle rm-field STRUCT NAME [--dry-run]".into()) };
            let (text, makers, literals) = refactor::rm_field(db, target, name)?;
            db.own_lines = true;
            db.dry = has("--dry-run");
            let report = db.put(&text).map_err(|e| format!("{e}\n(what still reads `{name}` must stop reading it first)"))?;
            println!("`{target}` loses `{name}`; {literals} place(s) that make one, in {makers} definition(s), no longer set it");
            println!("note: two `{target}` values that differed only in `{name}` are now equal (`==`, `contains`, `index_of`, `unique`), and as map keys are one key");
            if db.dry {
                println!("dry run: nothing was changed");
            } else {
                println!("{}", report.last().map_or("", |s| s.as_str()));
            }
        }
        "find" => find(db, rest)?,
        // `caudle mv a::b:: c::` moves a scope: every definition in it.
        "mv" if has("--dry-run") && rest.iter().filter(|a| *a != "--dry-run").last().is_some_and(|a| a.ends_with("::")) => {
            // Into a scope, or a whole scope: say what each would be called.
            let plain: Vec<&String> = rest.iter().filter(|a| *a != "--dry-run").collect();
            let to = plain[plain.len() - 1].trim_end_matches("::");
            let join = |tail: &str| if to.is_empty() { tail.to_string() } else { format!("{to}::{tail}") };
            let mut pairs: Vec<(String, String)> = Vec::new();
            if plain.len() == 2 && plain[0].ends_with("::") {
                let from = plain[0].trim_end_matches("::");
                let prefix = format!("{from}::");
                pairs.extend(db.names.keys().filter(|n| n.starts_with(&prefix)).map(|n| (n.clone(), join(&n[prefix.len()..]))));
                if pairs.is_empty() {
                    return Err(format!("no definitions in scope `{from}`"));
                }
            } else {
                for n in &plain[..plain.len() - 1] {
                    db.get(n)?;
                    pairs.push((n.to_string(), join(syntax::leaf(n))));
                }
            }
            pairs.sort();
            for (old, new) in &pairs {
                let taken = if db.names.contains_key(new) && !pairs.iter().any(|p| p.0 == *new) { "  (that name is taken: the move would be refused)" } else { "" };
                println!("`{old}` would become `{new}`; {} definition(s) use it{taken}", db.dependents(old).len());
            }
            println!("dry run: nothing was changed");
        }
        "mv" if has("--dry-run") => {
            let plain: Vec<&String> = rest.iter().filter(|a| *a != "--dry-run").collect();
            let [old, new] = plain.as_slice() else { return Err("usage: caudle mv OLD NEW --dry-run  (one definition)".into()) };
            let d = db.get(old)?;
            if db.names.contains_key(new.as_str()) {
                return Err(format!("the name `{new}` is taken"));
            }
            let users = db.dependents(old);
            println!("{} `{old}` would become `{new}`; {} definition(s) use it:", d.item.kind_word(), users.len());
            for id in users.iter().take(20) {
                println!("  {}", db.defs[id].item.name);
            }
            if users.len() > 20 {
                println!("  ... and {} more", users.len() - 20);
            }
            println!("dry run: nothing was changed");
        }
        "mv" if rest.len() == 2 && rest[0].ends_with("::") => {
            let (from, to) = (rest[0].trim_end_matches("::"), rest[1].trim_end_matches("::"));
            if !rest[1].ends_with("::") {
                return Err("to move a scope, end both names with `::`: caudle mv OLD:: NEW::  (`caudle mv OLD:: ::` moves it to the top level)".into());
            }
            if !to.is_empty() {
                syntax::check_path(to, false)?;
            }
            let inside = db.in_scope(from);
            if from.is_empty() {
                return Err("the top level cannot be moved as a whole; name the definitions: caudle mv NAME... SCOPE::".into());
            }
            if inside.is_empty() {
                return Err(format!("no scope named `{from}`"));
            }
            if from == to {
                return Err(format!("`{from}` is already there"));
            }
            let pairs: Vec<(String, String)> = inside
                .iter()
                .map(|n| {
                    let rest = &n[from.len() + 2..];
                    (n.clone(), if to.is_empty() { rest.to_string() } else { format!("{to}::{rest}") })
                })
                .collect();
            let n = db.mv_many(&pairs)?;
            let all = bundles(db);
            if all.iter().any(|(_, names)| names.iter().any(|n| pairs.iter().any(|(o, _)| o == n))) {
                let text: String = all
                    .iter()
                    .map(|(f, names)| {
                        let names: Vec<&str> =
                            names.iter().map(|n| pairs.iter().find(|(o, _)| o == n).map_or(n.as_str(), |(_, new)| new.as_str())).collect();
                        format!("{}\t{}\n", f.display(), names.join(" "))
                    })
                    .collect();
                std::fs::write(db.dir.join("bundles"), text).map_err(|e| e.to_string())?;
            }
            println!("moved scope `{from}` to {}: {n} definitions renamed, recompiled none", if to.is_empty() { "the top level".to_string() } else { format!("`{to}`") });
        }
        // `caudle mv a b c dest::` moves definitions into a scope, names kept.
        "mv" if rest.len() >= 2 && rest[rest.len() - 1].ends_with("::") && !rest[0].ends_with("::") => {
            let to = rest[rest.len() - 1].trim_end_matches("::");
            if !to.is_empty() {
                syntax::check_path(to, false)?;
            }
            let pairs: Vec<(String, String)> = rest[..rest.len() - 1]
                .iter()
                .map(|n| (n.clone(), if to.is_empty() { syntax::leaf(n).to_string() } else { format!("{to}::{}", syntax::leaf(n)) }))
                .collect();
            let n = db.mv_many(&pairs)?;
            println!("moved {n} definition(s) into {}: {}", if to.is_empty() { "the top level".to_string() } else { format!("`{to}`") }, pairs.iter().map(|p| p.1.as_str()).collect::<Vec<_>>().join(", "));
        }
        "mv" if rest.len() == 2 && rest[0] == rest[1] => return Err(format!("`{}` is already called that", rest[0])),
        "mv" => {
            let [old, new] = rest else { return Err("usage: caudle mv OLD NEW   |   caudle mv OLDSCOPE:: NEWSCOPE::".into()) };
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
            let _ = n;
            let users = db.dependents(new).len();
            if users == 0 {
                println!("renamed `{old}` to `{new}`");
            } else {
                println!("renamed `{old}` to `{new}`; {users} definition(s) that use it now show the new name (they refer to it by id, so one file was rewritten and nothing recompiled)");
            }
        }
        "ls" => {
            let mut lines: Vec<String> = db
                .defs
                .values()
                .filter(|d| match rest.first() {
                    Some(t) => d.item.name.contains(t.trim_end_matches("::")),
                    None => !caudle::stdlib::is_std(&d.item.name),
                })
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
            let ids: Vec<usize> = select(db, &names)?.iter().map(|d| d.id).collect();
            let mut texts = Vec::new();
            for id in ids {
                // Names are printed as they would be written from the
                // definition's own scope. `--stored` prints every one in full.
                let item = if stored {
                    let all: std::collections::HashSet<String> = db.names.keys().cloned().collect();
                    caudle::db::explicit(&all, &db.defs[&id].item)
                } else {
                    db.shown(id)
                };
                let scope = syntax::scope_of(&item.name).to_string();
                let user = |n: &str| db.lookup(&scope, n).is_some_and(|f| f != "std::unique");
                let base = match (cmd, stored) {
                    ("view", _) => print::reading(),
                    (_, true) => print::stored(),
                    _ => print::short(),
                };
                // A full name that would be read, from this scope, as a
                // nearer definition is written from the top: `::name`.
                texts.push(print::Pr { user: &user, ..base }.item(&item));
            }
            print!("{}", texts.join("\n"));
        }
        "deps" | "users" => {
            let [name] = rest else { return Err(format!("usage: caudle {cmd} NAME")) };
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
        // (For tests/parity_lint.py: what the program `main` reaches is
        // made of, or with `--all` everything a program can be made of.)
        "features" => {
            let lines = if rest.iter().any(|a| a == "--all") { features::all() } else { features::of(db, main_id(db)?)? };
            for l in lines {
                println!("{l}");
            }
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
            // What follows `--` is for the program: its `args()`.
            let (rest, given) = match rest.iter().position(|a| a == "--") {
                Some(i) => (&rest[..i], &rest[i + 1..]),
                None => (rest, &rest[rest.len()..]),
            };
            let has = |flag: &str| rest.iter().any(|a| a == flag);
            if !given.is_empty() {
                std::env::set_var("CAUDLE_RUN_ARGS", given.iter().map(|a| format!("{a}\x1f")).collect::<String>());
            }
            let mix = rest.iter().position(|a| a == "--mix").and_then(|i| rest.get(i + 1)).and_then(|v| v.parse().ok());
            // (By line: the built program is what is measured, unless
            // the interpreter is asked for.)
            if has("--lines") && !has("--interp") && mix.is_none() {
                return run_lines(db, given);
            }
            // `--built`: a program that starts tasks is built (as `caudle
            // build` would) and run, so its tasks run at once on several
            // cores. Otherwise they take turns, like everything `run` runs.
            if has("--built") && !has("--interp") && mix.is_none() && !has("--lines") {
                if let Ok(main) = main_id(db) {
                    let reach = tests::closure(db, main);
                    if ["std::task::spawn", "std::task::start"].iter().any(|n| db.names.get(*n).is_some_and(|id| reach.contains(id))) {
                        // (Built again only when something it is made of changed.)
                        let prog = db.dir.join("cache").join("task-prog");
                        let mut made_of = format!("{} {}\n", cgen::VERSION, db::hash(native::RUNTIME));
                        for id in &reach {
                            if let Some(d) = db.defs.get(id) {
                                made_of.push_str(&format!("{id} {}\n", d.own));
                            }
                        }
                        let key = prog.with_extension("key");
                        if !(prog.exists() && std::fs::read_to_string(&key).is_ok_and(|k| k == made_of)) {
                            let _ = std::fs::remove_file(&key);
                            // (Built for this run: quickly.)
                            native::QUICK.store(true, std::sync::atomic::Ordering::Relaxed);
                            build_at(db, &prog, main)?;
                            let _ = std::fs::write(&key, &made_of);
                        }
                        db.unlock();
                        let status = std::process::Command::new(&prog).args(given).status().map_err(|e| format!("{}: {e}", prog.display()))?;
                        match status.code() {
                            Some(0) => return Ok(()),
                            Some(c) => std::process::exit(c),
                            None => return Err("the program was stopped by a signal".into()),
                        }
                    }
                }
            }
            run(db, has("--interp"), has("--stats"), !has("--no-warm") && mix.is_none(), mix, has("--lines"))?
        }
        "bundle" => bundle_command(db, rest)?,
        "build" if rest.first().map(|s| s.as_str()) == Some("--wasm") => {
            let Some(dir) = rest.get(1) else { return Err("usage: caudle build --wasm DIR NAME...".into()) };
            println!("{}", wasm::build(db, Path::new(dir), &rest[2..])?);
        }
        "build" => {
            // In parts, at once, unless asked for as one unit: `--whole`
            // takes several times as long and is sometimes faster to run.
            // (`--quick` was the name for what is now the usual way.)
            let whole = rest.iter().any(|a| a == "--whole");
            let rest: Vec<&String> = rest.iter().filter(|a| *a != "--quick" && *a != "--whole").collect();
            let [flag, out] = rest.as_slice() else { return Err("usage: caudle build -o FILE [--whole]".into()) };
            if *flag != "-o" {
                return Err("usage: caudle build -o FILE [--whole]".into());
            }
            native::QUICK.store(!whole, std::sync::atomic::Ordering::Relaxed);
            build(db, Path::new(out))?;
        }
        other => return Err(format!("unknown command `{other}`; run `caudle help`")),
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
        // (An argument of several lines stays on the command's one line.)
        let flat: Vec<String> = args.iter().map(|a| a.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t")).collect();
        let _ = writeln!(f, "{secs}\t{}\t{first}", flat.join(" "));
    }
}

extern "C" {
    fn signal(sig: i32, handler: usize) -> usize;
    fn dup(fd: i32) -> i32;
}

fn main() {
    // Writing to a pipe whose reader has gone (`caudle ls | head`) ends the
    // process quietly, as it does for any command-line tool.
    #[cfg(unix)]
    unsafe {
        signal(13, 0);
    }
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

/// The names of the database's `rust type`s, whose values are not counted blocks.
fn handles(db: &Db) -> std::collections::HashSet<String> {
    db.defs.values().filter(|d| matches!(d.item.kind, ItemKind::RustType(_))).map(|d| d.item.name.clone()).collect()
}

/// For each definition id, a bit for each `mut` parameter of that function.
fn mut_params(db: &Db) -> Vec<u32> {
    let mut out = vec![0u32; db.defs.keys().next_back().map_or(0, |m| m + 1)];
    for d in db.defs.values() {
        let changes = match &d.item.kind {
            ItemKind::Fn(f) => f.changes(),
            ItemKind::RustFn { params, .. } => params.iter().map(|p| p.mutable).collect(),
            _ => continue,
        };
        out[d.id] = changes.iter().enumerate().filter(|(_, m)| **m).fold(0, |m, (i, _)| m | 1 << i);
    }
    out
}
