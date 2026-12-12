// The only module that touches the DOM (HANDOFF 20.2). It turns a view
// model into HTML and reports clicks back as plain actions. The page's CSP
// allows no inline styles, so sizes are set through CSSOM and colours by
// class.

const $ = (id) => document.getElementById(id);

const ESC = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
export const h = (v) => String(v ?? '').replace(/[&<>"']/g, (c) => ESC[c]);

const ICONS = {
  waiting: '<circle cx="7" cy="7" r="5.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-dasharray="2.2 2"/>',
  ready: '<circle cx="7" cy="7" r="5.5" fill="none" stroke="currentColor" stroke-width="1.5"/>',
  claimed: '<circle cx="7" cy="7" r="5.5" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M7 3.2A3.8 3.8 0 0 1 7 10.8Z" fill="currentColor"/>',
  blocked: '<circle cx="7" cy="7" r="6.2" fill="currentColor"/><path d="M7 3.8v3.6" stroke="#fff" stroke-width="1.6" stroke-linecap="round"/><circle cx="7" cy="9.9" r=".95" fill="#fff"/>',
  completed: '<circle cx="7" cy="7" r="6.2" fill="currentColor"/><path d="M4.4 7.2l1.8 1.8 3.5-3.7" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>',
  failed: '<circle cx="7" cy="7" r="6.2" fill="currentColor"/><path d="M4.8 4.8l4.4 4.4M9.2 4.8l-4.4 4.4" stroke="#fff" stroke-width="1.5" stroke-linecap="round"/>',
  canceled: '<circle cx="7" cy="7" r="6.2" fill="currentColor"/><path d="M4.6 7h4.8" stroke="#fff" stroke-width="1.5" stroke-linecap="round"/>',
};
export const icon = (state) =>
  `<svg class="ic ic-${state}" width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">${ICONS[state] || ICONS.ready}</svg>`;

const NAV_ICONS = {
  board: '<rect x="1.5" y="2" width="3.2" height="10" rx="1"/><rect x="5.9" y="2" width="3.2" height="7" rx="1"/><rect x="10.3" y="2" width="2.2" height="5" rx="1"/>',
  events: '<path d="M1.5 7h2.5l1.5-4 3 8 1.5-4h2.5"/>',
  workers: '<circle cx="7" cy="5" r="2.5"/><path d="M2.5 12.5a4.5 4.5 0 0 1 9 0"/>',
  cost: '<circle cx="7" cy="7" r="5.5"/><path d="M8.8 5.2c-.4-.6-1-.9-1.8-.9-1 0-1.8.5-1.8 1.3 0 1.8 3.8.9 3.8 2.7 0 .8-.8 1.4-2 1.4-.8 0-1.5-.3-1.9-.9M7 3.3v.9M7 9.8v.9"/>',
  moon: '<path d="M11.5 8.6A5 5 0 1 1 5.4 2.5a4 4 0 0 0 6.1 6.1z"/>',
  sun: '<circle cx="7" cy="7" r="2.6"/><path d="M7 1v1.6M7 11.4V13M1 7h1.6M11.4 7H13M2.8 2.8l1.1 1.1M10.1 10.1l1.1 1.1M2.8 11.2l1.1-1.1M10.1 3.9l1.1-1.1"/>',
  dep: '<path d="M3 2v4.5a2 2 0 0 0 2 2h4M7 6.5l2 2-2 2"/>',
  x: '<path d="M3.5 3.5l7 7M10.5 3.5l-7 7"/>',
  copy: '<rect x="4.5" y="4.5" width="7" height="7" rx="1.5"/><path d="M9.5 4.5V3.5a1 1 0 0 0-1-1h-5a1 1 0 0 0-1 1v5a1 1 0 0 0 1 1h1"/>',
  check: '<path d="M3 7.4l2.6 2.6L11 4.6"/>',
};
// 16px outline icons on a 24 grid (27.4).
const OUT = {
  home: '<path d="M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6h-6v6H5a1 1 0 0 1-1-1z"/>',
  users: '<circle cx="9" cy="8" r="3.5"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6M16 4.5a3.5 3.5 0 0 1 0 7M18 14c2 .6 3 2.6 3 6"/>',
  hash: '<path d="M5 9h14M5 15h14M10 4l-2 16M16 4l-2 16"/>',
  box: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>',
  chev: '<path d="M9 6l6 6-6 6"/>',
  logo: '<rect x="3" y="4" width="5" height="16" rx="1.5"/><rect x="10" y="4" width="5" height="11" rx="1.5"/><rect x="17" y="4" width="4" height="7" rx="1.5"/>',
};
export const out = (k, size = 16, w = 1.8) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${OUT[k]}</svg>`;

const line = (k, size = 14) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true">${NAV_ICONS[k]}</svg>`;

export const money = (v) => (v == null ? '–' : '$' + (v >= 100 ? v.toFixed(0) : v.toFixed(2)));
export function ago(ms, now) {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return `${s}s ago`;
  if (s < 3600) return `${Math.round(s / 60)}m ago`;
  if (s < 86400) return `${Math.round(s / 3600)}h ago`;
  return `${Math.round(s / 86400)}d ago`;
}

function initials(p) {
  const parts = String(p).split(/[-_.]/).filter(Boolean);
  const a = (parts[0] || p)[0] || '?';
  const b = parts.length > 1 ? parts.at(-1).slice(-1) : '';
  return (a + b).toUpperCase();
}

function avatar(worker) {
  if (!worker) return '<span class="av-none" title="Nobody holds it"></span>';
  return `<span class="av" title="${h(worker)}">${h(initials(worker))}</span>`;
}

// ---- A channel's views (27.6) ----

// A card: the title, one hint line, and the worker. Everything else is on
// the task's page.
function card(c) {
  const who = c.worker ? `<span class="wk">${avatar(c.worker)}${h(c.worker)}</span>` : '<span class="wk muted">No worker yet</span>';
  return `<a class="card ${h(c.state)}" href="#/t/${encodeURIComponent(c.id)}" data-id="${h(c.id)}">
  <span class="card-title">${icon(c.state)}<span class="t">${h(c.title)}</span></span>
  <span class="hint${c.hint.hot ? ' hot' : ''}">${h(c.hint.text)}</span>
  ${who}
</a>`;
}

// The task id as a chip: shows the short id
// and copies the full id, ready for `cork task cancel <id>`.
function idChip(id, label) {
  return `<button class="id-chip mono" data-act="copy" data-id="${h(id)}" type="button" title="Copy ${h(id)}" aria-label="Copy task id ${h(id)}"><span class="id-text">${h(label)}</span><span class="id-ic id-copy">${line('copy', 11)}</span><span class="id-ic id-done">${line('check', 11)}</span></button>`;
}

function column(c) {
  const cards = c.cards.map(card).join('');
  const more = c.more ? `<div class="more">+ ${c.more} more</div>` : '';
  const empty = c.count ? '' : `<div class="empty">Nothing ${c.key === 'completed' ? 'done today' : 'here'}</div>`;
  return `<div class="col" data-col="${c.key}">
  <div class="col-head">${icon(c.state)}${h(c.title)}<span class="n">${c.count}</span></div>
  ${cards}${more}${empty}</div>`;
}

// The channel header: name, what it holds, progress and cost, and the
// quick pills that narrow every view.
function channelHead(m) {
  const c = m.channelHead;
  const w = c.total ? Math.round((100 * c.done) / c.total) : 0;
  const cost = c.cost == null ? '' : `<span class="sub">· ${money(c.cost)} today</span>`;
  const pills = m.quick.map((q) => `<button class="pill${(m.ui.quick || null) === q.key ? ' on' : ''}" data-act="quick" data-page="${q.key ?? ''}">${h(q.label)}<span class="n">${q.count}</span></button>`).join('');
  return `<header class="ch-head">
  <div class="ch-title"><div><h1>${h(c.name)}</h1><p>${h(c.summary)}</p></div><span class="grow"></span>
    <span class="sub num">${c.done} of ${c.total} done</span><span class="bar"><span data-w="${w}"></span></span>${cost}</div>
  <div class="ch-pills">${pills}</div>
</header>`;
}

// The Feed: a vertical trace, newest first, one group per task.
const KIND_ICON = { done: 'completed', fail: 'failed', ask: 'blocked', claim: 'claimed', retry: 'ready', cancel: 'canceled' };
function feedView(m) {
  let lastDay = null;
  const rows = m.feed.groups.map((g) => {
    const head = g.day !== lastDay ? `<div class="fd-day">${h(g.day)}</div>` : '';
    lastDay = g.day;
    const items = g.items.map((x, i) => {
      const mark = KIND_ICON[x.kind] ? icon(KIND_ICON[x.kind]) : `<span class="fd-dot${x.kind === 'note' ? ' note' : ''}"></span>`;
      const target = i === 0 ? `<a class="fd-task" href="#/t/${encodeURIComponent(g.id)}">${h(g.title)}</a>` : '';
      const said = x.text ? `<div class="fd-said${x.kind === 'ask' || x.kind === 'fail' ? ' hot' : ''}">${h(x.text)}${x.kind === 'ask' && g.state === 'blocked' ? `<a class="pill ink" href="#/t/${encodeURIComponent(g.id)}">Reply</a>` : ''}</div>` : '';
      return `<div class="fd-item"><span class="fd-mark">${mark}</span><div class="fd-body">
  <div class="fd-line">${avatar(x.who)}<b>${h(x.who)}</b><span class="muted">${h(x.verb)}</span>${target}<span class="grow"></span><span class="fd-time">${clock(x.at)}</span></div>${said}</div></div>`;
    }).join('');
    return `${head}<div class="fd-group">${items}</div>`;
  }).join('');
  const more = m.feed.more ? `<p class="fd-more">and ${m.feed.more} earlier events</p>` : '';
  return `<div class="feed">${rows || '<div class="empty">Nothing has happened here yet</div>'}${more}</div>`;
}

// The view switch: Feed first (27.6). Overview pages have Overview | Feed.
const VIEWS = [['feed', 'Feed'], ['board', 'Board'], ['list', 'List'], ['timeline', 'Timeline']];
const OVIEWS = [['overview', 'Overview'], ['feed', 'Feed']];
function views(m) {
  const set = m.overviewPlace ? OVIEWS : VIEWS;
  return set.map(([k, label]) => `<button class="${m.view === k ? 'on' : ''}" role="tab" aria-selected="${m.view === k}" data-act="view" data-page="${k}">${label}</button>`).join('');
}

// ---- The overview (27.5): All projects and a project ----

const pct = (x) => `${Math.round(x * 100)}%`;
const clockH = (ms) => new Date(ms).toLocaleTimeString([], { hour: 'numeric' });
const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const WORDS = { done: 'Done', run: 'Running', wait: 'Waiting', need: 'Needs you' };

// A task as one square, with its title and state as the tooltip.
// Inside a link (a channel card) it is a plain span: links don't nest.
function square(q, link = true) {
  const tip = `title="${h(q.title)} · ${WORDS[q.shade]}"`;
  return link ? `<a class="sq s-${q.shade}" href="#/t/${encodeURIComponent(q.id)}" ${tip}></a>` : `<span class="sq s-${q.shade}" ${tip}></span>`;
}

function card5(title, side, body, cls = '') {
  return `<section class="ov-card${cls}"><div class="ov-head"><h2>${title}</h2>${side}</div>${body}</section>`;
}

function heatmap(a, m) {
  const cells = a.days.map((d) => d
    ? `<span class="hm l${d.level}" title="${h(new Date(d.at).toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short' }))}: ${plural(d.n, 'task')} finished"></span>`
    : '<span class="hm off"></span>').join('');
  const months = a.months.map((x) => `<span data-col="${x.week + 1}">${h(x.label)}</span>`).join('');
  const stat = (n, label) => `<div class="stat"><b class="num">${n.toLocaleString()}</b><span>${label}</span></div>`;
  const scope = m.overview.project ? `in ${h(m.overview.project)}` : 'all projects';
  return `<section class="ov-activity">
  <div class="ov-head"><div><h2>Activity</h2><p>Tasks finished per day, ${scope}</p></div><span class="grow"></span>
    ${stat(a.today, 'Today')}${stat(a.week, 'This week')}${stat(a.year, 'This year')}</div>
  <div class="hm-grid" data-weeks="${a.weeks}">${cells}</div>
  <div class="hm-foot"><div class="hm-months" data-weeks="${a.weeks}">${months}</div>
    <span class="hm-key">Less<span class="hm l0"></span><span class="hm l1"></span><span class="hm l2"></span><span class="hm l3"></span><span class="hm l4"></span>More</span></div>
</section>`;
}

function channelCards(m) {
  if (!m.overview.channels.length) return '';
  return `<div class="ov-chans">${m.overview.channels.map((c) => `<a class="ov-chan" href="${m.href({ place: 'channel', project: m.overview.project, channel: c.channel })}">
  <span class="name">${out('hash', 15)}${h(c.name)}</span>
  <span class="sqs">${c.squares.map((q) => square(q, false)).join('')}</span>
  <span class="frac num"><b>${c.done}</b>/${c.total}</span><span class="grow"></span>
  <span class="note${c.hot ? ' hot' : ''}">${c.hot ? '<span class="dot-red"></span>' : ''}${h(c.status)}</span>${out('chev', 14)}</a>`).join('')}</div>`;
}

function featuresCard(m) {
  const all = m.overview.features.filter((f) => !m.ui.featureChannel || f.channel === m.ui.featureChannel);
  const shown = m.ui.showAll ? all : all.slice(0, 6);
  const chans = [...new Set(m.overview.features.map((f) => f.channel))].sort();
  const opt = (v, label) => `<option value="${h(v)}"${v === (m.ui.featureChannel || '') ? ' selected' : ''}>${h(label)}</option>`;
  const filter = chans.length > 1
    ? `<select class="pill-select" data-act="feature-channel" aria-label="Channel">${opt('', m.overview.project ? 'All channels' : 'All projects')}${chans.map((c) => opt(c, c)).join('')}</select>` : '';
  const rows = shown.map((f) => `<div class="feat">
  <div class="fname"><b>${h(f.name)}</b><a href="${m.href({ place: 'channel', channel: f.channel, project: null })}">${h(f.channel)}</a></div>
  <span class="sqs">${f.squares.map(square).join('')}</span>
  <span class="frac num"><b>${f.done}</b>/${f.total}</span>
  <span class="note${f.hot ? ' hot' : ''}">${f.hot ? '<span class="dot-red"></span>' : ''}${h(f.status)}</span></div>`).join('')
    || '<p class="ov-empty">Nothing in flight. Tasks with a <code>feature=</code> label group here.</p>';
  const more = all.length > 6
    ? `<button class="pill" data-act="show-all">${m.ui.showAll ? 'Show fewer' : `Show all ${all.length} features`}</button>` : '<span></span>';
  const key = Object.entries(WORDS).map(([k, w]) => `<span><span class="sq s-${k}"></span>${w}</span>`).join('');
  return card5('Features in flight', `<span class="sub">Needs you first, then running, then queued</span><span class="grow"></span>${filter}`,
    `<div class="feats">${rows}</div><div class="ov-foot">${more}<span class="key">${key}</span></div>`, ' grow-card');
}

function forYouCard(m) {
  const items = m.overview.forYou;
  const count = items.length ? `<span class="count">${items.length}</span>` : '';
  const oldest = items.length ? `<span class="sub">Oldest ${ago(items[0].at, m.now).replace(' ago', '')}</span>` : '';
  const rows = items.slice(0, 6).map((x) => `<div class="inbox">
  <span class="dot-red"></span><div class="what"><b>${h(x.title)}</b><span>${h(x.line)}</span></div>
  <a class="pill${x.kind === 'answer' ? ' ink' : ''}" href="#/t/${encodeURIComponent(x.id)}">${x.action}</a></div>`).join('');
  const more = items.length > 6 ? `<p class="ov-empty">and ${items.length - 6} more</p>` : '';
  return card5(`For you ${count}`, `<span class="grow"></span>${oldest}`, rows ? rows + more : '<p class="ov-empty">Nothing needs you.</p>');
}

function workersCard(m) {
  const w = m.overview.workers;
  if (!w.rows.length) {
    return card5('Workers', '', '<p class="ov-empty">No workers today. Start a team with <code>cork team up</code> in a project\'s folder.</p>');
  }
  const rows = w.rows.map((r) => `<div class="strip-row"><span class="model">${h(r.model)}</span>
  <span class="bzs">${r.squares.map((q) => q
    ? `<span class="bz l${q.level}" title="${h(r.model)} · ${clockH(q.from)}–${clockH(q.from + 7_200_000)} · ${pct(q.share)} busy · ${plural(q.tasks, 'task')}"></span>`
    : '<span class="bz off"></span>').join('')}</span><span class="pct num">${pct(r.share)}</span></div>`).join('');
  return card5('Workers', `<span class="sub">${pct(w.share)} busy today</span><span class="grow"></span><a class="link" href="${m.href({ place: 'workers', project: m.scope.project })}">Open ${out('chev', 12)}</a>`,
    `<div class="strip-axis"><span></span><span class="ends"><span>12am</span><span>now</span></span></div>${rows}`);
}

function overviewView(m) {
  const o = m.overview;
  const cost = m.cost == null ? '' : `<span class="sub">· ${money(m.cost)} today</span>`;
  const w = o.progress.total ? Math.round((100 * o.progress.done) / o.progress.total) : 0;
  return `<div class="ov">
  <header class="ov-title"><div><h1>${h(o.project || 'All projects')}</h1><p>${h(o.summary)}</p></div><span class="grow"></span>
    <span class="sub num">${o.progress.done} of ${o.progress.total} done</span><span class="bar"><span data-w="${w}"></span></span>${cost}</header>
  ${heatmap(o.activity, m)}
  ${channelCards(m)}
  <div class="ov-cols">${featuresCard(m)}<div class="ov-side">${forYouCard(m)}${workersCard(m)}</div></div>
</div>`;
}

// The List: one row per task, grouped in the order a person acts.
function listView(m) {
  const cur = m.fields.find((f) => f.key === m.ui.sort && f.sort) || m.fields.find((f) => f.default);
  const head = m.fields.map((f) => {
    const cls = `lc-${f.key}${f === cur ? ' on' : ''}`;
    return f.sort
      ? `<button class="${cls}" data-act="sort" data-page="${f.key}" aria-sort="${f === cur ? f.dir : 'none'}">${h(f.label)}${f === cur ? (f.dir === 'ascending' ? ' ↑' : ' ↓') : ''}</button>`
      : `<span class="${cls}">${h(f.label)}</span>`;
  }).join('');
  if (!m.list.length) return `<div class="list-view"><div class="lrow lhead">${head}</div><div class="empty">No tasks match</div></div>`;
  const groups = m.list.map((g) => {
    const rows = g.rows.map((r) => `<a class="lrow ${h(r.state)}" href="#/t/${encodeURIComponent(r.id)}">
  <span class="lc-id mono">${h(r.short)}</span>
  <span class="lc-title">${icon(r.state)}<span class="t">${h(r.title)}</span><span class="hint${r.hint.hot ? ' hot' : ''}">${h(r.hint.text)}</span></span>
  <span class="lc-feature">${r.feature ? `<span class="chip">${h(r.feature)}</span>` : '<span class="muted">–</span>'}</span>
  <span class="lc-worker">${r.worker ? `${avatar(r.worker)}<span>${h(r.worker)}</span>` : '<span class="muted">–</span>'}</span>
  <span class="lc-updated">${ago(r.updated_at, m.now)}</span>
</a>`).join('');
    return `<div class="lgroup"><div class="lgroup-head">${icon(g.state)}${h(g.title)}<span class="n">${g.count}</span></div>${rows}</div>`;
  }).join('');
  return `<div class="list-view"><div class="lrow lhead">${head}</div>${groups}</div>`;
}

// The Timeline: a row per task, grouped by feature. Positions are
// percentages in data attributes; place() sets them through CSSOM, as the
// CSP wants.
const clock = (ms) => new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
// A time on the trace: the clock today, the date with it before today.
const stamp = (ms, now) => (new Date(ms).toDateString() === new Date(now).toDateString()
  ? clock(ms) : `${new Date(ms).toLocaleDateString([], { day: 'numeric', month: 'short' })}, ${clock(ms)}`);
const dur = (ms) => (ms < 3_600_000 ? `${Math.max(1, Math.round(ms / 60_000))}m`
  : ms < 86_400_000 ? `${Math.floor(ms / 3_600_000)}h ${Math.round((ms % 3_600_000) / 60_000)}m`
  : `${Math.round(ms / 86_400_000)}d`);
const LEGEND = [['o-run', 'Working'], ['o-done', 'Done'], ['o-failed', 'Failed'], ['o-asked', 'Waiting on you'], ['o-letgo', 'Let go']];

function bar(b, row, m) {
  const ran = (b.end ?? m.now) - b.start;
  const rows = [
    ['Worker', h(b.profile || 'someone')],
    ['Started', clock(b.start)],
    [b.end ? 'Ran for' : 'Running', `${dur(ran)}${b.end ? ` · ${b.words}` : ''}`],
    b.outcome === 'blocked' && [b.wait_end ? 'Waited on you' : 'Waiting on you', dur((b.wait_end ?? m.now) - b.end)],
    row.cost > 0 && ['Cost', money(row.cost)],
  ].filter(Boolean).map(([k, v]) => `<div class="r"><span>${k}</span><b>${v}</b></div>`).join('');
  const work = b.outcome === 'blocked' ? `<i class="work" data-w="${(b.work * 100).toFixed(2)}"></i>` : '';
  const flip = b.left > 62 ? ' flip' : '';
  return `<div class="bw${flip}" data-x="${b.left.toFixed(3)}" data-w="${b.width.toFixed(3)}">
  <a class="bar ${b.cls}" href="#/t/${encodeURIComponent(row.id)}" aria-label="${h(row.title)}, ${h(b.words)}">${work}<span class="bl">${h(b.profile || '')}</span></a>
  <div class="tip" role="tooltip"><div class="tt">${h(row.title)}</div>${rows}</div>
</div>`;
}

function timelineView(m) {
  const tl = m.timeline;
  const spans = m.spans.map((x) => `<button class="${x.key === tl.span ? 'on' : ''}" data-act="span" data-page="${x.key}">${x.key}</button>`).join('');
  const legend = LEGEND.map(([c, w]) => `<span class="lg"><i class="${c}"></i>${w}</span>`).join('');
  // A time mark right next to "now" would sit under its badge: drop its label.
  const marks = tl.marks.map((k) => `<div class="tk" data-x="${k.left.toFixed(3)}">${Math.abs(k.left - tl.now) < 5 ? '' : `<span>${clock(k.at)}</span>`}</div>`).join('');
  const grid = tl.marks.map((k) => `<div class="g" data-x="${k.left.toFixed(3)}"></div>`).join('');
  const groups = tl.groups.map((g) => `<div class="tl-group"><div class="who"><b>${h(g.name)}</b><span class="muted">${g.done}/${g.total}</span></div><div class="track"></div></div>
${g.rows.map((r) => `<div class="lane"><a class="who" href="#/t/${encodeURIComponent(r.id)}">${icon(r.state)}<span class="nm">${h(r.title)}</span></a><div class="track">${r.bars.map((b) => bar(b, r, m)).join('')}</div></div>`).join('')}`).join('');
  const none = tl.groups.length ? '' : '<div class="empty tl-empty">No task ran in this window</div>';
  const later = tl.later ? `<div class="unsched">${tl.later} not started yet</div>` : '';
  return `<div class="tl">
<div class="tl-bar"><span class="seg">${spans}</span><span class="range">${clock(tl.start)} to ${clock(tl.end)}</span><span class="legend">${legend}</span></div>
<div class="axis"><div class="ticks">${marks}</div></div>
<div class="lanes"><div class="grid">${grid}<div class="now" data-x="${tl.now.toFixed(3)}"><span>now</span></div></div>${groups}${none}</div>
${later}
</div>`;
}

// ---- The task page (27.7) and its Discussion (27.9) ----

const STATE_WORDS = {
  waiting: 'Waiting on tasks', ready: 'Waiting', claimed: 'In progress', blocked: 'Needs your answer',
  completed: 'Done', failed: 'Failed', canceled: 'Canceled',
};
const LINE_MARK = {
  TaskCreated: 'ready', TaskClaimed: 'claimed', TaskCompleted: 'completed', TaskFailed: 'failed',
  TaskCanceled: 'canceled', TaskReopened: 'ready', TaskReplaced: 'canceled',
};
const when = (ms, now) => (ms ? `<span title="${h(new Date(ms).toLocaleString())}">${h(ago(ms, now))}</span>` : '<span class="muted">–</span>');
const taskRef = (d) => `<a class="dep" href="#/t/${encodeURIComponent(d.id)}">${icon(d.state)}<span>${h(d.title || d.id)}</span></a>`;

function trace(m, p) {
  const rows = p.discussion.map((x) => {
    const t = `<span class="when">${h(stamp(x.at, m.now))}</span>`;
    if (x.kind === 'line') {
      const who = x.who ? `<b>${h(m.me && x.who === m.me ? 'You' : x.who)}</b> ` : '';
      return `<li class="tr-line"><span class="tr-dot${x.mark && LINE_MARK[x.mark] ? ` s-${LINE_MARK[x.mark]}` : ''}"></span><span class="tr-text">${who}${h(x.text)}</span>${t}</li>`;
    }
    const cls = x.open ? ' open' : x.hot ? ' hot' : '';
    const tag = x.open ? '<span class="tag-ask">asks you</span>' : x.ask ? '<span class="muted">asked</span>' : '';
    const name = m.me && x.who === m.me ? 'You' : x.who;
    return `<li class="tr-msg${cls}${name === 'You' ? ' you' : ''}"${x.open ? ' id="the-ask"' : ''}><span class="tr-dot"></span><div class="bubble">
  <div class="b-head">${avatar(x.who)}<b>${h(name)}</b>${tag}${t}</div>
  <div class="b-text">${h(x.text)}</div></div></li>`;
  }).join('');
  const c = p.composer;
  const can = m.canWrite;
  const off = can && !m.ui.sending ? '' : ' disabled';
  const pills = c.options.map((o) => `<button class="pill${m.ui.draft === o ? ' on' : ''}" data-act="option" data-page="${h(o)}"${off}>${h(o)}</button>`).join('');
  const note = !can ? '<span class="muted">Read-only: run <code>cork board open</code> to reply here</span>'
    : m.ui.writeError ? `<span class="c-err">${h(m.ui.writeError)}</span>`
    : m.ui.sending ? '<span class="muted">Sending…</span>'
    : `<span class="muted">${c.mode === 'answer' ? 'Sends your answer and puts the task back in the queue' : c.mode === 'note' ? 'The worker reads notes as it goes' : 'Adds a comment to the task'}</span>`;
  const label = c.mode === 'answer' ? 'Answer' : 'Send';
  return `<ol class="trace">${rows}</ol>
<div class="composer${c.mode === 'answer' ? ' asks' : ''}" id="composer">
  <textarea id="composer-text" rows="2" placeholder="${h(c.placeholder)}" aria-label="${h(c.placeholder)}"${off}>${h(m.ui.draft)}</textarea>
  ${pills ? `<div class="c-opts">${pills}</div>` : ''}
  <div class="c-foot">${note}<span class="grow"></span><button class="btn ink" data-act="send"${off} title="${label} (⌘↵)">${label}</button></div>
</div>`;
}

function taskView(m) {
  const p = m.taskPage;
  if (!p) return '<div class="tp-missing"><h1>Task not found</h1><p class="muted">This board has no task with that id.</p></div>';
  const d = p.details;
  const banner = p.need
    ? `<button class="tp-banner" type="button" data-act="to-composer">${icon('blocked')}<span><b>${h(p.need.who)}</b> is waiting on your answer · ${h(dur(m.now - p.need.since))}</span><span class="grow"></span><span class="link">Reply</span></button>`
    : '';
  const long = p.brief.split('\n').length > 3 || p.brief.length > 320;
  const brief = `<section class="tp-sec"><h3>Brief</h3><div class="brief${long && !m.ui.fullBrief ? ' clamp' : ''}">${h(p.brief)}</div>${long ? `<button class="link" data-act="brief">${m.ui.fullBrief ? 'Show less' : 'Show full brief'}</button>` : ''}</section>`;
  const deps = (xs) => (xs.length ? xs.map(taskRef).join('') : '<span class="muted">–</span>');
  const facts = kv([
    ['State', `${icon(p.state)} ${h(STATE_WORDS[p.state] || p.state)}`],
    ['Worker', d.worker ? `${avatar(d.worker)} ${h(d.worker)}` : '<span class="muted">Nobody yet</span>'],
    ['Model', d.model ? h(d.model) : '<span class="muted">–</span>'],
    ['Channel', `<a href="${m.href({ place: 'channel', project: m.scope.project, channel: p.channel })}">${h(p.channel)}</a>`],
    ['Feature', p.feature ? `<span class="chip">${h(p.feature)}</span>` : '<span class="muted">–</span>'],
    ['Depends on', deps(d.depends_on)],
    ['Needed by', deps(d.needed_by)],
    d.retry_of && ['Retry of', taskRef({ id: d.retry_of, state: m.task(d.retry_of)?.state || 'canceled', title: m.task(d.retry_of)?.title })],
    d.retried_as && ['Retried as', taskRef({ id: d.retried_as, state: m.task(d.retried_as)?.state || 'ready', title: m.task(d.retried_as)?.title })],
    ['Posted', when(d.posted, m.now)],
    ['Started', when(d.started, m.now)],
    ['Finished', when(d.finished, m.now)],
    ['Cost', money(d.cost)],
    d.labels.length && ['Labels', d.labels.map((l) => `<span class="chip">${h(l)}</span>`).join(' ')],
  ]);
  const dis = m.canWrite && !m.ui.sending ? '' : ` disabled title="${m.canWrite ? 'Sending…' : 'Read-only: run cork board open to change tasks'}"`;
  const acts = [
    p.can.retry && `<button class="btn" data-act="retry"${dis}>Retry</button>`,
    p.can.cancel && `<button class="btn${m.ui.confirmCancel ? ' danger' : ''}" data-act="cancel"${dis}>${m.ui.confirmCancel ? 'Cancel this task?' : 'Cancel'}</button>`,
  ].filter(Boolean).join('');
  return `<div class="tp">
<div class="tp-main">
  <div class="tp-id">${idChip(p.id, p.short)}${p.feature ? `<span class="sep">›</span><span>${h(p.feature)}</span>` : ''}</div>
  <h1 class="tp-title">${h(p.title)}</h1>
  ${banner}
  ${brief}
  <section class="tp-sec"><h3>Discussion</h3>${trace(m, p)}</section>
</div>
<aside class="tp-side"><h3>Details</h3>${facts}${acts ? `<div class="tp-acts">${acts}</div>` : ''}</aside>
</div>`;
}

// ---- Find (27.14): a modal over any page ----

function findResults(m) {
  const f = m.find;
  if (!f.results.length) return `<div class="find-empty">${f.q || f.quick ? 'No tasks match' : 'No tasks yet'}</div>`;
  return f.results.map((r, i) => {
    const title = r.parts.map((p) => (p.hit ? `<mark>${h(p.text)}</mark>` : h(p.text))).join('');
    const where = `${h(r.channel)}${r.feature ? ` › ${h(r.feature)}` : ''}`;
    return `<a class="fr${i === f.sel ? ' on' : ''}" role="option" aria-selected="${i === f.sel}" id="fr-${i}" href="#/t/${encodeURIComponent(r.id)}">
  <span class="mono fr-id">${h(r.short)}</span>${icon(r.state)}<span class="fr-title">${title}</span>
  <span class="fr-where">${where}</span>${r.worker ? `<span class="wk">${avatar(r.worker)}${h(r.worker)}</span>` : ''}</a>`;
  }).join('');
}

function renderFind(m) {
  const modal = $('find-modal');
  const was = !modal.hidden;
  modal.hidden = !m.find;
  if (!m.find) return;
  const input = $('find-input');
  if (!was) {
    input.value = m.find.q;
    set('find-icon2', out('search', 16));
    requestAnimationFrame(() => input.focus());
  }
  set('find-pills', m.find.pills.map((q) => `<button class="pill${m.find.quick === q.key ? ' on' : ''}" data-act="find-quick" data-page="${q.key}">${h(q.label)}<span class="n">${q.count}</span></button>`).join(''));
  set('find-results', findResults(m));
  set('find-foot', `<span>${m.find.total > m.find.results.length ? `${m.find.results.length} of ${m.find.total}` : plural(m.find.total, 'task')}</span><span class="grow"></span>
<span>Filters: <code>worker:</code> <code>feature:</code> <code>state:</code> <code>channel:</code> <code>tier:</code> <code>label:k=v</code></span><span>↑↓ to move · Enter to open</span>`);
  const sel = document.getElementById(`fr-${m.find.sel}`);
  sel?.scrollIntoView({ block: 'nearest' });
  input.setAttribute('aria-activedescendant', sel ? sel.id : '');
}

// ---- Workers (27.8) ----

const STATUS_WORDS = { working: 'Working', hold: 'On hold', idle: 'Idle', off: 'Offline' };
function strip(squares, label) {
  return `<span class="bzs">${squares.map((q) => q
    ? `<span class="bz l${q.level}" title="${h(label)} · ${clockH(q.from)}–${clockH(q.from + 7_200_000)} · ${pct(q.share)} busy${q.tasks != null ? ` · ${plural(q.tasks, 'task')}` : ''}"></span>`
    : '<span class="bz off"></span>').join('')}</span>`;
}

function workersView(m) {
  const w = m.workersPage;
  const head = `<header class="ch-head"><div class="ch-title"><div><h1>Workers</h1><p>${w.project ? `In ${h(w.project)}` : 'Every worker on this machine'}</p></div><span class="grow"></span>
  <span class="sub num"><b>${w.working} of ${w.total}</b> working</span><span class="sub">· ${pct(w.share)} busy, last 24h</span></div></header>`;
  if (!w.rows.length) {
    return `${head}<div class="wk-page"><p class="ov-empty">No workers yet. Start a team with <code>cork team up</code> in a project's folder.</p></div>`;
  }
  const models = w.models.map((r) => `<div class="strip-row"><span class="model">${h(r.model)}${r.tier ? `<span class="tier">tier ${r.tier}</span>` : ''}</span>
  ${strip(r.squares, `${r.model}${r.tier ? ` · tier ${r.tier}` : ''}`)}<span class="pct num">${pct(r.share)}</span></div>`).join('');
  const sug = w.suggestion ? `<div class="wk-sug"><span class="dot-red"></span><span class="grow">${h(w.suggestion.text)}</span>
  <code class="cmd">${h(w.suggestion.command)}</code><button class="id-chip" data-act="copy" data-id="${h(w.suggestion.command.split('  #')[0])}" type="button" title="Copy the command"><span class="id-text">Copy</span><span class="id-ic id-copy">${line('copy', 11)}</span><span class="id-ic id-done">${line('check', 11)}</span></button></div>` : '';
  const rows = w.rows.map((r) => `<div class="wrow ${r.status}">
  <span class="wc-name">${avatar(r.name)}<span>${h(r.name)}</span></span>
  <span class="wc-model">${r.model ? h(r.model) : '<span class="muted">–</span>'}</span>
  <span class="wc-status"><span class="st st-${r.status}"></span>${STATUS_WORDS[r.status]}</span>
  <span class="wc-on">${r.task ? `<a href="#/t/${encodeURIComponent(r.task.id)}">${icon(r.task.state)}<span>${h(r.task.title)}</span></a>` : '<span class="muted">–</span>'}</span>
  <span class="wc-strip">${strip(r.squares, r.name)}</span>
  <span class="wc-done num">${r.done}</span>
  <span class="wc-cost num">${money(r.cost)}</span></div>`).join('');
  return `${head}<div class="wk-page">
<section class="ov-card"><div class="ov-card-head"><h2>By model</h2><span class="sub">last 24 hours, a square per 2 hours</span></div>
<div class="strip-axis"><span></span><span class="ends"><span>${h(clockH(w.models[0]?.squares[0]?.from ?? m.now))}</span><span>now</span></span></div>${models}${sug}</section>
<section class="wk-table"><div class="wrow whead"><span>Worker</span><span>Model</span><span>Status</span><span>Now on</span><span>Last 24h</span><span class="num">Done today</span><span class="num">Cost today</span></div>${rows}</section>
</div>`;
}

function place(root) {
  for (const el of root.querySelectorAll('[data-col]')) if (el.parentElement.classList.contains('hm-months')) { el.style.gridColumn = `${el.dataset.col} / span 3`; el.style.gridRow = '1'; }
  for (const el of root.querySelectorAll('[data-weeks]')) el.style.setProperty('--weeks', el.dataset.weeks);
  for (const el of root.querySelectorAll('[data-x]')) el.style.left = el.dataset.x + '%';
  for (const el of root.querySelectorAll('[data-w]')) el.style.width = el.dataset.w + '%';
}

// The sidebar's top: All projects with its red count, and Workers (27.3).
function menu(m) {
  const at = m.place.place;
  const need = m.needsYou ? `<span class="badge" title="${m.needsYou} need you">${m.needsYou}</span>` : '';
  const w = m.workersBusy.total ? `<span class="end">${m.workersBusy.busy} of ${m.workersBusy.total}</span>` : '';
  return `<a class="item${at === 'all' ? ' on' : ''}" href="${m.href({ place: 'all' })}">${out('home')}<span class="grow">All projects</span>${need}</a>
<a class="item${at === 'workers' ? ' on' : ''}" href="${m.href({ place: 'workers' })}">${out('users')}<span class="grow">Workers</span>${w}</a>`;
}

// Each project, its channels nested under it (27.3).
function tree(m) {
  if (!m.tree.length) return '<div class="item muted">No projects yet. Run <code>cork team up</code> in a project\'s folder</div>';
  const here = m.scope;
  return m.tree.map((p) => {
    const head = p.name === null
      ? '<div class="item sub">Other channels</div>'
      : `<a class="item${m.place.place === 'project' && here.project === p.name ? ' on' : ''}" href="${m.href({ place: 'project', project: p.name })}">${out('box')}<span class="grow">${h(p.name)}</span></a>`;
    const chans = p.channels.map((c) => {
      const on = (m.place.place === 'channel' || m.place.place === 'task') && here.channel === c.channel;
      const dot = c.needs ? '<span class="dot-red" title="Needs you"></span>' : '';
      return `<a class="item nest${on ? ' on' : ''}" href="${m.href({ place: 'channel', project: p.name, channel: c.channel })}">${out('hash', 15)}<span class="grow">${h(c.name)}</span>${dot}<span class="end">${c.open || ''}</span></a>`;
    }).join('');
    return head + chans;
  }).join('');
}

// Where you are, each step a link up the tree.
function crumbs(m) {
  return m.crumbs.map((c, i) => {
    const last = i === m.crumbs.length - 1;
    return (i ? `<span class="sep">${out('chev', 14)}</span>` : '') +
      (last ? `<span class="here">${h(c.label)}</span>` : `<a href="${m.href(c.to)}">${h(c.label)}</a>`);
  }).join('');
}

function kv(rows) {
  return `<dl class="kv">${rows.filter(Boolean).map(([k, v]) => `<dt>${h(k)}</dt><dd>${v}</dd>`).join('')}</dl>`;
}


// Cards that moved slide to their new place. Only in-between frames: what
// the page shows is already final.
function rects(root) {
  const out = new Map();
  for (const el of root.querySelectorAll('.card[data-id]')) out.set(el.dataset.id, el.getBoundingClientRect());
  return out;
}
let lastPlace = '';
const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

export function render(m) {
  document.documentElement.dataset.theme = m.ui.theme || '';
  set('theme', line(m.dark ? 'sun' : 'moon'));
  set('logo', out('logo', 15, 2.2));
  set('find-icon', out('search', 15));
  $('board-name').textContent = m.board || 'cork';
  document.title = `${m.crumbs.at(-1).label} · ${m.board || 'cork'}`;
  const live = $('live');
  live.className = 'live ' + (m.live ? 'on' : 'off');
  $('live-text').textContent = m.live ? 'Live' : m.liveText[0].toUpperCase() + m.liveText.slice(1);
  set('menu', menu(m));
  set('tree', tree(m));
  set('crumbs', crumbs(m));
  set('views', m.view ? views(m) : '');
  $('views').hidden = !m.view;

  const board = $('board');
  const before = still() || m.view !== 'board' ? null : rects(board);
  const v = m.view || 'board';
  for (const k of ['overview', 'feed', 'list', 'timeline']) board.classList.toggle(`as-${k}`, v === k);
  board.classList.toggle('as-task', m.place.place === 'task');
  board.classList.toggle('as-workers', m.place.place === 'workers');
  const html = m.place.place === 'task' ? taskView(m)
    : m.place.place === 'workers' ? workersView(m)
    : v === 'overview' ? overviewView(m)
    : channelHead(m) + `<div class="ch-body">${v === 'feed' ? feedView(m)
      : v === 'list' ? listView(m)
      : v === 'timeline' ? timelineView(m)
      : `<div class="cols">${m.columns.map(column).join('')}</div>`}</div>`;
  const changed = set('board', html);
  const at = JSON.stringify(m.place);
  if (at !== lastPlace) { board.scrollTop = 0; lastPlace = at; } // a new place starts at its top
  if (changed) place(board);
  if (changed && before) {
    for (const el of board.querySelectorAll('.card[data-id]')) {
      const a = before.get(el.dataset.id);
      if (!a) continue;
      const b = el.getBoundingClientRect();
      const dx = a.left - b.left;
      const dy = a.top - b.top;
      if (Math.abs(dx) > 1 || Math.abs(dy) > 1) {
        el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], {
          duration: 260, easing: 'cubic-bezier(.2,.7,.2,1)',
        });
      }
    }
  }
  renderFind(m);
  const ta = $('composer-text');
  if (ta && ta.value !== m.ui.draft) ta.value = m.ui.draft;
}

