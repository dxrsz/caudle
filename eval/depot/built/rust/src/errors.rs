//! The catalogue of errors: every kind of error has a code, a message
//! pattern (`...` where the message varies) and an explanation.
//!
//! Errors are raised with their message alone; the code is found by matching
//! the message against the patterns here, the most specific match winning.
//! A new kind of error needs a line in this table.

/// One kind of error.
pub struct ErrorKind {
    pub code: u16,
    pub pattern: &'static str,
    pub explain: &'static str,
}

const fn k(code: u16, pattern: &'static str, explain: &'static str) -> ErrorKind {
    ErrorKind { code, pattern, explain }
}

/// The code for messages no pattern matches. It should never be printed.
pub const UNKNOWN: u16 = 8999;

#[rustfmt::skip]
pub const CATALOG: &[ErrorKind] = &[
    // 1: commands and scripts.
    k(1001, "unknown command ...", "The first word of the line is not a command. Check the spelling, or define a macro of that name."),
    k(1002, "unterminated quote", "A double quote was opened and not closed on the same line."),
    k(1003, "usage: ...", "The command was given the wrong number or kind of words. The message shows how it is written."),
    k(1004, "permission denied: ... (...) may not ...", "The user's role does not allow this. Log in as a user whose role does."),
    k(1005, "unknown variable ...", "A variable was used before it was set with let."),
    k(1006, "unknown function ...", "There is no function of that name."),
    k(1007, "... takes ... argument...", "The function was given the wrong number of arguments."),
    k(1008, "missing expression", "An expression was expected and nothing was given."),
    k(1009, "expression ends too soon", "The expression stops before it is complete."),
    k(1010, "division by zero", "An expression divided by zero. Check the values used."),
    k(1011, "cannot multiply money by money", "Money can be multiplied by a whole number, not by money."),
    k(1012, "number too large", "A whole number in an expression grew too large."),
    k(1013, "cannot add ... and ...", "These two kinds of value cannot be added together."),
    k(1014, "cannot subtract ... from ...", "These two kinds of value cannot be subtracted."),
    k(1015, "cannot multiply ... by ...", "These two kinds of value cannot be multiplied."),
    k(1016, "cannot divide ... by ...", "These two kinds of value cannot be divided."),
    k(1017, "cannot take remainder of ... by ...", "Remainders are taken of whole numbers only."),
    k(1018, "cannot negate ...", "Only numbers and money can be made negative."),
    k(1019, "cannot compare ... with ...", "These two kinds of value cannot be compared."),
    k(1020, "cannot take abs of ...", "abs works on numbers and money."),
    k(1021, "loop ran more than ... times", "A loop went round too many times and was stopped. Check its condition."),
    k(1022, "... without a block", "An end or else was found with no block open."),
    k(1023, "block without end", "A block was opened and the script ended before its end."),
    k(1024, "invalid repeat count ...", "repeat needs a whole number zero or more."),
    k(1025, "expected true or false, got ...", "A condition must give true or false."),
    k(1026, "... is a built-in command", "A macro cannot take the name of a built-in command."),
    k(1027, "invalid macro name ...", "Macro names start with a letter and hold letters, digits and _."),
    k(1028, "invalid parameter name ...", "Macro parameter names start with a letter and hold letters, digits and _."),
    k(1029, "macros nested more than ... deep", "Macros called each other too deeply, probably without end."),
    k(1030, "unknown field ...", "The field named does not exist for this kind of record. List the record to see its fields."),
    k(1031, "expected text, got ...", "This function wants text, written in double quotes."),
    k(1032, "missing )", "A bracket was opened and not closed."),
    k(1033, "missing ) after arguments to ...", "A function's arguments were not closed with )."),
    k(1034, "unexpected ... in expression", "Something in the expression is not understood there."),
    k(1035, "no template ...", "No template of that name has been defined."),
    k(1036, "cannot find ...", "find, summarize and export know products, customers, orders, invoices and stock."),
    k(1037, "invalid aggregate ...", "Aggregates are count, or sum, avg, min or max of a field, such as sum(total)."),
    k(1038, "cannot export ...", "Only the kinds listed for export can be exported."),
    k(1039, "cannot import ...", "Only products and customers can be imported."),
    k(1040, "unterminated ${", "A ${ was opened and not closed with }."),
    k(1041, "invalid variable name ...", "Variable names start with a letter and hold letters, digits and _."),
    k(1042, "invalid number ...", "A whole number was expected."),
    k(1043, "nothing to undo", "Every recorded change has been undone already."),
    k(1044, "cannot undo inside a transaction", "Commit or roll back the transaction first."),
    k(1045, "expected yes or no, got ...", "This setting takes yes or no."),
    k(1046, "already in a transaction", "Transactions do not nest. Commit or roll back the open one first."),
    k(1047, "no transaction", "commit and rollback need a transaction started with begin."),
    k(1048, "transaction rolled back: ... of ... commands failed", "A command in the transaction failed, so none of it was kept."),
    k(1049, "transaction rolled back: script ended inside it", "The script ended before the transaction was committed."),
    k(1050, "expected on or off, got ...", "This setting takes on or off."),
    k(1051, "expected partial, got ...", "The only word allowed here is partial."),
    k(1052, "unknown filter ...", "Template filters are upper, lower, pad:N and left:N."),
    k(1053, "nothing to redo", "There is nothing undone to put back, or a change since has discarded it."),
    k(1054, "filter ... needs a width", "pad and left need a width, such as pad:10."),
    k(1055, "unknown list ...", "Templates can repeat over lines only."),
    k(1056, "unknown column ...", "The CSV header names a column that is not a field of the records imported."),
    k(1057, "missing column ...", "The CSV header lacks a column that is needed."),
    k(1058, "no header line", "An import needs a header line naming its columns."),
    k(1059, "missing ... in template", "A template block was opened and not closed."),
    k(1060, "unexpected ... in template", "A template has a closing tag with nothing open."),
    k(1061, "no snapshot ...", "There is no snapshot of that name."),
    k(1062, "unknown setting ...", "config list shows the settings there are."),
    k(1063, "invalid value for ...: ...", "The value does not suit the setting. config list shows the current values."),
    k(1064, "no user ...", "There is no user of that name. user list shows them."),
    k(1065, "missing }} in template", "A {{ placeholder was not closed with }}."),
    k(1066, "invalid role ...", "Roles are admin, sales, warehouse, accounts and viewer."),
    k(1067, "user ... already exists", "User names must be different."),
    k(1068, "invalid user name ...", "User names are lower-case letters and digits."),
    k(1069, "no rule ...", "There is no notification rule with that number."),
    k(1070, "no job ...", "There is no job of that name."),
    k(1071, "unknown event ...", "notify add takes the events listed in its description."),
    k(1072, "invalid job name ...", "Job names are lower-case letters, digits and -."),
    k(1073, "no message ...", "There is no message with that number in the outbox."),
    k(1074, "cannot poke ...", "debug poke can change stock onhand and invoice balance only."),
    k(1075, "job ... already exists", "Job names must be different."),
    k(1076, "invalid day ...", "A day of the month is from 1 to 31."),
    k(1077, "stock is poked as WH:SKU", "Name stock to poke as warehouse:SKU."),
    k(1078, "no error code ...", "errors list shows every code there is."),
    k(1079, "no help for ...", "help lists the commands there are."),
    k(1080, "unknown output filter ...", "After | a command may have csv, count or first N."),
    k(1081, "cannot annotate ...", "Notes and tags go on products, customers, orders, invoices and purchase orders (po)."),
    k(1082, "invalid tag ...", "Tags are lower-case words: letters, digits and -."),
    k(1083, "no note ... on ... ...", "note list shows a record's notes and their numbers."),
    k(1084, "... ... has no tag ...", "The record does not carry that tag."),
    k(1085, "cannot add up ...", "sum and avg work on numbers and money."),
    k(1086, "cannot pad ... to ...", "pad takes a whole number and a width."),
    k(1087, "invalid year ...", "Years are typed as four digits."),
    // 2: products and prices.
    k(2001, "no product ...", "There is no product with that SKU. product list shows them."),
    k(2002, "product ... already exists", "SKUs must be different. Choose another, or rename the existing product."),
    k(2003, "invalid SKU ...", "A SKU is 1 to 12 capital letters, digits or -."),
    k(2004, "negative price ...", "Prices cannot be below zero."),
    k(2005, "product ... has stock", "A product with stock cannot be removed. Adjust the stock away first."),
    k(2006, "product ... is on an order", "A product on an order cannot be removed."),
    k(2007, "invalid unit ...", "Units are each, box, kg and m."),
    k(2008, "invalid pack ...", "A pack is a whole number of units, 1 or more."),
    k(2009, "... is not sold in cases", "Cases (cs) can only be used for products with a pack size."),
    k(2010, "invalid category code ...", "Category codes are lower-case letters."),
    k(2011, "no category ...", "There is no category with that code. category tree shows them."),
    k(2012, "category ... already exists", "Category codes must be different."),
    k(2013, "category ... has products", "Move the products to another category first."),
    k(2014, "category ... has sub-categories", "Remove or move the sub-categories first."),
    k(2015, "invalid tier ...", "Tiers are retail, trade and key."),
    k(2016, "... is in the past", "Prices can only be set for today or later."),
    k(2017, "product ... is not a kit", "kit show works on products defined as kits."),
    k(2018, "kit ... cannot contain itself", "A kit cannot contain itself, directly or through other kits."),
    k(2019, "component ... given twice", "Give each component once, with its whole quantity."),
    k(2020, "invalid component ...", "Components are written SKU:QTY."),
    k(2021, "... is a kit and holds no stock", "Kits are made of their components; work with the components' stock."),
    k(2022, "invalid promotion name ...", "Promotion names are lower-case letters, digits and -."),
    k(2023, "promotion ... already exists", "Promotion names must be different."),
    k(2024, "no promotion ...", "There is no promotion of that name. promo list shows them."),
    k(2025, "promotion ends before it starts", "The to date must not be before the from date."),
    k(2026, "invalid discount code ...", "Discount codes are 1 to 12 capital letters or digits."),
    k(2027, "discount ... already exists", "Discount codes must be different."),
    k(2028, "no discount ...", "There is no discount code of that name. discount list shows them."),
    k(2029, "invalid percent ...", "A percentage is a whole number from 0 to 100."),
    k(2030, "invalid tax class ...", "Tax class codes are lower-case letters."),
    k(2031, "tax class ... already exists", "Tax class codes must be different."),
    k(2032, "no tax class ...", "There is no tax class of that code. taxclass list shows them."),
    // 3: customers.
    k(3001, "no customer ...", "There is no customer with that id. customer list shows them."),
    k(3002, "customer ... has orders", "A customer with orders cannot be removed; merge it into another instead."),
    k(3003, "customer ... is on hold", "Take the customer off hold before confirming their orders."),
    k(3004, "credit limit exceeded: ... limit ..., exposure ...", "The order would take the customer over their credit limit. Take a payment or raise the limit."),
    k(3005, "cannot merge a customer into itself", "Give two different customers."),
    k(3006, "... and ... use different currencies", "Only customers using the same currency can be merged."),
    k(3007, "customer ... has no place", "Set the customer's place first."),
    k(3008, "invalid slice ...", "A commission slice is UPTO:PERCENT, or rest:PERCENT."),
    k(3009, "rest must come last", "The rest:PERCENT slice goes at the end of the plan."),
    k(3010, "no rep ...", "There is no sales rep with that id."),
    k(3011, "slices must rise", "Each slice's limit must be above the one before."),
    // 4: stock and warehouses.
    k(4001, "no warehouse ...", "There is no warehouse with that code. warehouse list shows them."),
    k(4002, "warehouse ... already exists", "Warehouse codes must be different."),
    k(4003, "invalid warehouse code ...", "Warehouse codes are 2 to 6 capital letters."),
    k(4004, "invalid quantity ...", "A quantity must be a whole number greater than zero (a change may be negative), or cases such as 2cs+5."),
    k(4005, "cannot move stock to the same warehouse", "Give two different warehouses."),
    k(4006, "only ... on hand", "There is not that much stock to take away."),
    k(4007, "only ... available", "Stock reserved for orders cannot be taken away."),
    k(4008, "only ... in lot ...", "There is not that much free stock in the lot."),
    k(4009, "no lot ...", "There is no lot of that name."),
    k(4010, "invalid place code ...", "Place codes are 1 to 8 capital letters or digits."),
    k(4011, "place ... already exists", "Place codes must be different."),
    k(4012, "a road must join two places", "Give two different places."),
    k(4013, "invalid distance ...", "A distance is a whole number of kilometres."),
    k(4014, "warehouse ... has no place", "Set the warehouse's place first."),
    k(4015, "a count is already open at ...", "Finish or cancel the open count first."),
    k(4016, "no count open at ...", "Start a count first."),
    k(4017, "count in progress at ...", "Stock cannot change at a warehouse while it is being counted."),
    k(4018, "not counted: ...", "Every product with stock must be counted before the count can finish."),
    k(4019, "... counted ... but ... reserved", "Stock reserved for orders cannot be counted away. Recount, or cancel the orders."),
    k(4020, "invalid bin ...", "Bins are named aisle-bay-level, such as A-03-2."),
    k(4021, "bin ... already exists at ...", "Bin names must be different within a warehouse."),
    k(4022, "no bin ... at ...", "Add the bin first."),
    k(4023, "only ... of ... not in a bin", "Only stock not yet in a bin can be put in one."),
    k(4024, "invalid carrier code ...", "Carrier codes are 1 to 8 capital letters or digits."),
    k(4025, "carrier ... already exists", "Carrier codes must be different."),
    k(4026, "no place ...", "There is no place with that code."),
    k(4027, "no carrier ...", "There is no carrier with that code."),
    k(4028, "no route from ... to ...", "No roads join the two places."),
    k(4029, "invalid weight ...", "Weights are whole numbers of grams."),
    k(4030, "invalid carton code ...", "Carton codes are 1 to 12 capital letters or digits."),
    k(4031, "carton ... already exists", "Carton codes must be different."),
    k(4032, "... fits no carton", "Add a carton large and strong enough for the item."),
    k(4033, "invalid size ...", "Sizes are whole numbers of millimetres."),
    k(4034, "invalid reorder point ...", "A reorder point is a whole number."),
    k(4037, "no transfer ...", "There is no transfer with that id. transfer list shows them."),
    k(4038, "transfer ... is ...", "The transfer is not in a state that allows this."),
    k(4039, "transfer ... has no lines", "Add lines before sending it."),
    // 5: orders.
    k(5001, "no order ...", "There is no order with that id. order list shows them."),
    k(5002, "order ... is ...", "The order is not in a state that allows this."),
    k(5003, "order ... has no lines", "Add lines to the order first."),
    k(5004, "... is not on ...", "That product is not on the order."),
    k(5005, "short of ... at ...: need ..., available ...", "There is not enough stock. Confirm with partial to backorder the rest."),
    k(5006, "nothing available for ... at ...", "None of the order's products are available at the warehouse."),
    k(5007, "... submitted ... and may not approve it", "Another user must approve the order."),
    k(5008, "order ... needs approval: total ... is over ...", "Submit the order for approval first."),
    k(5009, "nothing reserved on ...", "Nothing on the order is ready to ship yet."),
    k(5010, "invalid item ...", "Items are written SKU:QTY."),
    k(5011, "only ... left to return", "No more can come back than was shipped, less returns already made."),
    k(5012, "invalid reason ...", "Return reasons are unwanted, faulty and damaged."),
    k(5013, "invalid discount kind ...", "Discounts are percent or amount."),
    k(5016, "... cannot take ...g to ...", "The carrier has no rate heavy enough for that zone. Choose another carrier."),
    k(5018, "no standing order ...", "There is no standing order with that id."),
    k(5019, "no quote ...", "There is no quotation with that id. quote list shows them."),
    k(5020, "quote ... is ...", "Only open quotations can be changed, accepted or lost."),
    k(5022, "... shipped from ... and ...: say which", "The line went from more than one warehouse; name the one the goods come back to."),
    k(5023, "... was not shipped from ...", "Name a warehouse the line was shipped from."),
    // 6: invoices, payments and the ledger.
    k(6001, "no invoice ...", "There is no invoice with that id. invoice list shows them."),
    k(6002, "invoice ... is not for ...", "The invoice belongs to another customer."),
    k(6003, "nothing owed on ...", "The invoice is paid."),
    k(6004, "invalid account code ...", "Account codes are four digits."),
    k(6005, "no account ...", "There is no account with that code."),
    k(6006, "account ... already exists", "Account codes must be different."),
    k(6007, "debit and credit accounts are the same", "Give two different accounts."),
    k(6008, "period ... is already closed", "The period is closed already."),
    k(6009, "invalid period ...", "Periods are months, typed as YYYY-MM."),
    k(6010, "period ... is closed", "Closed periods take no more entries."),
    k(6011, "period ... is not over", "A month can be closed once the business date is past it."),
    k(6012, "period ... is not closed", "Earlier months with entries must be closed first."),
    k(6013, "invalid rate ...", "A rate has up to four decimals and is above zero."),
    k(6014, "... is the base currency", "The base currency has no rate of its own."),
    k(6016, "currency ... already exists", "The currency is already known."),
    k(6017, "no currency ...", "Add the currency first."),
    k(6018, "invalid currency code ...", "Currency codes are three capital letters."),
    k(6021, "account ... is not income or expense", "Budgets are for income and expense accounts."),
    k(6022, "year ... is already closed", "The year is closed already."),
    k(6024, "cannot undo past the close of year ...", "A closed year cannot be undone."),
    // 7: purchasing.
    k(7001, "no supplier ...", "There is no supplier with that id."),
    k(7002, "no purchase order ...", "There is no purchase order with that id. po list shows them."),
    k(7003, "purchase order ... is ...", "The purchase order is not in a state that allows this."),
    k(7004, "purchase order ... has no lines", "Add lines before sending it."),
    k(7005, "only ... of ... still to come", "No more can be received than was ordered."),
    k(7006, "no bill ...", "There is no bill with that id. bill list shows them."),
    k(7007, "bill ... is ...", "The bill is not in a state that allows this."),
    k(7008, "purchase order ... is not from ...", "A bill must come from the supplier of its purchase order."),
    // 8: everything else.
    k(8001, "invalid date ...", "Dates are typed as YYYY-MM-DD and must be real days."),
    k(8002, "date cannot move backwards", "The business date only moves forwards."),
    k(8004, "invalid number of days ...", "A number of days must be a whole number."),
    k(8005, "holiday ... already exists", "There is a holiday on that day already."),
    k(8008, "invalid amount ...", "Money is written with at most two decimals, such as 12, 12.5 or 12.50."),
    k(8010, "empty name", "A name or other text that must not be empty was empty."),
];

