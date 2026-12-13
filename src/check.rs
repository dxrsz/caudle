//! Type checking, name resolution and expansion to the explicit stored form.
//!
//! A definition is checked against the *interfaces* of other definitions
//! only: a function's parameter and result types, a struct's fields. Nothing
//! is ever inferred across a definition boundary, which is what lets the
//! database recheck and recompile one definition at a time.

use crate::syntax::*;
use std::collections::{BTreeSet, HashMap};

/// Runtime functions, all `int64_t f(int64_t, ...)`. The C symbol is `tr_`
/// plus the name. The first `INTERNAL` are not callable from source.
/// Names other languages give to what is here under another name.
const OTHER_NAMES: &[(&str, &str)] = &[
    ("trim_end", "`trim_right(t)`"),
    ("rstrip", "`trim_right(t)`"),
    ("trim_start", "`trim_left(t)`"),
    ("lstrip", "`trim_left(t)`"),
    ("strip", "`trim(t)`"),
    ("to_upper", "`upper(t)`"),
    ("uppercase", "`upper(t)`"),
    ("to_upper_case", "`upper(t)`"),
    ("to_lower", "`lower(t)`"),
    ("lowercase", "`lower(t)`"),
    ("to_lower_case", "`lower(t)`"),
    ("substring", "`substr(t, from, to)`"),
    ("length", "`len(x)`"),
    ("size", "`len(x)`"),
    ("count_of", "`len(x)`"),
    ("append", "`push(xs, x)` for one item, `extend(xs, ys)` for a list of them"),
    ("push_back", "`push(xs, x)`"),
    ("add", "`push(xs, x)` for a list; a map is written `m[k] = v`"),
    ("char_at", "`substr(t, i, i + 1)` for the text, `ord(t, i)` for the byte"),
    ("chars", "`bytes(t)` for the bytes as numbers; for each letter as a text, `substr(t, i, i + 1)` over `0..len(t)`"),
    ("to_string", "`str(x)`"),
    ("to_text", "`str(x)`"),
    ("string", "`str(x)`"),
    ("to_str", "`str(x)`"),
    ("startswith", "`starts_with(t, p)`"),
    ("has_prefix", "`starts_with(t, p)`"),
    ("endswith", "`ends_with(t, p)`"),
    ("has_suffix", "`ends_with(t, p)`"),
    ("concat", "`a + b`, for two texts or two lists"),
    ("contains_key", "`has(m, k)`"),
    ("has_key", "`has(m, k)`"),
    ("remove_key", "`remove(m, k)`"),
    ("delete", "`remove(m, k)` for a map, `remove_at(xs, i)` for a list"),
    ("println", "`print(x)`, which ends the line"),
    ("printf", "`print(a + str(n))`: there is no format text"),
    ("format", "`a + str(n) + b`: there is no format text (`pad_left`, `pad_right` and `round_to` shape the pieces)"),
    ("sprintf", "`a + str(n) + b`: there is no format text (`pad_left`, `pad_right` and `round_to` shape the pieces)"),
    ("to_int", "`parse_int(t)`, or `try_int(t)` for a result"),
    ("atoi", "`parse_int(t)`, or `try_int(t)` for a result"),
    ("to_float", "`float(n)` for an int, `parse_float(t)` for a text"),
    ("index", "`index_of(xs, x)` for a list, `find(t, part)` for a text"),
    ("indexof", "`index_of(xs, x)` for a list, `find(t, part)` for a text"),
    ("is_empty", "`len(x) == 0`"),
    ("empty", "`len(x) == 0`"),
    ("foreach", "`for x in xs { ... }`"),
    ("for_each", "`for x in xs { ... }`"),
    ("fold", "`reduce(xs, start, f)`"),
    ("collect", "nothing: `map` and `filter` give lists already"),
    ("iter", "nothing: `map`, `filter` and `for` take the list itself"),
    ("clone", "nothing: `let b = a` is already a value of its own"),
    ("copy", "nothing: `let b = a` is already a value of its own"),
    ("unwrap", "`match`, `?`, or `get(m, k, default)`; there is no unwrap"),
    ("is_some", "`match o { some(v) { ... } none { ... } }`"),
    ("is_none", "`match o { some(v) { ... } none { ... } }`"),
    ("panic", "`fault(message)`"),
    ("assert", "`expect condition`, in a test; elsewhere `if !c { fault(message) }`"),
    ("exit_with", "`exit(code)`"),
    ("ceil", "`-floor(-x)`"),
    ("slice_from", "`slice(xs, from, len(xs))`"),
];

pub const RT: &[(&str, usize)] = &[
    ("div", 2),
    ("mod", 2),
    ("alloc", 2),
    ("list_new", 1),
    ("list_get", 2),
    ("list_set", 3),
    ("text_new", 2),
    ("map_new", 1),
    ("print_int", 1),
    ("print_text", 1),
    ("print_bool", 1),
    ("list_len", 1),
    ("text_len", 1),
    ("int_to_text", 1),
    ("bool_to_text", 1),
    ("push", 2),
    ("pop", 1),
    ("text_concat", 2),
    ("text_eq", 2),
    ("substr", 3),
    ("ord", 2),
    ("chr", 1),
    ("parse_int", 1),
    ("input", 0),
    ("fault", 1),
    ("text_cmp", 2),
    ("cmp", 2),
    ("map_get", 2),
    ("map_set", 3),
    ("map_has", 2),
    ("map_get_or", 3),
    ("map_remove", 2),
    ("add_to", 3),
    ("truncate", 2),
    ("reserve", 2),
    ("from_bytes", 1),
    ("bytes", 1),
    ("map_keys", 1),
    ("map_len", 1),
    ("sort_ints", 1),
    ("sort_texts", 1),
    ("order_ints", 1),
    ("order_texts", 1),
    ("split", 2),
    ("fields", 1),
    ("trim", 1),
    ("join", 2),
    ("find", 2),
    ("lower", 1),
    ("upper", 1),
    ("is_int", 1),
    ("min", 2),
    ("max", 2),
    ("abs", 1),
    ("insert", 3),
    ("remove_at", 2),
    ("repeat", 2),
    ("reverse", 1),
    ("slice", 3),
    ("fields_on", 2),
    ("is_digits", 1),
    ("is_digit", 1),
    ("is_alpha", 1),
    ("is_space", 1),
    ("sort_by", 2),
    ("heap_push", 2),
    ("heap_pop", 1),
    ("pad_left", 3),
    ("words", 1),
    ("float_add", 2),
    ("float_sub", 2),
    ("float_mul", 2),
    ("float_div", 2),
    ("float_mod", 2),
    ("float_lt", 2),
    ("float_le", 2),
    ("float_gt", 2),
    ("float_ge", 2),
    ("float_eq", 2),
    ("float_ne", 2),
    ("float_neg", 1),
    ("big_add", 2),
    ("big_sub", 2),
    ("big_mul", 2),
    ("big_div", 2),
    ("big_mod", 2),
    ("big_lt", 2),
    ("big_le", 2),
    ("big_gt", 2),
    ("big_ge", 2),
    ("big_eq", 2),
    ("big_ne", 2),
    ("big_neg", 1),
    ("int_to_float", 1),
    ("float_to_int", 1),
    ("float_to_text", 1),
    ("any_to_text", 2),
    ("print_float", 1),
    ("parse_float", 1),
    ("sqrt", 1),
    ("float_bits", 1),
    ("bits_float", 1),
    ("floor", 1),
    ("round", 1),
    ("pow", 2),
    ("float_abs", 1),
    ("float_min", 2),
    ("float_max", 2),
    ("int_to_big", 1),
    ("parse_big", 1),
    ("big_to_text", 1),
    ("print_big", 1),
    ("big_to_int", 1),
    ("big_abs", 1),
    ("big_pow", 2),
    ("is_ok", 1),
    ("pad_right", 3),
    ("read_all", 0),
    ("has_line", 0),
    ("read_line", 0),
    ("write", 1),
    ("printed", 0),
    ("trim_left", 1),
    ("trim_right", 1),
    ("bit_and", 2),
    ("bit_or", 2),
    ("bit_xor", 2),
    ("shift_left", 2),
    ("shift_right", 2),
    ("eq", 2),
    ("copy", 1),
    ("eq_any", 3),
    ("itself", 1),
    ("held", 1),
    ("ushift_right", 2),
    ("rotate_left", 2),
    ("is_float", 1),
    ("starts_with", 2),
    ("find_from", 3),
    ("starts_at", 3),
    ("ends_with", 2),
    ("text_contains", 2),
    ("replace", 3),
    ("list_index_of", 2),
    ("list_contains", 2),
    ("list_concat", 2),
    ("sum_ints", 1),
    ("sum_floats", 1),
    ("min_ints", 1),
    ("max_ints", 1),
    ("min_floats", 1),
    ("max_floats", 1),
    ("map_values", 1),
    ("unique_ints", 1), ("map_plain", 1),
    ("unique_texts", 1),
    ("sorted_ints", 1),
    ("sorted_texts", 1),
    ("sorted_floats", 1),
    ("sort_floats", 1),
    ("order_floats", 1),
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("atan2", 2),
    ("exp", 1),
    ("ln", 1),
    ("log10", 1),
    ("ceil", 1),
    ("args", 0),
    ("env", 1),
    ("read_file", 1),
    ("write_file", 2),
    ("append_file", 2),
    ("file_exists", 1),
    ("list_dir", 1),
    ("remove_file", 1),
    ("now", 0),
    ("clock", 0),
    ("eprint", 1),
    ("exit", 1),
    // For the interpreter and the Rust glue; no source spelling reaches them.
    ("par_run", 2),
    ("par_threads", 0),
    ("is_dir", 1),
    ("file_size", 1),
    ("file_modified", 1),
    ("make_dir", 1),
    ("remove_dir", 1),
    ("rename_file", 2),
    ("open_file", 2),
    ("h_read", 2),
    ("h_read_line", 1),
    ("h_write", 2),
    ("h_close", 1),
    ("h_timeout", 2),
    ("run_process_within", 3),
    ("chan_wait_any", 2),
    ("h_seek", 2),
    ("h_sync", 1),
    ("truncate_file", 2),
    ("flush", 0),
    ("tcp_connect", 2),
    ("tcp_listen", 2),
    ("tcp_accept", 1),
    ("tcp_port", 1),
    ("tcp_peer", 1),
    ("sleep", 1),
    ("run_process", 2),
    ("chan_new", 1),
    ("chan_send", 2),
    ("chan_recv", 3),
    ("chan_close", 1),
    ("chan_closed", 1),
    ("chan_len", 1),
    ("task_spawn", 2),
    ("task_join", 2),
    ("task_done", 1),
    ("retain", 1),
    ("drop", 1),
    ("forever", 1),
    ("refs", 2),
    ("own", 1),
    ("list_slot", 2),
    ("map_slot", 2),
    ("ctx_get", 2),
    ("ctx_push", 3),
    ("ctx_pop", 0),
    ("ctx_reset", 0),
    ("ctx_slot", 1),
    ("ctx_lend", 1),
    ("ctx_unlend", 1),
    ("closure", 4),
    ("call_value", 3),
    ("apply0", 1),
    ("apply1", 2),
    ("apply2", 3),
    ("apply3", 4),
    ("apply4", 5),
    ("apply5", 6),
    ("apply6", 7),
    ("text_append", 2),
    ("alloc_raw", 2),
];
pub const INTERNAL: usize = 8;
/// The last `HIDDEN` are not callable from source either.
pub const HIDDEN: usize = 25;
pub const RT_MAP_NEW: usize = 7;

/// Whether `<` is defined on a type inside a tuple.
fn ordered(t: &Ty) -> bool {
    match t {
        Ty::Int | Ty::Bool | Ty::Text => true,
        Ty::Tuple(ts) => ts.iter().all(ordered),
        _ => false,
    }
}

/// How the runtime treats a map's keys: 0 for words compared as they are
/// (int, bool), 1 for text, 2 for whole values compared part by part.
/// (For a type parameter, see where maps are made: 0 or 3.)
pub fn key_kind(k: &Ty) -> i64 {
    match k {
        // (A float can be a key only as the type a function written for
        // any key type is used with: its bits, as they are.)
        Ty::Int | Ty::Bool | Ty::Float | Ty::Unit => 0,
        Ty::Text => 1,
        _ => 2,
    }
}
pub const RT_DIV: usize = 0;
pub const RT_MOD: usize = 1;
pub const RT_ALLOC: usize = 2;
pub const RT_LIST_NEW: usize = 3;
pub const RT_LIST_GET: usize = 4;
pub const RT_LIST_SET: usize = 5;
pub const RT_TEXT_NEW: usize = 6;

/// Short spellings accepted on input and expanded once, at write time.
pub const SUGAR: &[&str] =
    &["print", "len", "str", "has", "get", "remove", "keys", "sort", "order", "int", "float", "big", "to_int", "ok", "err", "contains", "index_of", "sum", "values", "sorted"];
// `sort_by` is in RT so that `is_builtin` knows it; the checker handles it specially.

