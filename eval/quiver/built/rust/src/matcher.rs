//! Finds the ways a list of patterns can be matched in the graph.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ast::{Direction, NodePat, Pattern, RelPat, Shortest};
use crate::err;
use crate::error::Result;
use crate::eval::{Ctx, Row};
use crate::graph::{NodeId, RelId};
use crate::value::{Path, Value, equals};

/// Property constraints of a pattern element, evaluated against the row.
type PropReq = Vec<(String, Value)>;

pub struct Matcher<'c, 'a> {
    ctx: &'c Ctx<'a>,
}

/// The pieces of a path matched so far.
#[derive(Default, Clone)]
struct PathAcc {
    nodes: Vec<NodeId>,
    rels: Vec<RelId>,
}

impl<'c, 'a> Matcher<'c, 'a> {
    pub fn new(ctx: &'c Ctx<'a>) -> Self {
        Matcher { ctx }
    }

    /// Every extension of `row` that matches all of `patterns`. No
    /// relationship is used twice within one match.
    pub fn match_all(&self, patterns: &[Pattern], row: &Row) -> Result<Vec<Row>> {
        let mut out = Vec::new();
        let mut used = HashSet::new();
        self.match_from(patterns, 0, row.clone(), &mut used, &mut out)?;
        Ok(out)
    }

    fn match_from(
        &self,
        patterns: &[Pattern],
        i: usize,
        row: Row,
        used: &mut HashSet<RelId>,
        out: &mut Vec<Row>,
    ) -> Result<()> {
        if i == patterns.len() {
            out.push(row);
            return Ok(());
        }
        let pat = &patterns[i];
        let mut found = Vec::new();
        self.match_pattern(pat, &row, used, &mut found)?;
        for (r, rels) in found {
            for id in &rels {
                used.insert(*id);
            }
            self.match_from(patterns, i + 1, r, used, out)?;
            for id in &rels {
                used.remove(id);
            }
        }
        Ok(())
    }

    /// Matches of one pattern, each with the relationships it used.
    fn match_pattern(
        &self,
        pat: &Pattern,
        row: &Row,
        used: &mut HashSet<RelId>,
        out: &mut Vec<(Row, Vec<RelId>)>,
    ) -> Result<()> {
        let start_props = self.prop_req(&pat.start, row)?;
        let candidates = self.node_candidates(&pat.start, &start_props, row)?;
        let steps: Vec<(PropReq, PropReq)> = pat
            .steps
            .iter()
            .map(|(r, n)| Ok((self.rel_req(r, row)?, self.prop_req(n, row)?)))
            .collect::<Result<_>>()?;
        for nid in candidates {
            if !self.node_ok(nid, &pat.start, &start_props) {
                continue;
            }
            let mut r = row.clone();
            if let Some(v) = &pat.start.var {
                r.insert(v.clone(), Value::Node(nid));
            }
            if let Some(kind) = pat.shortest {
                self.shortest(pat, kind, &steps[0], nid, r, used, out)?;
                continue;
            }
            let acc = PathAcc { nodes: vec![nid], rels: vec![] };
            self.step(pat, &steps, 0, nid, r, acc, used, out)?;
        }
        Ok(())
    }

