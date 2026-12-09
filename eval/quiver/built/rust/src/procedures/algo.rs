//! Graph algorithms.

use std::collections::{BinaryHeap, HashMap, HashSet};

use super::opt_string;
use crate::err;
use crate::error::Result;
use crate::graph::{Graph, NodeId, RelId};
use crate::value::{Path, Value};

/// `algo.degree([type])`: node, in, out, total.
pub fn degree(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let typ = opt_string("algo.degree", args, 0)?;
    let counts = |rels: &std::collections::BTreeSet<u64>| {
        rels.iter().filter(|r| typ.as_ref().is_none_or(|t| g.rel(**r).unwrap().typ == *t)).count() as i64
    };
    Ok(g.node_ids()
        .map(|id| {
            let n = g.node(id).unwrap();
            let (i, o) = (counts(&n.inc), counts(&n.out));
            vec![Value::Node(id), Value::Int(i), Value::Int(o), Value::Int(i + o)]
        })
        .collect())
}

/// `algo.components()`: node, component (weakly connected, numbered from 1
/// in the order of each component's earliest node).
pub fn components(g: &Graph, _args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let mut comp: HashMap<NodeId, i64> = HashMap::new();
    let mut next = 0;
    for start in g.node_ids() {
        if comp.contains_key(&start) {
            continue;
        }
        next += 1;
        comp.insert(start, next);
        let mut stack = vec![start];
        while let Some(id) = stack.pop() {
            let n = g.node(id).unwrap();
            for r in n.out.iter().chain(n.inc.iter()) {
                let rel = g.rel(*r).unwrap();
                let other = if rel.src == id { rel.dst } else { rel.src };
                if !comp.contains_key(&other) {
                    comp.insert(other, next);
                    stack.push(other);
                }
            }
        }
    }
    Ok(g.node_ids().map(|id| vec![Value::Node(id), Value::Int(comp[&id])]).collect())
}

/// A path cost: whole while every weight is whole.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cost {
    Int(i64),
    Float(f64),
}

impl Cost {
    fn f(self) -> f64 {
        match self {
            Cost::Int(i) => i as f64,
            Cost::Float(f) => f,
        }
    }

    fn add(self, o: Cost) -> Cost {
        match (self, o) {
            (Cost::Int(a), Cost::Int(b)) => a.checked_add(b).map(Cost::Int).unwrap_or(Cost::Float(a as f64 + b as f64)),
            _ => Cost::Float(self.f() + o.f()),
        }
    }

    fn value(self) -> Value {
        match self {
            Cost::Int(i) => Value::Int(i),
            Cost::Float(f) => Value::Float(f),
        }
    }
}

/// The weight of a relationship, if it can be followed.
fn weight(g: &Graph, rel: RelId, prop: &str) -> Option<Cost> {
    match g.rel(rel)?.props.get(prop)? {
        Value::Int(i) if *i >= 0 => Some(Cost::Int(*i)),
        Value::Float(f) if *f >= 0.0 => Some(Cost::Float(*f)),
        _ => None,
    }
}

/// The result of a single-source search: for each reached node, its cost,
/// number of hops, and the relationship and node it was reached from.
struct Search {
    best: HashMap<NodeId, (Cost, usize, Option<(RelId, NodeId)>)>,
    /// Nodes in the order they were settled.
    settled: Vec<NodeId>,
}

