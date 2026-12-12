//! Changes that are stated, not scripted.
//!
//! `add_param` gives functions a new parameter and makes every caller supply
//! it. A caller that has the value to hand (a parameter of a given struct
//! type with the right field, or a parameter of the same name and type)
//! passes it. A caller that does not gains the parameter itself, and so its
//! callers are visited in turn. The result is the text of every definition
//! that changes, to go through `put` like any other write: one check, one
//! commit, or nothing.

use crate::db::{locals_of, relative, Db};
use crate::print::{short, Pr};
use crate::syntax::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};

type R<T> = Result<T, String>;

pub struct Plan {
    /// The changed definitions, as `put` reads them.
    pub text: String,
    /// Functions that gain the parameter.
    pub gained: Vec<String>,
    /// Functions that pass the value from something they already have.
    pub sourced: Vec<(String, String)>,
    /// Functions that pass the default.
    pub defaulted: Vec<String>,
    pub calls: usize,
    /// Choices made that the user may want to look at.
    pub notes: Vec<String>,
}

fn expr(kind: EK) -> Expr {
    Expr { kind, ty: Ty::Unit, line: 0 }
}

/// Parses `NAME: TYPE`.
pub fn parse_param(text: &str) -> R<Param> {
    let bad = || format!("`{text}` is not a parameter; write it as `name: type`, for example 'mode: int'");
    let mut items = parse_items(&format!("fn x__({text}) {{\n}}\n")).map_err(|_| bad())?;
    match items.pop().map(|i| i.kind) {
        Some(ItemKind::Fn(mut f)) if f.params.len() == 1 => Ok(f.params.pop().unwrap()),
        _ => Err(bad()),
    }
}

/// Parses `NAME: TYPE` as a struct's field, whose name may be a reserved word.
pub fn parse_field(text: &str) -> R<Param> {
    let bad = || format!("`{text}` is not a field; write it as `name: type`, for example 'mode: int'");
    let mut items = parse_items(&format!("struct X__ {{ {text} }}\n")).map_err(|_| bad())?;
    match items.pop().map(|i| i.kind) {
        Some(ItemKind::Struct(mut s)) if s.len() == 1 => Ok(s.pop().unwrap()),
        _ => Err(bad()),
    }
}

fn parse_expr(text: &str) -> R<Expr> {
    let bad = || format!("`{text}` is not an expression");
    let mut items = parse_items(&format!("fn x__() {{\n  let y__ = {text}\n}}\n")).map_err(|_| bad())?;
    let Some(ItemKind::Fn(mut f)) = items.pop().map(|i| i.kind) else { return Err(bad()) };
    match f.body.pop().map(|s| s.kind) {
        Some(SK::Let { init, .. }) if f.body.is_empty() => Ok(init),
        _ => Err(bad()),
    }
}

