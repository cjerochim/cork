//! Projects (HANDOFF 23): a project is a folder you add, and the first part
//! of a channel (`shop/features`, `shop/work`). The list lives in
//! `<home>/projects.toml`. The wrapper runs each task of a project in its
//! own copy of the folder: a git worktree under `<home>/worktrees`.

use cork_client::ClientError;
use cork_core::channel::{FEATURES, RESERVED_PROJECTS, WORK, project_of};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// Where the board hears about projects: names only, never folders.
pub const CHANNEL: &str = "cork/projects";
/// The label on those posts.
pub const LABEL: &str = "projects.roster";

fn usage(msg: impl Into<String>) -> ClientError {
    ClientError::new("usage", msg)
}

fn internal(e: impl std::fmt::Display) -> ClientError {
    ClientError::new("internal", e.to_string())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    project: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    folder: String,
}

/// The projects on this machine: name to folder.
#[derive(Debug, Default, Clone)]
pub struct Projects {
    pub map: BTreeMap<String, PathBuf>,
}

pub fn file(home: &Path) -> PathBuf {
    home.join("projects.toml")
}

fn expand(p: &str) -> PathBuf {
    match (p.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(h)) => PathBuf::from(h).join(rest),
        _ => PathBuf::from(p),
    }
}

impl Projects {
    pub fn load(home: &Path) -> Result<Self, ClientError> {
        let path = file(home);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(usage(format!("cannot read {}: {e}", path.display()))),
        };
        let f: File = toml::from_str(&text)
            .map_err(|e| usage(format!("{} is not a projects file: {e}", path.display())))?;
        Ok(Self {
            map: f
                .project
                .into_iter()
                .map(|(n, e)| (n, expand(&e.folder)))
                .collect(),
        })
    }

    fn save(&self, home: &Path) -> Result<(), ClientError> {
        let f = File {
            project: self
                .map
                .iter()
                .map(|(n, p)| {
                    (
                        n.clone(),
                        Entry {
                            folder: p.display().to_string(),
                        },
                    )
                })
                .collect(),
        };
        let body = toml::to_string(&f).map_err(internal)?;
        let text = format!(
            "# The folders Cork's agents may work in (HANDOFF 23).\n\
             # Written by `cork projects add` and `cork projects remove`.\n\n{body}"
        );
        std::fs::create_dir_all(home).map_err(internal)?;
        std::fs::write(file(home), text).map_err(internal)
    }

    /// The names, for the board's roster.
    pub fn names(&self) -> Vec<String> {
        self.map.keys().cloned().collect()
    }

    fn closest(&self, w: &str) -> Option<&str> {
        let (d, best) = self
            .map
            .keys()
            .map(|k| (cork_fleet::catalog::edit_distance(w, k), k.as_str()))
            .min()?;
        (d <= (w.chars().count() / 3).max(2)).then_some(best)
    }

    /// The project whose folder holds `dir`, the deepest if they nest.
    fn holding(&self, dir: &Path) -> Option<&str> {
        self.map
            .iter()
            .filter(|(_, f)| dir.starts_with(f))
            .max_by_key(|(_, f)| f.components().count())
            .map(|(n, _)| n.as_str())
    }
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

/// `cork projects add`: add a folder. Returns its name.
pub fn add(home: &Path, folder: &Path, name: Option<&str>) -> Result<(String, bool), ClientError> {
    if std::env::var_os("CORK_TASK").is_some_and(|v| !v.is_empty()) {
        return Err(usage(
            "an agent running a task cannot add projects; ask the person to run `cork projects add`",
        ));
    }
    let folder = std::fs::canonicalize(folder)
        .map_err(|e| usage(format!("cannot use {}: {e}", folder.display())))?;
    if !folder.is_dir() {
        return Err(usage(format!("{} is not a folder", folder.display())));
    }
    let home_dir = std::env::var_os("HOME").map(PathBuf::from);
    let cork_home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    if folder.parent().is_none()
        || home_dir.as_deref().is_some_and(|h| folder == h)
        || folder.starts_with(&cork_home)
    {
        return Err(usage(format!(
            "{} cannot be a project: pick the project's own folder",
            folder.display()
        )));
    }
    let name = match name {
        Some(n) => n.to_string(),
        None => slug(&folder.file_name().unwrap_or_default().to_string_lossy()),
    };
    if !valid_name(&name) {
        return Err(usage(format!(
            "project name `{name}` must be 1-32 of [a-z0-9_-]; pass --name"
        )));
    }
    if RESERVED_PROJECTS.contains(&name.as_str()) {
        return Err(usage(format!(
            "`{name}` is reserved ({}); pass --name",
            RESERVED_PROJECTS.join(", ")
        )));
    }
    let mut p = Projects::load(home)?;
    if let Some((n, _)) = p.map.iter().find(|(_, f)| **f == folder) {
        if *n == name || n.is_empty() {
            return Ok((n.clone(), false));
        }
        return Err(usage(format!(
            "{} is already the project `{n}`",
            folder.display()
        )));
    }
    if let Some(f) = p.map.get(&name) {
        let free = (2..)
            .map(|i| format!("{name}-{i}"))
            .find(|n| !p.map.contains_key(n))
            .unwrap();
        return Err(usage(format!(
            "the name `{name}` is taken by {}; pass --name, for example --name {free}",
            f.display()
        )));
    }
    p.map.insert(name.clone(), folder);
    p.save(home)?;
    Ok((name, true))
}

