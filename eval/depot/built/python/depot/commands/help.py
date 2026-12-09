"""help: what commands there are and how to use them."""
from .. import help_text, table
from ..errors import CommandError
from ..registry import query, registry


def _entries():
    """{name: usage} for every command and script form."""
    out = {cmd.name: cmd.usage for cmd in registry.all()}
    out.update(help_text.SCRIPT_FORMS)
    return out


def _describe(name):
    return help_text.COMMANDS.get(" ".join(name), ("-", None))


def _list(app, names, entries):
    app.table([table.text("command"), table.text("description")],
              [(entries[n], _describe(n)[0]) for n in sorted(names)])


@query("help [WORD...] | help search TEXT")
def help_(app, args):
    entries = _entries()
    if not args:
        words = sorted({n[0] for n in entries})
        app.table([table.text("command"), table.text("purpose")],
                  [(w, help_text.GROUPS.get(w, "-")) for w in words])
        return
    if args[0] == "search" and len(args) > 1:
        text = " ".join(args[1:]).lower()
        found = [n for n, usage in entries.items()
                 if text in usage.lower() or text in _describe(n)[0].lower()]
        _list(app, found, entries)
        return
    name = tuple(args)
    if len(name) > 1 and name in entries:
        description, example = _describe(name)
        app.say("usage: " + entries[name])
        app.say(description)
        if example:
            app.say("example: " + example)
        return
    found = [n for n in entries if n[:len(name)] == name]
    if not found:
        raise CommandError("no help for %s" % " ".join(args))
    _list(app, found, entries)
