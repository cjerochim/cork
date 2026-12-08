# Releasing Cork

**Status:** the release tooling is built (section 8): release-plz, dist and a commit prefix check. Nothing is published yet, and no tag exists. Releases start once Chris adds the `RELEASE_TOKEN` secret (section 4.1). The first release is `0.3.0` (decided 2026-11-30, section 2).

This plan covers four things: how Cork numbers its versions, how a changelog gets written, how tags and GitHub releases happen, and how Cork later reaches crates.io and npm. The aim is a release flow that is declared in config and run by CI. A person decides *when* to release and *what the version is* by merging one pull request. Nothing else is done by hand.

## 1. Version numbers

Cork uses [Semantic Versioning](https://semver.org): `MAJOR.MINOR.PATCH`.

"0.01, 0.02" reads as `0.1.0`, `0.2.0`. Cargo and npm both require three numbers, and semver does not allow leading zeros, so `0.01` is not a valid version for either.

While Cork is below 1.0:

| Bump | When | Example |
|---|---|---|
| Minor (`0.1.0` → `0.2.0`) | A milestone or a feature lands. May include breaking changes. | Task dependencies |
| Patch (`0.2.0` → `0.2.1`) | Bug fixes and docs only. Never breaks anything. | A lease timer fix |
| Major (`1.0.0`) | Once, when the contracts in section 7 are declared frozen. | |

After 1.0, normal semver applies: a breaking change needs `2.0.0`.

### 1.1 Three different version numbers

Cork already has three version numbers. This plan changes only the first.

| Number | Where | What it means | Changes when |
|---|---|---|---|
| **Release version** | `[workspace.package] version` in `Cargo.toml`, reported as `server_version` by `/health` | Which build of Cork you have | Every release |
| **API version** | `API_VERSION` in `cork-api`, the `/v1` prefix | Which HTTP contract the daemon speaks | Only on a breaking API change, which means `/v2` served beside `/v1` (HANDOFF 7) |
| **Event schema** | `schema` on each event type (HANDOFF 5) | The shape of one event type's `data` | When that event's shape changes, with an upcaster |

So `0.2.0` and `0.3.0` can both speak API version 1. The CLI already errors on a different API version and only warns on a different server version (HANDOFF 8.4), which is the right behaviour for this scheme.

`cork -v` (also `-V`, `--version`) prints the release version plus the commit and build date baked in by `crates/cork-cli/build.rs`, for example `cork 0.3.0 (abc1234, 2026-11-29)`. A build with uncommitted changes shows `abc1234-dirty`; a build without git (from crates.io) shows only the date. Release builds from the tag get the tag's commit. `SOURCE_DATE_EPOCH` fixes the date for reproducible builds.

### 1.2 One version for every crate

All crates already share `version.workspace = true`. Keep it that way: every crate in the workspace is released together, at the same version, from the same tag. That keeps `cork-cli 0.3.0` always paired with `cork-core 0.3.0`, and needs only one tag per release (`v0.3.0`).

## 2. Milestones mapped to versions

**Decided (2026-11-30):** the first release is `0.3.0`, cut from `main`. By the time the tooling was built, task dependencies and the board view had also merged, so `main` already holds everything planned for `0.1.0`, `0.2.0` and `0.3.0`. Releasing it as `0.3.0` keeps the numbers below true, and server mode stays `0.4.0`. There are no `v0.1.0` or `v0.2.0` tags. The `0.3.0` changelog section groups the changes by milestone, so the history is still readable. Each later milestone is one minor version.

(This replaces the 2026-11-27 decision to release `0.1.0` first, made when only Milestones 1–3 had merged.)

The table shows what each version contains. The first three ship together as `0.3.0`.

| Version | Contents | HANDOFF |
|---|---|---|
| `0.1.0` | Milestones 1–3: the board, tasks and leases, `task run`, worker fleets and keyword routing, escalation and the lead skill, usage capture, `cork board stats`, `/metrics` | 11, 16, 17, 18 |
| `0.2.0` | Task dependencies and the "waiting on tasks" state | 6.8 |
| `0.3.0` | The board view: a live read-only web UI, `cork board open`, `GET /v1/stats` (moved ahead of server mode by Chris, 2026-11-28) | 20 |
| `0.4.0` | Shared network board ("server mode"): the daemon listens beyond `127.0.0.1`, with TLS, one token per person, `cork login` and `cork admin tokens`. Today's daemon, its HTTP API and its event stream already ship in `0.3.0`, but only on localhost for one person. | 13 |
| `0.5.0`+ | Grants, write actions in the web UI, MCP adapter, OpenTelemetry, in whatever order Chris picks | 13.3, 14, 18.5 |
| `1.0.0` | The contracts in section 7 are frozen | |

Patch releases (`0.3.1`) can happen at any time between milestones.

## 3. The changelog

One file, `CHANGELOG.md`, at the repo root, in the [Keep a Changelog](https://keepachangelog.com) layout: a section per version, newest first, with `Added`, `Changed`, `Fixed` and `Removed` groups, and an `Unreleased` section at the top.

It is generated, not typed. The release tool (section 4) reads the commit messages since the last tag and writes the new section into the release pull request. Before merging, anyone can edit that section in the PR to reword or drop lines.

For that to work, commit messages need a small, fixed prefix that says which group a change belongs to. This is the [Conventional Commits](https://www.conventionalcommits.org) style:

| Prefix | Changelog group | Bump it implies before 1.0 |
|---|---|---|
| `feat:` | Added | minor |
| `fix:` | Fixed | patch |
| `feat!:` or `fix!:` | Changed (breaking) | minor |
| `docs:`, `spec:` | Not listed (or a Docs group, if wanted) | none |
| `test:`, `ci:`, `chore:`, `refactor:` | Not listed | none |

Today's messages are close already (`spec: ...`, `cork board stats: ...`, `fleet tests: rustfmt`). The change is only to start with one of the words above. The `commits` workflow checks every commit in a pull request (`scripts/check-commit-prefixes.sh`), so nobody has to remember it. It checks commits rather than the PR title because pull requests here are merged with merge commits, and release-plz reads the commits.

The `0.3.0` section is the one exception. It is written once by hand from the merged PRs #1–#29, because the old commits do not all carry prefixes.

## 4. How a release happens

Two tools, each with one config file in the repo. Both are widely used for Rust CLIs.

- **[release-plz](https://release-plz.dev)** owns versions, the changelog and tags. Config: `release-plz.toml`.
- **[dist](https://opensource.axo.dev/cargo-dist/)** (formerly cargo-dist) owns binaries, installers and the GitHub release. Config: `[workspace.metadata.dist]` in `Cargo.toml` (or `dist-workspace.toml`). It generates its own workflow, `.github/workflows/release.yml`.

The flow:

```
merge PRs to main
      │
      ▼
release-plz (on every push to main)
  opens or updates one PR: "Release v0.4.0"
  - bumps the workspace version and every internal `version = "..."` pin
  - writes the new CHANGELOG.md section
      │
      │  Chris edits the version or the notes if wanted, then merges
      ▼
release-plz (on the merge)
  creates tag v0.4.0
  (later: runs `cargo publish` for each crate, in dependency order)
      │
      ▼
dist (on the tag)
  builds binaries for each platform
  creates the GitHub release "v0.4.0" with the changelog section as notes
  attaches archives, checksums, a shell installer
  (later: publishes the npm package and a Homebrew formula)
```

What this gives:

- **Releasing is one merge.** The release PR is the only manual step, and it is a review, not a procedure.
- **The version is declared, not computed in someone's head.** release-plz proposes the next version from the commit prefixes. Chris can overwrite it in the PR (for example, to call a milestone `0.4.0` even if only fixes landed).
- **Nothing is published by a laptop.** Every artifact is built by CI from a tag.
- **Normal CI is unchanged.** `ci.yml` keeps running fmt, clippy and tests. The release PR has to pass it like any other PR.

### 4.1 One setup step: `RELEASE_TOKEN`

A tag pushed by a workflow using the default `GITHUB_TOKEN` does not start other workflows. That is a GitHub rule. So release-plz needs a token that can trigger dist's workflow, stored as the repository secret `RELEASE_TOKEN`. Chris creates this once. It is the only secret needed until crates.io and npm are added. Until it exists, the `release-plz` workflow skips with a notice, so nothing fails and nothing is released.

1. GitHub, Settings, Developer settings, Personal access tokens, Fine-grained tokens, Generate new token.
2. Repository access: only `cjerochim/cork`. Permissions: **Contents** read and write, **Pull requests** read and write.
3. In the repo: Settings, Secrets and variables, Actions, New repository secret. Name `RELEASE_TOKEN`, value the token.

A small GitHub App works too and does not expire, but the token is quicker to set up.

### 4.2 Cutting a release, step by step

1. Merge feature and fix PRs into `main` as usual.
2. release-plz opens a PR called `chore: release vX.Y.Z` from a `release-plz-...` branch, and keeps it up to date as more PRs merge. It only opens one once a `feat:` or `fix:` commit has landed since the last tag.
3. Review it. Change the version in `Cargo.toml` or reword `CHANGELOG.md` in that PR if wanted.
4. Merge it. release-plz creates the tag `vX.Y.Z`. dist then builds the four binaries and publishes the GitHub release, with that version's changelog section as its notes.

Merging any other PR never creates a tag (`release_always = false`). A PR whose branch starts with `release-plz-` is treated as a release PR, so only use that prefix on purpose.

### 4.3 How the next version is worked out

Nobody types the next version. After each release, release-plz reads the commits merged since the last tag and picks the bump from their prefixes. The biggest one wins:

| Commits since the last tag | Next version, from `0.3.0` |
|---|---|
| only `docs:`, `test:`, `ci:`, `chore:` and the like | no release PR |
| at least one `fix:` | `0.3.1` (patch) |
| at least one `feat:` | `0.4.0` (minor) |
| a breaking change (`feat!:`, `fix!:`) | `0.4.0` (before 1.0, breaking is a minor bump) |

So each release gets a new number, and the release PR always shows the version it will create. After `0.3.1` is tagged, the next `fix:` gives `0.3.2`, and the next `feat:` gives `0.4.0`. All crates move together. To pick a different number (say, to call a milestone `0.5.0`), change the version in the release PR before merging. These rules were checked with release-plz on a copy of the repo.

### 4.4 The first release, `0.3.0`

`Cargo.toml` already says `0.3.0`, and the hand-written notes sit under `## [Unreleased]` in `CHANGELOG.md`. Once `RELEASE_TOKEN` is set, the next push to `main` makes release-plz open `chore: release v0.3.0`. That PR only adds the `## [0.3.0] - <date>` heading above the hand-written notes: the changelog template lists generated lines only when there is an earlier version. Merging it creates `v0.3.0`.

### 4.5 Config files

| File | What it holds |
|---|---|
| `release-plz.toml` | One version and one `vX.Y.Z` tag for the workspace, read from git tags (`git_only`), the changelog groups, `feat` bumps minor before 1.0, release only on a release PR |
| `.github/workflows/release-plz.yml` | Runs release-plz on every push to `main` |
| `dist-workspace.toml` | dist's targets and installers |
| `.github/workflows/release.yml` | Generated by `dist generate`; do not edit by hand. Runs `dist plan` on PRs and the full build on a `v*` tag |
| `.github/workflows/commits.yml`, `scripts/check-commit-prefixes.sh` | The commit prefix check (section 3) |

To change targets or installers, edit `dist-workspace.toml` and run `dist generate` (install dist with `cargo install cargo-dist --locked --version 0.34.0`, or the version in `dist-workspace.toml`).

### 4.6 Pre-releases

To try a release before it is real, set the version in the release PR to `0.4.0-rc.1`. dist marks the GitHub release as a pre-release, and package registries will not install it by default. Then release `0.4.0` when happy.

## 5. Platforms

Cork has Unix-only code (process groups and signals in `task run`, `cork team` and the client), with fallbacks behind `cfg(not(unix))` that have never been run.

The binaries, set in `dist-workspace.toml`. dist picks the runners, except one override in `dist-workspace.toml`:

| Target | Runner |
|---|---|
| macOS Apple silicon (`aarch64-apple-darwin`) | `macos-15-intel`, cross-compiled (GitHub's Apple silicon runners were too often out of capacity) |
| macOS Intel (`x86_64-apple-darwin`) | `macos-15-intel` |
| Linux x86-64 (`x86_64-unknown-linux-gnu`) | `ubuntu-22.04` |
| Linux ARM64 (`aarch64-unknown-linux-gnu`) | `ubuntu-22.04-arm` |

The Linux builds use Ubuntu 22.04, so the binaries run on any Linux with glibc 2.35 or newer.

Windows is left out until someone runs the test suite on it. `rusqlite` is built with `bundled`, so every target needs a C compiler. That is why each target builds on its own native runner rather than by cross-compiling.

## 6. Packages, in order

**Names.** The product is Cork, and the command is always `cork`. The package is `cork-cli` everywhere a registry or a download is involved, because `cork` is taken on both crates.io (a hex calculator) and npm (an old request helper), checked again on 2026-11-30. So the archives are `cork-cli-<target>.tar.xz`, the installer is `cork-cli-installer.sh`, the crate and the npm package are `cork-cli`, and every one of them installs a binary called `cork`. Release notes and installer messages say "Cork" (`display-name` in `dist-workspace.toml`).

**Nobody builds Cork on their own machine** unless they choose to. CI builds the binaries, and every install path below downloads one. `cargo install` is the last option, for Rust users.

Each step is a few lines of config and one secret. Each waits for Chris to say go.

### 6.1 GitHub Releases (first)

Comes with section 4. People install with the shell installer dist generates:

```sh
curl -LsSf https://github.com/cjerochim/cork/releases/latest/download/cork-cli-installer.sh | sh
```

or by downloading the archive for their platform. The installer puts `cork` in `~/.local/bin` (not `~/.cargo/bin`, so it suits people without Rust) and adds it to `PATH` if needed.

### 6.2 crates.io (second)

- The CLI crate is `cork-cli` (the name `cork` is taken, HANDOFF 12). It installs a binary called `cork`: `cargo install cork-cli`.
- `cargo publish` needs every dependency on crates.io too, so these crates must be published, in this order: `cork-core`, `cork-api`, `cork-store`, `cork-store-sqlite`, `cork-server`, `cork-client`, `cork-stats`, `cork-fleet`, `cork-cli`. release-plz works out the order itself.
- `cork-stress` stays unpublished (`publish = false` is already set).
- All nine names are still free on crates.io as of 2026-11-30. crates.io has no way to reserve a name without publishing, so they could be taken before the first publish.
- Publishing is permanent. A version can be yanked but never deleted or reused, which is the main reason this step waits.
- Secret: a crates.io API token as `CARGO_REGISTRY_TOKEN`. Later, crates.io trusted publishing can replace the token.

### 6.3 npm (third)

The npm package does not contain Rust. It is a small installer that downloads the right prebuilt `cork` binary from the GitHub release, so `npm install -g cork-cli` and `npx cork-cli` work for people who live in Node. dist generates and publishes it from the same tag (`installers = ["npm"]`), so the npm version always equals the release version.

- The name `cork` is taken on npm. `cork-cli` is still free as of 2026-11-30. A scope such as `@cjerochim/cork` is also possible.
- Secret: an npm automation token as `NPM_TOKEN`.

### 6.4 Homebrew (optional)

dist can also publish a formula to a tap repo (for example `cjerochim/homebrew-tap`), giving `brew install cjerochim/tap/cork`. This needs a second repo, so it is optional.

## 7. What 1.0 means

`1.0.0` is a promise that these will not break without a major version:

- The HTTP API under `/v1` (routes, bodies, outcomes, error codes; HANDOFF 7).
- The event log format and every event type's schema, read by any later version (HANDOFF 5, 6).
- CLI exit codes (HANDOFF 8.6) and the `--json` output shapes.
- The config files (`~/.config/cork`, `models.toml`).

Most of these are already written as stable in the spec. 1.0 is when they have also held up through a shared network board ("server mode") and real use.

## 8. What changed in the repo

Built on 2026-11-30, in one PR:

- `CHANGELOG.md` with the hand-written `0.3.0` notes.
- The workspace version set to `0.3.0`.
- `release-plz.toml`, and `.github/workflows/release-plz.yml`.
- `dist-workspace.toml`, a `[profile.dist]` in `Cargo.toml`, and the `release.yml` that `dist init` generated. `cork-stress` is marked `dist = false`.
- A commit prefix check for section 3 (`commits.yml`).

No Rust code changed. The README's "Install" section puts the install script first, then the archives, then building from source. crates.io and npm are turned on later, each by a small config change and a secret:

- **crates.io:** in `release-plz.toml`, set `git_only = false` and `publish = true`, and pass `CARGO_REGISTRY_TOKEN` in `release-plz.yml` (the line is there, commented out).
- **npm:** add `"npm"` to `installers` in `dist-workspace.toml` (the package name defaults to the crate name, `cork-cli`), add `publish-jobs = ["npm"]`, run `dist generate`, and add the `NPM_TOKEN` secret.

## 9. Decisions

1. **First release.** Semver, and one `0.3.0` from `main` covering everything built so far, no retro tags. Semver decided by Chris on 2026-11-27; `0.3.0` rather than `0.1.0` decided on 2026-11-30.
2. **Changelog.** Generated from commit prefixes, editable in the release PR.
3. **Order of packages.** GitHub releases first, then crates.io, then npm. No Homebrew for now.
4. **npm name.** `cork-cli`, the same as the crate.
5. **Platforms.** macOS and Linux only, until Windows has had a test run.

Choices 2 to 5 are the recommended defaults, accepted by Chris on 2026-11-27 ("continue"). Any of them can still change.
