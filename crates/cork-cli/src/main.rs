//! `cork`: the command line for the board (HANDOFF 8).

mod daemon;
mod escalate;
mod init;
mod out;
mod projects;
mod run;
mod serve;
mod stats;
mod team;
mod usage;
mod watch;
mod workers;

use clap::{ArgAction, Args, Parser, Subcommand};
use cork_api::*;
use cork_client::home::{self, Connect};
use cork_client::{Client, ClientError, query};
use cork_core::Labels;
use cork_core::channel::looks_like_ulid;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What `cork -v` prints after the name: the release version, then the
/// commit and build date that `build.rs` bakes in.
const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("CORK_BUILD_INFO"),
    ")"
);

#[derive(Parser)]
#[command(
    name = "cork",
    version = VERSION,
    disable_version_flag = true,
    about = "A message board and task queue for people and coding agents"
)]
struct Cli {
    /// Print the version, commit and build date.
    #[arg(short = 'v', short_alias = 'V', long, action = ArgAction::Version)]
    version: Option<bool>,
    /// Act as this agent profile.
    #[arg(long = "as", env = "CORK_PROFILE", global = true)]
    profile: Option<String>,
    /// Print the API response as JSON.
    #[arg(long, global = true)]
    json: bool,
    /// Make a write safe to retry.
    #[arg(long, global = true)]
    idempotency_key: Option<String>,
    /// Use this claim instead of the stored one.
    #[arg(long = "claim", env = "CORK_CLAIM", global = true)]
    claim_id: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Write a starter cork.toml in <home> (~/.config/cork): models and
    /// teams, defined once for every folder (26.6). With --here, a cork.toml
    /// for this folder instead (24.4).
    Init {
        /// Write a cork.toml in this folder: its own team, kept with it.
        #[arg(long)]
        here: bool,
        /// The default now; kept so older scripts still work.
        #[arg(long, hide = true, conflicts_with = "here")]
        global: bool,
        /// Overwrite files that are already there.
        #[arg(long)]
        force: bool,
    },
    /// The board: start it, stop it, see it, and read its record (26.2).
    Board {
        #[command(subcommand)]
        cmd: BoardCmd,
    },
    /// Channels: list them, lead one, watch one (26.4).
    Channel {
        #[command(subcommand)]
        cmd: ChannelCmd,
    },
    /// Tasks: create, read, claim, settle, run, watch.
    Task {
        #[command(subcommand)]
        cmd: TaskCmd,
    },
    /// Teams: start one in a project's folder, scale it, stop it (24).
    Team {
        #[command(subcommand)]
        cmd: WorkersCmd,
    },
    /// The built-in agent skills: list, show or install one (22).
    Skill {
        #[command(subcommand)]
        cmd: SkillCmd,
    },
    /// Tools for debugging.
    #[command(hide = true)]
    Debug {
        #[command(subcommand)]
        cmd: DebugCmd,
    },
    // Old commands whose behaviour has no exact new name, kept for 0.5 only
    // (26.11 decision 2). Renamed ones are rewritten in `old_names`.
    #[command(hide = true)]
    Whoami,
    #[command(hide = true)]
    Wait {
        /// A thread id, or channel patterns: `work`, `work/`, `'work/*/tests,docs/'`.
        /// Quote patterns with `*` so the shell leaves them alone.
        target: String,
        #[arg(long = "label")]
        labels: Vec<String>,
        #[arg(long)]
        mentions: bool,
        /// Wake on these event types, such as TaskCompleted, instead of messages.
        #[arg(long = "type")]
        types: Vec<String>,
        #[arg(long, value_parser = parse_duration, default_value = "10m")]
        timeout: Duration,
    },
    #[command(hide = true)]
    Tail {
        target: String,
        #[arg(long = "label")]
        labels: Vec<String>,
        #[arg(long = "type")]
        types: Vec<String>,
        #[arg(long, conflicts_with = "from_start")]
        after: Option<u64>,
        #[arg(long)]
        from_start: bool,
    },
    #[command(hide = true, args_conflicts_with_subcommands = true)]
    Projects {
        #[command(subcommand)]
        action: Option<ProjectsCmd>,
    },
}

/// How a board runs.
#[derive(Args)]
struct ServeArgs {
    /// Stay attached, instead of running in the background.
    #[arg(long)]
    foreground: bool,
    /// 0 picks a free port; clients find it in daemon.json.
    #[arg(long, env = "CORK_PORT", default_value_t = home::DEFAULT_PORT)]
    port: u16,
    #[arg(long)]
    db: Option<PathBuf>,
    #[arg(long, value_parser = ["full", "normal"], default_value = "full")]
    sync: String,
    /// Leave channel names out of `/metrics`, for boards whose channel
    /// names are private.
    #[arg(long)]
    no_metrics_channels: bool,
}

#[derive(Subcommand)]
enum BoardCmd {
    /// Start the board, in the background unless --foreground. Logs go to
    /// <home>/serve.log.
    Up {
        #[command(flatten)]
        s: ServeArgs,
    },
    /// Start a new board from an export (`board export`). Its database must
    /// be empty.
    Import {
        file: PathBuf,
        #[command(flatten)]
        s: ServeArgs,
    },
    /// Stop the board running in the background.
    Down,
    /// Whether the board is up (exit 0) or not (1), and who you are on it.
    Status,
    /// Follow everything on the board, live. Ctrl-C stops watching only.
    Watch {
        #[arg(long, default_value_t = 0)]
        after: u64,
    },
    /// Open the live board in your browser, signed in as you (20, 27.10):
    /// it can answer questions, send notes, retry and cancel.
    Open {
        /// Print the sign-in link instead of opening a browser.
        #[arg(long)]
        no_open: bool,
        /// Sign in for reading only: the page can't change anything.
        #[arg(long)]
        read_only: bool,
    },
    /// Manage the board's token.
    Token {
        #[command(subcommand)]
        cmd: TokenCmd,
    },
    /// Flow, usage and cost per successful task, from the log (HANDOFF 18.3).
    Stats {
        #[command(flatten)]
        a: StatsArgs,
    },
    /// Write the whole log as JSONL, for `board import`.
    Export {
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Args)]
struct StatsArgs {
    /// Only tasks created in this last stretch, such as 7d.
    #[arg(long, value_parser = parse_duration)]
    since: Option<Duration>,
    /// Only these channels, such as work/ or 'work/*/tests'.
    #[arg(long)]
    channel: Option<String>,
    /// Only tasks with this label (k=v); repeatable.
    #[arg(long = "label")]
    labels: Vec<String>,
    /// Only this feature task and its children (`parent=<id>`).
    #[arg(long)]
    feature: Option<String>,
    /// model, pool, profile, channel, label:<key> or day.
    #[arg(long, default_value = "model")]
    by: cork_stats::By,
    #[arg(long, conflicts_with = "json")]
    csv: bool,
    /// Also show failure reasons, grouped by their first line.
    #[arg(long)]
    reasons: bool,
    /// Read an export instead of asking the board.
    #[arg(long, value_name = "EXPORT")]
    file: Option<PathBuf>,
    #[command(flatten)]
    files: FleetFiles,
}

/// Where the model catalog and fleet config come from.
#[derive(Args, Clone)]
struct FleetFiles {
    /// A model catalog file (TOML or JSON); default: the cork.toml models.
    #[arg(long, value_name = "FILE")]
    models: Option<PathBuf>,
    /// A fleet file of the 16.2 shape (TOML or JSON), for scripts and tests.
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
}

/// Which running fleet a control command talks to.
#[derive(Args, Clone)]
struct FleetPick {
    /// The project whose team to talk to. Default: the project you are in.
    #[arg(long)]
    project: Option<String>,
    /// A fleet started from a fleet file, by name.
    #[arg(long, conflicts_with = "project")]
    fleet: Option<String>,
    /// The fleet config, to read the fleet's name from.
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
}