/// `for i in range(a, b)` and `for i in range_step(a, b, 2)` with the
/// library's functions count, and make no list: the step, where the loop
/// is one of these. (A step that is not a number written there, or is 0,
/// goes the ordinary way: the library makes the list, or faults.)
pub fn counted(name: &str, args: &[Expr]) -> Option<i64> {
    match (name, args) {
        ("std::range", [_, _]) => Some(1),
        ("std::range_step", [_, _, step]) => match &step.kind {
            EK::Int(n) if *n != 0 => Some(*n),
            EK::Neg(v) => match &v.kind {
                EK::Int(n) if *n > 0 => Some(-*n),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// The expressions directly inside an expression, in the order written.
pub fn kids(e: &Expr) -> Vec<&Expr> {
    match &e.kind {
        EK::Call(_, args, _) | EK::ListLit(args) | EK::Tuple(args) | EK::Variant(_, _, args, _) => args.iter().collect(),
        EK::StructLit(_, fields) => fields.iter().map(|f| &f.1).collect(),
        EK::MapLit(entries) => entries.iter().flat_map(|(k, v)| [k, v]).collect(),
        EK::Leave(o) => o.iter().map(|o| &**o).collect(),
        // (Its body is a function of its own; what it copies in is read here.)
        EK::Lambda(l) => l.captures.iter().map(|c| &c.1).collect(),
        EK::Field(o, _, _) | EK::Neg(o) | EK::Not(o) | EK::Try(o) | EK::Context(_, _, o) => vec![&**o],
        EK::Index(a, b) | EK::Bin(_, a, b) => vec![&**a, &**b],
        EK::IfElse(a, b, c) => vec![&**a, &**b, &**c],
        _ => Vec::new(),
    }
}

thread_local! {
    /// While `stored_at` is inside an `if` or `match`: the last line of that
    /// statement. And for each local stored inside one, that line: only a
    /// change after it certainly follows the storing.
    static FLOOR: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static FLOORS: std::cell::RefCell<HashMap<usize, u32>> = std::cell::RefCell::new(HashMap::new());
}

/// The locals a body reads: named anywhere but as what an assignment or a
/// changing built-in on a line of its own changes, or in the value given to
/// themselves (`n = n + 1` alone reads nothing of `n`).
fn reads(body: &[Stmt], out: &mut std::collections::HashSet<usize>) {
    fn root(e: &Expr) -> Option<usize> {
        match &e.kind {
            EK::Local(_, slot) => Some(*slot),
            EK::Field(o, _, _) | EK::Index(o, _) => root(o),
            _ => None,
        }
    }
    // (The indexes on the way to a place are read.)
    fn place(e: &Expr, out: &mut std::collections::HashSet<usize>) {
        match &e.kind {
            EK::Field(o, _, _) => place(o, out),
            EK::Index(o, i) => {
                place(o, out);
                expr(i, out);
            }
            EK::Local(..) => {}
            _ => expr(e, out),
        }
    }
    fn expr(e: &Expr, out: &mut std::collections::HashSet<usize>) {
        match &e.kind {
            EK::Local(_, slot) => {
                out.insert(*slot);
            }
            EK::Match(s) => reads(std::slice::from_ref(&**s), out),
            // (Calling a function held in a variable reads the variable.)
            EK::Call(_, _, Callee::Local(slot)) => {
                out.insert(*slot);
                kids(e).into_iter().for_each(|k| expr(k, out));
            }
            _ => kids(e).into_iter().for_each(|k| expr(k, out)),
        }
    }
    for s in body {
        match &s.kind {
            SK::Assign(target, value) => {
                place(target, out);
                let mut inner = std::collections::HashSet::new();
                expr(value, &mut inner);
                // (Given to a function of the program, it is read: that
                // function may do anything with it. `ws = wake(ws)`.)
                fn passed(e: &Expr, r: usize, within: bool) -> bool {
                    match &e.kind {
                        EK::Local(_, slot) => within && *slot == r,
                        EK::Call(_, _, Callee::Fn(_) | Callee::Local(_)) => kids(e).into_iter().any(|k| passed(k, r, true)),
                        _ => kids(e).into_iter().any(|k| passed(k, r, within)),
                    }
                }
                if let Some(r) = root(target).filter(|r| !passed(value, *r, false)) {
                    inner.remove(&r);
                }
                out.extend(inner);
            }
            SK::Expr(Expr { kind: EK::Call(_, args, Callee::Rt(i)), .. }) if MUTATORS.contains(&RT[*i].0) && !matches!(RT[*i].0, "pop" | "heap_pop") && args.first().and_then(root).is_some() => {
                place(&args[0], out);
                let mut inner = std::collections::HashSet::new();
                args[1..].iter().for_each(|a| expr(a, &mut inner));
                inner.remove(&root(&args[0]).unwrap());
                out.extend(inner);
            }
            SK::Let { init: e, .. } | SK::LetTuple { init: e, .. } | SK::Return(Some(e)) | SK::Expr(e) | SK::Expect(e) => expr(e, out),
            SK::If(c, a, b) => {
                expr(c, out);
                reads(a, out);
                reads(b, out);
            }
            SK::While(c, b) => {
                expr(c, out);
                reads(b, out);
            }
            SK::For { lo, hi, body, .. } => {
                expr(lo, out);
                expr(hi, out);
                reads(body, out);
            }
            SK::ForEach { list, body, .. } => {
                expr(list, out);
                reads(body, out);
            }
            SK::Match { subject, arms, els, .. } => {
                expr(subject, out);
                arms.iter().for_each(|a| reads(&a.body, out));
                els.iter().for_each(|b| reads(b, out));
            }
            SK::With { value, body, .. } => {
                expr(value, out);
                reads(body, out);
            }
            SK::Return(None) | SK::Break | SK::Continue | SK::Comment(_) => {}
        }
    }
}

/// The last line any statement of a block is on.
fn last_line(body: &[Stmt]) -> u32 {
    body.iter().map(|s| match &s.kind {
        SK::If(_, a, b) => s.line.max(last_line(a)).max(last_line(b)),
        SK::While(_, b) | SK::For { body: b, .. } | SK::ForEach { body: b, .. } | SK::With { body: b, .. } => s.line.max(last_line(b)),
        SK::Match { arms, els, .. } => arms.iter().map(|a| last_line(&a.body)).chain(els.iter().map(|b| last_line(b))).fold(s.line, u32::max),
        _ => s.line,
    }).max().unwrap_or(0)
}

/// Whether a block leaves the function or the loop from its own lines.
fn leaves(body: &[Stmt]) -> bool {
    body.iter().any(|s| matches!(s.kind, SK::Return(_) | SK::Break | SK::Continue))
}

/// For each local, the last line on which it is put, whole, into something
/// else: a field, an item, a map, a struct, list, map, tuple or enum value.
fn stored_at(body: &[Stmt], out: &mut HashMap<usize, u32>) {
    fn mark(e: &Expr, line: u32, out: &mut HashMap<usize, u32>) {
        if let EK::Local(_, slot) = &e.kind {
            let floor = FLOOR.with(|f| f.get());
            FLOORS.with(|f| { let mut f = f.borrow_mut(); let at = f.entry(*slot).or_insert(0); *at = (*at).max(floor); });
            let at = out.entry(*slot).or_insert(0);
            *at = (*at).max(line);
        }
    }
    fn expr(e: &Expr, line: u32, out: &mut HashMap<usize, u32>) {
        let kids: Vec<&Expr> = match &e.kind {
            EK::Call(n, args, _) => {
                if matches!(n.as_str(), "@push" | "@insert" | "@map_set" | "@heap_push") {
                    args[1..].iter().for_each(|a| mark(a, line, out));
                }
                args.iter().collect()
            }
            EK::StructLit(_, fields) => {
                fields.iter().for_each(|f| mark(&f.1, line, out));
                fields.iter().map(|f| &f.1).collect()
            }
            EK::ListLit(xs) | EK::Tuple(xs) | EK::Variant(_, _, xs, _) => {
                xs.iter().for_each(|a| mark(a, line, out));
                xs.iter().collect()
            }
            EK::MapLit(entries) => {
                entries.iter().for_each(|(_, v)| mark(v, line, out));
                entries.iter().flat_map(|(k, v)| [k, v]).collect()
            }
            EK::Leave(o) => o.iter().map(|o| &**o).collect(),
        // (Its body is a function of its own; what it copies in is read here.)
        EK::Lambda(l) => l.captures.iter().map(|c| &c.1).collect(),
        EK::Field(o, _, _) | EK::Neg(o) | EK::Not(o) | EK::Try(o) | EK::Context(_, _, o) => vec![&**o],
            EK::Index(a, b) | EK::Bin(_, a, b) => vec![&**a, &**b],
            EK::IfElse(a, b, c) => vec![&**a, &**b, &**c],
            _ => Vec::new(),
        };
        for k in kids {
            expr(k, line, out);
        }
    }
    for s in body {
        match &s.kind {
            SK::Let { init, .. } | SK::LetTuple { init, .. } => expr(init, s.line, out),
            SK::Assign(target, value) => {
                if !matches!(target.kind, EK::Local(..)) {
                    mark(value, s.line, out);
                }
                expr(target, s.line, out);
                expr(value, s.line, out);
            }
            // What a branch stores and then leaves with, or stores while
            // another branch changes it, was not changed after it was stored.
            SK::If(c, a, b) => {
                expr(c, s.line, out);
                let outer = FLOOR.with(|f| f.replace(f.get().max(last_line(std::slice::from_ref(s)))));
                for branch in [a, b] {
                    if !leaves(branch) {
                        stored_at(branch, out);
                    }
                }
                FLOOR.with(|f| f.set(outer));
            }
            // What a loop stores it may store again on its next turn, with
            // the change in it: not looked at.
            SK::While(c, _) => expr(c, s.line, out),
            SK::For { lo, hi, .. } => {
                expr(lo, s.line, out);
                expr(hi, s.line, out);
            }
            SK::ForEach { list, .. } => expr(list, s.line, out),
            SK::Match { subject, arms, els, .. } => {
                expr(subject, s.line, out);
                let outer = FLOOR.with(|f| f.replace(f.get().max(last_line(std::slice::from_ref(s)))));
                for body in arms.iter().map(|a| &a.body).chain(els.iter()) {
                    if !leaves(body) {
                        stored_at(body, out);
                    }
                }
                FLOOR.with(|f| f.set(outer));
            }
            SK::With { value, body, .. } => {
                expr(value, s.line, out);
                stored_at(body, out);
            }
            SK::Return(Some(v)) | SK::Expr(v) | SK::Expect(v) => expr(v, s.line, out),
            _ => {}
        }
    }
}

/// Renumbers the type parameters in a type.
fn retag_ty(t: &mut Ty, at: &[usize]) {
    match t {
        Ty::Var(_, i) => *i = at[*i],
        Ty::Result(t, e) => {
            retag_ty(t, at);
            retag_ty(e, at);
        }
        Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => retag_ty(t, at),
        Ty::Map(k, v) => {
            retag_ty(k, at);
            retag_ty(v, at);
        }
        Ty::Fn(ps, r) => {
            ps.iter_mut().for_each(|t| retag_ty(t, at));
            retag_ty(r, at);
        }
        Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter_mut().for_each(|t| retag_ty(t, at)),
        _ => {}
    }
}

/// Renumbers the type parameters throughout the body of a function written
/// with `|...|`: in every type, and where a flag is read.
fn retag(e: &mut Expr, at: &[usize]) {
    retag_ty(&mut e.ty, at);
    match &mut e.kind {
        EK::Local(n, slot) if n.starts_with('$') => *slot = at[*slot],
        EK::Call(_, args, _) | EK::ListLit(args) | EK::Tuple(args) | EK::Variant(_, _, args, _) => args.iter_mut().for_each(|a| retag(a, at)),
        EK::Field(o, _, _) | EK::Neg(o) | EK::Not(o) | EK::Try(o) | EK::Flag(o) => retag(o, at),
        EK::Leave(Some(o)) => retag(o, at),
        // (Its body has numbers of its own; what it copies in is read here.)
        EK::Lambda(l) => l.captures.iter_mut().for_each(|c| retag(&mut c.1, at)),
        EK::Index(a, b) | EK::Bin(_, a, b) => {
            retag(a, at);
            retag(b, at);
        }
        EK::IfElse(a, b, c) => {
            retag(a, at);
            retag(b, at);
            retag(c, at);
        }
        EK::Match(s) => {
            if let SK::Match { subject, arms, els, .. } = &mut s.kind {
                retag(subject, at);
                for arm in arms.iter_mut() {
                    arm.tys.iter_mut().for_each(|t| retag_ty(t, at));
                }
                for body in arms.iter_mut().map(|a| &mut a.body).chain(els.iter_mut()) {
                    for s in body.iter_mut() {
                        if let SK::Expr(v) = &mut s.kind {
                            retag(v, at);
                        }
                    }
                }
            }
        }
        EK::StructLit(_, fields) => fields.iter_mut().for_each(|x| retag(&mut x.1, at)),
        EK::MapLit(entries) => entries.iter_mut().for_each(|(k, v)| {
            retag(k, at);
            retag(v, at);
        }),
        EK::Context(_, _, d) => retag(d, at),
        _ => {}
    }
}

/// Whether an expression has no type of its own and takes one from where
/// it is used: an empty `[]` or `{}`, `none`, `err(...)`.
/// The name of the first type parameter a type mentions that is not chosen yet.
fn open_var(t: &Ty, chosen: &[Option<Ty>]) -> Option<String> {
    match t {
        Ty::Var(n, i) => chosen.get(*i).map_or(true, |c| c.is_none()).then(|| n.clone()),
        Ty::Result(t, e) => open_var(t, chosen).or_else(|| open_var(e, chosen)),
        Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => open_var(t, chosen),
        Ty::Map(k, v) => open_var(k, chosen).or_else(|| open_var(v, chosen)),
        Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter().find_map(|t| open_var(t, chosen)),
        Ty::Fn(ps, r) => ps.iter().find_map(|t| open_var(t, chosen)).or_else(|| open_var(r, chosen)),
        _ => None,
    }
}

/// How little an expression says of its own type: 0 for one that says it
/// all, 2 for one that says nothing (`none`, `[]`, a variant with no
/// fields), 1 for one with something in it that does (`some(Chain.Link(1,
/// Chain.End))`). Where two things must be of one type, the one that says
/// more is looked at first.
fn vague(a: &Expr) -> u8 {
    if !untyped(a) {
        return 0;
    }
    let parts: Vec<&Expr> = match &a.kind {
        EK::Variant(_, _, args, _) | EK::Call(_, args, _) | EK::ListLit(args) | EK::Tuple(args) => args.iter().collect(),
        EK::StructLit(_, fields) => fields.iter().map(|f| &f.1).collect(),
        _ => Vec::new(),
    };
    if parts.iter().any(|p| vague(p) < 2) { 1 } else { 2 }
}

/// Whether a place can be read twice with nothing else happening: names,
/// fields and items at positions that are themselves such, or written out.
fn rereadable(a: &Expr) -> bool {
    match &a.kind {
        EK::Local(..) | EK::Int(_) | EK::Str(..) | EK::Bool(_) => true,
        EK::Field(x, ..) => rereadable(x),
        EK::Index(x, i) => rereadable(x) && rereadable(i),
        _ => false,
    }
}

fn untyped(a: &Expr) -> bool {
    match &a.kind {
        // (Or a list of such things, or a tuple with one among its parts.)
        EK::ListLit(x) => x.iter().all(untyped),
        EK::MapLit(x) => x.iter().all(|(_, v)| untyped(v)),
        EK::Tuple(parts) => parts.iter().any(untyped),
        EK::Local(n, _) => n == "none",
        EK::Variant(en, v, _, _) if en == "option" || en == "result" => en == "option" && v == "None",
        // (A struct or a variant written out with one in a field may have
        // a type parameter that only that field would say.)
        EK::StructLit(_, fields) => fields.iter().any(|f| untyped(&f.1)),
        EK::Variant(_, _, args, _) => args.is_empty() || args.iter().any(untyped),
        // (`ok([])` and `some(none)` say no more than what they hold.)
        EK::Call(n, args, _) if matches!(n.as_str(), "ok" | "some" | "@ok" | "@some") && args.len() == 1 => untyped(&args[0]),
        EK::Call(n, _, _) => matches!(n.as_str(), "err" | "@err") || LATE.with(|l| l.borrow().contains(n.trim_start_matches("::"))),
        _ => false,
    }
}

thread_local! {
    /// Functions with a type parameter that only the result mentions.
    static LATE: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

/// The names an expression uses, in the order met, each once: variables
/// read and functions called. (For an expression not yet checked.)
pub fn free_names(e: &Expr, out: &mut Vec<String>) {
    let add = |n: &String, out: &mut Vec<String>| {
        if !out.contains(n) {
            out.push(n.clone());
        }
    };
    match &e.kind {
        EK::Local(n, _) | EK::FnRef(n, _) => add(n, out),
        EK::Call(n, _, _) => add(n, out),
        _ => {}
    }
    match &e.kind {
        EK::Lambda(l) => {
            let mut inner = Vec::new();
            free_names(&l.body, &mut inner);
            for n in inner {
                if !l.params.iter().any(|p| p.0 == n) {
                    add(&n, out);
                }
            }
        }
        EK::Match(st) => {
            if let SK::Match { subject, arms, els, .. } = &st.kind {
                free_names(subject, out);
                for body in arms.iter().map(|a| &a.body).chain(els.iter()) {
                    for s in body {
                        // (An arm's `let` lines read names too.)
                        if let SK::Expr(v) | SK::Let { init: v, .. } | SK::LetTuple { init: v, .. } = &s.kind {
                            free_names(v, out);
                        }
                    }
                }
            }
        }
        _ => {
            for k in kids(e) {
                free_names(k, out);
            }
        }
    }
}

/// Whether an expression leaves instead of producing a value: a `return`
/// where a value was expected, or a call to `fault`.
pub fn diverges(x: &Expr) -> bool {
    match &x.kind {
        EK::Leave(_) | EK::Jump(_) => true,
        EK::Call(n, _, Callee::Rt(_)) => matches!(n.trim_start_matches('@'), "fault" | "exit"),
        _ => false,
    }
}

/// Marks an argument to be held (see `Ck::hold_earlier`).
fn hold(x: &mut Expr) {
    let (ty, line) = (x.ty.clone(), x.line);
    let inner = std::mem::replace(x, Expr { kind: EK::Int(0), ty: Ty::Unit, line });
    *x = Expr { kind: EK::Call("@held".into(), vec![inner], Callee::Rt(rt_id("held"))), ty, line };
}

/// The built-ins that change their first argument where it is.
pub const MUTATORS: &[&str] =
    &["push", "pop", "insert", "remove_at", "reverse", "sort_ints", "sort_texts", "sort_floats", "sort_by", "map_set", "map_remove", "heap_push", "heap_pop", "add_to", "truncate", "reserve"];

/// An expression without the checker's "hold this" mark, if it has one.
pub fn unheld(x: &Expr) -> &Expr {
    match &x.kind {
        EK::Call(n, args, _) if n == "@held" && args.len() == 1 => unheld(&args[0]),
        _ => x,
    }
}

/// Whether a changeable expression goes through a name given by the
/// `match mut` of this number.
fn through(x: &Expr, id: usize) -> bool {
    match &unheld(x).kind {
        EK::Field(o, name, _) => name.strip_prefix('@').and_then(|n| n.split_once(':')).map_or(false, |(n, _)| n.parse() == Ok(id)) || through(o, id),
        EK::Index(l, _) => through(l, id),
        EK::Call(n, args, Callee::Rt(_)) if n == "@map_get" => through(&args[0], id),
        _ => false,
    }
}

/// The name a `match mut` arm gave to the field this reads, if it is one.
pub fn part_name(field: &str) -> Option<&str> {
    field.strip_prefix('@').and_then(|n| n.split_once(':')).map(|(_, name)| name)
}

/// Every expression in these statements, however deep, outermost first.
pub fn each_expr<'b>(body: &'b [Stmt], f: &mut dyn FnMut(&'b Expr)) {
    fn deep<'b>(e: &'b Expr, f: &mut dyn FnMut(&'b Expr)) {
        f(e);
        if let EK::Match(st) = &e.kind {
            each_expr(std::slice::from_ref(&**st), f);
            return;
        }
        for k in kids(e) {
            deep(k, f);
        }
    }
    for s in body {
        match &s.kind {
            SK::Let { init: e, .. } | SK::LetTuple { init: e, .. } | SK::Return(Some(e)) | SK::Expr(e) | SK::Expect(e) => deep(e, f),
            SK::Assign(a, b) => {
                deep(a, f);
                deep(b, f);
            }
            SK::If(c, a, b) => {
                deep(c, f);
                each_expr(a, f);
                each_expr(b, f);
            }
            SK::While(c, body) | SK::ForEach { list: c, body, .. } | SK::With { value: c, body, .. } => {
                deep(c, f);
                each_expr(body, f);
            }
            SK::For { lo, hi, body, .. } => {
                deep(lo, f);
                deep(hi, f);
                each_expr(body, f);
            }
            SK::Match { subject, arms, els, .. } => {
                deep(subject, f);
                for arm in arms {
                    each_expr(&arm.body, f);
                }
                if let Some(body) = els {
                    each_expr(body, f);
                }
            }
            SK::Return(None) | SK::Break | SK::Continue | SK::Comment(_) => {}
        }
    }
}

/// The local a place starts from, if it starts from one.
pub fn root_slot(x: &Expr) -> Option<usize> {
    match &unheld(x).kind {
        EK::Local(_, slot) => Some(*slot),
        EK::Field(o, _, _) | EK::Index(o, _) => root_slot(o),
        EK::Call(n, args, Callee::Rt(_)) if n == "@map_get" => root_slot(&args[0]),
        _ => None,
    }
}

/// The locals a function opens with `match mut`: those are blocks, always.
pub fn opened(body: &[Stmt], out: &mut Vec<usize>) {
    fn root(x: &Expr) -> Option<usize> {
        match &unheld(x).kind {
            EK::Local(_, slot) => Some(*slot),
            EK::Field(o, _, _) | EK::Index(o, _) => root(o),
            EK::Call(n, args, Callee::Rt(_)) if n == "@map_get" => root(&args[0]),
            _ => None,
        }
    }
    for s in body {
        match &s.kind {
            SK::Match { subject, arms, els, mutable } => {
                if *mutable {
                    out.extend(root(subject));
                }
                for arm in arms {
                    opened(&arm.body, out);
                }
                if let Some(body) = els {
                    opened(body, out);
                }
            }
            SK::If(_, a, b) => {
                opened(a, out);
                opened(b, out);
            }
            SK::While(_, body) | SK::For { body, .. } | SK::ForEach { body, .. } | SK::With { body, .. } => opened(body, out),
            _ => {}
        }
    }
}

/// The context a changeable expression starts from, if it starts from one.
pub fn context_root(x: &Expr) -> Option<usize> {
    match &unheld(x).kind {
        EK::Context(_, id, _) => Some(*id),
        EK::Field(o, _, _) => context_root(o),
        EK::Index(l, _) => context_root(l),
        EK::Call(n, args, Callee::Rt(_)) if n == "@map_get" => context_root(&args[0]),
        _ => None,
    }
}

/// The variable a changeable expression starts from: `g` in `g.nodes[i].name`.
pub fn root_of(x: &Expr) -> Option<String> {
    match &unheld(x).kind {
        EK::Local(name, _) | EK::Context(name, _, _) => Some(name.clone()),
        EK::Field(o, _, _) => root_of(o),
        EK::Index(l, _) => root_of(l),
        EK::Call(n, args, Callee::Rt(_)) if n == "@map_get" => root_of(&args[0]),
        _ => None,
    }
}

/// The fields that lead from a local variable to this place, when nothing
/// else does: `["a", "b"]` for `v.a.b`.
fn fields_of(x: &Expr) -> Option<Vec<String>> {
    match &unheld(x).kind {
        EK::Local(..) => Some(Vec::new()),
        EK::Field(o, f, _) => {
            let mut path = fields_of(o)?;
            path.push(f.clone());
            Some(path)
        }
        _ => None,
    }
}

/// Whether a call's `mut` arguments so far already reach what this one
/// does. Two places in one variable are apart only when each is reached by
/// fields alone and the two part ways at some field.
fn twice(seen: &mut Vec<(String, Option<Vec<String>>)>, root: &str, a: &Expr) -> bool {
    let path = fields_of(a);
    let clash = seen.iter().any(|(r, p)| {
        r == root
            && match (p, &path) {
                (Some(p), Some(q)) => p.iter().zip(q).all(|(x, y)| x == y),
                _ => true,
            }
    });
    seen.push((root.to_string(), path));
    clash
}

/// Whether a statement names this local anywhere, a function written in
/// it that copies the local in included.
pub fn names_local(s: &Stmt, slot: usize) -> bool {
    let found = std::cell::Cell::new(false);
    walk(
        std::slice::from_ref(s),
        &mut |e| match &e.kind {
            EK::Local(_, at) if *at == slot => found.set(true),
            EK::Call(_, _, Callee::Local(at)) if *at == slot => found.set(true),
            EK::Lambda(l) if l.captures.iter().any(|c| matches!(c.1.kind, EK::Local(_, at) if at == slot)) => found.set(true),
            _ => {}
        },
        &mut |_| {},
    );
    found.get()
}

/// Calls `f` on every expression in a block, however deep, and `g` on
/// every statement.
pub fn walk(body: &[Stmt], f: &mut dyn FnMut(&Expr), g: &mut dyn FnMut(&Stmt)) {
    fn expr(e: &Expr, f: &mut dyn FnMut(&Expr), g: &mut dyn FnMut(&Stmt)) {
        f(e);
        if let EK::Match(s) = &e.kind {
            walk(std::slice::from_ref(s), f, g);
        }
        for k in kids(e) {
            expr(k, f, g);
        }
    }
    for s in body {
        g(s);
        match &s.kind {
            SK::Let { init: e, .. } | SK::LetTuple { init: e, .. } | SK::Return(Some(e)) | SK::Expr(e) | SK::Expect(e) => expr(e, f, g),
            SK::Assign(a, b) => {
                expr(a, f, g);
                expr(b, f, g);
            }
            SK::If(c, a, b) => {
                expr(c, f, g);
                walk(a, f, g);
                walk(b, f, g);
            }
            SK::While(c, b) => {
                expr(c, f, g);
                walk(b, f, g);
            }
            SK::For { lo, hi, body, .. } => {
                expr(lo, f, g);
                expr(hi, f, g);
                walk(body, f, g);
            }
            SK::ForEach { list, body, .. } => {
                expr(list, f, g);
                walk(body, f, g);
            }
            SK::Match { subject, arms, els, .. } => {
                expr(subject, f, g);
                for arm in arms {
                    walk(&arm.body, f, g);
                }
                if let Some(b) = els {
                    walk(b, f, g);
                }
            }
            SK::With { value, body, .. } => {
                expr(value, f, g);
                walk(body, f, g);
            }
            SK::Return(None) | SK::Break | SK::Continue | SK::Comment(_) => {}
        }
    }
}

pub fn rt_id(name: &str) -> usize {
    RT.iter().position(|(n, _)| *n == name).expect("runtime function")
}

pub fn is_builtin(name: &str) -> bool {
    SUGAR.contains(&name) || RT[INTERNAL..RT.len() - HIDDEN].iter().any(|(n, _)| *n == name)
}

pub const MAX_PARAMS: usize = 16;

/// The interfaces of every definition: all a checker may look at.
#[derive(Default)]
pub struct Env {
    pub fns: HashMap<String, (usize, Vec<Ty>, Ty)>,
    /// For a function with `mut` parameters: which they are.
    pub muts: HashMap<String, Vec<bool>>,
    /// For a function with type parameters: their names.
    pub generic: HashMap<String, Vec<String>>,
    /// The requirements of a function that has them (`where name: ...`):
    /// the names of its last parameters, which a call may leave out.
    pub needs: HashMap<String, Vec<String>>,
    /// By function, the type parameters it uses as the key of a map.
    pub keyed: HashMap<String, Vec<usize>>,
    /// Contexts declared `context mut`.
    pub mut_contexts: std::collections::HashSet<String>,
    /// The contexts that are constants: read as their value, never set.
    pub consts: std::collections::HashSet<String>,
    pub structs: HashMap<String, (usize, Vec<(String, Ty)>)>,
    /// Rust types: present in `structs` with no fields, and only obtainable
    /// from a `rust fn`.
    pub opaque: std::collections::HashSet<String>,
    /// Enums: their variants, each with its fields, in declaration order.
    pub enums: HashMap<String, (usize, Vec<(String, Vec<(String, Ty)>)>)>,
    /// Contexts: id, type and default.
    pub contexts: HashMap<String, (usize, Ty, Expr)>,
}

/// Whether a value of this type is converted when it crosses to Rust (an
/// int becomes `i64`, a text `&str`, ...). Anything else crosses as an
/// opaque value that Rust can only hand back.
pub fn converts(t: &Ty) -> bool {
    match t {
        Ty::Int | Ty::Bool | Ty::Text | Ty::Float => true,
        Ty::List(t) => converts(t),
        Ty::Tuple(ts) => ts.iter().all(converts),
        _ => false,
    }
}

/// Whether a value of this type is a reference to a counted block (and not
/// a number, or a `rust type`, which is a pointer of Rust's own). `handle`
/// says whether a named type is a `rust type`.
pub fn is_ref(t: &Ty, handle: &dyn Fn(&str) -> bool) -> bool {
    match t {
        // (A function value is a block: it may hold values of its own.)
        Ty::Text | Ty::List(_) | Ty::Map(..) | Ty::Big | Ty::Tuple(_) | Ty::Result(..) | Ty::Opt(_) | Ty::Fn(..) => true,
        Ty::Struct(n) => !handle(n),
        Ty::Of(..) => true,
        // Not known until the function runs; see `EK::Flag`.
        Ty::Var(..) => false,
        Ty::Int | Ty::Bool | Ty::Unit | Ty::Float | Ty::Mut(_) | Ty::Error => false,
    }
}

/// The name of the function that compares (`eq`) or writes (`str`) values
/// of a `rust type`: `Version` in scope `semver::` has `semver::version_eq`.
pub fn hook_name(ty: &str, what: &str) -> String {
    let leaf = crate::syntax::leaf(ty);
    let mut snake = String::new();
    for (i, c) in leaf.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            snake.push('_');
        }
        snake.push(c.to_ascii_lowercase());
    }
    format!("{}{snake}_{what}", &ty[..ty.len() - leaf.len()])
}

/// Whether a type mentions the type parameter of this number.
fn mentions(t: &Ty, i: usize) -> bool {
    match t {
        Ty::Var(_, v) => *v == i,
        Ty::Result(t, e) => mentions(t, i) || mentions(e, i),
        Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => mentions(t, i),
        Ty::Map(k, v) => mentions(k, i) || mentions(v, i),
        Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter().any(|t| mentions(t, i)),
        Ty::Fn(ps, r) => ps.iter().any(|t| mentions(t, i)) || mentions(r, i),
        _ => false,
    }
}

/// Whether a type mentions a type parameter.
pub fn has_var(t: &Ty) -> bool {
    match t {
        Ty::Var(..) => true,
        Ty::Result(t, e) => has_var(t) || has_var(e),
        Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => has_var(t),
        Ty::Map(k, v) => has_var(k) || has_var(v),
        Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter().any(has_var),
        Ty::Fn(ps, r) => ps.iter().any(has_var) || has_var(r),
        _ => false,
    }
}

/// Whether a type still mentions a type parameter nothing has been chosen for.
fn has_var_of(t: &Ty, chosen: &[Option<Ty>]) -> bool {
    match t {
        Ty::Var(_, i) => chosen.get(*i).map_or(false, |c| c.is_none()),
        Ty::Result(t, e) => has_var_of(t, chosen) || has_var_of(e, chosen),
        Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => has_var_of(t, chosen),
        Ty::Map(k, v) => has_var_of(k, chosen) || has_var_of(v, chosen),
        Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter().any(|t| has_var_of(t, chosen)),
        Ty::Fn(ps, r) => ps.iter().any(|t| has_var_of(t, chosen)) || has_var_of(r, chosen),
        _ => false,
    }
}

/// How many type parameters a struct with these fields has.
pub fn type_count(fields: &[(String, Ty)]) -> usize {
    (0..).find(|i| !fields.iter().any(|f| crate::syntax::ty_mentions(&f.1, *i))).unwrap()
}

/// Whether any value of the type can be made at all. `struct S { me: S }`
/// has none: an `S` is needed first. (`on`: the types being looked into.)
fn makeable(env: &Env, t: &Ty, on: &mut Vec<String>) -> bool {
    match t {
        Ty::Tuple(ts) => ts.iter().all(|t| makeable(env, t, on)),
        Ty::Struct(n) | Ty::Of(n, _) => {
            if on.contains(n) {
                return false;
            }
            on.push(n.clone());
            let can = if let Some((_, variants)) = env.enums.get(n.as_str()) {
                variants.iter().any(|v| v.1.iter().all(|f| makeable(env, &f.1, on)))
            } else if let Some((_, fields)) = env.structs.get(n.as_str()) {
                fields.iter().all(|f| makeable(env, &f.1, on))
            } else {
                true
            };
            on.pop();
            can
        }
        _ => true,
    }
}

/// How many type parameters an enum with these variants has.
pub fn enum_count(variants: &[(String, Vec<(String, Ty)>)]) -> usize {
    (0..).find(|i| !variants.iter().flat_map(|v| &v.1).any(|f| crate::syntax::ty_mentions(&f.1, *i))).unwrap()
}

/// The fields of a struct with type parameters, for these types.
pub fn fields_for(fields: &[(String, Ty)], args: &[Ty]) -> Vec<(String, Ty)> {
    let chosen: Vec<Option<Ty>> = args.iter().cloned().map(Some).collect();
    fields.iter().map(|(n, t)| (n.clone(), subst(t, &chosen))).collect()
}

/// A type with the types chosen for its type parameters put in.
pub fn subst(t: &Ty, chosen: &[Option<Ty>]) -> Ty {
    match t {
        Ty::Var(_, i) => chosen.get(*i).cloned().flatten().unwrap_or_else(|| t.clone()),
        Ty::Of(n, ts) => Ty::Of(n.clone(), ts.iter().map(|t| subst(t, chosen)).collect()),
        Ty::List(t) => Ty::List(Box::new(subst(t, chosen))),
        Ty::Result(t, e) => Ty::Result(Box::new(subst(t, chosen)), Box::new(subst(e, chosen))),
        Ty::Opt(t) => Ty::Opt(Box::new(subst(t, chosen))),
        Ty::Mut(t) => Ty::Mut(Box::new(subst(t, chosen))),
        Ty::Map(k, v) => Ty::Map(Box::new(subst(k, chosen)), Box::new(subst(v, chosen))),
        Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| subst(t, chosen)).collect()),
        Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(|t| subst(t, chosen)).collect(), Box::new(subst(r, chosen))),
        _ => t.clone(),
    }
}

/// A function with its type parameters given types: every type in it that
/// names one (by name: inside a function written in place they are numbered
/// differently) is the type chosen. What is left takes the same arguments, the hidden
/// ones included, and has no value whose type is not known.
pub fn retype(f: &mut FnDef, chosen: &[(String, Ty)]) {
    fn ty(t: &mut Ty, c: &[(String, Ty)]) {
        match t {
            Ty::Var(n, _) => {
                if let Some((_, to)) = c.iter().find(|(name, _)| name == n) {
                    *t = to.clone();
                }
            }
            Ty::Result(t, e) => {
                ty(t, c);
                ty(e, c);
            }
            Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => ty(t, c),
            Ty::Map(k, v) => {
                ty(k, c);
                ty(v, c);
            }
            Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter_mut().for_each(|t| ty(t, c)),
            Ty::Fn(ps, r) => {
                ps.iter_mut().for_each(|t| ty(t, c));
                ty(r, c);
            }
            _ => {}
        }
    }
    fn expr(e: &mut Expr, c: &[(String, Ty)]) {
        ty(&mut e.ty, c);
        match &mut e.kind {
            EK::Call(_, args, _) | EK::ListLit(args) | EK::Tuple(args) | EK::Variant(_, _, args, _) => args.iter_mut().for_each(|a| expr(a, c)),
            EK::Field(o, _, _) | EK::Neg(o) | EK::Not(o) | EK::Try(o) | EK::Flag(o) | EK::Context(_, _, o) => expr(o, c),
            EK::Index(a, b) | EK::Bin(_, a, b) => {
                expr(a, c);
                expr(b, c);
            }
            EK::StructLit(_, fields) => fields.iter_mut().for_each(|f| expr(&mut f.1, c)),
            EK::MapLit(entries) => entries.iter_mut().for_each(|(k, v)| {
                expr(k, c);
                expr(v, c);
            }),
            EK::IfElse(a, b, d) => {
                expr(a, c);
                expr(b, c);
                expr(d, c);
            }
            EK::Leave(Some(v)) => expr(v, c),
            EK::Lambda(l) => {
                l.params.iter_mut().for_each(|p| {
                    if let Some(t) = &mut p.1 {
                        ty(t, c);
                    }
                });
                expr(&mut l.body, c);
                l.captures.iter_mut().for_each(|cap| expr(&mut cap.1, c));
                l.inner.iter_mut().for_each(|t| ty(t, c));
            }
            EK::Match(s) => stmt(s, c),
            _ => {}
        }
    }
    fn block(b: &mut [Stmt], c: &[(String, Ty)]) {
        b.iter_mut().for_each(|s| stmt(s, c));
    }
    fn stmt(s: &mut Stmt, c: &[(String, Ty)]) {
        match &mut s.kind {
            SK::Let { ty: t, init, .. } => {
                if let Some(t) = t {
                    ty(t, c);
                }
                expr(init, c);
            }
            SK::Assign(a, b) => {
                expr(a, c);
                expr(b, c);
            }
            SK::If(x, a, b) => {
                expr(x, c);
                block(a, c);
                block(b, c);
            }
            SK::While(x, a) => {
                expr(x, c);
                block(a, c);
            }
            SK::For { lo, hi, body, .. } => {
                expr(lo, c);
                expr(hi, c);
                block(body, c);
            }
            SK::ForEach { list, body, .. } => {
                expr(list, c);
                block(body, c);
            }
            SK::Match { subject, arms, els, .. } => {
                expr(subject, c);
                for arm in arms {
                    arm.tys.iter_mut().for_each(|t| ty(t, c));
                    block(&mut arm.body, c);
                }
                if let Some(b) = els {
                    block(b, c);
                }
            }
            SK::LetTuple { init, .. } | SK::Expr(init) | SK::Expect(init) | SK::Return(Some(init)) => expr(init, c),
            SK::With { value, body, .. } => {
                expr(value, c);
                block(body, c);
            }
            SK::Return(None) | SK::Break | SK::Continue | SK::Comment(_) => {}
        }
    }
    for p in &mut f.params {
        ty(&mut p.ty, chosen);
    }
    ty(&mut f.ret, chosen);
    block(&mut f.body, chosen);
}

/// Fits a parameter's type to an argument's, choosing types for the type
/// parameters it mentions. False if they cannot be the same type.
pub fn fit(param: &Ty, arg: &Ty, chosen: &mut Vec<Option<Ty>>) -> bool {
    match (param, arg) {
        (Ty::Var(_, i), a) => match &chosen[*i] {
            Some(t) => t == a,
            None => {
                chosen[*i] = Some(a.clone());
                true
            }
        },
        (Ty::List(p), Ty::List(a)) | (Ty::Opt(p), Ty::Opt(a)) | (Ty::Mut(p), Ty::Mut(a)) => fit(p, a, chosen),
        (Ty::Result(p, pe), Ty::Result(a, ae)) => fit(p, a, chosen) && fit(pe, ae, chosen),
        (Ty::Map(pk, pv), Ty::Map(ak, av)) => fit(pk, ak, chosen) && fit(pv, av, chosen),
        (Ty::Tuple(ps), Ty::Tuple(az)) => ps.len() == az.len() && ps.iter().zip(az).all(|(p, a)| fit(p, a, chosen)),
        (Ty::Of(pn, ps), Ty::Of(an, az)) => pn == an && ps.len() == az.len() && ps.iter().zip(az).all(|(p, a)| fit(p, a, chosen)),
        (Ty::Fn(ps, pr), Ty::Fn(az, ar)) => ps.len() == az.len() && ps.iter().zip(az).all(|(p, a)| fit(p, a, chosen)) && fit(pr, ar, chosen),
        (p, a) => p == a,
    }
}

/// The mask for a block whose words have these types: a bit for each that
/// is a reference, counting from `first`.
pub fn ref_mask<'t>(tys: impl Iterator<Item = &'t Ty>, first: usize, handle: &dyn Fn(&str) -> bool) -> u64 {
    tys.enumerate().filter(|(_, t)| is_ref(t, handle)).fold(0, |m, (i, _)| m | 1 << (i + first))
}

/// Which references a list or map of this type holds, as the runtime counts them.
pub fn holds(t: &Ty, handle: &dyn Fn(&str) -> bool) -> i64 {
    match t {
        Ty::List(item) => is_ref(item, handle) as i64,
        Ty::Map(k, v) => is_ref(k, handle) as i64 | (is_ref(v, handle) as i64) << 1,
        _ => 0,
    }
}

/// The type of every local that has one worth knowing here.
pub fn local_types<'b>(f: &'b FnDef) -> Vec<Option<&'b Ty>> {
    // A `match` used as a value declares names too, wherever it is.
    fn deep<'b>(e: &'b Expr, types: &mut Vec<Option<&'b Ty>>) {
        if let EK::Match(st) = &e.kind {
            walk(std::slice::from_ref(&**st), types);
            return;
        }
        for k in kids(e) {
            deep(k, types);
        }
    }
    fn walk<'b>(body: &'b [Stmt], types: &mut Vec<Option<&'b Ty>>) {
        for s in body {
            match &s.kind {
                SK::Let { init: e, .. } | SK::LetTuple { init: e, .. } | SK::If(e, _, _) | SK::While(e, _) | SK::ForEach { list: e, .. } => deep(e, types),
                SK::Match { subject: e, .. } | SK::With { value: e, .. } | SK::Return(Some(e)) | SK::Expr(e) | SK::Expect(e) => deep(e, types),
                SK::Assign(a, b) | SK::For { lo: a, hi: b, .. } => {
                    deep(a, types);
                    deep(b, types);
                }
                _ => {}
            }
            match &s.kind {
                SK::Let { ty, init, slot, .. } => types[*slot] = Some(ty.as_ref().unwrap_or(&init.ty)),
                SK::LetTuple { names, init, .. } => {
                    if let Ty::Tuple(ts) = &init.ty {
                        for ((name, slot), t) in names.iter().zip(ts) {
                            if name != "_" {
                                types[*slot] = Some(t);
                            }
                        }
                    }
                }
                SK::ForEach { slot, list, body, .. } => {
                    if let Ty::List(t) = &list.ty {
                        types[*slot] = Some(t);
                    }
                    walk(body, types);
                }
                SK::Match { arms, els, mutable, .. } => {
                    for arm in arms {
                        for ((name, slot), t) in arm.binds.iter().zip(&arm.tys) {
                            // (`match mut` names places, not values.)
                            if name != "_" && !*mutable {
                                types[*slot] = Some(t);
                            }
                        }
                        walk(&arm.body, types);
                    }
                    if let Some(body) = els {
                        walk(body, types);
                    }
                }
                SK::If(_, a, b) => {
                    walk(a, types);
                    walk(b, types);
                }
                SK::While(_, body) | SK::For { body, .. } | SK::With { body, .. } => walk(body, types),
                _ => {}
            }
        }
    }
    let mut types: Vec<Option<&Ty>> = vec![None; f.nlocals.max(f.params.len())];
    for (i, p) in f.params.iter().enumerate() {
        types[i] = Some(&p.ty);
    }
    walk(&f.body, &mut types);
    types
}

/// Whether a local is somewhere given a whole new value that does not
/// come from its old one.
fn renewed(body: &[Stmt], slot: usize) -> bool {
    body.iter().any(|s| match &s.kind {
        SK::Assign(Expr { kind: EK::Local(name, at), .. }, v) if *at == slot => {
            let mut used = Vec::new();
            free_names(v, &mut used);
            !used.contains(name)
        }
        SK::If(_, a, b) => renewed(a, slot) || renewed(b, slot),
        SK::While(_, body) | SK::For { body, .. } | SK::ForEach { body, .. } | SK::With { body, .. } => renewed(body, slot),
        SK::Match { arms, els, .. } => arms.iter().any(|a| renewed(&a.body, slot)) || els.as_ref().is_some_and(|b| renewed(b, slot)),
        _ => false,
    })
}

/// The locals a function assigns to after they are first given a value.
pub fn assigned(body: &[Stmt], to: &mut Vec<bool>) {
    for s in body {
        match &s.kind {
            SK::Assign(Expr { kind: EK::Local(_, slot), .. }, _) => to[*slot] = true,
            SK::If(_, a, b) => {
                assigned(a, to);
                assigned(b, to);
            }
            SK::While(_, body) | SK::For { body, .. } | SK::ForEach { body, .. } | SK::With { body, .. } => assigned(body, to),
            SK::Match { arms, els, .. } => {
                for arm in arms {
                    assigned(&arm.body, to);
                }
                if let Some(body) = els {
                    assigned(body, to);
                }
            }
            _ => {}
        }
    }
}

