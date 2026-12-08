//! `cork team` (HANDOFF 24): a team per folder, one board for everything.
//!
//! `cork team up` in a project's folder starts that folder's team: a named
//! set of pools from the team files (24.4), built for the project, so it
//! only takes the project's cards and only works in copies of its folder.
//! Edits to the files apply by themselves; `scale` is a quick override.

use crate::WorkersCmd;
use crate::out::{self, Mark};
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
    if old.is_empty() {
        return;
    }
    if file.exists() {
        changed_since(&file, &old);
        return;
    }
    let names = old
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect::<Vec<_>>()
        .join(" and ");
    let where_ = out::tilde(&file);
    let failed = match join_old(&old) {
        Ok(text) => match std::fs::write(&file, text) {
            Ok(()) => {
                out::complain(Mark::Ok, &format!("moved your settings into {where_}"));
                eprintln!("  From {names}, which are left in place and no longer read.");
                eprintln!();
                lead_pools(&file);
                return;
            }
            Err(e) => e.to_string(),
        },
        Err(e) => e,
    };
    out::complain(
        Mark::Fail,
        &format!("could not move {names} into {where_}: {failed}"),
    );
    eprintln!("  Write it by hand; `cork init` writes a starter.");
    eprintln!();
}

/// An old home file edited after the move is read by nobody: say so, each
/// time, until the change is in `cork.toml` or the old file is gone.
fn changed_since(file: &Path, old: &[PathBuf]) {
    let at = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let Some(moved) = at(file) else { return };
    for p in old {
        if at(p).is_some_and(|t| t > moved) {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            out::warn(
                &format!("{name} changed after your settings moved into cork.toml"),
                Some(&format!(
                    "Cork reads only {}. Copy the change there, then delete {name}.",
                    out::tilde(file)
                )),
            );
        }
    }
}

/// Lead pools are gone since 0.5 (HANDOFF 25): whoever leads posts the
/// tasks. A moved file that still has one says which, once, as it moves.
fn lead_pools(file: &Path) {
    let Ok(t) = std::fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|s| toml::from_str::<toml::Table>(&s).map_err(|e| e.to_string()))
    else {
        return;
    };
    let teams = t.get("team").and_then(|v| v.as_table());
    for (team, v) in teams.into_iter().flatten() {
        let pools = v.get("pool").and_then(|p| p.as_table());
        for (pool, p) in pools.into_iter().flatten() {
            let select = p.get("select").and_then(|s| s.as_str()).unwrap_or("");
            if select.split(',').any(|s| s.trim().starts_with("features")) {
                out::warn(
                    &format!("team {team} has a lead pool, `{pool}`, taking {select}"),
                    Some(
                        "Since 0.5 you or your Claude session lead and post to work. \
                         Remove the pool from cork.toml.",
                    ),
                );
            }
        }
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
        // Old command names, in comments and agent prompts, in today's words.
        let text = text
            .replace("cork tasks ", "cork task ")
            .replace("`cork stats`", "`cork board stats`");
        let t: toml::Table = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        merge_into(&mut merged, t);
        texts.push(text);
    }
    let header = "# Cork's settings for this machine: teams and models.\n\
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

