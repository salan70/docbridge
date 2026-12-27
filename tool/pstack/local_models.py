"""Personal overrides of `.agents/rules/pstack-models.md`, kept outside git.

Two optional files hold `<name>: <value>` lines that replace the committed line of the same name:
one for every repository on this machine, and one for this repository, stored in the git common
directory so that every worktree shares it. Reading never creates a file.

Origin: written by the repository owner for another project and adapted for Kokoronome.
It is covered by this repository's LICENSE.
"""
from pathlib import Path
import re
import subprocess

RULE = '.agents/rules/pstack-models.md'
KEY = re.compile(r'[a-z][a-z0-9 -]*')
HEADER = f'# Personal pstack model override. Each line replaces the line with the same name in {RULE}.\n'


def machine_file():
    return Path.home() / '.config' / 'pstack' / 'pstack-models.md'


def repository_file(checkout):
    common = subprocess.run(
        ['git', '-C', str(checkout), 'rev-parse', '--path-format=absolute', '--git-common-dir'],
        check=True, capture_output=True, text=True).stdout.strip()
    return Path(common) / 'pstack-models.local.md'


def show(machine, repository):
    """The existing overrides, weakest first, or an empty string when there are none."""
    sections = []
    for scope, path in (('machine-wide', machine), ('repository, wins over machine-wide', repository)):
        if path.is_file():
            sections.append(f'# pstack model override ({scope}): {path}\n'
                            f'# Its lines replace the same names in {RULE}.\n'
                            + path.read_text(encoding='utf-8').rstrip('\n') + '\n')
    return ''.join(sections)


def set_value(target, key, value):
    """Replace the `<key>:` line in `target`, or append it. Creates the file when it is missing."""
    key, value = key.strip(), ' '.join(value.split())
    if not KEY.fullmatch(key) or not value:
        raise ValueError('Give a setting name such as "implement" or "claude", and a value')
    lines = (target.read_text(encoding='utf-8') if target.exists() else HEADER).splitlines()
    line = f'{key}: {value}'
    for index, current in enumerate(lines):
        if not current.startswith('#') and current.split(':', 1)[0].strip() == key:
            lines[index] = line
            break
    else:
        lines.append(line)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    return {'target': str(target), 'line': line}
