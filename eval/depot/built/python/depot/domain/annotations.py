"""Notes and tags attached to records (products, customers, orders,
invoices, purchase orders), keyed by (kind, id)."""
import re

from ..errors import CommandError

KINDS = ("product", "customer", "order", "invoice", "po")
_TAG = re.compile(r"[a-z][a-z0-9-]*\Z")


def check_kind(text):
    if text not in KINDS:
        raise CommandError("cannot annotate %s" % text)
    return text


def check_tag(text):
    if not _TAG.match(text):
        raise CommandError("invalid tag %s" % text)
    return text


class Note:
    def __init__(self, no, date, user, text):
        self.no = no
        self.date = date
        self.user = user
        self.text = text


class Annotations:
    def __init__(self):
        self._notes = {}  # (kind, id) -> [Note]
        self._next_note = {}  # (kind, id) -> next note number
        self._tags = {}  # (kind, id) -> [tag] in the order added

    # notes
    def add_note(self, kind, id, date, user, text):
        key = (kind, id)
        no = self._next_note.get(key, 1)
        self._next_note[key] = no + 1
        note = Note(no, date, user, text)
        self._notes.setdefault(key, []).append(note)
        return note

    def notes(self, kind, id):
        return list(self._notes.get((kind, id), []))

    def remove_note(self, kind, id, no):
        notes = self._notes.get((kind, id), [])
        for n in notes:
            if n.no == no:
                notes.remove(n)
                return
        raise CommandError("no note %d on %s %s" % (no, kind, id))

    # tags
    def add_tag(self, kind, id, tag):
        tags = self._tags.setdefault((kind, id), [])
        if tag in tags:
            raise CommandError("%s %s is already tagged %s" % (kind, id, tag))
        tags.append(tag)

    def remove_tag(self, kind, id, tag):
        tags = self._tags.get((kind, id), [])
        if tag not in tags:
            raise CommandError("%s %s is not tagged %s" % (kind, id, tag))
        tags.remove(tag)

    def tags(self, kind, id):
        return sorted(self._tags.get((kind, id), []))

    def tag_counts(self):
        counts = {}
        for tags in self._tags.values():
            for t in tags:
                counts[t] = counts.get(t, 0) + 1
        return sorted(counts.items())

    def tagged(self, tag):
        """(kind, id) of records carrying ``tag``, in kind then id order."""
        keys = [k for k, tags in self._tags.items() if tag in tags]
        return sorted(keys, key=lambda k: (KINDS.index(k[0]), k[1]))

    # identity changes
    def _rekey(self, kind, old, new):
        old_key, new_key = (kind, old), (kind, new)
        for note in self._notes.pop(old_key, []):
            self.add_note(kind, new, note.date, note.user, note.text)
        self._next_note.pop(old_key, None)
        moved = self._tags.pop(old_key, [])
        tags = self._tags.setdefault(new_key, [])
        tags += [t for t in moved if t not in tags]
        if not tags:
            del self._tags[new_key]

    def rename_sku(self, old, new):
        self._rekey("product", old, new)

    def rename_customer(self, old, new):
        self._rekey("customer", old, new)