#[derive(Subcommand)]
enum WorkersCmd {
    /// Start this folder's team in the background and give the terminal
    /// back (26.7). With no name, the folder's `default` team (its
    /// cork.toml, else home's). `cork team watch` follows it.
    Up {
        /// The team to run. Running another team here swaps to it.
        name: Option<String>,
        /// Run a fleet file of the 16.2 shape as-is, instead of a team.
        #[arg(long, value_name = "FILE", conflicts_with = "name")]
        config: Option<PathBuf>,
        /// Stay attached: live lines here, Ctrl-C drains, twice stops now.
        #[arg(long)]
        foreground: bool,
        /// The default now; kept so older scripts still work.
        #[arg(long, hide = true, conflicts_with = "foreground")]
        detach: bool,
    },
    /// Follow the team's work live. Ctrl-C stops watching; the team keeps
    /// going.
    Watch {
        #[command(flatten)]
        pick: FleetPick,
    },
    /// The teams this folder can use, where each is defined, and which
    /// folders run them.
    List,
    /// Pools, sizes, busy and idle workers, restarts and unmatched tasks.
    Status {
        #[command(flatten)]
        pick: FleetPick,
    },
    /// The supervisor's metrics, in Prometheus text format.
    Metrics {
        #[command(flatten)]
        pick: FleetPick,
    },
    /// Resize a running pool: n, +n or -n, within its min and max.
    Scale {
        pool: String,
        #[arg(allow_hyphen_values = true)]
        count: String,
        #[command(flatten)]
        pick: FleetPick,
    },
    /// Let the pool's workers finish their tasks, then stop them.
    Drain {
        pool: String,
        #[command(flatten)]
        pick: FleetPick,
    },
    /// Re-read the files and apply changes. A team does this by itself
    /// when its files change.
    Reload {
        #[command(flatten)]
        pick: FleetPick,
    },
    /// Drain everything and stop; with --now, release every task and stop.
    Down {
        #[arg(long)]
        now: bool,
        #[command(flatten)]
        pick: FleetPick,
    },
    /// The keyword vocabulary, its aliases, and which models cover each one.
    Keywords {
        #[command(flatten)]
        files: FleetFiles,
    },
    /// Dry run: which models and pools could take a task, and why not.
    Match {
        task_id: Option<String>,
        /// Ask about a task before it exists.
        #[arg(long, value_delimiter = ',', conflicts_with = "task_id")]
        needs: Vec<String>,
        /// The channel of a task that doesn't exist yet: which pools select it.
        #[arg(long, conflicts_with = "task_id")]
        channel: Option<String>,
        #[command(flatten)]
        files: FleetFiles,
    },
}

#[derive(Args)]
struct MsgArgs {
    #[arg(long = "label")]
    labels: Vec<String>,
    /// A JSON value to attach.
    #[arg(long)]
    data: Option<String>,
}

