// The board's fold and channel views, tested without a browser (HANDOFF
// 20.10, 27.6). Run with `node --test crates/cork-server/ui/test/*.test.js`. The logs were
// recorded from dummy workers (see record-fixture.sh); no agent ran.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fold, empty, apply, head, short } from '../state.js';
import { columns, quick, channels, card, hint, list, timeline, projectOf } from '../columns.js';
import { feed, day } from '../feed.js';

const here = new URL('.', import.meta.url);
const log = (name) =>
  readFileSync(new URL(name, here), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
const json = (name) => JSON.parse(readFileSync(new URL(name, here), 'utf8'));

for (const name of ['every-type', 'demo']) {
  test(`${name}: the fold matches GET /v1/tasks`, () => {
    const s = fold(log(`${name}.jsonl`));
    const want = json(`${name}.states.json`);
    const got = {};
    for (const t of s.tasks.values()) if (t.created_position) got[t.id] = t.state;
    assert.deepEqual(got, want);
  });

  test(`${name}: replaying an event twice changes nothing`, () => {
    const events = log(`${name}.jsonl`);
    const once = fold(events);
    const twice = fold(events, fold(events));
    assert.deepEqual([...twice.tasks.values()], [...once.tasks.values()]);
  });

  test(`${name}: folding in two halves equals folding at once (stream resume)`, () => {
    const events = log(`${name}.jsonl`);
    const mid = Math.floor(events.length / 2);
    const s = fold(events.slice(mid - 3), fold(events.slice(0, mid)));
    assert.deepEqual([...s.tasks.values()], [...fold(events).tasks.values()]);
  });
}

test('every task event type is in the recorded log', () => {
  const types = new Set(log('every-type.jsonl').map((e) => e.type));
  for (const t of [
    'TaskCreated', 'TaskClaimed', 'LeaseRenewed', 'LeaseExpired', 'TaskReleased',
    'TaskCompleted', 'TaskFailed', 'TaskBlocked', 'TaskUnblocked', 'TaskCanceled',
    'TaskReopened', 'TaskReplaced', 'DependenciesMet', 'DependencyFailed', 'MessagePosted',
  ]) assert.ok(types.has(t), t);
});

const byTitle = (s, title) => [...s.tasks.values()].find((t) => t.title === title);

test('titles come from the root message; plain threads are not tasks', () => {
  const s = fold(log('every-type.jsonl'));
  assert.ok(byTitle(s, 'Claim, renew, complete'));
  assert.equal(byTitle(s, 'A plain thread, not a task'), undefined);
});

test('usage replies give cost to the task and a pool to the worker', () => {
  const s = fold(log('every-type.jsonl'));
  assert.equal(byTitle(s, 'Claim, renew, complete').cost, 0.25);
  assert.equal(s.workers.get('rust-1').pool, 'rust');
  assert.equal(s.workers.get('rust-1').model, 'sonnet');
  assert.equal(s.workers.get('rust-2').pool, null, 'no usage yet: pool unknown');
});


test('a replaced task points at its retry, and dependencies follow it', () => {
  const s = fold(log('every-type.jsonl'));
  const old = byTitle(s, 'Replaced by a retry');
  const retry = byTitle(s, 'The retry');
  assert.equal(old.state, 'canceled');
  assert.equal(old.replaced_by, retry.id);
  assert.equal(head(s, old.id).id, retry.id);
});

test('a waiting task on a failed dependency says it is stuck', () => {
  const s = fold(log('every-type.jsonl'));
  const t = byTitle(s, 'Waits on f, which fails');
  assert.equal(t.state, 'waiting');
  assert.equal(hint(s, t).text, 'Stuck after Fails');
});

// A tiny log written by hand: dummy events, nothing real.
let pos = 0;
const ev = (type, id, data = {}, at = 1000 + pos) => ({
  position: ++pos, stream: `task:${id}`, type, at, actor: 'chris',
  data: { type, ...data }, channel: 'shop/work', thread_id: id,
});
const root = (id, text, labels = {}) => ({
  position: ++pos, stream: `thread:${id}`, type: 'MessagePosted', at: 1000 + pos, actor: 'chris',
  data: { id, thread_id: id, text, channel: 'shop/work', labels }, thread_id: id,
});
const reply = (id, text, at, actor = 'w1') => ({
  position: ++pos, stream: `thread:${id}`, type: 'MessagePosted', at, actor,
  data: { id: `${id}-r${pos}`, thread_id: id, text, channel: 'shop/work', labels: {} }, thread_id: id,
});
const created = (id, extra = {}, labels = {}) => [root(id, `Task ${id}`, labels), ev('TaskCreated', id, { channel: 'shop/work', labels, ...extra })];
const claim = (id, w, at) => ev('TaskClaimed', id, { claim_id: `k${id}`, holder: { person: 'chris', profile: w }, expires_at: 1e9, attempt: 1 }, at);

// Waiting A, B (after A); running C; asking D; failed E; done F; canceled G.
const sample = () => {
  pos = 0;
  return fold([
    ...created('A'), ...created('B', { depends_on: ['A'], open_dependencies: ['A'] }),
    ...created('C', {}, { feature: 'cart' }), claim('C', 'w1', 2000),
    ...created('D', {}, { feature: 'cart' }), claim('D', 'w2', 2100), ev('TaskBlocked', 'D', { claim_id: 'kD', question: 'Which port?\nmore' }, 2200),
    ...created('E'), claim('E', 'w3', 2300), ev('TaskFailed', 'E', { claim_id: 'kE', reason: 'tests fail' }, 2400),
    ...created('F', {}, { feature: 'cart' }), claim('F', 'w1', 1500), ev('TaskCompleted', 'F', { claim_id: 'kF', result: 'Shipped' }, 1900),
    ...created('G'), ev('TaskCanceled', 'G', {}, 2500),
  ]);
};
const ids = (cols) => Object.fromEntries(cols.map((c) => [c.key, c.cards.map((x) => x.id)]));

test('board: four columns; failed joins blocked in Needs attention; canceled shows nowhere', () => {
  const s = sample();
  assert.deepEqual(ids(columns(s, { now: 5000, dayStart: 0 })), {
    waiting: ['A', 'B'], claimed: ['C'], attention: ['D', 'E'], completed: ['F'],
  });
});

test('board: Done shows today only, newest first, then "+ N more"', () => {
  pos = 0;
  const events = [];
  for (let i = 0; i < 11; i++) {
    const id = `T${i}`;
    events.push(...created(id), claim(id, 'w', 50));
    events.push(ev('TaskCompleted', id, { claim_id: `k${id}` }, i < 2 ? 100 : 10_000 + i));
  }
  const done = columns(fold(events), { now: 20_000, dayStart: 5_000 }).find((c) => c.key === 'completed');
  assert.equal(done.count, 9, 'two finished before today');
  assert.deepEqual(done.cards.map((c) => c.id), ['T10', 'T9', 'T8', 'T7', 'T6', 'T5', 'T4', 'T3']);
  assert.equal(done.more, 1);
});

test('cards: title, one hint line, the worker', () => {
  const s = sample();
  const c = (id) => card(s, s.tasks.get(id), 5000);
  assert.deepEqual(c('D').hint, { text: 'Asks: Which port?', hot: true });
  assert.equal(c('D').worker, 'w2');
  assert.deepEqual(c('E').hint, { text: 'Failed: tests fail', hot: true });
  assert.equal(c('F').hint.text, 'Shipped');
  assert.equal(c('F').worker, 'w1');
  assert.equal(c('B').hint.text, 'After Task A');
  assert.equal(c('A').hint.text, 'Ready for the next worker');
  assert.equal(c('A').worker, null);
  assert.equal(c('C').feature, 'cart');
  assert.equal(c('C').hint.text, 'Picked up just now');
});

test("a running task's latest note becomes its hint", () => {
  const s = sample();
  fold([reply('C', 'Writing the cart tests\nsecond line', 3000)], s);
  const t = s.tasks.get('C');
  assert.deepEqual(t.notes.map((n) => [n.by, n.text]), [['w1', 'Writing the cart tests\nsecond line']]);
  assert.equal(hint(s, t, 4000).text, 'Writing the cart tests');
});

test('quick pills count, and narrow every view', () => {
  const s = sample();
  assert.deepEqual(quick(s, { channel: 'shop/work' }).map((q) => [q.key, q.count]), [[null, 6], ['attention', 2], ['claimed', 1]]);
  const only = ids(columns(s, { now: 5000, dayStart: 0, quick: 'attention' }));
  assert.deepEqual(only, { waiting: [], claimed: [], attention: ['D', 'E'], completed: [] });
  assert.deepEqual(list(s, { quick: 'claimed' }).map((g) => g.key), ['claimed']);
});

test('list: groups in the order a person acts, sortable', () => {
  const s = sample();
  const groups = list(s, { now: 5000 });
  assert.deepEqual(groups.map((g) => [g.key, g.rows.map((r) => r.id)]), [
    ['attention', ['E', 'D']], ['claimed', ['C']], ['waiting', ['B', 'A']], ['completed', ['F']],
  ]);
  const byTitleAsc = list(s, { sort: 'title' }).find((g) => g.key === 'waiting').rows.map((r) => r.id);
  assert.deepEqual(byTitleAsc, ['A', 'B']);
  assert.ok(list(s, { sort: 'nonsense' }).length, 'unknown sort falls back');
});

test('projects and channels come from the first part of the channel', () => {
  assert.equal(projectOf(null, 'shop/work'), 'shop');
  assert.equal(projectOf(null, 'work/rust'), null, 'reserved name');
  assert.equal(projectOf(null, 'misc'), null);
  const s = sample();
  assert.deepEqual(channels(s, 'shop'), ['shop/work']);
  assert.deepEqual(channels(s, 'blog'), []);
});

test('an unknown event type is ignored', () => {
  const s = empty();
  apply(s, { position: 1, stream: 'task:X', type: 'SomethingNew', at: 1, data: {} });
  assert.equal(s.head, 1);
});
test('runs record each time a worker held a task, and how it ended', () => {
  const s = fold(log('every-type.jsonl'));
  const outcomes = (title) => byTitle(s, title).runs.map((r) => r.outcome);
  assert.deepEqual(outcomes('Claim, renew, complete'), ['completed']);
  assert.deepEqual(outcomes('Released, then lease ends'), ['released', 'expired']);
  assert.deepEqual(outcomes('Fails'), ['failed']);
  assert.deepEqual(outcomes('The retry'), ['running']);
  const asked = byTitle(s, 'Blocked, then unblocked').runs[0];
  assert.equal(asked.outcome, 'blocked');
  assert.ok(asked.wait_end >= asked.end, 'the answer closes the wait');
});

test('timeline: a row per task with a bar per run, grouped by feature', () => {
  const s = sample();
  const tl = timeline(s, { now: 5000, span: '2h' });
  assert.deepEqual(tl.groups.map((g) => [g.name, g.rows.map((r) => r.id), g.done, g.total]), [
    ['cart', ['F', 'C', 'D'], 1, 3],
    ['Other tasks', ['E'], 0, 3],
  ]);
  assert.equal(tl.later, 2, 'two tasks have not started');
  const d = tl.groups[0].rows.find((r) => r.id === 'D').bars[0];
  assert.equal(d.outcome, 'blocked');
  assert.ok(d.work > 0 && d.work < 1, 'part work, part waiting on a person');
  assert.ok(tl.groups.every((g) => g.rows.every((r) => r.bars.every((b) => b.left >= 0 && b.left + b.width <= 100.5))));
});

test('feed: plain words, newest first, a busy task is one group', () => {
  const s = sample();
  fold([reply('C', 'Halfway', 3000)], s);
  const f = feed(s, { now: 5000 });
  const first = f.groups[0];
  assert.equal(first.id, 'C');
  assert.deepEqual(first.items.map((x) => x.kind), ['note']);
  const d = f.groups.find((g) => g.id === 'D');
  assert.deepEqual(d.items.map((x) => [x.kind, x.who]), [['ask', 'chris'], ['claim', 'chris'], ['post', 'chris']]);
  assert.equal(d.items[0].text, 'Which port?\nmore');
  assert.ok(!f.groups.flatMap((g) => g.items).some((x) => x.kind === undefined));
  const hot = feed(s, { now: 5000, quick: 'attention' }).groups.flatMap((g) => g.items.map((x) => x.kind));
  assert.deepEqual(hot.sort(), ['ask', 'fail']);
});

test('feed days read as Today, Yesterday, then a date', () => {
  const now = new Date(2026, 11, 8, 15).getTime();
  assert.equal(day(now - 3_600_000, now), 'Today');
  assert.equal(day(now - 24 * 3_600_000, now), 'Yesterday');
  assert.match(day(now - 5 * 24 * 3_600_000, now), /December|3/);
});
