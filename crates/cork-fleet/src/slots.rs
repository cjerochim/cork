//! One cap for the whole machine (HANDOFF 24.6).
//!
//! Every team is its own process, so they share the cap through files: the
//! cap is a set of slots, `<home>/slots/slot-<n>`, and a worker holds a lock
//! on one while it runs a task. The operating system drops a lock when its
//! process ends, even on `kill -9`, so a crashed team never keeps slots.
//!
//! When the machine is full, a team that has work waits, and says so in a
//! wait file, `<home>/slots/wait-<team>.json`. A freed slot goes to the
//! waiting team below its pools' `min` first, then to whoever waited longest.
//! Every team reads the same wait files and ranks them the same way, so no
//! team needs to talk to another.

use serde_json::{Value, json};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A wait file older than this belongs to a team that stopped waiting.
const FRESH: Duration = Duration::from_secs(8);

/// A held slot. Dropping it frees the slot.
#[derive(Debug)]
pub struct Slot {
    _file: File,
    pub n: usize,
}

#[derive(Debug, Clone)]
pub struct Slots {
    dir: PathBuf,
    /// Who waits: a team's project name.
    me: String,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn try_lock(path: &Path) -> std::io::Result<Option<File>> {
    use std::os::unix::io::AsRawFd;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    let r = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if r == 0 {
        Ok(Some(f))
    } else {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() == Some(libc::EWOULDBLOCK) {
            Ok(None)
        } else {
            Err(e)
        }
    }
}

#[cfg(not(unix))]
fn try_lock(path: &Path) -> std::io::Result<Option<File>> {
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map(Some)
}

fn alive(pid: u64) -> bool {
    #[cfg(unix)]
    {
        pid > 0 && unsafe { libc::kill(pid as i32, 0) } == 0
    }
    #[cfg(not(unix))]
    {
        pid > 0
    }
}

/// A waiting team, as its wait file says.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiter {
    pub team: String,
    pub below_min: bool,
    pub since_ms: u64,
    pub wants: usize,
}

impl Waiter {
    fn key(&self) -> (bool, u64, String) {
        (!self.below_min, self.since_ms, self.team.clone())
    }
}

impl Slots {
    pub fn new(home: &Path, me: &str) -> Self {
        Self {
            dir: home.join("slots"),
            me: me.to_string(),
        }
    }

    fn slot_path(&self, n: usize) -> PathBuf {
        self.dir.join(format!("slot-{n}"))
    }

    fn wait_path(&self, team: &str) -> PathBuf {
        self.dir.join(format!("wait-{team}.json"))
    }

    /// Slots below `cap` that nobody holds now.
    pub fn free(&self, cap: usize) -> usize {
        let _ = std::fs::create_dir_all(&self.dir);
        (0..cap)
            .filter(|n| matches!(try_lock(&self.slot_path(*n)), Ok(Some(_))))
            .count()
    }

    /// Slots held now, by anyone, the ones above a lowered cap included.
    pub fn in_use(&self) -> usize {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        rd.flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("slot-"))
            .filter(|e| matches!(try_lock(&e.path()), Ok(None)))
            .count()
    }

    /// Teams waiting now, best first. Stale files are ignored.
    pub fn waiting(&self) -> Vec<Waiter> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return vec![];
        };
        let mut out: Vec<Waiter> = rd
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("wait-"))
            .filter(|e| {
                e.metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age < FRESH)
            })
            .filter_map(|e| std::fs::read(e.path()).ok())
            .filter_map(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(|v| alive(v["pid"].as_u64().unwrap_or(0)))
            .map(|v| Waiter {
                team: v["team"].as_str().unwrap_or("").to_string(),
                below_min: v["below_min"].as_bool().unwrap_or(false),
                since_ms: v["since_ms"].as_u64().unwrap_or(0),
                wants: v["wants"].as_u64().unwrap_or(0) as usize,
            })
            .collect();
        out.sort_by_key(|w| w.key());
        out
    }

    /// Say this team waits (or refresh it), with what it knows now.
    pub fn wait(&self, w: &Waiter) {
        let _ = std::fs::create_dir_all(&self.dir);
        let v = json!({
            "team": self.me, "below_min": w.below_min, "since_ms": w.since_ms,
            "wants": w.wants, "pid": std::process::id(),
        });
        let _ = std::fs::write(self.wait_path(&self.me), v.to_string());
    }

    /// This team no longer waits.
    pub fn done_waiting(&self) {
        let _ = std::fs::remove_file(self.wait_path(&self.me));
    }

    /// Take a slot below `cap` for a worker of this team, if one is free and
    /// no team ahead of `me` in the wait order is owed it.
    pub fn take(&self, cap: usize, me: &Waiter) -> Option<Slot> {
        let _ = std::fs::create_dir_all(&self.dir);
        let ahead: usize = self
            .waiting()
            .into_iter()
            .filter(|w| w.team != self.me && w.key() < me.key())
            .map(|w| w.wants.max(1))
            .sum();
        let mut skipped = 0;
        for n in 0..cap {
            if let Ok(Some(f)) = try_lock(&self.slot_path(n)) {
                if skipped < ahead {
                    // Free, but owed to a team ahead of this one.
                    skipped += 1;
                    drop(f);
                    continue;
                }
                return Some(Slot { _file: f, n });
            }
        }
        None
    }

    pub fn now_ms() -> u64 {
        now_ms()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(team: &str, below_min: bool, since_ms: u64) -> Waiter {
        Waiter {
            team: team.into(),
            below_min,
            since_ms,
            wants: 1,
        }
    }

    #[test]
    fn slots_are_capped_and_freed_on_drop() {
        let t = tempfile::tempdir().unwrap();
        let a = Slots::new(t.path(), "a");
        let s1 = a.take(2, &me("a", false, 1)).unwrap();
        let s2 = a.take(2, &me("a", false, 1)).unwrap();
        assert_ne!(s1.n, s2.n);
        assert!(a.take(2, &me("a", false, 1)).is_none());
        assert_eq!(a.in_use(), 2);
        drop(s1);
        assert_eq!(a.free(2), 1);
        assert!(a.take(2, &me("a", false, 1)).is_some());
    }

    #[test]
    fn a_team_below_its_min_goes_first() {
        let t = tempfile::tempdir().unwrap();
        let a = Slots::new(t.path(), "a");
        let b = Slots::new(t.path(), "b");
        // b waits and is below its min; a waited longer but is not.
        b.wait(&me("b", true, 50));
        assert_eq!(a.waiting().len(), 1);
        assert!(a.take(1, &me("a", false, 10)).is_none(), "owed to b");
        let got = b.take(1, &me("b", true, 50));
        assert!(got.is_some());
        b.done_waiting();
        drop(got);
        assert!(a.take(1, &me("a", false, 10)).is_some());
    }

    #[test]
    fn the_longest_wait_goes_first() {
        let t = tempfile::tempdir().unwrap();
        let a = Slots::new(t.path(), "a");
        let b = Slots::new(t.path(), "b");
        a.wait(&me("a", false, 10));
        assert!(b.take(1, &me("b", false, 20)).is_none());
        assert!(a.take(1, &me("a", false, 10)).is_some());
    }
}
