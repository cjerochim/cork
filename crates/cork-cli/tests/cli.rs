//! End-to-end tests of the real `cork` binary (HANDOFF 15): auto-start,
//! claims across profiles, a worker killed with `kill -9`, the retry limit,
//! a daemon restart under running wrappers, export and import, and rebuild.

mod common;

use common::*;
use serde_json::Value;
use std::process::Child;
use std::time::{Duration, Instant};
#[test]
fn read_reply_and_claims_are_per_profile() {
    let e = Env::new();
    let id = e.post(&["task", "create", "talk", "hello @fixer", "--label", "k=v"]);
    e.ok(&["task", "reply", &id, "a reply"]);
    let thread = e.json(&["task", "read", &id]);
    assert_eq!(thread["root"]["text"], "hello @fixer");
    assert_eq!(thread["root"]["labels"]["k"], "v");
    assert_eq!(thread["replies"][0]["text"], "a reply");
    // A channel is followed with `channel watch`, not read.
    e.expect(2, &["task", "read", "jobs"]);

    let task = e.post(&["task", "create", "jobs", "fix it", "--lease", "1m"]);
    assert_eq!(
        e.ok(&["--as", "a", "task", "claim", "--ready", "jobs/"])
            .lines()
            .next(),
        Some(format!("✓ claimed {task}").as_str())
    );
    // Nothing else is ready.
    e.expect(3, &["--as", "b", "task", "claim", "--ready", "jobs/"]);
    // Claiming a held task by id is task_claimed.
    e.expect(7, &["--as", "b", "task", "claim", &task]);
    // Another profile, or the person, has no claim to send.
    e.expect(6, &["--as", "b", "task", "complete", &task, "done"]);
    e.expect(6, &["task", "complete", &task, "done"]);
    e.ok(&["--as", "a", "task", "renew", &task]);
    e.ok(&["--as", "a", "task", "complete", &task, "done"]);
    assert_eq!(e.state(&task), "completed");
    // The claim file is gone once the task is settled.
    e.expect(6, &["--as", "a", "task", "complete", &task, "again"]);

    let hist = e.json(&["task", "history", &task]);
    let types: Vec<&str> = hist["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        [
            "TaskCreated",
            "TaskClaimed",
            "LeaseRenewed",
            "TaskCompleted"
        ]
    );
    // `--at` folds the stream up to a position.
    let created_at = hist["events"][0]["position"].as_u64().unwrap().to_string();
    assert_eq!(
        e.json(&["task", "show", &task, "--at", &created_at])["task"]["state"],
        "ready"
    );
}

#[test]
fn wait_returns_on_a_matching_post_and_times_out_otherwise() {
    let e = Env::new();
    let t = e.post(&["task", "create", "jobs/a", "talk here"]);
    e.expect(4, &["wait", "jobs", "--timeout", "300ms"]);
    let mut w = e.spawn(&["--json", "wait", "jobs/", "--label", "k=v"]);
    std::thread::sleep(Duration::from_millis(500));
    e.ok(&["task", "reply", &t, "no label"]);
    e.ok(&["task", "reply", &t, "labelled", "--label", "k=v"]);
    assert_eq!(wait_exit(&mut w, Duration::from_secs(10)), 0);
    let out = w.wait_with_output().unwrap();
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["data"]["text"], "labelled");

    // A lead waits for a task to finish.
    let t = e.post(&["task", "create", "plan", "do"]);
    let mut w = e.spawn(&[
        "--json",
        "wait",
        "plan",
        "--label",
        "board.task=completed",
        "--timeout",
        "10s",
    ]);
    std::thread::sleep(Duration::from_millis(500));
    e.ok(&["--as", "w", "task", "run", &t, "--", "true"]);
    assert_eq!(wait_exit(&mut w, Duration::from_secs(10)), 0);
    let v: Value = serde_json::from_slice(&w.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(v["type"], "TaskCompleted");
}

