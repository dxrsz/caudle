//! What a program is made of, for the parity lint (tests/parity_lint.py):
//! each kind of statement and expression, each built-in called and each
//! kind of definition that `main` reaches. A program that prints the same
//! every way it is run has shown that each of these works every way; the
//! lint asks that the programs the tests run that way, together, leave
//! nothing out.
use crate::check;
use crate::db::Db;
use crate::syntax::*;
use std::collections::BTreeSet;

fn stmts(body: &[Stmt], out: &mut BTreeSet<String>) {
    for s in body {
        let name = match &s.kind {
            SK::Let { mutable, .. } => {
                if *mutable {
                    "Let.var"
                } else {
                    "Let"
                }
            }
            SK::Assign(..) => "Assign",
            SK::If(_, a, b) => {
                stmts(a, out);
                stmts(b, out);
                if b.is_empty() {
                    "If"
                } else {
                    "If.else"
                }
            }
            SK::While(_, body) => {
                stmts(body, out);
                "While"
            }
            SK::For { body, .. } => {
                stmts(body, out);
                "For"
            }
            SK::ForEach { body, .. } => {
                stmts(body, out);
                "ForEach"
            }
            SK::Match { arms, els, mutable, .. } => {
                for arm in arms {
                    stmts(&arm.body, out);
                }
                if let Some(body) = els {
                    stmts(body, out);
                    out.insert("stmt:Match.else".into());
                }
                if *mutable {
                    "Match.mut"
                } else {
                    "Match"
                }
            }
            SK::LetTuple { mutable, .. } => {
                if *mutable {
                    "LetTuple.var"
                } else {
                    "LetTuple"
                }
            }
            SK::Return(Some(_)) => "Return.value",
            SK::Return(None) => "Return",
            SK::Break => "Break",
            SK::Continue => "Continue",
            SK::Expr(_) => "Expr",
            SK::Expect(_) => "Expect",
            SK::Comment(_) => continue,
            SK::With { body, .. } => {
                stmts(body, out);
                "With"
            }
        };
        out.insert(format!("stmt:{name}"));
    }
}

/// The kind of value an operator is given, as far as it decides how the
/// operator is carried out.
fn class(t: &Ty) -> &'static str {
    match t {
        Ty::Int => "int",
        Ty::Bool => "bool",
        Ty::Text => "text",
        Ty::Float => "float",
        Ty::Big => "big",
        Ty::List(_) => "list",
        Ty::Map(..) => "map",
        Ty::Tuple(_) => "tuple",
        Ty::Opt(_) => "option",
        Ty::Result(..) => "result",
        Ty::Fn(..) => "fn",
        Ty::Var(..) => "var",
        Ty::Unit => "unit",
        _ => "named",
    }
}

fn expr(e: &Expr, out: &mut BTreeSet<String>) {
    let name = match &e.kind {
        EK::Int(_) => "Int",
        EK::Bool(_) => "Bool",
        EK::Char(_) => "Char",
        EK::Hex(..) => "Hex",
        EK::Str(..) => "Str",
        EK::Local(..) => "Local",
        EK::Call(_, _, callee) => {
            match callee {
                Callee::Rt(i) => {
                    out.insert(format!("rt:{}", check::RT[*i].0.trim_start_matches('@')));
                }
                Callee::Fn(_) => {
                    out.insert("call:Fn".into());
                }
                Callee::Local(_) => {
                    out.insert("call:Local".into());
                }
                Callee::Unresolved => {}
            }
            "Call"
        }
        EK::Field(..) => "Field",
        EK::Index(of, _) => {
            out.insert(format!("index:{}", class(&of.ty)));
            "Index"
        }
        EK::Bin(op, l, r) => {
            // (An int beside a float or big is converted to it.)
            let side = if matches!(l.ty, Ty::Int) { &r.ty } else { &l.ty };
            out.insert(format!("bin:{op:?}:{}", class(side)));
            "Bin"
        }
        EK::Neg(of) => {
            out.insert(format!("neg:{}", class(&of.ty)));
            "Neg"
        }
        EK::Not(_) => "Not",
        EK::StructLit(..) => "StructLit",
        EK::ListLit(_) => "ListLit",
        EK::MapLit(_) => "MapLit",
        EK::Variant(..) => "Variant",
        EK::IfElse(..) => "IfElse",
        EK::FnRef(..) => "FnRef",
        EK::Float(_) => "Float",
        EK::Tuple(_) => "Tuple",
        EK::Try(_) => "Try",
        EK::Leave(_) => "Leave",
        EK::Jump(_) => "Jump",
        EK::Lambda(_) => "Lambda",
        EK::Context(..) => "Context",
        EK::Match(st) => {
            stmts(std::slice::from_ref(&**st), out);
            "Match"
        }
        EK::Flag(_) => "Flag",
    };
    out.insert(format!("expr:{name}"));
}

