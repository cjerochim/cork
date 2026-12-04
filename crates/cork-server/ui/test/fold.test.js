// The board's fold and column rules, tested without a browser (HANDOFF
// 20.10). Run with `node --test crates/cork-server/ui/test/`. The logs were
// recorded from dummy workers (see record-fixture.sh); no agent ran.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fold, empty, apply, head, short } from '../state.js';
import { columns, closed, pools, projects, channels, card, sentence, colour, list, timeline } from '../columns.js';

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
  assert.equal(card(s, retry).retry_of, short(old.id));
});

test('a waiting task on a failed dependency is stuck', () => {
  const s = fold(log('every-type.jsonl'));
  const c = card(s, byTitle(s, 'Waits on f, which fails'));
  assert.equal(c.state, 'waiting');
  assert.ok(c.stuck);
  assert.deepEqual(c.waits_on, [short(byTitle(s, 'Fails').id)]);
});

// A tiny log written by hand: dummy events, nothing real.
let pos = 0;
const ev = (type, id, data = {}, at = 1000 + pos) => ({
  position: ++pos, stream: `task:${id}`, type, at, actor: 'chris',
  data: { type, ...data }, channel: 'work/rust', thread_id: id,
});
const root = (id, text) => ({
  position: ++pos, stream: `thread:${id}`, type: 'MessagePosted', at: 1000 + pos, actor: 'chris',
  data: { id, thread_id: id, text, channel: 'work/rust', labels: {} }, thread_id: id,
});
const created = (id, extra = {}) => [root(id, `Task ${id}`), ev('TaskCreated', id, { channel: 'work/rust', ...extra })];

test('columns: each state in its column, in its declared order', () => {
  pos = 0;
  const s = fold([
    ...created('A'), ...created('B'), ...created('C'), ...created('D', { depends_on: ['A'], open_dependencies: ['A'] }),
    ev('TaskClaimed', 'B', { claim_id: 'k1', holder: { person: 'chris', profile: 'w1' }, expires_at: 10_000, attempt: 1 }, 2000),
    ev('TaskClaimed', 'C', { claim_id: 'k2', holder: { person: 'chris', profile: 'w2' }, expires_at: 10_000, attempt: 1 }, 1500),
  ]);
  const cols = Object.fromEntries(columns(s, { now: 5000, dayStart: 0 }).map((c) => [c.key, c]));
  assert.deepEqual(cols.waiting.cards.map((c) => c.id), ['D']);
  assert.deepEqual(cols.ready.cards.map((c) => c.id), ['A']);
  assert.deepEqual(cols.claimed.cards.map((c) => c.id), ['C', 'B'], 'longest held first');
  assert.deepEqual(cols.waiting.cards[0].waits_on, [short('A')]);
  const lease = cols.claimed.cards[0].lease;
  assert.equal(lease.left_ms, 5000);
  assert.ok(lease.frac > 0.5 && lease.frac < 0.6);
});

test('columns: Done shows today only, newest first, then "+ N more"', () => {
  pos = 0;
  const events = [];
  for (let i = 0; i < 9; i++) {
    const id = `T${i}`;
    events.push(...created(id));
    events.push(ev('TaskClaimed', id, { claim_id: `k${i}`, holder: { person: 'chris', profile: 'w' }, expires_at: 1e9, attempt: 1 }));
    events.push(ev('TaskCompleted', id, { claim_id: `k${i}` }, i < 2 ? 100 : 10_000 + i));
  }
  const s = fold(events);
  const done = columns(s, { now: 20_000, dayStart: 5_000 }).find((c) => c.key === 'completed');
  assert.equal(done.count, 7, 'two finished before today');
  assert.deepEqual(done.cards.map((c) => c.id), ['T8', 'T7', 'T6', 'T5', 'T4', 'T3']);
  assert.equal(done.more, 1);
  assert.equal(columns(s, { hideDone: true }).some((c) => c.key === 'completed'), false);
});

test('blocked cards carry the question and who asked', () => {
  pos = 0;
  const s = fold([
    ...created('Q'),
    ev('TaskClaimed', 'Q', { claim_id: 'k', holder: { person: 'chris', profile: 'lead-1' }, expires_at: 1e9, attempt: 1 }),
    ev('TaskBlocked', 'Q', { claim_id: 'k', question: 'Which port?' }, 4242),
  ]);
  const c = columns(s, { dayStart: 0 }).find((c) => c.key === 'blocked').cards[0];
  assert.equal(c.question, 'Which port?');
  assert.equal(c.asked_by, 'lead-1');
  assert.equal(c.asked_at, 4242);
});