/// Calls `f` on every expression in a body, outermost first.
pub fn each_expr(body: &mut [Stmt], f: &mut dyn FnMut(&mut Expr)) {
    fn walk(e: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
        f(e);
        match &mut e.kind {
            EK::Call(_, args, _) | EK::ListLit(args) | EK::Tuple(args) | EK::Variant(_, _, args, _) => args.iter_mut().for_each(|a| walk(a, f)),
            EK::Field(o, _, _) | EK::Neg(o) | EK::Not(o) | EK::Try(o) => walk(o, f),
            EK::Jump(_) => {}
            EK::Leave(o) => {
                if let Some(o) = o {
                    walk(o, f)
                }
            }
            EK::Lambda(l) => walk(&mut l.body, f),
            EK::Index(a, b) | EK::Bin(_, a, b) => {
                walk(a, f);
                walk(b, f);
            }
            EK::IfElse(a, b, c) => {
                walk(a, f);
                walk(b, f);
                walk(c, f);
            }
            EK::Match(s) => each_expr(std::slice::from_mut(&mut **s), f),
            EK::StructLit(_, fields) => fields.iter_mut().for_each(|x| walk(&mut x.1, f)),
            EK::MapLit(entries) => entries.iter_mut().for_each(|(k, v)| {
                walk(k, f);
                walk(v, f);
            }),
            EK::Int(_) | EK::Hex(..) | EK::Bool(_) | EK::Char(_) | EK::Str(..) | EK::Local(..) | EK::FnRef(..) | EK::Float(_) | EK::Context(..) | EK::Flag(_) => {}
        }
    }
    for s in body {
        match &mut s.kind {
            SK::Let { init, .. } | SK::LetTuple { init, .. } => walk(init, f),
            SK::Assign(t, v) => {
                walk(t, f);
                walk(v, f);
            }
            SK::If(c, t, e) => {
                walk(c, f);
                each_expr(t, f);
                each_expr(e, f);
            }
            SK::While(c, b) => {
                walk(c, f);
                each_expr(b, f);
            }
            SK::For { lo, hi, body, .. } => {
                walk(lo, f);
                walk(hi, f);
                each_expr(body, f);
            }
            SK::ForEach { list, body, .. } => {
                walk(list, f);
                each_expr(body, f);
            }
            SK::Match { subject, arms, els, .. } => {
                walk(subject, f);
                arms.iter_mut().for_each(|a| each_expr(&mut a.body, f));
                if let Some(b) = els {
                    each_expr(b, f);
                }
            }
            SK::Expect(c) => walk(c, f),
            SK::With { value, body, .. } => {
                walk(value, f);
                each_expr(body, f);
            }
            SK::Return(Some(v)) | SK::Expr(v) => walk(v, f),
            SK::Return(None) | SK::Break | SK::Continue | SK::Comment(_) => {}
        }
    }
}

/// The names an expression uses: variables, definitions, functions called.
fn names_in(e: &Expr) -> Vec<String> {
    let mut body = vec![Stmt { kind: SK::Expr(e.clone()), line: 0 }];
    let mut out = Vec::new();
    each_expr(&mut body, &mut |e| match &e.kind {
        EK::Local(n, _) | EK::FnRef(n, _) | EK::Call(n, _, _) | EK::Context(n, _, _) => out.push(n.clone()),
        _ => {}
    });
    out
}

/// A definition of the given short name that a function uses: a context it
/// reads, a function it calls or passes on. A new variable of that name
/// would take its place there.
fn uses_definition_named(db: &Db, item: &Item, short: &str) -> Option<String> {
    let mut item = item.clone();
    let locals = locals_of(&item);
    let (ItemKind::Fn(f) | ItemKind::Test(f)) = &mut item.kind else { return None };
    let mut found = None;
    each_expr(&mut f.body, &mut |e| {
        let n = match &e.kind {
            EK::Local(n, _) | EK::FnRef(n, _) | EK::Call(n, _, _) | EK::Context(n, _, _) => n,
            _ => return,
        };
        if leaf(n) == short && db.names.contains_key(n.as_str()) && !locals.iter().any(|l| l == n) {
            found = Some(n.clone());
        }
    });
    // `with name = ...` sets a context without reading it.
    fn withs(body: &[Stmt], short: &str, found: &mut Option<String>) {
        for s in body {
            match &s.kind {
                SK::With { name, body, .. } => {
                    if leaf(name) == short {
                        *found = Some(name.clone());
                    }
                    withs(body, short, found);
                }
                SK::If(_, a, b) => {
                    withs(a, short, found);
                    withs(b, short, found);
                }
                SK::While(_, b) | SK::For { body: b, .. } | SK::ForEach { body: b, .. } => withs(b, short, found),
                SK::Match { arms, els, .. } => {
                    arms.iter().for_each(|a| withs(&a.body, short, found));
                    if let Some(b) = els {
                        withs(b, short, found);
                    }
                }
                _ => {}
            }
        }
    }
    withs(&f.body, short, &mut found);
    found
}

