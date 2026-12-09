"""Scheduled jobs: commands run every N days, or on a day each month."""
import calendar as _cal
import datetime
import re

from ..errors import CommandError

_NAME = re.compile(r"[a-z][a-z0-9_-]*\Z")


def _month_day(year, month, day):
    """``day`` of the month, or its last day if the month is too short."""
    return datetime.date(year, month, min(day, _cal.monthrange(year, month)[1]))


class Job:
    def __init__(self, seq, name, command, user, every=None, monthly=None):
        self.seq = seq
        self.name = name
        self.command = command
        self.user = user
        self.every = every  # days, or None
        self.monthly = monthly  # day of month, or None
        self.next = None

    def schedule(self):
        if self.every:
            return "every %d day%s" % (self.every, "" if self.every == 1 else "s")
        return "monthly %d" % self.monthly

    def first_after(self, today):
        """The first run after ``today``."""
        if self.every:
            return today + datetime.timedelta(days=self.every)
        d = _month_day(today.year, today.month, self.monthly)
        if d > today:
            return d
        y, m = (today.year + 1, 1) if today.month == 12 else (today.year, today.month + 1)
        return _month_day(y, m, self.monthly)

    def advance(self):
        """Move ``next`` on past the run that just happened."""
        self.next = self.first_after(self.next)


class Jobs:
    def __init__(self):
        self._by_name = {}
        self._seq = 0

    def add(self, job_args, today):
        name = job_args["name"]
        if not _NAME.match(name):
            raise CommandError("invalid job name %s" % name)
        if name in self._by_name:
            raise CommandError("job %s already exists" % name)
        self._seq += 1
        job = Job(self._seq, **job_args)
        job.next = job.first_after(today)
        self._by_name[name] = job
        return job

    def remove(self, name):
        if name not in self._by_name:
            raise CommandError("no job %s" % name)
        del self._by_name[name]

    def all(self):
        return sorted(self._by_name.values(), key=lambda j: j.seq)

    def due_on(self, date):
        """Jobs due on ``date``, in the order they were added."""
        return [j for j in self.all() if j.next == date]
