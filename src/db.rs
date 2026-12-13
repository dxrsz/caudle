//! The definition database: one stored definition per id, no source files.
//!
//! Invariant: every definition in the database type-checks against the
//! interfaces of the others. Every write is checked first and applied only
//! if the invariant still holds, so the database can always be run.
//!
//! On disk:
//!
//! * `defs/<id>.cdl`  the stored text of one definition, after an `@deps` line;
//!   this folder is the source of truth and is plain text for git
//! * `index`         one line per definition (id, hash, dependencies,
//!   signature), so a command reads bodies only when it needs them; it can
//!   always be rebuilt from `defs/`
//! * `lock`          an OS file lock: shared while reading, exclusive while writing
//! * `journal`       a write in progress; see `commit`

use crate::check::{check_item, Env};
use crate::print::{stored, Pr};
use crate::syntax::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

pub struct Def {
    pub id: usize,
    /// Until `loaded`, a function's body is empty: only the signature is known.
    pub item: Item,
    /// Names of the definitions whose interfaces this one relies on.
    pub deps: BTreeSet<String>,
    /// Hash of the stored text with definitions named by id.
    pub own: String,
    pub loaded: bool,
    /// Whether `item` has been resolved in this process (needed to run it).
    pub resolved: bool,
}

pub struct Db {
    pub dir: PathBuf,
    pub defs: BTreeMap<usize, Def>,
    pub names: HashMap<String, usize>,
    /// Held for the life of a writing command.
    _lock: std::cell::RefCell<Option<File>>,
    /// A dry run: a write is checked in full and then not made.
    pub dry: bool,
    /// The text being put was made by a command from what `show` prints:
    /// an error's line is given as the line of `caudle show NAME`.
    pub own_lines: bool,
}

pub fn hash(s: &str) -> String {
    let mut a: u64 = 0xcbf29ce484222325;
    let mut b: u64 = 0x84222325cbf29ce4;
    for &c in s.as_bytes() {
        a = (a ^ c as u64).wrapping_mul(0x100000001b3);
        b = (b ^ c as u64).wrapping_mul(0x100000001b3).rotate_left(29);
    }
    format!("{a:016x}{b:016x}")
}

fn io<T>(r: std::io::Result<T>, what: &Path) -> R<T> {
    r.map_err(|e| format!("{}: {e}", what.display()))
}

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}
const LOCK_SH: i32 = 1;
const LOCK_EX: i32 = 2;

/// Blocks until the lock is held. The OS releases it when the file is
/// closed, including when the process dies, so it cannot be left stuck.
fn lock(dir: &Path, exclusive: bool) -> R<File> {
    let path = dir.join("lock");
    let f = io(File::options().create(true).append(true).open(&path), &path)?;
    if unsafe { flock(f.as_raw_fd(), if exclusive { LOCK_EX } else { LOCK_SH }) } != 0 {
        return Err(format!("{}: cannot lock", path.display()));
    }
    Ok(f)
}

/// One compile of the cache at a time. Returns `None` if another is under
/// way and `wait` is false.
pub fn compile_lock(dir: &Path, wait: bool) -> R<Option<File>> {
    let path = dir.join("cache").join("lock");
    let f = io(File::options().create(true).append(true).open(&path), &path)?;
    const LOCK_NB: i32 = 4;
    if unsafe { flock(f.as_raw_fd(), LOCK_EX | if wait { 0 } else { LOCK_NB }) } != 0 {
        return if wait { Err(format!("{}: cannot lock", path.display())) } else { Ok(None) };
    }
    Ok(Some(f))
}

/// Test hook: `CAUDLE_CRASH=<point>` kills the process at that point of a write.
fn crash_point(name: &str) {
    if std::env::var("CAUDLE_CRASH").as_deref() == Ok(name) {
        std::process::exit(9);
    }
}

pub fn def_path(dir: &Path, id: usize) -> PathBuf {
    dir.join("defs").join(format!("{id}.cdl"))
}

/// Applies a journal: `put <id> <bytes>` + content, `del <id>`, `index <bytes>`
/// + content. Applying is idempotent, so it is safe to repeat after a crash.
fn apply_journal(dir: &Path, journal: &[u8]) -> R<()> {
    let mut at = 0;
    let mut step = 0;
    while at < journal.len() {
        let end = at + journal[at..].iter().position(|b| *b == b'\n').ok_or("journal is damaged")?;
        let line = std::str::from_utf8(&journal[at..end]).map_err(|_| "journal is damaged")?;
        at = end + 1;
        let mut words = line.split(' ');
        let (op, arg) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let mut content = |at: &mut usize| -> R<&[u8]> {
            let n: usize = words.next().unwrap_or(arg).parse().map_err(|_| "journal is damaged")?;
            let c = journal.get(*at..*at + n).ok_or("journal is damaged")?;
            *at += n;
            Ok(c)
        };
        match op {
            "put" => {
                let id: usize = arg.parse().map_err(|_| "journal is damaged")?;
                let path = def_path(dir, id);
                io(std::fs::write(&path, content(&mut at)?), &path)?;
            }
            "del" => {
                let id: usize = arg.parse().map_err(|_| "journal is damaged")?;
                match std::fs::remove_file(def_path(dir, id)) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
                    _ => {}
                }
            }
            "index" => {
                let path = dir.join("index");
                io(std::fs::write(&path, content(&mut at)?), &path)?;
            }
            _ => return Err("journal is damaged".into()),
        }
        step += 1;
        if step == 1 {
            crash_point("mid_apply");
        }
    }
    Ok(())
}