#[derive(Subcommand)]
enum TaskCmd {
    /// Read a task's thread: its text, replies and progress.
    Read {
        id: String,
    },
    /// Reply on a task: an answer, a note for whoever works on it.
    Reply {
        id: String,
        text: String,
        #[command(flatten)]
        m: MsgArgs,
    },
    /// Reply on $CORK_TASK, from inside `task run`.
    Progress {
        text: String,
        #[arg(long)]
        data: Option<String>,
    },
    /// Follow one task, through any retries, and exit when you are needed:
    /// 0 done, 2 it needs a person, 1 it failed, 124 timeout.
    Watch {
        id: String,
        #[command(flatten)]
        w: WatchArgs,
    },
    List {
        /// Channel patterns: `work`, `work/`, `'work/*/tests,docs/'`, `'**,!work/old/'`.
        /// Quote patterns with `*` so the shell leaves them alone.
        selector: Option<String>,
        #[arg(long)]
        state: Option<String>,
        #[arg(long = "label")]
        labels: Vec<String>,
        /// Only tasks with a dependency that resolves to this task.
        #[arg(long, value_name = "ID")]
        waiting_on: Option<String>,
        /// Only waiting tasks whose dependency failed or was canceled.
        #[arg(long)]
        stuck: bool,
    },
    Show {
        id: String,
        /// Show the task as it was at this position.
        #[arg(long)]
        at: Option<u64>,
    },
    History {
        id: String,
    },
    Create {
        channel: String,
        /// The task text. Not used with --file.
        #[arg(required_unless_present = "file")]
        text: Option<String>,
        /// Create every task in a plan file in one commit (HANDOFF 6.8.8).
        /// Tasks name each other by key in `after`.
        #[arg(long, value_name = "PLAN.json", conflicts_with_all = ["text", "after", "replaces"])]
        file: Option<PathBuf>,
        #[command(flatten)]
        m: MsgArgs,
        #[arg(long, value_parser = parse_duration)]
        lease: Option<Duration>,
        #[arg(long)]
        max_attempts: Option<u32>,
        /// Only this handle may claim it.
        #[arg(long = "for")]
        assignee: Option<String>,
        /// Keywords the task needs, checked against the model catalog:
        /// `--needs rust,docs` adds `needs.rust=yes` and `needs.docs=yes`.
        #[arg(long, value_delimiter = ',')]
        needs: Vec<String>,
        /// The model catalog for --needs.
        #[arg(long, value_name = "FILE")]
        models: Option<PathBuf>,
        /// Wait for this task to complete first (or whatever replaced it).
        /// Repeat it, or give ids separated by commas.
        #[arg(long, value_delimiter = ',', value_name = "ID")]
        after: Vec<String>,
        /// This task is a retry that takes over <ID>'s place: it inherits
        /// <ID>'s dependencies, and tasks waiting on <ID> now wait on it.
        #[arg(long, value_name = "ID", conflicts_with = "after")]
        replaces: Option<String>,
    },
    Claim {
        id: Option<String>,
        #[command(flatten)]
        r: ReadyArgs,
        #[arg(long, value_parser = parse_duration)]
        lease: Option<Duration>,
    },
    Renew {
        id: String,
    },
    Complete {
        id: String,
        result: Option<String>,
    },
    Fail {
        id: String,
        reason: String,
    },
    Release {
        id: String,
    },
    Block {
        id: String,
        question: String,
        /// A suggested answer, shown as a pill on the board. Repeat it for more.
        #[arg(long = "option", value_name = "ANSWER")]
        options: Vec<String>,
    },
    Unblock {
        id: String,
        note: Option<String>,
    },
    Cancel {
        id: String,
        reason: Option<String>,
    },
    Reopen {
        id: String,
    },
    /// Retry a struggling task one tier up, from its earlier branch (16.7).
    Escalate {
        id: String,
        /// More keywords the retry needs, such as large-context.
        #[arg(long, value_delimiter = ',')]
        needs: Vec<String>,
        /// Refuse past this many escalations of one task.
        #[arg(long, default_value_t = cork_fleet::escalation::DEFAULT_MAX_ESCALATIONS)]
        max: u32,
        #[command(flatten)]
        files: FleetFiles,
    },
    /// Claim a task, run a command, and settle from its exit.
    Run {
        id: Option<String>,
        #[command(flatten)]
        r: ReadyArgs,
        #[arg(long, value_parser = parse_duration)]
        lease: Option<Duration>,
        /// Take the next task after each one.
        #[arg(long = "loop")]
        looping: bool,
        #[arg(long, value_parser = parse_duration)]
        max_runtime: Option<Duration>,
        /// Read the agent's usage from its output: `claude-json` for Claude
        /// Code with `--output-format json`. Without it, the command may
        /// still write usage to $CORK_USAGE.
        #[arg(long, value_name = "PARSER")]
        usage: Option<usage::Parser>,
        /// The built-in skill to hand the command as $CORK_SKILL. Default:
        /// `worker`.
        #[arg(long, value_parser = parse_skill)]
        skill: Option<String>,
        /// The team's folder: run the task in a copy of it (24.7). Set by a
        /// team; with --project.
        #[arg(long, hide = true, requires = "project")]
        folder: Option<PathBuf>,
        /// The team's project (24.7). Set by a team; with --folder.
        #[arg(long, hide = true, requires = "folder")]
        project: Option<String>,
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
}

/// `cork skill`, `cork skill <name>`, `cork skill install <name>` (22). The
/// skills are built in, so none of these needs the daemon.
fn skill_cmd(cmd: &SkillCmd, json: bool) -> Result<i32, ClientError> {
    use cork_core::skills;
    let find = |n: &str| {
        if n == skills::CLIENT {
            out::warn(
                "the client skill is now the lead skill",
                Some("Read it with `cork skill show lead`."),
            );
        }
        skills::get(n).ok_or_else(|| usage(parse_skill(n).unwrap_err()))
    };
    match cmd {
        SkillCmd::Install { name, dir } => {
            let skill = find(name)?;
            let dir = match dir {
                Some(d) => d.clone(),
                None => std::env::var_os("HOME")
                    .map(|h| PathBuf::from(h).join(".claude").join("skills"))
                    .ok_or_else(|| usage("HOME is not set; pass --dir"))?,
            };
            let folder = dir.join(skill.dir);
            std::fs::create_dir_all(&folder).map_err(internal)?;
            let path = folder.join("SKILL.md");
            std::fs::write(&path, skill.text).map_err(internal)?;
            out::headline(
                out::Mark::Ok,
                &format!(
                    "installed the {} skill at {}",
                    skill.name,
                    out::tilde(&path)
                ),
            );
            println!();
            out::facts(&[("Again", "after upgrading cork, to keep it current".into())]);
        }
        SkillCmd::Show { name } => print!("{}", find(name)?.text),
        SkillCmd::List if json => {
            let list: Vec<Value> = skills::SKILLS
                .iter()
                .map(|s| serde_json::json!({"name": s.name, "summary": s.summary}))
                .collect();
            println!("{}", serde_json::to_string_pretty(&list).map_err(internal)?);
        }
        SkillCmd::List => {
            let rows: Vec<Vec<String>> = skills::SKILLS
                .iter()
                .map(|s| vec![s.name.to_string(), s.summary.to_string()])
                .collect();
            out::table(&["SKILL", "WHAT IT IS FOR"], &rows);
            println!();
            out::facts(&[("Read one", "cork skill show <name>".into())]);
        }
    }
    Ok(0)
}

/// `cork board status`: is it up, where, and who you are on it.
async fn board_status(
    home: &Path,
    profile: Option<String>,
    json: bool,
) -> Result<i32, ClientError> {
    if !json {
        let code = daemon::status(home, false).await?;
        if code == 0 {
            let client = home::connect(&Connect::from_env(profile)).await?;
            let w = client.whoami().await?;
            println!();
            out::facts(&[("You", w.actor), ("Board", w.board)]);
        }
        return Ok(code);
    }
    let up = daemon::running(home).await.is_some();
    let me = if up {
        let client = home::connect(&Connect::from_env(profile)).await?;
        serde_json::to_value(client.whoami().await?).map_err(internal)?
    } else {
        Value::Null
    };
    let mut v = daemon::status_json(home).await;
    v["you"] = me;
    print_json(&v);
    Ok(if up { 0 } else { 1 })
}

fn parse_skill(s: &str) -> Result<String, String> {
    cork_core::skills::get(s)
        .map(|k| k.name.to_string())
        .ok_or_else(|| format!("no skill `{s}`; Cork has {}", cork_core::skills::names()))
}

#[derive(Subcommand)]
enum ChannelCmd {
    /// Lead this channel from now: the same claim a worker makes on a task.
    /// Claiming one you lead renews it. A claim covers the channels under it.
    Claim {
        channel: String,
        /// How long the claim lasts unless renewed.
        #[arg(long, value_parser = parse_duration, default_value = "15m")]
        lease: Duration,
        /// Take over someone else's live lead. The board records it.
        #[arg(long)]
        take: bool,
    },
    /// Extend your claim on a channel you lead.
    Renew {
        channel: String,
        #[arg(long, value_parser = parse_duration, default_value = "15m")]
        lease: Duration,
    },
    /// Stop leading a channel. Fine if you do not lead it.
    Release { channel: String },
    /// Channels, with who leads each and how many tasks are open.
    List,
    /// One channel and those under it: who leads, and its tasks by state.
    Show { channel: String },
    /// Follow a channel and the channels under it, and exit when you are
    /// needed: 0 all done, 2 a task needs a person, 1 a task failed, 124
    /// timeout. Keeps your lead claim on the channel alive while it runs.
    Watch {
        channel: String,
        #[command(flatten)]
        w: WatchArgs,
    },
}

#[derive(Args)]
struct WatchArgs {
    /// Start after this position, as the last watch printed: only what
    /// happens after it counts. Default: from the start.
    #[arg(long, default_value_t = 0)]
    after: u64,
    /// Give up after this long (exit 124).
    #[arg(long, value_parser = parse_duration)]
    timeout: Option<Duration>,
    /// Never exit on your own; just tell the story.
    #[arg(long, conflicts_with = "timeout")]
    forever: bool,
}

impl WatchArgs {
    fn watch(self, target: watch::Target, json: bool) -> watch::Watch {
        watch::Watch {
            target,
            after: self.after,
            timeout: self.timeout,
            forever: self.forever,
            json,
        }
    }
}

#[derive(Args)]
struct ReadyArgs {
    /// Claim the oldest ready task matching these channel patterns, such as
    /// `work/` or `'work/*/tests,docs/'` (quote `*`).
    #[arg(long)]
    ready: Option<String>,
    #[arg(long = "label")]
    labels: Vec<String>,
    /// Whose tasks to take; `*` for anyone's.
    #[arg(long)]
    from: Option<String>,
    #[arg(long, value_parser = parse_duration)]
    wait: Option<Duration>,
}

#[derive(Subcommand)]
enum ProjectsCmd {
    /// Add a folder as a project, named after it: `shop/features`, `shop/work`.
    Add {
        /// The folder. Default: this one.
        folder: Option<PathBuf>,
        /// The project's name. Default: from the folder's name.
        #[arg(long)]
        name: Option<String>,
    },
    /// Forget a project. Nothing in its folder is touched.
    Remove { name: String },
    /// Remove the copies of settled tasks. Their branches stay.
    Prune {
        /// Only copies older than this.
        #[arg(long, value_parser = parse_duration, default_value = "7d")]
        older: Duration,
    },
}

#[derive(Subcommand)]
enum SkillCmd {
    /// The skills, one line each.
    List,
    /// Print one: `worker` or `lead`.
    Show { name: String },
    /// Write a skill where Claude Code finds it: <dir>/<folder>/SKILL.md.
    Install {
        /// `worker` or `lead`.
        name: String,
        /// Default: ~/.claude/skills.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum DebugCmd {
    /// Matching events as JSONL, for bug reports. Not importable.
    Export {
        #[arg(long, required_unless_present = "thread")]
        channel: Option<String>,
        #[arg(long)]
        thread: Option<String>,
        #[arg(long, default_value_t = 0)]
        after: u64,
    },
    /// Rebuild projections from the log in a copy of a database and diff them.
    Rebuild {
        #[arg(long)]
        db: PathBuf,
    },
}

#[derive(Subcommand)]
enum TokenCmd {
    Rotate,
}

fn parse_duration(s: &str) -> Result<Duration, String> {
    let s = s.trim();
    let split = s
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(s.len());
    let (n, unit) = s.split_at(split);
    let n: f64 = n
        .parse()
        .map_err(|_| format!("bad duration `{s}`: use 500ms, 30s, 5m or 2h"))?;
    let ms = match unit {
        "ms" => n,
        "" | "s" => n * 1_000.0,
        "m" => n * 60_000.0,
        "h" => n * 3_600_000.0,
        "d" => n * 86_400_000.0,
        _ => return Err(format!("bad duration `{s}`: use 500ms, 30s, 5m, 2h or 7d")),
    };
    Ok(Duration::from_millis(ms as u64))
}

fn usage(msg: impl Into<String>) -> ClientError {
    ClientError::new("usage", msg)
}

fn parse_labels(pairs: &[String]) -> Result<Labels, ClientError> {
    let mut out = Labels::new();
    for p in pairs {
        let (k, v) = p
            .split_once('=')
            .ok_or_else(|| usage(format!("--label wants k=v, got `{p}`")))?;
        out.insert(k.to_string(), v.to_string());
    }
    Ok(out)
}

fn parse_data(d: &Option<String>) -> Result<Option<Value>, ClientError> {
    d.as_ref()
        .map(|s| serde_json::from_str(s).map_err(|e| usage(format!("--data is not JSON: {e}"))))
        .transpose()
}

fn message(text: &str, m: &MsgArgs) -> Result<PostMessage, ClientError> {
    Ok(PostMessage {
        text: text.to_string(),
        labels: parse_labels(&m.labels)?,
        data: parse_data(&m.data)?,
    })
}

fn ms(d: Option<Duration>) -> Option<i64> {
    d.map(|d| d.as_millis() as i64)
}

/// `thread=<id>` for an id, else `channel=<selector>`.
fn target_param(t: &str) -> (&'static str, String) {
    if looks_like_ulid(t) {
        ("thread", t.to_string())
    } else {
        ("channel", t.to_string())
    }
}

/// Old command names, rewritten to the new shape for 0.5 only (26.11
/// decision 2), each with a one-line note. Delete this in 0.6.
fn old_names(mut args: Vec<String>, quiet: bool) -> Vec<String> {
    // The command is the first word that is not a global flag or its value.
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--as" | "--idempotency-key" | "--claim" => i += 2,
            a if a.starts_with('-') => i += 1,
            _ => break,
        }
    }
    let Some(old) = args.get(i).cloned() else {
        return args;
    };
    let next = args.get(i + 1).cloned().unwrap_or_default();
    let (take, new): (usize, Vec<&str>) = match old.as_str() {
        "tasks" => (1, vec!["task"]),
        "channels" => (1, vec!["channel", "list"]),
        "read" | "reply" | "progress" => (1, vec!["task", old.as_str()]),
        "inspect" => (1, vec!["board", "open"]),
        "token" => (1, vec!["board", "token"]),
        "stats" => (1, vec!["board", "stats"]),
        "export" => (1, vec!["board", "export"]),
        "serve" if next == "status" => (2, vec!["board", "status"]),
        "serve" if next == "stop" => (2, vec!["board", "down"]),
        "serve" => {
            let detach = args.iter().any(|a| a == "--detach");
            args.retain(|a| a != "--detach");
            let import = args.iter().position(|a| a == "--import");
            if let Some(j) = import {
                args.remove(j);
            }
            let mut new = match import {
                Some(_) => vec!["board", "import"],
                None => vec!["board", "up"],
            };
            if !detach {
                new.push("--foreground");
            }
            (1, new)
        }
        "skill" if next.is_empty() || next.starts_with('-') => (1, vec!["skill", "list"]),
        "skill" if !matches!(next.as_str(), "list" | "show" | "install" | "help") => {
            (1, vec!["skill", "show"])
        }
        "post" => {
            out::complain(
                out::Mark::Fail,
                "`cork post` is gone: the board holds tasks",
            );
            eprintln!(
                "  Create one with `cork task create`, or reply on one with `cork task reply`."
            );
            std::process::exit(2);
        }
        "workers" => {
            out::complain(out::Mark::Fail, "`cork workers` is gone");
            eprintln!("  It is `cork team` now.");
            std::process::exit(2);
        }
        _ => return args,
    };
    let was = args[i..i + take].join(" ");
    let now = new.join(" ");
    if !quiet {
        out::warn(
            &format!("`cork {was}` is now `cork {now}`"),
            Some("The old name goes after 0.5."),
        );
    }
    let new: Vec<String> = new.into_iter().map(String::from).collect();
    args.splice(i..i + take, new);
    args
}

