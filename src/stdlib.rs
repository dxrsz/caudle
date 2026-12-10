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

pub fn ensure(db: &mut Db) -> Result<(), String> {
    let source = text();
    let version = crate::db::hash(&source);
    let marker = db.dir.join("std");
    if std::fs::read_to_string(&marker).ok().as_deref() == Some(version.as_str()) {
        return Ok(());
    }
    db.put(&source).map_err(|e| format!("the standard library did not load; this is a bug in caudle, please report it:\n{e}"))?;
    // Remarks made while checking it are for the library's authors.
    crate::check::NOTES.lock().unwrap().clear();
    std::fs::write(&marker, version).map_err(|e| format!("{}: {e}", marker.display()))
}