/// Whether a `match` or `if` used as a value gives, in some arm, what only
/// an option can be: `none` (unless a variable has that name) or `some(...)`.
fn optional(e: &Expr, hidden: bool) -> bool {
    let last = |body: &[Stmt]| matches!(body.last(), Some(Stmt { kind: SK::Expr(v), .. }) if optional(v, hidden));
    match &e.kind {
        EK::Local(n, _) => n == "none" && !hidden,
        EK::Variant(en, _, _, _) => en == "option",
        EK::Call(n, _, _) => n == "some" || n == "@some",
        EK::IfElse(_, a, b) => optional(a, hidden) || optional(b, hidden),
        EK::Match(s) => match &s.kind {
            SK::Match { arms, els, .. } => arms.iter().any(|a| last(&a.body)) || els.as_ref().is_some_and(|b| last(b)),
            _ => false,
        },
        _ => false,
    }
}

struct Ck<'a> {
    env: &'a Env,
    scopes: Vec<Vec<(String, usize, Ty, bool)>>,
    n: usize,
    ret: Ty,
    deps: BTreeSet<String>,
    loops: usize,
    in_test: bool,
    /// As `in_test`, but still set inside a function written in place there.
    test_def: bool,
    /// Errors found beyond the ones listed.
    dropped: usize,
    /// Variables made with `let` or `var`: slot, name, line. And the slots
    /// that something has read or assigned.
    lets: Vec<(usize, String, u32)>,
    /// Those of them that are `let`: never changed.
    fixed: Vec<usize>,
    /// Loop and `match` variables: each is a copy of an item or a field.
    copies: std::collections::HashSet<usize>,
    /// The names a `match mut` arm gives to a variant's fields: each stands
    /// for the field where it is.
    parts: HashMap<usize, Expr>,
    /// Inside a `|...|`: the names of the variables of the functions around it.
    around: std::collections::HashSet<String>,
    /// Each `match mut` being checked: its number, and the variable what it
    /// matches starts from.
    opened: Vec<(usize, String)>,
    opens: usize,
    /// The counters of `for i in a..b` loops.
    counters: std::collections::HashSet<usize>,
    /// A `var` given some other value to start with: slot, name, line, and
    /// that value as written. With the line of the statement being checked,
    /// and for each local the last line that used it and the last that
    /// changed it where it is: a copy changed and then never used is nearly
    /// always meant to be a change to what it was copied from.
    taken: Vec<(usize, String, u32, String, bool)>,
    /// The type parameters of the function being checked.
    tparams: Vec<String>,
    /// The name of the definition being checked.
    here: String,
    /// What the arms of the `match` being checked as a value are to give.
    /// How many functions written with `|...|` enclose what is being
    /// checked, and how many this definition has had so far.
    lambdas: usize,
    /// The line of a `?` in the `|...|` being checked, if it has one.
    lam_try: Option<(u32, Ty)>,
    /// Set where a `match` is made around a subject already checked.
    subject_checked: bool,
    lambda_count: usize,
    arm_want: Option<Ty>,
    /// Whether what is being checked is an arm of a `match` used as a value.
    arm_value: bool,
    /// What the call being checked is wanted to give, if that is known:
    /// it can settle a type parameter that no argument does.
    call_want: Option<Ty>,
    /// Remarks made along the way, to go out with the notes.
    remarks: Vec<String>,
    at: std::cell::Cell<u32>,
    last_use: std::cell::RefCell<HashMap<usize, u32>>,
    last_change: std::cell::RefCell<HashMap<usize, u32>>,
    /// Variables changed by a call whose result was wanted.
    kept: std::cell::RefCell<std::collections::HashSet<usize>>,
    used: std::cell::RefCell<std::collections::HashSet<usize>>,
    errors: Vec<String>,
    /// Set when the statement being checked reads a binding whose own
    /// definition failed; errors in such a statement are consequences, not news.
    touched: std::cell::Cell<bool>,
}

const MAX_ERRORS: usize = 6;

/// Things noticed while checking that are not errors: the definition's
/// name, and the remark. Whoever asked for the check takes them.
pub static NOTES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

impl Env {
    /// Records what one definition offers to the others.
    pub fn add(&mut self, id: usize, item: &Item) {
        let name = item.name.clone();
        match &item.kind {
            ItemKind::Fn(f) => {
                if f.declared().any(|p| p.mutable) {
                    self.muts.insert(name.clone(), f.declared().map(|p| p.mutable).collect());
                }
                if !f.tparams.is_empty() {
                    // (One whose type parameter only its result mentions
                    // takes that type from where the call is used.)
                    let said = |t: &String| f.declared().any(|p| p.ty.to_string().split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == t));
                    if !f.tparams.iter().all(said) {
                        LATE.with(|l| l.borrow_mut().insert(name.clone()));
                    }
                    self.generic.insert(name.clone(), f.tparams.clone());
                }
                if !f.tparams.is_empty() {
                    // (Type parameters it keys a map by: what is chosen for
                    // one at a call must be able to be a key.)
                    let pr = crate::print::short();
                    let mut text = pr.body_text(&f.body);
                    for p in f.declared() {
                        text.push_str(&pr.ty(&p.ty));
                        text.push(' ');
                    }
                    text.push_str(&pr.ty(&f.ret));
                    let keyed: Vec<usize> = (0..f.tparams.len()).filter(|i| text.contains(&format!("map[{}, ", f.tparams[*i]))).collect();
                    if !keyed.is_empty() {
                        self.keyed.insert(name.clone(), keyed);
                    }
                }
                if f.needs > 0 {
                    let all: Vec<String> = f.declared().map(|p| p.name.clone()).collect();
                    self.needs.insert(name.clone(), all[all.len() - f.needs..].to_vec());
                }
                self.fns.insert(name, (id, f.declared().map(|p| p.ty.clone()).collect(), f.ret.clone()));
            }
            ItemKind::RustFn { params, ret, .. } => {
                if params.iter().any(|p| p.mutable) {
                    self.muts.insert(name.clone(), params.iter().map(|p| p.mutable).collect());
                }
                self.fns.insert(name, (id, params.iter().map(|p| p.ty.clone()).collect(), ret.clone()));
            }
            ItemKind::Struct(fields) => {
                self.structs.insert(name, (id, fields.iter().map(|p| (p.name.clone(), p.ty.clone())).collect()));
            }
            ItemKind::Enum(variants) => {
                let vs = variants
                    .iter()
                    .map(|(v, fields)| (v.clone(), fields.iter().map(|p| (p.name.clone(), p.ty.clone())).collect()))
                    .collect();
                self.enums.insert(name, (id, vs));
            }
            ItemKind::RustType(_) => {
                self.structs.insert(name.clone(), (id, Vec::new()));
                self.opaque.insert(name);
            }
            // Nothing can call a test, so it has no entry.
            ItemKind::Crate(_) | ItemKind::Test(_) => {}
            ItemKind::Context { ty, default, mutable, constant } => {
                if *mutable {
                    self.mut_contexts.insert(name.clone());
                }
                if *constant {
                    self.consts.insert(name.clone());
                }
                // (A default that names something is refused where the
                // context is checked; a use is not given it to follow.)
                let mut names = Vec::new();
                free_names(default, &mut names);
                names.retain(|n| !n.starts_with('@'));
                let default = if names.is_empty() { default.clone() } else { Expr { kind: EK::Int(0), ty: Ty::Int, line: default.line } };
                self.contexts.insert(name, (id, ty.clone(), default));
            }
        }
    }
}

/// Marks, in the id of a context being read, that it is a constant: its
/// value is the literal it was declared with.
pub const CONST: usize = 1 << 30;

fn e<T>(line: u32, msg: String) -> R<T> {
    Err(format!("line {line}: {msg}"))
}

/// Whether a loop's body can leave the loop with `break` (one that belongs
/// to this loop, not to a loop inside it).
fn breaks(body: &[Stmt]) -> bool {
    // (A `break` where a value was expected, in an arm of a `match`.)
    fn inside(e: &Expr) -> bool {
        match &e.kind {
            EK::Jump(go_on) => !go_on,
            EK::Match(st) => breaks(std::slice::from_ref(&**st)),
            EK::Lambda(_) => false,
            _ => kids(e).into_iter().any(inside),
        }
    }
    body.iter().any(|s| match &s.kind {
        SK::Break => true,
        SK::Let { init: e, .. } | SK::LetTuple { init: e, .. } | SK::Return(Some(e)) | SK::Expr(e) => inside(e),
        SK::Assign(a, b) => inside(a) || inside(b),
        SK::If(c, a, b) if inside(c) || breaks(a) || breaks(b) => true,
        SK::With { value, body, .. } if inside(value) || breaks(body) => true,
        SK::Match { subject, arms, els, .. } if inside(subject) || arms.iter().any(|a| breaks(&a.body)) || els.as_ref().map_or(false, |e| breaks(e)) => true,
        SK::If(_, a, b) => breaks(a) || breaks(b),
        SK::With { body, .. } => breaks(body),
        SK::Match { arms, els, .. } => arms.iter().any(|a| breaks(&a.body)) || els.as_ref().map_or(false, |e| breaks(e)),
        _ => false,
    })
}

fn returns(body: &[Stmt]) -> bool {
    match body.iter().rev().find(|s| !matches!(s.kind, SK::Comment(_))).map(|s| &s.kind) {
        Some(SK::Return(_)) => true,
        Some(SK::If(_, t, f)) => returns(t) && returns(f),
        // A `match` without `else` covers every variant (the checker insists).
        Some(SK::Match { arms, els, .. }) => arms.iter().all(|a| returns(&a.body)) && els.as_ref().map_or(true, |e| returns(e)),
        Some(SK::With { body, .. }) => returns(body),
        // `while true` with no `break` is left only by a `return` inside it.
        Some(SK::While(Expr { kind: EK::Bool(true), .. }, body)) => !breaks(body),
        Some(SK::Expr(Expr { kind: EK::Call(n, _, _), .. })) => n == "@fault" || n == "@exit",
        _ => false,
    }
}

/// An expression written as source, as if at this line.
fn written(source: &str, line: u32) -> Option<Expr> {
    // (Blank lines in front put it on the line it stands for.)
    let pad = "\n".repeat(line.saturating_sub(2) as usize);
    let mut items = crate::syntax::parse_items(&format!("{pad}fn w() {{\n  let it = {source}\n}}\n")).ok()?;
    let ItemKind::Fn(f) = &mut items.pop()?.kind else { return None };
    let SK::Let { init, .. } = f.body.pop()?.kind else { return None };
    Some(init)
}

/// Checks one definition and expands it in place. Returns the names of the
/// definitions whose interfaces it relies on.
pub fn check_item(item: &mut Item, env: &Env) -> R<BTreeSet<String>> {
    let line = item.line;
    let upper = leaf(&item.name).as_bytes()[0].is_ascii_uppercase();
    let mut ck = Ck {
        env,
        scopes: vec![Vec::new()],
        n: 0,
        ret: Ty::Unit,
        deps: BTreeSet::new(),
        loops: 0,
        in_test: false,
        test_def: false,
        dropped: 0,
        lets: Vec::new(),
        fixed: Vec::new(),
        copies: std::collections::HashSet::new(),
        parts: HashMap::new(),
        around: std::collections::HashSet::new(),
        opened: Vec::new(),
        opens: 0,
        counters: std::collections::HashSet::new(),
        taken: Vec::new(),
        tparams: Vec::new(),
        here: item.name.clone(),
        lambdas: 0,
        lam_try: None,
        subject_checked: false,
        lambda_count: 0,
        arm_want: None,
        arm_value: false,
        call_want: None,
        remarks: Vec::new(),
        at: std::cell::Cell::new(0),
        last_use: Default::default(),
        last_change: Default::default(),
        kept: Default::default(),
        used: std::cell::RefCell::new(std::collections::HashSet::new()),
        errors: Vec::new(),
        touched: std::cell::Cell::new(false),
    };
    match &mut item.kind {
        ItemKind::Struct(fields) => {
            if let Some(f) = fields.iter().find(|f| f.mutable) {
                return e(line, format!("`mut` is for a function's parameters; a field is changed whenever the struct holding it can be: write `{}: ...`", f.name));
            }
            if fields.len() > 64 {
                return e(line, "a struct has at most 64 fields; group some in a struct of their own".into());
            }
            if !upper {
                return e(line, format!("struct names start with a capital letter: `{}`", item.name));
            }
            ck.tparams = crate::syntax::struct_tparams(fields);
            for (i, f) in fields.iter().enumerate() {
                ck.ty(&f.ty, line)?;
                if fields[..i].iter().any(|g| g.name == f.name) {
                    return e(line, format!("field `{}` is listed twice", f.name));
                }
            }
            if let Some(f) = fields.iter().find(|f| !makeable(ck.env, &f.ty, &mut vec![item.name.clone()])) {
                return e(line, format!("no `{0}` could ever be made: field `{1}` cannot be filled until a `{0}` exists. Hold it in something that can be empty: `{1}: option[...]` or `{1}: list[...]`", leaf(&item.name), f.name));
            }
            ck.tparams.clear();
        }
        ItemKind::Fn(f) => {
            if upper {
                return e(line, format!("function names start with a lowercase letter: `{}`", item.name));
            }
            // The program's entry point: nothing can pass it anything or
            // take anything from it.
            if item.name == "main" && (!f.params.is_empty() || f.ret != Ty::Unit) {
                return e(line, "`main` is where the program starts: it takes no parameters and returns nothing".into());
            }
            // One hidden parameter for each type parameter, in front.
            if !f.tparams.is_empty() && !f.params.first().map_or(false, |p| p.name.starts_with('$')) {
                let hidden: Vec<Param> = f.tparams.iter().map(|t| Param { name: format!("${t}"), ty: Ty::Int, mutable: false }).collect();
                f.params.splice(0..0, hidden);
            }
            // (A type parameter hides a type of the same name inside its function.)
            for (i, t) in f.tparams.iter().enumerate() {
                if f.tparams[..i].contains(t) {
                    return e(line, format!("the type parameter `{t}` is listed twice"));
                }
                if !f.declared().any(|p| mentions(&p.ty, i)) && !mentions(&f.ret, i) {
                    return e(line, format!("nothing says what `{t}` is: a type parameter must appear in the type of a parameter or in the result"));
                }
            }
            ck.tparams = f.tparams.clone();
            if f.params.len() > MAX_PARAMS {
                return e(line, format!("a function takes at most {MAX_PARAMS} parameters{}; group them in a struct", if f.tparams.is_empty() { "" } else { ", counting each type parameter as one" }));
            }
            ck.ty(&f.ret, line)?;
            ck.ret = f.ret.clone();
            for p in &f.params {
                ck.ty(&p.ty, line)?;
                ck.declare(&p.name, p.ty.clone(), p.mutable, line)?;
            }
            ck.scopes.push(Vec::new());
            ck.stmts(&mut f.body)?;
            if f.ret != Ty::Unit && !returns(&f.body) {
                let last = f.body.last().map_or(line, |s| s.line);
                ck.errors.push(format!(
                    "line {last}: `{}` returns {}, so every path must end with `return` (or `fault`); the last statement does not",
                    item.name, f.ret
                ));
            }
            if !ck.errors.is_empty() {
                if ck.dropped > 0 {
                    let last = ck.errors.last().and_then(|e| e.split(':').next()).unwrap_or("line 1").to_string();
                    ck.errors.push(format!("{last}: ... and {} more error(s) after this one, not listed", ck.dropped));
                }
                if ck.in_test && ck.errors.iter().any(|e| e.contains("unknown function")) {
                    let last = ck.errors.last().and_then(|e| e.split(':').next()).unwrap_or("line 1").to_string();
                    ck.errors.push(format!("{last}: a test is checked like any definition, so what it calls must exist: to write the test first, put a stub of the function in the same write"));
                }
                return Err(ck.errors.join("\n"));
            }
            f.nlocals = ck.n;
            // Not an error, but nearly always a mistake or a leftover.
            let used = ck.used.borrow();
            let mut notes = NOTES.lock().unwrap();
            let mut read = std::collections::HashSet::new();
            reads(&f.body, &mut read);
            for (slot, name, at) in &ck.lets {
                if !used.contains(slot) || (!read.contains(slot) && ck.fixed.contains(slot)) {
                    notes.push((item.name.clone(), format!("line {at}: `{name}` is set but never used")));
                } else if !read.contains(slot) {
                    notes.push((item.name.clone(), format!("line {at}: `{name}` is changed but never read: nothing uses what is put in it")));
                }
            }
            for r in &ck.remarks {
                notes.push((item.name.clone(), r.clone()));
            }
            let (uses, changes) = (ck.last_use.borrow(), ck.last_change.borrow());
            for (slot, name, at, from, named) in &ck.taken {
                let Some(changed) = changes.get(slot) else { continue };
                let unused = uses.get(slot).map_or(true, |u| u <= changed) && !ck.kept.borrow().contains(slot);
                // (When porting, every changed copy is worth a look.)
                if unused || std::env::var_os("CAUDLE_NOTE_CALLS").is_some() {
                    let after = if unused { format!(", and `{name}` is not used after them") } else { String::new() };
                    let fix = if *named {
                        format!("To change the original, change it by its own name, or write the copy back afterwards: `{from} = {name}`")
                    } else {
                        "What a function returns is a value of its own: to change what it was read from, change that by its own name".to_string()
                    };
                    notes.push((
                        item.name.clone(),
                        format!("line {at}: `{name}` is a copy of `{from}`, so the changes made to `{name}` (last on line {changed}) are not made to `{from}`{after}. {fix}"),
                    ));
                }
            }
            // Stored, then changed: what was stored is the value as it was.
            let mut stored = HashMap::new();
            FLOORS.with(|f| f.borrow_mut().clear());
            stored_at(&f.body, &mut stored);
            for (slot, name, _) in &ck.lets {
                let floor = FLOORS.with(|f| f.borrow().get(slot).copied().unwrap_or(0));
                if let (Some(put), Some(changed)) = (stored.get(slot), changes.get(slot).filter(|c| **c > floor)) {
                    // (A value changed again and then used is a value being
                    // worked on, with an earlier state of it kept on purpose.)
                    // (One given a fresh value after being stored, `cur = []`,
                    // is being started again, not changed.)
                    if changed > put && uses.get(slot).map_or(true, |u| u <= changed) && !renewed(&f.body, *slot) {
                        notes.push((
                            item.name.clone(),
                            format!("line {put}: `{name}` is stored here, and what is stored is the value as it is at that moment: the changes made to `{name}` after it (line {changed}) are not in what was stored. Store it after changing it, or change it where it was stored"),
                        ));
                    }
                }
            }
        }
        ItemKind::Test(f) => {
            if upper {
                return e(line, format!("test names start with a lowercase letter: `{}`", item.name));
            }
            ck.in_test = true;
            ck.test_def = true;
            ck.ret = Ty::Unit;
            ck.scopes.push(Vec::new());
            ck.stmts(&mut f.body)?;
            if !ck.errors.is_empty() {
                if ck.dropped > 0 {
                    let last = ck.errors.last().and_then(|e| e.split(':').next()).unwrap_or("line 1").to_string();
                    ck.errors.push(format!("{last}: ... and {} more error(s) after this one, not listed", ck.dropped));
                }
                if ck.in_test && ck.errors.iter().any(|e| e.contains("unknown function")) {
                    let last = ck.errors.last().and_then(|e| e.split(':').next()).unwrap_or("line 1").to_string();
                    ck.errors.push(format!("{last}: a test is checked like any definition, so what it calls must exist: to write the test first, put a stub of the function in the same write"));
                }
                return Err(ck.errors.join("\n"));
            }
            f.nlocals = ck.n;
            // Not an error, but nearly always a mistake or a leftover.
            let used = ck.used.borrow();
            let mut notes = NOTES.lock().unwrap();
            let mut read = std::collections::HashSet::new();
            reads(&f.body, &mut read);
            for (slot, name, at) in &ck.lets {
                if !used.contains(slot) || (!read.contains(slot) && ck.fixed.contains(slot)) {
                    notes.push((item.name.clone(), format!("line {at}: `{name}` is set but never used")));
                } else if !read.contains(slot) {
                    notes.push((item.name.clone(), format!("line {at}: `{name}` is changed but never read: nothing uses what is put in it")));
                }
            }
            for r in &ck.remarks {
                notes.push((item.name.clone(), r.clone()));
            }
            let (uses, changes) = (ck.last_use.borrow(), ck.last_change.borrow());
            for (slot, name, at, from, named) in &ck.taken {
                let Some(changed) = changes.get(slot) else { continue };
                let unused = uses.get(slot).map_or(true, |u| u <= changed) && !ck.kept.borrow().contains(slot);
                // (When porting, every changed copy is worth a look.)
                if unused || std::env::var_os("CAUDLE_NOTE_CALLS").is_some() {
                    let after = if unused { format!(", and `{name}` is not used after them") } else { String::new() };
                    let fix = if *named {
                        format!("To change the original, change it by its own name, or write the copy back afterwards: `{from} = {name}`")
                    } else {
                        "What a function returns is a value of its own: to change what it was read from, change that by its own name".to_string()
                    };
                    notes.push((
                        item.name.clone(),
                        format!("line {at}: `{name}` is a copy of `{from}`, so the changes made to `{name}` (last on line {changed}) are not made to `{from}`{after}. {fix}"),
                    ));
                }
            }
            // Stored, then changed: what was stored is the value as it was.
            let mut stored = HashMap::new();
            FLOORS.with(|f| f.borrow_mut().clear());
            stored_at(&f.body, &mut stored);
            for (slot, name, _) in &ck.lets {
                let floor = FLOORS.with(|f| f.borrow().get(slot).copied().unwrap_or(0));
                if let (Some(put), Some(changed)) = (stored.get(slot), changes.get(slot).filter(|c| **c > floor)) {
                    // (A value changed again and then used is a value being
                    // worked on, with an earlier state of it kept on purpose.)
                    // (One given a fresh value after being stored, `cur = []`,
                    // is being started again, not changed.)
                    if changed > put && uses.get(slot).map_or(true, |u| u <= changed) && !renewed(&f.body, *slot) {
                        notes.push((
                            item.name.clone(),
                            format!("line {put}: `{name}` is stored here, and what is stored is the value as it is at that moment: the changes made to `{name}` after it (line {changed}) are not in what was stored. Store it after changing it, or change it where it was stored"),
                        ));
                    }
                }
            }
        }
        ItemKind::RustFn { params, ret, .. } => {
            if upper {
                return e(line, format!("function names start with a lowercase letter: `{}`", item.name));
            }
            if params.len() > MAX_PARAMS {
                return e(line, format!("a function takes at most {MAX_PARAMS} parameters"));
            }
            ck.ty(ret, line)?;
            if matches!(ret, Ty::Fn(..)) {
                return e(line, "a `rust fn` cannot return a function".into());
            }
            for p in params.iter() {
                ck.ty(&p.ty, line)?;
                // A callback's own parameters and result may be anything but functions.
                if let Ty::Fn(ps, r) = &p.ty {
                    if ps.iter().chain(std::iter::once(&**r)).any(|t| matches!(t, Ty::Fn(..))) {
                        return e(line, format!("the callback `{}` cannot itself take or return a function", p.name));
                    }
                }
            }
            for (i, p) in params.iter().enumerate() {
                if params[..i].iter().any(|q| q.name == p.name) {
                    return e(line, format!("parameter `{}` is listed twice", p.name));
                }
            }
        }
        ItemKind::Enum(variants) => {
            ck.tparams = crate::syntax::enum_tparams(variants);
            if !upper {
                return e(line, format!("enum names start with a capital letter: `{}`", item.name));
            }
            if variants.iter().any(|v| v.1.len() > 63) {
                return e(line, "a variant has at most 63 fields; group them in a struct".into());
            }
            if variants.is_empty() {
                return e(line, "an enum needs at least one variant".into());
            }
            for (i, (v, fields)) in variants.iter().enumerate() {
                if !v.as_bytes()[0].is_ascii_uppercase() {
                    return e(line, format!("variant names start with a capital letter: `{v}`"));
                }
                if variants[..i].iter().any(|w| w.0 == *v) {
                    return e(line, format!("variant `{v}` is listed twice"));
                }
                for f in fields {
                    ck.ty(&f.ty, line)?;
                }
            }
            if !variants.iter().any(|v| v.1.iter().all(|f| makeable(ck.env, &f.ty, &mut vec![item.name.clone()]))) {
                return e(line, format!("no `{0}` could ever be made: every variant holds something that cannot be made until a `{0}` exists. Add a variant that holds none, like `End`", leaf(&item.name)));
            }
        }
        ItemKind::RustType(_) => {
            if !upper {
                return e(line, format!("type names start with a capital letter: `{}`", item.name));
            }
        }
        ItemKind::Crate(_) => {}
        ItemKind::Context { ty, default, mutable, constant } => {
            if upper {
                return e(line, format!("{} names start with a lowercase letter: `{}`", if *constant { "constant" } else { "context" }, item.name));
            }
            let plain = |t: &Ty| matches!(t, Ty::Int | Ty::Float | Ty::Text | Ty::Bool);
            if *constant && !(plain(ty) || matches!(ty, Ty::List(t) if plain(t))) {
                return e(line, "a constant is an int, a float, a text or a bool, written as a literal, or a list of those; for anything else write a function that returns it".into());
            }
            ck.ty(ty, line)?;
            fn one(x: &Expr) -> bool {
                match &x.kind {
                    EK::Int(_) | EK::Hex(..) | EK::Bool(_) | EK::Float(_) | EK::Str(..) | EK::Char(_) => true,
                    EK::Neg(v) => matches!(v.kind, EK::Int(_) | EK::Hex(..) | EK::Float(_)),
                    // (A negative float, as it is stored.)
                    EK::Call(n, args, _) => n == "@float_neg" && matches!(args.first().map(|a| &a.kind), Some(EK::Float(_))),
                    _ => false,
                }
            }
            let literal = match &default.kind {
                // A table: a constant list of literals.
                EK::ListLit(items) if *constant => items.iter().all(one),
                _ if one(default) => true,
                // Something to add to, for a context that code changes.
                EK::ListLit(items) => *mutable && items.is_empty(),
                EK::MapLit(entries) => *mutable && entries.is_empty(),
                _ => false,
            };
            if !literal {
                if *constant {
                    return e(line, "a constant's value must be a literal: a number, `true`, `false` or a text, or a list of those (no arithmetic or calls; write a function for a worked-out value)".into());
                }
                return e(line, "a context's default must be a literal: a number, `true`, `false` or a text (or, for a `context mut`, `[]` or `{}`)".into());
            }
            let ty = ty.clone();
            ck.expr(default, Some(&ty))?;
            if default.ty != ty {
                return e(line, format!("the default must be {ty}, found {}", default.ty));
            }
        }
    }
    ck.deps.remove(&item.name);
    Ok(ck.deps)
}

impl<'a> Ck<'a> {
    fn ty(&mut self, t: &Ty, line: u32) -> R<()> {
        match t {
            Ty::List(t) => self.ty(t, line),
            Ty::Map(k, v) => {
                // (A type parameter: whatever the caller's type is. The rule
                // below is for types written out.)
                if !matches!(**k, Ty::Int | Ty::Text | Ty::Bool | Ty::Var(..)) {
                    fn plain(t: &Ty) -> bool {
                        match t {
                            Ty::Map(..) | Ty::Big | Ty::Fn(..) | Ty::Mut(_) | Ty::Unit | Ty::Error => false,
                            Ty::Result(t, e) => plain(t) && plain(e),
                            Ty::List(t) | Ty::Opt(t) => plain(t),
                            Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter().all(plain),
                            _ => true,
                        }
                    }
                    let whole = matches!(**k, Ty::Tuple(_) | Ty::Struct(_) | Ty::Of(..) | Ty::Opt(_) | Ty::List(_));
                    let why = match &**k {
                        Ty::Float => Some("a float (for a key that is one float, use its bits: `float_bits(x)`)"),
                        Ty::Result(..) => Some("a result (a key can be an option)"),
                        _ if !whole || !plain(k) => self.key_fault(k, &mut Vec::new()).or(Some("something that cannot be a key")),
                        _ => self.key_fault(k, &mut Vec::new()),
                    };
                    if let Some(why) = why {
                        return e(line, format!("a map key is an int, a text or a bool, or a tuple, struct, enum, option or list whose parts are those or floats; {k} is or holds {why}"));
                    }
                }
                self.ty(k, line)?;
                self.ty(v, line)
            }
            Ty::Opt(t) if **t == Ty::Unit => e(line, "an option holds a value; for yes or no, use bool".into()),
            Ty::Result(t, e) => {
                self.ty(t, line)?;
                // (The runtime keeps an error as a counted word: a text, or
                // a value of a struct or an enum.)
                if !matches!(**e, Ty::Text | Ty::Struct(_) | Ty::Of(..) | Ty::Var(..)) {
                    return self::e(line, format!("a result's error is a text, or a struct or an enum of yours (`result[{t}, MyError]`), not `{e}`: wrap it in one"));
                }
                self.ty(e, line)
            }
            Ty::Opt(t) => self.ty(t, line),
            Ty::Fn(ps, r) => {
                ps.iter().try_for_each(|t| self.ty(if let Ty::Mut(inner) = t { inner } else { t }, line))?;
                self.ty(r, line)
            }
            Ty::Var(n, i) => {
                if self.tparams.get(*i) != Some(n) {
                    return e(line, format!("unknown type `{n}`"));
                }
                Ok(())
            }
            Ty::Mut(_) => e(line, "`mut` goes before a parameter (`mut xs: list[int]`) or a parameter's type in a function type (`fn(mut list[int])`), nowhere else".into()),
            Ty::Tuple(ts) => ts.iter().try_for_each(|t| self.ty(t, line)),
            Ty::Struct(n) => {
                if !self.env.structs.contains_key(n) && !self.env.enums.contains_key(n) {
                    return e(line, format!("unknown type `{n}`"));
                }
                let k = match (self.env.structs.get(n), self.env.enums.get(n)) {
                    (Some((_, fields)), _) => type_count(fields),
                    (_, Some((_, variants))) => enum_count(variants),
                    _ => 0,
                };
                {
                    if k > 0 {
                        return e(line, format!("`{n}` takes {k} type{}: write it with {}, like `{n}[{}]`", if k == 1 { "" } else { "s" }, if k == 1 { "a type" } else { "a type for each" }, vec!["int"; k].join(", ")));
                    }
                }
                self.deps.insert(n.clone());
                Ok(())
            }
            Ty::Of(n, args) => {
                let k = match (self.env.structs.get(n), self.env.enums.get(n)) {
                    (Some((_, fields)), _) => type_count(fields),
                    (_, Some((_, variants))) => enum_count(variants),
                    _ => return e(line, format!("unknown type `{n}`")),
                };
                if k == 0 {
                    return e(line, format!("`{n}` has no type parameters: write `{n}`"));
                }
                if k != args.len() {
                    return e(line, format!("`{n}` takes {k} type{}, and {} {} given", if k == 1 { "" } else { "s" }, args.len(), if args.len() == 1 { "is" } else { "are" }));
                }
                self.deps.insert(n.clone());
                args.iter().try_for_each(|t| self.ty(t, line))
            }
            _ => Ok(()),
        }
    }

