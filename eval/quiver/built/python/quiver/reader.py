"""Assembles input lines into statements.

A statement may span lines: a line ending in a backslash continues on the
next, as does one that ends inside brackets or inside quoted text. ``;``
ends a statement, so several may share a line. ``//`` outside quotes starts
a comment that runs to the end of the line.

Each statement remembers the physical lines it came from, so that an error
can be shown on the line as typed. Comments and continuation backslashes
are blanked out rather than removed, which keeps every character of a
statement at the same column as in its line.
"""

_OPEN = "([{"
_CLOSE = ")]}"


class Statement:
    """The text of one statement and where it sits in the input lines."""

    def __init__(self, text, buffer, start, lines):
        self.text = text          # stripped statement text
        self._buffer = buffer     # the joined lines it came from
        self._start = start       # offset of text within buffer
        self._lines = lines       # the physical lines as typed

    def locate(self, pos):
        """(line within the statement from 1, column from 1, line as typed) of an offset in text."""
        offset = self._start + pos
        line_index = self._buffer.count("\n", 0, offset)
        line_start = self._buffer.rfind("\n", 0, offset) + 1
        first_line = self._buffer.count("\n", 0, self._start)
        column = offset - line_start + 1
        typed = self._lines[line_index] if line_index < len(self._lines) else ""
        return line_index - first_line + 1, column, typed

    @property
    def multiline(self):
        return "\n" in self.text

    def __str__(self):
        return self.text


class StatementReader:
    def __init__(self):
        self.lines = []      # physical lines of the unfinished statement
        self.buffer = ""     # those lines joined, continuation backslashes blanked
        self.done = 0        # offset in buffer up to which statements were handed out
        self.backslash = False   # whether the last line asked to be continued

    def add(self, line):
        """Adds a line; returns the Statements it completes (possibly none).

        A statement left open by a bracket or quote is not continued by a line
        that plainly starts a new statement (a statement keyword at the very
        start of the line): the open one is ended there, so that one unclosed
        bracket does not swallow the rest of the input.
        """
        if self.lines and not self.backslash and starts_statement(line):
            return self.finish() + self.add(line)
        stripped = line.rstrip()
        continued = stripped.endswith("\\")
        self.backslash = continued
        logical = line
        if continued:
            cut = len(stripped) - 1
            logical = line[:cut] + " " + line[cut + 1:]
        self.buffer = logical if not self.lines else self.buffer + "\n" + logical
        self.lines.append(line)
        spans, rest_start, incomplete = scan(self.buffer, self.done)
        if not (continued or incomplete):
            spans.append((rest_start, len(self.buffer)))
        statements = self._make(spans)
        if continued or incomplete:
            self.done = rest_start
        else:
            self.lines = []
            self.buffer = ""
            self.done = 0
        return statements

    def finish(self):
        """The unfinished statement at the end of input, if any."""
        if not self.lines:
            return []
        spans, rest_start, _ = scan(self.buffer, self.done)
        statements = self._make(spans + [(rest_start, len(self.buffer))])
        self.lines = []
        self.buffer = ""
        self.done = 0
        self.backslash = False
        return statements

    def _make(self, spans):
        out = []
        cleaned = blank_comments(self.buffer)
        for a, b in spans:
            raw = cleaned[a:b]
            text = raw.strip()
            if not text:
                continue
            start = a + (len(raw) - len(raw.lstrip()))
            out.append(Statement(text, cleaned, start, list(self.lines)))
        return out


# Words that begin a statement (clauses, schema commands, transaction control).
STATEMENT_WORDS = {
    "MATCH", "OPTIONAL", "CREATE", "MERGE", "RETURN", "WITH", "UNWIND", "SET", "REMOVE",
    "DELETE", "DETACH", "CALL", "LOAD", "DROP", "SHOW", "DUMP", "DEFINE", "RUN",
    "BEGIN", "COMMIT", "ROLLBACK", "FOREACH", "PROFILE",
    "CHECKPOINT", "RESTORE", "DIFF", "USE", "COPY", "FROM", "RENAME",
    "HISTORY", "UNDO", "REDO", "GRANT", "REVOKE", "CHECK", "REPAIR", "HELP",
}


def starts_statement(line):
    """Whether a line begins, at its first character, with a statement keyword or ':command'."""
    if line.startswith(":"):
        return True
    word = []
    for c in line:
        if c.isalpha():
            word.append(c)
        else:
            break
    if not word:
        return False
    rest = line[len(word):]
    return "".join(word).upper() in STATEMENT_WORDS and (rest == "" or not (rest[0].isalnum() or rest[0] == "_"))


def scan(text, start=0):
    """Finds the statements in text from offset start, split at top-level semicolons.

    Returns (spans of complete statements, start of the unfinished last one,
    whether it is unfinished because a bracket or quote is still open).
    """
    spans = []
    depth = 0
    quote = None
    i = start
    n = len(text)
    while i < n:
        c = text[i]
        if quote:
            if c == "\\" and quote != "`" and i + 1 < n:
                i += 2
                continue
            if c == quote:
                quote = None
            i += 1
            continue
        if c in "'\"`":
            quote = c
        elif c == "/" and text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
            continue
        elif c in _OPEN:
            depth += 1
        elif c in _CLOSE:
            depth = max(0, depth - 1)
        elif c == ";" and depth == 0:
            spans.append((start, i))
            start = i + 1
        i += 1
    return spans, start, depth > 0 or quote is not None


def blank_comments(text):
    """Replaces // comments (outside quotes) with spaces, keeping every offset."""
    out = list(text)
    quote = None
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if quote:
            if c == "\\" and quote != "`" and i + 1 < n:
                i += 2
                continue
            if c == quote:
                quote = None
            i += 1
            continue
        if c in "'\"`":
            quote = c
        elif c == "/" and text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            for k in range(i, j):
                out[k] = " "
            i = j
            continue
        i += 1
    return "".join(out)
