//! `cork board up`, `cork board status` and `cork board down`
//! (HANDOFF 21.2): the daemon in the background, controlled on purpose.

use crate::out::{self, Mark};
use cork_client::home::{DaemonInfo, display_url, read_daemon};
use cork_client::{Client, ClientError};
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};

fn internal(e: impl std::fmt::Display) -> ClientError {
    ClientError::new("internal", e.to_string())
}

/// The daemon `daemon.json` names, if it answers `/health`.
pub async fn running(home: &Path) -> Option<DaemonInfo> {
    let info = read_daemon(home)?;
    let client = Client::new(&info.url, &info.token, None);
    tokio::time::timeout(Duration::from_secs(2), client.health())
        .await
        .ok()?
        .ok()?;
    Some(info)
}

/// How to follow and stop the board.
fn how_to() {
    println!();
    out::facts(&[
        ("Watch", "cork board watch".into()),
        ("Stop", "cork board down".into()),
    ]);
}

/// `cork board up`: start the board with the same arguments, in
/// the background, and wait until it answers.
pub async fn detach(home: &Path) -> Result<i32, ClientError> {
    if let Some(info) = running(home).await {
        out::headline(
            Mark::Ok,
            &format!("board is already up at {}", display_url(&info.url)),
        );
        how_to();
        return Ok(0);
    }
    std::fs::create_dir_all(home).map_err(internal)?;
    let log_path = home.join("serve.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(internal)?;
    let exe = std::env::current_exe().map_err(internal)?;
    // The same command, attached: `board up` or `board import`, plus
    // `--foreground`. (Old `serve --detach` was rewritten to `board up`.)
    let mut args: Vec<String> = crate::old_names(std::env::args().collect(), true)
        .into_iter()
        .skip(1)
        .collect();
    args.push("--foreground".into());
    // Name the database, as auto-start does (8.4), so the process shows it.
    if !args.iter().any(|a| a == "--db" || a.starts_with("--db=")) {
        args.push("--db".into());
        args.push(home.join("cork.db").display().to_string());
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.args(&args)
        .env("CORK_HOME", home)
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().map_err(internal)?)
        .stderr(log);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| internal(format!("could not start the board: {e}")))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if let Some(info) = running(home).await
            && info.pid == Some(child.id())
        {
            out::headline(
                Mark::Ok,
                &format!(
                    "board is up at {}, running in the background",
                    display_url(&info.url)
                ),
            );
            how_to();
            return Ok(0);
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(internal(format!(
                "the board exited ({status}); its log is {}",
                out::tilde(&log_path)
            )));
        }
    }
    Err(internal(format!(
        "started the board but it did not answer within 5 s; its log is {}",
        out::tilde(&log_path)
    )))
}

/// The board's state as JSON, for `board status --json`.
pub async fn status_json(home: &Path) -> serde_json::Value {
    match running(home).await {
        Some(i) => json!({
            "running": true,
            "url": display_url(&i.url),
            "port": i.port,
            "pid": i.pid,
            "db": i.db,
        }),
        None => json!({"running": false}),
    }
}

/// `cork board status`: exit 0 if the board is up, 1 if not.
pub async fn status(home: &Path, json: bool) -> Result<i32, ClientError> {
    if json {
        let v = status_json(home).await;
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
        return Ok(if v["running"] == true { 0 } else { 1 });
    }
    let info = running(home).await;
    match &info {
        Some(i) => out::headline(
            Mark::Running,
            &format!("board is up at {}", display_url(&i.url)),
        ),
        None => out::headline(Mark::Stopped, "board is not running"),
    }
    Ok(if info.is_some() { 0 } else { 1 })
}

/// `cork board down`: `SIGTERM`, then wait up to 10 s. Nothing running is
/// not an error.
pub async fn stop(home: &Path) -> Result<i32, ClientError> {
    let Some(info) = running(home).await else {
        out::headline(Mark::Stopped, "board is not running");
        return Ok(0);
    };
    let Some(pid) = info.pid else {
        out::complain(
            Mark::Fail,
            &format!(
                "the board at {} is from an older cork and did not record its pid; stop it by hand",
                display_url(&info.url)
            ),
        );
        return Ok(1);
    };
    signal(pid, libc::SIGTERM)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if !alive(pid) {
            out::headline(Mark::Ok, "board stopped");
            return Ok(0);
        }
    }
    out::complain(
        Mark::Fail,
        &format!("the board (pid {pid}) is still running after 10 s"),
    );
    Ok(1)
}

fn signal(pid: u32, sig: i32) -> Result<(), ClientError> {
    // SAFETY: kill(2) with a pid and a signal number has no memory effects.
    let r = unsafe { libc::kill(pid as i32, sig) };
    if r != 0 {
        return Err(internal(format!(
            "could not signal pid {pid}: {}",
            std::io::Error::last_os_error()
        )));
    }
    Ok(())
}

fn alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid as i32, 0) == 0 }
}