/// Every feature in the definitions `main` reaches, one to a line.
pub fn of(db: &mut Db, main: usize) -> Result<Vec<String>, String> {
    let reached = crate::tests::closure(db, main);
    let ids: Vec<usize> = reached.iter().copied().filter(|id| db.defs.contains_key(id)).collect();
    db.resolve(&ids)?;
    let mut out = BTreeSet::new();
    for id in &ids {
        let item = &db.defs[id].item;
        let kind = match &item.kind {
            ItemKind::Fn(f) | ItemKind::Test(f) => {
                stmts(&f.body, &mut out);
                check::each_expr(&f.body, &mut |e| expr(e, &mut out));
                if f.params.iter().any(|p| p.mutable) {
                    out.insert("item:Fn.mut".into());
                }
                if matches!(item.kind, ItemKind::Test(_)) {
                    "Test"
                } else {
                    "Fn"
                }
            }
            ItemKind::Struct(_) => "Struct",
            ItemKind::Enum(_) => "Enum",
            ItemKind::RustFn { .. } => "RustFn",
            ItemKind::RustType(_) => "RustType",
            ItemKind::Crate(_) => "Crate",
            ItemKind::Context { mutable, constant, .. } => {
                if *constant {
                    "Const"
                } else if *mutable {
                    "Context.mut"
                } else {
                    "Context"
                }
            }
        };
        out.insert(format!("item:{kind}"));
    }
    Ok(out.into_iter().collect())
}

/// Every feature there is: what `of` could print for some program.
pub fn all() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in ["Let", "Let.var", "Assign", "If", "If.else", "While", "For", "ForEach", "Match", "Match.mut", "Match.else", "LetTuple", "LetTuple.var", "Return", "Return.value", "Break", "Continue", "Expr", "Expect", "With"] {
        out.push(format!("stmt:{s}"));
    }
    for e in [
        "Int", "Bool", "Char", "Hex", "Str", "Local", "Call", "Field", "Index", "Bin", "Neg", "Not", "StructLit", "ListLit", "MapLit", "Variant", "IfElse", "FnRef", "Float", "Tuple", "Try", "Leave", "Jump", "Lambda", "Context", "Match", "Flag",
    ] {
        out.push(format!("expr:{e}"));
    }
    for c in ["Fn", "Local"] {
        out.push(format!("call:{c}"));
    }
    for i in ["Fn", "Fn.mut", "Test", "Struct", "Enum", "RustFn", "RustType", "Crate", "Const", "Context", "Context.mut"] {
        out.push(format!("item:{i}"));
    }
    // (On anything but ints and bools the checker has turned an operator
    // into a call of a built-in, which is listed as that.)
    for op in ["Add", "Sub", "Mul", "Div", "Mod", "Lt", "Le", "Gt", "Ge", "Eq", "Ne"] {
        out.push(format!("bin:{op}:int"));
    }
    for op in ["Eq", "Ne", "And", "Or"] {
        out.push(format!("bin:{op}:bool"));
    }
    out.push("neg:int".into());
    out.push("index:list".into());
    // (Those a program or the library can call by name; the rest only the
    // back ends use, each in its own way.)
    for (name, _) in check::RT[check::INTERNAL..check::RT.len() - check::HIDDEN].iter() {
        out.push(format!("rt:{}", name.trim_start_matches('@')));
    }
    // (A call of what an expression gives, written `f(x)` where `f` is not a name.)
    for (name, _) in check::RT.iter().filter(|r| r.0.starts_with("apply") && r.0 != "apply0") {
        out.push(format!("rt:{name}"));
    }
    out.sort();
    out.dedup();
    out
}