#[test]
fn ten_clis_at_once_start_one_daemon() {
    let e = Env::new();
    let mut kids: Vec<Child> = (0..10).map(|_| e.spawn(&["task", "list"])).collect();
    for k in &mut kids {
        assert_eq!(wait_exit(k, Duration::from_secs(20)), 0);
    }
    assert_eq!(e.daemons().len(), 1, "exactly one daemon");
    // A second daemon on the same database exits at once.
    let o = e.run(&[
        "board",
        "up",
        "--foreground",
        "--db",
        e.db().to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("already serving"));
    // So does a rebuild of the live database.
    e.expect(1, &["debug", "rebuild", "--db", e.db().to_str().unwrap()]);
}

#[test]
fn run_completes_with_the_result_file_and_fails_on_exit() {
    let e = Env::new();
    let ok = e.post(&["task", "create", "jobs", "do it"]);
    let out = e.ok(&[
        "--as",
        "w",
        "task",
        "run",
        &ok,
        "--",
        "sh",
        "-c",
        "test \"$CORK_ATTEMPT\" = 1 && cork progress step1 && echo from-file > \"$CORK_RESULT\"",
    ]);
    assert!(!out.contains("from-file"));
    assert_eq!(
        e.json(&["task", "show", &ok])["task"]["result"],
        "from-file\n"
    );

    let bad = e.post(&["task", "create", "jobs", "fail it"]);
    e.expect(
        8,
        &[
            "--as",
            "w",
            "task",
            "run",
            &bad,
            "--",
            "sh",
            "-c",
            "echo oops >&2; exit 3",
        ],
    );
    let t = e.json(&["task", "show", &bad])["task"].clone();
    assert_eq!(t["state"], "failed", "an explicit fail is final (6.5)");
    assert!(
        t["reason"]
            .as_str()
            .unwrap()
            .starts_with("command exited with status 3\noops")
    );

    // Blocked from inside: the wrapper settles nothing and exits 9.
    let q = e.post(&["task", "create", "jobs", "ask"]);
    e.expect(
        9,
        &[
            "--as",
            "w",
            "task",
            "run",
            &q,
            "--lease",
            "600ms",
            "--",
            "sh",
            "-c",
            "cork task block \"$CORK_TASK\" 'which branch?' && sleep 1",
        ],
    );
    assert_eq!(e.state(&q), "blocked");

    // --max-runtime fails the task.
    let slow = e.post(&["task", "create", "jobs", "slow"]);
    e.expect(
        10,
        &[
            "--as",
            "w",
            "task",
            "run",
            &slow,
            "--max-runtime",
            "300ms",
            "--",
            "sleep",
            "30",
        ],
    );
}

#[test]
fn kill_9_worker_then_another_finishes_and_the_late_complete_is_claim_lost() {
    let e = Env::new();
    let task = e.post(&["task", "create", "jobs", "crash me", "--lease", "1s"]);
    let claim_file = e.home().join("claim");
    let pid_file = e.home().join("pid");
    let script = format!(
        "echo $$ > {}; echo $CORK_CLAIM > {}; sleep 60",
        pid_file.display(),
        claim_file.display()
    );
    let mut w1 = e.spawn(&[
        "--as", "w1", "task", "run", &task, "--", "sh", "-c", &script,
    ]);
    let claim = wait_file(&claim_file, Duration::from_secs(10));
    let sh: i32 = wait_file(&pid_file, Duration::from_secs(10))
        .parse()
        .unwrap();
    // The worker and its command die at once.
    unsafe {
        libc::kill(w1.id() as i32, libc::SIGKILL);
        libc::kill(-sh, libc::SIGKILL);
    }
    let _ = w1.wait();

    // Another worker takes it once the lease ends.
    let started = Instant::now();
    e.ok(&[
        "--as", "w2", "task", "run", "--ready", "jobs", "--wait", "10s", "--", "true",
    ]);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(e.state(&task), "completed");
    e.expect(
        5,
        &[
            "--as", "w1", "--claim", &claim, "task", "complete", &task, "late",
        ],
    );
}

#[test]
fn a_worker_that_kills_itself_uses_up_the_attempts() {
    let e = Env::new();
    let task = e.post(&[
        "task",
        "create",
        "jobs",
        "poison",
        "--lease",
        "300ms",
        "--max-attempts",
        "2",
    ]);
    for _ in 0..2 {
        e.wait_state(&task, "ready", Duration::from_secs(5));
        let o = e.run(&[
            "--as",
            "w",
            "task",
            "run",
            &task,
            "--",
            "sh",
            "-c",
            "kill -9 $PPID",
        ]);
        assert_eq!(o.status.code(), None, "the wrapper died by signal");
    }
    e.wait_state(&task, "failed", Duration::from_secs(5));
    let t = e.json(&["task", "show", &task])["task"].clone();
    assert_eq!(t["attempts"], 2);
    // The read above already sees the lapsed lease as failed; the lease
    // timer writes LeaseExpired and TaskFailed a moment later.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let hist = e.json(&["task", "history", &task]);
        let types: Vec<String> = hist["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["type"].as_str().unwrap().to_string())
            .collect();
        if types[types.len() - 2..] == ["LeaseExpired", "TaskFailed"] {
            break;
        }
        assert!(Instant::now() < deadline, "history ends {types:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn ten_wrappers_survive_a_daemon_restart() {
    let e = Env::new();
    let ids: Vec<String> = (0..10)
        .map(|i| {
            e.post(&[
                "task",
                "create",
                "jobs",
                &format!("task {i}"),
                "--lease",
                "4s",
            ])
        })
        .collect();
    let mut kids: Vec<Child> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            e.spawn(&[
                "--as",
                &format!("w{i}"),
                "task",
                "run",
                id,
                "--",
                "sleep",
                "3",
            ])
        })
        .collect();
    std::thread::sleep(Duration::from_millis(800));
    for id in &ids {
        assert_eq!(e.state(id), "claimed");
    }
    // Stop the daemon and start a new one (on a new port) a second later.
    e.stop_daemons(libc::SIGTERM);
    std::thread::sleep(Duration::from_secs(1));
    e.ok(&["task", "list"]);
    for k in &mut kids {
        assert_eq!(wait_exit(k, Duration::from_secs(30)), 0);
    }
    for id in &ids {
        assert_eq!(e.state(id), "completed");
    }
}

#[test]
fn export_then_import_gives_the_same_log_and_rebuild_finds_no_diff() {
    let e = Env::new();
    let m = e.post(&["task", "create", "jobs", "hi @bob", "--label", "k=v"]);
    e.ok(&["task", "reply", &m, "a reply", "--data", "{\"a\":1}"]);
    let t = e.post(&["task", "create", "jobs/sub", "do", "--label", "step=fix"]);
    e.ok(&["--as", "a", "task", "claim", &t]);
    e.ok(&["--as", "a", "task", "block", &t, "why?"]);
    e.ok(&["task", "unblock", &t, "because"]);
    let export = e.home().join("export.jsonl");
    e.ok(&["board", "export", "--out", export.to_str().unwrap()]);
    let original = std::fs::read_to_string(&export).unwrap();
    assert!(original.lines().count() >= 7);

    // Import into a fresh home.
    let e2 = Env::new();
    let mut d = e2.spawn(&[
        "board",
        "import",
        export.to_str().unwrap(),
        "--foreground",
        "--db",
        e2.db().to_str().unwrap(),
    ]);
    wait_file(&e2.home().join("daemon.json"), Duration::from_secs(10));
    let again = e2.ok(&["board", "export"]);
    assert_eq!(again, original.trim());
    assert_eq!(e2.json(&["task", "show", &t])["task"]["state"], "ready");
    unsafe {
        libc::kill(d.id() as i32, libc::SIGTERM);
    }
    assert_eq!(wait_exit(&mut d, Duration::from_secs(10)), 0);

    // Rebuild a copy of a stopped database.
    e.stop_daemons(libc::SIGTERM);
    let copy = e.home().join("copy.db");
    std::fs::copy(e.db(), &copy).unwrap();
    for ext in ["db-wal", "db-shm"] {
        let side = e.db().with_extension(ext);
        if side.exists() {
            std::fs::copy(&side, copy.with_extension(ext)).unwrap();
        }
    }
    let out = e.ok(&["debug", "rebuild", "--db", copy.to_str().unwrap()]);
    assert_eq!(out, "✓ projections match the log");

    // debug export with a thread filter has only that thread.
    let lines = e.ok(&["debug", "export", "--thread", &t]);
    assert!(
        lines
            .lines()
            .all(|l| serde_json::from_str::<Value>(l).unwrap()["thread_id"] == t.as_str())
    );
    assert!(lines.lines().count() >= 4);
}

#[test]
fn sigterm_releases_and_a_lost_daemon_exits_11() {
    let e = Env::new();
    let task = e.post(&["task", "create", "jobs", "stop me", "--lease", "1s"]);
    let mut w = e.spawn(&["--as", "w", "task", "run", &task, "--", "sleep", "30"]);
    e.wait_state(&task, "claimed", Duration::from_secs(5));
    unsafe {
        libc::kill(w.id() as i32, libc::SIGTERM);
    }
    assert_eq!(wait_exit(&mut w, Duration::from_secs(15)), 143);
    assert_eq!(e.state(&task), "ready", "released, not failed");

    // The daemon goes away for good: the wrapper stops the command near the lease end.
    let mut w = e.spawn(&["--as", "w", "task", "run", &task, "--", "sleep", "30"]);
    e.wait_state(&task, "claimed", Duration::from_secs(5));
    e.stop_daemons(libc::SIGKILL);
    let started = Instant::now();
    assert_eq!(wait_exit(&mut w, Duration::from_secs(15)), 11);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "within one lease"
    );
}

