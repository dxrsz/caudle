//! The definition database: one stored definition per id, no source files.
//!
//! Invariant: every definition in the database type-checks against the
//! interfaces of the others. Every write is checked first and applied only
//! if the invariant still holds, so the database can always be run.

use crate::check::{check_item, is_builtin, Env};
use crate::print::{stored, Pr};
use crate::syntax::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub struct Def {
    pub id: usize,
    pub item: Item,
    /// Names of the definitions whose interfaces this one relies on.
    pub deps: BTreeSet<String>,
    /// Whether `item` has been resolved in this process (needed to run it).
    pub resolved: bool,
}

pub struct Db {
    pub dir: PathBuf,
    pub defs: BTreeMap<usize, Def>,
    pub names: HashMap<String, usize>,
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

impl Db {
    pub fn open(dir: &Path) -> R<Db> {
        let defs_dir = dir.join("defs");
        io(std::fs::create_dir_all(&defs_dir), &defs_dir)?;
        io(std::fs::create_dir_all(dir.join("cache")), dir)?;
        let mut db = Db { dir: dir.to_path_buf(), defs: BTreeMap::new(), names: HashMap::new() };
        for ent in io(std::fs::read_dir(&defs_dir), &defs_dir)? {
            let path = io(ent, &defs_dir)?.path();
            let Some(id) = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<usize>().ok()) else {
                continue;
            };
            let text = io(std::fs::read_to_string(&path), &path)?;
            let (head, body) = text.split_once('\n').unwrap_or((&text, ""));
            let Some(deps) = head.strip_prefix("@deps") else {
                return Err(format!("{}: missing @deps line", path.display()));
            };
            let mut items = parse_items(body).map_err(|e| format!("{}: {e}", path.display()))?;
            if items.len() != 1 {
                return Err(format!("{}: expected exactly one definition", path.display()));
            }
            let item = items.pop().unwrap();
            db.names.insert(item.name.clone(), id);
            let deps = deps.split_whitespace().map(|s| s.to_string()).collect();
            db.defs.insert(id, Def { id, item, deps, resolved: false });
        }
        Ok(db)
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
            match &d.item.kind {
                ItemKind::Fn(f) => {
                    let params = f.params.iter().map(|p| p.ty.clone()).collect();
                    env.fns.insert(d.item.name.clone(), (d.id, params, f.ret.clone()));
                }
                ItemKind::Struct(fields) => {
                    let fields = fields.iter().map(|p| (p.name.clone(), p.ty.clone())).collect();
                    env.structs.insert(d.item.name.clone(), (d.id, fields));
                }
            }
        }
        env
    }

    /// Ids of the definitions that rely on the interface of `name`.
    pub fn dependents(&self, name: &str) -> Vec<usize> {
        self.defs.values().filter(|d| d.deps.contains(name)).map(|d| d.id).collect()
    }

    /// Resolves the given definitions so they can be run or compiled.
    pub fn resolve(&mut self, ids: &[usize]) -> R<()> {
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

    fn save(&self, id: usize) -> R<()> {
        let d = &self.defs[&id];
        let deps: Vec<&str> = d.deps.iter().map(|s| s.as_str()).collect();
        let text = format!("@deps {}\n{}", deps.join(" "), stored().item(&d.item));
        let path = self.dir.join("defs").join(format!("{id}.tn"));
        io(std::fs::write(&path, text), &path)
    }

    /// Adds or replaces definitions. All or nothing.
    pub fn put(&mut self, text: &str) -> R<Vec<String>> {
        let items = parse_items(text).map_err(|e| format!("syntax error, {e}\nnothing was changed"))?;
        if items.is_empty() {
            return Err("no definitions found in the input".into());
        }
        let total = self.defs.len();
        let mut next = self.defs.keys().next_back().map_or(0, |m| m + 1);
        let mut submitted: Vec<(usize, &'static str)> = Vec::new();
        let mut changed: Vec<String> = Vec::new();
        for item in items {
            if is_builtin(&item.name) {
                return Err(format!("`{}` is a built-in function; choose another name\nnothing was changed", item.name));
            }
            if submitted.iter().any(|(id, _)| self.defs[id].item.name == item.name) {
                return Err(format!("`{}` is defined twice in the input\nnothing was changed", item.name));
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
                    d.item = item;
                    submitted.push((id, note));
                }
                None => {
                    self.names.insert(item.name.clone(), next);
                    self.defs.insert(next, Def { id: next, item, deps: BTreeSet::new(), resolved: false });
                    submitted.push((next, "added"));
                    next += 1;
                }
            }
        }
        let mut todo: BTreeSet<usize> = submitted.iter().map(|s| s.0).collect();
        let mut rechecked = BTreeSet::new();
        for name in &changed {
            for id in self.dependents(name) {
                if todo.insert(id) {
                    rechecked.insert(id);
                }
            }
        }
        let env = self.env();
        let mut errors = Vec::new();
        for id in &todo {
            let d = self.defs.get_mut(id).unwrap();
            match check_item(&mut d.item, &env) {
                Ok(deps) => {
                    d.deps = deps;
                    d.resolved = true;
                }
                Err(e) => {
                    let why = if rechecked.contains(id) {
                        " (stored; it uses an interface this write changes, so resubmit it in the same write; line numbers are those of `tern show`)"
                    } else {
                        ""
                    };
                    errors.push(format!("error in {} `{}`{why}: {e}", d.item.kind_word(), d.item.name));
                }
            }
        }
        if !errors.is_empty() {
            errors.push("nothing was changed".into());
            return Err(errors.join("\n"));
        }
        for id in &todo {
            self.save(*id)?;
        }
        let mut report: Vec<String> = submitted
            .iter()
            .map(|(id, note)| format!("ok  {} ({note})", stored().sig(&self.defs[id].item)))
            .collect();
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
                errors.push(format!("`{n}` is still used by: {}", users.join(", ")));
            }
        }
        if !errors.is_empty() {
            errors.push("nothing was changed".into());
            return Err(errors.join("\n"));
        }
        for id in ids {
            let d = self.defs.remove(&id).unwrap();
            self.names.remove(&d.item.name);
            let path = self.dir.join("defs").join(format!("{id}.tn"));
            io(std::fs::remove_file(&path), &path)?;
        }
        Ok(())
    }

    /// Renames a definition and every reference to it. Returns how many
    /// stored definitions were rewritten.
    pub fn mv(&mut self, old: &str, new: &str) -> R<usize> {
        let id = self.get(old)?.id;
        if self.names.contains_key(new) || is_builtin(new) || KEYWORDS.contains(&new) {
            return Err(format!("the name `{new}` is taken"));
        }
        let ok = !new.is_empty()
            && new.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            && !new.as_bytes()[0].is_ascii_digit()
            && new.as_bytes()[0].is_ascii_uppercase() == old.as_bytes()[0].is_ascii_uppercase();
        if !ok {
            return Err(format!("`{new}` is not a valid name for a {}", self.defs[&id].item.kind_word()));
        }
        let mut touched = self.dependents(old);
        if !touched.contains(&id) {
            touched.push(id);
        }
        for t in &touched {
            let d = self.defs.get_mut(t).unwrap();
            rename_item(&mut d.item, old, new);
            if d.deps.remove(old) {
                d.deps.insert(new.to_string());
            }
        }
        self.names.remove(old);
        self.names.insert(new.to_string(), id);
        for t in &touched {
            self.save(*t)?;
        }
        Ok(touched.len())
    }

    /// Identifies the compiled form of a function. It covers the function's
    /// own text and the interfaces it relies on, with every definition named
    /// by id: editing another function's body, or renaming anything, leaves
    /// it unchanged.
    pub fn key(&self, id: usize, salt: &str) -> String {
        let namer = |n: &str| match self.names.get(n) {
            Some(i) => format!("#{i}"),
            None => n.to_string(),
        };
        let pr = Pr { namer: &namer, py: false, doc: false };
        let d = &self.defs[&id];
        let mut s = format!("{salt}\n{}", pr.item(&d.item));
        let mut deps: Vec<usize> = d.deps.iter().filter_map(|n| self.names.get(n).copied()).collect();
        deps.sort();
        for dep in deps {
            s.push_str(&format!("{dep}: {}\n", pr.interface(&self.defs[&dep].item)));
        }
        hash(&s)
    }

    pub fn fn_ids(&self) -> Vec<usize> {
        self.defs.values().filter(|d| matches!(d.item.kind, ItemKind::Fn(_))).map(|d| d.id).collect()
    }
}

