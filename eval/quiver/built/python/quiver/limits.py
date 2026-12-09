"""Guard rails on what one statement may do (:limit)."""

from .errors import QueryError

NAMES = ("rows", "steps", "changes")


class Limits:
    def __init__(self):
        self.values = {name: None for name in NAMES}   # None: off
        self.admins = False    # whether limits apply to admins too

    def set(self, name, value):
        """value is a whole number, or None for off."""
        if name == "admins":
            if value not in ("on", "off"):
                raise QueryError("the admins limit is on or off")
            self.admins = value == "on"
            return
        if name not in self.values:
            raise QueryError("unknown limit " + name)
        if value is not None and (type(value) is not int or value < 0):
            raise QueryError("a limit must be a non-negative integer or off")
        self.values[name] = value

    def rows(self):
        out = [["admins", "on" if self.admins else "off"]]
        for name in sorted(self.values):
            v = self.values[name]
            out.append([name, "off" if v is None else v])
        return out

    def budget(self, user):
        """The limits that apply to a statement run by user, as a Budget."""
        if user is not None and user.is_admin and not self.admins:
            return None
        if all(v is None for v in self.values.values()):
            return None
        return Budget(dict(self.values))


class Budget:
    """Counts what one statement uses against its limits."""

    def __init__(self, values):
        self.values = values
        self.steps = 0

    def step(self):
        self.steps += 1
        limit = self.values["steps"]
        if limit is not None and self.steps > limit:
            raise exceeded("steps", limit)

    def check_rows(self, n):
        limit = self.values["rows"]
        if limit is not None and n > limit:
            raise exceeded("rows", limit)

    def check_changes(self, n):
        limit = self.values["changes"]
        if limit is not None and n > limit:
            raise exceeded("changes", limit)


def exceeded(name, value):
    return QueryError("limit exceeded: %s %d" % (name, value))
