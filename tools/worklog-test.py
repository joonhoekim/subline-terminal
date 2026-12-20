#!/usr/bin/env python3
"""Exercise the goal task graph and concurrent claims without a daemon or a model."""

import hashlib
import json
import os
import subprocess
import sys
import tempfile
import unittest
from copy import deepcopy
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
SCRIPTS = Path(__file__).resolve().parents[1] / '.agents/skills/slt-goal/scripts'
sys.path.insert(0, str(SCRIPTS))
import goal
import worklog


class Tasks(unittest.TestCase):
    def setUp(self):
        self.clock = self.enterContext(patch.object(worklog, 'now', return_value=100))
        self.work = worklog.Work({})

    def test_diamond_counts_both_attempts_but_not_the_gap_on_the_critical_path(self):
        work = self.work
        work.plan(dict(root=[], left=['root'], right=['root'], join=['left', 'right']))
        work.take('one', 'root')
        self.clock.return_value = 110
        work.finish('root', 1, 'done')
        work.take('one', 'left')
        self.clock.return_value = 115
        work.take('two', 'right')
        self.clock.return_value = 120
        work.finish('left', 1, 'failed')
        self.clock.return_value = 130
        work.retry('left', 1)
        work.take('one', 'left')
        self.clock.return_value = 145
        work.finish('right', 1, 'done')
        self.clock.return_value = 155
        work.finish('left', 2, 'done')
        self.clock.return_value = 160
        work.take('one', 'join')
        self.clock.return_value = 165
        work.finish('join', 1, 'done')

        report = work.report()
        rows = {row['id']: row for row in report['tasks']}
        self.assertEqual(report['critical_path'], ['root', 'left', 'join'])
        self.assertEqual(report['critical_ms'], 50)
        self.assertEqual(report['elapsed_ms'], 65)
        self.assertEqual(report['parallel_ms'], 20)
        self.assertEqual(report['peak'], 2)
        self.assertEqual(rows['left']['duration_ms'], 35)
        self.assertEqual(rows['join']['ready_delay_ms'], 5)
        self.assertEqual({k: v['slack_ms'] for k, v in rows.items()}, dict(root=0, left=0, right=5, join=0))
        self.assertFalse(report['provisional'])
        self.assertEqual(worklog.brief(report)['max_saving_ms'], dict(root=10, left=5, join=5))

    def test_equal_parallel_paths_have_no_single_bottleneck(self):
        self.work.plan(dict(a=[], b=[]))
        self.work.take('one')
        self.work.take('two')
        self.clock.return_value = 190
        report = self.work.report()
        self.assertEqual(report['critical_ms'], 90)
        self.assertEqual(worklog.brief(report)['max_saving_ms'], {})

    def test_task_with_more_dependent_steps_precedes_an_independent_task(self):
        self.work.plan(dict(side=[], build=[], test=['build'], release=['test']))
        self.assertEqual(self.work.take('builder')['claim'], 'build')
        self.assertEqual(self.work.take('other')['claim'], 'side')
        brief = worklog.brief(self.work.report())
        self.assertEqual(brief['blocked_by'], dict(test=['build'], release=['test']))
        self.assertEqual(brief['in_flight']['build']['owner'], 'builder')

    def test_invalid_batch_leaves_existing_work_and_adds_nothing(self):
        self.work.plan(dict(root=[]))
        self.work.take('one')
        before = deepcopy(self.work.tasks)
        for bad in (dict(a=['b'], b=['a']), dict(a=['unknown']), dict(root=[]), dict(a=['root', 'root'])):
            with self.subTest(bad=bad):
                with self.assertRaises(ValueError):
                    self.work.plan(dict(valid=['root'], **bad))
                self.assertEqual(self.work.tasks, before)

    def test_dependants_wait_for_a_successful_retry(self):
        for result in ('failed', 'parked'):
            with self.subTest(result=result):
                work = worklog.Work({})
                work.plan(dict(build=[], test=['build']))
                work.take('one')
                work.finish('build', 1, result)
                self.assertEqual(work.report()[result], ['build'])
                self.assertEqual(work.take('two')['next'], 'resolve')
                work.retry('build', 1)
                self.assertEqual(work.report()['ready'], ['build'])
                self.assertEqual(work.take('two')['attempt'], 2)
                self.assertEqual(work.report()['blocked'], ['test'])
                with self.assertRaises(ValueError):
                    work.take('one', 'test')
                work.finish('build', 2, 'done')
                self.assertEqual(work.report()['ready'], ['test'])

    def test_brief_tracks_only_current_failed_and_parked_attempts(self):
        work = self.work
        work.plan(dict(build=[], docs=[]))

        def brief():
            return worklog.brief(work.report())

        work.take('writer', 'docs')
        work.finish('docs', 1, 'parked')
        work.take('first', 'build')
        work.finish('build', 1, 'failed')
        parked = dict(docs=dict(owner='writer', number=1))
        self.assertEqual(brief()['needs_attention'], dict(parked, build=dict(owner='first', number=1)))

        work.retry('build', 1)
        self.assertEqual(brief()['needs_attention'], parked)
        work.take('second', 'build')
        running = brief()
        self.assertEqual(running['needs_attention'], parked)
        self.assertEqual(running['in_flight']['build']['owner'], 'second')
        work.finish('build', 2, 'parked')
        self.assertEqual(brief()['needs_attention'], dict(parked, build=dict(owner='second', number=2)))

        work.retry('build', 2)
        work.take('third', 'build')
        work.finish('build', 3, 'done')
        self.assertEqual(brief()['needs_attention'], parked)
        work.retry('docs', 1)
        self.assertEqual(brief()['needs_attention'], {})

    def test_a_retry_at_clock_zero_is_ready(self):
        self.clock.return_value = 0
        self.work.plan(dict(build=[]))
        self.work.take('one')
        self.work.finish('build', 1, 'parked')
        self.work.retry('build', 1)
        self.assertEqual(self.work.take('two')['attempt'], 2)

    def test_a_delayed_retry_cannot_release_a_later_parked_attempt(self):
        work = self.work
        work.plan(dict(build=[]))
        work.take('first')
        work.finish('build', 1, 'failed')
        work.retry('build', 1)
        work.take('second')
        work.finish('build', 2, 'parked')
        before = deepcopy(work.tasks)
        with self.assertRaisesRegex(ValueError, 'attempt'):
            work.retry('build', 1)
        self.assertEqual(work.tasks, before)
        work.retry('build', 2)
        self.assertEqual(work.take('third')['attempt'], 3)

    def test_stale_finish_cannot_close_a_new_attempt(self):
        self.work.plan(dict(build=[]))
        self.work.take('one')
        self.work.finish('build', 1, 'failed')
        self.work.retry('build', 1)
        self.work.take('two')
        with self.assertRaises(ValueError):
            self.work.finish('build', 1, 'done')
        self.assertEqual(self.work.report()['running'], ['build'])


