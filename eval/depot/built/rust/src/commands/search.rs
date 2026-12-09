//! `search`: finding products and customers by words.

use super::{Args, Command, Output};
use crate::domain::Depot;
use crate::error::Result;
use crate::table::{Align::*, Table};

pub fn register(cmds: &mut Vec<Command>) {
    cmds.push(Command::query("search", "search TEXT...", search));
}

/// Lower-case words, splitting on anything that is not a letter or digit.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// Whether two words differ by one letter added, removed or changed.
fn one_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    match long.len() - short.len() {
        0 => short.iter().zip(long.iter()).filter(|(x, y)| x != y).count() == 1,
        1 => {
            let i = short.iter().zip(long.iter()).take_while(|(x, y)| x == y).count();
            short[i..] == long[i + 1..]
        }
        _ => false,
    }
}

/// How well a typed word matches a record's word: 3 the same, 2 the start,
/// 1 near (for typed words of five letters or more), 0 not at all.
fn word_score(typed: &str, word: &str) -> u32 {
    if typed == word {
        3
    } else if word.starts_with(typed) {
        2
    } else if typed.chars().count() >= 5 && one_apart(typed, word) {
        1
    } else {
        0
    }
}

/// A record's score: every typed word must match one of its words.
fn score(typed: &[String], record: &[String]) -> Option<u32> {
    let mut total = 0;
    for t in typed {
        let best = record.iter().map(|w| word_score(t, w)).max().unwrap_or(0);
        if best == 0 {
            return None;
        }
        total += best;
    }
    Some(total)
}

fn search(d: &mut Depot, a: &Args) -> Result<Output> {
    let typed = words(&a.join(" "));
    // (score, kind order, id, kind, name)
    let mut hits: Vec<(u32, u8, String, &str, String)> = Vec::new();
    for p in d.products.values() {
        let mut text = format!("{} {}", p.sku, p.name);
        if let Some(c) = p.category.as_ref().and_then(|c| d.categories.get(c)) {
            text.push(' ');
            text.push_str(&c.name);
        }
        if let Some(s) = score(&typed, &words(&text)) {
            hits.push((s, 0, p.sku.clone(), "product", p.name.clone()));
        }
    }
    for c in d.customers.values() {
        let text = format!("{} {} {}", c.code(), c.name, c.city.as_deref().unwrap_or(""));
        if let Some(s) = score(&typed, &words(&text)) {
            hits.push((s, 1, c.code(), "customer", c.name.clone()));
        }
    }
    hits.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let mut t = Table::new(&[("kind", Left), ("id", Left), ("name", Left), ("score", Right)]);
    for (s, _, id, kind, name) in hits {
        t.row(vec![kind.to_string(), id, name, s.to_string()]);
    }
    Ok(t.render())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_words() {
        assert!(one_apart("hamer", "hammer"));
        assert!(one_apart("widgit", "widget"));
        assert!(!one_apart("hamer", "hammersmith"));
    }
}
