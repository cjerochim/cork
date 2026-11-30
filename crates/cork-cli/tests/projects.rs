//! Projects end to end (HANDOFF 23.12): folders you add, channels that
//! start with the project, one fleet in the home for every project, and
//! each task in its own copy of its folder. Only dummy `sh` commands run.

mod common;

use common::*;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A worker that reports where it ran and what it was told, and leaves a
/// file behind, so the test can see the copy and the person's folder.
const MODELS: &str = r#"
[keywords]
general = "Anything"

[model.dummy]
command = ["sh", "-c", "touch made-by-agent; printf '%s|%s|%s' \"$(pwd -P)\" \"$CORK_PROJECT\" \"$CORK_FOLDER\" > \"$CORK_RESULT\""]
tier = 1
cost = 0
keywords = ["general"]
"#;

/// A dummy lead: plans two children in its project's work, then finishes.
const LEAD: &str = r#"#!/bin/sh
set -e
cork --idempotency-key "$CORK_TASK-1" tasks create "$CORK_PROJECT/work" "child one" --label parent="$CORK_TASK" >/dev/null
cork --idempotency-key "$CORK_TASK-2" tasks create "$CORK_PROJECT/work" "child two" --label parent="$CORK_TASK" >/dev/null
echo "planned in $CORK_PROJECT" > "$CORK_RESULT"
"#;

fn run_in(e: &Env, dir: &Path, args: &[&str]) -> std::process::Output {
    e.cmd().current_dir(dir).args(args).output().unwrap()
}

