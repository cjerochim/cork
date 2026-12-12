// Places and the sidebar tree (HANDOFF 27.3), tested without a browser.
// Run with `node --test crates/cork-server/ui/test/*.test.js`.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parse, href, tree, needsYou, workersBusy, scope, crumbs } from '../places.js';

let n = 0;
const task = (channel, state, more = {}) => ({
  id: `T${++n}`, title: `Task ${n}`, channel, state, created_position: n, replaced_by: null, claim: null, ...more,
});
const board = (tasks, fleets = []) => ({
  tasks: new Map(tasks.map((t) => [t.id, t])),
  fleets: new Map(fleets.map((f, i) => [`f${i}`, f])),
});

test('every place survives a round trip through its address', () => {
  for (const p of [
    { place: 'all' },
    { place: 'project', project: 'shop' },
    { place: 'channel', project: 'shop', channel: 'shop/work' },
    { place: 'channel', project: 'shop', channel: 'shop/work/ui' },
    { place: 'task', id: '01M8GQPQX8V97SVCTEYAA8YF61' },
    { place: 'workers' },
    { place: 'workers', project: 'shop' },
  ]) assert.deepEqual(parse(href(p)), p);
});

test('names with odd characters are escaped, slashes are kept', () => {
  assert.equal(href({ place: 'channel', channel: 'my shop/work' }), '#/c/my%20shop/work');
  assert.deepEqual(parse('#/c/my%20shop/work'), { place: 'channel', project: 'my shop', channel: 'my shop/work' });
});

test('an unknown or old address opens All projects', () => {
  for (const h of ['', '#', '#/', '#code=abc', '#/nope', '#/p', '#/c/one', '#/t/a/b', '#/p/%E0%A4%A']) {
    const p = parse(h);
    assert.ok(['all', 'project'].includes(p.place), h);
  }
  assert.deepEqual(parse('#/nope'), { place: 'all' });
});

test('the tree groups channels under their project, with open and needs-you counts', () => {
  const s = board([
    task('shop/work', 'claimed'),
    task('shop/work', 'blocked'),
    task('shop/work', 'completed'),
    task('shop/docs', 'failed'),
    task('blog/work', 'ready'),
    task('lead', 'ready'),
  ], [{ project: 'empty', up: true, pools: [] }]);
  const t = tree(s);
  assert.deepEqual(t.map((p) => p.name), ['blog', 'empty', 'shop', null]);
  const shop = t.find((p) => p.name === 'shop');
  assert.deepEqual(shop.channels, [
    { channel: 'shop/docs', name: 'docs', open: 0, needs: 1 },
    { channel: 'shop/work', name: 'work', open: 2, needs: 1 },
  ]);
  assert.equal(shop.needs, 2);
  assert.deepEqual(t.at(-1).channels.map((c) => c.name), ['lead']);
  assert.equal(needsYou(s), 2);
});

test('a failed task that was retried no longer needs you', () => {
  const s = board([task('shop/work', 'failed', { replaced_by: 'T999' })]);
  assert.equal(needsYou(s), 0);
  assert.equal(tree(s)[0].channels[0].needs, 0);
});

test('workers: busy out of the workers the running teams list', () => {
  const s = board(
    [task('shop/work', 'claimed', { claim: { profile: 'opus-1' } }), task('shop/work', 'ready')],
    [{ up: true, pools: [{ workers: ['opus-1', 'opus-2'] }, { workers: ['haiku-1'] }] }, { up: false, pools: [{ workers: ['x'] }] }],
  );
  assert.deepEqual(workersBusy(s), { busy: 1, total: 3 });
});

test('a task scopes the page to its channel, and the breadcrumb walks up the tree', () => {
  const t = task('shop/work', 'blocked');
  const s = board([t]);
  assert.deepEqual(scope(s, { place: 'task', id: t.id }), { project: 'shop', channel: 'shop/work' });
  assert.deepEqual(crumbs(s, { place: 'task', id: t.id }).map((c) => c.label), ['All projects', 'shop', 'work', t.title]);
  assert.deepEqual(crumbs(s, { place: 'workers' }).map((c) => c.label), ['All projects', 'Workers']);
  assert.deepEqual(scope(s, { place: 'task', id: 'gone' }), { project: null, channel: null });
});