/// A variable of the function that the default expression would be taken
/// to mean, were it written there.
fn captured(item: &Item, default: &Expr) -> Option<String> {
    let locals = locals_of(item);
    names_in(default).into_iter().find(|n| locals.iter().any(|l| l == n))
}

/// How one function supplies the value to the calls it makes.
enum Supply {
    /// It has (or gains) a parameter of this name.
    Param,
    /// `param.field` of a struct it is given.
    Field(String, String),
    Default,
}

pub fn add_param(db: &mut Db, param: &Param, targets: &[String], from: Option<&str>, default: Option<&str>) -> R<Plan> {
    check_path(&param.name, false).ok().filter(|_| !param.name.contains("::")).ok_or(format!("`{}` is not a valid parameter name", param.name))?;
    let default_expr = default.map(parse_expr).transpose()?;
    // `--from Order.rounding`: a function given an `Order` passes its `rounding`.
    let from = match from {
        Some(text) => {
            let bad = || format!("`{text}`: write --from as TYPE.field, for example Order.rounding");
            let (ty, field) = text.rsplit_once('.').ok_or_else(bad)?;
            let d = db.get(ty)?;
            let ItemKind::Struct(fields) = &d.item.kind else { return Err(format!("`{ty}` is not a struct")) };
            let f = fields.iter().find(|f| f.name == field).ok_or(format!("struct `{ty}` has no field `{field}`"))?;
            if f.ty != param.ty {
                return Err(format!("`{text}` is {} but the new parameter is {}", short().ty(&f.ty), short().ty(&param.ty)));
            }
            Some((ty.to_string(), field.to_string()))
        }
        None => None,
    };
    let mut gain: BTreeSet<String> = BTreeSet::new();
    for t in targets {
        let d = db.get(t)?;
        match &d.item.kind {
            ItemKind::Fn(f) => {
                if f.params.iter().any(|p| p.name == param.name) {
                    return Err(format!("`{t}` already has a parameter called `{}`", param.name));
                }
            }
            ItemKind::RustFn { .. } => return Err(format!("`{t}` is a `rust fn`; change its Rust body and signature by hand, then use this command on its callers")),
            _ => return Err(format!("`{t}` is not a function")),
        }
        gain.insert(t.clone());
    }
    let mut supply: BTreeMap<String, Supply> = BTreeMap::new();
    let mut todo: Vec<String> = gain.iter().cloned().collect();
    let mut problems = Vec::new();
    while let Some(t) = todo.pop() {
        let mut users = db.dependents(&t);
        // (A function that calls itself passes the new argument on in that call too.)
        if let Some(own) = db.names.get(&t).filter(|own| !users.contains(own)) {
            users.push(*own);
        }
        db.load(&users)?;
        for id in users {
            let item = &db.defs[&id].item;
            let g = item.name.clone();
            let (ItemKind::Fn(f) | ItemKind::Test(f)) = &item.kind else { continue };
            let is_test = matches!(item.kind, ItemKind::Test(_));
            let locals = locals_of(item);
            if locals.iter().any(|l| *l == t) {
                continue; // a variable of that name hides the function here
            }
            // Does it call `t`, or use it as a value?
            let (mut calls, mut as_value) = (false, false);
            let mut body = f.body.clone();
            each_expr(&mut body, &mut |e| match &e.kind {
                EK::Call(n, _, _) if *n == t => calls = true,
                EK::Local(n, _) | EK::FnRef(n, _) if *n == t => as_value = true,
                _ => {}
            });
            if as_value {
                problems.push(format!("`{g}` uses `{t}` as a value (passes it to something); its type would change"));
            }
            if !calls || supply.contains_key(&g) {
                continue;
            }
            let how = if gain.contains(&g) {
                Supply::Param
            } else if let Some(p) = f.params.iter().find(|p| p.name == param.name) {
                if p.ty != param.ty {
                    problems.push(format!("`{g}` already has a parameter `{}` of another type; choose another name", param.name));
                }
                Supply::Param
            } else if let Some(p) = from.as_ref().and_then(|(ty, _)| f.params.iter().find(|p| matches!(&p.ty, Ty::Struct(n) | Ty::Of(n, _) if n == ty))) {
                Supply::Field(p.name.clone(), from.as_ref().unwrap().1.clone())
            } else if g == "main" || is_test {
                let what = if is_test { format!("test `{g}`") } else { "`main`".to_string() };
                match &default_expr {
                    None => problems.push(format!("{what} calls `{t}` and has nothing to pass; give --default EXPR for what it should pass")),
                    Some(d) => {
                        if let Some(v) = captured(item, d) {
                            problems.push(format!("{what} has a variable called `{v}`, so the default written there would mean the variable; give a default that does not use that name"));
                        }
                    }
                }
                Supply::Default
            } else {
                if locals.iter().any(|l| *l == param.name) {
                    problems.push(format!("`{g}` has a variable called `{}`; choose another name", param.name));
                }
                gain.insert(g.clone());
                todo.push(g.clone());
                Supply::Param
            };
            // What is passed is named in the function's own scope; a
            // parameter of a `|...|` with that name would be passed instead.
            let passed = match &how {
                Supply::Param => Some(param.name.clone()),
                Supply::Field(p, _) => Some(p.clone()),
                Supply::Default => None,
            };
            let mut inner: Vec<String> = Vec::new();
            let mut probe = f.body.clone();
            each_expr(&mut probe, &mut |e| {
                if let EK::Lambda(l) = &e.kind {
                    inner.extend(l.params.iter().map(|p| p.0.clone()));
                }
            });
            if let Some(p) = passed.filter(|p| inner.contains(p)) {
                problems.push(format!("`{g}` has a `|...|` with a parameter called `{p}`, which would be passed there instead of `{g}`'s own; rename that parameter first"));
            }
            supply.insert(g, how);
        }
    }
    // A default that calls a function gaining the parameter would need the
    // parameter itself.
    if let Some(d) = &default_expr {
        if let Some(n) = names_in(d).into_iter().find(|n| gain.contains(n)) {
            problems.push(format!("the default calls `{n}`, which is gaining the parameter; give a default that does not"));
        }
    }
    // A parameter hides a context or function of the same name. If a
    // function gaining it uses one, its meaning would change unasked.
    let gaining: Vec<usize> = gain.iter().map(|g| db.names[g]).collect();
    db.load(&gaining)?;
    for g in &gain {
        let item = &db.defs[&db.names[g]].item;
        // (A built-in of that name it calls would become a call of the parameter.)
        if let (ItemKind::Fn(f) | ItemKind::Test(f), true) = (&item.kind, crate::check::is_builtin(&param.name)) {
            let mut body = f.body.clone();
            let mut calls = false;
            each_expr(&mut body, &mut |e| {
                if let EK::Call(n, _, _) = &e.kind {
                    let bare = n.trim_start_matches('@');
                    if !n.starts_with('@') || true {
                        calls |= crate::print::short_name(bare).unwrap_or(bare) == param.name && !db.names.contains_key(n.as_str());
                    }
                }
            });
            if calls {
                problems.push(format!("`{g}` calls the built-in `{0}`, which a parameter called `{0}` would hide there; choose another name", param.name));
            }
        }
        if let Some(hidden) = uses_definition_named(db, item, &param.name) {
            problems.push(format!("`{g}` uses the definition `{hidden}`, which a parameter called `{}` would hide there; choose another name", param.name));
        }
    }
    // Note where `--from` had more than one candidate.
    let mut notes = Vec::new();
    if let Some((ty, _)) = &from {
        for g in supply.keys() {
            if let (ItemKind::Fn(f), Some(Supply::Field(p, _))) = (&db.defs[&db.names[g]].item.kind, supply.get(g)) {
                let n = f.params.iter().filter(|q| matches!(&q.ty, Ty::Struct(n) | Ty::Of(n, _) if n == ty)).count();
                if n > 1 {
                    notes.push(format!("`{g}` has {n} parameters of type `{ty}`; the first, `{p}`, was used"));
                }
            }
        }
    }
    if !problems.is_empty() {
        problems.sort();
        problems.dedup();
        let more = if problems.len() > 20 { format!("\n... and {} more", problems.len() - 20) } else { String::new() };
        problems.truncate(20);
        return Err(format!("{}{more}\nnothing was changed", problems.join("\n")));
    }
    // Rewrite: the parameter on every function that gains it, and the value
    // on every call to one of those.
    let all: HashSet<String> = db.names.keys().cloned().collect();
    let mut changed: BTreeSet<String> = gain.clone();
    changed.extend(supply.keys().cloned());
    let ids: Vec<usize> = changed.iter().map(|n| db.names[n]).collect();
    db.load(&ids)?;
    // For each function that gains the parameter: how many of its
    // parameters are requirements, and how many it has as written.
    let shape: std::collections::HashMap<String, (usize, usize)> = gain
        .iter()
        .filter_map(|n| match &db.defs[&db.names[n]].item.kind {
            ItemKind::Fn(f) => Some((n.clone(), (f.needs, f.declared().count()))),
            _ => None,
        })
        .collect();
    let mut text = String::new();
    let mut calls = 0;
    for name in &changed {
        let mut item = db.defs[&db.names[name]].item.clone();
        let locals = locals_of(&item);
        let (ItemKind::Fn(f) | ItemKind::Test(f)) = &mut item.kind else { unreachable!() };
        if let Some(how) = supply.get(name) {
            let value = match how {
                Supply::Param => expr(EK::Local(param.name.clone(), 0)),
                Supply::Field(p, field) => expr(EK::Field(Box::new(expr(EK::Local(p.clone(), 0))), field.clone(), 0)),
                Supply::Default => default_expr.clone().unwrap(),
            };
            each_expr(&mut f.body, &mut |e| {
                if let EK::Call(n, args, _) = &mut e.kind {
                    if gain.contains(n.as_str()) && !locals.iter().any(|l| l == n) {
                        // (Before what the function requires with `where`,
                        // when the call has those written.)
                        let (needs, total) = shape.get(n.as_str()).copied().unwrap_or((0, 0));
                        let at = if needs > 0 && args.len() == total { args.len() - needs } else { args.len() };
                        args.insert(at, value.clone());
                        calls += 1;
                    }
                }
            });
        }
        if gain.contains(name) {
            let at = f.params.len() - f.needs.min(f.params.len());
            f.params.insert(at, param.clone());
        }
        let item = relative(&all, &item);
        let scope = scope_of(&item.name).to_string();
        let user = |n: &str| db.lookup(&scope, n).is_some_and(|f| f != "std::unique");
        text.push_str(&Pr { user: &user, ..short() }.item(&item));
        text.push('\n');
    }
    let mut sourced = Vec::new();
    let mut defaulted = Vec::new();
    for (g, how) in &supply {
        match how {
            Supply::Field(p, field) => sourced.push((g.clone(), format!("{p}.{field}"))),
            Supply::Default => defaulted.push(g.clone()),
            Supply::Param => {
                if !gain.contains(g) {
                    sourced.push((g.clone(), param.name.clone()));
                }
            }
        }
    }
    Ok(Plan { text, gained: gain.into_iter().collect(), sourced, defaulted, calls, notes })
}

