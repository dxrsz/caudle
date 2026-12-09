"""The catalogue of error codes.

Every error message Depot prints matches one template here; ``...`` stands
for the parts that change. A message's code is that of the template it
matches (the most specific, if several do). Codes are ``E`` and four
digits; the first digit is the group. To keep codes stable, add new
templates at the end of their group and never renumber.

tests/check_errors.py checks that every message raised in the code matches.
"""
import re

GROUPS = {
    1: "commands and scripts",
    2: "products and prices",
    3: "customers",
    4: "stock and warehouses",
    5: "orders",
    6: "invoices, payments and the ledger",
    7: "purchasing",
    8: "everything else",
}

# group -> [(template, explanation or None)]; codes are given by position.
CATALOGUE = {
    1: [
        ("unknown command ...", "The first word or words of the line are not a command. "
         "Check the spelling; the usage errors of nearby commands show what exists."),
        ("unterminated quote", "A double quote was opened but not closed on the same line. "
         "Close it; there are no escapes inside quotes."),
        ("usage: ...", "The command was given the wrong number or kind of words. "
         "The message shows how it should be written."),
        ("permission denied: ... (...) may not ...", "The logged-in user's role does not "
         "allow the command. Log in as a user whose role does, or ask an admin."),
        ("unknown variable ...", "A $NAME or expression used a variable that has not been "
         "set with let."),
        ("unknown function ...", None),
        ("unexpected ... in expression", "The expression could not be read at that point. "
         "Check brackets, operators and quotes."),
        ("incomplete expression", "The expression ends too soon, for example after an "
         "operator or an open bracket."),
        ("empty expression", None),
        ("division by zero", "An expression divided by zero."),
        ("cannot multiply money by money", "Only a whole number may multiply money."),
        ("cannot divide by money", "Money can be divided by a whole number only."),
        ("cannot use % on money", "The remainder operator works on whole numbers only."),
        ("cannot use ... on ... and ...", "The operator does not apply to values of those "
         "kinds, for example adding text to a number."),
        ("cannot use ... on ...", "The operator does not apply to a value of that kind."),
        ("... takes ... argument...", "A function was called with the wrong number of "
         "arguments."),
        ("... needs text, not ...", None),
        ("... needs a number, not ...", None),
        ("... needs true or false, not ...", "A condition (if, while, where, when) must "
         "come out true or false; use a comparison."),
        ("repeat needs a whole number, not ...", None),
        ("loop ran more than ... times", "A loop went round too many times and was stopped. "
         "Check the condition changes inside the loop."),
        ("... without a block", "An else or end has no if, repeat or while to belong to."),
        ("... without end", "A block was opened and the script ended before its end."),
        ("data not ended with .", "Lines of data after a command such as import csv must "
         "end with a line that is just a full stop."),
        ("invalid macro name ...", None),
        ("... is a built-in command", "A macro cannot have the name of a built-in command."),
        ("invalid parameter ...", None),
        ("repeated parameter", None),
        ("macros nested more than ... deep", "Macros called each other too deeply, probably "
         "a macro calling itself without end."),
        ("unknown field ...", "The field named does not exist for that kind of record or "
         "document."),
        ("unknown filter ...", "Template filters are upper, lower, pad:N and left:N."),
        ("filter ... needs a width", None),
        ("{{...}} without {{#...}}", "A template closes a block it never opened."),
        ("{{#...}} without {{/...}}", "A template opens a block and never closes it."),
        ("no template ...", None),
        ("cannot find ...", None),
        ("cannot summarize ...", None),
        ("cannot export ...", None),
        ("cannot import ...", None),
        ("invalid aggregate ...", "Aggregates are count, or sum, avg, min or max of a field, "
         "like sum(total)."),
        ("invalid show list", None),
        ("invalid limit ...", None),
        ("... given twice", None),
        ("... needs a value", None),
        ("unexpected ...", None),
        ("already in a transaction", "Transactions do not nest: commit or roll back first."),
        ("no transaction", "commit and rollback need an open transaction (begin)."),
        ("transaction rolled back: ... of ... commands failed", "A command inside the "
         "transaction failed, so everything it did was taken back."),
        ("transaction rolled back: script ended inside it", "The script ended before commit, "
         "so the transaction was taken back."),
        ("cannot undo inside a transaction", None),
        ("cannot redo inside a transaction", None),
        ("nothing to undo", None),
        ("nothing to redo", None),
        ("bad CSV: ...", None),
        ("no header", "CSV data must start with a header line naming the columns."),
        ("unknown column ...", "The CSV has a column the import does not know; nothing was "
         "imported."),
        ("missing column ...", "The CSV lacks a column the import needs."),
        ("repeated column", None),
        ("expected ... values, found ...", "A CSV row has a different number of values "
         "from the header."),
        ("invalid snapshot name ...", None),
        ("no snapshot ...", None),
        ("unknown setting ...", "config list shows the settings there are."),
        ("invalid value for ...: ...", "The value does not suit the setting; config list "
         "shows the defaults."),
        ("no user ...", None),
        ("invalid user name ...", None),
        ("invalid role ...", "Roles are admin, sales, warehouse, accounts and viewer."),
        ("user ... already exists", None),
        ("invalid job name ...", None),
        ("job ... already exists", None),
        ("no job ...", None),
        ("unknown event ...", None),
        ("no rule ...", None),
        ("no message ...", None),
        ("cannot poke ...", None),
        ("cannot poke invoice ...", None),
        ("cannot poke stock ...", None),
        ("stock is named WH:SKU", None),
        ("no error code ...", "errors list shows every code."),
        ("no help for ...", "help lists every command group."),
        ("unknown output filter ...", "After | a command may have csv, count or first N."),
        ("cannot annotate ...", "Notes and tags go on a product, customer, order, invoice "
         "or po."),
        ("invalid tag ...", "Tags are lower-case words: letters, digits and hyphens, "
         "starting with a letter."),
        ("... is already tagged ...", None),
        ("... is not tagged ...", None),
        ("no note ... on ...", None),
        ("pad needs a whole number, not ...", None),
    ],
    2: [
        ("no product ...", None),
        ("product ... already exists", None),
        ("invalid SKU ...", "A SKU is 1 to 12 characters, each a capital letter, a digit or "
         "a hyphen."),
        ("negative price ...", "Prices cannot be below zero."),
        ("product ... has stock", "A product with stock cannot be removed (or made a kit); "
         "adjust the stock away first."),
        ("product ... is on an order", "A product on any order cannot be removed."),
        ("invalid unit ...", "Units are each, box, kg and m."),
        ("invalid pack ...", None),
        ("... is not sold in cases", "Quantities in cases (3cs) need the product to have a "
         "pack size."),
        ("invalid category code ...", "Category codes are lower-case letters."),
        ("no category ...", None),
        ("category ... already exists", None),
        ("category ... has products", None),
        ("category ... has sub-categories", None),
        ("invalid tier ...", "Tiers are retail, trade and key."),
        ("... is in the past", "Prices can only be set from today or a later date."),
        ("product ... is not a kit", None),
        ("kit ... cannot contain itself", "A kit cannot contain itself, directly or through "
         "other kits."),
        ("component ... given twice", None),
        ("invalid component ...", "Components are written SKU:QTY."),
        ("... is a kit and holds no stock", "Kits are made of their components; receive or "
         "move the components instead."),
        ("invalid promotion name ...", None),
        ("promotion ... already exists", None),
        ("no promotion ...", None),
        ("promotion ends before it starts", None),
        ("invalid discount code ...", None),
        ("discount ... already exists", None),
        ("no discount ...", None),
        ("invalid percent ...", "Percentages are whole numbers from 0 to 100."),
        ("invalid tax class ...", None),
        ("tax class ... already exists", None),
        ("no tax class ...", None),
    ],
    3: [
        ("no customer ...", None),
        ("customer ... has orders", "A customer with orders cannot be removed."),
        ("customer ... is on hold", "Orders cannot be confirmed for a customer on hold; "
         "take the hold off first."),
        ("credit limit exceeded: ... limit ..., exposure ...", "What the customer owes and "
         "has on order would go over their credit limit."),
        ("expected yes or no, not ...", None),
        ("expected on or off, not ...", None),
        ("invalid hold ...", None),
        ("cannot merge ... into itself", None),
        ("... uses ... but ... uses ...", "Customers can only be merged when they use the "
         "same currency."),
        ("no rep ...", None),
        ("invalid slice ...", "Commission slices are written UPTO:PERCENT, ending rest:PERCENT."),
        ("rest must come last", None),
        ("the plan must end with rest:PERCENT", None),
        ("slices must go up: ...", None),
        ("invalid zone ...", None),
        ("customer ... has no place", None),
        ("invalid terms ...", None),
    ],
    4: [
        ("no warehouse ...", None),
        ("warehouse ... already exists", None),
        ("invalid warehouse code ...", "Warehouse codes are 2 to 6 capital letters."),
        ("invalid quantity ...", "Quantities are whole numbers above zero, or cases like 3cs "
         "or 2cs+5."),
        ("invalid change ...", "A change is a whole number other than zero, like +5 or -2."),
        ("only ... on hand", "There is not that much stock to take."),
        ("only ... available", "Stock reserved for orders, or past its expiry, cannot be "
         "taken."),
        ("only ... in lot ...", None),
        ("no lot ... of ... at ...", None),
        ("no lot ...", None),
        ("lot ... expires ...", "A lot keeps the expiry date it was first received with."),
        ("expires needs a lot", None),
        ("invalid lot ...", None),
        ("cannot move stock to the same warehouse", None),
        ("a count is already open at ...", None),
        ("no count open at ...", None),
        ("count in progress at ...", "Stock at a warehouse being counted cannot change until "
         "the count is finished or cancelled."),
        ("not counted: ...", "Every product with stock must be counted before the count "
         "can finish."),
        ("... counted ... but ... reserved", "A count cannot take stock below what is "
         "reserved for orders."),
        ("invalid bin ...", "Bins are named aisle-bay-level, like A-03-2."),
        ("bin ... already exists at ...", None),
        ("no bin ... at ...", None),
        ("only ... of ... not in a bin", None),
        ("invalid place code ...", None),
        ("place ... already exists", None),
        ("no place ...", None),
        ("a road needs two places", None),
        ("no route from ... to ...", "No roads join the two places."),
        ("warehouse ... has no place", None),
        ("invalid carton code ...", None),
        ("carton ... already exists", None),
        ("... fits no carton", "No carton is big or strong enough for the item."),
        ("invalid size ...", None),
        ("invalid weight ...", None),
        ("invalid reorder point ...", None),
        ("invalid lead time ...", None),
        ("no transfer ...", None),
        ("transfer ... is ...", "The transfer is not at a stage where that can be done."),
        ("transfer ... has no lines", None),
    ],
    5: [
        ("no order ...", None),
        ("order ... is ...", "The order is not at a stage where that can be done."),
        ("order ... has no lines", None),
        ("... is not on ...", None),
        ("short of ... at ...: need ..., available ...", "There is not enough available "
         "stock to confirm the order in full; confirm it partial to backorder the rest."),
        ("nothing available for ... at ...", None),
        ("nothing reserved on ...", "Only reserved stock ships; wait for backorders."),
        ("order ... needs approval: total ... is over ...", "Orders over the approval "
         "threshold must be submitted and approved before they are confirmed."),
        ("... submitted ... and may not approve it", "Someone other than the person who "
         "submitted an order must approve it."),
        ("... has not shipped on ...", None),
        ("only ... left to return", None),
        ("invalid reason ...", "Return reasons are unwanted, faulty and damaged."),
        ("no carrier ...", None),
        ("carrier ... already exists", None),
        ("invalid carrier code ...", None),
        ("... cannot take ...g to ...", "The carrier has no rate heavy enough for the order "
         "in the customer's zone."),
        ("invalid item ...", None),
        ("no standing order ...", None),
        ("no quote ...", None),
        ("quote ... is ...", "The quotation is no longer open: it was accepted, lost or "
         "has expired."),
        ("quote ... has no lines", None),
        ("... shipped from ...: say which", "The product shipped from more than one "
         "warehouse; name the one it is coming back to."),
    ],
    6: [
        ("no invoice ...", None),
        ("invoice ... is not for ...", None),
        ("nothing owed on ...", None),
        ("no payment or credit note ...", None),
        ("no account ...", None),
        ("account ... already exists", None),
        ("invalid account code ...", "Account codes are four digits, starting 1 to 7."),
        ("debit and credit accounts are the same", None),
        ("invalid period ...", "Periods are written YYYY-MM."),
        ("period ... is closed", "Nothing can be posted into a closed period."),
        ("period ... is not over", "A month can be closed only once the business date is "
         "past it."),
        ("period ... is not closed", "Months must be closed in order."),
        ("period ... is already closed", None),
        ("period ... is after ...", None),
        ("invalid currency ...", "Currency codes are three capital letters."),
        ("currency ... already exists", None),
        ("no currency ...", None),
        ("... is the base currency", None),
        ("invalid rate ...", "Rates are positive numbers with up to four decimals."),
        ("no rate for ... on ...", "Set a rate for the currency from that date or earlier."),
        ("account ... is not income or expense", "Budgets are for income and expense "
         "accounts."),
        ("year ... is already closed", None),
        ("invalid year ...", "Years are four digits."),
        ("cannot undo past the close of year ...", "A year close is final: nothing before "
         "it can be undone."),
    ],
    7: [
        ("no supplier ...", None),
        ("no purchase order ...", None),
        ("purchase order ... is ...", "The purchase order is not at a stage where that can "
         "be done."),
        ("purchase order ... has no lines", None),
        ("only ... of ... still to come", "No more can be received than was ordered."),
        ("no bill ...", None),
        ("bill ... is ...", "The bill is not at a stage where that can be done: bills on "
         "hold must be released before they are paid."),
        ("purchase order ... is not from ...", None),
    ],
    8: [
        ("invalid date ...", "Dates are written YYYY-MM-DD and must be real days."),
        ("date cannot move backwards", None),
        ("... is already a holiday", None),
        ("invalid month ...", None),
        ("invalid days ...", None),
        ("invalid number of days ...", None),
        ("invalid day ...", None),
        ("invalid amount ...", "Money is written like 3, 3.5 or 3.50: no more than two "
         "decimals."),
        ("negative amount", None),
        ("empty name", None),
        ("empty reason", None),
        ("empty memo", None),
        ("empty recipient", None),
        ("empty note", None),
        ("empty reference", None),
        ("invalid prefix ...", None),
        ("invalid number ...", None),
        ("unclassified error", "An error without a catalogued code; please report it."),
        ("... is after ...", "The first date of a range must not be after the last."),
    ],
}


