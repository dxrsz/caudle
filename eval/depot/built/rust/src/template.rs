//! Document templates: lines with `{{field|filter}}` placeholders,
//! `{{#each lines}}` ... `{{/each}}` and `{{#if EXPRESSION}}` ... `{{/if}}`.

use crate::error::Result;
use crate::fail;
use crate::script::Value;
use crate::script::expr::{self, Env};

#[derive(Debug, Clone)]
enum Node {
    Text(String),
    Each(String, Vec<Node>),
    If(String, Vec<Node>),
}

/// The fields of a document, and its lines' fields.
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub fields: Vec<(&'static str, Value)>,
    pub lines: Vec<Vec<(&'static str, Value)>>,
}

/// Where a placeholder's field is looked up: the current line, then the
/// document.
struct Scope<'a> {
    doc: &'a Document,
    line: Option<&'a [(&'static str, Value)]>,
}

impl Scope<'_> {
    fn get(&self, name: &str) -> Result<Value> {
        let in_line = self.line.and_then(|l| l.iter().find(|(k, _)| *k == name));
        match in_line.or_else(|| self.doc.fields.iter().find(|(k, _)| *k == name)) {
            Some((_, v)) => Ok(v.clone()),
            None => fail!("unknown field {name}"),
        }
    }
}

impl Env for Scope<'_> {
    fn var(&self, name: &str) -> Result<Value> {
        self.get(name)
    }

    fn call(&self, name: &str, _: &[Value]) -> Result<Value> {
        fail!("unknown function {name}")
    }
}

/// A directive line: `{{#each X}}`, `{{#if X}}`, `{{/each}}` or `{{/if}}`.
fn directive(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix("{{")
        .and_then(|s| s.strip_suffix("}}"))
        .filter(|s| s.starts_with('#') || s.starts_with('/'))
}

fn parse(lines: &[String]) -> Result<Vec<Node>> {
    let mut pos = 0;
    let nodes = parse_nodes(lines, &mut pos, None)?;
    Ok(nodes)
}

fn parse_nodes(lines: &[String], pos: &mut usize, closing: Option<&str>) -> Result<Vec<Node>> {
    let mut nodes = Vec::new();
    while *pos < lines.len() {
        let line = &lines[*pos];
        *pos += 1;
        let Some(d) = directive(line) else {
            nodes.push(Node::Text(line.clone()));
            continue;
        };
        if let Some(arg) = d.strip_prefix("#each") {
            let body = parse_nodes(lines, pos, Some("/each"))?;
            nodes.push(Node::Each(arg.trim().to_string(), body));
        } else if let Some(arg) = d.strip_prefix("#if") {
            let body = parse_nodes(lines, pos, Some("/if"))?;
            nodes.push(Node::If(arg.trim().to_string(), body));
        } else if Some(d.trim()) == closing {
            return Ok(nodes);
        } else {
            fail!("unexpected {{{{{d}}}}} in template");
        }
    }
    match closing {
        Some(c) => fail!("missing {{{{{c}}}}} in template"),
        None => Ok(nodes),
    }
}

/// Checks a template's structure.
pub fn check(lines: &[String]) -> Result<()> {
    parse(lines).map(|_| ())
}

/// Fills one line of text with a document's fields.
pub fn fill_line(text: &str, doc: &Document) -> Result<String> {
    fill(text, &Scope { doc, line: None })
}

/// Whether an expression over a document's fields is true.
pub fn condition(expr_text: &str, doc: &Document) -> Result<bool> {
    let e = expr::parse(expr_text)?;
    expr::eval(&e, &Scope { doc, line: None })?.as_bool()
}

/// Fills a template with a document's fields.
pub fn render(lines: &[String], doc: &Document) -> Result<Vec<String>> {
    let nodes = parse(lines)?;
    let mut out = Vec::new();
    render_nodes(&nodes, &Scope { doc, line: None }, &mut out)?;
    Ok(out)
}

fn render_nodes(nodes: &[Node], scope: &Scope, out: &mut Vec<String>) -> Result<()> {
    for n in nodes {
        match n {
            Node::Text(t) => out.push(fill(t, scope)?.trim_end().to_string()),
            Node::Each(list, body) => {
                if list != "lines" {
                    fail!("unknown list {list}");
                }
                for l in &scope.doc.lines {
                    render_nodes(body, &Scope { doc: scope.doc, line: Some(l) }, out)?;
                }
            }
            Node::If(cond, body) => {
                let e = expr::parse(cond)?;
                if expr::eval(&e, scope)?.as_bool()? {
                    render_nodes(body, scope, out)?;
                }
            }
        }
    }
    Ok(())
}

/// Replaces each `{{field|filter...}}` in a line.
fn fill(text: &str, scope: &Scope) -> Result<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(j) = after.find("}}") else { fail!("missing }}}} in template") };
        out.push_str(&placeholder(after[..j].trim(), scope)?);
        rest = &after[j + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

fn placeholder(spec: &str, scope: &Scope) -> Result<String> {
    let mut parts = spec.split('|');
    let field = parts.next().unwrap_or("").trim();
    let mut s = scope.get(field)?.to_string();
    for f in parts {
        let (name, arg) = match f.split_once(':') {
            Some((n, a)) => (n.trim(), Some(a.trim())),
            None => (f.trim(), None),
        };
        let width = || -> Result<usize> {
            match arg.and_then(|a| a.parse().ok()) {
                Some(w) => Ok(w),
                None => fail!("filter {name} needs a width"),
            }
        };
        s = match name {
            "upper" => s.to_uppercase(),
            "lower" => s.to_lowercase(),
            "pad" => format!("{s:>w$}", w = width()?),
            "left" => format!("{s:<w$}", w = width()?),
            _ => fail!("unknown filter {name}"),
        };
    }
    Ok(s)
}