/// `cork team up [name]` (24.5, 26.7): in the background unless
/// `foreground`, with the summary once it is up.
pub async fn up(home: &Path, name: Option<&str>, foreground: bool) -> Result<i32, ClientError> {
    migrate(home);
    let h = projects::root_for_team(home)?;
    projects::check_same_name(home, &h)?;
    let (_, team, loaded) = load_team(home, &h, name).map_err(usage)?;
    let sock = team_socket_path(home, &h.name);

    // One team per folder: the same one is left alone, another is swapped in.
    if let Ok(v) = supervisor::call(&sock, &json!({"op": "status"})).await {
        let running = v["team"]["name"].as_str().unwrap_or("").to_string();
        if running == team {
            out::headline(
                Mark::Ok,
                &format!("{team} team is already running for {}", h.name),
            );
            println!();
            out::facts(&how_to(false));
            return Ok(0);
        }
        let v = supervisor::call(&sock, &json!({"op": "use", "team": team}))
            .await
            .map_err(|e| ClientError::new("transport", e))?;
        if v["ok"] != true {
            return Err(usage(v["error"].as_str().unwrap_or("the team refused")));
        }
        out::headline(Mark::Ok, v["message"].as_str().unwrap_or("swapped"));
        return Ok(0);
    }

    for w in loaded.fleet.warnings() {
        out::complain(Mark::Warn, &w);
    }
    let exe = std::env::current_exe().map_err(internal)?;
    if !foreground {
        let mut steps = out::Steps::new(&format!("{team} team for {}", h.name));
        steps.start("Read the settings");
        steps.done(Some(&format!(
            "Read the settings ({})",
            out::plural(loaded.fleet.pools.len(), "pool")
        )));
        steps.start("Starting the team");
        let dir = home.join("teams");
        std::fs::create_dir_all(&dir).map_err(internal)?;
        let log_path = dir.join(format!("{}.log", h.name));
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .map_err(internal)?;
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(["team", "up", &team, "--foreground"])
            .current_dir(&h.root)
            .env("CORK_HOME", home)
            .env("NO_COLOR", "1")
            .stdin(std::process::Stdio::null())
            .stdout(log.try_clone().map_err(internal)?)
            .stderr(log);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let child = cmd.spawn().map_err(internal)?;
        let v = match started(&sock, child, &mut steps).await {
            Some(v) => v,
            None => {
                steps.failed();
                return Err(ClientError::new(
                    "internal",
                    format!(
                        "the team did not start; its log is {}",
                        out::tilde(&log_path)
                    ),
                ));
            }
        };
        steps.finish();
        crate::workers::print_up(&v, false);
        return Ok(0);
    }

    // Attached: the summary once the team answers, then its live lines.
    {
        let sock = sock.clone();
        tokio::spawn(async move {
            for _ in 0..200 {
                if let Ok(v) = supervisor::call(&sock, &json!({"op": "status"})).await {
                    crate::workers::print_up(&v, true);
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        });
    }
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

/// The lines that say how to follow and stop a running team.
pub fn how_to(foreground: bool) -> Vec<(&'static str, String)> {
    if foreground {
        vec![("Stop", "Ctrl-C drains, twice stops now".into())]
    } else {
        vec![
            ("Watch", "cork team watch".into()),
            ("Stop", "cork team down".into()),
        ]
    }
}

/// Wait for a team started in the background to answer, then for its
/// workers to start. Its status, or None if it never answered.
pub async fn started(
    sock: &Path,
    mut child: std::process::Child,
    steps: &mut out::Steps,
) -> Option<Value> {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut v = loop {
        if let Ok(v) = supervisor::call(sock, &json!({"op": "status"})).await {
            break v;
        }
        if Instant::now() > deadline || matches!(child.try_wait(), Ok(Some(_))) {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    steps.done(Some("Started the team"));
    let count = |v: &Value, k: &str| -> u64 {
        v["pools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| p[k].as_u64().unwrap_or(0))
            .sum()
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let (live, target) = (count(&v, "live"), count(&v, "target"));
        steps.start(&format!("Starting workers  {live} of {target}"));
        if live >= target || Instant::now() > deadline {
            steps.done(Some(&format!("Started workers  {live} of {target}")));
            return Some(v);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Ok(n) = supervisor::call(sock, &json!({"op": "status"})).await {
            v = n;
        }
    }
}

/// `cork team watch` (26.7): the team's work as it happens, from the
/// board. Ctrl-C stops watching; the team keeps going.
pub async fn watch(
    home: &Path,
    project: Option<&str>,
    fleet: Option<&str>,
    config: Option<&Path>,
    json_out: bool,
) -> Result<i32, ClientError> {
    let socks = crate::workers::pick_sockets(home, project, fleet, config, false)?;
    let sock = &socks[0];
    let v = supervisor::call(sock, &json!({"op": "status"}))
        .await
        .map_err(|_| {
            let name = sock.file_stem().unwrap_or_default().to_string_lossy();
            usage(format!(
                "no team is running for {name}; start it with `cork team up` in its folder"
            ))
        })?;
    let project = v["fleet"].as_str().unwrap_or("").to_string();
    if !json_out {
        let workers: u64 = v["pools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| p["live"].as_u64().unwrap_or(0))
            .sum();
        let who = match v["team"]["name"].as_str() {
            Some(t) => format!("{t} team for {project}"),
            None => format!("fleet {project}"),
        };
        out::headline(
            Mark::Running,
            &format!(
                "{who}, {} · Ctrl-C stops watching, the team keeps going",
                out::plural(workers as usize, "worker")
            ),
        );
        println!();
    }
    let conn = cork_client::home::Connect::from_env(Some(project.clone()));
    let client = cork_client::home::connect(&conn).await?;
    // From now: the team's work as it happens, not the project's history.
    let head = client.whoami().await?.head;
    let target = if v["team"].is_object() {
        crate::watch::Target::Project(project)
    } else {
        crate::watch::Target::Board
    };
    crate::watch::watch(
        &client,
        crate::watch::Watch {
            target,
            after: head,
            timeout: None,
            forever: true,
            json: json_out,
        },
    )
    .await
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
        out::headline(Mark::Stopped, "no teams yet");
        println!();
        out::facts(&[(
            "Start",
            format!(
                "cork init, which writes {}",
                out::tilde(&home.join(HOME_FILE))
            ),
        )]);
        return Ok(0);
    }
    let usable = rows.iter().filter(|r| r["hidden"] != true).count();
    let place = match &here {
        Some(h) => format!("in {}", h.name),
        None => "on this machine".to_string(),
    };
    out::headline(
        Mark::Ok,
        &format!("{} you can use {place}", out::plural(usable, "team")),
    );
    println!();
    let table: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            let running: Vec<String> = r["running"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| x["project"].as_str().unwrap_or("").to_string())
                .collect();
            let note = if r["hidden"] == true {
                "hidden: the one above wins".to_string()
            } else {
                running.join(", ")
            };
            vec![
                r["team"].as_str().unwrap_or("").to_string(),
                out::tilde(Path::new(r["file"].as_str().unwrap_or(""))),
                note,
            ]
        })
        .collect();
    out::table(&["TEAM", "DEFINED IN", "RUNNING FOR"], &table);
    println!();
    out::facts(&[
        (
            "Default",
            teams.default.clone().unwrap_or_else(|| "none".into()),
        ),
        (
            "Machine cap",
            match teams.machine_cap {
                Some(c) => format!("{c} workers across every team"),
                None => "none".into(),
            },
        ),
    ]);
    Ok(0)
}