class Commands(unittest.TestCase):
    def setUp(self):
        folder = self.enterContext(tempfile.TemporaryDirectory())
        self.cmd = [sys.executable, '-B', SCRIPTS / 'goal.py']
        start = subprocess.run([*self.cmd, 'start'], input='private goal text', env=dict(os.environ, TMPDIR=folder),
                               text=True, capture_output=True, timeout=10, check=True)
        self.folder = json.loads(start.stdout)['run']
        self.assertEqual(Path(self.folder).resolve().parent, Path(folder).resolve())
        self.call('plan', text='{"build": []}')

    def call(self, *args, text='', ok=True):
        result = subprocess.run([*self.cmd, args[0], self.folder, *args[1:]], input=text, text=True,
                                cwd=Path(self.folder).parent, capture_output=True, timeout=10)
        if not ok:
            self.assertNotEqual(result.returncode, 0)
            self.assertNotIn('Traceback', result.stderr)
            self.assertEqual(result.stdout, '')
            return
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout

    def test_inputs_identify_only_the_direct_successful_attempt_even_after_a_file_changes(self):
        root = Path(self.folder).parent
        (root / 'build').mkdir()
        name = 'build/검사 결과'
        (root / name).write_bytes(b'original')
        (root / 'other').write_bytes(b'not for verify')
        self.call('plan', text='{"other": [], "notes": [], "verify": ["build", "notes"]}')
        self.call('take', 'other', '--by', 'unrelated')
        self.call('finish', 'other', '1', 'done', '--output', 'other')
        self.call('take', 'notes', '--by', 'writer')
        self.call('finish', 'notes', '1', 'done')
        self.call('take', 'build', '--by', 'old')
        self.call('finish', 'build', '1', 'failed')
        self.call('retry', 'build')
        self.call('take', 'build', '--by', 'new')
        self.call('inputs', 'verify', ok=False)
        self.call('finish', 'build', '1', 'done', '--output', 'other', ok=False)
        self.call('finish', 'build', '2', 'done', '--output', name)
        (root / name).write_bytes(b'replaced')
        expected = dict(path=name, sha256=hashlib.sha256(b'original').hexdigest())
        self.assertEqual(json.loads(self.call('inputs', 'verify')), dict(task='verify', inputs=dict(
            build=dict(owner='new', attempt=2, files=[expected]), notes=dict(owner='writer', attempt=1, files=[]))))
        for flags in (['status'], ['report'], ['report', '--brief'], ['report', '--html']):
            report = self.call(*flags)
            self.assertNotIn('build/', report)
            self.assertNotIn(expected['sha256'], report)

    def check_export(self, text, *expected, ok=True):
        result = subprocess.run([*self.cmd, 'verify-inputs', *expected], input=text, text=True,
                                cwd=Path(self.folder).parent, capture_output=True, timeout=10)
        if ok:
            self.assertEqual(result.returncode, 0, result.stderr)
            return json.loads(result.stdout)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, '')
        self.assertNotIn('Traceback', result.stderr)
        return result.stderr

    def export(self):
        root = Path(self.folder).parent
        (root / 'out').mkdir()
        for name in ('first', '검사 결과'):
            (root / 'out' / name).write_bytes(b'original')
        self.call('plan', text='{"review":["build"]}')
        self.call('take', 'build', '--by', 'writer')
        self.call('finish', 'build', '1', 'done', '--output', 'out/first', '--output', 'out/검사 결과')
        return self.call('inputs', 'review')

    def test_successor_checks_only_the_named_producer_without_access_to_the_run(self):
        data = json.loads(self.export())
        data['inputs']['other'] = dict(owner='other', attempt=1, files=[dict(path='missing', sha256='0' * 64)])
        Path(self.folder, 'state.json').unlink()
        checked = self.check_export(json.dumps(data), 'review', 'build', '1')
        self.assertEqual(checked, dict(task='review', producer='build', attempt=1, checked=['out/first', 'out/검사 결과']))

    def test_a_changed_file_fails_the_whole_check_without_a_partial_receipt(self):
        export = self.export()
        file = Path(self.folder).parent / 'out' / '검사 결과'
        file.write_bytes(b'different')
        error = self.check_export(export, 'review', 'build', '1', ok=False)
        self.assertIn('SHA-256', error)
        file.unlink()
        self.check_export(export, 'review', 'build', '1', ok=False)

    def test_a_link_to_the_original_directory_is_not_the_registered_output(self):
        export = self.export()
        root = Path(self.folder).parent
        (root / 'out').rename(root / 'saved')
        (root / 'out').symlink_to('saved')
        self.check_export(export, 'review', 'build', '1', ok=False)

    def test_matching_bytes_do_not_excuse_an_unexpected_task_producer_or_attempt(self):
        export = self.export()
        for expected in [('other', 'build', '1'), ('review', 'other', '1'), ('review', 'build', '2')]:
            with self.subTest(expected=expected):
                self.check_export(export, *expected, ok=False)

    def test_invalid_or_empty_exports_never_count_as_checked(self):
        data = json.loads(self.export())
        invalid = ['null', '{}', 'not JSON', '{"task":"review",' + json.dumps(data)[1:]]
        for field, value in [('attempt', True), ('files', []), ('files', [None]), ('files', [dict(path=42)])]:
            copy = deepcopy(data)
            copy['inputs']['build'][field] = value
            invalid.append(json.dumps(copy))
        for text in invalid:
            with self.subTest(text=text):
                self.check_export(text, 'review', 'build', '1', ok=False)

    def test_a_bad_output_does_not_finish_the_attempt_or_publish_partial_results(self):
        root = Path(self.folder).parent
        (root / 'file').write_text('exists')
        (root / 'link').symlink_to('file')
        (root / 'alias').symlink_to('.')
        os.mkfifo(root / 'pipe')
        self.call('take', 'build')
        for bad in ['../file', 'link', 'alias/file', str(root / 'file'), 'pipe', 'missing']:
            with self.subTest(bad=bad):
                self.call('finish', 'build', '1', 'done', '--output', 'file', '--output', bad, ok=False)
        self.call('finish', 'build', '1', 'failed', '--output', 'file', ok=False)
        self.assertEqual(json.loads(self.call('report'))['running'], ['build'])
        self.assertNotIn('outputs', self.call('status'))
        self.call('finish', 'build', '1', 'done', '--output', 'file')

    def test_a_finish_that_loses_its_attempt_while_reading_cannot_publish(self):
        self.call('take', 'build')

        def concurrent_finish(name):
            self.call('finish', 'build', '1', 'failed')
            self.call('retry', 'build')
            self.call('take', 'build', '--by', 'new')
            return dict(path=name, sha256='a' * 64)

        argv = ['goal.py', 'finish', self.folder, 'build', '1', 'done', '--output', 'old']
        with patch.object(sys, 'argv', argv), patch.object(goal, 'output_file', side_effect=concurrent_finish):
            with self.assertRaisesRegex(ValueError, 'No matching running attempt'):
                goal.main()
        current = json.loads(self.call('report', '--brief'))['in_flight']['build']
        self.assertEqual((current['number'], current['owner']), (2, 'new'))

    def test_a_retry_without_a_number_never_releases_the_second_attempt(self):
        self.call('take', 'build')
        self.call('finish', 'build', '1', 'failed')
        self.call('retry', 'build')
        self.call('take', 'build')
        self.call('finish', 'build', '2', 'parked')
        self.call('retry', 'build', ok=False)
        self.call('retry', 'build', '2')
        self.assertEqual(json.loads(self.call('take', 'build'))['attempt'], 3)

    def test_interruption_on_either_side_of_the_finish_commit(self):
        self.call('plan', text='{"verify": ["build"]}')
        self.call('take', 'build')
        root = Path(self.folder).parent
        (root / 'result').write_text('complete file')
        stop = """import os, sys
from pathlib import Path
sys.path.insert(0, sys.argv.pop(1))
import goal
replace = Path.replace
when = sys.argv.pop(1)
def interrupt(path, target):
    if when == 'after':
        replace(path, target)
    os._exit(23)
Path.replace = interrupt
goal.main()
"""

        def interrupt(when):
            cmd = [sys.executable, '-B', '-c', stop, SCRIPTS, when, 'finish', self.folder,
                   'build', '1', 'done', '--output', 'result']
            self.assertEqual(subprocess.run(cmd, cwd=root, timeout=10).returncode, 23)

        interrupt('before')
        self.assertEqual(json.loads(self.call('report'))['running'], ['build'])
        self.call('inputs', 'verify', ok=False)
        interrupt('after')
        self.assertEqual(json.loads(self.call('report'))['ready'], ['verify'])
        self.call('finish', 'build', '1', 'failed', ok=False)
        self.call('retry', 'build', '1', ok=False)
        files = json.loads(self.call('inputs', 'verify'))['inputs']['build']['files']
        self.assertEqual(files, [dict(path='result', sha256=hashlib.sha256(b'complete file').hexdigest())])

    def test_concurrent_claims_give_one_owner_the_only_task(self):
        owners = ('one', 'two')
        processes = []
        try:
            for owner in owners:
                processes.append(subprocess.Popen([*self.cmd, 'take', self.folder, '--by', owner],
                                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True))
            replies = []
            for process in processes:
                out, err = process.communicate(timeout=10)
                self.assertEqual(process.returncode, 0, err)
                replies.append(json.loads(out))
        finally:
            for process in processes:
                if process.poll() is None:
                    process.kill()
                    process.communicate(timeout=10)
        self.assertCountEqual([r['claim'] for r in replies], ['build', None])
        winner = next(owner for owner, reply in zip(owners, replies) if reply['claim'])
        attempts = json.loads(self.call('report'))['tasks'][0]['attempts']
        self.assertEqual([a['owner'] for a in attempts], [winner])

    def test_report_omits_the_private_goal(self):
        self.assertEqual(json.loads(self.call('status'))['goal'], 'private goal text')
        report = self.call('report')
        self.assertEqual(json.loads(report)['ready'], ['build'])
        self.assertNotIn('private goal text', report)
        self.assertNotIn('private goal text', self.call('report', '--brief'))


if __name__ == '__main__':
    unittest.main()
