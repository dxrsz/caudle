//! `help`: what each command is for, how it is written, and an example.
//!
//! Usage lines come from the command table, so help and `error: usage:`
//! always agree; the descriptions and examples are kept here.

use super::{Output, Registry};
use crate::error::Result;
use crate::fail;
use crate::table::{Align::*, Table};

/// What each command group (first word) is for.
const PURPOSES: &[(&str, &str)] = &[
    ("audit", "the log of every change: list it, count it"),
    ("begin", "start a transaction"),
    ("bill", "suppliers' bills: match, release, pay"),
    ("bin", "storage bins in warehouses"),
    ("budget", "monthly budgets for income and expense accounts"),
    ("calendar", "print a month with weekends and holidays marked"),
    ("carrier", "carriers and their delivery rates"),
    ("carton", "cartons for packing orders"),
    ("category", "product categories"),
    ("check", "check the books agree with themselves"),
    ("commission", "the sales reps' commission plan"),
    ("commit", "end a transaction, keeping what it did"),
    ("config", "settings"),
    ("count", "stock counts (stocktakes)"),
    ("currency", "currencies and exchange rates"),
    ("customer", "customers: add, change, merge, balances"),
    ("dashboard", "the state of the business at a glance"),
    ("date", "the business date"),
    ("debug", "support tools that change stored numbers directly"),
    ("define", "define a macro (a new command made of script lines)"),
    ("discount", "discount codes"),
    ("dunning", "chase overdue invoices"),
    ("echo", "print words"),
    ("errors", "error codes: list, explain, count"),
    ("export", "export records as CSV or JSON"),
    ("find", "search records with conditions"),
    ("help", "this help"),
    ("holiday", "holidays (days that are not working days)"),
    ("if", "run lines only when a condition is true"),
    ("import", "import records from CSV"),
    ("invoice", "invoices"),
    ("job", "scheduled jobs"),
    ("kit", "kits: products made of other products"),
    ("ledger", "the general ledger: accounts, postings, journal"),
    ("let", "set a script variable"),
    ("login", "change the user typing"),
    ("lot", "trace where a lot went"),
    ("macro", "list macros"),
    ("note", "notes on records"),
    ("notify", "notification rules"),
    ("order", "customer orders, from draft to shipped"),
    ("outbox", "messages made by notifications and dunning"),
    ("payment", "payments received"),
    ("period", "accounting periods"),
    ("picklist", "what to fetch from bins for an order"),
    ("place", "places for routes"),
    ("po", "purchase orders"),
    ("price", "tier prices, quantity breaks, price history"),
    ("print", "print an expression, or an invoice or order through a template"),
    ("product", "products"),
    ("promo", "automatic promotions"),
    ("quote", "quotations to customers"),
    ("redo", "put back what undo took away"),
    ("rep", "sales reps"),
    ("repeat", "run lines a number of times"),
    ("report", "reports"),
    ("return", "returns and credit notes"),
    ("road", "roads between places"),
    ("rollback", "end a transaction, taking back what it did"),
    ("route", "the shortest route between places"),
    ("search", "search products and customers by words"),
    ("snapshot", "save, restore and compare copies of everything"),
    ("standing", "standing (repeating) orders"),
    ("statement", "a customer's statement of account"),
    ("stock", "stock on hand, lots and bins"),
    ("summarize", "group records and add them up"),
    ("supplier", "suppliers"),
    ("tag", "tags on records"),
    ("taxclass", "tax classes"),
    ("template", "define a document template"),
    ("transfer", "transfers of stock between warehouses, which take time"),
    ("undo", "take back the last change"),
    ("user", "users and roles"),
    ("version", "print the version"),
    ("warehouse", "warehouses"),
    ("while", "run lines while a condition is true"),
    ("year", "financial years: close them"),
];

