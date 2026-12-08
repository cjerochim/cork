// The Feed (HANDOFF 27.6): what happened, newest first, in plain words.
// Only what a person cares about: lease renewals, releases and other
// bookkeeping stay out. Several events on one task in a row are one
// group, so a busy task reads as one story.

import { wanted } from './columns.js';

const SAYS = {
  TaskCreated: { kind: 'post', verb: 'posted' },
  TaskClaimed: { kind: 'claim', verb: 'picked up' },
  TaskBlocked: { kind: 'ask', verb: 'asks about' },
  TaskUnblocked: { kind: 'answer', verb: 'answered' },
  TaskCompleted: { kind: 'done', verb: 'finished' },
  TaskFailed: { kind: 'fail', verb: 'failed' },
  TaskReopened: { kind: 'retry', verb: 'retried' },
  TaskCanceled: { kind: 'cancel', verb: 'canceled' },
};
const GAP = 30 * 60_000; // events on one task further apart start a new group

const person = (actor) => String(actor || '').split(' via ')[0] || 'someone';

// Every item in scope, newest first: { position, at, kind, who, verb, text, id }.
export function items(s, view = {}) {
  const out = [];
  for (const t of s.tasks.values()) {
    if (!wanted(s, t, { ...view, quick: null })) continue;
    for (const e of t.history) {
      const say = SAYS[e.type];
      if (!say) continue;
      const who = e.type === 'TaskCreated' ? t.owner || person(e.actor) : person(e.actor);
      out.push({ position: e.position, at: e.at, kind: say.kind, who, verb: say.verb, text: e.text || null, id: t.id });
    }
    for (const n of t.notes) {
      out.push({ position: n.position, at: n.at, kind: 'note', who: n.by || 'someone', verb: 'wrote on', text: n.text, id: t.id });
    }
  }
  return out.sort((a, b) => b.position - a.position);
}

// The Feed: groups of items on one task, under a day heading. `limit`
// caps the items, so a long history stays quick to draw. `attention`
// keeps only questions and failures (the "Needs attention" pill).
export function feed(s, view = {}, limit = 150) {
  const now = view.now ?? Date.now();
  let all = items(s, view);
  if (view.quick === 'attention') all = all.filter((x) => x.kind === 'ask' || x.kind === 'fail');
  if (view.quick === 'claimed') all = all.filter((x) => s.tasks.get(x.id)?.state === 'claimed');
  const groups = [];
  for (const x of all.slice(0, limit)) {
    const last = groups.at(-1);
    if (last && last.id === x.id && last.items.at(-1).at - x.at <= GAP) {
      last.items.push(x);
      continue;
    }
    const t = s.tasks.get(x.id);
    groups.push({ id: x.id, title: t?.title || '(untitled)', state: t?.state, day: day(x.at, now), items: [x] });
  }
  return { groups, more: Math.max(0, all.length - limit) };
}

// "Today", "Yesterday", or the date.
export function day(at, now) {
  const d = new Date(at);
  d.setHours(0, 0, 0, 0);
  const n = new Date(now);
  n.setHours(0, 0, 0, 0);
  const diff = Math.round((n - d) / 86_400_000);
  if (diff === 0) return 'Today';
  if (diff === 1) return 'Yesterday';
  return d.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' });
}
