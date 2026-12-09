// The overview pattern (HANDOFF 27.5): one page for All projects and for a
// project, at two scopes. Everything is a pure function of the folded
// state, the scope and the clock, so Node can test it.

import { projectOf } from './columns.js';

export const DAY = 86_400_000;
const SLOT = 2 * 3_600_000; // one square of a busy strip

const OPEN = (t) => !['completed', 'failed', 'canceled'].includes(t.state);
const isTask = (t) => !!t.created_position;
// Failed counts as needing you until someone retries it (27.2).
const needsYou = (t) => t.state === 'blocked' || (t.state === 'failed' && !t.replaced_by);

// Which tasks a scope covers: everything, or one project's channels.
export function inScope(s, project) {
  return [...s.tasks.values()].filter((t) => isTask(t) && (!project || projectOf(s, t.channel) === project));
}

// A square's shade, one word per state: what the CSS colours.
export function shade(t) {
  if (needsYou(t)) return 'need';
  if (t.state === 'completed') return 'done';
  if (t.state === 'claimed') return 'run';
  return 'wait'; // waiting, ready, canceled, and a failed task already retried
}

// The local midnight of a time, and of the days around it.
export function midnight(ms) {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}
const dayKey = (ms) => {
  const d = new Date(ms);
  return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
};

// Tasks finished per day over whole weeks, oldest first, ending with the
// week that holds today. Each day has a count and a level 0..4 for its
// shade; days after today are null. Plus today, this week and this year.
export function activity(tasks, now, weeks) {
  const counts = new Map();
  for (const t of tasks) {
    if (t.state === 'completed' && t.completed_at) {
      const k = dayKey(t.completed_at);
      counts.set(k, (counts.get(k) || 0) + 1);
    }
  }
  const today = midnight(now);
  const weekday = new Date(today).getDay(); // 0 Sunday: a column is Sunday..Saturday
  const first = new Date(today);
  first.setDate(first.getDate() - weekday - (weeks - 1) * 7);
  const days = [];
  let max = 0;
  for (let i = 0; i < weeks * 7; i++) {
    const d = new Date(first);
    d.setDate(first.getDate() + i);
    const at = d.getTime();
    if (at > today) { days.push(null); continue; }
    const n = counts.get(dayKey(at)) || 0;
    max = Math.max(max, n);
    days.push({ at, n });
  }
  for (const d of days) if (d) d.level = d.n === 0 ? 0 : Math.max(1, Math.ceil((4 * d.n) / max));
  const weekStart = today - weekday * DAY;
  const sum = (from) => days.reduce((n, d) => n + (d && d.at >= from ? d.n : 0), 0);
  const months = [];
  for (let w = 0; w < weeks; w++) {
    const d = days[w * 7];
    const m = new Date(d ? d.at : first.getTime() + w * 7 * DAY);
    if (w === 0 || m.getDate() <= 7) months.push({ week: w, label: m.toLocaleString('en', { month: 'short' }) });
  }
  // A month that starts in the first weeks pushes out the first label.
  if (months.length > 1 && months[1].week < 3) months.shift();
  const jan1 = new Date(new Date(today).getFullYear(), 0, 1).getTime();
  return { weeks, days, months, today: sum(today), week: sum(weekStart), year: sum(jan1) };
}

// A feature is the tasks in one channel with the same `feature=` label.
// Tasks with none are their channel's "Other tasks" (27.5).
export function features(tasks, now) {
  const groups = new Map();
  for (const t of tasks) {
    const name = t.labels?.feature || null;
    const key = `${t.channel}\n${name ?? ''}`;
    if (!groups.has(key)) groups.set(key, { key, name: name || 'Other tasks', channel: t.channel, other: !name, tasks: [] });
    groups.get(key).tasks.push(t);
  }
  const out = [];
  for (const g of groups.values()) {
    g.tasks.sort((a, b) => a.created_position - b.created_position);
    const open = g.tasks.filter(OPEN);
    const lastDone = Math.max(0, ...g.tasks.map((t) => t.completed_at || 0));
    const need = g.tasks.filter(needsYou);
    // A finished feature stays a day after its last task finished.
    if (!open.length && !need.length && now - lastDone > DAY) continue;
    const asks = need.filter((t) => t.state === 'blocked').length;
    const failed = need.length - asks;
    const running = g.tasks.filter((t) => t.state === 'claimed').length;
    const done = g.tasks.filter((t) => t.state === 'completed').length;
    const rank = need.length ? 0 : running ? 1 : open.length ? 2 : 3;
    const status = asks ? (asks === 1 ? 'Waiting on your answer' : `${asks} questions for you`)
      : failed ? `${failed} failed`
      : running ? `${running} running`
      : open.length ? 'Queued'
      : 'Done';
    out.push({
      key: g.key, name: g.name, channel: g.channel, other: g.other,
      squares: g.tasks.map((t) => ({ id: t.id, title: t.title, shade: shade(t), state: t.state })),
      done, total: g.tasks.length, status, hot: rank === 0, rank,
      updated: Math.max(...g.tasks.map((t) => t.updated_at || 0)),
    });
  }
  return out.sort((a, b) => a.rank - b.rank || b.updated - a.updated || a.name.localeCompare(b.name));
}