/// Gives a struct a new last field and puts `name: default` in every place
/// one is made. Returns the text to `put`, how many definitions make one,
/// and how many literals were changed.
pub fn add_field(db: &mut Db, target: &str, field: &Param, default: Option<&str>) -> R<(String, usize, usize)> {
    let mut default_expr = default.map(parse_expr).transpose()?;
    // (A default's names are read from the top level, so `::name` there is `name`.)
    if let Some(d) = &mut default_expr {
        crate::db::rename_expr(d, &|n| n.strip_prefix("::").map(str::to_string), true);
    }
    if let Some(d) = &default_expr {
        let mut holder = vec![Stmt { kind: SK::Expr(d.clone()), line: 0 }];
        let mut makes_one = false;
        each_expr(&mut holder, &mut |e| {
            if matches!(&e.kind, EK::StructLit(n, _) if leaf(n) == leaf(target)) {
                makes_one = true;
            }
        });
        if makes_one {
            return Err(format!("the default makes a `{target}`, which would itself need the new field; give a default that does not\nnothing was changed"));
        }
    }
    let id = db.get(target)?.id;
    db.load(&[id])?;
    let mut item = db.defs[&id].item.clone();
    let ItemKind::Struct(fields) = &mut item.kind else { return Err(format!("`{target}` is not a struct")) };
    if fields.iter().any(|f| f.name == field.name) {
        return Err(format!("struct `{target}` already has a field `{}`", field.name));
    }
    fields.push(field.clone());
    let all: HashSet<String> = db.names.keys().cloned().collect();
    let users = db.dependents(target);
    db.load(&users)?;
    let db = &*db;
    let show = |item: &Item| {
        let item = relative(&all, item);
        let scope = scope_of(&item.name).to_string();
        let user = |n: &str| db.lookup(&scope, n).is_some_and(|f| f != "std::unique");
        Pr { user: &user, ..short() }.item(&item)
    };
    let mut text = show(&item) + "\n";
    let (mut makers, mut literals) = (0, 0);
    for u in users {
        let mut item = db.defs[&u].item.clone();
        let (ItemKind::Fn(f) | ItemKind::Test(f)) = &mut item.kind else { continue };
        let mut here = 0;
        let hidden = default_expr.as_ref().and_then(|d| captured(&db.defs[&u].item, d));
        each_expr(&mut f.body, &mut |e| {
            if let EK::StructLit(n, fields) = &mut e.kind {
                if n == target {
                    here += 1;
                    if let Some(d) = &default_expr {
                        fields.push((field.name.clone(), d.clone(), 0));
                    }
                }
            }
        });
        if here > 0 {
            if let Some(v) = hidden {
                return Err(format!(
                    "`{}` makes a `{target}` and has a variable called `{v}`, so the default written there would mean the variable; give a default that does not use that name\nnothing was changed",
                    db.defs[&u].item.name
                ));
            }
            makers += 1;
            literals += here;
            text.push_str(&show(&item));
            text.push('\n');
        }
    }
    if literals > 0 && default_expr.is_none() {
        return Err(format!(
            "`{target}` is made in {literals} place(s); give --default EXPR for the value `{}` should have there\nnothing was changed",
            field.name
        ));
    }
    Ok((text, makers, literals))
}

