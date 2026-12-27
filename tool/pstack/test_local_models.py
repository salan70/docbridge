"""Offline tests for local_models.py. They use temporary files and repositories."""
import subprocess
import tempfile
import unittest
from pathlib import Path

import local_models as m


class LocalModelsTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.base = Path(directory.name).resolve()
        self.machine, self.repository = self.base / 'config/machine.md', self.base / 'repository.md'

    def test_show_is_silent_and_creates_nothing_without_overrides(self):
        self.assertEqual(m.show(self.machine, self.repository), '')
        self.assertEqual(list(self.base.iterdir()), [])

    def test_show_puts_the_winning_repository_file_last(self):
        m.set_value(self.machine, 'implement', 'codex')
        m.set_value(self.repository, 'implement', 'thread')
        shown = m.show(self.machine, self.repository)
        self.assertLess(shown.index('implement: codex'), shown.index('implement: thread'))

    def test_set_replaces_one_line_and_keeps_the_rest(self):
        self.repository.write_text('# implement: a comment\nimplement: codex\nclaude: x', encoding='utf-8')
        m.set_value(self.repository, 'implement', ' thread ')
        m.set_value(self.repository, 'codex', 'high=astra (low-high, *medium)')
        self.assertEqual(self.repository.read_text(encoding='utf-8'),
                         '# implement: a comment\nimplement: thread\nclaude: x\ncodex: high=astra (low-high, *medium)\n')

    def test_set_rejects_a_bad_name_or_an_empty_value(self):
        for key, value in (('', 'x'), ('A:b', 'x'), ('implement', ' ')):
            with self.subTest(key=key), self.assertRaises(ValueError):
                m.set_value(self.repository, key, value)
        self.assertFalse(self.repository.exists())

    def test_worktrees_share_the_repository_file(self):
        def git(*args):
            subprocess.run(['git', '-C', str(self.base / 'main'), '-c', 'user.name=t', '-c', 'user.email=t@example.com',
                            *args], check=True, capture_output=True)
        (self.base / 'main').mkdir()
        git('init', '-q')
        git('commit', '-q', '--allow-empty', '-m', 'x')
        git('worktree', 'add', '-q', str(self.base / 'linked'))
        self.assertEqual(m.repository_file(self.base / 'main'), m.repository_file(self.base / 'linked'))


if __name__ == '__main__':
    unittest.main()
