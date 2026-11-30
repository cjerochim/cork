//! Getting started on one machine (HANDOFF 21.6): `cork init`, the daemon
//! in the background, `localhost` links, a fleet found in the current
//! folder, and `usage` under a fleet, with one fleet in the home for every
//! project (23). Only dummy `sh` commands run.

mod common;

use common::*;
use serde_json::Value;
use std::path::Path;
use std::process::{Child, Stdio};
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

/// `cork workers up` in `dir`, with no flags.
fn up_in(e: &Env, dir: &Path) -> Child {
    let log = std::fs::File::create(e.home().join("fleet.log")).unwrap();
    e.cmd()
        .current_dir(dir)
        .args(["workers", "up"])
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .stdin(Stdio::null())
        .spawn()
        .unwrap()
}

fn down(e: &Env, mut fleet: Child) {
    e.ok(&["workers", "down", "--now"]);
    wait_exit(&mut fleet, Duration::from_secs(15));
}

fn total(e: &Env) -> Value {
    e.json(&["stats"])["total"].clone()
}

fn close(v: &Value, want: f64) -> bool {
    v.as_f64().is_some_and(|x| (x - want).abs() < 1e-9)
}

#[test]
fn init_then_workers_up_runs_the_dummy_pool_with_no_flags() {
    let e = Env::new();
    let proj = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let dir = proj.path();

    // `cork init` writes the one fleet into the home, from any folder (23.3).
    let o = run_in(&e, elsewhere.path(), &["init"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    for f in ["workers.toml", "models.toml"] {
        assert!(e.home().join(f).is_file(), "{f} missing");
        assert!(!elsewhere.path().join(f).exists());
    }
    // No skill copies: pools name their skill and get it as $CORK_SKILL (22).
    assert!(!e.home().join("cork-skill.md").exists());
    let models = std::fs::read_to_string(e.home().join("models.toml")).unwrap();
    assert!(models.contains(r#"$(cat "$CORK_SKILL")"#));

    // It refuses to overwrite, names what is in the way, and writes nothing.
    std::fs::write(e.home().join("workers.toml"), "mine").unwrap();
    let o = run_in(&e, elsewhere.path(), &["init"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--force"));
    assert_eq!(
        std::fs::read_to_string(e.home().join("workers.toml")).unwrap(),
        "mine"
    );
    let o = run_in(&e, elsewhere.path(), &["init", "--force"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_ne!(
        std::fs::read_to_string(e.home().join("workers.toml")).unwrap(),
        "mine"
    );

    // Add the project, start the fleet from somewhere else, and post from
    // inside the project's folder.
    let o = run_in(&e, dir, &["projects", "add", "--name", "hello"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let fleet = up_in(&e, elsewhere.path());
    let ids: Vec<String> = (1..=3)
        .map(|i| {
            let o = run_in(
                &e,
                dir,
                &[
                    "--json",
                    "tasks",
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
    assert!(here.path().join("workers.toml").is_file());
    assert!(!e.home().join("workers.toml").exists());
    // The old flag still works, and means the home.
    let elsewhere = tempfile::tempdir().unwrap();
    let o = run_in(&e, elsewhere.path(), &["init", "--global"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(e.home().join("workers.toml").is_file());
    // Found from any folder, through the home.
    let o = run_in(&e, elsewhere.path(), &["workers", "keywords"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stdout).contains("general"));
}

#[test]
fn serve_detach_status_and_stop() {
    let e = Env::new();
    assert_eq!(e.run(&["serve", "status"]).status.code(), Some(1));
    // Stopping nothing is fine.
    e.ok(&["serve", "stop"]);

    let out = e.ok(&["serve", "--detach"]);
    assert!(out.contains("running on http://localhost:"), "{out}");
    assert_eq!(e.daemons().len(), 1);
    // A second --detach starts nothing.
    let again = e.ok(&["serve", "--detach"]);
    assert!(again.starts_with("already running"), "{again}");
    assert_eq!(e.daemons().len(), 1);

    let s = e.json(&["serve", "status"]);
    assert_eq!(s["running"], true);
    assert!(s["url"].as_str().unwrap().starts_with("http://localhost:"));
    assert!(s["pid"].as_u64().is_some());
    assert!(s["db"].as_str().unwrap().ends_with("cork.db"));

    let link = e.ok(&["inspect", "--no-open"]);
    assert!(link.starts_with("http://localhost:"), "{link}");
    // The daemon answers to localhost as well as 127.0.0.1.
    e.ok(&["tasks", "create", "work", "still here"]);

    let out = e.ok(&["serve", "stop"]);
    assert!(out.starts_with("stopped"), "{out}");
    until("the daemon to exit", Duration::from_secs(10), || {
        e.daemons().is_empty()
    });
    assert_eq!(e.run(&["serve", "status"]).status.code(), Some(1));
}

/// What `claude -p --output-format json` prints at the end, cut down.
const CLAUDE_JSON: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"made hello.txt","num_turns":3,"total_cost_usd":0.012,"usage":{"input_tokens":900,"output_tokens":80},"modelUsage":{"claude-haiku-4-5":{"inputTokens":900,"outputTokens":80,"costUSD":0.012}}}"#;

#[test]
fn a_fleet_model_with_usage_reports_claude_cost() {
    let e = Env::new();
    let proj = tempfile::tempdir().unwrap();
    let dir = proj.path();
    std::fs::write(dir.join("claude.json"), CLAUDE_JSON).unwrap();
    std::fs::write(
        dir.join("models.toml"),
        r#"
[model.fake-claude]
command = ["cat", "claude.json"]
usage = "claude-json"
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("workers.toml"),
        r#"
[fleet]
name = "usage"
models = "models.toml"

[pool.claude]
model = "fake-claude"
select = "work/"
cwd = "."
"#,
    )
    .unwrap();
    let fleet = up_in(&e, dir);
    let id = e.json(&["tasks", "create", "work", "Add hello.txt"])["task"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    e.wait_state(&id, "completed", Duration::from_secs(30));
    let shown = e.json(&["tasks", "show", &id]);
    assert_eq!(shown["task"]["result"], "made hello.txt", "{shown}");
    let t = total(&e);
    assert_eq!(t["usage"]["reported"], 1, "{t}");
    assert!(close(&t["chain_cost_usd"], 0.012), "{t}");
    down(&e, fleet);

    // An unknown parser is refused when the file is loaded.
    std::fs::write(
        dir.join("models.toml"),
        "[model.x]\ncommand = [\"true\"]\nusage = \"gpt-json\"\n",
    )
    .unwrap();
    let o = run_in(&e, dir, &["workers", "keywords"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&o.stderr)
            .contains("unknown usage parser `gpt-json`; known: claude-json"),
        "{o:?}"
    );
}