fn ok_in(e: &Env, dir: &Path, args: &[&str]) -> String {
    let o = run_in(e, dir, args);
    assert_eq!(o.status.code(), Some(0), "{args:?}: {o:?}");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn create_in(e: &Env, dir: &Path, channel: &str, text: &str) -> Value {
    let out = ok_in(e, dir, &["--json", "tasks", "create", channel, text]);
    serde_json::from_str::<Value>(&out).unwrap()["task"].clone()
}

fn question(e: &Env, id: &str) -> String {
    e.json(&["tasks", "show", id])["task"]["question"]
        .as_str()
        .unwrap_or_default()
        .to_string()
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

fn fleet(e: &Env, pools: &str) -> Child {
    std::fs::write(e.home().join("models.toml"), MODELS).unwrap();
    std::fs::write(
        e.home().join("workers.toml"),
        format!("[fleet]\nname = \"one\"\nmodels = \"models.toml\"\n{pools}"),
    )
    .unwrap();
    let log = std::fs::File::create(e.home().join("fleet.log")).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let child = e
        .cmd()
        .current_dir(elsewhere.path())
        .args(["workers", "up"])
        .stdout(log.try_clone().unwrap())
        .stderr(log)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while e
        .run(&["workers", "status", "--fleet", "one"])
        .status
        .code()
        != Some(0)
    {
        assert!(Instant::now() < deadline, "the fleet did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    child
}

fn down(e: &Env, mut f: Child) {
    e.ok(&["workers", "down", "--now"]);
    wait_exit(&mut f, Duration::from_secs(15));
}

#[test]
fn add_list_and_remove_projects() {
    let e = Env::new();
    let a = tempfile::tempdir().unwrap();
    let shop = a.path().join("My Shop");
    std::fs::create_dir(&shop).unwrap();

    let out = ok_in(&e, &shop, &["projects", "add"]);
    assert!(out.contains("added project my-shop"), "{out}");
    // Again is a no-op.
    let out = ok_in(&e, &shop, &["projects", "add"]);
    assert!(out.contains("already a project"), "{out}");
    let list = e.json(&["projects"]);
    assert_eq!(list["projects"][0]["name"], "my-shop");
    assert_eq!(
        list["projects"][0]["folder"].as_str().unwrap(),
        real(&shop).to_str().unwrap()
    );

    // A taken name, a reserved name, a bad name, an agent: refused.
    let other = tempfile::tempdir().unwrap();
    let o = run_in(&e, other.path(), &["projects", "add", "--name", "my-shop"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("--name my-shop-2"),
        "{o:?}"
    );
    for name in ["work", "features", "cork", "Bad Name"] {
        let o = run_in(&e, other.path(), &["projects", "add", "--name", name]);
        assert_eq!(o.status.code(), Some(2), "{name}");
    }
    let o = e
        .cmd()
        .current_dir(other.path())
        .env("CORK_TASK", "01JABCDEFGHJKMNPQRSTVWXYZ0")
        .args(["projects", "add", "--name", "sneaky"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("agent"));
    // Folders inside the home cannot be projects.
    let o = run_in(&e, e.home(), &["projects", "add", "--name", "inside"]);
    assert_eq!(o.status.code(), Some(2));

    // Unknown projects are refused when a task is created, with a hint.
    let o = run_in(&e, other.path(), &["tasks", "create", "my-shp/work", "x"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("did you mean `my-shop`"),
        "{o:?}"
    );
    // Any channel of a known project, and channels outside projects, are fine.
    create_in(&e, other.path(), "my-shop/notes", "a note");
    create_in(&e, other.path(), "ideas", "an idea");

    // `features` inside the folder (or a subfolder) is the project's.
    let sub = shop.join("src");
    std::fs::create_dir(&sub).unwrap();
    let t = create_in(&e, &sub, "features", "Ship it");
    assert_eq!(t["channel"], "my-shop/features");
    // Outside, it stays plain.
    let t = create_in(&e, other.path(), "work", "legacy");
    assert_eq!(t["channel"], "work");

    // The board hears the names (never the folders) in cork/projects.
    let msgs = e.json(&["read", "cork/projects"]);
    let last = msgs["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["data"]["projects"], serde_json::json!(["my-shop"]));
    assert!(!last.to_string().contains(shop.to_str().unwrap()));

    let out = e.ok(&["projects", "remove", "my-shop"]);
    assert!(out.contains("untouched"), "{out}");
    assert!(shop.is_dir());
    assert_eq!(e.json(&["projects"])["projects"], serde_json::json!([]));
    e.expect(1, &["projects", "remove", "my-shop"]);
}

#[test]
fn each_task_runs_in_its_own_copy_of_its_project() {
    let e = Env::new();
    let root = tempfile::tempdir().unwrap();
    // `repo` is a git repo with a commit; `plain` is just a folder.
    let repo = root.path().join("repo");
    let plain = root.path().join("plain");
    std::fs::create_dir(&repo).unwrap();
    std::fs::create_dir(&plain).unwrap();
    std::fs::write(repo.join("README"), "repo").unwrap();
    std::fs::write(plain.join("notes.txt"), "plain").unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(
        &repo,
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
    ok_in(&e, &repo, &["projects", "add"]);
    ok_in(&e, &plain, &["projects", "add"]);

    let lead = e.home().join("lead.sh");
    std::fs::write(&lead, LEAD).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&lead, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Posted while `later` was a project, which is removed before any
    // worker takes it.
    let later = root.path().join("later");
    std::fs::create_dir(&later).unwrap();
    ok_in(&e, &later, &["projects", "add"]);
    let l = create_in(&e, root.path(), "later/work", "soon");
    e.ok(&["projects", "remove", "later"]);

    let f = fleet(
        &e,
        &format!(
            "[pool.w]\nmodel = \"dummy\"\nselect = \"*/work/\"\ncount = 2\n\
             [pool.lead]\nmodel = \"dummy\"\nselect = \"*/features/\"\ncount = 1\ncommand = [\"{}\"]\n",
            lead.display()
        ),
    );

    let a = create_in(&e, &repo, "work", "in the repo");
    let b = create_in(&e, &plain, "work", "in the plain folder");
    assert_eq!(a["channel"], "repo/work");
    assert_eq!(b["channel"], "plain/work");
    for (t, project, folder) in [(&a, "repo", &repo), (&b, "plain", &plain)] {
        let id = t["id"].as_str().unwrap();
        e.wait_state(id, "completed", Duration::from_secs(30));
        let r = e.json(&["tasks", "show", id])["task"]["result"]
            .as_str()
            .unwrap()
            .to_string();
        let parts: Vec<&str> = r.split('|').collect();
        let copy = real(
            &e.home()
                .join("worktrees")
                .join(project)
                .join(format!("{id}-1")),
        );
        assert_eq!(
            parts,
            [
                copy.to_str().unwrap(),
                project,
                real(folder).to_str().unwrap()
            ]
        );
        // The agent wrote in its copy, never in the person's folder.
        assert!(copy.join("made-by-agent").exists());
        assert!(!folder.join("made-by-agent").exists());
        // On its own branch.
        assert_eq!(
            git(&copy, &["branch", "--show-current"]),
            format!("cork/{id}/1")
        );
    }
    // The plain folder got git, with one starting commit holding its files.
    assert_eq!(git(&plain, &["log", "--format=%s"]), "cork: starting point");
    assert_eq!(git(&plain, &["ls-files"]), "notes.txt");
    // The repo kept its own history.
    assert_eq!(git(&repo, &["log", "--format=%s"]), "first");

    // The lead on `*/features/` plans in its own project's work.
    let feat = create_in(&e, &plain, "features", "Ship it");
    let fid = feat["id"].as_str().unwrap();
    e.wait_state(fid, "completed", Duration::from_secs(30));
    let kids = e.json(&["tasks", "list", "--label", &format!("parent={fid}")]);
    let kids = kids["tasks"].as_array().unwrap();
    assert_eq!(kids.len(), 2);
    for k in kids {
        assert_eq!(k["channel"], "plain/work");
        e.wait_state(
            k["id"].as_str().unwrap(),
            "completed",
            Duration::from_secs(30),
        );
    }

    // A project whose folder has gone blocks its task, with the reason.
    let gone = root.path().join("gone");
    std::fs::create_dir(&gone).unwrap();
    ok_in(&e, &gone, &["projects", "add"]);
    std::fs::remove_dir_all(&gone).unwrap();
    let g = create_in(&e, root.path(), "gone/work", "nowhere");
    let gid = g["id"].as_str().unwrap();
    e.wait_state(gid, "blocked", Duration::from_secs(30));
    let q = question(&e, gid);
    assert!(q.contains("is not there any more"), "{q}");

    // A project removed after its task was posted: blocked too.
    let lid = l["id"].as_str().unwrap();
    e.wait_state(lid, "blocked", Duration::from_secs(30));
    let q = question(&e, lid);
    assert!(q.contains("not a project on this machine"), "{q}");
    down(&e, f);

    // Prune removes copies of settled tasks; branches stay.
    let aid = a["id"].as_str().unwrap();
    let copy = e.home().join("worktrees/repo").join(format!("{aid}-1"));
    assert!(copy.exists());
    let out = e.ok(&["projects", "prune", "--older", "0s"]);
    assert!(
        out.contains(copy.file_name().unwrap().to_str().unwrap()),
        "{out}"
    );
    assert!(!copy.exists());
    assert!(!git(&repo, &["branch", "--list", &format!("cork/{aid}/1")]).is_empty());
}
