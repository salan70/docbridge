#!/usr/bin/env python3
"""PreToolUse hook that blocks shell commands this repository's rules never allow an agent to run.

It exits 2, which blocks the command and shows the reason to the agent, for:

- bypassing the Git hooks: `--no-verify`, `git commit -n`, or pointing `core.hooksPath` away from `.githooks`
- rewriting pushed history: any forced `git push`, `--mirror`
- discarding work: `git reset --hard`
- staging the whole tree: `git add .`, `git add -A`
- publishing: dispatching the release workflow, or writing a GitHub release

Rules that GitHub already enforces on the server (direct pushes to `main`, squash and rebase merges)
are not repeated here. Any other outcome, including a failure of this hook, exits 0.

Origin: written by the repository owner for another project and adapted for Kokoronome.
It is covered by this repository's LICENSE.
"""
import json
import os
import re
import sys

import shell_words

HOOKS_PATH = 'core.hookspath'
HOOKS = 'It bypasses the Git hooks. Fix what the hook reports, then run the plain command again.'
FORCE = 'It rewrites pushed history. Bring in `main` with a merge and push normally.'
RESET = 'It discards uncommitted work. Use `git restore <path>` or `git switch` instead.'
STAGE_ALL = ('It stages files you did not review. Name the paths (`git add -A <directory>` works), '
             'or use `git add -u` for tracked files.')
RELEASE = 'Only a maintainer publishes a release (docs/contributing/releasing.md).'
SOURCE = ('Blocked by tool/hooks/command_guard.py. If the user explicitly wants this exact command, '
          'give it to them to run in their own terminal. If the match is only text in a message or body, '
          'pass that text from a file, as with `git commit -F` or `gh ... --body-file`.')

GIT_VALUE_FLAGS = {'-C', '-c', '--git-dir', '--work-tree', '--namespace', '--exec-path', '--config-env'}
WHOLE_TREE = {'.', './', ':/', ':', '*'}
HOOKED = {'commit', 'push', 'merge', 'rebase', 'am', 'cherry-pick', 'revert'}
# Short options that take a value, per subcommand; the rest of the word or the next word is that value.
SHORT_VALUES = {'add': '', 'commit': 'mFCct', 'push': 'o', 'merge': 'mFsX', 'rebase': 'sXxC', 'am': 'Cp',
                'cherry-pick': 'msX', 'revert': 'msX'}
# Short options whose optional value is the rest of the word, as in `-uno`.
SHORT_ATTACHED = {'commit': 'uS'}
LONG_VALUES = {'--message', '--file', '--author', '--date', '--template', '--cleanup', '--reuse-message',
               '--reedit-message', '--fixup', '--squash', '--trailer', '--push-option', '--repo',
               '--receive-pack', '--exec', '--onto', '--strategy', '--strategy-option'}
CONFIG_READS = {'--get', '--get-all', '--get-regexp', '--list', '-l', 'get', 'list'}
RUN_VALUE_FLAGS = {'-r', '--ref', '-f', '--raw-field', '-F', '--field', '-R', '--repo'}
RELEASE_WRITES = {'create', 'edit', 'delete', 'upload', 'delete-asset'}
RELEASE_DISPATCH = re.compile(r'actions/workflows/[^/]*release[^/]*/dispatches')
RELEASE_API = re.compile(r'^/?repos/[^/]+/[^/]+/releases(/|$)')
API_BODY = re.compile(r'-[fF]|--(raw-)?field\b|--input\b')


def _moves_hooks(setting):
    name, _, value = setting.partition('=')
    return name.lower() == HOOKS_PATH and value != '.githooks'


def _options(subcommand, args):
    """The option names and the positional words of a git subcommand. Option values are dropped."""
    names, words, index = set(), [], 0
    while index < len(args):
        arg = args[index]
        index += 1
        if arg == '--':
            words += args[index:]
            break
        if arg.startswith('--'):
            names.add(arg.partition('=')[0])
            index += arg in LONG_VALUES
        elif arg.startswith('-') and len(arg) > 1:
            for position, char in enumerate(arg[1:], 1):
                names.add('-' + char)
                if char in SHORT_ATTACHED.get(subcommand, ''):
                    break
                if char in SHORT_VALUES[subcommand]:
                    index += position == len(arg) - 1
                    break
        else:
            words.append(arg)
    return names, words