fn main() {
    let cli = match Cli::try_parse_from(old_names(std::env::args().collect(), false)) {
        Ok(cli) => cli,
        Err(e) => std::process::exit(usage_error(e)),
    };
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let code = rt.block_on(dispatch(cli));
    // Do not wait for stray blocking tasks (such as a stdin read).
    rt.shutdown_timeout(Duration::from_millis(100));
    std::process::exit(code);
}

async fn dispatch(cli: Cli) -> i32 {
    match main_inner(cli).await {
        Ok(code) => code,
        Err(e) if e.code == "not_found" => {
            out::error(&format!(
                "{}; check the id with `cork task list`",
                e.message
            ));
            e.exit_code()
        }
        Err(e) => {
            out::error(&e.message);
            e.exit_code()
        }
    }
}

/// A command line clap could not read, in the same style as every other
/// error: what was wrong, then where to look. Help and version print as
/// clap writes them.
fn usage_error(e: clap::Error) -> i32 {
    use clap::error::ErrorKind;
    if matches!(
        e.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    ) {
        e.exit();
    }
    let text = e.render().to_string();
    let mut what = String::new();
    let mut tips = Vec::new();
    let mut help = "cork --help".to_string();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(tip) = l.strip_prefix("tip: ") {
            tips.push(out::capital(tip));
        } else if let Some(usage) = l.strip_prefix("Usage: ") {
            let words: Vec<&str> = usage
                .split_whitespace()
                .take_while(|w| !w.starts_with(['[', '<', '-']))
                .collect();
            help = format!("{} --help", words.join(" "));
        } else if l.starts_with("For more information") {
        } else if what.is_empty() {
            what = l.trim_start_matches("error: ").to_string();
        } else {
            // A list under the first line, such as the missing arguments.
            let sep = if what.ends_with(':') { " " } else { ", " };
            what = format!("{what}{sep}{l}");
        }
    }
    // Clap's wording, in Cork's plainer words.
    what = what
        .replace(
            "the following required arguments were not provided:",
            "missing",
        )
        .replace("unrecognized subcommand", "unknown command")
        .replace("unexpected argument", "unknown argument");
    if let Some(w) = what.strip_suffix(" found") {
        what = w.to_string();
    }
    out::complain(out::Mark::Fail, &what);
    for t in tips {
        eprintln!("  {t}");
    }
    eprintln!("  See `{help}`");
    2
}

fn internal(e: impl std::fmt::Display) -> ClientError {
    ClientError::new("internal", e.to_string())
}