thread_local! {
    static PUT_RM: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Db {
    /// Opens the database. `write` keeps an exclusive lock until the process
    /// ends. Otherwise a shared lock is kept, so that the definitions read
    /// later belong with the index read now; a command that then runs for a
    /// long time gives it up with `unlock` once it has read what it needs.
    pub fn open(dir: &Path, write: bool) -> R<Db> {
        let defs_dir = dir.join("defs");
        io(std::fs::create_dir_all(&defs_dir), &defs_dir)?;
        io(std::fs::create_dir_all(dir.join("cache")), dir)?;
        let journal = dir.join("journal");
        let index = dir.join("index");
        let mut guard = lock(dir, write)?;
        // A journal means a write was cut short after it was made durable:
        // finish it. An index missing means it must be rebuilt. Both need
        // the exclusive lock.
        if journal.exists() || !index.exists() {
            if !write {
                drop(guard);
                guard = lock(dir, true)?;
            }
            if let Ok(bytes) = std::fs::read(&journal) {
                apply_journal(dir, &bytes)?;
                io(std::fs::remove_file(&journal), &journal)?;
            }
        }
        // A definition file newer than the index was changed by something
        // other than this tool (an editor, git). The index's hashes decide
        // which compiled code is current, so it must be rebuilt first.
        let indexed = std::fs::metadata(&index).and_then(|m| m.modified()).ok();
        let stale = indexed.is_some_and(|at| {
            std::fs::read_dir(&defs_dir).into_iter().flatten().flatten().any(|e| e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m > at))
        });
        if stale {
            if !write {
                drop(guard);
                guard = lock(dir, true)?;
            }
            let _ = std::fs::remove_file(&index);
        }
        let mut db = Db { dir: dir.to_path_buf(), defs: BTreeMap::new(), names: HashMap::new(), _lock: std::cell::RefCell::new(None), dry: false, own_lines: false };
        match std::fs::read_to_string(&index) {
            Ok(text) => db.read_index(&text)?,
            Err(_) => drop(db.rebuild_index()?),
        }
        *db._lock.borrow_mut() = Some(guard);
        Ok(db)
    }

    /// Reads every definition afresh from what is stored the next time it is
    /// needed. After a write, what is in memory is the text as submitted,
    /// whose line numbers are the submission's; a fault is reported against
    /// the stored form, as `caudle show` prints it.
    pub fn forget(&mut self) {
        for d in self.defs.values_mut() {
            d.loaded = false;
            d.resolved = false;
        }
    }

    /// Lets writers in. Nothing more may be read from the database's files
    /// through this handle afterwards.
    pub fn unlock(&self) {
        *self._lock.borrow_mut() = None;
    }

    fn read_index(&mut self, text: &str) -> R<()> {
        for line in text.lines() {
            let bad = || format!("index is damaged (delete {}/index to rebuild it): {line}", self.dir.display());
            let mut parts = line.splitn(4, '\t');
            let id: usize = parts.next().and_then(|s| s.parse().ok()).ok_or_else(bad)?;
            let own = parts.next().ok_or_else(bad)?.to_string();
            let deps = parts.next().ok_or_else(bad)?.split_whitespace().map(|s| s.to_string()).collect();
            let sig = parts.next().ok_or_else(bad)?;
            let src = if sig.starts_with("fn ") || sig.starts_with("rust fn ") || sig.starts_with("test ") { format!("{sig} {{}}") } else { sig.to_string() };
            let item = parse_items(&src).ok().and_then(|mut v| v.pop()).ok_or_else(bad)?;
            self.names.insert(item.name.clone(), id);
            self.defs.insert(id, Def { id, item, deps, own, loaded: false, resolved: false });
        }
        Ok(())
    }

    fn read_def(&self, id: usize) -> R<(Item, BTreeSet<String>)> {
        let path = def_path(&self.dir, id);
        let text = io(std::fs::read_to_string(&path), &path)?;
        let (head, body) = text.split_once('\n').unwrap_or((&text, ""));
        let Some(deps) = head.strip_prefix("@deps") else {
            return Err(format!("{}: missing @deps line", path.display()));
        };
        let mut items = parse_items(body).map_err(|e| format!("{}: {e}", path.display()))?;
        if items.len() != 1 {
            return Err(format!("{}: expected exactly one definition", path.display()));
        }
        // The file refers to other definitions by id. Everything else works
        // with names, so put the current names in.
        let mut item = items.pop().unwrap();
        let by_id = |n: &str| ref_id(n).and_then(|id| self.defs.get(&id)).map(|d| d.item.name.clone());
        map_names(&mut item, &by_id, false, None);
        let deps = deps.split_whitespace().map(|n| by_id(n).unwrap_or_else(|| n.to_string())).collect();
        Ok((item, deps))
    }

    /// Rebuilds the index from `defs/`, the source of truth.
    pub fn rebuild_index(&mut self) -> R<usize> {
        self.defs.clear();
        self.names.clear();
        let defs_dir = self.dir.join("defs");
        for ent in io(std::fs::read_dir(&defs_dir), &defs_dir)? {
            let path = io(ent, &defs_dir)?.path();
            let Some(id) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<usize>().ok()) else {
                continue;
            };
            let (item, deps) = self.read_def(id)?;
            if let Some(other) = self.names.insert(item.name.clone(), id) {
                return Err(format!("`{}` is stored twice (defs/{other}.cdl and defs/{id}.cdl)", item.name));
            }
            self.defs.insert(id, Def { id, item, deps, own: String::new(), loaded: true, resolved: false });
        }
        // That pass learned every definition's name. Read them again now that
        // references by id can be turned into those names.
        let ids: Vec<usize> = self.defs.keys().copied().collect();
        for id in &ids {
            let (item, deps) = self.read_def(*id)?;
            let d = self.defs.get_mut(id).unwrap();
            d.item = item;
            d.deps = deps;
        }
        for id in &ids {
            // From the file as it stands: a definition just read is not
            // checked yet, and prints a constant it uses by name, not by id.
            let path = def_path(&self.dir, *id);
            let text = io(std::fs::read_to_string(&path), &path)?;
            let own = self.own_hash_of(*id, &text);
            self.defs.get_mut(id).unwrap().own = own;
        }
        let path = self.dir.join("index");
        io(std::fs::write(&path, self.index_text()), &path)?;
        Ok(ids.len())
    }

    fn index_text(&self) -> String {
        let mut out = String::new();
        for d in self.defs.values() {
            let deps: Vec<&str> = d.deps.iter().map(|s| s.as_str()).collect();
            out.push_str(&format!("{}\t{}\t{}\t{}\n", d.id, d.own, deps.join(" "), stored().sig(&d.item)));
        }
        out
    }

    fn id_namer(&self) -> impl Fn(&str) -> String + '_ {
        |n: &str| match self.names.get(n) {
            Some(i) => format!("#{i}"),
            None => n.to_string(),
        }
    }

    /// Identifies a definition's stored content: its text as stored, read
    /// back, without its comment and under a fixed name, so that neither a
    /// rename nor how the definition was arrived at (just checked, or read
    /// from its file) changes it.
    fn own_hash(&self, id: usize) -> String {
        self.own_hash_of(id, &self.def_text(id))
    }

    fn own_hash_of(&self, id: usize, text: &str) -> String {
        let body = text.split_once('\n').map_or("", |p| p.1);
        match parse_items(body).ok().filter(|v| v.len() == 1).and_then(|mut v| v.pop()) {
            Some(mut item) => {
                item.name = "self".into();
                hash(&Pr { namer: &|n: &str| n.to_string(), py: false, doc: false, sugar: false, user: &|_| false }.item(&item))
            }
            None => {
                let namer = self.id_namer();
                hash(&Pr { namer: &namer, py: false, doc: false, sugar: false, user: &|_| false }.item(&self.defs[&id].item))
            }
        }
    }

    /// Reads the full stored text of the given definitions.
    pub fn load(&mut self, ids: &[usize]) -> R<()> {
        for id in ids {
            if !self.defs[id].loaded {
                let (item, _) = self.read_def(*id)?;
                let d = self.defs.get_mut(id).unwrap();
                d.item = item;
                d.loaded = true;
            }
        }
        Ok(())
    }

    pub fn get(&self, name: &str) -> R<&Def> {
        match self.names.get(name) {
            Some(id) => Ok(&self.defs[id]),
            None => Err(format!("no definition named `{name}`")),
        }
    }

    pub fn env(&self) -> Env {
        let mut env = Env::default();
        for d in self.defs.values() {
            env.add(d.id, &d.item);
        }
        env
    }

    /// Ids of the definitions that rely on the interface of `name`.
    pub fn dependents(&self, name: &str) -> Vec<usize> {
        self.defs.values().filter(|d| d.deps.contains(name)).map(|d| d.id).collect()
    }

    /// Loads and resolves the given definitions so they can be run or compiled.
    pub fn resolve(&mut self, ids: &[usize]) -> R<()> {
        self.load(ids)?;
        let env = self.env();
        for id in ids {
            let d = self.defs.get_mut(id).unwrap();
            if !d.resolved {
                d.deps = check_item(&mut d.item, &env)
                    .map_err(|e| format!("database is inconsistent: {} `{}`: {e}", d.item.kind_word(), d.item.name))?;
                d.resolved = true;
            }
        }
        Ok(())
    }

    /// The contents of a definition's file.
    /// How a definition is written when another refers to it: `#f12` for a
    /// function, `#T7` for a type. A rename then changes one file, the one
    /// that holds the name.
    fn reference(&self, name: &str) -> Option<String> {
        let id = self.names.get(name)?;
        let kind = match self.defs[id].item.kind {
            ItemKind::Fn(_) | ItemKind::RustFn { .. } | ItemKind::Context { .. } => 'f',
            _ => 'T',
        };
        Some(format!("#{kind}{id}"))
    }

    fn def_text(&self, id: usize) -> String {
        let d = &self.defs[&id];
        let own = d.item.name.as_str();
        let namer = |n: &str| if n == own { n.to_string() } else { self.reference(n).unwrap_or_else(|| n.to_string()) };
        // In id order, not name order: a rename must not reorder this line
        // in the files of the definitions that use the renamed one.
        let mut by_id: Vec<(usize, String)> =
            d.deps.iter().map(|n| (self.names.get(n).copied().unwrap_or(usize::MAX), self.reference(n).unwrap_or_else(|| n.clone()))).collect();
        by_id.sort();
        let deps: Vec<String> = by_id.into_iter().map(|(_, r)| r).collect();
        let pr = Pr { namer: &namer, py: false, doc: true, sugar: false, user: &|_| false };
        format!("@deps {}\n{}", deps.join(" "), pr.item(&d.item))
    }

    /// Makes a set of changes durable, all or nothing.
    ///
    /// Everything the write will do is first written to `journal.tmp`,
    /// flushed to disk, and renamed to `journal`. The rename is atomic: from
    /// that instant the write has happened, and before it nothing has. The
    /// files are then updated and the journal removed. A process that dies
    /// in between leaves the journal behind, and the next command to open
    /// the database finishes the job.
    fn commit(&mut self, written: &[usize], deleted: &[usize]) -> R<()> {
        if self.dry {
            return Ok(());
        }
        for id in written {
            let own = self.own_hash(*id);
            self.defs.get_mut(id).unwrap().own = own;
        }
        let mut j: Vec<u8> = Vec::new();
        for id in written {
            let text = self.def_text(*id);
            j.extend(format!("put {id} {}\n", text.len()).bytes());
            j.extend(text.bytes());
        }
        for id in deleted {
            j.extend(format!("del {id}\n").bytes());
        }
        let index = self.index_text();
        j.extend(format!("index {}\n", index.len()).bytes());
        j.extend(index.bytes());

        let tmp = self.dir.join("journal.tmp");
        let journal = self.dir.join("journal");
        let mut f = io(File::create(&tmp), &tmp)?;
        io(f.write_all(&j), &tmp)?;
        io(f.sync_all(), &tmp)?;
        crash_point("before_journal");
        io(std::fs::rename(&tmp, &journal), &journal)?;
        if let Ok(d) = File::open(&self.dir) {
            let _ = d.sync_all();
        }
        crash_point("after_journal");
        apply_journal(&self.dir, &j)?;
        io(std::fs::remove_file(&journal), &journal)
    }

    /// Adds or replaces definitions. All or nothing.
    /// `put --rm NAME`: what the next `put` also removes, in the same
    /// checked write.
    pub fn removing(names: &[String]) {
        PUT_RM.with(|r| *r.borrow_mut() = names.to_vec());
    }

    pub fn put(&mut self, text: &str) -> R<Vec<String>> {
        let mut remove: Vec<String> = PUT_RM.with(|r| std::mem::take(&mut *r.borrow_mut()));
        remove.sort();
        remove.dedup();
        for n in &remove {
            if n.starts_with("std::") && !crate::stdlib::INSTALLING.load(std::sync::atomic::Ordering::Relaxed) && std::env::var_os("CAUDLE_STD_DEV").is_none() {
                return Err(crate::stdlib::RESERVED.into());
            }
            let d = self.get(n).map_err(|e| format!("{e}\nnothing was changed"))?;
            if crate::rust::is_rust(&d.item) {
                return Err(format!("`{n}` is Rust: remove it with `caudle rm`, on its own\nnothing was changed"));
            }
        }
        let mut items = parse_items(text).map_err(|e| format!("syntax error, {e}\nnothing was changed"))?;
        let apart: Vec<(u32, usize)> = APART.with(|a| a.borrow().clone());
        // `derive json Name` lines, and every struct or enum here whose
        // derived functions are in the program already: those functions
        // are written (again) from the type as it now is, with those of
        // the types it holds that have none.
        {
            let mut work: Vec<(String, u32)> = crate::syntax::DERIVES.with(|d| std::mem::take(&mut *d.borrow_mut()));
            // (Only a definition that has been read has its comment.)
            let hooks: Vec<usize> = items.iter().filter(|i| matches!(i.kind, ItemKind::Struct(_) | ItemKind::Enum(_))).filter_map(|i| self.names.get(&crate::check::hook_name(&i.name, "to_json")).copied()).collect();
            self.load(&hooks)?;
            let derived = |db: &Db, f: &str| db.names.get(f).is_some_and(|id| db.defs[id].item.doc.first().is_some_and(|c| c.trim_start().starts_with(crate::derive::MARK)));
            for i in &items {
                if matches!(i.kind, ItemKind::Struct(_) | ItemKind::Enum(_)) && derived(self, &crate::check::hook_name(&i.name, "to_json")) {
                    work.push((i.name.clone(), i.line));
                }
            }
            let mut names: std::collections::HashSet<String> = self.names.keys().cloned().collect();
            names.extend(items.iter().map(|i| i.name.clone()));
            let mut done: Vec<String> = Vec::new();
            let mut extra = Vec::new();
            while let Some((name, line)) = work.pop() {
                if done.contains(&name) {
                    continue;
                }
                done.push(name.clone());
                let item = match items.iter().find(|i| i.name == name) {
                    Some(i) => i.clone(),
                    None => match self.names.get(&name) {
                        Some(id) => {
                            let id = *id;
                            self.load(&[id])?;
                            self.defs[&id].item.clone()
                        }
                        None => return Err(format!("line {line}: `derive json {name}`: there is no struct or enum `{name}`\nnothing was changed")),
                    },
                };
                let d = crate::derive::json(&item).map_err(|e| format!("line {line}: {e}\nnothing was changed"))?;
                let mut made = parse_items(&d.text).map_err(|e| format!("line {line}: `derive json {name}` wrote what does not read back ({e}): this is a fault in the tool\nnothing was changed"))?;
                for m in &mut made {
                    m.line = line;
                }
                extra.extend(made);
                // (A type it holds: derived too, unless the program has
                // functions for it that someone wrote.)
                for n in d.needs {
                    let Some(full) = lookup(&names, scope_of(&name), &n) else { continue };
                    let f = crate::check::hook_name(&full, "to_json");
                    if !names.contains(&f) {
                        work.push((full, line));
                    }
                }
            }
            items.retain(|i| !extra.iter().any(|x| x.name == i.name) || !i.doc.first().is_some_and(|c| c.trim_start().starts_with(crate::derive::MARK)));
            items.extend(extra);
        }
        if items.is_empty() {
            return Err("no definitions found in the input".into());
        }
        if !crate::stdlib::INSTALLING.load(std::sync::atomic::Ordering::Relaxed) && std::env::var_os("CAUDLE_STD_DEV").is_none() && items.iter().any(|i| i.name.starts_with("std::") && !matches!(i.kind, ItemKind::Test(_))) {
            return Err(crate::stdlib::RESERVED.into());
        }
        // Names as written are relative to the definition's scope. From here
        // on every name is the full path, which is what the checker, the
        // stored form and every other command work with. This comes first:
        // whether an interface has changed is a question about full names.
        let mut all: std::collections::HashSet<String> = self.names.keys().filter(|n| !remove.contains(n)).cloned().collect();
        if let Some(both) = items.iter().find(|i| remove.contains(&i.name)) {
            return Err(format!("`{}` is in the input and after `--rm` too: one or the other\nnothing was changed", both.name));
        }
        all.extend(items.iter().map(|i| i.name.clone()));
        // A `match` whose arms name constants is the `if` chain that compares
        // with each, as one on numbers or text is.
        let is_const = |i: &Item| matches!(i.kind, ItemKind::Context { constant: true, .. });
        let mut consts: std::collections::HashSet<String> = self.defs.values().filter(|d| is_const(&d.item)).map(|d| d.item.name.clone()).collect();
        consts.retain(|n| !items.iter().any(|i| i.name == *n && !is_const(i)));
        consts.extend(items.iter().filter(|i| is_const(i)).map(|i| i.name.clone()));
        if !consts.is_empty() {
            for item in items.iter_mut() {
                let scope = scope_of(&item.name).to_string();
                // (Where a variable has the name, the arm is not the constant.)
                let locals = locals_of(item);
                let named = |n: &str| !locals.iter().any(|l| l == n) && lookup(&all, &scope, n).is_some_and(|full| consts.contains(&full));
                if let ItemKind::Fn(f) | ItemKind::Test(f) = &mut item.kind {
                    const_arms(&mut f.body, &named).map_err(|e| format!("error in `{}`: {e}\nnothing was changed", item.name))?;
                }
            }
        }
        for item in items.iter_mut() {
            let scope = scope_of(&item.name).to_string();
            // (A name is a variable only where that variable is in scope.)
            let resolve = |n: &str| {
                if BOUND.with(|b| b.borrow().iter().any(|l| l == n)) {
                    return None;
                }
                // (`::name` where a variable has that name keeps its mark.)
                if n.strip_prefix("::").is_some_and(|top| BOUND.with(|b| b.borrow().iter().any(|l| l == top))) {
                    return None;
                }
                lookup(&all, &scope, n).filter(|full| full != n)
            };
            map_names(item, &resolve, false, None);
        }
        let total = self.defs.len();
        let mut next = self.defs.keys().next_back().map_or(0, |m| m + 1);
        let mut submitted: Vec<(usize, &'static str)> = Vec::new();
        let mut changed: Vec<String> = Vec::new();
        for item in items {
            if submitted.iter().any(|(id, _)| self.defs[id].item.name == item.name) {
                let first = self.defs.values().find(|d| d.item.name == item.name).map_or(0, |d| d.item.line);
                return Err(format!("`{}` is defined twice in the input, at line {first} and at line {}\nnothing was changed", item.name, item.line));
            }
            let pr = stored();
            match self.names.get(&item.name).copied() {
                Some(id) => {
                    let d = self.defs.get_mut(&id).unwrap();
                    let note = if pr.interface(&d.item) != pr.interface(&item) {
                        changed.push(item.name.clone());
                        "replaced, interface changed"
                    } else {
                        "replaced, interface unchanged"
                    };
                    // (A long definition replaced by a few lines: perhaps a
                    // placeholder of the same name left in a file.)
                    let was = std::fs::read_to_string(def_path(&self.dir, id)).map_or(0, |t| t.lines().count().saturating_sub(1));
                    let now = pr.item(&item).lines().count();
                    if was >= 12 && now * 4 <= was {
                        eprintln!("note: `{}` goes from {was} lines to {now}", item.name);
                    }
                    d.item = item;
                    d.loaded = true;
                    submitted.push((id, note));
                }
                None => {
                    self.names.insert(item.name.clone(), next);
                    let d = Def { id: next, item, deps: BTreeSet::new(), own: String::new(), loaded: true, resolved: false };
                    self.defs.insert(next, d);
                    submitted.push((next, "added"));
                    next += 1;
                }
            }
        }
        let mut todo: BTreeSet<usize> = submitted.iter().map(|s| s.0).collect();
        let mut rechecked = BTreeSet::new();
        // (What a type holds decides what can be done with it, compared
        // for one: so the users of a type that holds a changed type are
        // looked at again too.)
        // (What is removed with this write: whatever used it is looked at
        // again, and must have stopped.)
        let mut gone: Vec<usize> = Vec::new();
        let mut gone_report: Vec<String> = Vec::new();
        let mut still: Vec<String> = Vec::new();
        for n in &remove {
            let users: Vec<String> = self
                .dependents(n)
                .into_iter()
                .filter(|id| !submitted.iter().any(|s| s.0 == *id))
                .filter_map(|id| self.defs.get(&id).map(|d| d.item.name.clone()))
                .filter(|u| !remove.contains(u))
                .collect();
            if !users.is_empty() {
                still.push(format!("`{n}` is still used by: {} (give each again without it in this write, or remove it too with another `--rm`)", users.join(", ")));
            }
        }
        if !still.is_empty() {
            still.push("nothing was changed".into());
            return Err(still.join("\n"));
        }
        for n in &remove {
            let id = self.names[n];
            self.load(&[id])?;
            gone_report.push(format!("ok  {} (removed)", stored().sig(&self.defs[&id].item)));
            self.defs.remove(&id);
            self.names.remove(n);
            todo.remove(&id);
            rechecked.remove(&id);
            gone.push(id);
        }
        let mut names: Vec<String> = changed.iter().cloned().collect();
        let mut seen: BTreeSet<String> = names.iter().cloned().collect();
        while let Some(name) = names.pop() {
            for id in self.dependents(&name) {
                self.load(&[id])?;
                let item = &self.defs[&id].item;
                if matches!(item.kind, ItemKind::Struct(_) | ItemKind::Enum(_)) && seen.insert(item.name.clone()) {
                    names.push(item.name.clone());
                }
                if todo.insert(id) {
                    rechecked.insert(id);
                }
            }
        }
        let todo: Vec<usize> = todo.into_iter().collect();
        self.load(&todo)?;
        crate::check::NOTES.lock().unwrap().clear();
        let env = self.env();
        let mut errors = Vec::new();
        // A stored definition is kept with every operation named exactly
        // (`@map_get(m, k)` for `m[k]`), which a change of types elsewhere
        // can make wrong where what was written is still right (`m` is now
        // a list). So one that no longer checks is read again as `caudle
        // show` prints it, which is what resubmitting it unchanged would do.
        let mut written: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
        for id in &rechecked {
            let item = relative(&all, &self.defs[id].item);
            let scope = crate::syntax::scope_of(&item.name).to_string();
            let user = |n: &str| self.lookup(&scope, n).is_some_and(|f| f != "std::unique");
            written.insert(*id, crate::print::Pr { user: &user, ..crate::print::short() }.item(&item));
        }
        for id in &todo {
            let d = self.defs.get_mut(id).unwrap();
            // For a stored definition, how `caudle show` prints it, taken before
            // checking: a check that fails can leave it half rewritten.
            let shown = if rechecked.contains(id) { crate::print::short().item(&relative(&all, &d.item)) } else { String::new() };
            match check_item(&mut d.item, &env) {
                Ok(deps) => {
                    d.deps = deps;
                    d.resolved = true;
                }
                Err(e) => {
                    // (Only where the fault is in how an item is reached,
                    // `m[k]` on what is now a list or the reverse, and the
                    // text holds no conversion of numbers: `caudle show`
                    // writes those out where they were worked out, and read
                    // again after a second change they would stay, changing
                    // what the definition means.)
                    let index = ["`map_get`", "`map_set`", "`list_get`", "`list_set`", "`get`", "`set`"].iter().any(|n| e.contains(n));
                    let again = written.get(id).filter(|text| index && !text.contains("float(") && !text.contains("int(") && !text.contains("big(")).and_then(|text| parse_items(text).ok()).filter(|v| v.len() == 1).and_then(|mut v| {
                        let mut item = v.pop().unwrap();
                        if item.name != d.item.name || item.kind_word() != d.item.kind_word() {
                            return None;
                        }
                        check_item(&mut item, &env).ok().map(|deps| (item, deps))
                    });
                    if let Some((item, deps)) = again {
                        d.item = item;
                        d.deps = deps;
                        d.resolved = true;
                        continue;
                    }
                    let why = if rechecked.contains(id) {
                        " (stored; it uses an interface this write changes, so resubmit it in the same write; line numbers are those of `caudle show`)"
                    } else {
                        ""
                    };
                    let (first, docs) = (d.item.line as usize, d.item.doc.len());
                    for line in e.lines() {
                        let at = line.strip_prefix("line ").and_then(|l| l.split_once(':')).and_then(|(n, rest)| Some((n.parse::<usize>().ok()?, rest)));
                        let own = match at {
                            Some((n, rest)) if self.own_lines && !rechecked.contains(id) && n >= first => {
                                format!("line {} of `caudle show {}`:{rest}", n - first + 1 + docs, d.item.name)
                            }
                            _ => line.to_string(),
                        };
                        let line = own.as_str();
                        errors.push(format!("error in {} `{}`{why}: {line}", d.item.kind_word(), d.item.name));
                        // For a stored definition, show the line itself.
                        let n = line.strip_prefix("line ").and_then(|l| l.split(':').next()?.parse::<usize>().ok());
                        if let Some(src) = n.and_then(|n| shown.lines().nth(n.wrapping_sub(1))) {
                            errors.push(format!("    {} | {}", n.unwrap(), src.trim()));
                        }
                    }
                }
            }
        }
        if !errors.is_empty() {
            errors.push("nothing was changed".into());
            return Err(errors.join("\n"));
        }
        // What is about to be stored must read back as exactly itself. If it
        // does not, the checker has accepted something the printer and parser
        // do not agree on, and storing it would leave a database that cannot
        // be opened. That is a bug in caudle, so refuse here, where it costs
        // nothing, and say so.
        for id in &todo {
            let d = &self.defs[id];
            let text = stored().item(&d.item);
            let again = parse_items(&text).ok().filter(|v| v.len() == 1).and_then(|mut v| {
                let mut item = v.pop().unwrap();
                check_item(&mut item, &env).ok().map(|_| stored().item(&item))
            });
            if again.as_deref() != Some(text.as_str()) {
                return Err(format!(
                    "{} `{}` was accepted but its stored form does not read back; this is a bug in caudle, please report it with the definition\n  stored form:\n{}\nnothing was changed",
                    d.item.kind_word(),
                    d.item.name,
                    text.lines().map(|l| format!("    {l}\n")).collect::<String>()
                ));
            }
        }
        // A definition submitted again with nothing different is left alone.
        let write: Vec<usize> = todo
            .iter()
            .copied()
            .filter(|id| {
                let now = self.def_text(*id);
                let stored = std::fs::read_to_string(def_path(&self.dir, *id)).ok();
                // The same text, or the same definition set out differently
                // (an older version of this tool wrote lists on one line).
                stored.as_deref() != Some(now.as_str()) && stored.as_deref().and_then(reprint).as_deref() != Some(now.as_str())
            })
            .collect();
        // Rust is checked by the Rust compiler, before anything is stored.
        if write.iter().any(|id| crate::rust::is_rust(&self.defs[id].item)) {
            crate::rust::verify(self).map_err(|e| format!("{e}\nnothing was changed"))?;
        }
        if !write.is_empty() || !gone.is_empty() {
            self.commit(&write, &gone)?;
        }
        let mut report: Vec<String> = submitted
            .iter()
            .filter(|(id, _)| write.contains(id))
            .map(|(id, note)| format!("ok  {} ({note})", stored().sig(&self.defs[id].item)))
            .collect();
        report.extend(gone_report);
        // (One line for them all: a file with section headings has many.)
        if let [(line, n)] = apart.as_slice() {
            let which = if *n == 1 { format!("the comment on line {line} is") } else { format!("the {n} comment lines from line {line} are") };
            report.push(format!("note: {which} not directly above a definition (a blank line, a `scope` line or the end of the input comes first), so not kept: a definition's documentation is the comment directly above it"));
        } else if !apart.is_empty() {
            let lines: Vec<String> = apart.iter().map(|(line, _)| line.to_string()).collect();
            report.push(format!("note: {} comments (line {}) are not directly above a definition, so not kept", apart.len(), lines.join(", line ")));
        }
        // Remarks from checking what was submitted (not what was merely
        // rechecked, which the submitter did not write).
        let notes: Vec<(String, String)> = std::mem::take(&mut *crate::check::NOTES.lock().unwrap());
        for (id, _) in &submitted {
            let name = &self.defs[id].item.name;
            // A definition is checked as submitted and again as stored, and
            // the two count lines differently: one remark, the first.
            let mine: Vec<&String> = notes.iter().filter(|(n, _)| n == name).map(|(_, note)| note).collect();
            let plain = |note: &String| -> String { note.chars().filter(|c| !c.is_ascii_digit()).collect() };
            let half = mine.len() / 2;
            if mine.len() % 2 == 0 && (0..half).all(|i| plain(mine[i]) == plain(mine[half + i])) {
                // Said twice over: each remark of the first check, once.
                for note in &mine[..half] {
                    report.push(format!("note: in `{name}`, {note}"));
                }
                continue;
            }
            let mut said: Vec<String> = Vec::new();
            for note in mine {
                let same = plain(note);
                if !said.contains(&same) {
                    said.push(same);
                    report.push(format!("note: in `{name}`, {note}"));
                }
            }
        }
        // A new function named like a built-in changes what that name means
        // around it. Legal, and worth saying at the moment it happens.
        for (id, note) in &submitted {
            let item = &self.defs[id].item;
            let short = leaf(&item.name);
            if *note == "added" && matches!(item.kind, ItemKind::Fn(_) | ItemKind::RustFn { .. }) && crate::check::is_builtin(short) {
                let scope = scope_of(&item.name);
                let place = if scope.is_empty() { "everywhere".to_string() } else { format!("in `{scope}` and the scopes inside it") };
                report.push(format!("note: `{}` now takes the place of the built-in `{short}` {place}; there, write `@{short}(...)` for the built-in", item.name));
            }
        }
        let same = submitted.iter().filter(|(id, _)| !write.contains(id)).count();
        if same > 0 {
            report.push(format!("{same} definition(s) submitted are the same as stored: unchanged"));
        }
        if !rechecked.is_empty() {
            let names: Vec<&str> = rechecked.iter().map(|id| self.defs[id].item.name.as_str()).collect();
            let more = if names.len() > 12 { format!(", and {} more", names.len() - 12) } else { String::new() };
            let shown = names[..names.len().min(12)].join(", ");
            report.push(format!("rechecked {} dependent(s): {shown}{more}", names.len()));
        }
        report.push(format!("checked {} of {} definitions", todo.len(), total.max(self.defs.len())));
        Ok(report)
    }

    pub fn rm(&mut self, names: &[String]) -> R<()> {
        let mut ids = Vec::new();
        for n in names {
            ids.push(self.get(n)?.id);
        }
        let mut errors = Vec::new();
        for n in names {
            let users: Vec<&str> = self
                .dependents(n)
                .iter()
                .filter(|id| !ids.contains(id))
                .map(|id| self.defs[id].item.name.as_str())
                .collect();
            if !users.is_empty() {
                errors.push(format!("`{n}` is still used by: {} (to remove it together with new code that no longer uses it: `caudle put --rm {n} FILE`)", users.join(", ")));
            }
        }
        if !errors.is_empty() {
            errors.push("nothing was changed".into());
            return Err(errors.join("\n"));
        }
        let mut rust = false;
        for id in &ids {
            let d = self.defs.remove(id).unwrap();
            self.names.remove(&d.item.name);
            rust |= crate::rust::is_rust(&d.item);
        }
        if rust {
            // Removing a crate or a Rust type can break Rust that used it.
            crate::rust::verify(self).map_err(|e| format!("{e}\nnothing was changed"))?;
        }
        self.commit(&[], &ids)
    }

    /// Renames a definition and every reference to it. Returns how many
    /// stored definitions were rewritten.
    pub fn mv(&mut self, old: &str, new: &str) -> R<usize> {
        self.mv_many(&[(old.to_string(), new.to_string())])
    }

    /// The definitions in a scope and in the scopes inside it.
    pub fn in_scope(&self, scope: &str) -> Vec<String> {
        let mut names: Vec<String> = self.names.keys().filter(|n| within(n, scope)).cloned().collect();
        names.sort();
        names
    }

    /// Renames several definitions in one write. Used to move a scope.
    pub fn mv_many(&mut self, pairs: &[(String, String)]) -> R<usize> {
        let mut ids = Vec::new();
        for (old, new) in pairs {
            let id = self.get(old)?.id;
            let taken = self.names.contains_key(new) && !pairs.iter().any(|(o, _)| o == new);
            if KEYWORDS.contains(&new.as_str()) && !matches!(new.as_str(), "text" | "list" | "map" | "bool") {
                return Err(format!("`{new}` is a word of the language, so nothing can be named that"));
            }
            if taken || pairs.iter().filter(|(_, n)| n == new).count() > 1 {
                return Err(format!("the name `{new}` is taken"));
            }
            let ok = check_path(new, true).is_ok()
                && leaf(new).as_bytes()[0].is_ascii_uppercase() == leaf(old).as_bytes()[0].is_ascii_uppercase();
            if !ok {
                return Err(format!("`{new}` is not a valid name for a {}", self.defs[&id].item.kind_word()));
            }
            if matches!(self.defs[&id].item.kind, ItemKind::Crate(_)) {
                return Err(format!("`{old}` is a crate; its name is the crate's and cannot be changed"));
            }
            ids.push(id);
        }
        let mut touched: Vec<usize> = pairs.iter().flat_map(|(old, _)| self.dependents(old)).collect();
        touched.extend(&ids);
        touched.sort();
        touched.dedup();
        self.load(&touched)?;
        // If a function being rewritten has a variable called `new`, its uses
        // of the definition would turn into uses of that variable.
        for (_, new) in pairs {
            for t in &touched {
                if locals_of(&self.defs[t].item).iter().any(|l| l == new) {
                    return Err(format!(
                        "`{}` has a variable called `{new}`, which would hide the renamed definition there; choose another name",
                        self.defs[t].item.name
                    ));
                }
            }
        }
        // Likewise a type parameter called `new`: the type would be read as
        // the parameter.
        for (_, new) in pairs {
            for t in &touched {
                let item = &self.defs[t].item;
                let tparams = match &item.kind {
                    ItemKind::Fn(f) | ItemKind::Test(f) => f.tparams.clone(),
                    ItemKind::Struct(fields) => crate::syntax::struct_tparams(fields),
                    ItemKind::Enum(variants) => crate::syntax::enum_tparams(variants),
                    _ => Vec::new(),
                };
                if tparams.iter().any(|p| p == leaf(new)) {
                    return Err(format!("`{}` has a type parameter called `{}`, which would hide the renamed definition there; choose another name", item.name, leaf(new)));
                }
            }
        }
        let rename = |n: &str| pairs.iter().find(|(old, _)| old == n).map(|(_, new)| new.clone());
        // A function with a variable that has a definition's old name means
        // the variable by it. Only a name at the top level can be one.
        let skip = pairs.iter().map(|(old, _)| old.as_str()).find(|old| !old.contains("::"));
        // (A use written `::name` holds the name itself, so its file changes too.)
        let mut marked = Vec::new();
        for t in &touched {
            let d = self.defs.get_mut(t).unwrap();
            MARKED.with(|m| m.set(false));
            map_names(&mut d.item, &rename, true, skip);
            if MARKED.with(|m| m.get()) && !ids.contains(t) {
                marked.push(*t);
            }
            for (old, new) in pairs {
                if d.deps.remove(old) {
                    d.deps.insert(new.clone());
                }
            }
        }
        for (old, _) in pairs {
            self.names.remove(old);
        }
        for ((_, new), id) in pairs.iter().zip(&ids) {
            self.names.insert(new.clone(), *id);
        }
        // Other definitions refer to these by id, so only their own files,
        // which hold the names, are rewritten. Resolve them first so that the
        // functions they use as values are written by id too.
        for id in &ids {
            self.defs.get_mut(id).unwrap().resolved = false;
        }
        self.resolve(&ids)?;
        // (`str` of a whole value holds the names of the types in it, for
        // the runtime to write: a user with one is worked out again.)
        for t in &touched {
            if !ids.contains(t) && stored().item(&self.defs[t].item).contains("@any_to_text(") {
                self.defs.get_mut(t).unwrap().resolved = false;
                self.resolve(&[*t])?;
                if !marked.contains(t) {
                    marked.push(*t);
                }
            }
        }
        let written: Vec<usize> = ids.iter().chain(&marked).copied().collect();
        self.commit(&written, &[])?;
        Ok(ids.len())
    }

    /// A definition with the names in it written as they would be from its
    /// own scope: the form `show` prints and `put` reads.
    pub fn shown(&self, id: usize) -> Item {
        let all: std::collections::HashSet<String> = self.names.keys().cloned().collect();
        relative(&all, &self.defs[&id].item)
    }

    /// What `name` means when written in `scope`.
    pub fn lookup(&self, scope: &str, name: &str) -> Option<String> {
        let mut s = scope;
        if let Some(top) = name.strip_prefix("::") {
            return self.names.contains_key(top).then(|| top.to_string());
        }
        loop {
            let full = if s.is_empty() { name.to_string() } else { format!("{s}::{name}") };
            if self.names.contains_key(&full) {
                return Some(full);
            }
            if s.is_empty() {
                // Not the program's own: the standard library's, if it has one.
                let std = format!("std::{name}");
                return self.names.contains_key(&std).then_some(std);
            }
            s = scope_of(s);
        }
    }

    /// Identifies the compiled form of a function. It covers the function's
    /// own text and the interfaces it relies on, with every definition named
    /// by id: editing another function's body, or renaming anything, leaves
    /// it unchanged.
    pub fn key(&self, id: usize, salt: &str) -> String {
        let namer = self.id_namer();
        let pr = Pr { namer: &namer, py: false, doc: false, sugar: false, user: &|_| false };
        let d = &self.defs[&id];
        // The id is part of it: two functions with the same text are still
        // two functions, each compiled under its own symbol.
        let mut s = format!("{salt}\n{id}\n{}\n", d.own);
        let mut deps: Vec<usize> = d.deps.iter().filter_map(|n| self.names.get(n).copied()).collect();
        deps.sort();
        for dep in deps {
            s.push_str(&format!("{dep}: {}\n", pr.interface(&self.defs[&dep].item)));
        }
        hash(&s)
    }

    /// The program's functions: its own, and those of the standard library
    /// that its definitions use, directly or through each other.
    pub fn fn_ids(&self) -> Vec<usize> {
        let mut used = BTreeSet::new();
        let mut todo: Vec<usize> = self.defs.values().filter(|d| !d.item.name.starts_with("std::")).map(|d| d.id).collect();
        while let Some(id) = todo.pop() {
            if used.insert(id) {
                if let Some(d) = self.defs.get(&id) {
                    todo.extend(d.deps.iter().filter_map(|n| self.names.get(n).copied()));
                }
            }
        }
        self.defs.values().filter(|d| matches!(d.item.kind, ItemKind::Fn(_)) && used.contains(&d.id)).map(|d| d.id).collect()
    }
}