/// Whether working a value out can do more than give the value: a call may
/// do anything, an index or a division may stop the program, `?` and
/// `return` may leave the function. (A function written in place does
/// nothing until it is called.)
fn acts(e: &Expr) -> bool {
    // (Making a function does nothing; nor does wrapping a value.)
    match &e.kind {
        EK::Lambda(_) => return false,
        EK::Call(n, args, _) if matches!(n.trim_start_matches('@'), "ok" | "some" | "err") => return args.iter().any(acts),
        _ => {}
    }
    let mut holder = vec![Stmt { kind: SK::Expr(e.clone()), line: 0 }];
    let mut found = false;
    each_expr(&mut holder, &mut |k| {
        // (A negative float is stored as a call that only works out a number.)
        if matches!(&k.kind, EK::Call(n, ..) if matches!(n.as_str(), "@float_neg" | "@float" | "@int_to_float")) {
            return;
        }
        if matches!(k.kind, EK::Call(..) | EK::Index(..) | EK::Try(_) | EK::Leave(_) | EK::Bin(Op::Div | Op::Mod, _, _)) {
            found = true;
        }
    });
    found
}

/// `caudle rm-field STRUCT NAME`: the struct without the field, and every
/// place that makes one without its value. Returns the text to put, the
/// definitions that make one, and the places changed. What still reads the
/// field is found by the check of that write.
pub fn rm_field(db: &mut Db, target: &str, name: &str) -> R<(String, usize, usize)> {
    let id = db.get(target)?.id;
    db.load(&[id])?;
    let mut item = db.defs[&id].item.clone();
    let ItemKind::Struct(fields) = &mut item.kind else { return Err(format!("`{target}` is not a struct")) };
    if !fields.iter().any(|f| f.name == name) {
        return Err(format!("struct `{target}` has no field `{name}`"));
    }
    if fields.len() == 1 {
        return Err(format!("`{name}` is the only field of `{target}`, and a struct has at least one\nnothing was changed"));
    }
    // (A type parameter that only this field uses would go with it, and
    // with it a type from every `Name[...]` written anywhere.)
    let before = crate::syntax::struct_tparams(fields);
    let rest: Vec<crate::syntax::Param> = fields.iter().filter(|f| f.name != name).cloned().collect();
    if let Some(gone) = before.iter().enumerate().find(|(i, _)| !rest.iter().any(|f| crate::syntax::ty_mentions(&f.ty, *i))) {
        return Err(format!(
            "`{name}` is the only field of `{target}` that uses its type parameter `{}`, so taking it out would take the parameter out of every `{}[...]` written; `rm-field` does not do that. Give the field a type without `{}` first (put the struct again), or put the struct and its users again without the parameter\nnothing was changed",
            gone.1,
            crate::syntax::leaf(target),
            gone.1
        ));
    }
    fields.retain(|f| f.name != name);
    let full = db.defs[&id].item.name.clone();
    let all: HashSet<String> = db.names.keys().cloned().collect();
    let users = db.dependents(&full);
    db.load(&users)?;
    let db = &*db;
    let show = |item: &Item| {
        let item = relative(&all, item);
        let scope = scope_of(&item.name).to_string();
        let user = |n: &str| db.lookup(&scope, n).is_some_and(|f| f != "std::unique");
        Pr { user: &user, ..short() }.item(&item)
    };
    let mut text = show(&item) + "\n";
    let (mut makers, mut literals) = (0, 0);
    for u in users {
        let mut item = db.defs[&u].item.clone();
        let (ItemKind::Fn(f) | ItemKind::Test(f)) = &mut item.kind else { continue };
        let (mut here, mut lost) = (0, None);
        each_expr(&mut f.body, &mut |e| {
            if let EK::StructLit(n, fields) = &mut e.kind {
                if *n == full {
                    here += 1;
                    // (A value that does something is not dropped silently.)
                    if let Some(f) = fields.iter().find(|f| f.0 == name && acts(&f.1)) {
                        lost.get_or_insert(short().expr(&f.1, 0));
                    }
                    fields.retain(|f| f.0 != name);
                }
            }
        });
        if let Some(v) = lost {
            return Err(format!(
                "`{}` sets `{name}` to `{v}`, which holds a call, an index, a division, `?` or `return`; removing the field would stop that happening. Take it out of the value first\nnothing was changed",
                db.defs[&u].item.name
            ));
        }
        if here > 0 {
            makers += 1;
            literals += here;
        }
        // (Every user is written again, so that one still reading the field is refused.)
        text.push_str(&show(&item));
        text.push('\n');
    }
    Ok((text, makers, literals))
}