async fn main_inner(cli: Cli) -> Result<i32, ClientError> {
    let home = home::cork_home();
    // Commands that do not talk to a daemon.
    match &cli.cmd {
        Cmd::Skill { cmd } => return skill_cmd(cmd, cli.json),
        Cmd::Init { here, force, .. } => {
            if *here {
                let dir = std::env::current_dir().map_err(internal)?;
                return init::init_here(&dir, *force);
            }
            return init::init(&home, *force);
        }
        Cmd::Projects {
            action: Some(ProjectsCmd::Add { .. } | ProjectsCmd::Remove { .. }),
        } => {
            return Err(usage(
                "`cork projects add` and `remove` are gone (24): a folder is a project when you \
                 start its team there. Run `cork team up` in the folder.",
            ));
        }
        Cmd::Board {
            cmd: BoardCmd::Status,
        } => return board_status(&home, cli.profile.clone(), cli.json).await,
        Cmd::Board {
            cmd: BoardCmd::Down,
        } => return daemon::stop(&home).await,
        Cmd::Board {
            cmd: BoardCmd::Up { s } | BoardCmd::Import { s, .. },
        } if !s.foreground => return daemon::detach(&home).await,
        Cmd::Board {
            cmd: c @ (BoardCmd::Up { .. } | BoardCmd::Import { .. }),
        } => {
            let (s, import) = match c {
                BoardCmd::Up { s } => (s, None),
                BoardCmd::Import { file, s } => (s, Some(file.clone())),
                _ => unreachable!(),
            };
            serve::serve(serve::ServeOpts {
                home: home.clone(),
                port: s.port,
                db: s.db.clone().unwrap_or_else(|| home.join("cork.db")),
                full_sync: s.sync == "full",
                import,
                metrics_channels: !s.no_metrics_channels,
            })
            .await
            .map_err(|e| ClientError::new("internal", e))?;
            return Ok(0);
        }
        Cmd::Board {
            cmd: BoardCmd::Token {
                cmd: TokenCmd::Rotate,
            },
        } => {
            serve::rotate(&home).map_err(|e| ClientError::new("internal", e))?;
            out::headline(
                out::Mark::Ok,
                &format!(
                    "rotated the token in {}",
                    out::tilde(&home::daemon_file(&home))
                ),
            );
            return Ok(0);
        }
        Cmd::Debug {
            cmd: DebugCmd::Rebuild { db },
        } => {
            let diff = serve::rebuild(db)
                .await
                .map_err(|e| ClientError::new("internal", e))?;
            if diff.is_empty() {
                out::headline(out::Mark::Ok, "projections match the log");
                return Ok(0);
            }
            out::headline(out::Mark::Fail, "projections differ from the log");
            println!();
            for l in &diff {
                println!("  {l}");
            }
            return Ok(1);
        }
        Cmd::Team { cmd } if team::refused_for_agents(cmd) => {
            return Err(usage(
                "an agent running a task cannot start, scale or stop a team; ask the person (24.12)",
            ));
        }
        Cmd::Team {
            cmd:
                WorkersCmd::Up {
                    config: Some(config),
                    foreground,
                    ..
                },
        } => return workers::up(&home, Some(config), *foreground).await,
        Cmd::Team {
            cmd:
                WorkersCmd::Up {
                    name,
                    config: None,
                    foreground,
                    ..
                },
        } => return team::up(&home, name.as_deref(), *foreground).await,
        Cmd::Team {
            cmd: WorkersCmd::Watch { pick },
        } => {
            return team::watch(
                &home,
                pick.project.as_deref(),
                pick.fleet.as_deref(),
                pick.config.as_deref(),
                cli.json,
            )
            .await;
        }
        Cmd::Team {
            cmd: WorkersCmd::List,
        } => return team::list(&home, cli.json),
        Cmd::Team {
            cmd:
                c @ (WorkersCmd::Status { .. }
                | WorkersCmd::Metrics { .. }
                | WorkersCmd::Scale { .. }
                | WorkersCmd::Drain { .. }
                | WorkersCmd::Reload { .. }
                | WorkersCmd::Down { .. }),
        } => {
            let (pick, req) = match c {
                WorkersCmd::Status { pick } => (pick, serde_json::json!({"op": "status"})),
                WorkersCmd::Metrics { pick } => (pick, serde_json::json!({"op": "metrics"})),
                WorkersCmd::Scale { pool, count, pick } => (
                    pick,
                    serde_json::json!({"op": "scale", "pool": pool, "count": count}),
                ),
                WorkersCmd::Drain { pool, pick } => {
                    (pick, serde_json::json!({"op": "drain", "pool": pool}))
                }
                WorkersCmd::Reload { pick } => (pick, serde_json::json!({"op": "reload"})),
                WorkersCmd::Down { now, pick } => {
                    (pick, serde_json::json!({"op": "down", "now": now}))
                }
                _ => unreachable!(),
            };
            return workers::control(
                &home,
                pick.project.as_deref(),
                pick.fleet.as_deref(),
                pick.config.as_deref(),
                req,
                cli.json,
            )
            .await;
        }
        Cmd::Team {
            cmd: WorkersCmd::Keywords { files },
        } => {
            let l = workers::load(&home, files.models.as_deref(), files.config.as_deref())?;
            workers::keywords(&l, cli.json);
            return Ok(0);
        }
        Cmd::Team {
            cmd:
                WorkersCmd::Match {
                    task_id: None,
                    needs,
                    channel,
                    files,
                },
        } => {
            let l = workers::load(&home, files.models.as_deref(), files.config.as_deref())?;
            return workers::matches(&l, None, None, needs, channel.as_deref(), cli.json).await;
        }
        _ => {}
    }

    if let Cmd::Board {
        cmd:
            BoardCmd::Stats {
                a:
                    StatsArgs {
                        since,
                        channel,
                        labels,
                        feature,
                        by,
                        csv,
                        reasons,
                        file,
                        files,
                    },
            },
    } = &cli.cmd
    {
        let mut ls = vec![];
        for l in labels {
            let (k, v) = l
                .split_once('=')
                .ok_or_else(|| usage(format!("--label wants k=v, not `{l}`")))?;
            ls.push((k.to_string(), v.to_string()));
        }
        let o = stats::StatsOpts {
            since: *since,
            channel: channel.clone(),
            labels: ls,
            feature: feature.clone(),
            by: by.clone(),
            json: cli.json,
            csv: *csv,
            reasons: *reasons,
            file: file.clone(),
            models: files.models.clone(),
            config: files.config.clone(),
        };
        if file.is_some() {
            return stats::stats(&home, None, o).await;
        }
        let conn = Connect::from_env(cli.profile.clone());
        let client = home::connect(&conn).await?;
        return stats::stats(&home, Some(&client), o).await;
    }

    let conn = Connect::from_env(cli.profile.clone());
    let client = home::connect(&conn).await?;
    let key = cli.idempotency_key.as_deref();
    let json = cli.json;

    match cli.cmd {
        Cmd::Init { .. }
        | Cmd::Skill { .. }
        | Cmd::Projects {
            action: Some(ProjectsCmd::Add { .. } | ProjectsCmd::Remove { .. }),
        }
        | Cmd::Board {
            cmd:
                BoardCmd::Up { .. }
                | BoardCmd::Import { .. }
                | BoardCmd::Down
                | BoardCmd::Status
                | BoardCmd::Token { .. }
                | BoardCmd::Stats { .. },
        } => {
            unreachable!()
        }
        Cmd::Board {
            cmd: BoardCmd::Watch { after },
        } => {
            let w = watch::Watch {
                target: watch::Target::Board,
                after,
                timeout: None,
                forever: true,
                json,
            };
            return watch::watch(&client, w).await;
        }
        Cmd::Debug {
            cmd: DebugCmd::Rebuild { .. },
        }
        | Cmd::Team {
            cmd:
                WorkersCmd::Keywords { .. }
                | WorkersCmd::Match { task_id: None, .. }
                | WorkersCmd::Up { .. }
                | WorkersCmd::Watch { .. }
                | WorkersCmd::List
                | WorkersCmd::Status { .. }
                | WorkersCmd::Metrics { .. }
                | WorkersCmd::Scale { .. }
                | WorkersCmd::Drain { .. }
                | WorkersCmd::Reload { .. }
                | WorkersCmd::Down { .. },
        } => unreachable!(),
        Cmd::Team {
            cmd:
                WorkersCmd::Match {
                    task_id: Some(id),
                    files,
                    ..
                },
        } => {
            let l = workers::load(&home, files.models.as_deref(), files.config.as_deref())?;
            return workers::matches(&l, Some(&client), Some(&id), &[], None, json).await;
        }
        Cmd::Board {
            cmd: BoardCmd::Open { no_open, read_only },
        } => {
            let scope = if read_only { "read" } else { "operate" };
            let c: cork_api::SessionCode = serde_json::from_value(
                client
                    .post("/sessions", &serde_json::json!({ "scope": scope }), None)
                    .await?,
            )
            .map_err(internal)?;
            let url = format!("{}/ui/#code={}", home::display_url(client.origin()), c.code);
            let opened = !no_open && open_browser(&url);
            if json {
                print_json(&serde_json::json!({"url": url, "opened": opened}));
            } else if opened {
                out::headline(out::Mark::Ok, "opened the board in your browser");
            } else {
                println!("{url}");
                eprintln!("  Open that link within a minute; it works once.");
            }
        }
        Cmd::Whoami => {
            out::warn(
                "`cork whoami` is now part of `cork board status`",
                Some("The old name goes after 0.5."),
            );
            let w = client.whoami().await?;
            if json {
                print_json(&serde_json::to_value(&w).map_err(internal)?);
            } else {
                out::headline(out::Mark::Ok, &format!("you are {}", w.actor));
                println!();
                out::facts(&[("Board", w.board), ("Position", w.head.to_string())]);
            }
        }
        Cmd::Channel { cmd } => return channel_cmd(&client, &home, cmd, json).await,
        Cmd::Wait {
            target,
            labels,
            mentions,
            types,
            timeout,
        } => {
            out::warn(
                "`cork wait` becomes `cork channel watch` or `cork task watch`",
                Some("The old name goes after 0.5."),
            );
            return wait(&client, &target, &labels, mentions, &types, timeout, json).await;
        }
        Cmd::Tail {
            target,
            labels,
            types,
            after,
            from_start,
        } => {
            out::warn(
                "`cork tail` is now `cork channel watch --forever`",
                Some("The old name goes after 0.5."),
            );
            let mut p = vec![target_param(&target)];
            p.extend(labels.iter().map(|l| ("label", l.clone())));
            p.extend(types.iter().map(|t| ("type", t.clone())));
            let mut cursor = if from_start { Some(0) } else { after };
            loop {
                let mut q = p.clone();
                if let Some(c) = cursor {
                    q.push(("after", c.to_string()));
                }
                q.push(("wait_ms", DEFAULT_MAX_WAIT_MS.to_string()));
                let page = match client
                    .events(&q, Duration::from_millis(DEFAULT_MAX_WAIT_MS))
                    .await
                {
                    Ok(p) => p,
                    Err(e) if e.is_transient() => {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                        continue;
                    }
                    Err(e) => return Err(e),
                };
                for e in &page.events {
                    print_event(e, json);
                }
                cursor = Some(page.next_after);
            }
        }
        Cmd::Board {
            cmd: BoardCmd::Export { out },
        } => {
            let body = client.export().await?;
            match out {
                Some(path) => {
                    let n = body.lines().count();
                    std::fs::write(&path, body).map_err(internal)?;
                    out::headline(
                        out::Mark::Ok,
                        &format!(
                            "exported {} to {}",
                            out::plural(n, "event"),
                            out::tilde(&path)
                        ),
                    );
                }
                None => print!("{body}"),
            }
        }
        Cmd::Debug {
            cmd:
                DebugCmd::Export {
                    channel,
                    thread,
                    after,
                },
        } => {
            let mut p = vec![];
            if let Some(c) = channel {
                p.push(("channel", c));
            }
            if let Some(t) = thread {
                p.push(("thread", t));
            }
            let mut cursor = after;
            let head = client.whoami().await?.head;
            while cursor < head {
                let mut q = p.clone();
                q.push(("after", cursor.to_string()));
                q.push(("limit", "1000".into()));
                let page = client.events(&q, Duration::ZERO).await?;
                for e in &page.events {
                    println!("{}", serde_json::to_string(e).map_err(internal)?);
                }
                if page.next_after <= cursor {
                    break;
                }
                cursor = page.next_after;
            }
        }
        Cmd::Task { cmd } => return tasks(conn, client, cmd, cli.claim_id, key, json).await,
        Cmd::Projects {
            action: Some(ProjectsCmd::Prune { older }),
        } => return prune(&home, &client, older, json).await,
        Cmd::Projects { action: None } => return projects_list(&home, &client, json).await,
    }
    Ok(0)
}

async fn wait(
    client: &Client,
    target: &str,
    labels: &[String],
    mentions: bool,
    types: &[String],
    timeout: Duration,
    json: bool,
) -> Result<i32, ClientError> {
    let mut p = vec![target_param(target)];
    // A wait is for messages, except a wait on a task state such as
    // `board.task=completed`, which matches the task's own events, or a
    // wait on event types named with --type (HANDOFF 17.1).
    if !types.is_empty() {
        p.extend(types.iter().map(|t| ("type", t.clone())));
    } else if !labels.iter().any(|l| l.starts_with("board.task=")) {
        p.push(("type", cork_core::message::MESSAGE_POSTED.to_string()));
    }
    p.extend(labels.iter().map(|l| ("label", l.clone())));
    if mentions {
        p.push(("mentions", "true".into()));
    }
    let deadline = Instant::now() + timeout;
    let mut cursor: Option<u64> = None;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(4);
        }
        let wait = left.min(Duration::from_millis(DEFAULT_MAX_WAIT_MS));
        let mut q = p.clone();
        if let Some(c) = cursor {
            q.push(("after", c.to_string()));
        }
        q.push(("wait_ms", wait.as_millis().to_string()));
        q.push(("limit", "1".into()));
        let page = match client.events(&q, wait).await {
            Ok(p) => p,
            Err(e) if e.is_transient() => {
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            }
            Err(e) => return Err(e),
        };
        if let Some(e) = page.events.first() {
            if json {
                print_json(&serde_json::to_value(e).map_err(internal)?);
            } else {
                print_event(e, false);
            }
            return Ok(0);
        }
        cursor = Some(page.next_after);
    }
}

