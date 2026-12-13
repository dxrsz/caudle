//! C generation.
//!
//! Development: one C file per function, compiled to its own shared library.
//! Calls to other definitions go through the slot table, so a callee can be
//! compiled, recompiled or interpreted without touching its callers.
//!
//! Release: every function in one C file with the runtime included, direct
//! calls, and the C compiler's whole-program optimisation.
//!
//! Each intermediate value gets its own C temporary, in source order. C
//! leaves the evaluation order of operands and arguments unspecified; this
//! pins it to the interpreter's left-to-right order.
//!
//! Memory: a function borrows its arguments and owns what it returns (see
//! the runtime). Here every value of a counted type is either borrowed (a
//! local read where it stands) or owned (anything made or fetched): what
//! borrows an owned value drops it afterwards, and what keeps a borrowed one
//! retains it. A function owns its locals, and drops each where the block
//! that declared it ends or is left.

use crate::check::*;
use crate::db::Db;
use crate::syntax::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const VERSION: &str = "cgen-82";

/// Set for a release unit that `run --lines` will profile.
pub static MARKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How a value is held in C. A release build keeps two kinds out of the heap
/// while they are in a local, a parameter or a function's result: a
/// `result`, and a value of an enum none of whose variants has more than one
/// field. Those are small C structs there, and become a block only when
/// stored in a list, map, struct or another value. They cannot be changed or
/// compared, so nothing can tell the difference.
#[derive(Clone, Copy, PartialEq)]
enum Repr {
    /// One word: a number, or a reference to a block.
    W,
    /// `tr_res`: a result whose value is one word, counted or not.
    Res(bool),
    /// `tr_en`: a value of a flat enum. A bit of `unit` is set for each
    /// variant with no field, and of `refs` for each whose field is counted.
    En { unit: u64, refs: u64 },
    /// `tr_res2`: a result of a flat enum.
    ResEn { unit: u64, refs: u64 },
    /// One word, of a type parameter: whether it is counted is in the
    /// function's hidden parameter of this number, at run time.
    V(usize),
    /// `tr_sN`: a struct of N words, held as the words themselves; where
    /// a word is wanted it is copied to a block. The mask has a bit for
    /// each field that is a reference: with none, nothing counts it; with
    /// some, whoever owns it owns a reference for each such field.
    St(u8, u16),
}

const ST: [&str; 17] = ["", "tr_s1", "tr_s2", "tr_s3", "tr_s4", "tr_s5", "tr_s6", "tr_s7", "tr_s8", "tr_s9", "tr_s10", "tr_s11", "tr_s12", "tr_s13", "tr_s14", "tr_s15", "tr_s16"];

impl Repr {
    fn c(self) -> &'static str {
        match self {
            Repr::W | Repr::V(_) => "int64_t",
            Repr::Res(_) => "tr_res",
            Repr::En { .. } => "tr_en",
            Repr::ResEn { .. } => "tr_res2",
            Repr::St(k, _) => ST[k as usize],
        }
    }
    fn zero(self) -> &'static str {
        if matches!(self, Repr::W | Repr::V(_)) { "0" } else { "{ 0 }" }
    }
    /// C that takes a reference of this code's own to `c`, and is `c`.
    fn keep(self, c: &str) -> String {
        match self {
            Repr::W => format!("tr_retain({c})"),
            Repr::V(i) => format!("tr_retain_if({c}, v{i})"),
            Repr::Res(ok) => format!("tr_res_keep({c}, {})", ok as i64),
            Repr::En { unit, refs } => format!("tr_en_keep({c}, UINT64_C({}))", refs & !unit),
            Repr::ResEn { unit, refs } => format!("tr_res2_keep({c}, UINT64_C({}))", refs & !unit),
            Repr::St(_, 0) => c.to_string(),
            Repr::St(k, m) => format!("tr_s{k}_keep({c}, {m})"),
        }
    }
    /// C that gives up this code's reference to `c`.
    fn free(self, c: &str) -> String {
        match self {
            Repr::W => format!("tr_drop({c})"),
            Repr::V(i) => format!("tr_drop_if({c}, v{i})"),
            Repr::Res(ok) => format!("tr_res_free({c}, {})", ok as i64),
            Repr::En { unit, refs } => format!("tr_en_free({c}, UINT64_C({}))", refs & !unit),
            Repr::ResEn { unit, refs } => format!("tr_res2_free({c}, UINT64_C({}))", refs & !unit),
            Repr::St(_, 0) => "(void)0".to_string(),
            Repr::St(k, m) => format!("tr_s{k}_free({c}, {m})"),
        }
    }
    /// C for the word form of `c`, which this code owns and hands over.
    fn boxed(self, c: &str) -> String {
        match self {
            Repr::W | Repr::V(_) => c.to_string(),
            Repr::Res(ok) => format!("tr_res_box({c}, {})", ok as i64),
            Repr::En { unit, refs } => format!("tr_en_box({c}, UINT64_C({unit}), UINT64_C({refs}))"),
            Repr::ResEn { unit, refs } => format!("tr_res2_box({c}, UINT64_C({unit}), UINT64_C({refs}))"),
            Repr::St(k, m) => format!("tr_wide_blockm((({}[]){{ {c} }})[0].f, {k}, {m})", ST[k as usize]),
        }
    }
    /// C for this form of the word `c`, which this code owns and hands over.
    fn unboxed(self, c: &str) -> String {
        match self {
            Repr::W | Repr::V(_) => c.to_string(),
            Repr::Res(ok) => format!("tr_res_un({c}, {})", ok as i64),
            Repr::En { .. } => format!("tr_en_un({c})"),
            Repr::ResEn { .. } => format!("tr_res2_un({c})"),
            Repr::St(k, 0) => format!("{}_un({c})", ST[k as usize]),
            Repr::St(k, m) => format!("{}_unr({c}, {m})", ST[k as usize]),
        }
    }
}

/// C for a value, how that C holds it, and whether this code owns a
/// reference that it must hand on or drop.
#[derive(Clone)]
struct Val {
    c: String,
    r: Repr,
    owned: bool,
}

/// For `s = s + a + b ...` on the text in `slot`: the pieces added, if
/// none of them names `s`.
fn spine<'e>(value: &'e Expr, slot: usize, name: &str) -> Option<Vec<&'e Expr>> {
    let mut pieces = Vec::new();
    let mut at = value;
    loop {
        match &at.kind {
            EK::Call(n, args, _) if n == "@text_concat" && args.len() == 2 => {
                pieces.push(&args[1]);
                at = &args[0];
            }
            EK::Local(_, s) if *s == slot && !pieces.is_empty() => break,
            _ => return None,
        }
    }
    pieces.reverse();
    let mut used = Vec::new();
    pieces.iter().for_each(|p| crate::check::free_names(p, &mut used));
    (!used.iter().any(|u| u == name)).then_some(pieces)
}

fn plain(c: String) -> Val {
    Val { c, r: Repr::W, owned: false }
}

struct Gen<'a> {
    /// When this generates a function written with `|...|`: its C name.
    /// Such a function takes and gives words, as anything called through a
    /// function value does.
    /// For a function written for one choice of types: what tells its
    /// names from those of the others, and its first line.
    suffix: String,
    own: Option<String>,
    /// The parameters that are functions known where this was called for.
    fixed: Given,
    lam: Option<String>,
    /// The functions written with `|...|` inside this one, as C.
    lambdas: String,
    db: &'a Db,
    release: bool,
    /// Whether results and flat enums are kept out of the heap.
    unbox: bool,
    id: usize,
    out: String,
    statics: String,
    callees: BTreeSet<usize>,
    tmp: usize,
    lit: usize,
    /// How many `with` blocks enclose the statement being written, and for
    /// each enclosing loop, how many enclosed it.
    withs: usize,
    nested: usize,
    loops: Vec<usize>,
    ind: usize,
    /// `id << 24 | -line of fn`, so adding a line gives the runtime's
    /// location word for a statement.
    tag: i64,
    /// The location word of the statement being generated.
    at: i64,
    /// How each local is held, whether it can hold a reference, and whether
    /// the function owns it (all but a parameter it never assigns to).
    slots: Vec<Repr>,
    /// The locals that a call in this function may change (see `val`).
    shaky: Vec<bool>,
    refs: Vec<bool>,
    owns: Vec<bool>,
    /// Which locals are `mut` parameters: each holds the address of the word
    /// the caller's value is in.
    mutp: Vec<bool>,
    /// For a local that holds a function: which of that function's
    /// parameters are `mut`.
    fn_muts: Vec<Vec<bool>>,
    ret: Repr,
    /// Owned temporaries not yet handed on or dropped, for a `?` that leaves
    /// from the middle of an expression.
    live: Vec<(String, Repr)>,
    /// How many hidden locals hold a value across statements (`h0`, ...).
    hidden: usize,
    /// For each block being written, the C that drops each local declared in
    /// it so far; and for each enclosing loop, how many blocks enclosed it.
    scopes: Vec<Vec<String>>,
    loop_scopes: Vec<usize>,
    /// The lists whose length and items an enclosing loop reads into C
    /// locals once (see `Lifted`).
    hoisted: Vec<Lifted>,
    /// While the body of a counted loop is written for the case that its
    /// counter stays inside some lifted lists: the counter's slot, and each
    /// such list with whether it is already this code's own.
    fast: Vec<(usize, Vec<(Path, bool)>)>,
}

fn params(n: usize, name: &str) -> String {
    if n == 0 {
        return "void".into();
    }
    (0..n).map(|i| format!("int64_t {name}{i}")).collect::<Vec<_>>().join(", ")
}

fn handle(db: &Db) -> impl Fn(&str) -> bool + '_ {
    |n| matches!(db.get(n).map(|d| &d.item.kind), Ok(ItemKind::RustType(_)))
}

/// For an enum with at most one field in each variant: which variants have
/// none, and which have a counted one.
fn flat(db: &Db, ty: &Ty) -> Option<(u64, u64)> {
    let Ty::Struct(n) = ty else { return None };
    let ItemKind::Enum(vs) = &db.get(n).ok()?.item.kind else { return None };
    if vs.len() > 64 || vs.iter().any(|(_, fields)| fields.len() > 1) {
        return None;
    }
    let h = handle(db);
    let mut masks = (0, 0);
    for (i, (_, fields)) in vs.iter().enumerate() {
        match fields.first() {
            None => masks.0 |= 1 << i,
            Some(f) if is_ref(&f.ty, &h) => masks.1 |= 1 << i,
            // (Both, which nothing else is, says the field is a float:
            // see `tr_en_box`.)
            Some(f) if f.ty == Ty::Float => {
                masks.0 |= 1 << i;
                masks.1 |= 1 << i;
            }
            Some(_) => {}
        }
    }
    Some(masks)
}

fn repr(db: &Db, unbox: bool, ty: &Ty) -> Repr {
    if let Ty::Var(_, i) = ty {
        return Repr::V(*i);
    }
    // A result of a type parameter is a block: what its value is, is not
    // known until the function runs.
    if !unbox || has_var(ty) {
        return Repr::W;
    }
    match ty {
        Ty::Result(t, _) => match flat(db, t) {
            Some((unit, refs)) => Repr::ResEn { unit, refs },
            None => Repr::Res(is_ref(t, &handle(db))),
        },
        t => match nums(db, t) {
            Some(k) => Repr::St(k as u8, refs(db, t)),
            None => flat(db, t).map_or(Repr::W, |(unit, refs)| Repr::En { unit, refs }),
        },
    }
}

/// The C forms of a function's parameters and result, when it is one this
/// build compiles (a Rust function takes and gives words).
fn shape(db: &Db, unbox: bool, id: usize) -> (Vec<Repr>, Repr) {
    match &db.defs[&id].item.kind {
        ItemKind::Fn(f) => shape_of(db, unbox, f),
        _ => (vec![Repr::W; arity(db, id)], Repr::W),
    }
}

// A `mut` parameter is an address, which is a word; so, to a caller, is a
// value of one of the function's type parameters, and the hidden parameter
// for each.
fn shape_of(db: &Db, unbox: bool, f: &FnDef) -> (Vec<Repr>, Repr) {
    let word = |r: Repr| if matches!(r, Repr::V(_)) { Repr::W } else { r };
    let hidden = f.arity() - f.params.len();
    let mut ps = vec![Repr::W; hidden];
    ps.extend(f.params.iter().map(|p| if p.mutable { Repr::W } else { word(repr(db, unbox, &p.ty)) }));
    (ps, word(repr(db, unbox, &f.ret)))
}

/// For each parameter, the number of fields if it is a `mut` parameter of
/// a struct held as its numbers: the address passed is then that of the
/// numbers themselves (a variable of the caller's, or the block's own
/// words), and nothing is put in a block for the call.
fn flat_of(db: &Db, unbox: bool, f: &FnDef) -> Vec<Option<usize>> {
    let mut out = vec![None; f.arity() - f.params.len()];
    out.extend(f.params.iter().map(|p| match repr(db, unbox, &p.ty) {
        Repr::St(k, _) if p.mutable => Some(k as usize),
        _ => None,
    }));
    out
}

fn flat_mut(db: &Db, unbox: bool, id: usize) -> Vec<Option<usize>> {
    match &db.defs[&id].item.kind {
        ItemKind::Fn(f) => flat_of(db, unbox, f),
        _ => Vec::new(),
    }
}

/// The parameters of a function in its own forms, as C.
fn typed_params(ps: &[Repr], flats: &[Option<usize>]) -> String {
    if ps.is_empty() {
        return "void".into();
    }
    let one = |(i, p): (usize, &Repr)| match flats.get(i).copied().flatten() {
        Some(k) => format!("{} *m{i}", ST[k]),
        None => format!("{} v{i}", p.c()),
    };
    ps.iter().enumerate().map(one).collect::<Vec<_>>().join(", ")
}

/// In a program that is all compiled code, a function with type parameters
/// is written once for each choice of types it is called with: every value
/// in it is then of a known type, held and counted as that type is. Each
/// is numbered as it is first called for; `todo` are those not yet written.
#[derive(Default)]
struct Insts {
    known: HashMap<(usize, String), usize>,
    defs: Vec<(usize, std::rc::Rc<FnDef>, Given)>,
    todo: Vec<usize>,
    /// For each: how many functions written for a given function stand
    /// between it and a function as the program wrote it.
    depth: Vec<usize>,
    /// The first lines of functions written in place that a function
    /// written for them calls by name.
    heads: String,
}

/// A function a call gives for a parameter, when which one is known where
/// the call is written: a named one (as it is called with words), or one
/// written in place, with how many arguments it takes and how many
/// variables it copied in. The function written for such a call calls it
/// by name, which the C compiler can then put in line.
#[derive(Clone, PartialEq)]
enum Fixed {
    Named(String, usize),
    Here(String, usize, usize),
}

/// For each parameter that is such a function: its slot and which.
type Given = Vec<(usize, Fixed)>;

