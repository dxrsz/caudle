//! The standard library: Caudle definitions, in scope `std`, that every
//! database has. They are ordinary definitions (shown, searched, compiled
//! and tested like any others), written to the database before the first
//! write to it, and again when a newer tool has a newer library.
//!
//! A name not found any other way is looked for in `std`, so `filter(xs, f)`
//! is `std::filter` and `json::parse(t)` is `std::json::parse`, unless the
//! program has definitions of its own by those names.

use crate::db::Db;

/// The library's source, a file per area.
pub const SOURCES: &[(&str, &str)] = &[
    ("core", include_str!("std/core.cdl")),
    ("fmt", include_str!("std/fmt.cdl")),
    ("date", include_str!("std/date.cdl")),
    ("random", include_str!("std/random.cdl")),
    ("json", include_str!("std/json.cdl")),
    ("csv", include_str!("std/csv.cdl")),
    ("sorted", include_str!("std/sorted.cdl")),
    ("sorted_text", include_str!("std/sorted_text.cdl")),
    ("fs", include_str!("std/fs.cdl")),
    ("net", include_str!("std/net.cdl")),
    ("proc", include_str!("std/proc.cdl")),
    ("task", include_str!("std/task.cdl")),
    ("chan", include_str!("std/chan.cdl")),
    ("bin", include_str!("std/bin.cdl")),
    ("hash", include_str!("std/hash.cdl")),
    ("regex", include_str!("std/regex.cdl")),
    ("tz", include_str!("std/tz.cdl")),
    ("ordered", include_str!("std/ordered.cdl")),
    ("kv", include_str!("std/kv.cdl")),
    ("http", include_str!("std/http.cdl")),
];

/// The scope the library lives in.
pub const SCOPE: &str = "std";

/// Whether a definition is part of the library.
pub fn is_std(name: &str) -> bool {
    name.starts_with("std::")
}

fn text() -> String {
    SOURCES.iter().map(|(_, src)| format!("{src}\nscope\n")).collect()
}

/// Writes the library into a database that does not have this version of it.
/// Whether the database in this folder holds this build's library.
pub fn current(dir: &std::path::Path) -> bool {
    std::fs::read_to_string(dir.join("std")).ok().as_deref() == Some(crate::db::hash(&text()).as_str())
}

/// Set while the library itself is being written: nothing else may write
/// in the scope `std`.
pub static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The refusal for a command that would change the library.
pub const RESERVED: &str = "the scope `std` is the standard library's and cannot be changed; put the definition in a scope of your own (one of the same name there is used in place of the library's)\nnothing was changed";

pub fn ensure(db: &mut Db) -> Result<(), String> {
    let source = text();
    let version = crate::db::hash(&source);
    let marker = db.dir.join("std");
    if std::fs::read_to_string(&marker).ok().as_deref() == Some(version.as_str()) {
        return Ok(());
    }
    INSTALLING.store(true, std::sync::atomic::Ordering::Relaxed);
    let put = db.put(&source);
    INSTALLING.store(false, std::sync::atomic::Ordering::Relaxed);
    put.map_err(|e| format!("the standard library did not load; this is a bug in caudle, please report it:\n{e}"))?;
    // Remarks made while checking it are for the library's authors.
    crate::check::NOTES.lock().unwrap().clear();
    std::fs::write(&marker, version).map_err(|e| format!("{}: {e}", marker.display()))
}
