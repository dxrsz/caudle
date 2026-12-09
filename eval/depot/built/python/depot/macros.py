"""User-defined macros: named blocks of script lines with parameters."""
import re

from .errors import CommandError

MAX_DEPTH = 50
_NAME = re.compile(r"[a-z][a-z0-9_-]*\Z")
_PARAM = re.compile(r"[A-Za-z_][A-Za-z0-9_]*\Z")
RESERVED = ("if", "else", "end", "repeat", "while", "define")


class TooDeep(Exception):
    """Macro calls nested too deep; abandons the whole outermost call."""


class Macro:
    def __init__(self, name, params, lines):
        self.name = name
        self.params = params
        self.lines = lines

    @property
    def usage(self):
        return " ".join([self.name] + [p.upper() for p in self.params])

    def expand(self, args):
        """The body with each ``$PARAM`` / ``${PARAM}`` replaced by its argument."""
        values = dict(zip(self.params, args))

        def rep(m):
            name = m.group(1) or m.group(2)
            return values[name] if name in values else m.group(0)

        pattern = re.compile(r"\$(?:\{([A-Za-z_][A-Za-z0-9_]*)\}|([A-Za-z_][A-Za-z0-9_]*))")
        return [pattern.sub(rep, line) for line in self.lines]


def parse_header(text, is_builtin):
    """``NAME PARAMETERS...`` of a define line -> (name, params)."""
    words = text.split()
    if not words:
        raise CommandError("usage: define NAME [PARAMETERS...]")
    name, params = words[0], words[1:]
    if not _NAME.match(name):
        raise CommandError("invalid macro name %s" % name)
    if is_builtin(name) or name in RESERVED:
        raise CommandError("%s is a built-in command" % name)
    for p in params:
        if not _PARAM.match(p):
            raise CommandError("invalid parameter %s" % p)
    if len(set(params)) != len(params):
        raise CommandError("repeated parameter")
    return name, params