/// Commands the interpreter runs itself, which are not in the command table:
/// (name, usage, description, example).
const KEYWORDS: &[(&str, &str, &str, &str)] = &[
    ("let", "let NAME = EXPRESSION", "Set a script variable to an expression's value.", "let n = 3 * 4"),
    (
        "print",
        "print EXPRESSION",
        "Print an expression's value, or an invoice or order through a template.",
        "print onhand(\"MAIN\", \"WID-1\")",
    ),
    ("undo", "undo", "Take back the last change, or the last transaction.", "undo"),
    ("redo", "redo", "Put back what the last undo took away.", "redo"),
    ("login", "login NAME", "Make a user the one typing.", "login sam"),
    ("begin", "begin", "Start a transaction.", "begin"),
    ("commit", "commit", "End a transaction, keeping it if every command in it succeeded.", "commit"),
    ("rollback", "rollback", "End a transaction, taking back everything it did.", "rollback"),
    (
        "if",
        "if EXPRESSION",
        "Run the lines up to else or end only when the condition is true.",
        "if total(\"O0001\") > 100",
    ),
    ("repeat", "repeat N", "Run the lines up to end N times, with $i counting from 1.", "repeat 3"),
    ("while", "while EXPRESSION", "Run the lines up to end while the condition is true.", "while n < 10"),
    (
        "define",
        "define NAME [PARAMETERS...]",
        "Define a macro: a new command made of the lines up to end.",
        "define restock sku qty",
    ),
    ("macro list", "macro list", "List the macros defined.", "macro list"),
    (
        "help",
        "help [WORD [WORD]] | help search TEXT",
        "Show what commands there are and how to use them.",
        "help order confirm",
    ),
];

/// Commands covered by another help entry.
const HIDDEN: &[&str] = &["print invoice", "print order"];

