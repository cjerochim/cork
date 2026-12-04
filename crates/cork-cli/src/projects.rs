//! Projects (HANDOFF 23, 24): a project is a folder, and the first part of
//! a channel (`shop/work`). Nothing is registered (24): a
//! folder is known as a project when it has a `cork.toml`, or when a team
//! was started in it on this machine. The wrapper runs each task of a
//! project in its own copy of the folder: a git worktree under
//! `<home>/worktrees`.

use cork_client::{Client, ClientError};
use cork_core::channel::{RESERVED_PROJECTS, WORK, project_of};
use cork_fleet::team::PROJECT_FILE;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

fn usage(msg: impl Into<String>) -> ClientError {
    ClientError::new("usage", msg)
}

/// A project name from a folder name: lowercase, `[a-z0-9_-]`, at most 32
/// characters. The same rule names fleets (21.3).
pub fn slug(raw: &str) -> String {
    let s: String = raw
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let s: String = s.trim_matches('-').chars().take(32).collect();
    s.trim_end_matches('-').to_string()
}

fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 32
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        && !n.starts_with('-')
}

/// A team this machine has started, from `<home>/teams/<project>.json`.
#[derive(Debug, Clone)]
pub struct Record {
    pub project: String,
    pub team: Option<String>,
    pub folder: PathBuf,
    /// Set while the team runs.
    pub pid: Option<u32>,
}

impl Record {
    pub fn running(&self) -> bool {
        self.pid
            .is_some_and(|p| unsafe { libc::kill(p as i32, 0) } == 0)
    }
}

/// Every team record on this machine, by project.
pub fn records(home: &Path) -> BTreeMap<String, Record> {
    let mut out = BTreeMap::new();
    let Ok(rd) = std::fs::read_dir(home.join("teams")) else {
        return out;
    };
    for e in rd.flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let Some(v) = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            continue;
        };
        let (Some(project), Some(folder)) = (v["project"].as_str(), v["folder"].as_str()) else {
            continue;
        };
        out.insert(
            project.to_string(),
            Record {
                project: project.to_string(),
                team: v["team"].as_str().map(String::from),
                folder: PathBuf::from(folder),
                pid: v["pid"].as_u64().map(|p| p as u32),
            },
        );
    }
    out
}

/// A project folder, found from where you are.
#[derive(Debug, Clone)]
pub struct Here {
    pub name: String,
    pub root: PathBuf,
}

fn cwd() -> Option<PathBuf> {
    std::env::current_dir()
        .ok()
        .and_then(|d| std::fs::canonicalize(d).ok())
}

/// The project you are in (24.8): the nearest folder, going up from `dir`,
/// that has a `cork.toml` or had a team started in it. `None` outside any.
pub fn known(home: &Path, dir: &Path) -> Result<Option<Here>, ClientError> {
    let recs = records(home);
    for d in dir.ancestors() {
        if d.join(PROJECT_FILE).is_file() {
            return Ok(Some(Here {
                name: name_of(d)?,
                root: d.to_path_buf(),
            }));
        }
        if let Some(r) = recs.values().find(|r| r.folder == d) {
            return Ok(Some(Here {
                name: r.project.clone(),
                root: d.to_path_buf(),
            }));
        }
    }
    Ok(None)
}

/// The project you are in, from the current folder.
pub fn here(home: &Path) -> Result<Option<Here>, ClientError> {
    match cwd() {
        Some(d) => known(home, &d),
        None => Ok(None),
    }
}

