mod commands;
mod csv;
mod date;
mod domain;
mod error;
mod errors;
mod interpreter;
mod json;
mod lexer;
mod money;
mod script;
mod table;
mod template;

use std::io::{self, BufRead, BufWriter, Write};

use interpreter::Interpreter;

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let mut interp = Interpreter::new();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        for text in interp.run_line(&line) {
            let _ = writeln!(out, "{text}");
        }
    }
    for text in interp.finish() {
        let _ = writeln!(out, "{text}");
    }
    let _ = out.flush();
}