/// A stored definition file as this version of the tool would write it.
fn reprint(file: &str) -> Option<String> {
    let (head, body) = file.split_once('\n')?;
    let mut deps: Vec<&str> = head.strip_prefix("@deps")?.split_whitespace().collect();
    deps.sort_by_key(|d| ref_id(d).unwrap_or(usize::MAX));
    let mut items = parse_items(body).ok()?;
    if items.len() != 1 {
        return None;
    }
    let item = items.pop()?;
    Some(format!("@deps {}\n{}", deps.join(" "), stored().item(&item)))
}

/// What `name` means when written in `scope`: the nearest definition of that
/// name, looking in the scope itself and then in each scope around it.
/// `::name` looks only at the top level.
pub fn lookup(all: &std::collections::HashSet<String>, scope: &str, name: &str) -> Option<String> {
    if let Some(top) = name.strip_prefix("::") {
        return all.contains(top).then(|| top.to_string());
    }
    let mut s = scope;
    loop {
        let full = if s.is_empty() { name.to_string() } else { format!("{s}::{name}") };
        if all.contains(&full) {
            return Some(full);
        }
        if s.is_empty() {
            let std = format!("std::{name}");
            return all.contains(&std).then_some(std);
        }
        s = scope_of(s);
    }
}

/// The parameters and variables of a function; nothing for other kinds.
pub fn locals_of(item: &Item) -> Vec<String> {
    let (ItemKind::Fn(f) | ItemKind::Test(f)) = &item.kind else { return Vec::new() };
    let mut locals: Vec<&str> = f.params.iter().map(|p| p.name.as_str()).collect();
    local_names(&f.body, &mut locals);
    locals.into_iter().map(|s| s.to_string()).collect()
}

