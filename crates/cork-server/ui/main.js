// Wires the page together (HANDOFF 20, 27): sign in, replay the log, follow
// the stream, and redraw from state and the address. With an operate
// session it also answers, notes, retries and cancels (27.10); nothing else.

import { empty, apply, short } from './state.js';
import { columns, list, quick, LIST_FIELDS, timeline, SPANS, card, startOfDay, projectOf } from './columns.js';
import { feed } from './feed.js';
import { parse, href, tree, needsYou, workersBusy, scope, crumbs } from './places.js';
import { overview } from './overview.js';
import { taskPage } from './task.js';
import { workersPage } from './workers.js';
import { search, quickCounts } from './find.js';
import { render, gate, bind } from './render.js';

const API = '/v1';
const store = (() => {
  try { return window.localStorage; } catch { return null; }
})();
const remembered = (k) => { try { return store?.getItem(k) || null; } catch { return null; } };
const remember = (k, v) => { try { v ? store?.setItem(k, v) : store?.removeItem(k); } catch { /* private mode */ } };

let s = empty();
let ui = {
  theme: remembered('cork.theme'), // null follows the OS (20.3)
  place: parse(location.hash), // where you are (27.3): the address is the only source
  view: remembered('cork.view') || 'feed', // a channel's view: 'feed' | 'board' | 'list' | 'timeline'
  oview: remembered('cork.oview') || 'overview', // an overview page's: 'overview' | 'feed'
  quick: null, // the header pill: null (all) | 'attention' | 'claimed'
  span: remembered('cork.span'), // a SPANS key; null is the default
  sort: remembered('cork.sort'), // a LIST_FIELDS key; null is the default
  showAll: false, // Features in flight: every feature, not the first six
  featureChannel: null, // Features in flight: one channel only
  draft: '', // the composer's text on a task page
  sending: false, // a write is on its way
  writeError: null, // why the last write failed, in words
  confirmCancel: false, // Cancel asks once more before it cancels
};
// The session's scope from the sign-in: 'operate' may write (27.10).
const tab = (() => {
  try { return window.sessionStorage; } catch { return null; }
})();
let scopeName = (() => { try { return tab?.getItem('cork.scope') || 'read'; } catch { return 'read'; } })();
let who = null;
let stats = null;
let live = false;
let liveText = 'connecting';
let skew = 0; // server clock minus ours, from the API's `now`

const now = () => Date.now() + skew;

class Gone extends Error {}

async function api(path, opts = {}) {
  const r = await fetch(API + path, { credentials: 'same-origin', ...opts });
  if (r.status === 401) throw new Gone('session');
  const body = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(body?.error?.message || `HTTP ${r.status}`);
  return body;
}

// Step 3 of 20.6: trade the one-time code in the fragment for a cookie.
async function signIn() {
  const m = /(?:^|[#&])code=([0-9a-f]+)/.exec(location.hash);
  if (!m) return;
  history.replaceState(null, '', location.pathname + '#/'); // the code is spent either way
  ui = { ...ui, place: parse('#/') };
  const r = await fetch(API + '/sessions/redeem', {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'content-type': 'application/json', 'x-cork-ui': '1' },
    body: JSON.stringify({ code: m[1] }),
  });
  if (!r.ok) throw new Gone('code');
  const out = await r.json().catch(() => ({}));
  scopeName = out.scope === 'operate' ? 'operate' : 'read';
  try { tab?.setItem('cork.scope', scopeName); } catch { /* private mode */ }
}

// A write from the page (27.10): the cookie, `X-Cork-UI` and an
// idempotency key, so a double click is one action.
let keys = 0;
async function write(path, body, key) {
  const r = await fetch(API + path, {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'content-type': 'application/json', 'x-cork-ui': '1', 'idempotency-key': key },
    body: JSON.stringify(body),
  });
  if (r.status === 401) throw new Gone('session');
  const out = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(out?.error?.message || `HTTP ${r.status}`);
  return out;
}

// Send the composer, or retry or cancel the task on the page. The stream
// brings the result back, so the page draws it like anything else.
async function act(kind) {
  const t = ui.place.place === 'task' ? s.tasks.get(ui.place.id) : null;
  if (!t || ui.sending || scopeName !== 'operate') return;
  const key = `page-${kind}-${t.id}-${Date.now().toString(36)}-${(keys++).toString(36)}`;
  const text = ui.draft.trim();
  const id = encodeURIComponent(t.id);
  let steps;
  if (kind === 'send') {
    if (!text) return;
    steps = [[`/threads/${id}/replies`, { text }]];
    if (t.state === 'blocked') steps.push([`/tasks/${id}/unblock`, { note: text }]);
  } else if (kind === 'retry') {
    steps = [[`/tasks/${id}/reopen`, {}]];
  } else if (kind === 'cancel') {
    steps = [[`/tasks/${id}/cancel`, { reason: 'Canceled from the board' }]];
  } else return;
  ui = { ...ui, sending: true, writeError: null, confirmCancel: false };
  draw();
  try {
    for (const [i, [path, body]] of steps.entries()) await write(path, body, `${key}-${i}`);
    ui = { ...ui, sending: false, draft: kind === 'send' ? '' : ui.draft };
  } catch (err) {
    if (err instanceof Gone) { signedOut('Session ended'); return; }
    ui = { ...ui, sending: false, writeError: String(err.message || err) };
  }
  draw();
}

