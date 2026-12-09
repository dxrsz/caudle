"""Users, their roles, and what each role may do.

Every command belongs to an area. Showing things is the ``view`` area;
the others are listed in ``COMMAND_AREAS``; anything else is ``admin``.
"""
import re

from ..errors import CommandError

ROLES = ("admin", "sales", "warehouse", "accounts", "viewer")
SYSTEM = "system"

VIEW, SALES, WAREHOUSE, ACCOUNTS, ADMIN = "view", "sales", "warehouse", "accounts", "admin"
ROLE_AREAS = {
    "viewer": {VIEW},
    "sales": {VIEW, SALES},
    "warehouse": {VIEW, WAREHOUSE},
    "accounts": {VIEW, ACCOUNTS},
    "admin": {VIEW, SALES, WAREHOUSE, ACCOUNTS, ADMIN},
}

# Areas by command name; a name of one word covers all its sub-commands.
COMMAND_AREAS = {
    ("login",): VIEW,
    ("customer", "add"): SALES,
    ("customer", "set"): SALES,
    ("customer", "remove"): SALES,
    ("customer", "merge"): SALES,
    ("note",): SALES,
    ("tag",): SALES,
    ("customer", "hold"): ACCOUNTS,
    ("order", "ship"): WAREHOUSE,
    ("order", "approve"): ACCOUNTS,
    ("order", "reject"): ACCOUNTS,
    ("order",): SALES,
    ("discount",): SALES,
    ("promo",): SALES,
    ("quote",): SALES,
    ("return",): SALES,
    ("stock",): WAREHOUSE,
    ("count",): WAREHOUSE,
    ("transfer",): WAREHOUSE,
    ("bin",): WAREHOUSE,
    ("carton",): WAREHOUSE,
    ("warehouse",): WAREHOUSE,
    ("po",): WAREHOUSE,
    ("supplier",): WAREHOUSE,
    ("carrier",): WAREHOUSE,
    ("lot",): WAREHOUSE,
    ("invoice",): ACCOUNTS,
    ("payment",): ACCOUNTS,
    ("ledger",): ACCOUNTS,
    ("period",): ACCOUNTS,
    ("year",): ACCOUNTS,
    ("dunning",): ACCOUNTS,
    ("bill",): ACCOUNTS,
    ("budget",): ACCOUNTS,
    ("standing",): SALES,
    ("currency",): ACCOUNTS,
    ("undo",): ADMIN,
    ("redo",): ADMIN,
}
# Some commands' areas depend on their arguments (see area_for).
ACCOUNTS_FIELDS = ("limit",)


def area_for(name, args, readonly):
    """The area a command falls in, given its name and arguments."""
    if name == ("customer", "set") and len(args) > 1 and args[1] in ACCOUNTS_FIELDS:
        return ACCOUNTS
    if name == ("import", "csv") and args[:1] == ["customers"]:
        return SALES
    if name == ("report", "reorder"):
        return WAREHOUSE if args else VIEW
    if name in COMMAND_AREAS:
        return COMMAND_AREAS[name]
    if readonly:
        return VIEW
    return COMMAND_AREAS.get(name[:1], ADMIN)


_NAME = re.compile(r"[a-z][a-z0-9_-]*\Z")


class User:
    def __init__(self, name, role):
        self.name = name
        self.role = role

    def may(self, area):
        return area in ROLE_AREAS[self.role]


class Users:
    def __init__(self):
        self._by_name = {SYSTEM: User(SYSTEM, "admin")}

    def add(self, name, role):
        if not _NAME.match(name):
            raise CommandError("invalid user name %s" % name)
        if role not in ROLES:
            raise CommandError("invalid role %s" % role)
        if name in self._by_name:
            raise CommandError("user %s already exists" % name)
        self._by_name[name] = User(name, role)

    def get(self, name):
        u = self._by_name.get(name)
        if u is None:
            raise CommandError("no user %s" % name)
        return u

    def all(self):
        return [self._by_name[k] for k in sorted(self._by_name)]
