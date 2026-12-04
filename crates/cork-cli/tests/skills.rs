//! Skills (HANDOFF 22): one way for every agent. A pool names its skill,
//! `cork task run` hands it over as `$CORK_SKILL`, and `cork skill` prints
//! the same text. Only dummy `sh` commands run, never a paid agent.

mod common;

use common::*;
use std::process::Stdio;
use std::time::{Duration, Instant};

/// Writes the skill's `name:` line and `$CORK_SKILL_NAME` as the result.
const SHOW: &str =
    r#"sed -n 2p "$CORK_SKILL" > "$CORK_RESULT"; echo "$CORK_SKILL_NAME" >> "$CORK_RESULT""#;

fn result(e: &Env, id: &str) -> String {
    e.json(&["task", "show", id])["task"]["result"]
        .as_str()
        .unwrap()
        .trim()
        .to_string()
}

fn create(e: &Env, channel: &str, text: &str) -> String {
    e.json(&["task", "create", channel, text])["task"]["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn tasks_run_hands_over_the_worker_skill_or_one_by_name() {
    let e = Env::new();
    let work = create(&e, "work", "a job");
    // `features` is an ordinary channel now (25): its tasks get the worker skill.
    let feature = create(&e, "features", "a feature");
    let other = create(&e, "work", "another job");

    e.ok(&["task", "run", &work, "--", "sh", "-c", SHOW]);
    assert_eq!(result(&e, &work), "name: cork\nworker");
    e.ok(&["task", "run", &feature, "--", "sh", "-c", SHOW]);
    assert_eq!(result(&e, &feature), "name: cork\nworker");
    // `client` is the lead skill's old name.
    e.ok(&[
        "task", "run", &other, "--skill", "client", "--", "sh", "-c", SHOW,
    ]);
    assert_eq!(result(&e, &other), "name: cork-lead\nlead");

    let o = e.run(&["task", "run", &other, "--skill", "leader", "--", "true"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("worker, lead"));
}

#[test]
fn the_file_is_the_text_cork_skill_prints() {
    let e = Env::new();
    let want = e.home().join("worker.md");
    std::fs::write(&want, e.run(&["skill", "show", "worker"]).stdout).unwrap();
    let id = create(&e, "work", "a job");
    let o = e
        .cmd()
        .env("WANT", &want)
        .args([
            "task",
            "run",
            &id,
            "--",
            "sh",
            "-c",
            r#"cmp "$CORK_SKILL" "$WANT""#,
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
}

#[test]
fn a_lead_pool_is_warned_about_and_a_lead_skill_on_a_pool_refused() {
    let e = Env::new();
    let models = format!("[model.dummy]\ncommand = [\"sh\", \"-c\", '''{SHOW}''']\ntier = 1\n");
    std::fs::write(e.home().join("models.toml"), models).unwrap();
    let config = e.home().join("fleet.toml");
    let fleet_file = r#"
[fleet]
name = "skills"
models = "models.toml"

[pool.work]
model = "dummy"
select = "work/"

[pool.lead]
model = "dummy"
select = "features/"
"#;
    std::fs::write(&config, format!("{fleet_file}skill = \"lead\"\n")).unwrap();
    let o = e.run(&["team", "up", "--config", config.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("no lead worker"), "{err}");

    std::fs::write(&config, fleet_file).unwrap();
    let log = e.home().join("fleet.log");
    let f = std::fs::File::create(&log).unwrap();
    let mut fleet = e
        .cmd()
        .args(["team", "up", "--foreground", "--config"])
        .arg(&config)
        .stdout(f.try_clone().unwrap())
        .stderr(f)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let text = wait_file_containing(&log, "no lead worker", Duration::from_secs(15));
    assert!(text.contains("pool `lead` takes features"), "{text}");
    let deadline = Instant::now() + Duration::from_secs(15);
    while e
        .run(&["team", "status", "--fleet", "skills"])
        .status
        .code()
        != Some(0)
    {
        assert!(Instant::now() < deadline, "fleet did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    // Every pool's agents get the worker skill.
    let work = create(&e, "work/api", "a job");
    let feature = create(&e, "features", "a feature");
    for id in [&work, &feature] {
        e.wait_state(id, "completed", Duration::from_secs(30));
        assert_eq!(result(&e, id), "name: cork\nworker");
    }
    e.ok(&["team", "down", "--now", "--fleet", "skills"]);
    wait_exit(&mut fleet, Duration::from_secs(15));
}

#[test]
fn an_old_skill_path_gets_a_warning() {
    let e = Env::new();
    std::fs::write(
        e.home().join("models.toml"),
        "[model.dummy]\ncommand = [\"sh\", \"-c\", 'cat cork-skill.md >/dev/null; true']\ntier = 1\n",
    )
    .unwrap();
    let config = e.home().join("old.toml");
    std::fs::write(
        &config,
        "[fleet]\nname = \"old\"\nmodels = \"models.toml\"\n[pool.a]\nmodel = \"dummy\"\nselect = \"work/\"\n",
    )
    .unwrap();
    let log = e.home().join("old.log");
    let f = std::fs::File::create(&log).unwrap();
    let mut fleet = e
        .cmd()
        .args(["team", "up", "--foreground", "--config"])
        .arg(&config)
        .stdout(f.try_clone().unwrap())
        .stderr(f)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let text = wait_file_containing(&log, "$CORK_SKILL", Duration::from_secs(15));
    assert!(
        text.contains("pool `a` reads its skill from a file"),
        "{text}"
    );
    // The warning is printed before the control socket exists, so wait for
    // the fleet to answer before stopping it, like the test above.
    let deadline = Instant::now() + Duration::from_secs(15);
    while e.run(&["team", "status", "--fleet", "old"]).status.code() != Some(0) {
        assert!(Instant::now() < deadline, "fleet did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    e.ok(&["team", "down", "--now", "--fleet", "old"]);
    wait_exit(&mut fleet, Duration::from_secs(15));
}

fn wait_file_containing(p: &std::path::Path, needle: &str, within: Duration) -> String {
    let deadline = Instant::now() + within;
    loop {
        let t = std::fs::read_to_string(p).unwrap_or_default();
        if t.contains(needle) {
            return t;
        }
        assert!(
            Instant::now() < deadline,
            "no `{needle}` in {}:\n{t}",
            p.display()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn cork_skill_lists_prints_and_installs_without_a_daemon() {
    let e = Env::new();
    let list = e.ok(&["skill", "list"]);
    for s in ["worker", "lead"] {
        assert!(list.contains(s), "{list}");
    }
    assert!(!list.contains("client"), "{list}");
    assert!(e.ok(&["skill", "show", "lead"]).contains("name: cork-lead"));
    // The old name still finds the lead skill, and says so.
    let o = e.run(&["skill", "show", "client"]);
    assert_eq!(o.stdout, e.run(&["skill", "show", "lead"]).stdout);
    assert!(String::from_utf8_lossy(&o.stderr).contains("now the lead skill"));
    let dir = tempfile::tempdir().unwrap();
    e.ok(&[
        "skill",
        "install",
        "lead",
        "--dir",
        dir.path().to_str().unwrap(),
    ]);
    let installed = std::fs::read_to_string(dir.path().join("cork-lead/SKILL.md")).unwrap();
    assert_eq!(
        installed.as_bytes(),
        e.run(&["skill", "show", "lead"]).stdout
    );
    assert!(e.daemons().is_empty(), "no daemon was started");
}