/// The handle claims are filed under, and the board they belong to (8.3).
async fn claim_scope(client: &Client) -> Result<(String, String), ClientError> {
    let w = client.whoami().await?;
    Ok((w.board_id, w.profile.unwrap_or(w.person)))
}

async fn tasks(
    conn: Connect,
    client: Client,
    cmd: TaskCmd,
    claim_flag: Option<String>,
    key: Option<&str>,
    json: bool,
) -> Result<i32, ClientError> {
    let home = conn.home.clone();
    match cmd {
        TaskCmd::Read { id } => {
            if !looks_like_ulid(&id) {
                return Err(usage(format!(
                    "`{id}` is not a task id; to follow a channel, run `cork channel watch {id}`"
                )));
            }
            let v = client.thread(&id).await?;
            if json {
                print_json(&v);
            } else {
                let t: ThreadOut = serde_json::from_value(v).map_err(internal)?;
                let state = t.task.as_ref().map_or("message", |k| k.state.as_str());
                out::headline(
                    out::state_mark(state),
                    &format!("{}  {state}", out::short(&t.root.message.text, 60)),
                );
                println!();
                print_message(&t.root);
                for r in &t.replies {
                    print_message(r);
                }
            }
        }
        TaskCmd::Reply { id, text, m } => {
            let v = client.reply(&id, &message(&text, &m)?, key).await?;
            print_id(&v, json);
        }
        TaskCmd::Progress { text, data } => {
            let task = std::env::var("CORK_TASK")
                .ok()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| usage("progress runs inside `task run`, which sets CORK_TASK"))?;
            let m = PostMessage {
                text,
                labels: Labels::new(),
                data: parse_data(&data)?,
            };
            let v = client.reply(&task, &m, key).await?;
            print_id(&v, json);
        }
        TaskCmd::Watch { id, w } => {
            return watch::watch(&client, w.watch(watch::Target::Task(id), json)).await;
        }
        TaskCmd::List {
            selector,
            state,
            labels,
            waiting_on,
            stuck,
        } => {
            let mut p = vec![];
            if let Some(s) = selector {
                p.push(("channel", s));
            }
            if let Some(s) = state {
                p.push(("state", s));
            }
            if let Some(id) = waiting_on {
                p.push(("waiting_on", id));
            }
            if stuck {
                p.push(("stuck", "true".to_string()));
            }
            p.extend(labels.into_iter().map(|l| ("label", l)));
            let v = client.get(&format!("/tasks{}", query(&p))).await?;
            if json {
                print_json(&v);
            } else {
                let page: TasksPage = serde_json::from_value(v).map_err(internal)?;
                if page.tasks.is_empty() {
                    out::headline(out::Mark::Stopped, "no tasks");
                    return Ok(0);
                }
                let rows: Vec<Vec<String>> = page
                    .tasks
                    .iter()
                    .map(|t| {
                        let state = if t.stuck {
                            "waiting (stuck)".to_string()
                        } else {
                            t.task.state.as_str().to_string()
                        };
                        let holder = t.task.claim.as_ref().map(|c| c.holder.to_string());
                        vec![
                            t.task.id.clone(),
                            state,
                            t.task.channel.clone(),
                            holder.unwrap_or_default(),
                        ]
                    })
                    .collect();
                out::table(&["TASK", "STATE", "CHANNEL", "HELD BY"], &rows);
            }
        }
        TaskCmd::Show { id, at } => {
            let path = match at {
                Some(a) => format!("/tasks/{id}?at={a}"),
                None => format!("/tasks/{id}"),
            };
            let v = client.get(&path).await?;
            if json {
                print_json(&v);
            } else {
                let t: TaskOut = serde_json::from_value(v).map_err(internal)?;
                print_task(&t);
            }
        }
        TaskCmd::History { id } => {
            let v = client.history(&id).await?;
            if json {
                print_json(&v);
            } else {
                let h: HistoryOut = serde_json::from_value(v).map_err(internal)?;
                let rows: Vec<Vec<String>> = h
                    .events
                    .iter()
                    .map(|e| {
                        vec![
                            out::stamp(e.at),
                            e.event_type.clone(),
                            e.actor.clone(),
                            e.data["claim_id"].as_str().unwrap_or("").to_string(),
                        ]
                    })
                    .collect();
                out::table(&["WHEN", "EVENT", "WHO", "CLAIM"], &rows);
            }
        }
        TaskCmd::Create {
            channel,
            text,
            file,
            m,
            lease,
            max_attempts,
            assignee,
            needs,
            models,
            after,
            replaces,
        } => {
            let (channel, filled) = projects::full_channel(&home, &client, &channel).await?;
            if !filled && !json && matches!(channel.split('/').next(), Some("work")) {
                out::warn(
                    &format!("{channel} belongs to no project, so no team will take it"),
                    Some(&format!(
                        "Post from a project's folder, or name the channel in full: <project>/{channel}"
                    )),
                );
            }
            if let Some(file) = file {
                return create_plan(
                    &client,
                    &home,
                    &channel,
                    &file,
                    models.as_deref(),
                    key,
                    json,
                )
                .await;
            }
            let mut labels = parse_labels(&m.labels)?;
            if !needs.is_empty() {
                let l = workers::load(&home, models.as_deref(), None)?;
                labels.extend(workers::needs_labels(&l.catalog, &needs)?);
            }
            let req = CreateTaskReq {
                channel,
                text: text.unwrap_or_default(),
                labels,
                data: parse_data(&m.data)?,
                lease_ms: ms(lease),
                max_attempts,
                assignee,
                depends_on: after,
                replaces,
            };
            let v = client.create_task(&req, key).await?;
            if json {
                print_json(&v);
            } else {
                let waits = v["task"]["state"] == "waiting";
                out::headline(
                    out::Mark::Ok,
                    &format!(
                        "posted {} to {}",
                        v["task"]["id"].as_str().unwrap_or(""),
                        v["task"]["channel"].as_str().unwrap_or("")
                    ),
                );
                if waits {
                    println!();
                    out::facts(&[("Waits", "for the tasks it comes after".into())]);
                }
            }
        }
        TaskCmd::Claim { id, r, lease } => {
            let req = claim_req(id, &r, ms(lease))?;
            let v = client.claim_raw(&req, key).await?;
            let c: ClaimOut = serde_json::from_value(v.clone()).map_err(internal)?;
            let code = match c.outcome {
                ClaimOutcome::Claimed => 0,
                ClaimOutcome::NothingReady => 3,
                ClaimOutcome::Timeout => 4,
            };
            if let (Some(task), Some(claim_id)) = (&c.task, &c.claim_id) {
                let (board, handle) = claim_scope(&client).await?;
                home::save_claim(
                    &home,
                    &board,
                    &handle,
                    &home::ClaimFile {
                        task_id: task.id.clone(),
                        claim_id: claim_id.clone(),
                    },
                )
                .map_err(internal)?;
            }
            if json {
                print_json(&v);
            } else if let Some(task) = &c.task {
                out::headline(out::Mark::Ok, &format!("claimed {}", task.id));
                println!();
                let mut facts = vec![("Channel", task.channel.clone())];
                if let Some(root) = &c.root {
                    facts.push(("Text", out::short(&root.text, 80)));
                }
                out::facts(&facts);
            } else {
                out::complain(
                    out::Mark::Stopped,
                    if code == 3 {
                        "nothing ready"
                    } else {
                        "nothing became ready before the wait ended"
                    },
                );
            }
            return Ok(code);
        }
        TaskCmd::Renew { id } => {
            return settle(
                &home,
                &client,
                &id,
                "renew",
                SettleReq::default(),
                claim_flag,
                key,
                json,
            )
            .await;
        }
        TaskCmd::Complete { id, result } => {
            let req = SettleReq {
                result,
                ..Default::default()
            };
            return settle(&home, &client, &id, "complete", req, claim_flag, key, json).await;
        }
        TaskCmd::Fail { id, reason } => {
            let req = SettleReq {
                reason: Some(reason),
                ..Default::default()
            };
            return settle(&home, &client, &id, "fail", req, claim_flag, key, json).await;
        }
        TaskCmd::Release { id } => {
            return settle(
                &home,
                &client,
                &id,
                "release",
                SettleReq::default(),
                claim_flag,
                key,
                json,
            )
            .await;
        }
        TaskCmd::Block {
            id,
            question,
            options,
        } => {
            let req = SettleReq {
                question: Some(question),
                options,
                ..Default::default()
            };
            return settle(&home, &client, &id, "block", req, claim_flag, key, json).await;
        }
        TaskCmd::Unblock { id, note } => {
            let req = SettleReq {
                note,
                ..Default::default()
            };
            return unclaimed(&client, &id, "unblock", req, key, json).await;
        }
        TaskCmd::Cancel { id, reason } => {
            let req = SettleReq {
                reason,
                ..Default::default()
            };
            return unclaimed(&client, &id, "cancel", req, key, json).await;
        }
        TaskCmd::Reopen { id } => {
            return unclaimed(&client, &id, "reopen", SettleReq::default(), key, json).await;
        }
        TaskCmd::Escalate {
            id,
            needs,
            max,
            files,
        } => {
            let l = workers::load(&home, files.models.as_deref(), files.config.as_deref())?;
            return escalate::escalate(&client, &l, &id, &needs, max, json).await;
        }
        TaskCmd::Run {
            id,
            r,
            lease,
            looping,
            max_runtime,
            usage: usage_parser,
            skill,
            folder,
            project,
            command,
        } => {
            let target = match (id, &r.ready) {
                (Some(id), None) => run::Target::Id(id),
                (None, Some(sel)) => run::Target::Ready {
                    channel: sel.clone(),
                    labels: r.labels.clone(),
                    from: r.from.clone(),
                    wait_ms: r.wait.map(|w| w.as_millis() as u64).unwrap_or(0),
                },
                _ => return Err(usage("tasks run takes a task id or --ready <selector>")),
            };
            let command = run::parse_command(&command)?;
            return Ok(run::run(
                conn,
                client,
                run::RunOpts {
                    target,
                    lease_ms: ms(lease),
                    looping,
                    max_runtime,
                    command,
                    json,
                    usage: usage_parser,
                    skill,
                    home: home.clone(),
                    team_folder: project.zip(folder),
                },
            )
            .await);
        }
    }
    Ok(0)
}

