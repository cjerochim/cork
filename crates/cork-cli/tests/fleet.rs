//! Worker fleets end to end (HANDOFF 16.8): restarts, scaling, keyword
//! routing, two fleets on one board, crash loops, supervisor death and
//! reload. Every test runs the real `cork` binary against an unmodified
//! Milestone 1 daemon (item 12), with `sh` commands standing in for models.

mod common;

use common::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

/// Dummy models. Each prints its model name, so results show who did the work.
/// `$NAP` and `$FIRST_NAP` (on the first attempt only) slow them down.
const MODELS: &str = r#"
[keywords]
rust = "Rust"
typescript = "TypeScript"
docs = "Prose"
large-context = "Large files"

[aliases]
ts = "typescript"

[model.haiku]
command = ["sh", "-c", "[ \"$CORK_ATTEMPT\" = 1 ] && sleep ${FIRST_NAP:-0}; sleep ${NAP:-0.2}; echo $CORK_MODEL did it"]
tier = 1
cost = 1
keywords = ["typescript", "docs"]

[model.sonnet]
command = ["sh", "-c", "[ \"$CORK_ATTEMPT\" = 1 ] && sleep ${FIRST_NAP:-0}; sleep ${NAP:-0.2}; echo $CORK_MODEL did it"]
tier = 2
cost = 3
keywords = ["rust", "typescript", "docs", "large-context"]

[model.opus]
command = ["sh", "-c", "[ \"$CORK_ATTEMPT\" = 1 ] && sleep ${FIRST_NAP:-0}; sleep ${NAP:-0.2}; echo $CORK_MODEL did it"]
tier = 3
cost = 15
keywords = ["rust", "typescript", "docs", "large-context"]

[model.broken]
command = ["sh", "-c", "echo no such agent >&2; exit 3"]
"#;

struct Fleet {
    name: String,
    config: PathBuf,
    child: Child,
}

