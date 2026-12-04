//! Teams end to end (HANDOFF 24.16): a team per folder, one board for
//! everything. A team only takes its project's cards and only works in
//! copies of its folder; teams are picked by name, project first; edits
//! apply while it runs; one cap holds across every team on the machine.
//! Only dummy `sh` commands run.

mod common;

use common::*;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A worker that logs when it starts and ends, reports where it ran and
/// what it was told, and leaves a file behind, so the test can see the
/// copy and the person's folder.
const MODELS: &str = r#"
[keywords]
general = "Anything"

[model.dummy]
command = ["sh", "-c", "echo \"start $(date +%s%N)\" >> \"$LOG\"; sleep \"${NAP:-0}\"; echo \"end $(date +%s%N)\" >> \"$LOG\"; touch made-by-agent; printf '%s|%s|%s' \"$(pwd -P)\" \"$CORK_PROJECT\" \"$CORK_FOLDER\" > \"$CORK_RESULT\""]
tier = 1
cost = 0
keywords = ["general"]

[model.lead]
command = ["sh", "-c", "cork --idempotency-key \"$CORK_TASK-1\" tasks create \"$CORK_PROJECT/work\" 'child one' --label parent=\"$CORK_TASK\" >/dev/null && cork --idempotency-key \"$CORK_TASK-2\" tasks create \"$CORK_PROJECT/work\" 'child two' --label parent=\"$CORK_TASK\" >/dev/null && echo \"planned in $CORK_PROJECT\" > \"$CORK_RESULT\""]
tier = 1
cost = 0
keywords = ["general"]
"#;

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

