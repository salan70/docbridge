"""Offline tests for spawn_guard.py.

Origin: adapted from the repository owner's tests in another project. Covered by this repository's LICENSE.
"""
import json
import subprocess
import sys
import unittest
from pathlib import Path

import spawn_guard as g

DELEGATE = 'mcp__t3-code__delegate_task'


class MissingFieldsTest(unittest.TestCase):
    def test_agent(self):
        self.assertEqual(g.missing_fields('Agent', {'model': 'opus', 'effort': 'high'}), [])
        self.assertEqual(g.missing_fields('Agent', {'effort': 'high'}), ['model'])
        self.assertEqual(g.missing_fields('Agent', {'model': ' ', 'effort': ''}), ['model', 'effort'])
        self.assertEqual(g.missing_fields('Agent', None), ['model', 'effort'])

    def test_a_model_outside_the_table_is_accepted(self):
        self.assertEqual(g.missing_fields('Agent', {'model': 'brand-new', 'effort': 'max'}), [])

    def test_a_fork_inherits_by_design(self):
        self.assertEqual(g.missing_fields('Agent', {'subagent_type': 'fork'}), [])

    def test_codex_spawn_agent(self):
        self.assertEqual(g.missing_fields('spawn_agent', {'model': 'astra', 'reasoning_effort': 'high'}), [])
        self.assertEqual(g.missing_fields('spawn_agent', {'model': 'astra'}), ['effort'])

    def test_delegate_accepts_both_option_shapes(self):
        for options in ([{'id': 'reasoningEffort', 'value': 'high'}], {'effort': 'high'}):
            target = {'providerInstanceId': 'codex', 'model': 'astra', 'options': options}
            self.assertEqual(g.missing_fields(DELEGATE, {'target': target}), [])
        self.assertEqual(g.missing_fields(DELEGATE, {'target': {'model': 'astra', 'options': ['x']}}),
                         ['provider', 'effort'])

    def test_other_tools_are_ignored(self):
        self.assertEqual(g.missing_fields('Bash', {'command': 'ls'}), [])


class MainTest(unittest.TestCase):
    def run_main(self, stdin):
        return subprocess.run([sys.executable, str(Path(g.__file__))], input=stdin, capture_output=True, text=True)

    def test_advice_reaches_the_agent_without_blocking(self):
        r = self.run_main(json.dumps({'tool_name': 'Agent', 'tool_input': {'model': 'sonnet'}}))
        self.assertEqual(r.returncode, 0)
        self.assertIn('effort', json.loads(r.stdout)['hookSpecificOutput']['additionalContext'])

    def test_a_complete_spawn_is_silent(self):
        r = self.run_main(json.dumps({'tool_name': 'Agent', 'tool_input': {'model': 'sonnet', 'effort': 'low'}}))
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, '', ''))

    def test_broken_json_fails_open(self):
        r = self.run_main('{not json')
        self.assertEqual((r.returncode, r.stdout), (0, ''))
        self.assertIn('warning', r.stderr)


if __name__ == '__main__':
    unittest.main()