    fn declare(&mut self, name: &str, ty: Ty, mutable: bool, line: u32) -> R<usize> {
        if leaf(name).as_bytes()[0].is_ascii_uppercase() {
            return e(line, format!("variable names start with a lowercase letter: `{name}`"));
        }
        // `_` holds a value nobody will read: it can be written any number of
        // times and cannot be used.
        if name == "_" {
            self.n += 1;
            return Ok(self.n - 1);
        }
        if self.scopes[0].iter().any(|v| v.0 == name) && self.scopes.len() > 1 {
            return e(line, format!("`{name}` is already a parameter of this function (or, in a function written in place, a variable from around it); choose another name"));
        }
        if self.scopes.iter().flatten().any(|v| v.0 == name) {
            return e(line, format!("`{name}` is already defined in this scope or an enclosing one; choose another name"));
        }
        let slot = self.n;
        self.n += 1;
        self.scopes.last_mut().unwrap().push((name.to_string(), slot, ty, mutable));
        Ok(slot)
    }

    /// For a function name that is not one: what is called that here, when
    /// the name is one used elsewhere for something this language has, or
    /// is a letter or two from a name that exists.
    /// A built-in, or a function with type parameters, named where a
    /// function of `n` arguments is wanted, `map(ws, len)`: the same as
    /// `|a| len(a)`, which is what it becomes. (The parameter names are
    /// how the printer knows to write the name alone again.)
    /// The function a call's types come with for a requirement `need` of the
    /// function called: the caller's own of that name (it requires the same,
    /// or holds one), else the one defined beside a type the requirement
    /// mentions, else one in the caller's scope or an enclosing one, else
    /// the built-in that does this for any value.
    fn required(&mut self, need: &str, want: &Ty, callee: &str, line: u32) -> R<Expr> {
        let Ty::Fn(ps, gives) = want else { return e(line, format!("`{callee}` requires `{need}`, which is not a function")) };
        let mut names: Vec<String> = Vec::new();
        if self.lookup(need).is_some() {
            names.push(need.to_string());
        }
        fn mentioned(t: &Ty, out: &mut Vec<String>) {
            match t {
                Ty::Struct(n) | Ty::Of(n, _) => {
                    if !out.contains(n) {
                        out.push(n.clone());
                    }
                    if let Ty::Of(_, ts) = t {
                        ts.iter().for_each(|t| mentioned(t, out));
                    }
                }
                Ty::Result(t, e) => {
                    mentioned(t, out);
                    mentioned(e, out);
                }
                Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => mentioned(t, out),
                Ty::Map(k, v) => {
                    mentioned(k, out);
                    mentioned(v, out);
                }
                Ty::Tuple(ts) => ts.iter().for_each(|t| mentioned(t, out)),
                _ => {}
            }
        }
        let mut types = Vec::new();
        ps.iter().for_each(|p| mentioned(p, &mut types));
        // (Then what it gives: `zero: fn() -> T` takes nothing.)
        mentioned(gives, &mut types);
        let scope_of = |n: &str| n.rsplit_once("::").map_or(String::new(), |p| p.0.to_string());
        let mut scopes: Vec<String> = types.iter().map(|t| scope_of(t)).collect();
        // The caller's scope and those around it, then those of the
        // function that requires it: a library's own `compare` for lists
        // serves its callers elsewhere.
        for from in [self.here.as_str(), callee] {
            let mut here = scope_of(from);
            loop {
                if !scopes.contains(&here) {
                    scopes.push(here.clone());
                }
                if here.is_empty() {
                    break;
                }
                here = scope_of(&here);
            }
        }
        for sc in &scopes {
            let full = if sc.is_empty() { need.to_string() } else { format!("{sc}::{need}") };
            if !self.env.fns.contains_key(full.as_str()) {
                continue;
            }
            // (A variable of the name that does not fit is passed over
            // too: the function it hides is written `::name`.)
            let full = if self.lookup(&full).is_some() && ps.len() <= 6 { format!("::{full}") } else { full };
            if !names.contains(&full) {
                names.push(full);
            }
        }
        // (`compare` for what `<` orders; `to_text` for anything, as `str` writes it.)
        let builtin = match need {
            "compare" if ps.len() == 2 && ps[0] == ps[1] => match &ps[0] {
                Ty::Bool => Some("|a, b| std::order_of(!a && b, a && !b)"),
                // (A float that is not a number goes after every number, and is the same as itself.)
                Ty::Float => Some("|a, b| std::order_of(a < b || (a == a && b != b), a > b || (a != a && b == b))"),
                t if ordered(t) => Some("|a, b| std::order_of(a < b, a > b)"),
                _ => None,
            },
            "to_text" if ps.len() == 1 && ps[0] == Ty::Text => Some("|a| a"),
            "to_text" if ps.len() == 1 => Some("|a| @str(a)"),
            _ => None,
        };
        let mut why = String::new();
        for (i, n) in names.iter().map(|n| n.as_str()).chain(builtin).enumerate() {
            // (The built-in by its own name, whatever is defined here.)
            let own = i == names.len();
            let mut x = Expr { kind: EK::Local(if own { format!("@{n}") } else { n.to_string() }, 0), ty: Ty::Unit, line };
            if own {
                let Some(l) = written(n, line) else { continue };
                x = l;
            } else if let Some(top) = n.strip_prefix("::") {
                let params: Vec<(String, Option<Ty>, usize)> = (0..ps.len()).map(|i| (format!("__a{i}"), None, 0)).collect();
                let args = params.iter().map(|p| Expr { kind: EK::Local(p.0.clone(), 0), ty: Ty::Unit, line }).collect();
                let body = Expr { kind: EK::Call(format!("::{top}"), args, Callee::Unresolved), ty: Ty::Unit, line };
                x.kind = EK::Lambda(Box::new(crate::syntax::Lambda { params, body, captures: Vec::new(), inner: Vec::new(), nlocals: 0, index: 0 }));
            } else {
                self.named_fn(&mut x, ps.len());
            }
            // (One passed over is not something this definition uses.)
            let deps = self.deps.clone();
            match self.want(&mut x, want, &format!("`{n}`, which `{callee}` requires as `{need}`,")) {
                Ok(()) => return Ok(x),
                Err(err) if why.is_empty() => why = format!("\n  ({err})"),
                Err(_) => {}
            }
            self.deps = deps;
        }
        let beside = types.first().map_or(String::new(), |t| format!(" beside `{t}`"));
        e(line, format!("`{callee}` requires `{need}: {want}`, and no such function was found: define `{need}`{beside} with that signature, or give one as the last argument of the call{why}"))
    }

    fn named_fn(&self, x: &mut Expr, n: usize) {
        let (EK::Local(name, _) | EK::FnRef(name, _)) = &x.kind else { return };
        if n > 6 || name == "none" || self.scopes.iter().flatten().any(|v| &v.0 == name) || self.env.contexts.contains_key(name.as_str()) {
            return;
        }
        let known = match self.env.fns.get(name.as_str()) {
            // (One with a `mut` parameter cannot be wrapped: `|...|` has none.)
            Some(_) => self.env.generic.contains_key(name.as_str()) && !self.env.muts.contains_key(name.as_str()),
            None => RT[..RT.len() - HIDDEN].iter().any(|r| r.0 == name.as_str() && !r.0.starts_with('@')) || SUGAR.contains(&name.as_str()),
        };
        if !known {
            return;
        }
        let line = x.line;
        let at = |kind| {
            let mut e = x.clone();
            e.kind = kind;
            e.line = line;
            e
        };
        let params: Vec<(String, Option<Ty>, usize)> = (0..n).map(|i| (format!("__a{i}"), None, 0)).collect();
        let args = params.iter().map(|p| at(EK::Local(p.0.clone(), 0))).collect();
        let body = at(EK::Call(name.clone(), args, Callee::Unresolved));
        x.kind = EK::Lambda(Box::new(crate::syntax::Lambda { params, body, captures: Vec::new(), inner: Vec::new(), nlocals: 0, index: 0 }));
    }

