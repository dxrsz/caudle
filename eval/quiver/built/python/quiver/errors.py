"""Errors raised while parsing or running a statement.

Any QuiverError aborts the statement; the driver prints ``error: <message>``
and rolls back whatever the statement had changed.
"""


class QuiverError(Exception):
    """A statement could not be carried out.

    pos, when known, is the offset in the statement text of the place the
    error belongs to (a token, function name or operator).
    """

    def __init__(self, message, pos=None):
        super().__init__(message)
        self.message = message
        self.pos = pos


class ParseError(QuiverError):
    """The statement text could not be understood."""


class UnknownStatement(QuiverError):
    """The statement does not start with a known clause keyword."""

    def __init__(self, word, pos=None):
        super().__init__("unknown statement " + word, pos)


class QueryError(QuiverError):
    """The statement parsed but failed while running."""
