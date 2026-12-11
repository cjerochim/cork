// A channel's views, declared as data (HANDOFF 27.6, after 20.2): the
// Board's four columns, the List's groups, the Timeline's rows and the
// Feed's items. Everything here is a pure function of the folded state
// and a few view settings, so Node can test which task lands where.

import { head, short } from './state.js';

// Projects (HANDOFF 25, 26.3): the first part of a channel, as in
// `shop/work`. A channel of one part, or under a reserved name, belongs to
// no project. The same rule as `project_of` in cork-core.
const RESERVED = ['cork', 'features', 'work'];
export function projectOf(_s, channel) {
  const parts = String(channel || '').split('/');
  if (parts.length < 2 || !parts[0] || RESERVED.includes(parts[0])) return null;
  return parts[0];
}

export function startOfDay(ms) {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

// Failed counts as needing attention until someone retries it.
export const needsAttention = (t) => t.state === 'blocked' || (t.state === 'failed' && !t.replaced_by);

// Which group a task belongs to, on the Board and in the List. A task
// that was canceled, or failed and was retried, shows nowhere.
export function group(t) {
  if (needsAttention(t)) return 'attention';
  if (t.state === 'claimed') return 'claimed';
  if (t.state === 'waiting' || t.state === 'ready') return 'waiting';
  if (t.state === 'completed') return 'completed';
  return null;
}

const by = (f) => (a, b) => f(a) - f(b) || a.created_position - b.created_position;
export const SORTS = {
  // Ready before waiting, each in the order claims take them (FIFO).
  queue: by((t) => (t.state === 'ready' ? 0 : 1)),
  held_longest: by((t) => (t.claim ? t.claim.claimed_at : Infinity)),
  asked_first: by((t) => t.asked_at || t.updated_at),
  newest_done: by((t) => -(t.completed_at || 0)),
};

// One entry per column, in the order work flows (27.6). `state` is the
// icon; `limit` is how many cards show before "+ N more"; `today` keeps
// only tasks that finished since the start of the local day.
export const COLUMNS = [
  { key: 'waiting', title: 'Waiting', state: 'ready', sort: 'queue', limit: 100 },
  { key: 'claimed', title: 'In progress', state: 'claimed', sort: 'held_longest', limit: 100 },
  { key: 'attention', title: 'Needs attention', state: 'blocked', sort: 'asked_first', limit: 100 },
  { key: 'completed', title: 'Done', state: 'completed', sort: 'newest_done', limit: 8, today: true },
];

// The tasks a view covers: a channel, a project, or everything; `quick`
// narrows to one group (the header's pills).
export function wanted(s, t, view) {
  if (!t.created_position) return false; // a thread, not a task
  if (view.channel && t.channel !== view.channel) return false;
  if (view.project && projectOf(s, t.channel) !== view.project) return false;
  if (view.quick && group(t) !== view.quick) return false;
  return true;
}

const tasksFor = (s, view) => [...s.tasks.values()].filter((t) => wanted(s, t, view));

// The columns with their cards, ready to draw.
export function columns(s, view = {}) {
  const now = view.now ?? Date.now();
  const dayStart = view.dayStart ?? startOfDay(now);
  const ts = tasksFor(s, view);
  return COLUMNS.map((c) => {
    const all = ts
      .filter((t) => group(t) === c.key && (!c.today || (t.completed_at || 0) >= dayStart))
      .sort(SORTS[c.sort]);
    return { ...c, count: all.length, cards: all.slice(0, c.limit).map((t) => card(s, t, now)), more: Math.max(0, all.length - c.limit) };
  });
}

// The quick pills over a channel's views, with their counts.
export function quick(s, view = {}) {
  const ts = tasksFor(s, { ...view, quick: null });
  const n = (k) => ts.filter((t) => group(t) === k).length;
  return [
    { key: null, label: 'All', count: ts.filter((t) => group(t)).length },
    { key: 'attention', label: 'Needs attention', count: n('attention') },
    { key: 'claimed', label: 'Running', count: n('claimed') },
  ];
}

// The List (27.6): one row per task, grouped in the order a person acts.
export const LIST_GROUPS = [
  { key: 'attention', title: 'Needs attention', state: 'blocked' },
  { key: 'claimed', title: 'In progress', state: 'claimed' },
  { key: 'waiting', title: 'Waiting', state: 'ready' },
  { key: 'completed', title: 'Done', state: 'completed' },
];

const text = (f) => (a, b) => String(f(a) ?? '').localeCompare(String(f(b) ?? '')) || a.created_position - b.created_position;
export const LIST_FIELDS = [
  { key: 'id', label: 'ID' },
  { key: 'title', label: 'Title', dir: 'ascending', sort: text((t) => t.title) },
  { key: 'feature', label: 'Feature', dir: 'ascending', sort: text((t) => t.feature) },
  { key: 'worker', label: 'Worker', dir: 'ascending', sort: text((t) => t.worker) },
  { key: 'updated', label: 'Updated', dir: 'descending', sort: by((t) => -t.updated_at), default: true },
];

// The groups with their rows. `view.sort` is a LIST_FIELDS key; unknown
// keys fall back to the default.
export function list(s, view = {}) {
  const now = view.now ?? Date.now();
  const field = LIST_FIELDS.find((f) => f.sort && f.key === view.sort) || LIST_FIELDS.find((f) => f.default);
  const ts = tasksFor(s, view);
  return LIST_GROUPS.map((g) => {
    const rows = ts.filter((t) => group(t) === g.key)
      .map((t) => ({ ...card(s, t, now), updated_at: t.updated_at, created_position: t.created_position }))
      .sort(field.sort);
    return { ...g, count: rows.length, rows };
  }).filter((g) => g.count);
}

// The Timeline (27.6): one row per task, grouped by feature, a bar for
// each time a worker held it. SPANS are the zoom levels; `step` is the gap
// between time marks.
export const SPANS = [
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
  const groups = new Map();
  let later = 0;
  for (const t of tasksFor(s, view)) {
    if (!group(t)) continue;
    const bars = [];
    for (const r of t.runs) {
      const stop = r.end ?? now;
      const waitStop = r.outcome === 'blocked' ? r.wait_end ?? now : stop;
      if (waitStop < start || r.start > end) continue;
      const left = at(r.start);
      bars.push({
        profile: r.profile, outcome: r.outcome, ...OUTCOMES[r.outcome],
        start: r.start, end: r.end, wait_end: r.outcome === 'blocked' ? r.wait_end : null,
        left, width: Math.max(0.4, at(waitStop) - left),
        // The share of the bar that was work; the rest waited on a person.
        work: r.outcome === 'blocked' ? (at(stop) - left) / Math.max(0.0001, at(waitStop) - left) : 1,
      });
    }
    if (!bars.length) {
      if (!t.runs.length && (t.state === 'ready' || t.state === 'waiting')) later++;
      continue;
    }
    const name = t.labels?.feature || null;
    if (!groups.has(name)) groups.set(name, { name: name || 'Other tasks', other: !name, rows: [], done: 0, total: 0 });
    const g = groups.get(name);
    g.rows.push({ id: t.id, short: short(t.id), title: t.title || '(untitled)', state: t.state, cost: t.cost, bars, first: bars[0].start });
  }
  for (const [name, g] of groups) {
    g.rows.sort((a, b) => a.first - b.first);
    const all = tasksFor(s, view).filter((t) => (t.labels?.feature || null) === name && group(t));
    g.total = all.length;
    g.done = all.filter((t) => t.state === 'completed').length;
  }
  const marks = [];
  const zone = new Date(start).getTimezoneOffset() * 60_000;
  for (let m = Math.ceil((start - zone) / span.step) * span.step + zone; m <= end; m += span.step) {
    marks.push({ at: m, left: at(m) });
  }
  return {
    span: span.key, start, end, now: at(now), marks, later,
    groups: [...groups.values()].sort((a, b) => a.other - b.other || a.name.localeCompare(b.name)),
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

const firstLine = (x) => String(x || '').split('\n')[0].trim();
const clock = (ms) => new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });

// The one hint line under a card's title (27.6): what a person most needs
// to know about the task in its state.
export function hint(s, t, now = Date.now()) {
  const open = t.depends_on.map((d) => head(s, d)).filter((d) => d && d.state !== 'completed');
  if (t.state === 'blocked') return { text: `Asks: ${firstLine(t.question) || 'a question'}`, hot: true };
  if (t.state === 'failed') return { text: `Failed: ${firstLine(t.reason) || 'no reason given'}`, hot: true };
  if (t.state === 'completed') return { text: firstLine(t.result) || `Done ${clock(t.completed_at || t.updated_at)}`, hot: false };
  if (t.state === 'claimed') {
    const note = t.notes.at(-1);
    if (note && t.claim && note.at >= t.claim.claimed_at) return { text: firstLine(note.text), hot: false };
    const mins = Math.max(0, Math.round((now - (t.claim?.claimed_at || now)) / 60_000));
    return { text: mins < 1 ? 'Picked up just now' : `Picked up ${mins < 60 ? `${mins}m` : `${Math.round(mins / 60)}h`} ago`, hot: false };
  }
  if (open.length) {
    const stuck = open.some((d) => d.state === 'failed' || d.state === 'canceled');
    return { text: `${stuck ? 'Stuck after' : 'After'} ${open.map((d) => d.title || short(d.id)).join(', ')}`, hot: false };
  }
  return { text: 'Ready for the next worker', hot: false };
}

// What one card, list row or bar says.
export function card(s, t, now = Date.now()) {
  const w = t.claim?.profile || (t.state === 'completed' ? t.completed_by : null) ||
    (t.state === 'blocked' ? t.asked_by : null) || (t.state === 'failed' ? t.runs.at(-1)?.profile : null);
  return {
    id: t.id,
    short: short(t.id),
    title: t.title || '(untitled)',
    state: t.state,
    channel: t.channel,
    feature: t.labels?.feature || null,
    worker: w || null,
    hint: hint(s, t, now),
  };
}

// The channels with tasks, inside the chosen project when there is one.
export function channels(s, project = null) {
  const set = new Set();
  for (const t of s.tasks.values()) {
    if (t.created_position && (!project || projectOf(s, t.channel) === project)) set.add(t.channel);
  }
  return [...set].sort();
}
