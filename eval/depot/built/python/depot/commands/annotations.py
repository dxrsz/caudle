"""note ... and tag ... commands."""
from .. import table, validate
from ..domain.annotations import check_kind, check_tag
from ..domain.calendar import format_date
from ..errors import CommandError
from ..registry import command, query


def record_name(st, kind, id):
    """Check the record exists; return its id as stored and a name for it."""
    if kind == "product":
        p = st.catalogue.get(id)
        return p.sku, p.name
    if kind == "customer":
        c = st.customers.get(id)
        return c.id, c.name
    if kind == "order":
        o = st.orders.get(id)
        return o.id, st.customers.get(o.customer_id).name
    if kind == "invoice":
        i = st.invoices.get(id)
        return i.id, st.customers.get(i.customer_id).name
    po = st.purchase_orders.get(id)
    return po.id, st.suppliers.get(po.supplier_id).name


def show_lines(app, kind, id):
    """The tags and notes lines for a record's show command."""
    st = app.state
    tags = st.annotations.tags(kind, id)
    if tags:
        app.say("tags: %s" % " ".join(tags))
    notes = st.annotations.notes(kind, id)
    if notes:
        app.say("notes: %d" % len(notes))


@command("note add KIND ID TEXT")
def note_add(app, args):
    st = app.state
    kind = check_kind(args[0])
    id, _ = record_name(st, kind, args[1])
    note = st.annotations.add_note(kind, id, st.clock.today, app.user,
                                   validate.name(args[2], "note"))
    app.say("added note %d to %s %s" % (note.no, kind, id))


@query("note list KIND ID")
def note_list(app, args):
    st = app.state
    kind = check_kind(args[0])
    id, _ = record_name(st, kind, args[1])
    app.table([table.number("no"), table.text("date"), table.text("user"), table.text("note")],
              [(n.no, format_date(n.date), n.user, n.text)
               for n in st.annotations.notes(kind, id)])


@command("note remove KIND ID NO")
def note_remove(app, args):
    st = app.state
    kind = check_kind(args[0])
    id, _ = record_name(st, kind, args[1])
    if not args[2].isdigit():
        raise CommandError("invalid number %s" % args[2])
    st.annotations.remove_note(kind, id, int(args[2]))
    app.say("removed note %s from %s %s" % (args[2], kind, id))


@command("tag add KIND ID TAG")
def tag_add(app, args):
    st = app.state
    kind = check_kind(args[0])
    id, _ = record_name(st, kind, args[1])
    tag = check_tag(args[2])
    st.annotations.add_tag(kind, id, tag)
    app.say("tagged %s %s %s" % (kind, id, tag))


@command("tag remove KIND ID TAG")
def tag_remove(app, args):
    st = app.state
    kind = check_kind(args[0])
    id, _ = record_name(st, kind, args[1])
    st.annotations.remove_tag(kind, id, args[2])
    app.say("untagged %s %s %s" % (kind, id, args[2]))


@query("tag list")
def tag_list(app, args):
    app.table([table.text("tag"), table.number("count")], app.state.annotations.tag_counts())


@query("tag show TAG")
def tag_show(app, args):
    st = app.state
    app.table([table.text("kind"), table.text("id"), table.text("name")],
              [(kind, id, record_name(st, kind, id)[1])
               for kind, id in st.annotations.tagged(args[0])])
