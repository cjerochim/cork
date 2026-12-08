//! `cork team keywords` and `cork team match`, and finding the model
//! catalog for `tasks create --needs` (HANDOFF 16.3, 16.6). These read only
//! the files and the board, so they work without a running fleet.

use crate::out::{self, Mark};
use cork_api::TaskOut;
use cork_client::{Client, ClientError};
use cork_fleet::routing::{TaskFacts, Verdict, channel_note, model_verdict, rank, verdict};
use cork_fleet::{Catalog, Fleet, Needs};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn usage(msg: impl Into<String>) -> ClientError {
    ClientError::new("usage", msg)
}

/// A fleet file (16.2), only when named: `--config` or `CORK_WORKERS`.
/// Teams replaced the files Cork used to find by itself (24.12).
pub fn find_config(flag: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = flag {
        return Some(p.to_path_buf());
    }
    std::env::var_os("CORK_WORKERS")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

/// The catalog and, when there is one, the fleet config that names it.
pub struct Loaded {
    pub catalog: Catalog,
    pub fleet: Option<Fleet>,
}

/// Find the catalog: `--models`/`CORK_MODELS`, else the one a named fleet
/// file names, else the models the folder can see (24.4): its `cork.toml`,
/// the files that includes, the home `cork.toml` and the files it includes.
/// Inside a project, its team is the fleet `match` asks about.
pub fn load(
    home: &Path,
    models_flag: Option<&Path>,
    config_flag: Option<&Path>,
) -> Result<Loaded, ClientError> {
    let models = models_flag.map(Path::to_path_buf).or_else(|| {
        std::env::var_os("CORK_MODELS")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
    });
    let fleet = match find_config(config_flag) {
        Some(p) => Some(Fleet::load(&p).map_err(usage)?),
        None => None,
    };
    if let Some(m) = &models {
        return Ok(Loaded {
            catalog: Catalog::load(m).map_err(usage)?,
            fleet,
        });
    }
    if let Some(f) = fleet {
        return Ok(Loaded {
            catalog: f.catalog.clone(),
            fleet: Some(f),
        });
    }
    crate::team::migrate(home);
    let here = crate::projects::here(home)?;
    let teams =
        cork_fleet::Teams::load(home, here.as_ref().map(|h| h.root.as_path())).map_err(usage)?;
    if teams.catalog.models.is_empty() {
        return Err(usage(format!(
            "no model catalog: pass --models FILE, set CORK_MODELS, run `cork init`, or write {}",
            home.join(cork_fleet::team::HOME_FILE).display()
        )));
    }
    let fleet = here.and_then(|h| {
        let running = crate::projects::records(home)
            .get(&h.name)
            .filter(|r| r.running())
            .and_then(|r| r.team.clone());
        let name = teams.pick(running.as_deref()).ok()?;
        teams.build(&name, &h.name).ok()
    });
    Ok(Loaded {
        catalog: teams.catalog,
        fleet,
    })
}

/// Check `--needs` words against the vocabulary (16.6). Unknown words are
/// an error that names the closest keyword; aliases become their keyword.
pub fn needs_labels(
    catalog: &Catalog,
    needs: &[String],
) -> Result<Vec<(String, String)>, ClientError> {
    match catalog.resolve_list(needs) {
        Ok(k) => Ok(cork_fleet::catalog::needs_labels(&k)),
        Err(bad) => Err(usage(
            bad.iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        )),
    }
}

pub fn keywords(l: &Loaded, json_out: bool) {
    let c = &l.catalog;
    let cov = c.coverage();
    if json_out {
        let kws: Vec<Value> = cov
            .iter()
            .map(|(k, models)| {
                json!({
                    "keyword": k,
                    "description": c.keywords.get(k),
                    "aliases": c.aliases.iter().filter(|(_, t)| *t == k).map(|(a, _)| a).collect::<Vec<_>>(),
                    "models": models,
                })
            })
            .collect();
        crate::print_json(&json!({ "keywords": kws }));
        return;
    }
    let rows: Vec<Vec<String>> = cov
        .iter()
        .map(|(k, models)| {
            let aliases: Vec<&str> = c
                .aliases
                .iter()
                .filter(|(_, t)| *t == k)
                .map(|(a, _)| a.as_str())
                .collect();
            let name = if aliases.is_empty() {
                k.clone()
            } else {
                format!("{k} ({})", aliases.join(", "))
            };
            let who = if models.is_empty() {
                "no model".to_string()
            } else {
                models.join(", ")
            };
            vec![name, who, c.keywords.get(k).cloned().unwrap_or_default()]
        })
        .collect();
    out::table(&["KEYWORD", "MODELS", "MEANS"], &rows);
}

/// `cork team match <task-id | --needs k1,k2 [--channel c]>`.
pub async fn matches(
    l: &Loaded,
    client: Option<&Client>,
    task_id: Option<&str>,
    needs: &[String],
    channel: Option<&str>,
    json_out: bool,
) -> Result<i32, ClientError> {
    let c = &l.catalog;
    let planned = !needs.is_empty() || channel.is_some();
    let (mut facts, person, mut place) = match (task_id, planned) {
        (Some(id), false) => {
            let client = client.expect("a task id needs the board");
            let v = client.task(id).await?;
            let t: TaskOut = serde_json::from_value(v)
                .map_err(|e| ClientError::new("internal", e.to_string()))?;
            let person = client.whoami().await?.person;
            (TaskFacts::of(&t.task, c), person, true)
        }
        (None, true) => {
            let mut n = Needs::default();
            match c.resolve_list(needs) {
                Ok(k) => n.keywords = k,
                Err(bad) => {
                    n.unknown = bad.iter().map(|e| e.word.clone()).collect();
                    for e in &bad {
                        out::warn(&e.to_string(), None);
                    }
                }
            }
            (TaskFacts::planned(n), String::new(), false)
        }
        _ => {
            return Err(usage(
                "workers match takes a task id, or --needs k1,k2 and/or --channel c",
            ));
        }
    };
    if let Some(ch) = channel {
        facts.channel = cork_core::normalize_channel(ch).map_err(|e| usage(e.message))?;
        place = true;
    }
    // How each pool's select judges the channel (19.8).
    let note = |p: &cork_fleet::Pool| -> String {
        if place {
            format!(" ({})", channel_note(p, &facts.channel))
        } else {
            String::new()
        }
    };

    let mut models: Vec<&cork_fleet::Model> = c.models.values().collect();
    models.sort_by(|a, b| {
        a.cost
            .unwrap_or(f64::INFINITY)
            .total_cmp(&b.cost.unwrap_or(f64::INFINITY))
            .then(a.tier.cmp(&b.tier))
            .then(a.name.cmp(&b.name))
    });
    let model_rows: Vec<(&cork_fleet::Model, Verdict)> = models
        .iter()
        .map(|m| (*m, model_verdict(m, &facts.needs)))
        .collect();
    let cheapest = model_rows
        .iter()
        .find(|(m, v)| v.covers() && m.cost.is_some_and(|c| c > 0.0))
        .map(|(m, _)| *m);
    let pools: Vec<&cork_fleet::Pool> = l
        .fleet
        .as_ref()
        .map(|f| f.pools.values().collect())
        .unwrap_or_default();
    let ranked = rank(pools.iter().copied(), &facts, &person, place);
    let choice = ranked.first();

    if json_out {
        let mrows: Vec<Value> = model_rows
            .iter()
            .map(|(m, v)| {
                json!({"model": m.name, "tier": m.tier, "cost": m.cost, "covers": v.covers(), "why": v.to_string()})
            })
            .collect();
        let prows: Vec<Value> = pools
            .iter()
            .map(|p| {
                let v = verdict(p, &facts, &person, place);
                let select = place.then(|| channel_note(p, &facts.channel));
                json!({"pool": p.name, "model": p.model.name, "covers": v.covers(), "why": v.to_string(), "select": select})
            })
            .collect();
        crate::print_json(&json!({
            "channel": place.then_some(&facts.channel),
            "needs": facts.needs.keywords,
            "unknown": facts.needs.unknown,
            "models": mrows,
            "fleet": l.fleet.as_ref().map(|f| f.name.clone()),
            "pools": prows,
            "ranked": ranked.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            "choice": choice.map(|p| json!({"pool": p.name, "model": p.model.name})),
        }));
    } else {
        let needs: Vec<&str> = facts.needs.keywords.iter().map(String::as_str).collect();
        let needs = if needs.is_empty() {
            "nothing".to_string()
        } else {
            needs.join(", ")
        };
        let head = match (&l.fleet, choice) {
            (Some(f), Some(p)) => (
                Mark::Ok,
                format!(
                    "{} gives it to {} ({}), the cheapest that covers it",
                    f.name, p.name, p.model.name
                ),
            ),
            (Some(f), None) => (Mark::Fail, format!("no pool in {} covers it", f.name)),
            (None, _) if model_rows.iter().any(|(_, v)| v.covers()) => {
                (Mark::Ok, "a model covers it".to_string())
            }
            (None, _) => (Mark::Fail, "no model covers it".to_string()),
        };
        out::headline(head.0, &head.1);
        println!();
        let mut facts_out = vec![("Needs", needs)];
        if place {
            facts_out.insert(0, ("Channel", facts.channel.clone()));
        }
        out::facts(&facts_out);
        println!();
        let rows: Vec<Vec<String>> = model_rows
            .iter()
            .map(|(m, v)| {
                let mut cost = String::new();
                if v.covers()
                    && let (Some(base), Some(c)) = (cheapest, m.cost)
                    && base.name != m.name
                    && let Some(bc) = base.cost
                {
                    let x = c / bc;
                    cost = if x.fract() == 0.0 {
                        format!("{x:.0}x {}", base.name)
                    } else {
                        format!("{x:.1}x {}", base.name)
                    };
                }
                vec![m.name.clone(), v.to_string(), cost]
            })
            .collect();
        out::table(&["MODEL", "VERDICT", "COSTS"], &rows);
        if l.fleet.is_some() {
            println!();
            let rows: Vec<Vec<String>> = pools
                .iter()
                .map(|p| {
                    vec![
                        p.name.clone(),
                        p.model.name.clone(),
                        format!("{}{}", verdict(p, &facts, &person, place), note(p)),
                    ]
                })
                .collect();
            out::table(&["POOL", "MODEL", "VERDICT"], &rows);
        }
    }
    let any = if l.fleet.is_some() {
        choice.is_some()
    } else {
        model_rows.iter().any(|(_, v)| v.covers())
    };
    // 3 means nothing can take it, like `nothing_ready`.
    Ok(if any { 0 } else { 3 })
}

// ---------- the running fleet ----------

/// `cork team up --config FILE`: a fleet file's fleet, in the background
/// unless `foreground` (26.7), the same way as a team.
pub async fn up(home: &Path, config: Option<&Path>, foreground: bool) -> Result<i32, ClientError> {
    let internal = |e: std::io::Error| ClientError::new("internal", e.to_string());
    let path = find_config(config).ok_or_else(|| {
        usage("no fleet file named: pass --config FILE, or start a team with `cork team up`")
    })?;
    let path =
        std::fs::canonicalize(&path).map_err(|e| usage(format!("{}: {e}", path.display())))?;
    let fleet = Fleet::load(&path).map_err(usage)?;
    for w in fleet.warnings() {
        out::complain(Mark::Warn, &w);
    }
    let exe = std::env::current_exe().map_err(internal)?;
    let sock = cork_fleet::supervisor::socket_path(home, &fleet.name);
    if !foreground {
        if cork_fleet::supervisor::call(&sock, &json!({"op": "status"}))
            .await
            .is_ok()
        {
            return Err(usage(format!("fleet {} is already running", fleet.name)));
        }
        let mut steps = out::Steps::new(&format!("fleet {}", fleet.name));
        steps.start("Starting the fleet");
        let dir = home.join("workers");
        std::fs::create_dir_all(&dir).map_err(internal)?;
        let log_path = dir.join(format!("{}.log", fleet.name));
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .map_err(internal)?;
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(["team", "up", "--foreground", "--config"])
            .arg(&path)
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
        let Some(v) = crate::team::started(&sock, child, &mut steps).await else {
            steps.failed();
            return Err(ClientError::new(
                "internal",
                format!(
                    "the fleet did not start; its log is {}",
                    out::tilde(&log_path)
                ),
            ));
        };
        steps.finish();
        print_up(&v, false);
        return Ok(0);
    }
    {
        let sock = sock.clone();
        tokio::spawn(async move {
            for _ in 0..200 {
                if let Ok(v) = cork_fleet::supervisor::call(&sock, &json!({"op": "status"})).await {
                    print_up(&v, true);
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        });
    }
    let conn = cork_client::home::Connect::from_env(Some(fleet.name.clone()));
    cork_fleet::supervisor::run(cork_fleet::supervisor::Options {
        team: None,
        fleet,
        cork_exe: exe,
        conn,
        home: home.to_path_buf(),
    })
    .await
    .map_err(|e| ClientError::new("internal", e))
}

/// What a team or fleet is called in a headline.
fn who(v: &Value) -> String {
    let project = v["fleet"].as_str().unwrap_or("");
    match v["team"]["name"].as_str() {
        Some(t) => format!("{t} team for {project}"),
        None => format!("fleet {project}"),
    }
}

/// A pool's channels, read inside the team's project.
fn takes(v: &Value, select: &str) -> String {
    match (v["team"].is_object(), v["fleet"].as_str()) {
        (true, Some(p)) => select
            .split(',')
            .map(|s| {
                let s = s.trim();
                let (bang, rest) = s.strip_prefix('!').map_or(("", s), |r| ("!", r));
                let rest = rest.strip_prefix(&format!("{p}/")).unwrap_or(rest);
                format!("{bang}{rest}")
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => select.to_string(),
    }
}

/// The summary once a team is up (26.7).
pub fn print_up(v: &Value, foreground: bool) {
    let project = v["fleet"].as_str().unwrap_or("");
    let head = match v["team"]["name"].as_str() {
        Some(t) => format!("{t} team is up for {project}"),
        None => format!("fleet {project} is up"),
    };
    let where_ = if foreground {
        "running here"
    } else {
        "running in the background"
    };
    out::headline(Mark::Ok, &format!("{head}, {where_}"));
    println!();
    let pools: Vec<&Value> = v["pools"].as_array().into_iter().flatten().collect();
    let sum = |k: &str| -> u64 { pools.iter().map(|p| p[k].as_u64().unwrap_or(0)).sum() };
    let mut facts = vec![];
    if let Some(f) = v["team"]["folder"].as_str() {
        facts.push(("Folder", out::tilde(Path::new(f))));
    }
    let cap = v["team"]["machine_cap"]
        .as_u64()
        .map(|c| format!(" (machine cap {c})"))
        .unwrap_or_default();
    facts.push((
        "Workers",
        format!("{} of {}{cap}", sum("live"), sum("target")),
    ));
    out::facts(&facts);
    println!();
    let rows: Vec<Vec<String>> = pools
        .iter()
        .map(|p| {
            let (live, target) = (
                p["live"].as_u64().unwrap_or(0),
                p["target"].as_u64().unwrap_or(0),
            );
            let max = p["max"].as_u64().unwrap_or(0);
            let workers = if live != target {
                format!("{live} of {target}")
            } else if target == 0 && max > 0 {
                format!("0 of {max}")
            } else {
                live.to_string()
            };
            vec![
                p["pool"].as_str().unwrap_or("").to_string(),
                p["model"].as_str().unwrap_or("").to_string(),
                workers,
                takes(v, p["select"].as_str().unwrap_or("")),
            ]
        })
        .collect();
    out::table(&["POOL", "MODEL", "WORKERS", "TAKES"], &rows);
    println!();
    out::facts(&crate::team::how_to(foreground));
    if foreground {
        println!();
    }
}

/// The sockets of every running team and fleet on this machine.
fn all_sockets(home: &Path) -> Vec<PathBuf> {
    ["teams", "workers"]
        .iter()
        .flat_map(|d| {
            std::fs::read_dir(home.join(d))
                .map(|r| r.flatten().map(|e| e.path()).collect::<Vec<_>>())
                .unwrap_or_default()
        })
        .filter(|p| p.extension().is_some_and(|e| e == "sock"))
        .collect()
}

/// Which socket to talk to (24.5): `--fleet` (a fleet file's), `--project`,
/// a named fleet file's, the team of the project you are in, else the only
/// one running. `Ok(vec![..])` of several only for `status`.
pub fn pick_sockets(
    home: &Path,
    project: Option<&str>,
    fleet: Option<&str>,
    config: Option<&Path>,
    status: bool,
) -> Result<Vec<PathBuf>, ClientError> {
    if let Some(f) = fleet {
        return Ok(vec![cork_fleet::supervisor::socket_path(home, f)]);
    }
    if let Some(p) = project {
        return Ok(vec![cork_fleet::supervisor::team_socket_path(home, p)]);
    }
    if let Some(p) = find_config(config) {
        let f = Fleet::load(&p).map_err(usage)?;
        return Ok(vec![cork_fleet::supervisor::socket_path(home, &f.name)]);
    }
    if let Some(h) = crate::projects::here(home)? {
        let sock = cork_fleet::supervisor::team_socket_path(home, &h.name);
        if sock.exists() || !status {
            return Ok(vec![sock]);
        }
    }
    let socks = all_sockets(home);
    match socks.as_slice() {
        [one] => Ok(vec![one.clone()]),
        [] => Err(usage(
            "no team is running here; start one in a project's folder with `cork team up`",
        )),
        _ if status => Ok(socks),
        _ => Err(usage(
            "more than one team is running; run this in a project's folder, or pass --project NAME",
        )),
    }
}

pub async fn control(
    home: &Path,
    project: Option<&str>,
    fleet: Option<&str>,
    config: Option<&Path>,
    req: Value,
    json_out: bool,
) -> Result<i32, ClientError> {
    let status = req["op"] == "status";
    let socks = pick_sockets(home, project, fleet, config, status)?;
    let many = socks.len() > 1;
    let mut all = vec![];
    for sock in &socks {
        let v = match cork_fleet::supervisor::call(sock, &req).await {
            Ok(v) => v,
            Err(_) if many => continue, // a stale socket of a team that died
            Err(e) => {
                let name = sock.file_stem().unwrap_or_default().to_string_lossy();
                let what = if sock.parent().is_some_and(|d| d.ends_with("teams")) {
                    format!(
                        "no team is running for {name}; start it with `cork team up` in its folder"
                    )
                } else {
                    e
                };
                return Err(ClientError::new("transport", what));
            }
        };
        if v["ok"] != true {
            return Err(usage(v["error"].as_str().unwrap_or("the team refused")));
        }
        all.push(v);
    }
    if json_out {
        if many {
            crate::print_json(&json!({ "ok": true, "teams": all }));
        } else if let Some(v) = all.first() {
            crate::print_json(v);
        }
    } else {
        for (i, v) in all.iter().enumerate() {
            if i > 0 {
                println!();
            }
            if status {
                print_status(v);
            } else if req["op"] == "metrics" {
                print!("{}", v["text"].as_str().unwrap_or(""));
            } else {
                let mut lines = v["message"].as_str().unwrap_or("ok").lines();
                out::headline(Mark::Ok, lines.next().unwrap_or("ok"));
                for l in lines {
                    out::headline(Mark::Warn, l);
                }
            }
        }
    }
    Ok(0)
}

fn print_status(v: &Value) {
    let up = out::ago(v["up_secs"].as_u64().unwrap_or(0));
    out::headline(Mark::Running, &format!("{}, up {up}", who(v)));
    if let Some(s) = v["shutting_down"].as_str() {
        out::headline(Mark::Warn, &format!("shutting down ({s})"));
    }
    println!();
    let pools: Vec<&Value> = v["pools"].as_array().into_iter().flatten().collect();
    let sum = |k: &str| -> u64 { pools.iter().map(|p| p[k].as_u64().unwrap_or(0)).sum() };
    let mut facts = vec![];
    if let Some(f) = v["team"]["folder"].as_str() {
        facts.push(("Folder", out::tilde(Path::new(f))));
    }
    let mut workers = format!("{} busy, {} idle", sum("busy"), sum("idle"));
    if let Some(cap) = v["team"]["machine_cap"].as_u64() {
        let used = v["team"]["slots_in_use"].as_u64().unwrap_or(0);
        workers.push_str(&format!(" (machine cap {cap}, {used} in use)"));
    }
    facts.push(("Workers", workers));
    let waiting = v["team"]["waiting"].as_u64().unwrap_or(0);
    if waiting > 0 {
        facts.push((
            "Waiting",
            format!("{} for a free slot", out::plural(waiting as usize, "task")),
        ));
    }
    out::facts(&facts);
    println!();

    let mut rows = vec![];
    for p in &pools {
        for w in p["workers"].as_array().into_iter().flatten() {
            let mut doing = match w["task"].as_str() {
                Some(t) => t.to_string(),
                None if w["backing_off"] == true => "backing off".into(),
                None => "idle".into(),
            };
            if w["draining"] == true {
                doing.push_str(" (draining)");
            }
            rows.push(vec![
                w["profile"].as_str().unwrap_or("").to_string(),
                p["model"].as_str().unwrap_or("").to_string(),
                doing,
            ]);
        }
    }
    if rows.is_empty() {
        println!("  No workers running.");
    } else {
        out::table(&["WORKER", "MODEL", "DOING"], &rows);
    }

    // Only what is not the usual gets a line of its own.
    let mut notes = vec![];
    for p in &pools {
        let name = p["pool"].as_str().unwrap_or("");
        if p["paused"] == true {
            notes.push(format!(
                "{name} paused after crashes: {}",
                p["last_error"].as_str().unwrap_or("")
            ));
        }
        if p["restarts"].as_u64().unwrap_or(0) > 0 {
            notes.push(format!("{name} restarted {} times", p["restarts"]));
        }
        if v["team"].is_object() && p["file_count"] != p["target"] && p["removed"] != true {
            notes.push(format!(
                "{name} scaled to {} by hand (the file says {})",
                p["target"], p["file_count"]
            ));
        }
        if p["removed"] == true {
            notes.push(format!(
                "{name} is gone from the file; its workers finish, then stop"
            ));
        }
    }
    for o in v["overlaps"].as_array().into_iter().flatten() {
        notes.push(o.as_str().unwrap_or("").to_string());
    }
    let un = v["unmatched"].as_array().map_or(0, Vec::len);
    if un > 0 {
        notes.push(format!(
            "{} no pool takes (run `cork team match`)",
            if un == 1 {
                "1 ready task".to_string()
            } else {
                format!("{un} ready tasks")
            }
        ));
    }
    if !notes.is_empty() {
        println!();
        for n in notes {
            out::headline(Mark::Warn, &n);
        }
    }
}
