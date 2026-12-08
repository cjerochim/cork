//! `cork channel watch` and `cork task watch` (HANDOFF 26.4): tell the
//! story of a channel or a task, and exit when someone is needed.
//!
//! Exit codes: 0 every task is settled and done, 2 a task needs a person,
//! 1 a task failed, 124 `--timeout`. `--forever` never exits on its own.
//!
//! Only trouble the watch has seen counts. Watching from the start, that is
//! everything; with `--after <position>`, only what happened after it, so
//! running the line the watch printed carries on instead of exiting again
//! on the same question.

use crate::internal;
use cork_api::{DEFAULT_MAX_WAIT_MS, EventOut, LeadReq, TaskOut, TasksPage};
use cork_client::{Client, ClientError, query, segment};
use cork_core::task::{Task, TaskState};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::{Duration, Instant};

pub const DONE: i32 = 0;
pub const FAILED: i32 = 1;
pub const NEEDS_PERSON: i32 = 2;
pub const TIMED_OUT: i32 = 124;

/// How often a watching lead renews its claim on the channel. Well inside
/// the 15 minute default, so a slow board never lets it lapse.
const RENEW_EVERY: Duration = Duration::from_secs(5 * 60);

pub enum Target {
    /// Every channel (`board watch`); always `--forever`.
    Board,
    /// A full channel name; the watch covers the channels under it too.
    Channel(String),
    /// Every channel of a project (`team watch`); always `--forever`, and
    /// never renews a lead's claim.
    Project(String),
    Task(String),
}

pub struct Watch {
    pub target: Target,
    pub after: u64,
    pub timeout: Option<Duration>,
    pub forever: bool,
    pub json: bool,
}

/// What the tasks say now.
#[derive(Debug, PartialEq)]
enum Verdict {
    Going,
    Done(Vec<Task>),
    NeedsPerson(Vec<Task>),
    Failed(Vec<Task>),
}

pub async fn watch(client: &Client, w: Watch) -> Result<i32, ClientError> {
    let deadline = w.timeout.map(|t| Instant::now() + t);
    let mut cursor = w.after;
    let mut task = match &w.target {
        Target::Task(id) => Some(id.clone()),
        Target::Channel(_) | Target::Project(_) | Target::Board => None,
    };
    // Tasks whose trouble (a question, a failure) this watch has seen.
    let mut seen: HashSet<String> = HashSet::new();
    let mut renewed: Option<Instant> = None;
    loop {
        if let Target::Channel(ch) = &w.target
            && renewed.is_none_or(|r| r.elapsed() >= RENEW_EVERY)
        {
            renew_lead(client, ch).await;
            renewed = Some(Instant::now());
        }
        let left = deadline.map(|d| d.saturating_duration_since(Instant::now()));
        if left.is_some_and(|l| l.is_zero()) {
            return finish(&w, TIMED_OUT, cursor, &[]);
        }
        // Catch up without waiting; once caught up, wait for news.
        let page = read(client, &w.target, task.as_deref(), cursor, Duration::ZERO).await?;
        let page = if page.events.is_empty() {
            let wait = Duration::from_millis(DEFAULT_MAX_WAIT_MS)
                .min(left.unwrap_or(Duration::MAX))
                .min(RENEW_EVERY);
            read(client, &w.target, task.as_deref(), cursor, wait).await?
        } else {
            page
        };
        for e in &page.events {
            if w.json {
                println!("{}", serde_json::to_string(e).unwrap_or_default());
            } else if let Some(line) = story(e) {
                println!("{line}");
            }
            if let Some(id) = trouble(e, w.after) {
                seen.insert(id);
            }
        }
        cursor = cursor.max(page.next_after);
        if w.forever {
            continue;
        }
        let verdict = match &w.target {
            Target::Channel(ch) => verdict(&channel_tasks(client, ch).await?, w.after, &seen),
            Target::Board | Target::Project(_) => continue,
            Target::Task(_) => {
                let id = task.clone().unwrap_or_default();
                let head = head_of(client, &id).await?;
                if head.id != id {
                    // Escalated: follow the retry from its start.
                    if !w.json {
                        println!("{id}  replaced by {}; following it", head.id);
                    }
                    task = Some(head.id.clone());
                    cursor = 0;
                    continue;
                }
                verdict(std::slice::from_ref(&head), w.after, &seen)
            }
        };
        match verdict {
            Verdict::Going => {}
            Verdict::Done(t) => return finish(&w, DONE, cursor, &t),
            Verdict::NeedsPerson(t) => return finish(&w, NEEDS_PERSON, cursor, &t),
            Verdict::Failed(t) => return finish(&w, FAILED, cursor, &t),
        }
    }
}

