"""Turns statement text into tokens.

Each token remembers where it starts and ends in the source so that the
parser can recover the text of an expression as written (used for column
names).
"""

from .errors import ParseError

# Token kinds
IDENT = "ident"          # bare identifier or keyword
QIDENT = "qident"        # `quoted identifier` (never a keyword)
INT = "int"
FLOAT = "float"
STRING = "string"
PARAM = "param"          # $name
OP = "op"                # punctuation / operator
EOF = "eof"

# Multi-character operators, longest first.
_OPERATORS = ["<>", "<=", ">=", "!=", "=~", "..", "+="]
_SINGLE = set("()[]{},.:;|+-*/%^=<>")

_ESCAPES = {
    '"': '"', "'": "'", "\\": "\\", "n": "\n", "t": "\t", "r": "\r",
    "b": "\b", "f": "\f",
}


class Token:
    __slots__ = ("kind", "value", "start", "end")

    def __init__(self, kind, value, start, end):
        self.kind = kind
        self.value = value
        self.start = start
        self.end = end

    def is_keyword(self, *words):
        return self.kind == IDENT and self.value.upper() in words

    def is_op(self, *ops):
        return self.kind == OP and self.value in ops

    def describe(self):
        if self.kind == EOF:
            return "end of input"
        return None

    def __repr__(self):
        return "Token(%s, %r)" % (self.kind, self.value)


def tokenize(text):
    tokens = []
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if c.isspace():
            i += 1
            continue
        if text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
            continue
        if text.startswith("/*", i):
            j = text.find("*/", i + 2)
            if j < 0:
                raise ParseError("unterminated comment", i)
            i = j + 2
            continue
        start = i
        if c.isdigit():
            i, tok = _number(text, i)
            tokens.append(tok)
            continue
        if c.isalpha() or c == "_":
            while i < n and (text[i].isalnum() or text[i] == "_"):
                i += 1
            tokens.append(Token(IDENT, text[start:i], start, i))
            continue
        if c == "`":
            j = i + 1
            buf = []
            while True:
                if j >= n:
                    raise ParseError("unterminated quoted name", start)
                if text[j] == "`":
                    if j + 1 < n and text[j + 1] == "`":
                        buf.append("`")
                        j += 2
                        continue
                    break
                buf.append(text[j])
                j += 1
            i = j + 1
            tokens.append(Token(QIDENT, "".join(buf), start, i))
            continue
        if c in "'\"":
            i, value = _string(text, i)
            tokens.append(Token(STRING, value, start, i))
            continue
        if c == "$":
            j = i + 1
            while j < n and (text[j].isalnum() or text[j] == "_"):
                j += 1
            if j == i + 1:
                raise ParseError("unexpected $", i)
            tokens.append(Token(PARAM, text[i + 1:j], start, j))
            i = j
            continue
        for op in _OPERATORS:
            if text.startswith(op, i):
                tokens.append(Token(OP, op, start, i + len(op)))
                i += len(op)
                break
        else:
            if c in _SINGLE:
                tokens.append(Token(OP, c, start, i + 1))
                i += 1
            else:
                raise ParseError("unexpected " + c, i)
    tokens.append(Token(EOF, None, n, n))
    return tokens


def _number(text, i):
    start = i
    n = len(text)
    if text.startswith(("0x", "0X"), i):
        j = i + 2
        while j < n and text[j] in "0123456789abcdefABCDEF":
            j += 1
        if j == i + 2:
            _check_number_end(text, j)
        _check_number_end(text, j)
        return j, Token(INT, int(text[i + 2:j], 16), start, j)
    while i < n and text[i].isdigit():
        i += 1
    is_float = False
    if i + 1 < n and text[i] == "." and text[i + 1].isdigit():
        is_float = True
        i += 1
        while i < n and text[i].isdigit():
            i += 1
    if i < n and text[i] in "eE":
        j = i + 1
        if j < n and text[j] in "+-":
            j += 1
        if j < n and text[j].isdigit():
            is_float = True
            i = j
            while i < n and text[i].isdigit():
                i += 1
    _check_number_end(text, i)
    raw = text[start:i]
    if is_float:
        return i, Token(FLOAT, float(raw), start, i)
    return i, Token(INT, int(raw), start, i)


def _check_number_end(text, i):
    """A number running straight into letters (``1abc``) is one bad token."""
    if i < len(text) and (text[i].isalpha() or text[i] == "_"):
        j = i
        while j > 0 and (text[j - 1].isalnum() or text[j - 1] == "_" or text[j - 1] == "."):
            j -= 1
        k = i
        while k < len(text) and (text[k].isalnum() or text[k] == "_"):
            k += 1
        raise ParseError("unexpected " + text[j:k], j)


def _string(text, i):
    start = i
    quote = text[i]
    i += 1
    n = len(text)
    buf = []
    while True:
        if i >= n:
            raise ParseError("unterminated string", start)
        c = text[i]
        if c == quote:
            return i + 1, "".join(buf)
        if c == "\\":
            if i + 1 >= n:
                raise ParseError("unterminated string", start)
            e = text[i + 1]
            if e in _ESCAPES:
                buf.append(_ESCAPES[e])
                i += 2
                continue
            if e in "uU":
                width = 4 if e == "u" else 8
                hexdigits = text[i + 2:i + 2 + width]
                if len(hexdigits) != width or any(h not in "0123456789abcdefABCDEF" for h in hexdigits):
                    raise ParseError("invalid escape in string", i)
                buf.append(chr(int(hexdigits, 16)))
                i += 2 + width
                continue
            raise ParseError("invalid escape in string", i)
        buf.append(c)
        i += 1
