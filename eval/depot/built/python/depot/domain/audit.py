"""The audit log: every command that changed something."""


class AuditEntry:
    def __init__(self, seq, date, command, expanded, data=None, user="system", by_job=False,
                 group=None):
        self.seq = seq
        self.date = date
        self.command = command  # as typed
        self.expanded = expanded  # with variables substituted, for replay
        self.data = data  # data lines the command read, if any
        self.user = user  # who typed it
        self.by_job = by_job  # run by a scheduled job, set off by an earlier entry
        self.group = group  # transaction number, for commands in one


class AuditLog:
    def __init__(self):
        self.entries = []

    def record(self, date, command, expanded, data=None, user="system", by_job=False,
               group=None):
        self.entries.append(AuditEntry(len(self.entries) + 1, date, command, expanded,
                                       data, user, by_job, group))

    def select(self, last=None, match=None):
        found = [e for e in self.entries if match is None or match in e.command]
        if last is not None:
            found = found[-last:] if last else []
        return found
