"""Exceptions used across Depot."""


class CommandError(Exception):
    """A command could not be carried out. The message is printed after `error: `."""
