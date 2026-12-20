"""A run's explicit finish-to-start graph. Only short identifiers and timings leave the run."""

from heapq import heapify, heappop, heappush
import json
from pathlib import Path
import re
import time


def now():
    return time.time_ns() // 1_000_000


def label(value):
    if not isinstance(value, str) or not re.fullmatch(r'[\w][\w.-]{0,63}', value):
        raise ValueError('Use a short identifier (letters, digits, _, . and -)')
    return value


def ordered(tasks):
    """Topological order also makes ties reproducible across readers."""
    children = {key: [] for key in tasks}
    counts = {}
    for key, task in tasks.items():
        counts[key] = len(task['needs'])
        for dep in task['needs']:
            if dep not in tasks:
                raise ValueError(f'Unknown prerequisite: {dep}')
            children[dep].append(key)
    order = [key for key in tasks if not counts[key]]
    for key in order:
        for child in children[key]:
            counts[child] -= 1
            if not counts[child]:
                order.append(child)
    if len(order) != len(tasks):
        raise ValueError('Circular dependency')
    return order, children


def savings(order, children, distance, tail, length):
    """A path avoiding node i lies before it, after it or crosses it on an edge.

    At each cut keep the longest such path. Shortening i alone cannot remove it.
    """
    positions = {key: i for i, key in enumerate(order)}
    alternatives = [(-tail[key], i) for i, key in enumerate(order)]
    heapify(alternatives)
    prefix = 0
    for i, key in enumerate(order):
        while alternatives and alternatives[0][1] <= i:
            heappop(alternatives)
        other = max(prefix, -alternatives[0][0] if alternatives else 0)
        yield key, length - other
        prefix = max(prefix, distance[key])
        for child in children[key]:
            heappush(alternatives, (-distance[key] - tail[child], positions[child]))


