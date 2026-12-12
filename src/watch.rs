//! `caudle watch`: a page that shows the database as it changes.
//!
//! A small server on this machine only. The page asks for the state and is
//! answered when it differs from what the page has: every definition in each
//! of its renderings, what uses what, each test's standing, and the commands
//! that have been run. Nothing is written; the database is read under the
//! same shared lock any reading command takes, and let go before answering.

use crate::db::{self, Db};
use crate::syntax::{self, ItemKind};
use crate::{print, tests};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

const PAGE: &str = include_str!("watch.html");

/// A text as a JSON string.
fn js(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            // (Never `</script>` or a line separator inside what a page reads.)
            '<' => o.push_str("\\u003c"),
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn list(items: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}

fn modified(p: &Path) -> (u128, u64) {
    std::fs::metadata(p).map_or((0, 0), |m| (m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis()), m.len()))
}

/// Changes whenever a command has done anything: each one rewrites the
/// index or the tests' results, and all are logged.
pub fn version(dir: &Path) -> String {
    let parts: Vec<String> = ["index", "tests", "log"]
        .iter()
        .map(|f| {
            let (at, len) = modified(&dir.join(f));
            format!("{at:x}.{len:x}")
        })
        .collect();
    parts.join("-")
}

/// The last commands run, oldest first.
fn commands(dir: &Path, most: usize) -> String {
    let text = std::fs::read_to_string(dir.join("log")).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(most);
    list(lines[from..].iter().enumerate().filter_map(|(i, line)| {
        let mut p = line.splitn(3, '\t');
        let (at, args, outcome) = (p.next()?, p.next()?, p.next().unwrap_or(""));
        Some(format!("{{\"n\":{},\"at\":{},\"args\":{},\"outcome\":{}}}", from + i, at.parse::<u64>().unwrap_or(0), js(args), js(outcome)))
    }))
}

/// Everything the page shows, as JSON.
pub fn state(dir: &Path) -> Result<String, String> {
    let version = version(dir);
    let mut db = Db::open(dir, false)?;
    let ids: Vec<usize> = db.defs.keys().copied().collect();
    db.load(&ids)?;
    db.unlock();
    let all: HashSet<String> = db.names.keys().cloned().collect();
    let mut recs = tests::load(dir);
    // Which tests ran each definition, when they last passed.
    let mut ran_by: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut standing: BTreeMap<usize, (&'static str, u64, String)> = BTreeMap::new();
    for id in &ids {
        if !matches!(db.defs[id].item.kind, ItemKind::Test(_)) {
            continue;
        }
        let known = recs.get_mut(id).is_some_and(|rs| tests::settle(&db, *id, rs));
        let s = match recs.get(id).and_then(|rs| rs.first()) {
            Some(r) if known && r.msg == tests::SLOW => ("slow", r.ms, r.msg.clone()),
            Some(r) if known => {
                if r.pass {
                    for e in &r.executed {
                        ran_by.entry(*e).or_default().push(*id);
                    }
                }
                (if r.pass { "pass" } else { "fail" }, r.ms, r.msg.clone())
            }
            // (A result for other code than is there now says nothing.)
            _ => ("stale", 0, String::new()),
        };
        standing.insert(*id, s);
    }
    let name_of = |id: &usize| js(&db.defs[id].item.name);
    let mut defs = Vec::new();
    for id in &ids {
        let d = &db.defs[id];
        let item = db.shown(*id);
        let scope = syntax::scope_of(&item.name).to_string();
        let user = |n: &str| db.lookup(&scope, n).is_some_and(|f| f != "std::unique");
        let written = print::Pr { user: &user, ..print::short() }.item(&item);
        let reading = print::Pr { user: &user, ..print::reading() }.item(&item);
        let stored = print::stored().item(&db::explicit(&all, &d.item));
        let mut deps: Vec<&String> = d.deps.iter().filter(|n| db.names.contains_key(*n)).collect();
        deps.sort();
        let mut users = db.dependents(&d.item.name);
        users.sort_by_key(|u| db.defs[u].item.name.clone());
        let test = match standing.get(id) {
            Some((s, ms, msg)) => format!("{{\"state\":{},\"ms\":{ms},\"msg\":{}}}", js(s), js(msg)),
            None => "null".into(),
        };
        let (at, _) = modified(&db::def_path(dir, *id));
        defs.push(format!(
            "{{\"id\":{id},\"name\":{},\"kind\":{},\"sig\":{},\"hash\":{},\"at\":{at},\"written\":{},\"reading\":{},\"stored\":{},\"deps\":{},\"users\":{},\"tests\":{},\"test\":{test}}}",
            js(&d.item.name),
            js(d.item.kind_word()),
            js(&print::stored().sig(&d.item)),
            js(&d.own),
            js(&written),
            js(&reading),
            js(&stored),
            list(deps.iter().map(|n| js(n))),
            list(users.iter().map(name_of)),
            list(ran_by.get(id).into_iter().flatten().map(name_of)),
        ));
    }
    let shown = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    Ok(format!(
        "{{\"version\":{},\"db\":{},\"now\":{},\"defs\":{},\"log\":{}}}",
        js(&version),
        js(&shown.display().to_string()),
        std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis()),
        list(defs),
        commands(dir, 400),
    ))
}

