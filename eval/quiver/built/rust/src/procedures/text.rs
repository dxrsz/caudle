//! Full-text search over the text indexes.

use std::collections::BTreeMap;

use super::opt_string;
use crate::err;
use crate::error::Result;
use crate::graph::{Graph, NodeId};
use crate::textindex::parse_query;
use crate::value::Value;

/// `text.search(query [, label])`: node, score for every indexed node that
/// matches every group of the query; the score counts the matching words.
pub fn search(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let query = match &args[0] {
        Value::Str(s) => s.clone(),
        Value::Null => return Ok(vec![]),
        other => return err!("text.search expected String, not {}", other.type_name()),
    };
    let label = opt_string("text.search", args, 1)?;
    let groups = parse_query(&query);
    if groups.is_empty() {
        return Ok(vec![]);
    }
    let indexes: Vec<_> =
        g.text_indexes().filter(|((l, _), _)| label.as_ref().is_none_or(|x| x == l)).map(|(_, i)| i).collect();
    // For each group, the nodes matching it and how many times.
    let mut scores: Option<BTreeMap<NodeId, usize>> = None;
    for group in &groups {
        let mut hits: BTreeMap<NodeId, usize> = BTreeMap::new();
        for term in group {
            for idx in &indexes {
                for (id, n) in idx.lookup(term) {
                    *hits.entry(id).or_insert(0) += n;
                }
            }
        }
        scores = Some(match scores {
            None => hits,
            Some(prev) => prev.into_iter().filter_map(|(id, n)| hits.get(&id).map(|m| (id, n + m))).collect(),
        });
    }
    let mut found: Vec<(NodeId, usize)> = scores.unwrap_or_default().into_iter().collect();
    found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Ok(found.into_iter().map(|(id, n)| vec![Value::Node(id), Value::Int(n as i64)]).collect())
}
