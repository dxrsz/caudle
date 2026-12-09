"""Users, roles and what each role may read and write.

A role's READ and WRITE access are each an ``Access``: everything (``ON *``)
less some labels, or just some labels. ``admin`` may do anything.
"""

from .errors import QueryError

ADMIN = "admin"
ROOT = "root"
BUILT_IN_ROLES = ("admin", "writer", "reader")
ACCESS_KINDS = ("READ", "WRITE")


class Access:
    def __init__(self, everything=False):
        self.everything = everything
        self.labels = set()      # granted labels (when not everything)
        self.excluded = set()    # revoked labels (when everything)

    def allows(self, label):
        if self.everything:
            return label not in self.excluded
        return label in self.labels

    def allows_all(self, labels):
        """Whether every label is allowed; a node with no labels needs ON *."""
        if not labels:
            return self.everything
        return all(self.allows(l) for l in labels)

    def grant(self, label):
        if label is None:
            self.everything = True
            self.labels = set()
            self.excluded = set()
        elif self.everything:
            self.excluded.discard(label)
        else:
            self.labels.add(label)

    def revoke(self, label):
        if label is None:
            self.everything = False
            self.labels = set()
            self.excluded = set()
        elif self.everything:
            self.excluded.add(label)
        else:
            self.labels.discard(label)

    def rows(self, kind):
        """(ACCESS, ON) pairs describing this access."""
        out = []
        if self.everything:
            out.append((kind, "*"))
            out += [("DENY " + kind, ":" + l) for l in sorted(self.excluded)]
        else:
            out += [(kind, ":" + l) for l in sorted(self.labels)]
        return out


class Role:
    def __init__(self, name, read=False, write=False):
        self.name = name
        self.access = {"READ": Access(read), "WRITE": Access(write)}

    @property
    def is_admin(self):
        return self.name == ADMIN


class Security:
    def __init__(self):
        self.roles = {"admin": Role("admin", True, True), "writer": Role("writer", True, True),
                      "reader": Role("reader", True, False)}
        self.users = {ROOT: ADMIN}

    def role(self, name):
        if name not in self.roles:
            raise QueryError("unknown role " + name)
        return self.roles[name]

    def create_role(self, name):
        if name in self.roles:
            raise QueryError("role %s already exists" % name)
        self.roles[name] = Role(name)

    def create_user(self, name, role):
        if name in self.users:
            raise QueryError("user %s already exists" % name)
        self.role(role)
        self.users[name] = role

    def change_access(self, grant, kind, label, role_name):
        role = self.role(role_name)
        if role.is_admin:
            raise QueryError("the admin role always has every access")
        access = role.access[kind]
        (access.grant if grant else access.revoke)(label)

    def principal(self, user):
        if user not in self.users:
            raise QueryError("unknown user " + user)
        return Principal(user, self.roles[self.users[user]])

    def grant_rows(self):
        rows = []
        for name in sorted(self.roles):
            role = self.roles[name]
            if role.is_admin:
                rows.append({"ROLE": name, "ACCESS": "ALL", "ON": "*"})
                continue
            for kind in ACCESS_KINDS:
                for access, on in role.access[kind].rows(kind):
                    rows.append({"ROLE": name, "ACCESS": access, "ON": on})
        return rows


class Principal:
    """The user a statement runs as."""

    def __init__(self, user, role):
        self.user = user
        self.role = role

    @property
    def is_admin(self):
        return self.role.is_admin

    def can_read(self, node):
        return self.is_admin or self.role.access["READ"].allows_all(node.labels)

    def can_write(self, labels):
        return self.is_admin or self.role.access["WRITE"].allows_all(labels)


def describe_labels(labels):
    return "".join(":" + l for l in sorted(labels))
