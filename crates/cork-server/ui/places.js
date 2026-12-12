// Where you are on the board (HANDOFF 27.3): one address per place, read
// from and written to the URL fragment, and the sidebar's tree of projects
// and channels. Pure functions of the fragment and the folded state, so
// Node can test them.

import { projectOf } from './columns.js';

const OPEN = (t) => !['completed', 'failed', 'canceled'].includes(t.state);
const NEEDS = (t) => t.state === 'blocked' || t.state === 'failed';

// '#/p/shop' -> { place: 'project', project: 'shop' }. Anything unknown is
// All projects, so an old or mistyped link still opens the board.
export function parse(hash) {
  const raw = String(hash || '').replace(/^#/, '');
  const [path, query = ''] = raw.split('?');
  const parts = path.split('/').filter(Boolean).map((p) => {
    try { return decodeURIComponent(p); } catch { return p; }
  });
  const [kind, ...rest] = parts;
  if (kind === 'p' && rest.length === 1) return { place: 'project', project: rest[0] };
  if (kind === 'c' && rest.length >= 2) return { place: 'channel', project: rest[0], channel: rest.join('/') };
  if (kind === 't' && rest.length === 1) return { place: 'task', id: rest[0] };
  if (kind === 'workers' && rest.length === 0) {
    const project = new URLSearchParams(query).get('project');
    return project ? { place: 'workers', project } : { place: 'workers' };
  }
  return { place: 'all' };
}

// The fragment for a place: the inverse of parse().
export function href(p) {
  const enc = (s) => String(s).split('/').map(encodeURIComponent).join('/');
  switch (p.place) {
    case 'project': return `#/p/${enc(p.project)}`;
    case 'channel': return `#/c/${enc(p.channel)}`;
    case 'task': return `#/t/${enc(p.id)}`;
    case 'workers': return p.project ? `#/workers?project=${encodeURIComponent(p.project)}` : '#/workers';
    default: return '#/';
  }
}

// A channel's place: under its project when it has one.
export function channelPlace(s, channel) {
  return { place: 'channel', project: projectOf(s, channel), channel };
}

// The sidebar (27.3): each project with its channels, each channel with its
// open tasks and whether one needs a person. Channels in no project are
// listed last under `null`.
export function tree(s) {
  const projects = new Map();
  const get = (name) => {
    if (!projects.has(name)) projects.set(name, { name, needs: 0, open: 0, channels: new Map() });
    return projects.get(name);
  };
  for (const f of s.fleets.values()) if (f.project) get(f.project);
  for (const t of s.tasks.values()) {
    if (!t.created_position) continue;
    const p = get(projectOf(s, t.channel));
    if (!p.channels.has(t.channel)) {
      const name = p.name ? t.channel.slice(p.name.length + 1) : t.channel;
      p.channels.set(t.channel, { channel: t.channel, name, open: 0, needs: 0 });
    }
    const c = p.channels.get(t.channel);
    if (OPEN(t)) { c.open++; p.open++; }
    if (NEEDS(t) && !t.replaced_by) { c.needs++; p.needs++; }
  }
  const byName = (a, b) => a.name.localeCompare(b.name);
  return [...projects.values()]
    .filter((p) => p.name || p.channels.size)
    .sort((a, b) => (a.name === null) - (b.name === null) || byName(a, b))
    .map((p) => ({ ...p, channels: [...p.channels.values()].sort(byName) }));
}

// The red count next to All projects: questions waiting and failed tasks
// nobody has retried yet.
export function needsYou(s) {
  let n = 0;
  for (const t of s.tasks.values()) if (t.created_position && NEEDS(t) && !t.replaced_by) n++;
  return n;
}

// "3 of 8": workers holding a task, out of the workers the running teams
// list. The machine cap is not on the board yet, so the total is the
// workers that are up.
export function workersBusy(s) {
  const busy = new Set();
  for (const t of s.tasks.values()) if (t.state === 'claimed' && t.claim) busy.add(t.claim.profile);
  let total = 0;
  for (const f of s.fleets.values()) if (f.up) total += f.pools.reduce((n, p) => n + p.workers.length, 0);
  return { busy: busy.size, total: Math.max(total, busy.size) };
}

// What the page shows for a place, in the old board's terms, until each
// place has its own page (27.13): a project or channel scopes the views,
// and a task opens over its channel.
export function scope(s, p) {
  if (p.place === 'project' || p.place === 'workers') return { project: p.project || null, channel: null };
  if (p.place === 'channel') return { project: p.project, channel: p.channel };
  if (p.place === 'task') {
    const t = s.tasks.get(p.id);
    return t ? { project: projectOf(s, t.channel), channel: t.channel } : { project: null, channel: null };
  }
  return { project: null, channel: null };
}

// The breadcrumb: each step up the tree, with where it goes.
export function crumbs(s, p) {
  const out = [{ label: 'All projects', to: { place: 'all' } }];
  const { project, channel } = scope(s, p);
  if (p.place === 'workers') return [...out, { label: 'Workers', to: p }];
  if (project) out.push({ label: project, to: { place: 'project', project } });
  if (channel) out.push({ label: project ? channel.slice(project.length + 1) : channel, to: { place: 'channel', project, channel } });
  if (p.place === 'task') out.push({ label: s.tasks.get(p.id)?.title || p.id, to: p });
  return out;
}
