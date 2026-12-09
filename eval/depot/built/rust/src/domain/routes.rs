//! Places, roads between them, and the shortest way from one to another.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap};

use super::Depot;
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone)]
pub struct Place {
    pub code: String,
    pub name: String,
}

/// A way between places: the places in order and the distance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub places: Vec<String>,
    pub km: i64,
}

/// Place codes are 1 to 8 capital letters or digits.
pub fn valid_place_code(s: &str) -> bool {
    (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

impl Depot {
    pub fn place(&self, code: &str) -> Result<&Place> {
        match self.places.get(code) {
            Some(p) => Ok(p),
            None => fail!("no place {code}"),
        }
    }

    pub fn add_place(&mut self, code: &str, name: String) -> Result<()> {
        if !valid_place_code(code) {
            fail!("invalid place code {code}");
        }
        if self.places.contains_key(code) {
            fail!("place {code} already exists");
        }
        self.made(code.to_string());
        self.places.insert(code.to_string(), Place { code: code.to_string(), name });
        Ok(())
    }

    /// Joins two places; a road already between them takes the new length.
    pub fn add_road(&mut self, a: &str, b: &str, km: i64) -> Result<()> {
        self.place(a)?;
        self.place(b)?;
        if a == b {
            fail!("a road must join two places");
        }
        self.roads.remove(&(b.to_string(), a.to_string()));
        self.roads.insert((a.to_string(), b.to_string()), km);
        Ok(())
    }

    fn neighbours(&self) -> HashMap<&str, Vec<(&str, i64)>> {
        let mut n: HashMap<&str, Vec<(&str, i64)>> = HashMap::new();
        for ((a, b), km) in &self.roads {
            n.entry(a.as_str()).or_default().push((b.as_str(), *km));
            n.entry(b.as_str()).or_default().push((a.as_str(), *km));
        }
        n
    }

    /// The shortest way between two places. Of equally short ways, the one
    /// through fewest places wins, then the earliest alphabetically.
    pub fn route(&self, from: &str, to: &str) -> Result<Route> {
        self.place(from)?;
        self.place(to)?;
        let nbrs = self.neighbours();
        // Dijkstra on (distance, places, path): each extends its prefix, so
        // the first time a place comes off the heap it is by its best way.
        let mut heap = BinaryHeap::new();
        let mut done: BTreeSet<&str> = BTreeSet::new();
        heap.push(Reverse((0i64, 1usize, vec![from])));
        while let Some(Reverse((km, hops, path))) = heap.pop() {
            let here = *path.last().expect("non-empty");
            if !done.insert(here) {
                continue;
            }
            if here == to {
                return Ok(Route { places: path.iter().map(|s| s.to_string()).collect(), km });
            }
            for (next, d) in nbrs.get(here).into_iter().flatten() {
                if !done.contains(next) {
                    let mut p = path.clone();
                    p.push(next);
                    heap.push(Reverse((km + d, hops + 1, p)));
                }
            }
        }
        fail!("no route from {from} to {to}")
    }
}
