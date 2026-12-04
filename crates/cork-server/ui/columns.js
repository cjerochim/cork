// What the board shows, declared as data (HANDOFF 20.1, 20.2). Everything
// here is a pure function of the folded state and a few view settings, so
// Node can test which card lands in which column, in which order.

import { head, short } from './state.js';

// One entry per column, in the order work flows. `sort` names a key in
// SORTS; `limit` is how many cards show before "+ N more"; `today` keeps
// only tasks that finished since the start of the local day.
export const COLUMNS = [
  { key: 'waiting', title: 'Waiting on tasks', state: 'waiting', sort: 'oldest', limit: 100 },
  { key: 'ready', title: 'Ready', state: 'ready', sort: 'queue', limit: 100 },
  { key: 'claimed', title: 'In progress', state: 'claimed', sort: 'held_longest', limit: 100 },
  { key: 'blocked', title: 'Needs you', state: 'blocked', sort: 'asked_first', limit: 100 },
  { key: 'completed', title: 'Done', state: 'completed', sort: 'newest_done', limit: 6, today: true },
];

// Failed and canceled live in the sidebar under Closed.
export const CLOSED = [
  { key: 'failed', title: 'Failed', state: 'failed' },
  { key: 'canceled', title: 'Canceled', state: 'canceled' },
];

const by = (f) => (a, b) => f(a) - f(b) || a.created_position - b.created_position;
export const SORTS = {
  oldest: by((t) => t.created_position),
  queue: by((t) => t.created_position), // claim --ready is strict FIFO
  held_longest: by((t) => (t.claim ? t.claim.claimed_at : Infinity)),
  asked_first: by((t) => t.asked_at || t.updated_at),
  newest_done: by((t) => -(t.completed_at || 0)),
};

// The pool a task belongs to: the pool of the worker holding it, or of the
// worker that last held it, else unknown.
export function poolOf(s, t) {
  const p = t.claim?.profile || t.completed_by || t.asked_by;
  return (p && s.workers.get(p)?.pool) || null;
}

function wanted(s, t, view) {
  if (!t.created_position) return false; // a thread, not a task
  if (view.pool && poolOf(s, t) !== view.pool) return false;
  if (view.channel && t.channel !== view.channel) return false;
  if (view.project && projectOf(s, t.channel) !== view.project) return false;
  return true;
}

// Projects (HANDOFF 23, 24): the first part of a channel. A channel is a
// project's when a team has run for that project, or when it is shaped
// like one (`<project>/features…`, `<project>/work…`).
const RESERVED = ['cork', 'features', 'work'];
function teamProjects(s) {
  return [...s.fleets.values()].map((f) => f.project).filter(Boolean);
}
export function projectOf(s, channel) {
  const [first, second] = String(channel || '').split('/');
  if (!first || RESERVED.includes(first)) return null;
  if (teamProjects(s).includes(first) || second === 'features' || second === 'work') return first;
  return null;
}

// Each project with its open tasks, how many need a person, and its team
// (24.10): the running team's name and workers, or null when none runs.
export function projects(s) {
  const out = new Map();
  const add = (n) => {
    if (!out.has(n)) out.set(n, { name: n, open: 0, blocked: 0, team: null, workers: 0 });
    return out.get(n);
  };
  for (const f of s.fleets.values()) {
    if (!f.project) continue;
    const x = add(f.project);
    if (f.up) {
      x.team = f.team;
      x.workers += f.pools.reduce((n, p) => n + p.workers.length, 0);
    }
  }
  for (const t of s.tasks.values()) {
    if (!t.created_position) continue;
    const p = projectOf(s, t.channel);
    if (!p) continue;
    const x = add(p);
    if (!['completed', 'failed', 'canceled'].includes(t.state)) x.open++;
    if (t.state === 'blocked') x.blocked++;
  }
  return [...out.values()].sort((a, b) => a.name.localeCompare(b.name));
}

