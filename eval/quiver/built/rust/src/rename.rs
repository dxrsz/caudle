//! RENAME LABEL, RENAME TYPE and RENAME KEY: renaming in the data and in
//! everything that mentions the old name (indexes, constraints, stored
//! queries and triggers).
//!
//! Query texts are rewritten token by token, so that only labels, types
//! and property keys change, never text, aliases or parameters.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::ast::Rename;
use crate::dump::ident;
use crate::err;
use crate::error::Result;
use crate::graph::{Entity, Graph};
use crate::lexer::{Tok, Token, tokenize};
use crate::output::Stats;
use crate::parser;
use crate::schema::{Check, Constraint, ConstraintKind};
use crate::session::Session;
use crate::value::Value;

/// Carries out a rename; returns the line to print.
pub fn rename(g: &mut Graph, session: &mut Session, r: &Rename) -> Result<Stats> {
    match r {
        Rename::Label { old, new } => rename_label(g, session, old, new),
        Rename::Type { old, new } => rename_type(g, session, old, new),
        Rename::Key { owner, is_type, old, new } => rename_key(g, session, owner, *is_type, old, new),
    }
}

fn nodes_changed(n: usize) -> Stats {
    Stats { nodes_changed: n, ..Default::default() }
}

fn rels_changed(n: usize) -> Stats {
    Stats { rels_changed: n, ..Default::default() }
}

fn rename_label(g: &mut Graph, session: &mut Session, old: &str, new: &str) -> Result<Stats> {
    let nodes = g.nodes_with_label(old);
    if nodes.is_empty() {
        return err!("label {} is not in use", old);
    }
    if g.label_count(new) > 0 {
        return err!("label {} is already in use", new);
    }
    for id in &nodes {
        g.remove_label(*id, old);
        g.add_label(*id, new);
    }
    // Indexes and constraints on the label move with it.
    let indexes: Vec<String> =
        g.indexes().filter(|((l, p), _)| l == old && g.index_is_explicit(l, p)).map(|((_, p), _)| p.clone()).collect();
    for p in indexes {
        g.drop_index(old, &p);
        g.create_index(new, &p);
    }
    let text_indexes: Vec<String> =
        g.text_indexes().filter(|((l, _), _)| l == old).map(|((_, p), _)| p.clone()).collect();
    for p in text_indexes {
        g.drop_text_index(old, &p);
        g.create_text_index(new, &p);
    }
    let constraints: Vec<Constraint> = g.constraints().filter(|c| c.label == old).cloned().collect();
    for c in constraints {
        g.drop_constraint(&c);
        g.add_constraint(Constraint { label: new.to_string(), ..c });
    }
    rewrite_texts(
        g,
        session,
        |text, _| relabel(text, old, new),
        |l| if l == old { new.to_string() } else { l.to_string() },
    )?;
    Ok(nodes_changed(nodes.len()))
}

fn rename_type(g: &mut Graph, session: &mut Session, old: &str, new: &str) -> Result<Stats> {
    let rels: Vec<u64> = g.rel_ids().filter(|r| g.rel(*r).unwrap().typ == old).collect();
    if rels.is_empty() {
        return err!("type {} is not in use", old);
    }
    if g.rel_ids().any(|r| g.rel(r).unwrap().typ == new) {
        return err!("type {} is already in use", new);
    }
    for id in &rels {
        g.set_rel_type(*id, new);
    }
    rewrite_texts(g, session, |text, _| retype(text, old, new), |l| l.to_string())?;
    Ok(rels_changed(rels.len()))
}

