"""payment ... commands, and customer balance."""
from .. import table, validate
from ..domain.calendar import format_date
from ..money import format_amount
from ..registry import command, query
from ..services import accounts


@command("payment receive CUSTOMER AMOUNT [INVOICE]")
def payment_receive(app, args):
    st = app.state
    customer = st.customers.get(args[0])
    amount = validate.positive_money(args[1])
    invoice = st.invoices.get(args[2]) if len(args) > 2 else None
    pay, made = accounts.receive_payment(st, customer, amount, invoice)
    app.set_last(pay.id)
    m = lambda cents: format_amount(cents, pay.currency)  # noqa: E731
    parts = ["%s %s" % (a.invoice_id, m(a.amount)) for a in made]
    if pay.unallocated:
        parts.append("credit %s" % m(pay.unallocated))
    app.say("%s received %s: %s" % (pay.id, m(pay.amount), ", ".join(parts)))


@query("payment list [CUSTOMER]")
def payment_list(app, args):
    cid = app.state.customers.get(args[0]).id if args else None
    app.table([table.text("payment"), table.text("customer"), table.text("date"),
               table.number("amount")],
              [(p.id, p.customer_id, format_date(p.date), format_amount(p.amount, p.currency))
               for p in app.state.credits.payments(cid)])


@query("customer balance ID")
def customer_balance(app, args):
    st = app.state
    c = st.customers.get(args[0])
    owed = accounts.owed(st, c.id)
    app.say("customer: %s %s" % (c.id, c.name))
    app.say("owed: %s" % format_amount(owed, c.currency))
    app.say("credit: %s" % format_amount(st.credits.credit(c.id), c.currency))
