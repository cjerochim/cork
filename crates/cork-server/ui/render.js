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
const left = (ms) => (ms < 60_000 ? `${Math.ceil(ms / 1000)}s` : `${Math.round(ms / 60_000)}m`);

function initials(p) {
  const parts = String(p).split(/[-_.]/).filter(Boolean);
  const a = (parts[0] || p)[0] || '?';
  const b = parts.length > 1 ? parts.at(-1).slice(-1) : '';
  return (a + b).toUpperCase();
}

function avatar(worker, cls) {
  if (!worker) return '<span class="av-none" title="Nobody holds it"></span>';
  return `<span class="av ${cls}" title="${h(worker)}">${h(initials(worker))}</span>`;
}

function card(c, m) {
  const sel = m.ui.panel?.kind === 'task' && m.ui.panel.id === c.id ? ' sel' : '';
  const pc = m.colour(c.pool);
  let notes = '';
  if (c.waits_on.length) {
    notes += `<span class="note${c.stuck ? ' bad' : ''}">${line('dep', 11)}${c.stuck ? 'stuck on' : 'waits on'} ${h(c.waits_on.join(', '))}</span>`;
  } else if (c.met.length) {
    notes += `<span class="note">${line('dep', 11)}${h(c.met.join(', '))} done</span>`;
  }
  if (c.retry_of) notes += `<span class="note">retry of ${h(c.retry_of)}</span>`;
  if (c.cost > 0) notes += `<span class="cost">${money(c.cost)}</span>`;
  let ask = '';
  if (c.state === 'blocked') {
    ask = `<div class="ask">“${h(c.question)}”<div class="by">asked by ${h(c.asked_by || 'someone')} · ${ago(c.asked_at, m.now)}</div></div>
      <div class="acts" aria-hidden="true"><span class="primary" title="Not in this version">Answer</span><span class="ghost" title="Not in this version">Reassign</span></div>`;
  }
  const lease = c.lease
    ? `<div class="lease" data-start="${c.lease.start}" data-end="${c.lease.end}"><i></i></div>`
    : '';
  return `<button class="card ${h(c.state)}${sel}" data-id="${h(c.id)}" data-act="open" aria-label="${h(c.title)}, ${h(c.state)}">
  <div class="card-top">${idChip(c.id, c.short, 'span')}${avatar(c.worker, pc)}</div>
  <div class="card-title">${icon(c.state)}<span class="t">${h(c.title)}</span></div>
  ${ask}<div class="meta"><span class="chan"><span class="pdot ${pc}"></span>${h(c.channel)}</span>${notes}</div>${lease}
</button>`;
}

// The task id as a chip: shows the short id (or the full one in the panel)
// and copies the full id, ready for `cork tasks cancel <id>`. Inside a card
// it is a span, because a card is already a button.
function idChip(id, label, tag = 'button') {
  const role = tag === 'span' ? ' role="button" tabindex="-1"' : ' type="button"';
  return `<${tag} class="id-chip mono" data-act="copy" data-id="${h(id)}"${role} title="Copy ${h(id)}" aria-label="Copy task id ${h(id)}"><span class="id-text">${h(label)}</span><span class="id-ic id-copy">${line('copy', 11)}</span><span class="id-ic id-done">${line('check', 11)}</span></${tag}>`;
}

function column(c, m) {
  const cards = c.cards.map((x) => card(x, m)).join('');
  const more = c.more ? `<div class="more">+ ${c.more} more</div>` : '';
  const empty = c.count ? '' : `<div class="empty">Nothing ${c.key === 'completed' ? 'done today' : 'here'}</div>`;
  return `<div class="col" data-col="${c.key}">
  <div class="col-head">${icon(c.state)}${h(c.title)}<span class="n">${c.count}</span></div>
  ${cards}${more}${empty}</div>`;
}

// The Board / List / Timeline switch. A view not built yet stays greyed out.
const VIEWS = [['board', 'Board'], ['list', 'List'], ['timeline', 'Timeline']];
function views(m) {
  return VIEWS.map(([k, label, off]) => off
    ? `<button disabled role="tab" title="Not in this version">${label}</button>`
    : `<button class="${m.ui.view === k ? 'on' : ''}" role="tab" aria-selected="${m.ui.view === k}" data-act="view" data-page="${k}">${label}</button>`).join('');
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
  return card5('Workers', `<span class="sub">${pct(w.share)} busy today</span><span class="grow"></span><a class="link" href="${m.href({ place: 'workers' })}">Open ${out('chev', 12)}</a>`,
    `<div class="strip-axis"><span></span><span class="ends"><span>12am</span><span>now</span></span></div>${rows}`);
}

