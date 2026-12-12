// The Workers page (HANDOFF 27.8): every worker on the machine, or one
// project's with `?project=`. Pure functions of the fold, so Node can test
// what the page says.

import { short } from './state.js';
import { projectOf, startOfDay } from './columns.js';
import { busy, SLOT } from './overview.js';

const TIER = /^needs\.tier-(\d+)$/;

// The tier a task asks for: its highest `needs.tier-N` label, or 1.
export function tierOf(t) {
  let n = 1;
  for (const k of Object.keys(t.labels || {})) {
    const m = TIER.exec(k);
    if (m) n = Math.max(n, Number(m[1]));
  }
  return n;
}

// The pools of the teams that are up, in scope: { project, team, name, model, tier, workers, paused }.
export function pools(s, project = null) {
  const out = [];
  for (const f of s.fleets.values()) {
    if (!f.up || (project && f.project !== project)) continue;
    for (const p of f.pools) out.push({ project: f.project, team: f.team, ...p });
  }
  return out;
}

// One suggestion, when there is one (27.8), with the command that fixes
// it. The page shows the command to copy; it never runs it (27.12).
export function suggestion(s, tasks, project = null) {
  const ps = pools(s, project).filter((p) => !p.paused);
  const ready = tasks.filter((t) => t.state === 'ready');
  // A waiting task asks for a tier no running pool has.
  const top = ps.reduce((n, p) => Math.max(n, p.tier || 0), 0);
  const gap = ready.filter((t) => tierOf(t) > top).sort((a, b) => tierOf(b) - tierOf(a))[0];
  if (gap && ps.length) {
    return {
      kind: 'tier', text: `${short(gap.id)} needs a tier ${tierOf(gap)} worker; the best running is tier ${top || '?'}`,
      task: gap.id, command: `cork team scale <pool> 1  # a pool whose model is tier ${tierOf(gap)} or more`,
    };
  }
  // Every worker of a pool is busy with tasks waiting that only it can
  // take, while another pool sits idle. A worker waiting on a person is not idle.
  const held = new Set(tasks.filter((t) => (t.state === 'claimed' && t.claim) || t.state === 'blocked')
    .map((t) => t.claim?.profile || t.asked_by));
  const idle = ps.find((p) => p.workers.length && p.workers.every((w) => !held.has(w)));
  const full = idle && ps.find((p) => p !== idle && p.workers.length && p.workers.every((w) => held.has(w))
    && ready.some((t) => tierOf(t) <= (p.tier || 1) && tierOf(t) > (idle.tier || 1)));
  if (full && idle) {
    return {
      kind: 'balance', text: `${full.model || full.name} is maxed out with tasks waiting; ${idle.model || idle.name} is idle`,
      command: `cork team scale ${full.name} ${full.workers.length + 1}${full.project ? `  # in ${full.project}` : ''}`,
    };
  }
  return null;
}

// Each worker's row: status, what it is on, its 24h strip, done and cost today.
function rows(s, tasks, now, project, start) {
  const day = startOfDay(now);
  const names = new Set();
  for (const p of pools(s, project)) for (const w of p.workers) names.add(w);
  for (const t of tasks) for (const r of t.runs) if (r.profile && (r.end ?? now) >= start) names.add(r.profile);
  const up = new Set(pools(s, project).flatMap((p) => p.workers));
  return [...names].map((name) => {
    const w = s.workers.get(name) || { profile: name, costs: [] };
    const on = tasks.find((t) => t.state === 'claimed' && t.claim?.profile === name);
    const hold = !on && tasks.find((t) => t.state === 'blocked' && t.asked_by === name);
    const strip = new Array(12).fill(0);
    for (const t of tasks) {
      for (const r of t.runs) {
        if (r.profile !== name) continue;
        const end = r.end ?? now;
        for (let i = 0; i < 12; i++) {
          const a = Math.max(start + i * SLOT, r.start);
          const b = Math.min(start + (i + 1) * SLOT, end, now);
          if (b > a) strip[i] += b - a;
        }
      }
    }
    const squares = strip.map((ms, i) => {
      const from = start + i * SLOT;
      if (from > now) return null;
      const share = Math.min(1, ms / Math.max(1, Math.min(SLOT, now - from)));
      return { from, share, level: share === 0 ? 0 : Math.max(1, Math.ceil(share * 4)) };
    });
    return {
      name,
      model: w.model || null,
      tier: w.tier || null,
      status: on ? 'working' : hold ? 'hold' : up.has(name) ? 'idle' : 'off',
      task: on || hold ? { id: (on || hold).id, title: (on || hold).title, state: (on || hold).state } : null,
      squares,
      done: tasks.filter((t) => t.completed_by === name && t.completed_at >= day).length,
      cost: (w.costs || []).filter((c) => c.at >= day).reduce((n, c) => n + c.cost, 0),
    };
  }).sort((a, b) => ORDER[a.status] - ORDER[b.status] || a.name.localeCompare(b.name));
}
const ORDER = { working: 0, hold: 1, idle: 2, off: 3 };
export const STATUS = { working: 'Working', hold: 'On hold', idle: 'Idle', off: 'Offline' };

// The page: header numbers, a strip per model over the last 24 hours,
// one suggestion, and the workers table.
export function workersPage(s, project = null, now = Date.now()) {
  const tasks = [...s.tasks.values()].filter((t) => t.created_position && (!project || projectOf(s, t.channel) === project));
  // 24 hours ending at the current 2h slot, so the last square is now.
  const start = Math.floor((now - startOfDay(now)) / SLOT) * SLOT + startOfDay(now) - 11 * SLOT;
  const b = busy(s, tasks, now, start);
  const tiers = new Map();
  for (const p of pools(s, project)) if (p.model && p.tier) tiers.set(p.model, p.tier);
  const list = rows(s, tasks, now, project, start);
  return {
    project,
    working: list.filter((r) => r.status === 'working').length,
    total: list.filter((r) => r.status !== 'off').length,
    share: b.share,
    models: b.rows.map((r) => ({ ...r, tier: tiers.get(r.model) || null })),
    suggestion: suggestion(s, tasks, project),
    rows: list,
  };
}
