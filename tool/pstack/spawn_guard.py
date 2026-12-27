#!/usr/bin/env python3
"""PreToolUse hook that advises when a subagent spawn omits its model or effort.

Origin: written by the repository owner for another project and adapted for DocBridge.
It is covered by this repository's LICENSE.

The hook reads the hook JSON from stdin and always exits 0. A spawn that would silently inherit
the parent's model or effort gets advice in the agent's context; the spawn itself is not blocked.
Which values fit the work is a judgment that `.agents/rules/pstack-models.md` describes, and the
host rejects a model that does not exist, so the hook checks presence only.
"""
import json
import sys

DELEGATE_TOOLS = ('mcp__t3-code__delegate_task', 'mcp__t3_code_direct__delegate_task')
EFFORT_KEYS = ('effort', 'reasoningEffort', 'thinking', 'variant', 'thinking_level', 'thought_level')
RULE = '.agents/rules/pstack-models.md'


def blank(value):
    return value is None or (isinstance(value, str) and not value.strip())


def effort_option(options):
    """Accept an object, or a list of `{id, value}` items."""
    if isinstance(options, list):
        options = {item.get('id'): item.get('value') for item in options if isinstance(item, dict)}
    if not isinstance(options, dict):
        return None
    return next((options[key] for key in EFFORT_KEYS if not blank(options.get(key))), None)


def missing_fields(tool_name, tool_input):
    """Names of the fields the spawn leaves to inheritance. Empty for a tool the guard ignores."""
    tool_input = tool_input if isinstance(tool_input, dict) else {}
    if tool_name == 'Agent':
        if tool_input.get('subagent_type') == 'fork':  # a fork always inherits both
            return []
        fields = {'model': tool_input.get('model'), 'effort': tool_input.get('effort')}
    elif tool_name == 'spawn_agent':
        fields = {'model': tool_input.get('model'), 'effort': tool_input.get('reasoning_effort')}
    elif tool_name in DELEGATE_TOOLS:
        target = tool_input.get('target')
        target = target if isinstance(target, dict) else {}
        fields = {'provider': target.get('providerInstanceId') or target.get('provider'),
                  'model': target.get('model'), 'effort': effort_option(target.get('options'))}
    else:
        return []
    return [name for name, value in fields.items() if blank(value)]


def main():
    try:
        payload = json.load(sys.stdin)
        missing = missing_fields(payload.get('tool_name'), payload.get('tool_input'))
    except Exception as exc:  # an internal failure must not disturb the spawn
        print(f'spawn_guard: warning: the check failed ({exc!r})', file=sys.stderr)
        return 0
    if missing:
        message = (f'spawn_guard: this spawn does not name its {" and ".join(missing)}, so it inherits the '
                   f"parent's. Name them explicitly next time (rules: {RULE}).")
        print(json.dumps({'systemMessage': message, 'hookSpecificOutput': {
            'hookEventName': 'PreToolUse', 'additionalContext': message}}))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
