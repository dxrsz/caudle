"""Notification rules and the outbox of messages they produce."""
from ..errors import CommandError

EVENTS = ("order.confirmed", "order.shipped", "invoice.raised", "payment.received",
          "backorder.filled", "return.created", "stock.low")


class Rule:
    def __init__(self, no, event, to, text, when=None):
        self.no = no
        self.event = event
        self.to = to
        self.text = text
        self.when = when  # expression text, or None


class Message:
    def __init__(self, no, date, to, event, text):
        self.no = no
        self.date = date
        self.to = to
        self.event = event
        self.text = text


class Notifications:
    def __init__(self):
        self._rules = {}
        self._next_rule = 1
        self.outbox = []
        self._next_message = 1

    def add(self, event, to, text, when=None):
        if event not in EVENTS:
            raise CommandError("unknown event %s" % event)
        r = Rule(self._next_rule, event, to, text, when)
        self._next_rule += 1
        self._rules[r.no] = r
        return r

    def remove(self, no):
        if no not in self._rules:
            raise CommandError("no rule %d" % no)
        del self._rules[no]

    def rules(self, event=None):
        return [self._rules[k] for k in sorted(self._rules)
                if event is None or self._rules[k].event == event]

    def post(self, date, to, event, text):
        m = Message(self._next_message, date, to, event, text)
        self._next_message += 1
        self.outbox.append(m)
        return m

    def message(self, no):
        for m in self.outbox:
            if m.no == no:
                return m
        raise CommandError("no message %d" % no)

    def clear(self):
        self.outbox = []

    def rename_customer(self, old, new):
        for m in self.outbox:
            if m.to == old:
                m.to = new