// The columns with their cards, ready to draw.
export function columns(s, view = {}) {
  const now = view.now ?? Date.now();
  const dayStart = view.dayStart ?? startOfDay(now);
  const rev = reverse(s);
  return COLUMNS.filter((c) => !(view.hideDone && c.state === 'completed')).map((c) => {
    const all = [...s.tasks.values()]
      .filter((t) => t.state === c.state && wanted(s, t, view))
      .filter((t) => !c.today || (t.completed_at || 0) >= dayStart)
      .sort(SORTS[c.sort]);
    return {
      ...c,
      count: all.length,
      cards: all.slice(0, c.limit).map((t) => card(s, t, now, rev)),
      more: Math.max(0, all.length - c.limit),
    };
  });
}

// The List view (HANDOFF 20): every task as one row, grouped by state in
// the order a person acts on them. `sort` on a field names how a click on
// its header orders the rows inside each group.
export const LIST_GROUPS = [
  { state: 'blocked', title: 'Needs you' },
  { state: 'claimed', title: 'In progress' },
  { state: 'ready', title: 'Ready' },
  { state: 'waiting', title: 'Waiting on tasks' },
  { state: 'completed', title: 'Done' },
  { state: 'failed', title: 'Failed' },
  { state: 'canceled', title: 'Canceled' },
];

const text = (f) => (a, b) => String(f(a) ?? '').localeCompare(String(f(b) ?? '')) || a.created_position - b.created_position;
export const LIST_FIELDS = [
  { key: 'id', label: 'ID' },
  { key: 'title', label: 'Title', dir: 'ascending', sort: text((t) => t.title) },
  { key: 'channel', label: 'Channel', dir: 'ascending', sort: text((t) => t.channel) },
  { key: 'worker', label: 'Worker', dir: 'ascending', sort: text((t) => t.worker) },
  { key: 'updated', label: 'Updated', dir: 'descending', sort: by((t) => -t.updated_at), default: true },
  { key: 'cost', label: 'Cost', dir: 'descending', sort: by((t) => -(t.cost || 0)) },
];

// The groups with their rows. `view.sort` is a LIST_FIELDS key; unknown
// keys fall back to the default.
export function list(s, view = {}) {
  const now = view.now ?? Date.now();
  const rev = reverse(s);
  const field = LIST_FIELDS.find((f) => f.sort && f.key === view.sort) || LIST_FIELDS.find((f) => f.default);
  return LIST_GROUPS.filter((g) => !(view.hideDone && g.state === 'completed')).map((g) => {
    const rows = [...s.tasks.values()]
      .filter((t) => t.state === g.state && wanted(s, t, view))
      .map((t) => ({ ...card(s, t, now, rev), updated_at: t.updated_at, created_position: t.created_position }))
      .sort(field.sort);
    return { ...g, count: rows.length, rows };
  }).filter((g) => g.count);
}

// The Timeline view: a lane per worker, a bar per time a worker held a
// task. SPANS are the zoom levels; `step` is the gap between time marks.
export const SPANS = [
  { key: '1h', ms: 3_600_000, step: 600_000 },
  { key: '2h', ms: 7_200_000, step: 900_000, default: true },
  { key: '6h', ms: 21_600_000, step: 3_600_000 },
  { key: '24h', ms: 86_400_000, step: 3 * 3_600_000 },
];

// How each way a run ended is drawn and named.
export const OUTCOMES = {
  running: { cls: 'o-run', words: 'working' },
  completed: { cls: 'o-done', words: 'done' },
  failed: { cls: 'o-failed', words: 'failed' },
  blocked: { cls: 'o-asked', words: 'asked a question' },
  released: { cls: 'o-letgo', words: 'let it go' },
  expired: { cls: 'o-letgo', words: 'lease ran out' },
  canceled: { cls: 'o-letgo', words: 'canceled' },
};

