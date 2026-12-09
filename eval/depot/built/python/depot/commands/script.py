"""Script commands: variables and expressions."""
import re

from .. import expr, table
from ..errors import CommandError
from ..functions import evaluate
from ..registry import registry

_LET = re.compile(r"\s*([A-Za-z_][A-Za-z0-9_]*)\s*=(.*)\Z")


@registry.command("let NAME = EXPRESSION", readonly=True, raw=True)
def let(app, text):
    m = _LET.match(text)
    if not m or not m.group(2).strip():
        raise CommandError("usage: let NAME = EXPRESSION")
    app.variables[m.group(1)] = evaluate(app, m.group(2))


@registry.command("print EXPRESSION", readonly=True, raw=True)
def print_(app, text):
    """``print EXPRESSION``, or ``print invoice|order ID [using NAME]``."""
    words = text.split()
    if words[:1] in (["invoice"], ["order"]):
        _print_document(app, words)
        return
    if not text.strip():
        raise CommandError("usage: print EXPRESSION")
    app.say(expr.to_text(evaluate(app, text)))


def _print_document(app, words):
    from .. import documents, templates
    from ..functions import functions
    usage = "usage: print %s ID [using NAME]" % words[0]
    if len(words) not in (2, 4) or (len(words) == 4 and words[2] != "using"):
        raise CommandError(usage)
    kind, st = words[0], app.state
    # substitution used literal form; ids are plain words, so strip quotes
    doc_id = words[1].strip('"')
    if kind == "invoice":
        ctx = documents.invoice_context(st, st.invoices.get(doc_id))
    else:
        ctx = documents.order_context(st, st.orders.get(doc_id))
    if len(words) == 4:
        lines = app.templates.get(words[3])
        if lines is None:
            raise CommandError("no template %s" % words[3])
    else:
        lines = templates.BUILTIN[kind]
    for line in templates.render(lines, ctx, functions(app)):
        app.say(line)


@registry.command("macro list", readonly=True)
def macro_list(app, args):
    app.table([table.text("name"), table.text("parameters"), table.number("lines")],
              [(m.name, " ".join(m.params) or "-", len(m.lines))
               for m in sorted(app.macros.values(), key=lambda m: m.name)])


@registry.command("find WHAT [where EXPRESSION] [sort FIELD [desc]] [limit N] [show FIELD,...]",
                  readonly=True, raw=True)
def find(app, text):
    from .. import finder
    app.table(*finder.run(app, text))


@registry.command("summarize WHAT by FIELD[,FIELD] AGGREGATE,... [where EXPRESSION]",
                  readonly=True, raw=True)
def summarize(app, text):
    from .. import summary
    app.table(*summary.run(app, text))


@registry.command("search WORDS...", readonly=True)
def search(app, args):
    from .. import search as engine
    app.table([table.text("kind"), table.text("id"), table.text("name"), table.number("score")],
              engine.search(app.state, " ".join(args)))