/// HANDOFF 19.2: one argument holds comma-separated patterns.
#[test]
fn patterns_on_the_command_line() {
    let e = Env::new();
    let a = e.post(&["task", "create", "jobs/api/tests", "a"]);
    let _b = e.post(&["task", "create", "jobs/tests", "b"]);
    let c = e.post(&["task", "create", "docs/howto", "c"]);
    let ids = |sel: &str| -> Vec<String> {
        e.json(&["task", "list", sel])["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(ids("jobs/*/tests,docs/"), [a.clone(), c.clone()]);
    assert_eq!(ids("**,!jobs/"), [c]);
    assert_eq!(
        e.ok(&["--as", "w", "task", "claim", "--ready", "jobs/*/tests"])
            .lines()
            .next(),
        Some(format!("✓ claimed {a}").as_str())
    );
    // A partial wildcard is refused, with the reason.
    let o = e.run(&["task", "list", "work-*"]);
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("whole segment"), "{err}");
}

#[test]
fn version_shows_release_commit_and_build_date() {
    let e = Env::new();
    let v = e.ok(&["-v"]);
    // `-v`, `-V` and `--version` all print the same line.
    assert_eq!(e.ok(&["-V"]), v);
    assert_eq!(e.ok(&["--version"]), v);

    // cork 0.1.0 (abc1234, 2026-11-29), or (abc1234-dirty, ...), or just
    // the date when built without git.
    let line = v.trim();
    let rest = line
        .strip_prefix(&format!("cork {} (", env!("CARGO_PKG_VERSION")))
        .unwrap_or_else(|| panic!("unexpected version line: {line}"));
    let inner = rest.strip_suffix(')').unwrap();
    let date = inner.rsplit(", ").next().unwrap();
    let parts: Vec<&str> = date.split('-').collect();
    assert_eq!(parts.len(), 3, "date in {line}");
    assert!(parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())));
    assert_eq!((parts[0].len(), parts[1].len(), parts[2].len()), (4, 2, 2));
    if let Some((commit, _)) = inner.split_once(", ") {
        let hash = commit.strip_suffix("-dirty").unwrap_or(commit);
        assert!(hash.len() >= 7 && hash.chars().all(|c| c.is_ascii_hexdigit()));
    }
}

