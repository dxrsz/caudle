"""Command registration and dispatch.

A command is registered with its usage line, e.g. ``product add CODE NAME PRICE``.
The leading lowercase words are the command name; the rest describe the
arguments and determine how many words the command accepts:

    NAME        one required word
    [NAME]      one optional word
    [min MONEY] an optional group of words, given all together or not at all
    NAME...     one or more words (only last)
    [NAME...]   zero or more words (only last)

Literal lowercase words after the name (e.g. ``to``) are treated as required
argument slots too, and handlers may check them.
"""

from .errors import CommandError


class Command:
    def __init__(self, usage, handler, readonly=False, raw=False):
        self.usage = usage
        self.handler = handler
        self.readonly = readonly  # only shows things; not audited
        self.raw = raw  # handler takes the rest of the line as text, not words
        # A usage may give alternatives separated by " | ", each written out
        # in full; the command accepts what any of them accepts.
        alternatives = [_Arity(alt) for alt in usage.split(" | ")]
        self.name = alternatives[0].name
        self._alternatives = alternatives

    def accepts(self, n):
        return any(a.accepts(n) for a in self._alternatives)


class _Arity:
    """How many argument words one usage line allows."""

    def __init__(self, usage):
        parts = usage.split()
        name = []
        while parts and _is_name_word(parts[0]):
            name.append(parts.pop(0))
        self.name = tuple(name)
        # Allowed argument counts: a set, plus a flag for "or more".
        counts = {0}
        self.open_ended = False
        group = None
        for p in parts:
            if group is not None:
                group += 1
                if p.endswith("]"):
                    counts |= {c + group for c in counts}
                    group = None
                continue
            if p.startswith("[") and not p.endswith("]"):
                group = 1
                continue
            optional = p.startswith("[")
            if p.rstrip("]").endswith("..."):
                self.open_ended = True
                if optional:
                    continue
            if optional:
                counts |= {c + 1 for c in counts}
            else:
                counts = {c + 1 for c in counts}
        self.counts = counts

    def accepts(self, n):
        if self.open_ended:
            return n >= min(self.counts)
        return n in self.counts


def _is_name_word(w):
    return w.islower() and w.replace("-", "").replace("_", "").isalpha()


class Registry:
    def __init__(self):
        self._commands = {}

    def command(self, usage, readonly=False, raw=False):
        """Decorator registering a handler ``fn(app, args)`` under ``usage``.

        A command changes state unless ``readonly``; see ``query``. A ``raw``
        command's handler is ``fn(app, text)`` with the rest of the line."""

        def wrap(fn):
            cmd = Command(usage, fn, readonly, raw)
            if cmd.name in self._commands:
                raise ValueError("duplicate command %r" % (cmd.name,))
            self._commands[cmd.name] = cmd
            return fn

        return wrap

    def all(self):
        """Every registered command, in name order."""
        return [self._commands[k] for k in sorted(self._commands)]

    def is_builtin(self, word):
        """True if ``word`` alone is a built-in command."""
        return (word,) in self._commands

    def find(self, words):
        """The built-in command ``words`` start with, or None."""
        for length in range(len(words), 0, -1):
            cmd = self._commands.get(tuple(words[:length]))
            if cmd is not None:
                return cmd
        return None

    def resolve(self, words):
        """Find the command for ``words``; returns (command, args)."""
        for length in range(len(words), 0, -1):
            cmd = self._commands.get(tuple(words[:length]))
            if cmd is not None:
                return cmd, words[length:]
        # Name the deepest known group, if any, for a clearer error.
        prefixes = {name[:k] for name in self._commands for k in range(1, len(name))}
        for length in range(len(words), 0, -1):
            if tuple(words[:length]) in prefixes:
                if length < len(words):
                    raise CommandError("unknown command %s" % " ".join(words[:length + 1]))
                raise CommandError("usage: " + self._group_usage(tuple(words[:length])))
        raise CommandError("unknown command %s" % words[0])

    def _group_usage(self, prefix):
        subs = sorted({name[len(prefix)] for name in self._commands
                       if name[:len(prefix)] == prefix and len(name) > len(prefix)})
        return "%s %s ..." % (" ".join(prefix), "|".join(subs))

    def dispatch(self, app, words):
        """Run a (non-raw) command; returns it."""
        cmd, args = self.resolve(words)
        self.check_args(cmd, args)
        cmd.handler(app, args)
        return cmd

    def check_args(self, cmd, args):
        if not cmd.accepts(len(args)):
            raise CommandError("usage: " + cmd.usage)


registry = Registry()
command = registry.command


def query(usage):
    """Register a command that only shows things."""
    return registry.command(usage, readonly=True)