fn rename_key(g: &mut Graph, session: &mut Session, owner: &str, is_type: bool, old: &str, new: &str) -> Result<Stats> {
    let place = if is_type { format!("[:{}]", owner) } else { format!(":{}", owner) };
    let entities: Vec<Entity> = if is_type {
        g.rel_ids().filter(|r| g.rel(*r).unwrap().typ == owner).map(Entity::Rel).collect()
    } else {
        g.nodes_with_label(owner).into_iter().map(Entity::Node).collect()
    };
    let has = |g: &Graph, e: Entity, k: &str| g.props(e).is_some_and(|p| p.contains_key(k));
    let holders: Vec<Entity> = entities.iter().copied().filter(|e| has(g, *e, old)).collect();
    if holders.is_empty() {
        return err!("key {} is not in use on {}", old, place);
    }
    if entities.iter().any(|e| has(g, *e, new)) {
        return err!("key {} is already in use on {}", new, place);
    }
    for e in &holders {
        let v = g.props(*e).and_then(|p| p.get(old).cloned()).unwrap_or(Value::Null);
        g.set_prop(*e, old, Value::Null);
        g.set_prop(*e, new, v);
    }
    if !is_type {
        let indexes: Vec<bool> =
            g.indexes().filter(|((l, p), _)| l == owner && p == old).map(|_| g.index_is_explicit(owner, old)).collect();
        if indexes.first() == Some(&true) {
            g.drop_index(owner, old);
            g.create_index(owner, new);
        }
        if g.drop_text_index(owner, old) {
            g.create_text_index(owner, new);
        }
        let constraints: Vec<Constraint> = g.constraints().filter(|c| c.label == owner).cloned().collect();
        for c in constraints {
            let renamed = match &c.kind {
                ConstraintKind::Check(check) => {
                    let text = rekey(&check.text, false, owner, old, new, &[check.var.clone()]);
                    if text == check.text {
                        continue;
                    }
                    let expr = parser::parse_expr(&text)?;
                    let prop = if c.prop == old { new.to_string() } else { c.prop.clone() };
                    Constraint {
                        prop,
                        kind: ConstraintKind::Check(Check { text, expr: Rc::new(expr), ..check.clone() }),
                        ..c.clone()
                    }
                }
                _ if c.prop == old => Constraint { prop: new.to_string(), ..c.clone() },
                _ => continue,
            };
            g.drop_constraint(&c);
            g.add_constraint(renamed);
        }
    }
    rewrite_texts(
        g,
        session,
        |text, trigger| {
            // A trigger's variable stands for a node with the trigger's label.
            let vars: Vec<String> = match trigger {
                Some((var, label)) if !is_type && label == owner => vec![var.to_string()],
                _ => vec![],
            };
            rekey(text, is_type, owner, old, new, &vars)
        },
        |l| l.to_string(),
    )?;
    Ok(if is_type { rels_changed(holders.len()) } else { nodes_changed(holders.len()) })
}

/// Rewrites stored queries and triggers with `edit` (given the text and,
/// for a trigger, its variable and label), and triggers' labels with `label`.
fn rewrite_texts(
    g: &mut Graph,
    session: &mut Session,
    edit: impl Fn(&str, Option<(&str, &str)>) -> String,
    label: impl Fn(&str) -> String,
) -> Result<()> {
    // Work on a copy, so that a failure leaves the stored queries as they were.
    let mut queries = session.queries.clone();
    for sq in queries.values_mut() {
        let text = edit(&sq.text, None);
        if text != sq.text {
            sq.query = Rc::new(parser::parse_query(&text)?);
            sq.text = text;
        }
    }
    let triggers: Vec<_> = g.triggers().cloned().collect();
    for t in triggers {
        let new_label = label(&t.label);
        let text = edit(&t.text, Some((&t.var, &t.label)));
        if text != t.text || new_label != t.label {
            let action = Rc::new(parser::parse_query(&text)?);
            g.replace_trigger(crate::triggers::Trigger { label: new_label, text, action, ..t });
        }
    }
    session.queries = queries;
    Ok(())
}

// ---- rewriting query text ---------------------------------------------

/// Replaces the tokens at the given indexes with new text.
fn splice(text: &str, toks: &[Token], edits: &[(usize, String)]) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (i, new) in edits {
        let t = &toks[*i];
        out.push_str(&text[at..t.start]);
        out.push_str(new);
        at = t.end;
    }
    out.push_str(&text[at..]);
    out
}

fn is_name(t: &Tok, name: &str) -> bool {
    matches!(t, Tok::Ident(s) | Tok::Quoted(s) if s == name)
}

/// For each token, the innermost bracket it is inside.
fn brackets(toks: &[Token]) -> Vec<Option<&'static str>> {
    let mut stack: Vec<&'static str> = Vec::new();
    let mut out = Vec::with_capacity(toks.len());
    for t in toks {
        match t.tok {
            Tok::Sym(s @ ("(" | "[" | "{")) => {
                out.push(stack.last().copied());
                stack.push(s);
            }
            Tok::Sym(")" | "]" | "}") => {
                stack.pop();
                out.push(stack.last().copied());
            }
            _ => out.push(stack.last().copied()),
        }
    }
    out
}

/// `:Old` as a label (not inside a map or a relationship) becomes `:New`.
fn relabel(text: &str, old: &str, new: &str) -> String {
    let Ok(toks) = tokenize(text) else { return text.to_string() };
    let inside = brackets(&toks);
    let edits: Vec<(usize, String)> = (1..toks.len())
        .filter(|i| {
            toks[i - 1].tok == Tok::Sym(":")
                && is_name(&toks[*i].tok, old)
                && !matches!(inside[*i], Some("{") | Some("["))
        })
        .map(|i| (i, ident(new)))
        .collect();
    splice(text, &toks, &edits)
}