/// 26.4: leading is a claim on a channel, made from the CLI by any profile.
#[test]
fn leading_a_channel_is_a_claim() {
    let e = Env::new();
    let out = e.ok(&["--as", "claude", "channel", "claim", "shop/work"]);
    assert!(out.starts_with("✓ claude via"), "{out}");
    assert!(out.contains("leads shop/work"), "{out}");
    // Someone else is refused with task_claimed's exit code, unless they take it.
    e.expect(7, &["--as", "codex", "channel", "claim", "shop/work/api"]);
    let v = e.json(&["--as", "codex", "channel", "claim", "shop/work", "--take"]);
    assert_eq!(v["lead"]["holder"]["profile"], "codex");
    assert_eq!(v["lead"]["taken_from"]["profile"], "claude");
    // The old holder has nothing to renew.
    e.expect(5, &["--as", "claude", "channel", "renew", "shop/work"]);
    e.ok(&[
        "--as",
        "codex",
        "channel",
        "renew",
        "shop/work",
        "--lease",
        "1h",
    ]);
    let list = e.ok(&["channel", "list"]);
    assert!(
        list.lines()
            .any(|l| l.trim_start().starts_with("shop/work") && l.contains("codex")),
        "{list}"
    );
    assert!(
        e.ok(&["--as", "codex", "channel", "release", "shop/work"])
            .contains("no longer lead")
    );
    let list = e.ok(&["channel", "list"]);
    assert!(!list.contains("codex"), "{list}");
    // Releasing again has nothing to let go of, and says so.
    let again = e.ok(&["--as", "codex", "channel", "release", "shop/work"]);
    assert_eq!(again, "○ nothing to release: nobody leads shop/work");
    let v = e.json(&["--as", "codex", "channel", "release", "shop/work"]);
    assert_eq!(v["released"], false);
    e.ok(&["--as", "claude", "channel", "claim", "shop/work"]);
    let other = e.ok(&["--as", "codex", "channel", "release", "shop/work"]);
    assert!(
        other.starts_with("○ nothing to release: claude")
            && other.ends_with("leads shop/work, not you"),
        "{other}"
    );
}