test('filters: pool and channel', () => {
  const s = fold(log('every-type.jsonl'));
  const ids = (v) => columns(s, { ...v, dayStart: 0 }).flatMap((c) => c.cards.map((x) => x.id));
  assert.deepEqual(ids({ pool: 'rust' }), [byTitle(s, 'The retry').id, byTitle(s, 'Claim, renew, complete').id]);
  assert.ok(ids({ channel: 'work/docs' }).every((id) => s.tasks.get(id).channel === 'work/docs'));
});

test('closed and pools', () => {
  const s = fold(log('every-type.jsonl'));
  const c = Object.fromEntries(closed(s).map((x) => [x.key, x.count]));
  assert.deepEqual(c, { failed: 1, canceled: 1 });
  const p = pools(s);
  assert.deepEqual(p.find((x) => x.pool === 'rust'), { pool: 'rust', name: 'rust', busy: 1, total: 1, state: null });
  assert.equal(p.at(-1).pool, null, 'unknown pool sorts last');
});

test('the event strip speaks plainly; colours are stable', () => {
  const events = log('every-type.jsonl');
  const s = fold(events);
  const done = events.find((e) => e.type === 'TaskCompleted');
  assert.deepEqual(sentence(s, done), { who: 'rust-1', text: 'completed Claim, renew, complete' });
  assert.equal(colour('rust'), colour('rust'));
  assert.equal(colour(null), 'cx');
});

test('an unknown event type is ignored', () => {
  const s = empty();
  apply(s, { position: 1, stream: 'task:X', type: 'SomethingNew', at: 1, data: {} });
  assert.equal(s.head, 1);
});

test('the list has every task once, grouped by state in action order', () => {
  const s = fold(log('every-type.jsonl'));
  const groups = list(s);
  const ids = groups.flatMap((g) => g.rows.map((r) => r.id));
  const tasks = [...s.tasks.values()].filter((t) => t.created_position);
  assert.equal(ids.length, tasks.length);
  assert.equal(new Set(ids).size, ids.length);
  for (const g of groups) for (const r of g.rows) assert.equal(r.state, g.state);
  const order = groups.map((g) => g.state);
  assert.deepEqual(order, ['claimed', 'ready', 'waiting', 'completed', 'failed', 'canceled']);
});