/// A copy of `item` in which each name of another definition is the
/// shortest that means the same from the item's own scope.
pub fn relative(all: &std::collections::HashSet<String>, item: &Item) -> Item {
    let mut out = item.clone();
    let scope = scope_of(&item.name).to_string();
    let bound = |n: &str| BOUND.with(|b| b.borrow().iter().any(|l| l == n));
    let shorten = |n: &str| {
        // A variable in scope hides a definition of the same name, so this is the variable.
        if bound(n) || !all.contains(n) {
            return None;
        }
        let parts: Vec<&str> = n.split("::").collect();
        for k in (0..parts.len()).rev() {
            let short = parts[k..].join("::");
            if k + 1 == parts.len() && bound(&short) {
                continue;
            }
            if lookup(all, &scope, &short).as_deref() == Some(n) {
                return (short != n).then_some(short);
            }
        }
        Some(format!("::{n}"))
    };
    map_names(&mut out, &shorten, false, None);
    out
}

/// A copy of `item` with every name in full, as it is stored, except that
/// a full name which would be read from the item's scope as a nearer
/// definition is written from the top: `::name`.
pub fn explicit(all: &std::collections::HashSet<String>, item: &Item) -> Item {
    let mut out = item.clone();
    let scope = scope_of(&item.name).to_string();
    let top = |n: &str| {
        if !all.contains(n) || BOUND.with(|b| b.borrow().iter().any(|l| l == n)) {
            return None;
        }
        (lookup(all, &scope, n).as_deref() != Some(n)).then(|| format!("::{n}"))
    };
    map_names(&mut out, &top, false, None);
    out
}