export function timeline(s, view = {}) {
  const now = view.now ?? Date.now();
  const span = SPANS.find((x) => x.key === view.span) || SPANS.find((x) => x.default);
  const end = now + span.ms * 0.06; // a little room to the right of "now"
  const start = end - span.ms;
  const at = (ms) => ((Math.min(Math.max(ms, start), end) - start) / span.ms) * 100;
  const lanes = new Map();
  for (const t of s.tasks.values()) {
    if (!t.created_position || (view.channel && t.channel !== view.channel)) continue;
    if (view.project && projectOf(s, t.channel) !== view.project) continue;
    for (const r of t.runs) {
      const stop = r.end ?? now;
      const waitStop = r.outcome === 'blocked' ? r.wait_end ?? now : stop;
      if (waitStop < start || r.start > end) continue;
      const pool = s.workers.get(r.profile)?.pool || null;
      if (view.pool && pool !== view.pool) continue;
      if (!lanes.has(r.profile)) lanes.set(r.profile, { profile: r.profile, pool, bars: [] });
      const left = at(r.start);
      lanes.get(r.profile).bars.push({
        id: t.id, short: short(t.id), title: t.title || '(untitled)', state: t.state,
        outcome: r.outcome, ...OUTCOMES[r.outcome],
        start: r.start, end: r.end, wait_end: r.outcome === 'blocked' ? r.wait_end : null,
        cost: t.cost, retry_of: t.replaces ? short(t.replaces) : null,
        left, width: Math.max(0.4, at(waitStop) - left),
        // The share of the bar that was work; the rest waited on a person.
        work: r.outcome === 'blocked' ? (at(stop) - left) / Math.max(0.0001, at(waitStop) - left) : 1,
      });
    }
  }
  const marks = [];
  const zone = new Date(start).getTimezoneOffset() * 60_000;
  for (let m = Math.ceil((start - zone) / span.step) * span.step + zone; m <= end; m += span.step) {
    marks.push({ at: m, left: at(m) });
  }
  const count = (state) => [...s.tasks.values()].filter((t) => t.created_position && t.state === state).length;
  return {
    span: span.key, start, end, now: at(now), marks,
    lanes: [...lanes.values()].sort((a, b) =>
      (a.pool === null) - (b.pool === null) || String(a.pool).localeCompare(String(b.pool)) || a.profile.localeCompare(b.profile)),
    ready: count('ready'), waiting: count('waiting'),
  };
}

// Task id -> ids of the tasks whose dependencies resolve to it.
export function reverse(s) {
  const rev = new Map();
  for (const t of s.tasks.values()) {
    for (const d of t.depends_on) {
      const h = head(s, d);
      if (!h) continue;
      if (!rev.has(h.id)) rev.set(h.id, []);
      rev.get(h.id).push(t.id);
    }
  }
  return rev;
}

// What one card says.
export function card(s, t, now = Date.now(), rev = reverse(s)) {
  const deps = t.depends_on.map((d) => head(s, d)).filter(Boolean);
  const open = deps.filter((d) => d.state !== 'completed');
  const met = deps.filter((d) => d.state === 'completed');
  const w = t.claim?.profile || (t.state === 'completed' ? t.completed_by : null) ||
    (t.state === 'blocked' ? t.asked_by : null);
  let lease = null;
  if (t.state === 'claimed' && t.claim) {
    const total = Math.max(1, t.claim.expires_at - t.claim.claimed_at);
    const left = Math.max(0, t.claim.expires_at - now);
    lease = { left_ms: left, frac: Math.min(1, left / total), start: t.claim.claimed_at, end: t.claim.expires_at };
  }
  return {
    id: t.id,
    short: short(t.id),
    title: t.title || '(untitled)',
    state: t.state,
    channel: t.channel,
    pool: poolOf(s, t),
    worker: w || null,
    waits_on: open.map((d) => short(d.id)),
    met: t.state === 'waiting' ? [] : met.map((d) => short(d.id)),
    stuck: open.some((d) => d.state === 'failed' || d.state === 'canceled'),
    cost: t.cost,
    lease,
    question: t.state === 'blocked' ? t.question : null,
    asked_by: t.state === 'blocked' ? t.asked_by : null,
    asked_at: t.state === 'blocked' ? t.asked_at : null,
    retry_of: t.replaces ? short(t.replaces) : null,
    retried_as: t.replaced_by ? short(t.replaced_by) : null,
    waits_for: deps.map((d) => d.id),
    waited_by: rev.get(t.id) || [],
  };
}

