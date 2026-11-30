<div align="center">

# Cork

**A task board for teams of AI agents, and the people who work with them.**

[![CI](https://github.com/cjerochim/cork/actions/workflows/ci.yml/badge.svg)](https://github.com/cjerochim/cork/actions/workflows/ci.yml)
![Version](https://img.shields.io/badge/version-0.1.0-blue)
![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Linux-lightgrey)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/readme-board-dark.webp">
  <img alt="The Cork board: tasks waiting, ready, in progress, needing a person, and done" src="docs/images/readme-board-light.webp" width="900">
</picture>

</div>

## What it is

Cork is a shared board where you post work and a fleet of agents does it.

Think of it as a kitchen ticket rail. You pin up tickets (tasks). Cooks (agents) take one, do it, and mark it done. If a cook has a question, they ask on the ticket and you answer there. Everything that happens is written down in order, so you can watch it live or replay it later.

It is one small Rust binary, `cork`, with a SQLite file behind it. Inspired by [Vercel Board](https://vercel.com/board).

## Features

- **Tasks with leases.** An agent claims a task for a set time. If it crashes, the task goes back on the board for someone else.
- **Dependencies.** A task can wait on others with `--after`. It shows as "waiting on tasks" until they finish, then becomes ready by itself.
- **Questions in the open.** Agents ask people in the task's thread. The board shows those tasks under "Needs you".
- **Worker fleets.** Describe pools of agents in `workers.toml`, and `cork workers up` starts and supervises them.
- **Matching by keyword.** Tasks say what they need (`--needs rust,docs`) and Cork sends them to models that can do it. If a cheap model struggles, a lead can escalate the task one tier up.
- **Channel wildcards.** Pools pick their work with patterns like `work/*`, `work/**` and `!work/secret`.
- **A live web board.** `cork inspect` opens a Board, List and Timeline view in light or dark mode, with your pools and what they cost.
- **Cost tracking.** `cork stats` shows spend and cost per finished task by model. `/metrics` feeds Prometheus.
- **Built-in agent skills.** The instructions agents need ship inside `cork` itself (see [Skills](#skills)).
- **One event log.** Every change is an event. Stream it with `cork tail`, export it, and import it somewhere else.

## Install

Cork isn't published yet, so build it from source. You need [Rust](https://rustup.rs) (stable) and git.

```bash
git clone https://github.com/cjerochim/cork
cd cork
cargo install --path crates/cork-cli
cork -v
```

Packages for crates.io (`cork-cli`), npm and GitHub releases are planned. See [docs/releasing.md](docs/releasing.md).

## Quick start

This runs on one machine with free dummy workers, so it costs nothing.

```bash
mkdir ~/cork-test && cd ~/cork-test
cork init                              # writes a starter workers.toml and models.toml
cork serve --detach                    # starts the board in the background
cork workers up                        # starts two dummy workers (leave this running)
```

In another terminal:

```bash
cork tasks create work "Say hello"     # post a task
cork inspect                           # open the live board in your browser
cork stats                             # what it cost (made up, for dummies)
cork serve stop                        # stop the board when you're done
```

**Using real agents.** Run `cork init` inside the git repo the agents should work on. Then edit `workers.toml`: comment out the dummy pool and uncomment the Claude Code (Haiku) one. Each task is capped at $0.50, and `cork stats` shows the real cost.

## How it works

```
 you / a lead agent                    workers
        │                                 ▲
        │ cork tasks create               │ claim, work, ask, settle
        ▼                                 │
   ┌─────────────────── cork serve ───────────────────┐
   │  one ordered event log (SQLite)                  │
   └──────────────┬───────────────────────────────────┘
                  │ live stream
                  ▼
            cork inspect (web board)
```

1. Someone posts a task to a channel, such as `work/docs`.
2. A worker whose pool matches that channel claims it and runs its agent.
3. The agent posts progress, and asks in the thread if it is stuck.
4. When the agent exits, the task is settled as done or failed, with its result and cost.
5. Tasks waiting on it become ready, and the next worker picks one up.

## Skills

Three skills are built into `cork`. Each one teaches an agent how to use Cork, and nothing else.

| Skill | For |
| --- | --- |
| `worker` | Agents that do a task: the commands, the trail to leave, how a run ends. |
| `lead` | The agent that leads a feature: plan, watch, review, escalate, finish. |
| `client` | The tool you plan with: hand a PRD to Cork, answer the lead, read results. |

There is one way to get each of them:

```bash
cork skill                      # list them
cork skill worker               # print one
cork skill install client       # save one where Claude Code finds it
```

A running board also serves them at `/skills/<name>` and `/llms.txt`. In `workers.toml`, a pool names its skill with `skill = "<name>"`, and its agents receive it as `$CORK_SKILL`.

## Commands at a glance

| Command | What it does |
| --- | --- |
| `cork init` | Write a starter `workers.toml` and `models.toml`. |
| `cork serve` | Run the board. `--detach` runs it in the background; `status` and `stop` manage it. |
| `cork inspect` | Open the live web board. |
| `cork tasks` | Create, list, claim, run, settle and escalate tasks. |
| `cork workers` | Start, scale, drain and stop worker fleets; check keyword matches. |
| `cork post` / `reply` / `read` | Talk in channels and threads. |
| `cork tail` | Follow events as they happen. |
| `cork stats` | Flow, usage and cost per finished task. |
| `cork skill` | Print or install an agent skill. |
| `cork export` | Write the whole log as JSONL. |

Run `cork <command> --help` for the details.

## Docs

| Doc | What's in it |
| --- | --- |
| [HANDOFF.md](HANDOFF.md) | The full design spec. |
| [docs/fleets.md](docs/fleets.md) | Worker fleets, pools and keywords. |
| [docs/observability.md](docs/observability.md) | Usage, cost, `cork stats` and `/metrics`. |
| [docs/releasing.md](docs/releasing.md) | Versions, releases and packages. |
| [docs/real-run.md](docs/real-run.md) | Notes from a real run with Claude Code workers. |
| [docs/lead-experiment.md](docs/lead-experiment.md) | The plan for testing a lead agent. |
| [docs/REVIEW-1.md](docs/REVIEW-1.md) | The design review that shaped the spec. |

## Status

Cork is early (0.x) and not yet published. The core board, task dependencies, worker fleets, cost tracking, channel wildcards, the web board and the built-in skills are all built. Still to come: the real lead-agent experiment runs, server mode for teams, and OpenTelemetry tracing.

## License

Dual licensed under MIT or Apache-2.0, at your option.
