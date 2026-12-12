// The Workers page (HANDOFF 27.8, 27.11), without a browser. Dummy
// events and rosters; no agent ran.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fold } from '../state.js';
import { workersPage, tierOf, suggestion } from '../workers.js';

const H = 3_600_000;
const NOW = new Date(2026, 11, 10, 15, 0).getTime();
let pos = 0;
const ev = (type, id, data = {}, at = NOW - H) => ({
  position: ++pos, stream: `task:${id}`, type, at, actor: 'chris', data: { type, ...data }, thread_id: id,
});
const task = (id, labels = {}, channel = 'shop/work') => [
  { position: ++pos, stream: `thread:${id}`, type: 'MessagePosted', at: NOW - 5 * H, actor: 'chris',
    data: { id, thread_id: id, text: `Task ${id}`, channel, labels: {} }, thread_id: id },
  ev('TaskCreated', id, { channel, owner: 'chris', labels }, NOW - 5 * H),
];
const claim = (id, w, at) => ev('TaskClaimed', id, { claim_id: `k${id}`, holder: { person: 'chris', profile: w }, expires_at: 1e15, attempt: 1 }, at);
const roster = (project, pools) => ({
  position: ++pos, stream: `thread:R${pos}`, type: 'MessagePosted', at: NOW - 6 * H, actor: 'chris',
  data: { id: `R${pos}`, thread_id: `R${pos}`, channel: 'cork/fleet', text: 'roster',
    labels: { 'fleet.roster': 'up' }, data: { fleet: project, project, team: 'mixed', up: true, pools } },
});
const usage = (id, profile, cost, at) => ({
  position: ++pos, stream: `thread:${id}`, type: 'MessagePosted', at, actor: 'chris',
  data: { id: `u${pos}`, thread_id: id, text: 'usage', channel: 'shop/work', labels: { usage: 'attempt' }, data: { task: id, profile, cost_usd: cost } },
});

const sample = () => {
  pos = 0;
  return fold([
    roster('shop', [
      { name: 'big', model: 'opus', tier: 3, workers: ['shop-big-1'] },
      { name: 'small', model: 'haiku', tier: 1, workers: ['shop-small-1', 'shop-small-2'] },
    ]),
    ...task('A'), claim('A', 'shop-big-1', NOW - 2 * H),
    ...task('B'), claim('B', 'shop-small-1', NOW - 3 * H), ev('TaskCompleted', 'B', { claim_id: 'kB' }, NOW - 2 * H), usage('B', 'shop-small-1', 0.5, NOW - 2 * H),
    ...task('C'), claim('C', 'shop-small-2', NOW - 2 * H), ev('TaskBlocked', 'C', { claim_id: 'kC', question: '?' }, NOW - H),
    ...task('D', { 'needs.tier-2': 'yes' }),
  ]);
};

test('the roster gives each worker its tier and project', () => {
  const s = sample();
  assert.equal(s.workers.get('shop-big-1').tier, 3);
  assert.equal(s.workers.get('shop-small-1').project, 'shop');
  assert.equal(tierOf(s.tasks.get('D')), 2);
  assert.equal(tierOf(s.tasks.get('A')), 1);
});

test('the page: who works, who waits on a person, who is idle', () => {
  const p = workersPage(sample(), null, NOW);
  assert.equal(p.working, 1);
  assert.equal(p.total, 3);
  assert.deepEqual(p.rows.map((r) => [r.name, r.status, r.task?.id ?? null, r.done, r.cost]), [
    ['shop-big-1', 'working', 'A', 0, 0],
    ['shop-small-2', 'hold', 'C', 0, 0],
    ['shop-small-1', 'idle', null, 1, 0.5],
  ]);
  assert.deepEqual(p.models.map((m) => [m.model, m.tier, m.workers]), [['haiku', 1, 2], ['opus', 3, 1]]);
  assert.equal(p.models[0].squares.length, 12);
  assert.ok(p.models[0].squares.at(-1), 'the last square is now');
  assert.ok(p.rows[0].squares.at(-1).share > 0, 'busy in the slot of now');
});

test('a project filter keeps its own workers', () => {
  const s = sample();
  fold([roster('blog', [{ name: 'w', model: 'sonnet', tier: 2, workers: ['blog-w-1'] }])], s);
  assert.deepEqual(workersPage(s, 'blog', NOW).rows.map((r) => r.name), ['blog-w-1']);
  assert.equal(workersPage(s, null, NOW).rows.length, 4);
});

test('one suggestion: a tier gap, else a maxed-out model beside an idle one', () => {
  const s = sample();
  assert.equal(suggestion(s, [...s.tasks.values()], null), null, 'tier 3 covers tier 2');
  pos = 100;
  const gap = fold([...task('E', { 'needs.tier-4': 'yes' })], sample());
  const g = suggestion(gap, [...gap.tasks.values()], null);
  assert.equal(g.kind, 'tier');
  assert.match(g.text, /tier 4/);
  pos = 0;
  const busy = fold([
    roster('shop', [
      { name: 'big', model: 'opus', tier: 3, workers: ['shop-big-1'] },
      { name: 'small', model: 'haiku', tier: 1, workers: ['shop-small-1'] },
    ]),
    ...task('A'), claim('A', 'shop-big-1', NOW - H),
    ...task('Z', { 'needs.tier-3': 'yes' }),
  ]);
  const b = suggestion(busy, [...busy.tasks.values()], null);
  assert.equal(b.kind, 'balance');
  assert.equal(b.command, 'cork team scale big 2  # in shop');
});