/// Dijkstra's algorithm. Ties in cost go to fewer hops, then to whichever
/// was found first. Stops early once `target` is settled.
fn dijkstra_search(g: &Graph, from: NodeId, target: Option<NodeId>, prop: &str, both: bool) -> Search {
    #[derive(PartialEq)]
    struct Entry(f64, usize, u64, NodeId);
    impl Eq for Entry {}
    impl PartialOrd for Entry {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Entry {
        // Reversed, for a min-heap.
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            o.0.total_cmp(&self.0).then(o.1.cmp(&self.1)).then(o.2.cmp(&self.2))
        }
    }
    let mut best: HashMap<NodeId, (Cost, usize, Option<(RelId, NodeId)>)> = HashMap::new();
    let mut done: HashSet<NodeId> = HashSet::new();
    let mut settled = Vec::new();
    let mut heap = BinaryHeap::new();
    let mut seq = 0u64;
    best.insert(from, (Cost::Int(0), 0, None));
    heap.push(Entry(0.0, 0, seq, from));
    while let Some(Entry(_, _, _, id)) = heap.pop() {
        if !done.insert(id) {
            continue;
        }
        settled.push(id);
        if Some(id) == target {
            break;
        }
        let (cost, hops, _) = best[&id];
        let n = g.node(id).unwrap();
        let mut steps: Vec<(RelId, NodeId)> = n.out.iter().map(|r| (*r, g.rel(*r).unwrap().dst)).collect();
        if both {
            steps.extend(n.inc.iter().filter(|r| !n.out.contains(r)).map(|r| (*r, g.rel(*r).unwrap().src)));
            steps.sort_by_key(|(r, _)| *r);
        }
        for (rid, next) in steps {
            if done.contains(&next) {
                continue;
            }
            let Some(w) = weight(g, rid, prop) else { continue };
            let c = cost.add(w);
            let better = match best.get(&next) {
                None => true,
                Some((bc, bh, _)) => c.f() < bc.f() || (c.f() == bc.f() && hops + 1 < *bh),
            };
            if better {
                best.insert(next, (c, hops + 1, Some((rid, id))));
                seq += 1;
                heap.push(Entry(c.f(), hops + 1, seq, next));
            }
        }
    }
    best.retain(|k, _| done.contains(k));
    Search { best, settled }
}

fn node_arg(name: &str, args: &[Value], i: usize) -> Result<Option<NodeId>> {
    match &args[i] {
        Value::Node(id) => Ok(Some(*id)),
        Value::Null => Ok(None),
        other => err!("{} expected Node, not {}", name, other.type_name()),
    }
}

fn string_arg(name: &str, args: &[Value], i: usize) -> Result<String> {
    match &args[i] {
        Value::Str(s) => Ok(s.clone()),
        other => err!("{} expected String, not {}", name, other.type_name()),
    }
}

/// `algo.dijkstra(from, to, prop [, "both"])`: path, cost.
pub fn dijkstra(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let name = "algo.dijkstra";
    let (Some(from), Some(to)) = (node_arg(name, args, 0)?, node_arg(name, args, 1)?) else { return Ok(vec![]) };
    let prop = string_arg(name, args, 2)?;
    let both = direction_arg(name, args, 3)?;
    let search = dijkstra_search(g, from, Some(to), &prop, both);
    let Some((cost, _, _)) = search.best.get(&to) else { return Ok(vec![]) };
    let mut nodes = vec![to];
    let mut rels = Vec::new();
    let mut at = to;
    while let Some((_, _, Some((rid, prev)))) = search.best.get(&at) {
        rels.push(*rid);
        nodes.push(*prev);
        at = *prev;
    }
    nodes.reverse();
    rels.reverse();
    Ok(vec![vec![Value::Path(Path { nodes, rels }), cost.value()]])
}

/// `algo.distances(from, prop [, "both"])`: node, cost for every reachable
/// node, cheapest first, then in node order.
pub fn distances(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let name = "algo.distances";
    let Some(from) = node_arg(name, args, 0)? else { return Ok(vec![]) };
    let prop = string_arg(name, args, 1)?;
    let both = direction_arg(name, args, 2)?;
    let search = dijkstra_search(g, from, None, &prop, both);
    let mut found: Vec<(NodeId, Cost)> = search.settled.iter().map(|id| (*id, search.best[id].0)).collect();
    found.sort_by(|a, b| a.1.f().total_cmp(&b.1.f()).then(a.0.cmp(&b.0)));
    Ok(found.into_iter().map(|(id, c)| vec![Value::Node(id), c.value()]).collect())
}

/// The optional direction argument: `"both"` to ignore direction.
fn direction_arg(name: &str, args: &[Value], i: usize) -> Result<bool> {
    match opt_string(name, args, i)?.map(|s| s.to_ascii_lowercase()) {
        None => Ok(false),
        Some(s) if s == "both" => Ok(true),
        Some(s) if s == "out" || s == "outgoing" => Ok(false),
        Some(s) => err!("{}: unknown direction \"{}\"", name, s),
    }
}