/// Whether a message fits a pattern, where `...` stands for any text.
fn fits(message: &str, pattern: &str) -> bool {
    let parts: Vec<&str> = pattern.split("...").collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if parts.len() == 1 {
        return message == pattern;
    }
    if !message.starts_with(first) || message.len() < first.len() + last.len() || !message.ends_with(last) {
        return false;
    }
    let mut rest = &message[first.len()..message.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

/// The code for an error message: the pattern it fits with the most fixed
/// text.
pub fn code_for(message: &str) -> u16 {
    CATALOG
        .iter()
        .filter(|k| fits(message, k.pattern))
        .max_by_key(|k| (k.pattern.replace("...", "").len(), std::cmp::Reverse(k.code)))
        .map_or(UNKNOWN, |k| k.code)
}

pub fn kind(code: u16) -> Option<&'static ErrorKind> {
    CATALOG.iter().find(|k| k.code == code)
}

/// `E2041`
pub fn show_code(code: u16) -> String {
    format!("E{code:04}")
}

/// Parses `E2041`.
pub fn parse_code(s: &str) -> Option<u16> {
    let d = s.strip_prefix('E')?;
    if d.len() != 4 || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    d.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_distinct() {
        let mut seen = std::collections::HashSet::new();
        for k in CATALOG {
            assert!(seen.insert(k.code), "duplicate code {}", k.code);
        }
    }

    #[test]
    fn specific_patterns_win() {
        assert_eq!(code_for("no product NOPE"), 2001);
        assert_eq!(code_for("order O0001 needs approval: total 1.00 is over 0.50"), 5008);
        assert_eq!(code_for("order O0001 is draft"), 5002);
        assert_eq!(code_for("invalid number of days x"), 8004);
        assert_eq!(code_for("usage: version"), 1003);
    }
}