    /// Shortest paths from `start` along the pattern's single
    /// variable-length relationship: for each end node, the first shortest
    /// chain found (or all of them), breadth first.
    #[allow(clippy::too_many_arguments)]
    fn shortest(
        &self,
        pat: &Pattern,
        kind: Shortest,
        reqs: &(PropReq, PropReq),
        start: NodeId,
        row: Row,
        used: &HashSet<RelId>,
        out: &mut Vec<(Row, Vec<RelId>)>,
    ) -> Result<()> {
        let (rp, np) = &pat.steps[0];
        let (rreq, nreq) = reqs;
        let (min, max) = rp.length.unwrap_or((None, None));
        let end_bound = np.var.as_ref().is_some_and(|v| row.contains_key(v));
        let min = match min {
            Some(m) => m as usize,
            None if end_bound => 0,
            None => 1,
        };
        let max = max.map(|m| m as usize);
        // Distance at which each node was first reached.
        let mut dist: HashMap<NodeId, usize> = HashMap::from([(start, 0)]);
        let mut done: HashSet<NodeId> = HashSet::new();
        let mut level: Vec<Vec<(RelId, NodeId)>> = vec![Vec::new()];
        let mut len = 0;
        while !level.is_empty() {
            if len >= min {
                let mut found_here: Vec<NodeId> = Vec::new();
                for trail in &level {
                    let end = trail.last().map(|(_, n)| *n).unwrap_or(start);
                    if done.contains(&end) || !self.node_fits(end, np, nreq, &row) {
                        continue;
                    }
                    if kind == Shortest::One && found_here.contains(&end) {
                        continue;
                    }
                    found_here.push(end);
                    let mut r = row.clone();
                    let rels: Vec<RelId> = trail.iter().map(|(r, _)| *r).collect();
                    if let Some(v) = &rp.var {
                        r.insert(v.clone(), Value::List(rels.iter().map(|x| Value::Rel(*x)).collect()));
                    }
                    if let Some(v) = &np.var {
                        r.insert(v.clone(), Value::Node(end));
                    }
                    if let Some(v) = &pat.var {
                        let mut nodes = vec![start];
                        nodes.extend(trail.iter().map(|(_, n)| *n));
                        r.insert(v.clone(), Value::Path(Path { nodes, rels: rels.clone() }));
                    }
                    out.push((r, rels));
                }
                done.extend(found_here);
            }
            if max.is_some_and(|m| len >= m) {
                break;
            }
            let mut next_level = Vec::new();
            for trail in &level {
                let end = trail.last().map(|(_, n)| *n).unwrap_or(start);
                for (rid, next) in self.neighbours(end, rp) {
                    if used.contains(&rid) || trail.iter().any(|(r, _)| *r == rid) || !self.rel_ok(rid, rp, rreq) {
                        continue;
                    }
                    // Only shortest routes: never reach a node later than it was first reached.
                    match dist.get(&next) {
                        Some(d) if *d < len + 1 => continue,
                        Some(_) => {}
                        None => {
                            dist.insert(next, len + 1);
                        }
                    }
                    self.count_step()?;
                    let mut t = trail.clone();
                    t.push((rid, next));
                    next_level.push(t);
                }
            }
            level = next_level;
            len += 1;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &self,
        pat: &Pattern,
        reqs: &[(PropReq, PropReq)],
        i: usize,
        at: NodeId,
        row: Row,
        acc: PathAcc,
        used: &mut HashSet<RelId>,
        out: &mut Vec<(Row, Vec<RelId>)>,
    ) -> Result<()> {
        if i == pat.steps.len() {
            let mut row = row;
            if let Some(pv) = &pat.var {
                row.insert(pv.clone(), path_value(&acc));
            }
            out.push((row, acc.rels));
            return Ok(());
        }
        let (rp, np) = &pat.steps[i];
        let (rreq, nreq) = &reqs[i];
        match rp.length {
            None => {
                for (rid, next) in self.neighbours(at, rp) {
                    if used.contains(&rid) || !self.rel_ok(rid, rp, rreq) {
                        continue;
                    }
                    if let Some(v) = &rp.var {
                        match row.get(v) {
                            Some(Value::Rel(b)) if *b == rid => {}
                            Some(_) => continue,
                            None => {}
                        }
                    }
                    if !self.node_fits(next, np, nreq, &row) {
                        continue;
                    }
                    let mut r = row.clone();
                    if let Some(v) = &rp.var {
                        r.insert(v.clone(), Value::Rel(rid));
                    }
                    if let Some(v) = &np.var {
                        r.insert(v.clone(), Value::Node(next));
                    }
                    self.count_step()?;
                    let mut a = acc.clone();
                    a.rels.push(rid);
                    a.nodes.push(next);
                    used.insert(rid);
                    self.step(pat, reqs, i + 1, next, r, a, used, out)?;
                    used.remove(&rid);
                }
            }
            Some((min, max)) => {
                let min = min.unwrap_or(1) as usize;
                let max = max.map(|m| m as usize);
                self.var_length(pat, reqs, i, at, &row, &acc, min, max, used, out)?;
            }
        }
        Ok(())
    }

    /// Expands a variable-length relationship breadth first, so that
    /// shorter chains come first and chains of equal length follow the
    /// order in which their relationships were created.
    #[allow(clippy::too_many_arguments)]
    fn var_length(
        &self,
        pat: &Pattern,
        reqs: &[(PropReq, PropReq)],
        i: usize,
        start: NodeId,
        row: &Row,
        acc: &PathAcc,
        min: usize,
        max: Option<usize>,
        used: &mut HashSet<RelId>,
        out: &mut Vec<(Row, Vec<RelId>)>,
    ) -> Result<()> {
        let rp = &pat.steps[i].0;
        let rreq = &reqs[i].0;
        // Each chain is the list of (relationship, node reached) steps.
        let mut level: Vec<Vec<(RelId, NodeId)>> = vec![Vec::new()];
        let mut len = 0;
        while !level.is_empty() {
            if len >= min {
                for trail in &level {
                    let end = trail.last().map(|(_, n)| *n).unwrap_or(start);
                    self.var_length_emit(pat, reqs, i, end, trail, row, acc, used, out)?;
                }
            }
            if max.is_some_and(|m| len >= m) {
                break;
            }
            let mut next_level = Vec::new();
            for trail in &level {
                let end = trail.last().map(|(_, n)| *n).unwrap_or(start);
                for (rid, next) in self.neighbours(end, rp) {
                    if used.contains(&rid) || trail.iter().any(|(r, _)| *r == rid) || !self.rel_ok(rid, rp, rreq) {
                        continue;
                    }
                    self.count_step()?;
                    let mut t = trail.clone();
                    t.push((rid, next));
                    next_level.push(t);
                }
            }
            level = next_level;
            len += 1;
        }
        Ok(())
    }

    /// Continues matching after one complete variable-length chain.
    #[allow(clippy::too_many_arguments)]
    fn var_length_emit(
        &self,
        pat: &Pattern,
        reqs: &[(PropReq, PropReq)],
        i: usize,
        end: NodeId,
        trail: &[(RelId, NodeId)],
        row: &Row,
        acc: &PathAcc,
        used: &mut HashSet<RelId>,
        out: &mut Vec<(Row, Vec<RelId>)>,
    ) -> Result<()> {
        let (rp, np) = &pat.steps[i];
        let (_, nreq) = &reqs[i];
        if !self.node_fits(end, np, nreq, row) {
            return Ok(());
        }
        let rels: Vec<Value> = trail.iter().map(|(r, _)| Value::Rel(*r)).collect();
        match rp.var.as_ref().and_then(|v| row.get(v)) {
            Some(Value::List(l)) if *l == rels => {}
            Some(_) => return Ok(()),
            None => {}
        }
        let mut r = row.clone();
        if let Some(v) = &rp.var {
            r.insert(v.clone(), Value::List(rels));
        }
        if let Some(v) = &np.var {
            r.insert(v.clone(), Value::Node(end));
        }
        let mut a = acc.clone();
        for (rid, nid) in trail {
            a.rels.push(*rid);
            a.nodes.push(*nid);
            used.insert(*rid);
        }
        let result = self.step(pat, reqs, i + 1, end, r, a, used, out);
        for (rid, _) in trail {
            used.remove(rid);
        }
        result
    }

    /// Counts one relationship followed, against the statement's limit.
    fn count_step(&self) -> Result<()> {
        self.ctx.session.limits.step()
    }

    /// Relationships leaving `at` in the pattern's direction, with the node
    /// at their other end.
    fn neighbours(&self, at: NodeId, rp: &RelPat) -> Vec<(RelId, NodeId)> {
        let g = self.ctx.graph;
        let Some(n) = g.node(at) else { return vec![] };
        let mut v = Vec::new();
        if matches!(rp.dir, Direction::Out | Direction::Both) {
            for rid in &n.out {
                v.push((*rid, g.rel(*rid).unwrap().dst));
            }
        }
        if matches!(rp.dir, Direction::In | Direction::Both) {
            for rid in &n.inc {
                let r = g.rel(*rid).unwrap();
                if rp.dir == Direction::Both && r.src == r.dst {
                    continue; // a self-loop was already listed as outgoing
                }
                v.push((*rid, r.src));
            }
        }
        if rp.dir == Direction::Both {
            v.sort_by_key(|(r, _)| *r);
        }
        v
    }

    /// The nodes worth trying for a pattern's first node: the bound node,
    /// or those found through an index, or those with its first label, or all.
    fn node_candidates(&self, np: &NodePat, req: &PropReq, row: &Row) -> Result<Vec<NodeId>> {
        if let Some(v) = &np.var
            && let Some(bound) = row.get(v)
        {
            return match bound {
                Value::Node(id) => Ok(vec![*id]),
                Value::Null | Value::Remote(_) => Ok(vec![]),
                other => err!("variable {} is a {}, not a node", v, other.type_name()),
            };
        }
        let g = self.ctx.graph;
        for l in &np.labels {
            for (k, v) in req {
                if let Some(ids) = g.index_lookup(l, k, v) {
                    return Ok(ids);
                }
            }
        }
        if let Some(l) = np.labels.iter().min_by_key(|l| g.label_count(l)) {
            return Ok(g.nodes_with_label(l));
        }
        Ok(g.node_ids().collect())
    }

    /// Whether `nid` can stand for the node pattern, given what `row` binds.
    fn node_fits(&self, nid: NodeId, np: &NodePat, req: &PropReq, row: &Row) -> bool {
        if let Some(v) = &np.var
            && let Some(bound) = row.get(v)
        {
            if *bound != Value::Node(nid) {
                return false;
            }
        }
        self.node_ok(nid, np, req)
    }

    fn node_ok(&self, nid: NodeId, np: &NodePat, req: &PropReq) -> bool {
        // A node that is missing (a damaged graph) matches only a bare `()`.
        let Some(n) = self.ctx.graph.node(nid) else { return np.labels.is_empty() && req.is_empty() };
        np.labels.iter().all(|l| n.labels.contains(l)) && props_match(&n.props, req)
    }

    fn rel_ok(&self, rid: RelId, rp: &RelPat, req: &PropReq) -> bool {
        let Some(r) = self.ctx.graph.rel(rid) else { return false };
        (rp.types.is_empty() || rp.types.contains(&r.typ)) && props_match(&r.props, req)
    }

    fn prop_req(&self, np: &NodePat, row: &Row) -> Result<PropReq> {
        self.eval_props(np.props.as_ref(), row)
    }

    fn rel_req(&self, rp: &RelPat, row: &Row) -> Result<PropReq> {
        self.eval_props(rp.props.as_ref(), row)
    }

    fn eval_props(&self, e: Option<&crate::ast::Expr>, row: &Row) -> Result<PropReq> {
        let Some(e) = e else { return Ok(vec![]) };
        match self.ctx.eval(e, row)? {
            Value::Map(m) => Ok(m.into_iter().collect()),
            Value::Null => Ok(vec![]),
            other => err!("expected a map of properties but got {}", other.type_name()),
        }
    }
}

fn props_match(props: &BTreeMap<String, Value>, req: &PropReq) -> bool {
    req.iter().all(|(k, v)| props.get(k).is_some_and(|p| equals(p, v) == Some(true)))
}

fn path_value(acc: &PathAcc) -> Value {
    Value::Path(Path { nodes: acc.nodes.clone(), rels: acc.rels.clone() })
}