/// Where `cork team up` makes a project (24.8): the known project you are
/// in, else the top of the git repo you are in, else this folder.
pub fn root_for_team(home: &Path) -> Result<Here, ClientError> {
    let dir = cwd().ok_or_else(|| usage("cannot read the current folder"))?;
    if let Some(h) = known(home, &dir)? {
        return Ok(h);
    }
    let root = Command::new("git")
        .arg("-C")
        .arg(&dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .and_then(|p| std::fs::canonicalize(p).ok())
        .unwrap_or(dir);
    Ok(Here {
        name: name_of(&root)?,
        root,
    })
}

/// A project's name: `name =` in its `cork.toml`, else its folder's name.
pub fn name_of(root: &Path) -> Result<String, ClientError> {
    let from_file = match std::fs::read_to_string(root.join(PROJECT_FILE)) {
        Ok(text) => {
            let t: toml::Table = toml::from_str(&text)
                .map_err(|e| usage(format!("{}: {e}", root.join(PROJECT_FILE).display())))?;
            t.get("name").and_then(|v| v.as_str()).map(String::from)
        }
        Err(_) => None,
    };
    let name = match &from_file {
        Some(n) => n.clone(),
        None => slug(&root.file_name().unwrap_or_default().to_string_lossy()),
    };
    if !valid_name(&name) {
        return Err(usage(format!(
            "project name `{name}` (from {}) must be 1-32 of [a-z0-9_-]; set `name = \"...\"` in its cork.toml",
            root.display()
        )));
    }
    if RESERVED_PROJECTS.contains(&name.as_str()) {
        return Err(usage(format!(
            "`{name}` cannot be a project's name ({} are reserved); set `name = \"...\"` in {}",
            RESERVED_PROJECTS.join(", "),
            root.join(PROJECT_FILE).display()
        )));
    }
    Ok(name)
}

/// Refuse a second folder with a running team's name on this machine (24.8).
pub fn check_same_name(home: &Path, h: &Here) -> Result<(), ClientError> {
    if let Some(r) = records(home).get(&h.name)
        && r.folder != h.root
        && r.running()
    {
        return Err(usage(format!(
            "a team for `{}` is already running from another folder, {}; set `name = \"...\"` in {}",
            h.name,
            r.folder.display(),
            h.root.join(PROJECT_FILE).display()
        )));
    }
    Ok(())
}

/// A hash of this machine and a folder, for the board: never the path (24.8).
pub fn folder_id(folder: &Path) -> String {
    let machine = std::fs::read_to_string("/etc/machine-id")
        .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))
        .unwrap_or_else(|_| {
            Command::new("hostname")
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default()
        });
    // FNV-1a, 64 bits: stable across builds, unlike std's hasher.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in machine
        .trim()
        .bytes()
        .chain([0])
        .chain(folder.to_string_lossy().bytes())
    {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// The projects the board knows: any channel shaped like a project's.
pub async fn board_projects(client: &Client) -> Vec<String> {
    let Ok(v) = client.get("/channels").await else {
        return vec![];
    };
    let Ok(c) = serde_json::from_value::<cork_api::ChannelsOut>(v) else {
        return vec![];
    };
    let mut out: Vec<String> = c
        .channels
        .iter()
        .filter_map(|c| project_of(&c.path).map(String::from))
        .collect();
    out.sort();
    out.dedup();
    out
}

fn closest<'a>(w: &str, names: &'a [String]) -> Option<&'a str> {
    let (d, best) = names
        .iter()
        .map(|k| (cork_fleet::catalog::edit_distance(w, k), k.as_str()))
        .min()?;
    (d <= (w.chars().count() / 3).max(2)).then_some(best)
}

/// A channel as typed, with the short `work` filled in inside a project
/// (24.9). Nothing else is checked: a lead may claim a channel nothing has
/// been posted to yet.
pub fn fill_short(home: &Path, channel: &str) -> Result<String, ClientError> {
    let ch = channel.trim().trim_matches('/');
    if ch.split('/').next() == Some(WORK)
        && let Some(h) = here(home)?
    {
        return Ok(format!("{}/{ch}", h.name));
    }
    Ok(ch.to_string())
}