/// From a name to what replaces it, if anything does.
type Map<'a> = &'a dyn Fn(&str) -> Option<String>;

thread_local! {
    /// Whether a name carrying the mark `::` has been given a new name.
    static MARKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `map` for a value's name, which may carry the mark `::` of a top-level
/// definition hidden by a variable.
fn map_value(map: Map, n: &str) -> Option<String> {
    match n.strip_prefix("::") {
        Some(top) if map(n).is_none() => map(top).map(|to| {
            MARKED.with(|m| m.set(true));
            format!("::{to}")
        }),
        _ => map(n),
    }
}

fn rename_ty(t: &mut Ty, map: Map) {
    match t {
        Ty::Result(t, e) => {
            rename_ty(t, map);
            rename_ty(e, map);
        }
        Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => rename_ty(t, map),
        Ty::Var(..) => {}
        Ty::Fn(ps, r) => {
            ps.iter_mut().for_each(|t| rename_ty(t, map));
            rename_ty(r, map);
        }
        Ty::Map(k, v) => {
            rename_ty(k, map);
            rename_ty(v, map);
        }
        Ty::Tuple(ts) => ts.iter_mut().for_each(|t| rename_ty(t, map)),
        Ty::Struct(n) => {
            if let Some(to) = map(n) {
                *n = to;
            }
        }
        Ty::Of(n, args) => {
            if let Some(to) = map(n) {
                *n = to;
            }
            args.iter_mut().for_each(|t| rename_ty(t, map));
        }
        _ => {}
    }
}

pub fn rename_expr(e: &mut Expr, map: Map, values: bool) {
    rename_ty(&mut e.ty, map);
    match &mut e.kind {
        EK::Local(n, _) => {
            // A function used as a value is written as a bare name.
            // (Not `none`, which as a value is the option that holds nothing.)
            if let (true, Some(to), false) = (values || n.starts_with("::"), map_value(map, n), n == "none") {
                *n = to;
            }
        }
        EK::Call(n, args, _) => {
            if let (true, Some(to)) = (values || n.starts_with("::"), map_value(map, n)) {
                *n = to;
            }
            args.iter_mut().for_each(|a| rename_expr(a, map, values));
        }
        EK::Field(o, _, _) => rename_expr(o, map, values),
        EK::Index(l, i) => {
            rename_expr(l, map, values);
            rename_expr(i, map, values);
        }
        EK::Bin(_, l, r) => {
            rename_expr(l, map, values);
            rename_expr(r, map, values);
        }
        EK::Neg(v) | EK::Not(v) => rename_expr(v, map, values),
        EK::StructLit(n, fields) => {
            if let Some(to) = map(n) {
                *n = to;
            }
            fields.iter_mut().for_each(|f| rename_expr(&mut f.1, map, values));
        }
        EK::ListLit(items) => items.iter_mut().for_each(|a| rename_expr(a, map, values)),
        EK::MapLit(entries) => entries.iter_mut().for_each(|(k, v)| {
            rename_expr(k, map, values);
            rename_expr(v, map, values);
        }),
        EK::Variant(n, _, args, _) => {
            if let Some(to) = map(n) {
                *n = to;
            }
            args.iter_mut().for_each(|a| rename_expr(a, map, values));
        }
        EK::IfElse(c, a, b) => {
            rename_expr(c, map, values);
            rename_expr(a, map, values);
            rename_expr(b, map, values);
        }
        EK::Match(s) => rename_block(std::slice::from_mut(&mut **s), map, values),
        EK::FnRef(n, _) => {
            if let (true, Some(to)) = (values || n.starts_with("::"), map_value(map, n)) {
                *n = to;
            }
        }
        EK::Tuple(parts) => parts.iter_mut().for_each(|a| rename_expr(a, map, values)),
        EK::Try(v) => rename_expr(v, map, values),
        EK::Jump(_) => {}
        EK::Leave(v) => {
            if let Some(v) = v {
                rename_expr(v, map, values)
            }
        }
        EK::Lambda(l) => {
            for p in l.params.iter_mut() {
                if let Some(t) = &mut p.1 {
                    rename_ty(t, map);
                }
            }
            for c in l.captures.iter_mut() {
                rename_expr(&mut c.1, map, values);
            }
            let outer = bound_len();
            l.params.iter().for_each(|p| bind(&p.0));
            rename_expr(&mut l.body, map, values);
            unbind(outer);
        }
        EK::Context(n, _, _) => {
            if let (true, Some(to)) = (values || n.starts_with("::"), map_value(map, n)) {
                *n = to;
            }
        }
        EK::Int(_) | EK::Hex(..) | EK::Float(_) | EK::Char(_) | EK::Bool(_) | EK::Str(..) | EK::Flag(_) => {}
    }
}

/// Rewrites each `match` whose arms all name constants into the `if` chain
/// that compares its subject with each.
fn const_arms(body: &mut [Stmt], named: &dyn Fn(&str) -> bool) -> R<()> {
    fn is(arms: &[Arm], mutable: bool, named: &dyn Fn(&str) -> bool) -> bool {
        !mutable && !arms.is_empty() && arms.iter().all(|a| a.binds.is_empty() && named(&a.variant))
    }
    fn same(subject: &Expr, arm: &Arm) -> Expr {
        let name = Expr { kind: EK::Local(arm.variant.clone(), 0), ty: Ty::Unit, line: arm.line };
        Expr { kind: EK::Bin(Op::Eq, Box::new(subject.clone()), Box::new(name)), ty: Ty::Unit, line: arm.line }
    }
    fn call(subject: &Expr) -> R<()> {
        if crate::syntax::has_call(subject) {
            return Err(format!("line {}: a `match` on constants compares its subject with each arm, so the subject cannot hold a call. Put it in a variable first: `let v = ...` then `match v {{ ... }}`", subject.line));
        }
        Ok(())
    }
    let mut problem = None;
    crate::refactor::each_expr(body, &mut |e| {
        let EK::Match(st) = &mut e.kind else { return };
        let line = st.line;
        let SK::Match { subject, arms, els, mutable } = &mut st.kind else { return };
        if !is(arms, *mutable, named) {
            return;
        }
        if let Err(err) = call(subject) {
            problem = Some(err);
            return;
        }
        let one = |b: &mut Vec<Stmt>| match (b.len(), b.pop().map(|s| s.kind)) {
            (1, Some(SK::Expr(v))) => Some(v),
            _ => None,
        };
        let Some(mut rest) = els.as_mut().and_then(one) else {
            problem = Some(format!("line {line}: a `match` on constants, used as a value, needs an `else {{ ... }}` arm that is one expression"));
            return;
        };
        for arm in arms.iter_mut().rev() {
            let cond = same(subject, arm);
            let Some(v) = one(&mut arm.body) else {
                problem = Some(format!("line {}: an arm of a `match` on constants, used as a value, is one expression", arm.line));
                return;
            };
            rest = Expr { kind: EK::IfElse(Box::new(cond), Box::new(v), Box::new(rest)), ty: Ty::Unit, line: arm.line };
        }
        *e = rest;
    });
    if let Some(p) = problem {
        return Err(p);
    }
    const_arms_only(body, named)
}

fn const_arms_only(body: &mut [Stmt], named: &dyn Fn(&str) -> bool) -> R<()> {
    // (Expressions were all visited from the top; only statements remain.)
    for s in body.iter_mut() {
        match &mut s.kind {
            SK::If(_, a, b) => {
                const_arms_only(a, named)?;
                const_arms_only(b, named)?;
            }
            SK::While(_, b) | SK::For { body: b, .. } | SK::ForEach { body: b, .. } | SK::With { body: b, .. } => const_arms_only(b, named)?,
            SK::Match { subject, arms, els, mutable } => {
                for a in arms.iter_mut() {
                    const_arms_only(&mut a.body, named)?;
                }
                if let Some(b) = els {
                    const_arms_only(b, named)?;
                }
                let is = !*mutable && !arms.is_empty() && arms.iter().all(|a| a.binds.is_empty() && named(&a.variant));
                if is {
                    if crate::syntax::has_call(subject) {
                        return Err(format!("line {}: a `match` on constants compares its subject with each arm, so the subject cannot hold a call. Put it in a variable first: `let v = ...` then `match v {{ ... }}`", subject.line));
                    }
                    let mut rest = els.take().unwrap_or_default();
                    // (Arms next to each other with the same body, as `a, b { }`
                    // gives, are one test: `x == a || x == b`.)
                    let mut groups: Vec<(Expr, Vec<Stmt>, String, u32)> = Vec::new();
                    for arm in arms.drain(..) {
                        let name = Expr { kind: EK::Local(arm.variant.clone(), 0), ty: Ty::Unit, line: arm.line };
                        let cond = Expr { kind: EK::Bin(Op::Eq, Box::new(subject.clone()), Box::new(name)), ty: Ty::Unit, line: arm.line };
                        let text = crate::print::short().body_text(&arm.body);
                        match groups.last_mut() {
                            Some(g) if g.2 == text => {
                                let was = std::mem::replace(&mut g.0, Expr { kind: EK::Int(0), ty: Ty::Unit, line: arm.line });
                                g.0 = Expr { kind: EK::Bin(Op::Or, Box::new(was), Box::new(cond)), ty: Ty::Unit, line: g.3 };
                            }
                            _ => groups.push((cond, arm.body, text, arm.line)),
                        }
                    }
                    for (cond, body, _, line) in groups.into_iter().rev() {
                        rest = vec![Stmt { kind: SK::If(cond, body, rest), line }];
                    }
                    let first = rest.pop().unwrap();
                    s.kind = first.kind;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

thread_local! {
    /// The variables in scope where the renaming walk now is, for a `map`
    /// that needs to know whether a bare name means a variable there.
    pub static BOUND: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn bind(name: &str) {
    BOUND.with(|b| b.borrow_mut().push(name.to_string()));
}

fn bound_len() -> usize {
    BOUND.with(|b| b.borrow().len())
}

fn unbind(to: usize) {
    BOUND.with(|b| b.borrow_mut().truncate(to));
}

fn rename_block(body: &mut [Stmt], map: Map, values: bool) {
    let outer = bound_len();
    rename_stmts(body, map, values);
    unbind(outer);
}

fn rename_stmts(body: &mut [Stmt], map: Map, values: bool) {
    for s in body {
        match &mut s.kind {
            SK::Let { name, ty, init, .. } => {
                if let Some(t) = ty {
                    rename_ty(t, map);
                }
                rename_expr(init, map, values);
                bind(name);
            }
            SK::Assign(t, v) => {
                rename_expr(t, map, values);
                rename_expr(v, map, values);
            }
            SK::If(c, t, f) => {
                rename_expr(c, map, values);
                rename_block(t, map, values);
                rename_block(f, map, values);
            }
            SK::While(c, body) => {
                rename_expr(c, map, values);
                rename_block(body, map, values);
            }
            SK::For { var, lo, hi, body, .. } => {
                rename_expr(lo, map, values);
                rename_expr(hi, map, values);
                let outer = bound_len();
                bind(var);
                rename_block(body, map, values);
                unbind(outer);
            }
            SK::ForEach { var, list, body, .. } => {
                rename_expr(list, map, values);
                let outer = bound_len();
                bind(var);
                rename_block(body, map, values);
                unbind(outer);
            }
            SK::Match { subject, arms, els, .. } => {
                rename_expr(subject, map, values);
                for a in arms.iter_mut() {
                    let outer = bound_len();
                    a.binds.iter().for_each(|b| bind(&b.0));
                    rename_block(&mut a.body, map, values);
                    unbind(outer);
                }
                if let Some(body) = els {
                    rename_block(body, map, values);
                }
            }
            SK::Return(Some(v)) | SK::Expr(v) => rename_expr(v, map, values),
            SK::LetTuple { names, init, .. } => {
                rename_expr(init, map, values);
                names.iter().for_each(|n| bind(&n.0));
            }
            SK::Expect(c) => rename_expr(c, map, values),
            SK::With { name, value, body, .. } => {
                if let Some(to) = map_value(map, name) {
                    *name = to;
                }
                rename_expr(value, map, values);
                rename_block(body, map, values);
            }
            SK::Return(None) | SK::Break | SK::Continue | SK::Comment(_) => {}
        }
    }
}

/// Replaces the names of definitions wherever they are referred to. `own`
/// says whether the definition's own name is one of them. Inside a function
/// that has a local called `skip`, value-level names equal to it are left
/// alone: there they mean the local.
pub fn map_names(item: &mut Item, f: Map, own: bool, skip: Option<&str>) {
    if own {
        if let Some(to) = f(&item.name) {
            item.name = to;
        }
    }
    match &mut item.kind {
        ItemKind::Fn(func) | ItemKind::Test(func) => {
            func.params.iter_mut().for_each(|p| rename_ty(&mut p.ty, f));
            rename_ty(&mut func.ret, f);
            let mut locals: Vec<&str> = func.params.iter().map(|p| p.name.as_str()).collect();
            local_names(&func.body, &mut locals);
            let values = skip.map_or(true, |s| !locals.contains(&s));
            unbind(0);
            func.params.iter().for_each(|p| bind(&p.name));
            rename_block(&mut func.body, f, values);
            unbind(0);
        }
        ItemKind::Struct(fields) => fields.iter_mut().for_each(|p| rename_ty(&mut p.ty, f)),
        ItemKind::RustFn { params, ret, .. } => {
            params.iter_mut().for_each(|p| rename_ty(&mut p.ty, f));
            rename_ty(ret, f);
        }
        ItemKind::Enum(variants) => {
            variants.iter_mut().flat_map(|v| v.1.iter_mut()).for_each(|p| rename_ty(&mut p.ty, f));
        }
        ItemKind::Context { ty, .. } => rename_ty(ty, f),
        ItemKind::RustType(_) | ItemKind::Crate(_) => {}
    }
}

/// Every name a function body declares.
fn local_names<'a>(body: &'a [Stmt], out: &mut Vec<&'a str>) {
    // The names declared inside an expression: by the arms of a `match`
    // used as a value, and as the parameters of a function written in place.
    fn inside<'a>(e: &'a Expr, out: &mut Vec<&'a str>) {
        match &e.kind {
            EK::Match(st) => local_names(std::slice::from_ref(&**st), out),
            EK::Lambda(l) => {
                out.extend(l.params.iter().map(|p| p.0.as_str()));
                inside(&l.body, out);
            }
            _ => crate::check::kids(e).into_iter().for_each(|k| inside(k, out)),
        }
    }
    for s in body {
        match &s.kind {
            SK::Let { init: e, .. } | SK::LetTuple { init: e, .. } | SK::If(e, _, _) | SK::While(e, _) | SK::ForEach { list: e, .. } => inside(e, out),
            SK::Match { subject: e, .. } | SK::With { value: e, .. } | SK::Return(Some(e)) | SK::Expr(e) | SK::Expect(e) => inside(e, out),
            SK::Assign(a, b) | SK::For { lo: a, hi: b, .. } => {
                inside(a, out);
                inside(b, out);
            }
            _ => {}
        }
        match &s.kind {
            SK::Let { name, .. } => out.push(name),
            SK::LetTuple { names, .. } => out.extend(names.iter().map(|n| n.0.as_str())),
            SK::If(_, t, f) => {
                local_names(t, out);
                local_names(f, out);
            }
            SK::While(_, b) | SK::With { body: b, .. } => local_names(b, out),
            SK::For { var, body, .. } | SK::ForEach { var, body, .. } => {
                out.push(var);
                local_names(body, out);
            }
            SK::Match { arms, els, .. } => {
                for a in arms {
                    out.extend(a.binds.iter().map(|b| b.0.as_str()));
                    local_names(&a.body, out);
                }
                if let Some(b) = els {
                    local_names(b, out);
                }
            }
            _ => {}
        }
    }
}