/// `algo.pagerank(iterations, damping)`: node, score, highest first.
pub fn pagerank(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let iterations = match &args[0] {
        Value::Int(i) if *i >= 0 => *i as usize,
        _ => return err!("algo.pagerank iterations must be a non-negative integer"),
    };
    let damping = match args[1].as_f64() {
        Some(d) if (0.0..=1.0).contains(&d) => d,
        _ => return err!("algo.pagerank damping must be between 0 and 1"),
    };
    let ids: Vec<NodeId> = g.node_ids().collect();
    let n = ids.len();
    if n == 0 {
        return Ok(vec![]);
    }
    let pos: HashMap<NodeId, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let out_deg: Vec<usize> = ids.iter().map(|id| g.node(*id).unwrap().out.len()).collect();
    let mut score = vec![1.0 / n as f64; n];
    for _ in 0..iterations {
        let dangling: f64 = (0..n).filter(|i| out_deg[*i] == 0).map(|i| score[i]).sum();
        let mut next = vec![(1.0 - damping) / n as f64 + damping * dangling / n as f64; n];
        for (i, id) in ids.iter().enumerate() {
            let mut incoming = 0.0;
            for r in &g.node(*id).unwrap().inc {
                let src = pos[&g.rel(*r).unwrap().src];
                incoming += score[src] / out_deg[src] as f64;
            }
            next[i] += damping * incoming;
        }
        score = next;
    }
    let mut rows: Vec<(NodeId, f64)> = ids.into_iter().zip(score).collect();
    rows.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    Ok(rows.into_iter().map(|(id, s)| vec![Value::Node(id), Value::Float(s)]).collect())
}

/// `algo.triangles()`: node, triangles (relationships taken as undirected,
/// without duplicates or loops).
pub fn triangles(g: &Graph, _args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let mut adj: HashMap<NodeId, std::collections::BTreeSet<NodeId>> = HashMap::new();
    for rid in g.rel_ids() {
        let r = g.rel(rid).unwrap();
        if r.src != r.dst {
            adj.entry(r.src).or_default().insert(r.dst);
            adj.entry(r.dst).or_default().insert(r.src);
        }
    }
    let empty = std::collections::BTreeSet::new();
    Ok(g.node_ids()
        .map(|id| {
            let nb = adj.get(&id).unwrap_or(&empty);
            let mut count = 0;
            for a in nb {
                for b in nb.range(a + 1..) {
                    if adj.get(a).is_some_and(|s| s.contains(b)) {
                        count += 1;
                    }
                }
            }
            vec![Value::Node(id), Value::Int(count)]
        })
        .collect())
}

/// Relationships of one type, as (rel, from, to), in creation order.
fn typed_edges(g: &Graph, typ: &str) -> Vec<(RelId, NodeId, NodeId)> {
    g.rel_ids()
        .filter_map(|id| {
            let r = g.rel(id).unwrap();
            (r.typ == typ).then_some((id, r.src, r.dst))
        })
        .collect()
}

/// A topological order of all nodes along relationships of one type (the
/// earliest-created available node first), or the cycle that prevents one.
fn topo_order(g: &Graph, name: &str, typ: &str) -> Result<Vec<NodeId>> {
    let edges = typed_edges(g, typ);
    let mut indeg: HashMap<NodeId, usize> = g.node_ids().map(|id| (id, 0)).collect();
    let mut succ: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    for (_, a, b) in &edges {
        *indeg.get_mut(b).unwrap() += 1;
        succ.entry(*a).or_default().push(*b);
    }
    let mut ready: std::collections::BTreeSet<NodeId> =
        indeg.iter().filter(|(_, d)| **d == 0).map(|(id, _)| *id).collect();
    let mut order = Vec::with_capacity(indeg.len());
    while let Some(id) = ready.pop_first() {
        order.push(id);
        for next in succ.get(&id).into_iter().flatten() {
            let d = indeg.get_mut(next).unwrap();
            *d -= 1;
            if *d == 0 {
                ready.insert(*next);
            }
        }
    }
    if order.len() < indeg.len() {
        let cycle = find_cycles(g, typ, true).into_iter().next().expect("a cycle exists");
        return err!(
            "{} found a cycle: {}",
            name,
            cycle.nodes.iter().map(|n| format!("n{}", n)).collect::<Vec<_>>().join(" -> ")
        );
    }
    Ok(order)
}