/// The channel a new task goes to (24.9). Inside a project, `work` (and
/// channels under it) is short for that project's. A
/// channel shaped like `<p>/features` or `<p>/work` must name a project the
/// board or this machine knows. Returns the channel, and whether it was
/// filled in.
pub async fn resolve_channel(
    home: &Path,
    client: &Client,
    channel: &str,
) -> Result<(String, bool), ClientError> {
    let ch = channel.trim().trim_matches('/');
    let first = ch.split('/').next().unwrap_or("");
    if first == WORK {
        if let Some(h) = here(home)? {
            check_same_name(home, &h)?;
            return Ok((format!("{}/{ch}", h.name), true));
        }
        return Ok((ch.to_string(), false));
    }
    if let Some(name) = project_of(ch) {
        let recs = records(home);
        if recs.contains_key(name) || here(home)?.is_some_and(|h| h.name == name) {
            return Ok((ch.to_string(), false));
        }
        let mut names = board_projects(client).await;
        if names.iter().any(|n| n == name) {
            return Ok((ch.to_string(), false));
        }
        names.extend(recs.into_keys());
        names.sort();
        names.dedup();
        let hint = match closest(name, &names) {
            Some(c) => format!("; did you mean `{c}`?"),
            None if names.is_empty() => String::new(),
            None => format!("; the projects are {}", names.join(", ")),
        };
        return Err(usage(format!(
            "`{ch}` is for project `{name}`, which has no cards and no team{hint} \
             Post its first card from inside its folder, or start its team there with `cork team up`."
        )));
    }
    Ok((ch.to_string(), false))
}

/// Where a task's agent works: its own copy of the project folder.
pub struct Place {
    pub project: String,
    /// The person's folder.
    pub folder: PathBuf,
    /// Where the agent starts: inside the copy.
    pub cwd: PathBuf,
    /// Branches of the tasks this one waited on that clashed, so Cork left
    /// them for the agent to merge (26.5). Handed over as `$CORK_UNMERGED`.
    pub unmerged: Vec<String>,
}

/// The folder a task's agent works from (24.7): the team's, when a team
/// runs it (`folder`); by hand, the project you are in, if it is the
/// task's. `Err` is why the task must wait for a person (the wrapper
/// blocks it with this text). `None`: the task belongs to no project.
pub fn project_for(
    home: &Path,
    channel: &str,
    given: Option<(&str, &Path)>,
) -> Result<Option<(String, PathBuf)>, String> {
    let Some(name) = project_of(channel) else {
        return Ok(None);
    };
    if let Some((p, f)) = given {
        if p != name {
            return Err(format!(
                "this task is for project `{name}`, but the team that took it works on `{p}`"
            ));
        }
        return Ok(Some((name.to_string(), f.to_path_buf())));
    }
    match here(home).map_err(|e| e.message.clone())? {
        Some(h) if h.name == name => Ok(Some((h.name, h.root))),
        _ => Err(format!(
            "this task is for project `{name}`, and it was run outside that project's folder. \
             Run it from the folder, or start the project's team there with `cork team up`, then unblock this task."
        )),
    }
}

/// Make the task's copy of the project folder (23.7), and say where the
/// agent starts. A folder that is not in a git repo gets `git init` and a
/// first commit, `cork: starting point`, the first time.
///
/// A new copy starts with the work of the tasks this one waited on: each
/// one's newest branch, `cork/<dep>/<n>`, is merged in, in order (26.5). One
/// that clashes is left out and named in [`Place::unmerged`], for the agent.
pub fn prepare(
    home: &Path,
    project: &str,
    folder: &Path,
    task: &str,
    attempt: u32,
    deps: &[String],
) -> Result<Place, String> {
    if !folder.is_dir() {
        return Err(format!(
            "the folder of project `{project}`, {}, is not there any more. \
             Put it back, or start the project's team in its new folder, then unblock this task.",
            folder.display()
        ));
    }
    let base = home.join("worktrees").join(project);
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let _lock = Lock::take(&base.join(".lock"))?;
    let top = match git_out(folder, &["rev-parse", "--show-toplevel"]) {
        Ok(t) => PathBuf::from(t),
        Err(_) => {
            git(folder, &["init", "-q"])?;
            folder.to_path_buf()
        }
    };
    let top = std::fs::canonicalize(&top).unwrap_or(top);
    let folder = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    if git_out(&top, &["rev-parse", "--verify", "-q", "HEAD"]).is_err() {
        git(&top, &["add", "-A"])?;
        git(
            &top,
            &[
                "-c",
                "user.name=Cork",
                "-c",
                "user.email=cork@localhost",
                "commit",
                "-q",
                "--allow-empty",
                "--no-verify",
                "-m",
                "cork: starting point",
            ],
        )?;
    }
    let copy = base.join(format!("{task}-{attempt}"));
    let branch = format!("cork/{task}/{attempt}");
    let mut unmerged = vec![];
    if !copy.exists() {
        let copy_s = copy.to_string_lossy().into_owned();
        let has_branch = git_out(
            &top,
            &[
                "rev-parse",
                "--verify",
                "-q",
                &format!("refs/heads/{branch}"),
            ],
        )
        .is_ok();
        if has_branch {
            git(&top, &["worktree", "add", "-q", &copy_s, &branch])?;
        } else {
            git(
                &top,
                &["worktree", "add", "-q", "-b", &branch, &copy_s, "HEAD"],
            )?;
            unmerged = merge_dependencies(&top, &base, &copy, deps)?;
        }
    }
    let rel = folder.strip_prefix(&top).unwrap_or(Path::new(""));
    Ok(Place {
        project: project.to_string(),
        folder: folder.clone(),
        cwd: copy.join(rel),
        unmerged,
    })
}