async fn read(
    client: &Client,
    target: &Target,
    task: Option<&str>,
    after: u64,
    wait: Duration,
) -> Result<cork_api::EventsPage, ClientError> {
    let mut q = match (target, task) {
        (_, Some(id)) => vec![("thread", id.to_string())],
        (Target::Channel(ch), None) => vec![("channel", format!("{ch}/"))],
        (Target::Task(id), None) => vec![("thread", id.clone())],
        (Target::Project(p), None) => vec![("channel", format!("{p}/"))],
        (Target::Board, None) => vec![("channel", "**".to_string())],
    };
    q.push(("after", after.to_string()));
    q.push(("limit", "200".into()));
    q.push(("wait_ms", wait.as_millis().to_string()));
    loop {
        match client.events(&q, wait).await {
            Ok(p) => return Ok(p),
            Err(e) if e.is_transient() => tokio::time::sleep(Duration::from_secs(1)).await,
            Err(e) => return Err(e),
        }
    }
}

/// Keep the lead's claim alive while it watches. Watching is not leading,
/// so a watcher who does not lead the channel is told nothing.
async fn renew_lead(client: &Client, channel: &str) {
    let _ = client
        .post(
            &format!("/channels/{}/renew", segment(channel)),
            &LeadReq::default(),
            None,
        )
        .await;
}

async fn channel_tasks(client: &Client, channel: &str) -> Result<Vec<Task>, ClientError> {
    tasks(client, &format!("{channel}/"), None).await
}

/// Every task matching a channel selector, in one state or any, each with
/// its state as of now.
pub async fn tasks(
    client: &Client,
    selector: &str,
    state: Option<&str>,
) -> Result<Vec<Task>, ClientError> {
    let mut out = vec![];
    let mut after = 0;
    loop {
        let mut p = vec![
            ("channel", selector.to_string()),
            ("after", after.to_string()),
            ("limit", "500".into()),
        ];
        if let Some(s) = state {
            p.push(("state", s.to_string()));
        }
        let v = client.get(&format!("/tasks{}", query(&p))).await?;
        let page: TasksPage = serde_json::from_value(v).map_err(internal)?;
        let n = page.tasks.len();
        for t in page.tasks {
            after = after.max(t.created_position);
            let mut task = t.task;
            task.state = task.effective_state(page.now);
            out.push(task);
        }
        if n < 500 {
            return Ok(out);
        }
    }
}

/// The task as it stands now, following escalations to the newest retry.
async fn head_of(client: &Client, id: &str) -> Result<Task, ClientError> {
    let mut id = id.to_string();
    for _ in 0..16 {
        let t: TaskOut = serde_json::from_value(client.task(&id).await?).map_err(internal)?;
        let mut task = t.task;
        task.state = task.effective_state(t.now);
        match task.replaced_by.clone() {
            Some(next) => id = next,
            None => return Ok(task),
        }
    }
    Err(ClientError::new("internal", "too many retries to follow"))
}

/// The task an event shows trouble on, if any.
fn trouble(e: &EventOut, after: u64) -> Option<String> {
    if e.position <= after {
        return None;
    }
    match e.event_type.as_str() {
        "TaskBlocked" | "TaskFailed" | "LeaseExpired" | "TaskCanceled" => {
            e.stream.strip_prefix("task:").map(str::to_string)
        }
        _ => None,
    }
}

