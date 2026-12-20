#!/usr/bin/env python3
"""Exercise the slt-goal skill without a daemon, an account or a model call."""

import argparse
import fcntl
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
SKILL = Path(__file__).resolve().parents[1] / '.agents/skills/slt-goal'
sys.path.insert(0, str(SKILL / 'scripts'))
import goal


def response(session, resumed=False, status='done'):
    return '\n'.join([json.dumps(dict(type='session', id=session, resumed=resumed)),
                      json.dumps(dict(type='result', status=status, summary='independent assessment'))])


class Decisions(unittest.TestCase):
    def setUp(self):
        self.state = dict(goal='a clear text', refusals=2, max_checks=8, next='work', streak=0, rounds=[])
        self.adviser = self.enterContext(patch.object(goal, 'consult', side_effect=[(str(n), 'stop') for n in range(8)]))

    def check(self):
        goal.update(self.state, argparse.Namespace(command='consult'), 'the current text')

    def decide(self, choice, number=None):
        n = number or len(self.state['rounds'])
        goal.update(self.state, argparse.Namespace(command='decide', round=n, decision=choice), 'my reason')

    def task(self, command, text='', **options):
        return goal.dispatch(self.state, argparse.Namespace(command=command, **options), text)

    def test_a_decision_to_continue_precedes_the_next_batch(self):
        self.state['working_since'] = 1
        self.check()
        with self.assertRaises(ValueError):
            self.task('plan', '{"fix": []}')
        self.decide('continue')
        self.task('plan', '{"fix": [], "check": ["fix"]}')
        for task in ('fix', 'check'):
            claim = self.task('take', by='one', task=None)
            self.assertEqual(claim['claim'], task)
            self.task('finish', task=task, attempt=1, result='done')
        self.check()
        self.decide('decline')
        report = goal.worklog.Work(self.state).report()
        self.assertEqual(report['critical_path'], ['@work-1', '@consult-1', '@decide-1', 'fix', 'check',
                                                   '@consult-2', '@decide-2'])
        self.assertEqual(report['tasks'][2]['attempts'][0]['outcome'], 'continue')
        html = goal.worklog.html(report)
        for text in ('a clear text', 'the current text', 'my reason', '__REPORT__'):
            self.assertNotIn(text, html)

    def test_retry_after_consultation_preserves_attempt_numbers_and_the_decision_edge(self):
        self.task('plan', '{"build": [], "test": ["build"]}')
        self.task('take', task=None, by='one')
        self.task('finish', task='build', attempt=1, result='failed')
        self.check()
        self.decide('continue')
        self.task('retry', task='build', attempt=1)
        claim = self.task('take', task=None, by='two')
        self.assertEqual(claim['attempt'], 2)
        with self.assertRaises(ValueError):
            self.task('finish', task='build', attempt=1, result='done')
        self.task('finish', task='build', attempt=2, result='done')
        report = goal.worklog.Work(self.state).report()
        self.assertEqual(report['ready'], ['test'])
        self.assertEqual(report['critical_path'], ['@consult-1.build', '@consult-1', '@decide-1', 'build'])

    def test_consumer_keeps_the_same_inputs_across_advice_and_retry(self):
        self.task('plan', '{"build": [], "test": ["build"]}')
        self.task('take', task='build', by='builder')
        self.task('finish', task='build', attempt=1, result='done')
        expected = goal.inputs(self.state, 'test')
        self.assertEqual(list(expected['inputs']), ['build'])
        for attempt in (1, 2):
            self.task('take', task='test', by='tester')
            self.task('finish', task='test', attempt=attempt, result='parked')
            self.check()
            self.decide('continue')
            if attempt == 2:
                with self.assertRaisesRegex(ValueError, 'attempt'):
                    self.task('retry', task='test', attempt=1)
            self.task('retry', task='test', attempt=attempt)
            self.assertEqual(goal.inputs(self.state, 'test'), expected)
            self.assertEqual(self.state['tasks']['test']['needs'], [f'@decide-{attempt}', 'build'])

    def test_no_advice_while_there_is_work_to_take_or_in_flight(self):
        self.task('plan', '{"build": []}')
        with self.assertRaises(ValueError):
            self.check()
        self.task('take', task=None, by='one')
        with self.assertRaises(ValueError):
            self.check()
        self.adviser.assert_not_called()
        self.task('finish', task='build', attempt=1, result='parked')
        self.check()
        self.assertEqual(self.state['next'], 'decide')

    def test_plan_rejects_a_repeated_name_before_recording_any_task(self):
        with self.assertRaises(ValueError):
            self.task('plan', '{"one": [], "one": ["two"], "two": []}')
        self.assertEqual(self.state['tasks'], {})

    def test_two_refusals_need_two_consultations(self):
        self.check()
        self.assertEqual(self.state['streak'], 0)
        self.decide('decline')
        self.assertEqual(self.state['next'], 'consult')
        with self.assertRaises(ValueError):
            self.decide('decline')
        self.check()
        with self.assertRaises(ValueError):
            self.decide('decline', 1)
        self.decide('decline')
        self.assertEqual(self.state['next'], 'stop')
        self.assertEqual(self.state['stopped_by'], 'consecutive refusals')
        with self.assertRaises(ValueError):
            self.check()
        self.assertEqual(self.adviser.call_count, 2)

    def test_work_resets_the_streak_even_if_the_adviser_recommends_stopping(self):
        for decision in ('decline', 'continue', 'decline'):
            self.check()
            self.decide(decision)
        self.assertEqual(self.state['streak'], 1)
        self.assertEqual(self.state['next'], 'consult')

    def test_one_refusal_can_be_enough(self):
        self.state['refusals'] = 1
        self.check()
        self.decide('decline')
        self.assertEqual(self.state['next'], 'stop')

    def test_the_budget_also_bounds_repeated_continuation(self):
        self.state['max_checks'] = 1
        self.check()
        self.decide('continue')
        self.assertEqual(self.state['stopped_by'], 'consultation budget')
        self.assertEqual(self.state['streak'], 0)

    def test_pending_advice_cannot_be_replaced(self):
        self.check()
        with self.assertRaises(ValueError):
            self.check()
        self.assertEqual(self.adviser.call_count, 1)

    def test_a_failed_consultation_neither_increments_nor_clears_the_streak(self):
        self.check()
        self.decide('decline')
        self.adviser.side_effect = subprocess.TimeoutExpired('wait', 90)
        with self.assertRaises(subprocess.TimeoutExpired):
            self.check()
        self.assertEqual(self.state['streak'], 1)
        self.assertEqual(self.state['next'], 'consult')
        self.assertEqual(len(self.state['rounds']), 1)

    def test_a_reused_conversation_is_not_another_opinion(self):
        self.adviser.side_effect = [('same', 'one'), ('same', 'two')]
        self.check()
        self.decide('decline')
        with self.assertRaises(ValueError):
            self.check()
        self.assertEqual(len(self.state['rounds']), 1)
        self.assertEqual(self.state['streak'], 1)