// Replay the whole log in pages, then follow the stream from its head.
async function replay() {
  let after = 0;
  for (;;) {
    const page = await api(`/events?after=${after}&limit=1000`);
    skew = page.now - Date.now();
    for (const e of page.events) apply(s, e);
    if (!page.events.length || page.next_after <= after) break;
    after = page.next_after;
  }
}

let es = null;
let retry = 1000;
function follow() {
  es?.close();
  es = new EventSource(`${API}/events/stream?after=${s.head}`);
  es.onopen = () => { live = true; retry = 1000; draw(); };
  es.onmessage = (msg) => {
    const e = JSON.parse(msg.data);
    apply(s, e);
    if (e.type === 'TaskCompleted' || e.type === 'MessagePosted') refreshStats();
    draw();
  };
  es.onerror = () => {
    live = false;
    liveText = 'reconnecting';
    draw();
    if (es.readyState !== EventSource.CLOSED) return; // the browser retries with Last-Event-ID
    // Closed for good: find out why, then reopen from our own head (14.1).
    api('/whoami').then(
      () => setTimeout(follow, (retry = Math.min(retry * 2, 15000))),
      (err) => err instanceof Gone ? signedOut('Session ended') : setTimeout(follow, retry),
    );
  };
}

let statsTimer = null;
function refreshStats(delay = 2000) {
  if (statsTimer) return;
  statsTimer = setTimeout(async () => {
    statsTimer = null;
    try {
      stats = await api(`/stats?since=${startOfDay(now())}&by=channel`);
      draw();
    } catch { /* the board still works without cost numbers */ }
  }, delay);
}

function signedOut(title) {
  live = false;
  es?.close();
  gate(title, 'Run <code>cork inspect</code> to open the board again.');
}

// Today's cost in a scope, from /v1/stats by channel (20.7): everything,
// a project's channels, or one channel. null until the numbers arrive.
function cost(project, channel) {
  if (!stats) return null;
  if (!project && !channel) return stats.total.usage.cost_usd;
  return stats.groups
    .filter((g) => (channel ? g.key === channel : projectOf(s, g.key) === project))
    .reduce((n, g) => n + g.usage.cost_usd, 0);
}

// The header over a channel's views, or a project's or everything's Feed.
function channelHead(here, t) {
  const ts = [...s.tasks.values()].filter((x) => x.created_position &&
    (here.channel ? x.channel === here.channel : !here.project || projectOf(s, x.channel) === here.project));
  const day = startOfDay(t);
  const done = ts.filter((x) => x.state === 'completed' && x.completed_at >= day).length;
  const open = ts.filter((x) => ['waiting', 'ready', 'claimed', 'blocked'].includes(x.state)).length;
  const failed = ts.filter((x) => x.state === 'failed' && !x.replaced_by).length;
  const workers = new Set(ts.filter((x) => x.state === 'claimed' && x.claim).map((x) => x.claim.profile)).size;
  const name = here.channel ? (here.project ? here.channel.slice(here.project.length + 1) : here.channel) : here.project || 'All projects';
  const bits = [`${open} open`, workers ? `${workers} ${workers === 1 ? 'worker' : 'workers'} on it` : 'no worker on it', `${done} done today`];
  return { name, summary: bits.join(' · '), done, total: open + failed + done, cost: cost(here.project, here.channel) };
}

// What the Find modal shows (27.14).
let found = { results: [] };
function findModel(t) {
  const view = { q: ui.find.q, quick: ui.find.quick, me: who?.person, now: t };
  found = search(s, view);
  return { ...ui.find, ...found, sel: Math.min(ui.find.sel, Math.max(0, found.results.length - 1)), pills: quickCounts(s, view) };
}

// The view model: everything render() draws, derived from state and ui.
function model() {
  const t = now();
  const here = scope(s, ui.place);
  const p = ui.place.place;
  const overviewPlace = p === 'all' || p === 'project';
  const v = p === 'task' || p === 'workers' ? null : overviewPlace ? ui.oview : ui.view;
  const view = { now: t, dayStart: startOfDay(t), channel: here.channel, project: here.project, sort: ui.sort, span: ui.span, quick: ui.quick };
  const dark = ui.theme ? ui.theme === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;
  return {
    ui, now: t, dark, live, liveText,
    place: ui.place, scope: here, href, view: v, overviewPlace,
    cost: cost(here.project, here.channel),
    overview: v === 'overview' ? overview(s, here.project, t) : null,
    channelHead: v && v !== 'overview' ? channelHead(here, t) : null,
    quick: v && v !== 'overview' ? quick(s, view) : [],
    taskPage: p === 'task' ? taskPage(s, ui.place.id, t) : null,
    canWrite: scopeName === 'operate', me: who?.person || null,
    workersPage: p === 'workers' ? workersPage(s, ui.place.project || null, t) : null,
    find: ui.find ? findModel(t) : null,
    tree: tree(s), needsYou: needsYou(s), workersBusy: workersBusy(s), crumbs: crumbs(s, ui.place),
    board: who?.board,
    columns: v === 'board' ? columns(s, view) : [],
    list: v === 'list' ? list(s, view) : [],
    fields: LIST_FIELDS,
    timeline: v === 'timeline' ? timeline(s, view) : null,
    spans: SPANS,
    feed: v === 'feed' ? feed(s, view) : null,
    task: (id) => s.tasks.get(id),
    card: (x) => card(s, x, t),
    short,
  };
}