class Entry:
    def __init__(self, code, template, explanation):
        self.code = code
        self.template = template
        self.explanation = explanation or _explain(template)
        parts = [re.escape(p) for p in template.split("...")]
        self.pattern = re.compile("^" + "(.*?)".join(parts) + "$", re.S)
        self.specificity = len(template.replace("...", ""))


def _explain(template):
    """A general explanation for templates without one of their own."""
    if template.startswith("no "):
        return "Nothing of that kind has that name or id. Check it, or list them to find it."
    if template.endswith("already exists"):
        return "Something of that kind already has that name or code; choose another."
    if template.startswith("invalid "):
        return "The value given is not in the form needed."
    if template.startswith("empty "):
        return "A value that cannot be empty was given as empty text."
    if template.startswith("cannot "):
        return "That cannot be done; the message says why."
    return "The command could not be carried out; the message says why. Nothing was changed."


ENTRIES = []
for _group, _items in sorted(CATALOGUE.items()):
    for _i, (_template, _explanation) in enumerate(_items, start=1):
        ENTRIES.append(Entry("E%d%03d" % (_group, _i), _template, _explanation))
BY_CODE = {e.code: e for e in ENTRIES}
FALLBACK = [e for e in ENTRIES if e.template == "unclassified error"][0]


def code_for(message):
    """The catalogue entry a message belongs to."""
    best = None
    for e in ENTRIES:
        if e.pattern.match(message) and (best is None or e.specificity > best.specificity):
            best = e
    return best or FALLBACK
