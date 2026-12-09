"""Splitting a script line into words."""

from .errors import CommandError


def split_spans(line):
    """Split a line into words; returns [(word, end offset in line)].

    Double quotes group words; there are no escapes."""
    words = []
    i, n = 0, len(line)
    while i < n:
        c = line[i]
        if c == " " or c == "\t":
            i += 1
            continue
        if c == '"':
            end = line.find('"', i + 1)
            if end < 0:
                raise CommandError("unterminated quote")
            words.append((line[i + 1:end], end + 1))
            i = end + 1
            continue
        start = i
        while i < n and line[i] not in ' \t"':
            i += 1
        words.append((line[start:i], i))
    return words


def split_words(line):
    return [w for w, _ in split_spans(line)]


def quote(word):
    """Write a word so that ``split_words`` reads it back unchanged."""
    if word == "" or " " in word or "\t" in word:
        return '"%s"' % word
    return word


def join_words(words):
    return " ".join(quote(w) for w in words)
