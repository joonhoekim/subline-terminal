#!/usr/bin/env python3
"""Exercise the slt-goal skill without a daemon, an account or a model call."""

import argparse
import json
import os
import subprocess
import sys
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