fn claim_req(
    id: Option<String>,
    r: &ReadyArgs,
    lease_ms: Option<i64>,
) -> Result<ClaimReq, ClientError> {
    match (id, &r.ready) {
        (Some(id), None) => Ok(ClaimReq {
            task_id: Some(id),
            lease_ms,
            ..Default::default()
        }),
        (None, Some(sel)) => Ok(ClaimReq {
            channel: Some(sel.clone()),
            labels: r.labels.clone(),
            from: r.from.clone(),
            wait_ms: r.wait.map(|w| w.as_millis() as u64),
            lease_ms,
            ..Default::default()
        }),
        _ => Err(usage("tasks claim takes a task id or --ready <selector>")),
    }
}

/// A settle that needs our claim: from `--claim`/`CORK_CLAIM`, else the
/// claim file. With neither, send nothing (8.3).
#[allow(clippy::too_many_arguments)]
async fn settle(
    home: &std::path::Path,
    client: &Client,
    id: &str,
    op: &str,
    mut req: SettleReq,
    claim_flag: Option<String>,
    key: Option<&str>,
    json: bool,
) -> Result<i32, ClientError> {
    let (board, handle) = claim_scope(client).await?;
    let claim = match claim_flag.filter(|c| !c.is_empty()) {
        Some(c) => c,
        None => match home::load_claim(home, &board, &handle, id) {
            Some(f) => f.claim_id,
            None => {
                return Err(ClientError::new(
                    "claim_not_held",
                    format!(
                        "{handle} holds no stored claim on {id}; pass --claim <id> or set CORK_CLAIM"
                    ),
                ));
            }
        },
    };
    req.claim_id = claim;
    match client.settle(id, op, &req, key).await {
        Ok(v) => {
            if op != "renew" {
                home::remove_claim(home, &board, &handle, id);
            }
            print_settled(&v, json);
            Ok(0)
        }
        Err(e) => {
            if e.code == "claim_lost" {
                home::remove_claim(home, &board, &handle, id);
            }
            Err(e)
        }
    }
}

async fn unclaimed(
    client: &Client,
    id: &str,
    op: &str,
    req: SettleReq,
    key: Option<&str>,
    json: bool,
) -> Result<i32, ClientError> {
    let v = client.settle(id, op, &req, key).await?;
    print_settled(&v, json);
    Ok(0)
}

// ---------- output ----------

