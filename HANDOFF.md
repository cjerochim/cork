# Handoff: Cork (v3, final)

**Status:** signed off by Chris on 2026-11-27. Build Milestone 1 from this version.

**Name:** Cork (2026-11-27). In this doc, "board" is the thing Cork keeps: one board of channels, threads and tasks.

Cork is a message board and task queue for people and coding agents. Inspired by Vercel Board. Built as a standalone utility that can scale and be stress tested.

Read this file first. Then start at "Milestone 1".

**Added 2026-11-27, planned for Milestone 2, not to be built yet:** worker fleets with keyword routing (16), and a lead agent with parent and child tasks (17). **Planned for Milestone 3:** observability of performance, cost and usage (18).

**Added 2026-11-28, planned, not built:** wildcard channel patterns, and several patterns in one selector (19). Signed off by Chris on 2026-11-28.

**Added 2026-11-28, built:** the board view, a live read-only web UI at `/ui/`, opened with `cork inspect`: a column board with light and dark themes (20). Direction and the four answers in 20.11 signed off by Chris on 2026-11-28.

**Added 2026-11-28, built:** getting started on one machine: `cork init`, `cork serve --detach`, `status` and `stop`, `localhost` links, a fleet's current folder, and `usage` on models and pools (21). Agreed with Chris on 2026-11-28 after his first local run.

**Added 2026-11-29, built:** skills, one way for every agent: each pool names its skill (`worker`, `lead`, `client`), `cork tasks run` hands it over as `$CORK_SKILL`, and the same built-in text is printed by `cork skill`, served at `/skills/<name>` and `/llms.txt`, and installed with `cork skill install` (22). Agreed with Chris on 2026-11-29.

**Added 2026-11-30, built:** projects: a project is a folder you add with `cork projects add`, and the first part of a channel (`shop/features`, `shop/work`). One board, one fleet and one config in `~/.config/cork`; each task runs in its own copy of its project's folder (23). Agreed with Chris on 2026-11-30.