def _config(args):
    names = [arg.lower() for arg in args]
    if HOOKS_PATH not in names or CONFIG_READS & set(names):
        return None
    if {'--unset', '--unset-all', 'unset'} & set(names):
        return HOOKS
    value = args[names.index(HOOKS_PATH) + 1:][:1]
    return HOOKS if value and value != ['.githooks'] else None


def _stages_all(args):
    names, words = _options('add', args)
    if names & {'-p', '--patch', '-i', '--interactive', '-u', '--update', '-n', '--dry-run'}:
        return False
    return bool(WHOLE_TREE & set(words)) or not words and bool(names & {'-A', '--all'})


def _git(args):
    index = 0
    while index < len(args) and args[index].startswith('-'):
        flag = args[index]
        setting = args[index + 1] if flag == '-c' and index + 1 < len(args) else flag[2:]
        if flag.startswith('-c') and _moves_hooks(setting):
            return HOOKS
        if flag.startswith('--config-env') and HOOKS_PATH in ' '.join(args[index:index + 2]).lower():
            return HOOKS
        index += 2 if flag in GIT_VALUE_FLAGS else 1
    if index >= len(args):
        return None
    subcommand, rest = args[index], args[index + 1:]
    if subcommand == 'reset':
        return RESET if '--hard' in rest else None
    if subcommand == 'config':
        return _config(rest)
    if subcommand == 'add':
        return STAGE_ALL if _stages_all(rest) else None
    if subcommand not in HOOKED:
        return None
    names, words = _options(subcommand, rest)
    if '--no-verify' in names or subcommand == 'commit' and '-n' in names:
        return HOOKS
    if subcommand == 'push' and (names & {'-f', '--force', '--force-with-lease', '--mirror'}
                                 or any(word.startswith('+') for word in words[1:])):
        return FORCE
    return None


def _gh(args):
    words = [arg for arg in args if not arg.startswith('-')]
    pairs = list(zip(words, words[1:]))
    if any(first == 'release' and second in RELEASE_WRITES for first, second in pairs[:2]):
        return RELEASE
    if ('workflow', 'run') in pairs[:2] and 'release' in _workflow(args).lower():
        return RELEASE
    if words[:1] == ['api']:
        if any(RELEASE_DISPATCH.search(word) for word in words):
            return RELEASE
        if any(RELEASE_API.search(word) for word in words) and _api_method(args) != 'GET':
            return RELEASE
    return None


def _workflow(args):
    """The workflow that `gh workflow run` names, without the values of its options."""
    index = args.index('run') + 1
    while index < len(args):
        if not args[index].startswith('-'):
            return args[index]
        index += 2 if args[index] in RUN_VALUE_FLAGS else 1
    return ''


def _api_method(args):
    """The HTTP method of `gh api`, which defaults to POST when the call has a body."""
    for index, arg in enumerate(args):
        match = re.match(r'(?:-X|--method)=?(.*)', arg)
        if match:
            return (match[1] or ''.join(args[index + 1:index + 2])).upper()
    return 'POST' if any(API_BODY.match(arg) for arg in args) else 'GET'


def reason(command):
    """Why the command is blocked, or None."""
    try:
        found = list(shell_words.commands(command))
    except ValueError:  # unbalanced quotes: the shell will reject it as well
        return None
    for assignments, words in found:
        exported = words[1:] if words[:1] == ['export'] else []
        if any(re.match(r'GIT_CONFIG_(PARAMETERS|COUNT)=', word) for word in assignments + exported):
            return HOOKS
        if words:
            head = os.path.basename(words[0])
            blocked = _git(words[1:]) if head == 'git' else _gh(words[1:]) if head == 'gh' else None
            if blocked:
                return blocked
    return None


def main():
    try:
        blocked = reason(json.load(sys.stdin)['tool_input']['command'])
    except Exception as exc:  # a bug here must never block every command
        print(f'command_guard: warning: the check failed, so the command is allowed ({exc!r})', file=sys.stderr)
        return 0
    if blocked:
        print(f'{blocked} {SOURCE}', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