/// Working is leading: posting tasks or answering makes you lead, unless
/// someone else does; a worker inside a task never takes the lead.
#[test]
fn posting_work_makes_you_lead() {
    let e = Env::new();
    let lead = |e: &Env| -> Value {
        e.json(&["channel", "list"])["leads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["channel"] == "shop/work")
            .cloned()
            .unwrap_or(Value::Null)
    };
    let t = e.post(&["--as", "claude", "task", "create", "shop/work", "plan it"]);
    assert_eq!(lead(&e)["holder"]["profile"], "claude");
    // Someone else posting leaves the lead where it is.
    e.post(&["--as", "codex", "task", "create", "shop/work/api", "x"]);
    assert_eq!(lead(&e)["holder"]["profile"], "claude");
    // A worker posting from inside its task does not lead.
    e.ok(&["--as", "claude", "channel", "release", "shop/work"]);
    let c = e.json(&["--as", "w", "task", "claim", &t]);
    assert_eq!(c["task"]["state"], "claimed", "{c}");
    let mut sub = e.cmd();
    sub.args(["--as", "w", "task", "create", "shop/work", "a sub-task"]);
    assert!(sub.output().unwrap().status.success());
    assert!(lead(&e).is_null(), "{}", lead(&e));
    // Answering a question is leading too.
    e.ok(&["--as", "w", "task", "block", &t, "which colour?"]);
    e.ok(&["--as", "chris-thread", "task", "unblock", &t, "blue"]);
    assert_eq!(lead(&e)["holder"]["profile"], "chris-thread");
}

/// 26.4: `channel watch` tells the story and exits when someone is needed:
/// 2 for a question, 1 for a failure, 0 when all is done, 124 on timeout.
/// Running the line it prints carries on past what it already reported.
#[test]
fn watch_exits_when_someone_is_needed() {
    let e = Env::new();
    e.expect(
        124,
        &["channel", "watch", "shop/build", "--timeout", "300ms"],
    );

    // Watching renews the watcher's lead claim.
    e.ok(&[
        "--as",
        "lead",
        "channel",
        "claim",
        "shop/build",
        "--lease",
        "1m",
    ]);
    e.expect(
        124,
        &[
            "--as",
            "lead",
            "channel",
            "watch",
            "shop/build",
            "--timeout",
            "300ms",
        ],
    );
    let v = e.json(&["channel", "list"]);
    let now = e.json(&["board", "status"])["you"]["now"].as_i64().unwrap();
    let left = v["leads"][0]["expires_at"].as_i64().unwrap() - now;
    assert!(left > 10 * 60_000, "{v}");

    let one = e.post(&["task", "create", "shop/build", "build the api"]);
    let two = e.post(&[
        "task",
        "create",
        "shop/build/ui",
        "build the ui",
        "--after",
        &one,
    ]);
    e.ok(&["--as", "a", "task", "claim", &one]);
    e.ok(&["--as", "a", "task", "block", &one, "REST or GraphQL?"]);
    let out = e.expect(2, &["channel", "watch", "shop/build", "--timeout", "10s"]);
    assert!(out.contains("! asks: REST or GraphQL?"), "{out}");
    assert!(out.contains(&format!("cork task unblock {one}")), "{out}");
    let again = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("Then"))
        .unwrap()
        .trim()
        .to_string();
    let after = again.rsplit(' ').next().unwrap().to_string();

    // Carrying on does not report the same question again.
    e.expect(
        124,
        &[
            "channel",
            "watch",
            "shop/build",
            "--after",
            &after,
            "--timeout",
            "500ms",
        ],
    );

    // The answer comes, the jobs goes on, and the second task fails.
    e.ok(&["task", "unblock", &one, "REST"]);
    e.ok(&["--as", "a", "task", "claim", &one]);
    e.ok(&["--as", "a", "task", "complete", &one, "api on cork/x/1"]);
    let mut w = e.spawn(&[
        "channel",
        "watch",
        "shop/build",
        "--after",
        &after,
        "--timeout",
        "20s",
    ]);
    std::thread::sleep(Duration::from_millis(500));
    e.ok(&["--as", "b", "task", "claim", &two]);
    e.ok(&["--as", "b", "task", "fail", &two, "too hard"]);
    assert_eq!(wait_exit(&mut w, Duration::from_secs(20)), 1);
    let out = String::from_utf8(w.wait_with_output().unwrap().stdout).unwrap();
    assert!(out.contains(&format!("cork task escalate {two}")), "{out}");

    // `task watch` follows one task; a finished one exits at once.
    let out = e.ok(&["--json", "task", "watch", &one]);
    let v: Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
    assert_eq!(v["watch"], "done");
    assert_eq!(e.state(&two), "failed");
}

/// 26.11 decision 2: today's names keep working in 0.5, each with a note
/// that says the new one. `post` and `workers` are gone.
#[test]
fn old_names_still_work_for_one_release() {
    let e = Env::new();
    let o = e.run(&["--as", "w", "--json", "tasks", "create", "jobs", "old"]);
    assert!(o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("`cork tasks` is now `cork task`"), "{err}");
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    let id = v["task"]["id"].as_str().unwrap().to_string();
    e.ok(&["reply", &id, "still here"]);
    assert_eq!(e.json(&["read", &id])["replies"][0]["text"], "still here");
    assert!(e.ok(&["channels"]).contains("jobs"));
    assert!(e.ok(&["skill"]).contains("worker"));
    assert!(e.ok(&["skill", "worker"]).contains("name: cork"));
    assert!(e.ok(&["whoami"]).contains("tester"));
    assert_eq!(e.run(&["serve", "status"]).status.code(), Some(0));
    let o = e.run(&["post", "jobs", "hi"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("`cork post` is gone"));
    assert_eq!(e.run(&["workers", "list"]).status.code(), Some(2));
}