function overviewView(m) {
  const o = m.overview;
  const t = m.stats?.total;
  const cost = t ? `<span class="sub">· ${money(t.usage.cost_usd)} today</span>` : '';
  const w = o.progress.total ? Math.round((100 * o.progress.done) / o.progress.total) : 0;
  return `<div class="ov">
  <header class="ov-title"><div><h1>${h(o.project || 'All projects')}</h1><p>${h(o.summary)}</p></div><span class="grow"></span>
    <span class="sub num">${o.progress.done} of ${o.progress.total} done</span><span class="bar"><span data-w="${w}"></span></span>${cost}</header>
  ${heatmap(o.activity, m)}
  ${channelCards(m)}
  <div class="ov-cols">${featuresCard(m)}<div class="ov-side">${forYouCard(m)}${workersCard(m)}</div></div>
</div>`;
}

// The List view: one row per task, grouped by state (columns.js list()).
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
    const rows = g.rows.map((r) => {
      const sel = m.ui.panel?.kind === 'task' && m.ui.panel.id === r.id ? ' sel' : '';
      return `<div class="lrow ${h(r.state)}${sel}" data-act="open" data-id="${h(r.id)}" tabindex="0" role="button" aria-label="${h(r.title)}, ${h(r.state)}">
  <span class="lc-id">${idChip(r.id, r.short)}</span>
  <span class="lc-title">${icon(r.state)}<span class="t">${h(r.title)}</span>${r.waits_on.length ? `<span class="note${r.stuck ? ' bad' : ''}">${line('dep', 11)}${h(r.waits_on.join(', '))}</span>` : ''}</span>
  <span class="lc-channel"><span class="chan"><span class="pdot ${m.colour(r.pool)}"></span>${h(r.channel)}</span></span>
  <span class="lc-worker">${r.worker ? `${avatar(r.worker, m.colour(r.pool))}<span>${h(r.worker)}</span>` : '<span class="muted">–</span>'}</span>
  <span class="lc-updated">${ago(r.updated_at, m.now)}</span>
  <span class="lc-cost num">${r.cost > 0 ? money(r.cost) : '<span class="muted">–</span>'}</span>
</div>`;
    }).join('');
    return `<div class="lgroup"><div class="lgroup-head">${icon(g.state)}${h(g.title)}<span class="n">${g.count}</span></div>${rows}</div>`;
  }).join('');
  return `<div class="list-view"><div class="lrow lhead">${head}</div>${groups}</div>`;
}

// The Timeline view (columns.js timeline()). Positions are percentages in
// data attributes; place() sets them through CSSOM, as the CSP wants.
const clock = (ms) => new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
const dur = (ms) => (ms < 3_600_000 ? `${Math.max(1, Math.round(ms / 60_000))}m` : `${(ms / 3_600_000).toFixed(1)}h`);
const LEGEND = [['o-run', 'Working'], ['o-done', 'Done'], ['o-failed', 'Failed'], ['o-asked', 'Waiting on you'], ['o-letgo', 'Let go']];

function bar(b, m) {
  const sel = m.ui.panel?.kind === 'task' && m.ui.panel.id === b.id ? ' sel' : '';
  const ran = (b.end ?? m.now) - b.start;
  const rows = [
    ['Started', clock(b.start)],
    [b.end ? 'Ran for' : 'Running', `${dur(ran)}${b.end ? ` · ${b.words}` : ''}`],
    b.outcome === 'blocked' && [b.wait_end ? 'Waited on you' : 'Waiting on you', dur((b.wait_end ?? m.now) - b.end)],
    b.retry_of && ['Retry of', `<span class="mono">${h(b.retry_of)}</span>`],
    b.cost > 0 && ['Cost', money(b.cost)],
  ].filter(Boolean).map(([k, v]) => `<div class="r"><span>${k}</span><b>${v}</b></div>`).join('');
  const work = b.outcome === 'blocked' ? `<i class="work" data-w="${(b.work * 100).toFixed(2)}"></i>` : '';
  const flip = b.left > 62 ? ' flip' : '';
  return `<div class="bw${flip}" data-x="${b.left.toFixed(3)}" data-w="${b.width.toFixed(3)}">
  <div class="bar ${b.cls}${sel}" data-act="open" data-id="${h(b.id)}" role="button" tabindex="0" aria-label="${h(b.title)}, ${h(b.words)}">${work}<span class="bl"><span class="mono">${h(b.short)}</span> ${h(b.title)}</span></div>
  <div class="tip" role="tooltip"><div class="mono muted">${h(b.short)}</div><div class="tt">${h(b.title)}</div>${rows}</div>
</div>`;
}

