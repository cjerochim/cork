//! Bakes build details into `cork --version` (`cork -v`):
//!
//! ```text
//! cork 0.1.0 (abc1234, 2026-11-29)        built from a clean git checkout
//! cork 0.1.0 (abc1234-dirty, 2026-11-29)  built with uncommitted changes
//! cork 0.1.0 (2026-11-29)                 built without git (crates.io, a tarball)
//! ```
//!
//! The date is UTC. `SOURCE_DATE_EPOCH` fixes it for reproducible builds.
//! Nothing here can fail the build: anything missing is left out.

use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let commit = commit();
    let date = date();
    let info = match &commit {
        Some(c) => format!("{c}, {date}"),
        None => date,
    };
    println!("cargo:rustc-env=CORK_BUILD_INFO={info}");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-changed=build.rs");
}

/// Run git in this crate's folder. `None` when git is missing or this is
/// not a checkout.
fn git(args: &[&str]) -> Option<String> {
    let dir = std::env::var("CARGO_MANIFEST_DIR").ok()?;
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The short commit hash, with `-dirty` when tracked files have changes.
fn commit() -> Option<String> {
    let hash = git(&["rev-parse", "--short=7", "HEAD"]).filter(|h| !h.is_empty())?;

    // Rebuild the version when the commit moves (checkout, pull, commit) or
    // the index changes (stage, commit). `--git-path` handles worktrees.
    let mut watch = vec!["HEAD".to_string(), "index".into(), "packed-refs".into()];
    if let Some(r) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watch.push(r);
    }
    for p in watch {
        if let Some(path) = git(&["rev-parse", "--git-path", &p]) {
            let path = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join(path);
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }

    let dirty =
        git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    Some(if dirty { format!("{hash}-dirty") } else { hash })
}

/// Today's date (UTC) as YYYY-MM-DD, or `SOURCE_DATE_EPOCH`'s.
fn date() -> String {
    let secs = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        });
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}
