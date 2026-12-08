//! How plain output reads (HANDOFF 26.7). Plain output is for reading;
//! `--json` is for machines and has every detail.
//!
//! A one-line headline (`✓` worked, `!` warning, `✗` failed, `●` running,
//! `○` not running), a short block of facts with labels lined up, lists as
//! small tables, paths with `~`. Colour and progress only in a terminal;
//! tools, pipes and logs get plain lines.

use std::io::{IsTerminal, Write};
use std::path::Path;

pub use cork_fleet::say::clock;

#[derive(Clone, Copy)]
pub enum Mark {
    Ok,
    Warn,
    Fail,
    Running,
    Stopped,
}

impl Mark {
    fn symbol(self) -> &'static str {
        match self {
            Mark::Ok => "✓",
            Mark::Warn => "!",
            Mark::Fail => "✗",
            Mark::Running => "●",
            Mark::Stopped => "○",
        }
    }

    fn colour(self) -> &'static str {
        match self {
            Mark::Ok | Mark::Running => "32",
            Mark::Warn => "33",
            Mark::Fail => "31",
            Mark::Stopped => "2",
        }
    }
}

fn colour_ok() -> bool {
    std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
}

/// Is standard output a person's terminal?
pub fn tty() -> bool {
    std::io::stdout().is_terminal() && colour_ok()
}

fn mark(m: Mark, text: &str, colour: bool) -> String {
    if colour {
        format!("\x1b[{}m{}\x1b[0m {text}", m.colour(), m.symbol())
    } else {
        format!("{} {text}", m.symbol())
    }
}

/// The headline, on stdout.
pub fn headline(m: Mark, text: &str) {
    println!("{}", mark(m, text, tty()));
}

/// The headline, on stderr: errors and warnings.
pub fn complain(m: Mark, text: &str) {
    let colour = std::io::stderr().is_terminal() && colour_ok();
    eprintln!("{}", mark(m, text, colour));
}

/// A warning on stderr, with an optional line on what to do.
pub fn warn(text: &str, then: Option<&str>) {
    complain(Mark::Warn, text);
    if let Some(t) = then {
        eprintln!("  {t}");
    }
}

/// An error on stderr: what went wrong, then what to do. A message of the
/// form "what went wrong; what to do" is split there.
pub fn error(text: &str) {
    match text.split_once("; ") {
        Some((what, then)) if !what.is_empty() && !then.is_empty() => {
            complain(Mark::Fail, what);
            eprintln!("  {}", capital(then));
        }
        _ => complain(Mark::Fail, text),
    }
}

/// The text with its first letter in capitals.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The headline mark for a task's state.
pub fn state_mark(state: &str) -> Mark {
    match state {
        "completed" => Mark::Ok,
        "failed" => Mark::Fail,
        "blocked" => Mark::Warn,
        "canceled" => Mark::Stopped,
        _ => Mark::Running,
    }
}

/// The first line of some text, cut to `max` characters.
pub fn short(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() > max {
        let cut: String = line.chars().take(max - 1).collect();
        format!("{cut}…")
    } else {
        line.to_string()
    }
}

/// Local date and time, to the second: `2026-12-04 21:57:03`.
pub fn stamp(ms: i64) -> String {
    cork_fleet::say::stamp(ms)
}

/// Labelled facts, labels lined up, under a headline.
pub fn facts(rows: &[(&str, String)]) {
    let w = rows
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0)
        + 2;
    for (label, value) in rows {
        println!("  {label:<w$}{value}");
    }
}

/// A small table: a header row, then one row per thing.
pub fn table(head: &[&str], rows: &[Vec<String>]) {
    let mut w: Vec<usize> = head.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate() {
            w[i] = w[i].max(c.chars().count());
        }
    }
    let line = |cells: Vec<&str>| -> String {
        let last = cells.len() - 1;
        let s: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| {
                if i == last {
                    c.to_string()
                } else {
                    format!("{c:<0$}", w[i] + 2)
                }
            })
            .collect();
        format!("  {}", s.concat()).trim_end().to_string()
    };
    let header = line(head.to_vec());
    if tty() {
        println!("\x1b[2m{header}\x1b[0m");
    } else {
        println!("{header}");
    }
    for r in rows {
        println!("{}", line(r.iter().map(String::as_str).collect()));
    }
}

/// A path with the home folder as `~`.
pub fn tilde(p: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty())
        && let Ok(rest) = p.strip_prefix(&home)
    {
        return if rest.as_os_str().is_empty() {
            "~".into()
        } else {
            format!("~/{}", rest.display())
        };
    }
    p.display().to_string()
}

/// A count and a noun, plural when it needs to be.
pub fn plural(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// A length of time, roughly: `40 s`, `12 min`, `3 h 5 min`.
pub fn ago(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// Steps of something slow, ticked off as they finish. Only a terminal
/// sees them; tools and logs get just the summary that follows.
pub struct Steps {
    on: bool,
    current: Option<String>,
}

impl Steps {
    pub fn new(title: &str) -> Self {
        let on = tty();
        if on {
            println!("  {title}");
        }
        Self { on, current: None }
    }

    /// Show a step as under way.
    pub fn start(&mut self, label: &str) {
        if self.on {
            print!("\r\x1b[2K  \x1b[36m⠹\x1b[0m {label}");
            let _ = std::io::stdout().flush();
        }
        self.current = Some(label.to_string());
    }

    /// The step under way, now finished (with a new label, if given).
    pub fn done(&mut self, label: Option<&str>) {
        self.end(Mark::Ok, label);
    }

    /// The step under way failed.
    pub fn failed(&mut self) {
        self.end(Mark::Fail, None);
    }

    fn end(&mut self, m: Mark, label: Option<&str>) {
        let Some(cur) = self.current.take() else {
            return;
        };
        if self.on {
            println!("\r\x1b[2K  {}", mark(m, label.unwrap_or(&cur), true));
        }
    }

    /// Clear the steps away before the summary, leaving a blank line.
    pub fn finish(self) {
        if self.on {
            println!();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_words() {
        assert_eq!(plural(1, "pool"), "1 pool");
        assert_eq!(plural(3, "pool"), "3 pools");
        assert_eq!(ago(42), "42 s");
        assert_eq!(ago(742), "12 min");
        assert_eq!(ago(3900), "1 h 5 min");
        assert_eq!(mark(Mark::Ok, "up", false), "✓ up");
    }
}