fn rename_ty(t: &mut Ty, old: &str, new: &str) {
    match t {
        Ty::List(t) => rename_ty(t, old, new),
        Ty::Struct(n) if n == old => *n = new.to_string(),
        _ => {}
    }
}

fn rename_expr(e: &mut Expr, old: &str, new: &str) {
    rename_ty(&mut e.ty, old, new);
    match &mut e.kind {
        EK::Call(n, args, _) => {
            if n == old {
                *n = new.to_string();
            }
            args.iter_mut().for_each(|a| rename_expr(a, old, new));
        }
        EK::Field(o, _, _) => rename_expr(o, old, new),
        EK::Index(l, i) => {
            rename_expr(l, old, new);
            rename_expr(i, old, new);
        }
        EK::Bin(_, l, r) => {
            rename_expr(l, old, new);
            rename_expr(r, old, new);
        }
        EK::Neg(v) | EK::Not(v) => rename_expr(v, old, new),
        EK::StructLit(n, fields) => {
            if n == old {
                *n = new.to_string();
            }
            fields.iter_mut().for_each(|f| rename_expr(&mut f.1, old, new));
        }
        EK::ListLit(items) => items.iter_mut().for_each(|a| rename_expr(a, old, new)),
        EK::Int(_) | EK::Bool(_) | EK::Str(..) | EK::Local(..) => {}
    }
}

fn rename_block(body: &mut [Stmt], old: &str, new: &str) {
    for s in body {
        match &mut s.kind {
            SK::Let { ty, init, .. } => {
                if let Some(t) = ty {
                    rename_ty(t, old, new);
                }
                rename_expr(init, old, new);
            }
            SK::Assign(t, v) => {
                rename_expr(t, old, new);
                rename_expr(v, old, new);
            }
            SK::If(c, t, f) => {
                rename_expr(c, old, new);
                rename_block(t, old, new);
                rename_block(f, old, new);
            }
            SK::While(c, body) => {
                rename_expr(c, old, new);
                rename_block(body, old, new);
            }
            SK::For { lo, hi, body, .. } => {
                rename_expr(lo, old, new);
                rename_expr(hi, old, new);
                rename_block(body, old, new);
            }
            SK::Return(Some(v)) | SK::Expr(v) => rename_expr(v, old, new),
            SK::Return(None) | SK::Break | SK::Continue => {}
        }
    }
}

fn rename_item(item: &mut Item, old: &str, new: &str) {
    if item.name == old {
        item.name = new.to_string();
    }
    match &mut item.kind {
        ItemKind::Fn(f) => {
            f.params.iter_mut().for_each(|p| rename_ty(&mut p.ty, old, new));
            rename_ty(&mut f.ret, old, new);
            rename_block(&mut f.body, old, new);
        }
        ItemKind::Struct(fields) => fields.iter_mut().for_each(|p| rename_ty(&mut p.ty, old, new)),
    }
}