// Only touch a region when its HTML changed, so an open menu or a hover
// survives a redraw.
const last = new Map();
function set(id, html) {
  if (last.get(id) === html) return false;
  last.set(id, html);
  const el = $(id);
  // A redraw keeps the field you are typing in, and where you are in it.
  const a = document.activeElement;
  const keep = a && a.id && el.contains(a) ? { id: a.id, from: a.selectionStart, to: a.selectionEnd } : null;
  el.innerHTML = html;
  if (keep) {
    const b = document.getElementById(keep.id);
    b?.focus();
    if (b && keep.from != null) try { b.setSelectionRange(keep.from, keep.to); } catch { /* not a text field */ }
  }
  return true;
}

// Copy a task id. The Clipboard API needs a secure page (localhost is one);
// over plain http on a LAN address it falls back to a hidden textarea.
async function copy(el) {
  const text = el.dataset.id;
  let ok = false;
  try {
    await navigator.clipboard.writeText(text);
    ok = true;
  } catch {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.className = 'offscreen';
    ta.setAttribute('readonly', '');
    document.body.append(ta);
    ta.select();
    try { ok = document.execCommand('copy'); } catch { ok = false; }
    ta.remove();
  }
  el.classList.toggle('copied', ok);
  el.title = ok ? 'Copied' : `Could not copy. The id is ${text}`;
  clearTimeout(el._t);
  el._t = setTimeout(() => {
    el.classList.remove('copied');
    el.title = `Copy ${text}`;
  }, 1400);
}