fn verdict(tasks: &[Task], after: u64, seen: &HashSet<String>) -> Verdict {
    // A replaced task's story goes on in its retry.
    let live: Vec<&Task> = tasks.iter().filter(|t| t.replaced_by.is_none()).collect();
    let counts = |t: &Task| after == 0 || seen.contains(&t.id);
    let pick = |s: TaskState| -> Vec<Task> {
        live.iter()
            .filter(|t| t.state == s && counts(t))
            .map(|t| (*t).clone())
            .collect()
    };
    let blocked = pick(TaskState::Blocked);
    if !blocked.is_empty() {
        return Verdict::NeedsPerson(blocked);
    }
    let failed = pick(TaskState::Failed);
    if !failed.is_empty() {
        return Verdict::Failed(failed);
    }
    let open = live.iter().any(|t| {
        matches!(
            t.state,
            TaskState::Waiting | TaskState::Ready | TaskState::Claimed | TaskState::Blocked
        )
    });
    let done: Vec<Task> = live
        .iter()
        .filter(|t| t.state == TaskState::Completed)
        .map(|t| (*t).clone())
        .collect();
    if open || done.is_empty() {
        return Verdict::Going;
    }
    // Every task settled. A lone canceled task (no work done) is not "done".
    if live.iter().all(|t| t.state == TaskState::Canceled) {
        return Verdict::Going;
    }
    Verdict::Done(done)
}

fn finish(w: &Watch, code: i32, cursor: u64, tasks: &[Task]) -> Result<i32, ClientError> {
    let again = match &w.target {
        Target::Channel(ch) => format!("cork channel watch {ch} --after {cursor}"),
        Target::Task(id) => format!("cork task watch {id} --after {cursor}"),
        Target::Board => format!("cork board watch --after {cursor}"),
        Target::Project(_) => "cork team watch".to_string(),
    };
    if w.json {
        let what = match code {
            DONE => "done",
            FAILED => "failed",
            NEEDS_PERSON => "needs_person",
            _ => "timed_out",
        };
        let tasks: Vec<Value> = tasks
            .iter()
            .map(|t| {
                json!({ "task_id": t.id, "state": t.state.as_str(),
                        "question": t.question, "reason": t.reason, "result": t.result })
            })
            .collect();
        let v = json!({ "watch": what, "exit": code, "after": cursor, "tasks": tasks });
        println!("{v}");
        return Ok(code);
    }
    println!();
    match code {
        DONE => {
            println!("✓ {} done", plural(tasks.len(), "task"));
            if let Some(last) = tasks.iter().max_by_key(|t| t.completed_at) {
                println!(
                    "  Last     {}  {}",
                    last.id,
                    first_line(last.result.as_deref())
                );
            }
        }
        NEEDS_PERSON => {
            println!("! {} a person", needs(tasks.len()));
            for t in tasks {
                println!("  {}  {}", t.id, first_line(t.question.as_deref()));
                println!("  Answer   cork task unblock {} \"<answer>\"", t.id);
            }
            println!("  Then     {again}");
        }
        FAILED => {
            println!("✗ {} failed", plural(tasks.len(), "task"));
            for t in tasks {
                let why = t.reason.as_deref().unwrap_or(t.state.as_str());
                println!("  {}  {}", t.id, first_line(Some(why)));
                println!("  Retry    cork task escalate {}", t.id);
            }
            println!("  Then     {again}");
        }
        _ => {
            println!("○ still going; stopped watching after the timeout");
            println!("  Carry on {again}");
        }
    }
    Ok(code)
}

