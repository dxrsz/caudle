//! Procedures, called with `CALL name(args) YIELD columns`.
//!
//! Each procedure declares its output columns and produces rows of values
//! from the graph and its (already evaluated) arguments.

mod algo;
mod text;

use crate::err;
use crate::error::Result;
use crate::graph::Graph;
use crate::value::Value;

pub struct Procedure {
    pub name: &'static str,
    pub columns: &'static [&'static str],
    pub min_args: usize,
    pub max_args: usize,
    pub run: fn(&Graph, &[Value]) -> Result<Vec<Vec<Value>>>,
}

const PROCEDURES: &[Procedure] = &[
    Procedure {
        name: "algo.degree",
        columns: &["node", "in", "out", "total"],
        min_args: 0,
        max_args: 1,
        run: algo::degree,
    },
    Procedure {
        name: "algo.components",
        columns: &["node", "component"],
        min_args: 0,
        max_args: 0,
        run: algo::components,
    },
    Procedure { name: "algo.dijkstra", columns: &["path", "cost"], min_args: 3, max_args: 4, run: algo::dijkstra },
    Procedure { name: "algo.pagerank", columns: &["node", "score"], min_args: 2, max_args: 2, run: algo::pagerank },
    Procedure {
        name: "algo.triangles",
        columns: &["node", "triangles"],
        min_args: 0,
        max_args: 0,
        run: algo::triangles,
    },
    Procedure { name: "algo.toposort", columns: &["node", "position"], min_args: 1, max_args: 1, run: algo::toposort },
    Procedure { name: "algo.layers", columns: &["node", "layer"], min_args: 1, max_args: 1, run: algo::layers },
    Procedure { name: "algo.cycles", columns: &["cycle"], min_args: 1, max_args: 1, run: algo::cycles },
    Procedure { name: "algo.bfs", columns: &["node", "distance"], min_args: 2, max_args: 4, run: algo::bfs },
    Procedure { name: "algo.common", columns: &["node"], min_args: 2, max_args: 2, run: algo::common },
    Procedure { name: "algo.jaccard", columns: &["score"], min_args: 2, max_args: 2, run: algo::jaccard },
    Procedure { name: "algo.similar", columns: &["node", "score"], min_args: 2, max_args: 2, run: algo::similar },
    Procedure { name: "text.search", columns: &["node", "score"], min_args: 1, max_args: 2, run: text::search },
    Procedure { name: "algo.distances", columns: &["node", "cost"], min_args: 2, max_args: 3, run: algo::distances },
];

/// The names of every procedure.
pub fn names() -> impl Iterator<Item = &'static str> {
    PROCEDURES.iter().map(|p| p.name)
}

pub fn lookup(name: &str) -> Result<&'static Procedure> {
    match PROCEDURES.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
        Some(p) => Ok(p),
        None => err!("unknown procedure {}", name),
    }
}

impl Procedure {
    pub fn call(&self, g: &Graph, args: &[Value]) -> Result<Vec<Vec<Value>>> {
        if args.len() < self.min_args || args.len() > self.max_args {
            return if self.min_args == self.max_args {
                err!("{} takes {} argument{}", self.name, self.min_args, if self.min_args == 1 { "" } else { "s" })
            } else {
                err!("{} takes {} to {} arguments", self.name, self.min_args, self.max_args)
            };
        }
        (self.run)(g, args)
    }

    pub fn column(&self, name: &str) -> Result<usize> {
        match self.columns.iter().position(|c| *c == name) {
            Some(i) => Ok(i),
            None => err!("{} has no column {}", self.name, name),
        }
    }
}

/// An optional text argument, such as a relationship type filter.
pub(crate) fn opt_string(proc_name: &str, args: &[Value], i: usize) -> Result<Option<String>> {
    match args.get(i) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Str(s)) => Ok(Some(s.clone())),
        Some(other) => err!("{} expected String, not {}", proc_name, other.type_name()),
    }
}
