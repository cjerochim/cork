// The task page and its Discussion (HANDOFF 27.7, 27.9), without a
// browser. Dummy events written by hand; no agent ran.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fold } from '../state.js';
import { taskPage, composer } from '../task.js';

let pos = 0;
const ev = (type, id, data = {}, at = 1000 + pos) => ({
  position: ++pos, stream: `task:${id}`, type, at, actor: 'chris via cli',
  data: { type, ...data }, channel: 'shop/work', thread_id: id,
});
const msg = (id, mid, text, at, actor = 'chris') => ({
  position: ++pos, stream: `thread:${id}`, type: 'MessagePosted', at, actor,
  data: { id: mid, thread_id: id, text, channel: 'shop/work', labels: {} }, thread_id: id,
});
const holder = (w) => ({ person: 'chris', profile: w });

const sample = () => {
  pos = 0;
  return fold([
    msg('A', 'A', 'Add a cart\n\nUse the existing session store.\nKeep it small.', 100),
    ev('TaskCreated', 'A', { channel: 'shop/work', owner: 'chris', labels: { feature: 'cart', 'needs.rust': 'yes' } }, 100),
    msg('B', 'B', 'Test the cart', 110),
    ev('TaskCreated', 'B', { channel: 'shop/work', owner: 'chris', depends_on: ['A'], open_dependencies: ['A'] }, 110),
    ev('TaskClaimed', 'A', { claim_id: 'k1', holder: holder('opus-1'), expires_at: 1e9, attempt: 1 }, 200),
    ev('LeaseRenewed', 'A', { claim_id: 'k1', expires_at: 2e9 }, 250),
    msg('A', 'n1', 'Halfway there', 300, 'opus-1'),
    ev('TaskBlocked', 'A', { claim_id: 'k1', question: 'Cookie or header?' }, 400),
  ]);
};

test('the page: title, brief, banner and details', () => {
  const s = sample();
  const p = taskPage(s, 'A', 1000);
  assert.equal(p.title, 'Add a cart');
  assert.match(p.brief, /session store/);
  assert.deepEqual(p.need, { who: 'opus-1', since: 400 });
  assert.equal(p.feature, 'cart');
  assert.equal(p.details.worker, 'opus-1');
  assert.equal(p.details.started, 200);
  assert.deepEqual(p.details.needed_by.map((d) => d.id), ['B']);
  assert.deepEqual(p.details.labels, ['needs.rust=yes'], 'the feature shows on its own, not as a label');
  assert.deepEqual(taskPage(s, 'B', 1000).details.depends_on.map((d) => d.id), ['A']);
  assert.deepEqual(p.can, { retry: false, cancel: true });
  assert.equal(taskPage(s, 'nope'), null);
});

test('the discussion: events as lines, messages as bubbles, the open question marked', () => {
  const s = sample();
  const d = taskPage(s, 'A', 1000).discussion;
  assert.deepEqual(d.map((x) => [x.kind, x.who, x.text]), [
    ['line', 'chris', 'posted it'],
    ['line', 'opus-1', 'picked it up'],
    ['msg', 'opus-1', 'Halfway there'],
    ['msg', 'opus-1', 'Cookie or header?'],
  ]);
  assert.equal(d.at(-1).open, true);
});

test('an answer closes the question; the result and the reason are messages', () => {
  const s = sample();
  fold([
    ev('TaskUnblocked', 'A', { note: 'Cookie' }, 500),
    ev('TaskClaimed', 'A', { claim_id: 'k2', holder: holder('opus-1'), expires_at: 1e9, attempt: 2 }, 600),
    ev('TaskCompleted', 'A', { claim_id: 'k2', result: 'Cart added' }, 700),
  ], s);
  const p = taskPage(s, 'A', 1000);
  assert.equal(p.need, null);
  const d = p.discussion;
  assert.ok(!d.some((x) => x.open), 'no question is open now');
  assert.deepEqual(d.slice(-4).map((x) => [x.kind, x.who, x.text]), [
    ['msg', 'chris', 'Cookie'],
    ['line', 'opus-1', 'picked it up'],
    ['line', 'opus-1', 'finished it'],
    ['msg', 'opus-1', 'Cart added'],
  ]);
  assert.equal(p.details.finished, 700);
  assert.deepEqual(p.can, { retry: false, cancel: false });
});

test('the composer answers, notes or comments by state', () => {
  const s = sample();
  assert.equal(composer(s.tasks.get('A')).mode, 'answer');
  assert.equal(composer(s.tasks.get('A')).placeholder, 'Reply to opus-1…');
  assert.equal(composer(s.tasks.get('B')).mode, 'note');
  fold([ev('TaskFailed', 'B', { reason: 'boom' }, 800)], s);
  assert.equal(composer(s.tasks.get('B')).mode, 'comment');
  const p = taskPage(s, 'B', 1000);
  assert.equal(p.can.retry, true);
  assert.deepEqual(p.discussion.at(-1), { kind: 'msg', position: p.discussion.at(-1).position, at: 800, who: 'chris', text: 'boom', hot: true });
});

test('a question offers its options; an answer from the page shows once', () => {
  pos = 0;
  const s = fold([
    msg('A', 'A', 'Pick a port', 100),
    ev('TaskCreated', 'A', { channel: 'shop/work', owner: 'chris' }, 100),
    ev('TaskClaimed', 'A', { claim_id: 'k1', holder: holder('opus-1'), expires_at: 1e9, attempt: 1 }, 200),
    ev('TaskBlocked', 'A', { claim_id: 'k1', question: 'Which port?', options: ['8080', '9090'] }, 300),
  ]);
  assert.deepEqual(taskPage(s, 'A', 1000).composer.options, ['8080', '9090']);
  // The page sends a reply, then the unblock with the same words.
  fold([msg('A', 'r1', '8080', 400, 'chris'), ev('TaskUnblocked', 'A', { note: '8080' }, 401)], s);
  const p = taskPage(s, 'A', 1000);
  assert.deepEqual(p.composer.options, [], 'options end with the question');
  assert.deepEqual(p.discussion.slice(-2).map((x) => [x.kind, x.who, x.text]), [
    ['msg', 'chris', '8080'],
    ['line', 'chris', 'answered'],
  ]);
});
