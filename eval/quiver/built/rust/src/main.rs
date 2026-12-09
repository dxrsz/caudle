use std::io::{self, BufRead, BufWriter, Write};

use quiver::Database;

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let mut db = Database::new();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let text = db.run_line(&line);
        if out.write_all(text.as_bytes()).is_err() {
            break;
        }
    }
    let _ = out.write_all(db.finish().as_bytes());
    let _ = out.flush();
}