fn respond(mut stream: &TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn serve(stream: TcpStream, dir: PathBuf, host: String) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 4096];
    let mut got = 0;
    while got < buf.len() && !buf[..got].windows(4).any(|w| w == b"\r\n\r\n") {
        match (&stream).read(&mut buf[got..]) {
            Ok(n) if n > 0 => got += n,
            _ => break,
        }
    }
    let text = String::from_utf8_lossy(&buf[..got]).to_string();
    let mut lines = text.lines();
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    // Only a page loaded from this server is answered: another site's page
    // open in the same browser cannot read the code through it.
    let named = lines.clone().find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host")).map(|(_, v)| v.trim().to_string()));
    if method != "GET" || named.as_deref() != Some(host.as_str()) {
        return respond(&stream, "403 Forbidden", "text/plain", b"refused");
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    match path {
        "/" => respond(&stream, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        "/state" => {
            // Answered at once if the page is behind, and otherwise when
            // something changes (or after a while, with nothing).
            let have = query.split('&').find_map(|kv| kv.strip_prefix("v=")).unwrap_or("");
            let until = Instant::now() + Duration::from_secs(25);
            while !have.is_empty() && version(&dir) == have && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(120));
            }
            if !have.is_empty() && version(&dir) == have {
                return respond(&stream, "204 No Content", "application/json", b"");
            }
            // (A command writes its files one after another: let it finish.)
            std::thread::sleep(Duration::from_millis(60));
            match state(&dir) {
                Ok(body) => respond(&stream, "200 OK", "application/json", body.as_bytes()),
                Err(e) => respond(&stream, "200 OK", "application/json", format!("{{\"error\":{}}}", js(&e)).as_bytes()),
            }
        }
        _ => respond(&stream, "404 Not Found", "text/plain", b"not found"),
    }
}

/// Serves the page until stopped.
pub fn watch(dir: &Path, port: u16) -> Result<(), String> {
    if !dir.join("index").exists() && !dir.join("defs").exists() {
        return Err(format!("{}: no database there yet; `caudle put` makes one", dir.display()));
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("cannot listen on port {port}: {e} (another port: caudle watch --port N)"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let host = format!("127.0.0.1:{port}");
    println!("watching {}\n  open http://{host}/\n  (stop with ctrl-c)", dir.display());
    for stream in listener.incoming().flatten() {
        let (dir, host) = (dir.to_path_buf(), host.clone());
        std::thread::spawn(move || serve(stream, dir, host));
    }
    Ok(())
}