function timelineView(m) {
  const tl = m.timeline;
  const spans = m.spans.map((x) => `<button class="${x.key === tl.span ? 'on' : ''}" data-act="span" data-page="${x.key}">${x.key}</button>`).join('');
  const legend = LEGEND.map(([c, w]) => `<span class="lg"><i class="${c}"></i>${w}</span>`).join('');
  // A time mark right next to "now" would sit under its badge: drop its label.
  const marks = tl.marks.map((k) => `<div class="tk" data-x="${k.left.toFixed(3)}">${Math.abs(k.left - tl.now) < 5 ? '' : `<span>${clock(k.at)}</span>`}</div>`).join('');
  const grid = tl.marks.map((k) => `<div class="g" data-x="${k.left.toFixed(3)}"></div>`).join('');
  const lanes = tl.lanes.map((l) => `<div class="lane"><div class="who">${avatar(l.profile, m.colour(l.pool))}<span class="nm">${h(l.profile)}</span><span class="pl">${h(l.pool || 'pool unknown')}</span></div><div class="track">${l.bars.map((b) => bar(b, m)).join('')}</div></div>`).join('');
  const none = tl.lanes.length ? '' : '<div class="empty tl-empty">No worker held a task in this window</div>';
  const pills = [tl.ready && `<span class="pill">${icon('ready')}${tl.ready} ready</span>`, tl.waiting && `<span class="pill">${icon('waiting')}${tl.waiting} waiting on tasks</span>`].filter(Boolean).join('');
  return `<div class="tl">
<div class="tl-bar"><span class="seg">${spans}</span><span class="range">${clock(tl.start)} to ${clock(tl.end)}</span><span class="legend">${legend}</span></div>
<div class="axis"><div class="ticks">${marks}</div></div>
<div class="lanes"><div class="grid">${grid}<div class="now" data-x="${tl.now.toFixed(3)}"><span>now</span></div></div>${lanes}${none}</div>
${pills ? `<div class="unsched">Not started yet: ${pills}</div>` : ''}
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

// "· $5.40 today", from /v1/stats as in 20.7.
function sum(m) {
  const t = m.stats?.total;
  return t ? `${money(t.usage.cost_usd)} today` : '';
}

function strip(m) {
  const last = m.recent.slice(-2).reverse();
  const items = last
    .map((e) => `<span class="pos">#${e.position}</span><span><b>${h(e.words.who)}</b> ${h(e.words.text)}</span>`)
    .join('');
  return `${items}<span class="where">${h(location.host)} · head #${m.head.toLocaleString()}</span>`;
}

function kv(rows) {
  return `<dl class="kv">${rows.filter(Boolean).map(([k, v]) => `<dt>${h(k)}</dt><dd>${v}</dd>`).join('')}</dl>`;
}

function taskLink(m, id) {
  const t = m.task(id);
  if (!t) return `<span class="mono">${h(m.short(id))}</span>`;
  return `<button class="row" data-act="open" data-id="${h(id)}">${icon(t.state)}<span class="mono muted">${h(m.short(id))}</span>${h(t.title)}</button>`;
}

function panel(m) {
  const p = m.ui.panel;
  const head = (label) => `<div class="p-head">${label}<button class="x" data-act="close" aria-label="Close">${line('x')}</button></div>`;
  if (p.kind === 'task') {
    const t = m.task(p.id);
    if (!t) return head('Task') + '<p class="muted">Not on this board.</p>';
    const c = m.card(t);
    const w = c.worker ? m.workers.get(c.worker) : null;
    const hist = [...t.history].reverse().slice(0, 50)
      .map((e) => `<div><span class="pos">#${e.position}</span><span>${h(e.type)}</span><span class="when">${h((e.actor || '').split(' via ')[0])} · ${ago(e.at, m.now)}</span></div>`)
      .join('');
    return `${head(idChip(t.id, t.id))}
<h2>${h(t.title || '(untitled)')}</h2>
${kv([
      ['State', `${icon(t.state)} ${h(t.state)}`],
      ['Channel', h(t.channel)],
      ['Worker', c.worker ? `${h(c.worker)}${w?.pool ? ` · ${h(w.pool)}` : ' · pool unknown'}${w?.model ? ` · ${h(w.model)}` : ''}` : '<span class="muted">nobody</span>'],
      c.lease && ['Lease', `${left(c.lease.left_ms)} left`],
      ['Attempts', String(t.attempts)],
      ['Cost', money(t.cost)],
      ['Created', `${h(t.owner)} · ${ago(t.created_at, m.now)}`],
      t.replaces && ['Retry of', taskLink(m, t.replaces)],
      t.replaced_by && ['Retried as', taskLink(m, t.replaced_by)],
    ])}
${t.question && t.state === 'blocked' ? `<h3>Question</h3><div class="reason">${h(t.question)}</div>` : ''}
${t.reason ? `<h3>Reason</h3><div class="reason">${h(t.reason)}</div>` : ''}
${c.waits_for.length ? `<h3>Waits for</h3><div class="list">${c.waits_for.map((id) => taskLink(m, id)).join('')}</div>` : ''}
${c.waited_by.length ? `<h3>Waited on by</h3><div class="list">${c.waited_by.map((id) => taskLink(m, id)).join('')}</div>` : ''}
<h3>History</h3><div class="hist">${hist}</div>`;
  }
  if (p.kind === 'workers') {
    const busy = m.busy;
    const rows = [...m.workers.values()].sort((a, b) => a.profile.localeCompare(b.profile))
      .map((w) => `<div class="row"><span class="av ${m.colour(w.pool)}">${h(initials(w.profile))}</span>${h(w.profile)}<span class="end">${h(w.pool || 'pool unknown')}${w.model ? ' · ' + h(w.model) : ''}${busy.has(w.profile) ? ' · busy' : ''}</span></div>`)
      .join('');
    return `${head('Workers')}<h2>Workers seen</h2><div class="list">${rows || '<p class="muted">None yet.</p>'}</div>`;
  }
  return '';
}

