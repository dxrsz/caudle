// The starting program for the `amend` task, in Rust.
use std::collections::HashSet;
use std::io::Read;

struct Order {
    id: String,
    price: i64,
    qty: i64,
}

#[derive(Default)]
struct Book {
    bids: Vec<Order>,
    asks: Vec<Order>,
    used: HashSet<String>,
    trades: i64,
    volume: i64,
    notional: i128,
}

fn valid_number(s: &str) -> bool {
    !s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<i64>().map_or(false, |n| n > 0)
}

/// Position of the resting order an incoming order at `price` trades with first.
fn best_match(resting: &[Order], buying: bool, price: i64) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, o) in resting.iter().enumerate() {
        if (buying && o.price > price) || (!buying && o.price < price) {
            continue;
        }
        let better = match best {
            None => true,
            Some(b) => (buying && o.price < resting[b].price) || (!buying && o.price > resting[b].price),
        };
        if better {
            best = Some(i);
        }
    }
    best
}

fn place(book: &mut Book, out: &mut Vec<String>, buying: bool, id: &str, price: i64, quantity: i64) {
    book.used.insert(id.to_string());
    let mut qty = quantity;
    while qty > 0 {
        let resting = if buying { &mut book.asks } else { &mut book.bids };
        let Some(at) = best_match(resting, buying, price) else { break };
        let t = qty.min(resting[at].qty);
        let (other, at_price) = (resting[at].id.clone(), resting[at].price);
        if buying {
            out.push(format!("TRADE {id} {other} {at_price} {t}"));
        } else {
            out.push(format!("TRADE {other} {id} {at_price} {t}"));
        }
        resting[at].qty -= t;
        if resting[at].qty == 0 {
            resting.remove(at);
        }
        book.trades += 1;
        book.volume += t;
        book.notional += (t as i128) * (at_price as i128);
        qty -= t;
    }
    if qty > 0 {
        let rest = Order { id: id.to_string(), price, qty };
        if buying { book.bids.push(rest) } else { book.asks.push(rest) }
    }
}

fn cancel(book: &mut Book, out: &mut Vec<String>, id: &str) {
    for side in [&mut book.bids, &mut book.asks] {
        if let Some(at) = side.iter().position(|o| o.id == id) {
            let o = side.remove(at);
            out.push(format!("CANCELLED {id} {}", o.qty));
            return;
        }
    }
    out.push(format!("NOTFOUND {id}"));
}

fn print_levels(out: &mut Vec<String>, title: &str, orders: &[Order], descending: bool) {
    out.push(title.to_string());
    let mut prices: Vec<i64> = orders.iter().map(|o| o.price).collect();
    prices.sort();
    prices.dedup();
    if descending {
        prices.reverse();
    }
    for p in prices {
        let level: Vec<&Order> = orders.iter().filter(|o| o.price == p).collect();
        out.push(format!("{p} {} {}", level.iter().map(|o| o.qty).sum::<i64>(), level.len()));
    }
}

fn print_top(book: &Book, out: &mut Vec<String>) {
    let bid = book.bids.iter().map(|o| o.price).max().map_or("-".to_string(), |p| p.to_string());
    let ask = book.asks.iter().map(|o| o.price).min().map_or("-".to_string(), |p| p.to_string());
    out.push(format!("TOP {bid} {ask}"));
}

/// Handles one input line. Returns false when the line is rejected.
fn handle(book: &mut Book, out: &mut Vec<String>, f: &[&str]) -> bool {
    match (f[0], f.len()) {
        ("BUY" | "SELL", 4) => {
            if !valid_number(f[2]) || !valid_number(f[3]) || book.used.contains(f[1]) {
                return false;
            }
            place(book, out, f[0] == "BUY", f[1], f[2].parse().unwrap(), f[3].parse().unwrap());
            true
        }
        ("CANCEL", 2) => {
            cancel(book, out, f[1]);
            true
        }
        ("BOOK", 1) => {
            print_levels(out, "BIDS", &book.bids, true);
            print_levels(out, "ASKS", &book.asks, false);
            true
        }
        ("TOP", 1) => {
            print_top(book, out);
            true
        }
        _ => false,
    }
}

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let mut book = Book::default();
    let mut out = Vec::new();
    for (n, line) in input.lines().enumerate() {
        let f: Vec<&str> = line.split(' ').filter(|x| !x.is_empty()).collect();
        if f.is_empty() {
            continue;
        }
        if !handle(&mut book, &mut out, &f) {
            out.push(format!("REJECT {}", n + 1));
        }
    }
    out.push(format!(
        "SUMMARY trades={} volume={} notional={} resting={}",
        book.trades,
        book.volume,
        book.notional,
        book.bids.len() + book.asks.len()
    ));
    println!("{}", out.join("\n"));
}
