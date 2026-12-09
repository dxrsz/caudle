//! Blocks: `if`/`else`/`end`, `repeat N`/`end` and `while`/`end`.

use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone)]
pub enum Stmt {
    /// An ordinary line, run as it would be outside a block, with any lines
    /// of data it reads.
    Line(String, Vec<String>),
    If {
        cond: String,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
    Repeat {
        count: String,
        body: Vec<Stmt>,
    },
    While {
        cond: String,
        body: Vec<Stmt>,
    },
    /// A macro definition; the body is kept as text, since parameters are
    /// substituted into it before it is parsed and run.
    Define {
        name: String,
        params: Vec<String>,
        body: Vec<String>,
    },
}

/// The first word of a line.
pub fn keyword(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or("")
}

/// Whether a keyword starts a block.
pub fn opens(kw: &str) -> bool {
    matches!(kw, "if" | "repeat" | "while" | "define")
}

/// What follows the keyword on a line.
fn rest(line: &str) -> String {
    let t = line.trim_start();
    t[keyword(t).len()..].trim().to_string()
}

/// Parses a complete block: the opening line through its matching `end`.
pub fn parse(lines: &[String], reads_data: DataTest) -> Result<Stmt> {
    let mut pos = 0;
    let s = parse_block(lines, &mut pos, reads_data)?;
    Ok(s)
}

/// Tells whether a line is a command that reads data lines after it, and if
/// so the line that ends them.
pub type DataTest<'a> = &'a dyn Fn(&str) -> Option<&'static str>;

/// Takes the data lines after a command that reads them, up to `end`.
fn take_data(lines: &[String], pos: &mut usize, end: &str) -> Vec<String> {
    let mut data = Vec::new();
    while *pos < lines.len() {
        let l = &lines[*pos];
        *pos += 1;
        if l.trim() == end {
            break;
        }
        data.push(l.clone());
    }
    data
}

fn parse_block(lines: &[String], pos: &mut usize, rd: DataTest) -> Result<Stmt> {
    let head = &lines[*pos];
    *pos += 1;
    let kw = keyword(head);
    let arg = rest(head);
    if arg.is_empty() {
        match kw {
            "repeat" => fail!("usage: repeat N"),
            "define" => fail!("usage: define NAME [PARAMETERS...]"),
            _ => fail!("usage: {kw} EXPRESSION"),
        }
    }
    if kw == "define" {
        return parse_define(&arg, lines, pos);
    }
    let (body, ended_with_else) = parse_body(lines, pos, kw == "if", rd)?;
    Ok(match kw {
        "if" => {
            let otherwise = if ended_with_else { parse_body(lines, pos, false, rd)?.0 } else { Vec::new() };
            Stmt::If { cond: arg, then: body, otherwise }
        }
        "repeat" => Stmt::Repeat { count: arg, body },
        _ => Stmt::While { cond: arg, body },
    })
}

/// Parses a list of lines that is not itself a block, such as a macro body.
pub fn parse_lines(lines: &[String], rd: DataTest) -> Result<Vec<Stmt>> {
    let mut pos = 0;
    let mut body = Vec::new();
    while pos < lines.len() {
        let kw = keyword(&lines[pos]);
        if opens(kw) {
            body.push(parse_block(lines, &mut pos, rd)?);
            continue;
        }
        match kw {
            "end" => fail!("end without a block"),
            "else" => fail!("else without a block"),
            _ => {
                let line = lines[pos].clone();
                pos += 1;
                let data = rd(&line).map_or(Vec::new(), |end| take_data(lines, &mut pos, end));
                body.push(Stmt::Line(line, data));
            }
        }
    }
    Ok(body)
}

/// Reads a macro's body: raw lines up to the `end` matching `define`.
fn parse_define(head: &str, lines: &[String], pos: &mut usize) -> Result<Stmt> {
    let mut words = head.split_whitespace().map(str::to_string);
    let name = words.next().expect("checked non-empty");
    let params: Vec<String> = words.collect();
    let mut depth = 1;
    let mut body = Vec::new();
    while *pos < lines.len() {
        let line = &lines[*pos];
        *pos += 1;
        let kw = keyword(line);
        if opens(kw) {
            depth += 1;
        } else if kw == "end" {
            depth -= 1;
            if depth == 0 {
                return Ok(Stmt::Define { name, params, body });
            }
        }
        body.push(line.clone());
    }
    fail!("block without end")
}

/// Parses lines up to an `end` (or an `else`, where allowed). Returns the
/// statements and whether it stopped at `else`.
fn parse_body(lines: &[String], pos: &mut usize, allow_else: bool, rd: DataTest) -> Result<(Vec<Stmt>, bool)> {
    let mut body = Vec::new();
    while *pos < lines.len() {
        let line = &lines[*pos];
        let kw = keyword(line);
        if opens(kw) {
            body.push(parse_block(lines, pos, rd)?);
            continue;
        }
        *pos += 1;
        match kw {
            "end" => return Ok((body, false)),
            "else" if allow_else => return Ok((body, true)),
            "else" => fail!("else without a block"),
            _ => {
                let data = rd(line).map_or(Vec::new(), |end| take_data(lines, pos, end));
                body.push(Stmt::Line(line.clone(), data));
            }
        }
    }
    fail!("block without end")
}
