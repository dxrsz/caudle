"""Chasing overdue invoices: reminders, late fees, holds."""
from ..domain.currencies import from_base
from ..domain.invoices import InvoiceLine, summarize
from ..money import format_amount
from . import posting

# (days overdue, level reached)
REMINDER, LATE_FEE, HOLD = 1, 2, 3
STEPS = ((7, REMINDER), (21, LATE_FEE), (35, HOLD))


def days_overdue(inv, today):
    return (today - inv.due).days


def overdue(st):
    """Invoices with something owed past their due date, oldest due first."""
    today = st.clock.today
    return sorted((i for i in st.invoices.all() if i.balance > 0 and today > i.due),
                  key=lambda i: (i.due, i.seq))


def _remind(st, inv, which):
    days = days_overdue(inv, st.clock.today)
    st.notifications.post(
        st.clock.today, inv.customer_id, "dunning.reminder",
        "%s reminder: invoice %s is %d days overdue, %s to pay"
        % (which, inv.id, days, format_amount(inv.balance, inv.currency)))


def _charge_fee(st, inv):
    """Raise a late fee invoice for ``inv``; returns it."""
    customer = st.customers.get(inv.customer_id)
    rate = st.currencies.rate_on(inv.currency, st.clock.today)
    fee = from_base(st.settings.late_fee, rate)
    line = InvoiceLine("-", "late fee for %s" % inv.id, 1, fee, 0, fee, fee, 0, None, None, 0)
    fee_inv = st.invoices.raise_for(None, customer, [line], summarize([line], None),
                                    st.clock.today, st.clock, st.settings.invoice_prefix)
    fee_inv.currency, fee_inv.rate = inv.currency, rate
    fee_inv.fee_for = inv.id
    st.stamp(fee_inv)
    posting.late_fee(st, fee_inv)
    used = st.credits.apply_credit(customer.id, [fee_inv], st.clock.today)
    posting.credit_applied(st, used, "credit to %s" % fee_inv.id)
    return fee_inv


def run(st):
    """Take every step due; returns lines describing what was done."""
    done = []
    today = st.clock.today
    for inv in overdue(st):
        if inv.fee_for:
            continue  # late fees are not themselves chased
        days = days_overdue(inv, today)
        for threshold, level in STEPS:
            if days < threshold or inv.dunning_level >= level:
                continue
            inv.dunning_level = level
            if level == REMINDER:
                _remind(st, inv, "first")
                done.append("%s first reminder to %s" % (inv.id, inv.customer_id))
            elif level == LATE_FEE:
                _remind(st, inv, "second")
                fee = _charge_fee(st, inv)
                done.append("%s second reminder to %s, late fee %s %s"
                            % (inv.id, inv.customer_id, fee.id,
                               format_amount(fee.total, fee.currency)))
            else:
                customer = st.customers.get(inv.customer_id)
                if customer.hold:
                    done.append("%s: %s already on hold" % (inv.id, customer.id))
                else:
                    customer.hold = True
                    done.append("%s: %s put on hold" % (inv.id, customer.id))
    return done
