"""Basic commands not tied to any business area."""
from .. import VERSION
from ..registry import query


@query("echo WORDS...")
def echo(app, args):
    app.say(" ".join(args))


@query("version")
def version(app, args):
    app.say("depot " + VERSION)
