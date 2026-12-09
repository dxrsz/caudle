"""Document templates: ``{{field|filter}}``, ``{{#each lines}}`` and ``{{#if}}``.

A template is a list of lines. Block tags (``{{#each lines}}``, ``{{/each}}``,
``{{#if EXPR}}``, ``{{/if}}``) stand on lines of their own. Rendering takes a
context: a dict of field name -> expression value, plus ``lines``, a list of
such dicts for ``#each``.
"""
import re

from . import expr
from .errors import CommandError

_TAG = re.compile(r"^\s*\{\{\s*(#each\s+lines|/each|#if\s+(.*?)|/if)\s*\}\}\s*$")
_PLACE = re.compile(r"\{\{(.*?)\}\}")


def parse(lines):
    """Lines into a tree: ("text", line) / ("each", body) / ("if", expr, body)."""
    root = []
    stack = [("root", root)]
    for line in lines:
        m = _TAG.match(line)
        if not m:
            stack[-1][1].append(("text", line))
            continue
        tag = m.group(1)
        if tag.startswith("#each"):
            body = []
            stack[-1][1].append(("each", body))
            stack.append(("each", body))
        elif tag.startswith("#if"):
            body = []
            stack[-1][1].append(("if", m.group(2), body))
            stack.append(("if", body))
        else:
            want = tag[1:]
            if stack[-1][0] != want:
                raise CommandError("{{%s}} without {{#%s}}" % (tag, want))
            stack.pop()
    if len(stack) > 1:
        raise CommandError("{{#%s}} without {{/%s}}" % (stack[-1][0], stack[-1][0]))
    return root


def _filter(value, spec):
    name, _, arg = spec.partition(":")
    name = name.strip()
    if name == "upper":
        return value.upper()
    if name == "lower":
        return value.lower()
    if name in ("pad", "left"):
        if not arg.strip().isdigit():
            raise CommandError("filter %s needs a width" % name)
        width = int(arg)
        return value.rjust(width) if name == "pad" else value.ljust(width)
    raise CommandError("unknown filter %s" % name)


def _field(context, name):
    if name not in context or name == "lines":
        raise CommandError("unknown field %s" % name)
    return context[name]


def _line(text, context):
    def rep(m):
        parts = m.group(1).split("|")
        value = expr.to_text(_field(context, parts[0].strip()))
        for spec in parts[1:]:
            value = _filter(value, spec)
        return value

    return _PLACE.sub(rep, text).rstrip()


def _render(nodes, context, functions, out):
    for node in nodes:
        if node[0] == "text":
            out.append(_line(node[1], context))
        elif node[0] == "each":
            for item in context.get("lines", []):
                inner = dict(context)
                inner.update(item)
                _render(node[1], inner, functions, out)
        else:
            tree = expr.parse(node[1])
            for name in expr.variables_used(tree):
                _field(context, name)
            ok = expr.evaluate(tree, context, functions)
            if not isinstance(ok, bool):
                raise CommandError("if needs true or false, not %s" % expr.type_name(ok))
            if ok:
                _render(node[2], context, functions, out)


def render(lines, context, functions):
    """The rendered lines; raises CommandError (printing nothing) on a problem."""
    out = []
    _render(parse(lines), context, functions, out)
    return out


BUILTIN = {
    "invoice": [
        "invoice: {{id}}",
        "order: {{order}}",
        "customer: {{customer.id}} {{customer.name}}",
        "city: {{customer.city}}",
        "date: {{date}}",
        "due: {{due}}",
        "SKU           NAME                       QTY       PRICE      AMOUNT",
        "------------  ------------------------  ----  ----------  ----------",
        "{{#each lines}}",
        "{{sku|left:12}}  {{name|left:24}}  {{qty|pad:4}}  {{price|pad:10}}  {{amount|pad:10}}",
        "{{/each}}",
        "subtotal: {{subtotal}}",
        "{{#if discount > 0}}",
        "discount: {{discount}}",
        "{{/if}}",
        "net: {{net}}",
        "tax: {{tax}}",
        "total: {{total}}",
        "paid: {{paid}}",
        "balance: {{balance}}",
        "status: {{status}}",
    ],
    "order": [
        "order: {{id}}",
        "customer: {{customer.id}} {{customer.name}}",
        "city: {{customer.city}}",
        "date: {{date}}",
        "status: {{status}}",
        "SKU           NAME                       QTY       PRICE      AMOUNT",
        "------------  ------------------------  ----  ----------  ----------",
        "{{#each lines}}",
        "{{sku|left:12}}  {{name|left:24}}  {{qty|pad:4}}  {{price|pad:10}}  {{amount|pad:10}}",
        "{{/each}}",
        "subtotal: {{subtotal}}",
        "{{#if discount > 0}}",
        "discount: {{discount}}",
        "{{/if}}",
        "net: {{net}}",
        "tax: {{tax}}",
        "total: {{total}}",
    ],
}