thread_local! {
    static INSTS: std::cell::RefCell<Option<Insts>> = const { std::cell::RefCell::new(None) };
    /// That count for the function being written now.
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Whether lists of structs of numbers hold the fields themselves (see
    /// the runtime's `tr_wide_new`), and whether some call of a function
    /// with type parameters could not be given a function of its own: the
    /// one function for all types knows nothing of such lists, so the
    /// program is then written again without them.
    static WIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The most fields a struct that holds references may have and still be
    /// held as its words (see `nums`).
    static REFS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static UNTYPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether tuples that hold references, and lists of tuples, are held
    /// as their words.
    static TUPLES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// For a struct whose fields are all numbers (up to sixteen), in a program
/// that holds such structs as their numbers: how many fields.
fn nums(db: &Db, t: &Ty) -> Option<usize> {
    if !WIDE.with(|w| w.get()) {
        return None;
    }
    // A tuple is held the same way: of numbers, or (as a struct is, see
    // below) of numbers and references. CAUDLE_TUPLES=0 keeps to numbers,
    // and keeps a list of tuples a block for each, to measure against.
    if let Ty::Tuple(ts) = t {
        let old = TUPLES.with(|t| !t.get());
        let h = handle(db);
        let fits = |t: &Ty| matches!(t, Ty::Int | Ty::Float | Ty::Bool) || (!old && ts.len() <= REFS.with(|r| r.get()) && !matches!(t, Ty::Var(..)) && is_ref(t, &h));
        return (!ts.is_empty() && ts.len() <= 16 && ts.iter().all(fits)).then_some(ts.len());
    }
    // (One with type parameters: by what its fields are for these types.)
    let (n, of): (&String, &[Ty]) = match t {
        Ty::Struct(n) => (n, &[]),
        Ty::Of(n, of) => (n, of),
        _ => return None,
    };
    let number = |t: &Ty| match t {
        Ty::Var(_, i) => matches!(of.get(*i), Some(Ty::Int | Ty::Float | Ty::Bool)),
        t => matches!(t, Ty::Int | Ty::Float | Ty::Bool),
    };
    // An enum whose variants hold numbers alone, some of them two or more
    // (with one at most it is held in a word or two already): which
    // variant it is, then room for the fields of the largest. As a block
    // it is always that size, with nothing after a variant's own fields
    // but zeros, so that two that are equal are the same words.
    if let ItemKind::Enum(vs) = &db.get(n).ok()?.item.kind {
        let most = vs.iter().map(|(_, fields)| fields.len()).max().unwrap_or(0);
        let all = vs.iter().all(|(_, fields)| fields.iter().all(|f| number(&f.ty)));
        return (all && (2..=15).contains(&most)).then_some(most + 1);
    }
    let ItemKind::Struct(fields) = &db.get(n).ok()?.item.kind else { return None };
    if fields.is_empty() || fields.len() > 16 {
        return None;
    }
    // A struct some of whose fields are references is held the same way
    // (CAUDLE_REFS=0 keeps each of those a block, and CAUDLE_REFS=N those
    // of more than N fields, to tell the two apart when measuring): each
    // field is then one word, a number or a reference, and `refs` says
    // which.
    let h = handle(db);
    let word = |t: &Ty| match t {
        Ty::Var(_, i) => of.get(*i).is_some_and(|t| !matches!(t, Ty::Var(..)) && is_ref(t, &h)),
        t => is_ref(t, &h),
    };
    let all = fields.iter().all(|f| number(&f.ty) || (fields.len() <= REFS.with(|r| r.get()) && word(&f.ty)));
    all.then_some(fields.len())
}

/// For a type held as its words: which of them are references.
fn refs(db: &Db, t: &Ty) -> u16 {
    if let Ty::Tuple(ts) = t {
        let h = handle(db);
        return ts.iter().enumerate().take(16).fold(0, |m, (i, t)| m | ((is_ref(t, &h) as u16) << i));
    }
    let (n, of): (&String, &[Ty]) = match t {
        Ty::Struct(n) => (n, &[]),
        Ty::Of(n, of) => (n, of),
        _ => return 0,
    };
    let Ok(def) = db.get(n) else { return 0 };
    let ItemKind::Struct(fields) = &def.item.kind else { return 0 };
    let h = handle(db);
    let mut m = 0;
    for (i, f) in fields.iter().enumerate().take(16) {
        let is = match &f.ty {
            Ty::Var(_, v) => of.get(*v).is_some_and(|t| is_ref(t, &h)),
            t => is_ref(t, &h),
        };
        m |= (is as u16) << i;
    }
    m
}

/// How an item of a list that holds its items' fields is held.
fn wide_repr(db: &Db, list: &Ty) -> Repr {
    let Ty::List(item) = list else { unreachable!() };
    Repr::St(nums(db, item).unwrap() as u8, refs(db, item))
}

/// For a list of such structs, which holds their fields: how many fields.
fn wide(db: &Db, list: &Ty) -> Option<usize> {
    let Ty::List(item) = list else { return None };
    if matches!(**item, Ty::Tuple(_)) && TUPLES.with(|t| !t.get()) {
        return None;
    }
    nums(db, item)
}

/// `list[i]` where the list is such a one: the list, the index, the fields.
fn wide_item<'e>(db: &Db, e: &'e Expr) -> Option<(&'e Expr, &'e Expr, usize)> {
    let EK::Index(l, i) = &unheld(e).kind else { return None };
    wide(db, &l.ty).map(|k| (&**l, &**i, k))
}

/// The function a call is of, when it is one written for the types of this
/// call: its number and itself.
fn instance(db: &Db, id: usize, args: &[Expr], gives: &Ty, given: Given) -> Option<(usize, std::rc::Rc<FnDef>)> {
    let ItemKind::Fn(f) = &db.defs[&id].item.kind else { return None };
    if (f.tparams.is_empty() && given.is_empty()) || f.params.len() != args.len() {
        return None;
    }
    INSTS.with(|i| {
        let mut i = i.borrow_mut();
        let insts = i.as_mut()?;
        let mut chosen: Vec<Option<Ty>> = vec![None; f.tparams.len()];
        for (p, a) in f.params.iter().zip(args).skip(f.tparams.len()) {
            if !crate::check::fit(&p.ty, &a.ty, &mut chosen) {
                return None;
            }
        }
        if !crate::check::fit(&f.ret, gives, &mut chosen) && chosen.iter().any(|c| c.is_none()) {
            return None;
        }
        let chosen: Vec<Ty> = chosen.into_iter().collect::<Option<_>>()?;
        if chosen.iter().any(has_var) {
            return None;
        }

        let fixed: Vec<String> = given
            .iter()
            .map(|(slot, g)| match g {
                Fixed::Named(n, _) => format!("{slot}={n}"),
                Fixed::Here(n, ..) => format!("{slot}={n}"),
            })
            .collect();
        let key = (id, format!("{};{}", chosen.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(","), fixed.join(",")));
        if let Some(k) = insts.known.get(&key) {
            return Some((*k, insts.defs[*k].1.clone()));
        }
        for (_, g) in &given {
            if let Fixed::Here(name, n, caps) = g {
                let head = format!("TR_FN int64_t {name}({});\n", params(n + caps, "v"));
                if !insts.heads.contains(&head) {
                    insts.heads.push_str(&head);
                }
            }
        }
        // (A function that calls itself with ever larger types has no end
        // of them: past a number, the one function for all types serves.)
        // (Likewise types that grow at each call: each is larger than
        // the last, some twice as large.)
        fn size(t: &Ty) -> usize {
            match t {
                Ty::Result(t, e) => 1 + size(t) + size(e),
                Ty::List(t) | Ty::Opt(t) | Ty::Mut(t) => 1 + size(t),
                Ty::Map(k, v) => 1 + size(k) + size(v),
                Ty::Tuple(ts) | Ty::Of(_, ts) => 1 + ts.iter().map(size).sum::<usize>(),
                Ty::Fn(ps, r) => 1 + ps.iter().map(size).sum::<usize>() + size(r),
                _ => 1,
            }
        }
        if insts.defs.len() >= 4000 || chosen.iter().any(|t| size(t) > 48) {
            UNTYPED.with(|u| u.set(true));
            return None;
        }
        let mut def = f.clone();
        let named: Vec<(String, Ty)> = f.tparams.iter().cloned().zip(chosen).collect();
        crate::check::retype(&mut def, &named);
        let k = insts.defs.len();
        let def = std::rc::Rc::new(def);
        insts.depth.push(DEPTH.with(|d| d.get()) + !given.is_empty() as usize);
        insts.defs.push((id, def.clone(), given));
        insts.known.insert(key, k);
        insts.todo.push(k);
        Some((k, def))
    })
}

fn head(db: &Db, unbox: bool, id: usize) -> String {
    let (ps, r) = shape(db, unbox, id);
    format!("{} tn_f{id}({})", r.c(), typed_params(&ps, &flat_mut(db, unbox, id)))
}

thread_local! {
    /// A count of the statements compiled, and the block that the one
    /// numbered so owned to write a field: (number, place as written, name, where the C stood).
    static SEQ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static OWNED: std::cell::RefCell<Option<(usize, String, String, usize)>> = const { std::cell::RefCell::new(None) };
}

/// What a function's code knows, where it stands, of the blocks it has
/// made its own. After `s.marks[i] = v` the struct in `s` and the list in
/// `s.marks` are this code's alone, and stay so until something could come
/// to hold either: `s` or a part of it read as a value (a peek at an item,
/// a field or a length is not that), handed to a function to change, or
/// given a new value. Until then the next write need not ask again.
#[derive(Default)]
struct Facts {
    /// The places known, with how deep in the C the knowing began: it
    /// ends where that block of C does.
    sure: Vec<(Path, usize)>,
    /// Those the statement being written has made its own so far, to be
    /// known from the next statement on.
    pending: Vec<(Path, usize)>,
    /// Every variable something of which may have come to be held
    /// elsewhere, in order.
    kills: Vec<usize>,
    /// The expressions read only to look inside them.
    peeks: Vec<*const Expr>,
}

thread_local! {
    static FACTS: std::cell::RefCell<Facts> = std::cell::RefCell::new(Facts::default());
}

/// The built-ins that look at a list, a map or a text and keep nothing of it.
const PEEKERS: &[&str] = &["len", "has", "map_has", "map_get", "map_get_or", "get", "contains", "index_of", "is_empty"];

/// Whether a place is named by variables and constant indexes alone.
fn still(o: &Expr) -> bool {
    match &o.kind {
        EK::Local(..) => true,
        EK::Field(o, _, _) => still(o),
        EK::Index(l, i) => still(l) && matches!(i.kind, EK::Local(..) | EK::Int(_)),
        _ => false,
    }
}

/// Whether working an expression out only reads: arithmetic on numbers
/// read from variables, fields and items.
fn quiet(x: &Expr) -> bool {
    let plain = matches!(x.ty, Ty::Int | Ty::Float | Ty::Bool);
    plain && match &x.kind {
        EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Local(..) => true,
        EK::Field(o, _, _) => still(o),
        EK::Index(l, i) => still(l) && quiet(i),
        EK::Bin(_, l, r) => quiet(l) && quiet(r),
        EK::Neg(v) | EK::Not(v) => quiet(v),
        EK::Call(n, args, Callee::Rt(_)) => n.starts_with("@float_") && args.iter().all(quiet),
        _ => false,
    }
}

/// Which of a function's parameters are `mut`.
/// A list in a local that a loop only reads items of, writes items of, or
/// takes the length of. Nothing the loop does can then change how long it
/// is or where its items are, except this code's first write making the
/// list its own; so both are read into C locals before the loop, and each
/// access is a comparison and a load, with nothing fetched through the
/// variable again. (C cannot do this itself: for all it knows, any write
/// of a number changes the list's length.)
struct Lifted {
    /// The local, or the field of a local, that holds the list. (For a
    /// field: the loop reads the local's other fields at most, and takes
    /// neither the list nor anything it is inside as a value, so nothing
    /// else comes to hold it.)
    path: Path,
    /// The C locals: the list, its length, its items, whether it is this
    /// code's own yet.
    list: String,
    len: String,
    items: String,
    own: String,
    /// The list as the loop writes it.
    whole: Expr,
}


/// A local, or a field of one (of a field of one...): the local's slot and
/// the position of each field.
type Path = (usize, Vec<usize>);

fn path_of(e: &Expr) -> Option<Path> {
    match &unheld(e).kind {
        EK::Local(_, slot) => Some((*slot, Vec::new())),
        EK::Field(o, _, idx) => {
            let mut p = path_of(o)?;
            p.1.push(*idx);
            Some(p)
        }
        _ => None,
    }
}

/// What a loop does with each list it names by a path: how often it reads
/// an item or takes the length, how often it writes an item, the list as
/// first written, and whether everything so named was a list.
#[derive(Default)]
struct Uses {
    of: std::collections::HashMap<Path, (u32, u32, Option<Expr>, bool)>,
    /// The locals used whole in any other way (assigned, passed on, changed
    /// through, declared in the loop), and the fields read as values.
    whole: std::collections::HashSet<usize>,
    read: Vec<Path>,
}

impl Uses {
    fn item(&mut self, l: &Expr, write: bool) {
        let Some(p) = path_of(l) else { return };
        let u = self.of.entry(p).or_insert((0, 0, None, true));
        if write {
            u.1 += 1;
        } else {
            u.0 += 1;
        }
        u.3 &= matches!(l.ty, Ty::List(_));
        if u.2.is_none() {
            u.2 = Some(unheld(l).clone());
        }
    }

    fn other(&mut self, e: &Expr) {
        if let EK::Local(_, slot) = &e.kind {
            self.whole.insert(*slot);
        }
        if let EK::Match(s) = &e.kind {
            self.stmt(None, s, true);
        }
        for k in kids(e) {
            self.other(k);
        }
    }

    fn expr(&mut self, g: &Gen, e: &Expr) {
        match &e.kind {
            EK::Index(l, i) if path_of(l).is_some() => {
                self.item(l, false);
                self.expr(g, i);
            }
            EK::Call(name, args, _) if name == "@list_len" && args.len() == 1 && path_of(&args[0]).is_some() => self.item(&args[0], false),
            EK::Call(_, args, callee) => {
                let changes: Option<Vec<bool>> = match callee {
                    Callee::Fn(id) => Some(muts(g.db, *id)),
                    Callee::Local(slot) => Some(g.fn_muts[*slot].clone()),
                    Callee::Rt(i) if MUTATORS.contains(&RT[*i].0) => Some(vec![true]),
                    Callee::Rt(_) => Some(Vec::new()),
                    Callee::Unresolved => None,
                };
                for (i, a) in args.iter().enumerate() {
                    match &changes {
                        Some(c) if !c.get(i).copied().unwrap_or(false) => self.expr(g, a),
                        _ => self.other(a),
                    }
                }
            }
            EK::Local(_, slot) => {
                self.whole.insert(*slot);
            }
            // A field read as a value: something else may now hold it.
            EK::Field(..) if path_of(e).is_some() => self.read.push(path_of(e).unwrap()),
            EK::Match(s) => self.stmt(Some(g), s, false),
            _ => {
                for k in kids(e) {
                    self.expr(g, k);
                }
            }
        }
    }

    fn bind(&mut self, slot: usize) {
        self.whole.insert(slot);
    }

    fn block(&mut self, g: Option<&Gen>, body: &[Stmt], all: bool) {
        for s in body {
            self.stmt(g, s, all);
        }
    }

    /// `all`: everything named counts as used whole.
    fn stmt(&mut self, g: Option<&Gen>, s: &Stmt, all: bool) {
        let ex = |u: &mut Uses, e: &Expr| match g {
            Some(g) if !all => u.expr(g, e),
            _ => u.other(e),
        };
        match &s.kind {
            SK::Let { init, slot, .. } => {
                self.bind(*slot);
                ex(self, init);
            }
            SK::LetTuple { names, init, .. } => {
                for (_, slot) in names {
                    self.bind(*slot);
                }
                ex(self, init);
            }
            SK::Assign(target, value) => {
                match (&target.kind, g) {
                    (EK::Index(l, i), Some(_)) if !all && path_of(l).is_some() => {
                        self.item(l, true);
                        ex(self, i);
                    }
                    // (A field of an item whose list holds the fields.)
                    (EK::Field(o, _, _), Some(g)) if !all && wide_item(g.db, o).is_some_and(|(l, _, _)| path_of(l).is_some()) => {
                        let (l, i, _) = wide_item(g.db, o).unwrap();
                        self.item(l, true);
                        ex(self, i);
                    }
                    _ => self.other(target),
                }
                ex(self, value);
            }
            SK::If(c, a, b) => {
                ex(self, c);
                self.block(g, a, all);
                self.block(g, b, all);
            }
            SK::While(c, body) => {
                ex(self, c);
                self.block(g, body, all);
            }
            SK::For { slot, lo, hi, body, .. } => {
                self.bind(*slot);
                ex(self, lo);
                ex(self, hi);
                self.block(g, body, all);
            }
            SK::ForEach { slot, list, body, .. } => {
                self.bind(*slot);
                // (`for i in range(a, b)` is counted, and makes no list.)
                match &list.kind {
                    EK::Call(name, args, _) if counted(name, args).is_some() => {
                        ex(self, &args[0]);
                        ex(self, &args[1]);
                    }
                    _ => self.other(list),
                }
                self.block(g, body, all);
            }
            SK::Match { subject, arms, els, mutable } => {
                if *mutable {
                    self.other(subject);
                } else {
                    ex(self, subject);
                }
                for arm in arms {
                    for (_, slot) in &arm.binds {
                        self.bind(*slot);
                    }
                    self.block(g, &arm.body, all);
                }
                if let Some(body) = els {
                    self.block(g, body, all);
                }
            }
            SK::Return(Some(e)) | SK::Expr(e) | SK::Expect(e) => ex(self, e),
            SK::With { value, body, .. } => {
                ex(self, value);
                self.block(g, body, all);
            }
            SK::Return(None) | SK::Break | SK::Continue | SK::Comment(_) => {}
        }
    }
}

fn muts(db: &Db, id: usize) -> Vec<bool> {
    match &db.defs[&id].item.kind {
        ItemKind::Fn(f) => f.changes(),
        ItemKind::RustFn { params, .. } => params.iter().map(|p| p.mutable).collect(),
        _ => Vec::new(),
    }
}

/// The name by which a function is called with words: itself, or a wrapper.
fn entry(db: &Db, unbox: bool, id: usize) -> String {
    let (ps, r) = shape(db, unbox, id);
    let flats = unbox && flat_mut(db, unbox, id).iter().any(|f| f.is_some());
    if r == Repr::W && ps.iter().all(|p| *p == Repr::W) && !flats { format!("tn_f{id}") } else { format!("tn_w{id}") }
}

impl<'a> Gen<'a> {
    fn line(&mut self, s: &str) {
        if s.starts_with('}') {
            let ind = self.ind;
            FACTS.with(|f| f.borrow_mut().sure.retain(|k| k.1 <= ind));
        }
        // (A long `else if` chain nests as deep as it is long.)
        for _ in 0..self.ind.min(24) {
            self.out.push_str("  ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    /// The block at a place, this code's own: asked for, unless the code
    /// before has seen to it (see `Facts`).
    fn own_at(&mut self, e: &Expr, at: &str) -> String {
        if self.release && std::env::var("CAUDLE_NO_FACTS").is_err() {
            if let Some(p) = path_of(e) {
                let ind = self.ind;
                let known = FACTS.with(|f| {
                    let mut f = f.borrow_mut();
                    let known = f.sure.iter().any(|k| k.0 == p);
                    if !known {
                        f.pending.push((p, ind));
                    }
                    known
                });
                if known {
                    return format!("(*(int64_t *){at})");
                }
            }
        }
        format!("tr_own((int64_t){at})")
    }

    /// Something of this variable may be held elsewhere from here on.
    fn kill(&mut self, slot: usize) {
        FACTS.with(|f| {
            let mut f = f.borrow_mut();
            f.sure.retain(|k| k.0 .0 != slot);
            f.kills.push(slot);
        });
    }

    /// Whether this code keeps `tr_at` current: development code, and a
    /// built program made to be profiled by line.
    fn marks(&self) -> bool {
        !self.release || MARKS.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn temp_as(&mut self, r: Repr, value: &str) -> String {
        self.tmp += 1;
        let t = format!("t{}", self.tmp);
        self.line(&format!("{} {t} = {value};", r.c()));
        t
    }

    fn temp(&mut self, value: &str) -> String {
        self.temp_as(Repr::W, value)
    }

    fn is_ref(&self, t: &Ty) -> bool {
        is_ref(t, &handle(self.db))
    }

    fn repr(&self, t: &Ty) -> Repr {
        repr(self.db, self.unbox, t)
    }

    /// Whether a value of this type, held as `r`, can own a reference.
    fn tracked(&self, r: Repr, t: &Ty) -> bool {
        !matches!(r, Repr::St(_, 0)) && (r != Repr::W || self.is_ref(t))
    }

    /// How a value of this type is held when it is one word: as a word, or
    /// as a word of a type parameter.
    fn wrepr(&self, t: &Ty) -> Repr {
        match t {
            Ty::Var(_, i) => Repr::V(*i),
            _ => Repr::W,
        }
    }

    /// Whether a word of this type can be a reference.
    fn counted(&self, t: &Ty) -> bool {
        self.tracked(self.wrepr(t), t)
    }

    /// C that takes a reference to the word `c` of this type, if it is one.
    fn kept(&self, t: &Ty, c: &str) -> String {
        if self.counted(t) { self.wrepr(t).keep(c) } else { c.to_string() }
    }

    /// C for the mask of a block of words of these types, from `first`.
    fn mask(&self, tys: &[&Ty], first: usize) -> String {
        let mut c = format!("UINT64_C({})", ref_mask(tys.iter().copied(), first, &handle(self.db)));
        for (i, t) in tys.iter().enumerate() {
            if let Ty::Var(_, v) = t {
                c = format!("({c} | ((uint64_t)(v{v} != 0) << {}))", i + first);
            }
        }
        c
    }

    /// C for which references a list or map of this type holds.
    fn holds(&self, t: &Ty) -> String {
        let mut c = holds(t, &handle(self.db)).to_string();
        match t {
            Ty::List(item) => {
                if let Ty::Var(_, v) = &**item {
                    c = format!("(v{v} != 0)");
                }
            }
            Ty::Map(key, value) => {
                if let Ty::Var(_, v) = &**value {
                    c = format!("({c} | ((v{v} != 0) << 1))");
                }
                if let Ty::Var(_, v) = &**key {
                    c = format!("({c} | (v{v} != 0))");
                }
            }
            _ => {}
        }
        c
    }

    /// A value this code has just made or been given, in a temporary.
    fn fresh(&mut self, c: String, r: Repr, owned: bool) -> Val {
        let owned = owned && !matches!(r, Repr::St(_, 0));
        if owned {
            self.live.push((c.clone(), r));
        }
        Val { c, r, owned }
    }

    /// No longer this code's to drop: handed on, or dropped.
    fn moved(&mut self, c: &str) {
        if let Some(i) = self.live.iter().rposition(|x| x.0 == c) {
            self.live.remove(i);
        }
    }

    /// The block the statement just before this one owned and wrote a field
    /// of, if this statement writes a plain number to a field of the same.
    fn again(&self, o: &Expr, value: &Expr) -> Option<String> {
        let (seq, key, b, from) = OWNED.with(|w| w.borrow().clone())?;
        // (Its name is still in reach: no block of the C has opened or closed since.)
        if !self.out.get(from..).is_some_and(|since| !since.contains(['{', '}'])) {
            return None;
        }
        let plain = matches!(value.ty, Ty::Int | Ty::Float | Ty::Bool);
        (seq + 1 == SEQ.with(|q| q.get()) && plain && still(o) && quiet(value) && key == crate::print::short().expr(o, 0)).then_some(b)
    }

    /// Whether an expression reads a variable of this function, or a part of one.
    fn rooted(&self, x: &Expr) -> bool {
        match &x.kind {
            EK::Local(_, slot) => !self.mutp[*slot],
            EK::Field(o, _, _) | EK::Index(o, _) => self.rooted(o),
            _ => false,
        }
    }

    /// The value as one this code owns and still must hand on (`moved`) or
    /// drop. `ty` is its type.
    fn hold(&mut self, v: Val, ty: &Ty) -> Val {
        if v.owned || !self.tracked(v.r, ty) || v.c.starts_with("(int64_t)&s") {
            return v;
        }
        let t = self.temp_as(v.r, &v.r.keep(&v.c));
        self.fresh(t, v.r, true)
    }

    /// The value held as `to`. One of the two forms is a word, or they are
    /// the same.
    fn to(&mut self, v: Val, ty: &Ty, to: Repr) -> Val {
        if v.r == to {
            return v;
        }
        if matches!(v.r, Repr::W | Repr::V(_)) && matches!(to, Repr::W | Repr::V(_)) {
            // The same word; only what is known about it differs. Inside
            // the function it is known by its type parameter.
            let r = self.wrepr(ty);
            let owned = v.owned && self.tracked(r, ty);
            if v.owned {
                self.moved(&v.c);
            }
            if owned {
                self.live.push((v.c.clone(), r));
            }
            return Val { c: v.c, r, owned };
        }
        // (A block this code was lent, as its words: read where they are,
        // and lent as the block was.)
        if let (Repr::W, Repr::St(k, m), false) = (v.r, to, v.owned) {
            if m != 0 {
                let t = self.temp_as(to, &format!("*({} *){}", ST[k as usize], v.c));
                return Val { c: t, r: to, owned: false };
            }
        }
        let v = self.hold(v, ty);
        self.moved(&v.c);
        let c = if to == Repr::W { v.r.boxed(&v.c) } else { to.unboxed(&v.c) };
        let t = self.temp_as(to, &c);
        self.fresh(t, to, true)
    }

    /// The value as an owned one held as `to`, handed on now.
    fn own(&mut self, v: Val, ty: &Ty, to: Repr) -> String {
        let v = self.to(v, ty, to);
        let v = self.hold(v, ty);
        self.moved(&v.c);
        v.c
    }

    /// The value as a word this code owns and still must hand on or drop.
    fn held_word(&mut self, e: &Expr) -> String {
        let v = self.val(e);
        let v = self.to(v, &e.ty, Repr::W);
        self.hold(v, &e.ty).c
    }

    /// The value as a word, to read and no more.
    fn word(&mut self, e: &Expr) -> Val {
        let v = self.val(e);
        self.to(v, &e.ty, Repr::W)
    }

    /// Finished with a value that was only used: drop it if it was owned.
    fn done(&mut self, v: &Val) {
        if v.owned {
            self.line(&format!("{};", v.r.free(&v.c)));
            self.moved(&v.c);
        }
    }

    /// The value of an expression that is not counted: a number or a bool.
    fn expr(&mut self, e: &Expr) -> String {
        let v = self.val(e);
        debug_assert!(!v.owned, "a counted value used as a plain one");
        v.c
    }

    fn hidden(&mut self) -> String {
        self.hidden += 1;
        format!("h{}", self.hidden - 1)
    }

    /// The C that drops a local.
    fn free_of(&self, slot: usize) -> String {
        format!("{};", self.slots[slot].free(&format!("v{slot}")))
    }

    /// Gives a local, declared here, its first value: one this code owns,
    /// held as the local is. The block being written drops it.
    fn init(&mut self, slot: usize, c: &str) {
        self.line(&format!("v{slot} = {c};"));
        if self.owns[slot] {
            let free = self.free_of(slot);
            self.scopes.last_mut().unwrap().push(free);
        }
    }

    /// Drops the locals of the blocks from `from` outwards-in, as on leaving
    /// them, except the one whose drop is `keep`.
    fn free_scopes(&mut self, from: usize, keep: Option<&str>) {
        let frees: Vec<String> = self.scopes[from..].iter().flatten().rev().filter(|f| Some(f.as_str()) != keep).cloned().collect();
        for f in frees {
            self.line(&f);
        }
    }

    fn end_scope(&mut self) {
        let frees = self.scopes.pop().unwrap();
        for f in frees.iter().rev() {
            self.line(f);
        }
    }

    /// Evaluates, in the order written, the indexes and keys on the way to
    /// what an expression names. `place` then uses them.
    fn keys(&mut self, e: &Expr, out: &mut Vec<Val>) {
        match &unheld(e).kind {
            EK::Field(o, _, _) => self.keys(o, out),
            EK::Index(l, i) => {
                self.keys(l, out);
                let i = self.expr(i);
                out.push(plain(i));
            }
            EK::Call(_, args, _) => {
                self.keys(&args[0], out);
                let k = self.word(&args[1]);
                out.push(k);
            }
            _ => {}
        }
    }

    /// The address of the word that holds what an expression names, with
    /// every block on the way there made this code's alone (see the
    /// runtime). Nothing is evaluated here: `keys` did that, and this comes
    /// after everything else a statement evaluates, so that nothing can move
    /// what the address points into.
    fn place(&mut self, e: &Expr, keys: &mut std::vec::IntoIter<Val>) -> String {
        let at = match &unheld(e).kind {
            EK::Local(_, slot) if self.mutp[*slot] => return format!("(int64_t *)v{slot}"),
            EK::Local(_, slot) => return format!("&v{slot}"),
            EK::Context(_, id, _) => format!("(int64_t *)tr_ctx_slot(INT64_C({id}))"),
            // (A field of a struct held as its numbers.)
            EK::Field(o, _, idx) if self.numbers(o).is_some() => return format!("&v{}.f[{idx}]", self.numbers(o).unwrap()),
            // (A field of an item whose list holds the fields themselves.)
            EK::Field(o, _, idx) if wide_item(self.db, o).is_some() => {
                let (l, _, k) = wide_item(self.db, o).unwrap();
                let p = self.place(l, keys);
                let i = keys.next().unwrap();
                format!("&tr_wide_at(tr_own((int64_t){p}), {}, {k})[{idx}]", i.c)
            }
            EK::Field(o, _, idx) => {
                let p = self.place(o, keys);
                let own = self.own_at(o, &p);
                format!("&((int64_t *){own})[{idx}]")
            }
            EK::Index(l, _) => {
                let p = self.place(l, keys);
                let i = keys.next().unwrap();
                let own = self.own_at(l, &p);
                format!("(int64_t *)tr_list_slot({own}, {})", i.c)
            }
            EK::Call(_, args, _) => {
                let p = self.place(&args[0], keys);
                let k = keys.next().unwrap();
                let at = format!("(int64_t *)tr_map_slot(tr_own((int64_t){p}), {})", k.c);
                self.tmp += 1;
                let t = format!("p{}", self.tmp);
                self.line(&format!("int64_t *{t} = {at};"));
                self.done(&k);
                return t;
            }
            _ => unreachable!("the checker allows only places here"),
        };
        self.tmp += 1;
        let t = format!("p{}", self.tmp);
        self.line(&format!("int64_t *{t} = {at};"));
        t
    }

    /// `keys` and `place` together, for where nothing comes between them.
    fn place_now(&mut self, e: &Expr) -> String {
        let mut keys = Vec::new();
        self.keys(e, &mut keys);
        self.place(e, &mut keys.into_iter())
    }

    /// Sets a local that already has a value to one this code owns.
    fn set(&mut self, slot: usize, c: &str) {
        if self.mutp[slot] {
            if self.refs[slot] {
                let free = self.slots[slot].free(&format!("*(int64_t *)v{slot}"));
                self.line(&format!("{free};"));
            }
            self.line(&format!("*(int64_t *)v{slot} = {c};"));
            return;
        }
        if self.refs[slot] {
            let free = self.slots[slot].free(&format!("v{slot}"));
            self.line(&format!("{free};"));
        }
        self.line(&format!("v{slot} = {c};"));
    }

    /// Gives a local its first value from a word this code owns.
    fn init_word(&mut self, slot: usize, c: String, ty: &Ty) {
        let v = Val { c, r: self.wrepr(ty), owned: self.counted(ty) };
        if v.owned {
            self.live.push((v.c.clone(), v.r));
        }
        let c = self.own(v, ty, self.slots[slot]);
        self.init(slot, &c);
    }

    /// Leaves the function with `res` set: by `return`, or by `?`.
    fn exit(&mut self, keep: Option<&str>) {
        self.free_scopes(0, keep);
        self.leave(0);
        self.line("goto out;");
    }

    /// A block of words holding these values, in order from `first`.
    fn record(&mut self, parts: &[&Expr], first: usize, tag: Option<usize>) -> Val {
        let vals: Vec<String> = parts.iter().map(|x| self.held_word(x)).collect();
        let tys: Vec<&Ty> = parts.iter().map(|x| &x.ty).collect();
        let mask = self.mask(&tys, first);
        let raw = if first == 0 || tag.is_some() { "_raw" } else { "" };
        let t = self.temp(&format!("tr_alloc{raw}({}, {mask})", parts.len() + first));
        if let Some(tag) = tag {
            self.line(&format!("((int64_t *){t})[0] = {tag};"));
        }
        for (i, v) in vals.iter().enumerate() {
            self.line(&format!("((int64_t *){t})[{}] = {v};", i + first));
            self.moved(v);
        }
        self.fresh(t, Repr::W, true)
    }

    /// The key of a map lookup, as a word to read. One kept as its numbers
    /// (a tuple or struct of numbers alone) is not made into a block for
    /// this: the lookup only reads it, so it is laid out where the
    /// function's own variables are, under a header like a block's.
    fn key_word(&mut self, x: &Expr) -> (Val, Option<Val>) {
        let Repr::St(k, m) = self.repr(&x.ty) else { return (self.word(x), None) };
        let v = self.lent(x);
        self.tmp += 1;
        let n = self.tmp;
        let words: Vec<String> = (0..k).map(|i| format!("(int64_t){}.f[{i}]", v.c)).collect();
        self.line(&format!("struct {{ tr_head h; int64_t w[{k}]; }} sk{n} = {{ {{ 1, TR_REC, 0, {k}, {m} }}, {{ {} }} }};", words.join(", ")));
        let t = self.temp(&format!("(int64_t)sk{n}.w"));
        (Val { c: t, r: Repr::W, owned: false }, Some(v))
    }

    fn val(&mut self, e: &Expr) -> Val {
        if self.release {
            // (What is only looked inside is not taken; anything else read
            // from a variable may come to be held where it is taken to.)
            let inside: Vec<&Expr> = match &e.kind {
                EK::Index(l, _) => vec![&**l],
                EK::Field(o, _, _) => vec![&**o],
                EK::Call(_, args, Callee::Rt(i)) if PEEKERS.contains(&RT[*i].0) => args.iter().collect(),
                _ => Vec::new(),
            };
            let me = unheld(e) as *const Expr;
            let peeked = FACTS.with(|f| {
                let mut f = f.borrow_mut();
                f.peeks.extend(inside.iter().map(|x| unheld(x) as *const Expr));
                f.peeks.contains(&me)
            });
            if !peeked && !matches!(e.kind, EK::Flag(_)) {
                if let Some(p) = path_of(e) {
                    if self.counted(&e.ty) {
                        self.kill(p.0);
                    }
                }
            }
        }
        match &e.kind {
            EK::Int(n) => plain(format!("INT64_C({n})")),
            EK::Float(x) => plain(format!("(int64_t)UINT64_C({})", x.to_bits())),
            // A function as a value: one block that is never counted.
            EK::FnRef(_, id) => {
                self.lit += 1;
                let name = format!("fv{}{}_{}", self.id, self.suffix, self.lit);
                self.statics.push_str(&format!(
                    "static const struct {{ uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t w[2]; }} {name} = {{ UINT32_MAX, 1, 0, 2, 0, {{ 0, {id} }} }};\n"
                ));
                plain(format!("(int64_t){name}.w"))
            }
            EK::Char(c) => plain(c.to_string()),
            EK::Hex(n, _) => plain(format!("INT64_C({n})")),
            EK::Bool(b) => plain((*b as i64).to_string()),
            EK::Local(_, slot) if self.mutp[*slot] && !(self.shaky[*slot] && !self.refs[*slot] && self.slots[*slot] == Repr::W) => Val { c: format!("(*(int64_t *)v{slot})"), r: self.slots[*slot], owned: false },
            EK::Flag(inner) => self.val(inner),
            // A number in a variable that a call may change through a `mut`
            // parameter is read now: a later operand of the same expression
            // may be that call.
            EK::Local(_, slot) if self.shaky[*slot] && !self.refs[*slot] && self.slots[*slot] == Repr::W => {
                let read = if self.mutp[*slot] { format!("(*(int64_t *)v{slot})") } else { format!("v{slot}") };
                plain(self.temp(&read))
            }
            EK::Local(_, slot) => Val { c: format!("v{slot}"), r: self.slots[*slot], owned: false },
            // The text of a literal is never counted or freed.
            EK::Str(s, _) => {
                self.lit += 1;
                let name = format!("s{}{}_{}", self.id, self.suffix, self.lit);
                let bytes: String = s.bytes().map(|b| format!("\\{b:03o}")).collect();
                self.statics.push_str(&format!(
                    "static const struct {{ uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[{}]; }} {name} = {{ UINT32_MAX, 0, 0, 0, 0, {}, \"{bytes}\" }};\n",
                    s.len() + 1,
                    s.len()
                ));
                plain(format!("(int64_t)&{name}.len"))
            }
            EK::Variant(_, _, args, tag) => match self.repr(&e.ty) {
                // (An enum of numbers: the variant, then its fields.)
                r @ Repr::St(..) => {
                    let mut vals = vec![tag.to_string()];
                    for x in args {
                        let v = self.expr(x);
                        vals.push(self.temp(&v));
                    }
                    let t = self.temp_as(r, &format!("({}){{ {{ {} }} }}", r.c(), vals.join(", ")));
                    Val { c: t, r, owned: false }
                }
                // A variant with no field is one shared block.
                Repr::W if self.unbox && args.is_empty() && *tag < 64 => plain(format!("(int64_t)tr_unit[{tag}].w")),
                Repr::W => {
                    let parts: Vec<&Expr> = args.iter().collect();
                    self.record(&parts, 1, Some(*tag))
                }
                r @ Repr::ResEn { unit, refs } => {
                    let made = if *tag == 0 {
                        let v = self.val(&args[0]);
                        let v = self.own(v, &args[0].ty, Repr::En { unit, refs });
                        format!("(tr_res2){{ 0, {v} }}")
                    } else {
                        let v = self.held_word(&args[0]);
                        self.moved(&v);
                        format!("(tr_res2){{ {tag}, {{ 0, {v}, 0 }} }}")
                    };
                    let t = self.temp_as(r, &made);
                    self.fresh(t, r, true)
                }
                r => {
                    let v = match args.first() {
                        Some(x) => {
                            let v = self.held_word(x);
                            self.moved(&v);
                            v
                        }
                        None => "0".to_string(),
                    };
                    let made = if matches!(r, Repr::Res(_)) { format!("(tr_res){{ {tag}, {v} }}") } else { format!("(tr_en){{ {tag}, {v}, 0 }}") };
                    let t = self.temp_as(r, &made);
                    self.fresh(t, r, true)
                }
            },
            // (One that holds references: each is this code's own, handed
            // to the tuple, as with a struct below.)
            EK::Tuple(parts) if matches!(self.repr(&e.ty), Repr::St(_, m) if m != 0) => {
                let r = self.repr(&e.ty);
                let mut list = Vec::new();
                for x in parts {
                    list.push(if self.counted(&x.ty) {
                        self.held_word(x)
                    } else {
                        let v = self.word(x);
                        debug_assert!(!v.owned);
                        self.temp(&v.c)
                    });
                }
                for (x, c) in parts.iter().zip(&list) {
                    if self.counted(&x.ty) {
                        self.moved(c);
                    }
                }
                let t = self.temp_as(r, &format!("{{ {{ {} }} }}", list.join(", ")));
                self.fresh(t, r, true)
            }
            EK::Tuple(parts) if matches!(self.repr(&e.ty), Repr::St(..)) => {
                let r = self.repr(&e.ty);
                let mut vals = Vec::new();
                for x in parts {
                    let v = self.expr(x);
                    vals.push(self.temp(&v));
                }
                let t = self.temp_as(r, &format!("{{ {{ {} }} }}", vals.join(", ")));
                Val { c: t, r, owned: false }
            }
            EK::Tuple(parts) => {
                let parts: Vec<&Expr> = parts.iter().collect();
                self.record(&parts, 0, None)
            }
            // (One that holds references: each is this code's own, handed
            // to the struct.)
            EK::StructLit(_, fields) if matches!(self.repr(&e.ty), Repr::St(_, m) if m != 0) => {
                let r = self.repr(&e.ty);
                let Repr::St(k, _) = r else { unreachable!() };
                let mut list = vec!["0".to_string(); k as usize];
                for (_, x, idx) in fields {
                    list[*idx] = if self.counted(&x.ty) {
                        self.held_word(x)
                    } else {
                        let v = self.word(x);
                        debug_assert!(!v.owned);
                        self.temp(&v.c)
                    };
                }
                for (_, x, idx) in fields {
                    if self.counted(&x.ty) {
                        self.moved(&list[*idx]);
                    }
                }
                let t = self.temp_as(r, &format!("{{ {{ {} }} }}", list.join(", ")));
                self.fresh(t, r, true)
            }
            EK::StructLit(_, fields) if matches!(self.repr(&e.ty), Repr::St(..)) => {
                let r = self.repr(&e.ty);
                let mut vals: Vec<(usize, String)> = Vec::new();
                for (_, x, idx) in fields {
                    let v = self.expr(x);
                    vals.push((*idx, self.temp(&v)));
                }
                vals.sort();
                let list: Vec<&str> = vals.iter().map(|v| v.1.as_str()).collect();
                let t = self.temp_as(r, &format!("{{ {{ {} }} }}", list.join(", ")));
                Val { c: t, r, owned: false }
            }
            EK::StructLit(_, fields) => {
                let vals: Vec<(usize, String)> = fields.iter().map(|(_, x, idx)| (*idx, self.held_word(x))).collect();
                // (A field of a type parameter's type: known as the code runs.)
                let mut tys: Vec<&Ty> = vec![&Ty::Int; fields.len()];
                for (_, x, idx) in fields {
                    tys[*idx] = &x.ty;
                }
                let mask = self.mask(&tys, 0);
                let raw = if (0..fields.len()).all(|i| vals.iter().any(|v| v.0 == i)) { "_raw" } else { "" };
                let t = self.temp(&format!("tr_alloc{raw}({}, {mask})", fields.len()));
                for (idx, v) in &vals {
                    self.line(&format!("((int64_t *){t})[{idx}] = {v};"));
                    self.moved(v);
                }
                self.fresh(t, Repr::W, true)
            }
            EK::ListLit(items) if wide(self.db, &e.ty).is_some() => {
                let k = wide(self.db, &e.ty).unwrap();
                let m = refs(self.db, match &e.ty { Ty::List(item) => item, _ => unreachable!() });
                let t = self.temp(&format!("tr_wide_masked(tr_wide_new({}, {k}), {m})", items.len()));
                let made = self.fresh(t.clone(), Repr::W, true);
                for x in items {
                    let v = self.numbered(x);
                    self.line(&format!("*({} *)tr_wide_room({t}, {k}) = {v};", ST[k]));
                }
                made
            }
            EK::ListLit(items) => {
                let t = self.temp(&format!("tr_list_new({})", items.len()));
                let holds = self.holds(&e.ty);
                if holds != "0" {
                    self.line(&format!("tr_refs({t}, {holds});"));
                }
                let made = self.fresh(t.clone(), Repr::W, true);
                // A long list of plain numbers is a table the C compiler
                // is given as one: a statement for each item makes a
                // function that takes it seconds to compile.
                let number = |x: &Expr| match x.kind {
                    EK::Int(n) | EK::Hex(n, _) => Some(n),
                    _ => None,
                };
                if items.len() >= 16 && items.iter().all(|x| number(x).is_some()) {
                    let words: Vec<String> =
                        items.iter().map(|x| number(x).unwrap()).map(|n| if n == i64::MIN { "(-INT64_C(9223372036854775807) - 1)".to_string() } else { format!("INT64_C({n})") }).collect();
                    self.line("{");
                    self.ind += 1;
                    self.line(&format!("static const int64_t table[{}] = {{ {} }};", items.len(), words.join(", ")));
                    self.line(&format!("for (int64_t at = 0; at < {}; at++) tr_push_own({t}, table[at]);", items.len()));
                    self.ind -= 1;
                    self.line("}");
                    return made;
                }
                for x in items {
                    let v = self.held_word(x);
                    self.moved(&v);
                    self.line(&format!("tr_push_own({t}, {v});"));
                }
                made
            }
            EK::MapLit(entries) => {
                let text = match &e.ty {
                    // (A type parameter: counted or not is known as the code runs.)
                    Ty::Map(k, _) => match &**k {
                        Ty::Var(_, v) => format!("(v{v} != 0 ? 3 : 0)"),
                        k => key_kind(k).to_string(),
                    },
                    _ => "0".to_string(),
                };
                let t = self.temp(&format!("tr_map_new({text})"));
                let holds = self.holds(&e.ty);
                if holds != "0" && holds != "1" {
                    self.line(&format!("tr_refs({t}, {holds} & 2);"));
                }
                let made = self.fresh(t.clone(), Repr::W, true);
                for (k, v) in entries {
                    // Held: the value is evaluated after the key.
                    let key = self.word(k);
                    let key = self.hold(key, &k.ty);
                    let v = self.word(v);
                    self.line(&format!("tr_map_set({t}, {}, {});", key.c, v.c));
                    self.done(&v);
                    self.done(&key);
                }
                made
            }
            // A function written here: its code is beside this function's,
            // and its value is a block with a copy of each variable it names.
            EK::Lambda(l) => {
                let name = format!("tn_l{}{}_{}", self.id, self.suffix, l.index);
                let def = l.lifted();
                let mut g = Gen {
                    db: self.db,
                    release: self.release,
                    unbox: self.unbox,
                    id: self.id,
                    out: String::new(),
                    statics: String::new(),
                    callees: BTreeSet::new(),
                    tmp: 0,
                    lit: self.lit,
                    withs: 0, nested: 0,
                    loops: Vec::new(),
                    ind: 0,
                    tag: self.tag,
                    at: 0,
                    slots: Vec::new(),
                    shaky: Vec::new(),
                    refs: Vec::new(),
                    owns: Vec::new(),
                    mutp: Vec::new(),
                    fn_muts: Vec::new(),
                    ret: Repr::W,
                    live: Vec::new(),
                    hidden: 0,
                    scopes: Vec::new(),
                    loop_scopes: Vec::new(),
                    hoisted: Vec::new(),
                    fast: Vec::new(),
                    lam: Some(name.clone()),
                    lambdas: String::new(),
                    suffix: self.suffix.clone(),
                    own: None,
                    fixed: Vec::new(),
                };
                let mine = FACTS.with(|f| std::mem::take(&mut *f.borrow_mut()));
                g.function(&def);
                FACTS.with(|f| *f.borrow_mut() = Facts { sure: Vec::new(), pending: Vec::new(), peeks: Vec::new(), kills: { let mut k = mine.kills; k.extend(mine.sure.iter().map(|x| x.0 .0)); k.extend(mine.pending.iter().map(|x| x.0 .0)); k } });
                self.lit = g.lit;
                self.statics.push_str(&g.statics);
                self.callees.extend(g.callees);
                self.lambdas.push_str(&g.lambdas);
                self.lambdas.push_str(&g.out);
                let vals: Vec<String> = l.captures.iter().map(|c| self.held_word(&c.1)).collect();
                let h = handle(self.db);
                let mask = l.captures.iter().enumerate().filter(|(_, c)| is_ref(&c.1.ty, &h)).fold(0u64, |m, (i, _)| m | 1 << i);
                // (What a type parameter is, is known only as the code runs.)
                let mut mask = format!("INT64_C({mask})");
                for (i, c) in l.captures.iter().enumerate() {
                    if let Ty::Var(_, v) = &c.1.ty {
                        mask.push_str(&format!(" | ((int64_t)(v{v} != 0) << {i})"));
                    }
                }
                let t = self.temp(&format!("tr_closure(1, (int64_t)&{name}, {}, {mask})", vals.len()));
                for (i, v) in vals.iter().enumerate() {
                    self.line(&format!("((int64_t *){t})[{}] = {v};", i + 2));
                    self.moved(v);
                }
                self.fresh(t, Repr::W, true)
            }
            // `return` where a value was expected. What the expression
            // around it has in hand goes, as for an error met by `?`.
            EK::Jump(go_on) => {
                for (x, xr) in self.live.clone() {
                    self.line(&format!("{};", xr.free(&x)));
                }
                self.free_scopes(*self.loop_scopes.last().unwrap_or(&0), None);
                self.leave(*self.loops.last().unwrap_or(&0));
                self.line(if *go_on { "continue;" } else { "break;" });
                Val { c: "0".into(), r: Repr::W, owned: false }
            }
            EK::Leave(v) => {
                if let Some(v) = v {
                    let x = self.val(v);
                    let x = self.own(x, &v.ty, self.ret);
                    self.line(&format!("res = {x};"));
                }
                for (x, xr) in self.live.clone() {
                    self.line(&format!("{};", xr.free(&x)));
                }
                self.exit(None);
                Val { c: "0".into(), r: Repr::W, owned: false }
            }
            EK::IfElse(c, a, b) => {
                let r = self.repr(&e.ty);
                let c = self.expr(c);
                let t = self.temp_as(r, r.zero());
                self.line(&format!("if ({c}) {{"));
                self.ind += 1;
                self.branch(a, &e.ty, &t, r);
                self.ind -= 1;
                self.line("} else {");
                self.ind += 1;
                self.branch(b, &e.ty, &t, r);
                self.ind -= 1;
                self.line("}");
                let owned = self.tracked(r, &e.ty);
                self.fresh(t, r, owned)
            }
            // `expr?`: an error result is returned from the function as it is.
            EK::Try(inner) => {
                let from = self.repr(&inner.ty);
                let r = self.val(inner);
                let r = self.to(r, &inner.ty, from);
                // The error's message, and the test for there being one.
                let (failed, message) = match from {
                    Repr::W => (format!("((int64_t *){})[0]", r.c), String::new()),
                    Repr::Res(_) => (format!("{}.e", r.c), format!("{}.v", r.c)),
                    _ => (format!("{}.e", r.c), format!("{}.v.v", r.c)),
                };
                self.line(&format!("if ({failed}) {{"));
                self.ind += 1;
                // Everything else this expression has in hand goes; the
                // error itself is what the function returns.
                for (x, xr) in self.live.clone() {
                    if x != r.c {
                        self.line(&format!("{};", xr.free(&x)));
                    }
                }
                let error = if from == Repr::W {
                    let whole = if r.owned { r.c.clone() } else { format!("tr_retain({})", r.c) };
                    match self.ret {
                        Repr::W => whole,
                        to => to.unboxed(&whole),
                    }
                } else {
                    let message = if r.owned { message } else { format!("tr_retain({message})") };
                    match self.ret {
                        Repr::Res(_) => format!("(tr_res){{ {failed}, {message} }}"),
                        Repr::ResEn { .. } => format!("(tr_res2){{ {failed}, {{ 0, {message}, 0 }} }}"),
                        _ => format!("tr_res_box((tr_res){{ {failed}, {message} }}, 0)"),
                    }
                };
                self.line(&format!("res = {error};"));
                self.exit(None);
                self.ind -= 1;
                self.line("}");
                // The value takes over the result's reference, if it had one.
                match from {
                    Repr::W => {
                        let v = self.temp(&self.kept(&e.ty, &format!("((int64_t *){})[1]", r.c)));
                        let v = self.fresh(v, self.wrepr(&e.ty), self.counted(&e.ty));
                        self.done(&r);
                        v
                    }
                    Repr::ResEn { unit, refs } => {
                        self.moved(&r.c);
                        self.fresh(format!("{}.v", r.c), Repr::En { unit, refs }, r.owned)
                    }
                    _ => {
                        self.moved(&r.c);
                        let owned = r.owned && self.is_ref(&e.ty);
                        self.fresh(format!("{}.v", r.c), Repr::W, owned)
                    }
                }
            }
            // A constant list is made at its first use and kept.
            EK::Context(_, id, default) if *id & crate::check::CONST != 0 && matches!(default.kind, EK::ListLit(_)) => {
                // (One for the program: C lets a static be declared again
                // by each function that names it.)
                let name = format!("tc{}", *id & !crate::check::CONST);
                // (One for the whole program, in whichever part it is used.)
                let own = if self.release { "TR_OWN" } else { "static" };
                if !self.statics.contains(&format!("{own} int64_t {name};\n")) {
                    self.statics.push_str(&format!("{own} int64_t {name};\n"));
                }
                // (Two parallel tasks may both find it unmade: one's is kept.)
                let t = self.temp(&format!("__atomic_load_n(&{name}, __ATOMIC_ACQUIRE)"));
                self.line(&format!("if (!{t}) {{"));
                self.ind += 1;
                let v = self.val(default);
                self.moved(&v.c);
                self.line(&format!("{t} = tr_const_set(&{name}, tr_forever({}));", v.c));
                self.ind -= 1;
                self.line("}");
                plain(t)
            }
            EK::Context(_, id, default) if *id & crate::check::CONST != 0 => self.val(default),
            EK::Context(_, id, default) => {
                let d = self.word(default);
                let t = self.temp(&format!("tr_ctx_get(INT64_C({id}), {})", d.c));
                let owned = self.is_ref(&e.ty);
                if owned {
                    self.line(&format!("tr_retain({t});"));
                }
                let v = self.fresh(t, Repr::W, owned);
                self.done(&d);
                v
            }
            // `has(m, k)` where the key is kept as its numbers.
            EK::Call(_, args, Callee::Rt(i)) if RT[*i].0 == "map_has" && args.len() == 2 && matches!(self.repr(&args[1].ty), Repr::St(..)) => {
                let m = self.word(&args[0]);
                let (k, kept) = self.key_word(&args[1]);
                let t = self.temp(&format!("tr_map_has({}, {})", m.c, k.c));
                if let Some(v) = &kept {
                    self.done(v);
                }
                self.done(&m);
                plain(t)
            }
            EK::Call(_, args, Callee::Rt(i)) if RT[*i].0 == "map_get" && matches!(args[0].kind, EK::Local(..) | EK::Field(..) | EK::Index(..)) => {
                let m = self.word(&args[0]);
                let (k, kept) = self.key_word(&args[1]);
                if !m.owned {
                    let t = self.temp(&format!("tr_map_at({}, {})", m.c, k.c));
                    self.done(&k);
                    if let Some(v) = &kept {
                        self.done(v);
                    }
                    return Val { c: t, r: self.wrepr(&e.ty), owned: false };
                }
                let t = self.temp(&format!("tr_map_get({}, {})", m.c, k.c));
                let v = self.fresh(t, self.wrepr(&e.ty), self.counted(&e.ty));
                self.done(&k);
                if let Some(v) = &kept {
                    self.done(v);
                }
                self.done(&m);
                v
            }
            // `==` of two values kept as their numbers: the numbers compared,
            // as the runtime compares the blocks they would be.
            // `v == E.Name` where the variant holds nothing: equal exactly
            // when `v` is that variant, which its tag says.
            EK::Call(_, args, Callee::Rt(i)) if RT[*i].0 == "eq" && args.len() == 2 && args.iter().any(|a| matches!(&a.kind, EK::Variant(en, _, xs, _) if xs.is_empty() && en != "option" && en != "result")) => {
                let at = args.iter().position(|a| matches!(&a.kind, EK::Variant(en, _, xs, _) if xs.is_empty() && en != "option" && en != "result")).unwrap();
                let EK::Variant(_, _, _, idx) = &args[at].kind else { unreachable!() };
                let s = self.val(&args[1 - at]);
                let tag = match s.r {
                    Repr::W => format!("TR_TAG({})", s.c),
                    Repr::St(..) => format!("{}.f[0]", s.c),
                    _ => format!("{}.e", s.c),
                };
                let t = self.temp(&format!("{tag} == {idx}"));
                self.done(&s);
                plain(t)
            }
            EK::Call(_, args, Callee::Rt(i)) if matches!(RT[*i].0, "eq" | "eq_any") && matches!(self.repr(&args[0].ty), Repr::St(..)) && self.repr(&args[0].ty) == self.repr(&args[1].ty) => {
                let a = self.lent(&args[0]);
                let b = self.lent(&args[1]);
                let t = match a.r {
                    Repr::St(k, m) if m != 0 => self.temp(&format!("tr_wide_eq((int64_t){}.f, (int64_t){}.f, {k}, {m})", a.c, b.c)),
                    _ => self.temp(&format!("memcmp({}.f, {}.f, sizeof {}.f) == 0", a.c, b.c, a.c)),
                };
                self.done(&b);
                self.done(&a);
                plain(t)
            }
            // A struct written out and pushed onto a list that holds its
            // items' fields: each field goes straight to its place.
            EK::Call(_, args, Callee::Rt(i)) if RT[*i].0 == "push" && wide(self.db, &args[0].ty).is_some() => {
                let k = wide(self.db, &args[0].ty).unwrap();
                let mut keys = Vec::new();
                self.keys(&args[0], &mut keys);
                let v = self.numbered(&args[1]);
                let at = self.place(&args[0], &mut keys.into_iter());
                self.line(&format!("*({} *)tr_wide_room(tr_own((int64_t){at}), {k}) = {v};", ST[k]));
                plain("0".into())
            }
            // An item taken off the end of such a list: its numbers.
            EK::Call(_, args, Callee::Rt(i)) if RT[*i].0 == "pop" && wide(self.db, &args[0].ty).is_some() => {
                let k = wide(self.db, &args[0].ty).unwrap();
                let at = self.place_now(&args[0]);
                // (What the item held is now this code's.)
                let r = wide_repr(self.db, &args[0].ty);
                let t = self.temp_as(r, &format!("*({} *)tr_wide_last(tr_own((int64_t){at}), {k})", ST[k]));
                self.fresh(t, r, true)
            }
            // `sort_by` hands the runtime the address of the comparing function.
            EK::Call(_, args, Callee::Rt(i)) if RT[*i].0 == "sort_by" => {
                let at = self.place_now(&args[0]);
                let list = plain(format!("tr_own((int64_t){at})"));
                let EK::FnRef(_, id) = &args[1].kind else { unreachable!() };
                let before = if self.release {
                    format!("(int64_t)&{}", entry(self.db, self.unbox, *id))
                } else if *id == self.id {
                    format!("(int64_t)&tn_f{id}")
                } else {
                    self.callees.insert(*id);
                    format!("(int64_t)&c{id}")
                };
                let lent = context_root(&args[0]);
                if let Some(id) = lent {
                    self.line(&format!("tr_ctx_lend(INT64_C({id}));"));
                }
                let t = match wide(self.db, &args[0].ty) {
                    Some(k) => self.temp(&format!("tr_wide_sort_by({}, {before}, {k})", list.c)),
                    None => self.temp(&format!("tr_sort_by({}, {before})", list.c)),
                };
                if let Some(id) = lent {
                    self.line(&format!("tr_ctx_unlend(INT64_C({id}));"));
                }
                self.done(&list);
                plain(t)
            }
            EK::Call(_, args, callee) => {
                // What the function takes and gives: its own forms if this
                // build compiles it, and words otherwise.
                let inst = match callee {
                    Callee::Fn(id) if self.unbox && self.release => {
                        // (A function written for a function it was given
                        // names its own in-place functions after itself: one
                        // that hands such a function on to itself, as code
                        // that walks a tree does, would be written again for
                        // each, without end. Three deep, the function for
                        // any function serves.)
                        let given = if DEPTH.with(|d| d.get()) >= 3 { Vec::new() } else { self.given(*id, args) };
                        instance(self.db, *id, args, &e.ty, given)
                    }
                    _ => None,
                };
                let (takes, gives) = match callee {
                    Callee::Fn(_) if inst.is_some() => shape_of(self.db, true, &inst.as_ref().unwrap().1),
                    Callee::Fn(id) if self.unbox => shape(self.db, true, *id),
                    // (One this function was written for: in its own forms.)
                    Callee::Local(slot) if self.fixed.iter().any(|(s, g)| s == slot && matches!(g, Fixed::Named(..))) => {
                        let Some((_, Fixed::Named(_, id))) = self.fixed.iter().find(|(s, _)| s == slot) else { unreachable!() };
                        shape(self.db, true, *id)
                    }
                    _ => (vec![Repr::W; args.len()], Repr::W),
                };
                // Which `mut` parameters take the address of a struct's numbers.
                let flats: Vec<Option<usize>> = match callee {
                    Callee::Fn(_) if inst.is_some() => flat_of(self.db, true, &inst.as_ref().unwrap().1),
                    Callee::Fn(id) if self.unbox => flat_mut(self.db, true, *id),
                    Callee::Local(slot) if self.fixed.iter().any(|(s, g)| s == slot && matches!(g, Fixed::Named(..))) => {
                        let Some((_, Fixed::Named(_, id))) = self.fixed.iter().find(|(s, _)| s == slot) else { unreachable!() };
                        flat_mut(self.db, true, *id)
                    }
                    _ => Vec::new(),
                };
                // What it changes where it is: the first argument of some
                // built-ins, and a function's `mut` parameters.
                let changes: Vec<bool> = match callee {
                    Callee::Fn(id) => muts(self.db, *id),
                    Callee::Local(slot) => self.fn_muts[*slot].clone(),
                    Callee::Rt(i) if MUTATORS.contains(&RT[*i].0) => vec![true],
                    _ => Vec::new(),
                };
                let changed = |i: usize| changes.get(i).copied().unwrap_or(false);
                // Everything is evaluated in the order written. A value is
                // made this code's own if anything is to be changed, so that
                // the change does not show through it.
                let mut a: Vec<Val> = Vec::new();
                let mut ways: Vec<Vec<Val>> = Vec::new();
                for (i, (x, p)) in args.iter().zip(&takes).enumerate() {
                    ways.push(Vec::new());
                    if changed(i) {
                        self.keys(x, &mut ways[i]);
                        a.push(plain(String::new()));
                        continue;
                    }
                    let v = self.val(x);
                    let v = self.to(v, &x.ty, *p);
                    // (Read from a variable of this function, which nothing
                    // in a call can reach but through an argument it changes,
                    // it stays as it is for the length of the call: so when
                    // the call changes none, or only other variables. What
                    // two variables share is copied before it is changed.)
                    // (A `mut` parameter of this function is such another
                    // variable: what this function was lent stays as it is
                    // whatever is changed through that, or the caller
                    // would have had to hold it.)
                    let apart = |_g: &Self| {
                        let mine = crate::check::root_slot(x);
                        args.iter().enumerate().all(|(j, y)| !changed(j) || crate::check::root_slot(y).is_some_and(|r| Some(r) != mine))
                    };
                    let steady = self.rooted(x) && apart(self);
                    a.push(if changes.is_empty() || steady { v } else { self.hold(v, &x.ty) });
                }
                // Then the places, in order. A local held out of the heap
                // goes in as a block and comes back out of it.
                let mut back: Vec<(usize, String)> = Vec::new();
                let mut items_back: Vec<String> = Vec::new();
                for (i, x) in args.iter().enumerate() {
                    if !changed(i) {
                        continue;
                    }
                    let outside = match &x.kind {
                        EK::Local(_, slot) if !self.mutp[*slot] && self.slots[*slot] != Repr::W => Some(*slot),
                        _ => None,
                    };
                    if let Some(k) = flats.get(i).copied().flatten() {
                        let st = ST[k];
                        let at = match outside {
                            Some(slot) if matches!(self.slots[slot], Repr::St(..)) => format!("&v{slot}"),
                            // (An item of a list that holds its items'
                            // fields is copied out, and back afterwards.)
                            None if wide_item(self.db, x).is_some() => {
                                let (l, _, k) = wide_item(self.db, x).unwrap();
                                let mut keys = std::mem::take(&mut ways[i]).into_iter();
                                let p = self.place(l, &mut keys);
                                let ix = keys.next().unwrap();
                                let ix = self.temp(&ix.c);
                                // (What the item holds goes with the copy and
                                // comes back with it: nothing else can reach
                                // the item meanwhile, since an argument that
                                // is the list itself is held apart.)
                                let r = wide_repr(self.db, &l.ty);
                                let w = self.temp_as(r, &format!("*({st} *)tr_wide_at(tr_own((int64_t){p}), {ix}, {k})"));
                                items_back.push(format!("*({st} *)tr_wide_at(tr_own((int64_t){p}), {ix}, {k}) = {w};"));
                                format!("&{w}")
                            }
                            _ => {
                                let p = self.place(x, &mut std::mem::take(&mut ways[i]).into_iter());
                                format!("({st} *)tr_own((int64_t){p})")
                            }
                        };
                        // (The function may give it a new value, or a part of it.)
                        if let Some(p) = path_of(x) {
                            self.kill(p.0);
                        }
                        a[i] = plain(at);
                        continue;
                    }
                    let at = match outside {
                        // An item of a list that holds its items' fields
                        // goes in as a block and comes back out of it.
                        None if !matches!(callee, Callee::Rt(_)) && wide_item(self.db, x).is_some() => {
                            let (l, _, k) = wide_item(self.db, x).unwrap();
                            let mut keys = std::mem::take(&mut ways[i]).into_iter();
                            let p = self.place(l, &mut keys);
                            let ix = keys.next().unwrap();
                            let ix = self.temp(&ix.c);
                            let w = self.temp(&format!("tr_wide_get(tr_own((int64_t){p}), {ix}, {k})"));
                            items_back.push(format!("tr_wide_set(tr_own((int64_t){p}), {ix}, {w}, {k}); tr_drop({w});"));
                            format!("&{w}")
                        }
                        Some(slot) => {
                            let r = self.slots[slot];
                            // (Moved into the block, not shared with it: a
                            // change through the parameter then copies nothing.)
                            let w = self.temp(&r.boxed(&format!("v{slot}")));
                            self.line(&format!("v{slot} = ({}){{ 0 }};", r.c()));
                            back.push((slot, w.clone()));
                            format!("&{w}")
                        }
                        None => self.place(x, &mut std::mem::take(&mut ways[i]).into_iter()),
                    };
                    a[i] = plain(if matches!(callee, Callee::Rt(_)) {
                        self.own_at(x, &at)
                    } else {
                        // (The function may give it a new value, or a part of it.)
                        if let Some(p) = path_of(x) {
                            self.kill(p.0);
                        }
                        format!("(int64_t){at}")
                    });
                }
                // A context changed through a `mut` parameter is lent to the
                // call: not reachable by name until it returns.
                let lent: Vec<usize> = match callee {
                    Callee::Rt(_) => Vec::new(),
                    _ => args.iter().enumerate().filter(|(i, _)| changed(*i)).filter_map(|(_, x)| context_root(x)).collect(),
                };
                for id in &lent {
                    self.line(&format!("tr_ctx_lend(INT64_C({id}));"));
                }
                let codes: Vec<&str> = a.iter().map(|v| v.c.as_str()).collect();
                let call = match callee {
                    // (Few arguments: the usual shapes are called in line.)
                    // (One this function was written for: by name.)
                    Callee::Local(slot) if self.fixed.iter().any(|(s, _)| s == slot) => match &self.fixed.iter().find(|(s, _)| s == slot).unwrap().1 {
                        Fixed::Named(name, _) => format!("{name}({})", codes.join(", ")),
                        Fixed::Here(name, _, caps) => {
                            let mut list: Vec<String> = codes.iter().map(|c| c.to_string()).collect();
                            list.extend((0..*caps).map(|i| format!("((int64_t *)v{slot})[{}]", i + 2)));
                            format!("{name}({})", list.join(", "))
                        }
                    },
                    // (One held in a `mut` parameter is where the parameter points.)
                    Callee::Local(slot) if self.mutp[*slot] && (1..=3).contains(&a.len()) => format!("tr_call{}((*(int64_t *)v{slot}), {})", a.len(), codes.join(", ")),
                    Callee::Local(slot) if self.mutp[*slot] => {
                        let list = if a.is_empty() { "0".to_string() } else { codes.join(", ") };
                        format!("tr_call((*(int64_t *)v{slot}), (int64_t[]){{ {list} }}, {})", a.len())
                    }
                    Callee::Local(slot) if (1..=3).contains(&a.len()) => format!("tr_call{}(v{slot}, {})", a.len(), codes.join(", ")),
                    Callee::Local(slot) => {
                        let list = if a.is_empty() { "0".to_string() } else { codes.join(", ") };
                        format!("tr_call(v{slot}, (int64_t[]){{ {list} }}, {})", a.len())
                    }
                    Callee::Fn(id) if inst.is_some() => format!("tn_f{id}i{}({})", inst.as_ref().unwrap().0, codes.join(", ")),
                    Callee::Fn(id) if self.release || *id == self.id => format!("tn_f{id}({})", codes.join(", ")),
                    Callee::Fn(id) => {
                        self.callees.insert(*id);
                        format!("c{id}({})", codes.join(", "))
                    }
                    Callee::Rt(i) => {
                        // (The same on a list that holds its items' fields.)
                        let name = RT[*i].0;
                        let known = match name {
                            "push" | "pop" | "insert" | "remove_at" | "repeat" | "reverse" | "slice" | "reserve" => Some(name),
                            "list_get" => Some("get"),
                            "list_set" => Some("set"),
                            "list_new" => Some("new"),
                            "list_concat" => Some("concat"),
                            "list_index_of" => Some("index_of"),
                            "list_contains" => Some("contains"),
                            _ => None,
                        };
                        // (Of the list worked on, or the one made; not of an item.)
                        let k = match (known, name) {
                            (Some(_), "repeat" | "list_new") => wide(self.db, &e.ty),
                            (Some(_), _) => wide(self.db, &args[0].ty),
                            _ => args.iter().map(|a| &a.ty).chain(std::iter::once(&e.ty)).find_map(|t| wide(self.db, t)),
                        };
                        match (k, known) {
                            (Some(k), Some("new")) => format!("tr_wide_masked(tr_wide_new({}, {k}), {})", codes.join(", "), match &e.ty { Ty::List(item) => refs(self.db, item), _ => 0 }),
                            (Some(k), Some(n)) => format!("tr_wide_{n}({}, {k})", codes.join(", ")),
                            // (A map holds each of its values as a block.)
                            (Some(k), None) if name == "map_values" || name == "map_keys" => format!("tr_wide_masked(tr_widen(tr_{name}({}), {k}), {})", codes.join(", "), match &e.ty { Ty::List(item) => refs(self.db, item), _ => 0 }),
                            _ => format!("tr_{name}({})", codes.join(", ")),
                        }
                    }
                    Callee::Unresolved => unreachable!(),
                };
                let t = self.temp_as(gives, &call);
                for line in &items_back {
                    self.line(line);
                }
                for id in &lent {
                    self.line(&format!("tr_ctx_unlend(INT64_C({id}));"));
                }
                if self.marks() && !matches!(callee, Callee::Rt(_)) {
                    self.line(&format!("tr_at = INT64_C({});", self.at));
                }
                // A list or map the runtime made without knowing what it holds.
                if let Callee::Rt(i) = callee {
                    let holds = self.holds(&e.ty);
                    if holds != "0" && matches!(RT[*i].0, "list_new" | "repeat" | "slice" | "map_new") {
                        self.line(&format!("tr_refs({t}, {holds});"));
                    }
                }
                // A word is known here by this function's own types.
                let gives = if gives == Repr::W { self.wrepr(&e.ty) } else { gives };
                let owned = self.tracked(gives, &e.ty);
                let v = self.fresh(t, gives, owned);
                for x in &a {
                    self.done(x);
                }
                for (slot, w) in back {
                    let r = self.slots[slot];
                    self.set(slot, &r.unboxed(&w));
                }
                v
            }
            // What is read through one of this function's own locals is
            // lent by it: the local keeps the whole alive, and nothing can
            // change the local before this statement is done with the part
            // (the checker has marked any argument that a later one could
            // change under it, to be held). So no reference is taken.
            // A field of an item of a list that holds the fields themselves:
            // read where it is.
            EK::Field(o, _, idx) if wide_item(self.db, o).is_some() => {
                let (l, i, k) = wide_item(self.db, o).unwrap();
                if let Some((_, len, items, _)) = self.lifted(l) {
                    let within = self.inside(l, i).is_some();
                    let i = self.expr(i);
                    let i = self.temp(&i);
                    return plain(self.temp(&if within {
                        format!("{items}[{i} * {k} + {idx}]")
                    } else {
                        format!("((uint64_t){i} >= (uint64_t){len} ? (tr_range({i}, {len}), 0) : {items}[{i} * {k} + {idx}])")
                    }));
                }
                let l = self.word(l);
                let i = self.expr(i);
                let read = format!("tr_wide_at({}, {i}, {k})[{idx}]", l.c);
                // (Out of a list that is about to go: the field's own reference.)
                if l.owned && self.counted(&e.ty) {
                    let t = self.temp(&self.kept(&e.ty, &read));
                    let v = self.fresh(t, self.wrepr(&e.ty), true);
                    self.done(&l);
                    return v;
                }
                let t = self.temp(&read);
                self.done(&l);
                plain(t)
            }
            EK::Index(l, i) if wide(self.db, &l.ty).is_some() => {
                let k = wide(self.db, &l.ty).unwrap();
                if let Some((_, len, items, _)) = self.lifted(l) {
                    let within = self.inside(l, i).is_some();
                    let i = self.expr(i);
                    let i = self.temp(&i);
                    if !within {
                        self.line(&format!("if ((uint64_t){i} >= (uint64_t){len}) tr_range({i}, {len});"));
                    }
                    let r = wide_repr(self.db, &l.ty);
                    let t = self.temp_as(r, &format!("*({} *)({items} + {i} * {k})", ST[k]));
                    return Val { c: t, r, owned: false };
                }
                let r = wide_repr(self.db, &l.ty);
                let l = self.word(l);
                let i = self.expr(i);
                let read = format!("*({} *)tr_wide_at({}, {i}, {k})", ST[k], l.c);
                if l.owned && !matches!(r, Repr::St(_, 0)) {
                    let t = self.temp_as(r, &r.keep(&read));
                    let v = self.fresh(t, r, true);
                    self.done(&l);
                    return v;
                }
                let t = self.temp_as(r, &read);
                self.done(&l);
                Val { c: t, r, owned: false }
            }
            // A field of a struct held as its numbers.
            EK::Field(o, _, idx) if matches!(self.repr(&o.ty), Repr::St(..)) && !matches!(&unheld(o).kind, EK::Local(_, s) if self.slots[*s] == Repr::W) => {
                let v = self.val(o);
                match v.r {
                    Repr::St(..) if v.owned && self.counted(&e.ty) => {
                        let t = self.temp(&self.kept(&e.ty, &format!("{}.f[{idx}]", v.c)));
                        let part = self.fresh(t, self.wrepr(&e.ty), true);
                        self.done(&v);
                        part
                    }
                    Repr::St(..) => {
                        let t = self.temp(&format!("{}.f[{idx}]", v.c));
                        self.done(&v);
                        plain(t)
                    }
                    _ => {
                        let o = self.to(v, &o.ty, Repr::W);
                        // (Out of a block this code is about to let go
                        // of, the part is taken hold of first.)
                        if o.owned && self.counted(&e.ty) {
                            let t = self.temp(&self.kept(&e.ty, &format!("((int64_t *){})[{idx}]", o.c)));
                            let part = self.fresh(t, self.wrepr(&e.ty), true);
                            self.done(&o);
                            return part;
                        }
                        let t = self.temp(&format!("((int64_t *){})[{idx}]", o.c));
                        self.done(&o);
                        plain(t)
                    }
                }
            }
            EK::Field(o, _, idx) => {
                // (A variant's field, named by a `match mut`, may be in
                // the word itself.)
                let small = flat(self.db, &o.ty).is_some();
                let o = self.word(o);
                let read = if small { format!("TR_PART({}, {idx})", o.c) } else { format!("((int64_t *){})[{idx}]", o.c) };
                if !o.owned {
                    let t = self.temp(&read);
                    return Val { c: t, r: self.wrepr(&e.ty), owned: false };
                }
                let t = self.temp(&self.kept(&e.ty, &read));
                let v = self.fresh(t, self.wrepr(&e.ty), self.counted(&e.ty));
                self.done(&o);
                v
            }
            EK::Index(l, i) if self.lifted(l).is_some() => {
                let (_, len, items, _) = self.lifted(l).unwrap();
                let within = self.inside(l, i).is_some();
                let i = self.expr(i);
                if within {
                    let t = self.temp(&format!("{items}[{i}]"));
                    return Val { c: t, r: self.wrepr(&e.ty), owned: false };
                }
                let i = self.temp(&i);
                let t = self.temp(&format!("((uint64_t){i} >= (uint64_t){len} ? (tr_range({i}, {len}), 0) : {items}[{i}])"));
                Val { c: t, r: self.wrepr(&e.ty), owned: false }
            }
            EK::Index(l, i) => {
                let l = self.word(l);
                let i = self.expr(i);
                if !l.owned {
                    let t = self.temp(&format!("tr_list_at({}, {i})", l.c));
                    return Val { c: t, r: self.wrepr(&e.ty), owned: false };
                }
                let t = self.temp(&format!("tr_list_get({}, {i})", l.c));
                let v = self.fresh(t, self.wrepr(&e.ty), self.counted(&e.ty));
                self.done(&l);
                v
            }
            EK::Bin(op @ (Op::And | Op::Or), l, r) => {
                let l = self.expr(l);
                let t = self.temp(&l);
                self.line(&format!("if ({}{t}) {{", if *op == Op::And { "" } else { "!" }));
                self.ind += 1;
                let r = self.expr(r);
                self.line(&format!("{t} = {r};"));
                self.ind -= 1;
                self.line("}");
                plain(t)
            }
            EK::Bin(op, l, r) => {
                let a = self.expr(l);
                let b = self.expr(r);
                let wrap = |c: &str| format!("(int64_t)((uint64_t){a} {c} (uint64_t){b})");
                let v = match op {
                    Op::Add => wrap("+"),
                    Op::Sub => wrap("-"),
                    Op::Mul => wrap("*"),
                    Op::Div => format!("tr_div({a}, {b})"),
                    Op::Mod => format!("tr_mod({a}, {b})"),
                    Op::Eq => format!("{a} == {b}"),
                    Op::Ne => format!("{a} != {b}"),
                    Op::Lt => format!("{a} < {b}"),
                    Op::Le => format!("{a} <= {b}"),
                    Op::Gt => format!("{a} > {b}"),
                    Op::Ge => format!("{a} >= {b}"),
                    Op::And | Op::Or => unreachable!(),
                };
                plain(self.temp(&v))
            }
            EK::Match(st) => {
                let SK::Match { subject, arms, els, .. } = &st.kind else { unreachable!() };
                let r = self.repr(&e.ty);
                let t = self.temp_as(r, r.zero());
                self.matching(subject, arms, els.as_deref(), Some((&t, r)), false);
                let owned = self.tracked(r, &e.ty);
                self.fresh(t, r, owned)
            }
            EK::Neg(v) => {
                let v = self.expr(v);
                plain(self.temp(&format!("(int64_t)(0 - (uint64_t){v})")))
            }
            EK::Not(v) => {
                let v = self.expr(v);
                plain(self.temp(&format!("!{v}")))
            }
        }
    }

    fn block(&mut self, body: &[Stmt]) {
        self.scopes.push(Vec::new());
        self.ind += 1;
        self.stmts(body);
        self.end_scope();
        self.ind -= 1;
    }

    /// The statements of a block. A local declared here is dropped after
    /// the last statement that names it, not at the end of the block: what
    /// it held is then no longer held twice, and a change to the place it
    /// was read from does not copy.
    fn stmts(&mut self, body: &[Stmt]) {
        let mut early: Vec<Vec<usize>> = vec![Vec::new(); body.len()];
        if std::env::var("CAUDLE_NO_EARLY").is_err() {
            for (i, s) in body.iter().enumerate() {
                let slots: Vec<usize> = match &s.kind {
                    SK::Let { slot, .. } => vec![*slot],
                    SK::LetTuple { names, .. } => names.iter().map(|n| n.1).collect(),
                    _ => Vec::new(),
                };
                for slot in slots {
                    if !self.owns.get(slot).copied().unwrap_or(false) {
                        continue;
                    }
                    let last = (i + 1..body.len()).rev().find(|j| names_local(&body[*j], slot)).unwrap_or(i);
                    if last + 1 < body.len() {
                        early[last].push(slot);
                    }
                }
            }
        }
        for (j, s) in body.iter().enumerate() {
            self.stmt(s);
            for slot in &early[j] {
                let free = self.free_of(*slot);
                let scope = self.scopes.last_mut().unwrap();
                if let Some(k) = scope.iter().position(|f| *f == free) {
                    scope.remove(k);
                    self.line(&free);
                }
            }
        }
    }

    /// Before leaving by `return`, `break` or `continue`: gives back the old
    /// value of every context set by a `with` being left, down to `keep`.
    fn leave(&mut self, keep: usize) {
        for _ in keep..self.withs {
            self.line("tr_ctx_pop();");
        }
    }

    /// What an arm of a `match` does: its statements, or, for a `match`
    /// used as a value, its one expression, stored in `into`.
    fn arm(&mut self, body: &[Stmt], into: Option<(&str, Repr)>) {
        let Some((t, r)) = into else {
            self.stmts(body);
            return;
        };
        let Some((Stmt { kind: SK::Expr(v), .. }, before)) = body.split_last() else { unreachable!() };
        // What comes before the value: `let`s and calls. (The expression
        // around the `match` may have values in hand.)
        self.nested += 1;
        for st in before {
            self.stmt(st);
        }
        self.nested -= 1;
        let ty = v.ty.clone();
        self.branch(v, &ty, t, r);
    }

    /// One branch of an `if` or arm of a `match` used as a value: its value
    /// goes into `t`, unless it leaves instead.
    fn branch(&mut self, v: &Expr, ty: &Ty, t: &str, r: Repr) {
        let x = self.val(v);
        if crate::check::diverges(v) {
            self.done(&x);
            return;
        }
        let x = self.own(x, ty, r);
        self.line(&format!("{t} = {x};"));
    }

    fn matching(&mut self, subject: &Expr, arms: &[Arm], els: Option<&[Stmt]>, into: Option<(&str, Repr)>, mutable: bool) {
        self.line("{");
        self.ind += 1;
        let s = self.val(subject);
        // Each way on drops the subject once it has what it needs.
        self.moved(&s.c);
        let tag = self.temp(&match s.r {
            Repr::W => format!("TR_TAG({})", s.c),
            Repr::St(..) => format!("{}.f[0]", s.c),
            _ => format!("{}.e", s.c),
        });
        let mut first = true;
        for arm in arms {
            self.line(&format!("{}if ({tag} == {}) {{", if first { "" } else { "} else " }, arm.tag));
            first = false;
            self.scopes.push(Vec::new());
            self.ind += 1;
            for (i, (name, slot)) in arm.binds.iter().enumerate() {
                // (`match mut` names places: nothing to copy.)
                if name == "_" || mutable {
                    continue;
                }
                match s.r {
                    // A result of an enum holds that enum as it is.
                    Repr::ResEn { unit, refs } if arm.tag == 0 => {
                        let part = Val { c: format!("{}.v", s.c), r: Repr::En { unit, refs }, owned: false };
                        let part = self.own(part, &arm.tys[i], self.slots[*slot]);
                        self.init(*slot, &part);
                    }
                    r => {
                        let part = match r {
                            Repr::W => format!("TR_PART({}, {})", s.c, i + 1),
                            Repr::St(..) => format!("{}.f[{}]", s.c, i + 1),
                            Repr::ResEn { .. } => format!("{}.v.v", s.c),
                            _ => format!("{}.v", s.c),
                        };
                        let part = self.kept(&arm.tys[i], &part);
                        let part = self.temp(&part);
                        self.init_word(*slot, part, &arm.tys[i]);
                    }
                }
            }
            if s.owned {
                self.line(&format!("{};", s.r.free(&s.c)));
            }
            self.arm(&arm.body, into);
            self.end_scope();
            self.ind -= 1;
        }
        self.line(if first { "{" } else { "} else {" });
        if s.owned {
            self.line(&format!("  {};", s.r.free(&s.c)));
        }
        if let Some(body) = els {
            self.scopes.push(Vec::new());
            self.ind += 1;
            self.arm(body, into);
            self.end_scope();
            self.ind -= 1;
        }
        self.line("}");
        self.ind -= 1;
        self.line("}");
    }

    fn stmt(&mut self, s: &Stmt) {
        let is_loop = matches!(s.kind, SK::While(..) | SK::For { .. } | SK::ForEach { .. });
        if is_loop {
            self.loops.push(self.withs);
            self.loop_scopes.push(self.scopes.len());
        }
        SEQ.with(|q| q.set(q.get() + 1));
        let lifted = self.hoisted.len();
        if is_loop && self.release {
            self.lift(s);
        }
        // (See `Facts`. A loop starts knowing nothing: what its end does
        // comes before its start, the second time round.)
        let base = self.ind;
        match &s.kind {
            SK::Let { slot, .. } => self.kill(*slot),
            SK::LetTuple { names, .. } => names.iter().for_each(|n| self.kill(n.1)),
            SK::Match { subject, mutable: true, .. } => {
                if let Some(p) = path_of(subject) {
                    self.kill(p.0);
                }
            }
            _ => {}
        }
        let (k0, p0, before) = FACTS.with(|f| {
            let mut f = f.borrow_mut();
            let before = if is_loop { Some(std::mem::take(&mut f.sure)) } else { None };
            (f.kills.len(), f.pending.len(), before)
        });
        self.stmt_inner(s);
        if let SK::Assign(target, _) = &s.kind {
            // (A new value in a variable or a field may be held elsewhere too.)
            if let Some(p) = path_of(target) {
                if p.1.is_empty() || self.counted(&target.ty) {
                    self.kill(p.0);
                }
            }
        }
        if let SK::Match { subject, mutable: true, .. } = &s.kind {
            if let Some(p) = path_of(subject) {
                self.kill(p.0);
            }
        }
        FACTS.with(|f| {
            let mut f = f.borrow_mut();
            let killed: Vec<usize> = f.kills[k0.min(f.kills.len())..].to_vec();
            if let Some(mut before) = before {
                before.retain(|k| !killed.contains(&k.0 .0));
                f.sure = before;
            }
            f.sure.retain(|k| k.1 <= base);
            let from = p0.min(f.pending.len());
            let made: Vec<(Path, usize)> = f.pending.drain(from..).collect();
            for (path, ind) in made {
                if ind == base && !killed.contains(&path.0) && !f.sure.iter().any(|k| k.0 == path) {
                    f.sure.push((path, base));
                }
            }
        });
        self.hoisted.truncate(lifted);
        if !matches!(s.kind, SK::Assign(..)) {
            OWNED.with(|o| o.borrow_mut().take());
        }
        debug_assert!(self.nested > 0 || self.live.is_empty(), "a statement left a value neither handed on nor dropped");
        if is_loop {
            self.loops.pop();
            self.loop_scopes.pop();
        }
    }

    /// Before a loop: reads into C locals the length and items of each
    /// list the loop only indexes (see `Lifted`).
    fn lift(&mut self, s: &Stmt) {
        let mut uses = Uses::default();
        uses.stmt(Some(self), s, false);
        let mut found: Vec<(Path, u32, Expr)> = Vec::new();
        for (p, (_, writes, l, list)) in &uses.of {
            // (Only a list: text and maps are indexed too.)
            let (true, Some(l)) = (*list, l) else { continue };
            // (In a variable that is one word, or a struct held as its
            // words, one of which the list then is.)
            let held = self.slots[p.0] == Repr::W || (matches!(self.slots[p.0], Repr::St(_, m) if m != 0) && !self.mutp[p.0] && !p.1.is_empty());
            if uses.whole.contains(&p.0) || !held || self.hoisted.iter().any(|h| h.path.0 == p.0) {
                continue;
            }
            // (Read as a value, it or what holds it may be held elsewhere
            // by the time of a write.)
            if uses.read.iter().any(|q| q.0 == p.0 && p.1.starts_with(&q.1)) {
                continue;
            }
            // (One written to holds numbers, which need no counting.)
            let Ty::List(elem) = &l.ty else { continue };
            if *writes > 0 && !matches!(**elem, Ty::Int | Ty::Float | Ty::Bool) && wide(self.db, &l.ty).is_none() {
                continue;
            }
            found.push((p.clone(), *writes, l.clone()));
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        // (Two fields of one struct would each make the struct this code's
        // own, and move the other: so where one of several is written, the
        // struct is made this code's own first, once, and stays so, the
        // loop taking it nowhere.)
        let mut k = 0;
        while k < found.len() {
            let n = found[k..].iter().take_while(|f| f.0 .0 == found[k].0 .0).count();
            if n > 1 {
                let holder = match &found[k].2.kind {
                    EK::Field(o, _, _) if matches!(o.kind, EK::Local(..)) && found[k..k + n].iter().all(|f| f.0 .1.len() == 1) && std::env::var("CAUDLE_ONE_LIFT").is_err() => Some((**o).clone()),
                    _ => None,
                };
                match holder {
                    Some(o) => {
                        // (A struct held as its words is this code's own already.)
                        if found[k..k + n].iter().any(|f| f.1 > 0) && self.slots[found[k].0 .0] == Repr::W {
                            let at = self.place(&o, &mut Vec::new().into_iter());
                            self.line(&format!("tr_own((int64_t){at});"));
                        }
                    }
                    None => {
                        found.drain(k + 1..k + n);
                        k += 1;
                        continue;
                    }
                }
            }
            k += n;
        }
        for (path, _, l) in found {
            let now = self.word(&l);
            if now.owned || now.r != Repr::W {
                self.done(&now);
                continue;
            }
            self.tmp += 1;
            let k = self.tmp;
            let h = Lifted { path, list: format!("hl{k}"), len: format!("hn{k}"), items: format!("hd{k}"), own: format!("ho{k}"), whole: l.clone() };
            self.line(&format!("int64_t {} = {}; int64_t {} = ((tr_list *){})->len; int64_t *{} = ((tr_list *){})->d; int {} = 0;", h.list, now.c, h.len, h.list, h.items, h.list, h.own));
            self.line(&format!("(void){};", h.own));
            self.hoisted.push(h);
        }
    }

    /// For a counted loop whose body has no loop in it and never changes
    /// the counter: the lifted lists the body indexes by the counter
    /// itself. Where the whole range is inside all of them, which one test
    /// before the loop tells, no index in the loop need be tested. With
    /// each list: whether the body is certain to write to it the first time
    /// round, so that it can be made this code's own before the loop.
    fn quick(&self, slot: usize, body: &[Stmt]) -> Vec<(Path, bool)> {
        if !self.release || self.hoisted.is_empty() || self.shaky[slot] {
            return Vec::new();
        }
        let mut changed = vec![false; self.slots.len()];
        assigned(body, &mut changed);
        let (mut loops, early, apart) = (false, std::cell::Cell::new(false), std::cell::Cell::new(false));
        let mut by: Vec<Path> = Vec::new();
        let counter = |i: &Expr| matches!(&unheld(i).kind, EK::Local(_, at) if *at == slot);
        walk(
            body,
            &mut |e| match &e.kind {
                EK::Index(l, i) if counter(i) => by.extend(path_of(l)),
                EK::Try(_) | EK::Leave(_) | EK::Jump(_) => early.set(true),
                // (A function written in place is written once in C.)
                EK::Lambda(_) => apart.set(true),
                _ => {}
            },
            &mut |s| match &s.kind {
                SK::While(..) | SK::For { .. } | SK::ForEach { .. } => loops = true,
                SK::Break | SK::Continue | SK::Return(_) => early.set(true),
                _ => {}
            },
        );
        if changed[slot] || loops || apart.get() {
            return Vec::new();
        }
        // Nothing that can stop the loop comes before the first write: only
        // sums of numbers, variables, and items at the counter of the
        // lists the range is inside.
        fn calm(e: &Expr, at: &dyn Fn(&Expr) -> bool) -> bool {
            match &e.kind {
                EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Hex(..) | EK::Local(..) => true,
                EK::Bin(op, l, r) => !(matches!(op, Op::Div | Op::Mod) && l.ty == Ty::Int) && calm(l, at) && calm(r, at),
                EK::Neg(v) | EK::Not(v) => calm(v, at),
                EK::Index(..) => at(e),
                _ => false,
            }
        }
        let at = |e: &Expr| matches!(&e.kind, EK::Index(l, i) if counter(i) && path_of(l).is_some_and(|p| by.contains(&p)));
        let certain = |path: &Path| {
            for s in body {
                match &s.kind {
                    SK::Assign(to, v) if at(to) && calm(v, &at) => {
                        let EK::Index(l, _) = &to.kind else { unreachable!() };
                        if path_of(l).as_ref() == Some(path) {
                            return true;
                        }
                    }
                    SK::Let { init, .. } if calm(init, &at) => {}
                    SK::Assign(Expr { kind: EK::Local(..), .. }, v) if calm(v, &at) => {}
                    _ => return false,
                }
            }
            false
        };
        let mut out: Vec<(Path, bool)> = Vec::new();
        for h in &self.hoisted {
            if by.contains(&h.path) && !out.iter().any(|o| o.0 == h.path) {
                let first = !early.get() && certain(&h.path);
                out.push((h.path.clone(), first));
            }
        }
        out
    }

    /// Writes a counted loop: once, or (see `quick`) once for a range
    /// inside the lists it indexes and once for any other.
    fn count(&mut self, s: &Stmt, slot: usize, lo: &str, hi: &str, step: i64, body: &[Stmt], own_counter: bool) {
        let quick = if step == 1 { self.quick(slot, body) } else { Vec::new() };
        if quick.is_empty() {
            return self.count_once(s, slot, lo, hi, step, body, own_counter);
        }
        let mut inside = format!("{lo} >= 0");
        for (p, _) in &quick {
            let h = self.hoisted.iter().find(|h| h.path == *p).unwrap();
            inside.push_str(&format!(" && {hi} <= {}", h.len));
        }
        self.line(&format!("if ({inside}) {{"));
        self.ind += 1;
        for (p, first) in &quick {
            if *first {
                let h = self.hoisted.iter().find(|h| h.path == *p).unwrap();
                let (list, len, items, own, whole) = (h.list.clone(), h.len.clone(), h.items.clone(), h.own.clone(), h.whole.clone());
                // (What holds the list is made this code's own only then too.)
                self.line(&format!("if ({lo} < {hi} && !{own}) {{"));
                let at = self.place(&whole, &mut Vec::new().into_iter());
                self.line(&format!("{list} = tr_own((int64_t){at}); {len} = ((tr_list *){list})->len; {items} = ((tr_list *){list})->d; {own} = 1; }}"));
            }
        }
        self.fast.push((slot, quick));
        self.count_once(s, slot, lo, hi, step, body, own_counter);
        self.fast.pop();
        self.ind -= 1;
        self.line("} else {");
        self.ind += 1;
        self.count_once(s, slot, lo, hi, step, body, own_counter);
        self.ind -= 1;
        self.line("}");
    }

    fn count_once(&mut self, s: &Stmt, slot: usize, lo: &str, hi: &str, step: i64, body: &[Stmt], own_counter: bool) {
        if own_counter {
            // `for i in a..b`: the variable is the counter.
            self.line(&format!("for (v{slot} = {lo}; v{slot} < {hi}; v{slot}++) {{"));
            self.block(body);
            self.line("}");
            return;
        }
        if step == 1 {
            self.line(&format!("for (; {lo} < {hi}; {lo}++) {{"));
        } else {
            // (A last step past the end ends the loop: near the largest
            // int it would wrap round.)
            let (cmp, gap) = if step > 0 { ("<", format!("(uint64_t){hi} - (uint64_t){lo}")) } else { (">", format!("(uint64_t){lo} - (uint64_t){hi}")) };
            self.line(&format!("for (; {lo} {cmp} {hi}; {lo} = {gap} > UINT64_C({}) ? (int64_t)((uint64_t){lo} + (uint64_t)INT64_C({step})) : {hi}) {{", step.unsigned_abs()));
        }
        self.scopes.push(Vec::new());
        self.ind += 1;
        if self.marks() {
            self.line(&format!("tr_at = INT64_C({});", self.tag + s.line as i64));
        }
        self.line(&format!("v{slot} = {lo};"));
        self.stmts(body);
        self.end_scope();
        self.ind -= 1;
        self.line("}");
    }

    /// The arguments of a call that are functions known here (see `Fixed`):
    /// a named function, one written in place that copied in at most two
    /// variables, or a parameter that is itself such a function.
    fn given(&self, id: usize, args: &[Expr]) -> Given {
        let ItemKind::Fn(f) = &self.db.defs[&id].item.kind else { return Vec::new() };
        if f.params.len() != args.len() || self.lam.is_some() {
            return Vec::new();
        }
        let mut changed = vec![false; f.nlocals.max(f.params.len())];
        assigned(&f.body, &mut changed);
        let mut out = Vec::new();
        for (slot, (p, a)) in f.params.iter().zip(args).enumerate() {
            if p.mutable || !matches!(p.ty, Ty::Fn(..)) || changed[slot] {
                continue;
            }
            let fixed = match &unheld(a).kind {
                EK::FnRef(_, fid) => match &self.db.defs.get(fid).map(|d| &d.item.kind) {
                    Some(ItemKind::Fn(g)) if g.tparams.is_empty() => Some(Fixed::Named(format!("tn_f{fid}"), *fid)),
                    _ => None,
                },
                EK::Lambda(l) if l.captures.len() <= 2 => Some(Fixed::Here(format!("tn_l{}{}_{}", self.id, self.suffix, l.index), l.params.len(), l.captures.len())),
                EK::Local(_, s) => self.fixed.iter().find(|(k, _)| k == s).map(|(_, g)| g.clone()),
                _ => None,
            };
            if let Some(fixed) = fixed {
                out.push((slot, fixed));
            }
        }
        out
    }

    /// Whether an index into a lifted list is the counter of the loop being
    /// written for a range inside that list; and if so, whether the list is
    /// already this code's own.
    fn inside(&self, l: &Expr, i: &Expr) -> Option<bool> {
        let (slot, lists) = self.fast.last()?;
        if !matches!(&unheld(i).kind, EK::Local(_, at) if at == slot) {
            return None;
        }
        let p = path_of(l)?;
        lists.iter().find(|x| x.0 == p).map(|x| x.1)
    }

    /// The local a struct held as its numbers is in, if the expression is
    /// such a local.
    fn numbers(&self, o: &Expr) -> Option<usize> {
        match &unheld(o).kind {
            EK::Local(_, slot) if matches!(self.slots[*slot], Repr::St(..)) && !self.mutp[*slot] => Some(*slot),
            _ => None,
        }
    }

    /// A struct held as its words: C of type `tr_sN`, which this code
    /// owns and hands on now.
    fn numbered(&mut self, e: &Expr) -> String {
        // (In a function compiled once for all its types, a struct that
        // names a type parameter is a block, and its list still holds the
        // fields: the block's words go in.)
        let r = match (self.repr(&e.ty), nums(self.db, &e.ty)) {
            (Repr::W, Some(k)) => Repr::St(k as u8, refs(self.db, &e.ty)),
            (r, _) => r,
        };
        let v = self.val(e);
        self.own(v, &e.ty, r)
    }

    /// The same to read and no more: `done` with it afterwards.
    fn lent(&mut self, e: &Expr) -> Val {
        let r = self.repr(&e.ty);
        let v = self.val(e);
        self.to(v, &e.ty, r)
    }

    /// Where the fields of item `i` of a lifted list that holds them are,
    /// for a write: the list made this code's own and the index tested
    /// first, where the loop has not seen to both.
    fn wide_slot(&mut self, l: &Expr, i: &str, k: usize, within: Option<bool>) -> String {
        let (list, len, items, own) = self.lifted(l).unwrap();
        if within != Some(true) {
            let at = self.place(l, &mut Vec::new().into_iter());
            self.line(&format!("if (!{own}) {{ {list} = tr_own((int64_t){at}); {len} = ((tr_list *){list})->len; {items} = ((tr_list *){list})->d; {own} = 1; }}"));
        }
        if within.is_none() {
            self.line(&format!("if ((uint64_t){i} >= (uint64_t){len}) tr_range({i}, {len});"));
        }
        format!("({items} + {i} * {k})")
    }

    /// The lifted list an expression names, if it is one.
    fn lifted(&self, l: &Expr) -> Option<(String, String, String, String)> {
        if self.hoisted.is_empty() {
            return None;
        }
        let p = path_of(l)?;
        self.hoisted.iter().find(|h| h.path == p).map(|h| (h.list.clone(), h.len.clone(), h.items.clone(), h.own.clone()))
    }

    fn stmt_inner(&mut self, s: &Stmt) {
        if self.marks() {
            self.at = self.tag + s.line as i64;
            self.line(&format!("tr_at = INT64_C({});", self.at));
        }
        match &s.kind {
            // (One that is lent what it holds: see where `owns` is worked out.)
            SK::Let { init, slot, .. } if self.refs[*slot] && !self.owns[*slot] => {
                let v = self.val(init);
                let v = self.to(v, &init.ty, self.slots[*slot]);
                if v.owned {
                    self.moved(&v.c);
                    let free = self.free_of(*slot);
                    self.scopes.last_mut().unwrap().push(free);
                }
                self.line(&format!("v{slot} = {};", v.c));
            }
            SK::Let { init, slot, .. } => {
                let v = self.val(init);
                let v = self.own(v, &init.ty, self.slots[*slot]);
                self.init(*slot, &v);
            }
            SK::Assign(target, value) => match &target.kind {
                // `s = s + more` on a text adds to it where it is, when
                // nothing else holds it. (`more` may not name `s`: it is
                // worked out first here.)
                EK::Local(name, slot) if spine(value, *slot, name).is_some() => {
                    // (Every piece is worked out before any is added, so
                    // one that leaves by `?` leaves the text as it was.)
                    let pieces = spine(value, *slot, name).unwrap();
                    let vals: Vec<Val> = pieces.iter().map(|p| self.word(p)).collect();
                    let at = if self.mutp[*slot] { format!("*(int64_t *)v{slot}") } else { format!("v{slot}") };
                    for more in &vals {
                        self.line(&format!("{at} = tr_text_append({at}, {});", more.c));
                    }
                    for more in vals.iter().rev() {
                        self.done(more);
                    }
                }
                EK::Local(_, slot) => {
                    let v = self.val(value);
                    let v = self.own(v, &value.ty, self.slots[*slot]);
                    self.set(*slot, &v);
                }
                // Indexes and keys, then the value, then the way to where
                // it goes.
                EK::Index(l, i) if wide(self.db, &l.ty).is_some() && self.lifted(l).is_some() => {
                    let k = wide(self.db, &l.ty).unwrap();
                    let within = self.inside(l, i);
                    let i = self.expr(i);
                    let i = self.temp(&i);
                    let v = self.numbered(value);
                    let at = self.wide_slot(l, &i, k, within);
                    match wide_repr(self.db, &l.ty) {
                        Repr::St(_, 0) => self.line(&format!("*({} *){at} = {v};", ST[k])),
                        r => self.line(&format!("{{ {st} *q = ({st} *){at}; {st} old = *q; *q = {v}; {}; }}", r.free("old"), st = ST[k])),
                    }
                }
                EK::Index(l, i) if wide(self.db, &l.ty).is_some() => {
                    let k = wide(self.db, &l.ty).unwrap();
                    let mut keys = Vec::new();
                    self.keys(l, &mut keys);
                    let i = self.expr(i);
                    let v = self.numbered(value);
                    let at = self.place(l, &mut keys.into_iter());
                    match wide_repr(self.db, &l.ty) {
                        Repr::St(_, 0) => self.line(&format!("*({} *)tr_wide_at(tr_own((int64_t){at}), {i}, {k}) = {v};", ST[k])),
                        r => self.line(&format!("{{ {st} *q = ({st} *)tr_wide_at(tr_own((int64_t){at}), {i}, {k}); {st} old = *q; *q = {v}; {}; }}", r.free("old"), st = ST[k])),
                    }
                }
                EK::Index(l, i) if self.lifted(l).is_some() => {
                    let (list, len, items, own) = self.lifted(l).unwrap();
                    let within = self.inside(l, i);
                    let i = self.expr(i);
                    let i = self.temp(&i);
                    let v = self.word(value);
                    let at = self.place(l, &mut Vec::new().into_iter());
                    // (The first write makes the list this code's own, as
                    // every write otherwise would.)
                    if within != Some(true) {
                        self.line(&format!("if (!{own}) {{ {list} = tr_own((int64_t){at}); {len} = ((tr_list *){list})->len; {items} = ((tr_list *){list})->d; {own} = 1; }}"));
                    }
                    if within.is_none() {
                        self.line(&format!("if ((uint64_t){i} >= (uint64_t){len}) tr_range({i}, {len});"));
                    }
                    self.line(&format!("{items}[{i}] = {};", v.c));
                    self.done(&v);
                }
                EK::Index(l, i) => {
                    let mut keys = Vec::new();
                    self.keys(l, &mut keys);
                    let i = self.expr(i);
                    let v = self.word(value);
                    let v = self.hold(v, &value.ty);
                    let at = self.place(l, &mut keys.into_iter());
                    // (A list of numbers, in a built program: nothing to count.)
                    let plain = self.release && matches!(&l.ty, Ty::List(t) if matches!(**t, Ty::Int | Ty::Float | Ty::Bool));
                    let own = self.own_at(l, &at);
                    self.line(&format!("{}({own}, {i}, {});", if plain { "tr_list_put" } else { "tr_list_set" }, v.c));
                    self.done(&v);
                }
                EK::Context(..) => {
                    let v = self.held_word(value);
                    let at = self.place_now(target);
                    if self.is_ref(&value.ty) {
                        self.line(&format!("tr_drop(*{at});"));
                    }
                    self.line(&format!("*{at} = {v};"));
                    self.moved(&v);
                }
                // The statement before set another field of the same
                // thing, and nothing since could have given it a second
                // holder: it is still this code's alone, at the same address.
                EK::Field(o, _, idx) if wide_item(self.db, o).is_some_and(|(l, _, _)| self.lifted(l).is_some()) => {
                    let (l, i, k) = wide_item(self.db, o).unwrap();
                    let within = self.inside(l, i);
                    let i = self.expr(i);
                    let i = self.temp(&i);
                    if self.counted(&value.ty) {
                        let v = self.held_word(value);
                        let at = self.wide_slot(l, &i, k, within);
                        self.line(&format!("{{ int64_t *q = &{at}[{idx}]; int64_t old = *q; *q = {v}; {}; }}", self.wrepr(&value.ty).free("old")));
                        self.moved(&v);
                    } else {
                        let v = self.word(value);
                        let at = self.wide_slot(l, &i, k, within);
                        self.line(&format!("{at}[{idx}] = {};", v.c));
                        self.done(&v);
                    }
                }
                EK::Field(o, _, idx) if self.again(o, value).is_some() => {
                    let b = self.again(o, value).unwrap();
                    let v = self.held_word(value);
                    self.line(&format!("((int64_t *){b})[{idx}] = {v};"));
                    self.moved(&v);
                    OWNED.with(|w| *w.borrow_mut() = Some((SEQ.with(|q| q.get()), crate::print::short().expr(o, 0), b, self.out.len())));
                }
                EK::Field(o, _, idx) => {
                    let mut keys = Vec::new();
                    self.keys(o, &mut keys);
                    let v = self.held_word(value);
                    let mut keys = keys.into_iter();
                    let b = match wide_item(self.db, o) {
                        // (Where the struct's numbers are, in a variable.)
                        _ if self.numbers(o).is_some() => self.temp(&format!("(int64_t)v{}.f", self.numbers(o).unwrap())),
                        // (Where the item's fields are in its list.)
                        Some((l, _, k)) => {
                            let p = self.place(l, &mut keys);
                            let i = keys.next().unwrap();
                            self.temp(&format!("(int64_t)tr_wide_at(tr_own((int64_t){p}), {}, {k})", i.c))
                        }
                        None => {
                            let at = self.place(o, &mut keys);
                            let own = self.own_at(o, &at);
                            self.temp(&own)
                        }
                    };
                    // (Only where working the value out could not have changed
                    // what names the place: an index variable, say.)
                    if still(o) && quiet(value) {
                        OWNED.with(|w| *w.borrow_mut() = Some((SEQ.with(|q| q.get()), crate::print::short().expr(o, 0), b.clone(), self.out.len())));
                    }
                    if self.counted(&value.ty) {
                        let free = self.wrepr(&value.ty).free(&format!("((int64_t *){b})[{idx}]"));
                        self.line(&format!("{free};"));
                    }
                    self.line(&format!("((int64_t *){b})[{idx}] = {v};"));
                    self.moved(&v);
                }
                _ => unreachable!(),
            },
            SK::If(c, t, e) => {
                let c = self.expr(c);
                self.line(&format!("if ({c}) {{"));
                self.block(t);
                if !e.is_empty() {
                    self.line("} else {");
                    self.block(e);
                }
                self.line("}");
            }
            SK::While(c, body) => {
                self.line("for (;;) {");
                self.ind += 1;
                // The condition is on the `while` line, each time round.
                if self.marks() {
                    self.line(&format!("tr_at = INT64_C({});", self.tag + s.line as i64));
                }
                let c = self.expr(c);
                self.line(&format!("if (!{c}) break;"));
                self.ind -= 1;
                self.block(body);
                self.line("}");
            }
            SK::For { slot, lo, hi, body, .. } => {
                self.line("{");
                self.ind += 1;
                let lo = self.expr(lo);
                let lo = self.temp(&lo);
                let hi = self.expr(hi);
                let hi = self.temp(&hi);
                self.count(s, *slot, &lo, &hi, 1, body, true);
                self.ind -= 1;
                self.line("}");
            }
            SK::LetTuple { names, init, .. } if matches!(self.repr(&init.ty), Repr::St(..)) => {
                let v = self.val(init);
                let v = self.to(v, &init.ty, self.repr(&init.ty));
                let Ty::Tuple(ts) = &init.ty else { unreachable!() };
                for (i, (name, slot)) in names.iter().enumerate() {
                    if name != "_" {
                        let part = self.kept(&ts[i], &format!("{}.f[{i}]", v.c));
                        let part = self.temp(&part);
                        self.init_word(*slot, part, &ts[i]);
                    }
                }
                self.done(&v);
            }
            SK::LetTuple { names, init, .. } => {
                let v = self.word(init);
                let Ty::Tuple(ts) = &init.ty else { unreachable!() };
                for (i, (name, slot)) in names.iter().enumerate() {
                    if name != "_" {
                        let part = self.kept(&ts[i], &format!("((int64_t *){})[{i}]", v.c));
                        let part = self.temp(&part);
                        self.init_word(*slot, part, &ts[i]);
                    }
                }
                self.done(&v);
            }
            SK::Match { subject, arms, els, mutable } => self.matching(subject, arms, els.as_deref(), None, *mutable),
            // `for i in range(a, b)` with the library's `range`: the
            // numbers are counted, not made into a list first.
            SK::ForEach { slot, list: Expr { kind: EK::Call(name, args, _), .. }, body, .. } if counted(name, args).is_some() => {
                let step = counted(name, args).unwrap();
                self.line("{");
                self.ind += 1;
                let lo = self.expr(&args[0]);
                let lo = self.temp(&lo);
                let hi = self.expr(&args[1]);
                let hi = self.temp(&hi);
                self.count(s, *slot, &lo, &hi, step, body, false);
                self.ind -= 1;
                self.line("}");
            }
            // `for line in input()`: a line at a time, never the whole
            // input as a list.
            SK::ForEach { slot, list: Expr { kind: EK::Call(_, args, Callee::Rt(i)), .. }, body, .. } if RT[*i].0 == "input" && args.is_empty() => {
                self.line("while (tr_has_line()) {");
                self.scopes.push(Vec::new());
                self.ind += 1;
                if self.marks() {
                    self.line(&format!("tr_at = INT64_C({});", self.tag + s.line as i64));
                }
                let item = self.temp("tr_read_line()");
                if self.owns[*slot] {
                    self.init(*slot, &item);
                } else {
                    self.line(&format!("v{slot} = {item};"));
                    let free = self.free_of(*slot);
                    self.scopes.last_mut().unwrap().push(free);
                }
                self.stmts(body);
                self.end_scope();
                self.ind -= 1;
                self.line("}");
            }
            SK::ForEach { slot, list, body, .. } => {
                self.line("{");
                self.ind += 1;
                // The list is held in a hidden local, so that a `return`
                // from inside the loop drops it with the others.
                let l = self.val(list);
                let l = self.own(l, &list.ty, Repr::W);
                let h = self.hidden();
                self.line(&format!("{h} = {l};"));
                self.scopes.last_mut().unwrap().push(format!("tr_drop({h});"));
                let i = self.temp("0");
                self.line(&format!("for (; {i} < tr_list_len({h}); {i}++) {{"));
                self.scopes.push(Vec::new());
                self.ind += 1;
                if self.marks() {
                    self.line(&format!("tr_at = INT64_C({});", self.tag + s.line as i64));
                }
                let Ty::List(of) = &list.ty else { unreachable!() };
                match wide(self.db, &list.ty) {
                    Some(k) => {
                        let r = wide_repr(self.db, &list.ty);
                        let item = self.temp_as(r, &format!("*({} *)tr_wide_at({h}, {i}, {k})", ST[k]));
                        let c = if self.owns[*slot] || self.slots[*slot] != r { self.own(Val { c: item, r, owned: false }, of, self.slots[*slot]) } else { item };
                        self.init(*slot, &c);
                    }
                    // (Lent the item: see where `owns` is worked out.)
                    None if self.refs[*slot] && !self.owns[*slot] => {
                        let item = self.temp(&format!("tr_list_at({h}, {i})"));
                        let v = Val { c: item, r: self.wrepr(of), owned: false };
                        let v = self.to(v, of, self.slots[*slot]);
                        if v.owned {
                            self.moved(&v.c);
                            let free = self.free_of(*slot);
                            self.scopes.last_mut().unwrap().push(free);
                        }
                        self.line(&format!("v{slot} = {};", v.c));
                    }
                    None => {
                        let item = self.temp(&format!("tr_list_get({h}, {i})"));
                        self.init_word(*slot, item, of);
                    }
                }
                self.stmts(body);
                self.end_scope();
                self.ind -= 1;
                self.line("}");
                self.line(&format!("tr_drop({h});"));
                self.line(&format!("{h} = 0;"));
                self.ind -= 1;
                self.line("}");
            }
            // A local this function owns is handed back as it is, and is the
            // one local not dropped on the way out.
            SK::Return(Some(Expr { kind: EK::Local(_, slot), .. })) if self.owns[*slot] && self.slots[*slot] == self.ret => {
                self.line(&format!("res = v{slot};"));
                let keep = self.free_of(*slot);
                self.exit(Some(&keep));
            }
            SK::Return(Some(v)) => {
                let x = self.val(v);
                let x = self.own(x, &v.ty, self.ret);
                self.line(&format!("res = {x};"));
                self.exit(None);
            }
            SK::Return(None) => self.exit(None),
            SK::Break => {
                self.free_scopes(*self.loop_scopes.last().unwrap_or(&0), None);
                self.leave(*self.loops.last().unwrap_or(&0));
                self.line("break;");
            }
            SK::Continue => {
                self.free_scopes(*self.loop_scopes.last().unwrap_or(&0), None);
                self.leave(*self.loops.last().unwrap_or(&0));
                self.line("continue;");
            }
            // Tests are only ever interpreted.
            SK::Expect(_) | SK::Comment(_) => {}
            SK::With { id, value, body, .. } => {
                let v = self.val(value);
                let v = self.own(v, &value.ty, Repr::W);
                self.line(&format!("tr_ctx_push(INT64_C({id}), {v}, {});", self.is_ref(&value.ty) as i64));
                self.line("{");
                self.withs += 1;
                self.block(body);
                self.withs -= 1;
                self.line("}");
                self.line("tr_ctx_pop();");
            }
            SK::Expr(x) => {
                let v = self.val(x);
                self.done(&v);
            }
        }
    }

    fn function(&mut self, f: &FnDef) {
        FACTS.with(|k| *k.borrow_mut() = Facts::default());
        let n = f.params.len();
        let types = local_types(f);
        self.mutp = (0..types.len()).map(|i| f.params.get(i).map_or(false, |p| p.mutable)).collect();
        self.fn_muts = types
            .iter()
            .map(|t| match t {
                Some(Ty::Fn(ps, _)) => ps.iter().map(|p| matches!(p, Ty::Mut(_))).collect(),
                _ => Vec::new(),
            })
            .collect();
        let mut blocks = Vec::new();
        crate::check::opened(&f.body, &mut blocks);
        // The locals some call here may change through a `mut` parameter.
        let mut shaky = vec![false; types.len()];
        let db = self.db;
        crate::check::each_expr(&f.body, &mut |e| {
            let EK::Call(_, args, callee) = &e.kind else { return };
            let any = match callee {
                Callee::Fn(id) => match &db.defs[id].item.kind {
                    ItemKind::Fn(g) => g.params.iter().any(|p| p.mutable),
                    _ => false,
                },
                Callee::Rt(i) => MUTATORS.contains(&RT[*i].0),
                _ => true,
            };
            if any {
                for a in args {
                    if let Some(slot) = crate::check::root_slot(a) {
                        shaky[slot] = true;
                    }
                }
            }
        });
        self.shaky = shaky;
        let words = self.lam.is_some();
        // A `mut` parameter that arrives as the address of a struct's
        // numbers is copied to a variable here and written back on the way
        // out: within the function it is a variable like any other.
        let flats = if self.release && self.unbox && !words { flat_of(self.db, true, f) } else { Vec::new() };
        let flats: Vec<Option<usize>> = (0..n).map(|i| flats.get(i + (f.arity() - n)).copied().flatten()).collect();
        for (i, k) in flats.iter().enumerate() {
            if k.is_some() {
                self.mutp[i] = false;
            }
        }
        self.slots = types.iter().enumerate().map(|(i, t)| if self.mutp[i] || blocks.contains(&i) || (words && i < n) { t.map_or(Repr::W, |t| self.wrepr(t)) } else { t.map_or(Repr::W, |t| self.repr(t)) }).collect();
        self.refs = types.iter().zip(&self.slots).map(|(t, r)| t.map_or(false, |t| self.tracked(*r, t))).collect();
        self.ret = if words { self.wrepr(&f.ret) } else { self.repr(&f.ret) };
        let mut owns = vec![false; self.refs.len()];
        assigned(&f.body, &mut owns);
        let set = owns.clone();
        for (i, own) in owns.iter_mut().enumerate() {
            *own = self.refs[i] && !self.mutp[i] && (i >= n || *own) && !flats.get(i).is_some_and(|k| k.is_some());
        }
        // The variable of a loop over a list that holds its items' fields
        // is lent the item: nothing can change the variable, and the loop
        // holds the list, so nothing can change the item under it.
        let mut items = Vec::new();
        loop_items(&f.body, &mut items);
        for slot in &items {
            if std::env::var_os("CAUDLE_NO_LEND").is_none() || matches!(self.slots[*slot], Repr::St(_, m) if m != 0) {
                owns[*slot] = false;
            }
        }
        // So is a `let` whose value is read out of something that cannot
        // change and is held for this function all the while the `let` is
        // in reach: a parameter this function does not change, or the
        // variable of such a loop.
        // (A `let` is never changed either, so nothing is taken or given
        // up for what it holds.)
        let mut lets = Vec::new();
        let_inits(&f.body, &mut lets);
        let mut frozen = vec![false; owns.len()];
        for (i, still) in frozen.iter_mut().enumerate().take(n) {
            *still = !self.mutp[i] && !set[i] && flats[i].is_none();
        }
        // (Not a `let` that owns what it holds: it lets go after its last
        // use, which may come before the last use of what was read out of
        // it. So only what is itself lent, lends: a parameter, such a
        // loop's variable, and a `let` lent by one of those.)
        for slot in &items {
            frozen[*slot] = !owns[*slot] && self.refs[*slot];
        }
        loop {
            let mut more = false;
            for (slot, mutable, init) in &lets {
                let any = std::env::var_os("CAUDLE_NO_LEND").is_none() && self.refs[*slot];
                if !*mutable && owns[*slot] && (any || matches!(self.slots[*slot], Repr::St(_, m) if m != 0)) && lent_from(init, &frozen) && lets.iter().filter(|l| l.0 == *slot).count() == 1 {
                    owns[*slot] = false;
                    frozen[*slot] = true;
                    more = true;
                }
            }
            if !more {
                break;
            }
        }
        self.owns = owns;
        // The function's own block: it drops the parameters it owns.
        self.scopes = vec![(0..n).filter(|i| self.owns[*i]).map(|i| self.free_of(i)).collect()];
        self.ind += 1;
        self.stmts(&f.body);
        self.end_scope();
        self.ind -= 1;
        let body = std::mem::take(&mut self.out);
        let head = match &self.lam {
            Some(name) => format!("int64_t {name}({})", params(n, "v")),
            None if self.own.is_some() => self.own.clone().unwrap(),
            None if self.unbox => head(self.db, true, self.id),
            None => format!("int64_t tn_f{}({})", self.id, params(n, "v")),
        };
        // (`TR_FN`: its own to the one file a program is, or shared between
        // the parts a large one is compiled in.)
        self.line(&format!("{}{head} {{", if self.release { "TR_FN " } else if self.lam.is_some() { "static " } else { "" }));
        for i in n..f.nlocals {
            self.line(&format!("  {} v{i} = {};", self.slots[i].c(), self.slots[i].zero()));
        }
        for i in 0..self.hidden {
            self.line(&format!("  int64_t h{i} = 0;"));
        }
        self.line(&format!("  {} res = {};", self.ret.c(), self.ret.zero()));
        for (i, k) in flats.iter().enumerate() {
            let Some(k) = k else { continue };
            match self.slots[i] {
                Repr::St(..) => self.line(&format!("  {} v{i} = *m{i};", ST[*k])),
                _ => self.line(&format!("  int64_t v{i} = tr_wide_blockm(m{i}->f, {k}, {});", types[i].map_or(0, |t| refs(self.db, t)))),
            }
        }
        for i in 0..n {
            if self.owns[i] {
                let keep = self.slots[i].keep(&format!("v{i}"));
                self.line(&format!("  {keep};"));
            }
        }
        self.out.push_str(&body);
        self.line("out:");
        for (i, k) in flats.iter().enumerate() {
            let Some(k) = k else { continue };
            match self.slots[i] {
                Repr::St(..) => self.line(&format!("  *m{i} = v{i};")),
                _ => self.line(&format!("  *m{i} = {};", Repr::St(*k as u8, types[i].map_or(0, |t| refs(self.db, t))).unboxed(&format!("v{i}")))),
            }
        }
        self.line("  return res;");
        self.line("}");
    }
}

/// Whether an expression reads a part of a variable that cannot change.
fn lent_from(e: &Expr, frozen: &[bool]) -> bool {
    match &e.kind {
        EK::Local(_, slot) => frozen[*slot],
        EK::Field(o, _, _) => lent_from(o, frozen),
        EK::Index(l, _) => lent_from(l, frozen),
        _ => false,
    }
}

/// Each `let` and `var` of a body: its variable, whether it can be changed,
/// and what it starts as.
fn let_inits<'b>(body: &'b [Stmt], to: &mut Vec<(usize, bool, &'b Expr)>) {
    for s in body {
        match &s.kind {
            SK::Let { slot, mutable, init, .. } => to.push((*slot, *mutable, init)),
            SK::If(_, a, b) => {
                let_inits(a, to);
                let_inits(b, to);
            }
            SK::While(_, body) | SK::For { body, .. } | SK::ForEach { body, .. } | SK::With { body, .. } => let_inits(body, to),
            SK::Match { arms, els, .. } => {
                for arm in arms {
                    let_inits(&arm.body, to);
                }
                if let Some(body) = els {
                    let_inits(body, to);
                }
            }
            _ => {}
        }
    }
}

/// The variables of the `for x in list` loops of a body.
fn loop_items(body: &[Stmt], to: &mut Vec<usize>) {
    for s in body {
        match &s.kind {
            SK::If(_, a, b) => {
                loop_items(a, to);
                loop_items(b, to);
            }
            SK::ForEach { slot, body, .. } => {
                to.push(*slot);
                loop_items(body, to);
            }
            SK::While(_, body) | SK::For { body, .. } | SK::With { body, .. } => loop_items(body, to),
            SK::Match { arms, els, .. } => {
                for arm in arms {
                    loop_items(&arm.body, to);
                }
                if let Some(body) = els {
                    loop_items(body, to);
                }
            }
            _ => {}
        }
    }
}

fn arity(db: &Db, id: usize) -> usize {
    match &db.defs[&id].item.kind {
        ItemKind::Fn(f) => f.arity(),
        ItemKind::RustFn { params, .. } => params.len(),
        _ => unreachable!(),
    }
}

/// Calling a function value of one to three arguments: one written in
/// place that copied in nothing, or one or two values, is called straight
/// away; anything else goes through the runtime.
fn call_helpers(release: bool) -> String {
    let mut s = String::new();
    for n in 1..=3usize {
        let args: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
        let (ps, list) = (params(n, "a"), args.join(", "));
        let ty = |k: usize| vec!["int64_t"; k].join(", ");
        s.push_str(&format!("static inline int64_t tr_call{n}(int64_t fw, {ps}) {{\n  int64_t *b = (int64_t *)fw;\n"));
        s.push_str(&format!("  if (b[0] == 1) return ((int64_t (*)({}))b[1])({list});\n", ty(n)));
        s.push_str(&format!("  if (b[0] == 257) return ((int64_t (*)({}))b[1])({list}, b[2]);\n", ty(n + 1)));
        s.push_str(&format!("  if (b[0] == 513) return ((int64_t (*)({}))b[1])({list}, b[2], b[3]);\n", ty(n + 2)));
        if release {
            s.push_str(&format!("  if (b[0] == 0) return ((int64_t (*)({}))tr_fn_table[b[1]])({list});\n", ty(n)));
        }
        s.push_str(&format!("  return tr_call(fw, (int64_t[]){{ {list} }}, {n});\n}}\n"));
    }
    s
}

fn rt_protos() -> String {
    let mut s = String::new();
    for (name, n) in RT {
        s.push_str(&format!("extern int64_t tr_{name}({});\n", params(*n, "a")));
    }
    s
}

/// One resolved function as a self-contained C file for a development build.
pub fn dev_unit(db: &Db, id: usize) -> String {
    let d = &db.defs[&id];
    let ItemKind::Fn(f) = &d.item.kind else { unreachable!() };
    let tag = ((id as i64) << 24) - d.item.line as i64;
    let mut g = Gen { db, release: false, unbox: false, id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, nested: 0, loops: Vec::new(), ind: 0, tag, at: 0, slots: Vec::new(), shaky: Vec::new(), refs: Vec::new(), owns: Vec::new(), mutp: Vec::new(), fn_muts: Vec::new(), ret: Repr::W, live: Vec::new(), hidden: 0, scopes: Vec::new(), loop_scopes: Vec::new(), hoisted: Vec::new(), fast: Vec::new(), lam: None, lambdas: String::new(), suffix: String::new(), own: None, fixed: Vec::new() };
    g.function(f);
    let mut c = format!("// {}\n#include <stdint.h>\n", crate::print::stored().sig(&d.item));
    c.push_str("extern void **tr_slots;\nextern int64_t (*tr_host)(int64_t, int64_t *, int64_t);\nextern volatile int64_t tr_at;\n");
    // (Only a program that is all compiled code holds an enum's value in
    // its word: here each is a block.)
    c.push_str("#define TR_TAG(w) (((int64_t *)(w))[0])\n#define TR_PART(w, i) (((int64_t *)(w))[i])\n");
    c.push_str("extern int64_t tr_call(int64_t, int64_t *, int64_t);\nextern int64_t tr_push_own(int64_t, int64_t);\nextern int64_t tr_const_set(int64_t *, int64_t);\nextern int64_t tr_closure(int64_t, int64_t, int64_t, int64_t);\nextern int64_t tr_list_at(int64_t, int64_t);\nextern int64_t tr_map_at(int64_t, int64_t);\nextern int64_t tr_retain_if(int64_t, int64_t);\nextern int64_t tr_drop_if(int64_t, int64_t);\n");
    c.push_str(&rt_protos());
    c.push_str(&call_helpers(false));
    c.push_str(&g.statics);
    for callee in &g.callees {
        let n = arity(g.db, *callee);
        let names: Vec<String> = (0..n).map(|i| format!("a{i}")).collect();
        let types = if n == 0 { "void".to_string() } else { vec!["int64_t"; n].join(", ") };
        c.push_str(&format!(
            "static inline int64_t c{callee}({}) {{\n  void *f = tr_slots[{callee}];\n  if (__builtin_expect(f != 0, 1)) return ((int64_t (*)({types}))f)({});\n  int64_t av[{}] = {{ {} }};\n  return tr_host({callee}, av, {n});\n}}\n",
            params(n, "a"),
            names.join(", "),
            n.max(1),
            if n == 0 { "0".to_string() } else { names.join(", ") },
        ));
    }
    // (A function written inside this one may call it.)
    c.push_str(&format!("int64_t tn_f{id}({});\n", params(f.arity(), "v")));
    c.push_str(&g.lambdas);
    c.push_str(&g.out);
    c
}

/// The whole program as one C file. Every function must be resolved.
/// `only` limits the functions included (a browser build takes just what it
/// needs); `visible` makes the runtime's functions linkable from outside.
pub fn release_unit(db: &Db, main: Option<usize>, runtime: &str, rust: &[usize], only: Option<&BTreeSet<usize>>, visible: bool) -> String {
    // (Linked Rust code, and a page, are given blocks. CAUDLE_NARROW=1
    // gives every build blocks, to tell the two apart when measuring.)
    WIDE.with(|w| w.set(!visible && rust.is_empty() && std::env::var_os("CAUDLE_NARROW").is_none()));
    REFS.with(|r| r.set(std::env::var("CAUDLE_REFS").ok().and_then(|v| v.parse().ok()).unwrap_or(16)));
    TUPLES.with(|t| t.set(std::env::var("CAUDLE_TUPLES").map_or(true, |v| v != "0")));
    UNTYPED.with(|u| u.set(false));
    let mut c = release_unit_once(db, main, runtime, rust, only, visible);
    if UNTYPED.with(|u| u.get()) && WIDE.with(|w| w.get()) {
        WIDE.with(|w| w.set(false));
        c = release_unit_once(db, main, runtime, rust, only, visible);
    }
    WIDE.with(|w| w.set(false));
    c
}

fn release_unit_once(db: &Db, main: Option<usize>, runtime: &str, rust: &[usize], only: Option<&BTreeSet<usize>>, visible: bool) -> String {
    let profile = if MARKS.load(std::sync::atomic::Ordering::Relaxed) { "#define TR_PROFILE\n" } else { "" };
    // (A program built with CAUDLE_RC_CHECK set checks each use of a block
    // against its having been freed, when run with it set.)
    let profile = if std::env::var("CAUDLE_RC_CHECK").is_ok() { format!("#define TR_CHECKED\n{profile}") } else { profile.to_string() };
    let mut c = format!("#define TR_STATIC\n{profile}{}{runtime}\n", if rust.is_empty() && !visible { "" } else { "#define TR_EXTERN\n" });
    // A struct of N numbers held as the numbers, and one taken out of a
    // block this code owned.
    for k in 1..=16 {
        c.push_str(&format!("typedef struct {{ int64_t f[{k}]; }} tr_s{k};\nstatic inline tr_s{k} tr_s{k}_un(int64_t w) {{ tr_s{k} s; memcpy(&s, (void *)w, {k} * 8); tr_drop(w); return s; }}\n"));
        // (One that holds references: the copy takes its own, and gives up the block.)
        c.push_str(&format!("static inline tr_s{k} tr_s{k}_unr(int64_t w, uint64_t m) {{ tr_s{k} s; memcpy(&s, (void *)w, {k} * 8); tr_wide_keep(s.f, m); tr_drop(w); return s; }}\nstatic inline tr_s{k} tr_s{k}_keep(tr_s{k} s, uint64_t m) {{ tr_wide_keep(s.f, m); return s; }}\nstatic inline void tr_s{k}_free(tr_s{k} s, uint64_t m) {{ tr_wide_free(s.f, m); }}\n"));
    }
    for id in rust {
        c.push_str(&format!("extern int64_t tn_f{id}({});\n", params(arity(db, *id), "v")));
    }
    c.push_str(&call_helpers(true));
    c.push_str("#ifdef TR_PARTS\n#define TR_FN __attribute__((visibility(\"hidden\")))\n#else\n#define TR_FN static\n#endif\n");
    let ids: Vec<usize> = db.fn_ids().into_iter().filter(|id| only.map_or(true, |o| o.contains(id))).collect();
    // What a page calls is called with words, so a browser build keeps them.
    let unbox = !visible;
    for id in &ids {
        // (Under its own name in the program's symbols, for a profiler.)
        let label: String = db.defs[id].item.name.chars().map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' }).collect();
        let named = if visible { String::new() } else { format!(" __asm__(\"caudle_{label}_{id}\")") };
        c.push_str(&format!("\x01f{id}\x02 {}{named};\n", head(db, unbox, *id)));
    }
    // A function that takes or gives a value held out of the heap, as it is
    // called through a function value or by the runtime: with words. It is
    // lent its arguments, like any function, and owns what it returns.
    for id in &ids {
        let (ps, r) = shape(db, unbox, *id);
        let name = entry(db, unbox, *id);
        if name.starts_with("tn_w") {
            let mut w = format!("static int64_t {name}({}) {{\n", params(ps.len(), "a"));
            for (i, p) in ps.iter().enumerate() {
                if *p != Repr::W {
                    w.push_str(&format!("  {} b{i} = {};\n", p.c(), p.unboxed(&format!("tr_retain(a{i})"))));
                }
            }
            let flats = if unbox { flat_mut(db, unbox, *id) } else { Vec::new() };
            let args: Vec<String> = ps
                .iter()
                .enumerate()
                .map(|(i, p)| match flats.get(i).copied().flatten() {
                    // (The block's own words, once it is this caller's alone.)
                    Some(k) => format!("({} *)tr_own(a{i})", ST[k]),
                    None if *p == Repr::W => format!("a{i}"),
                    None => format!("b{i}"),
                })
                .collect();
            w.push_str(&format!("  {} r = tn_f{id}({});\n", r.c(), args.join(", ")));
            for (i, p) in ps.iter().enumerate() {
                if *p != Repr::W {
                    w.push_str(&format!("  {};\n", p.free(&format!("b{i}"))));
                }
            }
            w.push_str(&format!("  return {};\n}}\n", r.boxed("r")));
            c.push_str(&w);
        }
    }
    // The code of each function, with the scope it is filed under: a large
    // program is compiled in parts, a scope's functions together.
    let mut bodies: Vec<(String, String, String)> = Vec::new();
    let filed = |name: &str| -> String {
        let mut at = name.split("::");
        match (at.next(), at.next(), at.next()) {
            (Some("std"), Some(m), Some(_)) => format!("std::{m}"),
            (Some(a), Some(_), _) => a.to_string(),
            _ => String::new(),
        }
    };
    INSTS.with(|i| *i.borrow_mut() = unbox.then(Insts::default));
    for id in &ids {
        let ItemKind::Fn(f) = &db.defs[id].item.kind else { unreachable!() };
        let mut g = Gen { db, release: true, unbox, id: *id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, nested: 0, loops: Vec::new(), ind: 0, tag: ((*id as i64) << 24) - db.defs[id].item.line as i64, at: 0, slots: Vec::new(), shaky: Vec::new(), refs: Vec::new(), owns: Vec::new(), mutp: Vec::new(), fn_muts: Vec::new(), ret: Repr::W, live: Vec::new(), hidden: 0, scopes: Vec::new(), loop_scopes: Vec::new(), hoisted: Vec::new(), fast: Vec::new(), lam: None, lambdas: String::new(), suffix: String::new(), own: None, fixed: Vec::new() };
        g.function(f);
        c.push_str(&g.statics);
        bodies.push((filed(&db.defs[id].item.name), format!("f{id}"), format!("// {}\n{}{}", db.defs[id].item.name, g.lambdas, g.out)));
    }
    // Each function with type parameters, for each choice of types found.
    let mut heads = String::new();
    loop {
        let Some((k, id, def, fixed)) = INSTS.with(|i| {
            let mut i = i.borrow_mut();
            let insts = i.as_mut()?;
            let k = insts.todo.pop()?;
            DEPTH.with(|d| d.set(insts.depth[k]));
            Some((k, insts.defs[k].0, insts.defs[k].1.clone(), insts.defs[k].2.clone()))
        }) else {
            break;
        };
        // (One written for a function written in place is filed with the
        // function that wrote it, which is where that one's code is.)
        let writer = fixed.iter().find_map(|(_, g)| match g {
            Fixed::Here(name, ..) => name.strip_prefix("tn_l")?.split(|ch: char| !ch.is_ascii_digit()).next()?.parse::<usize>().ok(),
            Fixed::Named(..) => None,
        });
        let (ps, r) = shape_of(db, unbox, &def);
        let head = format!("{} tn_f{id}i{k}({})", r.c(), typed_params(&ps, &flat_of(db, unbox, &def)));
        // (Under its function's name in the program's symbols, with which
        // choice of types it is, for a profiler.)
        let label: String = db.defs[&id].item.name.chars().map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' }).collect();
        let named = if visible { String::new() } else { format!(" __asm__(\"caudle_{label}_{id}_for{k}\")") };
        heads.push_str(&format!("\x01f{id}i{k}\x02 {head}{named};\n"));
        let mut g = Gen { db, release: true, unbox, id, out: String::new(), statics: String::new(), callees: BTreeSet::new(), tmp: 0, lit: 0, withs: 0, nested: 0, loops: Vec::new(), ind: 0, tag: ((id as i64) << 24) - db.defs[&id].item.line as i64, at: 0, slots: Vec::new(), shaky: Vec::new(), refs: Vec::new(), owns: Vec::new(), mutp: Vec::new(), fn_muts: Vec::new(), ret: Repr::W, live: Vec::new(), hidden: 0, scopes: Vec::new(), loop_scopes: Vec::new(), hoisted: Vec::new(), fast: Vec::new(), lam: None, lambdas: String::new(), suffix: format!("i{k}"), own: Some(head), fixed };
        g.function(&def);
        c.push_str(&g.statics);
        let under = writer.and_then(|w| db.defs.get(&w)).map_or(&db.defs[&id].item.name, |d| &d.item.name);
        bodies.push((filed(under), format!("f{id}i{k}"), format!("// {} for types\n{}{}", db.defs[&id].item.name, g.lambdas, g.out)));
    }
    DEPTH.with(|d| d.set(0));
    if let Some(insts) = INSTS.with(|i| i.borrow_mut().take()) {
        heads.push_str(&insts.heads);
    }
    c.push_str(&heads);
    // A small function with no lambdas of its own is every part's own
    // copy, so that calls of it are still put in line across parts.
    let small_most = std::env::var("CAUDLE_SMALL_BYTES").ok().and_then(|v| v.parse().ok()).unwrap_or(SMALL_BYTES);
    let small: std::collections::HashSet<&str> = bodies.iter().filter(|b| b.2.len() <= small_most && b.2.matches("\nTR_FN ").count() == 1).map(|b| b.1.as_str()).collect();
    let mut marked = String::with_capacity(c.len());
    let mut rest = c.as_str();
    while let Some(at) = rest.find('\x01') {
        let end = at + rest[at..].find('\x02').unwrap();
        marked.push_str(&rest[..at]);
        marked.push_str(if small.contains(&rest[at + 1..end]) { "static" } else { "TR_FN" });
        rest = &rest[end + 1..];
    }
    marked.push_str(rest);
    let mut c = marked;
    // Scopes into parts of about the same size, the largest first; a
    // scope too large for one part, as runs of its functions.
    let total: usize = bodies.iter().filter(|b| !small.contains(b.1.as_str())).map(|b| b.2.len()).sum();
    // (CAUDLE_PART_BYTES: a small figure puts small programs in parts too, to test with.)
    let per = std::env::var("CAUDLE_PART_BYTES").ok().and_then(|v| v.parse().ok()).unwrap_or(PART_BYTES).max(1);
    let want = (total / per).clamp(1, MAX_PARTS);
    let fair = total / want + 1;
    let mut so_far: BTreeMap<&str, usize> = BTreeMap::new();
    let mut group_of: Vec<(&str, usize)> = Vec::new();
    let mut sizes: BTreeMap<(&str, usize), usize> = BTreeMap::new();
    for (scope, key, text) in &bodies {
        let run = so_far.entry(scope.as_str()).or_default();
        let group = (scope.as_str(), *run / fair);
        group_of.push(group);
        if !small.contains(key.as_str()) {
            *run += text.len();
            *sizes.entry(group).or_default() += text.len();
        }
    }
    let mut order: Vec<((&str, usize), usize)> = sizes.into_iter().collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let parts = want.min(order.len().max(1));
    let mut load = vec![0usize; parts];
    let mut part_of: BTreeMap<(&str, usize), usize> = BTreeMap::new();
    for (group, size) in &order {
        let k = (0..parts).min_by_key(|k| load[*k]).unwrap();
        load[k] += size;
        part_of.insert(*group, k);
    }
    for (_, key, text) in &bodies {
        if small.contains(key.as_str()) {
            c.push_str(&text.replacen("\nTR_FN ", "\nstatic ", 1));
        }
    }
    for ((_, key, text), group) in bodies.iter().zip(&group_of) {
        if !small.contains(key.as_str()) {
            c.push_str(&format!("#if !defined(TR_PARTS) || TR_PIECE == {}\n{text}#endif\n", part_of[group]));
        }
    }
    c.push_str("#if !defined(TR_PARTS) || TR_PIECE == 0\n");
    // Every function by id, for calls through a function value.
    let size = db.defs.keys().next_back().map_or(0, |m| m + 1);
    let callable: BTreeSet<usize> = ids.iter().chain(rust).copied().collect();
    let entries: Vec<String> =
        (0..size).map(|i| if callable.contains(&i) { format!("(void *){}", entry(db, unbox, i)) } else { "0".into() }).collect();
    c.push_str(&format!("void *tr_fn_table[] = {{ {} }};\n", entries.join(", ")));
    if let Some(main) = main {
        c.push_str(&format!("int main(int argc, char **argv) {{\n  tr_set_args(argc, argv);\n  tn_f{main}();\n  return 0;\n}}\n"));
    }
    c.push_str(&format!("#endif\n// parts {parts}\n"));
    c
}

/// A program is compiled in parts of about this much generated C, and at
/// most this many: each part is one run of the C compiler, all at once.
const PART_BYTES: usize = 70_000;
const MAX_PARTS: usize = 12;
const SMALL_BYTES: usize = 1500;
