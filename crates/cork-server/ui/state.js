// The board's state, folded from the event log (HANDOFF 20.2, 14.1).
// No DOM here: the same events always give the same state, so Node can
// test it. The rules mirror `Task::apply` in cork-core.

export function empty() {
  return {
    head: 0,
    tasks: new Map(), // id -> task
    workers: new Map(), // profile -> { profile, pool, model, tier, project, seen_at, costs: [{ at, cost }] }
    fleets: new Map(), // fleet name -> { up, at, project, team, pools: [{ name, model, workers, paused }] }
    titles: new Map(), // thread id -> first line of its root message
    briefs: new Map(), // thread id -> the root message in full (a task's prompt)
    recent: [], // the last few events, newest last, for the event strip
  };
}

const RECENT = 40;

function task(s, id) {
  let t = s.tasks.get(id);
  if (!t) {
    // An event for a task we never saw created (a log that starts mid-way).
    t = blank(id);
    s.tasks.set(id, t);
  }
  return t;
}

function blank(id) {
  return {
    id,
    title: '',
    brief: '', // the root message in full: the task's prompt
    channel: '',
    owner: '',
    state: 'ready',
    created_at: 0,
    created_position: 0,
    updated_at: 0,
    depends_on: [],
    replaces: null,
    replaced_by: null,
    labels: {}, // key -> value, as posted (`feature=...` groups tasks, 27.11)
    result: null,
    notes: [], // replies in the task's thread, oldest first: { position, at, by, text }
    claim: null, // { claim_id, profile, person, claimed_at, expires_at }
    attempts: 0,
    question: null,
    options: [], // suggested answers to the question (27.10)
    asked_by: null,
    asked_at: null,
    reason: null,
    completed_at: null,
    completed_by: null,
    cost: 0,
    history: [], // { position, type, at, actor, by, text }
    // Each time a worker held it, for the Timeline: { profile, start, end,
    // outcome, wait_end }. end is null while it runs; wait_end is when a
    // question was answered (null while it waits on a person).
    runs: [],
  };
}

function idOf(e) {
  return e.stream.startsWith('task:') ? e.stream.slice(5) : null;
}

function labels(e) {
  // The envelope carries labels as [[k, v]]; a message's own data as {k: v}.
  const out = {};
  for (const [k, v] of e.labels || []) out[k] = v;
  return out;
}

function who(holder) {
  return holder ? holder.profile || holder.person : null;
}

// Apply one event. Returns the same state, changed in place, so a page can
// fold thousands of events without copying.
export function apply(s, e) {
  if (e.position <= s.head) return s; // seen already: replays are harmless
  s.head = e.position;
  s.recent.push(e);
  if (s.recent.length > RECENT) s.recent.shift();

  if (e.type === 'MessagePosted') {
    message(s, e);
    return s;
  }
  const id = idOf(e);
  if (!id) return s;
  const t = task(s, id);
  const d = e.data || {};
  t.updated_at = e.at;
  // What a person would read about the event: the question, reason or result.
  const said = d.question || d.reason || d.result || d.note || null;
  // `by` is the worker the event is about: who claimed it, or who held it.
  const by = e.type === 'TaskClaimed' ? who(d.holder) : t.claim ? t.claim.profile : null;
  t.history.push({ position: e.position, type: e.type, at: e.at, actor: e.actor, by, ...(said ? { text: String(said) } : {}) });

  switch (e.type) {
    case 'TaskCreated':
      t.title = s.titles.get(id) || t.title;
      t.brief = s.briefs.get(id) || t.brief;
      t.channel = d.channel || e.channel || '';
      t.owner = d.owner || '';
      t.created_at = e.at;
      t.created_position = e.position;
      t.depends_on = d.depends_on || [];
      t.labels = d.labels || {};
      t.replaces = d.replaces || null;
      t.state = (d.open_dependencies || []).length ? 'waiting' : 'ready';
      if (t.replaces) task(s, t.replaces).replaced_by = id;
      break;
    case 'TaskClaimed':
      t.state = 'claimed';
      t.attempts = d.attempt || t.attempts + 1;
      t.claim = {
        claim_id: d.claim_id,
        profile: who(d.holder),
        person: d.holder ? d.holder.person : null,
        claimed_at: e.at,
        expires_at: d.expires_at,
      };
      seen(s, t.claim.profile, e.at);
      t.runs.push({ profile: t.claim.profile, start: e.at, end: null, outcome: 'running', wait_end: null });
      break;
    case 'LeaseRenewed':
      if (t.claim) t.claim.expires_at = d.expires_at;
      break;
    case 'LeaseExpired':
      endRun(t, e.at, 'expired');
      t.claim = null;
      t.state = 'ready';
      break;
    case 'TaskReleased':
      endRun(t, e.at, 'released');
      t.claim = null;
      t.state = 'ready';
      t.attempts = Math.max(0, t.attempts - 1);
      break;
    case 'TaskCompleted':
      t.completed_by = t.claim ? t.claim.profile : null;
      t.completed_at = e.at;
      t.result = d.result || null;
      endRun(t, e.at, 'completed');
      t.claim = null;
      t.state = 'completed';
      break;
    case 'TaskFailed':
      endRun(t, e.at, 'failed');
      t.claim = null;
      t.state = 'failed';
      t.reason = d.reason || null;
      break;
    case 'TaskBlocked':
      t.asked_by = t.claim ? t.claim.profile : e.actor;
      t.asked_at = e.at;
      endRun(t, e.at, 'blocked');
      t.claim = null;
      t.state = 'blocked';
      t.question = d.question || '';
      t.options = Array.isArray(d.options) ? d.options.map(String) : [];
      break;
    case 'TaskUnblocked': {
      const r = t.runs.at(-1);
      if (r && r.outcome === 'blocked' && r.wait_end === null) r.wait_end = e.at;
      t.state = 'ready';
      t.options = [];
      break;
    }
    case 'TaskCanceled':
      endRun(t, e.at, 'canceled');
      t.claim = null;
      t.state = 'canceled';
      t.reason = d.reason || null;
      break;
    case 'TaskReplaced':
      t.replaced_by = d.by;
      endRun(t, e.at, 'canceled');
      t.claim = null;
      if (t.state !== 'failed' && t.state !== 'canceled') t.state = 'canceled';
      break;
    case 'DependenciesMet':
      t.state = 'ready';
      break;
    case 'TaskReopened':
      t.state = (d.open_dependencies || []).length ? 'waiting' : 'ready';
      t.attempts = 0;
      t.completed_at = null;
      t.completed_by = null;
      t.result = null;
      t.reason = null;
      t.question = null;
      t.options = [];
      t.asked_by = null;
      t.asked_at = null;
      break;
    default:
      // DependencyFailed leaves the task waiting; unknown types are ignored
      // (clients ignore event types they do not know, 7.6).
      break;
  }
  return s;
}

