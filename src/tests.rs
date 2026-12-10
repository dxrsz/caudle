//! What is known about each test: whether it passed, and what its result
//! depends on.
//!
//! A test that passed is recorded with the definitions it actually ran. Its
//! result can only change if one of those changes (or a type or context one
//! of them uses), so a write that touches none of them leaves the test
//! passing without running it. A test that failed stopped part-way, so what
//! it ran says too little: it is rerun when anything it could reach changes.
//!
//! This holds because a Caudle program has no state that a definition does not
//! declare: no globals, no clock, no files. The exception is Rust reached
//! through `rust fn`, which can read anything; `caudle test --all` reruns
//! everything regardless.

use crate::db::{hash, Db};
use crate::syntax::ItemKind;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub struct Rec {
    /// Hash of everything the result depends on, as it was when the test ran.
    pub key: String,
    pub pass: bool,
    pub ms: u64,
    /// The definitions the test called, if it passed.
    pub executed: Vec<usize>,
    pub msg: String,
}

/// The message of a result that is not one: the test ran out of time
/// during a write, and waits for `caudle test`.
pub const SLOW: &str = "did not finish within the time a write allows";

/// How many past results are kept per test. Going back to code a test has
/// already been run against (an undo, a change put back) finds its result
/// here and runs nothing.
pub const KEPT: usize = 6;

/// Each test's results, the one that stands now first.
pub fn load(dir: &Path) -> BTreeMap<usize, Vec<Rec>> {
    let mut out: BTreeMap<usize, Vec<Rec>> = BTreeMap::new();
    for line in std::fs::read_to_string(dir.join("tests")).unwrap_or_default().lines() {
        let p: Vec<&str> = line.split('\t').collect();
        if p.len() != 6 {
            continue;
        }
        let (Ok(id), Ok(ms)) = (p[0].parse(), p[3].parse()) else { continue };
        let executed = p[4].split(' ').filter_map(|s| s.parse().ok()).collect();
        out.entry(id).or_default().push(Rec { key: p[1].into(), pass: p[2] == "pass", ms, executed, msg: p[5].replace('\x1f', "\n") });
    }
    out
}

pub fn save(dir: &Path, recs: &BTreeMap<usize, Vec<Rec>>) {
    let mut text = String::new();
    for (id, r) in recs.iter().flat_map(|(id, rs)| rs.iter().take(KEPT).map(move |r| (id, r))) {
        let ex: Vec<String> = r.executed.iter().map(|i| i.to_string()).collect();
        let msg = r.msg.replace('\t', " ").replace('\n', "\x1f");
        text.push_str(&format!("{id}\t{}\t{}\t{}\t{}\t{msg}\n", r.key, if r.pass { "pass" } else { "fail" }, r.ms, ex.join(" ")));
    }
    let _ = std::fs::write(dir.join("tests"), text);
}

/// Everything a definition could reach: itself, what it uses, and so on.
pub fn closure(db: &Db, id: usize) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![id];
    while let Some(i) = todo.pop() {
        if !seen.insert(i) {
            continue;
        }
        if let Some(d) = db.defs.get(&i) {
            todo.extend(d.deps.iter().filter_map(|n| db.names.get(n).copied()));
        }
    }
    seen
}

/// What a test's result depends on, given what is recorded about it.
pub fn basis(db: &Db, test: usize, rec: Option<&Rec>) -> BTreeSet<usize> {
    match rec {
        Some(r) if r.pass => with_data(db, test, &r.executed),
        _ => closure(db, test),
    }
}

/// The test, the definitions it ran, and the types and contexts those use.
pub fn with_data(db: &Db, test: usize, executed: &[usize]) -> BTreeSet<usize> {
    let mut ids: BTreeSet<usize> = executed.iter().copied().collect();
    ids.insert(test);
    for id in ids.clone() {
        let Some(d) = db.defs.get(&id) else { continue };
        for dep in &d.deps {
            if let Some(dep_id) = db.names.get(dep) {
                if !matches!(db.defs[dep_id].item.kind, ItemKind::Fn(_) | ItemKind::RustFn { .. } | ItemKind::Test(_)) {
                    ids.insert(*dep_id);
                }
            }
        }
    }
    ids
}

/// One hash over the stored form of each definition. `None` if one is gone.
pub fn key(db: &Db, ids: &BTreeSet<usize>) -> Option<String> {
    let mut s = String::new();
    for id in ids {
        s.push_str(&format!("{id}:{}\n", db.defs.get(id)?.own));
    }
    Some(hash(&s))
}

/// Whether a recorded result holds for the code as it is now.
pub fn current(db: &Db, test: usize, rec: &Rec) -> bool {
    key(db, &basis(db, test, Some(rec))).as_deref() == Some(rec.key.as_str())
}

/// Moves the result that holds now, if any is kept, to the front. Returns
/// whether there was one.
pub fn settle(db: &Db, test: usize, recs: &mut Vec<Rec>) -> bool {
    match recs.iter().position(|r| current(db, test, r)) {
        Some(i) => {
            let r = recs.remove(i);
            recs.insert(0, r);
            true
        }
        None => false,
    }
}
