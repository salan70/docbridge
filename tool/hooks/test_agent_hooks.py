"""Run the hook commands registered for each agent exactly as its settings file spells them."""
import json
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SETTINGS = {'claude': '.claude/settings.json', 'codex': '.codex/hooks.json'}
SPAWN = {'claude': 'Agent', 'codex': 'spawn_agent'}


def registered(host, event, tool=None):
    groups = json.loads((ROOT / SETTINGS[host]).read_text(encoding='utf-8'))['hooks'].get(event, [])
    return [hook['command'] for group in groups if tool is None or re.fullmatch(group['matcher'], tool)
            for hook in group['hooks']]


class AgentHooksTest(unittest.TestCase):
    def run_hook(self, command, payload=None, root=ROOT, path=None):
        """Run from a subdirectory: Codex finds the root through Git, Claude Code through its variable."""
        cwd = root / 'tool' if (root / 'tool').is_dir() else root
        env = {**os.environ, 'CLAUDE_PROJECT_DIR': str(root), 'PATH': path or os.environ['PATH']}
        return subprocess.run(['/bin/sh', '-c', command], input=json.dumps(payload or {}), env=env, cwd=cwd,
                              capture_output=True, text=True)

    def test_the_shell_tool_is_guarded(self):
        for host in SETTINGS:
            commands = registered(host, 'PreToolUse', 'Bash')
            self.assertEqual(len(commands), 1, host)
            for command, code in (('git push --force', 2), ('git status', 0)):
                with self.subTest(host=host, command=command):
                    r = self.run_hook(commands[0], {'tool_name': 'Bash', 'tool_input': {'command': command}})
                    self.assertEqual(r.returncode, code, r.stderr)

    def test_a_spawn_without_a_model_gets_advice(self):
        for host, tool in SPAWN.items():
            for name in (tool, 'mcp__t3-code__delegate_task'):
                with self.subTest(host=host, tool=name):
                    commands = registered(host, 'PreToolUse', name)
                    self.assertEqual(len(commands), 1)
                    r = self.run_hook(commands[0], {'tool_name': name, 'tool_input': {}})
                    self.assertEqual(r.returncode, 0, r.stderr)
                    self.assertIn('model', json.loads(r.stdout)['systemMessage'])

    def test_session_start_succeeds(self):
        for command in registered('claude', 'SessionStart'):
            self.assertEqual(self.run_hook(command).returncode, 0)

    def test_a_contributor_without_python_or_the_scripts_is_not_disturbed(self):
        for host in SETTINGS:
            for event in ('PreToolUse', 'SessionStart'):
                for command in registered(host, event):
                    with self.subTest(host=host, command=command), tempfile.TemporaryDirectory() as empty:
                        for r in (self.run_hook(command, path=empty), self.run_hook(command, root=Path(empty))):
                            self.assertEqual((r.returncode, r.stdout, r.stderr), (0, '', ''))


if __name__ == '__main__':
    unittest.main()
