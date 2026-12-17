#!/usr/bin/env python3
"""Exercise the autonomous runner on a tiny Git repository, without a provider or daemon."""

import io
import json
import os
import subprocess as sp
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
import autonomy


def events(decision='try', session='one', status='done'):
    summary = dict(decision=decision, title='task', reason='because')
    return '\n'.join([json.dumps(dict(type='session', id=session)),
                      json.dumps(dict(type='text', delta='irrelevant')),
                      json.dumps(dict(type='result', status=status, summary=json.dumps(summary)))])


class Protocol(unittest.TestCase):
    def test_result_must_be_last_and_successful(self):
        for data in [events(status='error'), events() + '\n{}', events('unknown'), '[]\n[]', '']:
            with self.subTest(data=data), self.assertRaises(ValueError):
                autonomy.reply(data, ('try',), None)

    def test_resume_checks_identity(self):
        self.assertEqual(autonomy.reply(events(status='replied'), ('try',), 'one')[1], 'try')
        with self.assertRaises(ValueError):
            autonomy.reply(events(), ('try',), 'two')


@unittest.skipUnless(os.name == 'posix', 'autonomy needs POSIX process groups')
class Runs(unittest.TestCase):
    def setUp(self):
        tmp = self.enterContext(tempfile.TemporaryDirectory())
        root = Path(tmp) / 'base'
        root.mkdir()
        self.enterContext(patch.object(autonomy, 'ROOT', root))
        self.enterContext(patch.object(autonomy, 'sidebar'))
        self.enterContext(redirect_stdout(io.StringIO()))
        self.file = Path('crates/core/src/lib.rs')
        (root / self.file).parent.mkdir(parents=True)
        (root / self.file).write_text('original\n')
        self.enterContext(patch.object(autonomy, 'RUNS', Path(tmp)))
        folder = Path(tmp) / 'run'
        folder.mkdir()
        self.runbook = autonomy.Run(folder, 1, False)
        for args in [('init', '-q'), ('add', '.'), ('-c', 'user.name=test', '-c', 'user.email=test@example.org', 'commit', '-qm', 'fixture')]:
            self.runbook.git(*args, cwd=root)
        (root / self.file).write_text('unsaved\n')
        self.verify = self.enterContext(patch.object(self.runbook, 'verify', return_value=None))

    def turns(self, *steps):
        self.prompts = []
        actions = iter(steps)

        def ask(prompt, choices, resume=None):
            self.prompts.append((prompt, resume))
            decision, title, edit = next(actions)
            self.assertIn(decision, choices)
            if edit:
                with (self.runbook.src / self.file).open('a') as f:
                    f.write(edit + '\n')
            return 'worker', decision, title, 'evidence'

        self.runbook.ask = ask

    def test_discovery_after_a_blocker_sees_history_and_only_reviewed_work(self):
        self.turns(('try', 'one', ''), ('submit', '', 'keep'), ('accept', '', ''),
                   ('try', 'two', ''), ('park', '', 'discard'),
                   ('try', 'three', ''), ('submit', '', 'next'), ('accept', '', ''))
        self.assertEqual(self.runbook.execute(3), 0)
        self.assertEqual(self.runbook.count, 2)
        self.assertIn('Parked', self.prompts[5][0])
        diff = self.runbook.patch.read_text()
        self.assertIn('+keep\n+next', diff)
        self.assertNotIn('discard', diff)
        self.assertNotIn('unsaved', diff)
        self.assertEqual((autonomy.ROOT / self.file).read_text(), 'unsaved\n')

    def test_repair_goes_to_the_same_worker_then_a_fresh_reviewer(self):
        self.turns(('try', 'fix', ''), ('submit', '', 'change'), ('submit', '', 'repair'), ('accept', '', ''))
        self.verify.side_effect = ['format', None]
        self.assertEqual(self.runbook.execute(1), 0)
        self.assertEqual([resume for _, resume in self.prompts], [None, None, 'worker', None])
        self.assertIn('format', self.prompts[2][0])
        self.assertIn('+repair', self.runbook.patch.read_text())

    def test_discovery_gets_the_budget_and_timings_without_exporting_the_brief(self):
        self.turns(('try', 'private task', ''), ('submit', '', 'secret edit'), ('revise', '', ''),
                   ('submit', '', 'repair'), ('accept', '', ''), ('stop', 'end', ''))
        self.assertEqual(self.runbook.execute(2), 0)
        self.assertIn('remaining_s', self.prompts[-1][0])
        self.assertIn('1.2.review', self.prompts[-1][0])
        state = (self.runbook.folder / 'work.json').read_text()
        self.assertNotIn('private task', state)
        self.assertNotIn('secret edit', state)
        graph = autonomy.worklog.Work(json.loads(state)).report()
        self.assertEqual(graph['critical_path'][-1], '2.discover')
        self.assertEqual([t['attempts'][0]['outcome'] for t in graph['tasks']],
                         ['try', 'submit', 'passed', 'revise', 'submit', 'passed', 'accept', 'stop'])

    def test_another_discovery_needs_time_for_a_reviewed_candidate(self):
        self.turns(('try', 'one', ''), ('submit', '', 'edit'), ('accept', '', ''))
        with patch.object(autonomy.worklog, 'now', side_effect=[x * 20000 for x in range(11)]):
            self.assertEqual(self.runbook.execute(2), 0)
        state = json.loads((self.runbook.folder / 'work.json').read_text())
        self.assertEqual(state['budget_stop']['shortest_reviewed_ms'], 80000)
        self.assertNotIn('2.discover', state['tasks'])
        self.assertEqual(state['candidates'], {'1': 'for-review'})

    def test_cleanup_cannot_mask_a_timeout(self):
        with patch.object(autonomy.tempfile, 'mkdtemp', return_value=str(self.runbook.folder)), \
                patch.object(autonomy.shutil, 'rmtree', side_effect=OSError('cleanup')), \
                patch.object(sys, 'stderr', io.StringIO()) as errors:
            with self.assertRaises(TimeoutError), autonomy.scratch():
                raise TimeoutError
            self.assertIn('cleanup', errors.getvalue())

    def test_map_during_a_turn_has_a_running_attempt_then_records_the_timeout(self):
        def timeout(*args):
            state = json.loads((self.runbook.folder / 'work.json').read_text())
            self.assertEqual(autonomy.worklog.Work(state).report()['running'], ['1.discover'])
            raise sp.TimeoutExpired('freehand', 240)

        self.runbook.ask = timeout
        self.assertEqual(self.runbook.execute(1), 124)
        state = json.loads((self.runbook.folder / 'work.json').read_text())
        self.assertEqual(state['phase'], 'interrupted')
        self.assertEqual(state['tasks']['1.discover']['attempts'][0]['outcome'], 'timeout')

    def test_review_cannot_replace_the_checked_patch(self):
        self.turns(('try', 'one', ''), ('submit', '', 'edit'), ('accept', '', 'not tested'))
        self.assertEqual(self.runbook.execute(1), 0)
        self.assertFalse(self.runbook.patch.exists())
        self.assertEqual(self.runbook.history[0]['status'], 'Parked')
        with patch.object(sys, 'argv', ['autonomy.py', 'map']), redirect_stdout(io.StringIO()) as output:
            self.assertEqual(autonomy.main(), 0)
        report = json.loads(output.getvalue())
        self.assertEqual(report['candidates'], {'1': 'parked'})
        self.assertEqual(report['tasks'][-1]['attempts'][0]['outcome'], 'accept')

    def test_two_review_requests_exhaust_the_repair_budget(self):
        self.turns(('try', 'one', ''), ('submit', '', 'first'), ('revise', '', ''),
                   ('submit', '', 'second'), ('revise', '', ''))
        self.assertEqual(self.runbook.execute(1), 0)
        self.assertFalse(self.runbook.patch.exists())

    def test_duplicate_stops_discovery(self):
        self.turns(('park', 'same', ''), ('try', 'Same', ''))
        self.assertEqual(self.runbook.execute(5), 0)
        self.assertEqual(len(self.runbook.history), 1)

    def test_empty_submission_cannot_count_as_progress(self):
        self.turns(('try', 'one', ''), ('submit', '', ''))
        self.assertEqual(self.runbook.execute(1), 0)
        self.verify.assert_not_called()
        self.assertFalse(self.runbook.patch.exists())

    def test_a_worker_timeout_leaves_time_for_discovery(self):
        self.turns(('try', 'one', ''), ('stop', 'end', ''))
        with patch.object(self.runbook, 'work', side_effect=sp.TimeoutExpired('freehand', 240)):
            self.assertEqual(self.runbook.execute(2), 0)
        self.assertIn('timed out', self.prompts[-1][0])
        self.assertFalse(self.runbook.patch.exists())

    def test_untracked_files_block_verification(self):
        self.turns(('try', 'one', ''), ('submit', '', 'change'))
        ask = self.runbook.ask

        def extra_file(prompt, choices, resume=None):
            if 'submit' in choices:
                (self.runbook.src / 'unrelated').write_text('extra')
            return ask(prompt, choices, resume)

        self.runbook.ask = extra_file
        self.assertEqual(self.runbook.execute(1), 0)
        self.verify.assert_not_called()
        self.assertFalse(self.runbook.patch.exists())

    def test_no_child_starts_after_deadline(self):
        self.runbook.deadline = 0
        with patch.object(sp, 'Popen') as popen:
            self.assertEqual(self.runbook.execute(1), 124)
            popen.assert_not_called()

    def test_the_report_names_the_test_and_error_not_the_backtrace(self):
        log = self.runbook.folder / '2-1-core.log'
        log.write_text("thread 'cases::example' (1) panicked at src/lib.rs:2:3:\nwrong value\nstack backtrace:\n")
        with redirect_stdout(io.StringIO()) as report:
            autonomy.print_entry(log.parent, 'Parked: 2-1-core.log')
        self.assertIn('cases::example src/lib.rs:2:3: wrong value', report.getvalue())
        self.assertNotIn('backtrace', report.getvalue())

    def test_zero_tests_is_not_a_pass(self):
        with patch.object(self.runbook, 'command', return_value=(0, b'test result: ok. 0 passed;', b'')):
            with self.assertRaises(autonomy.Park):
                autonomy.Run.verify(self.runbook, 1, 1)


if __name__ == '__main__':
    unittest.main()
