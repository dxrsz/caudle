"""Script structure: if/else/end, repeat/end and while/end blocks.

The whole script is parsed into a tree first, then run. A node is one of
    ("line", text, data)                data: lines after it up to "." for
                                        commands that read data (else None)
    ("error", message)                  printed as an error when reached
    ("if", condition, then_nodes, else_nodes)
    ("repeat", count, body)
    ("while", condition, body)
    ("define", header, raw_lines)      a macro; its body is kept as text
    ("template", name, raw_lines)      a document template, up to a bare "end"
"""

MAX_LOOPS = 10000
END_OF_DATA = "."


def reads_data(line):
    """True for commands followed by data lines, ended by a line of '.'."""
    return line.split()[:2] == ["import", "csv"]


OPENERS = ("if", "repeat", "while", "define")


def _head(line):
    """(first word, rest) of a line, or (None, None) for blank/comment."""
    s = line.strip()
    if not s or s.startswith("#"):
        return None, None
    parts = s.split(None, 1)
    return parts[0], (parts[1] if len(parts) > 1 else "")


def parse(lines):
    nodes, i, _ = _parse(lines, 0, top=True)
    return nodes


def _parse(lines, i, top=False):
    """Parse until a matching ``else``/``end`` (not consumed) or the end.
    Returns (nodes, index, terminator word or None)."""
    nodes = []
    while i < len(lines):
        word, rest = _head(lines[i])
        if word in ("else", "end") and rest == "":
            if top:
                nodes.append(("error", "%s without a block" % word))
                i += 1
                continue
            return nodes, i, word
        if word == "template" and rest.split()[:1] == ["define"]:
            j = i + 1
            while j < len(lines) and lines[j].strip() != "end":
                j += 1
            if j == len(lines):
                nodes.append(("error", "template without end"))
                return nodes, j, None
            nodes.append(("template", rest[len("define"):].strip(), lines[i + 1:j]))
            i = j + 1
            continue
        if word == "define":
            raw, i = _raw_body(lines, i + 1)
            if i is None:
                nodes.append(("error", "define without end"))
                return nodes, len(lines), None
            nodes.append(("define", rest, raw))
            continue
        if word in OPENERS:
            start = i
            body, i, term = _parse(lines, i + 1)
            else_body = []
            if word == "if" and term == "else":
                else_body, i, term = _parse(lines, i + 1)
            elif term == "else":
                # an else inside repeat/while has no if to belong to
                body.append(("error", "else without a block"))
                more, i, term = _parse(lines, i + 1)
                body += more
            if term != "end":
                nodes.append(("error", "%s without end" % word))
                return nodes, len(lines), None
            i += 1
            if word == "if":
                nodes.append(("if", rest, body, else_body))
            else:
                nodes.append((word, rest, body))
            del start
            continue
        if reads_data(lines[i]):
            data = []
            j = i + 1
            while j < len(lines) and lines[j].strip() != END_OF_DATA:
                data.append(lines[j])
                j += 1
            if j == len(lines):
                nodes.append(("error", "data not ended with ."))
                return nodes, j, None
            nodes.append(("line", lines[i], data))
            i = j + 1
            continue
        nodes.append(("line", lines[i], None))
        i += 1
    return nodes, i, None


def _raw_body(lines, i):
    """Lines up to the ``end`` matching an opener just before ``i``.
    Returns (lines, index after the end) or (lines, None) if there is none."""
    depth = 0
    body = []
    while i < len(lines):
        word, rest = _head(lines[i])
        if word == "template" and rest.split()[:1] == ["define"]:
            # template bodies are not script: copy through to their bare end
            while i < len(lines) and lines[i].strip() != "end":
                body.append(lines[i])
                i += 1
            if i < len(lines):
                body.append(lines[i])
                i += 1
            continue
        if reads_data(lines[i]):
            while i < len(lines) and lines[i].strip() != END_OF_DATA:
                body.append(lines[i])
                i += 1
            if i < len(lines):
                body.append(lines[i])
                i += 1
            continue
        if word in OPENERS:
            depth += 1
        elif word == "end" and rest == "":
            if depth == 0:
                return body, i + 1
            depth -= 1
        body.append(lines[i])
        i += 1
    return body, None
