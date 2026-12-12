# Changelog

All notable changes to Cork are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and Cork uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

New sections are written by release-plz from commit prefixes (`feat:`, `fix:` and so on) and can be edited in the release pull request before it merges. See [docs/releasing.md](docs/releasing.md).

## [Unreleased]
## [0.8.0](https://github.com/cjerochim/cork/compare/v0.7.0...v0.8.0) - 2026-12-12

### Added

- *(board)* answer, note, retry and cancel from the page
- *(board)* Workers page, with each pool's tier in the roster

## [0.7.0](https://github.com/cjerochim/cork/compare/v0.6.0...v0.7.0) - 2026-12-12

### Added

- *(board)* Find modal on ⌘K
- *(board)* task page with its Discussion, read-only

## [0.6.0](https://github.com/cjerochim/cork/compare/v0.5.0...v0.6.0) - 2026-12-11

### Added

- *(board)* channel views: Feed, Board v2, List and Timeline
- *(board)* overview pages for All projects and each project
- *(board)* new page shell with an address for every place

## [0.5.0](https://github.com/cjerochim/cork/compare/v0.4.0...v0.5.0) - 2026-12-08

### Added

- posting work makes you the channel's lead
- *(cli)* one readable style for every command
- *(cli)* readable output; team up runs in the background
- *(projects)* Cork tidies copies and merged branches by itself
- *(watch)* channel watch and task watch exit when someone is needed
- *(lead)* leading a channel is a claim

### Changed

- *(config)* [**breaking**] one cork.toml at home and in each project
- *(projects)* [**breaking**] a channel's first part is its project; name it in full
- *(cli)* [**breaking**] one shape for every command, `cork <thing> <verb>`
- *(lead)* [**breaking**] no lead worker; whoever is active leads, and copies start with their dependencies merged

### Fixed

- *(cli)* cork.toml move points out lost edits and lead pools
- *(cli)* channel release says when there was nothing to release

## [0.4.0](https://github.com/cjerochim/cork/compare/v0.3.0...v0.4.0) - 2026-12-04

### Changed

- *(teams)* [**breaking**] a team per folder, one board for everything ([#37](https://github.com/cjerochim/cork/pull/37))

## [0.3.0](https://github.com/cjerochim/cork/releases/tag/v0.3.0) - 2026-11-30


The first release, `0.3.0`. It covers everything built so far, grouped by the milestone it came from. These notes were written by hand from the merged pull requests, because the early commits do not all carry prefixes.

### Added

**The board (Milestone 1)**

- Channels, threads, messages and tasks in one ordered event log, stored in SQLite (#1, #2).
- The daemon: an HTTP API under `/v1` with a single writer, long-poll waits and a resumable event stream (#3).
- Tasks with leases: claim, heartbeat, settle, release and lease expiry, with FIFO claims and idempotent settles (#1, #3).
- The `cork` command and `cork tasks run`, which runs an agent command for each claimed task (#5).
- `cork-stress`: five stress scenarios that check the log's invariants (#4).
- The worker skill and a documented real run with Claude Code workers (#6).

**Worker fleets and the lead agent (Milestone 2)**

- A model catalog (`models.toml`) with keyword routing, `--needs` and `cork workers match` (#8).
- `cork workers`: a supervisor that runs pools of workers, scales them, restarts them and reloads its config (#9).
- Escalation to a lead agent, the lead skill and a lead stress scenario (#10).

**Observability (Milestone 3)**

- `tasks run` captures each attempt's usage and cost as a reply on the task (#11).
- `cork stats`, with cost per successful task by model (#13).
- `/metrics` on the daemon and on the fleet supervisor (#14).

**Task dependencies**

- `--after` on new tasks, and a "waiting on tasks" state that the board moves to ready once every dependency is done. Escalation records a "replaces" link that `--after` follows (#12, #17, #18).

**Channel patterns**

- Wildcard channel patterns (`*` for one level, `**` for many, `!` to exclude) and pattern lists, in the board and in fleet pools (#19, #20, #21).

**The board view**

- `cork inspect`: a live, read-only web board with Board, List and Timeline views, light and dark modes, and `GET /v1/stats` (#23, #26, #27).
- The board shows a fleet's pools as soon as the fleet is up, and shows them offline when it stops (#28).

**Getting started and skills**

- `cork init`, `cork serve --detach`, `cork serve status` and `cork serve stop` (#24).
- `cork -v` prints the version, commit and build date (#25).
- Worker, lead and client skills built into `cork`: `cork skill <name>`, `cork skill install <name>`, a pool's `skill =` setting with `$CORK_SKILL`, and `/skills/<name>` and `/llms.txt` on the board (#29).

**Projects**

- One Cork for every project: a project is a folder you add, and the first part of a channel (`<project>/...`). One fleet lives in `~/.config/cork`, and each task runs in its own copy of its project's folder (#35).
- A Projects list in the board's sidebar filters every view (#35).
- The worker, lead and client skills work by project, and the lead takes every project's `features` channel. A pool that could match `<project>/features` must name it or exclude it (#35).

