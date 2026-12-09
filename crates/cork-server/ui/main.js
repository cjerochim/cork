// Wires the page together (HANDOFF 20, 27): sign in, replay the log, follow
// the stream, and redraw from state and the address. The page only reads.

import { empty, apply, short } from './state.js';
import { columns, list, LIST_FIELDS, timeline, SPANS, card, colour, sentence, startOfDay, reverse } from './columns.js';
import { parse, href, tree, needsYou, workersBusy, scope, crumbs } from './places.js';
import { overview } from './overview.js';
import { render, gate, bind, highlight, tick } from './render.js';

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
  view: remembered('cork.view') || 'board', // 'board' | 'list' | 'timeline'
  span: remembered('cork.span'), // a SPANS key; null is the default
  sort: remembered('cork.sort'), // a LIST_FIELDS key; null is the default
  showAll: false, // Features in flight: every feature, not the first six
  featureChannel: null, // Features in flight: one channel only
};
let who = null;
let stats = null;
let live = false;
let liveText = 'connecting';
let skew = 0; // server clock minus ours, from the API's `now`
let hover = null;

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
      stats = await api(`/stats?since=${startOfDay(now())}&by=pool`);
      draw();
    } catch { /* the board still works without cost numbers */ }
  }, delay);
}

function signedOut(title) {
  live = false;
  es?.close();
  gate(title, 'Run <code>cork inspect</code> to open the board again.');
}

// The view model: everything render() draws, derived from state and ui.
function model() {
  const t = now();
  const here = scope(s, ui.place);
  const view = { now: t, dayStart: startOfDay(t), channel: here.channel, project: here.project, sort: ui.sort, span: ui.span };
  const rev = reverse(s);
  const busy = new Set();
  for (const x of s.tasks.values()) if (x.state === 'claimed' && x.claim) busy.add(x.claim.profile);
  const dark = ui.theme ? ui.theme === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;
  // Until a task and Workers have their own pages (27.13), they open as the panel.
  const panel = ui.place.place === 'task' ? { kind: 'task', id: ui.place.id }
    : ui.place.place === 'workers' ? { kind: 'workers' } : null;
  return {
    ui: { ...ui, panel }, now: t, dark, live, liveText, stats, hover,
    place: ui.place, scope: here, href,
    overview: ui.place.place === 'all' || ui.place.place === 'project' ? overview(s, here.project, t) : null,
    tree: tree(s), needsYou: needsYou(s), workersBusy: workersBusy(s), crumbs: crumbs(s, ui.place),
    board: who?.board, head: s.head,
    columns: ui.view === 'board' ? columns(s, view) : [],
    list: ui.view === 'list' ? list(s, view) : [],
    fields: LIST_FIELDS,
    timeline: ui.view === 'timeline' ? timeline(s, view) : null,
    spans: SPANS,
    workers: s.workers,
    busy,
    // A task's root message arrives just before its TaskCreated: show one line, not two.
    recent: s.recent
      .filter((e) => !(e.type === 'MessagePosted' && e.data?.id === e.data?.thread_id && s.tasks.get(e.data.id)?.created_position))
      .map((e) => ({ ...e, words: sentence(s, e) })),
    task: (id) => s.tasks.get(id),
    card: (x) => card(s, x, t, rev),
    short,
    colour,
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
    case 'close': {
      if (ui.place.place !== 'task' && ui.place.place !== 'workers') return;
      const { project, channel } = scope(s, ui.place);
      location.hash = href(channel ? { place: 'channel', project, channel } : { place: 'all' });
      return;
    }
    case 'route': ui = { ...ui, place: parse(location.hash), showAll: false, featureChannel: null }; break;
    case 'show-all': ui = { ...ui, showAll: !ui.showAll }; break;
    case 'feature-channel': ui = { ...ui, featureChannel: a.value }; break;
    case 'view': ui = { ...ui, view: a.page }; remember('cork.view', a.page === 'board' ? null : a.page); break;
    case 'span': ui = { ...ui, span: a.page }; remember('cork.span', a.page); break;
    case 'sort': ui = { ...ui, sort: a.page }; remember('cork.sort', a.page); break;
    case 'theme': {
      const dark = ui.theme ? ui.theme === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;
      ui = { ...ui, theme: dark ? 'light' : 'dark' };
      remember('cork.theme', ui.theme);
      break;
    }
    case 'hover': {
      const t = a.id && s.tasks.get(a.id);
      if (!t) { hover = null; highlight(null, []); return; }
      const c = card(s, t, now());
      hover = { self: a.id, links: [...c.waits_for, ...c.waited_by] };
      highlight(hover.self, hover.links);
      return; // hover never redraws the board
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
  // Lease bars move once a second, only while the tab shows.
  setInterval(() => {
    if (document.visibilityState === 'visible') tick(now());
  }, 1000);
  // The overview's busy strips follow the clock too, slowly.
  setInterval(() => {
    if (document.visibilityState === 'visible' && (ui.place.place === 'all' || ui.place.place === 'project')) draw();
  }, 60000);
  // The Timeline slides with the clock; a few seconds is smooth enough.
  setInterval(() => {
    if (document.visibilityState === 'visible' && ui.view === 'timeline') draw();
  }, 5000);
}

main();