test('the list sorts inside groups and hides done on request', () => {
  const s = fold(log('every-type.jsonl'));
  const ready = list(s, { sort: 'title' }).find((g) => g.state === 'ready').rows.map((r) => r.title);
  assert.deepEqual(ready, [...ready].sort((a, b) => a.localeCompare(b)));
  assert.ok(!list(s, { hideDone: true }).some((g) => g.state === 'completed'));
  assert.ok(list(s, { sort: 'nonsense' }).length, 'unknown sort falls back');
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

test('the timeline has a lane per worker with a bar per run', () => {
  const s = fold(log('every-type.jsonl'));
  const last = Math.max(...[...s.tasks.values()].map((t) => t.updated_at));
  const tl = timeline(s, { now: last + 1000, span: '1h' });
  const lanes = Object.fromEntries(tl.lanes.map((l) => [l.profile, l.bars.map((b) => b.outcome).sort()]));
  assert.deepEqual(lanes['rust-2'], ['expired', 'released']);
  assert.deepEqual(lanes['docs-1'], ['blocked']);
  assert.ok(tl.lanes.every((l) => l.bars.every((b) => b.left >= 0 && b.left + b.width <= 100.5)));
  assert.equal(tl.lanes[0].pool, 'rust', 'known pools come first');
  assert.ok(tl.marks.length >= 5);
  const far = timeline(s, { now: last + 48 * 3_600_000, span: '1h' });
  const left = far.lanes.flatMap((l) => l.bars.map((b) => b.outcome));
  assert.deepEqual(left, ['running'], 'finished runs fall out of the window; the one still running stays');
});

// A roster message as the fleet posts it to cork/fleet (see the fleet test
// `the_fleet_posts_its_pools_so_the_board_knows_them_before_any_task`).
const rosterEvent = (position, up, pools, fleet = 'demo') => ({
  position, stream: `thread:R${position}`, type: 'MessagePosted', at: 1000 * position, actor: 'chris',
  data: { id: `R${position}`, thread_id: `R${position}`, channel: 'cork/fleet', text: 'roster',
    labels: { 'fleet.roster': up ? 'up' : 'down' }, data: { fleet, up, pools } },
});

test('a running fleet shows its pools before any task, idle ones too', () => {
  const s = fold([rosterEvent(1, true, [
    { name: 'dummy', model: 'dummy', workers: ['demo-dummy-1'] },
    { name: 'haiku', model: 'haiku', workers: ['demo-haiku-1', 'demo-haiku-2'] },
  ])]);
  assert.deepEqual(pools(s).map((p) => [p.name, p.state, p.busy, p.total]),
    [['dummy', 'up', 0, 1], ['haiku', 'up', 0, 2]]);
  assert.equal(s.workers.get('demo-haiku-2').pool, 'haiku', 'workers get their pool without a usage reply');
  assert.equal(s.workers.get('demo-dummy-1').model, 'dummy');
});

test('a stopped fleet shows its pools as offline; the latest roster wins', () => {
  const pool = [{ name: 'haiku', model: 'haiku', workers: ['demo-haiku-1'] }];
  const down = fold([rosterEvent(1, true, pool), rosterEvent(2, false, [{ name: 'haiku', model: 'haiku', workers: [] }])]);
  assert.deepEqual(pools(down).map((p) => [p.name, p.state, p.total]), [['haiku', 'offline', 0]]);
  const back = fold([rosterEvent(3, true, pool)], down);
  assert.equal(pools(back)[0].state, 'up');
  const paused = fold([rosterEvent(1, true, [{ ...pool[0], paused: true }])]);
  assert.equal(pools(paused)[0].state, 'paused');
});

// Projects (HANDOFF 24): from team rosters and from any channel shaped
// like a project's, each with its team. Choosing one filters every view.
test('projects: from team rosters and channels, with their teams, and they filter every view', () => {
  pos = 0;
  const inChannel = (id, channel, extra = {}) => [
    { ...root(id, `Task ${id}`), data: { ...root(id, `Task ${id}`).data, channel } },
    { ...ev('TaskCreated', id, { channel, ...extra }), channel },
  ];
  const team = (n, project, name, up, workers) => ({
    position: ++pos, stream: `thread:R${n}`, type: 'MessagePosted', at: n, actor: 'chris',
    data: { id: `R${n}`, thread_id: `R${n}`, channel: 'cork/fleet', text: 'roster',
      labels: { 'fleet.roster': up ? 'up' : 'down' },
      data: { fleet: project, project, team: name, up, pools: [{ name: 'w', model: 'dummy', workers }] } },
  });
  const s = fold([
    team(1, 'shop', 'mixed', true, ['shop-w-1', 'shop-w-2']),
    team(2, 'idle', 'cheap', false, []),
    ...inChannel('A', 'shop/work'),
    ...inChannel('B', 'shop/notes'),
    ...inChannel('C', 'blog/features'),
    ...inChannel('D', 'work'),
    ...inChannel('E', 'misc'),
    { ...ev('TaskClaimed', 'C', { claim_id: 'k', holder: { person: 'chris', profile: 'w1' }, expires_at: 10_000, attempt: 1 }), channel: 'blog/features' },
    { ...ev('TaskBlocked', 'C', { question: 'Which?' }), channel: 'blog/features' },
  ]);
  assert.deepEqual(projects(s), [
    { name: 'blog', open: 1, blocked: 1, team: null, workers: 0 },
    { name: 'idle', open: 0, blocked: 0, team: null, workers: 0 },
    { name: 'shop', open: 2, blocked: 0, team: 'mixed', workers: 2 },
  ]);
  const ids = (view) => columns(s, { now: 5000, dayStart: 0, ...view }).flatMap((c) => c.cards.map((x) => x.id)).sort();
assert.deepEqual(ids({}), ['A', 'B', 'C', 'D', 'E']);
  assert.deepEqual(ids({ project: 'shop' }), ['A', 'B']);
  assert.deepEqual(ids({ project: 'blog' }), ['C']);
  assert.deepEqual(list(s, { project: 'shop' }).flatMap((g) => g.rows.map((r) => r.id)).sort(), ['A', 'B']);
  assert.deepEqual(channels(s, 'shop'), ['shop/notes', 'shop/work']);
  assert.equal(sentence(s, s.recent.find((e) => e.data?.channel === 'cork/fleet')).text.startsWith('is up'), true);
  assert.equal(sentence(s, s.recent.find((e) => e.data?.channel === 'cork/fleet')).who, 'team mixed for shop');
});