/// How many times a definition writes `target { ... }`.
pub fn makes(item: &Item, target: &str) -> usize {
    let mut item = item.clone();
    let (ItemKind::Fn(f) | ItemKind::Test(f)) = &mut item.kind else { return 0 };
    let mut n = 0;
    each_expr(&mut f.body, &mut |e| {
        if matches!(&e.kind, EK::StructLit(name, _) if name == target) {
            n += 1;
        }
    });
    n
}

/// Takes a parameter away from a function and its argument away from every
/// call. Refused if the function still uses it, if the function is passed
/// as a value, or if an argument that would go is itself a call (removing
/// it would stop that call happening). Returns the text to `put` and how
/// many calls change.
pub fn rm_param(db: &mut Db, target: &str, name: &str) -> R<(String, usize)> {
    let id = db.get(target)?.id;
    let users = db.dependents(target);
    db.load(&[id])?;
    db.load(&users)?;
    let mut item = db.defs[&id].item.clone();
    let ItemKind::Fn(f) = &mut item.kind else { return Err(format!("`{target}` is not a function written in Caudle")) };
    let Some(at) = f.params.iter().position(|p| p.name == name) else {
        return Err(format!("`{target}` has no parameter called `{name}`"));
    };
    // Passing it straight on to itself is not a use: those arguments go too.
    let (mut uses, mut passed_on) = (0, 0);
    let mut probe = f.body.clone();
    each_expr(&mut probe, &mut |e| match &e.kind {
        EK::Local(n, _) if n == name => uses += 1,
        EK::Call(n, args, _) if n == target => {
            if matches!(args.get(at).map(|a| &a.kind), Some(EK::Local(m, _)) if m == name) {
                passed_on += 1;
            }
        }
        _ => {}
    });
    // (Inside a `|...|` with a parameter of that name, the name is that
    // parameter.)
    let mut hidden = 0;
    each_expr(&mut probe, &mut |e| {
        if let EK::Lambda(l) = &e.kind {
            if l.params.iter().any(|p| p.0 == *name) {
                let mut names = Vec::new();
                crate::check::free_names(&l.body, &mut names);
                if names.iter().any(|n| n == name) {
                    hidden += 1;
                }
            }
        }
    });
    let mut inner = 0;
    if hidden > 0 {
        let mut holder: Vec<Stmt> = Vec::new();
        each_expr(&mut probe, &mut |e| {
            if let EK::Lambda(l) = &e.kind {
                if l.params.iter().any(|p| p.0 == *name) {
                    holder.push(Stmt { kind: SK::Expr(l.body.clone()), line: 0 });
                }
            }
        });
        each_expr(&mut holder, &mut |e| {
            if matches!(&e.kind, EK::Local(n, _) if n == name) {
                inner += 1;
            }
        });
    }
    if uses > passed_on + inner {
        return Err(format!("`{target}` still uses `{name}`; change its body first\nnothing was changed"));
    }
    f.params.remove(at);
    let all: HashSet<String> = db.names.keys().cloned().collect();
    let mut changed: BTreeSet<usize> = users.iter().copied().collect();
    changed.insert(id);
    let mut text = String::new();
    let mut calls = 0;
    let mut problems = Vec::new();
    for u in changed {
        let mut it = if u == id { item.clone() } else { db.defs[&u].item.clone() };
        let uname = it.name.clone();
        let locals = locals_of(&it);
        let (ItemKind::Fn(g) | ItemKind::Test(g)) = &mut it.kind else { continue };
        if locals.iter().any(|l| l == target) {
            continue;
        }
        let mut here = 0;
        each_expr(&mut g.body, &mut |e| match &mut e.kind {
            EK::Call(n, args, _) if n == target && args.len() > at => {
                let gone = args.remove(at);
                if acts(&gone) {
                    problems.push(format!("in `{uname}`, the argument that would go holds a call, an index, a division, `?` or `return`, which would then not happen; change it by hand first"));
                }
                here += 1;
            }
            EK::Local(n, _) | EK::FnRef(n, _) if n == target => {
                problems.push(format!("`{uname}` uses `{target}` as a value (passes it to something); its type would change"));
            }
            _ => {}
        });
        if here > 0 || u == id {
            calls += here;
            let it = relative(&all, &it);
            let scope = scope_of(&it.name).to_string();
            let user = |n: &str| db.lookup(&scope, n).is_some_and(|f| f != "std::unique");
            text.push_str(&Pr { user: &user, ..short() }.item(&it));
            text.push('\n');
        }
    }
    if !problems.is_empty() {
        problems.sort();
        problems.dedup();
        return Err(format!("{}\nnothing was changed", problems.join("\n")));
    }
    Ok((text, calls))
}
