// Find (HANDOFF 27.14): one search box over every task. Plain words match
// the title, id and brief; `key:value` filters narrow it. Pure functions,
// so Node can test what a query finds.

import { short } from './state.js';
import { card, projectOf, startOfDay, needsAttention } from './columns.js';

export const FILTERS = ['worker', 'feature', 'state', 'channel', 'tier', 'label'];

// Words a person types for a state, and the states they mean.
const STATES = {
  waiting: ['waiting', 'ready'], ready: ['ready'], running: ['claimed'], claimed: ['claimed'], progress: ['claimed'],
  blocked: ['blocked'], asking: ['blocked'], done: ['completed'], completed: ['completed'],
  failed: ['failed'], canceled: ['canceled'], cancelled: ['canceled'],
};

// The quick pills, each a test on a task.
export const QUICK = [
  { key: 'needs', label: 'Needs you', test: (t) => t.state === 'blocked' },
  { key: 'failed', label: 'Failed', test: (t) => t.state === 'failed' && !t.replaced_by },
  { key: 'running', label: 'Running', test: (t) => t.state === 'claimed' },
  { key: 'mine', label: 'Mine today', test: (t, ctx) => !!ctx.me && t.owner === ctx.me && t.created_at >= ctx.dayStart },
];

// "cart state:failed label:area=ui" -> { words: ['cart'], filters: { state: ['failed'], label: ['area=ui'] } }
export function parse(q) {
  const words = [];
  const filters = {};
  for (const tok of String(q || '').trim().split(/\s+/).filter(Boolean)) {
    const m = /^([a-z]+):(.+)$/i.exec(tok);
    const key = m && m[1].toLowerCase();
    if (key && FILTERS.includes(key)) (filters[key] ||= []).push(m[2].toLowerCase());
    else words.push(tok.toLowerCase());
  }
  return { words, filters };
}

const esc = (w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
// A word matches at the start of a word in the text: "car" finds "cart", not "scar".
const wordRe = (w) => new RegExp(`(^|[^\\p{L}\\p{N}])${esc(w)}`, 'iu');

function matches(s, t, f, ctx) {
  const c = card(s, t, ctx.now);
  const lower = (x) => String(x ?? '').toLowerCase();
  const any = (vals, test) => !vals || vals.some(test);
  return any(f.worker, (v) => lower(c.worker).includes(v) || t.runs.some((r) => lower(r.profile).includes(v)))
    && any(f.feature, (v) => lower(c.feature).includes(v))
    && any(f.state, (v) => (STATES[v] || [v]).includes(t.state))
    && any(f.channel, (v) => lower(t.channel).includes(v) || lower(projectOf(s, t.channel)) === v)
    // A worker's tier comes from its team's roster (24.10), once it names one.
    && any(f.tier, (v) => String(s.workers.get(c.worker)?.tier ?? '') === v)
    && any(f.label, (v) => {
      const [k, val] = v.split('=');
      return Object.entries(t.labels || {}).some(([lk, lv]) => lower(lk) === k && (val === undefined || lower(lv) === val));
    });
}

// Split a title into plain and highlighted parts for the words.
export function marks(text, words) {
  const s = String(text || '');
  if (!words.length) return [{ text: s, hit: false }];
  const re = new RegExp(`(?<![\\p{L}\\p{N}])(${words.map(esc).join('|')})`, 'giu');
  const out = [];
  let at = 0;
  for (const m of s.matchAll(re)) {
    if (m.index > at) out.push({ text: s.slice(at, m.index), hit: false });
    out.push({ text: m[0], hit: true });
    at = m.index + m[0].length;
  }
  if (at < s.length) out.push({ text: s.slice(at), hit: false });
  return out;
}

// The results: { results: [...], total }. Title matches come first, then
// what needs attention, then the newest.
export function search(s, view = {}, limit = 40) {
  const now = view.now ?? Date.now();
  const ctx = { now, me: view.me || null, dayStart: startOfDay(now) };
  const { words, filters } = parse(view.q);
  const pill = QUICK.find((x) => x.key === view.quick);
  const found = [];
  for (const t of s.tasks.values()) {
    if (!t.created_position) continue;
    if (pill && !pill.test(t, ctx)) continue;
    if (!matches(s, t, filters, ctx)) continue;
    let score = 0;
    if (words.length) {
      const id = t.id.toLowerCase();
      let ok = true;
      for (const w of words) {
        if (wordRe(w).test(t.title)) score += 2;
        else if (id.startsWith(w) || id.endsWith(w) || wordRe(w).test(t.brief || '')) score += 1;
        else { ok = false; break; }
      }
      if (!ok) continue;
    }
    found.push({ t, score });
  }
  found.sort((a, b) => b.score - a.score
    || Number(needsAttention(b.t)) - Number(needsAttention(a.t))
    || b.t.updated_at - a.t.updated_at);
  return {
    total: found.length,
    results: found.slice(0, limit).map(({ t }) => {
      const c = card(s, t, now);
      return { id: t.id, short: short(t.id), title: c.title, parts: marks(c.title, words), channel: t.channel, feature: c.feature, state: t.state, worker: c.worker };
    }),
  };
}

// The counts on the quick pills.
export function quickCounts(s, view = {}) {
  const now = view.now ?? Date.now();
  const ctx = { now, me: view.me || null, dayStart: startOfDay(now) };
  const ts = [...s.tasks.values()].filter((t) => t.created_position);
  return QUICK.map((q) => ({ key: q.key, label: q.label, count: ts.filter((t) => q.test(t, ctx)).length }));
}
