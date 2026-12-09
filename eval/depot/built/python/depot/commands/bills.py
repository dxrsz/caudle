"""bill ... commands and supplier balance."""
from .. import table, validate
from ..money import format_money
from ..registry import command, query
from ..services import payables


@command("bill add SUPPLIER PO REF AMOUNT")
def bill_add(app, args):
    st = app.state
    supplier = st.suppliers.get(args[0])
    po = st.purchase_orders.get(args[1])
    ref = validate.name(args[2], "reference")
    amount = validate.positive_money(args[3])
    bill = payables.add(st, supplier, po, ref, amount)
    app.set_last(bill.id)
    app.say("added %s: %s (expected %s)" % (bill.id, bill.status, format_money(bill.expected)))


@command("bill release BILL")
def bill_release(app, args):
    bill = app.state.bills.get(args[0])
    payables.release(app.state, bill)
    app.say("%s approved" % bill.id)


@command("bill pay BILL")
def bill_pay(app, args):
    bill = app.state.bills.get(args[0])
    payables.pay(app.state, bill)
    app.say("%s paid %s" % (bill.id, format_money(bill.amount)))


@query("bill list [SUPPLIER]")
def bill_list(app, args):
    st = app.state
    sid = st.suppliers.get(args[0]).id if args else None
    app.table([table.text("bill"), table.text("supplier"), table.text("po"), table.text("ref"),
               table.number("amount"), table.text("status")],
              [(bl.id, bl.supplier_id, bl.po_id, bl.ref, format_money(bl.amount), bl.status)
               for bl in st.bills.all(sid)])


@query("supplier balance SUPPLIER")
def supplier_balance(app, args):
    st = app.state
    s = st.suppliers.get(args[0])
    app.say("supplier: %s %s" % (s.id, s.name))
    app.say("owed: %s" % format_money(payables.owed(st, s.id)))