// Cards that moved slide to their new place. Only in-between frames: what
// the page shows is already final.
function rects(root) {
  const out = new Map();
  for (const el of root.querySelectorAll('.card[data-id]')) out.set(el.dataset.id, el.getBoundingClientRect());
  return out;
}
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
  set('sum', m.overview ? '' : sum(m));
  set('views', m.overview ? '' : views(m));
  $('views').hidden = !!m.overview;

  const board = $('board');
  const focused = document.activeElement?.closest?.('.card')?.dataset.id;
  const before = still() ? null : rects(board);
  const over = !!m.overview;
  board.classList.toggle('as-overview', over);
  board.classList.toggle('as-list', !over && m.ui.view === 'list');
  board.classList.toggle('as-timeline', !over && m.ui.view === 'timeline');
  const html = over ? overviewView(m)
    : m.ui.view === 'list' ? listView(m)
    : m.ui.view === 'timeline' ? timelineView(m)
    : m.columns.map((c) => column(c, m)).join('');
  const changed = set('board', html);
  if (changed && (over || m.ui.view === 'timeline')) place(board);
  tick(m.now);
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
  if (changed && focused) board.querySelector(`.card[data-id="${CSS.escape(focused)}"]`)?.focus({ preventScroll: true });
  if (m.hover) highlight(m.hover.self, m.hover.links);

  set('strip', strip(m));
  const pan = $('panel');
  pan.hidden = !m.ui.panel;
  if (m.ui.panel) set('panel', panel(m));
}

// Lease bars move once a second without a full render (20.5). They only
// show time passing: a card leaves In progress only on a LeaseExpired event.
export function tick(now) {
  for (const el of document.querySelectorAll('.lease[data-end]')) {
    const start = Number(el.dataset.start);
    const end = Number(el.dataset.end);
    const frac = Math.max(0, Math.min(1, (end - now) / Math.max(1, end - start)));
    el.firstElementChild.style.setProperty('--p', frac.toFixed(4));
    el.classList.toggle('low', frac < 0.2);
    el.title = `lease: ${left(Math.max(0, end - now))} left`;
  }
}

// Only touch a region when its HTML changed, so an open menu or a hover
// survives a redraw.
const last = new Map();
function set(id, html) {
  if (last.get(id) === html) return false;
  last.set(id, html);
  $(id).innerHTML = html;
  return true;
}

export function highlight(self, links) {
  const board = $('board');
  board.classList.toggle('hovering', !!self);
  for (const el of board.querySelectorAll('.card')) {
    el.classList.toggle('hl', !!self && links.includes(el.dataset.id));
    el.classList.toggle('hl-self', el.dataset.id === self);
  }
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
    if (el.dataset.act === 'copy') { copy(el); return; } // only the clipboard changes
    const { act, id, page, pool, state, project } = el.dataset;
    dispatch({ type: act, id, page, pool, state, project });
  });
  document.addEventListener('change', (ev) => {
    const el = ev.target.closest('select[data-act]');
    if (el) dispatch({ type: el.dataset.act, value: el.value || null });
  });
  $('theme').addEventListener('click', () => dispatch({ type: 'theme' }));
  document.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape') dispatch({ type: 'close' });
    const row = ev.target.closest?.('.lrow[data-act], .bar[data-act]');
    if (row && ev.target === row && (ev.key === 'Enter' || ev.key === ' ')) {
      ev.preventDefault();
      dispatch({ type: 'open', id: row.dataset.id });
    }
  });
  const board = $('board');
  board.addEventListener('mouseover', (ev) => {
    const el = ev.target.closest('.card');
    dispatch({ type: 'hover', id: el ? el.dataset.id : null });
  });
  board.addEventListener('mouseleave', () => dispatch({ type: 'hover', id: null }));
  board.addEventListener('focusin', (ev) => {
    const el = ev.target.closest('.card');
    if (el) dispatch({ type: 'hover', id: el.dataset.id });
  });
}