export function gate(title, text) {
  $('gate').hidden = !title;
  $('gate-logo').innerHTML = out('logo', 22, 2.2);
  if (title) {
    $('gate-title').textContent = title;
    $('gate-text').innerHTML = text;
  }
}

// Clicks, keys and hovers become plain actions for main.js.
export function bind(dispatch) {
  document.addEventListener('click', (ev) => {
    const el = ev.target.closest('[data-act]');
    if (!el || el.tagName === 'SELECT') return;
    // A click inside the Find box, outside its buttons, is not a click on the tint behind it.
    if (el.id === 'find-modal' && ev.target !== el) return;
    if (el.dataset.act === 'copy') { copy(el); return; } // only the clipboard changes
    if (el.dataset.act === 'to-composer') { // only the scroll position changes
      $('composer')?.scrollIntoView({ behavior: still() ? 'auto' : 'smooth', block: 'center' });
      return;
    }
    const { act, id, page, pool, state, project } = el.dataset;
    dispatch({ type: act, id, page, pool, state, project });
  });
  document.addEventListener('change', (ev) => {
    const el = ev.target.closest('select[data-act]');
    if (el) dispatch({ type: el.dataset.act, value: el.value || null });
  });
  $('theme').addEventListener('click', () => dispatch({ type: 'theme' }));
  $('find-input').addEventListener('input', (ev) => dispatch({ type: 'find-q', value: ev.target.value }));
  document.addEventListener('input', (ev) => {
    if (ev.target.id === 'composer-text') dispatch({ type: 'draft', value: ev.target.value });
  });
  document.addEventListener('keydown', (ev) => {
    if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 'k') {
      ev.preventDefault();
      dispatch({ type: 'find-open' });
      return;
    }
    if (ev.target.id === 'composer-text' && ev.key === 'Enter' && (ev.metaKey || ev.ctrlKey)) {
      ev.preventDefault();
      dispatch({ type: 'send' });
      return;
    }
    const finding = !$('find-modal').hidden;
    if (!finding) return;
    if (ev.key === 'Escape') { dispatch({ type: 'find-close' }); return; }
    if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
      ev.preventDefault();
      dispatch({ type: 'find-move', page: ev.key === 'ArrowDown' ? 1 : -1 });
    } else if (ev.key === 'Enter' && !ev.isComposing && ev.target.id !== 'composer-text') {
      ev.preventDefault();
      dispatch({ type: 'find-go' });
    }
  });
}