export function closed(s, view = {}) {
  return CLOSED.map((c) => {
    const tasks = [...s.tasks.values()]
      .filter((t) => t.state === c.state && wanted(s, t, view))
      .sort(by((t) => -t.updated_at));
    return { ...c, count: tasks.length, tasks };
  });
}

// Each pool with how many of its workers hold a task now. Pools a running
// fleet announced come first and show even when idle; `state` says whether
// they are available: up, paused, or offline once their fleet stopped.
// Pools only known from usage replies keep the old count of seen workers.
export function pools(s) {
  const out = new Map();
  const entry = (key, pool) => {
    if (!out.has(key)) out.set(key, { pool, name: key, busy: 0, total: 0, state: null });
    return out.get(key);
  };
  const rostered = new Set();
  for (const f of s.fleets.values()) {
    for (const p of f.pools) {
      const e = entry(p.name, p.name);
      if (f.up) {
        e.total += p.workers.length;
        e.state = p.paused && e.state !== 'up' ? 'paused' : 'up';
        for (const w of p.workers) rostered.add(w);
      } else if (!e.state) {
        e.state = 'offline';
      }
    }
  }
  for (const w of s.workers.values()) {
    if (rostered.has(w.profile)) continue;
    const e = entry(w.pool || 'pool unknown', w.pool);
    if (e.state === null) e.total++;
  }
  for (const t of s.tasks.values()) {
    if (t.state !== 'claimed' || !t.claim) continue;
    const w = s.workers.get(t.claim.profile);
    const key = w?.pool || 'pool unknown';
    if (out.has(key)) out.get(key).busy++;
  }
  const rank = (p) => (p.state === 'offline' ? 2 : p.pool === null ? 3 : 0);
  return [...out.values()].sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}

// The channels with tasks, inside the chosen project when there is one.
export function channels(s, project = null) {
  const set = new Set();
  for (const t of s.tasks.values()) {
    if (t.created_position && (!project || projectOf(s, t.channel) === project)) set.add(t.channel);
  }
  return [...set].sort();
}

// A colour slot for a pool name, so the same pool is always the same colour.
export function colour(name) {
  if (!name) return 'cx';
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return 'c' + (h % 6);
}

// An event in plain words, for the strip and the Events list.
const VERBS = {
  TaskCreated: 'created',
  TaskClaimed: 'claimed',
  LeaseRenewed: 'renewed',
  LeaseExpired: 'lost the lease on',
  TaskReleased: 'released',
  TaskCompleted: 'completed',
  TaskFailed: 'failed',
  TaskBlocked: 'asked about',
  TaskUnblocked: 'unblocked',
  TaskCanceled: 'canceled',
  TaskReopened: 'reopened',
  TaskReplaced: 'replaced',
  DependenciesMet: 'freed',
  DependencyFailed: 'is stuck on a failed dependency:',
};

export function sentence(s, e) {
  const who = (e.actor || '').split(' via ')[0];
  if (e.type === 'MessagePosted') {
    const m = e.data || {};
    const t = s.tasks.get(m.thread_id || e.thread_id);
    const where = t ? t.title : m.channel || e.channel;
    if ((m.labels || {}).usage === 'attempt') return { who, text: `reported usage on ${where}` };
    const r = (m.labels || {})['fleet.roster'] && m.data;
    if (r?.fleet) {
      const by = r.team ? `team ${r.team} for ${r.project || r.fleet}` : `fleet ${r.fleet}`;
      return { who: by, text: r.up ? `is up with ${(r.pools || []).map((p) => p.name).join(', ')}` : 'stopped' };
    }
    return { who, text: m.id === m.thread_id ? `posted in ${m.channel}` : `replied on ${where}` };
  }
  const id = e.stream.startsWith('task:') ? e.stream.slice(5) : '';
  const t = s.tasks.get(id);
  const verb = VERBS[e.type] || e.type;
  return { who, text: `${verb} ${t?.title || short(id)}` };
}

export function startOfDay(ms) {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}