/// (description, example) for each command in the table.
fn about(name: &str) -> (&'static str, &'static str) {
    match name {
        "audit count" => ("Show how many changes the audit log holds.", "audit count"),
        "audit list" => {
            ("List recorded changes, the last few or those matching text.", "audit list last 5 match order")
        }
        "bill add" => (
            "Record a supplier's bill for a purchase order, matched against what arrived.",
            "bill add S001 PO0001 WW-881 66.00",
        ),
        "bill list" => ("List suppliers' bills, all or one supplier's.", "bill list S001"),
        "bill pay" => ("Pay an approved bill.", "bill pay BILL-0001"),
        "bill release" => ("Approve a bill on hold.", "bill release BILL-0001"),
        "supplier balance" => ("Show what is owed to a supplier.", "supplier balance S001"),
        "bin add" => ("Add a storage bin to a warehouse.", "bin add MAIN A-01-1"),
        "budget copy" => ("Copy every budget from one month to another.", "budget copy 2025-01 2025-02"),
        "budget set" => ("Set an account's budget for a month.", "budget set 4000 2025-01 1000"),
        "report budget" => {
            ("Compare budgets with what happened, for a month or several.", "report budget 2025-01 2025-03")
        }
        "calendar" => ("Print a month, marking weekends and holidays.", "calendar 2025-04"),
        "carrier add" => ("Add a carrier.", "carrier add POST \"Royal Post\""),
        "carrier rate" => {
            ("Set a carrier's price for parcels up to a weight to a zone.", "carrier rate POST local 2000 3.95")
        }
        "carton add" => ("Define a carton for packing.", "carton add SMALL 300 200 150 5000"),
        "carton list" => ("List the cartons.", "carton list"),
        "category add" => ("Add a product category, optionally inside another.", "category add tools Tools hardware"),
        "category remove" => ("Remove an empty category.", "category remove tools"),
        "category tree" => ("Show the categories as a tree.", "category tree"),
        "check" => ("Check that the books agree with themselves.", "check"),
        "commission plan" => ("Set the commission plan for all reps.", "commission plan 1000:2 5000:4 rest:6"),
        "config get" => ("Show one setting.", "config get rounding"),
        "config list" => ("List every setting with its default.", "config list"),
        "config set" => ("Change a setting.", "config set rounding half-even"),
        "count cancel" => ("Abandon a stock count.", "count cancel MAIN"),
        "count enter" => ("Record what a count found of a product.", "count enter MAIN WID-1 97"),
        "count finish" => ("Finish a count, adjusting stock to what was found.", "count finish MAIN"),
        "count show" => ("Show a count: expected, counted and the difference.", "count show MAIN"),
        "count start" => ("Start counting the stock at a warehouse.", "count start MAIN"),
        "currency add" => ("Add a currency.", "currency add EUR"),
        "currency list" => ("List currencies and their rates.", "currency list"),
        "currency rate" => ("Set a currency's exchange rate from a date.", "currency rate EUR 0.8500"),
        "customer add" => ("Add a customer.", "customer add \"Acme Ltd\" Leeds"),
        "customer balance" => ("Show what a customer owes and their credit.", "customer balance C001"),
        "customer hold" => ("Put a customer on hold, or take them off.", "customer hold C001 on"),
        "customer list" => ("List customers.", "customer list"),
        "customer merge" => ("Fold one customer into another.", "customer merge C002 C001"),
        "customer remove" => ("Remove a customer with no orders.", "customer remove C002"),
        "customer set" => ("Change one of a customer's details.", "customer set C001 city York"),
        "customer show" => ("Show a customer's details.", "customer show C001"),
        "dashboard" => ("Show the state of the business at a glance.", "dashboard"),
        "date" => ("Show the business date.", "date"),
        "date advance" => ("Move the business date on, by days or working days.", "date advance 3 working"),
        "date set" => ("Move the business date to a day.", "date set 2025-02-01"),
        "debug poke" => ("Overwrite a stored number directly, for support.", "debug poke stock MAIN:WID-1 onhand 3"),
        "discount add" => ("Define a discount code.", "discount add TEN percent 10"),
        "discount list" => ("List the discount codes.", "discount list"),
        "dunning run" => {
            ("Send reminders, charge late fees and put customers on hold for overdue invoices.", "dunning run")
        }
        "echo" => ("Print the words given.", "echo hello world"),
        "errors count" => ("Count the errors printed so far, by code.", "errors count"),
        "errors explain" => ("Explain an error code.", "errors explain E2001"),
        "errors list" => ("List the error codes, all or one group.", "errors list 2"),
        "export csv" => ("Print records as CSV.", "export csv products"),
        "export json" => ("Print a record, or all of a kind, as JSON.", "export json order O0001"),
        "find" => ("Find records matching a condition.", "find products where price < 3 sort price desc"),
        "holiday add" => ("Add a holiday.", "holiday add 2025-12-25 Christmas"),
        "holiday list" => ("List the holidays.", "holiday list"),
        "import csv" => ("Read products or customers from CSV lines ending with a dot.", "import csv products"),
        "invoice list" => ("List invoices, all or one customer's.", "invoice list C001"),
        "invoice show" => ("Show an invoice.", "invoice show INV-00001"),
        "job add" => ("Run a command on a schedule.", "job add restock every 7 days stock receive MAIN WID-1 10"),
        "job list" => ("List the scheduled jobs.", "job list"),
        "job remove" => ("Stop a scheduled job.", "job remove restock"),
        "kit define" => ("Make a product a kit of others.", "kit define PACK BOLT-8:10 NUT-8:20"),
        "kit list" => ("List the kits.", "kit list"),
        "kit show" => ("Show a kit's components and how many can be made.", "kit show PACK"),
        "ledger account" => ("Add an account to the ledger.", "ledger account add 6000 Rent"),
        "ledger journal" => ("List journal entries, all or one account's.", "ledger journal 1100"),
        "ledger post" => ("Post an entry by hand.", "ledger post 6000 1000 20 \"January rent\""),
        "ledger trial" => ("Show the trial balance.", "ledger trial"),
        "lot trace" => ("Show which orders a lot went to.", "lot trace L1"),
        "note add" => {
            ("Attach a note to a product, customer, order, invoice or po.", "note add customer C001 \"Ask for Jo\"")
        }
        "note list" => ("List a record's notes.", "note list customer C001"),
        "note remove" => ("Remove a note from a record.", "note remove customer C001 1"),
        "tag add" => ("Tag a record.", "tag add customer C001 vip"),
        "tag list" => ("List every tag and how many records carry it.", "tag list"),
        "tag remove" => ("Take a tag off a record.", "tag remove customer C001 vip"),
        "tag show" => ("List the records carrying a tag.", "tag show vip"),
        "notify add" => (
            "Add a rule that sends a message when something happens.",
            "notify add order.shipped sales \"{{id}} gone\"",
        ),
        "notify list" => ("List the notification rules.", "notify list"),
        "notify remove" => ("Remove a notification rule.", "notify remove 1"),
        "order add" => ("Put a product on a draft order.", "order add O0001 WID-1 10"),
        "order approve" => ("Approve an order waiting for approval.", "order approve O0001"),
        "order cancel" => ("Cancel what has not shipped of an order.", "order cancel O0001"),
        "order carrier" => ("Choose a carrier for an order.", "order carrier O0001 POST"),
        "order confirm" => (
            "Reserve an order's stock at a warehouse; partial backorders what is short.",
            "order confirm O0001 MAIN partial",
        ),
        "order discount" => ("Put a discount code on an order, or take it off.", "order discount O0001 TEN"),
        "order eta" => ("Show an order's route and delivery date.", "order eta O0001"),
        "order linediscount" => ("Take a percentage off one line of an order.", "order linediscount O0001 WID-1 15"),
        "order list" => ("List orders, all or one customer's.", "order list C001"),
        "order margin" => ("Show the margin on what has shipped of an order.", "order margin O0001"),
        "order new" => ("Start an order for a customer.", "order new C001"),
        "order pack" => ("Work out cartons for an order.", "order pack O0001"),
        "order quote" => ("Show what each carrier would charge for an order.", "order quote O0001"),
        "order reject" => ("Send an order waiting for approval back to draft.", "order reject O0001 \"too big\""),
        "order remove" => ("Take a line off a draft order.", "order remove O0001 WID-1"),
        "order ship" => ("Ship what is reserved and raise an invoice.", "order ship O0001"),
        "order show" => ("Show an order.", "order show O0001"),
        "order submit" => ("Ask for an order to be approved.", "order submit O0001"),
        "outbox clear" => ("Empty the outbox.", "outbox clear"),
        "outbox list" => ("List the messages in the outbox.", "outbox list"),
        "outbox show" => ("Show one message.", "outbox show 1"),
        "payment list" => ("List payments, all or one customer's.", "payment list C001"),
        "payment receive" => ("Record a payment and put it against invoices.", "payment receive C001 100"),
        "period close" => ("Close an accounting month.", "period close 2025-01"),
        "period list" => ("List the months with entries.", "period list"),
        "picklist" => ("Show what to fetch from bins for an order.", "picklist O0001"),
        "place add" => ("Add a place.", "place add LDS Leeds"),
        "place list" => ("List the places.", "place list"),
        "po add" => ("Put a product on a draft purchase order.", "po add PO0001 WID-1 100 1.10"),
        "po cancel" => ("Cancel what has not arrived of a purchase order.", "po cancel PO0001"),
        "po list" => ("List purchase orders.", "po list"),
        "po new" => ("Start a purchase order from a supplier.", "po new S001 MAIN"),
        "po receive" => ("Take delivery against a purchase order.", "po receive PO0001 WID-1 50"),
        "po send" => ("Send a purchase order.", "po send PO0001"),
        "po show" => ("Show a purchase order.", "po show PO0001"),
        "price break" => ("Set a price for buying at least a quantity.", "price break WID-1 50 2.30"),
        "price clear" => ("Remove a product's tier prices and breaks.", "price clear WID-1"),
        "price history" => ("Show every price a product has had or will have.", "price history WID-1"),
        "price set" => ("Set a tier's price, optionally from a date.", "price set WID-1 trade 2.20"),
        "price show" => ("Show the prices that apply today.", "price show WID-1"),
        "product add" => ("Add a product.", "product add WID-1 \"Blue widget\" 2.50"),
        "product list" => ("List products, all or those in a category.", "product list tools"),
        "product price" => {
            ("Change a product's price, optionally from a date.", "product price WID-1 2.80 from 2025-02-01")
        }
        "product remove" => ("Remove a product with no stock and on no order.", "product remove WID-1"),
        "product rename" => ("Change a product's SKU everywhere.", "product rename WID-1 WIDGET-BLUE"),
        "product set" => ("Change one of a product's details.", "product set WID-1 unit box"),
        "product show" => ("Show a product's details.", "product show WID-1"),
        "promo add" => ("Add an automatic promotion.", "promo add dozen buy WID-1 10 get 2 free"),
        "promo list" => ("List the promotions.", "promo list"),
        "promo remove" => ("Remove a promotion.", "promo remove dozen"),
        "quote accept" => ("Turn an open quotation into a draft order at the quoted prices.", "quote accept Q0001"),
        "quote add" => ("Put a product on a quotation.", "quote add Q0001 WID-1 10"),
        "quote discount" => ("Put a discount code on a quotation, or take it off.", "quote discount Q0001 TEN"),
        "quote list" => ("List quotations.", "quote list"),
        "quote lose" => ("Mark a quotation lost, with the reason.", "quote lose Q0001 \"too dear\""),
        "quote new" => ("Start a quotation for a customer, good for some days.", "quote new C001 30"),
        "quote remove" => ("Take a line off a quotation.", "quote remove Q0001 WID-1"),
        "quote show" => ("Show a quotation.", "quote show Q0001"),
        "report quotes" => ("Show how quotations turned out, and the conversion rate.", "report quotes"),
        "rep add" => ("Add a sales rep.", "rep add \"Rita Rep\""),
        "report aging" => ("Show unpaid balances by how late they are.", "report aging"),
        "report approvals" => ("List orders waiting for approval.", "report approvals"),
        "report backorders" => ("List what orders are waiting for.", "report backorders"),
        "report balance" => ("Show the balance sheet.", "report balance"),
        "report commission" => ("Show each rep's sales and commission for a month.", "report commission 2025-01"),
        "report credit" => ("Show customers with credit limits or holds.", "report credit"),
        "report demand" => ("Show a product's demand over six months and a forecast.", "report demand WID-1"),
        "report dunning" => ("Overdue invoices and how far they have been chased.", "report dunning"),
        "report expiring" => ("List lots expiring soon or already expired.", "report expiring 7"),
        "report pnl" => ("Show profit and loss.", "report pnl 2025-01 2025-03"),
        "report pricechanges" => ("List prices due to change soon.", "report pricechanges 30"),
        "report reorder" => ("List what to buy, or raise purchase orders for it.", "report reorder create MAIN"),
        "report valuation" => ("Show what stock is worth.", "report valuation"),
        "return create" => ("Take goods back and raise a credit note.", "return create O0001 WID-1 2 faulty"),
        "return list" => ("List returns, all or one customer's.", "return list C001"),
        "road add" => ("Join two places by road.", "road add LDS YRK 40"),
        "road list" => ("List the roads.", "road list"),
        "route" => ("Show the shortest way between two places.", "route LDS HUL"),
        "search" => ("Search products and customers by words.", "search blue widget"),
        "snapshot diff" => ("Compare now with a snapshot.", "snapshot diff start"),
        "snapshot drop" => ("Remove a snapshot.", "snapshot drop start"),
        "snapshot list" => ("List the snapshots.", "snapshot list"),
        "snapshot restore" => ("Put everything back as a snapshot has it.", "snapshot restore start"),
        "snapshot save" => ("Save a copy of everything.", "snapshot save start"),
        "standing add" => ("Set up an order that repeats.", "standing add C001 MAIN every 7 days MILK:12"),
        "standing list" => ("List standing orders.", "standing list"),
        "standing stop" => ("Stop a standing order.", "standing stop SO-001"),
        "statement" => {
            ("Print a customer's statement of account, all or for a period.", "statement C001 2025-01-01 2025-01-31")
        }
        "stock adjust" => ("Add or take away stock, with a reason.", "stock adjust MAIN WID-1 -2 damaged"),
        "stock bins" => ("Show what is in each bin at a warehouse.", "stock bins MAIN"),
        "stock list" => ("List stock on hand, reserved and available.", "stock list MAIN"),
        "stock lots" => ("List stock by lot, with expiry dates.", "stock lots MAIN"),
        "stock move" => ("Move stock from one warehouse to another.", "stock move MAIN NORTH WID-1 30"),
        "stock put" => ("Say how much of a product is in a bin.", "stock put MAIN WID-1 A-01-1 40"),
        "stock receive" => ("Receive stock, optionally at a cost and into a lot.", "stock receive MAIN WID-1 100 1.00"),
        "summarize" => ("Group records and add them up.", "summarize orders by customer count,sum(total)"),
        "supplier add" => ("Add a supplier.", "supplier add \"Widget Works\""),
        "supplier list" => ("List the suppliers.", "supplier list"),
        "taxclass add" => ("Define a tax class.", "taxclass add standard 20"),
        "taxclass list" => ("List the tax classes.", "taxclass list"),
        "template define" => ("Define a document template from the lines up to end.", "template define slip"),
        "transfer add" => ("Put stock on a draft transfer.", "transfer add T0001 WID-1 40"),
        "transfer list" => ("List transfers.", "transfer list"),
        "transfer new" => ("Start a transfer between warehouses.", "transfer new MAIN NORTH"),
        "transfer receive" => {
            ("Book stock in transit into the receiving warehouse.", "transfer receive T0001 WID-1 10")
        }
        "transfer send" => ("Send a transfer: its stock leaves and is in transit.", "transfer send T0001"),
        "transfer show" => ("Show a transfer.", "transfer show T0001"),
        "user add" => ("Add a user with a role.", "user add sam sales"),
        "user list" => ("List the users.", "user list"),
        "version" => ("Print the version.", "version"),
        "year close" => ("Close a financial year, moving its profit to retained earnings.", "year close 2025"),
        "year list" => ("List financial years and their profit.", "year list"),
        "warehouse add" => ("Add a warehouse.", "warehouse add MAIN \"Main depot\""),
        "warehouse list" => ("List the warehouses.", "warehouse list"),
        "warehouse set" => ("Say where a warehouse is.", "warehouse set MAIN place LDS"),
        _ => ("", ""),
    }
}

