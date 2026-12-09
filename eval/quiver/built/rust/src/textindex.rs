//! Full-text indexes: the words of a text property, for `text.search`.

use std::collections::{BTreeMap, BTreeSet};

use crate::graph::NodeId;
use crate::value::Value;

/// The words of a text: runs of letters and digits, lower-cased.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

#[derive(Debug, Clone, Default)]
pub struct TextIndex {
    /// For each word, how many times it appears in each node's text.
    postings: BTreeMap<String, BTreeMap<NodeId, usize>>,
    /// The nodes in the index.
    docs: BTreeSet<NodeId>,
}

impl TextIndex {
    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// The nodes in the index.
    pub fn docs(&self) -> &BTreeSet<NodeId> {
        &self.docs
    }

    /// Whether two indexes hold the same.
    pub fn same_as(&self, other: &TextIndex) -> bool {
        self.docs == other.docs && self.postings == other.postings
    }

    /// Adds a node's value, if it is text.
    pub fn insert(&mut self, v: &Value, id: NodeId) {
        let Value::Str(s) = v else { return };
        self.docs.insert(id);
        for w in words(s) {
            *self.postings.entry(w).or_default().entry(id).or_insert(0) += 1;
        }
    }

    /// Removes a node's value (as it was added).
    pub fn remove(&mut self, v: &Value, id: NodeId) {
        let Value::Str(s) = v else { return };
        self.docs.remove(&id);
        for w in words(s) {
            if let Some(p) = self.postings.get_mut(&w) {
                p.remove(&id);
                if p.is_empty() {
                    self.postings.remove(&w);
                }
            }
        }
    }

    /// The nodes containing a term (a word, or a prefix ending in `*`), with
    /// how many times.
    pub fn lookup(&self, term: &str) -> BTreeMap<NodeId, usize> {
        let mut out = BTreeMap::new();
        if let Some(prefix) = term.strip_suffix('*') {
            for (_, p) in self.postings.range(prefix.to_string()..).take_while(|(w, _)| w.starts_with(prefix)) {
                for (id, n) in p {
                    *out.entry(*id).or_insert(0) += n;
                }
            }
        } else if let Some(p) = self.postings.get(term) {
            out = p.clone();
        }
        out
    }
}

/// A parsed search: every group must match; a group is words joined by OR.
pub fn parse_query(q: &str) -> Vec<Vec<String>> {
    let mut groups: Vec<Vec<String>> = Vec::new();
    let mut join = false;
    for tok in q.split_whitespace() {
        if tok == "OR" {
            join = true;
            continue;
        }
        let prefix = tok.ends_with('*');
        let mut term = words(tok).join("");
        if term.is_empty() {
            continue;
        }
        if prefix {
            term.push('*');
        }
        match groups.last_mut() {
            Some(g) if join => g.push(term),
            _ => groups.push(vec![term]),
        }
        join = false;
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_queries() {
        assert_eq!(words("Graphs, are 2x!"), vec!["graphs", "are", "2x"]);
        assert_eq!(parse_query("a OR b c*"), vec![vec!["a".to_string(), "b".to_string()], vec!["c*".to_string()]]);
    }
}