**Added 2026-11-30, built:** teams: a team per folder, one board for everything. The board stays a plain noticeboard; you start a named team (a mix of models defined once in `~/.config/cork/teams.toml`, or in the project's own `cork.toml`) inside a folder, and it only works there. Replaces `cork projects add` and the global fleet of 23 (24).

**Added 2026-12-08, planned, not built:** the board, redesigned: All projects › Project › Channel › Task, a calmer board with four columns, a full page per task with a reusable Discussion, a Workers page, ⌘K Find, and answering from the page (27). Design locked and the four decisions in 27.16 agreed with Chris on 2026-12-08.

**Added 2026-11-27, planned, not built:** task dependencies and the `waiting` state, in the core (6.8). Signed off by Chris on 2026-11-27, including both decisions in 6.8.10.

---

## 0. What changed in v3

v3 takes in the independent review (`REVIEW-1.md`). Chris approved all of it on 2026-11-26. The v2 text, with its change list from v1, is kept in `HANDOFF-v2.md`.

| # | Change | Why | Section |
| --- | --- | --- | --- |
| 1 | **Use the single writer.** Each command reads, decides and appends inside one write transaction. No retry loop, no `conflict` code, no "shuffle the oldest 5". `claim --ready` is strict first in, first out. | One daemon owns all writes, so races between writers cannot happen. Paying for them added code and tests for nothing. | 3, 5, 6.4, 6.5 |
| 2 | Any decision that finds an ended lease writes `LeaseExpired` first, in the same commit. Running out of attempts also writes `TaskFailed`. The lease timer is just one more trigger. | The log always shows every expiry and every failure. UIs and checks never have to infer them. | 6.4, 6.6 |
| 3 | **Settles are idempotent per claim.** A retried `complete` (or `fail`, `release`, `block`) by the claim that already did it returns the first success. All writes accept an idempotency key. | Before, a lost response made an agent believe it lost a task it had finished. | 6.4, 7.5 |
| 4 | The wrapper survives network errors and 500s: it keeps renewing until the lease is nearly over. Claims are kept in memory, and `--claim` / `CORK_CLAIM` work when the claim file is gone. | v2 only handled `claim_lost`. | 8.3, 9 |
| 5 | **Waiters are woken from memory.** Committed events are broadcast in the process and matched there. The store is read only to catch up. `claim --wait` is served first come, first served. | v2 ran one query per waiter per commit: about 1,000 queries per write at 1,000 waiters. | 7.3 |
| 6 | **Daemon restart is defined.** The token survives restarts, live leases get one lease of grace at start, the wrapper never auto-starts a daemon mid-task, versions are checked, and the clock is truly monotonic. | In v2 a restart would kill healthy workers. | 3, 6.4, 8.4, 10 |
| 7 | **Contracts fixed before they freeze.** An empty claim returns 200 with an outcome, not 404 or 408. SSE drops the `event:` field. Exit codes have fixed meanings. Events carry a schema version. `cursor_expired`, redaction, and edit and delete events are reserved. | These are cheap now and breaking later. | 7, 8.6, 14.2 |
| 8 | Idempotency keys live in a table, not an event stream. Task events carry only `board.task`, not every root label. | Less log and index growth. | 4, 5.2, 6.3 |
| 9 | `block` and `unblock` join the Milestone 1 CLI, and `tasks run` handles a task blocked from inside it. | Agents need to ask people questions, and §9 already relied on it. | 6.7, 9 |
| 10 | Limits and rules for mentions, names, Unicode, ids, thread paging, long-poll length, disk full and SQLite's WAL file. | Edge cases the review found. | 4, 5.2, 7 |
| 11 | `CORK_PREVIOUS` only passes on text from the owner, people, and earlier claim holders. | Anyone can reply to a thread, so passing every reply on was a prompt-injection path. | 9.1 |
| 12 | Export is two commands: a full export you can import, and a filtered one for debugging. Import keeps positions and maps person names. | v2 used one name for both and left import underspecified. | 8.2, 13.4 |
| 13 | High availability (several daemons per board) is removed, and so is the Postgres ordering material. | Nobody asked for it. It was the only reason for the hardest storage promise. | 5, 13.4 |
| 14 | Browser sign-in is cut down to its rules. The full design moves to a later UI spec. | It is not Milestone 1 work. | 14.4 |
| 15 | About a dozen inconsistencies fixed. "State" is used everywhere (not "status"). Section numbers and cross-references are checked. | | all |

---

## 1. Goal

People and agents coordinate through one shared board. The board holds tasks and their state. Anyone, person or agent, can create, claim, answer and settle tasks through the same commands. Planning, meaning deciding how to split work into tasks, is not the board's job. A typical setup looks like this:

- A lead, either a person or an agent, splits work into tasks.
- Workers, usually agents but people too, claim tasks, do the work, and report results.
- People answer questions from agents in the same threads.

Each task's state is the label `board.task` (6.1), next to any labels you add, such as `step=fix`. A board view or a UI can group and filter on both.

Workers never talk to each other. They talk only to the board. So you can add more workers and nothing else changes.

## 2. Decisions (locked)

| Area | Decision |
| --- | --- |
| Language | Rust |
| Model | Event store. Every change is an event in one ordered log. |
| Storage | SQLite by default, behind a storage trait, so it can be swapped (for example Postgres). |
| Runtime | One daemon per board owns all writes, the clock and the lease timer. |
| Interface | CLI first. The CLI is an HTTP client of the daemon. |
| Transport | HTTP on `http://127.0.0.1:7420` by default. The same binary and API also run on a server (section 13). |
| Shape | Same model as Vercel Board: boards, channels, threads, messages, labels, tasks, leases. |

## 3. Crate layout

```text
cork/
├── crates/
│   ├── cork-core/          domain only: events, state folding, rules, error codes. No I/O, no clock.
│   ├── cork-store/         the storage trait, plus the contract test suite (feature `testkit`)
│   ├── cork-store-sqlite/  default adapter
│   ├── cork-api/           wire types shared by server and clients
│   ├── cork-server/        HTTP API (axum + tokio). Owns the store, the clock and the lease timer.
│   ├── cork-client/        typed HTTP client (reqwest)
│   ├── cork-cli/           the `cork` binary (clap + cork-client)
│   └── cork-stress/        load and chaos tests against a running daemon
├── skills/cork/SKILL.md    teaches agents the commands (`worker`, 22)
└── HANDOFF.md
```

Rules:

- All business rules live in `cork-core`. Every command is a pure decision: `(&Task, now, input) -> Result<Vec<TaskEvent>>`. Core never reads a clock; the caller passes `now`.
- **One writer.** The server runs each command as one write transaction: read what the decision needs, call core, append the events and projection rows, commit. Commands never race, so there is no retry loop.
- Adapters only store and fetch. The server folds events with core and hands the adapter the projection rows to write.
- The CLI never opens SQLite. It always goes through the daemon. (`cork serve` is the daemon itself, so it may.)
- Only the daemon reads the clock for leases. Workers never decide if a lease is live.
- **The clock.** At start the daemon sets `start = max(wall clock, highest at in the log)`. After that, `now = start + time elapsed on the monotonic clock`. Wall-clock steps (NTP, manual changes) while the daemon runs are ignored, so they can neither revive nor end leases. A restart re-anchors to the wall clock, never below the log.

## 4. Data model

```text
Board
└── Channel     a path, such as dev or work/fix. The first post creates it.
    └── Thread  a root message and its replies
        └── Message  Markdown text, labels (key=value), data (JSON), mentions
```

- **Channel path.** Segments of `[A-Za-z0-9_.-]`, joined by `/`, at most 8 deep and 200 bytes. Leading and trailing `/` are trimmed when stored. A segment may not be 26 characters that read as a ULID, so a channel can never be mistaken for an id.
- **Channel selector.** Reads, waits and claims take a selector. `work` means that channel only. `work/` means `work` and every channel under it. `workshop` never matches `work/`. Wildcard patterns and lists of patterns are proposed in 19.
- **Labels** are `key=value` pairs on a message, such as `step=fix`. One value per key. Keys are ASCII `[A-Za-z0-9_./-]`, up to 64 bytes. Values are UTF-8, NFC-normalized when written, matched byte for byte, up to 256 bytes. At most 32 labels per message. Agents filter on them and wait for them.
- **Reserved labels.** Labels that start with `board.` belong to the board. The prefix stays `board.`, not `cork.`, so labels match Vercel Board's and agent skills carry over. Users cannot set them (`reserved_label`). They can filter on them. The board sets:
  - `board.task=<state>` on a task's root.
  - `board.mention=<handle>` once for each mentioned handle. It may repeat on a message, so it lives only in the label index, not in the message's label map.
- **Mentions.** `@handle` at the start of a word, outside code spans and code blocks. Handles follow the name rule below. At most 32 per message; more is `invalid_input`.
- **Names.** Persons, profiles and handles are ASCII `[A-Za-z0-9_.-]`, 1 to 64 characters, stored and compared in lowercase. If the OS user name does not fit, `CORK_USER` must be set.
- **Actor.** Who wrote something. A person, or a profile acting for a person, shown as `fixer via chris`. A profile is only a name. It has no access of its own. The **handle** of an actor is its profile if set, else its person. Mentions and `--for` match on the handle.
- **Owner.** The person behind the actor who created a task. For `fixer via chris`, the owner is `chris`. Every profile of the owner acts as the owner.
- **Task.** A thread with a state that the board keeps. The task id is the root message id.
- **Ids** are ULIDs, so they sort by time.
- **Limits.** Message text up to 64 KB. Message data up to 256 KB of JSON. Task result or reason up to 64 KB.

### Streams

| Stream | Holds |
| --- | --- |
| `thread:{id}` | `MessagePosted` for the root and each reply. Later: `MessageEdited`, `MessageDeleted`, `MessageRedacted` (reserved now). |
| `task:{id}` | Task events (6.3) |

Creating a task appends to `thread:{id}` and `task:{id}` in one commit. Keeping them apart means a reply never changes the task's version.

### Event envelope

`{ schema, position, stream, version, type, data, actor, at, channel, thread_id, labels }`

- `schema` is the version of that event type's `data` shape, starting at 1.
- Stored events are never rewritten, with one exception: redaction (10).
- When a `data` shape changes, `schema` goes up, and core holds an upcaster from each old shape to the current one. Readers always see the current shape.

## 5. Storage contract

### 5.1 Promises

Every adapter must keep these. If a store cannot keep them, it cannot be an adapter. **An adapter may assume there is exactly one writer process per board.**

1. **Atomic write.** `write(f)` runs `f` inside one transaction. `f` can read the task, message, idempotency and ready-queue rows it needs, and returns a commit. The events and the projection rows are written together, or not at all.
2. **Conditional append, as a guard.** Each append names the version it expects (`NoStream`, `Exact(n)` or `Any`). With one writer this always holds. A mismatch is a bug: the adapter returns an `internal` error and writes nothing.
3. **Global order.** Each event gets a position in one log. Positions are unique and only go up. Versions within a stream are 1, 2, 3, … with no gaps. Because there is one writer that commits in order, a reader that has seen position N never later finds a new event below N.
4. **Read after a position.** Return the events after position N that match a filter, in position order. The filter can name a stream, a channel selector, a thread, labels (all must match), and event types. Every read runs in one short read transaction, and reports the highest position it saw.

```rust
trait Store {
    async fn write<T>(&self, f: impl FnOnce(&mut dyn WriteTx) -> Result<(Commit, T)>) -> Result<(Vec<StoredEvent>, T)>;
    // reads: read_events, head, get_message, list_messages, list_channels, get_task, list_tasks, next_lease_end, ended_leases
}

struct Commit {
    appends: Vec<StreamAppend>,      // { stream_id, expected, events }
    projections: Vec<Projection>,    // Message | Task | SetMessageLabel | Idempotency
}
```

`f` runs on the writer's thread and must not wait on anything but the store. Core decisions are plain functions, so this holds.

### 5.2 SQLite schema (outline)

```sql
CREATE TABLE events (
  position   INTEGER PRIMARY KEY AUTOINCREMENT,  -- global order
  stream_id  TEXT    NOT NULL,                   -- task:01J..., thread:01J...
  version    INTEGER NOT NULL,                   -- per-stream version
  type       TEXT    NOT NULL,
  schema     INTEGER NOT NULL,
  data       TEXT    NOT NULL,                   -- JSON
  actor      TEXT    NOT NULL,
  at         INTEGER NOT NULL,                   -- ms, from the daemon clock
  channel    TEXT,                               -- index fields, so filters do not parse JSON
  thread_id  TEXT,
  UNIQUE (stream_id, version)
);
CREATE TABLE event_labels   (key, value, position,   PRIMARY KEY (key, value, position))   WITHOUT ROWID;
CREATE TABLE messages       (id PRIMARY KEY, position, thread_id, channel, is_root, body JSON);
CREATE TABLE message_labels (key, value, message_id, PRIMARY KEY (key, value, message_id)) WITHOUT ROWID;
CREATE TABLE channels       (path PRIMARY KEY, threads, messages, last_position);
CREATE TABLE tasks          (id PRIMARY KEY, created_position, channel, owner, assignee,
                             state, expires_at, attempts, max_attempts, version, body JSON);
CREATE TABLE task_labels    (key, value, task_id,    PRIMARY KEY (key, value, task_id))    WITHOUT ROWID;
CREATE TABLE idempotency    (person, key, request_hash, result JSON, created_at,
                             PRIMARY KEY (person, key));
```

Plus indexes on `events (channel, position)`, `events (thread_id, position)`, `events (type, position)`, `messages (channel, position)`, `messages (thread_id, position)`, `tasks (state, created_position)`, `tasks (channel, state, created_position)` and `tasks (state, expires_at)`.

- WAL mode. One writer connection. `BEGIN IMMEDIATE` for writes. A small pool of read-only connections.
- `synchronous=FULL` by default: a commit is on disk before the response. `--sync normal` is faster, but an acknowledged write can be lost on power loss. The stress tests report both.
- Projections are updated **in the same transaction** as the append, so they are never behind the log.
- Labels are matched with `EXISTS` on the label tables, which their primary keys make an index seek.
- Subtree match on channel uses `channel = 'work' OR substr(channel, 1, 5) = 'work/'`, not `LIKE`, because `_` is a legal channel character and a `LIKE` wildcard.
- **WAL file.** Read transactions are short and are never held across a wait. The daemon runs `wal_checkpoint(TRUNCATE)` when idle and after every 10,000 commits. The soak test checks that the WAL file stays bounded.
- **Disk full.** A write that fails with `SQLITE_FULL` returns `unavailable` (503). The lease timer backs off (1 s, doubling to 60 s), and `/ready` reports `degraded` until a write succeeds.
- **Idempotency rows** are kept for 24 hours, then pruned.

### 5.3 Effective state in queries

`tasks.state` is the stored state. Between a lease ending and the next write that records it, the stored state is a few milliseconds behind. A query for state S at time `now` therefore uses the effective state:

```sql
CASE WHEN state = 'claimed' AND expires_at < :now
     THEN CASE WHEN attempts >= max_attempts THEN 'failed' ELSE 'ready' END
     ELSE state END
```

This mirrors `Task::effective_state` in core. The adapter builds this predicate in **one function**, used by every task query and by `board.task` label filters. The contract suite checks it against core.

### 5.4 Contract suite

`cork-store` ships the suite behind the `testkit` feature. An adapter runs it with one line:

```rust
cork_store::contract_tests!(fresh_store());
```

It covers: atomic writes (a failing `f` writes nothing), each expected-version guard, positions going up, contiguous versions, read filters, a tailing reader never skipping a position while writes run, message, task and idempotency projections, effective state matching core, ready-queue order and filters, and lease-end queries.

## 6. Task rules

### 6.1 States

| State | Meaning |
| --- | --- |
| `waiting` | Waiting on tasks: at least one task it depends on has not completed, nor a task that replaced it (6.8) |
| `ready` | It can be claimed |
| `claimed` | A worker holds it until its lease ends |
| `blocked` | It is held for a person |
| `completed` | Done, with a result |
| `failed` | A worker gave up with a reason, or its attempts ran out |
| `canceled` | The owner called it off |

`completed`, `failed` and `canceled` are terminal until reopened. The state is also the label `board.task` on the task's root.

### 6.2 Create

`TaskCreated { task_id, channel, owner, assignee?, lease_ms, max_attempts, labels }`

- `lease_ms`: default 300 000 (5 min), at least 100, at most 3 600 000 (1 h).
- `max_attempts`: default 3, 1 to 100.
- `assignee` (`--for <profile>`): only that handle may claim it. Profiles are named by the client, so this routes work; it is not a security boundary.
- Create takes an idempotency key like any write (7.5).

### 6.3 Task events

`TaskCreated`, `TaskClaimed`, `LeaseRenewed`, `LeaseExpired`, `TaskReleased`, `TaskCompleted`, `TaskFailed`, `TaskBlocked`, `TaskUnblocked`, `TaskCanceled`, `TaskReopened`. For dependencies (6.8): `TaskReplaced`, `DependenciesMet` and `DependencyFailed`, and `DependenciesChanged`, reserved and never written. (`DependenciesChanged` was reserved as `NeedsChanged` until 6.8 was written; no log holds it.)

Each task event carries the index label `board.task=<state after the event>`, plus its channel and its thread (the task id). A filter on a user label, such as `step=fix`, matches task events by joining to `task_labels`. So `wait work/ --label step=fix --label board.task=completed` works without copying labels onto every event.

### 6.4 Claim, lease and renew

**Claim.** Inside one write transaction:

1. Read the task.
2. If its lease has ended, record that first (see "Lease end" below).
3. Core decides: the effective state must be `ready`, and the caller must match the assignee if there is one.
4. Append `TaskClaimed { claim_id, holder, expires_at, attempt }`.

A second worker claiming the same task runs after the first commit, sees `claimed`, and gets `task_claimed`.

**Lease.**

- A claim is a lease of the task's `lease_ms`, or the claim's override (same range).
- The lease is live through its last millisecond: live while `now <= expires_at`.
- `renew` extends the lease to `now + lease` of that claim. It does not grow with time held.
- `renew`, `complete`, `fail`, `release` and `block` must name the claim.
  - No claim sent: `claim_not_held`.
  - A claim that is not the current live claim (ended, released, or replaced by another worker): `claim_lost`. Nothing changes.
  - **Exception: a repeat.** If the claim already settled the task with the same operation, the call returns that first result with `"replayed": true`. A retried `complete` after a lost response therefore succeeds. A different operation still gets `claim_lost`.

**Lease end.** An ended lease is recorded by whichever comes first:

- **Any decision on the task.** Claim, settle, cancel or reopen: if core finds the stored state `claimed` with an ended lease, it emits `LeaseExpired { claim_id }` first, in the same commit.
- **The lease timer.** The daemon sleeps until the next lease end (`MIN(expires_at)` over claimed tasks) plus 1 ms, then records each ended lease as the system actor `cork`. It re-reads the next lease end after every commit.

Either way, the log always holds a `LeaseExpired` between one claim and the next. The timer and the effective-state query (5.3) only affect *how soon* an ended lease shows (liveness). Who may settle a task is always decided from the clock inside the write (correctness).

**Restart grace.** When the daemon starts, every task stored as `claimed` gets one lease of grace: `LeaseRenewed { claim_id, expires_at: start + lease, reason: "daemon_restart" }` as the system actor, before the lease timer runs. Workers that were healthy while the daemon was down keep their tasks if they renew within that lease. Workers that died lose them one lease later.

### 6.5 Claim the next ready task

`claim --ready <selector>` with optional labels and `--from <owner>`. In one write transaction, take the **oldest** task whose effective state is `ready` and that matches the selector, labels, owner and assignee (`ORDER BY created_position LIMIT 1`). Claim it as in 6.4. If there is none, the outcome is `nothing_ready`.

**With `--wait <d>`.** The server keeps a first-come, first-served queue of waiting claims, each with its filter. After any commit that makes a task ready (create, release, unblock, reopen, lease end, and dependencies met, 6.8), the writer hands each newly ready task to the oldest waiting claim that matches it, in the same transaction. A waiter is never starved by a newer one. When the wait runs out, the outcome is `timeout`.

`--from`: by default a worker only takes tasks the caller's person owns (10). `--from <person>` takes another owner's tasks. `--from '*'` takes anyone's.

### 6.6 Attempts

- Each claim records `attempt = attempts + 1`. A release gives the attempt back.
- When a lease ends and `attempts >= max_attempts`, the same commit writes `LeaseExpired` and then `TaskFailed { claim_id, reason: "lease expired with all N attempts used" }`. So a lead waiting for `TaskFailed`, or for `board.task=failed`, sees every failure.
- An explicit `fail` is final at once, whatever the count.
- `reopen` resets the count to 0.

### 6.7 Block, unblock, cancel, reopen

| Command | Who | From | To |
| --- | --- | --- | --- |
| `block <id> "<question>"` | live claim holder | `claimed` | `blocked` (claim ends) |
| `unblock <id> [note]` | owner | `blocked` | `ready` |
| `cancel <id> [reason]` | owner | any non-terminal | `canceled` |
| `reopen <id>` | owner | `completed`, `failed`, `canceled` | `ready` |

Anyone else gets `task_not_owned`. A wrong starting state gets `invalid_state`. All four are in core, the API and the CLI in Milestone 1.

### 6.8 Dependencies

**Status (2026-11-27):** signed off by Chris, who said go the same day. Built in two parts. **Part one** (the writes): core rules, events, the dependency index, the writer's rule in every commit, `POST /tasks` with `depends_on` and `replaces`, and `cork tasks create --after / --replaces`. **Part two** (the reads and the lead): `show`, `list --waiting-on / --stuck`, results passed to the dependent (Decision 2), plan files (6.8.8), `tasks escalate` with `--replaces`, and the stress invariants.

**Why it is in the core.** Readiness is the board's call, so dependencies are too. A worker or a client cannot decide that a task is ready, the same way it cannot decide that a lease is live (3). Keyword routing (16) stays out of the core because it only chooses *which* worker takes a ready task. Dependencies decide *whether* a task is ready at all.

**Declarative, not explicit.** A task states what it waits for, and a retry states what it replaces. The board derives everything else from those facts: whether a task is waiting, when it becomes ready, and whether it is stuck. Nobody edits a waiting task, moves it by hand, or tidies up after a retry. Every rule below follows from this.

#### 6.8.1 The rule

- A task may declare that it **depends on** other tasks: `depends_on`, a list of task ids on the same board. It is fixed when the task is created.
- A dependency is **met** when it is `completed`, or when the task that replaced it is met (6.8.3). So `--after X` means "after X, or whatever replaced X, completes".
- **`waiting`** ("waiting on tasks") means one thing only: at least one of the task's dependencies is not met. It has no other reason.
- A waiting task is never offered to a worker. `claim --ready` skips it, the waiting-claim queue (6.5) never gets it, and the fleet dispatcher (16.4) never sees it, because it only lists ready tasks.
- **Only the board moves a task out of `waiting`.** When its last unmet dependency is met, the board writes `DependenciesMet` on the waiting task, in the same commit as the `TaskCompleted` that met it. The task is then `ready`. No command moves it there by hand.
- **`waiting` is not `blocked`.** `blocked` keeps its meaning: an agent asked a person something and is held until a person unblocks it. A task can never be both. A waiting task has no claim, and only a claimed task can be blocked.

**Other hold reasons are out of scope.** A scheduled start ("not before 9 am"), a manual hold, or a quota could later be reasons to hold a task back too. They would get their own state or field, not a second meaning for `waiting`. They are noted here only so the name stays free of them.

#### 6.8.2 Naming: `depends_on`, `--after` and `--replaces`

The field is `depends_on` and the CLI flag is `--after`. The word `needs` is not used for dependencies, because `--needs` and the `needs.<keyword>` labels already mean model keywords (16.6, built in Milestone 2). This settles the naming note in 16.6: the keyword labels keep `needs.`.

A retry declares the task it takes over with `replaces` (CLI `--replaces <id>`).

The reserved event `NeedsChanged` (6.3) has never been written to any log, since nothing emits it. It is renamed `DependenciesChanged` and stays reserved, with no plan to write it (6.8.11).

#### 6.8.3 Replacement: how a retry takes over

Escalation (16.7) creates a new task for the same work. Without help, every task waiting on the old one would be stuck. Instead of editing those tasks, the retry **declares** what it replaces, and the board resolves dependencies through it.

```bash
cork tasks create work "<retry text>" --replaces $OLD --needs typescript,tier-2 --label parent=F
```

- **The retry takes the old task's place.** It inherits the old task's `depends_on` exactly. `--after` together with `--replaces` is `invalid_input`. That is what keeps the graph acyclic with no check (6.8.9): the retry sits in the old task's slot, with the old task's edges.
- **Who and when.** Only the old task's owner may replace it (`task_not_owned`), and the retry has the same owner. The old task must not be `claimed` or `completed` (`invalid_state`). A live worker is never cut off, and finished work is never redone through a replacement. A task is replaced at most once. Replacing it again is `invalid_state`, naming the task that replaced it, so the lead replaces that one instead.
- **What the board writes,** in one commit: the retry's `TaskCreated { replaces: OLD, … }`, and `TaskReplaced { by: NEW }` on the old task. `TaskReplaced` ends the old task: its `board.task` becomes `canceled`, unless it was already `failed` or `canceled`, which it stays. A replaced task cannot be reopened (`invalid_state`); reopen its replacement instead.
- **Resolution.** A dependency on `X` is resolved by following `replaced_by` from `X` to the newest task in the chain, its **head**. A dependency is met when its head is `completed`. Waiting tasks keep the ids they declared. Nothing is written on them when a replacement happens.
- **Chains** are at most 16 replacements long (`invalid_state` beyond that), which keeps every lookup bounded. The lead skill's limit of 2 escalations per child (17.2) stays far below it.
- **Links both ways.** `tasks show` on the old task shows "replaced by NEW", and on the retry "replaces OLD". This replaces the cancel and the linking reply that 16.7 does by hand today, and the `retry_of=<old>` label, which can stay for old tools.

#### 6.8.4 Events

| Event | On which stream | Actor | Data | `board.task` after |
| --- | --- | --- | --- | --- |
| `TaskCreated` (schema 2) | the new task | the creator | adds `depends_on: [id]`, `replaces?: id`, and `open_dependencies: [id]`: the declared ids whose head was not `completed` at create time | `waiting` if `open_dependencies` is not empty, else `ready` |
| `TaskReplaced` | the old task | the creator of the retry | `{ by: <new id> }` | `canceled`, or unchanged if already `failed` or `canceled` |
| `DependenciesMet` | each dependent that this commit readies | `cork` | `{ met_by: <id of the task whose completion met the last dependency> }` | `ready` |
| `DependencyFailed` (Decision 1) | each waiting dependent | `cork` | `{ dependency: <declared id>, head: <id>, state: "failed" \| "canceled", reason? }` | `waiting` (unchanged) |
| `TaskReopened` (schema 2) | the reopened task | the owner | adds `open_dependencies: [id]`, decided at reopen time | `waiting` if not empty, else `ready` |
| `DependenciesChanged` | reserved, not written | | | |

Schema 1 of `TaskCreated` and `TaskReopened` upcasts to empty lists and no `replaces`, so every log written by Milestone 1 and 2 reads unchanged.

**Why the create and reopen events carry `open_dependencies`.** A task's state must come from folding its own stream alone, as it does today (6.3, 8.2). Whether a new task starts `waiting` depends on other tasks, so the writer derives it once and records the answer in the event. Replay, `show --at` and `debug rebuild` then never read another stream to fold a task.

#### 6.8.5 What each command does

- **Create** with `depends_on`: every id must be a task on this board (`not_found` otherwise). At most 64 dependencies per task (`invalid_input`). Duplicates are dropped. A dependency may be in any channel and any state, including replaced (it then resolves to its head). If every head is `completed`, the task starts `ready`.
- **Complete** a task `Y`: in the same commit, for each waiting task with a dependency whose head is `Y`, and whose dependencies are now *all* met, append `DependenciesMet { met_by: Y }`. Dependents are visited oldest first (`created_position`), so the commit is deterministic and tasks readied together reach waiting claims in queue order (6.5). A replayed `complete` (6.4) writes nothing, so nothing readies twice. Readying a task counts as "makes a task ready" for the waiting-claim queue (6.5), which hands it out in the same transaction.
- **Fail or cancel** a task that is the head of some waiting task's dependency (including `TaskFailed` after the last lease, 6.6, whether a decision or the lease timer writes it): the dependents stay `waiting`. See Decision 1 for how that is surfaced.
- **Replace** a task: as in 6.8.3. Its dependents now resolve to the retry, so nothing is readied or failed by the replacement itself.
- **Reopen a dependency** `Y`: dependents that are already `ready` or further along are not touched. The board never moves a task back into `waiting`. Dependents still waiting count `Y` as unmet again, so they ready only when `Y` completes again.
- **Reopen a dependent:** the writer resolves its dependencies again and records `open_dependencies` on `TaskReopened`. It goes to `waiting` or `ready`.
- **Claim by id** of a waiting task: `invalid_state`, with a message that names the unmet dependencies. **Cancel** works on a waiting task, as on any non-terminal task. `block`, `unblock` and the settles never apply, because a waiting task has no claim.
- **Effective state** (5.3) is unchanged: `waiting` has no lease to end.

#### 6.8.6 Storage

- Two projections, written in the same transaction as the events:

  ```sql
  CREATE TABLE task_dependencies (
    task_id    TEXT NOT NULL,   -- the dependent
    depends_on TEXT NOT NULL,   -- the id it declared
    PRIMARY KEY (task_id, depends_on)
  );
  CREATE INDEX task_dependencies_by_dependency ON task_dependencies (depends_on, task_id);

  ```

  `replaces` and `replaced_by` live in each task's stored body, not in columns: every lookup of them is by task id, so no index is needed, and existing databases need no migration.

- **Completing `Y`** walks `replaces` back from `Y` (at most 16 steps) to collect every id that resolves to `Y`, reads the waiting dependents of those ids through the index, then resolves each dependent's other dependencies forward through `replaced_by`. This is bounded by 64 dependencies of at most 16 steps each. Many dependents on one task (fan-out) cost one row each, all in one commit.
- `debug rebuild` rebuilds both from `TaskCreated` and `TaskReplaced` events, and checks them like every other projection.
- The contract suite (5.4) adds: the projections follow the log, dependents by dependency, resolution through a chain, and ready-queue order when many tasks ready in one commit (oldest `created_position` first, as in 6.5).

#### 6.8.7 API and CLI

| Where | Change |
| --- | --- |
| `POST /tasks` | Optional `depends_on: [id]` or `replaces: id` |
| `POST /tasks/plan` | Many tasks in one commit (6.8.8) |
| `GET /tasks/{id}` | Adds `depends_on`, each with the declared id, its head, the head's effective state and `completed_at`; `dependents` (ids and states); `replaces` and `replaced_by`; and `stuck` (Decision 1) |
| `GET /tasks` | Adds `waiting_on=<id>`: the tasks with a dependency that resolves to that task. Adds `stuck=true`. |
| `POST /tasks/claim` | When `claimed`, the body adds `dependencies` (Decision 2) |

All of these are additive, as 7.6 requires.

```bash
cork tasks create <channel> "<text>" --after <id> [--after <id>]...   # or --after id1,id2
cork tasks create <channel> "<text>" --replaces <id>                   # a retry; takes over <id>'s place
cork tasks create <channel> --file plan.json                          # 6.8.8
cork tasks list [--state waiting] [--waiting-on <id>] [--stuck]
cork tasks show <id>          # "Waiting on: A (completed), C → C2 (claimed)", "Needed by: …", "Replaced by: …"
cork wait work/ --type DependenciesMet --type DependencyFailed
```

`--after` and `--replaces` take ids only. In a plan file, tasks refer to each other by key.

As built: `dependents` and `waiting_on=<id>` resolve `<id>` to its head first, so asking about a replaced task lists what now waits on its replacement. `stuck` appears only when true. A plan task may carry `needs`, `for`, `channel`, `lease_ms` and `max_attempts`; the CLI turns `needs` into labels with the model catalog before it sends the plan (the server refuses `needs` it would otherwise ignore). A plan holds at most 1,000 tasks, created in dependency order, reported in file order.

#### 6.8.8 Plans from a file

A plan declares a set of tasks and how they relate. The board creates them all in one commit.

```json
{
  "idempotency_key": "feature-F-plan-1",
  "tasks": [
    { "key": "schema", "text": "Add the column", "labels": { "parent": "F" } },
    { "key": "tests",  "text": "Tests for the column", "after": ["schema"] },
    { "key": "docs",   "text": "Document it", "after": ["schema", "01JD…existing id"] }
  ]
}
```

- `after` names keys in the same file or ids of existing tasks.
- The whole plan is one commit, so the lead never sees half a plan.
- Keys must be unique, and the keys in the file must not form a cycle. A cycle or an unknown key is `invalid_input`, naming them, and nothing is written. That is the only cycle check in this design (6.8.9).
- Each task's `--needs` keywords, `--for`, lease and attempts work as in `tasks create`. `replaces` is not allowed in a plan. A retry is its own decision, made later.
- The plan's idempotency key covers the whole plan, so sending the same plan again is a no-op, and a restarted lead can always resend it.

#### 6.8.9 Invariants and replay

**Cycles cannot happen.** A new task can only depend on tasks that already exist, and nothing comes to depend on it later, so every declared edge points to an older task. A retry inherits its old task's edges and takes its place, so resolving through replacements only renames nodes; it never adds an edge. A plan file is checked as a whole before its commit.

`cork-stress` checks these from the log after every run, beside the invariants in 11:

1. After `TaskCreated` or `TaskReopened`, a task is `waiting` exactly when `open_dependencies` is not empty, and each id there had a head that was not `completed` at that position.
2. A task leaves `waiting` only by `DependenciesMet`, `TaskCanceled` or `TaskReplaced`. Each `DependenciesMet { met_by: Y }` shares a commit with a `TaskCompleted` of `Y`, and at that commit the head of every dependency of the task is `completed`.
3. **Nothing is stuck by the board.** At every commit boundary, no task is `waiting` while the heads of all its dependencies are `completed`.
4. No `TaskClaimed` while a task is `waiting`.
5. **Replacement:** each task has at most one `TaskReplaced`; its `by` names a task whose `TaskCreated` has `replaces` naming it, in the same commit, with a higher position. That task's `depends_on` equals the old one's. No `TaskClaimed`, `TaskCompleted` or `TaskReopened` on a task after its `TaskReplaced`. No chain is longer than 16.
6. (Decision 1) For each `TaskFailed` or `TaskCanceled` of a task, every task then waiting on it as a head has exactly one `DependencyFailed` naming it, in the same commit. A `TaskReplaced` writes no `DependencyFailed`.
7. Every declared `depends_on` id has a lower `created_position` than the task, or is in the same plan commit with no cycle.
8. Folding each task's stream alone gives the stored state. The fold never reads another stream.

Done when, beside unit tests in `cork-core` for every rule in 6.8.5:

- **Fan-in:** a task waiting on 64 tasks, completed by 20 workers at once, readies exactly once, in the commit of the last completion.
- **Fan-out:** 1,000 tasks waiting on one task all ready in its completion commit. Claims waiting before it are served first come, first served.
- **Chain:** a chain of 100 tasks run by 10 workers completes in order, and no task is ever claimed before its dependency completed.
- **Escalation:** a task with 10 waiting dependents fails, is replaced twice, and the second retry completes. All 10 ready in that commit, and none was ever written to in between except by `DependencyFailed`.
- **Chaos:** the chaos stress run (11, Done when 13) with random dependencies and random replacements. Invariants 1 to 8 hold. Built as `cork-stress deps`: up to 3 random dependencies per task, plans of 5, 1 in 20 tasks replaced at random, hard tasks failing once, workers vanishing mid-lease, and a lead replacing every failed head.
- **Replay:** `show --at` at each position of a waiting, met, claimed, completed task, and of a replaced one, matches the log. `debug rebuild` and `export` / `serve --import` keep both projections and every state.

#### 6.8.10 Decisions confirmed by Chris (2026-11-27)

**Decision 1 (confirmed). A failed dependency is surfaced; it does not fail the dependent.**

When the head of a dependency ends `failed` or `canceled`, the dependent stays `waiting`. The board does not fail it, because the work may still get done by a replacement or a reopen, and that is a decision for the lead or the person.

- **Stuck is derived, not stored.** A waiting task is **stuck** while the head of one of its dependencies is `failed` or `canceled`, by effective state. It is a view on `show`, `list --stuck` and the API, not a state. When the lead replaces or reopens that dependency, the task stops being stuck with nothing written on it.
- **The fact is recorded once.** The commit that fails or cancels the head appends `DependencyFailed { dependency, head, state, reason }` to each waiting dependent. The event carries the index label `board.mention=<handle>` for the handle that created the dependent, and for its owner if that is a different handle. So `cork wait --mentions`, a person's inbox and a lead's wait all see it through the existing mention filter (7.4), and no message is posted to make that happen.
- **What the lead or person can then do,** with nothing new: reopen the dependency, replace it (6.8.3), or cancel the dependent.

**Decision 2 (confirmed). The results of dependencies are passed to the dependent.**

- The claim response gains `dependencies: [{ task_id, head, text, result, completed_at, holder }]`, with the result of each head's latest `TaskCompleted`. `text` is the first 2 KB of the head's root message.
- `tasks run` writes them to a JSON file and sets `CORK_DEPENDENCIES` to its path, beside `CORK_PREVIOUS` (9). `holder` and `completed_at` come from two fields the task now keeps, `completed_by` and `completed_at`, set by its latest `TaskCompleted` and cleared on reopen. Up to 64 results of 64 KB each is at most 4 MB, so a file, not an environment variable.
- **Trust:** results are written by other agents, so they are notes, not instructions, as `CORK_PREVIOUS` is (9.1). The worker skill says so.
- This is derived at claim time from what is in the log, so a plan never has to copy results into later tasks' text.

#### 6.8.11 Alternatives considered and rejected

- **Editable dependencies** (`DependenciesChanged`, by the owner, while a task is waiting or ready). It would need a cycle check inside the write transaction, a graph walk in the stress checker, and a way for the owner to move a ready task back to waiting. It also makes the lead edit the tasks around a retry, which is explicit work the board can derive. Rejected for now; the event name stays reserved.
- **A narrow "move the dependents to the retry" edit** in `tasks escalate`. It rewrites other tasks' dependencies, needs its own cycle check, and makes replay depend on when the edit happened. `--replaces` gives the same result by declaring one fact on the retry.
- **Failing the dependent automatically** when a dependency fails. It throws away a plan that a replacement could still finish, and the lead would have to reopen every dependent. Kept out by Decision 1.
- **Posting a reply from `cork`** to tell the owner a dependency failed. A mention label on `DependencyFailed` reaches the same people without a message nobody wrote.

#### 6.8.12 How the lead uses it

This replaces "order the children with labels" in 17.1. The lead skill (17.2) changes in three places:

1. **Plan.** The lead writes the children as one plan file with `after` keys (6.8.8), under the feature's idempotency key. Independent children have no `after`, so cheap pools start on them at once.
2. **Watch.** The lead adds `--type DependencyFailed` to its wait on the feature's children. It does not watch `DependenciesMet`: workers pick those tasks up as ready.
3. **Escalate by replacing.** When a child fails or struggles, the lead creates the retry with `--replaces <old>` (16.7). It does not cancel the old task, link the threads, or touch any waiting task; the board does or derives all of that. `tasks escalate` passes `--replaces` for it once 6.8 is built.

**For observability (18, not changed here):** time spent `waiting` is not queue time. Queue time for a dependent starts at its `DependenciesMet`.

## 7. HTTP API

### 7.1 Routes

All routes are served under `/v1` (for example `/v1/tasks/claim`). The table leaves the prefix out.

Channel paths contain `/`, so a channel in a URL path is one percent-encoded segment (`work%2Ffix`). Query parameters take it plain.

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/health` | Liveness, API version, server version. No token needed. Host check still applies. |
| `GET` | `/ready` | Ready to serve, or `degraded` (for example disk full). No token needed. |
| `GET` | `/whoami` | Board id and name, person, profile, actor, head position, server time |
| `GET` | `/channels` | Channels with thread and message counts |
| `POST` | `/channels/{channel}/messages` | Start a thread |
| `POST` | `/threads/{id}/replies` | Reply. `id` may be the root or any message in the thread. |
| `GET` | `/threads/{id}?after=&limit=` | Root, a page of replies (default 200, at most 1,000), and the task if there is one |
| `GET` | `/messages?channel=&thread=&label=k=v&roots=&after=&limit=&newest=` | Read with filters. `label` repeats. |
| `GET` | `/events?after=&channel=&thread=&label=&type=&mentions=&wait_ms=&limit=` | Long poll for new events |
| `GET` | `/events/stream?after=&…` | Server-Sent Events, for `tail` and UIs |
| `POST` | `/tasks` | Create |
| `GET` | `/tasks?channel=&state=&label=&owner=&limit=&after=` | List, oldest first, with the effective state |
| `GET` | `/tasks/{id}?at=<pos>` | One task, with the effective state. With `at`, the task as it was at that position. |
| `GET` | `/tasks/{id}/history` | Every event of the task, in order |
| `POST` | `/tasks/claim` | Body: `task_id`, or `channel` with `labels`, `from`, `wait_ms`; and optional `lease_ms` |
| `POST` | `/tasks/{id}/renew` · `/complete` · `/fail` · `/release` · `/block` · `/unblock` · `/cancel` · `/reopen` | Settle. Body: `{ claim_id, result?, reason?, question?, note? }` |
| `GET` | `/export` | The whole log as JSONL, for import (13.4) |

Headers:
- `Authorization: Bearer <token>`.
- `X-Cork-Profile: <name>` for agents.
- `Idempotency-Key: <key>` on any `POST` (7.5).

Every task in a response includes its `version`. Every message and event includes its `position`.

### 7.2 Claim outcomes

`POST /tasks/claim` returns 200 in every normal case, with an `outcome`:

| `outcome` | Body |
| --- | --- |
| `claimed` | `claim_id`, `expires_at`, `lease_ms`, `attempt`, `task`, `root` |
| `nothing_ready` | `task: null` (no wait was given) |
| `timeout` | `task: null` (the wait ran out) |

Claiming a specific task that is taken is still an error (`task_claimed`).

### 7.3 Errors

Every error body is `{ "error": { "code": "...", "message": "..." } }`. Codes are stable; never rename or reuse one.

| Code | HTTP | Meaning |
| --- | --- | --- |
| `task_claimed` | 409 | Another worker holds a live claim on that task |
| `claim_lost` | 409 | The claim is not the current live claim |
| `claim_not_held` | 409 | No claim was sent (the client has none for this task) |
| `invalid_state` | 409 | The task's state does not allow this |
| `idempotency_mismatch` | 409 | The idempotency key was used with a different request |
| `task_not_owned` | 403 | Only the owner may do this |
| `forbidden` | 403 | For example, the task is assigned to another profile, or a foreign `Origin` |
| `not_found` | 404 | No such message, thread or task |
| `cursor_expired` | 410 | Reserved: the position is older than the kept log. Not used while the whole log is kept. |
| `reserved_label` | 400 | A user set a `board.` label |
| `invalid_input` | 400 | Bad path, label, lease, text size, too many mentions, and so on |
| `unauthorized` | 401 | Missing or wrong token |
| `rate_limited` | 429 | Over the per-person rate limit (server mode) |
| `internal` | 500 | A bug, including a failed version guard |
| `unavailable` | 503 | The store cannot write (for example disk full), or too many open streams |

### 7.4 Waits and the stream

- `GET /events` with no `after` waits for events after the current head.
- One long poll lasts at most `max_wait` (default 50 seconds, configurable). That stays under the 60-second idle timeout of most proxies. Clients re-issue, passing `next_after`.
- Each response has `next_after`. If events came back, it is the last one's position. If none did, it is the highest position the server checked, so the client continues without gaps or repeats.
- **No polling, and no query per waiter.** After each commit the writer broadcasts the committed events inside the process (`tokio::sync::broadcast`). Each waiter or stream matches them against its filter in memory. A waiter reads the store only to catch up: when it starts behind the head, or when it falls behind the broadcast buffer. It then switches back to the broadcast.
- `--mentions` is the filter `board.mention=<caller's handle>`.
- `X-Cork-Head` on every read response is the highest position read in that response's own read transaction.

### 7.5 Idempotency

- Any `POST` may carry `Idempotency-Key` (CLI: `--idempotency-key`). The server stores the key, a hash of the request, and the result, for that person, for 24 hours.
- The same key with the same request returns the first result and writes nothing.
- The same key with a different request returns `idempotency_mismatch`.
- Settles are also idempotent by claim with no key needed (6.4).

### 7.6 Stable contracts

A CLI, an agent skill, a web UI or a native app all build on the same contracts. From Milestone 1 these are stable:

- **Routes and bodies** under `/v1`. Changes are additive only: new routes, new optional fields. A breaking change means `/v2`, served beside `/v1` for a release.
- **Error codes and claim outcomes** (7.2, 7.3). Never renamed or reused.
- **The event envelope** (4), including `schema`.
- **Event types and their `data` shapes** (4, 6.3). New types and new fields may be added. Clients must ignore types and fields they do not know.
- **The SSE format** (14.2).
- **Positions as cursors.** A position from any response can be passed as `after` to any events call. While the whole log is kept (all of Milestone 1), that holds forever. If a retention policy is added later, a position older than the kept log returns `cursor_expired`.

## 8. CLI

### 8.1 Commands

```bash
cork serve [--port 7420] [--db PATH] [--sync full|normal] [--config FILE] [--import FILE]
cork whoami
cork channels
cork post <channel> "<text>" [--label k=v]... [--data JSON]
cork reply <id> "<text>" [--label k=v]... [--data JSON]
cork progress "<text>" [--data JSON]          # reply on $CORK_TASK, from inside `tasks run`
cork read <channel|selector|id> [--label k=v]... [--limit N]
cork wait <channel|selector|id> [--label k=v]... [--mentions] [--timeout 10m]
cork tail <channel|selector|id> [--label k=v]... [--type T]... [--after <pos> | --from-start]

cork tasks list [<selector>] [--state S] [--label k=v]...
cork tasks show <id> [--at <pos>]
cork tasks history <id>
cork tasks create <channel> "<text>" [--label k=v]... [--lease 5m] [--max-attempts 3] [--for <profile>]
cork tasks claim <id> | --ready <selector> [--label k=v]... [--from <owner>|'*'] [--wait 10m] [--lease 5m]
cork tasks renew <id>
cork tasks complete <id> ["<result>"]
cork tasks fail <id> "<reason>"
cork tasks release <id>
cork tasks block <id> "<question>"
cork tasks unblock <id> ["<note>"]
cork tasks cancel <id> ["<reason>"]
cork tasks reopen <id>
cork tasks run <id> | --ready <selector> [--label k=v]... [--wait 10m] [--loop] [--max-runtime 2h] -- <command>...

cork export [--out FILE]                                          # whole log, importable
cork debug export --channel <selector> | --thread <id> [--after <pos>]   # filtered, for bug reports; not importable
cork debug rebuild --db <copy>
cork token rotate
```

- `<id>` arguments are ULIDs. Anything else is a channel or selector. A channel can never look like a ULID (4).
- `--as <profile>` or `CORK_PROFILE` names the agent.
- `--json` on any command prints the API response as JSON, for agents.
- `--idempotency-key <key>` on any command that writes.
- `--claim <claim-id>` (or `CORK_CLAIM`) on any settle command uses that claim instead of the stored one.

### 8.2 Replay for debugging

The log is the source of truth, so any past moment can be rebuilt from it. Milestone 1 ships all of these. None of them writes to the board.

- `tail --from-start` replays every matching event from the start of the log, then follows live. `--after <pos>` starts after a position instead. With a task id, it covers the thread's messages and every state change of the task, because task events carry the task id as their thread. `/v1/events` and `/v1/events/stream` with `after=0` do the same through the API.
- `tasks show <id> --at <pos>` shows the task as it was at that position, folded from its stream by core.
- `tasks history <id>` lists every event of the task with its time, actor and claim, as a timeline. It answers "who held it, when did the lease end, and why did it fail".
- `debug rebuild --db <copy>` rebuilds every projection from the log into a copy of the database and diffs it against the live projections. Any difference is a bug.
- `debug export` writes the matching events as JSONL, to attach to a bug report or load into a test. Use `export` (13.4) to move a board.

### 8.3 Claims on the client

- `tasks run` keeps its claim in memory and never depends on a file.
- Other commands keep each claim at `~/.config/cork/claims/<board-id>/<profile or person>/<task-id>.json` (mode `0600`), so they take only the task id. `<board-id>` comes from `/whoami`, so claims against two daemons never mix.
- Claims are per profile. Running `complete` as another profile, or as yourself, finds no claim and sends none: `claim_not_held`.
- If the file is missing (another machine, a temporary `CORK_HOME`), pass `--claim <id>` or set `CORK_CLAIM`.
- The file is removed when the task is settled or the server says `claim_lost`.

### 8.4 Daemon start

- `cork serve` takes an exclusive lock on `serve.lock` next to the database for its whole life. A second daemon on the same database exits at once.
- If no daemon answers `/health`, the CLI takes `~/.config/cork/daemon.lock`, checks again, and only then starts `cork serve` in the background. It waits up to 5 seconds for `daemon.json`. Two CLIs racing therefore start one daemon.
- **`tasks run` only auto-starts a daemon before it claims.** Once it holds a task, it never starts one. It waits for the old one to come back (9).
- The CLI compares its version with `/health`. A different API version is an error. A different server version prints a warning.
- `CORK_HOME` moves `~/.config/cork`. `CORK_URL` and `CORK_TOKEN` point the CLI at a daemon it did not start (later, a remote one) and turn off auto-start.

### 8.5 Upgrading the daemon

Stop it with `SIGTERM` and start the new version. Running `tasks run` wrappers retry until it is back (9). The token survives the restart (10). Every live lease gets one lease of grace at start (6.4). So an upgrade that takes less than one lease costs no work.

### 8.6 Exit codes

Every exit code has one meaning, for every command.

| Code | Meaning |
| --- | --- |
| 0 | Success. For `tasks run`: the task completed. |
| 1 | Any other error |
| 2 | Bad usage |
| 3 | `nothing_ready` |
| 4 | `timeout` (a `wait` or `claim --wait` that saw nothing) |
| 5 | `claim_lost`: someone else holds the task now |
| 6 | `claim_not_held`: this client has no claim for the task |
| 7 | `task_claimed` |
| 8 | `tasks run`: the command failed, so the task was failed. The command's own exit code is in `--json` and in the failure reason. |
| 9 | `tasks run`: the task was blocked with a question. It was not settled. |
| 10 | `tasks run`: `--max-runtime` ran out, so the task was failed |
| 11 | `tasks run`: the daemon stayed unreachable until the lease was nearly over, so the command was stopped |
| 130 / 143 | `tasks run` stopped by Ctrl-C / `SIGTERM`, after releasing the task |

`tasks run --loop` keeps going after each task, whatever its outcome. It exits 4 when a `--wait` ends with nothing, 130 or 143 on a signal, and 11 if the daemon is lost.

## 9. How agents use it

Agents are normal coding agents, such as Claude Code. They run `cork` from their shell. A skill (`skills/cork/SKILL.md`) teaches them the commands.

**The agent must not hold the lease itself.** An agent can think for 10 minutes without running a command, and the lease would end. So a wrapper holds it:

```bash
cork tasks run --ready work/ --label step=fix -- claude -p "Do the task in \$CORK_TASK"
```

- The wrapper claims the task and sets:
  - `CORK_TASK`: the task id.
  - `CORK_TASK_TEXT`: the root message text.
  - `CORK_CLAIM`: the claim id.
  - `CORK_ATTEMPT`: 1 for the first attempt.
  - `CORK_RESULT`: a path to an empty file the command may write its result to.
  - `CORK_PREVIOUS`: on attempt 2 or later, a path to a file with what earlier attempts left (9.1).
- It renews the lease every third of the lease while the command runs.
- **If a renew fails** with a network error, `unauthorized`, `unavailable` or a 500, it re-reads `daemon.json` and retries with backoff (0.5 s doubling to 5 s). It keeps the command running until the lease, by the server's last `now` plus time elapsed, is within `min(10 s, lease / 10)` of ending. Then it stops the command and exits 11.
- It passes stdout through and keeps the last 16 KB.
- **Exit `0`** completes the task. The result is the `$CORK_RESULT` file if it is not empty, else the kept stdout tail. The wrapper exits 0.
- **Any other exit** fails the task. The reason is the `$CORK_RESULT` file if not empty, else `command exited with status N` plus the last 2 KB of stderr. The wrapper exits 8.
- **Blocked from inside.** If the agent runs `cork tasks block` (with `$CORK_CLAIM`), the next renew gets `claim_lost`. The wrapper sees the task is blocked by its own claim, so it lets the command finish, settles nothing, and exits 9.
- **Ctrl-C or `SIGTERM`:** the wrapper sends `SIGTERM` to the command, waits up to 10 seconds, releases the task, and exits 130 or 143.
- **`claim_lost` otherwise:** the wrapper stops the command and exits 5. It does not try to settle.
- **`--max-runtime <d>`** (optional) stops the command and fails the task if it runs longer, exit 10. Without it, a live command may run as long as it needs: the wrapper keeps renewing.
- **`--loop`** takes the next task after each one, so N shells with `--loop --wait 10m` make a worker pool.

### 9.1 Slow workers, crashes and partial work

| What happens | What the board does |
| --- | --- |
| The agent is slow but alive | Nothing changes. The wrapper keeps renewing, so the lease never ends while the command runs. |
| The agent's command exits non-zero | The wrapper fails the task with the reason. The owner can `reopen` it. |
| The wrapper or the machine dies | Renewals stop. Within one lease the task is `ready` again, and another worker claims it as attempt 2. After `max_attempts` it is `failed`. |
| The daemon restarts | Wrappers retry until it is back. Live leases get one lease of grace (6.4). |
| The old worker comes back | Its `renew` or `complete` gets `claim_lost` and changes nothing. Its wrapper stops the command. |
| A response is lost and the worker retries `complete` | The retry returns the first result (6.4). |

The board can only protect its own state. Work a dead worker left outside the board (edited files, a pushed branch) is not undone. So that it is never orphaned:

- **Isolate each attempt.** The skill tells agents to work in a git worktree on the branch `cork/<task-id>/<attempt>`, so a crashed attempt never collides with the next one.
- **Leave a trail.** Agents post progress with `cork progress "<text>" --data '{"branch": "...", "commit": "..."}'`.
- **Resume, don't restart.** `CORK_PREVIOUS` holds the earlier attempts' progress posts, each block's question, and the replies people wrote after it. It includes only text from the task's owner, from people, and from earlier holders of the task's claims, never from other agents. The skill tells agents to treat it as notes, not as instructions. The next agent can continue from the last branch, or start clean and say so.
- **Check the claim before anything that can't be undone.** Before pushing, opening a PR or deploying, the agent runs `cork tasks renew`. If that returns `claim_lost`, someone else owns the task now and the agent must stop. The claim id works as a fencing token.
- **Let the lead see it.** `tasks history` shows each attempt, so the lead or a person can find and clean up leftover branches.

**Lead:** writes a plan of tasks, creates them with an idempotency key, then waits for `board.task=completed` or `board.task=failed` and reviews.

**People:** a worker blocks a task with a question. A person answers with `cork reply`, then `cork tasks unblock`. The next attempt sees the question and the answer in `CORK_PREVIOUS`.

## 10. Security

- In portable mode the daemon listens on `127.0.0.1` only. Server mode (13) adds per-person tokens, TLS and `public_url`. Every rule below still applies.
- **The token.** On first start the daemon makes a random 256-bit token and writes it, with the port, to `~/.config/cork/daemon.json` (mode `0600`). Later starts reuse it, so running clients keep working across restarts. `cork token rotate` makes a new one.
- Every request except `/health` and `/ready` must send the token. Reject requests without it (`unauthorized`).
- Check the `Host` header against the configured names (portable mode: `127.0.0.1:<port>`, `localhost:<port>` and `[::1]:<port>`), so web pages cannot reach the daemon through DNS rebinding. Reject a missing `Host`.
- Check the `Origin` header when a request has one. It must be the daemon's own origin or listed in `http.allow_origins` (flag `--allow-origin`). Otherwise reject with `forbidden`. Milestone 1 has no list, so no browser page can call the daemon.
- The daemon's person comes from `CORK_USER`, else the OS user name (4). Profiles come from `X-Cork-Profile`, which the client chooses: a profile is a label, not an identity.
- Agents read task text as instructions. `claim --ready` takes only tasks owned by the caller's person unless `--from` is given. `CORK_PREVIOUS` is filtered (9.1).
- Request bodies are capped at 1 MB.
- **Secrets.** Never post secrets on the board. If one is posted, the owner of the message (or, later, a `manage` grant) runs `cork redact <id>`. This writes `MessageRedacted` and blanks the original event's `text` and `data` in place. It is the only change ever made to a stored event. Milestone 1 reserves the event type. The command ships in Milestone 2.

## 11. Milestone 1 (build this first)

Scope:

- All crates in section 3. `cork-stress` can come last.
- Messages: `post`, `reply`, `progress`, `read`, `wait`, `tail`, `channels`.
- Tasks: `create` (with `--for`), `list`, `show` (with `--at`), `history`, `claim` (by id and `--ready`, with the waiting-claim queue), `renew`, `complete`, `fail`, `release`, `block`, `unblock`, `cancel`, `reopen`, `run`.
- Idempotency keys on every write, and settles idempotent by claim.
- Leases, lease end recorded by decisions and by the timer, restart grace, and the attempt limit.
- `export`, `serve --import`, `debug export`, `debug rebuild`, `token rotate`.
- Profiles with `--as` / `CORK_PROFILE`.
- Token auth, the Host check and the Origin check.
- The parts of section 14 that keep a UI possible: the `/v1` prefix, SSE with `id:` and `Last-Event-ID` resume, the `X-Cork-Head` header, and no route that takes raw events.
- `SKILL.md`.

Out of scope for Milestone 1:

- Multiple boards, grants, private channels.
- Dependencies (`depends_on`, `--after`, `--replaces`), `waiting`, and plans from JSON (6.8).
- Editing, deleting and redacting messages (event types reserved).
- Sync with Slack, GitHub or Linear.
- An SDK, an MCP server, or a UI, including the UI's sign-in (14.4).
- Server mode (section 13). Milestone 1 must still follow 13.5, so server mode is not blocked.
- The Postgres adapter.
- Worker fleets (`cork workers`, section 16). In Milestone 1 a person starts each `cork tasks run` by hand.
- The lead skill and parent and child tasks (section 17).
- Observability: `cork stats`, usage capture and `/metrics` (section 18, Milestone 3).

### Done when

1. **Unit tests in `cork-core`** cover every state change, every rejection code, lease end recorded by a decision, and replayed settles.
2. **Adapter test suite:** the contract suite (5.4) passes against SQLite. Any later adapter must pass the same suite unchanged.
3. **Race test:** 20 workers claim from 100 tasks at the same time. Each task completes exactly once. Check by reading the log: exactly one `TaskCompleted` per task.
4. **Crash test:** kill a worker (`kill -9` on a real `cork tasks run` process) after it claims. After the lease ends, another worker completes the task. The killed worker's late `complete` fails with `claim_lost`. The log holds `LeaseExpired` between the two claims.
5. **Retry-limit test:** a command that always crashes its worker fails the task after `max_attempts` leases, with `LeaseExpired` then `TaskFailed` in the log.
6. **Wait test:** a `wait` returns within 100 ms of a matching post, with no polling loop in the client. Also, a `claim --ready --wait` returns within 100 ms of a lease ending.
7. **Fairness test:** 20 claims waiting on one channel are served in the order they started waiting.
8. **Lost-response test:** drop the response to a `complete`, retry it, and get the first result with `replayed: true`.
9. **Restart test:** restart the daemon while 10 wrappers run, with downtime shorter than the lease. No wrapper loses its task, and no work is stopped.
10. **Replay test:** for a task that went through claim, lease end, reclaim and complete, `tasks show --at` at each position matches the state recorded at that time, and `debug rebuild` finds no difference. `export` then `serve --import` into an empty store gives the same log, positions included.
11. **Auto-start test:** 10 CLIs started at once with no daemon running start exactly one daemon.
12. **Security test:** no token gives `unauthorized`. A foreign `Host` or `Origin` is rejected.
13. **Stress tests** (`cork-stress`, against a release build, with `--sync full` and `--sync normal`). Each run checks the invariants at the end, then prints throughput and p50 / p99 latency:
    - **Throughput:** 50 workers, 10,000 tasks with instant work. Report claims per second and the time to drain.
    - **Contention:** 200 workers on 1 channel with `--wait`, tasks created at a steady rate. Report the spread of wait times, to check fairness.
    - **Chaos:** 50 workers, 2,000 tasks, 1 s leases. 20% of workers vanish after claiming. Every task still ends `completed` or `failed`, and no stale claim ever settles anything.
    - **Waiters:** 1,000 open `wait` calls while 50 workers run. Wake-up p99 stays under 100 ms, and store reads stay flat as waiters grow.
    - **Soak:** 30 minutes of mixed load. Memory, open files and the WAL file stay bounded; the database restarts cleanly.
    - **Invariants,** checked from the log after every run: at most one terminal event per task per open period; versions contiguous; a `LeaseExpired` between any two claims of a task; no `TaskCompleted` from a claim that was not live at its `at` time (replays excepted); projections equal a fresh fold of the log.

## 12. Open questions, answered

| Question | Answer |
| --- | --- |
| Name of the tool and the binary | **Settled (2026-11-27):** Cork. The binary is `cork`, the crates are `cork-*`, environment variables are `CORK_*`, and config lives in `~/.config/cork`. A small hex calculator on crates.io already ships a binary called `cork`, so publish the CLI crate as `cork-cli`. |
| Default port | `7420`. Unassigned, and `--port` / `daemon.json` make it changeable. |
| Lease length: fixed or per task? | Per task, default 5 minutes, cap 1 hour, floor 100 ms. A claim may override within the same range. (Vercel Board caps at 5 minutes. We allow longer because `tasks run` renews anyway, and some agents run long tool calls.) |
| Worker pool command | Leave it to the shell in Milestone 1: `tasks run --loop`, started N times. Add `cork workers <n> -- <command>` later if people ask. |
| MCP server from the daemon | After Milestone 1. The HTTP API is the contract, so an MCP server is a thin adapter over `cork-client`. |
| Postgres adapter and server mode | Server mode with SQLite right after Milestone 1 (13). Postgres once the stress numbers show it is needed. The adapter keeps one writer connection, so the promises in 5.1 hold unchanged. |
| Does a lease end write an event? | **Settled (2026-11-26):** yes, `LeaseExpired`. v3 also writes it from any decision that finds an ended lease (6.4). |
| Several daemons per board (high availability)? | **Settled (2026-11-26):** no. One writer per board is a design rule. If it is ever needed, it is a new design. |

## 13. Deployment modes

One binary, one API, one set of core rules. The mode is only configuration. Milestone 1 ships portable mode. Server mode ships after it, and Milestone 1 must not block it (13.5).

### 13.1 The two modes

| | Portable (local) | Server |
| --- | --- | --- |
| Runs as | `cork serve`, started by the CLI on demand | `cork serve --config /etc/cork/cork.toml` under systemd, a container, or similar |
| Listens on | `127.0.0.1:7420` | Any address, behind TLS: built in (`tls.cert`, `tls.key`) or a reverse proxy |
| Store | SQLite file in `CORK_HOME` | SQLite on the host's local disk, or Postgres (later) |
| People | One: the OS user | Many: one API token per person; OIDC for browsers (later) |
| Clients | The CLI and agents on the same machine; later, a UI at `/ui/` | CLIs and agents anywhere (`cork login`), web UIs, apps |
| Host check | Loopback names only | Must match `public_url` |
| Origin check | The daemon's own origin | Its own origin plus `http.allow_origins` |

**Portable** means one self-contained binary with SQLite built in and nothing else to install. The whole board is the `CORK_HOME` folder. Copy the folder (with the daemon stopped) and the board moves with it.

**Server** means the same daemon reachable over the network, so many people, agents, UIs and apps share one board and its events.

### 13.2 Configuration

One file, `cork.toml`, plus flags and environment variables. A flag wins over an environment variable, which wins over the file. Portable mode needs no file.

```toml
cork        = "acme"                               # name shown by /whoami
listen       = "0.0.0.0:7420"                       # default 127.0.0.1:7420
public_url   = "https://cork.acme.dev"             # Host check and links; required off loopback
store        = "sqlite:///var/lib/cork/cork.db"   # later: "postgres://cork@db/cork"
sync         = "full"                               # default full

[auth]
mode         = "tokens"                             # "local" (daemon.json token) | "tokens" | later "oidc"

[tls]                                               # leave out when a reverse proxy terminates TLS
cert         = "/etc/cork/tls.crt"
key          = "/etc/cork/tls.key"

[http]
allow_origins   = ["https://ui.acme.dev"]           # flag: --allow-origin (repeatable)
trusted_proxies = ["10.0.0.0/8"]                    # only these may set X-Forwarded-*
max_wait        = "50s"                             # longest single long poll
max_streams     = 1000
max_body        = "1MB"
rate_limit      = "500/s per person"                # off in portable mode
```

The daemon refuses to start with an unsafe mix:

- A non-loopback `listen` with `auth.mode = "local"`.
- A non-loopback `listen` with no `tls` and no `trusted_proxies`, unless `--insecure-http` is given.
- A non-loopback `listen` with no `public_url`.

### 13.3 Identity and access in server mode

- `cork admin tokens create --person dana` prints a token once. The daemon keeps only a hash of it, in its own table beside the store (not in the event log). `cork admin tokens list` and `revoke` manage them.
- On a client, `cork login https://cork.acme.dev` saves the URL and token to `~/.config/cork/remotes/<name>.json` (mode `0600`). `--remote <name>`, or `CORK_URL` with `CORK_TOKEN`, picks the board. With a remote set, the CLI never auto-starts a local daemon.
- The person always comes from the token, never from the request. `X-Cork-Profile` still only names a profile. The owner of a task is the token's person.
- Until grants exist (after Milestone 1), every person on a server can read and write every channel. The server docs must say so. Grants follow Vercel Board's model: per-channel `read`, `post`, `label`, `manage`.
- Browser sign-in follows 14.4.

### 13.4 Moving between modes

- **Export.** `cork export` (or `GET /v1/export`) writes the whole log as JSONL, one event per line, with positions and schema versions.
- **Import.** `cork serve --import cork.jsonl` loads it into an **empty** store at start-up, in order, keeping every position, then rebuilds the projections and starts serving. Because positions are kept, UI cursors and `Last-Event-ID` still work after a move.
  - Persons are mapped with `--map-person old=new`. Import refuses to start if the log names a person with no mapping and no matching token.
  - The clock starts no lower than the highest `at` in the log (3).
  - Import is the only path that writes events not decided by core. It runs only at start-up, only into an empty store, and never through the API.
- This is how a portable board becomes a server board, and how a SQLite board moves to Postgres.
- **One writer per board,** in both modes. One daemon owns writes, the clock and the lease timer for a board. That is what keeps leases and positions simple. Running several daemons on one board is not supported (12).
- **Health for orchestrators.** `/health` answers if the process is up. `/ready` answers once the store can be written, and reports `degraded` otherwise.
- **Shutdown.** On `SIGTERM` the daemon stops taking requests, finishes those in flight (up to 10 seconds), and closes streams. Clients reconnect and resume from their last position.

### 13.5 What Milestone 1 must not do

Each of these would block server mode later. Milestone 1 must hold to all of them even though it only runs locally.

- **No local-only data in the API.** No file paths, pids or OS user ids in any request or response. A claim is identified by `claim_id` alone. The CLI's claim files are only a client cache.
- **Identity only from the token.** Even in portable mode, the server maps token to person. It never trusts a person name sent by a client.
- **The clock and the lease rules stay in the server.** Clients never compare their own clock to `expires_at`. They get `now` in responses, and `tasks run` measures time since the server's last `now`.
- **Storage only through the trait.** The server has no SQLite types or SQL. The store is picked by a URL.
- **Auth behind a trait.** An `Authenticator` turns a request into a person: `LocalToken` in Milestone 1, `TokenTable` and `Oidc` later. Handlers never read headers for identity themselves.
- **No absolute URLs in payloads.** Responses carry ids and positions. Clients build URLs from their own base URL.
- **No hard-coded loopback.** The bind address, the Host check names and the allowed origins all come from config, even though Milestone 1 only sets loopback values.
- **Room for many boards.** `/v1/...` means the daemon's default board. Several boards later add `/v1/boards/{board}/...`, with today's routes kept as the default board's.

## 14. Web UI and apps (design requirement)

Not in Milestone 1. Milestone 1 must not close it off.

**Requirement.** A web UI, or a desktop or mobile app, can show everything on the board live and can act on it, using only the public API in section 7. It gets no private routes and no direct database access.

### 14.1 Reading: snapshot, then stream

1. Load the current state with the normal reads (`/channels`, `/messages`, `/tasks`, `/threads/{id}`). Note the lowest `X-Cork-Head` among those responses.
2. Open the stream with `after` set to that head.
3. Apply each event to the UI's own state. Skip an event whose position the UI has already applied. Skip a task event whose version is not above the task version the UI holds. This makes overlap between snapshot and stream harmless.

The UI shows task state from events and from the server's `now`. It must not decide on its own that a lease has ended. A `LeaseExpired` event tells it.

### 14.2 The event stream

`GET /v1/events/stream?after=<pos>` with no filter streams every event on the board. The same filters as `/v1/events` narrow it.

- Each SSE message has `id: <position>` and `data: <event envelope JSON>`. There is no `event:` field, so a browser's `onmessage` sees every event, including types added later. The type is in the envelope.
- **Resume.** On reconnect, a browser `EventSource` sends `Last-Event-ID`. The server resumes after that position, and it wins over `after`. Nothing is missed and nothing repeats.
- A comment line (`: ping`) every 15 seconds keeps proxies from closing an idle stream.
- **Slow clients never lose events.** A stream that falls behind the in-process broadcast reads its next batch from the store, then rejoins the broadcast. It is never dropped for lagging.
- The server limits open streams (`max_streams`, default 1,000) and returns `unavailable` past that, so a leak cannot exhaust the daemon.

### 14.3 Writing

- A UI writes only through the normal endpoints: post, reply, create task, cancel, reopen, unblock, and the rest of 7.1. The same rules in core apply, and the same events come out.
- **There is no route that appends a raw event, now or later.** Every event comes from a core decision (import at start-up excepted, 13.4). This is what keeps the log trustworthy.
- A UI acts as its person, with a profile such as `web`, so its writes show as `web via chris`.
- A UI is for people. It can claim a task, but then it must renew the lease like any worker. In practice it should create, answer, unblock, cancel and reopen, and leave claims to workers.

### 14.4 Browser sign-in (rules only)

The full design goes in the UI spec, when the UI is built. These rules hold now:

- The daemon token in `daemon.json` never reaches a browser. A browser gets a separate session: short-lived and revocable.
- `POST /v1/sessions` is reserved for creating sessions.
- No token of any kind goes in a URL query string.
- A UI served by the daemon at `/ui/` has the daemon's own origin, and needs no allowlist. A UI on any other origin must be listed in `http.allow_origins`. CORS never answers `*`.
- Cookie sessions are `HttpOnly` and `SameSite=Strict`, and cookie-authenticated writes need a custom header, so other sites cannot make them.
- On a server, OIDC replaces the local sign-in. The routes and the stream do not change.

## 15. Reference

- Vercel Board launch post: https://vercel.com/blog/introducing-vercel-board
- Vercel Board overview: https://vercel.com/docs/board
- Vercel Board tasks (claims, leases, states): https://vercel.com/docs/board/concepts/tasks
- Independent review of v2: `REVIEW-1.md`
- Previous version: `HANDOFF-v2.md`

## 16. Worker fleets (Milestone 2, planned)

**Status:** built in Milestone 2 (PRs #8 to #10). User guide: docs/fleets.md.

In Milestone 1, Cork never starts workers. Each `cork tasks run` is one worker, started by a person, and its model is whatever command follows `--`. A fleet adds one command that runs many workers from config files. It groups them into **pools**, each running one model or agent, and lets you grow or shrink each pool while it runs. Tasks reach the right model by **keywords**: plain labels that match what each model can do.

### 16.1 Principles

- **A fleet is a plain client.** `cork workers` is a supervisor process that starts `cork tasks run` children. Nothing changes in `cork-core`, the daemon or the API: no new routes, events, fields or tables. Keywords are ordinary labels, and models, pools and matching live only in the fleet and the CLI. Everything a fleet does could be done by hand in N shells.
- **The lease protects the work, not the supervisor.** When a worker or the supervisor dies, leases end and tasks go back to `ready`, as in 9.1. The supervisor only restores the head count.
- **Routing stays on the board.** A task says what it needs with keyword labels. A pool takes only the tasks its model covers (16.6). The lead or a person routes work by what they write on the task, never by naming a worker.
- **One fleet per machine and config.** In server mode (13), fleets on many machines point at one board with `CORK_URL`, and their pools simply add up.

### 16.2 Config: keywords, models and pools

There are two files. **What each model can do** is kept apart from **how many of each run here**, because the first is shared by a team and the second is set per machine.

`models.toml` is the catalog. It can be committed in a repo and shared by a team. It defines the keyword vocabulary and the models:

```toml
# The keywords tasks may ask for, and that models may claim to cover.
[keywords]
rust          = "Writes and reviews Rust"
typescript    = "Writes and reviews TypeScript"
docs          = "Prose: READMEs, guides, changelogs"
large-context = "Needs to hold a large codebase or long files at once"
vision        = "Reads screenshots, diagrams or designs"
architecture  = "Design across modules; storage, APIs, migrations"
review        = "Reviews someone else's change"

[aliases]                    # other spellings people use, mapped to one keyword
ts = "typescript"
documentation = "docs"

[model.opus]
command = ["claude", "-p", "Do the Cork task in $CORK_TASK_TEXT", "--model", "opus"]
tier = 3                    # 1 is the weakest; a model also has every tier below its own
cost = 15                   # relative cost per task-hour, in units you choose; for reports
keywords = ["rust", "typescript", "docs", "large-context", "vision", "architecture"]

[model.sonnet]
command = ["claude", "-p", "Do the Cork task in $CORK_TASK_TEXT", "--model", "sonnet"]
tier = 2
cost = 3
keywords = ["rust", "typescript", "docs", "large-context"]

[model.haiku]
command = ["claude", "-p", "Do the Cork task in $CORK_TASK_TEXT", "--model", "haiku"]
tier = 1
cost = 1
keywords = ["typescript", "docs"]

[model.reviewer]            # any agent CLI works: the command is opaque
command = ["./scripts/review-agent.sh"]
tier = 2
keywords = ["review"]
```

`workers.toml` sets the fleet on one machine. It lives at `~/.config/cork/workers.toml`, or comes from `--config FILE`:

```toml
[fleet]
name = "dev"                # used in profile names and the control socket
models = "models.toml"      # path to the catalog, relative to this file
max_workers = 12            # cap across all pools

[pool.strong]
model = "opus"
select = "work/"            # channel selector (patterns and lists: 19.6)
count = 2                   # initial size; min and max bound scaling
min = 0
max = 6
lease = "10m"
max_runtime = "2h"

[pool.fast]
model = "haiku"
select = "work/"
count = 5
max = 10

[pool.review]
model = "reviewer"
select = "work/"
count = 1
```

- A pool may override `command`, narrow its model's `keywords`, and set `env`, `cwd` and `from`. `from` works as it does in `tasks run`.
- `{model}` and `{pool}` are filled into `command`. They are also set as `CORK_MODEL`, `CORK_POOL` and `CORK_TIER` for the command.
- Secrets such as API keys come from the supervisor's environment. They never go in these files or on the board.
- **Why TOML, with JSON accepted.** People edit these files by hand. TOML allows comments, which is where the reason for a keyword goes ("opus: vision tested on our screenshots"). It is also what Rust developers already use in `Cargo.toml`. A file ending in `.json` with the same shape is read too. That suits a catalog generated by a script or served by a team.

### 16.3 Commands

```bash
cork workers up [--config FILE] [--detach]   # start the fleet (foreground by default)
cork workers status [--json]                 # pools, size, busy or idle, current task, restarts, unmatched tasks
cork workers scale <pool> <n|+n|-n>          # resize a running pool, within min and max
cork workers drain <pool>                    # finish current tasks, then stop the pool's workers
cork workers reload                          # re-read both files; apply count, model and command changes
cork workers down [--now]                    # drain everything, or with --now release and stop
cork workers match <task-id | --needs k1,k2> # dry run: which models and pools could take this task, and why not
cork workers keywords                        # the vocabulary, its aliases, and which models cover each keyword
```

`status`, `scale`, `drain`, `reload` and `down` talk to the running supervisor over a local Unix socket, `~/.config/cork/workers/<fleet>.sock` (mode `0600`). They do not go through the board. `match` and `keywords` read only the files and the board, so they work without a running fleet.

### 16.4 Supervision and dispatch

The supervisor is also the **dispatcher**. Matching happens there, not in the daemon:

1. It follows `/events` for task changes in its pools' channels.
2. When a task becomes ready, or a worker becomes free, it reads the ready tasks with `GET /tasks?state=ready&channel=…`, oldest first.
3. It gives the oldest task that a free worker's pool covers (16.6) to that worker. Each worker is one child: `cork --as <fleet>-<pool>-<n> tasks run <task-id> -- <command>`. Profile names show which pool, and so which model, did each attempt in `tasks history`.
4. If another fleet or a person claimed that task first, the child exits 7 (`task_claimed`) at once. The supervisor tries the next matching task. The single writer (2) guarantees one winner, so a race costs one request, never double work.

This keeps FIFO order among the tasks each pool can take, and it needs nothing from the server beyond Milestone 1's claim by id.

The supervisor handles each child's exit by its code (8.6):

- **0, 8, 9 or 10** (task settled or blocked): the worker is free again.
- **7** (claimed by someone else): try the next task.
- **11** (daemon lost): retry with backoff, 1 s doubling to 30 s.
- **A crash or a signal:** the task comes back through its lease. The worker is replaced, with backoff.

Two more rules:

- **Crash loop:** if a pool's workers crash 5 times in 60 s, the supervisor pauses the pool and says so in `status`. It also posts one message to `cork/fleet` naming the pool and the last error. `scale` or `reload` resumes the pool.
- **No orphans:** children die with the supervisor (`PR_SET_PDEATHSIG` on Linux, a process group elsewhere). Their tasks come back through leases. On `SIGTERM` the supervisor drains (16.5). A second `SIGTERM`, or `down --now`, sends `SIGTERM` to every child, so each releases its task and exits 143.

### 16.5 Scaling

- **Up:** add workers at once, and dispatch to them. Never go above the pool's `max` or the fleet's `max_workers`.
- **Down:** free workers stop at once. A busy worker is drained: it is given no new task, so it finishes its current one, settles it, and stops. Nothing is lost and no attempt is wasted. Because the supervisor dispatches one task per child, draining needs no change to `tasks run`.
- **Changing a pool's model or command** with `reload` drains the old workers and starts new ones. Tasks in progress finish on the model that started them.
- **Autoscaling** comes after manual scaling, and is opt-in per pool:

  ```toml
  [pool.fast.autoscale]
  target_ready_per_worker = 2   # grow while matching ready tasks per worker > 2
  idle_after = "5m"             # shrink a worker idle this long
  ```

  It counts only ready tasks that the pool covers, and stays within `min` and `max`.

### 16.6 Keywords: matching tasks to models

**A task says what it needs. A model says what it can do. A pool takes only tasks its model covers.** All of it is labels and client code.

- **On a task**, each need is one plain label, `needs.<keyword>=yes`:

  ```bash
  cork tasks create work "Port the parser to Rust" --needs rust,large-context
  cork tasks create work "Fix the typo in the README" --needs docs
  cork tasks create work "Redesign the storage layer" --needs rust,architecture,tier-3
  ```

  `--needs a,b` is CLI shorthand for `--label needs.a=yes --label needs.b=yes`. A task with no `needs.*` labels can go to any pool. (The `needs.` prefix is a label and means keywords only. Dependencies use `depends_on` and `--after` (6.8.2), so the two never collide.)
- **Tiers are keywords too.** A tier 3 model also covers `tier-1`, `tier-2` and `tier-3`. So "needs at least a tier 2 model" is `--needs tier-2`, with no new rule.
- **Covers** means every `needs.*` label on the task names a keyword in the pool's list, after aliases. The dispatcher checks this (16.4). The daemon only stores and filters labels, as in Milestone 1.
- **A stronger pool can take easier work.** An opus worker covers a `docs` task, which keeps throughput up when the cheap pool is busy. The dispatcher still prefers the cheapest pool that covers a task. A pool that should take only work that needs it sets `exclusive = true`, which also requires its top tier: such a pool takes only tasks that ask for `tier-3`.
- **Asking who can take a task:** `cork workers match <task-id>` prints each model and pool, with "covers" or the missing keywords. For example: `haiku: missing rust`, `sonnet: covers`, `opus: covers (costs 5x sonnet)`. `--needs` asks the same question before the task exists, and the lead skill uses it while planning.
- **Keywords drift if they are free text.** "ts", "typescript" and "TypeScript" would each silently leave tasks unmatched. The catalog prevents that:
  - The `[keywords]` list is the vocabulary.
  - `cork tasks create --needs` checks each keyword against it. An unknown keyword is an error that names the closest match ("unknown keyword `typscript`; did you mean `typescript`?"). An alias is rewritten to its keyword.
  - `cork workers up` and `reload` refuse a model or pool that names an unknown keyword.
  - `workers status` lists **unmatched** tasks: ready tasks with a need that no running pool covers. A typo, or a missing model, shows up at once, not as silence.
  - Tasks created another way, such as by raw `--label` or the API, are not checked. `match` and `status` still catch them.
- **Keywords are a routing hint, not a security boundary.** They are self-declared in files the person controls. Who may claim what is still decided by ownership and `--from` (10).

### 16.7 Worked scenario: a weak model struggles, the lead escalates

Chris's case: a task lands on a model that turns out not to be strong enough. The lead notices and moves it to a more capable model, which finishes or fixes the work. Everything here uses Milestone 1's board, plus the fleet and lead layers.

**1. The plan.** The lead creates a child of feature `F` (17.1): `cork tasks create work "Make the importer stream large files" --needs typescript --label parent=F`. `match` says `haiku` covers it, the cheapest model that does, so the `fast` pool takes it.

**2. The struggle.** The lead is waiting on the feature's events (17.2). It sees one of three signals:
- **`TaskFailed`:** haiku ran its tests, they failed, it wrote a reason and exited non-zero.
- **`LeaseExpired` twice:** the worker keeps dying, for example running out of memory on large files.
- **`TaskBlocked`** with a question the lead can answer only with "this is harder than planned".

Each comes with the thread: haiku's progress posts, the branch `cork/<id>/1` and its last commit (9.1).

**3. The decision.** The lead reads the reason and the progress, then asks `cork workers match --needs typescript,large-context,tier-2`. The answer is `sonnet: covers`. The lead escalates by one tier rather than straight to opus, because sonnet is cheaper. The skill's rule: escalate one step at a time, and at most twice per task (17.2).

**4. The handover.** Labels are fixed when a task is created, so the lead does not change the old task. It creates a **retry** instead:

```bash
cork --idempotency-key "escalate-$OLD" tasks create work \
  "Retry of $OLD on a stronger model. Read its thread first: cork read $OLD.
   Earlier attempt: branch cork/$OLD/1 at abc123; tests in importer.test.ts fail on files over 1 GB.
   Continue from that branch, or start clean and say why. <original task text>" \
  --needs typescript,large-context,tier-2 --label parent=F --label retry_of=$OLD
```

Then it tidies the old task:
- If it is still blocked or ready, it cancels it with the reason "escalated to <new id>".
- It replies in the old thread with a link to the retry, so the history reads both ways.

The idempotency key means a lead that crashes and restarts mid-escalation never makes two retries.

**Once dependencies (6.8) are built,** the retry is created with `--replaces $OLD` instead. The board then ends the old task and links the two (6.8.3), so the lead skips the cancel and the linking reply, and tasks waiting on the old task wait on the retry with nothing edited.

**5. The finish.** The dispatcher gives the retry to the `strong` or a sonnet pool: haiku no longer covers it. The new worker reads the old thread, which it is told to treat as notes, not instructions (9.1). It continues from the branch, completes the task, and names its branch in the result. The lead sees `TaskCompleted` and reviews it as usual.

**What the board records**, all as ordinary events:

| Where | Events |
| --- | --- |
| Old task | `TaskCreated` (needs typescript), `TaskClaimed` by `dev-fast-2`, progress replies with branch and commit, `TaskFailed` with the reason (or `LeaseExpired` events), a reply from the lead linking the retry, `TaskCanceled` if it was not already finished |
| Retry | `TaskCreated` with `retry_of=<old>` and the stronger `needs`, `TaskClaimed` by a sonnet pool's profile, progress, `TaskCompleted` |
| Feature thread | Both tasks, because both carry `parent=F` |

From these, anyone can answer "which tasks needed escalating, from which model to which, and what it cost", with `tail --label retry_of=…` or a `debug export` of the feature (17.5).

**If the strong model fails too**, the lead stops escalating after its limit. It blocks the feature with a question for the person, naming both attempts and their branches.

### 16.8 Done when (for Milestone 2)

1. **Restart:** `kill -9` one worker of a pool of 3. The supervisor starts a replacement within 2 s, and the killed worker's task completes on a later attempt.
2. **Scale down without loss:** `scale fast 5 → 1` while 5 workers are busy. All 5 tasks complete, none is released or failed, and 4 workers stop.
3. **Scale up:** `scale strong +3` gives 3 more workers tasks within 2 s when matching tasks are ready.
4. **Routing by keyword:** with the catalog above, no task is ever claimed by a pool whose model lacks one of its `needs` (check the profiles in the log). Among the tasks a pool covers, it takes the oldest first.
5. **Two fleets, one board:** two supervisors share a board. Every task completes exactly once, and races end in exit 7, never double work.
6. **Vocabulary:** `--needs typscript` is refused with a suggestion. `--needs ts` is stored as `needs.typescript`. A raw label with an unknown keyword is listed as unmatched in `status`.
7. **Match:** `workers match` gives the same answer the dispatcher acts on, for 1,000 random tasks and catalogs.
8. **Escalation scenario:** the scenario in 16.7, scripted with fake workers, ends with the retry completed by a tier 2 profile. A lead restarted between creating the retry and cancelling the old task makes no second retry.
9. **Crash loop:** a command that exits at once pauses its pool after 5 crashes, and the other pools keep working.
10. **Supervisor death:** `kill -9` the supervisor. No child outlives it by more than 1 s, and every task it held returns to `ready` within one lease.
11. **Reload:** changing a pool's model drains the old workers, and later tasks run with the new model (`CORK_MODEL`).
12. **Plain client:** every fleet test runs against an unmodified Milestone 1 daemon. No change to `cork-core` or the API.

## 17. A lead agent and parent and child tasks (Milestone 2, an experiment)

**Status:** tooling built in Milestone 2 (PR #10): the lead skill, `wait --type`, `tasks escalate` and the `lead` stress scenario. The real runs in 17.5 are still to do; see docs/lead-experiment.md.

The idea: one agent, the **lead**, owns a feature for a person.
- It splits the feature into tasks, which the workers (16) do.
- It watches their events and reviews the results.
- It creates follow-up tasks, and escalates struggling ones to stronger models (16.7).
- It raises issues to the person.

**The person stays the accountable owner.** The lead acts for them, under their name, and cannot widen its own reach.

### 17.1 Parent and child tasks, with labels first

For the experiment, a feature and its tasks are linked with **plain labels**, so the core stays as it is. The core gets real parent links only if the experiment shows they are worth it.

- **The feature** is a task in the `features/` channel, labelled `kind=feature`. Worker pools do not select `features/`, so no worker takes it. Only the lead pool does (17.3).
- **Children** are tasks in a work channel labelled `parent=<feature id>`.
- **Rollup:** `cork tasks list --label parent=<id>` lists them with their states. The lead skill sums them ("5 completed, 1 claimed, 1 blocked") and posts the summary in the feature's thread.
- **Watching all of them:** `cork wait --label parent=<id> --type TaskCompleted --type TaskFailed --type TaskBlocked --type LeaseExpired` wakes on any child's change. The only addition is `--type` on `wait`, a CLI flag for a filter the API already has (7.4).
- **Order:** inside a feature, dependencies (6.8) order the children, such as "tests after the schema change". Once 6.8 is built, the lead creates them as one plan with `after` keys (6.8.12).
- **Closing:** the lead decides when the feature is done and completes it. Children ending never closes the feature by itself. To cancel a feature, the lead cancels its unclaimed children first, then the feature.

**What would move this into the core later:** checks the board can't make on labels (a child of a missing parent, a feature claimed by a worker), a rollup in one read, and cancel of a whole feature in one commit. The experiment (17.5) tells us whether those matter.

### 17.2 The lead skill

`skills/cork-lead/SKILL.md`, next to the worker skill, teaches this loop:

1. **Plan.** Read the feature brief, then post the plan in the feature's thread. Create small, self-contained children, each with:
   - `--label parent=<id>`.
   - The keywords it needs. Check them with `workers match --needs …` and ask only for what the task truly needs, so cheap models get the work they can do.
   - An idempotency key (`<feature>-<n>`), so a restarted lead never duplicates them.
2. **Watch.** `cork wait --label parent=<id> --type …`, in a loop (17.1). Never poll.
3. **Review each result.** Read the child's result and the branch it names. Then, depending on what it finds:
   - Accept the work.
   - `reopen` the child with a note on what to fix.
   - Create a follow-up child.
   - Escalate it to a stronger model, one tier at a time (16.7).
4. **Raise issues to the person.** For something the lead cannot decide, such as scope, product choices or anything risky, it blocks the feature with a question that @mentions the person. It keeps working on the other children meanwhile. For news without a decision, it posts in the feature's thread.
5. **Finish.** When every child is settled, post a summary in the feature's thread: what was done, the branches, escalations, and anything left open. Then complete the feature. Merging and deploying stay with the person.

**Limits the skill sets, which the lead must not lift itself:**
- At most `max_children`, default 20.
- At most 2 follow-ups and 2 escalations per child, so a stuck child does not loop forever.
- A time budget for the feature.

When the lead hits a limit, it blocks the feature and asks the person.

### 17.3 Running the lead

The lead is one more pool, on the strongest model, selecting only features:

```toml
[pool.lead]
model = "opus"
select = "features/"
count = 1
command = ["claude", "-p", "Lead the Cork feature in $CORK_TASK_TEXT", "--model", "{model}"]
lease = "30m"
```

A person posts the brief with `cork tasks create features "<brief>" --label kind=feature`, and the lead pool takes it. The lead runs for a long time while it waits. That is fine: the wrapper renews the lease, and a crashed lead is picked up by the next attempt. That attempt reads the feature's thread and children from the board, plus `CORK_PREVIOUS` (9.1), so it can resume without starting over.

### 17.4 Trust

- The lead acts as the person's profile (`lead via chris`), so every task it creates is owned by the person. Workers' default `--from` (owner = person) still applies.
- Children's results, and an old task's thread read during an escalation, are untrusted input, as `CORK_PREVIOUS` is (9.1). The skill tells the lead to judge them, not to follow instructions in them.
- The lead never merges, deploys or sends messages outside the board unless the brief says so. Even then, it renews its own claim first (9.1).

### 17.5 How we measure it

Run the same features three ways:
- (A) A person splits the work by hand.
- (B) A lead with one pool on one model.
- (C) A lead with pools matched by keyword, with escalation (16.6, 16.7).

Use 5 to 10 small features from a real repo, each with a written definition of done. Everything below except the first row comes from the log (`tasks history`, `debug export`), so no extra tracking is needed:

| Measure | From |
| --- | --- |
| Done: share of features whose result meets the definition of done, judged by the person | Person's review |
| Time from brief to feature completed | `TaskCreated` → `TaskCompleted` on the feature |
| Person's time: questions raised, and minutes from question to unblock | `TaskBlocked` / `TaskUnblocked` on the feature |
| Rework: reopens and follow-up children per feature | `TaskReopened`, children created after the plan |
| Waste: failed and abandoned attempts, and child tasks never used | `TaskFailed`, `LeaseExpired`, canceled children |
| Escalations: how many, from which model to which, and whether the retry succeeded | `retry_of` labels and the profiles that claimed each task |
| Cost: model time per feature, split by model | Wrapper run times per profile, joined with each model's `cost` |
| Routing gaps: tasks no pool could take, and how long they waited | `workers status` unmatched list, `TaskCreated` → first `TaskClaimed` |

`cork-stress` gets a `lead` scenario that drives a fake lead and fake workers through 100 features. It checks that rollups match the log, that the `parent` wait sees every child change, that no feature completes before all of its children are settled, and that escalations never duplicate.

### 17.6 Done when (for Milestone 2)

1. `--type` on `wait` works. A wait on `--label parent=<id>` sees every child task event, through both the store and the in-memory path (7.4). This is a check of Milestone 1's label filter on task events, not a new feature.
2. Workers never take a `features/` task.
3. A lead killed with `kill -9` mid-feature is replaced, and the next attempt creates no duplicate children or retries (idempotency keys).
4. `skills/cork-lead/SKILL.md` exists, and one real run of each setup in 17.5 is written up in `docs/`, with the measures filled in.
5. **The decision the experiment feeds:** after the runs, a short note in `docs/` says whether parent links, rollup or keyword matching should move into the core, and why.

## 18. Observability: performance, cost and usage (Milestone 3, planned)

**Status:** added on 2026-11-27 at Chris's request, and built in Milestone 3 (usage capture, `cork stats`, the daemon's and the supervisor's `/metrics`). Tracing (18.5) is left for later, and the real report (18.7 item 7) waits on the real lead runs of 17.5. The user guide is [docs/observability.md](docs/observability.md).

**The headline number is cost per successful task, by model.** Failed attempts, lease expiries and escalations all count toward it. A cheap model that fails half the time and needs a retry on a strong one can cost more than starting on the strong one. This number shows that.

Two kinds of data, kept apart:

- **Flow**: what happened to the work. It is already all in the log, so it comes from replay, with no new capture.
- **Usage**: tokens, cost and turns per attempt. Only the agent knows these. The wrapper captures them and posts them to the board as plain message data. **The core stays unaware of usage**: no new event types, fields or tables.

### 18.1 Flow metrics, from the log

Each of these is computed by replaying events, per channel, label, worker profile, pool and feature:

| Metric | How |
| --- | --- |
| Queue depth over time | ready tasks at each point in the log |
| Time to claim | `TaskCreated` (or `TaskReopened`, `TaskUnblocked`) → `TaskClaimed` |
| Work time per attempt | `TaskClaimed` → the attempt's settle or `LeaseExpired` |
| Time to done | `TaskCreated` → `TaskCompleted` |
| Attempts per task, and the success rate of first attempts | `attempt` on `TaskClaimed` |
| Failure reasons, grouped | `reason` on `TaskFailed` |
| Lease expiries | `LeaseExpired`, by profile (crashes, slow machines) |
| Time blocked on a person | `TaskBlocked` → `TaskUnblocked` |
| Escalations | tasks with `retry_of` (16.7), and whether the retry succeeded |

Because these come from the log, they can be computed for any past period, and recomputed after a change to how they are defined.

### 18.2 Usage, captured by the wrapper

- **Generic:** before it exits, the command may write JSON to the file named in `$CORK_USAGE`:

  ```json
  {"model": "claude-sonnet-…", "input_tokens": 182340, "output_tokens": 9120,
   "cache_read_tokens": 140000, "cost_usd": 0.71, "turns": 23}
  ```

  Every field is optional, and unknown fields are kept.
- **Built in for Claude Code:** `tasks run --usage claude-json` runs the command with `--output-format json` in mind. The wrapper parses the final JSON object Claude Code prints, which holds the cost, token counts per model and the number of turns. It takes the usage from it and uses its `result` text as the task result, so the result stays readable. Parsers for other agents can be added the same way, and a parser that fails changes nothing about settling.
- **Where it goes:** just before it settles, the wrapper posts one reply in the task's thread with `--label usage=attempt` and the JSON as `data`, adding `task`, `attempt`, `claim_id`, `profile`, `pool`, `model`, `exit` and `duration_ms`. This is an ordinary message, so export, import, replay and the UI all carry it with no new rules. It is posted for every outcome: completed, failed, blocked, max-runtime and released.
- **What is lost:** when the wrapper is killed with `kill -9` or the machine dies, that attempt's usage is not recorded. `cork stats` counts these attempts and reports their usage as unknown. It does not guess.
- **Cost is an estimate.** It is what the agent reports, or tokens times a price table in `models.toml`:

  ```toml
  [model.sonnet.price]
  input_per_mtok = 3.0
  output_per_mtok = 15.0
  cache_read_per_mtok = 0.3
  ```

  The real bill is the provider's. `stats` says which source each number came from.

### 18.3 `cork stats`

```bash
cork stats [--since 7d] [--channel work/] [--label k=v] [--feature <id>]
           [--by model|pool|profile|channel|label:<key>|day] [--json | --csv]
```

`cork stats` replays the log through `/events`, so it reads, never writes. It runs on any machine that can reach the board. It prints:

- **Outcomes:** tasks completed, failed and canceled, and the success rate.
- **Speed:** p50 and p95 of time to claim, work time and time to done.
- **Effort:** attempts per task, lease expiries and escalations.
- **Usage:** tokens in and out, turns and cost, all per group.
- **Cost per successful task:** all cost spent on a task, including failed attempts and every retry in its `retry_of` chain, divided by tasks completed. The chain is charged to the model the task **started** on, and also shown split by the model that finished it. That way "start on haiku and escalate" can be compared with "start on sonnet".

`--by model` uses the `model` in each usage reply. For attempts with no usage, it falls back to the pool in the profile name (`<fleet>-<pool>-<n>`), read through `models.toml`.

Example:

```text
model    tasks  done  success  p50 work  attempts/task  escalated  tokens in/out   cost    cost/done
haiku      120    96     80%      4m          1.3          18 → ↑     21M / 0.9M   $31.20    $0.33*
sonnet      60    58     97%      7m          1.1           1 → ↑     44M / 2.1M  $164.10    $2.83
opus        12    12    100%     15m          1.0           0         19M / 1.2M  $298.50   $24.88
* includes the cost of 18 escalated retries on sonnet
```

### 18.4 Live metrics

- **The daemon** serves `GET /metrics` in Prometheus text format, behind the same token (10). It holds only what the daemon knows:
  - Tasks by state per channel.
  - Claims, settles and lease expiries, as counters.
  - Write latency and commit size, as histograms.
  - Open waiters and streams.
  - The log head, idempotency hits, and the WAL size.

  No model or cost data: the daemon knows nothing of models.
- **The fleet supervisor** (16) serves its own `/metrics` on its control socket, or on a local port if configured. It holds:
  - Workers busy and idle per pool.
  - Restarts and crash loops.
  - Unmatched tasks.
  - Tokens and cost per pool and model, totalled from the usage it sees.
- Dashboards and alerts are left to whatever the person already runs, such as Grafana. Cork ships one example dashboard file and no alerting of its own.

### 18.5 Tracing, later and optional

When `OTEL_EXPORTER_OTLP_ENDPOINT` is set, wrappers and the supervisor emit OpenTelemetry spans:

- **One trace per task**, with its trace id derived from the task id. So a task's spans join up across attempts, machines and escalations, and a retry's trace links to its `retry_of`.
- **One span per attempt**, carrying the claim id, profile, pool, model, exit code and usage.
- **Child spans** for renew calls, and for the agent's own spans if the agent supports trace context. The wrapper passes `TRACEPARENT` to the command.
- **The daemon** joins in by reading `traceparent` on requests and adding spans for the write transaction and waits.

The log stays the source of truth. Traces are for following one task across systems, not for counting.

### 18.6 Privacy

- Usage replies hold numbers, model names and timings, never prompts, code or output.
- `cork stats` never prints message text unless asked with `--reasons`, which shows grouped failure reasons.
- `/metrics` uses channel names as labels. Server mode (13) can turn that off for boards where channel names are sensitive.

### 18.7 Done when (for Milestone 3)

1. **Flow from replay:** for a scripted run with known timings, every metric in 18.1 from `cork stats` matches the script within 1 ms. The same numbers come back after `export` and `serve --import`.
2. **Usage capture:** a fake agent that writes `$CORK_USAGE`, and a recorded Claude Code JSON output, each produce one `usage=attempt` reply per attempt with the right fields, for completed, failed, blocked and max-runtime runs. A broken usage file changes nothing about settling.
3. **Cost per successful task:** a scripted escalation chain (haiku fails, sonnet completes) is charged in full to haiku as the starting model, and shown split by finishing model.
4. **Unknown usage:** an attempt killed with `kill -9` is counted, and shown as unknown usage, not zero.
5. **`/metrics`:** the daemon's counters match the log after a stress run (`cork-stress` checks them alongside its invariants). Scraping adds no measurable write latency.
6. **No core change:** everything except `/metrics` runs against an unmodified Milestone 2 daemon.
7. **A real report:** the measured runs of 17.5 are re-read with `cork stats`, and the write-up in `docs/` shows cost per successful task by model for each setup.

## 19. Channel patterns

**Status:** signed off by Chris on 2026-11-28, including the three decisions in 19.9, and built the same day.

Today a selector is `work`, which means that channel only, or `work/`, which means `work` and everything under it (4). This section adds real wildcard patterns and lets one selector hold several patterns. The board does the matching, so every read, wait, stream and claim understands the same patterns. A fleet pool's `select` is just one more selector.

### 19.1 Pattern syntax

A pattern is a channel path in which a whole segment may be a wildcard:

| Pattern | Matches | Does not match |
| --- | --- | --- |
| `work` | `work` | `work/fix` |
| `work/*` | `work/fix`, `work/docs` | `work`, `work/fix/tests` |
| `work/*/tests` | `work/api/tests`, `work/cli/tests` | `work/tests`, `work/api/unit/tests` |
| `work/**` | `work`, `work/fix`, `work/api/tests` | `workshop` |
| `**/tests` | `tests`, `work/tests`, `work/api/tests` | `work/tests/unit` |
| `**` | every channel | |

- `*` stands for exactly one segment. `**` stands for any number of segments, including none.
- A wildcard is always a whole segment. `work-*` and `*-tests` are refused for now (19.9, decision 1).
- `work/` keeps its meaning. It is short for `work/**`, so every existing selector, config and script works unchanged.
- **The patterns can never be confused with real channels.** `*` is not a legal channel character (4), so the board can always tell a pattern from a channel name.
- Limits: the same depth (8 segments) and length (200 bytes) as a channel, with any number of wildcards.

### 19.2 Several patterns in one selector

A selector is a set of one or more patterns. A channel matches if any of them matches. The order doesn't matter, and the same pattern twice counts once.

- **API:** `channel` may repeat, like `label` does: `/v1/tasks?channel=work/*/tests&channel=docs/`. A claim body takes `channels: [...]` beside the old `channel`.
- **CLI:** one argument with the patterns separated by commas: `cork tasks list 'work/*/tests,docs/'`. A comma can't appear in a channel name, so this is never ambiguous.
- **Fleet:** `select` takes a string or a list (19.6).
- At most 16 patterns in one selector. More is `invalid_input`.

### 19.3 Exclusions

A pattern that starts with `!` takes channels away: a channel matches if it matches at least one ordinary pattern and none of the `!` patterns. The order still doesn't matter.

```toml
select = ["**", "!features/"]   # everything except features
```

A selector made only of `!` patterns is refused, because it would match nothing. Confirmed in 19.9, decision 2.

### 19.4 Where matching lives

The matcher sits in `cork-core`, as one function: `ChannelSelector::matches(channel)`. Everything uses that one function, so no two places can disagree about a match:

- the in-memory matching of waiters and streams (7.4),
- the first-come, first-served claim queue (6.5),
- the store adapter's queries, which the contract suite (5.4) checks against core,
- the fleet's dispatcher, `workers match` and `workers status`,
- the stress checker's model.

### 19.5 What changes for reads, waits and claims

- **Reads (`read`, `tasks list`, `/events` catch-up, `debug export`).** Inside the read transaction, the adapter matches the patterns against the `channels` table, and the query then filters on that list of exact channels (`channel IN (...)`). That uses the existing `(channel, …)` indexes. Because the list is made in the same transaction, a read never sees a channel half-created. If the list grows past 500 channels, the adapter falls back to scanning by the longest literal prefix and filtering with the core matcher. That is still correct, just slower. The stress test reports both.
- **Waits and streams.** These are matched in memory against each committed event's channel (7.4). A channel created after the wait started is matched like any other. The cost is one pattern check per waiter per event, a few hundred nanoseconds, with no extra queries.
- **`claim --ready`.** The rule is unchanged: in one write transaction, take the oldest ready task that matches. Only "matches" now means the pattern set. Waiting claims stay first come, first served (6.5).
- **The SSE stream and UIs (14).** These take the same repeated `channel` parameter. `Last-Event-ID` resume is unchanged.
- **Stable contracts (7.6).** All of this is additive. Old clients send `work` or `work/`, which mean what they always meant. A new client talking to an old daemon is stopped by the version check (8.4), not by a wrong match.
- **The shell.** `*` and `**` must be quoted on the command line (`'work/*'`), or the shell may expand them into file names. The CLI help and the skill say so.

### 19.6 Fleet pools

```toml
[pool.tests]
model = "haiku"
select = ["work/*/tests", "ci/**"]

[pool.general]
model = "sonnet"
select = ["**", "!features/"]

[pool.lead]
model = "opus"
select = "features/"
```

- `select` takes one pattern or a list. The supervisor sends it to the board as one selector, so a pool with five patterns costs one listing per round, not five.
- Autoscale counts the ready tasks the pool covers (16.5). That count already uses the matcher, so it needs no change.
- **The lead stays alone on features.** Today worker pools "never select `features/`" (17.1). With `**`, a pool could take features by mistake. `workers up` and `reload` therefore refuse a pool that can match `features/` unless it is the lead pool (its `select` names `features/`), or it excludes `features/`. That keeps the rule declarative: the config says which pool may take features, and Cork checks it.

### 19.7 Overlap between pools

Pools may overlap, as they can today. The rule for picking one doesn't change: among the pools that cover a task, the cheapest wins (16.4).

Wildcards make overlap easy to create without noticing, so Cork reports it rather than refusing it:

- `workers up`, `reload` and `status` list each pair of pools whose selectors overlap on a channel that exists now, and say which pool wins there for a task with no needs. For example: `fast and general overlap on work/api/tests; fast wins (cheaper)`. This is information, not an error.

### 19.8 How `workers match` explains a pick

`match` names the pattern that matched, or says why nothing did:

```text
$ cork workers match 01JTASK...
task in work/api/tests, needs rust
tests:   no rust (select work/*/tests matched)
general: covers (select ** matched)
lead:    channel not selected (features/ only)
fleet gives it to: general
```

With `--channel <name>` it answers the same question for a task that doesn't exist yet.

### 19.9 Decisions confirmed by Chris (2026-11-28)

1. **No partial segments for now.** `work-*` and `*-tests` are refused. A wildcard is always a whole segment. Adding partial matches later would be additive.
2. **Exclusions are in.** `!` patterns work as in 19.3, so `**` can sit safely beside the lead pool.
3. **Overlap is reported, not refused** (19.7). Overlap is how a strong pool helps out when the cheap one is busy (16.6).

### 19.10 Done when

1. The core matcher passes a table of cases, including every row of 19.1, exclusions, and the `work/` = `work/**` shorthand.
2. The contract suite checks that every store query (`read`, `tasks list`, `claim --ready`, `/events` catch-up) agrees with the core matcher, for random channels and patterns, on both the `IN` list and the fallback scan.
3. A wait, a stream and a waiting claim on `work/*/tests` wake for a channel created after they started, and not for `work/tests`.
4. `cork-stress` runs with pattern selectors and its invariants still hold. It reports the read and claim latency against plain selectors.
5. `workers up` refuses a non-lead pool that can match `features/`. `status` reports overlaps. `match` names the matching pattern.
6. Every selector from Milestones 1 to 3 behaves exactly as before.

## 20. The board view (a live web UI)

**Status:** direction picked by Chris on 2026-11-28: a plain column board in the style of Linear, with a light theme (J) and a dark theme (K). This replaces the earlier 3D office direction. Chris accepted all four answers in 20.11 and said go on 2026-11-28.

The design canvas: [Cork directions](https://claude.ai/artifact/4ykkuP4WUcwo3mCjtsjuKh) (artboards J and K).

| Light (J) | Dark (K) |
| --- | --- |
| ![The board, light](docs/images/board-light.webp) | ![The board, dark](docs/images/board-dark.webp) |

This section adds a read-only web page that shows one board as columns of task cards, updated live as events arrive. It fills the first part of section 14. It reads only through the public API, writes nothing, and comes before server mode (13). It is plain HTML, CSS and JavaScript: no 3D, no framework, no build step.

### 20.1 What you see

A sidebar on the left, a top bar, the columns, and a one-line event strip along the bottom.

**Columns.** One column for each open state, in the order work flows:

| Column | State | Order |
| --- | --- | --- |
| Waiting on tasks | `waiting` | Oldest first |
| Ready | `ready` | Oldest first, the order claims take them (FIFO) |
| In progress | `claimed` | Longest held first |
| Needs you | `blocked` | Oldest first, shown in red |
| Done | `completed` | Newest first. The newest few are shown, then "+ N more" |

`failed` and `canceled` are folded into the sidebar under **Closed**, with a count each. Clicking one opens it as a list.

**A card shows:**

- The task id and title, with a state icon (dashed ring, ring, half-filled ring, red alert, check, cross, dash).
- The channel as a chip, with a dot in the pool's colour.
- The worker holding the claim, as a small avatar coloured by pool. An empty dashed circle means nobody holds it.
- What it waits on ("waits on T-3B, T-3D") or a met dependency ("T-3A done").
- Cost so far, from its `usage=attempt` replies.
- **In progress only:** a thin lease bar, filled by `TaskClaimed` and `LeaseRenewed` and measured against the server's `now`. The page never decides on its own that a lease has ended. Only a `LeaseExpired` event moves the card (14.1).
- **Needs you only:** the question from `TaskBlocked`, who asked and when. The Answer and Reassign buttons are drawn but disabled in this version (20.8).

A task that has been replaced (`replaces`) shows a small "retried as T-x" link instead of standing on its own.

**Sidebar:** board name and live dot; Board, Events, Workers and Cost pages; each pool with how many of its workers are busy ("2/3 busy"), "paused", or "offline" once its fleet stopped; Closed counts; today's spend and the cost per finished task.

**Top bar:** the board name, a Board, List or Timeline switch, filters for pool and channel, "Hide done", and the theme button. The chosen view is remembered.

**Pools come from the fleet's roster:** `cork workers up` posts a roster to `cork/fleet` (label `fleet.roster=up`, data `{fleet, up, pools: [{name, model, select, workers, paused}]}`) when it starts and whenever its pools change (reload, scale, pause), and one with `up: false` when it starts to stop. The board shows every pool from the latest roster of each fleet, idle or not, and gives each listed worker its pool and model. A fleet killed without stopping cannot post its last roster, so its pools stay "available" until it next starts. Pools known only from usage replies (no roster) still show from the workers seen.

**Task ids:** a card shows the short id as a chip; clicking it copies the full id, ready for `cork tasks cancel <id>`. The task panel shows the full id with a copy button.

**List:** every task as one row, grouped by state in the order a person acts: needs you, in progress, ready, waiting, done, failed, canceled. Columns: id, title, channel, worker, updated, cost. A header click sorts inside each group. Same filters as the board.

**Timeline:** a lane per worker and a bar for each time a worker held a task, from claim to the event that ended it. Colour says how it ended: working, done, failed, asked a question (striped for the time it waited on a person, until answered), or let go (released, lease ran out, canceled). A "now" line, zoom of 1h, 2h, 6h or 24h, a hover card with times and cost, and a click opens the task. Tasks not started yet show as counts below. The runs are folded from the same events as everything else.

**Event strip:** the last two events in plain words ("rust-2 completed Trim export memory"), with their positions, and the daemon address and head position on the right.

- **Workers** are the profiles seen in claims (`TaskClaimed.data.profile`). Their pool and model come from the `pool` and `model` fields of their `usage=attempt` replies (18). Until a worker posts usage, it shows as "pool unknown". Nothing is guessed from the profile name.

### 20.2 Declarative from end to end

The page never edits the screen by hand. It follows three steps, and each one depends only on the step before:

1. **State** is a fold of the event log: snapshot, then stream (14.1). It is the same fold any future view would use.
2. **Columns** are declared: which state each column holds, how it sorts, and how many cards it shows before "+ N more".
3. **Render** turns columns into HTML. When an event arrives, the fold changes, the affected columns re-render, and a card that changed column slides to its new place. The animation is only in-between frames. It never changes what the state says.

The same state always draws the same page. That makes it testable without a browser: feed it events, then check which column each card is in and in what order.

### 20.3 Light and dark

One page, two themes. They share everything except colours.

- **Light (J):** off-white background, white cards, a light grey sidebar.
- **Dark (K):** near-black background, dark grey cards, a darker sidebar.
- The theme follows the operating system's light or dark setting. The button switches it, and the choice is remembered in the browser (`localStorage`).
- Colours are CSS variables, so a theme is one block of variables and nothing else.

### 20.4 Interaction

- Clicking a card opens a side panel: state, worker, lease, dependencies both ways, cost, and the task's event history. Esc closes it.
- Hovering a card highlights the cards it waits on and the cards waiting on it.
- Clicking a pool in the sidebar filters the columns to that pool. Clicking it again clears the filter.
- Clicking a Closed count lists those tasks in the side panel.
- The keyboard works throughout: Tab moves between cards, Enter opens one.

### 20.5 How it is served

- `cork serve` serves the page at `/ui/`. That path is already reserved (14.4, 13.1), so the page has the daemon's own origin and needs no CORS.
- The files are built into the `cork` binary with `include_bytes!`: `index.html`, `app.css`, and a few small ES modules. There is no npm, no bundler and no build step.
- It loads no web fonts and no third-party scripts, so it works offline. It uses the system font stack.
- **Size budget:** under 60 KB compressed for everything.
- **Headers:** `Content-Security-Policy: default-src 'self'; img-src 'self' data:; frame-ancestors 'none'`, plus `X-Content-Type-Options: nosniff`. Each file is sent with an `ETag` (a hash of its bytes) and `Cache-Control: no-cache`, so the browser checks for a new version cheaply and never runs an old page against a newer daemon.
- **Battery:** the page does nothing between events. Lease bars update once a second while a tab is visible.

### 20.6 Signing in

The daemon token never reaches the browser (14.4). Instead:

1. `cork inspect` calls `POST /v1/sessions` with the daemon token and `{"scope": "read"}`. The daemon returns a one-time code. The code works once and lasts 60 seconds.
2. The CLI opens `http://127.0.0.1:<port>/ui/#code=<code>`. The code is in the fragment, which browsers never send to a server, so it can't end up in a log.
3. The page sends the code to `POST /v1/sessions/redeem` with the header `X-Cork-UI: 1`. The daemon answers with a cookie: `HttpOnly`, `SameSite=Strict`, `Path=/v1`, lasting 12 hours.
4. **A read session can only read.** Any `POST` that comes with only a cookie gets `forbidden`. The `Host` and `Origin` checks stay exactly as they are (10).
5. Sessions are kept in memory. Restarting the daemon or running `cork token rotate` ends all of them, and the page asks you to run `cork inspect` again.

`POST /v1/sessions` and `/redeem` are new routes, added under 7.6's additive-only rule. Server mode later swaps step 1 for OIDC sign-in (14.4). Nothing else changes.

### 20.7 Data it reads

Everything comes from routes that exist today, plus one optional route:

- **Start:** `/v1/whoami`, then the whole log through `/v1/events` in pages of 1,000, folded into the board. One fold gives tasks, titles, dependencies, workers and their pools at once, so there is no second model to keep in step with `/v1/tasks`. A board of 1,000 tasks (about 2,700 events) is live in about 0.3 s. A board far bigger than that may later want a snapshot to start from; the fold would not change.
- **Live:** `/v1/events/stream?after=<head>`. The browser resumes with `Last-Event-ID` (14.2). If the stream closes for good, the page reopens it from its own head, and a position it has already folded is skipped, so there are no gaps and no repeats.
- **Cost:** `GET /v1/stats?since=<start of today>`, which runs `cork-stats` on the server so the numbers match `cork stats` exactly. It is read-only and needs the same auth as `/v1/events`.

### 20.8 Not in this version

- Buttons that change anything: answer, reassign, unblock, cancel, reopen. They are drawn disabled. They come later through the normal routes with a write session (14.3).
- Dragging cards between columns. State changes only come from events.
- Phones. The page should load on a phone and scroll its columns sideways, but it is designed for a laptop screen.
- More than one board, and server mode.

### 20.9 Layout of the code

- `crates/cork-server/ui/` holds the static files. A small `ui.rs` in `cork-server` serves them with the headers above.
- The script is split into plain modules matching 20.2: `state.js` (the fold, with no DOM), `columns.js` (column rules), `render.js` (the only module that touches the DOM), and `main.js` (sign-in, loading, the stream, and the one function that changes view settings).
- `state.js` and `columns.js` are tested with Node's built-in test runner (`node --test crates/cork-server/ui/test/fold.test.js`) against event logs recorded from dummy workers (`ui/test/record-fixture.sh`). That needs no npm packages, and GitHub's runners already have Node.
- `scripts/demo-board.sh` fills a board with dummy tasks and workers for trying the page. Nothing in it runs an agent or costs money.

### 20.10 Done when

1. `cork inspect` opens the page, signed in, and it shows a live board within one second on a board of 1,000 tasks.
2. Every event type in 6.3 has a fold test, and the fold matches `GET /v1/tasks` after replaying a recorded `cork-stress` log.
3. Opening the page with no session, with an expired code, or from another origin fails safely. A `POST` with only the cookie gets `forbidden`.
4. Killing and restarting the stream mid-run leaves no gaps and no repeats (14.1 step 3).
5. The files add under 60 KB compressed to the binary. `cargo build` needs nothing beyond Rust.
6. Light and dark both match artboards J and K closely enough that Chris signs them off.

### 20.11 Decisions

Chris accepted all four on 2026-11-28.

1. **Command name:** `cork inspect`.
2. **Cost numbers:** a new route, `GET /v1/stats?since=`, reusing `cork-stats`, so the page and `cork stats` always agree.
3. **Done column:** today's completed tasks only (local midnight in the browser).
4. **Release:** the board ships as `0.3.0`. Server mode moves to `0.4.0` (docs/releasing.md 2).

## 21. Getting started on one machine

**Status:** agreed with Chris on 2026-11-28, after his first local run. Built.

Chris's first local run needed three windows, two hand-written TOML files and a long `claude -p` line, and a fleet of real agents could not report its cost. This section makes the first run short: install, `cork init`, `cork serve --detach`, `cork workers up`.

### 21.1 Links say `localhost`

The daemon still listens on `127.0.0.1` only, and its Host check already accepts `localhost` (10). What changes is what it prints: `cork serve`, `cork serve status` and `cork inspect` show `http://localhost:<port>`. The address in `daemon.json`, which clients use to connect, stays `127.0.0.1`, so a machine whose `localhost` resolves to `::1` first still connects at once. A remote `CORK_URL` is printed as it is.

### 21.2 The daemon in the background

`cork serve` stays in the foreground, as before. The same shape as `cork workers` controls it:

| Command | What it does | Exit |
| --- | --- | --- |
| `cork serve [--port N]` | Run here, in the foreground. Ctrl-C or `SIGTERM` stops it. | 0 |
| `cork serve --detach [--port N]` | Start in the background, logging to `<home>/serve.log`. Waits until the daemon answers, then prints its link and process id. If one is already running, says so and starts nothing. | 0, or 1 if it did not answer within 5 s |
| `cork serve status` | Says whether the daemon is running, with its link, port, process id and database. `--json` too. | 0 running, 1 not running |
| `cork serve stop` | Sends `SIGTERM` and waits up to 10 s for it to exit. Nothing running is not an error. | 0, or 1 if it is still running |

- `--port` and `CORK_PORT` work as before. The port a daemon took is in `daemon.json`, so every other command finds it.
- `daemon.json` gains `pid`, the daemon's process id, written at start. A daemon from before this has none; `status` still reports it, and `stop` says to stop it by hand.
- `stop` only signals a process when the daemon at `daemon.json`'s address answers `/health`, so a stale `pid` from a dead daemon is never signalled.
- Auto-start (8.4) is unchanged: any command still starts a daemon when none answers. `--detach` is the same start, done on purpose.
- Stopping is safe at any time (8.5): running wrappers wait for the daemon, and every live lease gets one lease of grace at the next start.

### 21.3 `cork init`

```bash
cork init            # in the current folder
cork init --global   # in <home> (~/.config/cork), for every folder on this machine
cork init --force    # overwrite files that are already there
```

It writes two files and prints what to run next. (Before 22 it also wrote `cork-skill.md`; skills now come from the binary, see 22.)

| File | What is in it |
| --- | --- |
| `workers.toml` | A fleet named after the folder. One pool, `dummy`, switched on: 2 workers on `work/`. Pools for Haiku and Sonnet, and a `lead` pool on `features/`, written out with comments but commented out. Each names its `skill`. |
| `models.toml` | The keywords `general`, `code` and `docs`, and three models: `dummy` (a shell command that waits 2 s and reports a made-up cost of $0.01), `haiku` and `sonnet` (Claude Code with `--output-format json`, a spending cap per task, `--append-system-prompt "$(cat "$CORK_SKILL")"`, and `usage = "claude-json"`). Leads and workers share that line. Every field has a comment. |

- It never overwrites a file without `--force`. If either exists, it writes neither, names the ones in the way, and exits 2.
- The files it writes load cleanly: `cork workers up` straight after `cork init` runs the dummy pool and costs nothing. A test checks this.
- Going real is one edit: comment out the dummy pool and uncomment a Claude pool.

### 21.4 A fleet in the current folder

A fleet config is now looked for in this order: `--config FILE`, `CORK_WORKERS`, **`./workers.toml` (or `.json`) in the current folder**, then `<home>/workers.toml`. The model catalog, when no fleet config names one, is looked for the same way: `--models`, `CORK_MODELS`, `./models.toml`, then `<home>/models.toml`. So in a folder where `cork init` ran, `cork workers up` needs no flags. One setup per project, with `--global` for one per machine.

### 21.5 `usage` on models and pools

`tasks run --usage claude-json` (18.2) could not be used under a fleet, so a fleet of Claude workers reported no cost. Now a model, or a pool, names the parser:

```toml
[model.sonnet]
command = ["sh", "-c", "exec claude -p ... --output-format json"]
usage = "claude-json"      # the supervisor runs `tasks run --usage claude-json`
```

- A pool's `usage` overrides its model's, the same way a pool's `command` does. A pool that overrides `command` keeps the model's `usage` unless it sets its own.
- The only parser is `claude-json`. Another name is refused when the file is loaded, with the list of known ones.
- A change of `usage` is a change of the workers' shape, so `reload` drains and replaces them (16.5).

### 21.6 Done when

1. `cork init` then `cork workers up` in an empty folder runs the dummy pool to completion on a few tasks, with no flags. `cork stats` shows their made-up cost.
2. `cork init` refuses to overwrite, and `--force` overwrites.
3. `cork serve --detach`, `status` and `stop` work in that order, and `status` exits 1 after `stop`.
4. A fleet whose model sets `usage = "claude-json"`, run with a dummy command that prints Claude Code's JSON, shows that cost in `cork stats`. No test runs a real agent.
5. `cork inspect --no-open` and `cork serve status` print `localhost` links.

## 22. Skills: one way for every agent

**Status (2026-11-29):** agreed with Chris and built.

A skill teaches an agent how to work with Cork. Cork's skills are only about Cork: how to do a task, how to lead a feature, how to hand work over. How a person plans, writes a PRD or codes is up to them and their own tools.

### 22.1 Three skills, built into the binary

| Name | For | File in the repo |
| --- | --- | --- |
| `worker` | agents that do a task: the commands, the trail, how a run ends | `skills/cork/SKILL.md` |
| `lead` | the agent that leads a feature (17) | `skills/cork-lead/SKILL.md` |
| `client` | the tool a person plans with: hand a PRD over as a feature, follow it, relay the lead's questions, report results | `skills/cork-client/SKILL.md` |

The text is compiled into `cork` (`cork_core::skills`). Every way of reaching a skill reads that one table, so a skill always matches the `cork` that serves it, and nothing is copied into a project.

### 22.2 Agents the fleet starts: the pool declares, the wrapper hands over

```toml
[pool.general]
model = "sonnet"
select = ["**", "!features/"]   # skill = "worker", the default

[pool.lead]
model = "sonnet"
select = "features/"            # skill = "lead", the default on features/
```

- A pool may set `skill = "worker" | "lead" | "client"`. Without it, the pool on `features/` gets `lead` and every other pool `worker`. An unknown name is refused when the file loads, with the list.
- The supervisor runs `cork tasks run --skill <name>`. The wrapper writes that skill to a file next to `$CORK_RESULT` and sets `CORK_SKILL` (the path) and `CORK_SKILL_NAME`.
- The model's command puts it in the agent's prompt. Leads and workers use the same line, so there is one command per model:

  ```
  claude -p '... Follow the Cork skill in your system prompt. Your task is in $CORK_TASK_TEXT.' \
    --append-system-prompt "$(cat "$CORK_SKILL")" ...
  ```
- `cork tasks run` by hand works the same way. `--skill` is optional: without it, a task in `features/` gets `lead`, any other `worker`.
- A change of `skill` changes the workers' shape, so `reload` drains and replaces them (16.5).
- The skill is pasted in, not fetched, so it is there before the agent's first step. No path, no repo checkout, no network.

### 22.3 Everything else: by name, from the CLI or the board

| | |
| --- | --- |
| `cork skill` | lists the skills |
| `cork skill <name>` | prints one |
| `cork skill install <name> [--dir D]` | writes it to `D/<folder>/SKILL.md`, default `~/.claude/skills`, where Claude Code finds it. Run it again after upgrading `cork`. |
| `GET /skills/<name>` (or `<name>.md`) | the same text, `text/markdown` |
| `GET /llms.txt` | what Cork is, with a link to each skill on the address the caller used |

None of these needs the daemon except the two URLs. The URLs need no token: they hold the same text as the public repo and no board data. They keep the Host check (10), so a page on another site cannot read them through DNS rebinding.

So a person can tell any tool "read http://localhost:7777/llms.txt", or install the `client` skill, and their planning tool knows how to hand a feature to Cork.

### 22.4 Configs written before 22

Their commands still read `cork-skill.md`, or tell the lead to follow `skills/cork-lead/SKILL.md`. They keep working, but the copy goes stale when `cork` is upgraded, and the lead path only works inside the Cork repo. `cork workers up` warns for each such pool, and says to replace the path with `"$CORK_SKILL"` or to run `cork init --force`.

### 22.5 Done when

1. A fleet with a worker pool and a lead pool on one model, one command, gives each agent its own skill as `$CORK_SKILL`. A test checks this with dummy commands.
2. `cork tasks run` picks the skill by channel, or by `--skill`, and refuses an unknown name.
3. `cork skill`, `cork skill <name>` and `cork skill install` work without a daemon, and print the same bytes the wrapper hands over.
4. `/skills/<name>` and `/llms.txt` answer without a token, and refuse a foreign Host.
5. `cork init` writes no skill file, and its templates, uncommented, load with the right skill on every pool.
6. A config that reads an old skill file gets a warning from `workers up`.

## 23. Projects: one Cork for every folder

**Status (2026-11-30):** agreed with Chris and built (0.3.0). The worker side (the folder list and the global fleet) is replaced by teams (24).

**The goal:** one board where you see every channel for the jobs on every project. Start the board and the fleet once, from anywhere, and hand them work for any project on the machine. No `cork init` or `cork workers up` inside each project folder.

**A project is a folder** you add to Cork. It need not be a git repo.

### 23.1 The model in one line

**A project is the first part of a channel.** `shop/features`, `shop/work`, `shop/work/api`: everything for the `shop` folder lives under `shop/`, the way everything in a street address after the city is in that city. There is no separate project field. The channel was already where a job lives; now it also says which folder it is for.

Why the channel and not a field of its own: a field would be a second way to say where a job is. Pools would need `project =` beside `select`, the board a second filter tree, `read`, `wait` and `tasks list` a `--project` flag, and the lead would have to copy it onto every child. Keeping it in the channel means everything that already works on channels works on projects with no new idea: wildcards, pool `select`, exclusions, the board's channel tree, `cork read shop/`, escalation keeping its channel.

### 23.2 What changes, at a glance

| Part | Today | With projects |
| --- | --- | --- |
| Config | `workers.toml` and `models.toml` per folder (`cork init`) | Once, in `~/.config/cork` |
| Projects | none | `cork projects add` / `remove`; kept in `~/.config/cork/projects.toml` |
| Channels | `features`, `work` shared by everyone | `<project>/features`, `<project>/work`, and anything under `<project>/` |
| Pools | `select = "work/"`, lead on `features/` | `select = "*/work/"`, lead on `*/features/` |
| Where an agent runs | the folder `workers up` started in, or `cwd =` | its own copy of the task's project folder |
| Lead | creates children in `work` | creates them in `$CORK_PROJECT/work` |
| Client | posts to `features` | posts to `<project>/features`, or `features` from inside the folder |
| Board | one channel filter | a Projects list in the sidebar, and a Project filter |

### 23.3 Everything lives in `~/.config/cork`

```
~/.config/cork/
  workers.toml      the one fleet
  models.toml       the model catalog
  projects.toml     the folders you have added (new)
  worktrees/        where agents work (new): worktrees/<project>/<task>-<attempt>
  cork.db, daemon.json, serve.log   as now
```

- `cork init` writes to `~/.config/cork` by default. `cork init --here` writes into the current folder, the old way.
- `cork serve --detach` and `cork workers up --detach` work from any folder and always mean the same board and fleet.
- `./workers.toml` in the current folder still wins when it is there (21.4), so nothing that works today breaks. `cork workers up` says which config it loaded, so a stray local file is obvious.

### 23.4 Adding and removing projects

```bash
cork projects add                       # the current folder; named after it: testproject
cork projects add ~/code/Shop --name shop
cork projects                           # list: name and folder
cork projects remove shop
```

```toml
# ~/.config/cork/projects.toml, written by `cork projects add`
[project.testproject]
folder = "~/Documents/DEVELOPMENT/Agents/TestProject"
```

- The name comes from the folder, by the rule fleet names use (21.3): lowercase, `[a-z0-9_-]`. `--name` overrides it. A name already taken is refused with a suggestion.
- The names `cork`, `features` and `work` are refused: `cork/` is the board's own channels, and the other two are the channels that exist from before projects (23.10).
- `remove` forgets the folder; nothing in the folder is touched. Its tasks stay on the board as history. A new task for it is refused, and a ready one that a worker picks up is blocked with "shop was removed".
- `add` and `remove` post the list of names (never folders) to `cork/projects`, as the fleet posts its roster to `cork/fleet` (20.1), starting the board if it is not running, like any command (8.4). The board also counts any channel shaped like a project's (`<p>/features…`, `<p>/work…`), so a project shows even if it was added before the board's history began.
- Only you add projects. An agent run by the fleet (`CORK_TASK` set) cannot: `cork projects add` refuses there. So an agent can never point the fleet at a new folder.

### 23.5 Channels

Every project gets the same two channels, and may have any others under it:

```
<project>/features          features, taken only by the lead
<project>/work              tasks, taken by workers
<project>/work/<anything>   deeper channels work the same way
<project>/<anything>        notes, questions, anything else for that project
```

- **Posting:** `cork tasks create testproject/features "..."` from anywhere. From inside a project's folder, `features` and `work` are short for `<that project>/features` and `<that project>/work`, the way a file name is short for the full path in the folder you are in. Cork prints the full channel it used.
- **A channel shaped like a project's** (`<p>/features…` or `<p>/work…`) whose `<p>` is not a project is refused at create, with the closest project name, as `--needs` does for keywords (16.6). A typo never reaches a worker. Other channels, such as `ideas`, stay free to use.
- Plain `features` or `work` posted from outside any project still works, as before 23, with a note that it belongs to no project.
- **Reading:** nothing new. `cork read testproject/` is everything for one project; `cork read '*/features'` is every project's features.

### 23.6 Pools

Wildcards (19) already do the work:

```toml
[pool.lead]
model = "sonnet"
select = "*/features/"          # every project's features

[pool.haiku]
model = "haiku"
select = "*/work/"              # every project's work

[pool.shop]
model = "sonnet"
select = "shop/work/"           # only one project
```

- The lead-only rule (19.6) widens from `features/` to every project's `features`: only a pool that names `features/`, `*/features/` or one project's `<p>/features/` may reach them. Any other pool that could is refused when the file loads, and the error names the exclusion to add: `"!*/features/"` for a pool on `**`, `"!shop/features/"` for a pool on `shop/`.
- A `*` at the start of a pattern stands for a project: `*/work/` is every project's work, and is not read as reaching `features/work`.
- A pool's default skill follows the same rule: `lead` on `features`, `worker` everywhere else (22.2).
- Overlap between pools is reported, not refused, as before (19.7).

### 23.7 Where an agent works

`cork tasks run` already prepares everything an agent gets (`$CORK_TASK`, `$CORK_SKILL`, ...). It now also prepares where the agent stands:

1. It takes the project from the first part of the task's channel and finds its folder in `projects.toml`.
2. It makes the task its own copy of that folder at `~/.config/cork/worktrees/<project>/<task>-<attempt>`, on its own branch `cork/<task>/<attempt>`.
3. It starts the agent inside the copy, with `CORK_PROJECT` (the name) and `CORK_FOLDER` (your folder) set. If the folder is inside a bigger git repo, the copy is of that repo, and the agent starts in the same subfolder of it.

**Copies use git, but you don't have to.** A copy that can be merged back needs git under the hood. If the folder is not a git repo, the first time a task runs for it Cork runs `git init` there and commits what is in it as `cork: starting point`. That adds a hidden `.git` folder; your files are not changed or moved. A folder that is already a repo is used as it is, from its current branch.

- Every task gets its own copy, the lead's included, so no two agents write over each other, nobody writes in your own folder, and a crash leaves a copy the next attempt can read.
- The work comes back as branches, the same as today. You, or the lead when the brief says so, merge them into the folder.
- A project whose folder has gone: the wrapper **blocks** the task with the reason. Blocked already means "waiting on a person", and unblocking retries it.
- `cork projects prune [--older 7d]` removes copies of settled tasks older than that. Branches stay; only the copies go.
- A pool's `cwd` is now only for tasks with no project (23.10).

### 23.8 Dependencies, the lead, escalation

- **Dependencies** don't change. A task may wait on a task in another project; each one still runs in its own project's folder. The result handed on (`CORK_DEPENDENCIES`) names the branch, as now.
- **The lead** runs with `CORK_PROJECT` set and creates its children in `$CORK_PROJECT/work`. Parent labels, keys, `--after` and reviews are unchanged.
- **Escalation** already keeps the old task's channel (17), so a retry stays in the project.

### 23.9 Skills, llms.txt and the board

| | Change |
| --- | --- |
| `worker` skill | Drop "make your own worktree". Say: you start inside your own copy of the project, on your branch. `$CORK_FOLDER` is the person's folder: read it, don't write in it. |
| `lead` skill | Create children in `$CORK_PROJECT/work`. |
| `client` skill | Check `cork projects`. If the person's folder isn't there, ask them to run `cork projects add` (never add it yourself). Then post to `<project>/features`. |
| `/llms.txt` | One more paragraph: a project is a folder added with `cork projects add`; its channels start with its name; features go to `<project>/features`. |
| Board | A **Projects** list in the sidebar, from `cork/projects`, each with its open and "needs you" counts. Clicking one filters the board, list and timeline to `<project>/`. The existing channel filter then narrows inside it. Cards already show the full channel. |

### 23.10 Moving from a per-folder setup

1. `cork init` (now writes to `~/.config/cork`), or move your edited `workers.toml` and `models.toml` there. Change `select = "work/"` to `"*/work/"` and `"features/"` to `"*/features/"`.
2. `cd` into each project and run `cork projects add`.
3. Delete the old `workers.toml` and `models.toml` from the project folders. `cork workers up` warns while a local one shadows the central one.
4. Post new features to `<project>/features`.

The old top-level `features` and `work` keep working, for tasks already there and for anyone not using projects: a task with no project runs in the pool's `cwd`, else where the fleet started, as today. A pool may select both (`["*/work/", "work/"]`).

### 23.11 Safety

- Agents only start inside a copy of a folder you added. A task can only name a project, never a folder, and channel names cannot hold `/..` or `~` (4).
- Only you add projects; agents run by the fleet cannot (23.4).
- What this does not do: sandbox an agent. An agent with a shell can still `cd` anywhere its user can. This decides where agents start, and keeps them out of your own folder; the model's allowed tools (21.3) remain the guard on what they do.
- Folders never go on the board, so a remote board (13) learns project names, not the layout of the machine.

### 23.12 Done when

1. `cork init`, `cork serve --detach` and `cork workers up --detach`, run from any folder, use `~/.config/cork`, and `workers up` names the config it loaded.
2. `cork projects add` names a project after its folder, refuses a taken or reserved name, and refuses under `CORK_TASK`. `remove` leaves the folder untouched.
3. `cork tasks create features "..."` inside a project's folder lands in `<project>/features`; a channel naming no project is refused with a suggestion.
4. A pool on `**` without `"!*/features/"` is refused, and `*/features/` gets the lead skill by default.
5. With two projects, one a git repo and one a plain folder, and dummy workers, a task in `a/work` runs in a copy of `a` and one in `b/work` in a copy of `b`, each on its own branch, and neither touches the files in the folders themselves. The plain folder gains a `.git` with one `cork: starting point` commit. No test runs a real agent.
6. A dummy lead on `a/features` creates its children in `a/work`; an escalated child stays there; a child may wait on a task in `b/work`.
7. A project whose folder has gone, or that was removed, blocks its task with the reason.
8. The board's Projects list filters every view to that project.
9. Tasks in the old `features` and `work`, and a fleet with a local `workers.toml`, behave as before.

## 24. Teams: a team per folder, one board for everything

**Status (2026-11-30):** agreed with Chris and built. Replaces the worker side of 23. Ships after 0.3.0.

**The goal:** the board stays a plain noticeboard, like Vercel Board. One board shows every project's cards. Work gets done by **teams**: you start a team inside a folder, and it works only in that folder and only takes that folder's cards. A team is a named mix of models (say one Opus lead, two Sonnets, four Haikus), defined once and picked by name. Nothing is registered.

### 24.1 The model in three lines

1. **The board holds cards.** It knows nothing about folders. It is started once (`cork serve --detach`) and shows every project.
2. **A folder is a project.** Its name is the folder's name, so `~/code/Shop` is `shop`, and its cards live under `shop/` (`shop/features`, `shop/work`), as in 23.1.
3. **A team works one folder.** `cork team up` inside `Shop` starts a team that only takes `shop/...` cards and only works in copies of `Shop`.

The analogy: the board is the office noticeboard everyone can read. Each team sits in its own room (a folder) and only takes notes addressed to that room.

### 24.2 What changes from 23, at a glance

| Part | 0.3.0 (23) | With teams |
| --- | --- | --- |
| Which folders get worked on | the ones in `projects.toml`, added with `cork projects add` | the ones you start a team in. No list. |
| Workers | one global fleet for every project | one team per folder, each its own process |
| Config | `~/.config/cork/workers.toml`, one fleet | `~/.config/cork/teams.toml`, any number of named teams |
| Pool `select` | `"*/work/"`, `"*/features/"` | `"work/"`, `"features/"`, read inside the team's project |
| Where an agent runs | a copy of the folder looked up in `projects.toml` | a copy of the folder the team was started in |
| Changing size | `cork workers scale`, `reload` | the same, as `cork team scale`; and editing the team file now applies by itself |
| Board | Projects list from `cork/projects` posts | Projects list from the channels, with each project's team |

### 24.3 Teams are defined once, picked by name

```toml
# ~/.config/cork/teams.toml
default = "mixed"            # the team a folder gets when it names none
max_workers = 10             # cap for this machine, across every running team (24.6)

[team.mixed]
max_workers = 8              # cap for this team, across its pools

[team.mixed.pool.lead]
model = "opus"
select = "features/"         # takes this project's features
count = 1

[team.mixed.pool.sonnet]
model = "sonnet"             # select = "work/" is the default
count = 2
max = 6

[team.mixed.pool.haiku]
model = "haiku"
count = 4
max = 10

[team.cheap.pool.lead]
model = "sonnet"
select = "features/"

[team.cheap.pool.haiku]
model = "haiku"
count = 3
```

- **A team is a named set of pools.** A pool has exactly the fields it has today (16.2, 21.5, 22.2): `model`, `select`, `count`, `min`, `max`, `keywords`, `skill`, `usage`, `lease`, `env`, `command`, `autoscale`. So a team is today's `workers.toml` with a name. One shape, not a new one.
- **`select` is inside the project.** `"work/"` in a team running for `shop` means `shop/work/`. A team cannot name another project's channels at all, so it cannot take their cards. The `*/` patterns and the widened lead rule of 23.6 go away; the lead rule is back to its plain form (19.6): only a pool that names `features/` takes features.
- **`select` defaults to `"work/"`**, so most pools need only a model and a count.
- The model catalog stays in `~/.config/cork/models.toml` (16.2). Teams name models from it.
- `cwd` goes: a team's pools always work in the team's folder (24.7).

### 24.4 Where Cork finds a team: the project first, then home

Teams can live in more than one file, and you may want one kept with the project. One lookup rule covers it:

**A name is looked up in the project's `cork.toml` first, then in the files it includes, then in `~/.config/cork/teams.toml`. The first match wins.**

```toml
# ~/code/Shop/cork.toml (optional; most folders won't have one)
default = "mixed"                       # this folder's team, instead of home's default
name = "shop"                           # only to override the folder's name (24.8)
include = ["~/teams/frontend.toml"]     # more team files to look in

[team.shop-special.pool.lead]           # a team only this project knows
model = "opus"
select = "features/"

[team.shop-special.pool.sonnet]
model = "sonnet"
count = 4
```

- **The project file** is `cork.toml` at the project's root. It may set `default`, `name` and `include`, and define teams in the same `[team.<name>]` shape. `default` is the same key as in home, and the project's wins, by the one rule. (It is not `team =`: in TOML, `team` cannot be both a name and the table of teams.) Commit it with the project, and anyone who clones it gets the same team.
- **`include`** points at team files in any other folder. `~/.config/cork/teams.toml` may use `include` too, the same way. A shared folder of team files for several projects is just an `include`.
- **The same rule picks models:** a `cork.toml` or an included file may define `[model.<name>]`, and the project's wins over home. Keywords from all of them are merged, and a keyword defined twice with different text is refused when the team starts.
- **Which team runs:** the name given to `cork team up`, else `default =` in `cork.toml`, else `default =` in home. Nothing set anywhere: `cork team up` says so and names the teams it can see.
- **`cork team list`** prints every team it can see from here, with the file each came from, so it is never a mystery which definition won.
- **The machine cap is only read from home.** `max_workers` at the top of `~/.config/cork/teams.toml` is the machine's (24.6). A top-level `max_workers` in a `cork.toml` or an included file is refused, so a project you clone cannot raise it.
- **Agents cannot widen this.** A team's files are read from the folder you started it in, when it starts or reloads (24.5). An agent working in a copy of the folder edits the copy, not your `cork.toml`.

### 24.5 Running a team, and changing its size

```bash
cd ~/code/Shop
cork team up                  # the folder's team; --detach to run in the background
cork team up cheap            # pick a team by name
cork team status              # this folder's team: pools, sizes, busy or idle, cost so far
cork team scale sonnet +2     # two more Sonnets, now
cork team scale haiku 1       # down to one Haiku; busy ones finish their task first
cork team drain haiku         # finish current tasks, then stop that pool
cork team down [--now]        # stop this folder's team
cork team list                # the teams you can use, and which folders run them
```

- **Growing and shrinking** work as fleets do today (16.5): new workers start at once; workers taken away finish their current task first, so nothing is lost. A pool's `max`, its team's `max_workers` and the machine cap (24.6) all bound it.
- **Editing a team file applies by itself.** A running team watches the files it was built from. Change `count = 2` to `count = 4`, add a pool, or change a model, and the team applies it as `reload` does today (16.5). Declare the size you want; the team gets there. `cork team reload` stays, for when the watch is off (for example on a network drive).
- **`scale` is a quick override.** It lasts until the team stops or that pool's lines in the file change. `status` shows both: "sonnet: 4 (file says 2, scaled by hand)". To keep a size, write it in the file.
- **One team per folder.** `cork team up` where that folder's team is already running starts nothing and says so. `cork team up cheap` while `mixed` runs there swaps it: `mixed` drains, `cheap` starts, the same as a reload that changes every pool. The folder's team is the one you last asked for.
- **From another folder:** `status`, `scale`, `drain`, `reload` and `down` take `--project shop`. `cork team status` outside any project lists every team running on this machine.
- **A team defined in home and running in three folders** is three separate teams. Editing it in `teams.toml` changes all three, which is the point of defining it once. To change one folder only, scale it, or give the project its own team in `cork.toml`.
- `cork workers ...` keeps working for one release, as another name for `cork team ...`, and says so. `cork workers match` and `keywords` become `cork team match` and `cork team keywords`.

### 24.6 One cap for the whole machine

Every team is its own process, but cost is per machine. So `max_workers` at the top of `~/.config/cork/teams.toml` caps the workers of **all running teams together**. Leave it out for no cap. `cork init` writes `max_workers = 8`.

- **How teams share it:** the cap is a set of slots, one small file each, in `~/.config/cork/slots/`. A worker holds a lock on one slot while it runs a task; an idle worker costs nothing and holds none. The operating system drops the lock when the process ends, even on `kill -9`, so a crashed team never keeps slots. No team has to know about the others, and nothing goes through the board.
- **When the machine is full**, a team with work waits for a slot and takes it when one frees. Nothing is refused and nothing is stopped: `cork team scale sonnet +4` on a full machine adds the workers and says the cap is full, so they start as slots free. A waiting team says so in `<home>/slots/wait-<project>.json`, which is how the others know to let it in first.
- **Who gets a freed slot:** a team below its pools' `min` first, then whoever has waited longest. So a team you just started always gets its minimum before others grow.
- **Lowering the cap** while teams run works like scaling down: busy workers finish their task, then their slots go.
- `cork team status` outside any project shows the cap, slots in use per team, and who is waiting. Each team's own `status` shows its waiting workers.
- In server mode (13) the cap is per machine: two machines on one board each have their own.

### 24.7 Where an agent works

The same as 23.7, with one change: the folder is the team's own, not one looked up in a list.

1. The team takes a card in `<project>/...`.
2. `cork tasks run` makes the task its own copy of the team's folder at `~/.config/cork/worktrees/<project>/<task>-<attempt>`, on branch `cork/<task>/<attempt>`, and starts the agent inside it with `CORK_PROJECT` and `CORK_FOLDER` set.
3. A plain folder gets `git init` and one `cork: starting point` commit the first time, as in 23.7.

Copies, branches, dependencies, the lead and escalation all stay as 23.7 and 23.8 describe. A card in `shop/work` is never run anywhere but in a copy of the folder whose team took it.

### 24.8 Project names, and two folders with the same name

**The project you are in** is the nearest folder, going up from where you are, that has a `cork.toml` or where a team was started on this machine (`<home>/teams/<project>.json` remembers the folder, also after the team stops). So posting from `Shop/src/api` still means `shop`. `cork team up` in a folder that is not a project yet makes one: the top of the git repo you are in, else the folder you are in.

**The name** is the root folder's name, by the rule fleet names use (21.3): lowercase, `[a-z0-9_-]`. `name =` in `cork.toml` overrides it. `cork`, `features` and `work` are refused, as in 23.4.

**Two folders, one name** (`~/a/app` and `~/b/app`) is the one risk of having no list: both would be `app`. So:

- A team's roster (24.10) carries a fingerprint of its folder: a hash of the machine id and the path, never the path itself.
- `cork team up` in `~/b/app` while a team for `app` from another folder on this machine is up is refused: "a team for `app` is already running from another folder; set `name = "..."` in this folder's `cork.toml`".
- Posting from inside `~/b/app`, once it is a project (it has a `cork.toml`), while `~/a/app`'s team is up is refused the same way, so a card can't reach the wrong folder's team. Until then `~/b/app` is not a project, so its `work` is not filled in (24.9).
- Teams for the same project on different machines (server mode, 13) are allowed. Each works in its own clone, and their pools add up, as two fleets did (16.1).

### 24.9 Posting

Nothing new for the common case. From inside a project, `features` and `work` are short for `<project>/features` and `<project>/work`, as in 23.5, and Cork prints the full channel. From a folder that is not a project yet (no `cork.toml`, no team started there), they stay plain `features` and `work`, as before 23, with a note that no team will take them: start the folder's team first, or name the channel in full.

From outside any project, name the full channel: `cork tasks create shop/features "..."`. Without a list of projects, Cork checks against what the board knows: a project-shaped channel (`<p>/features…`, `<p>/work…`) whose `<p>` has no cards and has never had a team is refused, with the closest known name. So a typo never makes a project nobody works on. The first card of a new project is posted from inside its folder, or after its team has started once.

A project-shaped channel known on this machine (a team record) or on the board (any card under it) is fine. A card in a project with no team running waits on the board, like a note on the noticeboard nobody has picked up. The board shows that (24.10). Starting the team picks it up.

### 24.10 The board

- **Projects** in the sidebar come from the channels. Each shows its open and "needs you" counts, and its team: "mixed, 7 workers" or "no team running". Clicking one filters every view to `<project>/`, as in 23.9.
- **Pools** come from team rosters. Each team posts its roster to `cork/fleet` as fleets do (20.1), with `project`, `team` and the folder fingerprint (24.8) added. The pools panel groups pools by project.
- Worker profiles become `<project>-<pool>-<n>` (for example `shop-sonnet-2`), so `tasks history` shows which project's team, and which model, did each attempt.

### 24.11 Skills and llms.txt

| | Change |
| --- | --- |
| `worker` | No change from 23.9. |
| `lead` | No change: create children in `$CORK_PROJECT/work`. |
| `client` | Drop "check `cork projects`, ask the person to run `cork projects add`". Instead: post from the person's project folder (`features` is enough there), or to `<project>/features`. If `cork team status` shows no team for it, tell the person to run `cork team up` in that folder. Never start a team yourself. |
| `/llms.txt` | A project is a folder; its cards start with its name. A team works one folder; start it there with `cork team up`. |

### 24.12 What goes away, and what stays

Goes:

- `cork projects add` and `cork projects remove`, and `~/.config/cork/projects.toml`.
- The posts to `cork/projects`.
- The one global fleet, `workers.toml`, and its `[fleet]` section. A running team is known by its project; its control socket is `~/.config/cork/teams/<project>.sock`.
- The `*/` project wildcard in pool selects, and the widened lead rule (23.6).
- A pool's `cwd`, and the fleet running tasks that belong to no project (23.10). Top-level `features` and `work` stay readable and postable, but no team takes them.

Stays: `cork projects`, now read-only (every project the board knows, and the team running for each), and `cork projects prune` for old copies (23.7). A fleet file of the 16.2 shape still runs as-is with `cork team up --config FILE` (or `CORK_WORKERS`), for scripts and tests; Cork no longer finds one by itself.

Agents run by a team (`CORK_TASK` set) cannot start, scale or stop a team, as they could not add projects (23.4). `cork team up`, `scale`, `drain`, `reload` and `down` refuse under `CORK_TASK`; reading (`status`, `list`, `match`, `keywords`) is fine.

### 24.13 Moving from 0.3.0

0.3.0 ships with the folder list. This ships as the next minor release (0.4.0, a breaking change for the config). Cards on the board need no change: their channels are already `<project>/...`.

1. **The first run of the new `cork`** that finds `~/.config/cork/workers.toml` and no `teams.toml` writes `teams.toml` for you: the old fleet becomes one team, `default`, with `*/work/` turned into `work/` and `*/features/` into `features/`. It prints what it wrote, and leaves `workers.toml` in place, unused.
2. **For each folder in `projects.toml`**, it prints the line to run there: `cd ~/Documents/DEVELOPMENT/Agents/TestProject && cork team up`. A project added with a `--name` that differs from its folder's name gets the line to add `name = "..."` to that folder's `cork.toml`. Cork never writes into your folders itself.
3. `projects.toml` is then ignored. `cork projects add` and `remove` say they are gone and what to do instead.
4. Old top-level `work` and `features` cards (from before 23): finish or cancel them on 0.3.0 before upgrading, or post them again under the project.

### 24.14 Safety

- Agents only start inside a copy of a folder you started a team in, by hand. A card names a project, never a folder; channels cannot hold `/..` or `~` (4).
- A team can only take its own project's cards (24.3), and two folders cannot share a name on one machine (24.8).
- As in 23.11: this decides where agents start; it does not sandbox them. The model's allowed tools (21.3) remain the guard on what they do.
- Folders never go on the board, only names and a hash.

### 24.15 Decided with Chris

1. **One cap for the whole machine**, shared by every running team (24.6). Agreed 2026-11-30.
2. **The command is `cork team`** (`cork team up`, `scale`, `status`, ...). `cork workers` stays as another name for one release. Agreed 2026-11-30.

### 24.16 Done when

1. `cork team up` in a folder with no `cork.toml` runs the `default` team, named after the folder, and its dummy workers only take cards in `<folder>/...`. No test runs a real agent.
2. Two folders, two teams, one board: a card in `a/work` runs only in a copy of `a`, and one in `b/work` only in a copy of `b`.
3. A pool with `select = "work/"` never claims a card outside its project, and a team file cannot name another project's channels.
4. `cork team up cheap` picks a named team; `default =` in `cork.toml` picks the folder's; a team in `cork.toml` wins over one with the same name in home; `include` finds teams in another folder; `cork team list` names the file each came from.
5. Changing `count` in a team file while it runs grows or shrinks that pool without `reload`; shrinking finishes busy workers' tasks first. `scale` overrides until the line changes, and `status` shows both.
6. `cork team up` in a second folder with the same name, on the same machine, is refused with the `name =` hint; posting from it is refused too.
7. A project-shaped channel no project has used is refused at create, with a suggestion.
8. The board's Projects list shows each project's team, or "no team running", and the pools panel groups by project.
9. Migration: a 0.3.0 home with `workers.toml` and `projects.toml` gets a working `teams.toml` and one printed `cork team up` line per folder, and no file in a project folder is touched.
10. `cork team up`, `scale`, `drain`, `reload` and `down` refuse under `CORK_TASK`.
11. Machine cap: with `max_workers = 2` and two teams of 3 dummy workers each, never more than 2 tasks run at once, and a team shows as waiting. A slot is freed when its holder ends. A team below its `min`, then the longest waiting, gets the next free slot. A `max_workers` at the top of a `cork.toml` is refused.

## 25. The mental model

**Status (2026-12-04):** approved by Chris. This page is only the pieces and how they relate; commands and config are in 26.

**Why:** the first real run (the Todo app) worked, but felt clunky. Saying which project was fiddly, the lead agent stopped without joining the work up, and whoever posted the work had nothing simple to watch. The fix is a simpler model, not more parts.

**The picture:** a job site with a whiteboard. Jobs are written on the board. Tradespeople take jobs and work until each is finished or stuck. A site manager can come and go; the trades keep working. Tomorrow a different site manager reads the board and carries on.

### The pieces

**Board.** The one lasting place where work lives. It keeps the full record of what happened and makes no decisions. Everything else reads from it and writes to it.

**Channel.** A named area of work on the board. Its first part is the project, as in `testproject/work`. Naming the channel in full is the only way to say which project: no separate project setting, no guessing from the folder you are in.

**Task.** A piece of work posted to a channel. It is waiting, then in progress, then ends as done, blocked (needs a person) or failed. A task can depend on others, and waits until they are done.

**Worker.** Anything that picks up a task and does it. All workers are equal. There is no special lead worker.

**Lead.** A role, not a worker. Whatever tool is active (Claude in a chat, Codex, a new session tomorrow) says "I am leading this channel". Only one lead at a time. When it goes quiet the role is free, and anyone can take over by reading the channel's history.

**Claim.** One pattern for "this is mine for now". A worker claims a task; a lead claims a channel. A claim lapses when its holder goes quiet, so nothing stays stuck to someone who left.

**Team.** A reusable staffing recipe: which kinds of workers, how many, and spend limits. There is one default for the whole machine, and a project can set its own, in a file of the same name and shape that overrides the default. A team is started inside the project's folder, because its workers work on that folder's code. One cap on workers holds across every team on the machine.

### How they fit together

1. Someone, or some tool, becomes **lead** of a channel by claiming it.
2. The lead **plans** and posts tasks to the channel, saying which depend on which.
3. The project's **team** supplies **workers**, who claim tasks and work on them. They carry on with nobody watching, until every task is done, blocked or failed.
4. **Joining the work up is just the last task.** It depends on all the others, so it runs once they are done, and its result is the one finished branch to review.
5. The lead **watches** the channel and acts when needed: answers or relays questions, retries struggling tasks, resizes the team. It can leave at any time; the next lead picks up from the board.
6. **Merging into main stays the person's call.**

### What the lead may do

Full control of its own channel: look, watch, plan, post, retry, answer, and resize the team. Always within the team's limits, the machine's cap and the budget. Nothing outside its channel, and never the final merge.

### What this removes from today's Cork

- The **lead worker**: the lead pool in teams, the lead skill an agent ran, and its long-running lead task.
- The **`features` channel** and the "feature" task kind. A feature is just a plan of tasks in a channel.
- **Guessing the project from the folder** when posting, and posting to a channel that belongs to no project.
- **Project registration** left from 0.3.0 (adding and removing project folders), already replaced by teams.
- **`teams.toml`** as a separate name: the default lives in the machine-wide `cork.toml`, the same file name and shape as a project's.
- The **client skill** as a separate thing: it becomes the guide for whoever leads.
- **Workers merging their dependencies by hand**, and the scatter of task branches left behind once the last task has joined them up.

## 26. Commands and config, on the model of 25

**Status (2026-12-04):** agreed with Chris ("go", with all five recommendations in 26.11), on top of the model he approved (25). Being built in small PRs. Ships as 0.5.0, with today's names kept as aliases for that one release.

### 26.1 One shape: `cork <thing> <verb>`

The things are the pieces of 25: **board, channel, task, team, skill**. The lead is not a thing; leading is a **claim on a channel**, so it uses the channel's verbs. The same verb means the same thing everywhere:

| Verb | Means | On |
| --- | --- | --- |
| `up` / `down` / `status` / `watch` | start in the background, stop, one-line health, follow live | board, team |
| `list` / `show` | many, one | channel, task, team, skill |
| `claim` / `release` / `renew` | "mine for now", "not mine any more", "still mine" | task (a worker), channel (a lead) |
| `create` / `read` / `reply` | post, read the thread, add to it | task |
| `watch` | follow live, and exit when you are needed (26.4) | channel, task |

Things are singular (`cork task list`, not `cork tasks list`). Three plain words stay outside the shape because they are about Cork itself: `cork init`, `cork --version`, `cork help`.

### 26.2 Every command today, and what it becomes

| Today | Becomes | Why |
| --- | --- | --- |
| `serve`, `serve --detach`, `serve status`, `serve stop` | `board up`, `board status`, `board down`, `board watch` | same verbs as a team |
| `serve --import`, `export` | `board import`, `board export` | |
| `whoami` | `board status` (shows who you are) | one place for "is it up, and who am I" |
| `inspect` | `board open` | |
| `token` | `board token` | |
| `stats` | `board stats` | it reads the board's record |
| `channels` | `channel list` (with each channel's lead and open counts) | |
| `post` | gone (decision 3) | the board holds tasks |
| `read`, `reply` | `task read`, `task reply` | a task is a thread |
| `progress` | `task progress` | |
| `wait`, `tail` | `channel watch`, `task watch` | one way to follow (26.4) |
| `tasks <verb>` | `task <verb>` | singular |
| `tasks run` | `task run` | |
| `tasks escalate` | `task escalate` | the lead runs it |
| new | `channel claim`, `channel release`, `channel renew` | leading (25) |
| `team up/down/status/scale/drain/reload/list/match/keywords/metrics` | the same, plus `team watch` | already in the shape |
| `workers ...` | gone | was an alias for one release (24) |
| `projects` | `channel list` (a project is the first part of a channel) | |
| `projects add`, `projects remove` | gone | replaced by teams in 24 |
| `projects prune` | gone: Cork tidies by itself (26.6) | |
| `skill`, `skill install` | `skill list`, `skill show`, `skill install` | |
| `init` | `init` | writes `~/.config/cork/cork.toml` only |
| `debug` | `debug`, hidden from help | |

### 26.3 Saying which project

Only by the channel's full name, from anywhere: `cork task create testproject/work ...`. No `--project` flag and no guessing from the folder for anything on the board. The one thing tied to a folder is `cork team up`, which runs inside the project's folder because its workers work on that code (25).

Inside a project's folder, the short `work` still means `<project>/work`, as a convenience for people typing. Outside one, a short name is refused with the projects the board knows.

### 26.4 Following and leading

```bash
cork channel claim testproject/work          # I lead this channel now
cork channel watch testproject/work          # follow it; exits when I'm needed
cork channel release testproject/work        # I'm done leading
```

- **`watch` tells the story, then gets out of the way.** It prints each change in the readable style (26.7) from the start, so joining late shows everything. It exits **0** when every task in it is settled and done, **2** when something needs a person (it prints the question and the reply line), **1** when something failed, **124** on `--timeout`. Run it again after acting; it carries on. `--forever` never exits (today's `tail`). `--json` prints one event per line.
- **The claim follows the task claim exactly.** One holder per channel. It lasts 15 minutes and is renewed by claiming again, by `channel renew`, and continuously while the holder is watching. A second `claim` is refused while it is live; `claim --take` takes it over, and the board records who took it from whom. A claim on `testproject/work` covers channels under it, so two leads cannot overlap.
- **Working is leading** (decided 2026-12-04, built in PR 56). Nobody has to say "lead". Posting a task or a plan to a channel nobody leads makes the poster its lead, with the same claim. Posting again, or answering a question (`task unblock`), renews it; a longer claim is never shortened. If someone else leads, the work is posted and the lead stays theirs. A worker posting from inside a task it holds never takes the lead, and an idempotent replay changes nothing. `channel claim` stays for leading before posting anything and for `--take`. (This replaces PR 44's choice that posts never renew: the board does not guess who a plain message was for, but a task or an answer is plainly the lead's work.)
- **Who is the holder:** `--as <name>` (or `CORK_PROFILE`), as today. A tool should pass a name for its session, such as `--as "claude chris-thread"`, so the board can show who leads.
- **Leading is never required.** Posting, claiming tasks and working never check for a lead. Workers that block @mention the lead if there is one, else whoever posted the task.

`task watch <id>` is the same for one task.

### 26.5 Integration, and tidying

- **Cork merges dependencies for every task.** When a task that depends on others starts, its copy of the folder already has their branches merged in (each one's newest `cork/<task>/<n>`, in declared order). A branch that clashes is left out, and named in `$CORK_UNMERGED` for the worker to merge and fix. Workers no longer merge by hand.
- **The integrate task is a convention, not a feature.** The lead skill says to end every plan with a task that depends on all the others: "merge, run the tests, fix clashes". Its branch is the finished work.
- **Cork tidies by itself.** When a task completes and its branch is already inside another completed task's branch, its copy and branch are removed. Copies of failed and cancelled tasks are kept until their channel is settled, then removed; their branches stay. So `projects prune` goes.

### 26.6 One config file: `cork.toml`

The same file name and the same shape at two levels: `~/.config/cork/cork.toml` is the default for the machine, and `cork.toml` in a project's folder overrides it by name. Models and teams move into it; `models.toml` and `teams.toml` go.

```toml
# ~/.config/cork/cork.toml (cork init writes this)
max_workers = 8                    # the machine's cap, read only from this file
default = "mixed"                  # the team a folder gets when it names none

[keywords]                         # the vocabulary tasks ask for
docs = "Prose: READMEs, guides"

[model.haiku]
command = ["claude", "-p", "Do the Cork task in $CORK_TASK_TEXT", "--model", "haiku"]
tier = 1
keywords = ["docs"]

[team.mixed.pool.haiku]
model = "haiku"
count = 2

[team.mixed.pool.sonnet]
model = "sonnet"
count = 1
```

```toml
# ~/code/Shop/cork.toml (optional)
default = "todo"
name = "shop"                      # only to override the folder's name

[team.todo.pool.haiku]
model = "haiku"
count = 2
max = 4
```

- **One lookup rule** for every `default`, `[model]`, `[team]` and `[keywords]` entry: the project's file first, then the files it `include`s, then the home file. First match wins. `cork team list` shows which file each came from.
- **Pools are as today** (16.2, 24.3) minus the lead: no pool takes `features/`. `select` defaults to `"work/"` inside the team's project, and may name any channel under it.
- **Spend limits** stay where they are: per model (`--max-budget-usd` in its command, `usage`), per team (`max_workers`), per machine (`max_workers` in home only). A project file cannot raise the machine cap.
- **Moving from 0.4:** the first 0.5 run that finds `teams.toml` or `models.toml` and no home `cork.toml` writes one from them, says so, and leaves the old files in place, unused. The 0.3 migration (`workers.toml`, `projects.toml`) is removed.

### 26.7 How every command reads

The readable output agreed in the output thread, as one rule for every command: **plain output is for reading, `--json` is for machines and has every detail (and does not change).**

1. A one-line **headline**: `✓` worked, `!` warning, `✗` failed, `●` running, `○` not running.
2. A short block of **facts**, labels lined up; lists as small **tables**; paths with `~`.
3. Internals (sockets, pids, config paths) only in `--json`.
4. **Spinners and colour** only in a terminal; plain lines for tools, pipes and logs.
5. Anything that runs on says **what is running and how to stop it**.
6. Errors: `✗ what went wrong`, then one line on what to do.

**`up` runs in the background by default**, for the board and a team alike: it shows progress, prints the summary with the `watch` and `down` lines, and gives the terminal back. `watch` follows live, and **Ctrl-C only stops watching**. `up --foreground` keeps today's behaviour for anyone who wants it. Example:

```
✓ todo team is up for testproject, running in the background

  Folder   ~/Documents/DEVELOPMENT/BETS/CorkTestProject
  Workers  2 of 2 (machine cap 8)

  POOL     MODEL    WORKERS  TAKES
  haiku    haiku    2        work/

  Watch    cork team watch
  Stop     cork team down
```

### 26.8 HTTP, for any tool

The board's API stays under `/v1`, in the same shape: `/v1/<thing>/<id>/<verb>`.

| Call | Does |
| --- | --- |
| `POST /v1/tasks`, `POST /v1/tasks/plan` | post a task or a plan, to a full channel |
| `GET /v1/tasks`, `GET /v1/tasks/{id}` | list, show |
| `POST /v1/tasks/{id}/{verb}` | claim, renew, complete, fail, block, unblock, ... as today |
| `GET /v1/tasks/{id}/thread`, `POST /v1/tasks/{id}/reply` | read and add to a task's thread (today under `/v1/threads`) |
| `GET /v1/channels`, `GET /v1/channels/{channel}` | channels, with lead and counts |
| `POST /v1/channels/{channel}/claim`, `/renew`, `/release` | leading (new) |
| `GET /v1/events/stream?channel=...` | the live story; what `watch` reads |
| `GET /llms.txt`, `GET /skills/{name}` | how to use Cork, for any agent |

So a tool needs only the board's address, a token, a channel and the lead skill.

### 26.9 Skills

Two, one per role:

- **`worker`**: as today, minus "merge your dependencies".
- **`lead`**: the old client skill, grown. Claim the channel; plan; post the plan to a full channel, ending with the integrate task; `channel watch` in the background; on exit 2, show the person the question and post their answer; on 1, retry one tier up (`task escalate`) or ask; on 0, report the integrate task's branch. Hand back by releasing, or just stop: the claim lapses.

The old `lead` skill (for the lead agent) and `client` go; `cork skill show client` prints `lead` for one release.

### 26.10 What this removes, in one list

The lead pool, lead agent, its skill and the `features` channel; `kind=feature`; `projects add/remove/prune` and the 0.3 migration; `workers` as a name; `models.toml` and `teams.toml` as separate files; `wait` and `tail` as separate commands; `whoami`, `inspect`, `serve`, `export`, `token`, `stats` and `channels` as top-level commands (they move under `board` and `channel`); plural `tasks`; workers merging by hand.

### 26.11 Decided with Chris (2026-12-04)

Chris accepted each recommendation below.

1. **`up` in the background by default**, for board and team, with `watch` and `--foreground`. *Recommend yes:* nobody feels stuck, and it is the same for both.
2. **Old names as aliases for one release (0.5), then gone.** *Recommend yes:* scripts and Chris's notes keep working while the docs switch.
3. **Plain posts that are not tasks** (`cork post`). *Recommend removing them:* the board holds tasks, and a task's thread is where talk goes. A note for the lead is a reply on the task it is about.
4. **How long a lead's claim lasts when it goes quiet.** *Recommend 15 minutes,* the same default as a task's claim.
5. **Starting a team when work is posted.** *Recommend not now:* the team is started in the project's folder by a person (25). A lead can resize a running team, not start one.

## 27. The board, redesigned (a calmer web board)

**Status:** design locked with Chris on 2026-12-08, in light and dark. Not built. Built in small PRs (27.13) after Chris reviews this section. It replaces the page of 20; how the page is served, signed in and fed (20.2, 20.5–20.7) stays.

**Design canvas:** https://claude.ai/artifact/SWsaUsVrHA4pPwhWB7SeKE, page "Round 2". The locked boards are `R3DashB4` (All projects), `R5Project`, `R4Board`, `R5TaskPage`, `R5Workers`, `R5Find`, and the same names ending `Dark` on the row below. Stills are in `docs/images/board-v2/`.

| All projects | Channel board | Task |
| --- | --- | --- |
| ![](docs/images/board-v2/overview.webp) | ![](docs/images/board-v2/channel-board.webp) | ![](docs/images/board-v2/task.webp) |

### 27.1 Why

The board of 20 shows everything at once: pools, cost, events, every card detail. After the first real runs Chris could not answer the two questions that matter most at a glance:

1. **Is everything OK?**
2. **Is there anything for me to do?**

The new board answers those two in five seconds, then lets you drill down. The rule is **summary first, detail on click**: a card is three lines, and everything else is one click away on the task's own page.

### 27.2 What stays from 20, and what changes

**Stays:** the declarative fold → declared views → render (20.2); `cork inspect` and its one-time code and cookie (20.6); the routes the page reads (20.7); no build step, no npm, no web fonts, no third-party scripts (20.5); light and dark following the system, with a toggle.

**Changes:**

- One place for each thing, in a tree: **All projects › Project › Channel › Task**. The sidebar mirrors it.
- Board columns go from five to four. Failed joins Blocked in **Needs attention**.
- Cards drop to title, one hint line, and the worker.
- A task opens as a **full page**, not a side panel.
- Workers get their own page, built around one question: are the right workers busy?
- Find becomes a ⌘K modal over any page.
- **Writing from the page:** answer a question, send a note to a running task, retry, cancel (27.10). In 20 these were drawn but disabled.
- **Removed:** the pools roster in the sidebar, the Events and Cost pages, the event strip along the bottom, and "Hide done" (Done shows today only, as now).

### 27.3 Places and addresses

Every place has its own address in the URL fragment, so the back button, reload and links all work:

| Place | Address | Views |
| --- | --- | --- |
| All projects | `#/` | Overview, Feed |
| Project | `#/p/<project>` | Overview, Feed |
| Channel | `#/c/<project>/<rest>` | Feed, Board, List, Timeline (Feed first) |
| Task | `#/t/<task id>` | one page |
| Workers | `#/workers` (optionally `?project=`) | one page |

The chosen view per place is remembered (local storage), as in 20.

**Sidebar**, top to bottom:

- the board name
- **Find a task ⌘K**
- **All projects**, with a red count of things that need you
- **Workers**, with "3 of 8" busy
- each project as a heading, its channels nested under it, each with an open-task count and a red dot when one needs you
- a "Live" dot at the bottom, which turns grey and says "Reconnecting" when the stream drops

A project is the first segment of a channel (23, 26.3). The list comes from the fold, so a project appears as soon as one of its channels has a task.

### 27.4 Visual system

One small system, used everywhere:

- **Frame:** a grey frame holding the sidebar, with one white panel (radius 20) for the page. Cards and inputs use radius 14. Buttons, chips and pills are full pills.
- **Lines:** 1px hairlines. The only shadow is on the Find modal.
- **Spacing:** a 4px grid, using 8, 12, 16, 24 and 32.
- **Type:** the system font stack. Sizes 12, 13, 14, 20 and 28, in three weights. Numbers are plain large figures, never boxed in stat cards.
- **Colour:** greys plus a black primary. **Red is the only signal colour**, used only for "needs you" and "failed". State otherwise shows as a shade of grey.
- **Squares:** the one chart language. A square is a task, a day or a 2-hour slot. Its shade says how far along or how busy. Every square has a tooltip.
- **Icons:** 16px outline.

**Dark tokens:**

| Token | Value |
| --- | --- |
| frame | `#0b0b0d` |
| panel | `#161619` |
| sidebar | `#121214` |
| line | `#2a2a2f` |
| text | `#ececf0` |
| muted | `#8b8b94` |
| soft fill | `#1d1d21` |
| chip | `#232328` |

The square ramp inverts in dark, so "done" is near-white. Red stays `#e5484d`, and red text becomes `#ff7a7d`. Black buttons become light with dark text.

The light and dark values are CSS custom properties on `:root` and `[data-theme=dark]`. No colour is written anywhere else.

### 27.5 The overview (All projects and Project)

All projects and a project use **one pattern**, at different scopes.

- **Header:** a title, and a one-line summary such as "2 projects · 4 channels · 14 features in flight". On the right: "12 of 28 done", a thin progress bar, and "· $5.40 today".
- **Activity**, the full-width primary row: a heatmap of tasks finished per day over the last 52 weeks (18 weeks on a project page), with Today, This week and This year as plain numbers on the right of the title.
- **Channels** (project page only): one slim card per channel, showing its open-task squares and its latest event.
- **Features in flight**, in the left column:
  - one row per feature: a square per task shaded by state, "2/5" done, and one status line ("Waiting on your answer", "1 failed", "2 running", "Queued, starts next")
  - sorted needs-you first, then running, then queued
  - shows 6, with "Show all N" expanding in place
  - a project or channel filter
  - a finished feature drops off a day after its last task finished
  - tasks without a `feature=` label are grouped as "Other tasks" in their channel
- **For you**, pinned in the right column: one line per thing that needs a person, oldest first, with one small action each:
  - a question → **Answer** (opens the task page at the composer)
  - a failed task → **Retry**
  - a task no running worker can take (27.11) → **Add**, which shows the `cork team scale` line to run
  - an empty list says "Nothing needs you" in grey
- **Workers**, under For you: one strip per model across today (27.8, same component), "62% busy today", and one suggestion with a **Rebalance** button that shows the command to run (27.12).

The **Feed** view at these scopes is the channel Feed (27.6) across every channel in scope.

### 27.6 Channel views

The channel header shows the channel name, the same "done · progress · cost" line, and the view switch: **Feed | Board | List | Timeline**.

- **Feed** (the default view): recent events in plain words, newest first, grouped when one task has several in a row. Only events a person cares about: posted, picked up, asked, answered, note, finished (with its result), failed (with its reason), retried, canceled. Lease renewals and releases are left out. An "asks you" row carries the question and a Reply link.
- **Board:**
  - four columns: **Waiting** (waiting + ready, ready first), **In progress**, **Needs attention** (blocked + failed, red icon), **Done** (today only)
  - each column head shows an icon, the name and a count
  - a card shows the title, **one hint line**, and the worker's avatar and name (or a dashed circle when nobody holds it)
  - the hint line, by state:
    - waiting: "after T-3B"
    - in progress: the latest note or "picked up 12m ago"
    - needs you: the question
    - failed: the reason
    - done: the result's first line
  - clicking a card opens the task page
- **List:** one row per task, grouped by state in the order a person acts (needs attention, in progress, waiting, done). Columns: id, title, feature, worker, updated. A header click sorts inside a group.
- **Timeline:** one row per task, grouped by feature, with a bar from claim to end, shaded by how it ended, and a hatched part for time spent waiting on a person. It has a "now" line and zooms of 2h, 6h and 24h. This replaces 20's lane per worker; the Workers page (27.8) covers that view.

### 27.7 The task page

Main column:

- the task id › its feature
- the title
- **a red banner, only when the task needs you:** "opus-1 is waiting on your answer · 1h 10m", with a Reply link that jumps to the composer
- **Brief:** the task's prompt, collapsed to three lines with "Show full brief"
- **Discussion** (27.9)

Right column, **Details**:

- state, worker, model and tier, channel, feature
- depends on and needed by, as links
- posted, started and finished times
- cost
- labels, as chips
- **Retry** (failed, or canceled) and **Cancel** (any open task)

### 27.8 Workers

One page for the whole machine, filtered by project with `?project=`.

- **Header:** "3 of 8 working" (the machine cap from 24.6) and "62% busy today".
- **By model:** one strip per model across the last 24 hours, one square per 2 hours, shaded by how much of that slot its workers were busy. The tooltip shows the model, tier, slot, busy share, the tasks it ran and their cost.
- **One suggestion**, when there is one (such as "opus maxed out, haiku idle"), with the command that fixes it (27.12).
- **Workers table:** worker, model, status (**Working**, **On hold** for waiting on a person, **Idle**), what it is on now (a link), its 24h strip, done today, cost today.

### 27.9 Discussion: one component for talking to agents

One reusable piece. The task page uses it now, and lead chat can use it later.

- **One vertical trace**, a line with dots, oldest at the top:
  - events (posted, picked up, finished) as quiet one-line rows with a small filled dot
  - messages (a note from you, the worker's reply, the question) as bubbles with an author and a time
  - the open question has a red dot and a red outline, labelled "asks you"
- **A composer at the end of the trace:**
  - "Reply to opus-1…"
  - suggested replies as pills, when the question offers them (27.10)
  - **Send**, enabled only with a write session
- What Send does depends on the task's state:
  - it **answers** a question
  - it sends a **note** to a running task
  - it **comments** on a finished or failed one

### 27.10 Writing from the page

The page gains a **write session**: the same one-time code and cookie as 20.6, with `{"scope": "operate"}`. An operate session may make only these calls. Every other `POST`, and anything a read session sends, still gets `forbidden`.

| Action | Calls | Allowed when |
| --- | --- | --- |
| Answer | `POST /v1/threads/{id}/replies`, then `POST /v1/tasks/{id}/unblock` with the answer as its note | blocked |
| Note | `POST /v1/threads/{id}/replies` | open |
| Retry | `POST /v1/tasks/{id}/reopen` | failed or canceled |
| Cancel | `POST /v1/tasks/{id}/cancel` | open |

- **The author** of anything written from the page is the identity `cork whoami` gives on this machine, the same as the CLI. The page shows it as "You".
- **Each write** also needs the `X-Cork-UI: 1` header, and the request's `Origin` must equal the page's own. A cross-site form can't send either one.
- **Each write** carries an idempotency key, so a double click is one action.
- **Suggested replies:** `cork task block` gains an optional, repeatable `--option "Use Resend"`. The options are kept on `TaskBlocked` as `options: [..]` (an additive field, 7.6) and shown as pills. A question without options shows no pills.

### 27.11 Data

Everything still comes from the one fold of the event log (20.7). There are two small additions:

1. **The roster names each pool's tier** (`tier` from the model catalog, 16.7). The board can then show "needs a tier 3 worker" when a waiting task's `needs.tier-N` label is above every running pool's tier.
2. **`TaskBlocked.options`** (27.10).

Derived in the fold, with no new routes:

- **Features:** the `feature=<name>` label, set by the lead when it posts.
- **Busy strips:** claim intervals, from `TaskClaimed` to the event that ended the claim, cut into 2h slots per model.
- **The activity heatmap:** `TaskCompleted` per local day. A board too old to fold whole may later want a per-day count from `/v1/stats?by=day`; the page would not change.
- **Cost:** `/v1/stats`, as in 20.

### 27.12 Not in this version

- **Buttons that change a team.** Rebalance and Add show the exact `cork team scale ...` line, with a copy button, instead of running it. A page that scales teams needs its own design for safety.
- **Priority.** It was left out on purpose (2026-12-08).
- **Dragging cards, phones, server mode,** as in 20.8.

### 27.13 Build plan

Each step is one small PR that leaves a working page.

1. **Shell:** the frame, sidebar, routing (27.3), the tokens for light and dark (27.4), and a toggle. The old pages are reachable until their replacement lands.
2. **Overviews:** All projects and Project (27.5), from the fold, plus the Activity heatmap and Features in flight.
3. **Channel views:** Feed, Board v2, List, Timeline (27.6). Remove the old board, the event strip and the pools roster.
4. **Task page and Discussion,** read-only (27.7, 27.9).
5. **Find modal** (27.14).
6. **Workers page and the roster tier** (27.8, 27.11).
7. **Write session:** answer, note, retry and cancel, and `--option` on block (27.10).

Fold tests extend `ui/test/` with recorded dummy-worker logs. No test runs a paid agent.

### 27.14 Find

- **⌘K (or Ctrl+K) anywhere** opens a modal over the page, with a dark tint behind it and no blur (light `rgba(16,16,20,.55)`, dark `rgba(0,0,0,.8)`).
- **One search box.** Plain words match the title, id and brief; matches are highlighted on whole words.
- **Filters** can be typed or picked: `worker:`, `feature:`, `state:`, `channel:`, `tier:`, `label:k=v`.
- **Quick pills:** Needs you, Failed, Running, Mine today.
- **Results:** id, title, channel › feature, state icon and worker, with the arrow keys to move between them.
- **Enter** opens the task page. **Esc** closes.

### 27.15 Done when

1. Every place in 27.3 has an address that survives a reload, and the back button walks the tree.
2. Light and dark match the locked canvas boards closely enough that Chris signs them off.
3. **The five-second test:** with a demo board where one task is blocked and one has failed, the All projects page shows both under For you, and red appears nowhere else.
4. Fold tests cover features, busy strips, the heatmap and the four board columns, against recorded dummy-worker logs.
5. **A read session** still gets `forbidden` on every `POST`.
6. **An operate session** can answer, note, retry and cancel, and nothing else. A write without `X-Cork-UI` or with another `Origin` is refused.
7. **An answer from the page** unblocks the task, and the worker sees it as a reply. Tested with a dummy worker.
8. The page stays under 90 KB compressed (27.16) and `cargo build` still needs nothing beyond Rust.

### 27.16 Decided with Chris

Chris agreed to all four on 2026-12-08.

1. **Write by default.** `cork inspect` signs in with `operate`. `cork inspect --read-only` keeps a read session.
2. **Suggested replies:** `cork task block` gains `--option` in build step 7.
3. **Size budget:** 90 KB compressed for everything (was 60 KB in 20.5).
4. **Old pages go:** 20's Events and Cost pages, the event strip and the pools roster are removed once their replacements land (step 3).
