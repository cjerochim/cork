//! `cork team` (HANDOFF 24): a team per folder, one board for everything.
//!
//! `cork team up` in a project's folder starts that folder's team: a named
//! set of pools from the team files (24.4), built for the project, so it
//! only takes the project's cards and only works in copies of its folder.
//! Edits to the files apply by themselves; `scale` is a quick override.

use crate::WorkersCmd;
use crate::projects::{self, Here};
use cork_client::ClientError;
use cork_fleet::Teams;
use cork_fleet::supervisor::{self, Loaded, TeamRun, team_socket_path};
use cork_fleet::team::{HOME_FILE, OLD_HOME_FILES};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn usage(msg: impl Into<String>) -> ClientError {
    ClientError::new("usage", msg)
}

fn internal(e: impl std::fmt::Display) -> ClientError {
    ClientError::new("internal", e.to_string())
}

/// An agent run by a team (`CORK_TASK` set) cannot start, scale or stop a
/// team (24.12). Reading is fine.
pub fn refused_for_agents(cmd: &WorkersCmd) -> bool {
    let agent = std::env::var_os("CORK_TASK").is_some_and(|v| !v.is_empty());
    agent
        && matches!(
            cmd,
            WorkersCmd::Up { .. }
                | WorkersCmd::Scale { .. }
                | WorkersCmd::Drain { .. }
                | WorkersCmd::Reload { .. }
                | WorkersCmd::Down { .. }
        )
}

/// Move a 0.4 home to one `cork.toml` (26.6), once: the home `teams.toml`
/// and `models.toml` are joined into `cork.toml`. The old files are left
/// where they are, and no longer read.
pub fn migrate(home: &Path) {
    let file = home.join(HOME_FILE);
    let old: Vec<PathBuf> = OLD_HOME_FILES
        .iter()
        .map(|f| home.join(f))
        .filter(|p| p.is_file())
        .collect();
    if file.exists() || old.is_empty() {
        return;
    }
    let names = old
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(" and ");
    match join_old(&old) {
        Ok(text) => match std::fs::write(&file, text) {
            Ok(()) => eprintln!(
                "cork: wrote {} from {names}. Cork reads only {} now; the old files are left in place, unused.",
                file.display(),
                file.display()
            ),
            Err(e) => eprintln!("cork: could not write {}: {e}", file.display()),
        },
        Err(e) => eprintln!(
            "cork: could not join {names} into {}: {e}. Write it by hand (`cork init` writes a starter).",
            file.display()
        ),
    }
}

/// The old home files as one `cork.toml`. Their text is kept, comments and
/// all, when one after the other reads the same as the files merged; else
/// the merged tables are written out. The first file wins a clash.
fn join_old(old: &[PathBuf]) -> Result<String, String> {
    let mut texts = vec![];
    let mut merged = toml::Table::new();
    for p in old {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let t: toml::Table = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        merge_into(&mut merged, t);
        texts.push(text);
    }
    let header = "# Cork's settings for this machine (HANDOFF 26.6): models and teams.\n\
                  # A project's own cork.toml overrides these by name.\n\n";
    let joined = texts.join("\n");
    if toml::from_str::<toml::Table>(&joined).is_ok_and(|t| t == merged) {
        return Ok(format!("{header}{joined}"));
    }
    let body = toml::to_string(&merged).map_err(|e| e.to_string())?;
    Ok(format!("{header}{body}"))
}

/// Add `from` to `into`, table by table; a key `into` has already wins.
fn merge_into(into: &mut toml::Table, from: toml::Table) {
    for (k, v) in from {
        match (into.get_mut(&k), v) {
            (Some(toml::Value::Table(a)), toml::Value::Table(b)) => merge_into(a, b),
            (Some(_), _) => {}
            (None, v) => {
                into.insert(k, v);
            }
        }
    }
}

/// Everything `cork team up` needs to build and rebuild the folder's team.
fn load_team(home: &Path, h: &Here, name: Option<&str>) -> Result<(Teams, String, Loaded), String> {
    let teams = Teams::load(home, Some(&h.root))?;
    let team = teams.pick(name)?;
    let fleet = teams.build(&team, &h.name)?;
    let loaded = Loaded {
        fleet,
        files: teams.files(),
        machine_cap: teams.machine_cap,
    };
    Ok((teams, team, loaded))
}

