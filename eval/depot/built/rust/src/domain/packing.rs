//! Packing orders into cartons.

use super::Depot;
use super::order::Order;
use crate::error::Result;
use crate::fail;

#[derive(Debug, Clone)]
pub struct Carton {
    pub code: String,
    /// Length, width and height in millimetres.
    pub size: [i64; 3],
    pub max_grams: i64,
}

fn volume(s: [i64; 3]) -> i64 {
    s[0] * s[1] * s[2]
}

fn sorted(mut s: [i64; 3]) -> [i64; 3] {
    s.sort();
    s
}

impl Carton {
    pub fn volume(&self) -> i64 {
        volume(self.size)
    }

    /// Whether an item of this size could go in, turned any way.
    pub fn takes(&self, size: [i64; 3]) -> bool {
        let (a, b) = (sorted(size), sorted(self.size));
        a.iter().zip(b.iter()).all(|(x, y)| x <= y)
    }
}

/// A carton being filled.
#[derive(Debug, Clone)]
pub struct Packed {
    pub carton: Carton,
    /// SKUs and quantities, in the order they went in.
    pub contents: Vec<(String, i64)>,
    pub grams: i64,
    pub volume: i64,
}

impl Packed {
    /// How full by volume, as a whole percentage rounded down.
    pub fn percent_full(&self) -> i64 {
        let v = self.carton.volume();
        if v == 0 { 0 } else { self.volume * 100 / v }
    }
}

/// Carton codes are 1 to 12 capital letters or digits.
pub fn valid_carton_code(s: &str) -> bool {
    (1..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

impl Depot {
    pub fn add_carton(&mut self, c: Carton) -> Result<()> {
        if !valid_carton_code(&c.code) {
            fail!("invalid carton code {}", c.code);
        }
        if self.cartons.contains_key(&c.code) {
            fail!("carton {} already exists", c.code);
        }
        self.made(c.code.clone());
        self.cartons.insert(c.code.clone(), c);
        Ok(())
    }

    /// Packs what is reserved on an order: largest items first, each into
    /// the first carton started with room, else a new carton, the smallest
    /// that holds it.
    pub fn pack_order(&self, o: &Order) -> Result<Vec<Packed>> {
        let mut units: Vec<(i64, i64, String, [i64; 3])> = Vec::new();
        for r in o.lines.iter().flat_map(|l| l.reservations.iter()) {
            let p = self.product(&r.sku)?;
            for _ in 0..r.qty {
                units.push((volume(p.size), p.weight, p.sku.clone(), p.size));
            }
        }
        units.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        let mut types: Vec<&Carton> = self.cartons.values().collect();
        types.sort_by_key(|c| (c.volume(), c.code.clone()));

        let mut packed: Vec<Packed> = Vec::new();
        for (vol, grams, sku, size) in units {
            let room = packed.iter_mut().find(|p| {
                p.carton.takes(size) && p.volume + vol <= p.carton.volume() && p.grams + grams <= p.carton.max_grams
            });
            let p = match room {
                Some(p) => p,
                None => {
                    let Some(c) = types.iter().find(|c| c.takes(size) && grams <= c.max_grams && vol <= c.volume())
                    else {
                        fail!("{sku} fits no carton");
                    };
                    packed.push(Packed { carton: (*c).clone(), contents: Vec::new(), grams: 0, volume: 0 });
                    packed.last_mut().expect("just pushed")
                }
            };
            p.grams += grams;
            p.volume += vol;
            match p.contents.iter_mut().find(|(s, _)| *s == sku) {
                Some(e) => e.1 += 1,
                None => p.contents.push((sku, 1)),
            }
        }
        Ok(packed)
    }
}