/// `algo.toposort(type)`: node, position.
pub fn toposort(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let typ = string_arg("algo.toposort", args, 0)?;
    let order = topo_order(g, "algo.toposort", &typ)?;
    Ok(order.into_iter().enumerate().map(|(i, id)| vec![Value::Node(id), Value::Int(i as i64 + 1)]).collect())
}

/// `algo.layers(type)`: node, layer (1 + the highest layer pointing at it).
pub fn layers(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let typ = string_arg("algo.layers", args, 0)?;
    let order = topo_order(g, "algo.layers", &typ)?;
    let mut preds: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
    for (_, a, b) in typed_edges(g, &typ) {
        preds.entry(b).or_default().push(a);
    }
    let mut layer: HashMap<NodeId, i64> = HashMap::new();
    for id in order {
        let l = preds.get(&id).into_iter().flatten().map(|p| layer[p]).max().unwrap_or(0) + 1;
        layer.insert(id, l);
    }
    Ok(g.node_ids().map(|id| vec![Value::Node(id), Value::Int(layer[&id])]).collect())
}

/// Every simple directed cycle along relationships of one type, each
/// starting at its earliest node; shortest first, then by start node and
/// relationship order. With `first_only`, stops after finding the cycles
/// of the shortest length from the first start node that has any.
fn find_cycles(g: &Graph, typ: &str, first_only: bool) -> Vec<Path> {
    let mut out_edges: HashMap<NodeId, Vec<(RelId, NodeId)>> = HashMap::new();
    for (rid, a, b) in typed_edges(g, typ) {
        out_edges.entry(a).or_default().push((rid, b));
    }
    let mut cycles: Vec<Path> = Vec::new();
    for start in g.node_ids() {
        if !out_edges.contains_key(&start) {
            continue;
        }
        // Depth-first search over nodes later than `start`.
        let mut stack: Vec<(NodeId, usize)> = vec![(start, 0)];
        let mut nodes = vec![start];
        let mut rels: Vec<RelId> = Vec::new();
        let mut on_path: HashSet<NodeId> = HashSet::from([start]);
        while let Some((at, i)) = stack.pop() {
            let edges = out_edges.get(&at).map(|v| v.as_slice()).unwrap_or(&[]);
            if i >= edges.len() {
                if at != start {
                    on_path.remove(&at);
                    nodes.pop();
                    rels.pop();
                }
                continue;
            }
            stack.push((at, i + 1));
            let (rid, next) = edges[i];
            if next == start {
                let mut ns = nodes.clone();
                ns.push(start);
                let mut rs = rels.clone();
                rs.push(rid);
                cycles.push(Path { nodes: ns, rels: rs });
            } else if next > start && !on_path.contains(&next) {
                on_path.insert(next);
                nodes.push(next);
                rels.push(rid);
                stack.push((next, 0));
            }
        }
        if first_only && !cycles.is_empty() {
            break;
        }
    }
    cycles.sort_by(|a, b| a.rels.len().cmp(&b.rels.len()).then(a.nodes[0].cmp(&b.nodes[0])).then(a.rels.cmp(&b.rels)));
    cycles
}

/// `algo.cycles(type)`: cycle.
pub fn cycles(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let typ = string_arg("algo.cycles", args, 0)?;
    Ok(find_cycles(g, &typ, false).into_iter().map(|p| vec![Value::Path(p)]).collect())
}