let queued = false;
function draw() {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => {
    queued = false;
    render(model());
  });
}

// What each action does to the ui state. Nothing else changes it.
function dispatch(a) {
  switch (a.type) {
    // Places change only through the address, so back and reload agree.
    case 'open': location.hash = href({ place: 'task', id: a.id }); return;
    case 'route': {
      const next = parse(location.hash);
      // A new place starts unfiltered; opening a task keeps the pills of its channel.
      const keep = next.place === 'task' || ui.place.place === 'task';
      ui = { ...ui, place: next, find: null, showAll: false, featureChannel: null, fullBrief: false,
        draft: next.place === 'task' && next.id === ui.place.id ? ui.draft : '', writeError: null, confirmCancel: false, quick: keep ? ui.quick : null };
      break;
    }
    case 'quick': ui = { ...ui, quick: a.page || null }; break;
    case 'find-open': ui = { ...ui, find: ui.find || { q: '', quick: null, sel: 0 } }; break;
    case 'find-close': ui = { ...ui, find: null }; break;
    case 'find-q': if (ui.find) ui = { ...ui, find: { ...ui.find, q: a.value || '', sel: 0 } }; break;
    case 'find-quick': if (ui.find) ui = { ...ui, find: { ...ui.find, quick: ui.find.quick === a.page ? null : a.page, sel: 0 } }; break;
    case 'find-move': {
      if (!ui.find) return;
      const n = found.results.length;
      ui = { ...ui, find: { ...ui.find, sel: n ? (ui.find.sel + Number(a.page) + n) % n : 0 } };
      break;
    }
    case 'find-go': {
      const r = found.results[Math.min(ui.find?.sel ?? 0, found.results.length - 1)];
      if (!r) return;
      ui = { ...ui, find: null };
      location.hash = href({ place: 'task', id: r.id });
      break;
    }
    case 'draft': ui = { ...ui, draft: a.value || '' }; return; // typing needs no redraw
    case 'option': ui = { ...ui, draft: a.page || '' }; break;
    case 'send': act('send'); return;
    case 'retry': act('retry'); return;
    case 'cancel':
      if (!ui.confirmCancel) { ui = { ...ui, confirmCancel: true }; break; }
      act('cancel');
      return;
    case 'brief': ui = { ...ui, fullBrief: !ui.fullBrief }; break;
    case 'show-all': ui = { ...ui, showAll: !ui.showAll }; break;
    case 'feature-channel': ui = { ...ui, featureChannel: a.value }; break;
    case 'view':
      if (a.page === 'overview' || (a.page === 'feed' && ['all', 'project'].includes(ui.place.place))) {
        ui = { ...ui, oview: a.page };
        remember('cork.oview', a.page === 'overview' ? null : a.page);
      } else {
        ui = { ...ui, view: a.page };
        remember('cork.view', a.page === 'feed' ? null : a.page);
      }
      break;
    case 'span': ui = { ...ui, span: a.page }; remember('cork.span', a.page); break;
    case 'sort': ui = { ...ui, sort: a.page }; remember('cork.sort', a.page); break;
    case 'theme': {
      const dark = ui.theme ? ui.theme === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;
      ui = { ...ui, theme: dark ? 'light' : 'dark' };
      remember('cork.theme', ui.theme);
      break;
    }
    default: return;
  }
  draw();
}

async function main() {
  bind(dispatch);
  addEventListener('hashchange', () => dispatch({ type: 'route' }));
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', draw);
  try {
    await signIn();
    who = await api('/whoami');
    await replay();
  } catch (err) {
    if (err instanceof Gone) {
      return err.message === 'code'
        ? signedOut('That sign-in link has been used or has expired')
        : signedOut('Not signed in');
    }
    gate('Could not load the board', String(err.message || err));
    return;
  }
  gate(null);
  draw();
  follow();
  refreshStats(0);
  // The overview's busy strips follow the clock too, slowly.
  setInterval(() => {
    if (document.visibilityState === 'visible' && (ui.place.place === 'all' || ui.place.place === 'project')) draw();
  }, 60000);
  // The Timeline slides with the clock; a few seconds is smooth enough.
  setInterval(() => {
    if (document.visibilityState === 'visible' && ui.view === 'timeline' && ui.place.place === 'channel') draw();
  }, 5000);
}

main();
