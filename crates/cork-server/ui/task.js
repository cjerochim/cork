// The task page (HANDOFF 27.7) and its Discussion (27.9), as data. One
// pure function of the folded state, so Node can test what the page says.

import { head, dependents, short } from './state.js';
import { card } from './columns.js';

const person = (actor) => String(actor || '').split(' via ')[0] || 'someone';

// Events that read as a quiet line on the trace, and what each says.
const LINES = {
  TaskCreated: 'posted it',
  TaskClaimed: 'picked it up',
  TaskCompleted: 'finished it',
  TaskFailed: 'failed',
  TaskCanceled: 'canceled it',
  TaskReopened: 'retried it',
  TaskReleased: 'let it go',
  LeaseExpired: 'went quiet; the lease ran out',
  DependenciesMet: 'Everything it waits on is done',
  TaskReplaced: 'Replaced by a retry',
};

// The Discussion: one stream, oldest first. Events are quiet lines;
// questions, answers, results, reasons and notes are messages.
export function discussion(s, t) {
  const out = [];
  const lastAsk = t.state === 'blocked' ? t.history.findLast((e) => e.type === 'TaskBlocked')?.position : null;
  for (const e of t.history) {
    const who = e.type === 'TaskCreated' ? t.owner || person(e.actor)
      : e.by || person(e.actor);
    if (e.type === 'TaskBlocked') {
      out.push({ kind: 'msg', position: e.position, at: e.at, who, text: e.text || '(no question given)', ask: true, open: e.position === lastAsk });
      continue;
    }
    if (e.type === 'TaskUnblocked') {
      // An answer from the page is a reply, then the unblock with the same
      // words (27.10): say it once.
      const said = e.text && t.notes.some((n) => n.text === e.text && n.position < e.position && e.position - n.position <= 5);
      out.push(e.text && !said
        ? { kind: 'msg', position: e.position, at: e.at, who: person(e.actor), text: e.text, answer: true }
        : { kind: 'line', position: e.position, at: e.at, who: person(e.actor), text: 'answered', mark: 'answer' });
      continue;
    }
    const words = LINES[e.type];
    if (!words) continue; // lease renewals and other bookkeeping stay out
    const solo = e.type === 'DependenciesMet' || e.type === 'TaskReplaced';
    out.push({ kind: 'line', position: e.position, at: e.at, who: solo ? null : who, text: words, mark: e.type });
    if (e.text && (e.type === 'TaskCompleted' || e.type === 'TaskFailed' || e.type === 'TaskCanceled')) {
      out.push({ kind: 'msg', position: e.position + 0.5, at: e.at, who, text: e.text, hot: e.type === 'TaskFailed' });
    }
  }
  for (const n of t.notes) out.push({ kind: 'msg', position: n.position, at: n.at, who: n.by || 'someone', text: n.text });
  return out.sort((a, b) => a.position - b.position);
}

// What the composer at the end of the trace does in this state (27.9).
export function composer(t) {
  const to = t.asked_by || t.claim?.profile || null;
  if (t.state === 'blocked') return { mode: 'answer', placeholder: `Reply to ${to || 'the worker'}…`, options: t.options || [] };
  if (['waiting', 'ready', 'claimed'].includes(t.state)) {
    return { mode: 'note', placeholder: t.state === 'claimed' ? `Send a note to ${to}…` : 'Add a note for whoever picks it up…', options: [] };
  }
  return { mode: 'comment', placeholder: 'Add a comment…', options: [] };
}

// Everything the page shows, or null for a task this board never saw.
export function taskPage(s, id, now = Date.now()) {
  const t = s.tasks.get(id);
  if (!t || !t.created_position) return null;
  const c = card(s, t, now);
  const w = c.worker ? s.workers.get(c.worker) : null;
  const started = t.runs[0]?.start ?? null;
  const open = ['waiting', 'ready', 'claimed', 'blocked'].includes(t.state);
  const labels = Object.entries(t.labels || {}).filter(([k]) => k !== 'feature' && !k.startsWith('board.'));
  return {
    id: t.id,
    short: short(t.id),
    title: t.title || '(untitled)',
    state: t.state,
    channel: t.channel,
    feature: c.feature,
    brief: t.brief || t.title || '',
    need: t.state === 'blocked' ? { who: t.asked_by || 'A worker', since: t.asked_at } : null,
    discussion: discussion(s, t),
    composer: composer(t),
    details: {
      worker: c.worker,
      model: w?.model || null,
      depends_on: t.depends_on.map((d) => head(s, d)).filter(Boolean).map((d) => ({ id: d.id, title: d.title, state: d.state })),
      needed_by: dependents(s, t.id).map((d) => ({ id: d.id, title: d.title, state: d.state })),
      retry_of: t.replaces,
      retried_as: t.replaced_by,
      posted: t.created_at,
      started,
      finished: t.completed_at || (t.state === 'failed' || t.state === 'canceled' ? t.updated_at : null),
      cost: t.cost,
      attempts: t.attempts,
      labels: labels.map(([k, v]) => `${k}=${v}`),
    },
    can: { retry: (t.state === 'failed' || t.state === 'canceled') && !t.replaced_by, cancel: open },
  };
}