fn ok_in(e: &Env, dir: &Path, args: &[&str]) -> String {
    let o = run_in(e, dir, args);
    assert_eq!(o.status.code(), Some(0), "{args:?}: {o:?}");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn json_in(e: &Env, dir: &Path, args: &[&str]) -> Value {
    let mut a = vec!["--json"];
    a.extend_from_slice(args);
    serde_json::from_str(&ok_in(e, dir, &a)).unwrap()
}

fn create_in(e: &Env, dir: &Path, channel: &str, text: &str) -> Value {
    json_in(e, dir, &["task", "create", channel, text])["task"].clone()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {o:?}");
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap()
}

/// A home `cork.toml` with these teams and the dummy models, and a log the
/// workers write.
fn home(e: &Env, teams: &str) -> PathBuf {
    std::fs::write(e.home().join("cork.toml"), format!("{teams}\n{MODELS}")).unwrap();
    let log = e.home().join("runs.log");
    e.set_env("LOG", log.to_str().unwrap());
    log
}

/// A folder named `name` in `parent`.
fn folder(parent: &Path, name: &str) -> PathBuf {
    let d = parent.join(name);
    std::fs::create_dir_all(&d).unwrap();
    real(&d)
}

/// `cork team up [args]` in `dir`, once its team answers.
fn up(e: &Env, dir: &Path, args: &[&str]) -> Child {
    let name = dir.file_name().unwrap().to_string_lossy().to_string();
    let log = std::fs::File::create(e.home().join(format!("team-{name}.log"))).unwrap();
    let child = e
        .cmd()
        .current_dir(dir)
        .args(["team", "up", "--foreground"])
        .args(args)
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    until("the team to start", Duration::from_secs(20), || {
        run_in(e, dir, &["team", "status"]).status.success()
    });
    child
}

fn down(e: &Env, project: &str, mut team: Child) {
    e.ok(&["team", "down", "--now", "--project", project]);
    wait_exit(&mut team, Duration::from_secs(15));
}

fn result(e: &Env, id: &str) -> Vec<String> {
    e.json(&["task", "show", id])["task"]["result"]
        .as_str()
        .unwrap_or_default()
        .split('|')
        .map(String::from)
        .collect()
}

fn claimers(e: &Env, id: &str) -> Vec<String> {
    e.json(&["task", "history", id])["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|ev| ev["type"] == "TaskClaimed")
        .filter_map(|ev| ev["data"]["holder"]["profile"].as_str().map(String::from))
        .collect()
}

/// Every roster the teams posted to `cork/fleet`.
fn rosters(e: &Env) -> Vec<Value> {
    e.ok(&["board", "export"])
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|ev| {
            ev["type"] == "MessagePosted" && ev["data"]["labels"]["fleet.roster"].is_string()
        })
        .map(|ev| ev["data"]["data"].clone())
        .collect()
}

#[test]
fn a_team_works_only_its_own_folder() {
    let e = Env::new();
    home(
        &e,
        "default = \"dummy\"\n\
         [team.dummy.pool.w]\nmodel = \"dummy\"\ncount = 2\n",
    );
    let t = tempfile::tempdir().unwrap();
    // One project is a git repo, the other a plain folder.
    let a = folder(t.path(), "Alpha");
    git(&a, &["init", "-q"]);
    std::fs::write(a.join("readme.md"), "alpha").unwrap();
    git(&a, &["add", "-A"]);
    git(
        &a,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "first",
        ],
    );
    let b = folder(t.path(), "beta");
    std::fs::write(b.join("notes.txt"), "beta").unwrap();

    let ta = up(&e, &a, &[]);
    let tb = up(&e, &b, &[]);

    // Inside a folder, `work` is short for its project's.
    let a1 = create_in(&e, &a, "work", "one for alpha");
    assert_eq!(a1["channel"], "alpha/work");
    let b1 = create_in(&e, &b, "work", "one for beta");
    assert_eq!(b1["channel"], "beta/work");
    // From another project's folder, the full channel goes to that project.
    let b2 = create_in(&e, &a, "beta/work", "two for beta");
    for id in [&a1, &b1, &b2] {
        e.wait_state(
            id["id"].as_str().unwrap(),
            "completed",
            Duration::from_secs(40),
        );
    }
    for (id, project, dir) in [(&a1, "alpha", &a), (&b1, "beta", &b), (&b2, "beta", &b)] {
        let id = id["id"].as_str().unwrap();
        let r = result(&e, id);
        let copies = real(&e.home().join("worktrees").join(project));
        assert!(Path::new(&r[0]).starts_with(&copies), "{r:?}");
        assert_eq!(r[1], project);
        assert_eq!(Path::new(&r[2]), dir.as_path());
        // Only the project's own team took it.
        for c in claimers(&e, id) {
            assert!(c.starts_with(&format!("{project}-")), "{c}");
        }
    }
    // Nobody wrote in the person's folders. The plain one became a repo
    // with one commit; the repo kept its own.
    assert!(!a.join("made-by-agent").exists());
    assert!(!b.join("made-by-agent").exists());
    assert_eq!(git(&b, &["log", "--format=%s"]), "cork: starting point");
    assert_eq!(git(&a, &["log", "--format=%s"]), "first");

    // The board hears each team's project and team, never its folder.
    let rosters = rosters(&e);
    assert!(
        rosters
            .iter()
            .any(|r| r["project"] == "alpha" && r["team"] == "dummy")
    );
    let text = serde_json::to_string(&rosters).unwrap();
    assert!(
        !text.contains(a.to_str().unwrap()),
        "folders stay off the board"
    );
    // `cork projects` lists them with their teams.
    let p = e.json(&["projects"]);
    let names: Vec<&str> = p["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["alpha", "beta"]);
    assert_eq!(p["projects"][0]["team"], "dummy");

    down(&e, "alpha", ta);
    down(&e, "beta", tb);
    // `add` and `remove` are gone, and say what to do instead.
    let o = e.run(&["projects", "add"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("cork team up"));
}

#[test]
fn teams_are_picked_by_name_project_first_and_edits_apply_while_running() {
    let e = Env::new();
    home(
        &e,
        "default = \"dummy\"\n\
         [team.dummy.pool.w]\nmodel = \"dummy\"\ncount = 2\n\
         [team.cheap.pool.w]\nmodel = \"dummy\"\n",
    );
    let t = tempfile::tempdir().unwrap();
    let shared = folder(t.path(), "shared");
    std::fs::write(
        shared.join("teams.toml"),
        "[team.wide.pool.w]\nmodel = \"dummy\"\ncount = 3\n",
    )
    .unwrap();
    let p = folder(t.path(), "shop");
    // The project's own `dummy` hides home's, and it reads a shared file.
    std::fs::write(
        p.join("cork.toml"),
        "default = \"dummy\"\ninclude = [\"../shared/teams.toml\"]\n\
         [team.dummy.pool.w]\nmodel = \"dummy\"\ncount = 1\n",
    )
    .unwrap();

    let l = json_in(&e, &p, &["team", "list"]);
    assert_eq!(l["project"], "shop");
    let rows = l["teams"].as_array().unwrap();
    let row = |n: &str, hidden: bool| {
        rows.iter()
            .find(|r| r["team"] == n && r["hidden"] == hidden)
            .unwrap_or_else(|| panic!("{n} {hidden}: {rows:?}"))
            .clone()
    };
    assert!(
        row("dummy", false)["file"]
            .as_str()
            .unwrap()
            .ends_with("shop/cork.toml")
    );
    assert_eq!(
        row("dummy", true)["file"].as_str().unwrap(),
        real(e.home()).join("cork.toml").to_str().unwrap()
    );
    assert!(
        row("wide", false)["file"]
            .as_str()
            .unwrap()
            .ends_with("shared/teams.toml")
    );
    assert_eq!(row("dummy", false)["default"], true);
    row("cheap", false);

    let team = up(&e, &p, &[]);
    let pool = |e: &Env| {
        let s = json_in(e, &p, &["team", "status"]);
        assert!(s["team"]["name"].as_str().is_some(), "{s}");
        s
    };
    let s = pool(&e);
    assert_eq!(s["team"]["name"], "dummy");
    assert_eq!(
        s["pools"][0]["target"], 1,
        "the project's dummy, not home's"
    );

    // Edit the count: the running team follows, with no reload.
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(
        p.join("cork.toml"),
        "default = \"dummy\"\ninclude = [\"../shared/teams.toml\"]\n\
         [team.dummy.pool.w]\nmodel = \"dummy\"\ncount = 3\n",
    )
    .unwrap();
    until("the edit to apply", Duration::from_secs(15), || {
        pool(&e)["pools"][0]["target"] == 3
    });
    // Scale is a quick override, and status says so.
    ok_in(&e, &p, &["team", "scale", "w", "+1"]);
    let s = pool(&e);
    assert_eq!(s["pools"][0]["target"], 4);
    assert_eq!(s["pools"][0]["file_count"], 3);
    let text = ok_in(&e, &p, &["team", "status"]);
    assert!(
        text.contains("w scaled to 4 by hand (the file says 3)"),
        "{text}"
    );

    // An agent cannot change a team.
    let o = e
        .cmd()
        .current_dir(&p)
        .env("CORK_TASK", "01ABC")
        .args(["team", "scale", "w", "1"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{o:?}");

    // Asking for the same team leaves it; another one swaps in.
    let out = ok_in(&e, &p, &["team", "up", "dummy"]);
    assert!(out.contains("already running"), "{out}");
    ok_in(&e, &p, &["team", "up", "wide"]);
    let s = pool(&e);
    assert_eq!(s["team"]["name"], "wide");
    until("the swap", Duration::from_secs(10), || {
        pool(&e)["pools"][0]["target"] == 3
    });
    down(&e, "shop", team);
}

#[test]
fn same_names_are_refused_and_a_short_name_needs_a_project() {
    let e = Env::new();
    home(
        &e,
        "default = \"dummy\"\n[team.dummy.pool.w]\nmodel = \"dummy\"\n",
    );
    let t = tempfile::tempdir().unwrap();
    let x = folder(&t.path().join("x"), "app");
    let y = folder(&t.path().join("y"), "app");
    let team = up(&e, &x, &[]);

    let o = run_in(&e, &y, &["team", "up"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("already running from another folder") && err.contains("name ="),
        "{err}"
    );
    // Once it is a project of its own (it has a cork.toml), posting from it
    // is refused too, so a card can't reach the other folder's team.
    std::fs::write(y.join("cork.toml"), "").unwrap();
    let o = run_in(&e, &y, &["task", "create", "work", "x"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    // With a name of its own, it is fine.
    std::fs::write(y.join("cork.toml"), "name = \"app-y\"\n").unwrap();
    let c = create_in(&e, &y, "work", "y's");
    assert_eq!(c["channel"], "app-y/work");

    // Outside a project, the short `work` is refused, naming the projects
    // the board knows; a channel named in full is fine from anywhere (26.3).
    let elsewhere = tempfile::tempdir().unwrap();
    let o = run_in(&e, elsewhere.path(), &["task", "create", "work", "x"]);
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("not in a project's folder"), "{err}");
    assert!(err.contains("`app`"), "{err}");
    create_in(&e, elsewhere.path(), "app/work", "named in full");
    // A project with no team yet is fine too: its work waits for one.
    create_in(
        &e,
        elsewhere.path(),
        "later/work",
        "for a team not started yet",
    );
    down(&e, "app", team);
}

/// The most workers running at once, from the start and end lines.
fn most_at_once(log: &Path) -> usize {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let mut ev: Vec<(u128, i32)> = text
        .lines()
        .filter_map(|l| {
            let (k, t) = l.split_once(' ')?;
            Some((t.parse().ok()?, if k == "start" { 1 } else { -1 }))
        })
        .collect();
    ev.sort();
    let (mut now, mut most) = (0i32, 0i32);
    for (_, d) in ev {
        now += d;
        most = most.max(now);
    }
    most as usize
}

#[test]
fn one_cap_holds_across_every_team() {
    let e = Env::new();
    let log = home(
        &e,
        "default = \"dummy\"\nmax_workers = 2\n\
         [team.dummy.pool.w]\nmodel = \"dummy\"\ncount = 3\nenv = { NAP = \"1\" }\n",
    );
    let t = tempfile::tempdir().unwrap();
    let a = folder(t.path(), "one");
    let b = folder(t.path(), "two");
    let ta = up(&e, &a, &[]);
    let tb = up(&e, &b, &[]);
    let mut ids = vec![];
    for i in 0..4 {
        ids.push(
            create_in(&e, &a, "work", &format!("a{i}"))["id"]
                .as_str()
                .unwrap()
                .to_string(),
        );
        ids.push(
            create_in(&e, &b, "work", &format!("b{i}"))["id"]
                .as_str()
                .unwrap()
                .to_string(),
        );
    }
    let mut saw_wait = false;
    let deadline = Instant::now() + Duration::from_secs(60);
    while ids.iter().any(|id| e.state(id) != "completed") {
        assert!(Instant::now() < deadline, "the tasks did not finish");
        let s = json_in(&e, &a, &["team", "status"]);
        assert!(s["team"]["slots_in_use"].as_u64().unwrap() <= 2, "{s}");
        saw_wait |= s["team"]["waiting"].as_u64().unwrap_or(0) > 0;
        std::thread::sleep(Duration::from_millis(200));
    }
    let most = most_at_once(&log);
    assert_eq!(most, 2, "never more than the cap, and the cap is used");
    assert!(saw_wait, "a team waited for a slot");
    // `cork team status` outside any project shows every team.
    let all = e.json(&["team", "status"]);
    assert_eq!(all["teams"].as_array().unwrap().len(), 2, "{all}");
    down(&e, "one", ta);
    down(&e, "two", tb);
}

/// 26.5: a task's copy starts with the work of the tasks it waited on; a
/// branch that clashes is left out and named in `$CORK_UNMERGED`. Once a
/// channel settles, Cork tidies the copies and the branches another holds.
#[test]
fn a_dependent_task_starts_with_its_dependencies_merged() {
    let e = Env::new();
    home(
        &e,
        "default = \"build\"\n[team.build.pool.b]\nmodel = \"builder\"\ncount = 2\n",
    );
    let mut models = std::fs::read_to_string(e.home().join("cork.toml")).unwrap();
    // Writes `<text>.txt` holding its own id, commits it, and reports the
    // .txt files its copy has and what Cork could not merge.
    models.push_str(
        r#"
[model.builder]
command = ["sh", "-c", "echo \"$CORK_TASK\" > \"$CORK_TASK_TEXT.txt\" && git add -A && git -c user.name=t -c user.email=t@t commit -qm \"$CORK_TASK_TEXT\" && printf '%s|%s' \"$(ls *.txt | tr '\\n' ' ')\" \"$CORK_UNMERGED\" > \"$CORK_RESULT\""]
tier = 1
cost = 0
keywords = ["general"]
"#,
    );
    std::fs::write(e.home().join("cork.toml"), models).unwrap();
    let t = tempfile::tempdir().unwrap();
    let p = folder(t.path(), "Plan");
    std::fs::write(p.join("readme.md"), "plan").unwrap();
    let team = up(&e, &p, &[]);
    let id = |v: Value| v["id"].as_str().unwrap().to_string();

    let a = id(create_in(&e, &p, "work", "a"));
    let b = id(create_in(&e, &p, "work", "b"));
    let c = id(json_in(
        &e,
        &p,
        &["task", "create", "work", "c", "--after", &a, "--after", &b],
    )["task"]
        .clone());
    e.wait_state(&c, "completed", Duration::from_secs(40));
    assert_eq!(result(&e, &c), ["a.txt b.txt c.txt ", ""]);

    // The channel has settled, so Cork tidies (26.5): every copy goes, and
    // so do the branches of a and b, whose work c's branch holds.
    let branches = || {
        let o = std::process::Command::new("git")
            .args(["branch", "--list", "cork/*", "--format=%(refname:short)"])
            .current_dir(&p)
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap()
    };
    let copies = e.home().join("worktrees").join("plan");
    let empty = |d: &std::path::Path| {
        std::fs::read_dir(d)
            .map(|r| {
                r.flatten()
                    .all(|x| x.file_name().to_string_lossy().starts_with('.'))
            })
            .unwrap_or(true)
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !(empty(&copies) && branches().lines().count() == 1) {
        assert!(
            std::time::Instant::now() < deadline,
            "not tidied: {}",
            branches()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(branches().trim(), format!("cork/{c}/1"));
    // A task posted later that waits on a still gets a's work, from c's branch.
    let g = id(json_in(&e, &p, &["task", "create", "work", "g", "--after", &a])["task"].clone());
    e.wait_state(&g, "completed", Duration::from_secs(40));
    assert_eq!(result(&e, &g), ["a.txt b.txt c.txt g.txt ", ""]);

    // Two tasks write the same file: the second branch clashes.
    let d = id(create_in(&e, &p, "work", "same"));
    let x = id(create_in(&e, &p, "work", "same"));
    let f = id(json_in(
        &e,
        &p,
        &["task", "create", "work", "f", "--after", &d, "--after", &x],
    )["task"]
        .clone());
    e.wait_state(&f, "completed", Duration::from_secs(40));
    assert_eq!(result(&e, &f), ["f.txt same.txt ", &format!("cork/{x}/1")]);
    down(&e, "plan", team);
}

/// 26.6: a 0.4 home's `teams.toml` and `models.toml` become one `cork.toml`,
/// once; the old files stay, unused.
#[test]
fn a_0_4_home_moves_to_one_cork_toml() {
    let e = Env::new();
    let teams = "# my teams: `cork tasks create`\ndefault = \"two\"\nmax_workers = 5\n\
                 [team.two.pool.w]\nmodel = \"dummy\"\ncount = 2\n\
                 [team.two.pool.lead]\nmodel = \"dummy\"\nselect = \"features/\"\n";
    std::fs::write(e.home().join("teams.toml"), teams).unwrap();
    std::fs::write(e.home().join("models.toml"), MODELS).unwrap();
    let t = tempfile::tempdir().unwrap();
    let shop = folder(t.path(), "Shop");
    let o = run_in(&e, &shop, &["team", "list"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("✓ moved your settings into") && err.contains("cork.toml"),
        "{err}"
    );
    // A lead pool is named once, as the file moves.
    assert!(
        err.contains("! team two has a lead pool, `lead`, taking features/"),
        "{err}"
    );
    let names = |o: &std::process::Output| -> Vec<String> {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| l.split_whitespace().next().map(str::to_string))
            .collect()
    };
    assert!(names(&o).contains(&"two".to_string()), "{o:?}");
    let joined = std::fs::read_to_string(e.home().join("cork.toml")).unwrap();
    // The text is kept, comments and all.
    assert!(
        joined.contains("# my teams: `cork task create`") && joined.contains("[model.dummy]"),
        "{joined}"
    );
    assert!(e.home().join("teams.toml").is_file());
    assert!(e.home().join("models.toml").is_file());
    // The old files are no longer read: a team only they name is gone.
    std::fs::write(
        e.home().join("teams.toml"),
        format!("{teams}[team.old.pool.w]\nmodel = \"dummy\"\n"),
    )
    .unwrap();
    // File times can be coarse: make the edit plainly later than the move.
    std::fs::File::options()
        .write(true)
        .open(e.home().join("teams.toml"))
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    let o = run_in(&e, &shop, &["team", "list"]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(!err.contains("moved your settings"), "{err}");
    assert!(!err.contains("lead pool"), "{err}");
    // An edit to the old file after the move is pointed out.
    assert!(
        err.contains("! teams.toml changed after your settings moved into cork.toml"),
        "{err}"
    );
    assert!(!err.contains("models.toml changed"), "{err}");
    assert!(!names(&o).contains(&"old".to_string()), "{o:?}");
    // Nothing was written into the project's folder.
    assert_eq!(std::fs::read_dir(&shop).unwrap().count(), 0);
}
