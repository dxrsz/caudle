"""dunning run and report dunning."""
from .. import table
from ..money import format_amount
from ..registry import command, query
from ..services import dunning


@command("dunning run")
def dunning_run(app, args):
    done = dunning.run(app.state)
    for line in done or ["nothing to do"]:
        app.say(line)
    app.changed = bool(done)


@query("report dunning")
def report_dunning(app, args):
    st = app.state
    app.table([table.text("invoice"), table.text("customer"), table.number("days"),
               table.number("level"), table.number("balance")],
              [(i.id, i.customer_id, dunning.days_overdue(i, st.clock.today), i.dunning_level,
                format_amount(i.balance, i.currency)) for i in dunning.overdue(st)])