class Sharing(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.run_dir = self.root / 'run'
        self.run_dir.mkdir()
        self.path = self.root / 'snapshot'
        self.state = dict(goal='private goal', next='work', rounds=[dict(evidence='private evidence', advice='secret')])
        self.work = goal.worklog.Work(self.state)

    def publish(self, *options, path=None, title='Progress', fails=False):
        state = self.run_dir / 'state.json'
        before = json.dumps(self.state).encode()
        state.write_bytes(before)
        reply = subprocess.run([sys.executable, goal.__file__, 'share', self.run_dir, path or self.path,
                                '--title', title, *options], capture_output=True, timeout=10)
        self.assertEqual(state.read_bytes(), before)
        if fails:
            self.assertNotEqual(reply.returncode, 0)
            self.assertFalse(reply.stdout)
            return
        self.assertEqual(reply.returncode, 0, reply.stderr)
        self.assertEqual(reply.stdout, self.path.read_bytes())
        self.assertEqual(self.path.stat().st_mode & 0o777, 0o600)
        return json.loads(reply.stdout)

    def test_only_public_fields_and_latest_attempt_survive_replacement(self):
        self.work.plan({'build': [], 'test': ['build']})
        self.work.take('first')
        self.work.finish('build', 1, 'failed')
        first = self.publish('--finding', 'Issue', '--result', 'Retry')
        self.assertEqual((first['finding'], first['result']), ('Issue', 'Retry'))
        self.work.retry('build', 1)
        self.work.take('second')
        self.state['tasks']['build']['outputs'] = [{'path': 'secret'}]
        self.work.stage('@consult-1', 'consultant', 1, None, None, needs=[])
        self.state['tasks']['test']['needs'].append('@consult-1')
        data = self.publish(title='진행')
        self.assertIs(type(data['as_of_ms']), int)
        self.assertEqual(data, dict(version=1, title='진행', as_of_ms=data['as_of_ms'], finding=None, result=None,
                                    tasks=[dict(id='build', status='running', owner='second', attempt=2, missing=[]),
                                           dict(id='test', status='blocked', owner=None, attempt=0, missing=['build'])]))

    def test_retries_are_unassigned_until_taken(self):
        self.work.plan({'before': [], 'after': []})
        for key, outcome in [('before', 'failed'), ('after', 'parked')]:
            self.work.take('one', key)
            self.work.finish(key, 1, outcome)
        self.work.stage('@consult-1', 'advisor', 1, 2, 'received', needs=[])
        self.work.stage('@decide-1', 'lead', 2, 3, 'continue')
        self.work.tasks['after']['before_advice'] = '@consult-1'
        self.work.retry('before', 1)
        self.work.retry('after', 1, '@decide-1')
        rows = self.publish()['tasks']
        self.assertEqual(len(rows), 2)
        for row in rows:
            self.assertEqual((row['status'], row['owner'], row['attempt']), ('ready', None, 0))
            self.work.take('two', row['id'])
        self.assertEqual([(r['owner'], r['attempt']) for r in self.publish()['tasks']], [('two', 2)] * 2)

    def test_busy_run_does_not_publish_an_unserialised_snapshot(self):
        self.publish()
        original = self.path.read_bytes()
        with (self.run_dir / 'lock').open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.publish(title='Busy', fails=True)
        self.assertEqual(self.path.read_bytes(), original)

    def test_refuses_run_aliases_links_and_unrelated_files(self):
        alias = self.root / 'alias'
        alias.symlink_to(self.run_dir)
        self.publish(path=alias / 'new', fails=True)
        self.assertFalse((self.run_dir / 'new').exists())
        self.publish()
        link = self.root / 'link'
        link.symlink_to(self.path)
        self.publish(path=link, fails=True)
        self.assertTrue(link.is_symlink())
        self.path.write_text('{"version":1}')
        self.publish(fails=True)
        self.assertEqual(self.path.read_text(), '{"version":1}')

    def test_rejects_oversized_snapshot_before_replacement(self):
        self.publish()
        original = self.path.read_bytes()
        args = argparse.Namespace(run=self.run_dir, file=self.path, title='진행', finding=None, result=None)
        with patch.object(goal, 'SHARE_LIMIT', len(original)), self.assertRaisesRegex(ValueError, '1 MiB'):
            args.result = 'more than fits'
            goal.share(args, self.work.report())
        self.assertEqual(self.path.read_bytes(), original)

    def test_rejects_invalid_text_before_writing(self):
        self.publish(title=' ', fails=True)
        self.publish(title='a' * 161, fails=True)
        self.publish('--finding', 'line\nline', fails=True)
        self.publish('--result', 'x\x7f', fails=True)
        self.publish('--finding', 'a' * 321, fails=True)
        self.assertFalse(self.path.exists())


class Sessions(unittest.TestCase):
    def test_invalid_replies_do_not_count(self):
        for data in ('', response('id', resumed=True), response('id', status='error'),
                     response('id').replace('\n', '\n{"type":"tool_start"}\n')):
            with self.subTest(data=data), self.assertRaises(ValueError):
                goal.opinion(data)

    def test_one_private_brief_per_new_session_and_no_transcript(self):
        briefs = []

        def terminal(args, cwd, **kwargs):
            self.assertNotIn('a; $goal', ' '.join(args))
            self.assertGreater(kwargs['timeout'], 0)
            if args[1] == 'run':
                self.assertNotIn('--resume', args[-1])
                self.assertNotIn(' -c ', args[-1])
                self.assertIn('--parent', args)
                briefs.append((cwd / 'brief').read_text())
                (cwd / 'answer').write_text(response(str(len(briefs))))
            else:
                self.assertEqual(args[2], 'goal-advice-1')
            return subprocess.CompletedProcess(args, 0, stdout='goal-advice-1\n')

        with patch.dict(os.environ, SUBLINE_TERMINAL_ID='7'), patch.object(subprocess, 'run', side_effect=terminal) as run:
            for n in (1, 2):
                self.assertEqual(goal.consult('a; $goal', f'draft {n}')[0], str(n))
        self.assertEqual([call.args[0][1] for call in run.call_args_list], ['run', 'wait', 'kill'] * 2)
        self.assertIn('draft 2', briefs[1])
        self.assertNotIn('draft 1', briefs[1])
        self.assertNotIn('independent assessment', briefs[1])

    def test_a_timeout_still_cleans_up_the_session(self):
        name = subprocess.CompletedProcess([], 0, stdout='mine')
        with patch.object(subprocess, 'run', side_effect=[name, subprocess.TimeoutExpired('wait', 95), name]) as run:
            with self.assertRaises(subprocess.TimeoutExpired):
                goal.consult('goal', 'evidence')
        self.assertEqual(run.call_args.args[0][-2:], ['kill', 'mine'])


if __name__ == '__main__':
    unittest.main()