impl Fleet {
    fn up(e: &Env, name: &str, pools: &str) -> Self {
        std::fs::write(e.home().join("models.toml"), MODELS).unwrap();
        let config = e.home().join(format!("{name}.toml"));
        std::fs::write(
            &config,
            format!(
                "[fleet]\nname = \"{name}\"\nmodels = \"models.toml\"\nmax_workers = 20\n{pools}"
            ),
        )
        .unwrap();
        let log = std::fs::File::create(e.home().join(format!("{name}.log"))).unwrap();
        let child = e
            .cmd()
            .args(["workers", "up", "--config"])
            .arg(&config)
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let f = Fleet {
            name: name.into(),
            config,
            child,
        };
        let deadline = Instant::now() + Duration::from_secs(15);
        while e.run(&["workers", "status", "--fleet", name]).status.code() != Some(0) {
            assert!(
                Instant::now() < deadline,
                "fleet {name} did not start:\n{}",
                f.log(e)
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        f
    }

    fn log(&self, e: &Env) -> String {
        std::fs::read_to_string(e.home().join(format!("{}.log", self.name))).unwrap_or_default()
    }

    fn status(&self, e: &Env) -> Value {
        e.json(&["workers", "status", "--fleet", &self.name])
    }

    fn pool(&self, e: &Env, pool: &str) -> Value {
        self.status(e)["pools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["pool"] == pool)
            .cloned()
            .unwrap_or(Value::Null)
    }

    fn ctl(&self, e: &Env, args: &[&str]) -> String {
        let mut a = vec!["workers"];
        a.extend_from_slice(args);
        a.extend_from_slice(&["--fleet", &self.name]);
        e.ok(&a)
    }

    fn wait_exit(&mut self, within: Duration) -> i32 {
        wait_exit(&mut self.child, within)
    }
}

impl Drop for Fleet {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn until(what: &str, within: Duration, mut f: impl FnMut() -> bool) {
    let deadline = Instant::now() + within;
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn create(e: &Env, channel: &str, text: &str, extra: &[&str]) -> String {
    let mut a = vec!["tasks", "create", channel, text];
    a.extend_from_slice(extra);
    e.ok(&a)
}

fn history(e: &Env, id: &str) -> Vec<Value> {
    e.json(&["tasks", "history", id])["events"]
        .as_array()
        .unwrap()
        .clone()
}

fn count(h: &[Value], ty: &str) -> usize {
    h.iter().filter(|e| e["type"] == ty).count()
}

/// The profiles that claimed a task, in order.
fn claimers(h: &[Value]) -> Vec<String> {
    h.iter()
        .filter(|e| e["type"] == "TaskClaimed")
        .map(|e| {
            e["data"]["holder"]["profile"]
                .as_str()
                .unwrap_or("")
                .to_string()
        })
        .collect()
}

fn busy(p: &Value) -> usize {
    p["busy"].as_u64().unwrap_or(0) as usize
}

/// `cork` processes acting as one of this fleet's profiles.
fn fleet_children(prefix: &str) -> Vec<i32> {
    let mut out = vec![];
    for e in std::fs::read_dir("/proc").unwrap().flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let Ok(raw) = std::fs::read(e.path().join("cmdline")) else {
            continue;
        };
        let args: Vec<String> = raw
            .split(|b| *b == 0)
            .map(|a| String::from_utf8_lossy(a).into_owned())
            .collect();
        if args.iter().any(|a| a.starts_with(prefix)) && args.iter().any(|a| a == "run") {
            out.push(pid);
        }
    }
    out
}

#[test]
fn a_killed_worker_is_replaced_and_its_task_completes_later() {
    // 16.8 item 1.
    let e = Env::new();
    let f = Fleet::up(
        &e,
        "r",
        "[pool.p]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 3\nlease = \"2s\"\nenv = { FIRST_NAP = \"30\" }\n",
    );
    let ids: Vec<String> = (0..3)
        .map(|i| create(&e, "work", &format!("t{i}"), &[]))
        .collect();
    until("3 busy workers", Duration::from_secs(10), || {
        busy(&f.pool(&e, "p")) == 3
    });
    let p = f.pool(&e, "p");
    let victim = &p["workers"][0];
    let task = victim["task"].as_str().unwrap().to_string();
    unsafe {
        libc::kill(victim["pid"].as_i64().unwrap() as i32, libc::SIGKILL);
    }
    let killed = Instant::now();
    // The replacement is ready for work within 2 s of the kill.
    until("a free replacement", Duration::from_secs(5), || {
        let p = f.pool(&e, "p");
        p["restarts"] == 1
            && p["workers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w["task"].is_null() && w["backing_off"] == false)
    });
    assert!(
        killed.elapsed() < Duration::from_secs(2),
        "took {:?}",
        killed.elapsed()
    );
    // After the lease ends, a later attempt finishes it (no FIRST_NAP then).
    e.wait_state(&task, "completed", Duration::from_secs(15));
    let h = history(&e, &task);
    assert_eq!(count(&h, "TaskClaimed"), 2, "{h:?}");
    assert_eq!(count(&h, "LeaseExpired"), 1);
    assert!(ids.contains(&task));
}

#[test]
fn scale_down_loses_nothing() {
    // 16.8 item 2.
    let e = Env::new();
    let f = Fleet::up(
        &e,
        "s",
        "[pool.fast]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 5\nenv = { NAP = \"2\" }\n",
    );
    let ids: Vec<String> = (0..5)
        .map(|i| create(&e, "work", &format!("t{i}"), &[]))
        .collect();
    until("5 busy workers", Duration::from_secs(10), || {
        busy(&f.pool(&e, "fast")) == 5
    });
    assert_eq!(f.ctl(&e, &["scale", "fast", "1"]), "pool fast: 5 -> 1");
    let p = f.pool(&e, "fast");
    assert_eq!(p["live"], 1);
    assert_eq!(p["draining"], 4);
    for id in &ids {
        e.wait_state(id, "completed", Duration::from_secs(15));
        let h = history(&e, id);
        assert_eq!(
            count(&h, "TaskReleased") + count(&h, "TaskFailed"),
            0,
            "{h:?}"
        );
        assert_eq!(count(&h, "TaskClaimed"), 1);
    }
    until("4 workers stopped", Duration::from_secs(5), || {
        f.pool(&e, "fast")["workers"].as_array().unwrap().len() == 1
    });
}

#[test]
fn scale_up_puts_new_workers_to_work() {
    // 16.8 item 3.
    let e = Env::new();
    let f = Fleet::up(
        &e,
        "u",
        "[pool.strong]\nmodel = \"opus\"\nselect = \"work/\"\ncount = 1\nmax = 6\nenv = { NAP = \"4\" }\n",
    );
    for i in 0..6 {
        create(&e, "work", &format!("t{i}"), &[]);
    }
    until("1 busy worker", Duration::from_secs(10), || {
        busy(&f.pool(&e, "strong")) == 1
    });
    f.ctl(&e, &["scale", "strong", "+3"]);
    let t = Instant::now();
    until("4 busy workers", Duration::from_secs(5), || {
        busy(&f.pool(&e, "strong")) == 4
    });
    assert!(
        t.elapsed() < Duration::from_secs(2),
        "took {:?}",
        t.elapsed()
    );
    // Outside min and max is refused.
    let o = e.run(&["workers", "scale", "strong", "+3", "--fleet", "u"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("max 6"));
    e.run(&["workers", "scale", "strong", "-9", "--fleet", "u"]);
}

#[test]
fn routing_by_keyword_never_breaks_coverage_and_keeps_fifo() {
    // 16.8 items 4 and 6.
    let e = Env::new();
    let f = Fleet::up(
        &e,
        "k",
        "[pool.fast]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 2\n\
         [pool.mid]\nmodel = \"sonnet\"\nselect = \"work/\"\ncount = 1\n\
         [pool.strong]\nmodel = \"opus\"\nselect = \"work/\"\ncount = 1\n",
    );
    let covers: BTreeMap<&str, Vec<&str>> = [
        ("fast", vec!["typescript", "docs", "tier-1"]),
        (
            "mid",
            vec![
                "rust",
                "typescript",
                "docs",
                "large-context",
                "tier-1",
                "tier-2",
            ],
        ),
        (
            "strong",
            vec![
                "rust",
                "typescript",
                "docs",
                "large-context",
                "tier-1",
                "tier-2",
                "tier-3",
            ],
        ),
    ]
    .into();
    let menu: [&[&str]; 7] = [
        &[],
        &["docs"],
        &["ts"],
        &["rust"],
        &["rust", "large-context"],
        &["docs", "tier-3"],
        &["tier-2"],
    ];
    let mut tasks = vec![];
    for i in 0..28 {
        let needs = menu[i % menu.len()];
        let mut extra = vec![];
        let joined = needs.join(",");
        if !needs.is_empty() {
            extra = vec!["--needs", &joined];
        }
        tasks.push((create(&e, "work/app", &format!("t{i}"), &extra), needs));
    }
    // One with a raw label outside the vocabulary: listed as unmatched.
    let raw = create(&e, "work/app", "raw", &["--label", "needs.typscript=yes"]);
    until("unmatched listed", Duration::from_secs(10), || {
        f.status(&e)["unmatched"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u["task"] == raw.as_str() && u["unknown"][0] == "typscript")
    });
    let mut claimed_by: BTreeMap<String, Vec<(u64, usize)>> = BTreeMap::new();
    for (n, (id, needs)) in tasks.iter().enumerate() {
        e.wait_state(id, "completed", Duration::from_secs(30));
        let h = history(&e, id);
        let who = claimers(&h);
        assert_eq!(who.len(), 1, "{id}: {who:?}");
        let pool = who[0].split('-').nth(1).unwrap().to_string();
        for k in needs.iter() {
            let k = if *k == "ts" { "typescript" } else { k };
            assert!(
                covers[pool.as_str()].contains(&k),
                "{pool} took a task needing {k}"
            );
        }
        let at = h.iter().find(|e| e["type"] == "TaskClaimed").unwrap()["position"]
            .as_u64()
            .unwrap();
        claimed_by.entry(pool).or_default().push((at, n));
    }
    // Within each pool, tasks were claimed oldest first.
    for (pool, mut v) in claimed_by {
        v.sort();
        let order: Vec<usize> = v.iter().map(|(_, n)| *n).collect();
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(order, sorted, "pool {pool} took tasks out of order");
    }
    assert_eq!(e.state(&raw), "ready");
    let text = e.ok(&["workers", "status", "--fleet", "k"]);
    assert!(
        text.contains("unmatched: 1 ready tasks no pool covers"),
        "{text}"
    );
}

#[test]
fn two_fleets_share_a_board_without_double_work() {
    // 16.8 item 5.
    let e = Env::new();
    let pools =
        "[pool.p]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 4\nenv = { NAP = \"0\" }\n";
    let _a = Fleet::up(&e, "a", pools);
    let _b = Fleet::up(&e, "b", pools);
    let ids: Vec<String> = (0..40)
        .map(|i| create(&e, "work", &format!("t{i}"), &[]))
        .collect();
    for id in &ids {
        e.wait_state(id, "completed", Duration::from_secs(60));
        let h = history(&e, id);
        assert_eq!(count(&h, "TaskClaimed"), 1, "{id}: {h:?}");
        assert_eq!(count(&h, "TaskCompleted"), 1);
    }
}

#[test]
fn a_crash_loop_pauses_only_its_pool() {
    // 16.8 item 9.
    let e = Env::new();
    let f = Fleet::up(
        &e,
        "c",
        "[pool.bad]\nmodel = \"broken\"\nselect = \"bad\"\ncount = 1\n\
         [pool.good]\nmodel = \"haiku\"\nselect = \"good\"\ncount = 1\n",
    );
    for i in 0..6 {
        create(&e, "bad", &format!("b{i}"), &["--max-attempts", "10"]);
    }
    until("the bad pool paused", Duration::from_secs(40), || {
        f.pool(&e, "bad")["paused"] == true
    });
    let p = f.pool(&e, "bad");
    assert_eq!(p["restarts"], 5);
    assert!(p["last_error"].as_str().unwrap().contains("exit 8"), "{p}");
    // The good pool keeps working.
    let g = create(&e, "good", "fine", &[]);
    e.wait_state(&g, "completed", Duration::from_secs(10));
    // One message names the pool. (The fleet's rosters share the channel.)
    until("the fleet message", Duration::from_secs(5), || {
        let page = e.json(&["read", "cork/fleet"]);
        let paused: Vec<&Value> = page["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["labels"]["fleet.roster"].is_null())
            .collect();
        paused.len() == 1
            && paused[0]["text"]
                .as_str()
                .unwrap()
                .contains("pool bad is paused")
    });
    // Scaling resumes it.
    f.ctl(&e, &["scale", "bad", "1"]);
    assert_eq!(f.pool(&e, "bad")["paused"], false);
}

#[test]
fn supervisor_death_takes_its_children_and_frees_their_tasks() {
    // 16.8 item 10.
    let e = Env::new();
    let mut f = Fleet::up(
        &e,
        "d",
        "[pool.p]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 2\nlease = \"5s\"\nenv = { NAP = \"60\" }\n",
    );
    let ids: Vec<String> = (0..2)
        .map(|i| create(&e, "work", &format!("t{i}"), &[]))
        .collect();
    until("2 busy workers", Duration::from_secs(10), || {
        busy(&f.pool(&e, "p")) == 2
    });
    assert_eq!(fleet_children("d-p-").len(), 2);
    unsafe {
        libc::kill(f.child.id() as i32, libc::SIGKILL);
    }
    f.wait_exit(Duration::from_secs(5));
    let t = Instant::now();
    until("no children left", Duration::from_secs(3), || {
        fleet_children("d-p-").is_empty()
    });
    assert!(
        t.elapsed() < Duration::from_secs(1),
        "children outlived it by {:?}",
        t.elapsed()
    );
    for id in &ids {
        e.wait_state(id, "ready", Duration::from_secs(6));
    }
}

#[test]
fn reload_moves_a_pool_to_a_new_model() {
    // 16.8 item 11.
    let e = Env::new();
    let f = Fleet::up(
        &e,
        "l",
        "[pool.p]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 1\nenv = { NAP = \"2\" }\n",
    );
    let first = create(&e, "work", "first", &[]);
    until("busy", Duration::from_secs(10), || {
        busy(&f.pool(&e, "p")) == 1
    });
    let cfg = std::fs::read_to_string(&f.config)
        .unwrap()
        .replace("haiku", "sonnet");
    std::fs::write(&f.config, cfg).unwrap();
    let msg = f.ctl(&e, &["reload"]);
    assert!(msg.contains("p: new workers (sonnet)"), "{msg}");
    let second = create(&e, "work", "second", &[]);
    e.wait_state(&first, "completed", Duration::from_secs(10));
    e.wait_state(&second, "completed", Duration::from_secs(10));
    let r1 = e.json(&["tasks", "show", &first])["task"]["result"].clone();
    let r2 = e.json(&["tasks", "show", &second])["task"]["result"].clone();
    assert_eq!(
        r1.as_str().unwrap().trim(),
        "haiku did it",
        "in progress finishes on the old model"
    );
    assert_eq!(r2.as_str().unwrap().trim(), "sonnet did it");
    // A broken config is refused and the running one kept.
    std::fs::write(&f.config, "[fleet]\nname = \"l\"\nmodels = \"models.toml\"\n[pool.p]\nmodel = \"gpt\"\nselect = \"w\"\n").unwrap();
    let o = e.run(&["workers", "reload", "--fleet", "l"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("kept the running config"));
}

#[test]
fn down_drains_and_down_now_releases() {
    let e = Env::new();
    let mut f = Fleet::up(
        &e,
        "n",
        "[pool.p]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 1\nenv = { NAP = \"1\" }\n",
    );
    let a = create(&e, "work", "a", &[]);
    until("busy", Duration::from_secs(10), || {
        busy(&f.pool(&e, "p")) == 1
    });
    f.ctl(&e, &["down"]);
    assert_eq!(f.wait_exit(Duration::from_secs(10)), 0);
    assert_eq!(e.state(&a), "completed", "drain lets the task finish");

    let mut g = Fleet::up(
        &e,
        "m",
        "[pool.p]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 1\nenv = { NAP = \"60\" }\n",
    );
    let b = create(&e, "work", "b", &[]);
    e.wait_state(&b, "claimed", Duration::from_secs(10));
    g.ctl(&e, &["down", "--now"]);
    assert_eq!(g.wait_exit(Duration::from_secs(15)), 0);
    assert_eq!(e.state(&b), "ready");
    let h = history(&e, &b);
    assert_eq!(count(&h, "TaskReleased"), 1);
    // A second fleet with the same name refuses while the first runs.
    let _x = Fleet::up(&e, "x", "");
    let o = e
        .cmd()
        .args(["workers", "up", "--config"])
        .arg(e.home().join("x.toml"))
        .stdout(Stdio::null())
        .output()
        .unwrap();
    assert_ne!(o.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&o.stderr).contains("already running"));
}

#[test]
fn autoscale_grows_with_the_queue_and_shrinks_when_idle() {
    // 16.5: opt-in per pool, within min and max.
    let e = Env::new();
    let f = Fleet::up(
        &e,
        "a",
        "[pool.p]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 1\nmin = 1\nmax = 4\nenv = { NAP = \"1\" }\n\
         [pool.p.autoscale]\ntarget_ready_per_worker = 1\nidle_after = \"1s\"\n",
    );
    let ids: Vec<String> = (0..12)
        .map(|i| create(&e, "work", &format!("t{i}"), &[]))
        .collect();
    until(
        "the pool to grow to its max",
        Duration::from_secs(20),
        || f.pool(&e, "p")["target"] == 4,
    );
    for id in &ids {
        e.wait_state(id, "completed", Duration::from_secs(30));
    }
    until(
        "the pool to shrink to its min",
        Duration::from_secs(20),
        || f.pool(&e, "p")["target"] == 1,
    );
}

/// Models for the escalation scenario: haiku leaves a branch and fails;
/// sonnet succeeds only when told where the earlier branch is.
const ESCALATION_MODELS: &str = r#"
[keywords]
typescript = "TypeScript"
large-context = "Large files"
docs = "Prose"

[model.haiku]
command = ["sh", "-c", "cork progress \"pushed branch cork/$CORK_TASK/$CORK_ATTEMPT at abc123\"; sleep 2.2; echo 'tests in importer.test.ts fail on files over 1 GB' > $CORK_RESULT; exit 1"]
tier = 1
cost = 1
keywords = ["typescript", "docs"]

[model.sonnet]
command = ["sh", "-c", "b=$(printf '%s' \"$CORK_TASK_TEXT\" | grep -o 'branch cork/[0-9A-Z]*/1' | head -1); [ -n \"$b\" ] || exit 1; echo \"$CORK_MODEL continued from ${b#branch }\""]
tier = 2
cost = 3
keywords = ["typescript", "large-context", "docs"]

[model.opus]
command = ["sh", "-c", "echo opus"]
tier = 3
cost = 15
keywords = ["typescript", "large-context", "docs"]
"#;

#[test]
fn escalation_scenario_retries_one_tier_up_from_the_old_branch() {
    // 16.8 item 8, scripted with fake workers and a fake lead.
    let e = Env::new();
    let f = Fleet::up(
        &e,
        "e",
        "[pool.fast]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 1\n\
         [pool.mid]\nmodel = \"sonnet\"\nselect = \"work/\"\ncount = 1\n\
         [pool.strong]\nmodel = \"opus\"\nselect = \"work/\"\ncount = 1\n",
    );
    // Swap in this scenario's catalog; reload so the fleet runs it.
    std::fs::write(e.home().join("models.toml"), ESCALATION_MODELS).unwrap();
    f.ctl(&e, &["reload"]);
    let cfg = f.config.to_str().unwrap().to_string();

    // 1. The plan: a feature, and a child on the cheapest model.
    let feature = create(
        &e,
        "features",
        "Importer handles big files",
        &["--label", "kind=feature"],
    );
    let parent = format!("parent={feature}");
    let old = create(
        &e,
        "work",
        "Make the importer stream large files",
        &[
            "--needs",
            "typescript",
            "--label",
            &parent,
            "--max-attempts",
            "1",
        ],
    );
    // 2. The struggle: the lead waits on the feature's children.
    let o = e.expect(
        0,
        &[
            "--json",
            "wait",
            "work/",
            "--label",
            &parent,
            "--type",
            "TaskFailed",
            "--type",
            "TaskCompleted",
            "--timeout",
            "30s",
        ],
    );
    let ev: Value = serde_json::from_str(&o).unwrap();
    assert_eq!(ev["type"], "TaskFailed");
    assert_eq!(claimers(&history(&e, &old)), vec!["e-fast-1"]);
    // 3. The decision: who covers it one tier up?
    let m = e.json(&[
        "workers",
        "match",
        "--needs",
        "typescript,large-context,tier-2",
        "--config",
        &cfg,
    ]);
    let cheapest = m["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["covers"] == true)
        .unwrap();
    assert_eq!(cheapest["model"], "sonnet");
    assert_eq!(m["choice"]["pool"], "mid");
    // 4. The handover, twice, as a lead restarted mid-escalation would.
    let first = e.json(&[
        "tasks",
        "escalate",
        &old,
        "--needs",
        "large-context",
        "--config",
        &cfg,
    ]);
    let again = e.json(&[
        "tasks",
        "escalate",
        &old,
        "--needs",
        "large-context",
        "--config",
        &cfg,
    ]);
    assert_eq!(first["retry"], again["retry"], "no second retry");
    assert_eq!(first["tier"], 2);
    let retry = first["retry"].as_str().unwrap().to_string();
    let list = e.json(&["tasks", "list", "--label", &format!("retry_of={old}")]);
    assert_eq!(list["tasks"].as_array().unwrap().len(), 1);
    // 5. The finish: a tier 2 profile continues from the old branch.
    e.wait_state(&retry, "completed", Duration::from_secs(20));
    let h = history(&e, &retry);
    assert_eq!(claimers(&h), vec!["e-mid-1"]);
    let t = e.json(&["tasks", "show", &retry]);
    assert_eq!(
        t["task"]["result"].as_str().unwrap().trim(),
        format!("sonnet continued from cork/{old}/1")
    );
    assert_eq!(t["task"]["labels"]["parent"], feature.as_str());
    assert_eq!(t["task"]["labels"]["needs.tier-2"], "yes");
    // The board links both ways (HANDOFF 6.8.3): no reply is needed.
    let shown = e.json(&["tasks", "show", &old]);
    assert_eq!(shown["task"]["replaced_by"], retry.as_str());
    assert_eq!(
        shown["task"]["state"], "failed",
        "a failed task stays failed"
    );
    assert_eq!(t["task"]["replaces"], old.as_str());
    // Both children show under the feature.
    let kids = e.json(&["tasks", "list", "--label", &parent]);
    assert_eq!(kids["tasks"].as_array().unwrap().len(), 2);
    // Finished work is never redone through a replacement (HANDOFF 6.8.3);
    // the tier limits are covered in cork-fleet's escalation tests.
    e.expect(3, &["tasks", "escalate", &retry, "--config", &cfg]);
}

#[test]
fn escalating_a_ready_task_cancels_it() {
    let e = Env::new();
    std::fs::write(e.home().join("models.toml"), ESCALATION_MODELS).unwrap();
    let old = create(&e, "parked", "write docs", &["--needs", "docs"]);
    let r = e.json(&["tasks", "escalate", &old]);
    assert_eq!(r["canceled_old"], true);
    assert_eq!(e.state(&old), "canceled");
    let t = e.json(&["tasks", "show", &old]);
    assert_eq!(t["task"]["replaced_by"], r["retry"]);
}

/// A fake lead: plans three children under idempotency keys, sleeps on its
/// first attempt (to be killed), then waits for its children and reports.
const FAKE_LEAD: &str = r#"#!/bin/sh
F=$CORK_TASK
for n in 1 2 3; do
  cork --idempotency-key "$F-$n" tasks create work "child $n of $F" --label parent=$F >/dev/null || exit 1
done
[ "$CORK_ATTEMPT" = 1 ] && sleep 30
while [ "$(cork tasks list --label parent=$F | grep -vc completed)" != 0 ]; do
  cork wait work/ --label parent=$F --type TaskCompleted --timeout 2s >/dev/null
done
echo "rollup: $(cork tasks list --label parent=$F | grep -c completed) completed"
"#;

#[test]
fn the_lead_pool_takes_features_and_a_restarted_lead_duplicates_nothing() {
    // 17.6 items 2 and 3.
    let e = Env::new();
    let lead = e.home().join("lead.sh");
    std::fs::write(&lead, FAKE_LEAD).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&lead, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let f = Fleet::up(
        &e,
        "f",
        &format!(
            "[pool.w]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 2\n\
             [pool.lead]\nmodel = \"opus\"\nselect = \"features/\"\ncount = 1\nlease = \"2s\"\ncommand = [\"{}\"]\n",
            lead.display()
        ),
    );
    let feature = create(&e, "features", "Ship it", &["--label", "kind=feature"]);
    let parent = format!("parent={feature}");
    until("the plan", Duration::from_secs(10), || {
        e.json(&["tasks", "list", "--label", &parent])["tasks"]
            .as_array()
            .unwrap()
            .len()
            == 3
    });
    // Kill the lead mid-feature.
    let p = f.pool(&e, "lead");
    let pid = p["workers"][0]["pid"].as_i64().unwrap();
    unsafe {
        libc::kill(pid as i32, libc::SIGKILL);
    }
    e.wait_state(&feature, "completed", Duration::from_secs(30));
    let kids = e.json(&["tasks", "list", "--label", &parent]);
    assert_eq!(kids["tasks"].as_array().unwrap().len(), 3, "no duplicates");
    let t = e.json(&["tasks", "show", &feature]);
    assert_eq!(
        t["task"]["result"].as_str().unwrap().trim(),
        "rollup: 3 completed"
    );
    // Only the lead pool ever claimed the feature; workers took the children.
    for c in claimers(&history(&e, &feature)) {
        assert!(c.starts_with("f-lead-"), "{c} took the feature");
    }
    for k in kids["tasks"].as_array().unwrap() {
        let id = k["id"].as_str().unwrap();
        for c in claimers(&history(&e, id)) {
            assert!(c.starts_with("f-w-"), "{c} took a child");
        }
    }
}

#[test]
fn the_supervisor_serves_metrics_with_the_usage_its_workers_report() {
    // 18.4: workers per pool, restarts, unmatched tasks, and tokens and
    // cost per pool and model, from the usage the wrappers report.
    let e = Env::new();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let f = Fleet::up(
        &e,
        "m",
        &format!(
            "metrics_port = {port}\n[pool.cheap]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 2\ncommand = [\"sh\", \"-c\", \"printf '{{\\\"input_tokens\\\":100,\\\"output_tokens\\\":10,\\\"cost_usd\\\":0.25}}' > $CORK_USAGE; echo ok\"]\n"
        ),
    );
    let ids: Vec<String> = (0..3)
        .map(|i| create(&e, "work", &format!("t{i}"), &[]))
        .collect();
    for id in &ids {
        e.wait_state(id, "completed", Duration::from_secs(20));
    }
    until("usage for 3 attempts", Duration::from_secs(5), || {
        f.ctl(&e, &["metrics"]).contains(
            "cork_fleet_usage_attempts_total{fleet=\"m\",pool=\"cheap\",model=\"haiku\"} 3",
        )
    });
    let text = f.ctl(&e, &["metrics"]);
    assert!(
        text.contains("cork_fleet_cost_usd_total{fleet=\"m\",pool=\"cheap\",model=\"haiku\"} 0.75"),
        "{text}"
    );
    assert!(
        text.contains(
            "cork_fleet_input_tokens_total{fleet=\"m\",pool=\"cheap\",model=\"haiku\"} 300"
        )
    );
    assert!(
        text.contains(
            "cork_fleet_workers{fleet=\"m\",pool=\"cheap\",model=\"haiku\",state=\"idle\"} 2"
        ),
        "{text}"
    );
    assert!(text.contains("cork_fleet_restarts_total{fleet=\"m\",pool=\"cheap\"} 0"));
    assert!(text.contains("cork_fleet_unmatched_tasks{fleet=\"m\"} 0"));

    // The same text over HTTP on the configured loopback port.
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(b"GET /metrics HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    s.read_to_string(&mut resp).unwrap();
    assert!(resp.starts_with("HTTP/1.1 200 OK"), "{resp}");
    assert!(
        resp.contains("cork_fleet_cost_usd_total{fleet=\"m\",pool=\"cheap\",model=\"haiku\"} 0.75")
    );

    // Each attempt also posted its usage reply on the board.
    let t = e.json(&["read", &ids[0]]);
    let u: Vec<&Value> = t["replies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["labels"]["usage"] == "attempt")
        .collect();
    assert_eq!(u.len(), 1);
    assert_eq!(u[0]["data"]["model"], "haiku");
    assert_eq!(u[0]["data"]["pool"], "cheap");
    drop(f);
}

/// HANDOFF 19.10 item 5: pattern pools route, the lead keeps features to
/// itself, `status` and `reload` report overlaps, `match` names the pattern.
#[test]
fn pattern_pools_route_report_overlaps_and_explain() {
    let e = Env::new();
    let pools = "[pool.tests]\nmodel = \"haiku\"\nselect = \"work/*/tests\"\n\
                 [pool.general]\nmodel = \"sonnet\"\nselect = [\"**\", \"!features/\", \"!*/features/\"]\n\
                 [pool.lead]\nmodel = \"opus\"\nselect = \"features/\"\n";
    let f = Fleet::up(&e, "pat", pools);
    let t = create(&e, "work/api/tests", "test it", &[]);
    let g = create(&e, "work/app", "build it", &[]);
    let l = create(&e, "features/login", "plan it", &[]);
    for (id, who) in [(&t, "haiku"), (&g, "sonnet"), (&l, "opus")] {
        e.wait_state(id, "completed", Duration::from_secs(15));
        let r = e.json(&["tasks", "show", id])["task"]["result"].clone();
        assert_eq!(r.as_str().unwrap().trim(), format!("{who} did it"));
    }

    let s = f.status(&e);
    let o: Vec<&str> = s["overlaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(
        o,
        ["general and tests overlap on work/api/tests; tests wins (cheaper)"]
    );
    let text = e.ok(&["workers", "status", "--fleet", "pat"]);
    assert!(text.contains("tests wins (cheaper)"), "{text}");
    assert!(text.contains("on **,!features/"), "{text}");
    let msg = f.ctl(&e, &["reload"]);
    assert!(msg.contains("general and tests overlap"), "{msg}");

    let cfg = format!("--config={}", f.config.display());
    let out = e.ok(&["workers", "match", &t, &cfg]);
    assert!(
        out.contains("task in work/api/tests, needs nothing"),
        "{out}"
    );
    assert!(
        out.contains("pool tests (haiku): covers (select work/*/tests matched)"),
        "{out}"
    );
    assert!(
        out.contains("pool general (sonnet): covers (select ** matched)"),
        "{out}"
    );
    assert!(
        out.contains("pool lead (opus): does not select work/api/tests (features/ only)"),
        "{out}"
    );
    let out = e.ok(&[
        "workers",
        "match",
        "--channel",
        "features/x",
        "--needs",
        "rust",
        &cfg,
    ]);
    assert!(
        out.contains("pool general (sonnet): does not select features/x (excluded by !features/)"),
        "{out}"
    );
    assert!(out.contains("gives it to pool lead (opus)"), "{out}");

    // A non-lead pool that could take features is refused.
    let bad = e.home().join("bad.toml");
    std::fs::write(
        &bad,
        "[fleet]\nname = \"bad\"\nmodels = \"models.toml\"\n[pool.any]\nmodel = \"haiku\"\nselect = \"**\"\n",
    )
    .unwrap();
    let o = e.run(&["workers", "up", "--config", bad.to_str().unwrap()]);
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("only the lead pool takes"), "{err}");
}

/// The roster messages the fleet posted to `cork/fleet`, oldest first.
fn rosters(e: &Env) -> Vec<Value> {
    e.ok(&["export"])
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|ev| {
            ev["type"] == "MessagePosted" && ev["data"]["labels"]["fleet.roster"].is_string()
        })
        .map(|ev| ev["data"]["data"].clone())
        .collect()
}

#[test]
fn the_fleet_posts_its_pools_so_the_board_knows_them_before_any_task() {
    let e = Env::new();
    let mut f = Fleet::up(
        &e,
        "r",
        "[pool.p]\nmodel = \"haiku\"\nselect = \"work/\"\ncount = 2\n",
    );
    // No task yet: the roster alone says which pools are there.
    until("roster up", Duration::from_secs(10), || {
        !rosters(&e).is_empty()
    });
    let r = rosters(&e)[0].clone();
    assert_eq!(r["fleet"], "r");
    assert_eq!(r["up"], true);
    assert_eq!(r["pools"][0]["name"], "p");
    assert_eq!(r["pools"][0]["model"], "haiku");
    assert_eq!(
        r["pools"][0]["workers"],
        serde_json::json!(["r-p-1", "r-p-2"])
    );

    // A change is posted once; no change, no new post.
    f.ctl(&e, &["scale", "p", "1"]);
    until("scaled roster", Duration::from_secs(10), || {
        rosters(&e).len() == 2
    });
    assert_eq!(
        rosters(&e)[1]["pools"][0]["workers"],
        serde_json::json!(["r-p-1"])
    );
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        rosters(&e).len(),
        2,
        "an unchanged roster is not posted again"
    );

    // Stopping says the pools are no longer available.
    f.ctl(&e, &["down"]);
    assert_eq!(f.wait_exit(Duration::from_secs(10)), 0);
    let last = rosters(&e).last().cloned().unwrap();
    assert_eq!(last["up"], false);
    assert_eq!(last["pools"][0]["name"], "p");
}
