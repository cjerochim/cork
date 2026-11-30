# Teams, fleets and keywords

This is the user guide for HANDOFF sections 16, 17 and 24. The spec says why; this page says how.

A **team** (HANDOFF 24) is a named set of pools: a mix of models, defined once. You start a team inside a project's folder, and it only takes that project's cards and only works in copies of that folder. Under the hood a running team is a fleet (16): the same pools, supervisor and dispatch.

Everything here is client side. The board stores and filters plain labels, as in Milestone 1, and knows nothing about models. Every fleet command works against an unmodified Milestone 1 daemon.

## The model catalog

`models.toml` lists the keyword vocabulary and what each model can do. A file ending in `.json` with the same shape is read too.

```toml
[keywords]
rust = "Writes and reviews Rust"
docs = "Prose: READMEs, guides, changelogs"

[aliases]
documentation = "docs"

[model.sonnet]
command = ["claude", "-p", "Do the Cork task in $CORK_TASK_TEXT", "--model", "sonnet"]
tier = 2        # 1 is the weakest; a model also covers every tier below its own
cost = 3        # relative, for choosing the cheapest model and for reports
keywords = ["rust", "docs"]
usage = "claude-json"   # optional: read cost and tokens from the command's output (HANDOFF 21.5)
```

Cork looks for models in this order:

1. `--models FILE`, or `CORK_MODELS`.
2. The catalog named by a fleet file given with `--config FILE` or `CORK_WORKERS`.
3. The files a folder can see (HANDOFF 24.4): the project's `cork.toml`, the files it includes, `~/.config/cork/teams.toml` and the files that includes, then `~/.config/cork/models.toml`. Any of them may hold `[model.*]`, `[keywords]` and `[aliases]`. A model comes from the first file that has it; keywords and aliases are merged, and one defined twice with different text is refused.

`cork init` writes `teams.toml` and `models.toml` in `~/.config/cork`. Its default team, `dummy`, runs free pretend workers as soon as it is written; `mixed` is a Sonnet lead with Sonnet and Haiku workers.

Rules the catalog enforces:

- Keywords are lowercase `[a-z0-9_-]`. Aliases must point at a keyword.
- `tier-N` keywords are made from each model's `tier`. They cannot be declared, and a model cannot list them.
- A model that names an unknown keyword is refused, with the closest match.
- Unknown fields are refused, so a typo such as `keyword =` is caught.

## Asking for keywords

```bash
cork tasks create work "Port the parser to Rust" --needs rust,large-context
cork tasks create work "Redesign storage" --needs rust,architecture,tier-3
```

`--needs a,b` adds the labels `needs.a=yes` and `needs.b=yes`. Each word is checked against the catalog first:

- An unknown word is refused (exit 2), naming the closest match: `unknown keyword 'typscript'; did you mean 'typescript'?`
- An alias is stored as its keyword: `--needs ts` becomes `needs.typescript=yes`.

A task with no `needs.*` labels can go to any pool. Labels written another way (raw `--label`, the API) are not checked; `team match` and `team status` report them as unmatched.

## Who can take a task

```bash
cork team keywords                    # the vocabulary, aliases, and which models cover each keyword
cork team match --needs rust          # before the task exists
cork team match <task-id>             # an existing task, against this machine's fleet
```

```text
$ cork team match --needs rust
haiku: missing rust
sonnet: covers
opus: covers (costs 5x sonnet)
reviewer: missing rust
```

With a fleet config, `match` also judges each pool and names the one the fleet would give the task to. That answer comes from the same function the dispatcher uses. A pool covers a task when:

- its `select` matches the task's channel (`match` names the pattern that matched, or the `!` pattern that took it away),
- the task's owner is the fleet's person, or the pool's `from` (`*` for anyone),
- the task has no `--for` assignee (those are for a named agent, not a fleet),
- every `needs.*` keyword is in the pool's list or tiers, and none is unknown,
- and, for an `exclusive = true` pool, the task asks for the pool's top tier.

`cork team match --channel work/api/tests --needs rust` asks the same question for a task that doesn't exist yet.

Pools may overlap. Wildcards make that easy to do by accident, so `team up`, `reload` and `status` list each pair of pools that share a channel on the board now, and say which one wins there: `general and tests overlap on work/api/tests; tests wins (cheaper)`. It is information, not an error.

Among the pools that cover a task, the cheapest wins: by `cost` (a model without a cost comes after any with one), then tier, then pool name. `match` exits 3 when nothing covers the task.

## Watching a feature's children

`cork wait` takes `--type` to wake on task events instead of messages:

```bash
cork wait work/ --label parent=$F --type TaskCompleted --type TaskFailed --type TaskBlocked --type LeaseExpired
```

## Teams

`~/.config/cork/teams.toml` holds your teams. A team is `[team.<name>]`, and its pools are `[team.<name>.pool.<pool>]`:

```toml
default = "mixed"          # the team a folder gets when it names none
max_workers = 10           # cap for this machine, across every running team

[team.mixed]
max_workers = 8            # cap for this team (default 16)

[team.mixed.pool.lead]
model = "opus"
select = "features/"       # this project's features: only the lead takes them
count = 1

[team.mixed.pool.sonnet]
model = "sonnet"           # select = "work/" is the default
count = 2
min = 0                    # bounds for scale and autoscale (max defaults to max_workers)
max = 6
lease = "10m"
max_runtime = "2h"
# command = [...]          # override the model's; {model} and {pool} are filled in
# usage = "claude-json"    # override the model's usage parser
# keywords = ["docs"]      # narrow what this pool takes
# env = { KEY = "v" }      # added to the command's environment
# from = "*"               # whose tasks: default the team's person, "*" for anyone
# exclusive = true         # only tasks that ask for this model's top tier

[team.mixed.pool.haiku]
model = "haiku"
count = 4
max = 10

[team.mixed.pool.haiku.autoscale]   # optional
target_ready_per_worker = 2
idle_after = "5m"
```

- **Selects are read inside the project.** In a team running for `shop`, `"work/"` is `shop/work/` and `"**"` is everything under `shop/`. A team cannot name another project's channels, so it can never take their cards.
- **Pools have no `cwd`.** Every task runs in its own copy of the team's folder.

### Where teams come from

One rule finds a team by name, and models too: **the project's `cork.toml` first, then the files it includes, then `~/.config/cork/teams.toml` and the files that includes. The first match wins.**

```toml
# ~/code/shop/cork.toml: optional, and worth committing with the project
default = "shop-special"                  # this folder's team
# name = "shop"                           # only to change the project's name from the folder's
include = ["~/teams/frontend.toml"]       # more team files, from any folder

[team.shop-special.pool.lead]
model = "opus"
select = "features/"
```

`cork init --here` writes a starter `cork.toml`. The machine cap is only read from the home `teams.toml`; a project cannot raise it.

### Running a team

```bash
cd ~/code/shop
cork team up [name] [--detach]    # this folder's team; --detach logs to ~/.config/cork/teams/<project>.log
cork team status [--json]         # pools, workers and their tasks, the machine cap, unmatched tasks
cork team scale haiku +2          # or -2, or 4; within min and max and max_workers
cork team drain haiku             # finish current tasks, then stop the pool's workers
cork team reload                  # re-read the files (a running team does this by itself)
cork team down [--now]            # drain and stop; --now releases every task and stops
cork team list                    # the teams you can use, the file each comes from, who runs them
```

- **The project** is the nearest folder up from where you are with a `cork.toml`, or where a team was started; else the top of the git repo you are in; else this folder. Its name is the folder's (lowercase, `[a-z0-9_-]`), or `name =` in `cork.toml`.
- **Edits apply by themselves.** A running team watches its files. Change a count, add a pool or change a model, and it applies the change as `reload` would: new workers start at once, and workers taken away finish their current task first.
- **`scale` is a quick override.** It lasts until the team stops or that pool's lines change. `status` shows "file says 2, scaled by hand".
- **One team per folder.** `cork team up` where the folder's team runs says so. `cork team up other` swaps: the old pools drain and the new ones start.
- **From elsewhere**, the control commands take `--project NAME`. `cork team status` outside any project shows every team.
- **Two folders with one name** on one machine are refused while the first one's team runs: set `name =` in the second folder's `cork.toml`.
- An agent running a task cannot start, scale or stop a team.
- `cork workers` still works for this release, as another name for `cork team`.

### One cap for the whole machine

`max_workers` at the top of `~/.config/cork/teams.toml` caps the workers running tasks across **every** team. A worker holds a slot (a locked file in `~/.config/cork/slots/`) while it runs a task; the lock goes when the process ends, even on `kill -9`. When the machine is full, a team waits for a slot rather than failing. A freed slot goes to a team below its pools' `min` first, then to the one that waited longest. Idle workers hold no slot.

### Fleet files

A fleet file of the 16.2 shape (`[fleet]` and `[pool.*]`) still runs as-is with `cork team up --config FILE`, for scripts and tests. Cork no longer finds `workers.toml` by itself: the first run of a newer `cork` turns `~/.config/cork/workers.toml` into a `default` team in `teams.toml`, and prints the `cork team up` line for each folder that `projects.toml` listed.

### How dispatch works

- The supervisor follows `/events` for its pools' channels, and also looks every 2 s.
- Each round lists ready tasks oldest first. Each task goes to a free worker of the cheapest pool that covers it (see "Who can take a task").
- A worker is one child: `cork --as <fleet>-<pool>-<n> tasks run <id> -- <command>`. The command gets `CORK_MODEL`, `CORK_POOL`, `CORK_TIER` and `CORK_FLEET`, on top of what `tasks run` sets.
- `tasks history` shows which pool, and so which model, did each attempt.

The supervisor handles each child's exit by its code:

