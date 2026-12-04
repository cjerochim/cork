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
use cork_fleet::team::HOME_FILE;
use serde_json::{Value, json};
use std::path::Path;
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

/// Move a 0.3.0 home to teams (24.13), once: the old fleet in
/// `workers.toml` becomes the team `default` in `teams.toml`, and each
/// folder in `projects.toml` gets the line to start its team. Nothing in a
/// project folder is written.
pub fn migrate(home: &Path) {
    let teams = home.join(HOME_FILE);
    let old = home.join("workers.toml");
    if teams.exists() || !old.is_file() {
        return;
    }
    match convert(&old) {
        Ok(text) => {
            if let Err(e) = std::fs::write(&teams, text) {
                eprintln!("cork: could not write {}: {e}", teams.display());
                return;
            }
            eprintln!(
                "cork: wrote {} from {}: your fleet is now the team `default`. \
                 {} is no longer read.",
                teams.display(),
                old.display(),
                old.display()
            );
        }
        Err(e) => {
            eprintln!(
                "cork: could not turn {} into a team: {e}. Write {} by hand (`cork init` writes a starter).",
                old.display(),
                teams.display()
            );
            return;
        }
    }
    let old_projects = projects::old_projects(home);
    if !old_projects.is_empty() {
        eprintln!("cork: projects are no longer added (24). Start each one's team in its folder:");
        for (name, folder) in &old_projects {
            eprintln!("  cd {} && cork team up", shell_path(folder));
            let from_folder =
                projects::slug(&folder.file_name().unwrap_or_default().to_string_lossy());
            if from_folder != *name {
                eprintln!(
                    "    (and keep its name: add `name = \"{name}\"` to {})",
                    folder.join(cork_fleet::team::PROJECT_FILE).display()
                );
            }
        }
    }
}

fn shell_path(p: &Path) -> String {
    let s = p.display().to_string();
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-~".contains(c))
    {
        s
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// `workers.toml` of 23 as `teams.toml` of 24.
fn convert(old: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(old).map_err(|e| e.to_string())?;
    let t: toml::Table = toml::from_str(&text).map_err(|e| e.to_string())?;
    let fleet = t
        .get("fleet")
        .and_then(|f| f.as_table())
        .cloned()
        .unwrap_or_default();
    let mut team = toml::Table::new();
    let cap = fleet.get("max_workers").and_then(|v| v.as_integer());
    if let Some(c) = cap {
        team.insert("max_workers".into(), toml::Value::Integer(c));
    }
    if let Some(m) = fleet.get("metrics_port") {
        team.insert("metrics_port".into(), m.clone());
    }
    let mut pools = toml::Table::new();
    let inside = |s: &str| -> String {
        if let Some(rest) = s.strip_prefix("!*/") {
            format!("!{rest}")
        } else if let Some(rest) = s.strip_prefix("*/") {
            rest.to_string()
        } else {
            s.to_string()
        }
    };
    if let Some(toml::Value::Table(ps)) = t.get("pool") {
        for (name, p) in ps {
            let Some(p) = p.as_table() else { continue };
            let mut p = p.clone();
            p.remove("cwd");
            if let Some(sel) = p.get("select").cloned() {
                let sel = match sel {
                    toml::Value::String(s) => toml::Value::String(inside(&s)),
                    toml::Value::Array(a) => toml::Value::Array(
                        a.iter()
                            .map(|v| toml::Value::String(inside(v.as_str().unwrap_or(""))))
                            .collect(),
                    ),
                    other => other,
                };
                p.insert("select".into(), sel);
            }
            pools.insert(name.clone(), toml::Value::Table(p));
        }
    }
    team.insert("pool".into(), toml::Value::Table(pools));
    let mut out = toml::Table::new();
    out.insert("default".into(), toml::Value::String("default".into()));
    out.insert(
        "max_workers".into(),
        toml::Value::Integer(cap.unwrap_or(cork_fleet::config::DEFAULT_MAX_WORKERS as i64)),
    );
    if let Some(m) = fleet.get("models").and_then(|v| v.as_str())
        && m != "models.toml"
    {
        out.insert(
            "include".into(),
            toml::Value::Array(vec![toml::Value::String(m.to_string())]),
        );
    }
    let mut teams = toml::Table::new();
    teams.insert("default".into(), toml::Value::Table(team));
    out.insert("team".into(), toml::Value::Table(teams));
    let body = toml::to_string(&out).map_err(|e| e.to_string())?;
    Ok(format!(
        "# Your teams (HANDOFF 24.3), written by cork from workers.toml.\n\
         # Start one in a project's folder: `cork team up`, or `cork team up <name>`.\n\
         # Selects are read inside the project: \"work/\" is that project's work.\n\
         # max_workers at the top caps every running team together (24.6).\n\n{body}"
    ))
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
        out::headline(
            Mark::Warn,
            &format!(
                "no teams yet; `cork init` writes {}",
                out::tilde(&home.join(HOME_FILE))
            ),
        );
        return Ok(0);
    }
    let table: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            let mut notes = vec![];
            if r["default"] == true {
                notes.push("default".to_string());
            }
            if r["hidden"] == true {
                notes.push("hidden by the one above".to_string());
            }
            let running: Vec<String> = r["running"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| x["project"].as_str().unwrap_or("").to_string())
                .collect();
            if !running.is_empty() {
                notes.push(format!("running for {}", running.join(", ")));
            }
            vec![
                r["team"].as_str().unwrap_or("").to_string(),
                out::tilde(Path::new(r["file"].as_str().unwrap_or(""))),
                notes.join("; "),
            ]
        })
        .collect();
    out::table(&["TEAM", "DEFINED IN", ""], &table);
    println!();
    out::facts(&[(
        "Machine cap",
        match teams.machine_cap {
            Some(c) => format!("{c} workers across every team"),
            None => "none".into(),
        },
    )]);
    Ok(0)
}
