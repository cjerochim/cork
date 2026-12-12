// Find (HANDOFF 27.14), without a browser. Dummy events; no agent ran.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fold } from '../state.js';
import { parse, search, marks, quickCounts } from '../find.js';

let pos = 0;
const ev = (type, id, data = {}, at = 1000 + pos) => ({
  position: ++pos, stream: `task:${id}`, type, at, actor: 'chris', data: { type, ...data }, thread_id: id,
});
const task = (id, text, channel, labels = {}, owner = 'chris', at = 1000) => [
  { position: ++pos, stream: `thread:${id}`, type: 'MessagePosted', at, actor: owner,
    data: { id, thread_id: id, text, channel, labels: {} }, thread_id: id },
  ev('TaskCreated', id, { channel, owner, labels }, at),
];
const claim = (id, w, at) => ev('TaskClaimed', id, { claim_id: `k${id}`, holder: { person: 'chris', profile: w }, expires_at: 1e9, attempt: 1 }, at);

const sample = () => {
  pos = 0;
  return fold([
    ...task('01AAAAAAAAAAAAAAAAAAAACART', 'Add a cart\nKeep the session store.', 'shop/work', { feature: 'cart', area: 'ui' }),
    ...task('01BBBBBBBBBBBBBBBBBBBBTEST', 'Test checkout', 'shop/work', { feature: 'cart' }),
    ...task('01CCCCCCCCCCCCCCCCCCCCBLOG', 'Write the launch post about carts', 'blog/work', {}, 'sam', 50_000),
    ...task('01DDDDDDDDDDDDDDDDDDDDSCAR', 'Remove the scar from the logo', 'blog/work'),
    claim('01AAAAAAAAAAAAAAAAAAAACART', 'opus-1', 2000),
    claim('01BBBBBBBBBBBBBBBBBBBBTEST', 'haiku-1', 2100),
    ev('TaskFailed', '01BBBBBBBBBBBBBBBBBBBBTEST', { reason: 'boom' }, 2200),
  ]);
};
const ids = (r) => r.results.map((x) => x.short);

test('parse splits words from filters', () => {
  assert.deepEqual(parse('Cart  state:Failed label:area=ui tier:2 who:me'), {
    words: ['cart', 'who:me'], filters: { state: ['failed'], label: ['area=ui'], tier: ['2'] },
  });
});

test('words match the start of words in the title, then the brief and id', () => {
  const s = sample();
  assert.deepEqual(ids(search(s, { q: 'cart', now: 60_000 })).sort(), ['BLOG', 'CART'], 'not "scar"');
  assert.deepEqual(ids(search(s, { q: 'session', now: 60_000 })), ['CART'], 'from the brief');
  assert.deepEqual(ids(search(s, { q: 'blog', now: 60_000 })), ['BLOG'], 'from the id');
  assert.deepEqual(ids(search(s, { q: 'cart post', now: 60_000 })), ['BLOG'], 'every word must match');
});

test('filters narrow by worker, feature, state, channel and label', () => {
  const s = sample();
  const q = (q) => ids(search(s, { q, now: 60_000 }));
  assert.deepEqual(q('worker:opus'), ['CART']);
  assert.deepEqual(q('feature:cart'), ['TEST', 'CART'], 'what needs attention first');
  assert.deepEqual(q('state:running'), ['CART']);
  assert.deepEqual(q('state:failed'), ['TEST']);
  assert.deepEqual(q('channel:blog').sort(), ['BLOG', 'SCAR']);
  assert.deepEqual(q('label:area=ui'), ['CART']);
  assert.deepEqual(q('label:area'), ['CART']);
});

test('quick pills: needs you, failed, running, mine today', () => {
  const s = sample();
  const v = { me: 'sam', now: 60_000 };
  assert.deepEqual(quickCounts(s, v).map((x) => [x.key, x.count]), [['needs', 0], ['failed', 1], ['running', 1], ['mine', 1]]);
  assert.deepEqual(ids(search(s, { ...v, quick: 'mine' })), ['BLOG']);
});

test('matches are marked on whole words', () => {
  assert.deepEqual(marks('Scar and cart', ['car']), [{ text: 'Scar and ', hit: false }, { text: 'car', hit: true }, { text: 't', hit: false }]);
  assert.deepEqual(marks('Plain', []), [{ text: 'Plain', hit: false }]);
});
