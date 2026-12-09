// The overview (HANDOFF 27.5), tested without a browser.
// Run with `node --test crates/cork-server/ui/test/*.test.js`.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fold } from '../state.js';
import { activity, features, forYou, busy, overview, midnight, shade, DAY } from '../overview.js';

const HOUR = 3_600_000;
const NOW = new Date(2026, 11, 9, 13, 0).getTime(); // a Wednesday, 1 pm local
let n = 0;
const task = (state, more = {}) => ({
  id: `T${++n}`, title: `Task ${n}`, channel: 'shop/work', state, created_position: n, labels: {},
  updated_at: NOW - HOUR, completed_at: null, replaced_by: null, runs: [], claim: null, ...more,
});
const board = (tasks, workers = {}, fleets = []) => ({
  tasks: new Map(tasks.map((t) => [t.id, t])),
  workers: new Map(Object.entries(workers).map(([p, model]) => [p, { profile: p, model }])),
  fleets: new Map(fleets.map((f, i) => [`f${i}`, f])),
});

test('activity counts finished tasks per local day, in whole weeks ending this week', () => {
  const a = activity([
    task('completed', { completed_at: NOW - HOUR }),
    task('completed', { completed_at: NOW - 2 * HOUR }),
    task('completed', { completed_at: NOW - 4 * DAY }), // last Saturday
    task('completed', { completed_at: NOW - 400 * DAY }), // before the grid
    task('claimed'),
  ], NOW, 52);
  assert.equal(a.days.length, 52 * 7);
  assert.equal(a.days[0] && new Date(a.days[0].at).getDay(), 0, 'a column starts on Sunday');
  const today = a.days.find((d) => d && d.at === midnight(NOW));
  assert.deepEqual([today.n, today.level], [2, 4]);
  assert.equal(a.days.filter((d) => d === null).length, 3, 'Thursday to Saturday are still to come');
  assert.equal(a.today, 2);
  assert.equal(a.week, 2, 'Saturday was last week');
  assert.equal(a.year, 3);
  assert.equal(a.days.find((d) => d && d.at === midnight(NOW - 4 * DAY)).level, 2);
});

test('features group by channel and label, needs-you first, then running, then queued', () => {
  const f = features([
    task('completed', { labels: { feature: 'export' }, completed_at: NOW - HOUR }),
    task('claimed', { labels: { feature: 'export' } }),
    task('ready', { labels: { feature: 'search' } }),
    task('blocked', { labels: { feature: 'sign-in' } }),
    task('ready'),
    task('completed', { labels: { feature: 'old' }, completed_at: NOW - 2 * DAY }),
    task('completed', { labels: { feature: 'fresh' }, completed_at: NOW - HOUR }),
  ], NOW);
  assert.deepEqual(f.map((x) => x.name), ['sign-in', 'export', 'Other tasks', 'search', 'fresh']);
  assert.deepEqual(f.map((x) => x.status), ['Waiting on your answer', '1 running', 'Queued', 'Queued', 'Done']);
  const exp = f.find((x) => x.name === 'export');
  assert.deepEqual([exp.done, exp.total], [1, 2]);
  assert.deepEqual(exp.squares.map((q) => q.shade), ['done', 'run']);
  assert.ok(!f.some((x) => x.name === 'old'), 'a feature finished over a day ago drops off');
});

test('a failed task needs you until it is retried', () => {
  const failed = task('failed', { reason: 'tests timed out' });
  const retried = task('failed', { replaced_by: 'T999' });
  assert.equal(shade(failed), 'need');
  assert.equal(shade(retried), 'wait');
  const asked = task('blocked', { question: 'Resend or SES?', asked_by: 'opus-1', asked_at: NOW - 3 * HOUR });
  const items = forYou([failed, retried, asked, task('ready')]);
  assert.deepEqual(items.map((x) => [x.id, x.action]), [[asked.id, 'Answer'], [failed.id, 'Retry']]);
  assert.equal(items[0].line, 'opus-1: Resend or SES?');
});

test('busy strips: 2h squares from midnight, shaded by the share of worker time', () => {
  const start = midnight(NOW);
  const ts = [
    // opus-1 busy 8am to 10am: the whole 5th square for one of two opus workers.
    task('completed', { runs: [{ profile: 'opus-1', start: start + 8 * HOUR, end: start + 10 * HOUR }] }),
    // haiku-1 still running since noon.
    task('claimed', { runs: [{ profile: 'haiku-1', start: start + 12 * HOUR, end: null }] }),
  ];
  const s = board(ts, { 'opus-1': 'opus', 'opus-2': 'opus', 'haiku-1': 'haiku' },
    [{ up: true, pools: [{ model: 'opus', workers: ['opus-1', 'opus-2'] }, { model: 'haiku', workers: ['haiku-1'] }] }]);
  const b = busy(s, ts, NOW);
  const opus = b.rows.find((r) => r.model === 'opus');
  const haiku = b.rows.find((r) => r.model === 'haiku');
  assert.equal(opus.workers, 2);
  assert.equal(opus.squares[4].share, 0.5);
  assert.equal(opus.squares[3].share, 0);
  assert.equal(haiku.squares[6].share, 1, 'noon to now, the whole time so far');
  assert.equal(opus.squares[7], null, 'after now');
  assert.equal(opus.share, (2 * HOUR) / (13 * HOUR * 2));
  assert.equal(b.share, (3 * HOUR) / (13 * HOUR * 3));
});

test('overview: one pattern, two scopes', () => {
  const s = board([
    task('blocked', { channel: 'shop/work' }),
    task('completed', { channel: 'shop/docs', completed_at: NOW - HOUR }),
    task('ready', { channel: 'blog/work' }),
    task('completed', { channel: 'blog/work', completed_at: NOW - 3 * DAY }),
  ]);
  const all = overview(s, null, NOW);
  assert.equal(all.summary, '2 projects · 3 channels · 2 features in flight');
  assert.deepEqual(all.progress, { done: 1, total: 3 });
  assert.equal(all.channels.length, 0, 'channel cards are for a project page');
  const shop = overview(s, 'shop', NOW);
  assert.equal(shop.summary, '2 channels · 1 feature in flight');
  assert.deepEqual(shop.channels.map((c) => [c.name, c.status]), [['docs', 'All done'], ['work', '1 needs you']]);
  assert.equal(shop.forYou.length, 1);
});

test('the recorded demo log folds into an overview without surprises', () => {
  const here = new URL('.', import.meta.url);
  const events = readFileSync(new URL('demo.jsonl', here), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
  const s = fold(events);
  const now = Math.max(...events.map((e) => e.at));
  const o = overview(s, null, now);
  assert.equal(o.forYou.length, 2, 'one question and one failed task');
  assert.ok(o.features.length > 0);
  assert.ok(o.workers.rows.every((r) => r.squares.length === 12));
});