/// `:OLD` (or `|OLD`) inside a relationship pattern becomes `:NEW`.
fn retype(text: &str, old: &str, new: &str) -> String {
    let Ok(toks) = tokenize(text) else { return text.to_string() };
    let inside = brackets(&toks);
    let edits: Vec<(usize, String)> = (1..toks.len())
        .filter(|i| {
            matches!(toks[i - 1].tok, Tok::Sym(":") | Tok::Sym("|"))
                && is_name(&toks[*i].tok, old)
                && inside[*i] == Some("[")
        })
        .map(|i| (i, ident(new)))
        .collect();
    splice(text, &toks, &edits)
}

/// Renames the property `old` of nodes with label `owner` (or relationships
/// of type `owner`): `v.old` where `v` stands for one, and `old:` in the
/// property map of a pattern for one. `vars` are variables already known
/// to stand for one.
fn rekey(text: &str, is_type: bool, owner: &str, old: &str, new: &str, vars: &[String]) -> String {
    let Ok(toks) = tokenize(text) else { return text.to_string() };
    let open = if is_type { "[" } else { "(" };
    let mut known: BTreeSet<String> = vars.iter().cloned().collect();
    let mut edits = Vec::new();
    // Patterns: `( var :A:B {map} )` or `[ var :T|U {map} ]`.
    let mut i = 0;
    while i < toks.len() {
        if toks[i].tok == Tok::Sym(open) {
            let mut j = i + 1;
            let var = match &toks.get(j).map(|t| &t.tok) {
                Some(Tok::Ident(v)) | Some(Tok::Quoted(v)) => {
                    j += 1;
                    Some(v.clone())
                }
                _ => None,
            };
            let mut names = Vec::new();
            while j + 1 < toks.len() && matches!(toks[j].tok, Tok::Sym(":") | Tok::Sym("|")) {
                if let Tok::Ident(n) | Tok::Quoted(n) = &toks[j + 1].tok {
                    names.push(n.clone());
                    j += 2;
                } else if toks[j + 1].tok == Tok::Sym(":") {
                    j += 1;
                } else {
                    break;
                }
            }
            if names.iter().any(|n| n == owner) {
                if let Some(v) = var {
                    known.insert(v);
                }
                // Skip a variable-length range, then rename keys in the map.
                while j < toks.len() && matches!(toks[j].tok, Tok::Sym("*") | Tok::Sym("..") | Tok::Int(_)) {
                    j += 1;
                }
                if j < toks.len() && toks[j].tok == Tok::Sym("{") {
                    let mut depth = 0;
                    let mut k = j;
                    while k < toks.len() {
                        match toks[k].tok {
                            Tok::Sym("{") | Tok::Sym("(") | Tok::Sym("[") => depth += 1,
                            Tok::Sym("}") | Tok::Sym(")") | Tok::Sym("]") => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {
                                if depth == 1
                                    && is_name(&toks[k].tok, old)
                                    && toks.get(k + 1).is_some_and(|t| t.tok == Tok::Sym(":"))
                                    && matches!(toks[k - 1].tok, Tok::Sym("{") | Tok::Sym(","))
                                {
                                    edits.push((k, ident(new)));
                                }
                            }
                        }
                        k += 1;
                    }
                }
            }
        }
        i += 1;
    }
    for i in 2..toks.len() {
        if is_name(&toks[i].tok, old)
            && toks[i - 1].tok == Tok::Sym(".")
            && matches!(&toks[i - 2].tok, Tok::Ident(v) | Tok::Quoted(v) if known.contains(v))
        {
            edits.push((i, ident(new)));
        }
    }
    edits.sort_by_key(|(i, _)| *i);
    edits.dedup_by_key(|(i, _)| *i);
    splice(text, &toks, &edits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_only_names() {
        assert_eq!(
            relabel("MATCH (p:Person {Person: 1}) SET p:Person", "Person", "Human"),
            "MATCH (p:Human {Person: 1}) SET p:Human"
        );
        assert_eq!(
            retype("MATCH ()-[r:KNOWS|LIKES]->() RETURN 'KNOWS'", "KNOWS", "F"),
            "MATCH ()-[r:F|LIKES]->() RETURN 'KNOWS'"
        );
        assert_eq!(
            rekey("MATCH (p:P {name: $name}) RETURN p.name AS name, q.name", false, "P", "name", "title", &[]),
            "MATCH (p:P {title: $name}) RETURN p.title AS name, q.name"
        );
    }
}