| Exit | What the supervisor does |
| --- | --- |
| 0, 8, 9, 10, 5 | The worker is free again. |
| 7, or 1 for a race (`invalid_state` and the like) | Someone else got the task first. The worker tries the next one. |
| 11 | The daemon was lost. Dispatch pauses with backoff, from 1 s doubling to 30 s. |
| A signal, another error, or exit 8 less than 2 s after the start | A crash. The worker is replaced after a backoff from 0.5 s doubling to 30 s, and the task is left alone for 5 s. |

- **Crash loop:** 5 crashes in 60 s pause the pool. `status` shows the last error, and one message goes to `cork/fleet`. `scale` or `reload` resumes the pool.
- **Scaling down:** idle workers stop at once. Busy workers are drained: they get no new task, so they finish and settle their current one, and nothing is released or failed.
- **Reload:** a change of a pool's model, command, env, lease or max runtime drains the old workers and starts new ones. Tasks in progress finish on the model that started them. A config with an error is refused, and the running config stays.
- **No orphans (Linux):** children get `SIGTERM` when the supervisor dies, so each wrapper releases its task and exits. The command under `tasks run` also gets `SIGTERM` if its wrapper dies. A first `SIGTERM` or Ctrl-C drains; a second stops every child now.
- **Two fleets, one board:** fleets on one or many machines can share a board. The single writer gives each task one winner; the loser exits 7 and moves on.

## Escalating a struggling task

```bash
cork tasks escalate <id> [--needs large-context] [--max 2]
```

This makes a **retry** one tier up. Labels are fixed when a task is created, so the old task is never changed. The retry:

- keeps the old task's channel, lease, max attempts and other labels, such as `parent`;
- needs the old keywords, plus any given with `--needs`, plus `tier-<N+1>`. N is the highest of the tier the task asked for, the tier of the model that last claimed it (when this machine's fleet knows the profile), and the tier of the cheapest model that covers it;
- carries `retry_of=<old>` and `escalation=<n>`;
- has a text that names the earlier branches (`cork/<old>/<attempt>`), the last failure, and the claimers' progress notes, followed by the original task text.

Then `tasks escalate`:

- cancels the old task if it is ready or blocked;
- replies in the old thread with a link to the retry.

Every write uses an idempotency key made from the old id, so running it again after a crash returns the same retry. It exits 3, creating nothing, when:

- there is no higher tier,
- no model covers the new needs, or
- the work was already escalated `--max` times (default 2).

## Leading a feature

A lead is one more pool in the team, on the strongest model, selecting the project's features (`select = "features/"`). Worker pools never select features, so only the lead takes them. Cork checks this when a team loads: a pool that could match `features` is refused unless its `select` names it (it is the lead) or excludes it. The error names the exclusion to add:

```toml
[team.mixed.pool.general]
model = "sonnet"
select = ["**", "!features/"]   # everything in the project except features

[team.mixed.pool.lead]
model = "opus"
select = "features/"
count = 1
lease = "30m"
# skill = "lead" is the default for the pool on features
```

The lead creates its children in `$CORK_PROJECT/work`.

The lead runs its model's usual command, the same one workers run. Only the skill differs: `cork tasks run` hands each agent its pool's skill as `$CORK_SKILL`, and the command pastes it in with `--append-system-prompt "$(cat "$CORK_SKILL")"` (see Skills below).

```bash
cork tasks create features "<brief>" --label kind=feature
```

The lead links children to the feature with plain labels (`parent=<feature id>`), and creates them under keys `<feature>-<n>`, so a restarted lead duplicates nothing. See [skills/cork-lead/SKILL.md](../skills/cork-lead/SKILL.md), and [lead-experiment.md](lead-experiment.md) for how it will be measured.

## Skills

Every agent gets its skill the same way (HANDOFF 22). A pool names it:

| `skill =` | Default for | What it teaches |
| --- | --- | --- |
| `worker` | every pool not on `features/` | doing one task |
| `lead` | the pool on `features/` | leading a feature |
| `client` | never a default | handing work to Cork from outside |

`cork tasks run` writes the pool's skill, from the `cork` binary, to a file and sets `$CORK_SKILL` to its path (and `$CORK_SKILL_NAME`). So one command per model serves workers and leads:

```toml
[model.sonnet]
command = ["sh", "-c", '''exec claude -p 'Follow the Cork skill in your system prompt. Your task is in $CORK_TASK_TEXT.' --model {model} --output-format json --append-system-prompt "$(cat "$CORK_SKILL")"''']
```

For tools outside the fleet, the same text is at `cork skill <name>`, `http://localhost:<port>/skills/<name>`, and `http://localhost:<port>/llms.txt`. `cork skill install client` puts the client skill in `~/.claude/skills/`, so your everyday Claude Code knows how to hand a PRD to Cork.

A config written before this reads `cork-skill.md` or `skills/cork-lead/SKILL.md` from a path. `cork team up` warns about it: replace the path with `"$CORK_SKILL"`, or run `cork init --force`.
