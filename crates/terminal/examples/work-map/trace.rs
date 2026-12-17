//! Membership follows the root ID, not a name that another session can take over. Each lane
//! keeps only observed intervals. A gap means the session was outside the tree or gone.

use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use subline_terminal_proto::{Activity, MessageKind, SessionId};

pub(super) struct Node {
    pub id: SessionId,
    pub parent: Option<SessionId>,
    pub name: String,
    pub state: Option<(Activity, bool)>,
    pub quiet_after: Option<u64>,
    pub holders: Vec<Option<SessionId>>,
}

#[derive(PartialEq)]
struct Sample {
    state: Option<(Activity, bool)>,
    parent: Option<usize>,
    holders: Vec<Option<usize>>,
}

#[derive(Default)]
struct Lane {
    name: String,
    current: Option<(u64, Sample)>,
    spans: Vec<(u64, u64, Sample)>,
}

impl Lane {
    fn change(&mut self, at: u64, next: Option<Sample>) {
        if self.current.as_ref().map(|(_, s)| s) == next.as_ref() {
            return;
        }
        if let Some((start, state)) = self.current.take()
            && start < at
        {
            self.spans.push((start, at, state));
        }
        self.current = next.map(|s| (at, s));
    }
}

pub(super) struct Trace {
    root: SessionId,
    lanes: Vec<Lane>,
    index: HashMap<SessionId, usize>,
    messages: Vec<Value>,
}

impl Trace {
    pub fn new(root: SessionId) -> Self {
        Self { root, lanes: Vec::new(), index: HashMap::new(), messages: Vec::new() }
    }

    pub fn update(&mut self, at: u64, list: &[Node]) {
        let mut children = HashMap::<SessionId, Vec<&Node>>::new();
        for node in list {
            if let Some(parent) = node.parent {
                children.entry(parent).or_default().push(node);
            }
        }
        let mut stack: Vec<_> = list.iter().filter(|s| s.id == self.root).collect();
        let mut members = HashSet::new();
        let mut order = Vec::new();
        while let Some(node) = stack.pop() {
            if !members.insert(node.id) {
                continue;
            }
            order.push(node);
            self.index.entry(node.id).or_insert_with(|| {
                self.lanes.push(Lane::default());
                self.lanes.len() - 1
            });
            if let Some(kids) = children.get(&node.id) {
                stack.extend(kids.iter().rev());
            }
        }
        for (id, i) in &self.index {
            if !members.contains(id) {
                self.lanes[*i].change(at, None);
            }
        }
        let local = |id: Option<SessionId>| id.filter(|x| members.contains(x)).map(|x| self.index[&x]);
        for node in order {
            let lane = &mut self.lanes[self.index[&node.id]];
            lane.name.clone_from(&node.name);
            let mut holders: Vec<_> = node.holders.iter().copied().map(local).collect();
            holders.sort_unstable();
            holders.dedup();
            lane.change(at, Some(Sample { state: node.state, parent: local(node.parent), holders }));
        }
    }

    pub fn passed(&mut self, at: u64, from: SessionId, to: SessionId, kind: MessageKind) {
        let live = |id| self.index.get(&id).copied().filter(|i| self.lanes[*i].current.is_some());
        if let (Some(a), Some(b)) = (live(from), live(to))
            && a != b
        {
            let kind = match kind {
                MessageKind::Typed => "typed",
                MessageKind::Read => "read",
            };
            self.messages.push(json!({"at":at,"from":a,"to":b,"kind":kind}));
        }
    }

    fn report(mut self, end: u64) -> Value {
        let mut changes = BTreeMap::<u64, i64>::new();
        let mut lanes = Vec::new();
        for (i, lane) in self.lanes.iter_mut().enumerate() {
            lane.change(end, None);
            let mut busy = 0;
            let mut waiting = 0;
            let mut locked = 0;
            let mut busy_locked = 0;
            let mut spans = Vec::new();
            for (start, stop, sample) in &lane.spans {
                let (state, told) = sample.state.map_or(("ended", false), |(a, told)| (a.word(), told));
                let ms = stop - start;
                if !sample.holders.is_empty() {
                    locked += ms;
                }
                if told && state == "waiting" {
                    waiting += ms;
                }
                if told && state == "busy" {
                    busy += ms;
                    if !sample.holders.is_empty() {
                        busy_locked += ms;
                    }
                    if i != 0 {
                        *changes.entry(*start).or_default() += 1;
                        *changes.entry(*stop).or_default() -= 1;
                    }
                }
                spans.push(json!({"start":start,"end":stop,"state":state,"told":told,"parent":sample.parent,"holders":sample.holders}));
            }
            lanes.push(json!({"name":lane.name,"spans":spans,"busy":busy,"waiting":waiting,"locked":locked,"busyLocked":busy_locked}));
        }
        let (mut peak, mut active, mut parallel, mut last) = (0, 0, 0, 0);
        for (at, delta) in changes {
            if active >= 2 {
                parallel += at - last;
            }
            active += delta;
            peak = peak.max(active);
            last = at;
        }
        json!({"end":end,"lanes":lanes,"messages":self.messages,"peak":peak,"parallel":parallel})
    }

    pub fn html(self, end: u64, demo: bool) -> String {
        let mut data = self.report(end);
        data["demo"] = json!(demo);
        include_str!("map.html").replace("__TRACE__", &data.to_string().replace('<', "\\u003c"))
    }
}

/// A release with three parallel assignments, a shared build lock and a question for the user.
pub(super) fn demo() -> Trace {
    use Activity::*;
    use MessageKind::*;
    let mut t = Trace::new(SessionId(0));
    let mut team: Vec<_> = ["lead", "layout", "renderer", "tests", "review"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Node {
            name: name.into(),
            id: SessionId(i as u64),
            parent: match i {
                0 => None,
                4 => Some(SessionId(3)),
                _ => Some(SessionId(0)),
            },
            state: Some((Idle, true)),
            quiet_after: None,
            holders: vec![],
        })
        .collect();
    for (sec, i, state) in [
        (0, 0, Busy),
        (4, 1, Busy),
        (7, 2, Busy),
        (9, 3, Busy),
        (10, 0, Idle),
        (14, 3, Busy),
        (17, 3, Idle),
        (21, 1, Waiting),
        (26, 3, Busy),
        (30, 1, Busy),
        (34, 2, Done),
        (35, 0, Busy),
        (38, 4, Busy),
        (40, 0, Idle),
        (44, 1, Done),
        (48, 4, Done),
        (50, 3, Done),
        (51, 0, Busy),
        (58, 0, Done),
    ] {
        team[i].state = Some((state, true));
        team[3].holders = if (14..26).contains(&sec) { vec![Some(SessionId(2))] } else { vec![] };
        if sec == 0 {
            team[4].state = Some((Idle, false));
        }
        let at = sec * 1000;
        t.update(at, &team);
        if matches!(sec, 4 | 7 | 9 | 38) {
            t.passed(at, team[i].parent.unwrap(), team[i].id, Typed);
        }
        if state == Done && i != 0 {
            t.passed(at, team[i].id, team[i].parent.unwrap(), Read);
        }
    }
    t
}

#[cfg(test)]
mod tests;