/// The newest branch a task made in this repo: `cork/<task>/<n>` with the
/// highest `n`. The attempt that completed is the last one.
fn newest_branch(top: &Path, task: &str) -> Option<String> {
    let list = git_out(
        top,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            &format!("refs/heads/cork/{task}/"),
        ],
    )
    .ok()?;
    list.lines()
        .filter_map(|b| Some((b.rsplit('/').next()?.parse::<u32>().ok()?, b)))
        .max()
        .map(|(_, b)| b.to_string())
}

/// The branch that holds a task's work: its newest own branch, or, once
/// Cork tidied that away (26.5), the branch it was found inside.
fn branch_with(top: &Path, base: &Path, task: &str) -> Option<String> {
    let tidied = tidied(base);
    let mut task = task.to_string();
    for _ in 0..64 {
        if let Some(b) = newest_branch(top, &task) {
            return Some(b);
        }
        task = tidied.get(&task)?.clone();
    }
    None
}

/// Where tidied tasks' work went: `<task> <task whose branch holds it>`.
const TIDIED: &str = ".tidied";

fn tidied(base: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(base.join(TIDIED))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// A settled task, as tidying sees it.
pub struct Settled {
    pub id: String,
    pub completed: bool,
}

/// Tidy a project after one of its channels has settled (26.5): remove the
/// copies of its tasks, and the branch of each completed task whose work is
/// already inside another completed task's branch. Branches of failed and
/// canceled tasks stay. Returns what it removed, for the log.
pub fn tidy(home: &Path, project: &str, folder: &Path, tasks: &[Settled]) -> Vec<String> {
    let base = home.join("worktrees").join(project);
    let Ok(_lock) = Lock::take(&base.join(".lock")) else {
        return vec![];
    };
    let mut done = vec![];
    let ids: std::collections::HashSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    for c in copies(home) {
        if c.path.parent() == Some(base.as_path())
            && ids.contains(c.task.as_str())
            && remove_copy(&c).is_ok()
        {
            done.push(format!("removed {}", c.path.display()));
        }
    }
    let Ok(top) = git_out(folder, &["rev-parse", "--show-toplevel"]) else {
        return done;
    };
    let top = PathBuf::from(top);
    let mut branches: Vec<(String, String)> = tasks
        .iter()
        .filter(|t| t.completed)
        .filter_map(|t| Some((t.id.clone(), newest_branch(&top, &t.id)?)))
        .collect();
    let mut i = 0;
    while i < branches.len() {
        let (task, b) = branches[i].clone();
        let inside = branches.iter().find(|(u, ub)| {
            u != &task && git(&top, &["merge-base", "--is-ancestor", &b, ub]).is_ok()
        });
        match inside {
            Some((u, _)) => {
                let u = u.clone();
                if git(&top, &["branch", "-q", "-D", &b]).is_ok() {
                    let line = format!("{task} {u}\n");
                    let _ = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(base.join(TIDIED))
                        .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
                    done.push(format!(
                        "deleted {b}, which is inside {}",
                        branches
                            .iter()
                            .find(|(x, _)| *x == u)
                            .map(|(_, ub)| ub.as_str())
                            .unwrap_or("")
                    ));
                }
                branches.remove(i);
            }
            None => i += 1,
        }
    }
    done
}

/// Merge each dependency's newest branch into a fresh copy, in order. A
/// clash is undone and its branch returned, for the agent to merge.
fn merge_dependencies(
    top: &Path,
    base: &Path,
    copy: &Path,
    deps: &[String],
) -> Result<Vec<String>, String> {
    let mut unmerged = vec![];
    for dep in deps {
        let Some(b) = branch_with(top, base, dep) else {
            continue;
        };
        let merged = git(
            copy,
            &[
                "-c",
                "user.name=Cork",
                "-c",
                "user.email=cork@localhost",
                "merge",
                "-q",
                "--no-edit",
                "--no-verify",
                "-m",
                &format!("cork: merge {b}"),
                &b,
            ],
        );
        if merged.is_err() {
            let _ = git(copy, &["merge", "--abort"]);
            unmerged.push(b);
        }
    }
    Ok(unmerged)
}

fn git(dir: &Path, args: &[&str]) -> Result<(), String> {
    git_out(dir, args).map(|_| ())
}

fn git_out(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("Cork needs git to give each task its own copy of the folder: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!(
            "git {} in {} failed: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// One task at a time prepares a project's copies, so two first runs do not
/// both `git init`.
struct Lock(PathBuf);

impl Lock {
    fn take(path: &Path) -> Result<Self, String> {
        let start = std::time::Instant::now();
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
            {
                Ok(_) => return Ok(Lock(path.to_path_buf())),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = std::fs::metadata(path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age > Duration::from_secs(120));
                    if stale {
                        let _ = std::fs::remove_file(path);
                        continue;
                    }
                    if start.elapsed() > Duration::from_secs(120) {
                        return Err(format!("{} is held by another task", path.display()));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A task's copy, as `prune` finds it.
pub struct Copy {
    pub path: PathBuf,
    pub task: String,
    pub age: Duration,
}

/// Every copy under `<home>/worktrees`.
pub fn copies(home: &Path) -> Vec<Copy> {
    let mut out = vec![];
    let Ok(projects) = std::fs::read_dir(home.join("worktrees")) else {
        return out;
    };
    for p in projects.flatten() {
        let Ok(items) = std::fs::read_dir(p.path()) else {
            continue;
        };
        for c in items.flatten() {
            let name = c.file_name().to_string_lossy().into_owned();
            let Some((task, _)) = name.rsplit_once('-') else {
                continue;
            };
            if !c.path().is_dir() {
                continue;
            }
            let age = c
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .unwrap_or_default();
            out.push(Copy {
                path: c.path(),
                task: task.to_string(),
                age,
            });
        }
    }
    out
}

/// Remove one copy. Its branch stays.
pub fn remove_copy(c: &Copy) -> Result<(), String> {
    // The copy knows its repo: `git worktree remove` from there.
    if let Ok(common) = git_out(
        &c.path,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    ) && let Some(top) = Path::new(&common).parent()
    {
        let path = c.path.to_string_lossy().into_owned();
        if git(top, &["worktree", "remove", "--force", &path]).is_ok() {
            return Ok(());
        }
    }
    std::fs::remove_dir_all(&c.path).map_err(|e| e.to_string())
}

/// The folders `projects.toml` listed before 24, for moving to teams (24.13).
pub fn old_projects(home: &Path) -> BTreeMap<String, PathBuf> {
    let Ok(text) = std::fs::read_to_string(home.join("projects.toml")) else {
        return BTreeMap::new();
    };
    let Ok(t) = toml::from_str::<toml::Table>(&text) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    if let Some(toml::Value::Table(ps)) = t.get("project") {
        for (n, v) in ps {
            if let Some(f) = v.get("folder").and_then(|f| f.as_str()) {
                out.insert(n.clone(), cork_fleet::team::expand(f, Path::new("/")));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_folders() {
        assert_eq!(slug("My Project"), "my-project");
        assert_eq!(slug("TestProject"), "testproject");
        assert_eq!(slug("..."), "");
        assert_eq!(slug(&"a".repeat(40)).len(), 32);
        assert!(valid_name("shop-2"));
        assert!(!valid_name("Shop"));
        assert!(!valid_name(""));
    }
}