/// `cork projects remove`: forget a project. Its folder is not touched.
pub fn remove(home: &Path, name: &str) -> Result<PathBuf, ClientError> {
    let mut p = Projects::load(home)?;
    match p.map.remove(name) {
        Some(f) => {
            p.save(home)?;
            Ok(f)
        }
        None => Err(ClientError::new(
            "not_found",
            format!("no project `{name}`{}", hint(&p, name)),
        )),
    }
}

fn hint(p: &Projects, name: &str) -> String {
    match p.closest(name) {
        Some(c) => format!("; did you mean `{c}`?"),
        None if p.map.is_empty() => "; add one with `cork projects add`".into(),
        None => format!("; the projects are {}", p.names().join(", ")),
    }
}

/// The channel a new task goes to (23.5). Inside a project's folder,
/// `features` and `work` (and channels under them) are short for that
/// project's. A channel shaped like `<p>/features` or `<p>/work` must name
/// a project. Returns the channel, and whether it was filled in.
pub fn resolve_channel(home: &Path, channel: &str) -> Result<(String, bool), ClientError> {
    let ch = channel.trim().trim_matches('/');
    let first = ch.split('/').next().unwrap_or("");
    let p = Projects::load(home)?;
    if first == FEATURES || first == WORK {
        let here = std::env::current_dir()
            .ok()
            .and_then(|d| std::fs::canonicalize(d).ok());
        if let Some(name) = here.as_deref().and_then(|d| p.holding(d)) {
            return Ok((format!("{name}/{ch}"), true));
        }
        return Ok((ch.to_string(), false));
    }
    if let Some(name) = project_of(ch)
        && !p.map.contains_key(name)
    {
        return Err(usage(format!(
            "`{ch}` is for project `{name}`, which is not a project here{}",
            hint(&p, name)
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
}

/// The project a task's channel is for, if any. `Err` is why the task must
/// wait for a person (the wrapper blocks it with this text).
pub fn project_for(home: &Path, channel: &str) -> Result<Option<(String, PathBuf)>, String> {
    let p = Projects::load(home).map_err(|e| e.message.clone())?;
    let first = channel.split('/').next().unwrap_or("");
    if let Some(f) = p.map.get(first) {
        return Ok(Some((first.to_string(), f.clone())));
    }
    match project_of(channel) {
        Some(name) => Err(format!(
            "`{name}` is not a project on this machine, so this task has no folder to work in. \
             Add the folder with `cork projects add <folder> --name {name}`, then unblock this task."
        )),
        None => Ok(None),
    }
}

/// Make the task's copy of the project folder (23.7), and say where the
/// agent starts. A folder that is not in a git repo gets `git init` and a
/// first commit, `cork: starting point`, the first time.
pub fn prepare(
    home: &Path,
    project: &str,
    folder: &Path,
    task: &str,
    attempt: u32,
) -> Result<Place, String> {
    if !folder.is_dir() {
        return Err(format!(
            "the folder of project `{project}`, {}, is not there any more. \
             Put it back, or `cork projects remove {project}` and add it again, then unblock this task.",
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
        }
    }
    let rel = folder.strip_prefix(&top).unwrap_or(Path::new(""));
    Ok(Place {
        project: project.to_string(),
        folder: folder.clone(),
        cwd: copy.join(rel),
    })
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
    pub project: String,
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
                project: p.file_name().to_string_lossy().into_owned(),
                path: c.path(),
                task: task.to_string(),
                age,
            });
        }
    }
    out
}

/// Remove one copy. Its branch stays.
pub fn remove_copy(projects: &Projects, c: &Copy) -> Result<(), String> {
    if let Some(folder) = projects.map.get(&c.project)
        && let Ok(top) = git_out(folder, &["rev-parse", "--show-toplevel"])
    {
        let path = c.path.to_string_lossy().into_owned();
        if git(Path::new(&top), &["worktree", "remove", "--force", &path]).is_ok() {
            return Ok(());
        }
    }
    std::fs::remove_dir_all(&c.path).map_err(|e| e.to_string())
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
