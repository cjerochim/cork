//! Getting started on one machine (HANDOFF 21.6, 24): `cork init`, the
//! daemon in the background, `localhost` links, a team started in a
//! project's folder, and `usage` under a team. Only dummy `sh` commands run.

mod common;

use common::*;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn until(what: &str, within: Duration, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + within;
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn run_in(e: &Env, dir: &Path, args: &[&str]) -> std::process::Output {
    e.cmd().current_dir(dir).args(args).output().unwrap()
}

/// `cork team up` in `dir`, with no flags: it starts the team in the
/// background, says how to watch and stop it, and gives the terminal back.
fn up_in(e: &Env, dir: &Path) -> PathBuf {
    let o = run_in(e, dir, &["team", "up"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("running in the background"), "{out}");
    assert!(
        out.contains("cork team watch") && out.contains("cork team down"),
        "{out}"
    );
    assert!(run_in(e, dir, &["team", "status"]).status.success());
    dir.to_path_buf()
}

fn down(e: &Env, dir: PathBuf) {
    let o = run_in(e, &dir, &["team", "down", "--now"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    until("the team to stop", Duration::from_secs(15), || {
        !run_in(e, &dir, &["team", "status"]).status.success()
    });
}

fn total(e: &Env) -> Value {
    e.json(&["board", "stats"])["total"].clone()
}

fn close(v: &Value, want: f64) -> bool {
    v.as_f64().is_some_and(|x| (x - want).abs() < 1e-9)
}

#[test]
fn init_then_team_up_runs_the_dummy_team_with_no_flags() {
    let e = Env::new();
    let proj = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let dir = proj.path().join("Hello");
    std::fs::create_dir(&dir).unwrap();
    let dir = dir.as_path();

    // `cork init` writes one cork.toml into the home, from any folder (26.6).
    let o = run_in(&e, elsewhere.path(), &["init"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(e.home().join("cork.toml").is_file());
    assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
    for f in ["teams.toml", "models.toml"] {
        assert!(!e.home().join(f).exists(), "{f} written");
    }
    // No skill copies: pools name their skill and get it as $CORK_SKILL (22).
    assert!(!e.home().join("cork-skill.md").exists());
    let models = std::fs::read_to_string(e.home().join("cork.toml")).unwrap();
    assert!(models.contains(r#"$(cat "$CORK_SKILL")"#));

    // It refuses to overwrite, names what is in the way, and writes nothing.
    std::fs::write(e.home().join("cork.toml"), "mine").unwrap();
    let o = run_in(&e, elsewhere.path(), &["init"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--force"));
    assert_eq!(
        std::fs::read_to_string(e.home().join("cork.toml")).unwrap(),
        "mine"
    );
    let o = run_in(&e, elsewhere.path(), &["init", "--force"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_ne!(
        std::fs::read_to_string(e.home().join("cork.toml")).unwrap(),
        "mine"
    );

    // Start the folder's team there, and post from inside the folder. The
    // folder's name is the project's: nothing to register.
    let fleet = up_in(&e, dir);
    let ids: Vec<String> = (1..=3)
        .map(|i| {
            let o = run_in(
                &e,
                dir,
                &[
                    "--json",
                    "task",
                    "create",
                    "work",
                    &format!("Say hello {i}"),
                ],
            );
            assert_eq!(o.status.code(), Some(0), "{o:?}");
            let v: Value = serde_json::from_slice(&o.stdout).unwrap();
            assert_eq!(v["task"]["channel"], "hello/work");
            v["task"]["id"].as_str().unwrap().to_string()
        })
        .collect();
    for id in &ids {
        e.wait_state(id, "completed", Duration::from_secs(30));
    }
    let t = total(&e);
    assert_eq!(t["tasks"], 3);
    assert_eq!(t["usage"]["reported"], 3);
    assert!(close(&t["chain_cost_usd"], 0.03), "{t}");
    down(&e, fleet);
}

#[test]
fn init_here_writes_into_this_folder() {
    let e = Env::new();
    let here = tempfile::tempdir().unwrap();
    let o = run_in(&e, here.path(), &["init", "--here"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(here.path().join("cork.toml").is_file());
    assert!(!e.home().join("cork.toml").exists());
    // The old flag still works, and means the home.
    let elsewhere = tempfile::tempdir().unwrap();
    let o = run_in(&e, elsewhere.path(), &["init", "--global"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(e.home().join("cork.toml").is_file());
    // Found from any folder, through the home.
    let o = run_in(&e, elsewhere.path(), &["team", "keywords"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stdout).contains("general"));
}

#[test]
fn serve_detach_status_and_stop() {
    let e = Env::new();
    assert_eq!(e.run(&["board", "status"]).status.code(), Some(1));
    // Stopping nothing is fine.
    e.ok(&["board", "down"]);

    let out = e.ok(&["board", "up"]);
    assert!(out.contains("board is up at http://localhost:"), "{out}");
    assert_eq!(e.daemons().len(), 1);
    // A second --detach starts nothing.
    let again = e.ok(&["board", "up"]);
    assert!(again.contains("already up"), "{again}");
    assert_eq!(e.daemons().len(), 1);

    let s = e.json(&["board", "status"]);
    assert_eq!(s["running"], true);
    assert!(s["url"].as_str().unwrap().starts_with("http://localhost:"));
    assert!(s["pid"].as_u64().is_some());
    assert!(s["db"].as_str().unwrap().ends_with("cork.db"));

    let link = e.ok(&["board", "open", "--no-open"]);
    assert!(link.starts_with("http://localhost:"), "{link}");
    // The daemon answers to localhost as well as 127.0.0.1.
    e.post(&["task", "create", "jobs", "still here"]);

    let out = e.ok(&["board", "down"]);
    assert!(out.contains("board stopped"), "{out}");
    until("the daemon to exit", Duration::from_secs(10), || {
        e.daemons().is_empty()
    });
    assert_eq!(e.run(&["board", "status"]).status.code(), Some(1));
}

/// What `claude -p --output-format json` prints at the end, cut down.
const CLAUDE_JSON: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"made hello.txt","num_turns":3,"total_cost_usd":0.012,"usage":{"input_tokens":900,"output_tokens":80},"modelUsage":{"claude-haiku-4-5":{"inputTokens":900,"outputTokens":80,"costUSD":0.012}}}"#;

#[test]
fn a_team_model_with_usage_reports_claude_cost() {
    let e = Env::new();
    let proj = tempfile::tempdir().unwrap();
    let dir = proj.path().join("usage");
    std::fs::create_dir(&dir).unwrap();
    let dir = dir.as_path();
    std::fs::write(dir.join("claude.json"), CLAUDE_JSON).unwrap();
    // The project keeps its own team and model in its cork.toml (24.4).
    std::fs::write(
        dir.join("cork.toml"),
        r#"
default = "usage"

[model.fake-claude]
command = ["cat", "claude.json"]
usage = "claude-json"

[team.usage.pool.claude]
model = "fake-claude"
"#,
    )
    .unwrap();
    let fleet = up_in(&e, dir);
    let o = run_in(
        &e,
        dir,
        &["--json", "task", "create", "work", "Add hello.txt"],
    );
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["task"]["channel"], "usage/work");
    let id = v["task"]["id"].as_str().unwrap().to_string();
    e.wait_state(&id, "completed", Duration::from_secs(30));
    let shown = e.json(&["task", "show", &id]);
    assert_eq!(shown["task"]["result"], "made hello.txt", "{shown}");
    let t = total(&e);
    assert_eq!(t["usage"]["reported"], 1, "{t}");
    assert!(close(&t["chain_cost_usd"], 0.012), "{t}");
    down(&e, fleet);

    // An unknown parser is refused when the file is loaded.
    std::fs::write(
        dir.join("cork.toml"),
        "[model.x]\ncommand = [\"true\"]\nusage = \"gpt-json\"\n",
    )
    .unwrap();
    let o = run_in(&e, dir, &["team", "keywords"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&o.stderr)
            .contains("unknown usage parser `gpt-json`\n  Known: claude-json"),
        "{o:?}"
    );
}