pub(crate) fn print_json(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn print_id(v: &Value, json: bool) {
    if json {
        print_json(v);
    } else {
        let m = if v["message"].is_object() {
            &v["message"]
        } else {
            v
        };
        out::headline(
            out::Mark::Ok,
            &format!("posted on {}", m["thread_id"].as_str().unwrap_or("")),
        );
    }
}

fn print_settled(v: &Value, json: bool) {
    if json {
        print_json(v);
    } else {
        let state = v["task"]["state"].as_str().unwrap_or("");
        let again = if v["replayed"].as_bool() == Some(true) {
            " (already done)"
        } else {
            ""
        };
        out::headline(
            out::state_mark(state),
            &format!(
                "{} is {state}{again}",
                v["task"]["id"].as_str().unwrap_or("")
            ),
        );
    }
}

/// `cork channel ...` (26.4): leading is a claim on a channel.
async fn channel_cmd(
    client: &Client,
    home: &std::path::Path,
    cmd: ChannelCmd,
    json: bool,
) -> Result<i32, ClientError> {
    let left =
        |l: &cork_core::lead::Lead, now: i64| out::ago(((l.expires_at - now).max(0) / 1000) as u64);
    let (op, channel, body) = match cmd {
        ChannelCmd::Watch { channel, w } => {
            let channel = projects::full_channel(home, client, &channel).await?.0;
            return watch::watch(client, w.watch(watch::Target::Channel(channel), json)).await;
        }
        ChannelCmd::List => {
            let v = client.get("/channels").await?;
            if json {
                print_json(&v);
                return Ok(0);
            }
            let c: ChannelsOut = serde_json::from_value(v).map_err(internal)?;
            let mut open: std::collections::BTreeMap<String, usize> = Default::default();
            for state in ["waiting", "ready", "claimed", "blocked"] {
                for t in watch::tasks(client, "**", Some(state)).await? {
                    *open.entry(t.channel).or_default() += 1;
                }
            }
            let mut seen = std::collections::BTreeSet::new();
            let mut rows = vec![];
            for ch in &c.channels {
                seen.insert(ch.path.clone());
                let lead = match &ch.lead {
                    Some(l) if l.channel == ch.path => l.holder.to_string(),
                    Some(l) => format!("{} (via {})", l.holder, l.channel),
                    None => String::new(),
                };
                let n = open.get(&ch.path).copied().unwrap_or(0);
                rows.push(vec![ch.path.clone(), n.to_string(), lead]);
            }
            for l in c.leads.iter().filter(|l| !seen.contains(&l.channel)) {
                rows.push(vec![l.channel.clone(), "0".into(), l.holder.to_string()]);
            }
            if rows.is_empty() {
                out::headline(out::Mark::Stopped, "no channels yet");
            } else {
                out::table(&["CHANNEL", "OPEN", "LED BY"], &rows);
            }
            return Ok(0);
        }
        ChannelCmd::Show { channel } => {
            let channel = projects::full_channel(home, client, &channel).await?.0;
            let tasks = watch::tasks(client, &format!("{channel}/"), None).await?;
            let c: ChannelsOut =
                serde_json::from_value(client.get("/channels").await?).map_err(internal)?;
            let now = client.whoami().await?.now;
            let lead = c.leads.into_iter().find(|l| {
                l.live(now)
                    && (l.channel == channel
                        || channel.starts_with(&format!("{}/", l.channel))
                        || l.channel.starts_with(&format!("{channel}/")))
            });
            let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
            for t in &tasks {
                if t.replaced_by.is_none() {
                    *counts.entry(t.state.as_str()).or_default() += 1;
                }
            }
            if json {
                print_json(&serde_json::json!({
                    "channel": channel, "lead": lead, "tasks": counts,
                }));
                return Ok(0);
            }
            out::headline(out::Mark::Running, &channel);
            println!();
            let lead = match &lead {
                Some(l) => format!("{}, for {} more", l.holder, left(l, now)),
                None => "nobody".into(),
            };
            let tasks = if counts.is_empty() {
                "none".to_string()
            } else {
                counts
                    .iter()
                    .map(|(state, n)| format!("{n} {state}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            out::facts(&[("Led by", lead), ("Tasks", tasks)]);
            return Ok(0);
        }
        ChannelCmd::Claim {
            channel,
            lease,
            take,
        } => (
            "claim",
            channel,
            LeadReq {
                lease_ms: Some(lease.as_millis() as i64),
                take,
            },
        ),
        ChannelCmd::Renew { channel, lease } => (
            "renew",
            channel,
            LeadReq {
                lease_ms: Some(lease.as_millis() as i64),
                take: false,
            },
        ),
        ChannelCmd::Release { channel } => ("release", channel, LeadReq::default()),
    };
    let channel = projects::full_channel(home, client, &channel).await?.0;
    let v = client
        .post(
            &format!("/channels/{}/{op}", cork_client::segment(&channel)),
            &body,
            None,
        )
        .await?;
    if json {
        print_json(&v);
        return Ok(0);
    }
    let o: LeadOut = serde_json::from_value(v).map_err(internal)?;
    match (&o.lead, op) {
        (_, "release") if o.released != Some(false) => {
            out::headline(out::Mark::Ok, &format!("you no longer lead {}", o.channel))
        }
        (Some(l), "release") => out::headline(
            out::Mark::Stopped,
            &format!(
                "nothing to release: {} leads {}, not you",
                l.holder, o.channel
            ),
        ),
        (None, "release") => out::headline(
            out::Mark::Stopped,
            &format!("nothing to release: nobody leads {}", o.channel),
        ),
        (Some(l), _) => out::headline(
            out::Mark::Ok,
            &format!("{} leads {} for {}", l.holder, o.channel, left(l, o.now)),
        ),
        (None, _) => out::headline(out::Mark::Stopped, &format!("nobody leads {}", o.channel)),
    }
    Ok(0)
}

/// One message of a task's thread: who and when, then the text.
fn print_message(m: &MessageOut) {
    let m = &m.message;
    let indent = if m.parent.is_some() { "    " } else { "  " };
    let labels: Vec<String> = m.labels.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let labels = if labels.is_empty() {
        String::new()
    } else {
        format!("  [{}]", labels.join(" "))
    };
    println!("{indent}{}  {}{labels}", out::stamp(m.at), m.actor);
    for line in m.text.lines() {
        println!("{indent}  {line}");
    }
    if let Some(d) = &m.data {
        println!("{indent}  data: {d}");
    }
    println!();
}

/// `cork task create <channel> --file plan.json`: one commit for the whole
/// plan. The file's `idempotency_key` is sent as the key, so resending the
/// same plan is a no-op.
async fn create_plan(
    client: &Client,
    home: &Path,
    channel: &str,
    file: &Path,
    models: Option<&Path>,
    key: Option<&str>,
    json: bool,
) -> Result<i32, ClientError> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| usage(format!("cannot read {}: {e}", file.display())))?;
    let mut plan: PlanReq = serde_json::from_str(&text)
        .map_err(|e| usage(format!("{} is not a plan: {e}", file.display())))?;
    let ch = plan.channel.get_or_insert_with(|| channel.to_string());
    *ch = projects::full_channel(home, client, ch).await?.0;
    if plan.tasks.iter().any(|t| !t.needs.is_empty()) {
        let l = workers::load(home, models, None)?;
        for t in &mut plan.tasks {
            let needs = std::mem::take(&mut t.needs);
            if !needs.is_empty() {
                t.labels.extend(workers::needs_labels(&l.catalog, &needs)?);
            }
        }
    }
    let key = key
        .map(str::to_string)
        .or_else(|| plan.idempotency_key.clone());
    let v = client.create_plan(&plan, key.as_deref()).await?;
    if json {
        print_json(&v);
    } else {
        let plan: PlanOut = serde_json::from_value(v).map_err(internal)?;
        out::headline(
            out::Mark::Ok,
            &format!(
                "posted {} to {}",
                out::plural(plan.tasks.len(), "task"),
                plan.tasks
                    .first()
                    .map_or("", |t| t.task.task.channel.as_str())
            ),
        );
        println!();
        let rows: Vec<Vec<String>> = plan
            .tasks
            .iter()
            .map(|t| {
                vec![
                    t.key.clone(),
                    t.task.task.id.clone(),
                    t.task.task.state.as_str().to_string(),
                ]
            })
            .collect();
        out::table(&["STEP", "TASK", "STATE"], &rows);
    }
    Ok(0)
}

fn print_task(t: &TaskOut) {
    let k = &t.task;
    let state = if t.stuck {
        "waiting (stuck)"
    } else {
        k.state.as_str()
    };
    out::headline(
        out::state_mark(k.state.as_str()),
        &format!("{}  {state}", out::short(&t.root.message.text, 60)),
    );
    println!();
    let mut facts = vec![
        ("Task", k.id.clone()),
        ("Channel", k.channel.clone()),
        ("Owner", k.owner.to_string()),
        ("Attempts", format!("{} of {}", k.attempts, k.max_attempts)),
    ];
    if let Some(c) = &k.claim {
        let left = ((c.expires_at - t.now).max(0) / 1000) as u64;
        facts.push((
            "Held by",
            format!("{}, for {} more", c.holder, out::ago(left)),
        ));
    }
    let with_state = |id: &str, state: &str| format!("{id} ({state})");
    if !t.dependencies.is_empty() {
        let deps: Vec<String> = t
            .dependencies
            .iter()
            .map(|d| {
                if d.head == d.task_id {
                    with_state(&d.task_id, d.state.as_str())
                } else {
                    format!("{} → {}", d.task_id, with_state(&d.head, d.state.as_str()))
                }
            })
            .collect();
        facts.push(("Waits for", deps.join(", ")));
    }
    if !t.dependents.is_empty() {
        let d: Vec<String> = t
            .dependents
            .iter()
            .map(|d| with_state(&d.task_id, d.state.as_str()))
            .collect();
        facts.push(("Needed by", d.join(", ")));
    }
    if let Some(r) = &k.replaces {
        facts.push(("Replaces", r.clone()));
    }
    if let Some(r) = &k.replaced_by {
        facts.push(("Replaced by", r.clone()));
    }
    if let Some(v) = &k.result {
        facts.push(("Result", out::short(v, 100)));
    }
    if let Some(v) = &k.reason {
        facts.push(("Reason", out::short(v, 100)));
    }
    if k.state == cork_core::TaskState::Blocked
        && let Some(q) = &k.question
    {
        facts.push(("Question", out::short(q, 100)));
    }
    out::facts(&facts);
    if t.root.message.text.lines().count() > 1 {
        println!();
        for line in t.root.message.text.lines() {
            println!("  {line}");
        }
    }
}

fn print_event(e: &EventOut, json: bool) {
    if json {
        println!("{}", serde_json::to_string(e).unwrap_or_default());
        return;
    }
    let what = match e.data["text"].as_str() {
        Some(t) => out::short(t, 100),
        None => out::short(&e.data.to_string(), 100),
    };
    let ch = e.channel.as_deref().unwrap_or("");
    println!(
        "{}  {}  {}  {ch}  {what}",
        out::clock(e.at),
        e.event_type,
        e.actor
    );
}

/// Open `url` with the system browser. False if there is none to run.
fn open_browser(url: &str) -> bool {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(cmd)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// `cork projects` (24.12): every project the board knows, and the team
/// running for each on this machine.
async fn projects_list(home: &Path, client: &Client, json: bool) -> Result<i32, ClientError> {
    let recs = projects::records(home);
    let mut names = projects::board_projects(client).await;
    names.extend(recs.keys().cloned());
    names.sort();
    names.dedup();
    let row = |n: &String| {
        let r = recs.get(n);
        let team = r.filter(|r| r.running()).and_then(|r| r.team.clone());
        (team, r.map(|r| r.folder.clone()))
    };
    if json {
        let list: Vec<Value> = names
            .iter()
            .map(|n| {
                let (team, folder) = row(n);
                serde_json::json!({"name": n, "team": team, "folder": folder})
            })
            .collect();
        print_json(&serde_json::json!({ "projects": list }));
    } else if names.is_empty() {
        out::headline(out::Mark::Stopped, "no projects yet");
        println!();
        out::facts(&[("Start one", "cork team up, in a project's folder".into())]);
    } else {
        let rows: Vec<Vec<String>> = names
            .iter()
            .map(|n| {
                let (team, folder) = row(n);
                vec![
                    n.clone(),
                    team.unwrap_or_default(),
                    folder.map(|f| out::tilde(&f)).unwrap_or_default(),
                ]
            })
            .collect();
        out::table(&["PROJECT", "TEAM RUNNING", "FOLDER"], &rows);
    }
    Ok(0)
}

/// `cork projects prune`: remove the copies of settled tasks.
async fn prune(
    home: &Path,
    client: &Client,
    older: Duration,
    json: bool,
) -> Result<i32, ClientError> {
    let mut removed = vec![];
    for c in projects::copies(home) {
        if c.age < older {
            continue;
        }
        let settled = match client.task(&c.task).await {
            Ok(v) => matches!(
                v["task"]["state"].as_str(),
                Some("completed" | "failed" | "canceled")
            ),
            Err(e) if e.code == "not_found" => true,
            Err(e) => return Err(e),
        };
        if !settled {
            continue;
        }
        match projects::remove_copy(&c) {
            Ok(()) => removed.push(c.path.display().to_string()),
            Err(e) => out::warn(
                &format!("could not remove {}: {e}", out::tilde(&c.path)),
                None,
            ),
        }
    }
    if json {
        print_json(&serde_json::json!({ "removed": removed }));
    } else {
        if removed.is_empty() {
            out::headline(out::Mark::Stopped, "nothing to prune");
        } else {
            out::headline(
                out::Mark::Ok,
                &format!(
                    "removed {} {}",
                    removed.len(),
                    if removed.len() == 1 { "copy" } else { "copies" }
                ),
            );
        }
    }
    Ok(0)
}
