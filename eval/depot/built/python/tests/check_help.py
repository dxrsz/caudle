#!/usr/bin/env python3
"""Check every command (and command group) has help."""
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)
from depot import app  # noqa: E402,F401  (registers commands)
from depot import help_text  # noqa: E402
from depot.registry import registry  # noqa: E402

missing = []
for cmd in registry.all():
    if " ".join(cmd.name) not in help_text.COMMANDS:
        missing.append("command: " + " ".join(cmd.name))
    if cmd.name[0] not in help_text.GROUPS:
        missing.append("group: " + cmd.name[0])
for name in help_text.SCRIPT_FORMS:
    if " ".join(name) not in help_text.COMMANDS:
        missing.append("script form: " + " ".join(name))
for m in sorted(set(missing)):
    print(m)
print("ok" if not missing else "%d missing" % len(set(missing)))