// Close the run in progress, if any.
function endRun(t, at, outcome) {
  const r = t.runs.at(-1);
  if (r && r.end === null) {
    r.end = at;
    r.outcome = outcome;
  } else if (r && r.outcome === 'blocked' && r.wait_end === null) {
    r.wait_end = at; // canceled while it waited on a person
  }
}

function message(s, e) {
  const m = e.data || {};
  const tid = m.thread_id || e.thread_id;
  if ((m.labels || labels(e))['fleet.roster'] && m.data?.fleet) {
    roster(s, m.data, e.at);
    return;
  }
  // The root message of a task's thread is its title.
  if (m.id && m.id === tid) {
    s.titles.set(tid, firstLine(m.text));
    s.briefs.set(tid, String(m.text || ''));
    const t = s.tasks.get(tid);
    if (t) {
      t.title = firstLine(m.text);
      t.brief = String(m.text || '');
    }
    return;
  }
  const ls = m.labels || labels(e);
  if (ls.usage !== 'attempt' || !m.data) {
    // Any other reply in a task's thread is a note: from a person, the
    // lead or the worker (27.9).
    const t = s.tasks.get(tid);
    if (t && m.text) t.notes.push({ position: e.position, at: e.at, by: (e.actor || m.actor || '').split(' via ')[0], text: String(m.text) });
    return;
  }
  // A `usage=attempt` reply (18): cost for the task, pool and model for
  // the worker. Nothing is guessed from profile names.
  const u = m.data;
  const t = s.tasks.get(u.task || tid);
  if (t && typeof u.cost_usd === 'number') t.cost += u.cost_usd;
  const p = u.profile || (m.actor && m.actor.profile);
  if (p) {
    const w = seen(s, p, e.at);
    if (typeof u.cost_usd === 'number') w.costs.push({ at: e.at, cost: u.cost_usd });
    if (u.pool) w.pool = u.pool;
    if (u.model) w.model = u.model;
  }
}

// A fleet's roster in `cork/fleet` (`fleet.roster=up|down`): the pools it
// offers and its live workers. The latest one per fleet wins, so a pool
// shows as available while its fleet is up, idle or not.
function roster(s, r, at) {
  const pools = (r.pools || []).map((p) => ({
    name: String(p.name), model: p.model || null, tier: Number.isInteger(p.tier) ? p.tier : null,
    workers: (p.workers || []).map(String), paused: !!p.paused,
  }));
  // A team's roster names its project and team (HANDOFF 24.10).
  s.fleets.set(r.fleet, { up: r.up === true, at, project: r.project || null, team: r.team || null, pools });
  if (r.up !== true) return;
  for (const p of pools) {
    for (const profile of p.workers) {
      const w = seen(s, profile, at);
      w.pool = p.name;
      if (p.model) w.model = p.model;
      if (p.tier) w.tier = p.tier;
      if (r.project) w.project = r.project;
    }
  }
}

function seen(s, profile, at) {
  if (!profile) return null;
  let w = s.workers.get(profile);
  if (!w) {
    w = { profile, pool: null, model: null, tier: null, project: null, seen_at: at, costs: [] };
    s.workers.set(profile, w);
  }
  w.seen_at = Math.max(w.seen_at, at);
  return w;
}

function firstLine(text) {
  const l = String(text || '').split('\n')[0].trim();
  return l.length > 140 ? l.slice(0, 139) + '…' : l;
}

// Fold a whole list of events.
export function fold(events, s = empty()) {
  for (const e of events) apply(s, e);
  return s;
}

// The task a declared id resolves to now: follow `replaced_by` (6.8.3).
export function head(s, id) {
  let t = s.tasks.get(id);
  const seenIds = new Set();
  while (t && t.replaced_by && !seenIds.has(t.id)) {
    seenIds.add(t.id);
    const next = s.tasks.get(t.replaced_by);
    if (!next) break;
    t = next;
  }
  return t || null;
}

// Tasks whose dependencies resolve to `id`.
export function dependents(s, id) {
  const out = [];
  for (const t of s.tasks.values()) {
    if (t.depends_on.some((d) => head(s, d)?.id === id)) out.push(t);
  }
  return out;
}

// A short id for display: the last four characters of the ULID.
export function short(id) {
  return String(id).slice(-4).toUpperCase();
}
