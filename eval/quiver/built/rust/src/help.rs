//! The HELP statement.

use crate::err;
use crate::error::Result;
use crate::help_data::{FUNCTIONS, TOPICS, Topic};
use crate::output::Table;
use crate::value::Value;

/// What `HELP rest` prints: the list, one topic, the functions, or a search.
pub fn help(rest: &str) -> Result<HelpOutput> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Ok(HelpOutput::Table(topics_table(TOPICS.iter())));
    }
    if rest.eq_ignore_ascii_case("FUNCTIONS") {
        return Ok(HelpOutput::Table(Table {
            columns: vec!["FUNCTION".into(), "ARGUMENTS".into(), "RETURNS".into()],
            rows: FUNCTIONS.iter().map(|(f, a, r)| vec![text(f), text(a), text(r)]).collect(),
        }));
    }
    let mut words = rest.splitn(2, char::is_whitespace);
    if words.next().is_some_and(|w| w.eq_ignore_ascii_case("SEARCH")) {
        let needle = words.next().unwrap_or("").trim().to_lowercase();
        let found = TOPICS
            .iter()
            .filter(|t| t.name.to_lowercase().contains(&needle) || t.purpose.to_lowercase().contains(&needle));
        return Ok(HelpOutput::Table(topics_table(found)));
    }
    match find(rest) {
        Some(t) => Ok(HelpOutput::Text(format!("{}\n{}\nexample: {}\n", t.form, t.about, t.example))),
        None => err!("no help for {}", rest),
    }
}

pub enum HelpOutput {
    Table(Table),
    Text(String),
}

fn text(s: &str) -> Value {
    Value::Str(s.to_string())
}

fn topics_table<'a>(topics: impl Iterator<Item = &'a Topic>) -> Table {
    Table {
        columns: vec!["STATEMENT".into(), "PURPOSE".into()],
        rows: topics.map(|t| vec![text(t.name), text(t.purpose)]).collect(),
    }
}

/// A topic by name, ignoring case and spacing.
fn find(name: &str) -> Option<&'static Topic> {
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let want = norm(name);
    TOPICS.iter().find(|t| norm(t.name) == want).or_else(|| match want.as_str() {
        "allshortestpaths" => TOPICS.iter().find(|t| t.name == "shortestPath"),
        "call {}" | "call" => TOPICS.iter().find(|t| t.name == "CALL"),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_function_and_aggregate_has_help() {
        let aggregates = crate::ast::AGGREGATES.iter().copied();
        for name in crate::functions::names().chain(aggregates) {
            assert!(FUNCTIONS.iter().any(|(f, _, _)| f.eq_ignore_ascii_case(name)), "no help for {}", name);
        }
    }

    #[test]
    fn every_procedure_has_help() {
        for name in crate::procedures::names() {
            assert!(TOPICS.iter().any(|t| t.name == name), "no help for {}", name);
        }
    }

    #[test]
    fn every_statement_word_has_help() {
        for word in crate::parser::statement_keywords() {
            assert!(
                TOPICS.iter().any(|t| t.name.split_whitespace().next().unwrap().eq_ignore_ascii_case(word)),
                "no help for {}",
                word
            );
        }
    }
}