/// Nodes one step from `id` along relationships of `typ` (any if `None`)
/// in the given directions; not `id` itself.
fn neighbours(g: &Graph, id: NodeId, typ: Option<&str>, out: bool, inc: bool) -> std::collections::BTreeSet<NodeId> {
    let mut set = std::collections::BTreeSet::new();
    let Some(n) = g.node(id) else { return set };
    let ok = |r: &RelId| typ.is_none_or(|t| g.rel(*r).unwrap().typ == t);
    if out {
        set.extend(n.out.iter().filter(|r| ok(r)).map(|r| g.rel(*r).unwrap().dst));
    }
    if inc {
        set.extend(n.inc.iter().filter(|r| ok(r)).map(|r| g.rel(*r).unwrap().src));
    }
    set.remove(&id);
    set
}

/// `algo.bfs(start, depth [, type [, "out" | "in"]])`: node, distance.
pub fn bfs(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let name = "algo.bfs";
    let Some(start) = node_arg(name, args, 0)? else { return Ok(vec![]) };
    let depth = match &args[1] {
        Value::Int(d) if *d >= 0 => *d as usize,
        _ => return err!("algo.bfs depth must be a non-negative integer"),
    };
    let typ = opt_string(name, args, 2)?;
    let (out, inc) = match opt_string(name, args, 3)?.map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("both") => (true, true),
        Some("out") | Some("outgoing") => (true, false),
        Some("in") | Some("incoming") => (false, true),
        Some(other) => return err!("{}: unknown direction \"{}\"", name, other),
    };
    let mut dist: HashMap<NodeId, usize> = HashMap::from([(start, 0)]);
    let mut frontier = vec![start];
    for d in 1..=depth {
        let mut next = Vec::new();
        for id in &frontier {
            for nb in neighbours(g, *id, typ.as_deref(), out, inc) {
                if let std::collections::hash_map::Entry::Vacant(e) = dist.entry(nb) {
                    e.insert(d);
                    next.push(nb);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        frontier = next;
    }
    let mut found: Vec<(NodeId, usize)> = dist.into_iter().collect();
    found.sort_by_key(|(id, d)| (*d, *id));
    Ok(found.into_iter().map(|(id, d)| vec![Value::Node(id), Value::Int(d as i64)]).collect())
}

/// The neighbours two nodes share, and all the neighbours of either.
fn shared(g: &Graph, a: NodeId, b: NodeId) -> (Vec<NodeId>, usize) {
    let (na, nb) = (neighbours(g, a, None, true, true), neighbours(g, b, None, true, true));
    (na.intersection(&nb).copied().collect(), na.union(&nb).count())
}

fn jaccard_of(g: &Graph, a: NodeId, b: NodeId) -> f64 {
    let (common, either) = shared(g, a, b);
    if either == 0 { 0.0 } else { common.len() as f64 / either as f64 }
}

/// `algo.common(a, b)`: node, for each node next to both.
pub fn common(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let name = "algo.common";
    let (Some(a), Some(b)) = (node_arg(name, args, 0)?, node_arg(name, args, 1)?) else { return Ok(vec![]) };
    Ok(shared(g, a, b).0.into_iter().map(|id| vec![Value::Node(id)]).collect())
}

/// `algo.jaccard(a, b)`: score.
pub fn jaccard(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let name = "algo.jaccard";
    let (Some(a), Some(b)) = (node_arg(name, args, 0)?, node_arg(name, args, 1)?) else { return Ok(vec![]) };
    Ok(vec![vec![Value::Float(jaccard_of(g, a, b))]])
}

/// `algo.similar(a, n)`: node, score for the `n` most similar other nodes.
pub fn similar(g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
    let name = "algo.similar";
    let Some(a) = node_arg(name, args, 0)? else { return Ok(vec![]) };
    let n = match &args[1] {
        Value::Int(n) if *n >= 0 => *n as usize,
        _ => return err!("algo.similar count must be a non-negative integer"),
    };
    let mut scored: Vec<(NodeId, f64)> =
        g.node_ids().filter(|id| *id != a).map(|id| (id, jaccard_of(g, a, id))).filter(|(_, s)| *s > 0.0).collect();
    scored.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
    scored.truncate(n);
    Ok(scored.into_iter().map(|(id, s)| vec![Value::Node(id), Value::Float(s)]).collect())
}
