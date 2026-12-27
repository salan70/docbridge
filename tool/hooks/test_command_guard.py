"""Offline tests for command_guard.py. No command listed here is ever executed.

Origin: adapted from the repository owner's tests in another project. Covered by this repository's LICENSE.
"""
import json
import subprocess
import sys
import unittest
from pathlib import Path

import command_guard as g

BLOCKED = {
    g.HOOKS: (
        'git commit --no-verify -m x',
        'git commit -nm x',
        'git commit -am x -n',
        'git -C /x push --no-verify',
        'git -c core.hooksPath=/dev/null commit -m x',
        'git -ccore.hooksPath=/dev/null commit -m x',
        'git config core.hooksPath /dev/null',
        'git config --global CORE.HOOKSPATH x',
        'git config --unset core.hooksPath',
        'git config set core.hooksPath x',
        'GIT_CONFIG_COUNT=1 git commit -m x',
        'export GIT_CONFIG_PARAMETERS=x',
        'cd x && git commit --no-verify',
        'nix develop -c git commit --no-verify -m x',
        'nix develop --command bash -c "git commit --no-verify"',
        'sudo -u me git commit --no-verify',
        'timeout 30 git push --no-verify',
        'if true; then git commit -n; fi',
        "git commit --no-verify -F - <<'E'\nmessage\nE",
        'git commit -m "first\nsecond" --no-verify',
        'echo ok # <<X\ngit commit --no-verify',
        'echo "<<X"\ngit commit --no-verify',
        'cat <<A <<B\n1\nA\n2\nB\ngit commit --no-verify',
    ),
    g.FORCE: (
        'git push --force',
        'git push -f origin x',
        'git push -uf origin x',
        'git push --force-with-lease=x origin x',
        'git push origin +x',
        'git push --mirror',
        'eval "git push --force"',
    ),
    g.RESET: ('git reset --hard', 'git reset HEAD~1 --hard', 'x=$(git reset --hard)'),
    g.STAGE_ALL: (
        'git add .',
        'git add ./',
        'git add -A',
        'git add -vA',
        'git add --all',
        'git add -- .',
        'git add :/',
        "git add '*'",
        'git -C /x add . && git commit -m x',
    ),
    g.RELEASE: (
        'gh workflow run release-vnext.yml -f version=1.0.0',
        'gh -R o/r workflow run "Release vNext"',
        'gh workflow run --ref main release-vnext.yml',
        'gh release create v1.0.0',
        'gh release delete v1.0.0 --yes',
        'gh api -X POST repos/o/r/actions/workflows/release-vnext.yml/dispatches',
        'gh api repos/o/r/releases -f tag_name=v1.0.0',
        'gh api --method DELETE /repos/o/r/releases/1',
    ),
}
ALLOWED = (
    'git commit -m "docs: explain --no-verify and git push --force"',
    "git commit -m '-n'",
    'git commit -mn',
    'git commit -uno -m x',
    'git commit -F message.txt',
    "git commit -F - <<'E'\ngit reset --hard\nE",
    'git config core.hooksPath',
    'git config --get core.hooksPath',
    'git config core.hooksPath .githooks',
    'git push -u origin feature # never --force',
    'git push -n origin x',
    'git push origin --delete x',
    'git merge -n origin/main',
    'git reset --soft HEAD~1',
    'git add README.md docs/specs',
    'git add -u',
    'git add -p .',
    'git add .github/workflows/ci.yml',
    'git log -n 5 --format=%s',
    'echo git push --force',
    "rg 'git reset --hard' docs",
    'gh release view v1.0.0',
    'gh release list',
    'gh api repos/o/r/releases/latest --jq .name',
    'gh api -X GET repos/o/r/releases -f per_page=5',
    'gh workflow run ci.yml',
    'gh workflow run ci.yml --ref chore/release-1.0.0',
    'gh workflow run --ref chore/release-1.0.0 ci.yml',
    'gh pr create --title "chore: release 1.0.0"',
    'gh pr merge 12 --merge',
    'just release 1.0.0',
    'echo "unbalanced',
    '',
)


class ReasonTest(unittest.TestCase):
    def test_blocked_commands_name_their_reason(self):
        for reason, commands in BLOCKED.items():
            for command in commands:
                with self.subTest(command=command):
                    self.assertEqual(g.reason(command), reason)

    def test_allowed_commands_pass(self):
        for command in ALLOWED:
            with self.subTest(command=command):
                self.assertIsNone(g.reason(command))


class MainTest(unittest.TestCase):
    def run_main(self, stdin):
        return subprocess.run([sys.executable, str(Path(g.__file__))], input=stdin, capture_output=True, text=True)

    def test_exit_codes(self):
        for command, code in (('git push --force', 2), ('git status', 0)):
            r = self.run_main(json.dumps({'tool_name': 'Bash', 'tool_input': {'command': command}}))
            self.assertEqual((r.returncode, bool(r.stderr)), (code, code == 2))

    def test_broken_input_fails_open(self):
        for stdin in ('not json', '[]', '{}', '{"tool_input": {"command": 1}}'):
            r = self.run_main(stdin)
            self.assertEqual(r.returncode, 0)
            self.assertIn('warning', r.stderr)


if __name__ == '__main__':
    unittest.main()