    fn instead(&self, name: &str) -> String {
        let leaf = crate::syntax::leaf(name);
        // (A variable of the name hides a function of the library's.)
        if self.scopes.iter().flatten().any(|v| v.0 == name) {
            return format!(": `{name}` here is the variable or parameter of that name, which is not a function and hides the library's `{name}`; give the variable another name");
        }
        if let Some((_, hint)) = OTHER_NAMES.iter().find(|(n, _)| *n == leaf) {
            return format!("; here that is {hint}");
        }
        if leaf.len() < 4 {
            return String::new();
        }
        // (One edit away, or the same letters with the `_` elsewhere.)
        let close = |other: &str| {
            let (a, b): (Vec<char>, Vec<char>) = (leaf.chars().collect(), other.chars().collect());
            if a.iter().filter(|c| **c != '_').eq(b.iter().filter(|c| **c != '_')) {
                return true;
            }
            if a.len().abs_diff(b.len()) > 1 {
                return false;
            }
            let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
            let post = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
            a.len().max(b.len()) - pre - post <= 1
        };
        let mut near: Vec<String> = self.env.fns.keys().filter(|n| close(crate::syntax::leaf(n))).map(|n| n.strip_prefix("std::").unwrap_or(n).to_string()).collect();
        near.extend(RT.iter().map(|r| r.0).filter(|n| !n.starts_with('@') && is_builtin(n) && close(n)).map(str::to_string));
        near.sort();
        near.dedup();
        // (Written with a scope: a name in that scope is the likelier one.)
        let scope = crate::syntax::scope_of(name);
        if !scope.is_empty() && near.iter().any(|n| crate::syntax::scope_of(n).ends_with(scope)) {
            near.retain(|n| crate::syntax::scope_of(n).ends_with(scope));
        }
        match near.as_slice() {
            [] => String::new(),
            [one] => format!("; did you mean `{one}`?"),
            many => format!("; did you mean one of {}?", many.iter().take(4).map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ")),
        }
    }

    fn lookup(&self, name: &str) -> Option<&(String, usize, Ty, bool)> {
        let v = self.scopes.iter().flatten().find(|v| v.0 == name);
        if let Some(v) = v {
            self.used.borrow_mut().insert(v.1);
            self.last_use.borrow_mut().insert(v.1, self.at.get());
        }
        if matches!(v, Some((_, _, Ty::Error, _))) {
            self.touched.set(true);
        }
        v
    }

    /// An arm of a `match`. Used as a value, its last line is the value
    /// and the lines before it are ordinary statements.
    fn arm_body(&mut self, body: &mut [Stmt]) -> R<()> {
        if !self.arm_value || body.len() < 2 {
            return self.stmts(body);
        }
        let n = body.len() - 1;
        let want = self.arm_want.take();
        self.arm_value = false;
        let before = self.stmts(&mut body[..n]);
        self.arm_value = true;
        self.arm_want = want;
        before?;
        self.stmts(&mut body[n..])
    }

    fn block(&mut self, body: &mut [Stmt]) -> R<()> {
        self.scopes.push(Vec::new());
        let r = self.stmts(body);
        self.scopes.pop();
        r
    }

    /// Checks each statement, collecting errors instead of stopping at the
    /// first, so one write reports everything wrong with a definition.
    fn stmts(&mut self, body: &mut [Stmt]) -> R<()> {
        for s in body {
            self.touched.set(false);
            if let Err(err) = self.stmt(s) {
                if let SK::Let { name, .. } = &s.kind {
                    if self.scopes.iter().flatten().all(|v| v.0 != *name) {
                        self.scopes.last_mut().unwrap().push((name.clone(), 0, Ty::Error, true));
                    }
                }
                if !self.touched.get() {
                    if self.errors.len() < MAX_ERRORS {
                        self.errors.push(err);
                    } else {
                        self.dropped += 1;
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether an expression names something that can be changed where it
    /// is: a `var`, a `mut` parameter, or a field, item or map entry of one.
    /// Everything else is a value, and a change to it would be lost.
    /// A function written where it is used. Its parameters' types are
    /// written, or come from where it is used; each variable of the
    /// function around it that its body names is copied in when it is made.
    fn lambda(&mut self, l: &mut Lambda, want: Option<(Vec<Ty>, Ty)>, line: u32) -> R<Ty> {
        // What the body should give, where that is known: an empty `[]` or
        // an `err(...)` there takes its type from it.
        let gives = want.as_ref().map(|w| w.1.clone()).filter(|t| *t != Ty::Error && *t != Ty::Unit);
        // (Where a function that gives nothing is wanted, a number or a
        // bool the body gives is dropped: `task::start(|| chan::send(c, v))`.)
        let wants_nothing = matches!(&want, Some((_, Ty::Unit)));
        let want = want.map(|w| w.0);
        if let Some(w) = &want {
            if w.len() != l.params.len() {
                return e(line, format!("a function of {} parameter(s) is wanted here; this `|...|` has {}", w.len(), l.params.len()));
            }
        }
        let mut tys = Vec::new();
        for i in 0..l.params.len() {
            let t = match (&l.params[i].1, want.as_ref().map(|w| &w[i])) {
                (Some(t), _) => {
                    let t = t.clone();
                    self.ty(&t, line)?;
                    t
                }
                (None, Some(Ty::Mut(_))) => return e(line, "a function that changes its argument cannot be written with `|...|`, nor can a built-in that does be named as a value; write a named function with a `mut` parameter".into()),
                (None, Some(t)) if *t != Ty::Error => t.clone(),
                _ => {
                    let name = &l.params[i].0;
                    if name.starts_with("__a") {
                        return e(line, "nothing here says which types this function, named as a value, is to take: write it in place with its parameters' types, `|a: int, b: int| name(a, b)`".into());
                    }
                    return e(line, format!("nothing here says what `{name}` is; write its type, as in `|{name}: int| ...`"));
                }
            };
            // (Written or not, the type is one this definition depends on:
            // it is written in the stored form.)
            self.ty(&t, line)?;
            l.params[i].1 = Some(t.clone());
            tys.push(t);
        }
        // What the body names of the function around it.
        let mut names = Vec::new();
        free_names(&l.body, &mut names);
        // (And what the functions it calls require with `where`: a call
        // that leaves that out takes this function's own of the name.)
        let needed: Vec<String> = names.iter().filter_map(|n| self.env.needs.get(n.trim_start_matches("::"))).flatten().cloned().collect();
        for n in needed {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        l.captures.clear();
        for name in names {
            if l.params.iter().any(|p| p.0 == name) || self.lookup(&name).is_none() {
                continue;
            }
            let mut read = Expr { kind: EK::Local(name.clone(), 0), ty: Ty::Unit, line };
            self.expr(&mut read, None)?;
            l.captures.push((name, read, 0));
        }
        // In a function with type parameters, what each type turned out to
        // be is copied in too: the body needs it as the function does.
        let flags = self.tparams.clone();
        for (i, t) in flags.iter().enumerate() {
            l.captures.push((format!("${t}"), Expr { kind: EK::Local(format!("${t}"), i), ty: Ty::Int, line }, 0));
        }
        if l.params.len() + l.captures.len() > MAX_PARAMS {
            return e(line, format!("this `|...|` has {} parameter(s) and uses {} variable(s) of the function around it; the two together can be at most {MAX_PARAMS}. Put some of them in a struct", l.params.len(), l.captures.len() - flags.len()));
        }
        l.index = self.lambda_count;
        self.lambda_count += 1;
        // The body is checked as a function of its own.
        let around = self.around.clone();
        self.around.extend(self.scopes.iter().flatten().map(|v| v.0.clone()));
        let scopes = std::mem::replace(&mut self.scopes, vec![Vec::new()]);
        let n = std::mem::replace(&mut self.n, 0);
        let loops = std::mem::replace(&mut self.loops, 0);
        let in_test = std::mem::replace(&mut self.in_test, false);
        let copies = std::mem::take(&mut self.copies);
        let counters = std::mem::take(&mut self.counters);
        let parts = std::mem::take(&mut self.parts);
        let opened = std::mem::take(&mut self.opened);
        let taken = std::mem::take(&mut self.taken);
        let last_use = std::mem::take(&mut *self.last_use.borrow_mut());
        let last_change = std::mem::take(&mut *self.last_change.borrow_mut());
        let arm_want = self.arm_want.take();
        let arm_value = std::mem::replace(&mut self.arm_value, false);
        self.lambdas += 1;
        let outer_try = self.lam_try.take();
        let mut checked = Ok(());
        for i in 0..l.params.len() {
            let (name, ty) = (l.params[i].0.clone(), tys[i].clone());
            match self.declare(&name, ty, false, line) {
                Ok(slot) => l.params[i].2 = slot,
                Err(err) => checked = Err(err),
            }
        }
        for c in l.captures.iter_mut() {
            match self.declare(&c.0, c.1.ty.clone(), false, line) {
                Ok(slot) => c.2 = slot,
                Err(err) => checked = Err(err),
            }
        }
        if checked.is_ok() {
            checked = self.expr(&mut l.body, gives.as_ref());
        }
        if let (Some((at, failed)), true) = (self.lam_try.clone(), checked.is_ok()) {
            match &l.body.ty {
                Ty::Result(_, mine) if **mine == failed => {}
                Ty::Result(_, mine) => checked = e(at, format!("`?` would return this error, a {failed}, from a `|...|` whose errors are {mine}: turn one into the other first with `map_err(r, |e| ...)?`")),
                _ => checked = e(at, format!("`?` returns the error from this `|...|`, so the `|...|` must itself give a result[...], and it gives {}: wrap its value in `ok(...)`", l.body.ty)),
            }
        }
        self.lam_try = outer_try;
        l.nlocals = self.n;
        let result = if wants_nothing && matches!(l.body.ty, Ty::Int | Ty::Bool | Ty::Float) { Ty::Unit } else { l.body.ty.clone() };
        // Inside, a type parameter is known by the slot of its copied flag.
        let at: Vec<usize> = l.captures[l.captures.len() - flags.len()..].iter().map(|c| c.2).collect();
        l.inner = tys.iter().cloned().chain(l.captures.iter().map(|c| c.1.ty.clone())).collect();
        if !at.is_empty() && checked.is_ok() {
            retag(&mut l.body, &at);
            l.inner.iter_mut().for_each(|t| retag_ty(t, &at));
        }
        self.lambdas -= 1;
        self.scopes = scopes;
        self.n = n;
        self.loops = loops;
        self.in_test = in_test;
        self.copies = copies;
        self.counters = counters;
        self.parts = parts;
        self.around = around;
        self.opened = opened;
        self.taken = taken;
        *self.last_use.borrow_mut() = last_use;
        *self.last_change.borrow_mut() = last_change;
        self.arm_want = arm_want;
        self.arm_value = arm_value;
        checked?;
        Ok(Ty::Fn(tys, Box::new(result)))
    }

    /// Whether a place is the same place each time it is worked out: its
    /// indexes and keys are constants or names that never change.
    fn steady(&self, x: &Expr) -> bool {
        fn fixed(ck: &Ck, x: &Expr) -> bool {
            match &x.kind {
                EK::Int(_) | EK::Hex(..) | EK::Char(_) | EK::Bool(_) | EK::Str(..) => true,
                EK::Local(name, _) => ck.lookup(name).map_or(false, |v| !v.3),
                EK::Field(o, _, _) => fixed(ck, o),
                _ => false,
            }
        }
        match &unheld(x).kind {
            EK::Field(o, _, _) => self.steady(o),
            EK::Index(l, i) => self.steady(l) && fixed(self, i),
            EK::Call(n, args, Callee::Rt(_)) if n == "@map_get" => self.steady(&args[0]) && fixed(self, &args[1]),
            _ => true,
        }
    }

    fn changeable(&self, x: &Expr, what: &str) -> R<()> {
        self.unopened(x)?;
        self.changeable_in(x, what)
    }

    /// A place may not be changed while a `match mut` has it open, except
    /// through the names the arm gave.
    fn unopened(&self, x: &Expr) -> R<()> {
        let x = unheld(x);
        for (id, root) in &self.opened {
            if root_of(x).as_deref() == Some(root.as_str()) && !through(x, *id) {
                return e(x.line, format!("`{root}` is open in a `match mut`, whose arm names parts of it: inside the arm, change it through those names only. (Read it freely; to change another part of `{root}`, do it before or after the `match mut`.)"));
            }
        }
        Ok(())
    }

    fn changeable_in(&self, x: &Expr, what: &str) -> R<()> {
        let x = unheld(x);
        match &x.kind {
            EK::Local(name, slot) => {
                let Some(v) = self.scopes.iter().flatten().find(|v| v.0 == *name) else { return Ok(()) };
                if v.3 {
                    self.last_change.borrow_mut().insert(*slot, self.at.get());
                    return Ok(());
                }
                let ty = &v.2;
                // Which built-in or function wants to change it, when that
                // is not plain from the line.
                let why = if what.starts_with('`') { format!(" ({what} has to be something that can be changed)") } else { String::new() };
                let msg = if self.lambdas > 0 && self.scopes[0].iter().any(|p| p.0 == *name) {
                    format!("inside `|...|`, `{name}` is the function's own: a parameter, or a copy of the variable outside, which a change here would not reach. Have the function return the new value instead")
                } else if self.scopes[0].iter().any(|p| p.0 == *name) {
                    format!("`{name}` is a parameter, and a function does not change what it is given unless it says so. To change the caller's value, declare it `mut {name}: {ty}`; to change a copy, make one: `var {name}2 = {name}`")
                } else if self.counters.contains(slot) {
                    format!("`{name}` is the loop's counter, which the loop sets; to step some other way, use a `while` loop with a `var`")
                } else if self.copies.contains(slot) {
                    format!("`{name}` is a copy of the item, so changing it would change nothing else. Change the item where it is (`xs[i]...` in a `for i in 0..len(xs)`), or copy it into a `var` if a changed copy is what you want")
                } else {
                    format!("`{name}` was declared with `let`, so it never changes; declare it with `var`")
                };
                e(x.line, msg + &why)
            }
            EK::Context(name, _, _) => {
                if self.env.mut_contexts.contains(name.trim_start_matches("::")) {
                    return Ok(());
                }
                if self.env.consts.contains(name.trim_start_matches("::")) {
                    return e(x.line, format!("`{name}` is a constant, which nothing changes. For a copy to change, write `var mine = {name}`"));
                }
                e(x.line, format!("`{name}` is a context that code only reads. To let code change it (inside a `with` that sets it), declare it `context mut {name}: ...`"))
            }
            EK::Field(o, _, _) => self.changeable_in(o, what),
            EK::Index(l, _) => self.changeable_in(l, what),
            EK::Call(n, args, Callee::Rt(_)) if n == "@map_get" => self.changeable_in(&args[0], what),
            _ => e(x.line, format!("{what} must be something that can be changed: a `var`, a `mut` parameter, or a field, item or map entry of one. This is a value, and a change to it would be lost. (What a function returns is a value of its own, not the thing the function read it from: to change that, change it by its own name, or have a function take it as a `mut` parameter.)")),
        }
    }

    /// What, in a value of this type, has no equality: a function, or a
    /// Rust value.
    /// The description of a type that `tr_any_to_text` walks (see rt.c).
    /// A value as `print` writes it: a text as it is, anything else through `str`.
    /// For a `rust type`: the function that says whether two are equal
    /// (`what` "eq") or writes one as text ("str"), if the program has it:
    /// for `Version`, `version_eq(a: Version, b: Version) -> bool` and
    /// `version_str(a: Version) -> text`, beside the type.
    fn hook(&mut self, t: &Ty, what: &str) -> Option<(String, usize)> {
        let Ty::Struct(n) = t else { return None };
        if !self.env.opaque.contains(n) {
            return None;
        }
        let name = hook_name(n, what);
        let (id, params, ret) = self.env.fns.get(&name)?;
        let fits = match what {
            "eq" => params.len() == 2 && params.iter().all(|p| p == t) && *ret == Ty::Bool,
            _ => params.len() == 1 && params[0] == *t && *ret == Ty::Text,
        };
        if !fits {
            return None;
        }
        let id = *id;
        self.deps.insert(name.clone());
        Some((name, id))
    }

    fn as_text(&mut self, a: Expr) -> R<Expr> {
        let line = a.line;
        if let Some((name, id)) = self.hook(&a.ty, "str") {
            return Ok(Expr { kind: EK::Call(name, vec![a], Callee::Fn(id)), ty: Ty::Text, line });
        }
        let conv = match &a.ty {
            Ty::Text => return Ok(a),
            Ty::Int => "int_to_text",
            Ty::Bool => "bool_to_text",
            Ty::Float => "float_to_text",
            Ty::Big => "big_to_text",
            Ty::List(_) | Ty::Map(..) | Ty::Tuple(_) | Ty::Opt(_) | Ty::Result(..) | Ty::Struct(_) | Ty::Of(..) => {
                let mut desc = String::new();
                let ty = a.ty.clone();
                if let Err(why) = self.describe(&ty, &mut Vec::new(), &mut desc) {
                    let how = match &ty {
                        Ty::Struct(n) if self.env.opaque.contains(n) => format!(". To let `print` and `str` write a {ty}, define `rust fn {}(a: {ty}) -> text {{ format!(\"{{:?}}\", a) }}`", crate::syntax::leaf(&hook_name(n, "str"))),
                        _ => String::new(),
                    };
                    return e(line, format!("`print` cannot write a value of type {ty}: it holds {why}{how}"));
                }
                let d = Expr { kind: EK::Str(desc, std::cell::Cell::new(0)), ty: Ty::Text, line };
                return Ok(Expr { kind: EK::Call("@any_to_text".into(), vec![a, d], Callee::Rt(rt_id("any_to_text"))), ty: Ty::Text, line });
            }
            t => return e(line, format!("`print` cannot write a value of type {t}")),
        };
        Ok(Expr { kind: EK::Call(format!("@{conv}"), vec![a], Callee::Rt(rt_id(conv))), ty: Ty::Text, line })
    }

    fn describe(&mut self, t: &Ty, seen: &mut Vec<String>, out: &mut String) -> Result<(), &'static str> {
        match t {
            Ty::Int => out.push('i'),
            Ty::Bool => out.push('b'),
            Ty::Float => out.push('f'),
            Ty::Big => out.push('g'),
            Ty::Text => out.push('t'),
            Ty::Unit => out.push('u'),
            Ty::List(t) => {
                out.push('L');
                self.describe(t, seen, out)?;
            }
            Ty::Opt(t) => {
                out.push('O');
                self.describe(t, seen, out)?;
            }
            Ty::Result(t, e) => {
                out.push('R');
                self.describe(t, seen, out)?;
                self.describe(e, seen, out)?;
            }
            Ty::Map(k, v) => {
                out.push('M');
                self.describe(k, seen, out)?;
                self.describe(v, seen, out)?;
            }
            Ty::Tuple(ts) => {
                out.push('(');
                for t in ts {
                    self.describe(t, seen, out)?;
                }
                out.push(')');
            }
            Ty::Struct(n) | Ty::Of(n, _) => {
                let args: &[Ty] = if let Ty::Of(_, a) = t { a } else { &[] };
                if self.env.opaque.contains(n) {
                    return Err("a Rust value");
                }
                // (What is written follows the type: a change to it is a
                // change to this.)
                self.deps.insert(n.clone());
                let full = t.to_string();
                // (A type that holds itself with an ever larger type inside
                // has no end to describe.)
                if full.len() > 2000 {
                    return Err("a type that holds itself with ever larger types inside, which has no end");
                }
                if seen.contains(&full) {
                    out.push('@');
                    out.push_str(&full);
                    out.push(';');
                    return Ok(());
                }
                seen.push(full.clone());
                // (Named in full, as it is written from the top scope; the
                // library's without `std::`.)
                let leaf = n.strip_prefix("std::").unwrap_or(n);
                if let Some((_, variants)) = self.env.enums.get(n) {
                    let chosen: Vec<Option<Ty>> = args.iter().cloned().map(Some).collect();
                    out.push_str(&format!("E{full};{leaf}{{"));
                    for v in variants.clone() {
                        out.push_str(&v.0);
                        out.push('(');
                        for f in &v.1 {
                            self.describe(&subst(&f.1, &chosen), seen, out)?;
                        }
                        out.push(')');
                    }
                    out.push('}');
                } else if let Some((_, fields)) = self.env.structs.get(n) {
                    out.push_str(&format!("S{full};{leaf}{{"));
                    for f in fields_for(fields, args).iter() {
                        out.push_str(&f.0);
                        out.push(':');
                        self.describe(&f.1, seen, out)?;
                    }
                    out.push('}');
                } else {
                    return Err("a value that cannot be written");
                }
            }
            Ty::Fn(..) | Ty::Mut(_) => return Err("a function"),
            Ty::Var(..) => return Err("a value of a type parameter, which is not known here"),
            Ty::Error => return Err("a value that cannot be written"),
        }
        Ok(())
    }

    /// Why a value of this type cannot be a map key, if it cannot: it holds
    /// something with no order-free hash (a map, a big) or that cannot be
    /// compared.
    fn key_fault(&self, t: &Ty, seen: &mut Vec<String>) -> Option<&'static str> {
        match t {
            Ty::Map(..) => Some("a map"),
            Ty::Big => Some("a big"),
            Ty::Fn(..) | Ty::Mut(_) => Some("a function"),
            Ty::Result(t, e) => self.key_fault(t, seen).or_else(|| self.key_fault(e, seen)),
            Ty::List(t) | Ty::Opt(t) => self.key_fault(t, seen),
            Ty::Tuple(ts) => ts.iter().find_map(|t| self.key_fault(t, seen)),
            Ty::Of(n, args) => {
                if n == "std::sorted::Map" || n == "std::sorted_text::Map" || n == "std::ordered::Map" {
                    return Some("a sorted map");
                }
                if seen.contains(n) {
                    return None;
                }
                seen.push(n.clone());
                if let Some((_, variants)) = self.env.enums.get(n) {
                    let chosen: Vec<Option<Ty>> = args.iter().cloned().map(Some).collect();
                    return variants.iter().flat_map(|v| &v.1).find_map(|f| self.key_fault(&subst(&f.1, &chosen), seen));
                }
                let (_, fields) = self.env.structs.get(n)?;
                fields_for(fields, args).iter().find_map(|f| self.key_fault(&f.1, seen))
            }
            Ty::Struct(n) => {
                if seen.contains(n) {
                    return None;
                }
                seen.push(n.clone());
                if self.env.opaque.contains(n) {
                    return Some("a Rust value");
                }
                if let Some((_, variants)) = self.env.enums.get(n) {
                    return variants.iter().flat_map(|v| &v.1).find_map(|f| self.key_fault(&f.1, seen));
                }
                if let Some((_, fields)) = self.env.structs.get(n) {
                    return fields.iter().find_map(|f| self.key_fault(&f.1, seen));
                }
                None
            }
            _ => None,
        }
    }

    fn incomparable(&self, t: &Ty, seen: &mut Vec<String>) -> Option<&'static str> {
        match t {
            // (A float inside something else is compared exactly, bit for
            // bit. Two floats on their own compare as numbers.)
            Ty::Fn(..) | Ty::Mut(_) => Some("a function"),
            Ty::Result(t, e) => self.incomparable(t, seen).or_else(|| self.incomparable(e, seen)),
            Ty::List(t) | Ty::Opt(t) => self.incomparable(t, seen),
            Ty::Map(_, v) => self.incomparable(v, seen),
            Ty::Tuple(ts) => ts.iter().find_map(|t| self.incomparable(t, seen)),
            // (Two sorted maps that hold the same things may be cut into
            // pieces differently, so their fields do not say whether they
            // are equal.)
            Ty::Of(n, _) if n == "std::sorted::Map" || n == "std::sorted_text::Map" || n == "std::ordered::Map" => {
                Some("a sorted map, whose pieces depend on the order it was filled in (`sorted::same(a, b)` says whether two hold the same)")
            }
            Ty::Of(n, args) => {
                if seen.contains(n) {
                    return None;
                }
                seen.push(n.clone());
                if let Some((_, variants)) = self.env.enums.get(n) {
                    let chosen: Vec<Option<Ty>> = args.iter().cloned().map(Some).collect();
                    return variants.iter().flat_map(|v| &v.1).find_map(|f| self.incomparable(&subst(&f.1, &chosen), seen));
                }
                let (_, fields) = self.env.structs.get(n)?;
                fields_for(fields, args).iter().find_map(|f| self.incomparable(&f.1, seen))
            }
            Ty::Struct(n) => {
                if seen.contains(n) {
                    return None;
                }
                seen.push(n.clone());
                if self.env.opaque.contains(n) {
                    return Some("a Rust value");
                }
                if let Some((_, fields)) = self.env.structs.get(n) {
                    return fields.iter().find_map(|f| self.incomparable(&f.1, seen));
                }
                if let Some((_, variants)) = self.env.enums.get(n) {
                    return variants.iter().flat_map(|v| &v.1).find_map(|f| self.incomparable(&f.1, seen));
                }
                None
            }
            _ => None,
        }
    }

    /// Whether an expression names something that can be changed where it
    /// is, without saying anything if not (see `changeable`).
    fn can_change(&self, x: &Expr) -> bool {
        match &unheld(x).kind {
            EK::Local(name, _) => self.scopes.iter().flatten().find(|v| v.0 == *name).map_or(false, |v| v.3),
            EK::Context(name, _, _) => self.env.mut_contexts.contains(name.trim_start_matches("::")),
            EK::Field(o, _, _) | EK::Index(o, _) => self.can_change(o),
            EK::Call(n, args, Callee::Rt(_)) if n == "@map_get" => self.can_change(&args[0]),
            _ => false,
        }
    }

    fn want(&mut self, x: &mut Expr, ty: &Ty, what: &str) -> R<()> {
        self.expr(x, Some(ty))?;
        if x.ty != *ty {
            return e(x.line, format!("{what} must be {ty}, found {}", x.ty));
        }
        Ok(())
    }

    /// Checks the right-hand side of a statement, the one place `expr?` is
    /// allowed: it gives the value of a result, or returns its error.
    fn value(&mut self, x: &mut Expr, want: Option<&Ty>) -> R<()> {
        let line = x.line;
        let EK::Try(inner) = &mut x.kind else { return self.expr(x, want) };
        // (An `err(...)` under `?` is one of this function's errors.)
        let fails = match &self.ret {
            Ty::Result(_, e) => (**e).clone(),
            _ => Ty::Text,
        };
        let wanted = want.map(|t| Ty::Result(Box::new(t.clone()), Box::new(fails.clone())));
        // (Where the wanted type decides what a part is, and a part is a
        // `none` or a `some(...)`, it is an option that is wanted.)
        let hidden = self.scopes.iter().flatten().any(|v| v.0 == "none");
        let wanted = match want {
            Some(t) if optional(inner, hidden) => Some(Ty::Opt(Box::new(t.clone()))),
            _ => wanted,
        };
        self.expr(inner, wanted.as_ref())?;
        // On an option: its value, or `none` returned from this function.
        // It is the `match` that says so, and is shown as `?` again.
        if matches!(inner.ty, Ty::Opt(_)) {
            if self.lambdas > 0 {
                return e(line, "`?` on an option cannot be used inside `|...|`: use `match`, or `value_or(x, default)`".into());
            }
            if !matches!(self.ret, Ty::Opt(_)) && !self.in_test {
                return e(line, "`?` on an option returns `none` from this function, so the function must itself return an option[...]; otherwise say what `none` means here with `match` or `value_or(x, default)`".into());
            }
            let at = |kind: EK| Expr { kind, ty: Ty::Unit, line };
            let subject = std::mem::replace(&mut **inner, at(EK::Int(0)));
            let arm = |variant: &str, binds: Vec<(String, usize)>, value: Expr| Arm { variant: variant.into(), binds, tys: Vec::new(), tag: 0, body: vec![Stmt { kind: SK::Expr(value), line }], line };
            let arms = vec![
                arm("some", vec![("?".to_string(), 0)], at(EK::Local("?".into(), 0))),
                // (In a test there is nothing to return to: the test fails.)
                if self.in_test {
                    arm("none", Vec::new(), at(EK::Call("fault".into(), vec![at(EK::Str("`?` on an option that is `none`".into(), std::cell::Cell::new(0)))], Callee::Unresolved)))
                } else {
                    arm("none", Vec::new(), at(EK::Leave(Some(Box::new(at(EK::Variant("option".into(), "None".into(), Vec::new(), 1)))))))
                },
            ];
            *x = at(EK::Match(Box::new(Stmt { kind: SK::Match { subject, arms, els: None, mutable: false }, line })));
            self.subject_checked = true;
            return self.expr(x, want);
        }
        let Ty::Result(t, failed) = inner.ty.clone() else {
            return e(line, format!("`?` needs a result[...] or an option[...], found {}", inner.ty));
        };
        // In a test, `?` on an error fails the test with that error.
        // Inside `|...|`, `?` returns the error from the `|...|` itself,
        // which must then give a result (checked when its body's type is known).
        // In a test, an error that is not a text fails the test as `str` writes it.
        if self.in_test && self.lambdas == 0 && *failed != Ty::Text {
            let at = |kind: EK| Expr { kind, ty: Ty::Unit, line };
            let subject = std::mem::replace(&mut **inner, at(EK::Int(0)));
            let arm = |variant: &str, binds: Vec<(String, usize)>, value: Expr| Arm { variant: variant.into(), binds, tys: Vec::new(), tag: 0, body: vec![Stmt { kind: SK::Expr(value), line }], line };
            let said = at(EK::Bin(
                Op::Add,
                Box::new(at(EK::Str("`?` met an error: ".into(), std::cell::Cell::new(0)))),
                Box::new(at(EK::Call("str".into(), vec![at(EK::Local("?e".into(), 0))], Callee::Unresolved))),
            ));
            let value = if *t == Ty::Unit { Vec::new() } else { vec![("?".to_string(), 0)] };
            let given = if *t == Ty::Unit { at(EK::Int(0)) } else { at(EK::Local("?".into(), 0)) };
            let arms = vec![arm("ok", value, given), arm("err", vec![("?e".to_string(), 0)], at(EK::Call("fault".into(), vec![said], Callee::Unresolved)))];
            *x = at(EK::Match(Box::new(Stmt { kind: SK::Match { subject, arms, els: None, mutable: false }, line })));
            self.subject_checked = true;
            return self.expr(x, want);
        }
        let other = |mine: &Ty| format!("`?` would return this error, a {failed}, from a function whose errors are {mine}. Turn one into the other first: `map_err(r, |e| ...)?`{}", if *mine == Ty::Text { " (`|e| str(e)` for the error as text)" } else { "" });
        if self.lambdas > 0 {
            match &self.lam_try {
                Some((_, first)) if *first != *failed => return e(line, other(first)),
                _ => {}
            }
            self.lam_try.get_or_insert((line, (*failed).clone()));
            x.ty = *t;
            return Ok(());
        }
        match &self.ret {
            Ty::Result(_, mine) if **mine != *failed && !self.in_test => return e(line, other(mine)),
            Ty::Result(..) => {}
            _ if self.in_test => {}
            _ => return e(line, "`?` returns the error from this function, so the function must itself return a result[...]".into()),
        }
        x.ty = *t;
        Ok(())
    }

    /// A built-in named as a value, kept as `|__a0| len(__a0)`, is shown
    /// as `len` again. Where a variable of that name is in reach the name
    /// alone would mean the variable, so there the parameters get names
    /// the printer leaves as they are.
    fn keep_long(&self, x: &mut Expr) {
        let EK::Lambda(l) = &mut x.kind else { return };
        if l.params.is_empty() || !l.params.iter().enumerate().all(|(i, p)| p.0 == format!("__a{i}")) {
            return;
        }
        let EK::Call(name, args, _) = &mut l.body.kind else { return };
        let leaf = name.trim_start_matches('@');
        if !self.scopes.iter().flatten().any(|v| v.0 == leaf) {
            return;
        }
        for (i, p) in l.params.iter_mut().enumerate() {
            p.0 = format!("__b{i}");
        }
        for a in args.iter_mut() {
            if let EK::Local(n, _) = &mut a.kind {
                if let Some(rest) = n.strip_prefix("__a") {
                    *n = format!("__b{rest}");
                }
            }
        }
    }

    fn stmt(&mut self, s: &mut Stmt) -> R<()> {
        // `return fault("...")` is `fault("...")`: it ends the program there.
        if matches!(&s.kind, SK::Return(Some(x)) if matches!(&x.kind, EK::Call(n, _, _) if matches!(n.as_str(), "fault" | "exit"))) {
            let SK::Return(Some(x)) = std::mem::replace(&mut s.kind, SK::Break) else { unreachable!() };
            s.kind = SK::Expr(x);
        }
        let line = s.line;
        self.at.set(line);
        // `sort_by(xs, |a, b| ...)` with the function written in place is
        // `xs = sorted_by(xs, |a, b| ...)`, which is what it becomes.
        if let SK::Expr(Expr { kind: EK::Call(name, args, _), .. }) = &s.kind {
            // (So is one whose rule is a variable or parameter that holds a
            // function: a variable hides a definition of the same name.)
            let held = args.len() == 2 && (matches!(&args[1].kind, EK::Lambda(_)) || matches!(&args[1].kind, EK::Local(n, _) if self.lookup(n).is_some()));
            if name == "sort_by" && args.len() == 2 && held && matches!(args[0].kind, EK::Local(..) | EK::Field(..) | EK::Index(..)) && rereadable(&args[0]) && self.env.fns.contains_key("std::sorted_by") && !self.env.fns.contains_key("sort_by") {
                let SK::Expr(call) = std::mem::replace(&mut s.kind, SK::Break) else { unreachable!() };
                let Expr { kind: EK::Call(_, args, _), ty, line: at } = call else { unreachable!() };
                let target = args[0].clone();
                s.kind = SK::Assign(target, Expr { kind: EK::Call("std::sorted_by".into(), args, Callee::Unresolved), ty, line: at });
            }
        }
        match &mut s.kind {
            SK::Let { name, mutable, ty, init, slot } => {
                if let Some(t) = ty {
                    self.ty(t, line)?;
                    let t = t.clone();
                    self.value(init, Some(&t))?;
                    if init.ty != t {
                        return e(line, format!("the value of `{name}` must be {t}, found {}", init.ty));
                    }
                } else {
                    self.value(init, None)?;
                    if init.ty == Ty::Unit {
                        return e(line, format!("`{name}` is given a call that returns nothing"));
                    }
                    // The stored form writes this type out, so the definition
                    // depends on every type named in it, even though the
                    // text submitted never mentioned them.
                    let inferred = init.ty.clone();
                    self.ty(&inferred, line)?;
                    *ty = Some(inferred);
                }
                *slot = self.declare(name, init.ty.clone(), *mutable, line)?;
                if name != "_" && !name.starts_with('_') {
                    self.lets.push((*slot, name.clone(), line));
                    if !*mutable {
                        self.fixed.push(*slot);
                    }
                }
                // Something that already existed, not a value made here.
                // (What a function returned is its caller's own. Code written
                // when values were shared may think otherwise, and setting
                // CAUDLE_NOTE_CALLS has those reported too, for porting it.)
                let calls = std::env::var_os("CAUDLE_NOTE_CALLS").is_some();
                let made = match &init.kind {
                    EK::Local(..) | EK::Field(..) | EK::Index(..) => false,
                    EK::Try(_) | EK::Call(_, _, Callee::Fn(_) | Callee::Local(_)) => !calls,
                    EK::Call(n, _, Callee::Rt(_)) => !matches!(n.as_str(), "@map_get" | "@map_get_or" | "@list_get"),
                    _ => true,
                };
                // A copy of something that itself cannot change was not made
                // in order to change that thing.
                if *mutable && !made && (self.can_change(init) || std::env::var_os("CAUDLE_NOTE_CALLS").is_some()) {
                    let named = matches!(init.kind, EK::Local(..) | EK::Field(..) | EK::Index(..)) || matches!(&init.kind, EK::Call(n, _, Callee::Rt(_)) if n == "@map_get" || n == "@list_get");
                    self.taken.push((*slot, name.clone(), line, crate::print::short().expr(init, 0), named));
                }
            }
            SK::Assign(target, value) => {
                // `m[k] = v` on a map is stored as the call `map_set(m, k, v)`.
                if let EK::Index(m, k) = &mut target.kind {
                    self.expr(m, None)?;
                    if let Ty::Map(kt, vt) = m.ty.clone() {
                        self.want(k, &kt, "the map key")?;
                        self.value(value, Some(&vt))?;
                        if value.ty != *vt {
                            return e(line, format!("the stored value must be {vt}, found {}", value.ty));
                        }
                        self.changeable(m, "the map being assigned into")?;
                        let SK::Assign(target, value) = std::mem::replace(&mut s.kind, SK::Break) else { unreachable!() };
                        let EK::Index(m, k) = target.kind else { unreachable!() };
                        let call = EK::Call("@map_set".into(), vec![*m, *k, value], Callee::Rt(rt_id("map_set")));
                        s.kind = SK::Expr(Expr { kind: call, ty: Ty::Unit, line });
                        return Ok(());
                    }
                }
                self.expr(target, None)?;
                // Giving a variable a new value is not a change to the old one.
                let before = match &target.kind {
                    EK::Local(_, slot) => Some((*slot, self.last_change.borrow().get(slot).copied())),
                    _ => None,
                };
                self.changeable(target, "what is assigned to")?;
                if let Some((slot, was)) = before {
                    match was {
                        Some(line) => self.last_change.borrow_mut().insert(slot, line),
                        None => self.last_change.borrow_mut().remove(&slot),
                    };
                }
                let t = target.ty.clone();
                self.value(value, Some(&t))?;
                if value.ty != t {
                    return e(line, format!("the assigned value must be {t}, found {}", value.ty));
                }
            }
            SK::If(c, t, f) => {
                self.want(c, &Ty::Bool, "an `if` condition")?;
                self.block(t)?;
                self.block(f)?;
            }
            SK::Comment(_) => {}
            SK::Expect(c) => {
                if !self.in_test {
                    let named = if self.env.fns.keys().any(|n| crate::syntax::leaf(n) == "expect") { ". (A line that starts with `expect` is that statement, not a call of a function called `expect`: give the function another name, or write `let _ = expect(...)`)" } else { "" };
                    return e(line, format!("`expect` belongs in a test (`test name {{ ... }}`); in a function, use `if` and `fault`{named}"));
                }
                self.want(c, &Ty::Bool, "what `expect` checks")?;
            }
            SK::With { name, id, value, body } => {
                if self.lookup(leaf(name)).is_some() && !name.contains("::") {
                    return e(line, format!("`{name}` here is a variable, which hides any context of that name; write `with ::{name} = ...` for the context at the top level, or rename the variable"));
                }
                // (`::name` is the top-level context where a variable has the name; the mark stays.)
                let marked = name.clone();
                let name = &marked.trim_start_matches("::").to_string();
                if self.env.consts.contains(name.as_str()) {
                    return e(line, format!("`{name}` is a constant, which is never set; for a value that `with` sets, declare `context {name}: type = default`"));
                }
                let Some((cid, ty, _)) = self.env.contexts.get(name.as_str()) else {
                    return e(line, format!("`with` sets a context, and there is no context named `{name}`; declare one: `context {name}: type = default`"));
                };
                let ty = ty.clone();
                *id = *cid;
                self.deps.insert(name.clone());
                self.want(value, &ty, &format!("the value for `{name}`"))?;
                self.block(body)?;
            }
            SK::While(c, body) => {
                self.want(c, &Ty::Bool, "a `while` condition")?;
                self.loops += 1;
                self.block(body)?;
                self.loops -= 1;
            }
            SK::For { var, slot, lo, hi, body } => {
                self.want(lo, &Ty::Int, "a range start")?;
                self.want(hi, &Ty::Int, "a range end")?;
                self.scopes.push(Vec::new());
                *slot = self.declare(var, Ty::Int, false, line)?;
                self.counters.insert(*slot);
                self.loops += 1;
                let r = self.stmts(body);
                self.loops -= 1;
                self.scopes.pop();
                r?;
            }
            SK::Match { subject, arms, els, mutable } => {
                if !std::mem::take(&mut self.subject_checked) {
                    self.expr(subject, None)?;
                }
                let mutable = *mutable;
                if mutable {
                    self.changeable(subject, "what `match mut` matches")?;
                    if context_root(subject).is_some() {
                        return e(line, "`match mut` cannot open a context directly: pass the context to a function as a `mut` parameter, and `match mut` the parameter there".into());
                    }
                    if !self.steady(subject) {
                        return e(line, "an index or key in what `match mut` matches is worked out again each time the arm uses one of its names, so it must be a number, a text, or a name that cannot change: write `let i = ...` before the `match mut` and use `i`".into());
                    }
                }
                let opened = self.opens;
                self.opens += 1;
                let env = self.env;
                let of_result;
                let of_enum;
                let variants = match &subject.ty {
                    // (One with type parameters: its fields for these types.)
                    Ty::Of(n, args) if env.enums.contains_key(n) => {
                        self.deps.insert(n.clone());
                        let chosen: Vec<Option<Ty>> = args.iter().cloned().map(Some).collect();
                        of_enum = env.enums[n].1.iter().map(|(v, fields)| (v.clone(), fields.iter().map(|(f, t)| (f.clone(), subst(t, &chosen))).collect())).collect::<Vec<(String, Vec<(String, Ty)>)>>();
                        &of_enum
                    }
                    Ty::Struct(n) if env.enums.contains_key(n) => {
                        self.deps.insert(n.clone());
                        &env.enums[n].1
                    }
                    // A result matches like `enum { Ok(value: T), Err(message: text) }`.
                    Ty::Result(t, failed) => {
                        let value = if **t == Ty::Unit { Vec::new() } else { vec![("value".to_string(), (**t).clone())] };
                        of_result = vec![
                            ("Ok".to_string(), value),
                            ("Err".to_string(), vec![("message".to_string(), (**failed).clone())]),
                        ];
                        &of_result
                    }
                    // An option matches like `enum { Some(value: T), None }`.
                    Ty::Opt(t) => {
                        of_result = vec![("Some".to_string(), vec![("value".to_string(), (**t).clone())]), ("None".to_string(), Vec::new())];
                        &of_result
                    }
                    t => {
                        // (An arm naming a constant compares; one named like a variable does not.)
                        let named = arms.iter().find(|a| a.binds.is_empty() && self.env.consts.contains(a.variant.as_str()));
                        let hint = match named {
                            Some(a) => format!("; the arm `{0}` would be the constant `{0}`, but this function has a variable `{0}`, which hides it: rename the variable, or compare with `if`", a.variant),
                            None => String::new(),
                        };
                        return e(line, format!("`match` needs an enum value, found {t}{hint}"));
                    }
                };
                if matches!(subject.ty, Ty::Opt(_)) {
                    for arm in arms.iter_mut() {
                        if arm.variant == "some" {
                            arm.variant = "Some".into();
                        } else if arm.variant == "none" {
                            arm.variant = "None".into();
                        }
                    }
                }
                // A result is made with `ok(...)` and `err(...)`, so its arms
                // may be written that way too. They are stored capitalised.
                if matches!(subject.ty, Ty::Result(..)) {
                    for arm in arms.iter_mut() {
                        if arm.variant == "ok" {
                            arm.variant = "Ok".into();
                        } else if arm.variant == "err" {
                            arm.variant = "Err".into();
                        }
                    }
                }
                for i in 0..arms.len() {
                    let (name, aline) = (arms[i].variant.clone(), arms[i].line);
                    let Some(tag) = variants.iter().position(|v| v.0 == name) else {
                        let all: Vec<&str> = variants.iter().map(|v| v.0.as_str()).collect();
                        return e(aline, format!("{} has no variant `{name}`; it has {}", subject.ty, all.join(", ")));
                    };
                    if arms[..i].iter().any(|a| a.variant == name) {
                        return e(aline, format!("variant `{name}` has two arms"));
                    }
                    let fields = &variants[tag].1;
                    // (`ok(_)` for a result that holds nothing is `ok`.)
                    if fields.is_empty() && name == "Ok" && matches!(subject.ty, Ty::Result(..)) && arms[i].binds.len() == 1 && arms[i].binds[0].0 == "_" {
                        arms[i].binds.clear();
                    }
                    if arms[i].binds.len() != fields.len() {
                        let want: Vec<&str> = fields.iter().map(|f| f.0.as_str()).collect();
                        // (`ok`, `err`, `some` and `none` are written in small letters.)
                        if matches!(subject.ty, Ty::Result(..) | Ty::Opt(_)) {
                            let small = name.to_lowercase();
                            return e(aline, match (fields.len(), small.as_str()) {
                                (0, "ok") => "this result holds nothing when it is `ok`, so the arm names nothing: `ok { ... }` (or `ok(_)`)".to_string(),
                                (0, _) => format!("`{small}` holds nothing, so the arm names nothing: `{small} {{ ... }}`"),
                                _ => format!("`{small}` holds one value, so the arm names it: `{small}(x) {{ ... }}` (`_` if it is not needed)"),
                            });
                        }
                        return e(aline, format!(
                            "`{name}` has {} field(s), so write `{name}{}` (use `_` for one you do not need)",
                            fields.len(),
                            if fields.is_empty() { String::new() } else { format!("({})", want.join(", ")) }
                        ));
                    }
                    arms[i].tag = tag;
                    arms[i].tys = fields.iter().map(|f| f.1.clone()).collect();
                    self.scopes.push(Vec::new());
                    for (j, f) in fields.iter().enumerate() {
                        if arms[i].binds[j].0 != "_" {
                            let bind = arms[i].binds[j].0.clone();
                            arms[i].binds[j].1 = self.declare(&bind, f.1.clone(), mutable, aline)?;
                            let slot = arms[i].binds[j].1;
                            if mutable {
                                let part = EK::Field(Box::new(subject.clone()), format!("@{opened}:{bind}"), j + 1);
                                self.parts.insert(slot, Expr { kind: part, ty: f.1.clone(), line: aline });
                            } else {
                                self.copies.insert(slot);
                            }
                        }
                    }
                    // (An arm that names no field has nothing that a change
                    // to the whole could leave pointing at the wrong thing.)
                    let names = mutable && arms[i].binds.iter().any(|b| b.0 != "_");
                    if names {
                        self.opened.push((opened, root_of(subject).unwrap_or_default()));
                    }
                    let r = self.arm_body(&mut arms[i].body);
                    if names {
                        self.opened.pop();
                    }
                    self.scopes.pop();
                    r?;
                }
                match els {
                    Some(body) => {
                        self.scopes.push(Vec::new());
                        let r = self.arm_body(body);
                        self.scopes.pop();
                        r?
                    }
                    None => {
                        let missing: Vec<&str> =
                            variants.iter().filter(|v| arms.iter().all(|a| a.variant != v.0)).map(|v| v.0.as_str()).collect();
                        if !missing.is_empty() {
                            return e(line, format!("this `match` does not cover {}; add arms or an `else {{ ... }}`", missing.join(", ")));
                        }
                    }
                }
            }
            SK::ForEach { var, slot, list, body } => {
                self.expr(list, None)?;
                let elem = match &list.ty {
                    Ty::List(t) => (**t).clone(),
                    Ty::Map(..) => return e(line, "`for` cannot walk a map directly; write `for k in keys(m)`".into()),
                    Ty::Text => return e(line, "`for` cannot walk a text; write `for i in 0..len(t)` and use `ord(t, i)`".into()),
                    t => return e(line, format!("`for x in ...` needs a list (or a range `a..b`), found {t}")),
                };
                self.scopes.push(Vec::new());
                *slot = self.declare(var, elem, false, line)?;
                self.copies.insert(*slot);
                self.loops += 1;
                let r = self.stmts(body);
                self.loops -= 1;
                self.scopes.pop();
                r?;
            }
            SK::Return(v) => {
                let ret = self.ret.clone();
                match v {
                    Some(x) => {
                        if let EK::Call(n, _, _) = &x.kind {
                            if matches!(n.as_str(), "fault" | "exit") {
                                return e(line, format!("`{n}` ends the program and gives no value to return: write `{n}(...)` without `return`"));
                            }
                        }
                        if ret == Ty::Unit {
                            if matches!(x.kind, EK::Call(..)) {
                                return e(line, "this function returns nothing, so its `return` takes no value: to end after a call that returns nothing too, write the call on its own line and `return` on the next (or, if the function is to return what the call does, add `-> type` to its signature)".into());
                            }
                            return e(line, "this function returns nothing; add `-> type` to its signature".into());
                        }
                        self.want(x, &ret, "the returned value")?;
                    }
                    None if ret != Ty::Unit => return e(line, format!("`return` needs a value of type {ret}")),
                    None => {}
                }
            }
            SK::Break | SK::Continue => {
                if self.loops == 0 {
                    return e(line, "`break` and `continue` are only valid inside a loop".into());
                }
            }
            SK::Expr(x) => {
                let want = self.arm_want.clone();
                self.value(x, want.as_ref())?;
                // A result that says only whether something worked, left
                // unread: a failure would go unnoticed.
                if !self.arm_value && x.ty == Ty::res(Ty::Unit) && matches!(x.kind, EK::Call(..)) {
                    self.remarks.push(format!("line {line}: this call returns a result that nothing reads, so a failure would go unnoticed. Write `...?` to pass an error on, or `match` it"));
                }
                // The first arm of a `match` used as a value says what the
                // later ones are, so an empty `[]` there has a type.
                if self.arm_value && want.is_none() && !diverges(x) && x.ty != Ty::Unit {
                    self.arm_want = Some(x.ty.clone());
                }
            }
            SK::LetTuple { names, mutable, init } => {
                self.value(init, None)?;
                // (The names of `for (a, b) in ...` are parts of the item.)
                let of_loop = matches!(&init.kind, EK::Local(n, slot) if n.starts_with("each_") && self.copies.contains(slot));
                let Ty::Tuple(ts) = init.ty.clone() else {
                    if of_loop {
                        return e(line, format!("`for (a, b) in ...` needs a list of tuples; the items here are {}", init.ty));
                    }
                    return e(line, format!("`let (a, b) = ...` needs a tuple, found {}", init.ty));
                };
                if ts.len() != names.len() {
                    return e(line, format!("this tuple has {} parts but {} names are given", ts.len(), names.len()));
                }
                for (n, t) in names.iter_mut().zip(ts) {
                    if n.0 != "_" {
                        n.1 = self.declare(&n.0.clone(), t, *mutable, line)?;
                        if of_loop {
                            self.copies.insert(n.1);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn expr(&mut self, x: &mut Expr, want: Option<&Ty>) -> R<()> {
        // Reading a field or an item of a variable is not a use of the
        // variable as a whole (see `taken`).
        let part = match &x.kind {
            EK::Field(o, _, _) | EK::Index(o, _) => match &o.kind {
                EK::Local(n, _) => self.scopes.iter().flatten().find(|v| v.0 == *n).map(|v| v.1),
                _ => None,
            },
            _ => None,
        };
        let before = part.map(|slot| (slot, self.last_use.borrow().get(&slot).copied()));
        let r = self.expr_inner(x, want);
        if r.is_ok() {
            self.hold_earlier(x);
        }
        // (Only when porting: otherwise any later read is a use.)
        if let (Some((slot, Some(was))), true) = (before, std::env::var_os("CAUDLE_NOTE_CALLS").is_some()) {
            self.last_use.borrow_mut().insert(slot, was);
        }
        r
    }

    /// Everything in a call is evaluated in the order written, and a value
    /// is the value it had then. So where a later argument changes a variable
    /// (through a `mut` parameter, or a built-in that changes its first
    /// argument), an earlier argument read from that variable is marked to be
    /// held: the caller takes a reference of its own before going on. The
    /// same for a list that is indexed by something that changes it.
    fn hold_earlier(&self, x: &mut Expr) {
        // Which arguments are themselves what the call changes: those are
        // places, never values to hold.
        let places: Vec<bool> = match &x.kind {
            EK::Call(name, args, callee) => {
                let shown = args.iter().filter(|a| !matches!(a.kind, EK::Flag(_))).count();
                let hidden = args.len() - shown;
                let mut ps = vec![false; args.len()];
                match callee {
                    Callee::Rt(i) => {
                        if MUTATORS.contains(&RT[*i].0) && !ps.is_empty() {
                            ps[0] = true;
                        }
                    }
                    Callee::Fn(_) => {
                        if let Some(m) = self.env.muts.get(name.as_str()) {
                            for (i, is) in m.iter().enumerate() {
                                if *is && hidden + i < ps.len() {
                                    ps[hidden + i] = true;
                                }
                            }
                        }
                    }
                    _ => {
                        if let Some((_, _, Ty::Fn(params, _), _)) = self.scopes.iter().flatten().find(|v| v.0 == *name) {
                            for (i, p) in params.iter().enumerate() {
                                if matches!(p, Ty::Mut(_)) && i < ps.len() {
                                    ps[i] = true;
                                }
                            }
                        }
                    }
                }
                ps
            }
            _ => Vec::new(),
        };
        let operands: &mut [Expr] = match &mut x.kind {
            EK::Call(_, args, _) => args,
            EK::Index(l, i) => {
                if let Some(root) = root_of(l) {
                    if self.changes(i, &root) && is_ref(&l.ty, &|n| self.env.opaque.contains(n)) {
                        hold(l);
                    }
                }
                return;
            }
            _ => return,
        };
        for i in 0..operands.len() {
            if places[i] || !matches!(operands[i].kind, EK::Local(..) | EK::Field(..) | EK::Index(..)) || !is_ref(&operands[i].ty, &|n| self.env.opaque.contains(n)) {
                continue;
            }
            let Some(root) = root_of(&operands[i]) else { continue };
            if operands[i + 1..].iter().any(|later| self.changes(later, &root)) {
                hold(&mut operands[i]);
            }
        }
    }

    /// Whether evaluating an expression can change the variable `root`.
    fn changes(&self, x: &Expr, root: &str) -> bool {
        if let EK::Call(name, args, callee) = &x.kind {
            let is = |a: &Expr| root_of(a).as_deref() == Some(root);
            let hit = match callee {
                Callee::Rt(i) => MUTATORS.contains(&RT[*i].0) && args.first().map_or(false, is),
                Callee::Fn(_) => self.env.muts.get(name.as_str()).map_or(false, |m| {
                    let shown: Vec<&Expr> = args.iter().filter(|a| !matches!(a.kind, EK::Flag(_))).collect();
                    shown.iter().zip(m).any(|(a, m)| *m && is(a))
                }),
                // A function held in a variable: its type is not looked up here.
                _ => args.iter().any(is),
            };
            if hit {
                return true;
            }
        }
        match &x.kind {
            // (Its arms are statements; be safe.)
            EK::Match(_) => true,
            _ => kids(x).into_iter().any(|k| self.changes(k, root)),
        }
    }

    fn expr_inner(&mut self, x: &mut Expr, want: Option<&Ty>) -> R<()> {
        if let Some(Ty::Fn(ps, _)) = want {
            self.named_fn(x, ps.len());
        }
        self.keep_long(x);
        // A part of what a `match mut` opened was made, and typed, by the
        // checker when the arm's name was read; checking it again adds nothing.
        if matches!(&x.kind, EK::Field(_, f, _) if part_name(f).is_some()) && x.ty != Ty::Unit {
            return Ok(());
        }
        // `::name` is the top-level definition, whatever variable has that
        // name here. The mark stays, so that it is written back.
        if let EK::Local(n, _) | EK::Context(n, _, _) | EK::FnRef(n, _) = &mut x.kind {
            if let Some(bare) = n.strip_prefix("::") {
                *n = bare.to_string();
                let saved = std::mem::take(&mut self.scopes);
                let r = self.expr_inner(x, want);
                self.scopes = saved;
                if let EK::Local(n, _) | EK::Context(n, _, _) | EK::FnRef(n, _) = &mut x.kind {
                    *n = format!("::{n}");
                }
                return r;
            }
        }
        let line = x.line;
        if let EK::Bin(op, l, r) = &mut x.kind {
            let op = *op;
            // An empty `[]` or `{}` on one side takes its type from the other.
            let was = |a: &Expr| matches!(&a.kind, EK::ListLit(x) if x.is_empty()) || matches!(&a.kind, EK::MapLit(x) if x.is_empty()) || matches!(&a.kind, EK::Call(n, _, _) if matches!(n.as_str(), "err" | "@err" | "some" | "@some")) || matches!(&a.kind, EK::Local(n, _) if n == "none") || matches!(&a.kind, EK::Variant(en, v, _, _) if en == "option" && v == "None");
            // (So does a struct or a variant written out, whose type
            // parameters the other side settles.)
            let made = |a: &Expr| matches!(&a.kind, EK::StructLit(..)) || matches!(&a.kind, EK::Variant(en, ..) if en != "option" && en != "result");
            let empty = |a: &Expr| was(a) || untyped(a) || made(a);
            if (empty(l) && !empty(r)) || (untyped(l) && !untyped(r)) || vague(l) > vague(r) {
                self.expr(r, None)?;
                let t = r.ty.clone();
                self.expr(l, Some(&t))?;
            } else {
                self.expr(l, None)?;
                let t = l.ty.clone();
                self.expr(r, if empty(r) { Some(&t) } else { None })?;
            }
            let (lt, rt) = (l.ty.clone(), r.ty.clone());
            let both = |t: Ty| lt == t && rt == t;
            // float and big arithmetic is stored as calls: `@float_add(a, b)`.
            // An int on the other side is converted.
            let wide = |t: &Ty| matches!(t, Ty::Float | Ty::Big);
            if wide(&lt) || wide(&rt) {
                let target = if wide(&lt) { lt.clone() } else { rt.clone() };
                let p = if target == Ty::Float { "float" } else { "big" };
                let suffix = match op {
                    Op::Add => "add",
                    Op::Sub => "sub",
                    Op::Mul => "mul",
                    Op::Div => "div",
                    Op::Mod => "mod",
                    Op::Lt => "lt",
                    Op::Le => "le",
                    Op::Gt => "gt",
                    Op::Ge => "ge",
                    Op::Eq => "eq",
                    Op::Ne => "ne",
                    Op::And | Op::Or => return e(line, format!("`{}` needs bools, found {lt} and {rt}", crate::print::op_str(op, false))),
                };
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let mut sides = Vec::new();
                for side in [*l, *r] {
                    if side.ty == target {
                        sides.push(side);
                    } else if side.ty == Ty::Int {
                        let conv = format!("int_to_{p}");
                        let call = EK::Call(format!("@{conv}"), vec![side], Callee::Rt(rt_id(&conv)));
                        sides.push(Expr { kind: call, ty: target.clone(), line });
                    } else {
                        return e(line, format!("`{}` cannot mix {lt} and {rt}", crate::print::op_str(op, false)));
                    }
                }
                let name = format!("{p}_{suffix}");
                x.kind = EK::Call(format!("@{name}"), sides, Callee::Rt(rt_id(&name)));
                x.ty = if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Mod) { target } else { Ty::Bool };
                return Ok(());
            }
            if both(Ty::Text) && matches!(op, Op::Lt | Op::Le | Op::Gt | Op::Ge) {
                // `a < b` on text is stored as `text_cmp(a, b) < 0`.
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let call = EK::Call("@text_cmp".into(), vec![*l, *r], Callee::Rt(rt_id("text_cmp")));
                let cmp = Box::new(Expr { kind: call, ty: Ty::Int, line });
                x.kind = EK::Bin(op, cmp, Box::new(Expr { kind: EK::Int(0), ty: Ty::Int, line }));
                x.ty = Ty::Bool;
                return Ok(());
            }
            if matches!(lt, Ty::Tuple(_)) && matches!(op, Op::Lt | Op::Le | Op::Gt | Op::Ge) {
                // `a < b` on tuples is stored as `cmp(a, b) < 0`: part by
                // part, the first parts that differ deciding.
                if lt != rt {
                    return e(line, format!("`{}` cannot be applied to {lt} and {rt}", crate::print::op_str(op, false)));
                }
                if !ordered(&lt) {
                    return e(line, format!("`{}` on tuples needs every part to be an int, a bool, text or such a tuple, found {lt}; compare the parts that matter", crate::print::op_str(op, false)));
                }
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let call = EK::Call("@cmp".into(), vec![*l, *r], Callee::Rt(rt_id("cmp")));
                let cmp = Box::new(Expr { kind: call, ty: Ty::Int, line });
                x.kind = EK::Bin(op, cmp, Box::new(Expr { kind: EK::Int(0), ty: Ty::Int, line }));
                x.ty = Ty::Bool;
                return Ok(());
            }
            if let (Op::Add, Ty::List(_), true) = (op, &lt, lt == rt) {
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                x.kind = EK::Call("@list_concat".into(), vec![*l, *r], Callee::Rt(rt_id("list_concat")));
                x.ty = lt;
                return Ok(());
            }
            if both(Ty::Text) && matches!(op, Op::Add | Op::Eq | Op::Ne) {
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let name = if op == Op::Add { "text_concat" } else { "text_eq" };
                let call = EK::Call(format!("@{name}"), vec![*l, *r], Callee::Rt(rt_id(name)));
                if op == Op::Ne {
                    x.kind = EK::Not(Box::new(Expr { kind: call, ty: Ty::Bool, line }));
                } else {
                    x.kind = call;
                }
                x.ty = if op == Op::Add { Ty::Text } else { Ty::Bool };
                return Ok(());
            }
            // Any two values of one type are equal when they hold the same
            // things, however they were made.
            if let (true, Ty::Var(n, i)) = (matches!(op, Op::Eq | Op::Ne) && lt == rt, &lt) {
                let flag = Expr { kind: EK::Flag(Box::new(Expr { kind: EK::Local(format!("${n}"), *i), ty: Ty::Int, line })), ty: Ty::Int, line };
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let call = EK::Call("@eq_any".into(), vec![*l, *r, flag], Callee::Rt(rt_id("eq_any")));
                x.kind = if op == Op::Ne { EK::Not(Box::new(Expr { kind: call, ty: Ty::Bool, line })) } else { call };
                x.ty = Ty::Bool;
                return Ok(());
            }
            if matches!(op, Op::Eq | Op::Ne) && lt == rt && !matches!(lt, Ty::Int | Ty::Bool) {
                // Two of a `rust type` are compared by the function the program gives for that.
                if let Some((name, id)) = self.hook(&lt, "eq") {
                    let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                    let call = EK::Call(name, vec![*l, *r], Callee::Fn(id));
                    x.kind = if op == Op::Ne { EK::Not(Box::new(Expr { kind: call, ty: Ty::Bool, line })) } else { call };
                    x.ty = Ty::Bool;
                    return Ok(());
                }
                if let Some(why) = self.incomparable(&lt, &mut Vec::new()) {
                    let how = match &lt {
                        Ty::Struct(n) if self.env.opaque.contains(n) => format!(". To let `==` compare two, define `rust fn {}(a: {lt}, b: {lt}) -> bool {{ *a == *b }}`", crate::syntax::leaf(&hook_name(n, "eq"))),
                        _ => "; compare the parts that matter".to_string(),
                    };
                    return e(line, format!("a {lt} cannot be compared with `{}`: it holds {why}{how}", crate::print::op_str(op, false)));
                }
                let EK::Bin(_, l, r) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let call = EK::Call("@eq".into(), vec![*l, *r], Callee::Rt(rt_id("eq")));
                x.kind = if op == Op::Ne { EK::Not(Box::new(Expr { kind: call, ty: Ty::Bool, line })) } else { call };
                x.ty = Ty::Bool;
                return Ok(());
            }
            let sym = crate::print::op_str(op, false);
            x.ty = match op {
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Mod if both(Ty::Int) => Ty::Int,
                Op::Lt | Op::Le | Op::Gt | Op::Ge if both(Ty::Int) => Ty::Bool,
                Op::Eq | Op::Ne if both(Ty::Int) || both(Ty::Bool) => Ty::Bool,
                Op::And | Op::Or if both(Ty::Bool) => Ty::Bool,
                _ => {
                    // The slip everyone makes once: text + number.
                    let hint = match (op, &lt, &rt) {
                        (Op::Add, Ty::Text, Ty::Int | Ty::Float | Ty::Bool | Ty::Big) | (Op::Add, Ty::Int | Ty::Float | Ty::Bool | Ty::Big, Ty::Text) => "; make the other side text first: `\"n = \" + str(n)`",
                        _ => "",
                    };
                    return e(line, format!("`{sym}` cannot be applied to {lt} and {rt}{hint}"));
                }
            };
            return Ok(());
        }
        // A name that is not a local but is a function is that function as a value.
        if let EK::Local(name, _) | EK::FnRef(name, _) = &x.kind {
            // (`none`, as a value, is the option that holds nothing.)
            if self.lookup(name).is_none() && name != "none" {
                if let Some((id, params, ret)) = self.env.fns.get(name) {
                    if self.env.generic.contains_key(name) {
                        // (One that could be wrapped already was: see `named_fn`.)
                        let fits = params.len() <= 6 && !self.env.muts.contains_key(name);
                        let how = if fits { format!("wrap it where it is used, `|x| {name}(x)`") } else { "and it cannot be wrapped in `|...|` either, which takes at most 6 parameters and none that is `mut`: write a function without type parameters that calls it, and use that".to_string() };
                        return e(x.line, format!("`{name}` has type parameters, and a function used as a value cannot have them: {how}"));
                    }
                    let params = match self.env.muts.get(name) {
                        Some(muts) => params.iter().zip(muts).map(|(t, m)| if *m { Ty::Mut(Box::new(t.clone())) } else { t.clone() }).collect(),
                        None => params.clone(),
                    };
                    let name = name.clone();
                    self.deps.insert(name.clone());
                    x.ty = Ty::Fn(params, Box::new(ret.clone()));
                    x.kind = EK::FnRef(name, *id);
                    return Ok(());
                }
            }
        }
        if let EK::Neg(v) = &mut x.kind {
            self.expr(v, None)?;
            let p = match v.ty {
                Ty::Int => {
                    x.ty = Ty::Int;
                    return Ok(());
                }
                Ty::Float => "float_neg",
                Ty::Big => "big_neg",
                _ => return e(line, format!("the operand of `-` must be a number, found {}", v.ty)),
            };
            let EK::Neg(v) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
            x.ty = v.ty.clone();
            x.kind = EK::Call(format!("@{p}"), vec![*v], Callee::Rt(rt_id(p)));
            return Ok(());
        }
        // `some(v)` builds an option.
        if let EK::Call(n, args, _) = &mut x.kind {
            let bare = n.trim_start_matches('@').to_string();
            if bare == "some" && (n.starts_with('@') || !self.env.fns.contains_key(&bare)) {
                if args.len() != 1 {
                    return e(line, "`some` takes one value; an option with nothing in it is `none`".into());
                }
                let inner = match want {
                    Some(Ty::Opt(t)) => Some((**t).clone()),
                    _ => None,
                };
                self.expr(&mut args[0], inner.as_ref())?;
                let t = inner.unwrap_or_else(|| args[0].ty.clone());
                if args[0].ty != t || t == Ty::Unit {
                    return e(line, format!("this `some` must hold {}, found {}", if t == Ty::Unit { "a value".to_string() } else { t.to_string() }, if args[0].ty == Ty::Unit { "nothing (a call that returns no value)".to_string() } else { args[0].ty.to_string() }));
                }
                let EK::Call(_, args, _) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                x.kind = EK::Variant("option".into(), "Some".into(), args, 0);
                x.ty = Ty::Opt(Box::new(t));
                return Ok(());
            }
        }
        // `none` is the option with nothing in it; which option comes from
        // where it is used.
        // (A variable called `none` hides it; a function of that name can
        // be called, but as a value `none` is the option.)
        if matches!(&x.kind, EK::Local(n, _) if n == "none") && self.lookup("none").is_none() {
            let Some(Ty::Opt(t)) = want else {
                return e(line, "cannot tell which option type this `none` is; use it where one is expected (a `return`, an argument, beside `==`), or write `let x: option[int] = none`".into());
            };
            x.kind = EK::Variant("option".into(), "None".into(), Vec::new(), 1);
            x.ty = Ty::Opt(t.clone());
            return Ok(());
        }
        if let EK::Variant(en, v, args, _) = &mut x.kind {
            if en == "option" {
                let ty = match (v.as_str(), want) {
                    ("None", Some(Ty::Opt(t))) => (**t).clone(),
                    ("None", _) => return e(line, "cannot tell which option type this `none` is".into()),
                    _ => {
                        self.expr(&mut args[0], None)?;
                        args[0].ty.clone()
                    }
                };
                x.ty = Ty::Opt(Box::new(ty));
                return Ok(());
            }
        }
        // `ok(v)` and `err(message)` build a result; which result an `err`
        // is comes from where it is used.
        if let EK::Call(n, args, _) = &mut x.kind {
            let bare = n.trim_start_matches('@').to_string();
            if (bare == "ok" || bare == "err") && (n.starts_with('@') || !self.env.fns.contains_key(&bare)) {
                // Success with no value: `ok()`, for a plain `result`.
                if bare == "ok" && args.is_empty() {
                    match want {
                        Some(Ty::Result(t, _)) if **t != Ty::Unit => {
                            return e(line, format!("this `ok` must hold {t}: `ok(value)`. (`ok()` is for a function that returns plain `result`)"));
                        }
                        _ => {}
                    }
                    args.push(Expr { kind: EK::Int(0), ty: Ty::Unit, line });
                    let EK::Call(_, args, _) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                    x.kind = EK::Variant("result".into(), "Ok".into(), args, 0);
                    x.ty = match want {
                        Some(t @ Ty::Result(..)) => t.clone(),
                        _ => Ty::res(Ty::Unit),
                    };
                    return Ok(());
                }
                if args.len() != 1 {
                    return e(line, format!("`{bare}` takes one value"));
                }
                if bare == "ok" && matches!(want, Some(Ty::Result(t, _)) if **t == Ty::Unit) {
                    return e(line, "this result carries no value: write `ok()`".into());
                }
                let (inner, failed) = match want {
                    Some(Ty::Result(t, f)) => (Some((**t).clone()), (**f).clone()),
                    _ => (None, Ty::Text),
                };
                let ty = if bare == "ok" {
                    self.expr(&mut args[0], inner.as_ref())?;
                    let t = inner.unwrap_or_else(|| args[0].ty.clone());
                    if args[0].ty != t || t == Ty::Unit {
                        return e(line, format!("this `ok` must hold {t}, found {}", args[0].ty));
                    }
                    t
                } else {
                    self.want(&mut args[0], &failed, if failed == Ty::Text { "an error message" } else { "this result's error" })?;
                    match inner {
                        Some(t) => t,
                        None => return e(line, "cannot tell which result type this `err` is; use it in a `return`, or write `let r: result[int] = err(...)`".into()),
                    }
                };
                // (An `ok(f(x)? + 1)` on its own in a `|...|` is a result with the error that `?` returns.)
                let failed = match (&self.lam_try, want) {
                    (Some((_, f)), None) if self.lambdas > 0 => f.clone(),
                    _ => failed,
                };
                let EK::Call(_, args, _) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                let (v, tag) = if bare == "ok" { ("Ok", 0) } else { ("Err", 1) };
                x.kind = EK::Variant("result".into(), v.into(), args, tag);
                x.ty = Ty::Result(Box::new(ty), Box::new(failed));
                return Ok(());
            }
        }
        if let EK::Index(l, i) = &mut x.kind {
            self.expr(l, None)?;
            match l.ty.clone() {
                Ty::List(t) => {
                    self.want(i, &Ty::Int, "a list index")?;
                    // Positions count from 0 and never from the end.
                    let negative = match &i.kind {
                        EK::Int(n) => *n < 0,
                        EK::Neg(v) => matches!(v.kind, EK::Int(n) if n > 0),
                        _ => false,
                    };
                    if negative {
                        return e(line, "a list index cannot be negative; the last item of `xs` is `xs[len(xs) - 1]`".into());
                    }
                    x.ty = *t;
                }
                Ty::Map(k, v) => {
                    // `m[k]` on a map is stored as the call `map_get(m, k)`.
                    self.want(i, &k, "the map key")?;
                    let EK::Index(l, i) = std::mem::replace(&mut x.kind, EK::Int(0)) else { unreachable!() };
                    x.kind = EK::Call("@map_get".into(), vec![*l, *i], Callee::Rt(rt_id("map_get")));
                    x.ty = *v;
                }
                t => return e(line, format!("only a list or map can be indexed, found {t} (for text use `substr` or `ord`)")),
            }
            return Ok(());
        }
        let ty = match &mut x.kind {
            EK::Int(_) | EK::Hex(..) | EK::Char(_) => Ty::Int,
            EK::Bool(_) => Ty::Bool,
            EK::Str(..) => Ty::Text,
            EK::Local(name, slot) => match self.lookup(name) {
                Some(v) => {
                    *slot = v.1;
                    if let Some(part) = self.parts.get(&v.1) {
                        let mut part = part.clone();
                        part.line = line;
                        *x = part;
                        return Ok(());
                    }
                    v.2.clone()
                }
                None => match self.env.contexts.get(name.as_str()) {
                    // Not a variable: the current value of a context.
                    Some((id, ty, default)) => {
                        let (id, ty, mut default, name) = (*id, ty.clone(), default.clone(), name.clone());
                        // The default is checked as a value of the context's
                        // type: an empty `[]` or `{}` says nothing about its
                        // own, and a negative float is a call.
                        self.expr(&mut default, Some(&ty))?;
                        default.ty = ty.clone();
                        self.deps.insert(name.clone());
                        let id = if self.env.consts.contains(&name) { id | CONST } else { id };
                        x.kind = EK::Context(name, id, Box::new(default));
                        x.ty = ty;
                        return Ok(());
                    }
                    None if RT[..RT.len() - HIDDEN].iter().any(|r| r.0 == name.as_str()) || SUGAR.contains(&name.as_str()) => {
                        if name == "ok" {
                            return e(line, "`ok` alone is not a value: write `ok()` for a result that holds nothing, `ok(v)` for one that holds `v`".to_string());
                        }
                        return e(line, format!("`{name}` is built in, and stands for a function only where the type of function wanted is known: give the type (`let f: fn(text) -> text = {name}`, a parameter of that type), or wrap it where it is used, `|x| {name}(x)`"))
                    }
                    None => {
                        // (A variant with no fields is written with its enum.)
                        let mut of: Vec<&String> = self.env.enums.iter().filter(|(_, (_, vs))| vs.iter().any(|v| v.0 == *name && v.1.is_empty())).map(|(n, _)| n).collect();
                        of.sort();
                        let hint = match of.first() {
                            Some(en) => format!(": a variant with no fields is written with its enum, `{}.{name}`", en.rsplit("::").next().unwrap_or(en)),
                            None => String::new(),
                        };
                        return e(line, format!("unknown variable `{name}`{hint}"));
                    }
                },
            },
            EK::Context(name, id, default) => match self.env.contexts.get(name.as_str()) {
                Some((now, ty, d)) => {
                    let (ty, mut fresh) = (ty.clone(), d.clone());
                    *id = if self.env.consts.contains(name.as_str()) { *now | CONST } else { *now };
                    self.deps.insert(name.clone());
                    self.expr(&mut fresh, Some(&ty))?;
                    fresh.ty = ty.clone();
                    **default = fresh;
                    ty
                }
                None => return e(line, format!("unknown context `{name}`")),
            },
            EK::Call(name, args, callee) => {
                self.call_want = want.cloned();
                let top = name.starts_with("::");
                let ty = self.call(name, args, callee, line);
                // (The mark stays where a variable has the name, so that it is written back.)
                if top && matches!(callee, Callee::Fn(_)) && (self.scopes.iter().flatten().any(|v| v.0 == *name) || self.around.contains(name.as_str())) {
                    name.insert_str(0, "::");
                }
                self.call_want = None;
                ty?
            }
            // Made by the checker, for itself.
            EK::Flag(inner) => {
                if let EK::Local(n, slot) = &mut inner.kind {
                    match self.scopes.iter().flatten().find(|v| v.0 == *n) {
                        Some(v) => *slot = v.1,
                        None => return e(line, format!("unknown type `{}`", n.trim_start_matches('$'))),
                    }
                }
                Ty::Int
            }
            EK::Field(obj, fname, idx) => {
                self.expr(obj, None)?;
                if let Ty::Tuple(ts) = obj.ty.clone() {
                    let Some(i) = fname.parse::<usize>().ok().filter(|i| *i < ts.len()) else {
                        return e(line, format!("a tuple of {} parts has positions .0 to .{}, not `.{fname}`", ts.len(), ts.len() - 1));
                    };
                    *idx = i;
                    x.ty = ts[i].clone();
                    return Ok(());
                }
                let none = Vec::new();
                let (s, of) = match &obj.ty {
                    Ty::Struct(s) => (s, &none),
                    Ty::Of(s, of) => (s, of),
                    _ => return e(line, format!("`.{fname}` needs a struct value, found {}", obj.ty)),
                };
                let env = self.env;
                let Some((_, fields)) = env.structs.get(s) else {
                    return e(line, format!("`{s}` is an enum: use `match` to read its fields, not `.{fname}`"));
                };
                let Some(i) = fields.iter().position(|f| f.0 == *fname) else {
                    return e(line, format!("struct `{s}` has no field `{fname}`"));
                };
                *idx = i;
                self.deps.insert(s.clone());
                let chosen: Vec<Option<Ty>> = of.iter().cloned().map(Some).collect();
                subst(&fields[i].1, &chosen)
            }
            EK::Neg(v) => {
                self.want(v, &Ty::Int, "the operand of `-`")?;
                Ty::Int
            }
            EK::Not(v) => {
                self.want(v, &Ty::Bool, "the operand of `!`")?;
                Ty::Bool
            }
            EK::StructLit(name, given) => {
                let env = self.env;
                let Some((_, fields)) = env.structs.get(name.as_str()) else {
                    return e(line, format!("unknown struct `{name}`"));
                };
                if env.opaque.contains(name.as_str()) {
                    return e(line, format!("`{name}` is a Rust type: a value of it can only come from a `rust fn`"));
                }
                self.deps.insert(name.clone());
                for i in 0..given.len() {
                    let fname = given[i].0.clone();
                    let Some(pos) = fields.iter().position(|f| f.0 == fname) else {
                        return e(line, format!("struct `{name}` has no field `{fname}`"));
                    };
                    if given[..i].iter().any(|g| g.0 == fname) {
                        return e(line, format!("field `{fname}` is given twice"));
                    }
                    given[i].2 = pos;
                }
                // The struct's type parameters: from the type wanted here,
                // and otherwise from the values given, in the order written.
                let count = type_count(fields);
                let mut chosen: Vec<Option<Ty>> = match want {
                    Some(Ty::Of(n, args)) if n == name && args.len() == count => args.iter().cloned().map(Some).collect(),
                    _ => vec![None; count],
                };
                // (A value that does not say its own type, like `none`, `[]`
                // or a struct holding one, waits for the other fields.)
                let waits = |a: &Expr| untyped(a) || matches!(&a.kind, EK::StructLit(..)) || matches!(&a.kind, EK::Variant(n, _, xs, _) if n != "option" && n != "result" && xs.is_empty());
                let mut done = vec![false; given.len()];
                let count_given = given.len();
                for (round, i) in (0..3u8).flat_map(|r| (0..count_given).map(move |i| (r, i))) {
                    let (fname, pos) = (given[i].0.clone(), given[i].2);
                    if done[i] || (has_var_of(&fields[pos].1, &chosen) && (round == 0 && waits(&given[i].1) || vague(&given[i].1) > round)) {
                        continue;
                    }
                    done[i] = true;
                    let ft = subst(&fields[pos].1, &chosen);
                    if !has_var_of(&fields[pos].1, &chosen) {
                        self.want(&mut given[i].1, &ft, &format!("field `{fname}`"))?;
                        continue;
                    }
                    // (A variant with no fields of an enum that takes no
                    // types says its type after all.)
                    let plain = matches!(&given[i].1.kind, EK::Variant(en, _, xs, _) if xs.is_empty() && self.env.enums.get(en).is_some_and(|(_, vs)| enum_count(vs) == 0));
                    if vague(&given[i].1) == 2 && !plain {
                        let short = crate::syntax::leaf(name);
                        let t = open_var(&fields[pos].1, &chosen).unwrap_or_default();
                        return e(given[i].1.line, format!("nothing here says what `{t}` is for this `{short}`: field `{fname}` is the one that would, and its value does not. Say the type where the value goes, like `let x: {short}[{}] = {short} {{ ... }}`", vec!["int"; count].join(", ")));
                    }
                    self.expr(&mut given[i].1, None)?;
                    if !fit(&fields[pos].1, &given[i].1.ty, &mut chosen) {
                        return e(given[i].1.line, format!("field `{fname}` must be {ft}, found {}", given[i].1.ty));
                    }
                }
                if let Some(missing) = fields.iter().find(|f| !given.iter().any(|g| g.0 == f.0)) {
                    return e(line, format!("field `{}` of `{name}` is missing", missing.0));
                }
                if count == 0 {
                    Ty::Struct(name.clone())
                } else {
                    Ty::Of(name.clone(), chosen.into_iter().map(|c| c.unwrap()).collect())
                }
            }
            EK::ListLit(items) => {
                let mut elem = match want {
                    Some(Ty::List(t)) => Some((**t).clone()),
                    _ => None,
                };
                // An empty `[]` or `{}` among the items takes its type from
                // the first item that has one, wherever that is.
                let bare = |it: &Expr| untyped(it);
                let mut done = usize::MAX;
                if elem.is_none() && items.first().map_or(false, |it| bare(it)) {
                    let least = items.iter().map(vague).min().unwrap_or(0);
                    if let Some(k) = items.iter().position(|it| !bare(it)).or_else(|| items.iter().position(|it| vague(it) == least).filter(|k| *k > 0)) {
                        self.expr(&mut items[k], None)?;
                        elem = Some(items[k].ty.clone());
                        done = k;
                    }
                }
                for (k, it) in items.iter_mut().enumerate() {
                    if k != done {
                        self.expr(it, elem.as_ref())?;
                    }
                    match &elem {
                        Some(t) if *t != it.ty => {
                            return e(it.line, format!("list items must all be {t}, found {}", it.ty));
                        }
                        Some(_) => {}
                        None => elem = Some(it.ty.clone()),
                    }
                }
                match elem {
                    Some(Ty::Unit) => return e(line, "a list cannot hold calls that return nothing".into()),
                    Some(t) => Ty::List(Box::new(t)),
                    None => {
                        // (Where something else is wanted, say that: a type for the list would not help.)
                        if let Some(t) = want.filter(|t| !matches!(t, Ty::List(_) | Ty::Var(..) | Ty::Error)) {
                            return e(line, format!("this must be {t}, found an empty list"));
                        }
                        return e(line, "an empty list needs a type here: write `let xs: list[int] = []`".into());
                    }
                }
            }
            EK::MapLit(entries) => {
                let (mut kt, mut vt) = match want {
                    Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
                    _ => (None, None),
                };
                // (A value with no type of its own waits for one that has.)
                if vt.is_none() && entries.first().is_some_and(|(_, v)| untyped(v)) {
                    if let Some(i) = entries.iter().position(|(_, v)| !untyped(v)) {
                        self.expr(&mut entries[i].1, None)?;
                        vt = Some(entries[i].1.ty.clone());
                        self.expr(&mut entries[i].0, None)?;
                        kt = Some(entries[i].0.ty.clone());
                    }
                }
                for (k, v) in entries.iter_mut() {
                    self.expr(k, kt.as_ref())?;
                    self.expr(v, vt.as_ref())?;
                    match (&kt, &vt) {
                        (Some(a), Some(b)) if *a != k.ty || *b != v.ty => {
                            return e(k.line, format!("map entries must all be {a}: {b}, found {}: {}", k.ty, v.ty));
                        }
                        (Some(_), Some(_)) => {}
                        _ => {
                            kt = Some(k.ty.clone());
                            vt = Some(v.ty.clone());
                        }
                    }
                }
                match (kt, vt) {
                    (Some(k), Some(v)) => {
                        let t = Ty::Map(Box::new(k), Box::new(v));
                        self.ty(&t, line)?;
                        t
                    }
                    _ => return e(line, "an empty map needs a type here: write `let m: map[text, int] = {}`".into()),
                }
            }
            EK::Variant(en, v, args, tag) => {
                let env = self.env;
                let Some((_, variants)) = env.enums.get(en.as_str()) else {
                    return e(line, format!("unknown enum `{en}`"));
                };
                self.deps.insert(en.clone());
                let Some(pos) = variants.iter().position(|w| w.0 == *v) else {
                    let all: Vec<&str> = variants.iter().map(|w| w.0.as_str()).collect();
                    return e(line, format!("`{en}` has no variant `{v}`; it has {}", all.join(", ")));
                };
                let fields = &variants[pos].1;
                if fields.len() != args.len() {
                    return e(line, format!("`{en}.{v}` takes {} value(s), {} given", fields.len(), args.len()));
                }
                // The enum's type parameters: from the type wanted here, and
                // otherwise from the values given, in the order written.
                let count = enum_count(variants);
                let mut chosen: Vec<Option<Ty>> = match want {
                    Some(Ty::Of(n, of)) if n == en && of.len() == count => of.iter().cloned().map(Some).collect(),
                    _ => vec![None; count],
                };
                // (A value that does not say its own type, like `none` or
                // a variant with no fields, waits for the others.)
                let waits = |a: &Expr| untyped(a) || matches!(&a.kind, EK::Variant(n, _, xs, _) if n != "option" && n != "result" && xs.is_empty());
                let mut done = vec![false; args.len()];
                for round in 0..3u8 {
                    for (k, (a, f)) in args.iter_mut().zip(fields).enumerate() {
                        if done[k] || (has_var_of(&f.1, &chosen) && (round == 0 && waits(a) || vague(a) > round)) {
                            continue;
                        }
                        done[k] = true;
                        let ft = subst(&f.1, &chosen);
                        if !has_var_of(&f.1, &chosen) {
                            self.want(a, &ft, &format!("field `{}` of `{en}.{v}`", f.0))?;
                            continue;
                        }
                        self.expr(a, None)?;
                        if !fit(&f.1, &a.ty, &mut chosen) {
                            return e(a.line, format!("field `{}` of `{en}.{v}` must be {ft}, found {}", f.0, a.ty));
                        }
                    }
                }
                *tag = pos;
                if count == 0 {
                    Ty::Struct(en.clone())
                } else if let Some(i) = chosen.iter().position(|c| c.is_none()) {
                    let names = crate::syntax::struct_tparams(&variants.iter().flat_map(|w| w.1.iter().map(|f| Param { name: f.0.clone(), ty: f.1.clone(), mutable: false })).collect::<Vec<_>>());
                    let short = crate::syntax::leaf(en);
                    return e(line, format!("nothing here says what `{}` is for `{short}.{v}`: say the type where the value goes, like `let x: {short}[{}] = {short}.{v}{}`", names[i], vec!["int"; count].join(", "), if fields.is_empty() { "" } else { "(...)" }));
                } else {
                    Ty::Of(en.clone(), chosen.into_iter().map(|c| c.unwrap()).collect())
                }
            }
            EK::IfElse(c, a, b) => {
                self.want(c, &Ty::Bool, "an `if` condition")?;
                // (A first branch that is `none`, `[]` or `err(...)` takes
                // its type from the second.)
                if want.is_none() && untyped(a) && (!untyped(b) || vague(a) > vague(b)) && !diverges(b) {
                    self.expr(b, None)?;
                    let t = b.ty.clone();
                    self.want(a, &t, "the first branch")?;
                    x.ty = t;
                    return Ok(());
                }
                self.expr(a, want)?;
                // A branch that leaves (`return`, `fault`) has no value, and
                // the other says what the `if` is.
                if diverges(a) {
                    self.expr(b, want)?;
                    if b.ty == Ty::Unit {
                        return e(line, "one branch of an `if` used as a value must produce a value".into());
                    }
                    b.ty.clone()
                } else {
                    let t = a.ty.clone();
                    if t == Ty::Unit {
                        return e(line, "the branches of an `if` used as a value must produce a value (or leave: `return ...`, `fault(...)`)".into());
                    }
                    if matches!(b.kind, EK::Leave(_) | EK::Jump(_)) || matches!(&b.kind, EK::Call(n, _, _) if matches!(n.trim_start_matches('@'), "fault" | "exit")) {
                        self.expr(b, None)?;
                    } else {
                        self.want(b, &t, "the `else` branch")?;
                    }
                    t
                }
            }
            EK::Lambda(l) => {
                let wanted = match want {
                    Some(Ty::Fn(ps, r)) => Some((ps.clone(), (**r).clone())),
                    _ => None,
                };
                self.lambda(l, wanted, line)?
            }
            EK::Jump(go_on) => {
                let kw = if *go_on { "continue" } else { "break" };
                if self.lambdas > 0 {
                    return e(line, format!("`{kw}` cannot be used inside `|...|`, whose body is one expression and is its value"));
                }
                if self.loops == 0 {
                    return e(line, format!("`{kw}` outside a loop"));
                }
                Ty::Unit
            }
            EK::Leave(_) if self.lambdas > 0 => {
                return e(line, "`return` cannot be used inside `|...|`, whose body is one expression and is its value".into());
            }
            EK::Leave(v) => {
                let ret = self.ret.clone();
                match v {
                    Some(x) => {
                        if let EK::Call(n, _, _) = &x.kind {
                            if matches!(n.as_str(), "fault" | "exit") {
                                return e(line, format!("`{n}` ends the program and gives no value to return: write `{n}(...)` without `return`"));
                            }
                        }
                        if ret == Ty::Unit {
                            if matches!(x.kind, EK::Call(..)) {
                                return e(line, "this function returns nothing, so its `return` takes no value: to end after a call that returns nothing too, write the call on its own line and `return` on the next (or, if the function is to return what the call does, add `-> type` to its signature)".into());
                            }
                            return e(line, "this function returns nothing; add `-> type` to its signature".into());
                        }
                        self.want(x, &ret, "the returned value")?;
                    }
                    None if ret != Ty::Unit => return e(line, format!("`return` needs a value of type {ret}")),
                    None => {}
                }
                Ty::Unit
            }
            // Checked as the statement it is, then every arm must have
            // produced a value of one type.
            EK::Match(s) => {
                let outer = std::mem::replace(&mut self.arm_want, want.cloned());
                let outer_value = std::mem::replace(&mut self.arm_value, true);
                let checked = self.stmt(s);
                self.arm_want = outer;
                self.arm_value = outer_value;
                checked?;
                let SK::Match { arms, els, .. } = &s.kind else { unreachable!() };
                let mut ty: Option<Ty> = None;
                for body in arms.iter().map(|a| &a.body).chain(els.iter()) {
                    let Some(SK::Expr(v)) = body.last().map(|s| &s.kind) else { unreachable!() };
                    // (An arm that leaves has no value to agree with.)
                    if diverges(v) {
                        continue;
                    }
                    if v.ty == Ty::Unit {
                        return e(v.line, "each arm of a `match` used as a value must produce a value (or leave: `return ...`, `fault(...)`)".into());
                    }
                    match &ty {
                        Some(t) if *t != v.ty => return e(v.line, format!("the arms of this `match` must all be {t}; this one is {}", v.ty)),
                        _ => ty = Some(v.ty.clone()),
                    }
                }
                match ty {
                    Some(t) => t,
                    None => return e(line, "at least one arm of a `match` used as a value must produce a value".into()),
                }
            }
            EK::FnRef(n, _) => return e(line, format!("unknown function `{n}`")),
            EK::Float(_) => Ty::Float,
            EK::Tuple(parts) => {
                let wants = match want {
                    Some(Ty::Tuple(ts)) if ts.len() == parts.len() => Some(ts.clone()),
                    _ => None,
                };
                for (i, p) in parts.iter_mut().enumerate() {
                    self.expr(p, wants.as_ref().map(|w| &w[i]))?;
                    if p.ty == Ty::Unit {
                        return e(p.line, "a tuple cannot hold a call that returns nothing".into());
                    }
                }
                Ty::Tuple(parts.iter().map(|p| p.ty.clone()).collect())
            }
            // `expr?` inside a larger expression: the same rule as for a
            // whole right-hand side.
            EK::Try(_) => return self.value(x, want),
            EK::Bin(..) | EK::Index(..) => unreachable!(),
        };
        x.ty = ty;
        Ok(())
    }

    fn call(&mut self, name: &mut String, args: &mut Vec<Expr>, callee: &mut Callee, line: u32) -> R<Ty> {
        // A definition wins over a built-in of the same name, unless the call
        // is written `@name`. The stored form always marks built-ins with `@`,
        // so adding a definition later cannot change what stored code means.
        let env = self.env;
        // Calling what an expression gives: `table[key](x)`, `rule.test(x)`.
        if name.starts_with("@apply") {
            let hint = if matches!(args[0].kind, EK::Field(..)) { "; values have no methods: `x.f(y)` is written `f(x, y)` (`xs.len()` is `len(xs)`)" } else { "" };
            self.expr(&mut args[0], None).map_err(|err| err + hint)?;
            let Ty::Fn(params, ret) = args[0].ty.clone() else {
                return e(line, format!("only a function can be called, and this is {}{hint}", args[0].ty));
            };
            if params.len() != args.len() - 1 {
                return e(line, format!("this function takes {} argument(s), {} given", params.len(), args.len() - 1));
            }
            if params.len() > 6 || params.iter().any(|p| matches!(p, Ty::Mut(_))) {
                return e(line, "a function that changes its argument, or takes more than 6, is called through a name: `let f = ...` then `f(...)`".into());
            }
            for (i, (a, t)) in args[1..].iter_mut().zip(&params).enumerate() {
                self.want(a, t, &format!("argument {}", i + 1))?;
            }
            *name = format!("@apply{}", params.len());
            *callee = Callee::Rt(rt_id(&name[1..]));
            return Ok(*ret);
        }
        // (`::f(...)` is the top-level `f`, not a variable holding a function.)
        let top = name.starts_with("::");
        if top {
            name.replace_range(0..2, "");
        }
        let forced = name.starts_with('@');
        // A local holding a function is called like a function.
        if let (false, Some((_, slot, Ty::Fn(params, ret), _))) = (top, self.lookup(name).cloned()) {
            // (A name a `match mut` arm gave stands for a place: what is
            // there is called, as `rule.test(x)` is.)
            if self.parts.contains_key(&slot) {
                args.insert(0, Expr { kind: EK::Local(name.clone(), slot), ty: Ty::Fn(params, ret), line });
                *name = "@apply".into();
                return self.call(name, args, callee, line);
            }
            if params.len() != args.len() {
                return e(line, format!("`{name}` takes {} argument(s), {} given", params.len(), args.len()));
            }
            let mut roots: Vec<(String, Option<Vec<String>>)> = Vec::new();
            for (i, (a, t)) in args.iter_mut().zip(&params).enumerate() {
                let Ty::Mut(inner) = t else {
                    self.want(a, t, &format!("argument {} of `{name}`", i + 1))?;
                    continue;
                };
                self.want(a, inner, &format!("argument {} of `{name}`", i + 1))?;
                self.changeable(a, &format!("`{name}` changes its argument {}, so it", i + 1))?;
                let root = root_of(a).unwrap_or_default();
                if twice(&mut roots, &root, a) {
                    return e(line, format!("`{root}` is given to `{name}` twice as something it changes; one call can change a variable through one parameter only (two different fields of it, `{root}.a` and `{root}.b`, are allowed)"));
                }
            }
            *callee = Callee::Local(slot);
            return Ok(*ret);
        }
        if forced {
            name.remove(0);
        } else if let Some((id, params, ret)) = env.fns.get(name.as_str()) {
            // A definition named like a built-in takes its place. When a call
            // then does not fit, the built-in was probably meant: say so.
            let short = leaf(name);
            let hint = if is_builtin(short) {
                format!("\n  note: here `{short}` is the definition `{name}`, which takes the place of the built-in `{short}` in its scope; write `@{short}(...)` to call the built-in")
            } else {
                String::new()
            };
            // (Hidden arguments from an earlier check of this call go first.)
            args.retain(|a| !matches!(a.kind, EK::Flag(_)));
            // (What it requires with `where` may be left out: it is found below.)
            let needs: &[String] = env.needs.get(name.as_str()).map_or(&[], |n| n.as_slice());
            let left_out = if args.len() + needs.len() == params.len() { needs.len() } else { 0 };
            if params.len() != args.len() + left_out {
                let said = if needs.is_empty() { format!("{}", params.len()) } else { format!("{} (or {} with what it requires after `where`)", params.len() - needs.len(), params.len()) };
                return e(line, format!("`{name}` takes {said} argument(s), {} given{hint}", args.len()));
            }
            for (a, p) in args.iter_mut().zip(params) {
                if let Ty::Fn(ps, _) = p {
                    self.named_fn(a, ps.len());
                }
            }
            // The types chosen for the function's type parameters, worked
            // out from the arguments as they are met.
            let names = env.generic.get(name.as_str());
            let mut chosen: Vec<Option<Ty>> = vec![None; names.map_or(0, |n| n.len())];
            let call_want = self.call_want.take();
            // An empty `[]` or `{}` says nothing about its type, so it waits
            // until the other arguments have had their say.
            // (So does a value of a struct or an enum with type parameters,
            // which may not say them all: `Pr.Left(5)`.)
            let empty = |a: &Expr| {
                untyped(a)
                    || match &a.kind {
                        EK::Variant(en, ..) => env.enums.get(en.as_str()).map_or(false, |(_, vs)| enum_count(vs) > 0),
                        EK::StructLit(n, _) => env.structs.get(n.as_str()).map_or(false, |(_, fs)| type_count(fs) > 0),
                        _ => false,
                    }
            };
            // A function written in place takes its parameters' types from
            // the other arguments, so it waits for them too.
            // (A variant that holds nothing, of an enum with no type
            // parameters, says its type; so does a list of them.)
            fn settled(env: &Env, a: &Expr) -> bool {
                match &a.kind {
                    EK::Variant(en, _, args, _) => args.is_empty() && en != "option" && en != "result" && env.enums.get(en.as_str()).map_or(false, |(_, vs)| enum_count(vs) == 0),
                    EK::ListLit(xs) => !xs.is_empty() && xs.iter().all(|x| settled(env, x)),
                    _ => false,
                }
            }
            let turn = |a: &Expr| match &a.kind {
                _ if chosen.is_empty() => 0,
                EK::Lambda(_) => 1,
                _ if settled(env, a) => 0,
                _ if empty(a) => 2,
                _ => 0,
            };
            let mut turns: Vec<usize> = args.iter().map(|a| turn(a)).collect();
            // A struct or variant written out in full says its type by
            // itself, and a function written in place beside it may need
            // that: `reduce(xs, Sum { n: 0 }, |acc, x| ...)`.
            if turns.contains(&1) {
                for (i, (a, t)) in args.iter_mut().zip(params).enumerate() {
                    if turns[i] != 2 || !matches!(a.kind, EK::StructLit(..) | EK::Variant(..)) {
                        continue;
                    }
                    let mut tried_arg = a.clone();
                    let mut tried = chosen.clone();
                    if self.expr(&mut tried_arg, None).is_ok() && !has_var(&tried_arg.ty) && tried_arg.ty != Ty::Error && fit(t, &tried_arg.ty, &mut tried) {
                        *a = tried_arg;
                        chosen = tried;
                        turns[i] = 3;
                    }
                }
            }
            for later in [0, 1, 2] {
                // (Before the arguments, some of which may say nothing of
                // their type: what the call is wanted to give says what
                // it can.)
                if later >= 1 && turns.contains(&2) && chosen.iter().any(|c| c.is_none()) {
                    if let Some(w) = &call_want {
                        let mut tried = chosen.clone();
                        if fit(ret, w, &mut tried) {
                            chosen = tried;
                        }
                    }
                }
                for (i, (a, t)) in args.iter_mut().zip(params).enumerate() {
                    if turns[i] != later {
                        continue;
                    }
                    let known = subst(t, &chosen);
                    if !has_var_of(&known, &chosen) {
                        self.want(a, &known, &format!("argument {} of `{name}`", i + 1)).map_err(|err| err + &hint)?;
                        continue;
                    }
                    // A function written in place is told what is known so
                    // far of its parameters and result (the rest: unknown).
                    let partly = match t {
                        Ty::Fn(ps, r) if matches!(a.kind, EK::Lambda(_)) => {
                            let part = |p: &Ty| if has_var_of(p, &chosen) { Ty::Error } else { subst(p, &chosen) };
                            Some(Ty::Fn(ps.iter().map(|p| part(p)).collect(), Box::new(part(r))))
                        }
                        _ => None,
                    };
                    self.expr(a, partly.as_ref())?;
                    if !fit(t, &a.ty, &mut chosen) {
                        return e(a.line, format!("argument {} of `{name}` must be {}, found {}", i + 1, subst(t, &chosen), a.ty));
                    }
                }
            }
            // A type parameter that only the result mentions is settled by
            // what the call is wanted to give.
            if chosen.iter().any(|c| c.is_none()) {
                if let Some(w) = &call_want {
                    let mut tried = chosen.clone();
                    if fit(ret, w, &mut tried) {
                        chosen = tried;
                    }
                }
            }
            if let Some(keyed) = self.env.keyed.get(name.as_str()) {
                for i in keyed {
                    let Some(Some(k)) = chosen.get(*i) else { continue };
                    let why = match k {
                        Ty::Float => Some("a float"),
                        Ty::Result(..) => Some("a result"),
                        Ty::Var(..) => None,
                        _ => self.key_fault(k, &mut Vec::new()),
                    };
                    if let Some(why) = why {
                        return e(line, format!("`{}` keys a map by its type parameter, which is {k} here, and a map key cannot be {why}", crate::print::short_name(name).unwrap_or(name)));
                    }
                }
            }
            // What the function requires of its types, when the call leaves
            // it out: a function of that name, found from the types chosen.
            if left_out > 0 && chosen.iter().all(|c| c.is_some()) {
                for (need, t) in needs.iter().zip(&params[params.len() - left_out..]) {
                    let want = subst(t, &chosen);
                    let found = self.required(need, &want, name, line)?;
                    args.push(found);
                }
            }
            if let Some(i) = chosen.iter().position(|c| c.is_none()) {
                return e(line, format!("nothing here says what `{}` is for `{name}`: no argument does, so use the call where its type is known (a `return`, an argument, `let x: TYPE = {}(...)`)", names.unwrap()[i], leaf(name)));
            }
            // (A plain `result` is a result of nothing: `fail[T]() -> result[T]`
            // may be one, when nothing else mentions `T`.)
            let plain = |i: usize| matches!(ret, Ty::Result(t, _) if matches!(&**t, Ty::Var(_, k) if *k == i)) && !params.iter().any(|p| mentions(p, i));
            // (And so may what is only ever a result's value: `map_err` of a plain `result`.)
            fn loose(t: &Ty, i: usize) -> bool {
                match t {
                    t if !mentions(t, i) => true,
                    Ty::Result(v, bad) => matches!(&**v, Ty::Var(_, k) if *k == i) && !mentions(bad, i),
                    _ => false,
                }
            }
            let plain = |i: usize| plain(i) || (loose(ret, i) && params.iter().all(|p| loose(p, i)));
            if let Some(i) = chosen.iter().position(|c| matches!(c, Some(Ty::Unit))).filter(|i| !plain(*i)) {
                return e(line, format!("`{name}` needs a value for `{}`, and what it is given here gives nothing (a function that returns no value){}", names.unwrap()[i], if name.ends_with("spawn") { "; for a task that gives nothing, `task::run` (which can be joined) or `task::start` (which cannot)" } else { "" }));
            }
            let ret = &subst(ret, &chosen);
            // (An error is kept as a counted word: see `ty`.)
            fn failure(t: &Ty) -> Option<&Ty> {
                match t {
                    Ty::Result(t, e) => (!matches!(**e, Ty::Text | Ty::Struct(_) | Ty::Of(..) | Ty::Var(..))).then_some(&**e).or_else(|| failure(t)),
                    Ty::List(t) | Ty::Opt(t) => failure(t),
                    Ty::Tuple(ts) | Ty::Of(_, ts) => ts.iter().find_map(failure),
                    Ty::Map(k, v) => failure(k).or_else(|| failure(v)),
                    _ => None,
                }
            }
            if let Some(bad) = failure(ret) {
                return e(line, format!("this would make a result whose error is {bad}; a result's error is a text, or a struct or an enum of yours: wrap it in one"));
            }
            if let Some(muts) = env.muts.get(name.as_str()) {
                // A value given whole to the same call that changes a part
                // of it is the value as it was, so the part is copied.
                for (i, a) in args.iter().enumerate().filter(|(i, _)| muts[*i]) {
                    let Some(root) = root_of(a) else { continue };
                    let changed = crate::print::short().expr(a, 0);
                    let holds = |b: &Expr| {
                        let whole = crate::print::short().expr(b, 0);
                        root_of(b).as_deref() == Some(root.as_str()) && (changed == whole || changed.starts_with(&format!("{whole}.")) || changed.starts_with(&format!("{whole}[")))
                    };
                    if let Some(j) = args.iter().enumerate().position(|(j, b)| !muts[j] && j != i && holds(b) && !matches!(b.ty, Ty::Int | Ty::Bool | Ty::Float | Ty::Text)) {
                        let whole = crate::print::short().expr(&args[j], 0);
                        self.remarks.push(format!(
                            "line {line}: `{name}` is given `{whole}` (argument {}) and also changes `{changed}`, which is inside it (argument {}). The first is `{whole}` as it was before the call, so what changes is copied to keep the two apart. If `{name}` needs both, give it `{whole}` as one `mut` parameter, or an id to find the part by",
                            j + 1,
                            i + 1
                        ));
                    }
                }
                let mut roots: Vec<(String, Option<Vec<String>>)> = Vec::new();
                for (i, a) in args.iter().enumerate() {
                    if !muts[i] {
                        continue;
                    }
                    self.changeable(a, &format!("`{name}` changes its argument {}, so it", i + 1))?;
                    // What the function gives back came of the change: the
                    // change was used, whatever happens to the variable.
                    if let (EK::Local(_, slot), false) = (&unheld(a).kind, matches!(ret, Ty::Unit)) {
                        self.kept.borrow_mut().insert(*slot);
                    }
                    let root = root_of(a).unwrap_or_default();
                    if twice(&mut roots, &root, a) {
                        return e(line, format!("`{root}` is given to `{name}` twice as something it changes; one call can change a variable through one parameter only (two different fields of it, `{root}.a` and `{root}.b`, are allowed)"));
                    }
                }
            }
            // In front of the arguments, for each type parameter: whether
            // the type chosen is a counted one, which only the caller knows.
            let flags: Vec<Expr> = chosen
                .iter()
                .map(|c| {
                    let kind = match c.as_ref().unwrap() {
                        Ty::Var(n, i) => EK::Local(format!("${n}"), *i),
                        t => EK::Int(is_ref(t, &|n| env.opaque.contains(n)) as i64),
                    };
                    Expr { kind: EK::Flag(Box::new(Expr { kind, ty: Ty::Int, line })), ty: Ty::Int, line }
                })
                .collect();
            // (For numbers and texts the runtime does this with a table, in one pass.)
            if name == "std::unique" && args.len() == 1 {
                if let Ty::List(t) = &args[0].ty {
                    if let Some(why) = self.incomparable(t, &mut Vec::new()).filter(|w| w.starts_with("a sorted map")) {
                        return e(line, format!("`unique` compares items with `==`, and a {t} cannot be compared that way: it holds {why}"));
                    }
                    if matches!(**t, Ty::Int | Ty::Text) {
                        let rt = if **t == Ty::Int { "unique_ints" } else { "unique_texts" };
                        *name = format!("@{rt}");
                        *callee = Callee::Rt(rt_id(rt));
                        return Ok(args[0].ty.clone());
                    }
                }
            }
            args.splice(0..0, flags);
            *callee = Callee::Fn(*id);
            self.deps.insert(name.clone());
            return Ok(ret.clone());
        }
        if !is_builtin(name) {
            return e(line, format!("unknown function `{name}`{}", self.instead(name)));
        }
        if name == "sort_by" {
            // sort_by(xs, before): `before` names a function (T, T) -> bool.
            let [list, by] = &mut args[..] else { return e(line, format!("`sort_by` is {}", usage("sort_by"))) };
            self.expr(list, None)?;
            let Ty::List(t) = list.ty.clone() else { return e(line, format!("`sort_by` needs a list, found {}", list.ty)) };
            let fname = match &by.kind {
                EK::Local(n, _) if self.lookup(n).is_some() => return e(by.line, format!("`sort_by` with a function held in a variable (`{n}`) sorts a variable, a field or an item of one at a position that is a name or a number (`sort_by(xs, {n})`, as a statement). For anything else use `sorted_by`, which gives the sorted list: `let ys = sorted_by(make(), {n})`")),
                EK::Local(n, _) | EK::FnRef(n, _) => n.clone(),
                EK::Lambda(_) => return e(by.line, "`sort_by` with a function written in place sorts a variable, a field or an item of one at a position that is a name or a number (`sort_by(xs, |a, b| ...)`, `sort_by(grid[i], ...)`, as a statement; for `grid[i + 1]`, name the position first: `let j = i + 1`). For anything else use `sorted_by`, which gives the sorted list: `let ys = sorted_by(make(), |a, b| ...)`".into()),
                _ => return e(by.line, "the second argument of `sort_by` is the name of a function".into()),
            };
            let Some((id, params, ret)) = env.fns.get(&fname) else {
                return e(by.line, format!("`sort_by` needs the name of a function; there is no function `{fname}`"));
            };
            if params.len() != 2 || params[0] != *t || params[1] != *t || *ret != Ty::Bool || env.muts.contains_key(&fname) {
                return e(by.line, format!("to sort a list[{t}], `{fname}` must be `fn {fname}(a: {t}, b: {t}) -> bool`"));
            }
            by.kind = EK::FnRef(fname.clone(), *id);
            self.deps.insert(fname);
            self.changeable(list, "`sort_by` sorts the list in place, so it")?;
            *name = "@sort_by".into();
            *callee = Callee::Rt(rt_id("sort_by"));
            return Ok(Ty::Unit);
        }
        if name == "print" && args.len() > 1 {
            // print(a, b, ...): the parts as text with a space between, kept
            // as `print(a + " " + str(b))` and shown with commas again.
            let mut joined: Option<Expr> = None;
            for mut a in std::mem::take(args) {
                self.expr(&mut a, None)?;
                let part = self.as_text(a)?;
                joined = Some(match joined {
                    None => part,
                    Some(l) => {
                        let sp = Expr { kind: EK::Str(" ".into(), std::cell::Cell::new(0)), ty: Ty::Text, line };
                        let l = Expr { kind: EK::Call("@text_concat".into(), vec![l, sp], Callee::Rt(rt_id("text_concat"))), ty: Ty::Text, line };
                        Expr { kind: EK::Call("@text_concat".into(), vec![l, part], Callee::Rt(rt_id("text_concat"))), ty: Ty::Text, line }
                    }
                });
            }
            args.push(joined.unwrap());
            *name = "@print_text".into();
            *callee = Callee::Rt(rt_id("print_text"));
            return Ok(Ty::Unit);
        }
        for i in 0..args.len() {
            // What the first argument says about this one, so `[]` and `{}` can be typed.
            let elem = match (name.as_str(), i, args.first().map(|a| &a.ty)) {
                ("push", 1, Some(Ty::List(t))) | ("insert", 2, Some(Ty::List(t))) => Some(t.as_ref().clone()),
                ("contains" | "index_of" | "repeat" | "list_contains" | "list_index_of", 1, Some(Ty::List(t))) if untyped(&args[i]) => Some(t.as_ref().clone()),
                ("has" | "map_has" | "get" | "map_get_or" | "remove" | "map_remove" | "map_get" | "map_set", 1, Some(Ty::Map(k, _))) => {
                    Some(k.as_ref().clone())
                }
                ("get" | "map_get_or" | "map_set", 2, Some(Ty::Map(_, v))) => Some(v.as_ref().clone()),
                // (`repeat([], n)` where a list of lists is wanted.)
                ("repeat", 0, _) if untyped(&args[0]) => match &self.call_want {
                    Some(Ty::List(t)) => Some(t.as_ref().clone()),
                    _ => None,
                },
                _ => None,
            };
            self.expr(&mut args[i], elem.as_ref())?;
        }
        // `str` of a list, map, tuple, struct, enum, option or result: the
        // runtime writes it from a description of its type, given as a
        // second argument (and worked out again whenever this is checked).
        if matches!(name.as_str(), "str" | "any_to_text") && !args.is_empty() && matches!(args[0].ty, Ty::List(_) | Ty::Map(..) | Ty::Tuple(_) | Ty::Opt(_) | Ty::Result(..) | Ty::Struct(_) | Ty::Of(..)) && (args.len() == 1 || name == "any_to_text") {
            if args.len() > 2 || args.get(1).is_some_and(|d| !matches!(d.kind, EK::Str(..))) {
                return e(line, "`@any_to_text` is the stored form of `str(x)`; its second argument is the checker's own, a text it writes: write `str(x)`".into());
            }
            let mut desc = String::new();
            let ty = args[0].ty.clone();
            // (A `rust type`: by the function the program gives for that.)
            if name == "str" && args.len() == 1 {
                if let Some((hook, id)) = self.hook(&ty, "str") {
                    *name = hook;
                    *callee = Callee::Fn(id);
                    return Ok(Ty::Text);
                }
            }
            if let Err(why) = self.describe(&ty, &mut Vec::new(), &mut desc) {
                let how = match &ty {
                    Ty::Struct(n) if self.env.opaque.contains(n) => format!(". To let `print` and `str` write a {ty}, define `rust fn {}(a: {ty}) -> text {{ format!(\"{{:?}}\", a) }}`", crate::syntax::leaf(&hook_name(n, "str"))),
                    _ => String::new(),
                };
                return e(line, format!("`str` cannot write a value of type {ty}: it holds {why}{how}"));
            }
            args.truncate(1);
            args.push(Expr { kind: EK::Str(desc, std::cell::Cell::new(0)), ty: Ty::Text, line });
            *name = "@any_to_text".into();
            *callee = Callee::Rt(rt_id("any_to_text"));
            return Ok(Ty::Text);
        }
        if name == "print" && args.len() == 1 && matches!(args[0].ty, Ty::List(_) | Ty::Map(..) | Ty::Tuple(_) | Ty::Opt(_) | Ty::Result(..) | Ty::Struct(_) | Ty::Of(..)) {
            let a = args.pop().unwrap();
            args.push(self.as_text(a)?);
            *name = "@print_text".into();
            *callee = Callee::Rt(rt_id("print_text"));
            return Ok(Ty::Unit);
        }
        let tys: Vec<Ty> = args.iter().map(|a| a.ty.clone()).collect();
        use Ty::*;
        // (A stored call names the built-in by the types it was given. Where
        // a write changes those types, it is worked out again from the name
        // as written, as an operator in the same place would be.)
        let was_stored = forced;
        let mut key: &str = name.as_str();
        let (stored, ret): (&str, Ty) = loop { break match (key, tys.as_slice()) {
            ("print" | "print_int", [Int]) => ("print_int", Unit),
            ("print" | "print_text", [Text]) => ("print_text", Unit),
            ("print" | "print_bool", [Bool]) => ("print_bool", Unit),
            ("len" | "list_len", [List(_)]) => ("list_len", Int),
            ("len" | "text_len", [Text]) => ("text_len", Int),
            ("str" | "int_to_text", [Int]) => ("int_to_text", Text),
            ("str" | "bool_to_text", [Bool]) => ("bool_to_text", Text),
            ("push", [List(t), v]) if **t == *v => ("push", Unit),
            ("pop", [List(t)]) => ("pop", (**t).clone()),
            ("text_concat", [Text, Text]) => ("text_concat", Text),
            ("text_eq", [Text, Text]) => ("text_eq", Bool),
            ("eq", [a, b]) if a == b && self.incomparable(a, &mut Vec::new()).is_none() => ("eq", Bool),
            // Says that a separate value is what is wanted (every value is
            // one anyway; this is for whoever reads the code, and the checker).
            ("copy", [t]) if is_ref(t, &|n| self.env.opaque.contains(n)) => ("copy", t.clone()),
            ("copy" | "itself", [t]) if !matches!(t, Unit) => ("itself", t.clone()),
            ("held", [t]) => ("held", t.clone()),
            ("ushift_right", [Int, Int]) => ("ushift_right", Int),
            ("rotate_left", [Int, Int]) => ("rotate_left", Int),
            ("is_float", [Text]) => ("is_float", Bool),
            ("eq_any", [a, b, Int]) if a == b => ("eq_any", Bool),
            ("starts_with", [Text, Text]) => ("starts_with", Bool),
            ("ends_with", [Text, Text]) => ("ends_with", Bool),
            ("contains" | "text_contains", [Text, Text]) => ("text_contains", Bool),
            ("contains" | "list_contains", [List(t), v]) if **t == *v => ("list_contains", Bool),
            ("index_of" | "list_index_of", [List(t), v]) if **t == *v => ("list_index_of", Int),
            ("index_of", [Text, Text]) => ("find", Int),
            ("replace", [Text, Text, Text]) => ("replace", Text),
            ("list_concat", [List(a), List(b)]) if a == b => ("list_concat", List(a.clone())),
            ("sum" | "sum_ints", [List(t)]) if **t == Int => ("sum_ints", Int),
            ("sum" | "sum_floats", [List(t)]) if **t == Float => ("sum_floats", Float),
            ("min" | "min_ints", [List(t)]) if **t == Int => ("min_ints", Int),
            ("max" | "max_ints", [List(t)]) if **t == Int => ("max_ints", Int),
            ("min" | "min_floats", [List(t)]) if **t == Float => ("min_floats", Float),
            ("max" | "max_floats", [List(t)]) if **t == Float => ("max_floats", Float),
            ("values" | "map_values", [Map(_, v)]) => ("map_values", List(v.clone())),
            ("unique" | "unique_ints", [List(t)]) if **t == Int => ("unique_ints", List(t.clone())),
            ("unique" | "unique_texts", [List(t)]) if **t == Text => ("unique_texts", List(t.clone())),
            ("sorted" | "sorted_ints", [List(t)]) if **t == Int => ("sorted_ints", List(t.clone())),
            ("sorted" | "sorted_texts", [List(t)]) if **t == Text => ("sorted_texts", List(t.clone())),
            ("sorted" | "sorted_floats", [List(t)]) if **t == Float => ("sorted_floats", List(t.clone())),
            ("sin", [Float]) => ("sin", Float),
            ("cos", [Float]) => ("cos", Float),
            ("tan", [Float]) => ("tan", Float),
            ("atan2", [Float, Float]) => ("atan2", Float),
            ("exp", [Float]) => ("exp", Float),
            ("ln", [Float]) => ("ln", Float),
            ("log10", [Float]) => ("log10", Float),
            ("ceil", [Float]) => ("ceil", Float),
            ("args", []) => ("args", List(Box::new(Text))),
            ("env", [Text]) => ("env", Text),
            ("read_file", [Text]) => ("read_file", Ty::res(Text)),
            ("write_file", [Text, Text]) => ("write_file", Ty::res(Int)),
            ("append_file", [Text, Text]) => ("append_file", Ty::res(Int)),
            ("file_exists", [Text]) => ("file_exists", Bool),
            ("list_dir", [Text]) => ("list_dir", Ty::res(List(Box::new(Text)))),
            ("remove_file", [Text]) => ("remove_file", Ty::res(Int)),
            ("now", []) => ("now", Int),
            ("clock", []) => ("clock", Float),
            ("eprint", [Text]) => ("eprint", Unit),
            ("exit", [Int]) => ("exit", Unit),
            ("substr", [Text, Int, Int]) => ("substr", Text),
            ("ord", [Text, Int]) => ("ord", Int),
            ("chr", [Int]) => ("chr", Text),
            ("from_bytes", [List(t)]) if **t == Int => ("from_bytes", Text),
            ("bytes", [Text]) => ("bytes", List(Box::new(Int))),
            ("add_to", [Map(k, v), k2, Int]) if **k == *k2 && **v == Int => ("add_to", Unit),
            ("parse_int", [Text]) => ("parse_int", Int),
            ("input", []) => ("input", List(Box::new(Text))),
            ("fault", [Text]) => ("fault", Unit),
            ("text_cmp", [Text, Text]) => ("text_cmp", Int),
            ("cmp", [a @ Tuple(_), b]) if a == b && ordered(a) => ("cmp", Int),
            ("len" | "map_len", [Map(..)]) => ("map_len", Int),
            ("has" | "map_has", [Map(k, _), k2]) if **k == *k2 => ("map_has", Bool),
            ("get" | "map_get_or", [Map(k, v), k2, d]) if **k == *k2 && **v == *d => ("map_get_or", (**v).clone()),
            ("map_get", [Map(k, v), k2]) if **k == *k2 => ("map_get", (**v).clone()),
            ("map_set", [Map(k, v), k2, v2]) if **k == *k2 && **v == *v2 => ("map_set", Unit),
            ("remove" | "map_remove", [Map(k, _), k2]) if **k == *k2 => ("map_remove", Unit),
            ("keys" | "map_keys", [Map(k, _)]) => ("map_keys", List(k.clone())),
            ("sort" | "sort_ints", [List(t)]) if **t == Int => ("sort_ints", Unit),
            ("sort" | "sort_texts", [List(t)]) if **t == Text => ("sort_texts", Unit),
            ("sort" | "sort_floats", [List(t)]) if **t == Float => ("sort_floats", Unit),
            ("order" | "order_ints", [List(t)]) if **t == Int => ("order_ints", List(Box::new(Int))),
            ("order" | "order_texts", [List(t)]) if **t == Text => ("order_texts", List(Box::new(Int))),
            ("order" | "order_floats", [List(t)]) if **t == Float => ("order_floats", List(Box::new(Int))),
            ("split", [Text, Text]) => ("split", List(Box::new(Text))),
            ("fields", [Text]) => ("fields", List(Box::new(Text))),
            ("fields" | "fields_on", [Text, Text]) => ("fields_on", List(Box::new(Text))),
            ("print" | "print_float", [Float]) => ("print_float", Unit),
            ("print" | "print_big", [Big]) => ("print_big", Unit),
            ("str" | "float_to_text", [Float]) => ("float_to_text", Text),
            ("str" | "big_to_text", [Big]) => ("big_to_text", Text),
            ("float" | "int_to_float", [Int]) => ("int_to_float", Float),
            ("int" | "float_to_int", [Float]) => ("float_to_int", Int),
            ("parse_float", [Text]) => ("parse_float", Float),
            ("sqrt", [Float]) => ("sqrt", Float),
            ("float_bits", [Float]) => ("float_bits", Int),
            ("bits_float", [Int]) => ("bits_float", Float),
            ("floor", [Float]) => ("floor", Float),
            ("round", [Float]) => ("round", Int),
            ("pow", [Float, Float]) => ("pow", Float),
            ("abs" | "float_abs", [Float]) => ("float_abs", Float),
            ("min" | "float_min", [Float, Float]) => ("float_min", Float),
            ("max" | "float_max", [Float, Float]) => ("float_max", Float),
            ("big" | "int_to_big", [Int]) => ("int_to_big", Big),
            ("parse_big", [Text]) => ("parse_big", Big),
            ("to_int" | "big_to_int", [Big]) => ("big_to_int", Int),
            ("abs" | "big_abs", [Big]) => ("big_abs", Big),
            ("big_pow", [Big, Int]) => ("big_pow", Big),
            ("float_neg", [Float]) => ("float_neg", Float),
            ("big_neg", [Big]) => ("big_neg", Big),
            ("is_ok", [Result(..)]) => ("is_ok", Bool),
            (n, [Float, Float]) if n.starts_with("float_") && is_builtin(n) => {
                let stored = RT.iter().find(|r| r.0 == n).unwrap().0;
                (stored, if matches!(&n[6..], "add" | "sub" | "mul" | "div" | "mod") { Float } else { Bool })
            }
            (n, [Big, Big]) if n.starts_with("big_") && is_builtin(n) => {
                let stored = RT.iter().find(|r| r.0 == n).unwrap().0;
                (stored, if matches!(&n[4..], "add" | "sub" | "mul" | "div" | "mod") { Big } else { Bool })
            }
            ("heap_push", [List(t), Int]) if **t == Int => ("heap_push", Unit),
            ("heap_pop", [List(t)]) if **t == Int => ("heap_pop", Int),
            ("pad_left", [Text, Int, Text]) => ("pad_left", Text),
            ("pad_right", [Text, Int, Text]) => ("pad_right", Text),
            ("read_all", []) => ("read_all", Text),
            ("has_line", []) => ("has_line", Bool),
            ("read_line", []) => ("read_line", Text),
            ("write", [Text]) => ("write", Unit),
            ("printed", []) if !self.test_def => {
                return e(line, "`printed()` is only for tests: it is what the test has printed since it began, or since it last asked".into());
            }
            ("printed", []) => ("printed", Text),
            ("bit_and", [Int, Int]) => ("bit_and", Int),
            ("bit_or", [Int, Int]) => ("bit_or", Int),
            ("bit_xor", [Int, Int]) => ("bit_xor", Int),
            ("shift_left", [Int, Int]) => ("shift_left", Int),
            ("shift_right", [Int, Int]) => ("shift_right", Int),
            ("words", [Text]) => ("words", List(Box::new(Text))),
            ("is_digits", [Text]) => ("is_digits", Bool),
            ("is_digit", [Int]) => ("is_digit", Bool),
            ("is_alpha", [Int]) => ("is_alpha", Bool),
            ("is_space", [Int]) => ("is_space", Bool),
            ("trim", [Text]) => ("trim", Text),
            ("trim_left", [Text]) => ("trim_left", Text),
            ("trim_right", [Text]) => ("trim_right", Text),
            ("join", [List(t), Text]) if **t == Text => ("join", Text),
            ("find", [Text, Text]) => ("find", Int),
            ("find" | "find_from" | "index_of", [Text, Text, Int]) => ("find_from", Int),
            ("starts_with" | "starts_at", [Text, Text, Int]) => ("starts_at", Bool),
            ("lower", [Text]) => ("lower", Text),
            ("upper", [Text]) => ("upper", Text),
            ("is_int", [Text]) => ("is_int", Bool),
            ("min", [Int, Int]) => ("min", Int),
            ("max", [Int, Int]) => ("max", Int),
            ("abs", [Int]) => ("abs", Int),
            ("insert", [List(t), Int, v]) if **t == *v => ("insert", Unit),
            ("remove_at", [List(t), Int]) => ("remove_at", (**t).clone()),
            ("repeat", [v, Int]) if *v != Unit => ("repeat", List(Box::new(v.clone()))),
            ("par_run", [Int, Fn(ps, r)]) if ps.len() == 1 && ps[0] == Int && matches!(**r, List(_)) => ("par_run", List(r.clone())),
            ("par_threads", []) => ("par_threads", Int),
            ("is_dir", [Text]) => ("is_dir", Bool),
            ("file_size", [Text]) => ("file_size", Ty::res(Int)),
            ("file_modified", [Text]) => ("file_modified", Ty::res(Int)),
            ("make_dir", [Text]) => ("make_dir", Ty::res(Int)),
            ("remove_dir", [Text]) => ("remove_dir", Ty::res(Int)),
            ("rename_file", [Text, Text]) => ("rename_file", Ty::res(Int)),
            ("open_file", [Text, Text]) => ("open_file", Ty::res(Int)),
            ("h_read", [Int, Int]) => ("h_read", Ty::res(Text)),
            ("h_read_line", [Int]) => ("h_read_line", Ty::res(Text)),
            ("h_write", [Int, Text]) => ("h_write", Ty::res(Int)),
            ("h_close", [Int]) => ("h_close", Ty::res(Int)),
            ("h_timeout", [Int, Float]) => ("h_timeout", Unit),
            ("h_seek", [Int, Int]) => ("h_seek", Ty::res(Int)),
            ("h_sync", [Int]) => ("h_sync", Ty::res(Int)),
            ("truncate_file", [Text, Int]) => ("truncate_file", Ty::res(Int)),
            ("flush", []) => ("flush", Unit),
            ("tcp_connect", [Text, Int]) => ("tcp_connect", Ty::res(Int)),
            ("tcp_listen", [Text, Int]) => ("tcp_listen", Ty::res(Int)),
            ("tcp_accept", [Int]) => ("tcp_accept", Ty::res(Int)),
            ("tcp_port", [Int]) => ("tcp_port", Int),
            ("tcp_peer", [Int]) => ("tcp_peer", Text),
            ("sleep", [Float]) => ("sleep", Unit),
            ("run_process", [List(t), Text]) if **t == Text => ("run_process", Ty::res(List(Box::new(Text)))),
            ("run_process_within", [List(t), Text, Float]) if **t == Text => ("run_process_within", Ty::res(List(Box::new(Text)))),
            ("chan_new", [Int]) => ("chan_new", Int),
            ("chan_send", [Int, List(_)]) => ("chan_send", Bool),
            ("chan_recv", [Int, Float, List(t)]) => ("chan_recv", List(t.clone())),
            ("chan_close", [Int]) => ("chan_close", Unit),
            ("chan_closed", [Int]) => ("chan_closed", Bool),
            ("chan_len", [Int]) => ("chan_len", Int),
            ("chan_wait_any", [List(t), Float]) if **t == Int => ("chan_wait_any", Int),
            ("task_spawn", [Fn(ps, r), Bool]) if ps.is_empty() && matches!(**r, List(_)) => ("task_spawn", Int),
            ("task_join", [Int, List(t)]) => ("task_join", List(t.clone())),
            ("task_done", [Int]) => ("task_done", Bool),
            ("reverse", [List(_)]) => ("reverse", Unit),
            ("truncate", [List(_), Int]) => ("truncate", Unit),
            ("reserve", [List(_), Int]) => ("reserve", Unit),
            ("slice", [List(t), Int, Int]) => ("slice", List(t.clone())),
            _ => {
                if let Some(short) = crate::print::short_name(key.trim_start_matches('@')).filter(|s| was_stored && *s != key) {
                    key = short;
                    continue;
                }
                let got: Vec<String> = tys.iter().map(|t| t.to_string()).collect();
                // (The stored form names the built-in by what it was given;
                // the message uses the name as written.)
                let name = crate::print::short_name(name).unwrap_or(name);
                // (The commonest slip: a number written in a text.)
                let hint = match (name, tys.as_slice()) {
                    ("int" | "to_int", [Text]) => ". For the int written in a text, use `parse_int(t)`, or `try_int(t)` for a result",
                    ("float", [Text]) => ". For the float written in a text, use `parse_float(t)`, or `try_float(t)` for a result",
                    ("str", [Text]) => ". A text is text already: use it as it is",
                    _ => "",
                };
                return e(line, format!("`{name}` does not accept ({}); it is {}{hint}", got.join(", "), usage(name)));
            }
               } };
        // (These compare items as `==` does.)
        if matches!(stored, "list_contains" | "list_index_of") {
            if let Some(why) = self.incomparable(&tys[1], &mut Vec::new()).filter(|w| w.starts_with("a sorted map")) {
                return e(line, format!("`{}` compares items with `==`, and a {} cannot be compared that way: it holds {why}", crate::print::short_name(stored).unwrap_or(stored), tys[1]));
            }
        }
        if MUTATORS.contains(&stored) {
            self.changeable(&args[0], &format!("`{}` changes its first argument, so it", leaf(name).trim_start_matches('@')))?;
        }
        *name = format!("@{stored}");
        *callee = Callee::Rt(rt_id(stored));
        Ok(ret)
    }
}

/// The accepted argument types of a built-in, for error messages.
fn usage(name: &str) -> &'static str {
    match name {
        "print" => "print(value, ...): each an int, bool, text, float, big, or anything `str` writes",
        "str" => "str(int | bool | float | big), or a list, map, tuple, struct, enum, option or result, written as a program writes it",
        "float" => "float(int) -> float",
        "int" => "int(float) -> int, dropping the fraction",
        "big" => "big(int) -> big",
        "to_int" => "to_int(big) -> int",
        "parse_float" => "parse_float(text) -> float",
        "parse_big" => "parse_big(text) -> big",
        "sqrt" | "floor" => "(float) -> float",
        "float_bits" => "float_bits(float) -> int",
        "bits_float" => "bits_float(int) -> float",
        "round" => "round(float) -> int",
        "pow" => "pow(float, float) -> float",
        "big_pow" => "big_pow(big, int) -> big",
        "is_ok" => "is_ok(result[T]) -> bool",
        "len" => "len(list | text | map)",
        "push" => "push(list[T], T)",
        "pop" => "pop(list[T]) -> T",
        "insert" => "insert(list[T], index, T)",
        "remove_at" => "remove_at(list[T], index) -> T",
        "repeat" => "repeat(T, count) -> list[T]",
        "par_run" => "par_run(jobs: int, job: fn(int) -> list[T]) -> list[list[T]]",
        "par_threads" => "par_threads() -> int",
        "is_dir" => "is_dir(path text) -> bool",
        "file_size" => "file_size(path text) -> result[int]",
        "file_modified" => "file_modified(path text) -> result[int]",
        "make_dir" => "make_dir(path text) -> result[int]",
        "remove_dir" => "remove_dir(path text) -> result[int]",
        "rename_file" => "rename_file(from text, to text) -> result[int]",
        "sleep" => "sleep(seconds float), e.g. sleep(0.5)",
        "truncate_file" => "truncate_file(path, length)",
        "flush" => "flush()",
        "reverse" => "reverse(list[T])",
        "truncate" => "truncate(list[T], int)",
        "reserve" => "reserve(list[T], int)",
        "slice" => "slice(list[T], from, to) -> list[T]",
        "sort" => "sort(list[int] | list[float] | list[text])",
        "order" => "order(list[int] | list[float] | list[text]) -> list[int]",
        "has" => "has(map[K, V], K) -> bool",
        "get" => "get(map[K, V], K, default V) -> V",
        "remove" => "remove(map[K, V], K)",
        "keys" => "keys(map[K, V]) -> list[K]",
        "substr" => "substr(text, from, to) -> text",
        "ord" => "ord(text, index) -> int",
        "chr" => "chr(int) -> text",
        "parse_int" => "parse_int(text) -> int",
        "is_int" => "is_int(text) -> bool",
        "split" => "split(text, separator text) -> list[text]",
        "fields" => "fields(text) or fields(text, separator bytes) -> list[text]",
        "is_digits" => "is_digits(text) -> bool",
        "sort_by" => "sort_by(list[T], name of a `fn(a: T, b: T) -> bool` that says whether a goes before b)",
        "heap_push" => "heap_push(list[int], int)",
        "heap_pop" => "heap_pop(list[int]) -> int",
        "pad_left" => "pad_left(text, width, fill text) -> text",
        "pad_right" => "pad_right(text, width, fill text) -> text",
        "read_all" => "read_all() -> text",
        "has_line" => "has_line() -> bool",
        "read_line" => "read_line() -> text",
        "write" => "write(text)",
        "printed" => "printed() -> text",
        "bit_and" | "bit_or" | "bit_xor" => "(int, int) -> int",
        "shift_left" | "shift_right" => "(int, number of bits) -> int",
        "words" => "words(text) -> list[text]",
        "is_digit" | "is_alpha" | "is_space" => "(int) -> bool, for one byte such as ord(t, i)",
        "join" => "join(list[text], separator text) -> text",
        "find" => "find(text, text) -> int, or find(text, text, from) to look at or after a byte position",
        "trim" | "lower" | "upper" => "(text) -> text",
        "min" | "max" => "(int, int), (float, float), or one list[int] or list[float]",
        "sorted" => "sorted(list[T]) for a T that `<` orders: for other items, `sort_by` or `sort_by_key`; in a function written for any type, require `compare` with `where` and use `sort_by`",
        "sum" => "sum(list[int]) or sum(list[float])",
        "abs" => "abs(int | float | big)",
        "input" => "input() -> list[text]",
        "fault" => "fault(text)",
        "eprint" => "eprint(text)",
        "exit" => "exit(int)",
        "write_file" | "append_file" => "(path text, contents text) -> result[int]",
        "read_file" => "read_file(path text) -> result[text]",
        "file_exists" => "file_exists(path text) -> bool",
        "bytes" => "bytes(text) -> list[int]",
        "from_bytes" => "from_bytes(list[int]) -> text",
        _ => "a stored-form built-in; see SPEC.md",
    }
}