class Work:
    def __init__(self, state):
        self.tasks = state.setdefault('tasks', {})

    def plan(self, entries, gate=None):
        if not isinstance(entries, dict) or not entries:
            raise ValueError('Expected {"task": ["prerequisite", ...], ...}')
        additions = {}
        stamp = now()
        for key, deps in entries.items():
            if label(key) in self.tasks:
                raise ValueError(f'Task already exists: {key}')
            if not isinstance(deps, list):
                raise ValueError('Expected a list of prerequisites')
            if len({label(dep) for dep in deps}) != len(deps):
                raise ValueError('Prerequisites must be a list of distinct task identifiers')
            needs = list(deps)
            if gate and not any(dep in entries for dep in deps):
                needs.append(gate)
            additions[key] = dict(needs=needs, added_ms=stamp, attempts=[])
        ordered({**self.tasks, **additions})
        self.tasks.update(additions)

    def take(self, owner, key=None):
        report = self.report()
        ready = report['ready']
        if key is None and not ready:
            return dict(claim=None, next=report['next'], running=report['running'], blocked=report['blocked'])
        if key is None:
            key = ready[0]
        if key not in ready:
            raise ValueError(f'Not ready: {key}')
        attempts = self.tasks[key]['attempts']
        owner = label(owner)
        self.tasks[key].pop('retry', None)
        number = self.tasks[key].get('offset', 0) + len(attempts) + 1
        attempts.append(dict(owner=owner, number=number, start_ms=now(), status='running'))
        return dict(claim=key, attempt=number, owner=owner, ready=[k for k in ready if k != key])

    def finish(self, key, attempt, result):
        attempts = self.tasks.get(key, {}).get('attempts', [])
        if not attempts or attempt != attempts[-1].get('number', len(attempts)) or attempts[-1]['status'] != 'running':
            raise ValueError('No matching running attempt')
        current = attempts[-1]
        current.update(status=result, end_ms=max(current['start_ms'], now()))

    def retry(self, key, attempt, gate=None):
        task = self.tasks.get(key, {})
        attempts = task.get('attempts', [])
        if not attempts or attempts[-1]['status'] not in ('failed', 'parked') or 'retry' in task:
            raise ValueError('Only a failed or parked task can be retried')
        if attempt != attempts[-1].get('number', len(attempts)):
            raise ValueError('No matching failed or parked attempt; check report --brief before retrying')
        if gate and task.get('before_advice'):
            self.split_attempts(key, gate)
        self.tasks[key]['retry'] = now()

    def split_attempts(self, key, gate):
        """Keep attempts before advice on its input side, without reusing their numbers."""
        task = self.tasks[key]
        step = task['attempts'][-1]
        name = task.pop('before_advice')
        node = self.tasks[name]
        archive = f'{name}.{key}'
        self.tasks[archive] = task
        step.update(outcome=step['status'], status='done')
        node['needs'].append(archive)
        producers = [dep for dep in task['needs'] if not dep.startswith('@')]
        self.tasks[key] = dict(needs=[gate, *producers], added_ms=now(), attempts=[],
                               offset=task.get('offset', 0) + len(task['attempts']))

    def stage(self, key, owner, start, end, outcome, needs=None):
        """A controller step ends even when its verdict is to park the candidate."""
        if needs is None:
            needs = [next(reversed(self.tasks))] if self.tasks else []
        if key in self.tasks:
            raise ValueError(f'Duplicate stage: {key}')
        step = dict(owner=owner, start_ms=start, status='running')
        if end is not None:
            step.update(end_ms=max(start, end), status='done', outcome=outcome)
        self.tasks[key] = dict(needs=needs, added_ms=start, attempts=[step])
        return step

    def report(self):
        stamp = now()
        order, children = ordered(self.tasks)
        rows = {}
        distance = {}
        parent = {}
        edges = {}
        for key in order:
            task = self.tasks[key]
            deps = task['needs']
            missing = [dep for dep in deps if rows[dep]['status'] != 'done']
            attempts = task['attempts']
            status = attempts[-1]['status'] if attempts else ('blocked' if missing else 'ready')
            if 'retry' in task:
                status = 'ready'
            active = 0
            for step in attempts:
                start = step['start_ms']
                end = max(start, step.get('end_ms', stamp))
                active += end - start
                edges[start] = edges.get(start, 0) + 1
                edges[end] = edges.get(end, 0) - 1
            ready = max([task['added_ms']] + [rows[d]['end_ms'] for d in deps if rows[d]['status'] == 'done'])
            wait = max(0, (attempts[0]['start_ms'] if attempts else stamp) - ready) if not missing else None
            rows[key] = dict(id=key, needs=deps, missing=missing, status=status, attempts=attempts,
                             duration_ms=active, ready_delay_ms=wait,
                             end_ms=attempts[-1].get('end_ms') if attempts else None)
            prev = max(deps, key=distance.get, default=None)
            parent[key] = prev
            distance[key] = active + distance.get(prev, 0)

        chain = []
        tip = max((k for k in reversed(order) if rows[k]['attempts']), key=distance.get, default=None)
        length = distance.get(tip, 0)
        while tip is not None:
            chain.append(tip)
            tip = parent[tip]
        depth = {}
        tail = {}
        for key in reversed(order):
            depth[key] = 1 + max((depth[c] for c in children[key]), default=0)
            rest = max((tail[c] for c in children[key]), default=0)
            tail[key] = rows[key]['duration_ms'] + rest
            rows[key]['slack_ms'] = length - distance[key] - rest if rows[key]['attempts'] else None
        for key, limit in savings(order, children, distance, tail, length):
            row = rows[key]
            row['max_saving_ms'] = min(limit, row['duration_ms']) if row['attempts'] else None
        active = peak = parallel = last = 0
        for at, delta in sorted(edges.items()):
            if active >= 2:
                parallel += at - last
            active += delta
            peak = max(peak, active)
            last = at
        groups = {status: [k for k in order if rows[k]['status'] == status]
                  for status in ('ready', 'running', 'blocked', 'failed', 'parked')}
        groups['ready'].sort(key=lambda k: -depth[k])
        action = ('take' if groups['ready'] else 'wait' if groups['running'] else
                  'resolve' if any(groups.values()) else 'complete' if rows else 'plan')
        return dict(version=1, as_of_ms=stamp, next=action, **groups, critical_path=chain[::-1], critical_ms=length,
                    provisional=action != 'complete', peak=peak, parallel_ms=parallel,
                    elapsed_ms=max(edges)-min(edges) if edges else 0, tasks=list(rows.values()))


def brief(report):
    """Keep context small when choosing another task. A tie may have no single bottleneck."""
    data = {k: v for k, v in report.items() if k != 'tasks'}
    rows = report['tasks']
    data['blocked_by'] = {r['id']: r['missing'] for r in rows if r['missing']}
    data['in_flight'] = {r['id']: {k: r['attempts'][-1][k] for k in ('owner', 'start_ms', 'number') if k in r['attempts'][-1]}
                         for r in rows if r['status'] == 'running'}
    attention = {}
    for row in rows:
        if row['status'] in ('failed', 'parked'):
            attempts = row['attempts']
            last = attempts[-1]
            attention[row['id']] = dict(owner=last['owner'], number=last.get('number', len(attempts)))
    data['needs_attention'] = attention
    data['max_saving_ms'] = {r['id']: r['max_saving_ms'] for r in sorted(
        rows, key=lambda r: -(r['max_saving_ms'] or 0)) if r['max_saving_ms']}
    return data


def html(report):
    return Path(__file__).with_name('work.html').read_text(encoding='utf-8').replace(
        '__REPORT__', json.dumps(report, ensure_ascii=False).replace('<', r'\u003c'))