/// `cork team up [name]` (24.5).
pub async fn up(home: &Path, name: Option<&str>, detach: bool) -> Result<i32, ClientError> {
    migrate(home);
    let h = projects::root_for_team(home)?;
    projects::check_same_name(home, &h)?;
    let (_, team, loaded) = load_team(home, &h, name).map_err(usage)?;
    let sock = team_socket_path(home, &h.name);

    // One team per folder: the same one is left alone, another is swapped in.
    if let Ok(v) = supervisor::call(&sock, &json!({"op": "status"})).await {
        let running = v["team"]["name"].as_str().unwrap_or("").to_string();
        if running == team {
            println!(
                "team {team} is already running for {} in {}",
                h.name,
                h.root.display()
            );
            return Ok(0);
        }
        let v = supervisor::call(&sock, &json!({"op": "use", "team": team}))
            .await
            .map_err(|e| ClientError::new("transport", e))?;
        if v["ok"] != true {
            return Err(usage(v["error"].as_str().unwrap_or("the team refused")));
        }
        println!("{}", v["message"].as_str().unwrap_or("swapped"));
        return Ok(0);
    }

    for w in loaded.fleet.warnings() {
        eprintln!("cork team: warning: {w}");
    }
    let exe = std::env::current_exe().map_err(internal)?;
    if detach {
        let dir = home.join("teams");
        std::fs::create_dir_all(&dir).map_err(internal)?;
        let log_path = dir.join(format!("{}.log", h.name));
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .map_err(internal)?;
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(["team", "up", &team])
            .current_dir(&h.root)
            .env("CORK_HOME", home)
            .stdin(std::process::Stdio::null())
            .stdout(log.try_clone().map_err(internal)?)
            .stderr(log);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn().map_err(internal)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            if supervisor::call(&sock, &json!({"op": "status"}))
                .await
                .is_ok()
            {
                println!(
                    "team {team} running for {} in {} as pid {}; log {}",
                    h.name,
                    h.root.display(),
                    child.id(),
                    log_path.display()
                );
                return Ok(0);
            }
            if let Ok(Some(_)) = child.try_wait() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        return Err(ClientError::new(
            "internal",
            format!("the team did not start; see {}", log_path.display()),
        ));
    }

    eprintln!(
        "cork team: {team} for {} in {} (from {})",
        h.name,
        h.root.display(),
        loaded.fleet.config_path.display()
    );
    let current = Arc::new(Mutex::new(team));
    let load: supervisor::Loader = {
        let (home, h, current) = (home.to_path_buf(), h.clone(), current.clone());
        Arc::new(move |name: Option<&str>| {
            let want = match name {
                Some(n) => n.to_string(),
                None => current.lock().unwrap().clone(),
            };
            let (_, team, loaded) = load_team(&home, &h, Some(&want))?;
            *current.lock().unwrap() = team;
            Ok(loaded)
        })
    };
    let conn = cork_client::home::Connect::from_env(Some(h.name.clone()));
    supervisor::run(supervisor::Options {
        team: Some(TeamRun {
            folder: h.root.clone(),
            folder_id: projects::folder_id(&h.root),
            load,
            files: loaded.files,
            machine_cap: loaded.machine_cap,
        }),
        fleet: loaded.fleet,
        cork_exe: exe,
        conn,
        home: home.to_path_buf(),
    })
    .await
    .map_err(|e| ClientError::new("internal", e))
}

/// `cork team list` (24.5): the teams this folder can see, where each is
/// defined, and which folders run them.
pub fn list(home: &Path, json_out: bool) -> Result<i32, ClientError> {
    migrate(home);
    let here = projects::here(home)?;
    let teams = Teams::load(home, here.as_ref().map(|h| h.root.as_path())).map_err(usage)?;
    let recs = projects::records(home);
    let rows: Vec<Value> = teams
        .list()
        .into_iter()
        .map(|f| {
            let running: Vec<Value> = recs
                .values()
                .filter(|r| r.running() && r.team.as_deref() == Some(f.name.as_str()) && !f.hidden)
                .map(|r| json!({"project": r.project, "folder": r.folder}))
                .collect();
            json!({
                "team": f.name,
                "file": f.file,
                "hidden": f.hidden,
                "default": !f.hidden && teams.default.as_deref() == Some(f.name.as_str()),
                "running": running,
            })
        })
        .collect();
    if json_out {
        crate::print_json(&json!({
            "project": here.as_ref().map(|h| h.name.clone()),
            "default": teams.default,
            "machine_cap": teams.machine_cap,
            "teams": rows,
        }));
        return Ok(0);
    }
    if rows.is_empty() {
        eprintln!(
            "cork: no teams; run `cork init` to write {}",
            home.join(HOME_FILE).display()
        );
        return Ok(0);
    }
    for r in &rows {
        let mut line = format!(
            "{}\t{}",
            r["team"].as_str().unwrap_or(""),
            r["file"].as_str().unwrap_or("")
        );
        if r["default"] == true {
            line.push_str("\t(default)");
        }
        if r["hidden"] == true {
            line.push_str("\t(hidden by the one above)");
        }
        let running: Vec<String> = r["running"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| x["project"].as_str().unwrap_or("").to_string())
            .collect();
        if !running.is_empty() {
            line.push_str(&format!("\trunning for {}", running.join(", ")));
        }
        println!("{line}");
    }
    match teams.machine_cap {
        Some(c) => println!("machine cap: {c} workers across every team"),
        None => println!("machine cap: none"),
    }
    Ok(0)
}