/// One command's help.
struct Entry {
    name: String,
    usage: String,
    description: &'static str,
    example: &'static str,
}

fn entries(registry: &Registry) -> Vec<Entry> {
    let mut v: Vec<Entry> = registry
        .commands()
        .iter()
        .filter(|c| !HIDDEN.contains(&c.name))
        .map(|c| {
            let (description, example) = about(c.name);
            Entry { name: c.name.to_string(), usage: c.usage.to_string(), description, example }
        })
        .collect();
    v.extend(KEYWORDS.iter().map(|(name, usage, description, example)| Entry {
        name: name.to_string(),
        usage: usage.to_string(),
        description,
        example,
    }));
    v.sort_by(|a, b| a.usage.cmp(&b.usage));
    v
}

fn table(entries: &[&Entry]) -> Output {
    let mut t = Table::new(&[("command", Left), ("description", Left)]);
    for e in entries {
        t.row(vec![e.usage.clone(), e.description.to_string()]);
    }
    t.render()
}

pub fn help(registry: &Registry, words: &[String]) -> Result<Output> {
    let all = entries(registry);
    match words {
        [] => {
            let mut t = Table::new(&[("command", Left), ("purpose", Left)]);
            for (word, purpose) in PURPOSES {
                t.row(vec![word.to_string(), purpose.to_string()]);
            }
            Ok(t.render())
        }
        [search, text @ ..] if search == "search" && !text.is_empty() => {
            let needle = text.join(" ").to_lowercase();
            let hits: Vec<&Entry> = all
                .iter()
                .filter(|e| e.usage.to_lowercase().contains(&needle) || e.description.to_lowercase().contains(&needle))
                .collect();
            Ok(table(&hits))
        }
        [word] => {
            let hits: Vec<&Entry> = all.iter().filter(|e| e.name.split(' ').next() == Some(word.as_str())).collect();
            if hits.is_empty() {
                fail!("no help for {word}");
            }
            Ok(table(&hits))
        }
        [a, b] => {
            let name = format!("{a} {b}");
            let Some(e) = all.iter().find(|e| e.name == name) else { fail!("no help for {name}") };
            Ok(vec![format!("usage: {}", e.usage), e.description.to_string(), format!("example: {}", e.example)])
        }
        _ => fail!("usage: help [WORD [WORD]] | help search TEXT"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_covered() {
        let r = Registry::new();
        for c in r.commands().iter().filter(|c| !HIDDEN.contains(&c.name)) {
            assert!(!about(c.name).0.is_empty(), "no help for {}", c.name);
            let first = c.name.split(' ').next().unwrap();
            assert!(PURPOSES.iter().any(|(w, _)| *w == first), "no purpose for {first}");
        }
    }
}