// Things a person needs to do, oldest first: answer a question, or look
// at a failed task (27.5). Each opens the task.
export function forYou(tasks) {
  const out = [];
  for (const t of tasks) {
    if (t.state === 'blocked') {
      out.push({ id: t.id, title: t.title, kind: 'answer', action: 'Answer', at: t.asked_at || t.updated_at, line: `${t.asked_by || 'A worker'}: ${t.question || 'asked a question'}` });
    } else if (t.state === 'failed' && !t.replaced_by) {
      out.push({ id: t.id, title: t.title, kind: 'failed', action: 'Retry', at: t.updated_at, line: t.reason || 'Failed' });
    }
  }
  return out.sort((a, b) => a.at - b.at);
}

// How busy each model's workers were today: one square per 2 hours from
// local midnight, shaded by the share of worker time spent on a task
// (27.8). Squares after now are null. The workers of a model are the ones
// the running teams list, else the ones seen with that model today.
export function busy(s, tasks, now) {
  const start = midnight(now);
  const slots = 12;
  const models = new Map();
  const model = (profile) => s.workers.get(profile)?.model || 'other';
  const get = (m) => {
    if (!models.has(m)) models.set(m, { model: m, workers: new Set(), busy: new Array(slots).fill(0), tasks: new Array(slots).fill(0) });
    return models.get(m);
  };
  for (const f of s.fleets.values()) {
    if (!f.up) continue;
    for (const p of f.pools) for (const w of p.workers) get(p.model || model(w)).workers.add(w);
  }
  for (const t of tasks) {
    for (const r of t.runs) {
      const end = r.end ?? now;
      if (end <= start || !r.profile) continue;
      const m = get(model(r.profile));
      m.workers.add(r.profile);
      for (let i = 0; i < slots; i++) {
        const a = Math.max(start + i * SLOT, r.start);
        const b = Math.min(start + (i + 1) * SLOT, end, now);
        if (b > a) { m.busy[i] += b - a; m.tasks[i]++; }
      }
    }
  }
  let used = 0;
  let avail = 0;
  const rows = [...models.values()].map((m) => {
    const n = Math.max(1, m.workers.size);
    const squares = m.busy.map((ms, i) => {
      const from = start + i * SLOT;
      if (from > now) return null;
      const len = Math.min(SLOT, now - from);
      const share = len > 0 ? Math.min(1, ms / (len * n)) : 0;
      return { from, share, level: share === 0 ? 0 : Math.max(1, Math.ceil(share * 4)), tasks: m.tasks[i] };
    });
    const mUsed = m.busy.reduce((a, b) => a + b, 0);
    const mAvail = (now - start) * n;
    used += mUsed;
    avail += mAvail;
    return { model: m.model, workers: m.workers.size, squares, share: mAvail ? mUsed / mAvail : 0 };
  }).sort((a, b) => b.workers - a.workers || a.model.localeCompare(b.model));
  return { rows, share: avail ? used / avail : 0 };
}

// Each channel of a project, for the slim channel cards (27.5): its open
// tasks and today's finished ones as squares, and one status line.
export function channelCards(s, tasks, now) {
  const today = midnight(now);
  const by = new Map();
  for (const t of tasks) {
    if (!by.has(t.channel)) by.set(t.channel, []);
    by.get(t.channel).push(t);
  }
  return [...by.entries()].map(([channel, ts]) => {
    const show = ts.filter((t) => OPEN(t) || needsYou(t) || (t.completed_at && t.completed_at >= today))
      .sort((a, b) => a.created_position - b.created_position);
    const need = ts.filter(needsYou).length;
    const running = ts.filter((t) => t.state === 'claimed').length;
    const open = ts.filter(OPEN).length;
    const status = need ? `${need} need${need === 1 ? 's' : ''} you` : running ? `${running} running` : open ? 'Queued' : 'All done';
    const project = projectOf(s, channel);
    return {
      channel, name: project ? channel.slice(project.length + 1) : channel,
      squares: show.map((t) => ({ id: t.id, title: t.title, shade: shade(t), state: t.state })),
      done: show.filter((t) => t.state === 'completed').length, total: show.length, status, hot: need > 0,
    };
  }).sort((a, b) => a.name.localeCompare(b.name));
}

// The whole page for one scope: All projects (project null) or a project.
export function overview(s, project, now) {
  const tasks = inScope(s, project);
  const today = midnight(now);
  const feats = features(tasks, now);
  // "12 of 28 done": today's work, which is what is open plus what
  // finished today.
  const doneToday = tasks.filter((t) => t.state === 'completed' && t.completed_at >= today).length;
  const work = tasks.filter((t) => OPEN(t) || needsYou(t)).length + doneToday;
  const projects = new Set(tasks.map((t) => projectOf(s, t.channel)).filter(Boolean));
  const channels = new Set(tasks.map((t) => t.channel));
  const bits = [];
  if (!project) bits.push(`${projects.size} ${projects.size === 1 ? 'project' : 'projects'}`);
  bits.push(`${channels.size} ${channels.size === 1 ? 'channel' : 'channels'}`);
  const flying = feats.filter((f) => f.rank < 3).length;
  bits.push(`${flying} ${flying === 1 ? 'feature' : 'features'} in flight`);
  return {
    project,
    summary: bits.join(' · '),
    progress: { done: doneToday, total: work },
    activity: activity(tasks, now, 52),
    channels: project ? channelCards(s, tasks, now) : [],
    features: feats,
    forYou: forYou(tasks),
    workers: busy(s, tasks, now),
  };
}