fn needs(n: usize) -> String {
    if n == 1 {
        "1 task needs".into()
    } else {
        format!("{n} tasks need")
    }
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

fn first_line(s: Option<&str>) -> String {
    let line = s.unwrap_or("").lines().next().unwrap_or("").trim();
    if line.chars().count() > 100 {
        let cut: String = line.chars().take(99).collect();
        format!("{cut}…")
    } else {
        line.to_string()
    }
}

/// One line of the story for an event, or none for the noise (renewals).
fn story(e: &EventOut) -> Option<String> {
    let d = &e.data;
    let s = |k: &str| d[k].as_str().map(|v| first_line(Some(v)));
    let id = e
        .stream
        .split_once(':')
        .map(|(_, id)| id)
        .unwrap_or(&e.stream);
    let what = match e.event_type.as_str() {
        "MessagePosted" => format!("{}: {}", e.actor, s("text").unwrap_or_default()),
        "TaskCreated" => {
            let waits = d["open_dependencies"].as_array().map_or(0, Vec::len);
            let ch = s("channel").unwrap_or_default();
            if waits > 0 {
                format!("new task in {ch}, waits for {}", plural(waits, "task"))
            } else {
                format!("new task in {ch}")
            }
        }
        "TaskClaimed" => format!("{} started (attempt {})", e.actor, d["attempt"]),
        "TaskCompleted" => format!("✓ done: {}", s("result").unwrap_or_default()),
        "TaskFailed" => format!("✗ failed: {}", s("reason").unwrap_or_default()),
        "TaskBlocked" => format!("! asks: {}", s("question").unwrap_or_default()),
        "TaskUnblocked" => format!("answered: {}", s("note").unwrap_or_default()),
        "LeaseExpired" => "went quiet; the claim lapsed".into(),
        "TaskReleased" => format!("{} handed it back", e.actor),
        "TaskCanceled" => format!("canceled: {}", s("reason").unwrap_or_default()),
        "TaskReopened" => "reopened".into(),
        "TaskReplaced" => format!("replaced by {}", s("by").unwrap_or_default()),
        "DependenciesMet" => "ready: what it waits for is done".into(),
        "LeadClaimed" => match d["taken_from"].as_str() {
            Some(from) => format!("{} leads now, taking over from {from}", e.actor),
            None => format!("{} leads now", e.actor),
        },
        "LeadReleased" => format!("{} stopped leading", e.actor),
        "LeaseRenewed" | "LeadRenewed" => return None,
        other => other.to_string(),
    };
    Some(format!("{}  {id}  {what}", crate::out::clock(e.at)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, state: TaskState) -> Task {
        serde_json::from_value(json!({
            "id": id, "channel": "p/work", "owner": "chris", "lease_ms": 1000,
            "max_attempts": 3, "labels": {}, "state": state.as_str(),
            "attempts": 0, "version": 1, "created_at": 0, "updated_at": 0
        }))
        .unwrap()
    }

    #[test]
    fn the_verdict_follows_the_tasks() {
        use TaskState::*;
        let none = HashSet::new();
        let v = |ts: &[Task]| verdict(ts, 0, &none);
        assert_eq!(v(&[]), Verdict::Going);
        assert_eq!(
            v(&[task("a", Claimed), task("b", Completed)]),
            Verdict::Going
        );
        assert!(
            matches!(v(&[task("a", Completed), task("b", Canceled)]), Verdict::Done(d) if d.len() == 1)
        );
        assert_eq!(v(&[task("a", Canceled)]), Verdict::Going);
        assert!(matches!(
            v(&[task("a", Failed), task("b", Blocked)]),
            Verdict::NeedsPerson(_)
        ));
        assert!(matches!(
            v(&[task("a", Failed), task("b", Claimed)]),
            Verdict::Failed(_)
        ));
        // A failed task that was escalated is followed in its retry.
        let mut old = task("a", Failed);
        old.replaced_by = Some("b".into());
        assert!(matches!(v(&[old, task("b", Completed)]), Verdict::Done(_)));
    }

    #[test]
    fn carrying_on_counts_only_new_trouble() {
        use TaskState::*;
        let ts = [task("a", Blocked), task("b", Claimed)];
        assert_eq!(verdict(&ts, 10, &HashSet::new()), Verdict::Going);
        let seen: HashSet<String> = ["a".to_string()].into();
        assert!(matches!(verdict(&ts, 10, &seen), Verdict::NeedsPerson(_)));
    }
}
